// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! The `--dump-slots` table (DESIGN.md §6.4): the traits asc would emit for
//! each script, class and instance, read from the semantic model right
//! after FlowAnalyzer, before ConstantEvaluator and CodeGenerator run.
//!
//! Owner: WP S. Tooling (Zone I): nothing here allocates an id, a pool entry
//! or a diagnostic. Which names become traits, their kinds and their
//! slot/disp ids follow `ActionBlockEmitter.FinishTraits`, `addSlotTrait`
//! and `addMethodTrait` (`asc_codegen::emitter::traits`), minus the
//! encoding: one row per trait, in trait order.
//!
//! The same [`SlotTable`] type holds the table `asc_abcdiff` reads out of a
//! reference ABC, so the two sides render identically and compare row by
//! row. The text form is one tab-separated row per trait:
//!
//! ```text
//! object  name  ns  kind  slot_id  disp_id  var_index
//! ```
//!
//! `object` is `script[<label>]`, `<class> instance` or `<class> class`
//! (`<class>` is `uri:name`, or `name` for the empty uri, as abcdiff names
//! classes); `ns` is the ABC namespace kind and its uri without API version
//! marks (`Package("flash.display")`); `-` stands for an absent id.
//! `var_index` is the slot's raw `getVarIndex()` (ours only; a reference
//! ABC does not record it).

use std::fmt::{self, Write as _};

use asc_syntax::ast::{ClassDefinition, NodeListId, Program};
use asc_syntax::token::TokenKind;

use crate::Cx;
use crate::idx::{Atom, NodeId, ObjId, SlotId};
use crate::names::NameKind;
use crate::namespace::{NsId, NsKind};
use crate::object;
use crate::slot::{SlotFlags, SlotKind};
use crate::types;
use crate::value::QName;

const GET_TOKEN: i32 = TokenKind::Get as i32;
const SET_TOKEN: i32 = TokenKind::Set as i32;
const EMPTY_TOKEN: i32 = TokenKind::Empty as i32;

/// The kind of an ABC namespace (`CONSTANT_*Namespace`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AbcNsKind {
    Namespace,
    Package,
    PackageInternal,
    Protected,
    Explicit,
    StaticProtected,
    Private,
}

impl AbcNsKind {
    pub fn as_str(self) -> &'static str {
        match self {
            AbcNsKind::Namespace => "Namespace",
            AbcNsKind::Package => "Package",
            AbcNsKind::PackageInternal => "PackageInternal",
            AbcNsKind::Protected => "Protected",
            AbcNsKind::Explicit => "Explicit",
            AbcNsKind::StaticProtected => "StaticProtected",
            AbcNsKind::Private => "Private",
        }
    }

    pub fn parse(s: &str) -> Option<AbcNsKind> {
        Some(match s {
            "Namespace" => AbcNsKind::Namespace,
            "Package" => AbcNsKind::Package,
            "PackageInternal" => AbcNsKind::PackageInternal,
            "Protected" => AbcNsKind::Protected,
            "Explicit" => AbcNsKind::Explicit,
            "StaticProtected" => AbcNsKind::StaticProtected,
            "Private" => AbcNsKind::Private,
            _ => return None,
        })
    }
}

/// A trait's namespace: its ABC kind and its uri without version marks.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NsName {
    pub kind: AbcNsKind,
    pub uri: String,
}

impl NsName {
    /// `uri` with the API version marks (`-apiversioning` appends one char
    /// in U+E000..U+F8FF) removed.
    pub fn new(kind: AbcNsKind, uri: &str) -> NsName {
        NsName {
            kind,
            uri: strip_version_marks(uri).to_owned(),
        }
    }
}

impl fmt::Display for NsName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}({:?})", self.kind.as_str(), self.uri)
    }
}

/// `uri` without its trailing API version marks.
pub fn strip_version_marks(uri: &str) -> &str {
    uri.trim_end_matches(|c: char| ('\u{E000}'..='\u{F8FF}').contains(&c))
}

/// The kind of a trait, as abcdiff names it.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TraitTag {
    Slot,
    Const,
    Class,
    Function,
    Method,
    Getter,
    Setter,
}

