// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of the name tables of ActionBlockEmitter.java
//!
//! `Builder.Method` calls `cx.getEmitter().GetMethodId(name)` during
//! FlowAnalyzer (DESIGN.md §0.6), so the emitter's name tables live here in
//! `asc_sema`, one [`EmitUnit`] per Java emitter (`Sema::units`). The
//! codegen-side emitter (`asc_codegen`) owns the bytes and borrows its unit.
//!
//! ORDERING: mirrors ActionBlockEmitter.GetMethodId (linear search,
//! 1-based, append order), GetMethodInfo and GetMetadataInfo (first-call
//! order); do not reorder. Owner of the bodies: WP D4.

use crate::idx::{Atom, LookupMap};

/// The name tables of one `ActionBlockEmitter`.
#[derive(Clone, Debug, Default)]
pub struct EmitUnit {
    /// `global_method_names`: disp-id names; id = position + 1 (0 is special).
    pub global_method_names: Vec<Atom>,
    /// `method_infos`: internal method names in method_info order.
    pub method_infos: Vec<Atom>,
    /// `method_infos_map` (lookup only; `$init` is removed and re-added by
    /// `StartMethod`).
    pub method_infos_map: LookupMap<Atom, i32>,
    /// `metadata_infos`.
    pub metadata_infos: Vec<Atom>,
    /// `metadata_infos_map` (lookup only; the next id is its `size()`).
    pub metadata_infos_map: LookupMap<Atom, i32>,
}

/// The outcome of a first-call-order table lookup (`GetMethodInfo`,
/// `GetMetadataInfo`): the caller appends the matching empty entry to
/// `ab.methods` / `ab.metadata` only for [`InfoId::New`].
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum InfoId {
    /// The name was already in the map.
    Existing(i32),
    /// The name was appended; this is its new id.
    New(i32),
}

impl InfoId {
    // java: n/a — the `int` both Java paths return
    pub fn id(self) -> i32 {
        match self {
            InfoId::Existing(id) | InfoId::New(id) => id,
        }
    }
}

impl EmitUnit {
    // java: n/a — field initialisers of ActionBlockEmitter
    pub fn new() -> Self {
        Self::default()
    }

    /// The 1-based disp id of `name`, appending it if new (linear search,
    /// `name.equals`). The Java `Namespaces` argument is unused.
    // java: ActionBlockEmitter.java:1285 GetMethodId(String, Namespaces)
    pub fn get_method_id(&mut self, name: Atom) -> i32 {
        if let Some(i) = self.global_method_names.iter().position(|&n| n == name) {
            return i as i32 + 1; // 0 is special
        }
        self.global_method_names.push(name);
        self.global_method_names.len() as i32
    }

    /// The name for disp id `n` (`None` = Java's "invalid method name"
    /// internal error, reported by the caller, which then uses `""`).
    // java: ActionBlockEmitter.java:1300 GetMethodName(int)
    pub fn get_method_name(&self, n: i32) -> Option<Atom> {
        if n > 0 && n as usize <= self.global_method_names.len() {
            return Some(self.global_method_names[n as usize - 1]);
        }
        None
    }

    /// The name-table half of `GetMethodInfo`: the existing id, or a new id
    /// equal to `method_infos.size()` (not the map size: `StartMethod`
    /// removes `$init` from the map only, so a later `$init` gets a fresh
    /// method_info). The caller (`AbcEmitter::get_method_info`) pushes the
    /// empty `ab.methods` entry and checks the two lists stay in sync.
    // java: ActionBlockEmitter.java:1173 GetMethodInfo(String)
    pub fn lookup_method_info(&mut self, name: Atom) -> InfoId {
        if let Some(&id) = self.method_infos_map.get(&name) {
            return InfoId::Existing(id);
        }
        let id = self.method_infos.len() as i32;
        self.method_infos_map.insert(name, id);
        self.method_infos.push(name);
        InfoId::New(id)
    }

    /// `StartMethod`'s `method_infos_map.remove(name)` for `$init` (a new
    /// script may redefine it). `method_infos` keeps the old entry.
    // java: ActionBlockEmitter.java:936 StartMethod(String, int, int, int, boolean, int) (the `$init` removal, :959)
    pub fn forget_method_info(&mut self, name: Atom) {
        self.method_infos_map.remove(&name);
    }

    /// The name-table half of `GetMetadataInfo` (keyed by the concatenated
    /// metadata key of `addMetadataInfo`): the existing id, or a new id equal
    /// to the map size. The caller pushes the empty `ab.metadata` entry.
    // java: ActionBlockEmitter.java:1193 GetMetadataInfo(String)
    pub fn lookup_metadata_info(&mut self, name: Atom) -> InfoId {
        if let Some(&id) = self.metadata_infos_map.get(&name) {
            return InfoId::Existing(id);
        }
        let id = self.metadata_infos_map.len() as i32;
        self.metadata_infos_map.insert(name, id);
        self.metadata_infos.push(name);
        InfoId::New(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::idx::Interner;

    #[test]
    fn method_ids_are_one_based_and_deduplicated() {
        let mut a = Interner::new();
        let (f, g) = (a.intern("f"), a.intern("g"));
        let mut u = EmitUnit::new();
        assert_eq!(u.get_method_id(f), 1);
        assert_eq!(u.get_method_id(g), 2);
        assert_eq!(u.get_method_id(f), 1);
        assert_eq!(u.global_method_names, [f, g]);
        assert_eq!(u.get_method_name(1), Some(f));
        assert_eq!(u.get_method_name(2), Some(g));
        assert_eq!(u.get_method_name(0), None);
        assert_eq!(u.get_method_name(3), None);
        assert_eq!(u.get_method_name(-1), None);
    }

    #[test]
    fn init_is_re_added_after_forget() {
        let mut a = Interner::new();
        let (init, m) = (a.intern("$init"), a.intern("m"));
        let mut u = EmitUnit::new();
        assert_eq!(u.lookup_method_info(init), InfoId::New(0));
        assert_eq!(u.lookup_method_info(m), InfoId::New(1));
        assert_eq!(u.lookup_method_info(init), InfoId::Existing(0));
        u.forget_method_info(init);
        // The new id is the list size (2), not the map size (1).
        assert_eq!(u.lookup_method_info(init), InfoId::New(2));
        assert_eq!(u.lookup_method_info(init).id(), 2);
        assert_eq!(u.method_infos, [init, m, init]);
    }

    #[test]
    fn metadata_infos_in_first_call_order() {
        let mut a = Interner::new();
        let (x, y) = (a.intern("APIx661"), a.intern("Ruffle"));
        let mut u = EmitUnit::new();
        assert_eq!(u.lookup_metadata_info(x), InfoId::New(0));
        assert_eq!(u.lookup_metadata_info(y), InfoId::New(1));
        assert_eq!(u.lookup_metadata_info(x), InfoId::Existing(0));
        assert_eq!(u.metadata_infos, [x, y]);
    }
}
