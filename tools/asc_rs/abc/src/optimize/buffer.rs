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
//! and the whole optimization returns `null`. The read/write encodings are
//! the shared primitives of [`crate::bytes`]. Not ported: the `String`
//! (file name) constructor, `writeTo(OutputStream)` (use
//! [`BytecodeBuffer::as_bytes`]), `close`.

use super::DecodeError;
use crate::bytes::{Reader, WriteExt};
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

    /// An empty buffer with `preferred_size` capacity (write side; Java uses
    /// 1000 for a non-positive size, which only affects capacity).
    // java: BytecodeBuffer.java:62 BytecodeBuffer(int)
    pub fn with_capacity(preferred_size: i32) -> Self {
        let preferred_size = if preferred_size <= 0 {
            1000
        } else {
            preferred_size
        };
        BytecodeBuffer {
            bytecodes: Vec::with_capacity(preferred_size as usize),
            pos: 0,
            size: 0,
        }
    }

    /// The written bytes (`writeTo(OutputStream)`).
    // java: BytecodeBuffer.java:360 writeTo(OutputStream)
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytecodes[..self.size as usize]
    }

    /// A [`Reader`] at the current position (an error for a negative one,
    /// where the next Java read would throw).
    // java: n/a — the shared read primitives of asc_abc::bytes
    pub fn reader(&self) -> Result<Reader<'_>, DecodeError> {
        Reader::at(&self.bytecodes, self.pos)
    }

    /// Runs one read at the position and moves past what it consumed.
    // java: n/a — position bookkeeping shared by the read* ports
    fn read_with<T>(
        &mut self,
        read: impl FnOnce(&mut Reader<'_>) -> Result<T, DecodeError>,
    ) -> Result<T, DecodeError> {
        let mut r = Reader::at(&self.bytecodes, self.pos)?;
        let value = read(&mut r)?;
        self.pos = r.pos() as i32;
        Ok(value)
    }

    /// `this.same(b, start1, end1, start2, end2)`: byte-range equality.
    // java: BytecodeBuffer.java:327 same(BytecodeBuffer, int, int, int, int)
    pub fn same(
        &self,
        other: &BytecodeBuffer,
        start: i32,
        end: i32,
        other_start: i32,
        other_end: i32,
    ) -> bool {
        if end - start != other_end - other_start {
            return false;
        }
        if end <= start {
            return true;
        }
        self.bytecodes[start as usize..end as usize]
            == other.bytecodes[other_start as usize..other_end as usize]
    }

    /// The Java hash of a byte range (decides nothing observable: the pools
    /// iterate in index order, PORTING.md §1 #65).
    // java: BytecodeBuffer.java:348 hashCode(int, int)
    pub fn hash_code(&self, start: i32, end: i32) -> i32 {
        let mut hash: i64 = 1234;
        for j in start..end {
            hash ^= i64::from(self.bytecodes[j as usize] as i8);
        }
        ((hash >> 32) ^ hash) as i32
    }

    // java: BytecodeBuffer.java:73 clear()
    pub fn clear(&mut self) {
        self.pos = 0;
        self.size = 0;
    }
    // java: BytecodeBuffer.java:79 pos()
    pub fn pos(&self) -> i32 {
        self.pos
    }
    // java: BytecodeBuffer.java:84 size()
    pub fn size(&self) -> i32 {
        self.size
    }
    /// Drops the last `count` written bytes (they stay in the array, as in
    /// Java, until overwritten).
    // java: BytecodeBuffer.java:89 delete(int)
    pub fn delete(&mut self, count: i32) {
        self.size -= count;
    }
    /// Writes one byte at `size` (overwriting what `delete` left behind).
    // java: n/a — Java's `bytecodes[size++] = (byte) v` after resize
    fn put(&mut self, b: u8) {
        let at = self.size as usize;
        match at.cmp(&self.bytecodes.len()) {
            std::cmp::Ordering::Less => self.bytecodes[at] = b,
            std::cmp::Ordering::Equal => self.bytecodes.push(b),
            std::cmp::Ordering::Greater => {
                panic!("asc: BytecodeBuffer size {at} past its array")
            }
        }
        self.size += 1;
    }
    // java: BytecodeBuffer.java:94 writeS8(int)
    pub fn write_s8(&mut self, v: i32) {
        WriteExt::write_s8(self, v);
    }
    // java: BytecodeBuffer.java:99 writeU8(int)
    pub fn write_u8(&mut self, v: i32) {
        WriteExt::write_u8(self, v);
    }
    // java: BytecodeBuffer.java:105 writeU8(int, int)
    pub fn write_u8_at(&mut self, pos: i32, v: i32) {
        self.bytecodes[pos as usize] = v as u8;
    }
    // java: BytecodeBuffer.java:110 writeU16(int)
    pub fn write_u16(&mut self, v: i32) {
        WriteExt::write_u16(self, v);
    }
    // java: BytecodeBuffer.java:117 writeS24(int)
    pub fn write_s24(&mut self, v: i32) {
        WriteExt::write_s24(self, v);
    }
    // java: BytecodeBuffer.java:122 writeS24(int, int)
    pub fn write_s24_at(&mut self, pos: i32, v: i32) {
        let pos = pos as usize;
        self.bytecodes[pos] = v as u8;
        self.bytecodes[pos + 1] = (v >> 8) as u8;
        self.bytecodes[pos + 2] = (v >> 16) as u8;
    }
    // java: BytecodeBuffer.java:129 writeU24(int)
    pub fn write_u24(&mut self, v: i32) {
        WriteExt::write_u24(self, v);
    }
    // java: BytecodeBuffer.java:137 writeU32(long)
    pub fn write_u32(&mut self, v: i64) {
        WriteExt::write_u32(self, v);
    }
    // java: BytecodeBuffer.java:176 writeDouble(double)
    pub fn write_double(&mut self, v: f64) {
        WriteExt::write_double(self, v);
    }
    /// Appends `b.bytecodes[start..end]`.
    // java: BytecodeBuffer.java:195 writeBytes(BytecodeBuffer, int, int)
    pub fn write_bytes(&mut self, b: &BytecodeBuffer, start: i32, end: i32) {
        self.write_slice(&b.bytecodes[start as usize..end as usize]);
    }
    /// Appends `bytes` (`writeBytes` from a buffer that is not a
    /// `BytecodeBuffer` in Rust).
    // java: BytecodeBuffer.java:195 writeBytes(BytecodeBuffer, int, int)
    pub fn write_slice(&mut self, bytes: &[u8]) {
        self.resize(bytes.len() as i32);
        for &b in bytes {
            self.put(b);
        }
    }
    /// Capacity only: Java grows the array by half; `Vec` manages its own.
    // java: BytecodeBuffer.java:204 resize(int)
    pub fn resize(&mut self, increment: i32) {
        self.bytecodes.reserve(increment.max(0) as usize);
    }
    // java: BytecodeBuffer.java:214 readU8()
    pub fn read_u8(&mut self) -> Result<i32, DecodeError> {
        self.read_with(|r| r.read_u8())
    }
    // java: BytecodeBuffer.java:221 readU8(int)
    pub fn read_u8_at(&self, pos: i32) -> Result<i32, DecodeError> {
        Reader::at(&self.bytecodes, pos)?.read_u8()
    }
    // java: BytecodeBuffer.java:226 readU16()
    pub fn read_u16(&mut self) -> Result<i32, DecodeError> {
        self.read_with(|r| r.read_u16())
    }
    // java: BytecodeBuffer.java:231 readU32()
    pub fn read_u32(&mut self) -> Result<i32, DecodeError> {
        self.read_with(|r| r.read_u32())
    }
    /// The `u32` at `pos`, without moving. QUIRK: computed in `int` and
    /// widened, so values `>= 2^31` come back negative.
    // java: BytecodeBuffer.java:248 readU32(int)
    pub fn read_u32_at(&self, pos: i32) -> Result<i64, DecodeError> {
        Ok(i64::from(Reader::at(&self.bytecodes, pos)?.read_u32()?))
    }
    // java: BytecodeBuffer.java:265 readS8()
    pub fn read_s8(&mut self) -> Result<i32, DecodeError> {
        self.read_with(|r| r.read_s8())
    }
    // java: BytecodeBuffer.java:272 readS24()
    pub fn read_s24(&mut self) -> Result<i32, DecodeError> {
        self.read_with(|r| r.read_s24())
    }
    // java: BytecodeBuffer.java:277 readDouble()
    pub fn read_double(&mut self) -> Result<f64, DecodeError> {
        self.read_with(|r| r.read_double())
    }
    /// Java throws `NegativeArraySizeException` for a negative length.
    // java: BytecodeBuffer.java:284 readBytes(int)
    pub fn read_bytes(&mut self, length: i32) -> Result<Vec<u8>, DecodeError> {
        let length = usize::try_from(length)
            .map_err(|_| DecodeError::new(format!("negative byte count {length}")))?;
        self.read_with(|r| r.read_bytes(length).map(<[u8]>::to_vec))
    }
    /// QUIRK: does not advance the position (see [`Reader::read_string`]).
    // java: BytecodeBuffer.java:292 readString(int)
    pub fn read_string(&self, length: i32) -> Result<String, DecodeError> {
        let length = usize::try_from(length)
            .map_err(|_| DecodeError::new(format!("negative string length {length}")))?;
        self.reader()?.read_string(length)
    }
    /// `pos += length`, unchecked and wrapping like Java's compound `int`
    /// assignment; a read at a bad position fails later.
    // java: BytecodeBuffer.java:309 skip(long)
    pub fn skip(&mut self, length: i64) {
        self.pos = (i64::from(self.pos)).wrapping_add(length) as i32;
    }
    // java: BytecodeBuffer.java:314 skipEntries(long)
    pub fn skip_entries(&mut self, entries: i64) -> Result<(), DecodeError> {
        self.read_with(|r| r.skip_entries(entries))
    }
    // java: BytecodeBuffer.java:322 seek(int)
    pub fn seek(&mut self, pos: i32) {
        self.pos = pos;
    }
    /// The ABC minor version (the first two bytes of the buffer).
    // java: BytecodeBuffer.java:365 minorVersion()
    pub fn minor_version(&self) -> Result<i32, DecodeError> {
        Reader::at(&self.bytecodes, 0)?.read_u16()
    }
}

