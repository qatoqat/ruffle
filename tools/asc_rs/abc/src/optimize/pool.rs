// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ConstantPool.java (ConstantPool, IndexHistory, NSPool/NSSPool/MultiNamePool)
//!
//! Owner: WP A1 (signatures: WP0d; module-internal signatures may be
//! refined by A1/A2). [`IndexHistory`] decides the optimized pool order:
//! entries are numbered on first reference by the Encoder
//! (`getIndex`/`decodeOnDemand`), DESIGN.md §0.5, §2.12.
//!
//! ORDERING: mirrors ConstantPool.IndexHistory.getIndex/decodeOnDemand
//! (first-reference order); do not reorder.
//!
//! Not ported: `getInt` (:200, `Encoder.test` only); `getLong` (:217, `Encoder.test` only); `getDouble` (:232, `Encoder.test` only); `getDecimal` (:247, decimal is unsupported); `getNamespaceName` (:284, `Encoder.test` only); `getNamespaceSet` (:313, `Encoder.test` only); `getNamespaceIndexForQName` (:340, Printer only); `getNamespaceKind` (:364, Printer only); `getQName` (:376, Printer only); `getMultiName` (:420, Printer only); `getGeneralMultiname` (:448, `Encoder.test` only); `get` (:514, Printer/`Encoder.test` only); `createInteger` (:589, Printer/AbcParser only); `createLong` (:594, unused); `createDouble` (:599, unused); `createQName` (:604, unused); `createMultiName` (:609, unused); `writeTo` (:614, use `IndexHistory::write_to`). `ConstantPool.NULL` and the
//! `poolHasDecimal` decimal paths are dropped (decimal is unsupported).

use super::DecodeError;
use super::buffer::{ByteArrayPool, BytecodeBuffer};

/// `IndexHistory.cp_*`: the pool kinds, in Java numbering.
pub mod cp {
    pub const INT: i32 = 0;
    pub const UINT: i32 = 1;
    pub const DOUBLE: i32 = 2;
    pub const DECIMAL: i32 = 3;
    pub const STRING: i32 = 4;
    pub const NS: i32 = 5;
    pub const NSSET: i32 = 6;
    pub const MN: i32 = 7;
}

/// Java `ConstantPool`: the entry offsets of one input ABC's pools (or, for
/// the merged pool, the [`IndexHistory`]).
#[derive(Clone, Debug, Default)]
pub struct ConstantPool {
    /// `poolHasDecimal`
    pub pool_has_decimal: bool,
    /// `history` (only on the merged pool)
    pub history: Option<Box<IndexHistory>>,
    /// `size`
    pub size: i32,
    /// `intpositions`
    pub intpositions: Vec<i32>,
    /// `uintpositions`
    pub uintpositions: Vec<i32>,
    /// `doublepositions`
    pub doublepositions: Vec<i32>,
    /// `decimalpositions`
    pub decimalpositions: Vec<i32>,
    /// `strpositions`
    pub strpositions: Vec<i32>,
    /// `nspositions`
    pub nspositions: Vec<i32>,
    /// `nsspositions`
    pub nsspositions: Vec<i32>,
    /// `mnpositions`
    pub mnpositions: Vec<i32>,
    /// `intEnd`
    pub int_end: i32,
    /// `uintEnd`
    pub uint_end: i32,
    /// `doubleEnd`
    pub double_end: i32,
    /// `decimalEnd`
    pub decimal_end: i32,
    /// `strEnd`
    pub str_end: i32,
    /// `nsEnd`
    pub ns_end: i32,
    /// `nssEnd`
    pub nss_end: i32,
    /// `mnEnd`
    pub mn_end: i32,
}

