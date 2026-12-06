// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! The slot oracle (DESIGN.md §6.4): the trait table of an ABC file, and
//! its comparison with the table `asc --dump-slots` prints from the
//! semantic model (`asc_sema::dump_slots`). A match localises FlowAnalyzer
//! and builder bugs before CodeGenerator exists (checkpoint C3).
//!
//! Owner: WP S.
//!
//! Traits are paired by identity (namespace, name, and setter or not), not
//! by position, so one missing trait gives one finding:
//! - `traits`: a trait or an object on one side only, or another kind;
//! - `slot_id` / `disp_id`: the same trait with another id;
//! - `trait_order`: the traits both sides have, in another order (the first
//!   divergence only).
//!
//! Private namespaces are compared by kind only (the optimizer blanks their
//! names). Scripts have no name: each of ours is paired with the reference
//! script that shares the most traits with it.

use std::collections::HashMap;
use std::fmt::Write as _;

use asc_compiler::dump_slots::{AbcNsKind, NsName, TraitTag, strip_version_marks};
pub use asc_compiler::dump_slots::{HEADER, SlotObject, SlotRow, SlotTable};
use swf::avm2::types as t;

use crate::diff::{Category, Finding};

/// The trait table of an ABC file: `script[i]` for each script, then
/// `<class> instance` and `<class> class` for each class, in file order.
pub fn reference_table(abc: &[u8]) -> Result<SlotTable, String> {
    let file = swf::avm2::read::Reader::new(abc)
        .read()
        .map_err(|e| format!("cannot read the ABC: {e:?}"))?;
    Ok(table_of(&file))
}

/// [`reference_table`] of a parsed file.
pub fn table_of(file: &t::AbcFile) -> SlotTable {
    let cp = &file.constant_pool;
    let mut table = SlotTable::default();
    for (i, sc) in file.scripts.iter().enumerate() {
        table.objects.push(SlotObject {
            label: format!("script[{i}]"),
            rows: rows(cp, sc.traits.owned()),
        });
    }
    for (inst, class) in file.instances.iter().zip(&file.classes) {
        let label = class_label(cp, inst.name.0);
        table.objects.push(SlotObject {
            label: format!("{label} instance"),
            rows: rows(cp, inst.traits.owned()),
        });
        table.objects.push(SlotObject {
            label: format!("{label} class"),
            rows: rows(cp, class.traits.owned()),
        });
    }
    table
}

fn string(cp: &t::ConstantPool, i: u32) -> String {
    (i as usize)
        .checked_sub(1)
        .and_then(|i| cp.strings.get(i))
        .map(|b| String::from_utf8_lossy(b).into_owned())
        .unwrap_or_default()
}

fn ns_name(cp: &t::ConstantPool, i: u32) -> Option<NsName> {
    let ns = cp.namespaces.get((i as usize).checked_sub(1)?)?;
    let (kind, s) = match *ns {
        t::Namespace::Namespace(s) => (AbcNsKind::Namespace, s),
        t::Namespace::Package(s) => (AbcNsKind::Package, s),
        t::Namespace::PackageInternal(s) => (AbcNsKind::PackageInternal, s),
        t::Namespace::Protected(s) => (AbcNsKind::Protected, s),
        t::Namespace::Explicit(s) => (AbcNsKind::Explicit, s),
        t::Namespace::StaticProtected(s) => (AbcNsKind::StaticProtected, s),
        t::Namespace::Private(s) => (AbcNsKind::Private, s),
    };
    Some(NsName::new(kind, &string(cp, s.0)))
}