impl WriteExt for BytecodeBuffer {
    // java: n/a — Java's `bytecodes[size++] = (byte) v`
    fn put_u8(&mut self, b: u8) {
        self.put(b);
    }
}

/// Java `ByteArrayPool` (+ `ConstantPool.NSPool`/`NSSPool`/`MultiNamePool`,
/// which differ only in the key equality of their `ByteArray` subclasses):
/// the de-duplicated byte ranges of one constant kind, each with its
/// 1-based index. PORTING.md §1 #65: `writeTo` re-sorts by index, so an
/// insertion-ordered map is exact. `K` models the Java `ByteArray.equals`:
/// the bytes themselves for the plain pools, a semantic key for
/// `NS`/`NSS`/`MN` (see `optimize::pool`); the value is the stored bytes.
///
/// ORDERING: mirrors ByteArrayPool.store/writeTo (index = insertion order);
/// do not reorder.
#[derive(Clone, Debug)]
pub struct ByteArrayPool<K> {
    /// `map` (key → bytes, in index order; the index is the position + 1)
    pub map: indexmap::IndexMap<K, Box<[u8]>>,
}

impl<K> Default for ByteArrayPool<K> {
    // java: BytecodeBuffer.java:373 ByteArrayPool()
    fn default() -> Self {
        ByteArrayPool {
            map: indexmap::IndexMap::new(),
        }
    }
}

