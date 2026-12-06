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

impl EmitUnit {
    // java: n/a — field initialisers of ActionBlockEmitter
    pub fn new() -> Self {
        Self::default()
    }

    /// The 1-based disp id of `name`, appending it if new (linear search,
    /// `name.equals`). The Java `Namespaces` argument is unused.
    // java: ActionBlockEmitter.java:1285 GetMethodId(String, Namespaces)
    pub fn get_method_id(&mut self, name: Atom) -> i32 {
        let _ = name;
        asc_abc::unported_panic!("ActionBlockEmitter.java:1285 GetMethodId(String, Namespaces)")
    }

    /// The name for disp id `n` (`None` = Java's "invalid method name"
    /// internal error, reported by the caller).
    // java: ActionBlockEmitter.java:1300 GetMethodName(int)
    pub fn get_method_name(&self, n: i32) -> Option<Atom> {
        let _ = n;
        asc_abc::unported_panic!("ActionBlockEmitter.java:1300 GetMethodName(int)")
    }
}