/// The name and namespace of a trait's multiname. A versioned
/// (`-apiversioning`) name is a `Multiname` over one namespace per API
/// version; they differ only in their version mark.
fn trait_name(cp: &t::ConstantPool, mn: u32) -> (String, NsName) {
    let unknown = || NsName::new(AbcNsKind::Namespace, "<unknown>");
    let Some(m) = (mn as usize)
        .checked_sub(1)
        .and_then(|i| cp.multinames.get(i))
    else {
        return (format!("<bad multiname #{mn}>"), unknown());
    };
    match m {
        t::Multiname::QName { namespace, name } | t::Multiname::QNameA { namespace, name } => (
            string(cp, name.0),
            ns_name(cp, namespace.0).unwrap_or_else(unknown),
        ),
        t::Multiname::Multiname {
            namespace_set,
            name,
        }
        | t::Multiname::MultinameA {
            namespace_set,
            name,
        } => {
            let ns = (namespace_set.0 as usize)
                .checked_sub(1)
                .and_then(|i| cp.namespace_sets.get(i))
                .and_then(|set| set.iter().filter_map(|n| ns_name(cp, n.0)).next());
            (string(cp, name.0), ns.unwrap_or_else(unknown))
        }
        other => (format!("<{other:?}>"), unknown()),
    }
}

/// `uri:name` (or `name`) of a class's QName, as abcdiff names classes.
fn class_label(cp: &t::ConstantPool, mn: u32) -> String {
    let (name, ns) = trait_name(cp, mn);
    if ns.uri.is_empty() {
        name
    } else {
        format!("{}:{name}", ns.uri)
    }
}

fn rows(cp: &t::ConstantPool, traits: &[t::Trait]) -> Vec<SlotRow> {
    traits
        .iter()
        .map(|tr| {
            let (name, ns) = trait_name(cp, tr.name.0);
            let (tag, slot_id, disp_id) = match tr.kind {
                t::TraitKind::Slot { slot_id, .. } => (TraitTag::Slot, Some(slot_id), None),
                t::TraitKind::Const { slot_id, .. } => (TraitTag::Const, Some(slot_id), None),
                t::TraitKind::Class { slot_id, .. } => (TraitTag::Class, Some(slot_id), None),
                t::TraitKind::Function { slot_id, .. } => (TraitTag::Function, Some(slot_id), None),
                t::TraitKind::Method { disp_id, .. } => (TraitTag::Method, None, Some(disp_id)),
                t::TraitKind::Getter { disp_id, .. } => (TraitTag::Getter, None, Some(disp_id)),
                t::TraitKind::Setter { disp_id, .. } => (TraitTag::Setter, None, Some(disp_id)),
            };
            SlotRow {
                name,
                ns,
                tag,
                slot_id,
                disp_id,
                var_index: None,
            }
        })
        .collect()
}

/// What pairs two traits: the namespace (private ones by kind only), the
/// name, and whether it is a setter.
type Key = (AbcNsKind, String, String, bool);

fn key(r: &SlotRow) -> Key {
    let uri = match r.ns.kind {
        AbcNsKind::Private => String::new(),
        _ => strip_version_marks(&r.ns.uri).to_owned(),
    };
    (r.ns.kind, uri, r.name.clone(), r.tag == TraitTag::Setter)
}

/// The result of [`compare`].
#[derive(Clone, Debug, Default)]
pub struct SlotReport {
    pub findings: Vec<Finding>,
    /// Reference traits (in objects with at least one trait).
    pub reference_rows: usize,
    /// Reference traits ours has with the same kind and id.
    pub equal_rows: usize,
}

impl SlotReport {
    pub fn is_match(&self) -> bool {
        self.findings.is_empty()
    }

    /// `N findings, M/T traits equal`, then at most `max` findings, and a
    /// count per category.
    pub fn to_text(&self, max: usize) -> String {
        let mut s = String::new();
        let _ = writeln!(
            s,
            "slots: {} finding(s), {}/{} reference traits equal",
            self.findings.len(),
            self.equal_rows,
            self.reference_rows
        );
        let mut counts: Vec<(Category, usize)> = Vec::new();
        for f in &self.findings {
            match counts.iter_mut().find(|(c, _)| *c == f.category) {
                Some((_, n)) => *n += 1,
                None => counts.push((f.category, 1)),
            }
        }
        for (c, n) in &counts {
            let _ = writeln!(s, "  {c}: {n} (owner {})", c.owner());
        }
        for f in self.findings.iter().take(max) {
            let _ = writeln!(s, "{f}");
        }
        if self.findings.len() > max {
            let _ = writeln!(s, "… {} more", self.findings.len() - max);
        }
        s
    }
}