impl<K: std::hash::Hash + Eq> ByteArrayPool<K> {
    /// Adds a new entry and returns its 1-based index (`map.size() + 1`).
    /// Java callers check [`contains`](Self::contains) first; a key that is
    /// already present keeps its index (Java would overwrite the value).
    // java: BytecodeBuffer.java:389 store(BytecodeBuffer, int, int)
    pub fn store(&mut self, key: K, bytes: &[u8]) -> i32 {
        let (i, _) = self.map.insert_full(key, bytes.into());
        i as i32 + 1
    }

    /// The 1-based index of `key`, or -1.
    // java: BytecodeBuffer.java:410 contains(BytecodeBuffer, int, int)
    pub fn contains(&self, key: &K) -> i32 {
        self.map.get_index_of(key).map_or(-1, |i| i as i32 + 1)
    }

    // java: BytecodeBuffer.java:423 clear()
    pub fn clear(&mut self) {
        self.map.clear();
    }

    /// The pool count (`size + 1`, or 0 when empty) and the entries in index
    /// order.
    // java: BytecodeBuffer.java:435 writeTo(BytecodeBuffer)
    pub fn write_to(&self, b: &mut BytecodeBuffer) {
        let size = self.map.len() as i64;
        b.write_u32(if size == 0 { 0 } else { size + 1 });
        for bytes in self.map.values() {
            b.write_slice(bytes);
        }
    }
}

