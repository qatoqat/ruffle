// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of BytecodeBuffer.java (BytecodeBuffer, ByteArrayPool) and the buffer classes of Encoder.java (ByteArrayPool2, BytecodeBuffer2, BytecodeBuffer3)
//!
//! Owners: WP A1 (`BytecodeBuffer`, `ByteArrayPool`), WP A2 (the Encoder
//! buffers and offset maps). Signatures from WP0d; the module-internal
//! signatures may be refined by A1/A2 (only `optimize()` is used outside
//! `asc_abc::optimize`).
//!
//! Reads return `Result<_, DecodeError>`: Java throws (`DecoderException`,
//! or an `ArrayIndexOutOfBoundsException` that `Optimizer.optimize` catches)
//! and the whole optimization returns `null`. Not ported: the `String`
//! (file name) constructor, `writeTo(OutputStream)` (use [`BytecodeBuffer::as_bytes`]),
//! `close`.

use super::DecodeError;
use crate::idx::LookupMap;

/// Java `BytecodeBuffer`: a growable byte array with a read/write position.
#[derive(Clone, Debug, Default)]
pub struct BytecodeBuffer {
    /// `bytecodes` (only `..size` is meaningful)
    pub bytecodes: Vec<u8>,
    /// `pos`
    pub pos: i32,
    /// `size`
    pub size: i32,
}

