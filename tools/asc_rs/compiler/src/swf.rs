// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of SwfMaker.java and `Compiler.makeSwf` (`-swf`).
//!
//! `-swf classname,width,height[,fps]` wraps the ABC in a one-frame SWF:
//! the header, `FileAttributes`, (with `,-g`) `EnableDebugger2` and
//! `DebugID`, `DoABC`, (with a class name) `SymbolClass`, `ShowFrame`. The
//! jar matches the source here (`jar_dump.py diff --all --class SwfMaker`:
//! no findings).
//!
//! Java's `ByteList` with a write cursor becomes a `Vec<u8>` that only grows
//! at its end; the two places where `SwfMaker` moves the cursor back (a
//! tag's header in `FinishTag`, the file length) patch bytes in place.
//! The quirks that decide the bytes are kept:
//! - `PutBits` does not mask its value (`0xFFFFFFFF >> k` is the int `-1`
//!   shifted arithmetically, so the mask is `-1`): a negative or oversized
//!   value ORs its high bits into the bits already in the byte buffer.
//! - `FinishTag` ORs the length of a short tag into the code without
//!   checking that it fits in 6 bits (a class name of 58 bytes or more).
//! - Width and height times 20 wrap as Java `int`s.

use std::fmt;
use std::path::PathBuf;

/// `SwfMaker.stagShowFrame`
const TAG_SHOW_FRAME: u16 = 1;
/// `SwfMaker.stagDebugID`: a unique ID to match up the SWF with its SWD.
const TAG_DEBUG_ID: u16 = 63;
/// `SwfMaker.stagEnableDebugger2`: this movie may be debugged.
const TAG_ENABLE_DEBUGGER2: u16 = 64;
/// `SwfMaker.stagFileAttributes`
const TAG_FILE_ATTRIBUTES: u16 = 69;
/// `SwfMaker.stagDoABC`
const TAG_DO_ABC: u16 = 72;
/// `SwfMaker.stagSymbolClass`
const TAG_SYMBOL_CLASS: u16 = 76;

/// `SwfMaker.swfFlagsUseNetwork`: a local SWF gets network access instead
/// of local access.
pub const FLAG_USE_NETWORK: u32 = 0x0000_0001;
/// `SwfMaker.swfFlagsAS3`: the SWF contains AVM+ bytecode.
pub const FLAG_AS3: u32 = 0x0000_0008;
/// `SwfMaker.swfFlagsBrokerLocalConnection`
pub const FLAG_BROKER_LOCAL_CONNECTION: u32 = 0x0000_4000;
/// `SwfMaker.swfFlagsBrokerProductManager`
pub const FLAG_BROKER_PRODUCT_MANAGER: u32 = 0x0000_8000;

/// The `DebugID` asc writes into every debuggable SWF.
const DEBUG_ID: [u8; 16] = [
    0xCA, 0x49, 0x96, 0xC7, 0x57, 0x8E, 0x20, 0x02, 0xDD, 0x92, 0xA6, 0x3F, 0x18, 0x78, 0xC5, 0xBC,
];

/// The `-swf` argument, read as `SwfMaker.EncodeABC` reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwfSpec {
    /// The document class (`SymbolClass` id 0); `None` with only
    /// `width,height`.
    pub class_name: Option<String>,
    pub width: i32,
    pub height: i32,
    /// Frames per second (default 12).
    pub fps: i32,
    /// `,-g`: `EnableDebugger2` and `DebugID` tags.
    pub debug: bool,
    /// `FileAttributes` flags besides [`FLAG_AS3`]: `,-usenetwork`,
    /// `,-brokerLocalConnection`, `,-brokerProductManager`.
    pub flags: u32,
}

/// Why `-swf` made no SWF.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SwfError {
    /// Not 2, 3 or 4 fields. `Compiler.makeSwf` prints the message
    /// ([`fmt::Display`]), writes nothing, and the compile goes on.
    Invalid,
    /// A width, height or fps field that `Integer.parseInt` rejects. The
    /// `NumberFormatException` escapes `main`: asc stops (exit status 1)
    /// after the ABC was written (`Main`) or before anything was
    /// (`ScriptCompiler`). `Display` is the exception's `toString()`.
    NotANumber(String),
}

