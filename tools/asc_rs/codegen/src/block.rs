// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ActionBlockEmitter.java (inner class ActionBlock) and the pool keys of ByteCodeFactory.java
//!
//! Owner: WP I1 (signatures: WP0d). [`ActionBlock`] holds everything one
//! emitter writes: the constant pools, the info tables and the current
//! method's code.
//!
//! Every Java pool is a `HashMap<ByteList,Integer>` plus an insertion list
//! with "existing index + 1, else append" ([`Pool::add`] = `IndexSet::insert_full`,
//! DESIGN.md §0.4, §2.11). Java keys are the encoded bytes; the Rust keys are
//! typed ([`NsKey`], [`MnKey`], `u64` double bits, …) and give the same
//! deduplication as long as the encoding is injective (DESIGN.md §4, "Pool
//! keys"); the owner checks that per variant. Doubles are keyed by their bits
//! **after** `ByteCodeFactory.Double`'s NaN canonicalisation (PORTING.md §3.3).
//!
//! ORDERING: mirrors ActionBlockEmitter.ActionBlock.add*Constant (first-add
//! order, 1-based indices); do not reorder.

use std::hash::Hash;

use indexmap::IndexSet;

use asc_sema::Cx;

use crate::emitter::{MAJOR, MINOR, MINOR_WITH_DECIMAL};

/// A deduplicating, insertion-ordered constant table with 1-based indices.
#[derive(Clone, Debug)]
pub struct Pool<K>(IndexSet<K>);

impl<K> Default for Pool<K> {
    // java: n/a — empty pool
    fn default() -> Self {
        Pool(IndexSet::new())
    }
}

impl<K: Hash + Eq> Pool<K> {
    // java: n/a — empty pool
    pub fn new() -> Self {
        Self::default()
    }

    /// The 1-based index of `k`, appending it if new.
    // java: ActionBlockEmitter.java:187 ActionBlock.addUtf8Constant(ByteList) + :165 addBody, :214, :241, :268, :295, :322, :349, :376
    pub fn add(&mut self, k: K) -> u32 {
        let (i, _) = self.0.insert_full(k);
        i as u32 + 1
    }

    /// The 1-based index of `k`, if present.
    // java: n/a — `map.get(bytes) + 1`
    pub fn index_of(&self, k: &K) -> Option<u32> {
        self.0.get_index_of(k).map(|i| i as u32 + 1)
    }

    /// Number of entries (Java `pool.size()`).
    // java: n/a — `pool.size()`
    pub fn len(&self) -> usize {
        self.0.len()
    }

    // java: n/a — `pool.isEmpty()`
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The entries in index order.
    // java: n/a — iterating the Java pool list
    pub fn iter(&self) -> indexmap::set::Iter<'_, K> {
        self.0.iter()
    }
}

/// A namespace constant: `ByteCodeFactory.Constant{,Private,Package,Internal,
/// Protected,StaticProtected}Namespace(uri_index)` = kind byte + name index.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub struct NsKey {
    /// `CONSTANT_*Namespace` / `CONSTANT_PackageInternalNs` /
    /// `CONSTANT_StaticProtectedNs` (`asc_abc::consts`).
    pub kind: u8,
    /// The utf8 pool index of the URI.
    pub name: u32,
}

/// A multiname constant (`ByteCodeFactory.Constant*Name*`). `attr` selects
/// the `…A` kind.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum MnKey {
    /// `ConstantQualifiedName(name_index, ns_index, is_attr)`: `CONSTANT_Qname(A)`
    QName { name: u32, ns: u32, attr: bool },
    /// `ConstantMultiname(name_index, nss_index, is_attr)`: `CONSTANT_Multiname(A)`
    Multiname { name: u32, nss: u32, attr: bool },
    /// `ConstantRuntimeQualifiedName(name_index, is_attr)`: `CONSTANT_RTQname(A)`
    RtqName { name: u32, attr: bool },
    /// `ConstantRuntimeQualifiedLate(is_attr)`: `CONSTANT_RTQnameL(A)`
    RtqNameL { attr: bool },
    /// `ConstantMultinameLate(nss_index, is_attr)`: `CONSTANT_MultinameL(A)`
    MultinameL { nss: u32, attr: bool },
    /// `ConstantTypeName(name_index, types)`: `CONSTANT_TypeName`
    TypeName { base: u32, params: Box<[u32]> },
}

/// The constant pools of one ABC (`constant_*_map` + `constant_*_pool`).
#[derive(Clone, Debug, Default)]
pub struct ConstPools {
    /// `constant_utf8_*`: keys are the `getBytes("UTF8")` bytes (`jvm::utf8_java`).
    pub utf8: Pool<Box<[u8]>>,
    /// `constant_mn_*`
    pub mn: Pool<MnKey>,
    /// `constant_nss_*`: the namespace indices in set order (ascending).
    pub nss: Pool<Box<[u32]>>,
    /// `constant_ns_*`
    pub ns: Pool<NsKey>,
    /// `constant_double_*`: `f64` bits after NaN canonicalisation.
    pub double: Pool<u64>,
    /// `constant_uint_*`: the low 32 bits of the `uintValue()`. Java keys
    /// on `Int(bytes, long)`; every `uintValue()` asc produces is either in
    /// `0..2^28` (short form) or has its low 32 bits ≥ 2^28 (5-byte form,
    /// which holds only the low 32 bits), so the key is injective.
    pub uint: Pool<u32>,
    /// `constant_int_*`
    pub int: Pool<i32>,
    /// `constant_decimal_*`: decimal is unsupported; stays empty.
    pub decimal: Pool<Box<[u8]>>,
}

