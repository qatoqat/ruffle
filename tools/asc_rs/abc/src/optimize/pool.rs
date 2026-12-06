// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ConstantPool.java (ConstantPool, IndexHistory, NSPool/NSSPool/MultiNamePool) and the constant scans of Scanner.java
//!
//! Owner: WP A1. [`IndexHistory`] decides the optimized pool order: entries
//! are numbered on first reference by the Encoder (`getIndex` →
//! `decodeOnDemand`), DESIGN.md §0.5, §2.12.
//!
//! ORDERING: mirrors ConstantPool.IndexHistory.getIndex/decodeOnDemand
//! (first-reference order); do not reorder.
//!
//! Java's `ConstantPool` shares the decoder's `BytecodeBuffer`; the Rust one
//! keeps a copy ([`ConstantPool::input`]). Every Java access seeks back to
//! where it started, so a copy is equivalent. `IndexHistory` likewise keeps
//! copies of the input pools (Java `pools`), so `get_index` keeps its Java
//! signature.
//!
//! Not ported: `getInt` (:200, `Encoder.test` only); `getLong` (:217, `Encoder.test` only); `getDouble` (:232, `Encoder.test` only); `getDecimal` (:247, decimal values are unsupported; decimal *pool entries* are copied like any other); `getNamespaceName` (:284, `Encoder.test` only); `getNamespaceSet` (:313, `Encoder.test` only); `getNamespaceIndexForQName` (:340, Printer only); `getNamespaceKind` (:364, Printer only); `getQName` (:376, Printer only); `getMultiName` (:420, Printer only); `getGeneralMultiname` (:448, `Encoder.test` only); `get` (:514, Printer/`Encoder.test` only); `createInteger` (:589, Printer/AbcParser only); `createLong` (:594, unused); `createDouble` (:599, unused); `createQName` (:604, unused); `createMultiName` (:609, unused); `writeTo` (:614, use `IndexHistory::write_to`); `ConstantPool.NULL`; the `IndexHistory` statistics (`total`, `duplicate`, …, never read).

use super::DecodeError;
use super::buffer::{ByteArrayPool, BytecodeBuffer};
use crate::bytes::Reader;
use crate::consts::{
    CONSTANT_EXPLICITNAMESPACE, CONSTANT_MULTINAME, CONSTANT_MULTINAMEA, CONSTANT_MULTINAMEL,
    CONSTANT_MULTINAMELA, CONSTANT_NAMESPACE, CONSTANT_PACKAGEINTERNALNS,
    CONSTANT_PACKAGENAMESPACE, CONSTANT_PRIVATENAMESPACE, CONSTANT_PROTECTEDNAMESPACE,
    CONSTANT_QNAME, CONSTANT_QNAMEA, CONSTANT_RTQNAME, CONSTANT_RTQNAMEA, CONSTANT_RTQNAMEL,
    CONSTANT_RTQNAMELA, CONSTANT_STATICPROTECTEDNS, CONSTANT_TYPENAME,
};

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
/// the merged pool, the [`IndexHistory`]). Each `*positions` array has one
/// slot per pool index (slot 0 unused, as the ABC count includes it), or is
/// empty for an empty pool.
#[derive(Clone, Debug, Default)]
pub struct ConstantPool {
    /// `in`: a copy of the input ABC (the merged pool's own `in` is never
    /// read; the Encoder writes the merged pool through
    /// [`IndexHistory::write_to`]).
    pub input: BytecodeBuffer,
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

/// `(length == 0) ? 0 : (length - 1)`: the entry count of a positions array.
// java: n/a — the expression ConstantPool.scan and IndexHistory.calculateIndex repeat per kind
fn entries(positions: &[i32]) -> i32 {
    (positions.len() as i32 - 1).max(0)
}

impl ConstantPool {
    /// The merged pool of the Encoder: empty, with an [`IndexHistory`] over
    /// `pools`.
    // java: ConstantPool.java:107 merge(ConstantPool[])
    pub fn merge(pools: &[ConstantPool]) -> ConstantPool {
        let mut preferred_size = 0i32;
        let mut has_decimal = false;
        for pool in pools {
            if !pool.decimalpositions.is_empty() {
                has_decimal = true;
            }
            preferred_size = preferred_size.wrapping_add(pool.mn_end);
        }
        let mut new_pool = ConstantPool::empty(has_decimal);
        new_pool.input = BytecodeBuffer::with_capacity(preferred_size);
        new_pool.history = Some(Box::new(IndexHistory::new(pools, has_decimal)));
        new_pool
    }