impl TraitTag {
    pub fn as_str(self) -> &'static str {
        match self {
            TraitTag::Slot => "slot",
            TraitTag::Const => "const",
            TraitTag::Class => "class",
            TraitTag::Function => "function",
            TraitTag::Method => "method",
            TraitTag::Getter => "getter",
            TraitTag::Setter => "setter",
        }
    }

    pub fn parse(s: &str) -> Option<TraitTag> {
        Some(match s {
            "slot" => TraitTag::Slot,
            "const" => TraitTag::Const,
            "class" => TraitTag::Class,
            "function" => TraitTag::Function,
            "method" => TraitTag::Method,
            "getter" => TraitTag::Getter,
            "setter" => TraitTag::Setter,
            _ => return None,
        })
    }

    /// Whether the trait has a disp id (else a slot id).
    pub fn is_method(self) -> bool {
        matches!(self, TraitTag::Method | TraitTag::Getter | TraitTag::Setter)
    }
}

/// One trait.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotRow {
    pub name: String,
    pub ns: NsName,
    pub tag: TraitTag,
    /// The trait's slot id (slot, const, class, function traits).
    pub slot_id: Option<u32>,
    /// The trait's disp id (method, getter, setter traits).
    pub disp_id: Option<u32>,
    /// The slot's raw `getVarIndex()` (`None` in a reference table).
    pub var_index: Option<i32>,
}

impl SlotRow {
    /// The identity of the trait within its object: a getter and a setter
    /// share a name, every other trait has its own.
    pub fn key(&self) -> (&NsName, &str, bool) {
        (&self.ns, &self.name, self.tag == TraitTag::Setter)
    }
}

/// The traits of one script, class or instance, in trait order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SlotObject {
    pub label: String,
    pub rows: Vec<SlotRow>,
}

/// Every object's traits.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SlotTable {
    pub objects: Vec<SlotObject>,
}

/// The header line of the text form.
pub const HEADER: &str = "# object\tname\tns\tkind\tslot_id\tdisp_id\tvar_index";

impl SlotTable {
    /// The text form (module docs). Objects without traits leave no line.
    pub fn render(&self) -> String {
        let mut s = String::new();
        s.push_str(HEADER);
        s.push('\n');
        let id = |v: Option<u32>| v.map_or_else(|| "-".to_owned(), |v| v.to_string());
        for o in &self.objects {
            for r in &o.rows {
                let _ = writeln!(
                    s,
                    "{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    escape(&o.label),
                    escape(&r.name),
                    escape(&r.ns.to_string()),
                    r.tag.as_str(),
                    id(r.slot_id),
                    id(r.disp_id),
                    r.var_index
                        .map_or_else(|| "-".to_owned(), |v| v.to_string()),
                );
            }
        }
        s
    }

    /// Reads the text form back. Rows of one object must be consecutive.
    pub fn parse(text: &str) -> Result<SlotTable, String> {
        let mut table = SlotTable::default();
        for (n, line) in text.lines().enumerate() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let err = |what: &str| format!("line {}: {what}: {line:?}", n + 1);
            let f: Vec<&str> = line.split('\t').collect();
            let [label, name, ns, kind, slot_id, disp_id, var_index] = f[..] else {
                return Err(err("expected 7 tab-separated fields"));
            };
            let num = |s: &str| -> Result<Option<u32>, String> {
                match s {
                    "-" => Ok(None),
                    _ => s.parse().map(Some).map_err(|_| err("bad id")),
                }
            };
            let row = SlotRow {
                name: unescape(name),
                ns: parse_ns(&unescape(ns)).ok_or_else(|| err("bad namespace"))?,
                tag: TraitTag::parse(kind).ok_or_else(|| err("bad kind"))?,
                slot_id: num(slot_id)?,
                disp_id: num(disp_id)?,
                var_index: match var_index {
                    "-" => None,
                    s => Some(s.parse().map_err(|_| err("bad var_index"))?),
                },
            };
            let label = unescape(label);
            match table.objects.last_mut() {
                Some(o) if o.label == label => o.rows.push(row),
                _ => table.objects.push(SlotObject {
                    label,
                    rows: vec![row],
                }),
            }
        }
        Ok(table)
    }
}

/// `Kind("uri")` as [`NsName`]'s `Display` writes it.
fn parse_ns(s: &str) -> Option<NsName> {
    let (kind, rest) = s.split_once('(')?;
    let quoted = rest.strip_suffix(')')?;
    Some(NsName {
        kind: AbcNsKind::parse(kind)?,
        uri: unquote(quoted)?,
    })
}

/// Reverses `{:?}` on a `str` for the escapes Rust's `Debug` writes.
fn unquote(s: &str) -> Option<String> {
    let inner = s.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::with_capacity(inner.len());
    let mut it = inner.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next()? {
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            't' => out.push('\t'),
            '0' => out.push('\0'),
            '\\' => out.push('\\'),
            '"' => out.push('"'),
            '\'' => out.push('\''),
            'u' => {
                let hex: String = it.by_ref().skip(1).take_while(|&c| c != '}').collect();
                out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
            }
            _ => return None,
        }
    }
    Some(out)
}

