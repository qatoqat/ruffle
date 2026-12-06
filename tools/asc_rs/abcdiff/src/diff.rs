// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! The structural ABC diff (DESIGN.md §6.1, step 3) and its verdict.
//!
//! The two sides are called left (`a`; our output in the corpus) and right
//! (`b`; the reference). The walk follows the structure, not the tables:
//! scripts by position, classes by name, and every method through the
//! trait, init or `newfunction` that reaches it, so a method, class or pool
//! that moved gives one ordering finding instead of a cascade. Pool contents
//! are compared as multisets and pool order separately, last.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fmt;

use crate::disasm::{self, Arg, Code, Insn};
use crate::layout;
use crate::model::{Body, Model, Trait, TraitKind, double_text};

/// What a finding is about; the category of the first finding routes a
/// failing item to its owner (DESIGN.md §6.5).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    /// A pool holds the same entries in another order.
    PoolOrder,
    /// A pool holds different entries.
    PoolContents,
    SlotId,
    DispId,
    /// The same traits in another order.
    TraitOrder,
    /// Traits missing or extra, or differing in type, value or flags.
    Traits,
    /// method_info or method_body order.
    MethodOrder,
    /// class/instance order.
    ClassOrder,
    /// A method signature: name, parameters, return type, flags.
    MethodInfo,
    Code,
    /// A code divergence at a coerce/convert instruction.
    Coerce,
    /// max_stack, local count or scope depths.
    MaxStack,
    Exceptions,
    Metadata,
    /// Set by callers that know the divergence comes from `-optimize`
    /// (the diff itself never assigns it).
    Optimizer,
    /// Version, scripts, classes (header, presence), unreferenced methods.
    Structure,
    /// The files differ, but the models agree (or a side does not parse).
    Encoding,
}

impl Category {
    pub const ALL: [Category; 17] = [
        Category::PoolOrder,
        Category::PoolContents,
        Category::SlotId,
        Category::DispId,
        Category::TraitOrder,
        Category::Traits,
        Category::MethodOrder,
        Category::ClassOrder,
        Category::MethodInfo,
        Category::Code,
        Category::Coerce,
        Category::MaxStack,
        Category::Exceptions,
        Category::Metadata,
        Category::Optimizer,
        Category::Structure,
        Category::Encoding,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Category::PoolOrder => "pool_order",
            Category::PoolContents => "pool_contents",
            Category::SlotId => "slot_id",
            Category::DispId => "disp_id",
            Category::TraitOrder => "trait_order",
            Category::Traits => "traits",
            Category::MethodOrder => "method_order",
            Category::ClassOrder => "class_order",
            Category::MethodInfo => "method_info",
            Category::Code => "code",
            Category::Coerce => "coerce",
            Category::MaxStack => "max_stack",
            Category::Exceptions => "exceptions",
            Category::Metadata => "metadata",
            Category::Optimizer => "optimizer",
            Category::Structure => "structure",
            Category::Encoding => "encoding",
        }
    }

    pub fn parse(s: &str) -> Option<Category> {
        Category::ALL.into_iter().find(|c| c.as_str() == s)
    }

    /// The owning work packages (DESIGN.md §6.5).
    pub fn owner(self) -> &'static str {
        match self {
            Category::SlotId | Category::DispId | Category::TraitOrder | Category::Traits => {
                "D2/F*"
            }
            Category::MethodOrder | Category::ClassOrder => "H3/I2",
            Category::MethodInfo => "F4/I2",
            Category::Code => "H*/I3-I4",
            Category::Coerce => "G*/D3",
            Category::MaxStack | Category::Exceptions => "I4",
            Category::Metadata => "E/I2",
            Category::Optimizer => "A2",
            Category::PoolOrder => "I1 (A2 if optimized)",
            Category::PoolContents => "I1/H*",
            Category::Structure => "F5/K",
            Category::Encoding => "I1/L",
        }
    }
}

impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One difference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub category: Category,
    /// Where: `class[flash.display:Sprite].itrait["x" getter].disp_id`.
    pub path: String,
    /// What: `7 ≠ 6` (left ≠ right).
    pub detail: String,
    /// A short grouping key for triage (an opcode pair, a field name).
    pub key: String,
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}: {}", self.category, self.path, self.detail)
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Byte-identical.
    Identical,
    /// Only pool order differs.
    PoolOrderOnly,
    /// This many findings, at least one not about pool order.
    Structural(usize),
}

