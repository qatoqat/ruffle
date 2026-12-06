// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of the BytecodeBuffer.java read/write primitives
//!
//! The ABC byte encodings exactly as asc reads and writes them, on plain
//! slices and `Vec<u8>`:
//!
//! - [`Reader`]: a cursor over `&[u8]` with Java's `int` read semantics
//!   (`readU32` keeps only the low 4 bits of a fifth byte, `readS24` sign
//!   extends, a read past the end is an error where Java throws
//!   `ArrayIndexOutOfBoundsException`);
//! - [`WriteExt`]: the `write*` encoders on `Vec<u8>` (`writeU32`'s five-byte
//!   form for negative values, `writeDouble` through `doubleToLongBits`).
//!
//! [`crate::optimize::buffer::BytecodeBuffer`] is the Java-shaped buffer the
//! optimizer and `AbcParser` use; it is built on these primitives.

use crate::jvm;
use crate::optimize::DecodeError;

/// A read cursor over ABC bytes. Every read either returns the value or a
/// [`DecodeError`] where Java would throw; the position may be past the end
/// (Java's `skip` does not check), only a read there fails.
#[derive(Copy, Clone, Debug)]
pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    /// A reader at the start of `data`.
    // java: BytecodeBuffer.java:29 BytecodeBuffer(byte[])
    pub fn new(data: &'a [u8]) -> Self {
        Reader { data, pos: 0 }
    }

    /// A reader at `pos` (Java `seek`). A negative Java position is an error,
    /// as the next Java read would throw.
    // java: BytecodeBuffer.java:322 seek(int)
    pub fn at(data: &'a [u8], pos: i32) -> Result<Self, DecodeError> {
        let pos = usize::try_from(pos)
            .map_err(|_| DecodeError::new(format!("negative buffer position {pos}")))?;
        Ok(Reader { data, pos })
    }

    /// The current position.
    // java: BytecodeBuffer.java:79 pos()
    pub fn pos(&self) -> usize {
        self.pos
    }

    /// The underlying bytes.
    // java: n/a — accessor for the wrapped array
    pub fn data(&self) -> &'a [u8] {
        self.data
    }

    /// Moves to `pos`.
    // java: BytecodeBuffer.java:322 seek(int)
    pub fn seek(&mut self, pos: usize) {
        self.pos = pos;
    }

    /// `true` once the position is at or past the end.
    // java: n/a — end-of-input test
    pub fn is_at_end(&self) -> bool {
        self.pos >= self.data.len()
    }

    // java: BytecodeBuffer.java:221 readU8(int)
    fn byte_at(&self, pos: usize) -> Result<u8, DecodeError> {
        self.data
            .get(pos)
            .copied()
            .ok_or_else(|| DecodeError::new(format!("read past the end of the ABC at {pos}")))
    }

    // java: BytecodeBuffer.java:214 readU8()
    pub fn read_u8(&mut self) -> Result<i32, DecodeError> {
        let b = self.byte_at(self.pos)?;
        self.pos += 1;
        Ok(i32::from(b))
    }

    // java: BytecodeBuffer.java:265 readS8()
    pub fn read_s8(&mut self) -> Result<i32, DecodeError> {
        let b = self.byte_at(self.pos)?;
        self.pos += 1;
        Ok(i32::from(b as i8))
    }

    // java: BytecodeBuffer.java:226 readU16()
    pub fn read_u16(&mut self) -> Result<i32, DecodeError> {
        Ok(self.read_u8()? | (self.read_u8()? << 8))
    }

    /// The variable-length `u32`, as a Java `int`.
    ///
    /// QUIRK: Java computes in `int`, so a value `>= 2^31` comes back
    /// negative and only the low four bits of a fifth byte count.
    // java: BytecodeBuffer.java:231 readU32()
    pub fn read_u32(&mut self) -> Result<i32, DecodeError> {
        let mut result = self.read_u8()?;
        if result & 0x0000_0080 == 0 {
            return Ok(result);
        }
        result = result & 0x0000_007f | self.read_u8()? << 7;
        if result & 0x0000_4000 == 0 {
            return Ok(result);
        }
        result = result & 0x0000_3fff | self.read_u8()? << 14;
        if result & 0x0020_0000 == 0 {
            return Ok(result);
        }
        result = result & 0x001f_ffff | self.read_u8()? << 21;
        if result & 0x1000_0000 == 0 {
            return Ok(result);
        }
        // `<< 28` of a byte overflows `int` exactly as in Java.
        Ok(result & 0x0fff_ffff | self.read_u8()?.wrapping_shl(28))
    }

    // java: BytecodeBuffer.java:272 readS24()
    pub fn read_s24(&mut self) -> Result<i32, DecodeError> {
        Ok(self.read_u8()? | (self.read_u8()? << 8) | (self.read_s8()? << 16))
    }

    /// Eight little-endian bytes as a double (`Double.longBitsToDouble`).
    // java: BytecodeBuffer.java:277 readDouble()
    pub fn read_double(&mut self) -> Result<f64, DecodeError> {
        let bytes = self.read_bytes(8)?;
        let mut le = [0u8; 8];
        le.copy_from_slice(bytes);
        Ok(f64::from_bits(u64::from_le_bytes(le)))
    }

    /// `length` bytes from the position, which advances past them.
    // java: BytecodeBuffer.java:284 readBytes(int)
    pub fn read_bytes(&mut self, length: usize) -> Result<&'a [u8], DecodeError> {
        let end = self
            .pos
            .checked_add(length)
            .filter(|&end| end <= self.data.len())
            .ok_or_else(|| {
                DecodeError::new(format!(
                    "read of {length} bytes past the end of the ABC at {}",
                    self.pos
                ))
            })?;
        let bytes = &self.data[self.pos..end];
        self.pos = end;
        Ok(bytes)
    }

    /// `length` bytes decoded as UTF-8 (`new String(bytes, pos, length,
    /// "UTF8")`).
    ///
    /// QUIRK: like Java's `readString`, this does **not** advance the
    /// position (callers `skip(length)` themselves).
    ///
    /// Malformed input becomes U+FFFD per maximal subpart, which is what the
    /// JDK 8+ UTF-8 decoder and `String::from_utf8_lossy` both do (encoded
    /// surrogates are malformed in both).
    // java: BytecodeBuffer.java:292 readString(int)
    pub fn read_string(&self, length: usize) -> Result<String, DecodeError> {
        let mut peek = *self;
        let bytes = peek.read_bytes(length)?;
        Ok(String::from_utf8_lossy(bytes).into_owned())
    }

    /// Advances by `length` (Java does not check the bounds; a later read
    /// does). A negative result is an error.
    // java: BytecodeBuffer.java:309 skip(long)
    pub fn skip(&mut self, length: i64) -> Result<(), DecodeError> {
        let pos = (self.pos as i64)
            .checked_add(length)
            .and_then(|p| usize::try_from(p).ok())
            .ok_or_else(|| {
                DecodeError::new(format!(
                    "skip of {length} from {} is out of range",
                    self.pos
                ))
            })?;
        self.pos = pos;
        Ok(())
    }

    /// Skips `entries` variable-length `u32`s.
    // java: BytecodeBuffer.java:314 skipEntries(long)
    pub fn skip_entries(&mut self, entries: i64) -> Result<(), DecodeError> {
        for _ in 0..entries.max(0) {
            self.read_u32()?;
        }
        Ok(())
    }
}