impl fmt::Display for SwfError {
    // java: Compiler.java:518 makeSwf(…) (message) + JDK NumberFormatException.forInputString(String)
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SwfError::Invalid => {
                f.write_str("ERROR: invalid -swf options, should be classname,width,height")
            }
            SwfError::NotANumber(s) => write!(
                f,
                "java.lang.NumberFormatException: For input string: \"{s}\""
            ),
        }
    }
}

impl std::error::Error for SwfError {}

/// A SWF asc writes, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwfFile {
    /// `<dir>/<scriptname>.swf`: next to the ABC for `Main`, in the
    /// canonical output directory for `ScriptCompiler`.
    pub path: PathBuf,
    pub bytes: Vec<u8>,
}

impl SwfFile {
    /// `Compiler.makeSwf`'s report: `<name>.swf, N bytes written`.
    // java: Compiler.java:547 makeSwf(Context, ByteList, String, String, String) (report)
    pub fn bytes_written(&self) -> String {
        let name = self
            .path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        format!("{name}, {} bytes written", self.bytes.len())
    }
}

/// `Integer.parseInt` for the fields that reach it (a `StringTokenizer`
/// never gives an empty token).
// java: n/a — JDK Integer.parseInt(String). Known deviation: Java also
// accepts non-ASCII Unicode decimal digits (`Character.digit`).
fn parse_int(s: &str) -> Result<i32, SwfError> {
    let digits = s.strip_prefix(['-', '+']).unwrap_or(s);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(SwfError::NotANumber(s.to_owned()));
    }
    s.parse::<i32>()
        .map_err(|_| SwfError::NotANumber(s.to_owned()))
}

/// Removes the first `flag` from `options`, as `EncodeABC` does with
/// `indexOf` and two `substring`s; `true` if there was one.
// java: SwfMaker.java:238 EncodeABC(ByteList, String) (`options.indexOf(",-g")` …)
fn take_flag(options: &mut String, flag: &str) -> bool {
    match options.find(flag) {
        Some(at) => {
            options.replace_range(at..at + flag.len(), "");
            true
        }
        None => false,
    }
}

impl SwfSpec {
    /// The option part of `SwfMaker.EncodeABC`: strip `,-g`,
    /// `,-usenetwork`, `,-brokerLocalConnection` and
    /// `,-brokerProductManager` (the first of each, in that order), then
    /// split the rest at commas (empty fields skipped, as
    /// `StringTokenizer`) into `[classname,]width,height[,fps]`.
    // java: SwfMaker.java:228 EncodeABC(ByteList, String) (up to the switch)
    pub fn parse(options: &str) -> Result<SwfSpec, SwfError> {
        let mut options = options.to_owned();
        let debug = take_flag(&mut options, ",-g");
        let mut flags = 0;
        if take_flag(&mut options, ",-usenetwork") {
            flags |= FLAG_USE_NETWORK;
        }
        if take_flag(&mut options, ",-brokerLocalConnection") {
            flags |= FLAG_BROKER_LOCAL_CONNECTION;
        }
        if take_flag(&mut options, ",-brokerProductManager") {
            flags |= FLAG_BROKER_PRODUCT_MANAGER;
        }
        let tokens: Vec<&str> = options.split(',').filter(|t| !t.is_empty()).collect();
        let (class_name, width, height, fps) = match tokens[..] {
            [w, h] => (None, w, h, None),
            [c, w, h] => (Some(c), w, h, None),
            [c, w, h, fps] => (Some(c), w, h, Some(fps)),
            _ => return Err(SwfError::Invalid),
        };
        Ok(SwfSpec {
            class_name: class_name.map(str::to_owned),
            width: parse_int(width)?,
            height: parse_int(height)?,
            fps: fps.map_or(Ok(12), parse_int)?,
            debug,
            flags,
        })
    }