/// Escapes the separators of the text form.
fn escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some(c) => out.push(c),
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

// ---- the semantic side ----

/// The ABC namespace a trait name gets for `ns`, without version marks
/// (the kind as `ActionBlockEmitter.addNamespace` chooses it).
pub fn ns_name(cx: &Cx, ns: NsId) -> NsName {
    let kind = if object::is_package(cx.sema, ns.obj()) {
        AbcNsKind::Package
    } else {
        match cx.sema.ns_kind(ns) {
            NsKind::Internal => AbcNsKind::PackageInternal,
            NsKind::Private => AbcNsKind::Private,
            NsKind::Protected => AbcNsKind::Protected,
            NsKind::StaticProtected => AbcNsKind::StaticProtected,
            NsKind::Public | NsKind::Explicit => AbcNsKind::Namespace,
        }
    };
    NsName::new(kind, cx.atoms.str(cx.sema.ns_name(ns)))
}

/// `uri:name` (or `name` for the empty uri) of a class name, as abcdiff
/// names classes.
pub fn class_label(cx: &Cx, qname: &QName) -> String {
    let name = cx.atoms.str(qname.name);
    match qname.ns.map(|ns| cx.atoms.str(cx.sema.ns_name(ns))) {
        Some(uri) if !uri.is_empty() => format!("{uri}:{name}"),
        _ => name.to_owned(),
    }
}

/// The traits `FinishTraits(obj)` would emit, in order.
pub fn object_rows(cx: &mut Cx, obj: ObjId) -> Vec<SlotRow> {
    let mut rows = Vec::new();
    let Some(bui) = cx.sema.objects[obj].builder else {
        return rows;
    };
    let can_early_bind = object::can_early_bind(cx.sema, obj);
    // `names.hasNext(i)` re-reads the size each step (FinishTraits).
    let mut i = 0;
    while let Some(e) =
        crate::builder::get_names(cx.sema, bui).and_then(|n| n.entries.get(i).copied())
    {
        i += 1;
        if e.slot < 1 || e.ns == cx.sema.b.loop_label_namespace {
            continue;
        }
        let Some(s) = object::get_slot(cx, obj, e.slot) else {
            continue;
        };
        if cx.sema.slots[s].declared_by != Some(obj) {
            continue;
        }
        let is_method_slot = matches!(cx.sema.slots[s].kind, SlotKind::Method { .. });
        if !is_method_slot && e.kind != NameKind::Set {
            rows.extend(slot_row(cx, obj, e.name, e.ns, can_early_bind));
        }
        if is_method_slot {
            let tag = if e.kind == NameKind::Set {
                TraitTag::Setter
            } else if cx.sema.slots[s].is_getter() {
                TraitTag::Getter
            } else {
                TraitTag::Method
            };
            rows.extend(method_row(cx, obj, tag, e.name, e.ns, can_early_bind));
        }
    }
    rows
}

/// `addSlotTrait` for one qualifier.
fn slot_row(cx: &mut Cx, obj: ObjId, name: Atom, ns: NsId, early: bool) -> Option<SlotRow> {
    let bui = cx.sema.objects[obj].builder?;
    let index = object::get_slot_index(cx, obj, GET_TOKEN, name, Some(ns));
    let slot = object::get_slot(cx, obj, index)?;
    if cx.sema.slots[slot].declared_by != Some(obj) {
        return None;
    }
    let var_index = cx.sema.slots[slot].get_var_index();
    let id = var_index + cx.sema.builders[bui].c.var_offset + 1;
    let is_class = cx.sema.slots[slot]
        .get_initializer_value()
        .and_then(|o| cx.sema.objects[o].builder)
        .is_some_and(|b| cx.sema.builders[b].as_class().is_some());
    let tag = if is_class {
        TraitTag::Class
    } else if cx.sema.slots[slot].flags.contains(SlotFlags::CONST) {
        TraitTag::Const
    } else {
        TraitTag::Slot
    };
    Some(SlotRow {
        name: cx.atoms.str(name).to_owned(),
        ns: ns_name(cx, ns),
        tag,
        slot_id: Some(if early { id.max(0) as u32 } else { 0 }),
        disp_id: None,
        var_index: Some(var_index),
    })
}