impl BytecodeBuffer {
    /// A buffer over `bytes` (read side).
    // java: BytecodeBuffer.java:29 BytecodeBuffer(byte[])
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        let size = bytes.len() as i32;
        BytecodeBuffer {
            bytecodes: bytes,
            pos: 0,
            size,
        }
    }

    /// An empty buffer with `preferred_size` capacity (write side).
    // java: BytecodeBuffer.java:62 BytecodeBuffer(int)
    pub fn with_capacity(preferred_size: i32) -> Self {
        BytecodeBuffer {
            bytecodes: Vec::with_capacity(preferred_size.max(0) as usize),
            pos: 0,
            size: 0,
        }
    }

    /// The written bytes (`writeTo(OutputStream)`).
    // java: BytecodeBuffer.java:360 writeTo(OutputStream)
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytecodes[..self.size as usize]
    }

    /// `b.same(a, start, end, aStart, aEnd)`: byte-range equality.
    // java: BytecodeBuffer.java:327 same(BytecodeBuffer, int, int, int, int)
    pub fn same(
        &self,
        other: &BytecodeBuffer,
        start: i32,
        end: i32,
        other_start: i32,
        other_end: i32,
    ) -> bool {
        let _ = (other, start, end, other_start, other_end);
        crate::unported_panic!("BytecodeBuffer.java:327 same(BytecodeBuffer, int, int, int, int)")
    }

    /// The Java hash of a byte range (decides nothing observable: the pools
    /// iterate in index order, PORTING.md §1 #65).
    // java: BytecodeBuffer.java:348 hashCode(int, int)
    pub fn hash_code(&self, start: i32, end: i32) -> i32 {
        let _ = (start, end);
        crate::unported_panic!("BytecodeBuffer.java:348 hashCode(int, int)")
    }

    // java: BytecodeBuffer.java:73 clear()
    pub fn clear(&mut self) {
        crate::unported_panic!("BytecodeBuffer.java:73 clear()")
    }
    // java: BytecodeBuffer.java:79 pos()
    pub fn pos(&self) -> i32 {
        crate::unported_panic!("BytecodeBuffer.java:79 pos()")
    }
    // java: BytecodeBuffer.java:84 size()
    pub fn size(&self) -> i32 {
        crate::unported_panic!("BytecodeBuffer.java:84 size()")
    }
    // java: BytecodeBuffer.java:89 delete(int)
    pub fn delete(&mut self, count: i32) {
        let _ = count;
        crate::unported_panic!("BytecodeBuffer.java:89 delete(int)")
    }
    // java: BytecodeBuffer.java:94 writeS8(int)
    pub fn write_s8(&mut self, v: i32) {
        let _ = v;
        crate::unported_panic!("BytecodeBuffer.java:94 writeS8(int)")
    }
    // java: BytecodeBuffer.java:99 writeU8(int)
    pub fn write_u8(&mut self, v: i32) {
        let _ = v;
        crate::unported_panic!("BytecodeBuffer.java:99 writeU8(int)")
    }
    // java: BytecodeBuffer.java:105 writeU8(int, int)
    pub fn write_u8_at(&mut self, pos: i32, v: i32) {
        let _ = (pos, v);
        crate::unported_panic!("BytecodeBuffer.java:105 writeU8(int, int)")
    }
    // java: BytecodeBuffer.java:110 writeU16(int)
    pub fn write_u16(&mut self, v: i32) {
        let _ = v;
        crate::unported_panic!("BytecodeBuffer.java:110 writeU16(int)")
    }
    // java: BytecodeBuffer.java:117 writeS24(int)
    pub fn write_s24(&mut self, v: i32) {
        let _ = v;
        crate::unported_panic!("BytecodeBuffer.java:117 writeS24(int)")
    }
    // java: BytecodeBuffer.java:122 writeS24(int, int)
    pub fn write_s24_at(&mut self, pos: i32, v: i32) {
        let _ = (pos, v);
        crate::unported_panic!("BytecodeBuffer.java:122 writeS24(int, int)")
    }
    // java: BytecodeBuffer.java:129 writeU24(int)
    pub fn write_u24(&mut self, v: i32) {
        let _ = v;
        crate::unported_panic!("BytecodeBuffer.java:129 writeU24(int)")
    }
    // java: BytecodeBuffer.java:137 writeU32(long)
    pub fn write_u32(&mut self, v: i64) {
        let _ = v;
        crate::unported_panic!("BytecodeBuffer.java:137 writeU32(long)")
    }
    // java: BytecodeBuffer.java:176 writeDouble(double)
    pub fn write_double(&mut self, v: f64) {
        let _ = v;
        crate::unported_panic!("BytecodeBuffer.java:176 writeDouble(double)")
    }
    // java: BytecodeBuffer.java:195 writeBytes(BytecodeBuffer, int, int)
    pub fn write_bytes(&mut self, b: &mut BytecodeBuffer, start: i32, end: i32) {
        let _ = (b, start, end);
        crate::unported_panic!("BytecodeBuffer.java:195 writeBytes(BytecodeBuffer, int, int)")
    }
    // java: BytecodeBuffer.java:204 resize(int)
    pub fn resize(&mut self, increment: i32) {
        let _ = increment;
        crate::unported_panic!("BytecodeBuffer.java:204 resize(int)")
    }
    // java: BytecodeBuffer.java:214 readU8()
    pub fn read_u8(&mut self) -> Result<i32, DecodeError> {
        crate::unported_panic!("BytecodeBuffer.java:214 readU8()")
    }
    // java: BytecodeBuffer.java:221 readU8(int)
    pub fn read_u8_at(&mut self, pos: i32) -> Result<i32, DecodeError> {
        let _ = pos;
        crate::unported_panic!("BytecodeBuffer.java:221 readU8(int)")
    }
    // java: BytecodeBuffer.java:226 readU16()
    pub fn read_u16(&mut self) -> Result<i32, DecodeError> {
        crate::unported_panic!("BytecodeBuffer.java:226 readU16()")
    }
    // java: BytecodeBuffer.java:231 readU32()
    pub fn read_u32(&mut self) -> Result<i32, DecodeError> {
        crate::unported_panic!("BytecodeBuffer.java:231 readU32()")
    }
    // java: BytecodeBuffer.java:248 readU32(int)
    pub fn read_u32_at(&mut self, pos: i32) -> Result<i64, DecodeError> {
        let _ = pos;
        crate::unported_panic!("BytecodeBuffer.java:248 readU32(int)")
    }
    // java: BytecodeBuffer.java:265 readS8()
    pub fn read_s8(&mut self) -> Result<i32, DecodeError> {
        crate::unported_panic!("BytecodeBuffer.java:265 readS8()")
    }
    // java: BytecodeBuffer.java:272 readS24()
    pub fn read_s24(&mut self) -> Result<i32, DecodeError> {
        crate::unported_panic!("BytecodeBuffer.java:272 readS24()")
    }
    // java: BytecodeBuffer.java:277 readDouble()
    pub fn read_double(&mut self) -> Result<f64, DecodeError> {
        crate::unported_panic!("BytecodeBuffer.java:277 readDouble()")
    }
    // java: BytecodeBuffer.java:284 readBytes(int)
    pub fn read_bytes(&mut self, length: i32) -> Result<Vec<u8>, DecodeError> {
        let _ = length;
        crate::unported_panic!("BytecodeBuffer.java:284 readBytes(int)")
    }
    // java: BytecodeBuffer.java:292 readString(int)
    pub fn read_string(&mut self, length: i32) -> Result<String, DecodeError> {
        let _ = length;
        crate::unported_panic!("BytecodeBuffer.java:292 readString(int)")
    }
    // java: BytecodeBuffer.java:309 skip(long)
    pub fn skip(&mut self, length: i64) -> Result<(), DecodeError> {
        let _ = length;
        crate::unported_panic!("BytecodeBuffer.java:309 skip(long)")
    }
    // java: BytecodeBuffer.java:314 skipEntries(long)
    pub fn skip_entries(&mut self, entries: i64) -> Result<(), DecodeError> {
        let _ = entries;
        crate::unported_panic!("BytecodeBuffer.java:314 skipEntries(long)")
    }
    // java: BytecodeBuffer.java:322 seek(int)
    pub fn seek(&mut self, pos: i32) {
        let _ = pos;
        crate::unported_panic!("BytecodeBuffer.java:322 seek(int)")
    }
    // java: BytecodeBuffer.java:365 minorVersion()
    pub fn minor_version(&self) -> i32 {
        crate::unported_panic!("BytecodeBuffer.java:365 minorVersion()")
    }
}