fn finding(category: Category, path: String, detail: String, key: &str) -> Finding {
    Finding {
        category,
        path,
        detail,
        key: key.to_owned(),
    }
}

fn row_path(object: &str, r: &SlotRow) -> String {
    format!("slots[{object}][{} {:?} {}]", r.ns, r.name, r.tag.as_str())
}

fn id_text(v: Option<u32>) -> String {
    v.map_or_else(|| "-".to_owned(), |v| v.to_string())
}

/// Compares `ours` (left) with `reference` (right).
pub fn compare(ours: &SlotTable, reference: &SlotTable) -> SlotReport {
    let mut report = SlotReport::default();
    let pairs = pair_objects(ours, reference);
    for (o, r) in pairs {
        match (o, r) {
            (Some(o), Some(r)) => compare_objects(o, r, &mut report),
            (None, Some(r)) => {
                report.reference_rows += r.rows.len();
                report.findings.push(finding(
                    Category::Traits,
                    format!("slots[{}]", r.label),
                    format!("missing ({} traits)", r.rows.len()),
                    "missing object",
                ));
            }
            (Some(o), None) => report.findings.push(finding(
                Category::Traits,
                format!("slots[{}]", o.label),
                format!("extra ({} traits)", o.rows.len()),
                "extra object",
            )),
            (None, None) => {}
        }
    }
    report
}

/// Pairs the objects with traits: classes by label; each of our scripts
/// with the unpaired reference script sharing the most traits (in our
/// order; ties go to the first). Reference order first, then ours alone.
fn pair_objects<'a>(
    ours: &'a SlotTable,
    reference: &'a SlotTable,
) -> Vec<(Option<&'a SlotObject>, Option<&'a SlotObject>)> {
    let is_script = |o: &SlotObject| o.label.starts_with("script[");
    let nonempty = |t: &'a SlotTable| t.objects.iter().filter(|o| !o.rows.is_empty());
    let mut matched: HashMap<*const SlotObject, &'a SlotObject> = HashMap::new();
    let mut used: Vec<*const SlotObject> = Vec::new();

    let ref_classes: HashMap<&str, &SlotObject> = nonempty(reference)
        .filter(|o| !is_script(o))
        .map(|o| (o.label.as_str(), o))
        .collect();
    let ref_scripts: Vec<&SlotObject> = nonempty(reference).filter(|o| is_script(o)).collect();
    for o in nonempty(ours) {
        if is_script(o) {
            let keys: std::collections::HashSet<Key> = o.rows.iter().map(key).collect();
            let best = ref_scripts
                .iter()
                .filter(|r| !used.contains(&(**r as *const _)))
                .map(|r| (r.rows.iter().filter(|x| keys.contains(&key(x))).count(), *r))
                .filter(|(n, _)| *n > 0)
                .fold(None::<(usize, &SlotObject)>, |best, (n, r)| match best {
                    Some((m, _)) if m >= n => best,
                    _ => Some((n, r)),
                });
            if let Some((_, r)) = best {
                used.push(r as *const _);
                matched.insert(r as *const _, o);
            }
        } else if let Some(r) = ref_classes.get(o.label.as_str()) {
            matched.insert(*r as *const _, o);
        }
    }
    let mut pairs: Vec<(Option<&SlotObject>, Option<&SlotObject>)> = nonempty(reference)
        .map(|r| (matched.get(&(r as *const _)).copied(), Some(r)))
        .collect();
    let paired: Vec<*const SlotObject> = matched.values().map(|o| *o as *const _).collect();
    pairs.extend(
        nonempty(ours)
            .filter(|o| !paired.contains(&(*o as *const _)))
            .map(|o| (Some(o), None)),
    );
    pairs
}