impl fmt::Display for Verdict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Verdict::Identical => f.write_str("IDENTICAL"),
            Verdict::PoolOrderOnly => f.write_str("POOL_ORDER_ONLY"),
            Verdict::Structural(n) => write!(f, "STRUCTURAL({n})"),
        }
    }
}

/// The first differing byte, named in each side's layout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ByteDiff {
    pub offset: usize,
    pub left: String,
    pub right: String,
}

#[derive(Clone, Debug)]
pub struct Report {
    pub verdict: Verdict,
    pub findings: Vec<Finding>,
    pub first_byte_diff: Option<ByteDiff>,
}

impl Report {
    /// The first divergence.
    pub fn first(&self) -> Option<&Finding> {
        self.findings.first()
    }

    pub fn category(&self) -> Option<Category> {
        self.first().map(|f| f.category)
    }

    /// Findings kept by `--only`: a category name, or a substring of the
    /// path.
    pub fn filtered<'a>(&'a self, only: Option<&'a str>) -> impl Iterator<Item = &'a Finding> {
        self.findings.iter().filter(move |f| match only {
            None => true,
            Some(o) => f.category.as_str() == o || f.path.contains(o),
        })
    }

    /// The text report: verdict, first byte difference, findings (at most
    /// `max`).
    pub fn to_text(&self, max: usize, only: Option<&str>) -> String {
        let mut s = format!("verdict: {}", self.verdict);
        if let Some(c) = self.category() {
            s.push_str(&format!(" (first divergence: {c}, owner {})", c.owner()));
        }
        s.push('\n');
        if let Some(b) = &self.first_byte_diff {
            s.push_str(&format!(
                "first byte difference at {:#x}: left {}, right {}\n",
                b.offset, b.left, b.right
            ));
        }
        let kept: Vec<&Finding> = self.filtered(only).collect();
        for f in kept.iter().take(max) {
            s.push_str(&f.to_string());
            s.push('\n');
        }
        if kept.len() > max {
            s.push_str(&format!("... {} more\n", kept.len() - max));
        }
        s
    }

    /// The report as JSON.
    pub fn to_json(&self, max: usize, only: Option<&str>) -> String {
        let mut s = format!("{{\"verdict\":{}", json_str(&self.verdict.to_string()));
        match self.category() {
            Some(c) => s.push_str(&format!(",\"category\":{}", json_str(c.as_str()))),
            None => s.push_str(",\"category\":null"),
        }
        match &self.first_byte_diff {
            Some(b) => s.push_str(&format!(
                ",\"first_byte_diff\":{{\"offset\":{},\"left\":{},\"right\":{}}}",
                b.offset,
                json_str(&b.left),
                json_str(&b.right)
            )),
            None => s.push_str(",\"first_byte_diff\":null"),
        }
        s.push_str(",\"findings\":[");
        for (i, f) in self.filtered(only).take(max).enumerate() {
            if i > 0 {
                s.push(',');
            }
            s.push_str(&format!(
                "{{\"category\":{},\"path\":{},\"detail\":{},\"key\":{}}}",
                json_str(f.category.as_str()),
                json_str(&f.path),
                json_str(&f.detail),
                json_str(&f.key)
            ));
        }
        s.push_str("]}");
        s
    }
}

/// A JSON string literal.
pub fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Compares two ABC files: bytes first, then the models.
pub fn diff(a: &[u8], b: &[u8]) -> Report {
    let first_byte_diff = layout::first_difference(a, b).map(|(offset, left, right)| ByteDiff {
        offset,
        left,
        right,
    });
    if first_byte_diff.is_none() {
        return Report {
            verdict: Verdict::Identical,
            findings: Vec::new(),
            first_byte_diff,
        };
    }
    let mut findings = match (Model::parse(a), Model::parse(b)) {
        (Ok(ma), Ok(mb)) => diff_models(&ma, &mb),
        (ra, rb) => {
            let mut v = Vec::new();
            for (side, r) in [("left", ra.err()), ("right", rb.err())] {
                if let Some(e) = r {
                    v.push(finding(Category::Encoding, side, e, "unreadable"));
                }
            }
            v
        }
    };
    if findings.is_empty() {
        let where_ = first_byte_diff
            .as_ref()
            .map_or_else(String::new, |d| d.right.clone());
        findings.push(finding(
            Category::Encoding,
            "file",
            format!("the bytes differ (at {where_}) but the models agree"),
            "bytes only",
        ));
    }
    let verdict = if findings.iter().all(|f| f.category == Category::PoolOrder) {
        Verdict::PoolOrderOnly
    } else {
        Verdict::Structural(findings.len())
    };
    Report {
        verdict,
        findings,
        first_byte_diff,
    }
}