/// Java `ByteArrayPool` (+ `ConstantPool.NSPool`/`NSSPool`/`MultiNamePool`,
/// which differ only in the key equality of their `ByteArray` subclasses):
/// the de-duplicated byte ranges of one constant kind, each with its index.
/// PORTING.md §1 #65: iteration is in index order, so an `IndexSet` of keys is
/// exact; `K` is the owner's choice of key (bytes, or a semantic key for
/// `NS`/`NSS`/`MN`, whose Java `equals` compares decoded content).
#[derive(Clone, Debug)]
pub struct ByteArrayPool<K> {
    /// `map` (key → index, in index order)
    pub map: indexmap::IndexSet<K>,
}

impl<K> Default for ByteArrayPool<K> {
    // java: BytecodeBuffer.java:373 ByteArrayPool()
    fn default() -> Self {
        ByteArrayPool {
            map: indexmap::IndexSet::new(),
        }
    }
}

/// Java `Encoder.BytecodeBuffer2`: an output buffer per section plus the
/// size of each entry (`sizes`).
#[derive(Clone, Debug, Default)]
pub struct BytecodeBuffer2 {
    /// The buffer itself (Java `extends BytecodeBuffer`).
    pub buf: BytecodeBuffer,
    /// `sizes`
    pub sizes: Vec<i32>,
    /// `estimatedSize`
    pub estimated_size: i32,
}

impl BytecodeBuffer2 {
    // java: Encoder.java:2978 BytecodeBuffer2.getIndex(int, int)
    pub fn get_index(&self, pool_index: i32, old_index: i32) -> i32 {
        let _ = (pool_index, old_index);
        crate::unported_panic!("Encoder.java:2978 BytecodeBuffer2.getIndex(int, int)")
    }
}