fn compare_objects(o: &SlotObject, r: &SlotObject, report: &mut SlotReport) {
    report.reference_rows += r.rows.len();
    let label = if o.label == r.label {
        r.label.clone()
    } else {
        format!("{} ~ {}", o.label, r.label)
    };
    let ours: HashMap<Key, &SlotRow> = o.rows.iter().map(|x| (key(x), x)).collect();
    let theirs: HashMap<Key, &SlotRow> = r.rows.iter().map(|x| (key(x), x)).collect();
    for rr in &r.rows {
        let path = row_path(&label, rr);
        let Some(or) = ours.get(&key(rr)) else {
            report.findings.push(finding(
                Category::Traits,
                path,
                "missing".into(),
                "missing trait",
            ));
            continue;
        };
        if or.tag != rr.tag {
            report.findings.push(finding(
                Category::Traits,
                path,
                format!("kind {} ≠ {}", or.tag.as_str(), rr.tag.as_str()),
                "kind",
            ));
            continue;
        }
        let mut equal = true;
        if or.slot_id != rr.slot_id {
            equal = false;
            report.findings.push(finding(
                Category::SlotId,
                format!("{path}.slot_id"),
                format!("{} ≠ {}", id_text(or.slot_id), id_text(rr.slot_id)),
                rr.tag.as_str(),
            ));
        }
        if or.disp_id != rr.disp_id {
            equal = false;
            report.findings.push(finding(
                Category::DispId,
                format!("{path}.disp_id"),
                format!("{} ≠ {}", id_text(or.disp_id), id_text(rr.disp_id)),
                rr.tag.as_str(),
            ));
        }
        if equal {
            report.equal_rows += 1;
        }
    }
    for or in &o.rows {
        if !theirs.contains_key(&key(or)) {
            report.findings.push(finding(
                Category::Traits,
                row_path(&label, or),
                "extra".into(),
                "extra trait",
            ));
        }
    }
    // The order of the traits both sides have.
    let common_o: Vec<Key> = o
        .rows
        .iter()
        .map(key)
        .filter(|k| theirs.contains_key(k))
        .collect();
    let common_r: Vec<Key> = r
        .rows
        .iter()
        .map(key)
        .filter(|k| ours.contains_key(k))
        .collect();
    if let Some(i) = (0..common_o.len()).find(|&i| common_o[i] != common_r[i]) {
        let (a, b) = (ours[&common_o[i]], theirs[&common_r[i]]);
        report.findings.push(finding(
            Category::TraitOrder,
            format!("slots[{label}][{i}]"),
            format!(
                "{:?} {} ≠ {:?} {}",
                a.name,
                a.tag.as_str(),
                b.name,
                b.tag.as_str()
            ),
            "trait order",
        ));
    }
}

/// How far one corpus item got through the slot oracle.
#[derive(Clone, Debug)]
pub enum SlotOutcome {
    /// The compile stopped before the table (the first error, or a panic).
    Failed(String),
    /// No usable reference ABC.
    NoReference(String),
    /// Compared with the reference.
    Compared(SlotReport),
}