fn finding(
    category: Category,
    path: impl Into<String>,
    detail: impl Into<String>,
    key: impl Into<String>,
) -> Finding {
    Finding {
        category,
        path: path.into(),
        detail: detail.into(),
        key: key.into(),
    }
}

/// Compares two models (DESIGN.md §6.1 step 3). Empty: structurally equal,
/// pool order included.
pub fn diff_models(a: &Model, b: &Model) -> Vec<Finding> {
    let mut d = Differ {
        a,
        b,
        findings: Vec::new(),
        methods: Pairing::default(),
        classes: Pairing::default(),
        queue: VecDeque::new(),
    };
    d.run();
    d.findings
}

/// A one-to-one pairing of left and right indices.
#[derive(Default)]
struct Pairing {
    ab: HashMap<u32, u32>,
    ba: HashMap<u32, u32>,
    /// Pairs in discovery order, with their label.
    order: Vec<(u32, u32, String)>,
}

impl Pairing {
    /// Records `(x, y)`; `Err` names the conflicting earlier pair.
    fn pair(&mut self, x: u32, y: u32, label: &str) -> Result<bool, String> {
        match (self.ab.get(&x), self.ba.get(&y)) {
            (Some(&py), _) if py == y => Ok(false),
            (Some(&py), _) => Err(format!("left {x} is already paired with right {py}")),
            (None, Some(&px)) => Err(format!("right {y} is already paired with left {px}")),
            (None, None) => {
                self.ab.insert(x, y);
                self.ba.insert(y, x);
                self.order.push((x, y, label.to_owned()));
                Ok(true)
            }
        }
    }
}

struct Differ<'m> {
    a: &'m Model,
    b: &'m Model,
    findings: Vec<Finding>,
    methods: Pairing,
    classes: Pairing,
    /// Method pairs to compare: (left, right, label).
    queue: VecDeque<(u32, u32, String)>,
}

/// `x ≠ y`.
fn ne(x: impl fmt::Display, y: impl fmt::Display) -> String {
    format!("{x} ≠ {y}")
}