/// `addMethodTrait` for one qualifier. A method without a method id gets
/// disp id 0, as asc writes it (asc skips it if CodeGenerator gave its
/// function no method info, which this dump, taken before CodeGenerator,
/// cannot know).
fn method_row(
    cx: &mut Cx,
    obj: ObjId,
    tag: TraitTag,
    name: Atom,
    ns: NsId,
    early: bool,
) -> Option<SlotRow> {
    if cx.atoms.str(name) == "$construct" {
        return None;
    }
    let kind = if tag == TraitTag::Setter {
        SET_TOKEN
    } else {
        GET_TOKEN
    };
    let index = object::get_slot_index(cx, obj, kind, name, Some(ns));
    let mut slot = object::get_slot(cx, obj, index);
    if tag == TraitTag::Method {
        let implicit = object::get_implicit_index(cx, obj, index, EMPTY_TOKEN);
        slot = object::get_slot(cx, obj, implicit);
    }
    let slot: SlotId = slot?;
    let s = &cx.sema.slots[slot];
    if s.declared_by != Some(obj) || s.get_method_name() == Atom::EMPTY {
        return None;
    }
    let is_interface = cx.sema.objects[obj]
        .ty
        .is_some_and(|t| types::ti_is_interface(cx.sema, t));
    if !is_interface && object::is_interface(cx.sema, ns.obj()) {
        return None;
    }
    let method_id = s.get_method_id().max(0) as u32;
    Some(SlotRow {
        name: cx.atoms.str(name).to_owned(),
        ns: ns_name(cx, ns),
        tag,
        slot_id: None,
        disp_id: Some(if early { method_id } else { 0 }),
        var_index: None,
    })
}

/// Adds the script of `program` (its global object `frame`) labelled
/// `script[<label>]`, then the class and instance traits of each class it
/// defines, in `clsdefs` order (`FinishClass`: no class traits for an
/// interface).
pub fn add_program(cx: &mut Cx, table: &mut SlotTable, program: NodeId, frame: ObjId, label: &str) {
    let rows = object_rows(cx, frame);
    table.objects.push(SlotObject {
        label: format!("script[{label}]"),
        rows,
    });
    let mut seen = Vec::new();
    let clsdefs = cx.ast.get::<Program>(program).clsdefs;
    add_classes(cx, table, clsdefs, &mut seen);
}