    // java: ConstantPool.java:127 ConstantPool(boolean)
    pub fn empty(has_decimal: bool) -> Self {
        ConstantPool {
            pool_has_decimal: has_decimal,
            ..ConstantPool::default()
        }
    }

    /// Scans the constant pool at `in`'s position and leaves `in` after it.
    // java: ConstantPool.java:132 ConstantPool(BytecodeBuffer, boolean)
    pub fn new(r#in: &mut BytecodeBuffer, has_decimal: bool) -> Result<Self, DecodeError> {
        let mut pool = ConstantPool {
            input: r#in.clone(),
            ..ConstantPool::empty(has_decimal)
        };
        pool.scan()?;
        r#in.seek(pool.input.pos);
        Ok(pool)
    }

    // java: ConstantPool.java:139 scan()
    pub fn scan(&mut self) -> Result<(), DecodeError> {
        let r#in = &mut self.input;
        self.intpositions = scan_int_constants(r#in)?;
        self.int_end = r#in.pos;
        self.uintpositions = scan_uint_constants(r#in)?;
        self.uint_end = r#in.pos;
        self.doublepositions = scan_double_constants(r#in)?;
        self.double_end = r#in.pos;
        if self.pool_has_decimal {
            self.decimalpositions = scan_decimal_constants(r#in)?;
        } else {
            self.decimalpositions = Vec::new();
        }
        self.decimal_end = r#in.pos;
        self.strpositions = scan_str_constants(r#in)?;
        self.str_end = r#in.pos;
        self.nspositions = scan_ns_constants(r#in)?;
        self.ns_end = r#in.pos;
        self.nsspositions = scan_ns_set_constants(r#in)?;
        self.nss_end = r#in.pos;
        self.mnpositions = scan_multiname_constants(r#in)?;
        self.mn_end = r#in.pos;

        self.size = entries(&self.intpositions)
            + entries(&self.uintpositions)
            + entries(&self.doublepositions)
            + entries(&self.decimalpositions)
            + entries(&self.strpositions)
            + entries(&self.nspositions)
            + entries(&self.nsspositions)
            + entries(&self.mnpositions);
        Ok(())
    }

    // java: ConstantPool.java:195 size()
    pub fn size(&self) -> i32 {
        self.size
    }

    /// The string at `index` (`None` for index 0, Java `null`). `input` is
    /// this pool's buffer (Java `in`; the Encoder passes its copy).
    // java: ConstantPool.java:262 getString(int)
    pub fn get_string(
        &self,
        input: &BytecodeBuffer,
        index: i32,
    ) -> Result<Option<String>, DecodeError> {
        if index == 0 {
            return Ok(None);
        }
        let pos = position(&self.strpositions, index)?;
        let mut r = Reader::at(&input.bytecodes, pos)?;
        let length = r.read_u32()?;
        let length = usize::try_from(length)
            .map_err(|_| DecodeError::new(format!("negative string length {length}")))?;
        // `new String(…, "UTF8")` never returns null, so the Java
        // "problem reading UTF-8 encoded strings" error cannot happen.
        r.read_string(length).map(Some)
    }
}

/// `positions[index]`, or the error where Java throws
/// `ArrayIndexOutOfBoundsException`.
// java: n/a — bounds-checked array access
fn position(positions: &[i32], index: i32) -> Result<i32, DecodeError> {
    usize::try_from(index)
        .ok()
        .and_then(|i| positions.get(i).copied())
        .ok_or_else(|| DecodeError::new(format!("constant pool index {index} out of range")))
}

/// `new int[size]` for a count read from the ABC (Java throws
/// `NegativeArraySizeException`); slot 0 is the unused one.
// java: n/a — the array allocation the Scanner.scan*Constants share
fn scan_constants(
    r#in: &mut BytecodeBuffer,
    mut skip_entry: impl FnMut(&mut BytecodeBuffer) -> Result<(), DecodeError>,
) -> Result<Vec<i32>, DecodeError> {
    let size = r#in.read_u32()?;
    if size < 0 {
        return Err(DecodeError::new(format!("negative constant count {size}")));
    }
    // Pushed one by one: a bogus count fails at the end of the input
    // instead of allocating it up front.
    let mut positions = Vec::new();
    if size > 0 {
        positions.push(0);
    }
    for _ in 1..size {
        positions.push(r#in.pos);
        skip_entry(r#in)?;
    }
    Ok(positions)
}

// java: Scanner.java:40 scanIntConstants(BytecodeBuffer)
fn scan_int_constants(r#in: &mut BytecodeBuffer) -> Result<Vec<i32>, DecodeError> {
    scan_constants(r#in, |r#in| r#in.read_u32().map(drop))
}

// java: Scanner.java:52 scanUIntConstants(BytecodeBuffer)
fn scan_uint_constants(r#in: &mut BytecodeBuffer) -> Result<Vec<i32>, DecodeError> {
    scan_constants(r#in, |r#in| r#in.read_u32().map(drop))
}

// java: Scanner.java:64 scanDoubleConstants(BytecodeBuffer)
fn scan_double_constants(r#in: &mut BytecodeBuffer) -> Result<Vec<i32>, DecodeError> {
    scan_constants(r#in, |r#in| r#in.read_double().map(drop))
}

// java: Scanner.java:76 scanDecimalConstants(BytecodeBuffer)
fn scan_decimal_constants(r#in: &mut BytecodeBuffer) -> Result<Vec<i32>, DecodeError> {
    scan_constants(r#in, |r#in| r#in.read_bytes(16).map(drop))
}

// java: Scanner.java:88 scanStrConstants(BytecodeBuffer)
fn scan_str_constants(r#in: &mut BytecodeBuffer) -> Result<Vec<i32>, DecodeError> {
    scan_constants(r#in, |r#in| {
        let length = i64::from(r#in.read_u32()?);
        r#in.skip(length);
        Ok(())
    })
}

// java: Scanner.java:101 scanNsConstants(BytecodeBuffer)
fn scan_ns_constants(r#in: &mut BytecodeBuffer) -> Result<Vec<i32>, DecodeError> {
    scan_constants(r#in, |r#in| {
        r#in.read_u8()?; // kind byte
        r#in.read_u32()?;
        Ok(())
    })
}

// java: Scanner.java:114 scanNsSetConstants(BytecodeBuffer)
fn scan_ns_set_constants(r#in: &mut BytecodeBuffer) -> Result<Vec<i32>, DecodeError> {
    scan_constants(r#in, |r#in| {
        let count = i64::from(r#in.read_u32()?);
        r#in.skip_entries(count)
    })
}

// java: Scanner.java:127 scanMultinameConstants(BytecodeBuffer)
fn scan_multiname_constants(r#in: &mut BytecodeBuffer) -> Result<Vec<i32>, DecodeError> {
    scan_constants(r#in, |r#in| {
        let kind = r#in.read_u8()?; // kind byte
        match kind as u8 {
            CONSTANT_QNAME | CONSTANT_QNAMEA => {
                r#in.read_u32()?;
                r#in.read_u32()?;
            }
            CONSTANT_RTQNAME | CONSTANT_RTQNAMEA => {
                r#in.read_u32()?;
            }
            CONSTANT_MULTINAME | CONSTANT_MULTINAMEA => {
                r#in.read_u32()?;
                r#in.read_u32()?;
            }
            CONSTANT_RTQNAMEL | CONSTANT_RTQNAMELA => {}
            CONSTANT_MULTINAMEL | CONSTANT_MULTINAMELA => {
                r#in.read_u32()?;
            }
            CONSTANT_TYPENAME => {
                r#in.read_u32()?; // name index
                let count = i64::from(r#in.read_u32()?); // param count
                r#in.skip_entries(count)?;
            }
            _ => return Err(DecodeError::new(format!("Invalid constant type: {kind}"))),
        }
        Ok(())
    })
}

/// The Java `NS.equals` of the namespace pool, on the re-encoded entry.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum NsKey {
    /// A private namespace equals only itself (`this.b == ns.b && start ==
    /// start && end == end`): every `decodeOnDemand` writes a fresh range of
    /// `in_ns`, so its start offset identifies it.
    Private { start: i32 },
    /// Any other kind: equal by kind and (output) name index.
    Other { kind: i32, index: i32 },
}

/// The Java `MN.equals` of the multiname pool: kind plus the one or two
/// indices that kind compares (unused fields are 0, as after `MN.clear`).
///
/// QUIRK: for `CONSTANT_TypeName`, `index2` is the **first** type parameter
/// only (MN.init: "Only 1 typeparam for now"); the parameter count and any
/// further parameters are not compared.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct MnKey {
    pub kind: i32,
    pub index1: i32,
    pub index2: i32,
}

/// Java `ConstantPool.IndexHistory`: maps (input pool, kind, index) to the
/// output index, assigning output indices on first use. The statistics
/// fields (`total`, `duplicate`, …) are dropped.
#[derive(Clone, Debug, Default)]
pub struct IndexHistory {
    /// `pools`: copies of the input pools (with their bytes)
    pub pools: Vec<ConstantPool>,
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
    /// `decimalP` (only used when `has_decimal`; Java leaves it `null`)
    pub decimal_p: ByteArrayPool<Box<[u8]>>,
    /// `stringP`
    pub string_p: ByteArrayPool<Box<[u8]>>,
    /// `nsP` (`NSPool`)
    pub ns_p: ByteArrayPool<NsKey>,
    /// `nssP` (`NSSPool`: `NSS.equals` compares the decoded set, which is
    /// equality of the re-encoded bytes)
    pub nss_p: ByteArrayPool<Box<[u8]>>,
    /// `mnP` (`MultiNamePool`)
    pub mn_p: ByteArrayPool<MnKey>,
    /// `in_ns`: re-encoded namespaces (output indices)
    pub in_ns: BytecodeBuffer,
    /// `in_nsset`
    pub in_nsset: BytecodeBuffer,
    /// `in_mn`
    pub in_mn: BytecodeBuffer,
    /// `disableDebuggingInfo` (also blanks private namespace names)
    pub disable_debugging_info: bool,
    /// The first failure inside [`get_index`](Self::get_index), where Java
    /// throws an unchecked exception (bad index into the input pools) that
    /// unwinds to `Optimizer.optimize`. The Encoder must give up when set.
    pub error: Option<DecodeError>,
}

impl IndexHistory {
    // java: ConstantPool.java:632 IndexHistory.IndexHistory(ConstantPool[], boolean)
    pub fn new(pools: &[ConstantPool], pool_has_decimal: bool) -> Self {
        let mut pool_sizes = Vec::with_capacity(pools.len());
        let (mut size, mut preferred_size) = (0i32, 0i32);
        for (i, pool) in pools.iter().enumerate() {
            pool_sizes.push(if i == 0 { 0 } else { size });
            size += pool.size();
            preferred_size = preferred_size.wrapping_add(pool.mn_end - pool.str_end);
        }
        IndexHistory {
            pools: pools.to_vec(),
            pool_sizes,
            map: vec![0; size.max(0) as usize],
            has_decimal: pool_has_decimal,
            in_ns: BytecodeBuffer::with_capacity(preferred_size),
            in_nsset: BytecodeBuffer::with_capacity(preferred_size),
            in_mn: BytecodeBuffer::with_capacity(preferred_size),
            ..IndexHistory::default()
        }
    }

    // java: ConstantPool.java:684 IndexHistory.disableDebugging()
    pub fn disable_debugging(&mut self) {
        self.disable_debugging_info = true;
    }

    /// The output index of entry `index` of kind `kind` in input pool
    /// `pool_index`, numbering it on first use. On a bad input index this
    /// records [`error`](Self::error) and returns 0 (Java throws).
    // java: ConstantPool.java:690 IndexHistory.getIndex(int, int, int)
    pub fn get_index(&mut self, pool_index: i32, kind: i32, index: i32) -> i32 {
        match self.try_get_index(pool_index, kind, index) {
            Ok(i) => i,
            Err(e) => {
                self.error.get_or_insert(e);
                0
            }
        }
    }

    /// [`get_index`](Self::get_index) with Java's exception as an error.
    // java: ConstantPool.java:690 IndexHistory.getIndex(int, int, int)
    pub fn try_get_index(
        &mut self,
        pool_index: i32,
        kind: i32,
        index: i32,
    ) -> Result<i32, DecodeError> {
        if index == 0 {
            return Ok(0);
        }
        let new_index = self.calculate_index(pool_index, kind, index);
        let slot = self.map_slot(new_index)?;
        if self.map[slot] == 0 {
            self.decode_on_demand(pool_index, kind, index, new_index)?;
        }
        Ok(self.map[slot])
    }

    /// `map[i]` bounds check.
    // java: n/a — Java throws ArrayIndexOutOfBoundsException
    fn map_slot(&self, i: i32) -> Result<usize, DecodeError> {
        usize::try_from(i)
            .ok()
            .filter(|&i| i < self.map.len())
            .ok_or_else(|| DecodeError::new(format!("constant pool index out of range ({i})")))
    }

    /// Writes the merged pools, kind by kind, each in output-index order.
    // java: ConstantPool.java:709 IndexHistory.writeTo(BytecodeBuffer)
    pub fn write_to(&mut self, b: &mut BytecodeBuffer) {
        self.int_p.write_to(b);
        self.uint_p.write_to(b);
        self.double_p.write_to(b);
        if self.has_decimal {
            self.decimal_p.write_to(b);
        }
        self.string_p.write_to(b);
        self.ns_p.write_to(b);
        self.nss_p.write_to(b);
        self.mn_p.write_to(b);
    }

    /// The global `map` slot of (`pool_index`, `kind`, 1-based `old_index`).
    /// QUIRK: an out-of-range `old_index` lands in the next kind's (or
    /// pool's) slots, as in Java.
    // java: ConstantPool.java:727 IndexHistory.calculateIndex(int, int, int)
    pub fn calculate_index(&mut self, pool_index: i32, kind: i32, old_index: i32) -> i32 {
        let pool = &self.pools[pool_index as usize];
        let mut index = self.pool_sizes[pool_index as usize];
        if kind > cp::INT {
            index += entries(&pool.intpositions);
        }
        if kind > cp::UINT {
            index += entries(&pool.uintpositions);
        }
        if kind > cp::DOUBLE {
            index += entries(&pool.doublepositions);
        }
        if self.has_decimal && kind > cp::DECIMAL {
            index += entries(&pool.decimalpositions);
        }
        if kind > cp::STRING {
            index += entries(&pool.strpositions);
        }
        if kind > cp::NS {
            index += entries(&pool.nspositions);
        }
        if kind > cp::NSSET {
            index += entries(&pool.nsspositions);
        }
        if kind > cp::MN {
            index += entries(&pool.mnpositions);
        }
        index.wrapping_add(old_index.wrapping_sub(1))
    }

    /// Re-encodes entry `j` of kind `kind` of input pool `pool_index` with
    /// output indices (numbering what it references first, depth first),
    /// de-duplicates it and records its output index in `map[j2]`.
    ///
    /// The Java reads of the input entry are interleaved with the recursive
    /// `getIndex` calls; reads have no side effects, so they are done first
    /// here, and the recursive calls and writes keep the Java order.
    // java: ConstantPool.java:776 IndexHistory.decodeOnDemand(int, int, int, int)
    pub fn decode_on_demand(
        &mut self,
        pool_index: i32,
        kind: i32,
        j: i32,
        j2: i32,
    ) -> Result<(), DecodeError> {
        let pool = &self.pools[pool_index as usize];
        let (positions, end_pos) = match kind {
            cp::INT => (&pool.intpositions, pool.int_end),
            cp::UINT => (&pool.uintpositions, pool.uint_end),
            cp::DOUBLE => (&pool.doublepositions, pool.double_end),
            // Java asserts `hasDecimal` (assertions are off) and then
            // dereferences the null `decimalP`.
            cp::DECIMAL if self.has_decimal => (&pool.decimalpositions, pool.decimal_end),
            cp::STRING => (&pool.strpositions, pool.str_end),
            cp::NS => (&pool.nspositions, pool.ns_end),
            cp::NSSET => (&pool.nsspositions, pool.nss_end),
            cp::MN => (&pool.mnpositions, pool.mn_end),
            _ => {
                return Err(DecodeError::new(format!(
                    "constant pool kind {kind} has no pool (NPE in decodeOnDemand)"
                )));
            }
        };
        let length = positions.len() as i32;
        let start = position(positions, j)?;
        let end = if j != length - 1 {
            position(positions, j.wrapping_add(1))?
        } else {
            end_pos
        };

        let new_index = match kind {
            cp::NS => self.decode_ns(pool_index, start)?,
            cp::NSSET => self.decode_ns_set(pool_index, start)?,
            cp::MN => self.decode_multiname(pool_index, start)?,
            _ => {
                let bytes = pool
                    .input
                    .bytecodes
                    .get(start as usize..end as usize)
                    .ok_or_else(|| DecodeError::new("constant pool entry out of range"))?;
                let ba_pool = match kind {
                    cp::INT => &mut self.int_p,
                    cp::UINT => &mut self.uint_p,
                    cp::DOUBLE => &mut self.double_p,
                    cp::DECIMAL => &mut self.decimal_p,
                    _ => &mut self.string_p,
                };
                let key: Box<[u8]> = bytes.into();
                match ba_pool.contains(&key) {
                    -1 => ba_pool.store(key, bytes),
                    i => i,
                }
            }
        };

        if j != 0 {
            let slot = self.map_slot(j2)?;
            self.map[slot] = new_index;
        }
        Ok(())
    }

    /// The `cp_ns` arm of `decodeOnDemand`: kind byte plus the output index
    /// of the name, into `in_ns`, then `nsP`.
    // java: ConstantPool.java:860 IndexHistory.decodeOnDemand(int, int, int, int) (kind == cp_ns)
    fn decode_ns(&mut self, pool_index: i32, pos: i32) -> Result<i32, DecodeError> {
        let mut r = Reader::at(&self.pools[pool_index as usize].input.bytecodes, pos)?;
        let ns_kind = r.read_u8()?;
        let name = match ns_kind as u8 {
            CONSTANT_PRIVATENAMESPACE if self.disable_debugging_info => Some(None),
            CONSTANT_PRIVATENAMESPACE
            | CONSTANT_NAMESPACE
            | CONSTANT_PACKAGENAMESPACE
            | CONSTANT_PACKAGEINTERNALNS
            | CONSTANT_PROTECTEDNAMESPACE
            | CONSTANT_EXPLICITNAMESPACE
            | CONSTANT_STATICPROTECTEDNS => Some(Some(r.read_u32()?)),
            // `assert false` (assertions are off): only the kind byte.
            _ => None,
        };

        let start = self.in_ns.size;
        self.in_ns.write_u8(ns_kind);
        let index = match name {
            // "name not important for private namespace"
            Some(None) => {
                self.in_ns.write_u32(0);
                0
            }
            Some(Some(index)) => {
                let new_index = self.try_get_index(pool_index, cp::STRING, index)?;
                self.in_ns.write_u32(i64::from(new_index));
                new_index
            }
            None => 0,
        };
        let end = self.in_ns.size;

        let key = if ns_kind == i32::from(CONSTANT_PRIVATENAMESPACE) {
            NsKey::Private { start }
        } else {
            NsKey::Other {
                kind: ns_kind,
                index,
            }
        };
        let bytes = &self.in_ns.bytecodes[start as usize..end as usize];
        Ok(match self.ns_p.contains(&key) {
            -1 => self.ns_p.store(key, bytes),
            i => i,
        })
    }

    /// The `cp_nsset` arm of `decodeOnDemand`: the count and the output
    /// index of each namespace, into `in_nsset`, then `nssP`.
    // java: ConstantPool.java:899 IndexHistory.decodeOnDemand(int, int, int, int) (kind == cp_nsset)
    fn decode_ns_set(&mut self, pool_index: i32, pos: i32) -> Result<i32, DecodeError> {
        let mut r = Reader::at(&self.pools[pool_index as usize].input.bytecodes, pos)?;
        let count = r.read_u32()?;
        let mut namespaces = Vec::new();
        for _ in 0..count {
            namespaces.push(r.read_u32()?);
        }

        let start = self.in_nsset.size;
        self.in_nsset.write_u32(i64::from(count));
        for index in namespaces {
            let new_index = self.try_get_index(pool_index, cp::NS, index)?;
            self.in_nsset.write_u32(i64::from(new_index));
        }
        let end = self.in_nsset.size;

        let bytes = &self.in_nsset.bytecodes[start as usize..end as usize];
        let key: Box<[u8]> = bytes.into();
        Ok(match self.nss_p.contains(&key) {
            -1 => self.nss_p.store(key, bytes),
            i => i,
        })
    }

    /// The `cp_mn` arm of `decodeOnDemand`: the kind byte and the output
    /// indices of the parts, into `in_mn`, then `mnP`.
    // java: ConstantPool.java:937 IndexHistory.decodeOnDemand(int, int, int, int) (kind == cp_mn)
    fn decode_multiname(&mut self, pool_index: i32, pos: i32) -> Result<i32, DecodeError> {
        let mut r = Reader::at(&self.pools[pool_index as usize].input.bytecodes, pos)?;
        let const_kind = r.read_u8()?;
        // (index, pool kind) of every reference, in Java order.
        let mut refs: Vec<(i32, i32)> = Vec::new();
        match const_kind as u8 {
            CONSTANT_QNAME | CONSTANT_QNAMEA => {
                refs.push((r.read_u32()?, cp::NS));
                refs.push((r.read_u32()?, cp::STRING));
            }
            CONSTANT_MULTINAME | CONSTANT_MULTINAMEA => {
                refs.push((r.read_u32()?, cp::STRING));
                refs.push((r.read_u32()?, cp::NSSET));
            }
            CONSTANT_RTQNAME | CONSTANT_RTQNAMEA => {
                refs.push((r.read_u32()?, cp::STRING));
            }
            CONSTANT_RTQNAMEL | CONSTANT_RTQNAMELA => {}
            CONSTANT_MULTINAMEL | CONSTANT_MULTINAMELA => {
                refs.push((r.read_u32()?, cp::NSSET));
            }
            CONSTANT_TYPENAME => {
                refs.push((r.read_u32()?, cp::MN));
                let count = r.read_u32()?;
                for _ in 0..count {
                    refs.push((r.read_u32()?, cp::MN));
                }
            }
            // Scanner.scanMultinameConstants already rejected other kinds.
            _ => {
                return Err(DecodeError::new(format!(
                    "Invalid constant type: {const_kind}"
                )));
            }
        }

        // The recursive calls write `in_ns`/`in_nsset`, and for TypeName
        // `in_mn` itself, so the entry is written after them (Java writes
        // the kind byte first for the other kinds, which never recurse into
        // `in_mn`).
        let mut new_refs = Vec::with_capacity(refs.len());
        for (index, kind) in refs {
            new_refs.push(self.try_get_index(pool_index, kind, index)?);
        }

        let start = self.in_mn.size;
        self.in_mn.write_u8(const_kind);
        if const_kind == i32::from(CONSTANT_TYPENAME) {
            let (name, params) = new_refs.split_first().expect("asc: TypeName has a name");
            self.in_mn.write_u32(i64::from(*name));
            self.in_mn.write_u32(params.len() as i64);
            for &p in params {
                self.in_mn.write_u32(i64::from(p));
            }
        } else {
            for &i in &new_refs {
                self.in_mn.write_u32(i64::from(i));
            }
        }
        let end = self.in_mn.size;

        let key = if const_kind == i32::from(CONSTANT_TYPENAME) {
            MnKey {
                kind: const_kind,
                index1: new_refs[0],
                // QUIRK: MN.init reads one parameter whatever the count; with
                // no parameter it reads past the entry, where `in_mn` holds
                // zeroes.
                index2: new_refs.get(1).copied().unwrap_or(0),
            }
        } else {
            MnKey {
                kind: const_kind,
                index1: new_refs.first().copied().unwrap_or(0),
                index2: new_refs.get(1).copied().unwrap_or(0),
            }
        };
        let bytes = &self.in_mn.bytecodes[start as usize..end as usize];
        Ok(match self.mn_p.contains(&key) {
            -1 => self.mn_p.store(key, bytes),
            i => i,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bytes::WriteExt;

    const PKG: u8 = CONSTANT_PACKAGENAMESPACE;
    const PRIV: u8 = CONSTANT_PRIVATENAMESPACE;

    /// A constant pool (minor < 17: no decimal section) with the given
    /// strings, namespaces (kind, name), namespace sets and raw multinames.
    fn pool(strings: &[&str], ns: &[(u8, i64)], nss: &[&[i64]], mn: &[&[i64]]) -> ConstantPool {
        let mut b = Vec::new();
        b.write_u32(0); // int
        b.write_u32(0); // uint
        b.write_u32(0); // double
        let count = |n: usize| if n == 0 { 0 } else { n as i64 + 1 };
        b.write_u32(count(strings.len()));
        for s in strings {
            b.write_u32(s.len() as i64);
            b.extend_from_slice(s.as_bytes());
        }
        b.write_u32(count(ns.len()));
        for &(kind, name) in ns {
            b.write_u8(i32::from(kind));
            b.write_u32(name);
        }
        b.write_u32(count(nss.len()));
        for set in nss {
            b.write_u32(set.len() as i64);
            for &n in *set {
                b.write_u32(n);
            }
        }
        b.write_u32(count(mn.len()));
        for m in mn {
            b.write_u8(m[0] as i32);
            for &v in &m[1..] {
                b.write_u32(v);
            }
        }
        let len = b.len() as i32;
        let mut input = BytecodeBuffer::from_bytes(b);
        let p = ConstantPool::new(&mut input, false).unwrap();
        assert_eq!(input.pos, len);
        p
    }

    fn written(h: &mut IndexHistory) -> Vec<u8> {
        let mut out = BytecodeBuffer::with_capacity(0);
        h.write_to(&mut out);
        out.as_bytes().to_vec()
    }

    const QNAME: i64 = CONSTANT_QNAME as i64;
    const MULTINAME: i64 = CONSTANT_MULTINAME as i64;
    const TYPENAME: i64 = CONSTANT_TYPENAME as i64;

    #[test]
    fn scan_records_positions_and_size() {
        let p = pool(&["a", "bc"], &[(PKG, 1)], &[&[1]], &[&[QNAME, 1, 2]]);
        assert_eq!(p.strpositions, [0, 4, 6]);
        assert_eq!(p.size(), 2 + 1 + 1 + 1);
        assert_eq!(p.get_string(&p.input, 2).unwrap().as_deref(), Some("bc"));
        assert_eq!(p.get_string(&p.input, 0).unwrap(), None);
        assert!(p.get_string(&p.input, 3).is_err());
        let empty = pool(&[], &[], &[], &[]);
        assert!(empty.strpositions.is_empty());
        assert_eq!(empty.size(), 0);
    }

    #[test]
    fn entries_are_numbered_in_first_reference_order_and_merged() {
        // Pool A: "a", "b"; ns1 = package "a"; QName(ns1, "b").
        let a = pool(&["a", "b"], &[(PKG, 1)], &[], &[&[QNAME, 1, 2]]);
        // Pool B lists the strings the other way round.
        let b = pool(&["b", "a"], &[(PKG, 2)], &[], &[&[QNAME, 1, 1]]);
        let mut merged = ConstantPool::merge(&[a, b]);
        let h = merged.history.as_deref_mut().unwrap();
        assert_eq!(h.pool_sizes, [0, 4]);
        assert_eq!(h.get_index(0, cp::MN, 1), 1);
        assert_eq!(h.get_index(1, cp::MN, 1), 1); // same QName after mapping
        assert_eq!(h.get_index(1, cp::STRING, 1), 2); // "b"
        assert_eq!(h.get_index(1, cp::STRING, 0), 0);
        assert!(h.error.is_none());
        assert_eq!(
            written(h),
            [
                0,
                0,
                0, // int, uint, double
                3,
                1,
                b'a',
                1,
                b'b', // strings: "a" was referenced first (by the ns)
                2,
                PKG,
                1, // namespaces
                0, // namespace sets
                2,
                CONSTANT_QNAME,
                1,
                2, // multinames
            ]
        );
    }

    #[test]
    fn private_namespaces_are_never_merged() {
        let a = pool(&["p"], &[(PRIV, 1), (PRIV, 1)], &[&[1, 2]], &[]);
        let mut merged = ConstantPool::merge(&[a]);
        let h = merged.history.as_deref_mut().unwrap();
        assert_eq!(h.get_index(0, cp::NS, 1), 1);
        assert_eq!(h.get_index(0, cp::NS, 2), 2);
        assert_eq!(h.get_index(0, cp::NSSET, 1), 1);
        assert_eq!(
            written(h),
            [0, 0, 0, 2, 1, b'p', 3, PRIV, 1, PRIV, 1, 2, 2, 1, 2, 0]
        );
    }

    #[test]
    fn disable_debugging_blanks_private_names() {
        let a = pool(&["p", "q"], &[(PRIV, 1), (PKG, 2)], &[], &[]);
        let mut merged = ConstantPool::merge(&[a]);
        let h = merged.history.as_deref_mut().unwrap();
        h.disable_debugging();
        assert_eq!(h.get_index(0, cp::NS, 1), 1);
        assert_eq!(h.get_index(0, cp::NS, 2), 2);
        // "p" is never referenced, so only "q" is in the output.
        assert_eq!(written(h), [0, 0, 0, 2, 1, b'q', 3, PRIV, 0, PKG, 1, 0, 0]);
    }

    #[test]
    fn namespace_sets_and_multinames_merge_by_content() {
        let a = pool(
            &["x"],
            &[(PKG, 1), (PKG, 1)],
            &[&[1], &[2]],
            &[&[MULTINAME, 1, 1], &[MULTINAME, 1, 2]],
        );
        let mut merged = ConstantPool::merge(&[a]);
        let h = merged.history.as_deref_mut().unwrap();
        assert_eq!(h.get_index(0, cp::MN, 1), 1);
        assert_eq!(h.get_index(0, cp::MN, 2), 1);
        assert_eq!(
            written(h),
            [
                0,
                0,
                0,
                2,
                1,
                b'x',
                2,
                PKG,
                1,
                2,
                1,
                1,
                2,
                CONSTANT_MULTINAME,
                1,
                1
            ]
        );
    }

    #[test]
    fn type_names_compare_only_the_first_parameter() {
        // QUIRK (MN.init): Vector.<int> and a two-parameter TypeName with the
        // same first parameter are one entry; the first one's bytes are kept.
        let a = pool(
            &["V", "int", "uint"],
            &[(PKG, 0)],
            &[],
            &[
                &[QNAME, 1, 1],
                &[QNAME, 1, 2],
                &[QNAME, 1, 3],
                &[TYPENAME, 1, 1, 2],
                &[TYPENAME, 1, 2, 2, 3],
            ],
        );
        let mut merged = ConstantPool::merge(&[a]);
        let h = merged.history.as_deref_mut().unwrap();
        assert_eq!(h.get_index(0, cp::MN, 4), 3);
        assert_eq!(h.get_index(0, cp::MN, 5), 3);
        // The second one still numbered "uint" (a side effect of the lookup).
        assert_eq!(h.string_p.map.len(), 3);
        let out = written(h);
        assert!(out.ends_with(&[CONSTANT_TYPENAME, 1, 1, 2, CONSTANT_QNAME, 1, 3]));
    }

    #[test]
    fn bad_indices_record_an_error() {
        let a = pool(&["a"], &[], &[], &[]);
        let mut merged = ConstantPool::merge(&[a]);
        let h = merged.history.as_deref_mut().unwrap();
        assert_eq!(h.get_index(0, cp::STRING, 5), 0);
        assert!(h.error.is_some());
        assert!(h.try_get_index(0, cp::DECIMAL, 1).is_err());
    }
}