/// Compiles `item` with `--dump-slots` (on the compiler stack) and compares
/// the table with the item's reference.
pub fn check_item(item: &crate::corpus::Item) -> SlotOutcome {
    use crate::corpus::Driver;
    let mut opts = item.opts.clone();
    opts.dump_slots = true;
    let result = asc_compiler::run_on_compiler_stack(|| match &item.driver {
        Driver::Main { main } => {
            asc_compiler::compile(&opts, main.clone(), &asc_compiler::FsLoader)
        }
        Driver::Scripts { files } => {
            asc_compiler::compile_scripts(&opts, files, &asc_compiler::FsLoader)
        }
    });
    let ours = match result {
        Err(p) => {
            return SlotOutcome::Failed(format!("panic: {}", asc_compiler::panic_message(&*p)));
        }
        Ok(Err(f)) => {
            let first = f
                .diagnostics
                .iter()
                .find(|d| d.severity == asc_syntax::diag::Severity::Error)
                .or(f.diagnostics.first())
                .map_or_else(
                    || "failed without a diagnostic".to_owned(),
                    |d| d.message.clone(),
                );
            return SlotOutcome::Failed(first.lines().next().unwrap_or_default().to_owned());
        }
        Ok(Ok(out)) => match out.slots {
            Some(t) => t,
            None => return SlotOutcome::Failed("no slot table".into()),
        },
    };
    match &item.reference {
        Err(why) => SlotOutcome::NoReference(why.clone()),
        Ok(abc) => match reference_table(abc) {
            Ok(reference) => SlotOutcome::Compared(compare(&ours, &reference)),
            Err(e) => SlotOutcome::NoReference(e),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, uri: &str, tag: TraitTag, id: u32) -> SlotRow {
        SlotRow {
            name: name.into(),
            ns: NsName::new(AbcNsKind::Package, uri),
            tag,
            slot_id: (!tag.is_method()).then_some(id),
            disp_id: tag.is_method().then_some(id),
            var_index: None,
        }
    }

    fn object(label: &str, rows: Vec<SlotRow>) -> SlotObject {
        SlotObject {
            label: label.into(),
            rows,
        }
    }

    #[test]
    fn equal_tables_match() {
        let t = SlotTable {
            objects: vec![object(
                "script[0]",
                vec![
                    row("a", "", TraitTag::Slot, 1),
                    row("f", "", TraitTag::Method, 2),
                ],
            )],
        };
        let r = compare(&t, &t);
        assert!(r.is_match(), "{}", r.to_text(10));
        assert_eq!((r.equal_rows, r.reference_rows), (2, 2));
    }

    #[test]
    fn ids_kinds_order_and_presence_are_reported() {
        let ours = SlotTable {
            objects: vec![
                object(
                    "script[Toplevel.as]",
                    vec![
                        row("b", "", TraitTag::Slot, 2),
                        row("a", "\u{E000}", TraitTag::Slot, 9),
                        row("g", "", TraitTag::Getter, 4),
                        row("x", "", TraitTag::Const, 5),
                    ],
                ),
                object("C instance", vec![row("m", "", TraitTag::Method, 1)]),
            ],
        };
        let reference = SlotTable {
            objects: vec![
                object(
                    "script[0]",
                    vec![
                        row("a", "\u{E003}", TraitTag::Slot, 1),
                        row("b", "", TraitTag::Slot, 2),
                        row("g", "", TraitTag::Getter, 4),
                        row("g", "", TraitTag::Setter, 5),
                        row("x", "", TraitTag::Slot, 6),
                    ],
                ),
                object("D class", vec![row("k", "", TraitTag::Const, 1)]),
            ],
        };
        let r = compare(&ours, &reference);
        let got: Vec<(Category, &str)> = r
            .findings
            .iter()
            .map(|f| (f.category, f.key.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                (Category::SlotId, "slot"),
                (Category::Traits, "missing trait"),
                (Category::Traits, "kind"),
                (Category::TraitOrder, "trait order"),
                (Category::Traits, "missing object"),
                (Category::Traits, "extra object"),
            ],
            "{}",
            r.to_text(20)
        );
        assert_eq!(r.equal_rows, 2);
        assert!(r.findings[0].detail.contains("9 ≠ 1"));
    }

    #[test]
    fn private_namespaces_compare_by_kind() {
        let private = |uri: &str| SlotRow {
            ns: NsName::new(AbcNsKind::Private, uri),
            ..row("p", "", TraitTag::Slot, 1)
        };
        let ours = SlotTable {
            objects: vec![object("C instance", vec![private("C")])],
        };
        let reference = SlotTable {
            objects: vec![object("C instance", vec![private("")])],
        };
        assert!(compare(&ours, &reference).is_match());
    }

    #[test]
    fn scripts_pair_by_shared_traits() {
        let ours = SlotTable {
            objects: vec![
                object("script[a.as]", vec![row("a", "", TraitTag::Slot, 1)]),
                object("script[b.as]", vec![row("b", "", TraitTag::Slot, 1)]),
            ],
        };
        let reference = SlotTable {
            objects: vec![
                object("script[0]", vec![row("b", "", TraitTag::Slot, 1)]),
                object("script[1]", vec![row("a", "", TraitTag::Slot, 1)]),
            ],
        };
        assert!(compare(&ours, &reference).is_match());
    }
}