fn add_classes(
    cx: &mut Cx,
    table: &mut SlotTable,
    list: Option<NodeListId>,
    seen: &mut Vec<NodeId>,
) {
    let Some(list) = list else {
        return;
    };
    for i in 0..cx.ast.node_lists[list].len() {
        let node = cx.ast.node_lists[list][i];
        if seen.contains(&node) {
            continue;
        }
        seen.push(node);
        let (cframe, iframe, nested) = {
            let c = cx.ast.get::<ClassDefinition>(node);
            (c.cframe, c.iframe, c.clsdefs)
        };
        let Some(cframe) = cframe else {
            continue;
        };
        let label = cx.sema.objects[cframe]
            .builder
            .and_then(|b| cx.sema.builders[b].c.classname.clone())
            .map_or_else(
                || cx.atoms.str(cx.sema.objects[cframe].name).to_owned(),
                |q| class_label(cx, &q),
            );
        if let Some(iframe) = iframe {
            let rows = object_rows(cx, iframe);
            table.objects.push(SlotObject {
                label: format!("{label} instance"),
                rows,
            });
        }
        if !object::is_interface(cx.sema, cframe) {
            let rows = object_rows(cx, cframe);
            table.objects.push(SlotObject {
                label: format!("{label} class"),
                rows,
            });
        }
        add_classes(cx, table, nested, seen);
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::builder::{Builder, BuilderKind, GlobalB};
    use crate::idx::FileId;
    use crate::session::{Options, Session};

    fn session() -> (Session, FileId) {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("t.as"));
        (sess, f)
    }

    fn built_object(cx: &mut Cx) -> ObjId {
        let ob = object::new_plain(cx.sema);
        let mut b = Builder::new(BuilderKind::Global(GlobalB::default()));
        b.c.object_value = Some(ob);
        let bui = cx.sema.new_builder(b);
        cx.sema.objects[ob].builder = Some(bui);
        ob
    }

    /// `var name:int` with var index `var_index` (GET and SET names).
    fn define_var(cx: &mut Cx, ob: ObjId, name: &str, ns: NsId, var_index: i32) -> SlotId {
        let int = cx.int_type();
        let id = object::add_variable_slot(cx, ob, Some(int), var_index);
        let name = cx.atoms.intern(name);
        object::define_name(cx, ob, GET_TOKEN, name, ns, id);
        object::define_name(cx, ob, SET_TOKEN, name, ns, id);
        object::get_slot(cx, ob, id).unwrap()
    }

    fn define_method(cx: &mut Cx, ob: ObjId, name: &str, ns: NsId, id: i32, kind: i32) {
        let slot = object::add_method_slot(cx, ob, None);
        let s = object::get_slot(cx, ob, slot).unwrap();
        let iname = cx.atoms.intern(&format!("{name}$i"));
        cx.sema.slots[s].set_getter(kind != EMPTY_TOKEN);
        cx.sema.slots[s].set_method_id(id);
        cx.sema.slots[s].set_method_name(iname);
        let name = cx.atoms.intern(name);
        let k = if kind == EMPTY_TOKEN { GET_TOKEN } else { kind };
        object::define_name(cx, ob, k, name, ns, slot);
    }

    #[test]
    fn rows_follow_finish_traits() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let ob = built_object(&mut cx);
        let public = cx.public_namespace();
        define_var(&mut cx, ob, "x", public, 0);
        let c = define_var(&mut cx, ob, "K", public, 1);
        cx.sema.slots[c].flags.insert(SlotFlags::CONST);
        define_method(&mut cx, ob, "f", public, 3, EMPTY_TOKEN);
        define_method(&mut cx, ob, "g", public, 4, GET_TOKEN);
        define_method(&mut cx, ob, "g", public, 5, SET_TOKEN);
        // Inherited and loop-label names have no trait.
        let s = define_var(&mut cx, ob, "inherited", public, 2);
        let other = object::new_plain(cx.sema);
        cx.sema.slots[s].declared_by = Some(other);
        let ll = cx.sema.b.loop_label_namespace;
        define_var(&mut cx, ob, "label", ll, 3);

        let rows = object_rows(&mut cx, ob);
        let got: Vec<(&str, TraitTag, Option<u32>, Option<u32>)> = rows
            .iter()
            .map(|r| (r.name.as_str(), r.tag, r.slot_id, r.disp_id))
            .collect();
        assert_eq!(
            got,
            [
                ("x", TraitTag::Slot, Some(1), None),
                ("K", TraitTag::Const, Some(2), None),
                ("f", TraitTag::Method, None, Some(3)),
                ("g", TraitTag::Getter, None, Some(4)),
                ("g", TraitTag::Setter, None, Some(5)),
            ]
        );
        assert_eq!(rows[0].ns, NsName::new(AbcNsKind::Namespace, ""));
        assert_eq!(rows[0].var_index, Some(0));
    }

    #[test]
    fn namespaces_get_their_abc_kind() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let a = cx.atoms.intern("flash.display");
        let ns = cx.get_namespace(a, NsKind::Internal);
        assert_eq!(
            ns_name(&cx, ns),
            NsName::new(AbcNsKind::PackageInternal, "flash.display")
        );
        let a = cx.atoms.intern("p");
        let ns = cx.get_namespace(a, NsKind::Private);
        assert_eq!(ns_name(&cx, ns).kind, AbcNsKind::Private);
    }

    #[test]
    fn version_marks_are_stripped() {
        assert_eq!(
            strip_version_marks("flash.display\u{E000}"),
            "flash.display"
        );
        assert_eq!(strip_version_marks("\u{E010}"), "");
        assert_eq!(strip_version_marks("a\u{E000}b"), "a\u{E000}b");
        assert_eq!(NsName::new(AbcNsKind::Package, "x\u{E00A}").uri, "x");
    }

    #[test]
    fn the_text_form_round_trips() {
        let row = |name: &str, tag, slot, disp| SlotRow {
            name: name.into(),
            ns: NsName::new(AbcNsKind::Namespace, "http://a\tb\"c\u{1}"),
            tag,
            slot_id: slot,
            disp_id: disp,
            var_index: slot.map(|s: u32| s as i32 - 1),
        };
        let table = SlotTable {
            objects: vec![
                SlotObject {
                    label: "script[a.as]".into(),
                    rows: vec![row("x\\y", TraitTag::Slot, Some(1), None)],
                },
                SlotObject {
                    label: "flash.display:Sprite instance".into(),
                    rows: vec![
                        row("f", TraitTag::Method, None, Some(7)),
                        row("g", TraitTag::Setter, None, Some(8)),
                    ],
                },
            ],
        };
        let text = table.render();
        assert!(text.starts_with(HEADER));
        assert_eq!(SlotTable::parse(&text).unwrap(), table);
        assert!(SlotTable::parse("a\tb").is_err());
    }
}