impl ConstantPool {
    // java: ConstantPool.java:107 merge(ConstantPool[])
    pub fn merge(pools: &[ConstantPool]) -> ConstantPool {
        let _ = pools;
        crate::unported_panic!("ConstantPool.java:107 merge(ConstantPool[])")
    }
    // java: ConstantPool.java:127 ConstantPool(boolean)
    pub fn empty(has_decimal: bool) -> Self {
        let _ = has_decimal;
        crate::unported_panic!("ConstantPool.java:127 ConstantPool(boolean)")
    }
    // java: ConstantPool.java:132 ConstantPool(BytecodeBuffer, boolean)
    pub fn new(r#in: &mut BytecodeBuffer, has_decimal: bool) -> Result<Self, DecodeError> {
        let _ = (r#in, has_decimal);
        crate::unported_panic!("ConstantPool.java:132 ConstantPool(BytecodeBuffer, boolean)")
    }
    // java: ConstantPool.java:139 scan()
    pub fn scan(&mut self) -> Result<(), DecodeError> {
        crate::unported_panic!("ConstantPool.java:139 scan()")
    }
    // java: ConstantPool.java:195 size()
    pub fn size(&self) -> i32 {
        crate::unported_panic!("ConstantPool.java:195 size()")
    }
    // java: ConstantPool.java:262 getString(int)
    pub fn get_string(&self, input: &BytecodeBuffer, index: i32) -> Result<String, DecodeError> {
        let _ = (input, index);
        crate::unported_panic!("ConstantPool.java:262 getString(int)")
    }
}

/// Java `ConstantPool.IndexHistory`: maps (input pool, kind, index) to the
/// output index, assigning output indices on first use. The Java `pools`
/// field (the input `ConstantPool[]`) is passed in by the Encoder where
/// needed; the statistics fields (`total`, `duplicate`, …) are dropped.
#[derive(Clone, Debug, Default)]
pub struct IndexHistory {
    /// `poolSizes`: the global index offset of each input pool
    pub pool_sizes: Vec<i32>,
    /// `map`: global input index → output index (`0` = not yet assigned)
    pub map: Vec<i32>,
    /// `hasDecimal`
    pub has_decimal: bool,
    /// `intP`
    pub int_p: ByteArrayPool<Box<[u8]>>,
    /// `uintP`
    pub uint_p: ByteArrayPool<Box<[u8]>>,
    /// `doubleP`
    pub double_p: ByteArrayPool<Box<[u8]>>,
    /// `stringP`
    pub string_p: ByteArrayPool<Box<[u8]>>,
    /// `nsP` (`NSPool`: Java equality compares kind + decoded name)
    pub ns_p: ByteArrayPool<Box<[u8]>>,
    /// `nssP` (`NSSPool`)
    pub nss_p: ByteArrayPool<Box<[u8]>>,
    /// `mnP` (`MultiNamePool`)
    pub mn_p: ByteArrayPool<Box<[u8]>>,
    /// `in_ns`: re-encoded namespaces (output indices)
    pub in_ns: BytecodeBuffer,
    /// `in_nsset`
    pub in_nsset: BytecodeBuffer,
    /// `in_mn`
    pub in_mn: BytecodeBuffer,
    /// `disableDebuggingInfo` (also blanks private namespace names)
    pub disable_debugging_info: bool,
}

impl IndexHistory {
    // java: ConstantPool.java:632 IndexHistory.IndexHistory(ConstantPool[], boolean)
    pub fn new(pools: &[ConstantPool], pool_has_decimal: bool) -> Self {
        let _ = (pools, pool_has_decimal);
        crate::unported_panic!(
            "ConstantPool.java:632 IndexHistory.IndexHistory(ConstantPool[], boolean)"
        )
    }
    // java: ConstantPool.java:684 IndexHistory.disableDebugging()
    pub fn disable_debugging(&mut self) {
        crate::unported_panic!("ConstantPool.java:684 IndexHistory.disableDebugging()")
    }
    // java: ConstantPool.java:690 IndexHistory.getIndex(int, int, int)
    pub fn get_index(&mut self, pool_index: i32, kind: i32, index: i32) -> i32 {
        let _ = (pool_index, kind, index);
        crate::unported_panic!("ConstantPool.java:690 IndexHistory.getIndex(int, int, int)")
    }
    // java: ConstantPool.java:709 IndexHistory.writeTo(BytecodeBuffer)
    pub fn write_to(&mut self, b: &mut BytecodeBuffer) {
        let _ = b;
        crate::unported_panic!("ConstantPool.java:709 IndexHistory.writeTo(BytecodeBuffer)")
    }
    // java: ConstantPool.java:727 IndexHistory.calculateIndex(int, int, int)
    pub fn calculate_index(&mut self, pool_index: i32, kind: i32, old_index: i32) -> i32 {
        let _ = (pool_index, kind, old_index);
        crate::unported_panic!("ConstantPool.java:727 IndexHistory.calculateIndex(int, int, int)")
    }
    // java: ConstantPool.java:776 IndexHistory.decodeOnDemand(int, int, int, int)
    pub fn decode_on_demand(&mut self, pool_index: i32, kind: i32, j: i32, j2: i32) {
        let _ = (pool_index, kind, j, j2);
        crate::unported_panic!(
            "ConstantPool.java:776 IndexHistory.decodeOnDemand(int, int, int, int)"
        )
    }
}