/// `BytecodeBuffer.writeU32(long)`: the encoded bytes and their count.
///
/// QUIRK: a negative value (or one `>= 2^28`) takes five bytes and the fifth
/// keeps only bits 28–31; Java tests the value as a `long`.
// java: BytecodeBuffer.java:137 writeU32(long)
pub fn encode_u32(v: i64) -> ([u8; 5], usize) {
    let mut out = [0u8; 5];
    if (0..128).contains(&v) {
        out[0] = v as u8;
        (out, 1)
    } else if (0..16384).contains(&v) {
        out[0] = ((v & 0x7F) | 0x80) as u8;
        out[1] = ((v >> 7) & 0x7F) as u8;
        (out, 2)
    } else if (0..2_097_152).contains(&v) {
        out[0] = ((v & 0x7F) | 0x80) as u8;
        out[1] = ((v >> 7) | 0x80) as u8;
        out[2] = ((v >> 14) & 0x7F) as u8;
        (out, 3)
    } else if (0..268_435_456).contains(&v) {
        out[0] = ((v & 0x7F) | 0x80) as u8;
        out[1] = (v >> 7 | 0x80) as u8;
        out[2] = (v >> 14 | 0x80) as u8;
        out[3] = ((v >> 21) & 0x7F) as u8;
        (out, 4)
    } else {
        out[0] = ((v & 0x7F) | 0x80) as u8;
        out[1] = (v >> 7 | 0x80) as u8;
        out[2] = (v >> 14 | 0x80) as u8;
        out[3] = (v >> 21 | 0x80) as u8;
        out[4] = ((v >> 28) & 0x0F) as u8;
        (out, 5)
    }
}