/// Java `Encoder.ByteArrayPool2`: the metadata pool (`sizes` per input ABC,
/// `indexes` per input index).
#[derive(Clone, Debug)]
pub struct ByteArrayPool2 {
    /// The pool itself (Java `extends ByteArrayPool`).
    pub pool: ByteArrayPool<Box<[u8]>>,
    /// `size`
    pub size: i32,
    /// `sizes`
    pub sizes: Vec<i32>,
    /// `indexes` (lookup only, PORTING.md §1 #67)
    pub indexes: LookupMap<i32, i32>,
}

impl ByteArrayPool2 {
    // java: Encoder.java:2900 ByteArrayPool2.addByteArray(int, int, BytecodeBuffer)
    pub fn add_byte_array(
        &mut self,
        pool_index: i32,
        old_index: i32,
        ba: &mut BytecodeBuffer,
    ) -> i32 {
        let _ = (pool_index, old_index, ba);
        crate::unported_panic!(
            "Encoder.java:2900 ByteArrayPool2.addByteArray(int, int, BytecodeBuffer)"
        )
    }
    // java: Encoder.java:2913 ByteArrayPool2.calcIndex(int, int)
    pub fn calc_index(&self, pool_index: i32, old_index: i32) -> i32 {
        let _ = (pool_index, old_index);
        crate::unported_panic!("Encoder.java:2913 ByteArrayPool2.calcIndex(int, int)")
    }
    // java: Encoder.java:2925 ByteArrayPool2.getIndex(int, int)
    pub fn get_index(&self, pool_index: i32, old_index: i32) -> i32 {
        let _ = (pool_index, old_index);
        crate::unported_panic!("Encoder.java:2925 ByteArrayPool2.getIndex(int, int)")
    }
    // java: Encoder.java:2932 ByteArrayPool2.size()
    pub fn size(&self) -> i32 {
        crate::unported_panic!("Encoder.java:2932 ByteArrayPool2.size()")
    }
    // java: Encoder.java:2937 ByteArrayPool2.writeTo(BytecodeBuffer)
    pub fn write_to(&mut self, b: &mut BytecodeBuffer) {
        let _ = b;
        crate::unported_panic!("Encoder.java:2937 ByteArrayPool2.writeTo(BytecodeBuffer)")
    }
}

/// Java `Encoder.BytecodeBuffer3`: the opcode output buffer and the
/// input→output offset map used to patch jumps and exception ranges.
#[derive(Clone, Debug, Default)]
pub struct BytecodeBuffer3 {
    /// The buffer itself (Java `extends BytecodeBuffer`).
    pub buf: BytecodeBuffer,
    /// `offsets` (lookup only, PORTING.md §1 #68)
    pub offsets: LookupMap<i32, i32>,
}

impl BytecodeBuffer3 {
    // java: Encoder.java:3003 BytecodeBuffer3.mapOffsets(long)
    pub fn map_offsets(&mut self, offset: i64) {
        let _ = offset;
        crate::unported_panic!("Encoder.java:3003 BytecodeBuffer3.mapOffsets(long)")
    }
    // java: Encoder.java:3011 BytecodeBuffer3.getOffset(long)
    pub fn get_offset(&self, offset: i64) -> i64 {
        let _ = offset;
        crate::unported_panic!("Encoder.java:3011 BytecodeBuffer3.getOffset(long)")
    }
    // java: Encoder.java:3026 BytecodeBuffer3.updateOffset(long)
    pub fn update_offset(&mut self, offset: i64) {
        let _ = offset;
        crate::unported_panic!("Encoder.java:3026 BytecodeBuffer3.updateOffset(long)")
    }
    // java: Encoder.java:3051 BytecodeBuffer3.updateOffset(long, long, long)
    pub fn update_offset_range(&mut self, old_offset_pos: i64, old_pos: i64, old_target: i64) {
        let _ = (old_offset_pos, old_pos, old_target);
        crate::unported_panic!("Encoder.java:3051 BytecodeBuffer3.updateOffset(long, long, long)")
    }
    // java: Encoder.java:3073 BytecodeBuffer3.clear()
    pub fn clear(&mut self) {
        crate::unported_panic!("Encoder.java:3073 BytecodeBuffer3.clear()")
    }
}