impl Differ<'_> {
    fn push(&mut self, category: Category, path: impl Into<String>, detail: String, key: &str) {
        self.findings.push(finding(category, path, detail, key));
    }

    /// Reports `field` when the two values differ.
    fn field<T: PartialEq + fmt::Display>(
        &mut self,
        category: Category,
        path: &str,
        field: &str,
        x: T,
        y: T,
    ) {
        if x != y {
            self.push(category, format!("{path}.{field}"), ne(x, y), field);
        }
    }

    fn run(&mut self) {
        let (a, b) = (self.a, self.b);
        if (a.major, a.minor) != (b.major, b.minor) {
            self.push(
                Category::Structure,
                "version",
                ne(
                    format!("{}.{}", a.major, a.minor),
                    format!("{}.{}", b.major, b.minor),
                ),
                "version",
            );
        }
        self.pair_classes();
        if a.scripts.len() != b.scripts.len() {
            self.push(
                Category::Structure,
                "scripts",
                ne(a.scripts.len(), b.scripts.len()),
                "script count",
            );
        }
        for (i, (sa, sb)) in a.scripts.iter().zip(&b.scripts).enumerate() {
            self.pair_method(sa.init, sb.init, &format!("script{i}/init"), "scripts");
            self.traits(
                &format!("script[{i}]"),
                &format!("script{i}"),
                &sa.traits,
                &sb.traits,
            );
        }
        let class_pairs: Vec<(u32, u32)> = {
            let mut v: Vec<(u32, u32)> = self.classes.ab.iter().map(|(&x, &y)| (x, y)).collect();
            v.sort_by_key(|&(_, y)| y);
            v
        };
        for (x, y) in class_pairs {
            self.class(x, y);
        }
        self.drain_queue();
        self.leftover_methods();
        self.orders();
        self.metadata_table();
        self.pools();
    }

    /// Pairs classes by name (the k-th class named N on the left with the
    /// k-th on the right).
    fn pair_classes(&mut self) {
        let mut right: BTreeMap<&str, VecDeque<u32>> = BTreeMap::new();
        for (i, c) in self.b.classes.iter().enumerate() {
            right.entry(&c.name).or_default().push_back(i as u32);
        }
        for (i, c) in self.a.classes.iter().enumerate() {
            match right.get_mut(c.name.as_str()).and_then(VecDeque::pop_front) {
                Some(j) => {
                    let _ = self.classes.pair(i as u32, j, &c.short);
                }
                None => self.push(
                    Category::Structure,
                    format!("class[{}]", c.short),
                    "only in left".into(),
                    "class presence",
                ),
            }
        }
        for q in right.into_values() {
            for j in q {
                let c = &self.b.classes[j as usize];
                self.push(
                    Category::Structure,
                    format!("class[{}]", c.short),
                    "only in right".into(),
                    "class presence",
                );
            }
        }
    }

    fn class(&mut self, x: u32, y: u32) {
        let (a, b) = (self.a, self.b);
        let (ca, cb) = (&a.classes[x as usize], &b.classes[y as usize]);
        let path = format!("class[{}]", cb.short);
        let s = Category::Structure;
        self.field(s, &path, "super", &ca.super_name, &cb.super_name);
        self.field(s, &path, "sealed", ca.is_sealed, cb.is_sealed);
        self.field(s, &path, "final", ca.is_final, cb.is_final);
        self.field(s, &path, "interface", ca.is_interface, cb.is_interface);
        let pn = |p: &Option<String>| p.clone().unwrap_or_else(|| "none".into());
        self.field(
            s,
            &path,
            "protected_ns",
            pn(&ca.protected_ns),
            pn(&cb.protected_ns),
        );
        self.field(
            s,
            &path,
            "interfaces",
            ca.interfaces.join(", "),
            cb.interfaces.join(", "),
        );
        self.pair_method(ca.iinit, cb.iinit, &format!("{}/iinit", cb.short), &path);
        self.pair_method(ca.cinit, cb.cinit, &format!("{}/cinit", cb.short), &path);
        self.traits(
            &format!("{path}.itrait"),
            &cb.short,
            &ca.itraits,
            &cb.itraits,
        );
        self.traits(
            &format!("{path}.ctrait"),
            &format!("{}$", cb.short),
            &ca.ctraits,
            &cb.ctraits,
        );
    }

    fn pair_method(&mut self, x: u32, y: u32, label: &str, path: &str) {
        match self.methods.pair(x, y, label) {
            Ok(true) => self.queue.push_back((x, y, label.to_owned())),
            Ok(false) => {}
            Err(e) => self.push(
                Category::Structure,
                path.to_owned(),
                format!("method m{x} ≠ m{y} for {label}: {e}"),
                "method pairing",
            ),
        }
    }

    /// Compares two trait lists. `owner` labels the methods they reach.
    fn traits(&mut self, path: &str, owner: &str, ta: &[Trait], tb: &[Trait]) {
        let key = |t: &Trait| (t.name.clone(), t.kind.tag());
        let pairs: Vec<(usize, usize)> = if ta.iter().map(key).eq(tb.iter().map(key)) {
            (0..ta.len()).map(|i| (i, i)).collect()
        } else {
            let mut right: HashMap<(String, &str), VecDeque<usize>> = HashMap::new();
            for (j, t) in tb.iter().enumerate() {
                right.entry(key(t)).or_default().push_back(j);
            }
            let mut pairs = Vec::new();
            for (i, t) in ta.iter().enumerate() {
                match right.get_mut(&key(t)).and_then(VecDeque::pop_front) {
                    Some(j) => pairs.push((i, j)),
                    None => self.push(
                        Category::Traits,
                        format!("{path}[\"{}\" {}]", t.short, t.kind.tag()),
                        "only in left".into(),
                        "trait presence",
                    ),
                }
            }
            let mut extra: Vec<usize> = right.into_values().flatten().collect();
            extra.sort_unstable();
            for j in extra {
                let t = &tb[j];
                self.push(
                    Category::Traits,
                    format!("{path}[\"{}\" {}]", t.short, t.kind.tag()),
                    "only in right".into(),
                    "trait presence",
                );
            }
            if let Some(w) = pairs.windows(2).find(|w| w[0].1 > w[1].1) {
                let (i, j) = w[1];
                self.push(
                    Category::TraitOrder,
                    path.to_owned(),
                    format!(
                        "\"{}\" {} is trait {i} on the left, {j} on the right",
                        ta[i].short,
                        ta[i].kind.tag()
                    ),
                    "trait order",
                );
            }
            pairs
        };
        for (i, j) in pairs {
            self.trait_pair(path, owner, &ta[i], &tb[j]);
        }
    }

    fn trait_pair(&mut self, path: &str, owner: &str, x: &Trait, y: &Trait) {
        let path = format!("{path}[\"{}\" {}]", y.short, y.kind.tag());
        self.field(Category::Traits, &path, "final", x.is_final, y.is_final);
        self.field(
            Category::Traits,
            &path,
            "override",
            x.is_override,
            y.is_override,
        );
        let md = |m: &Model, t: &Trait| -> String {
            let v: Vec<String> = t
                .metadata
                .iter()
                .map(|&i| {
                    m.metadata
                        .get(i as usize)
                        .map_or_else(|| format!("<bad metadata #{i}>"), |md| md.text())
                })
                .collect();
            v.join(" ")
        };
        let (ma, mb) = (md(self.a, x), md(self.b, y));
        self.field(Category::Metadata, &path, "metadata", ma, mb);
        let label = match y.kind.tag() {
            "getter" => format!("{owner}/get {}", y.short),
            "setter" => format!("{owner}/set {}", y.short),
            _ => format!("{owner}/{}", y.short),
        };
        match (&x.kind, &y.kind) {
            (
                TraitKind::Slot {
                    slot_id: sx,
                    type_name: tx,
                    value: vx,
                    ..
                },
                TraitKind::Slot {
                    slot_id: sy,
                    type_name: ty,
                    value: vy,
                    ..
                },
            ) => {
                self.field(Category::SlotId, &path, "slot_id", sx, sy);
                self.field(Category::Traits, &path, "type", tx, ty);
                let v = |v: &Option<String>| v.clone().unwrap_or_else(|| "none".into());
                self.field(Category::Traits, &path, "value", v(vx), v(vy));
            }
            (
                TraitKind::Method {
                    disp_id: dx,
                    method: mx,
                    ..
                },
                TraitKind::Method {
                    disp_id: dy,
                    method: my,
                    ..
                },
            ) => {
                self.field(Category::DispId, &path, "disp_id", dx, dy);
                self.pair_method(*mx, *my, &label, &path);
            }
            (
                TraitKind::Class {
                    slot_id: sx,
                    class: cx,
                },
                TraitKind::Class {
                    slot_id: sy,
                    class: cy,
                },
            ) => {
                self.field(Category::SlotId, &path, "slot_id", sx, sy);
                if self.classes.ab.get(cx) != Some(cy) {
                    let n = |m: &Model, c: u32| {
                        m.classes
                            .get(c as usize)
                            .map_or_else(|| format!("<bad class #{c}>"), |c| c.short.clone())
                    };
                    self.push(
                        Category::Traits,
                        format!("{path}.class"),
                        ne(n(self.a, *cx), n(self.b, *cy)),
                        "class",
                    );
                }
            }
            (
                TraitKind::Function {
                    slot_id: sx,
                    method: mx,
                },
                TraitKind::Function {
                    slot_id: sy,
                    method: my,
                },
            ) => {
                self.field(Category::SlotId, &path, "slot_id", sx, sy);
                self.pair_method(*mx, *my, &label, &path);
            }
            // Traits are paired by (name, kind tag), so the kinds agree.
            _ => unreachable!("abcdiff: traits paired across kinds"),
        }
    }

    fn drain_queue(&mut self) {
        while let Some((x, y, label)) = self.queue.pop_front() {
            self.method(x, y, &label);
        }
    }

    fn method(&mut self, x: u32, y: u32, label: &str) {
        let path = format!("method[{label}]");
        let (a, b) = (self.a, self.b);
        let (Some(ma), Some(mb)) = (a.methods.get(x as usize), b.methods.get(y as usize)) else {
            self.push(
                Category::Structure,
                path,
                format!("bad method index: m{x} / m{y}"),
                "bad index",
            );
            return;
        };
        let c = Category::MethodInfo;
        self.field(c, &path, "name", &ma.name, &mb.name);
        self.field(c, &path, "return_type", &ma.return_type, &mb.return_type);
        self.field(
            c,
            &path,
            "flags",
            format!("{:#04x}", ma.flags),
            format!("{:#04x}", mb.flags),
        );
        self.field(c, &path, "param_count", ma.params.len(), mb.params.len());
        for (i, (pa, pb)) in ma.params.iter().zip(&mb.params).enumerate() {
            let p = format!("{path}.param[{i}]");
            self.field(c, &p, "type", &pa.type_name, &pb.type_name);
            let o = |s: &Option<String>| s.clone().unwrap_or_else(|| "none".into());
            self.field(c, &p, "name", o(&pa.name), o(&pb.name));
            self.field(c, &p, "default", o(&pa.default), o(&pb.default));
        }
        fn body(m: &Model, b: Option<u32>) -> Option<&Body> {
            b.and_then(|b| m.bodies.get(b as usize))
        }
        match (body(a, ma.body), body(b, mb.body)) {
            (Some(ba), Some(bb)) => self.body(label, ba, bb),
            (None, None) => {}
            (ba, bb) => self.push(
                c,
                format!("{path}.body"),
                ne(
                    if ba.is_some() { "body" } else { "no body" },
                    if bb.is_some() { "body" } else { "no body" },
                ),
                "body presence",
            ),
        }
    }

    fn body(&mut self, label: &str, ba: &Body, bb: &Body) {
        let path = format!("body[{label}]");
        let ms = Category::MaxStack;
        self.field(ms, &path, "max_stack", ba.max_stack, bb.max_stack);
        self.field(ms, &path, "local_count", ba.num_locals, bb.num_locals);
        self.field(
            ms,
            &path,
            "init_scope_depth",
            ba.init_scope_depth,
            bb.init_scope_depth,
        );
        self.field(
            ms,
            &path,
            "max_scope_depth",
            ba.max_scope_depth,
            bb.max_scope_depth,
        );
        match (&ba.code, &bb.code) {
            (Ok(ca), Ok(cb)) => {
                self.code(&path, label, ca, cb);
                self.exceptions(&path, ba, ca, bb, cb);
            }
            (ra, rb) => {
                let e = |r: &Result<Code, disasm::DisasmError>| match r {
                    Ok(_) => "ok".to_owned(),
                    Err(e) => format!("undecodable ({e})"),
                };
                self.push(
                    Category::Code,
                    format!("{path}.code"),
                    ne(e(ra), e(rb)),
                    "undecodable",
                );
            }
        }
        self.traits(&format!("{path}.trait"), label, &ba.traits, &bb.traits);
    }

    /// An instruction as compared: method operands are paired separately,
    /// class operands are compared by class name.
    fn insn_key(m: &Model, insn: &Insn, code: &Code) -> String {
        let mut s = insn.mnemonic();
        for a in &insn.args {
            s.push(' ');
            match *a {
                Arg::Method(_) => s.push_str("<fn>"),
                Arg::Class(c) => s.push_str(
                    &m.classes
                        .get(c as usize)
                        .map_or_else(|| format!("<bad class #{c}>"), |c| c.name.clone()),
                ),
                ref a => s.push_str(&m.arg_text(a, code)),
            }
        }
        s
    }

    fn code(&mut self, path: &str, label: &str, ca: &Code, cb: &Code) {
        let ka: Vec<String> = ca
            .insns
            .iter()
            .map(|i| Self::insn_key(self.a, i, ca))
            .collect();
        let kb: Vec<String> = cb
            .insns
            .iter()
            .map(|i| Self::insn_key(self.b, i, cb))
            .collect();
        if let Some(i) = (0..ka.len().max(kb.len())).find(|&i| ka.get(i) != kb.get(i)) {
            let (ia, ib) = (ca.insns.get(i), cb.insns.get(i));
            let text = |k: Option<&String>, insn: Option<&Insn>| match (k, insn) {
                (Some(k), Some(insn)) => format!("{:#06x} {k}", insn.offset),
                _ => "(end)".to_owned(),
            };
            let mn = |insn: Option<&Insn>| insn.map_or_else(|| "end".to_owned(), Insn::mnemonic);
            let coerce = ia.is_some_and(|i| disasm::is_coercion(i.opcode))
                || ib.is_some_and(|i| disasm::is_coercion(i.opcode));
            let key = if mn(ia) == mn(ib) {
                format!("{} operands", mn(ia))
            } else {
                ne(mn(ia), mn(ib))
            };
            self.push(
                if coerce {
                    Category::Coerce
                } else {
                    Category::Code
                },
                format!("{path}.code[{i}]"),
                ne(text(ka.get(i), ia), text(kb.get(i), ib)),
                &key,
            );
        }
        // Closures and static calls, paired by occurrence.
        let fns = |c: &Code| -> Vec<u32> {
            c.insns
                .iter()
                .flat_map(|i| &i.args)
                .filter_map(|a| match *a {
                    Arg::Method(m) => Some(m),
                    _ => None,
                })
                .collect()
        };
        for (k, (x, y)) in fns(ca).into_iter().zip(fns(cb)).enumerate() {
            self.pair_method(x, y, &format!("{label}/fn{k}"), path);
        }
    }

    fn exceptions(&mut self, path: &str, ba: &Body, ca: &Code, bb: &Body, cb: &Code) {
        let c = Category::Exceptions;
        self.field(
            c,
            path,
            "exception_count",
            ba.exceptions.len(),
            bb.exceptions.len(),
        );
        for (i, (ea, eb)) in ba.exceptions.iter().zip(&bb.exceptions).enumerate() {
            let p = format!("{path}.exception[{i}]");
            let l = |code: &Code, o: u32| {
                code.label(i64::from(o))
                    .map_or_else(|| format!("@{o}"), |l| format!("L{l}"))
            };
            self.field(c, &p, "from", l(ca, ea.from), l(cb, eb.from));
            self.field(c, &p, "to", l(ca, ea.to), l(cb, eb.to));
            self.field(c, &p, "target", l(ca, ea.target), l(cb, eb.target));
            self.field(c, &p, "type", &ea.type_name, &eb.type_name);
            self.field(c, &p, "var", &ea.var_name, &eb.var_name);
        }
    }

    /// Methods no trait, init or code reaches: paired in index order.
    fn leftover_methods(&mut self) {
        let free = |m: &Model, p: &HashMap<u32, u32>| -> Vec<u32> {
            (0..m.methods.len() as u32)
                .filter(|i| !p.contains_key(i))
                .collect()
        };
        let fa = free(self.a, &self.methods.ab);
        let fb = free(self.b, &self.methods.ba);
        for (&x, &y) in fa.iter().zip(&fb) {
            self.pair_method(x, y, &format!("unreferenced m{y}"), "methods");
        }
        for &x in fa.iter().skip(fb.len()) {
            self.push(
                Category::Structure,
                format!("method[m{x}]"),
                "unreferenced, only in left".into(),
                "method presence",
            );
        }
        for &y in fb.iter().skip(fa.len()) {
            self.push(
                Category::Structure,
                format!("method[m{y}]"),
                "unreferenced, only in right".into(),
                "method presence",
            );
        }
        self.drain_queue();
    }

    /// Class, method_info and method_body order, one finding each.
    fn orders(&mut self) {
        let first_moved = |p: &Pairing| {
            let mut v: Vec<&(u32, u32, String)> = p.order.iter().collect();
            v.sort_by_key(|&&(_, y, _)| y);
            v.into_iter().find(|&&(x, y, _)| x != y).cloned()
        };
        if let Some((x, y, label)) = first_moved(&self.classes) {
            self.push(
                Category::ClassOrder,
                "classes",
                format!("class {label} is class[{x}] on the left, class[{y}] on the right"),
                "class order",
            );
        }
        if let Some((x, y, label)) = first_moved(&self.methods) {
            self.push(
                Category::MethodOrder,
                "methods",
                format!("{label} is m{x} on the left, m{y} on the right"),
                "method order",
            );
        }
        // Body order, through the method pairing.
        let ab: Vec<Option<u32>> = self
            .a
            .bodies
            .iter()
            .map(|b| self.methods.ab.get(&b.method).copied())
            .collect();
        let bb: Vec<Option<u32>> = self.b.bodies.iter().map(|b| Some(b.method)).collect();
        if ab.len() == bb.len()
            && let Some(i) = (0..ab.len()).find(|&i| ab[i] != bb[i])
        {
            let m = |x: Option<u32>| x.map_or_else(|| "?".to_owned(), |x| format!("m{x}"));
            self.push(
                Category::MethodOrder,
                format!("bodies[{i}]"),
                format!(
                    "the left body is for (right) {}, the right body for {}",
                    m(ab[i]),
                    m(bb[i])
                ),
                "body order",
            );
        }
    }

    fn metadata_table(&mut self) {
        let ta: Vec<String> = self.a.metadata.iter().map(|m| m.text()).collect();
        let tb: Vec<String> = self.b.metadata.iter().map(|m| m.text()).collect();
        self.multiset("metadata", Category::Metadata, Category::Metadata, &ta, &tb);
    }

    fn pools(&mut self) {
        let (pa, pb) = (&self.a.pools, &self.b.pools);
        let s = |v: &[i32]| v.iter().map(i32::to_string).collect::<Vec<_>>();
        let u = |v: &[u32]| v.iter().map(u32::to_string).collect::<Vec<_>>();
        let d = |v: &[f64]| v.iter().map(|&x| double_text(x)).collect::<Vec<_>>();
        let pools = [
            ("cpool.int", s(&pa.ints), s(&pb.ints)),
            ("cpool.uint", u(&pa.uints), u(&pb.uints)),
            ("cpool.double", d(&pa.doubles), d(&pb.doubles)),
            ("cpool.string", pa.strings.clone(), pb.strings.clone()),
            (
                "cpool.namespace",
                pa.namespaces.clone(),
                pb.namespaces.clone(),
            ),
            ("cpool.ns_set", pa.ns_sets.clone(), pb.ns_sets.clone()),
            (
                "cpool.multiname",
                pa.multinames.clone(),
                pb.multinames.clone(),
            ),
        ];
        for (name, x, y) in pools {
            self.multiset(name, Category::PoolContents, Category::PoolOrder, &x, &y);
        }
    }

    /// Compares two lists as multisets (`contents`), then by order
    /// (`order`), the latter only when the contents agree. Pool entries are
    /// numbered from 1, other tables from 0.
    fn multiset(
        &mut self,
        name: &str,
        contents: Category,
        order: Category,
        x: &[String],
        y: &[String],
    ) {
        let mut count: BTreeMap<&str, i64> = BTreeMap::new();
        for s in x {
            *count.entry(s).or_default() += 1;
        }
        for s in y {
            *count.entry(s).or_default() -= 1;
        }
        let show = |pred: fn(i64) -> bool| {
            let v: Vec<&str> = count
                .iter()
                .filter(|&(_, &n)| pred(n))
                .map(|(&s, _)| s)
                .collect();
            let mut t = v.iter().take(5).copied().collect::<Vec<_>>().join(", ");
            if v.len() > 5 {
                t.push_str(&format!(", ... ({} in all)", v.len()));
            }
            t
        };
        let only_x = show(|n| n > 0);
        let only_y = show(|n| n < 0);
        if !only_x.is_empty() || !only_y.is_empty() {
            let mut detail = String::new();
            if !only_x.is_empty() {
                detail.push_str(&format!("only in left: {only_x}"));
            }
            if !only_y.is_empty() {
                if !detail.is_empty() {
                    detail.push_str("; ");
                }
                detail.push_str(&format!("only in right: {only_y}"));
            }
            self.push(contents, name.to_owned(), detail, name);
            return;
        }
        if let Some(i) = (0..x.len()).find(|&i| x[i] != y[i]) {
            let n = if name.starts_with("cpool") { i + 1 } else { i };
            self.push(
                order,
                format!("{name}[{n}]"),
                format!("order differs: {}", ne(&x[i], &y[i])),
                &format!("{name} order"),
            );
        }
    }
}