/// The `BytecodeBuffer.write*` encoders on a byte vector. Values are Java
/// `int`s (or `long`/`double`), truncated as Java's `(byte)` casts do.
pub trait WriteExt {
    /// Appends one byte.
    // java: n/a — the primitive the encoders below are built on
    fn put_u8(&mut self, b: u8);

    // java: BytecodeBuffer.java:99 writeU8(int)
    fn write_u8(&mut self, v: i32) {
        self.put_u8(v as u8);
    }

    // java: BytecodeBuffer.java:94 writeS8(int)
    fn write_s8(&mut self, v: i32) {
        self.write_u8(v);
    }

    // java: BytecodeBuffer.java:110 writeU16(int)
    fn write_u16(&mut self, v: i32) {
        self.put_u8(v as u8);
        self.put_u8((v >> 8) as u8);
    }

    // java: BytecodeBuffer.java:129 writeU24(int)
    fn write_u24(&mut self, v: i32) {
        self.put_u8(v as u8);
        self.put_u8((v >> 8) as u8);
        self.put_u8((v >> 16) as u8);
    }

    // java: BytecodeBuffer.java:117 writeS24(int)
    fn write_s24(&mut self, v: i32) {
        self.write_u24(v);
    }

    // java: BytecodeBuffer.java:137 writeU32(long)
    fn write_u32(&mut self, v: i64) {
        let (bytes, len) = encode_u32(v);
        for &b in &bytes[..len] {
            self.put_u8(b);
        }
    }

    /// Eight little-endian bytes of `Double.doubleToLongBits(v)` (NaN is
    /// canonicalised).
    // java: BytecodeBuffer.java:176 writeDouble(double)
    fn write_double(&mut self, v: f64) {
        for b in jvm::double_to_long_bits(v).to_le_bytes() {
            self.put_u8(b);
        }
    }
}