    /// The SWF around `abc` (`SwfMaker.EncodeABC` after the options).
    /// `version` is `SwfMaker.swf_version`: 10 when compiling for AVM2
    /// (asc's default), 9 otherwise ([`swf_version`]).
    // java: SwfMaker.java:228 EncodeABC(ByteList, String) (from the header on)
    pub fn encode(&self, abc: &[u8], version: u8) -> Vec<u8> {
        let mut w = SwfWriter::default();
        w.bytes.extend_from_slice(b"FWS");
        w.bytes.push(version);
        w.put_dword(0); // the file length, set at the end

        w.put_rect(Rect {
            xmin: 0,
            xmax: self.width.wrapping_mul(20),
            ymin: 0,
            ymax: self.height.wrapping_mul(20),
        });
        w.put_word(self.fps << 8); // frame rate (8.8 fixed point)
        w.put_word(1); // frame count

        let tag = w.start_tag(TAG_FILE_ATTRIBUTES, false);
        w.put_dword((FLAG_AS3 | self.flags) as i32);
        w.finish_tag(tag);

        if self.debug {
            let tag = w.start_tag(TAG_ENABLE_DEBUGGER2, false);
            w.put_word(0x1975);
            w.put_string(""); // the password hash
            w.finish_tag(tag);

            let tag = w.start_tag(TAG_DEBUG_ID, false);
            w.bytes.extend_from_slice(&DEBUG_ID);
            w.finish_tag(tag);
        }

        let tag = w.start_tag(TAG_DO_ABC, true);
        w.bytes.extend_from_slice(abc);
        w.finish_tag(tag);

        if let Some(class_name) = &self.class_name {
            let tag = w.start_tag(TAG_SYMBOL_CLASS, false);
            w.put_word(1); // one symbol
            w.put_word(0); // character id 0: the main timeline
            w.put_string(class_name);
            w.finish_tag(tag);
        }

        let tag = w.start_tag(TAG_SHOW_FRAME, false);
        w.finish_tag(tag);

        // The file length, a Java `int`.
        let size = w.bytes.len() as i32;
        w.bytes[4..8].copy_from_slice(&size.to_le_bytes());
        w.bytes
    }
}

/// `SwfMaker.swf_version` as `Compiler.makeSwf` sets it:
/// `cx.abcVersion(Features.TARGET_AVM2) ? 10 : 9`.
// java: Compiler.java:512 makeSwf(Context, ByteList, String, String, String)
pub fn swf_version(abc_version: i32) -> u8 {
    if abc_version >= asc_sema::features::TARGET_AVM2 {
        10
    } else {
        9
    }
}

/// `Compiler.makeSwf` up to the write: parse `options` and encode `abc`.
// java: Compiler.java:512 makeSwf(Context, ByteList, String, String, String)
pub fn make_swf(abc: &[u8], options: &str, abc_version: i32) -> Result<Vec<u8>, SwfError> {
    Ok(SwfSpec::parse(options)?.encode(abc, swf_version(abc_version)))
}

/// `SwfMaker.SRECT`
struct Rect {
    xmin: i32,
    xmax: i32,
    ymin: i32,
    ymax: i32,
}

/// An open tag: where its header is and whether it has a long length.
struct OpenTag {
    code: u16,
    pos: usize,
    big: bool,
}

/// `SwfMaker`'s writer state: the bytes and the bit buffer.
struct SwfWriter {
    bytes: Vec<u8>,
    /// `bitPos`: free bits left in `bit_buf`'s low byte.
    bit_pos: i32,
    bit_buf: i32,
}

impl Default for SwfWriter {
    // java: SwfMaker.java:69 SwfMaker() + SwfMaker.java:175 InitBits()
    fn default() -> Self {
        SwfWriter {
            bytes: Vec::new(),
            bit_pos: 8,
            bit_buf: 0,
        }
    }
}

impl SwfWriter {
    // java: SwfMaker.java:109 PutWord(int)
    fn put_word(&mut self, d: i32) {
        self.bytes.extend_from_slice(&(d as u16).to_le_bytes());
    }

    // java: SwfMaker.java:116 PutDWord(int)
    fn put_dword(&mut self, d: i32) {
        self.bytes.extend_from_slice(&d.to_le_bytes());
    }

    /// `str.getBytes()` (UTF-8 here) and a NUL.
    // java: SwfMaker.java:103 PutString(String)
    fn put_string(&mut self, s: &str) {
        self.bytes.extend_from_slice(s.as_bytes());
        self.bytes.push(0);
    }

    /// A placeholder header (2 bytes, 6 for a long tag).
    // java: SwfMaker.java:125 StartTag(int, boolean)
    fn start_tag(&mut self, code: u16, big: bool) -> OpenTag {
        let tag = OpenTag {
            code,
            pos: self.bytes.len(),
            big,
        };
        self.put_word(0);
        if big {
            self.put_dword(0);
        }
        tag
    }

