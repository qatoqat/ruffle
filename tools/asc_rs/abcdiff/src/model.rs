// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! The symbolic model of an ABC file (DESIGN.md §6.1, step 2).
//!
//! The file is read with the `swf` crate's reader, then every pool index is
//! resolved to text: multinames read `QName(Package("flash.display"),"Sprite")`,
//! private namespaces are numbered per name (`Private("")#1` is the second
//! private namespace named `""`), and bodies are disassembled
//! ([`crate::disasm`]). Indices into the method, class and exception
//! tables stay numbers: the diff pairs them by position in the structure,
//! so one ordering difference does not cascade.

use std::collections::HashMap;
use std::fmt::Write as _;

use swf::avm2::types as t;

use crate::disasm::{self, Arg, Code, DisasmError, Insn};

/// Quotes pool string bytes: valid UTF-8 as a Rust-style string literal,
/// other bytes as `\xNN` (so different byte strings never render alike).
pub fn quote(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() + 2);
    s.push('"');
    for chunk in bytes.utf8_chunks() {
        for c in chunk.valid().chars() {
            match c {
                '"' => s.push_str("\\\""),
                '\\' => s.push_str("\\\\"),
                '\n' => s.push_str("\\n"),
                '\r' => s.push_str("\\r"),
                '\t' => s.push_str("\\t"),
                c if c.is_control() => {
                    let _ = write!(s, "\\u{{{:x}}}", c as u32);
                }
                c => s.push(c),
            }
        }
        for b in chunk.invalid() {
            let _ = write!(s, "\\x{b:02x}");
        }
    }
    s.push('"');
    s
}

/// Renders a double so that different bit patterns never render alike.
pub fn double_text(d: f64) -> String {
    if d.is_nan() && d.to_bits() != f64::NAN.to_bits() {
        format!("NaN({:#018x})", d.to_bits())
    } else {
        format!("{d:?}")
    }
}

/// The constant pools, resolved. Index `i` of the file is entry `i - 1`
/// here (entry 0 is implicit in ABC).
#[derive(Clone, Debug, Default)]
pub struct Pools {
    pub ints: Vec<i32>,
    pub uints: Vec<u32>,
    pub doubles: Vec<f64>,
    /// Quoted (see [`quote`]).
    pub strings: Vec<String>,
    pub namespaces: Vec<String>,
    pub ns_sets: Vec<String>,
    pub multinames: Vec<String>,
}