/// Java `ActionBlockEmitter.ActionBlock`.
///
/// The `*_count` fields are kept: Java maintains them separately from the
/// list sizes. `show_bytecode` (listing) is dropped.
#[derive(Clone, Debug)]
pub struct ActionBlock {
    /// `minor_version`
    pub minor_version: i32,
    /// `major_version`
    pub major_version: i32,
    /// `vars_count`
    pub vars_count: i32,
    /// `vars`
    pub vars: Vec<Vec<u8>>,
    /// `methods_count`
    pub methods_count: i32,
    /// `methods`: encoded method_infos.
    pub methods: Vec<Vec<u8>>,
    /// `metadata_count`
    pub metadata_count: i32,
    /// `metadata`
    pub metadata: Vec<Vec<u8>>,
    /// `bodies_count`
    pub bodies_count: i32,
    /// `bodies` + `bodies_map`: byte-identical bodies are shared (`addBody`).
    pub bodies: Pool<Box<[u8]>>,
    /// `dispids_count`
    pub dispids_count: i32,
    /// `dispids`
    pub dispids: Vec<Vec<u8>>,
    /// `classes_count`
    pub classes_count: i32,
    /// `classes`
    pub classes: Vec<Vec<u8>>,
    /// `instances`
    pub instances: Vec<Vec<u8>>,
    /// `interfaces_count`
    pub interfaces_count: i32,
    /// `interfaces`
    pub interfaces: Vec<Vec<u8>>,
    /// `scripts_count`
    pub scripts_count: i32,
    /// `scripts`
    pub scripts: Vec<Vec<u8>>,
    /// `main_index`
    pub main_index: i32,
    /// The eight `constant_*` pools.
    pub pools: ConstPools,
    /// `exception_count`
    pub exception_count: i32,
    /// `exception_table` ("not currently being used")
    pub exception_table: Vec<u8>,
    /// `code`: the current method's code (Java `null` before the first
    /// `StartMethod` = empty).
    pub code: Vec<u8>,
}

impl ActionBlock {
    /// `minor_version` is `MINORwithDECIMAL` with `es4_numerics`, else `MINOR`.
    // java: ActionBlockEmitter.java:133 ActionBlock(boolean)
    pub fn new(cx: &Cx) -> Self {
        ActionBlock {
            minor_version: if cx.sema.statics.es4_numerics {
                MINOR_WITH_DECIMAL
            } else {
                MINOR
            },
            major_version: MAJOR,
            vars_count: 0,
            vars: Vec::new(),
            methods_count: 0,
            methods: Vec::new(),
            metadata_count: 0,
            metadata: Vec::new(),
            bodies_count: 0,
            bodies: Pool::new(),
            dispids_count: 0,
            dispids: Vec::new(),
            classes_count: 0,
            classes: Vec::new(),
            instances: Vec::new(),
            interfaces_count: 0,
            interfaces: Vec::new(),
            scripts_count: 0,
            scripts: Vec::new(),
            main_index: 0,
            pools: ConstPools::default(),
            exception_count: 0,
            exception_table: Vec::new(),
            code: Vec::new(),
        }
    }

    /// Index (1-based) of `bytes` in `table` by linear content search,
    /// appending if absent. Java's callers often pass an element that is
    /// already in `table` (`InstanceInfo(ab.instances.at(i), …)` appends to it
    /// in place) and get its index back; callers port that aliasing as
    /// "encode into `table[i]`, then call with a copy".
    // java: ActionBlockEmitter.java:407 ActionBlock.addBytesToTable(ObjectList<ByteList>, ByteList)
    pub fn add_bytes_to_table(table: &mut Vec<Vec<u8>>, bytes: Vec<u8>) -> i32 {
        // See if these bytes are already in the table (first match wins).
        if let Some(idx) = table.iter().position(|list| *list == bytes) {
            return idx as i32 + 1;
        }
        table.push(bytes);
        table.len() as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pool_indices_are_one_based_and_deduplicated() {
        let mut p = Pool::new();
        assert_eq!(p.add(MnKey::RtqNameL { attr: false }), 1);
        assert_eq!(p.add(MnKey::RtqNameL { attr: true }), 2);
        assert_eq!(p.add(MnKey::RtqNameL { attr: false }), 1);
        assert_eq!(p.index_of(&MnKey::RtqNameL { attr: true }), Some(2));
        assert_eq!(p.len(), 2);
    }

    #[test]
    fn add_bytes_to_table_finds_the_first_equal_entry() {
        let mut t = vec![vec![1, 2], vec![3]];
        assert_eq!(ActionBlock::add_bytes_to_table(&mut t, vec![3]), 2);
        assert_eq!(ActionBlock::add_bytes_to_table(&mut t, vec![4]), 3);
        // Java's aliasing idiom: encode into `t[i]` in place, then search
        // with a copy; an earlier equal entry wins and nothing is appended.
        t[2] = vec![1, 2];
        let copy = t[2].clone();
        assert_eq!(ActionBlock::add_bytes_to_table(&mut t, copy), 1);
        assert_eq!(t.len(), 3);
    }
}