    /// Writes the header now that the length is known. A short tag's
    /// length is ORed into the code unchecked (`//assert(tagLen < 0x3f)`).
    // java: SwfMaker.java:138 FinishTag()
    fn finish_tag(&mut self, tag: OpenTag) {
        let header_len = if tag.big { 6 } else { 2 };
        let len = (self.bytes.len() - tag.pos - header_len) as i32;
        let code = i32::from(tag.code) << 6;
        let mut header = Vec::with_capacity(header_len);
        if tag.big {
            header.extend_from_slice(&((code | 0x3f) as u16).to_le_bytes());
            header.extend_from_slice(&len.to_le_bytes());
        } else {
            header.extend_from_slice(&((code | len) as u16).to_le_bytes());
        }
        self.bytes[tag.pos..tag.pos + header_len].copy_from_slice(&header);
    }

    /// The bits `v` needs: its bit length, for `v >= 0`.
    // java: SwfMaker.java:155 CountBits(int)
    fn count_bits(v: i32) -> i32 {
        // Java loops forever on a negative `v` (only `i32::MIN` gets here,
        // from a wrapped width or height); its bit length is 32.
        32 - v.leading_zeros() as i32
    }

    /// `max(|v|, mag)`, with Java's `-v`.
    // java: SwfMaker.java:169 CheckMag(int, int)
    fn check_mag(v: i32, mag: i32) -> i32 {
        let v = if v < 0 { v.wrapping_neg() } else { v };
        if v > mag { v } else { mag }
    }

    // java: SwfMaker.java:181 FlushBits()
    fn flush_bits(&mut self) {
        if self.bit_pos < 8 {
            self.bytes.push(self.bit_buf as u8);
        }
    }

    /// The low `n` bits of `v`, most significant first. As in Java, `v`
    /// is not masked (see the module docs).
    // java: SwfMaker.java:187 PutBits(int, int)
    fn put_bits(&mut self, v: i32, mut n: i32) {
        if n <= 0 {
            return;
        }
        loop {
            // The number of bits more than the buffer will hold.
            let s = n - self.bit_pos;
            if s <= 0 {
                // This fits in the buffer: add it and finish.
                self.bit_buf |= v.wrapping_shl((-s) as u32);
                self.bit_pos -= n;
                return;
            }
            // This fills the buffer: fill the remaining space and go on.
            self.bit_buf |= v.wrapping_shr(s as u32);
            n -= self.bit_pos;
            self.bytes.push(self.bit_buf as u8);
            self.bit_buf = 0;
            self.bit_pos = 8;
        }
    }