/// Java `Encoder.BytecodeBuffer2`: the output buffer of one section (method
/// infos, class infos, script infos, method bodies) plus the entry count of
/// each input ABC (`sizes`), which turns (input ABC, input index) into the
/// output index.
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
    // java: Encoder.java:2968 BytecodeBuffer2.BytecodeBuffer2(int, int[])
    pub fn new(estimated_size: i32, sizes: Vec<i32>) -> Self {
        BytecodeBuffer2 {
            buf: BytecodeBuffer::with_capacity(estimated_size),
            sizes,
            estimated_size,
        }
    }

    /// The output index of entry `old_index` of input ABC `pool_index`: the
    /// entries of all earlier inputs come first.
    // java: Encoder.java:2978 BytecodeBuffer2.getIndex(int, int)
    pub fn get_index(&self, pool_index: i32, old_index: i32) -> i32 {
        prefix_sum(&self.sizes, pool_index).wrapping_add(old_index)
    }
}

/// `sizes[0] + … + sizes[pool_index - 1]` (Java `int` arithmetic).
// java: Encoder.java:2981 BytecodeBuffer2.getIndex(int, int) for (int i = 0; i < poolIndex; i++) newIndex += sizes[i];
fn prefix_sum(sizes: &[i32], pool_index: i32) -> i32 {
    let n = usize::try_from(pool_index).unwrap_or(0);
    sizes[..n].iter().fold(0i32, |a, &s| a.wrapping_add(s))
}

/// Java `Encoder.ByteArrayPool2`: the metadata pool. Byte-identical
/// `metadata_info` entries share one output index; `indexes` maps each
/// (input ABC, input index) to it.
#[derive(Clone, Debug)]
pub struct ByteArrayPool2 {
    /// The pool itself (Java `extends ByteArrayPool`).
    pub pool: ByteArrayPool<Box<[u8]>>,
    /// `size`: the total byte size of the stored entries.
    pub size: i32,
    /// `sizes`
    pub sizes: Vec<i32>,
    /// `indexes` (lookup only, PORTING.md §1 #67)
    pub indexes: LookupMap<i32, i32>,
}

impl ByteArrayPool2 {
    // java: Encoder.java:2888 ByteArrayPool2.ByteArrayPool2(int[])
    pub fn new(sizes: Vec<i32>) -> Self {
        ByteArrayPool2 {
            pool: ByteArrayPool::default(),
            size: 0,
            sizes,
            indexes: LookupMap::new(),
        }
    }

    /// Adds one encoded `metadata_info` (deduplicated by its bytes) and
    /// returns its 1-based pool index.
    // java: Encoder.java:2900 ByteArrayPool2.addByteArray(int, int, BytecodeBuffer)
    pub fn add_byte_array(&mut self, pool_index: i32, old_index: i32, ba: &BytecodeBuffer) -> i32 {
        let bytes: Box<[u8]> = ba.as_bytes().into();
        let mut index = self.pool.contains(&bytes);
        if index == -1 {
            index = self.pool.store(bytes.clone(), &bytes);
            self.size = self.size.wrapping_add(ba.size());
        }
        // ByteArrayPool is 1 based, we want zero based for metadataInfos
        self.indexes
            .insert(self.calc_index(pool_index, old_index), index - 1);
        index
    }