impl WriteExt for Vec<u8> {
    // java: n/a — Vec append
    fn put_u8(&mut self, b: u8) {
        self.push(b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u32_bytes(v: i64) -> Vec<u8> {
        let mut out = Vec::new();
        out.write_u32(v);
        out
    }

    #[test]
    fn write_u32_matches_java() {
        assert_eq!(u32_bytes(0), [0x00]);
        assert_eq!(u32_bytes(127), [0x7f]);
        assert_eq!(u32_bytes(128), [0x80, 0x01]);
        assert_eq!(u32_bytes(16383), [0xff, 0x7f]);
        assert_eq!(u32_bytes(16384), [0x80, 0x80, 0x01]);
        assert_eq!(u32_bytes(2_097_152), [0x80, 0x80, 0x80, 0x01]);
        assert_eq!(u32_bytes(268_435_456), [0x80, 0x80, 0x80, 0x80, 0x01]);
        assert_eq!(u32_bytes(0xffff_ffff), [0xff, 0xff, 0xff, 0xff, 0x0f]);
        // Java `writeU32(-1)` (an `int` widened to `long`)
        assert_eq!(u32_bytes(-1), [0xff, 0xff, 0xff, 0xff, 0x0f]);
    }

    #[test]
    fn read_u32_round_trips_and_wraps() {
        for v in [
            0i64,
            1,
            127,
            128,
            300,
            16383,
            16384,
            2_097_151,
            2_097_152,
            0x0fff_ffff,
        ] {
            let bytes = u32_bytes(v);
            let mut r = Reader::new(&bytes);
            assert_eq!(r.read_u32().unwrap() as i64, v);
            assert!(r.is_at_end());
        }
        // 0xffffffff reads back as Java int -1
        let bytes = u32_bytes(0xffff_ffff);
        assert_eq!(Reader::new(&bytes).read_u32().unwrap(), -1);
        // Only the low 4 bits of the fifth byte count (Java `<< 28` on int).
        let mut r = Reader::new(&[0x80, 0x80, 0x80, 0x80, 0xf1]);
        assert_eq!(r.read_u32().unwrap(), 0x1000_0000);
    }

    #[test]
    fn read_s24_sign_extends() {
        assert_eq!(Reader::new(&[0xfd, 0xff, 0xff]).read_s24().unwrap(), -3);
        assert_eq!(Reader::new(&[0x03, 0x00, 0x00]).read_s24().unwrap(), 3);
        assert_eq!(
            Reader::new(&[0x00, 0x00, 0x80]).read_s24().unwrap(),
            -0x80_0000
        );
        let mut out = Vec::new();
        out.write_s24(-3);
        assert_eq!(out, [0xfd, 0xff, 0xff]);
    }

    #[test]
    fn doubles_are_little_endian() {
        let mut out = Vec::new();
        out.write_double(1.0);
        assert_eq!(out, [0, 0, 0, 0, 0, 0, 0xf0, 0x3f]);
        assert_eq!(Reader::new(&out).read_double().unwrap(), 1.0);
        let mut nan = Vec::new();
        nan.write_double(f64::from_bits(0xfff8_0000_0000_0001));
        assert_eq!(nan, [0, 0, 0, 0, 0, 0, 0xf8, 0x7f]);
    }

    #[test]
    fn read_string_does_not_advance() {
        let data = b"\x03abc";
        let mut r = Reader::new(data);
        let len = r.read_u32().unwrap() as usize;
        assert_eq!(r.read_string(len).unwrap(), "abc");
        assert_eq!(r.pos(), 1);
        r.skip(len as i64).unwrap();
        assert!(r.is_at_end());
        // Malformed UTF-8 (an encoded surrogate) becomes U+FFFD per byte.
        let bad = [0xed, 0xa0, 0x80];
        assert_eq!(
            Reader::new(&bad).read_string(3).unwrap(),
            "\u{fffd}\u{fffd}\u{fffd}"
        );
    }

    #[test]
    fn reads_past_the_end_fail() {
        let mut r = Reader::new(&[0x80]);
        assert!(r.read_u32().is_err());
        assert!(Reader::new(&[1, 2]).read_bytes(3).is_err());
        assert!(Reader::at(&[1], -1).is_err());
        let mut r = Reader::new(&[1]);
        r.skip(5).unwrap();
        assert!(r.read_u8().is_err());
        assert!(r.skip(-10).is_err());
    }

    /// `BytecodeBuffer` (optimize::buffer) is the Java-shaped wrapper of these
    /// primitives.
    #[test]
    fn bytecode_buffer_reads_writes_and_deletes_like_java() {
        use crate::optimize::buffer::BytecodeBuffer;

        let mut b = BytecodeBuffer::with_capacity(0);
        b.write_u32(300);
        b.write_u8(7);
        b.write_s24(-2);
        assert_eq!(b.as_bytes(), [0xac, 0x02, 7, 0xfe, 0xff, 0xff]);
        // `delete` only moves `size`; the next write overwrites.
        b.delete(3);
        b.write_u16(0x0102);
        assert_eq!(b.as_bytes(), [0xac, 0x02, 7, 0x02, 0x01]);
        b.write_s24_at(2, 0x030201);
        assert_eq!(b.as_bytes(), [0xac, 0x02, 0x01, 0x02, 0x03]);

        let mut r = BytecodeBuffer::from_bytes(b.as_bytes().to_vec());
        assert_eq!(r.read_u32().unwrap(), 300);
        assert_eq!(r.pos, 2);
        assert_eq!(r.read_u32_at(0).unwrap(), 300);
        assert_eq!(r.read_u8_at(4).unwrap(), 3);
        assert_eq!(r.minor_version().unwrap(), 0x02ac);
        r.skip(-5);
        assert!(r.read_u8().is_err());
        r.seek(2);
        assert_eq!(r.read_bytes(3).unwrap(), [1, 2, 3]);
        assert!(r.read_bytes(-1).is_err());

        let other = BytecodeBuffer::from_bytes(vec![9, 0x02, 0x01]);
        assert!(!r.same(&other, 1, 3, 0, 2));
        assert!(r.same(&other, 3, 4, 1, 2));
        // Java: hash = 1234 ^ each signed byte; (int)((hash >> 32) ^ hash)
        assert_eq!(other.hash_code(0, 3), 1234 ^ 9 ^ 2 ^ 1);
        let neg = BytecodeBuffer::from_bytes(vec![0xff]);
        assert_eq!(
            neg.hash_code(0, 1),
            ((1234i64 ^ -1) >> 32 ^ (1234i64 ^ -1)) as i32
        );
    }
}