/// A trait, resolved.
#[derive(Clone, Debug, PartialEq)]
pub struct Trait {
    pub name: String,
    /// Short form of the name, for paths.
    pub short: String,
    pub kind: TraitKind,
    pub is_final: bool,
    pub is_override: bool,
    /// Indices into [`Model::metadata`].
    pub metadata: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TraitKind {
    Slot {
        is_const: bool,
        slot_id: u32,
        type_name: String,
        value: Option<String>,
    },
    Method {
        accessor: Accessor,
        disp_id: u32,
        method: u32,
    },
    Class {
        slot_id: u32,
        class: u32,
    },
    Function {
        slot_id: u32,
        method: u32,
    },
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Accessor {
    Method,
    Getter,
    Setter,
}

impl TraitKind {
    /// `slot`, `const`, `method`, `getter`, `setter`, `class`, `function`.
    pub fn tag(&self) -> &'static str {
        match self {
            TraitKind::Slot {
                is_const: false, ..
            } => "slot",
            TraitKind::Slot { is_const: true, .. } => "const",
            TraitKind::Method {
                accessor: Accessor::Method,
                ..
            } => "method",
            TraitKind::Method {
                accessor: Accessor::Getter,
                ..
            } => "getter",
            TraitKind::Method {
                accessor: Accessor::Setter,
                ..
            } => "setter",
            TraitKind::Class { .. } => "class",
            TraitKind::Function { .. } => "function",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    pub type_name: String,
    pub name: Option<String>,
    pub default: Option<String>,
}

/// A method info, resolved.
#[derive(Clone, Debug, PartialEq)]
pub struct MethodInfo {
    pub name: String,
    pub params: Vec<Param>,
    pub return_type: String,
    pub flags: u8,
    /// Index into [`Model::bodies`].
    pub body: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Metadata {
    pub name: String,
    /// (key, value); a key of `null` is a keyless item.
    pub items: Vec<(String, String)>,
}

impl Metadata {
    pub fn text(&self) -> String {
        let items: Vec<String> = self
            .items
            .iter()
            .map(|(k, v)| {
                if k == "null" {
                    v.clone()
                } else {
                    format!("{k}={v}")
                }
            })
            .collect();
        format!("[{}({})]", self.name, items.join(", "))
    }
}

/// An instance info and its class info.
#[derive(Clone, Debug, PartialEq)]
pub struct Class {
    pub name: String,
    pub short: String,
    pub super_name: String,
    pub is_sealed: bool,
    pub is_final: bool,
    pub is_interface: bool,
    pub protected_ns: Option<String>,
    pub interfaces: Vec<String>,
    pub iinit: u32,
    pub itraits: Vec<Trait>,
    pub cinit: u32,
    pub ctraits: Vec<Trait>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Script {
    pub init: u32,
    pub traits: Vec<Trait>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Exception {
    pub from: u32,
    pub to: u32,
    pub target: u32,
    pub type_name: String,
    pub var_name: String,
}

#[derive(Clone, Debug)]
pub struct Body {
    pub method: u32,
    pub max_stack: u32,
    pub num_locals: u32,
    pub init_scope_depth: u32,
    pub max_scope_depth: u32,
    pub code_len: usize,
    pub code: Result<Code, DisasmError>,
    pub exceptions: Vec<Exception>,
    pub traits: Vec<Trait>,
}

/// An ABC file, resolved.
#[derive(Clone, Debug, Default)]
pub struct Model {
    pub minor: u16,
    pub major: u16,
    pub pools: Pools,
    pub methods: Vec<MethodInfo>,
    pub metadata: Vec<Metadata>,
    pub classes: Vec<Class>,
    pub scripts: Vec<Script>,
    pub bodies: Vec<Body>,
}

/// Resolves indices against the raw pools.
struct Resolver<'a> {
    cp: &'a t::ConstantPool,
    /// Rendered namespaces (with private numbering), index - 1.
    namespaces: Vec<String>,
}

impl Resolver<'_> {
    fn string(&self, i: u32) -> String {
        if i == 0 {
            return "null".into();
        }
        self.cp
            .strings
            .get(i as usize - 1)
            .map_or_else(|| format!("<bad string #{i}>"), quote)
    }

    fn int(&self, i: u32) -> String {
        match self.cp.ints.get((i as usize).wrapping_sub(1)) {
            Some(v) => v.to_string(),
            None => format!("<bad int #{i}>"),
        }
    }

    fn uint(&self, i: u32) -> String {
        match self.cp.uints.get((i as usize).wrapping_sub(1)) {
            Some(v) => v.to_string(),
            None => format!("<bad uint #{i}>"),
        }
    }

    fn double(&self, i: u32) -> String {
        match self.cp.doubles.get((i as usize).wrapping_sub(1)) {
            Some(&v) => double_text(v),
            None => format!("<bad double #{i}>"),
        }
    }

    fn namespace(&self, i: u32) -> String {
        if i == 0 {
            return "*".into();
        }
        self.namespaces
            .get(i as usize - 1)
            .cloned()
            .unwrap_or_else(|| format!("<bad namespace #{i}>"))
    }

    fn ns_set(&self, i: u32) -> String {
        match self.cp.namespace_sets.get((i as usize).wrapping_sub(1)) {
            Some(set) => {
                let items: Vec<String> = set.iter().map(|n| self.namespace(n.0)).collect();
                format!("[{}]", items.join(", "))
            }
            None => format!("<bad ns_set #{i}>"),
        }
    }

    fn multiname(&self, i: u32) -> String {
        self.multiname_depth(i, 0)
    }

    fn multiname_depth(&self, i: u32, depth: u32) -> String {
        if i == 0 {
            return "*".into();
        }
        if depth > 16 {
            return format!("<recursive multiname #{i}>");
        }
        let Some(m) = self.cp.multinames.get(i as usize - 1) else {
            return format!("<bad multiname #{i}>");
        };
        match m {
            t::Multiname::QName { namespace, name } => {
                format!(
                    "QName({},{})",
                    self.namespace(namespace.0),
                    self.string(name.0)
                )
            }
            t::Multiname::QNameA { namespace, name } => {
                format!(
                    "QNameA({},{})",
                    self.namespace(namespace.0),
                    self.string(name.0)
                )
            }
            t::Multiname::RTQName { name } => format!("RTQName({})", self.string(name.0)),
            t::Multiname::RTQNameA { name } => format!("RTQNameA({})", self.string(name.0)),
            t::Multiname::RTQNameL => "RTQNameL".into(),
            t::Multiname::RTQNameLA => "RTQNameLA".into(),
            t::Multiname::Multiname {
                namespace_set,
                name,
            } => format!(
                "Multiname({},{})",
                self.ns_set(namespace_set.0),
                self.string(name.0)
            ),
            t::Multiname::MultinameA {
                namespace_set,
                name,
            } => format!(
                "MultinameA({},{})",
                self.ns_set(namespace_set.0),
                self.string(name.0)
            ),
            t::Multiname::MultinameL { namespace_set } => {
                format!("MultinameL({})", self.ns_set(namespace_set.0))
            }
            t::Multiname::MultinameLA { namespace_set } => {
                format!("MultinameLA({})", self.ns_set(namespace_set.0))
            }
            t::Multiname::TypeName {
                base_type,
                parameters,
            } => {
                let params: Vec<String> = self
                    .cp
                    .type_parameters
                    .get(*parameters as usize)
                    .map(|p| {
                        p.iter()
                            .map(|m| self.multiname_depth(m.0, depth + 1))
                            .collect()
                    })
                    .unwrap_or_default();
                format!(
                    "TypeName({}<{}>)",
                    self.multiname_depth(base_type.0, depth + 1),
                    params.join(", ")
                )
            }
        }
    }

    /// `uri:name` (or `name` for an empty uri) for a QName, else the full
    /// text.
    fn short(&self, i: u32) -> String {
        if let Some(
            t::Multiname::QName { namespace, name } | t::Multiname::QNameA { namespace, name },
        ) = self.cp.multinames.get((i as usize).wrapping_sub(1))
        {
            let uri = self
                .cp
                .namespaces
                .get((namespace.0 as usize).wrapping_sub(1))
                .map(|&ns| ns_name(ns).0)
                .and_then(|s| self.cp.strings.get((s as usize).wrapping_sub(1)))
                .unwrap_or_default();
            let name = self
                .cp
                .strings
                .get((name.0 as usize).wrapping_sub(1))
                .unwrap_or_default();
            let name = String::from_utf8_lossy(name);
            if uri.is_empty() {
                return name.into_owned();
            }
            return format!("{}:{name}", String::from_utf8_lossy(uri));
        }
        self.multiname(i)
    }

    fn default_value(&self, v: t::DefaultValue) -> String {
        match v {
            t::DefaultValue::Int(i) => format!("int({})", self.int(i.0)),
            t::DefaultValue::Uint(i) => format!("uint({})", self.uint(i.0)),
            t::DefaultValue::Double(i) => format!("double({})", self.double(i.0)),
            t::DefaultValue::String(i) => self.string(i.0),
            t::DefaultValue::True => "true".into(),
            t::DefaultValue::False => "false".into(),
            t::DefaultValue::Null => "null".into(),
            t::DefaultValue::Undefined => "undefined".into(),
            t::DefaultValue::Namespace(i) => format!("ns:Namespace {}", self.namespace(i.0)),
            t::DefaultValue::Package(i) => format!("ns:Package {}", self.namespace(i.0)),
            t::DefaultValue::PackageInternal(i) => {
                format!("ns:PackageInternal {}", self.namespace(i.0))
            }
            t::DefaultValue::Protected(i) => format!("ns:Protected {}", self.namespace(i.0)),
            t::DefaultValue::Explicit(i) => format!("ns:Explicit {}", self.namespace(i.0)),
            t::DefaultValue::StaticProtected(i) => {
                format!("ns:StaticProtected {}", self.namespace(i.0))
            }
            t::DefaultValue::Private(i) => format!("ns:Private {}", self.namespace(i.0)),
        }
    }

    fn traits(&self, traits: &[t::Trait]) -> Vec<Trait> {
        traits
            .iter()
            .map(|tr| Trait {
                name: self.multiname(tr.name.0),
                short: self.short(tr.name.0),
                kind: match &tr.kind {
                    t::TraitKind::Slot {
                        slot_id,
                        type_name,
                        value,
                    } => TraitKind::Slot {
                        is_const: false,
                        slot_id: *slot_id,
                        type_name: self.multiname(type_name.0),
                        value: value.map(|v| self.default_value(v)),
                    },
                    t::TraitKind::Const {
                        slot_id,
                        type_name,
                        value,
                    } => TraitKind::Slot {
                        is_const: true,
                        slot_id: *slot_id,
                        type_name: self.multiname(type_name.0),
                        value: value.map(|v| self.default_value(v)),
                    },
                    t::TraitKind::Method { disp_id, method } => TraitKind::Method {
                        accessor: Accessor::Method,
                        disp_id: *disp_id,
                        method: method.0,
                    },
                    t::TraitKind::Getter { disp_id, method } => TraitKind::Method {
                        accessor: Accessor::Getter,
                        disp_id: *disp_id,
                        method: method.0,
                    },
                    t::TraitKind::Setter { disp_id, method } => TraitKind::Method {
                        accessor: Accessor::Setter,
                        disp_id: *disp_id,
                        method: method.0,
                    },
                    t::TraitKind::Class { slot_id, class } => TraitKind::Class {
                        slot_id: *slot_id,
                        class: class.0,
                    },
                    t::TraitKind::Function { slot_id, function } => TraitKind::Function {
                        slot_id: *slot_id,
                        method: function.0,
                    },
                },
                is_final: tr.is_final,
                is_override: tr.is_override,
                metadata: tr.metadata.iter().map(|m| m.0).collect(),
            })
            .collect()
    }
}

/// The kind name and string index of a namespace.
fn ns_name(ns: t::Namespace) -> (u32, &'static str) {
    match ns {
        t::Namespace::Namespace(s) => (s.0, "Namespace"),
        t::Namespace::Package(s) => (s.0, "Package"),
        t::Namespace::PackageInternal(s) => (s.0, "PackageInternal"),
        t::Namespace::Protected(s) => (s.0, "Protected"),
        t::Namespace::Explicit(s) => (s.0, "Explicit"),
        t::Namespace::StaticProtected(s) => (s.0, "StaticProtected"),
        t::Namespace::Private(s) => (s.0, "Private"),
    }
}

impl Model {
    /// Reads and resolves an ABC file.
    pub fn parse(abc: &[u8]) -> Result<Model, String> {
        let file = swf::avm2::read::Reader::new(abc)
            .read()
            .map_err(|e| format!("cannot read the ABC: {e:?}"))?;
        Ok(Model::from_file(&file))
    }

    /// Resolves a file read by the `swf` crate (an owned, not ranged, read).
    pub fn from_file(file: &t::AbcFile) -> Model {
        let cp = &file.constant_pool;
        let mut seen_private: HashMap<u32, usize> = HashMap::new();
        let namespaces: Vec<String> = cp
            .namespaces
            .iter()
            .map(|ns| {
                let (s, kind) = ns_name(*ns);
                let name = Resolver {
                    cp,
                    namespaces: Vec::new(),
                }
                .string(s);
                if let t::Namespace::Private(_) = ns {
                    // Numbered per name, in pool order.
                    let k = seen_private.entry(s).or_insert(0);
                    *k += 1;
                    if *k > 1 {
                        return format!("Private({name})#{}", *k - 1);
                    }
                }
                format!("{kind}({name})")
            })
            .collect();
        let r = Resolver { cp, namespaces };
        let pools = Pools {
            ints: cp.ints.clone(),
            uints: cp.uints.clone(),
            doubles: cp.doubles.clone(),
            strings: cp.strings.iter().map(quote).collect(),
            namespaces: r.namespaces.clone(),
            ns_sets: (1..=cp.namespace_sets.len() as u32)
                .map(|i| r.ns_set(i))
                .collect(),
            multinames: (1..=cp.multinames.len() as u32)
                .map(|i| r.multiname(i))
                .collect(),
        };
        let methods = file
            .methods
            .iter()
            .map(|m| MethodInfo {
                name: r.string(m.name.0),
                params: m
                    .params
                    .iter()
                    .map(|p| Param {
                        type_name: r.multiname(p.kind.0),
                        name: p.name.map(|n| r.string(n.0)),
                        default: p.default_value.map(|v| r.default_value(v)),
                    })
                    .collect(),
                return_type: r.multiname(m.return_type.0),
                flags: m.flags.bits(),
                body: m.body.map(|b| b.0),
            })
            .collect();
        let metadata = file
            .metadata
            .iter()
            .map(|m| Metadata {
                name: r.string(m.name.0),
                items: m
                    .items
                    .iter()
                    .map(|it| (r.string(it.key.0), r.string(it.value.0)))
                    .collect(),
            })
            .collect();
        let classes = file
            .instances
            .iter()
            .zip(&file.classes)
            .map(|(inst, class)| Class {
                name: r.multiname(inst.name.0),
                short: r.short(inst.name.0),
                super_name: r.multiname(inst.super_name.0),
                is_sealed: inst.is_sealed,
                is_final: inst.is_final,
                is_interface: inst.is_interface,
                protected_ns: inst.protected_namespace.map(|n| r.namespace(n.0)),
                interfaces: inst.interfaces.iter().map(|i| r.multiname(i.0)).collect(),
                iinit: inst.init_method.0,
                itraits: r.traits(inst.traits.owned()),
                cinit: class.init_method.0,
                ctraits: r.traits(class.traits.owned()),
            })
            .collect();
        let scripts = file
            .scripts
            .iter()
            .map(|s| Script {
                init: s.init_method.0,
                traits: r.traits(s.traits.owned()),
            })
            .collect();
        let bodies = file
            .method_bodies
            .iter()
            .map(|b| {
                let exceptions: Vec<Exception> = b
                    .exceptions()
                    .iter()
                    .map(|e| Exception {
                        from: e.from_offset,
                        to: e.to_offset,
                        target: e.target_offset,
                        type_name: r.multiname(e.type_name.0),
                        var_name: r.multiname(e.variable_name.0),
                    })
                    .collect();
                let offsets: Vec<u32> = exceptions
                    .iter()
                    .flat_map(|e| [e.from, e.to, e.target])
                    .collect();
                let code = b.code.owned();
                Body {
                    method: b.method.0,
                    max_stack: b.max_stack,
                    num_locals: b.num_locals,
                    init_scope_depth: b.init_scope_depth,
                    max_scope_depth: b.max_scope_depth,
                    code_len: code.len(),
                    code: disasm::disassemble(code, &offsets),
                    exceptions,
                    traits: r.traits(b.traits()),
                }
            })
            .collect();
        Model {
            minor: file.minor_version,
            major: file.major_version,
            pools,
            methods,
            metadata,
            classes,
            scripts,
            bodies,
        }
    }

    pub fn string(&self, i: u32) -> String {
        if i == 0 {
            return "null".into();
        }
        self.pools
            .strings
            .get(i as usize - 1)
            .cloned()
            .unwrap_or_else(|| format!("<bad string #{i}>"))
    }

    pub fn multiname(&self, i: u32) -> String {
        if i == 0 {
            return "*".into();
        }
        self.pools
            .multinames
            .get(i as usize - 1)
            .cloned()
            .unwrap_or_else(|| format!("<bad multiname #{i}>"))
    }

    pub fn namespace(&self, i: u32) -> String {
        if i == 0 {
            return "*".into();
        }
        self.pools
            .namespaces
            .get(i as usize - 1)
            .cloned()
            .unwrap_or_else(|| format!("<bad namespace #{i}>"))
    }

    /// The text of an operand, as compared by the diff. Method, class and
    /// exception indices stay `m3` / `c3` / `e3` (the diff pairs them);
    /// targets become labels of `code`.
    pub fn arg_text(&self, arg: &Arg, code: &Code) -> String {
        let pool = |i: u32, v: Option<String>, what: &str| {
            v.unwrap_or_else(|| format!("<bad {what} #{i}>"))
        };
        match *arg {
            Arg::Num(n) => n.to_string(),
            Arg::Multiname(i) => self.multiname(i),
            Arg::String(i) => self.string(i),
            Arg::Int(i) => pool(
                i,
                self.pools
                    .ints
                    .get((i as usize).wrapping_sub(1))
                    .map(i32::to_string),
                "int",
            ),
            Arg::Uint(i) => pool(
                i,
                self.pools
                    .uints
                    .get((i as usize).wrapping_sub(1))
                    .map(u32::to_string),
                "uint",
            ),
            Arg::Double(i) => pool(
                i,
                self.pools
                    .doubles
                    .get((i as usize).wrapping_sub(1))
                    .map(|&d| double_text(d)),
                "double",
            ),
            Arg::Namespace(i) => self.namespace(i),
            Arg::Decimal(i) => format!("decimal#{i}"),
            Arg::Method(i) => format!("m{i}"),
            Arg::Class(i) => format!("c{i}"),
            Arg::Exception(i) => format!("e{i}"),
            Arg::Target(t) => match code.label(t) {
                Some(l) => format!("L{l}"),
                None => format!("@{t}"),
            },
        }
    }

    /// One instruction as text: `callproperty QName(...) 1`.
    pub fn insn_text(&self, insn: &Insn, code: &Code) -> String {
        let mut s = insn.mnemonic();
        for a in &insn.args {
            s.push(' ');
            s.push_str(&self.arg_text(a, code));
        }
        s
    }

    /// A human-readable listing of the whole file.
    pub fn dump(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(s, "abc {}.{}", self.major, self.minor);
        let p = &self.pools;
        let _ = writeln!(
            s,
            "pools: {} int, {} uint, {} double, {} string, {} namespace, {} ns_set, {} multiname",
            p.ints.len(),
            p.uints.len(),
            p.doubles.len(),
            p.strings.len(),
            p.namespaces.len(),
            p.ns_sets.len(),
            p.multinames.len()
        );
        for (i, sc) in self.scripts.iter().enumerate() {
            let _ = writeln!(s, "script[{i}] init m{}", sc.init);
            self.dump_traits(&mut s, "  ", &sc.traits);
        }
        for (i, c) in self.classes.iter().enumerate() {
            let mut flags = Vec::new();
            if c.is_sealed {
                flags.push("sealed");
            }
            if c.is_final {
                flags.push("final");
            }
            if c.is_interface {
                flags.push("interface");
            }
            let _ = writeln!(
                s,
                "class[{i}] {} extends {} [{}] iinit m{} cinit m{}",
                c.name,
                c.super_name,
                flags.join(" "),
                c.iinit,
                c.cinit
            );
            if let Some(ns) = &c.protected_ns {
                let _ = writeln!(s, "  protected {ns}");
            }
            for itf in &c.interfaces {
                let _ = writeln!(s, "  implements {itf}");
            }
            let _ = writeln!(s, "  instance traits:");
            self.dump_traits(&mut s, "    ", &c.itraits);
            let _ = writeln!(s, "  class traits:");
            self.dump_traits(&mut s, "    ", &c.ctraits);
        }
        for (i, m) in self.methods.iter().enumerate() {
            let params: Vec<String> = m
                .params
                .iter()
                .map(|p| {
                    let mut t = p.type_name.clone();
                    if let Some(n) = &p.name {
                        t = format!("{n}: {t}");
                    }
                    if let Some(d) = &p.default {
                        t = format!("{t} = {d}");
                    }
                    t
                })
                .collect();
            let _ = writeln!(
                s,
                "method[{i}] {} ({}) : {} flags {:#04x}",
                m.name,
                params.join(", "),
                m.return_type,
                m.flags
            );
            let Some(b) = m.body.and_then(|b| self.bodies.get(b as usize)) else {
                continue;
            };
            let _ = writeln!(
                s,
                "  body max_stack {} locals {} scope {}..{} code {} bytes",
                b.max_stack, b.num_locals, b.init_scope_depth, b.max_scope_depth, b.code_len
            );
            match &b.code {
                Ok(code) => {
                    for insn in &code.insns {
                        let label = code
                            .label(i64::from(insn.offset))
                            .map(|l| format!("L{l}:"))
                            .unwrap_or_default();
                        let _ = writeln!(
                            s,
                            "    {:04x} {label:6} {}",
                            insn.offset,
                            self.insn_text(insn, code)
                        );
                    }
                    if let Some(l) = code.label(b.code_len as i64) {
                        let _ = writeln!(s, "    {:04x} L{l}:", b.code_len);
                    }
                    for e in &b.exceptions {
                        let l = |o: u32| {
                            code.label(i64::from(o))
                                .map_or_else(|| format!("@{o}"), |l| format!("L{l}"))
                        };
                        let _ = writeln!(
                            s,
                            "    try {}..{} -> {} type {} var {}",
                            l(e.from),
                            l(e.to),
                            l(e.target),
                            e.type_name,
                            e.var_name
                        );
                    }
                }
                Err(e) => {
                    let _ = writeln!(s, "    <undecodable: {e}>");
                }
            }
            if !b.traits.is_empty() {
                let _ = writeln!(s, "  activation traits:");
                self.dump_traits(&mut s, "    ", &b.traits);
            }
        }
        for (i, m) in self.metadata.iter().enumerate() {
            let _ = writeln!(s, "metadata[{i}] {}", m.text());
        }
        s
    }

    fn dump_traits(&self, s: &mut String, indent: &str, traits: &[Trait]) {
        for tr in traits {
            let mut line = format!("{indent}{} {}", tr.kind.tag(), tr.name);
            match &tr.kind {
                TraitKind::Slot {
                    slot_id,
                    type_name,
                    value,
                    ..
                } => {
                    let _ = write!(line, " slot_id {slot_id} : {type_name}");
                    if let Some(v) = value {
                        let _ = write!(line, " = {v}");
                    }
                }
                TraitKind::Method {
                    disp_id, method, ..
                } => {
                    let _ = write!(line, " disp_id {disp_id} m{method}");
                }
                TraitKind::Class { slot_id, class } => {
                    let _ = write!(line, " slot_id {slot_id} c{class}");
                }
                TraitKind::Function { slot_id, method } => {
                    let _ = write!(line, " slot_id {slot_id} m{method}");
                }
            }
            if tr.is_final {
                line.push_str(" final");
            }
            if tr.is_override {
                line.push_str(" override");
            }
            for m in &tr.metadata {
                match self.metadata.get(*m as usize) {
                    Some(md) => {
                        let _ = write!(line, " {}", md.text());
                    }
                    None => {
                        let _ = write!(line, " <bad metadata #{m}>");
                    }
                }
            }
            s.push_str(&line);
            s.push('\n');
        }
    }

    /// The slot table of DESIGN.md §6.4: `object, name, kind, slot_id,
    /// disp_id`, one line per trait of every script, class and instance, in
    /// trait order.
    pub fn slots(&self) -> String {
        let mut s = String::new();
        let mut emit = |object: &str, traits: &[Trait]| {
            for tr in traits {
                let (slot, disp) = match &tr.kind {
                    TraitKind::Slot { slot_id, .. }
                    | TraitKind::Class { slot_id, .. }
                    | TraitKind::Function { slot_id, .. } => (slot_id.to_string(), "-".into()),
                    TraitKind::Method { disp_id, .. } => ("-".into(), disp_id.to_string()),
                };
                let _ = writeln!(
                    s,
                    "{object}, {}, {}, {slot}, {disp}",
                    tr.name,
                    tr.kind.tag()
                );
            }
        };
        for (i, sc) in self.scripts.iter().enumerate() {
            emit(&format!("script[{i}]"), &sc.traits);
        }
        for c in &self.classes {
            emit(&format!("{} instance", c.short), &c.itraits);
            emit(&format!("{} class", c.short), &c.ctraits);
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_bytes_injectively() {
        assert_eq!(quote(b"a\"b"), r#""a\"b""#);
        assert_eq!(quote(b"\xff"), r#""\xff""#);
        assert_ne!(quote(b"\xff"), quote("\u{fffd}".as_bytes()));
        assert_eq!(quote("é".as_bytes()), "\"é\"");
    }

    #[test]
    fn doubles_keep_their_bits() {
        assert_eq!(double_text(1.0), "1.0");
        assert_eq!(double_text(-0.0), "-0.0");
        assert_ne!(
            double_text(f64::from_bits(0x7ff8_0000_0000_0001)),
            double_text(f64::NAN)
        );
    }
}