    // java: Encoder.java:2913 ByteArrayPool2.calcIndex(int, int)
    pub fn calc_index(&self, pool_index: i32, old_index: i32) -> i32 {
        prefix_sum(&self.sizes, pool_index).wrapping_add(old_index)
    }

    /// The 0-based output index of an input metadata entry, or -1 if it was
    /// never added.
    // java: Encoder.java:2925 ByteArrayPool2.getIndex(int, int)
    pub fn get_index(&self, pool_index: i32, old_index: i32) -> i32 {
        let new_index = self.calc_index(pool_index, old_index);
        self.indexes.get(&new_index).copied().unwrap_or(-1)
    }

    // java: Encoder.java:2932 ByteArrayPool2.size()
    pub fn size(&self) -> i32 {
        self.size
    }

    /// The `metadata_info` section: the count (**not** count + 1, unlike the
    /// constant pools), then the entries in index order.
    // java: Encoder.java:2937 ByteArrayPool2.writeTo(BytecodeBuffer)
    pub fn write_to(&self, b: &mut BytecodeBuffer) {
        b.write_u32(self.pool.map.len() as i64);
        for bytes in self.pool.map.values() {
            b.write_slice(bytes);
        }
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
    /// (Java also keeps the `Decoder[]`, only for `updateOffset(long)`'s
    /// `decoders[poolIndex].pos()`, which its caller now passes in.)
    // java: Encoder.java:2993 BytecodeBuffer3.BytecodeBuffer3(Decoder[], int)
    pub fn new(estimated_size: i32) -> Self {
        BytecodeBuffer3 {
            buf: BytecodeBuffer::with_capacity(estimated_size),
            offsets: LookupMap::new(),
        }
    }

    /// Maps the input offset `offset` to the current output size.
    // java: Encoder.java:3003 BytecodeBuffer3.mapOffsets(long)
    pub fn map_offsets(&mut self, offset: i64) {
        self.offsets.insert(offset as i32, self.buf.size());
    }

    /// The output offset of input offset `offset`. QUIRK: an unmapped offset
    /// gives 0 (Java prints "getOffset: can't match …" and the whole map to
    /// stdout; not reproduced).
    // java: Encoder.java:3011 BytecodeBuffer3.getOffset(long)
    pub fn get_offset(&self, offset: i64) -> i64 {
        self.offsets
            .get(&(offset as i32))
            .map_or(0, |&i| i64::from(i))
    }

    /// Pass 2 of a jump: patches the s24 that ends at the mapped position of
    /// the jump (`decoder_pos`, the input position after its operand) to
    /// reach the mapped `offset`. Unmapped ends (jumps in unreachable code)
    /// are left alone, as in Java.
    // java: Encoder.java:3026 BytecodeBuffer3.updateOffset(long)
    pub fn update_offset(&mut self, offset: i64, decoder_pos: i64) {
        let i = self.offsets.get(&(offset as i32)).copied();
        let p = self.offsets.get(&(decoder_pos as i32)).copied();

        if let (Some(i), Some(p)) = (i, p) {
            self.buf.write_s24_at(p - 3, i.wrapping_sub(p));
        }
    }

    /// Pass 2 of a `lookupswitch` offset: the s24 at mapped `old_offset_pos`
    /// becomes `mapped(old_target) - mapped(old_pos)`. QUIRK: if any is
    /// unmapped Java prints "updateOffset2: can't match …" and writes
    /// nothing; the print is not reproduced.
    // java: Encoder.java:3051 BytecodeBuffer3.updateOffset(long, long, long)
    pub fn update_offset_range(&mut self, old_offset_pos: i64, old_pos: i64, old_target: i64) {
        let i = self.offsets.get(&(old_target as i32)).copied();
        let p = self.offsets.get(&(old_pos as i32)).copied();
        let s = self.offsets.get(&(old_offset_pos as i32)).copied();

        if let (Some(i), Some(p), Some(s)) = (i, p, s) {
            self.buf.write_s24_at(s, i.wrapping_sub(p));
        }
    }

    // java: Encoder.java:3073 BytecodeBuffer3.clear()
    pub fn clear(&mut self) {
        self.buf.clear();
        self.offsets.clear();
    }
}