    /// `InitBits` and the four fields at the smallest common width (at
    /// least 15 bits, with a sign bit).
    // java: SwfMaker.java:210 PutRect(SRECT)
    fn put_rect(&mut self, r: Rect) {
        self.bit_pos = 8;
        self.bit_buf = 0;
        let ymax = if r.ymax < 0 {
            r.ymax.wrapping_neg()
        } else {
            r.ymax
        };
        let mag = Self::check_mag(
            r.xmin,
            Self::check_mag(r.xmax, Self::check_mag(r.ymin, ymax)),
        );
        let n_bits = (Self::count_bits(mag) + 1).max(15);
        self.put_bits(n_bits, 5);
        self.put_bits(r.xmin, n_bits);
        self.put_bits(r.xmax, n_bits);
        self.put_bits(r.ymin, n_bits);
        self.put_bits(r.ymax, n_bits);
        self.flush_bits();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(s: &str) -> SwfSpec {
        SwfSpec::parse(s).unwrap()
    }

    #[test]
    fn options_parse_as_encode_abc_reads_them() {
        assert_eq!(
            spec("Main,950,600,30"),
            SwfSpec {
                class_name: Some("Main".into()),
                width: 950,
                height: 600,
                fps: 30,
                debug: false,
                flags: 0,
            }
        );
        let s = spec("100,200");
        assert_eq!(
            (s.class_name, s.width, s.height, s.fps),
            (None, 100, 200, 12)
        );
        // Empty fields are skipped (StringTokenizer).
        assert_eq!(spec("A,,1,,2").class_name.as_deref(), Some("A"));
        let s = spec("A,-brokerProductManager,1,2,-g,-usenetwork");
        assert!(s.debug);
        assert_eq!(s.flags, FLAG_USE_NETWORK | FLAG_BROKER_PRODUCT_MANAGER);
        // Only the first `,-g` is stripped; the second is a field.
        assert_eq!(
            SwfSpec::parse("A,1,2,-g,-g"),
            Err(SwfError::NotANumber("-g".into()))
        );
        assert_eq!(SwfSpec::parse("A"), Err(SwfError::Invalid));
        assert_eq!(SwfSpec::parse("A,1,2,3,4"), Err(SwfError::Invalid));
        assert_eq!(
            SwfSpec::parse("A,x,2"),
            Err(SwfError::NotANumber("x".into()))
        );
        assert_eq!(
            SwfSpec::parse("A,1, 2"),
            Err(SwfError::NotANumber(" 2".into()))
        );
        assert_eq!(spec("A,+1,-2").height, -2);
        assert_eq!(
            SwfError::Invalid.to_string(),
            "ERROR: invalid -swf options, should be classname,width,height"
        );
    }

    #[test]
    fn a_minimal_swf_has_asc_s_layout() {
        let abc = [0x10, 0x00, 0x2e, 0x00];
        let swf = spec("Main,950,600,30").encode(&abc, 10);
        let expected: &[u8] = &[
            b'F', b'W', b'S', 10, 0x32, 0, 0, 0, // header, length 50
            // RECT: nBits 16, 0, 19000, 0, 12000
            0x80, 0x00, 0x02, 0x51, 0xc0, 0x00, 0x01, 0x77, 0x00, //
            0x00, 0x1e, 0x01, 0x00, // 30 fps, 1 frame
            0x44, 0x11, 0x08, 0x00, 0x00, 0x00, // FileAttributes: AS3
            0x3f, 0x12, 0x04, 0x00, 0x00, 0x00, 0x10, 0x00, 0x2e, 0x00, // DoABC (long)
            0x09, 0x13, 0x01, 0x00, 0x00, 0x00, b'M', b'a', b'i', b'n', 0, // SymbolClass
            0x40, 0x00, // ShowFrame
        ];
        assert_eq!(swf, expected);
    }

    #[test]
    fn debug_adds_the_debugger_tags() {
        let swf = spec("1,1,-g").encode(&[], 9);
        assert_eq!(swf[3], 9);
        // RECT (15 bits: 5 + 4 * 15 = 65 bits, 9 bytes), rate 12, 1 frame.
        let tags = &swf[8 + 9 + 4..];
        assert_eq!(&tags[..6], &[0x44, 0x11, 0x08, 0, 0, 0]);
        // EnableDebugger2 (3 bytes) and DebugID (16 bytes).
        assert_eq!(&tags[6..11], &[0x03, 0x10, 0x75, 0x19, 0x00]);
        assert_eq!(&tags[11..13], &[0xd0, 0x0f]);
        assert_eq!(&tags[13..29], &DEBUG_ID);
        // An empty DoABC, no SymbolClass, ShowFrame.
        assert_eq!(&tags[29..], &[0x3f, 0x12, 0, 0, 0, 0, 0x40, 0x00]);
        assert_eq!(swf.len(), 8 + 9 + 4 + 37);
    }

    #[test]
    fn put_bits_does_not_mask_negative_values() {
        // xmax = -20: nBits 15; the sign extension of the unmasked value
        // ORs ones into the last 4 bits of xmin, written before it (third
        // byte 0xff, not 0x0f). Bytes from a simulation of Java's int
        // arithmetic.
        let mut w = SwfWriter::default();
        w.put_rect(Rect {
            xmin: 0,
            xmax: -20,
            ymin: 0,
            ymax: 0,
        });
        assert_eq!(
            w.bytes,
            [0x78, 0x00, 0xff, 0xfd, 0x80, 0x00, 0x00, 0x00, 0x00]
        );
    }

    #[test]
    fn long_class_names_overflow_the_short_tag_length() {
        let name = "C".repeat(60);
        let swf = spec(&format!("{name},1,1")).encode(&[], 10);
        // SymbolClass: 4 + 61 = 65 bytes, ORed into code 76 << 6.
        let at = swf.len() - 2 - 2 - 65;
        let header = u16::from_le_bytes([swf[at], swf[at + 1]]);
        assert_eq!(header, (76 << 6) | 65);
    }

    #[test]
    fn the_version_follows_the_avm_target() {
        use asc_sema::features::{TARGET_AVM1, TARGET_AVM2};
        assert_eq!(swf_version(TARGET_AVM2), 10);
        assert_eq!(swf_version(TARGET_AVM1), 9);
    }
}
