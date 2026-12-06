// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! `InputBuffer` (InputBuffer.java): the UTF-16 source text of one file, the
//! scanner's cursor and mark, the copy-with-escapes helpers, and the line
//! table (`getLnNum`, `getColPos`, `getLineText`).
//!
//! Positions are Java `int`s counting UTF-16 code units (DESIGN.md §0.8).
//! Line numbers reach the output through `debugline` (CodeGenerator calls
//! `getLnNum`), so the line table and its binary search are ported exactly.
//!
//! Rust departures (Zone I, no observable effect):
//! - the one-entry `getLineMapIndex` cache is dropped: the lookup is a pure
//!   function of the position, and the cache's initial state (position 0 →
//!   index 0) maps to the same line and line start as the search;
//! - the line table is built on first use (as in Java) behind a `OnceCell`,
//!   so the queries take `&self`;
//! - where Java would throw `StringIndexOutOfBoundsException` (reading past
//!   the end of the text, see [`InputBuffer::char_at`]) the port reads `0`.
//!   None of those paths is reachable from well-formed scanner states.

use std::cell::OnceCell;

use crate::chars::{self, CharClass};
use crate::jvm::Wtf8Buf;

/// `Features.PASS_ESCAPES_TO_BACKEND` (Features.java): `false`, so string
/// escapes are decoded by the scanner.
const PASS_ESCAPES_TO_BACKEND: bool = false;

/// Java `InputBuffer`.
#[derive(Debug, Clone)]
pub struct InputBuffer {
    /// The source text as UTF-16 code units (Java `String text`).
    text: Vec<u16>,
    /// Scanner input cursor: the index of the next code unit to read
    /// ("current char + 1"). `len + 1` after reading past the end.
    text_pos: i32,
    /// Start of the current token (`textMark()`).
    text_mark_pos: i32,
    /// `lineMap`: the start of every line, plus a fake line at the end of
    /// the text. Built on first use.
    line_map: OnceCell<Vec<i32>>,
    /// Line number of the first line, for fragments (0 for files).
    start_line_number: i32,
    /// Source position of `text[0]`, for fragments (0 for files).
    start_source_pos: i32,
    /// The source file name, as given (`origin`).
    pub origin: String,
    /// `report_pos`: `false` makes [`Self::position_of_mark`] return `-1`
    /// (used for the `-config` code the parser scans, Parser.java:6344).
    pub report_pos: bool,
}

impl Default for InputBuffer {
    /// An empty buffer (Java's protected no-argument constructor).
    // java: InputBuffer.java:103 InputBuffer()
    fn default() -> Self {
        Self::from_utf16(Vec::new(), String::new(), 0, 0)
    }
}

impl InputBuffer {
    /// `InputBuffer(String, String)`: a buffer over already decoded text.
    // java: InputBuffer.java:88 InputBuffer(String,String)
    pub fn new(text: &str, origin: impl Into<String>) -> Self {
        Self::from_utf16(text.encode_utf16().collect(), origin.into(), 0, 0)
    }

    /// `InputBuffer(String, String, int, int)`: a fragment whose first code
    /// unit is at source position `start_pos` on line `start_line + 1`.
    // java: InputBuffer.java:95 InputBuffer(String,String,int,int)
    pub fn new_fragment(
        text: &str,
        origin: impl Into<String>,
        start_pos: i32,
        start_line: i32,
    ) -> Self {
        Self::from_utf16(
            text.encode_utf16().collect(),
            origin.into(),
            start_pos,
            start_line,
        )
    }

    /// A buffer over UTF-16 code units (`init(origin, startPos, startLine)`).
    // java: InputBuffer.java:114 init(String,int,int)
    pub fn from_utf16(text: Vec<u16>, origin: String, start_pos: i32, start_line: i32) -> Self {
        Self {
            text,
            text_pos: 0,
            text_mark_pos: 0,
            line_map: OnceCell::new(),
            start_line_number: start_line,
            start_source_pos: start_pos,
            origin,
            report_pos: true,
        }
    }

    /// `InputBuffer(InputStream, String encoding, String origin)`: decodes the
    /// file bytes as `createBuffer` does.
    // java: InputBuffer.java:81 InputBuffer(InputStream,String,String)
    pub fn from_bytes(bytes: &[u8], encoding: Option<&str>, origin: impl Into<String>) -> Self {
        Self::from_utf16(create_buffer(bytes, encoding), origin.into(), 0, 0)
    }

    /// `source()`: the whole text.
    // java: InputBuffer.java:299 source()
    pub fn source(&self) -> &[u16] {
        &self.text
    }

    /// The text length in UTF-16 code units.
    pub fn len(&self) -> usize {
        self.text.len()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// `text.charAt(i)`, reading `0` outside the text where Java would throw.
    fn char_at(&self, i: i32) -> u16 {
        usize::try_from(i)
            .ok()
            .and_then(|i| self.text.get(i))
            .copied()
            .unwrap_or(0)
    }

    fn text_len(&self) -> i32 {
        i32::try_from(self.text.len()).expect("asc: source text longer than 2^31 code units")
    }

    // -- scanner cursor ------------------------------------------------------

    /// `textMark()`: marks the code unit just read as the token start.
    // java: InputBuffer.java:313 textMark()
    pub fn text_mark(&mut self) -> i32 {
        self.text_mark_pos = self.text_pos - 1;
        self.text_mark_pos
    }

    /// `textPos()`: the cursor (index of the next code unit to read).
    // java: InputBuffer.java:324 textPos()
    pub fn text_pos(&self) -> i32 {
        self.text_pos
    }

    /// `nextchar()`: the next code unit, or `0` at the end of the text (the
    /// cursor then sits at `len + 1`, so that one `retract` lands on `len`).
    // java: InputBuffer.java:335 nextchar()
    pub fn next_char(&mut self) -> u16 {
        if self.text_pos >= self.text_len() {
            self.text_pos = self.text_len() + 1;
            return 0;
        }
        let c = self.char_at(self.text_pos);
        self.text_pos += 1;
        c
    }

    /// `retract()`: steps the cursor back one code unit.
    // java: InputBuffer.java:350 retract()
    pub fn retract(&mut self) {
        if self.text_pos > 0 {
            self.text_pos -= 1;
        }
    }

    /// `nextcharClass(c, advance)`: the class of `c`, where a `\uXXXX` escape
    /// starting at `c == '\\'` stands for the escaped character. With
    /// `advance`, the cursor moves past the escape (5 code units), or past
    /// one code unit if the escape is invalid.
    // java: InputBuffer.java:408 nextcharClass(char,boolean)
    pub fn next_char_class(&mut self, c: u16, advance: bool) -> CharClass {
        let mut c = c;
        let mut distance = 0;
        // QUIRK: Java throws if the backslash is the last code unit.
        if c == u16::from(b'\\') && self.char_at(self.text_pos) == u16::from(b'u') {
            let mut this_char: u32 = 0;
            let mut y = self.text_pos + 1;
            while y < self.text_pos + 5 && y < self.text_len() {
                let Some(digit) = chars::digit(self.char_at(y), 16) else {
                    break;
                };
                this_char = (this_char << 4) + digit;
                y += 1;
            }
            if y == self.text_pos + 5 && chars::is_defined(this_char as u16) {
                c = this_char as u16;
                distance = 5;
            } else {
                // Eat one on error, "to be consistent with asc-test expected
                // error print" (Java comment).
                distance = 1;
            }
        }
        if advance {
            self.text_pos += distance;
        }
        chars::char_class(c)
    }

    /// `positionOfNext()`: the source position of the cursor.
    // java: InputBuffer.java:450 positionOfNext()
    pub fn position_of_next(&self) -> i32 {
        self.text_pos + self.start_source_pos
    }

    /// `positionOfMark()`: the source position of the current token start,
    /// or `-1` when positions are not reported.
    // java: InputBuffer.java:461 positionOfMark()
    pub fn position_of_mark(&self) -> i32 {
        if !self.report_pos {
            return -1;
        }
        self.text_mark_pos + self.start_source_pos
    }

    // -- copies ----------------------------------------------------------------

    /// `text.substring(from, to)` as WTF-8.
    fn substring(&self, from: i32, to: i32) -> Wtf8Buf {
        let len = self.text_len();
        let from = from.clamp(0, len) as usize;
        let to = to.clamp(0, len) as usize;
        Wtf8Buf::from_utf16(self.text.get(from..to).unwrap_or(&[]))
    }

    // java: InputBuffer.java:478 has_escape(String,int,int)
    fn has_escape(&self, from: i32, to: i32) -> bool {
        (from..to).any(|i| self.char_at(i) == u16::from(b'\\'))
    }

    // java: InputBuffer.java:490 has_u_escape(String,int,int)
    fn has_u_escape(&self, from: i32, to: i32) -> bool {
        (from..to)
            .any(|i| self.char_at(i) == u16::from(b'\\') && self.char_at(i + 1) == u16::from(b'u'))
    }

    /// The value of a `\uXXXX` escape whose backslash is at `i`, if it has
    /// four hex digits (looking no further than `to`) and names a defined
    /// character. Shared by `escapeUnicode` and `escapeString`.
    fn u_escape_at(&self, i: i32, to: i32) -> Option<u16> {
        let mut this_char: u32 = 0;
        let mut y = i + 2;
        while y < i + 6 && y < to + 1 {
            let Some(digit) = chars::digit(self.char_at(y), 16) else {
                break;
            };
            this_char = (this_char << 4) + digit;
            y += 1;
        }
        (y == i + 6 && chars::is_defined(this_char as u16)).then_some(this_char as u16)
    }

    /// `escapeUnicode`: `text[from..to]` with `\uXXXX` escapes decoded. An
    /// invalid escape drops the backslash (`\u` becomes `u`).
    // java: InputBuffer.java:503 escapeUnicode(String,int,int)
    fn escape_unicode(&self, from: i32, to: i32) -> Wtf8Buf {
        if !self.has_u_escape(from, to) {
            return self.substring(from, to);
        }
        let mut buf: Vec<u16> = Vec::with_capacity((to - from).max(0) as usize);
        let mut i = from;
        while i < to {
            let mut c = self.char_at(i);
            if c == u16::from(b'\\') && self.char_at(i + 1) == u16::from(b'u') {
                match self.u_escape_at(i, to) {
                    Some(v) => {
                        c = v;
                        i += 5;
                    }
                    None => {
                        i += 1;
                        c = self.char_at(i);
                    }
                }
            }
            buf.push(c);
            i += 1;
        }
        Wtf8Buf::from_utf16(&buf)
    }

    /// `escapeString`: `text[from..to]` with string escapes decoded. The
    /// quotes stay; an escaped quote is dropped together with its backslash
    /// (QUIRK: Java `continue`s without appending), and an escaped line
    /// terminator is stripped.
    // java: InputBuffer.java:554 escapeString(String,int,int)
    fn escape_string(&self, from: i32, to: i32) -> Wtf8Buf {
        if !self.has_escape(from, to) {
            return self.substring(from, to);
        }
        let mut buf: Vec<u16> = Vec::with_capacity((to - from).max(0) as usize);
        let mut i = from;
        while i < to {
            let mut c = self.char_at(i);
            if c == u16::from(b'\\') {
                let c2 = self.char_at(i + 1);
                match c2 {
                    // QUIRK: `\'` and `\"` skip only the backslash; the quote
                    // itself is appended by the next iteration.
                    0x27 | 0x22 => {
                        i += 1;
                        continue;
                    }
                    // Strip escaped newlines (`\r` falls through to `\n`).
                    0x0D | 0x0A => {
                        if c2 == 0x0D && self.char_at(i + 2) == 0x0A {
                            i += 1;
                        }
                        i += 2;
                        continue;
                    }
                    0x5C => {
                        c = u16::from(b'\\');
                        i += 1;
                    }
                    0x75 => match self.u_escape_at(i, to) {
                        Some(v) => {
                            c = v;
                            i += 5;
                        }
                        None => {
                            i += 1;
                            c = self.char_at(i);
                        }
                    },
                    _ if PASS_ESCAPES_TO_BACKEND => {
                        i += 1;
                        c = self.char_at(i);
                    }
                    0x62 => {
                        c = 0x08;
                        i += 1;
                    }
                    0x66 => {
                        c = 0x0C;
                        i += 1;
                    }
                    0x6E => {
                        c = 0x0A;
                        i += 1;
                    }
                    0x72 => {
                        c = 0x0D;
                        i += 1;
                    }
                    0x74 => {
                        c = 0x09;
                        i += 1;
                    }
                    0x76 => {
                        c = 0x0B;
                        i += 1;
                    }
                    0x78 => {
                        let d1 = chars::digit(self.char_at(i + 2), 16);
                        let d2 = chars::digit(self.char_at(i + 3), 16);
                        match (i + 4 > to, d1, d2) {
                            (false, Some(d1), Some(d2)) => {
                                i += 3;
                                c = ((d1 << 4) + d2) as u16;
                            }
                            _ => {
                                i += 1;
                                c = u16::from(b'x');
                            }
                        }
                    }
                    _ => {
                        i += 1;
                        c = self.char_at(i);
                    }
                }
            }
            buf.push(c);
            i += 1;
        }
        Wtf8Buf::from_utf16(&buf)
    }

    /// `copy()`: the text from the mark to the cursor.
    // java: InputBuffer.java:690 copy()
    pub fn copy(&self) -> Wtf8Buf {
        self.substring(self.text_mark_pos, self.text_pos)
    }

    /// `copyReplaceStringEscapes(needs_escape)`.
    // java: InputBuffer.java:697 copyReplaceStringEscapes(boolean)
    pub fn copy_replace_string_escapes(&self, needs_escape: bool) -> Wtf8Buf {
        if needs_escape {
            return self.escape_string(self.text_mark_pos, self.text_pos);
        }
        self.substring(self.text_mark_pos, self.text_pos)
    }

    /// `substringReplaceUnicodeEscapes(begin, end)`: `None` for an empty or
    /// negative range ("on purpose. xml cons doesn't always check").
    // java: InputBuffer.java:707 substringReplaceUnicodeEscapes(int,int)
    pub fn substring_replace_unicode_escapes(&self, begin: i32, end: i32) -> Option<Wtf8Buf> {
        if end - begin <= 0 {
            return None;
        }
        Some(self.escape_unicode(begin, end))
    }

    /// `copyReplaceUnicodeEscapes()` and `copyReplaceUnicodeEscapes(boolean)`
    /// (the former is this with `true`).
    // java: InputBuffer.java:724 copyReplaceUnicodeEscapes(boolean) + :717
    pub fn copy_replace_unicode_escapes(&self, needs_escape: bool) -> Wtf8Buf {
        if needs_escape {
            return self.escape_unicode(self.text_mark_pos, self.text_pos);
        }
        self.substring(self.text_mark_pos, self.text_pos)
    }

    // -- line table ------------------------------------------------------------

    /// `buildLineMap(text, text.length())`: the start of every line (a line
    /// ends after `\n`, `\r` or `\r\n`), plus the end of the text as a fake
    /// last line.
    // java: InputBuffer.java:206 buildLineMap(String,int)
    fn line_map(&self) -> &[i32] {
        self.line_map.get_or_init(|| {
            let src = &self.text;
            let max = src.len();
            let mut lb = Vec::new();
            let mut pos = 0;
            while pos < max {
                lb.push(pos as i32);
                loop {
                    let ch = src[pos];
                    if ch == 0x0D || ch == 0x0A {
                        if ch == 0x0D && pos + 1 < max && src[pos + 1] == 0x0A {
                            pos += 2;
                        } else {
                            pos += 1;
                        }
                        break;
                    }
                    pos += 1;
                    if pos >= max {
                        break;
                    }
                }
            }
            lb.push(pos as i32); // fake line at EOF
            lb
        })
    }

    /// `getLineMapIndex(srcPos)`: the 1-based line of `src_pos` by binary
    /// search over the line starts; 0 for a position before the text.
    // java: InputBuffer.java:241 getLineMapIndex(int)
    fn get_line_map_index(&self, src_pos: i32) -> usize {
        let pos = src_pos - self.start_source_pos;
        if pos < 0 {
            return 0;
        }
        let line_map = self.line_map();
        let mut low: i32 = 0;
        let mut high: i32 = line_map.len() as i32 - 1;
        while low <= high {
            let mid = (low + high) >> 1;
            let mid_pos = line_map[mid as usize];
            if mid_pos < pos {
                low = mid + 1;
            } else if mid_pos > pos {
                high = mid - 1;
            } else {
                return mid as usize + 1;
            }
        }
        low as usize
    }

    /// `getLnNum(srcPos)`: the 1-based line number of a source position.
    // java: InputBuffer.java:277 getLnNum(int)
    pub fn get_ln_num(&self, src_pos: i32) -> i32 {
        let l = self.get_line_map_index(src_pos).max(1);
        l as i32 + self.start_line_number
    }

    /// `getLineStartPos(srcPos)`: the text index where the line of `src_pos`
    /// starts.
    // java: InputBuffer.java:285 getLineStartPos(int)
    pub fn get_line_start_pos(&self, src_pos: i32) -> i32 {
        let l = self.get_line_map_index(src_pos).max(1);
        let line_map = self.line_map();
        // Java asserts `l <= lineMap.length`; the search never exceeds it.
        line_map[(l - 1).min(line_map.len() - 1)]
    }

    /// `getColPos(srcPos)`: the 1-based column of a source position.
    // java: InputBuffer.java:752 getColPos(int)
    pub fn get_col_pos(&self, src_pos: i32) -> i32 {
        let start = self.get_line_start_pos(src_pos);
        (src_pos - start) + 1
    }

    /// `getLineText(srcPos)`: the line of `src_pos`, up to (not including)
    /// the first `\n`, `\r`, NUL, U+2028 or U+2029.
    // java: InputBuffer.java:765 getLineText(int)
    pub fn get_line_text(&self, src_pos: i32) -> String {
        let start = self.get_line_start_pos(src_pos);
        let mut i = start;
        while i < self.text_len() {
            let c = self.char_at(i);
            if c == 0x0A || c == 0x0D || c == 0 || c == 0x2028 || c == 0x2029 {
                break;
            }
            i += 1;
        }
        self.substring(start, i).to_string_lossy().into_owned()
    }

    /// `getLinePointer(col)`: `col - 1` dots and a caret.
    // java: InputBuffer.java:794 getLinePointer(int)
    pub fn get_line_pointer(col: i32) -> String {
        crate::diag::line_pointer(col)
    }
}

/// `createBuffer(InputStream, String)`: decodes the bytes of a source file.
///
/// A UTF-8 byte order mark (only with more than 3 bytes) selects UTF-8 and is
/// skipped. A UTF-16 byte order mark selects `"UTF16"` and, QUIRK, skips
/// **three** bytes (the mark and the first byte of the first character).
/// Otherwise `encoding` (default `"UTF8"`) is used. Malformed input decodes
/// to U+FFFD, as Java's `Charset.decode` replaces it.
// java: InputBuffer.java:130 createBuffer(InputStream,String)
fn create_buffer(b: &[u8], encoding: Option<&str>) -> Vec<u16> {
    if b.is_empty() {
        return Vec::new();
    }
    let at = |i: usize| b.get(i).copied().unwrap_or(0);
    let (encoding, bytes) = if b.len() > 3 && b[0] == 0xEF && b[1] == 0xBB && b[2] == 0xBF {
        ("UTF8", &b[3..])
    } else if (b.len() > 3 && at(0) == 0xFF && at(1) == 0xFE) || (at(0) == 0xFE && at(1) == 0xFF) {
        ("UTF16", b.get(3..).unwrap_or(&[]))
    } else {
        (encoding.unwrap_or("UTF8"), b)
    };
    match encoding
        .to_ascii_uppercase()
        .replace(['-', '_'], "")
        .as_str()
    {
        "UTF8" => String::from_utf8_lossy(bytes).encode_utf16().collect(),
        "UTF16" => decode_utf16_java(bytes),
        _ => asc_abc::unported_panic!(format!(
            "InputBuffer.java:130 createBuffer(InputStream,String) with charset {encoding}"
        )),
    }
}

/// Java's `"UTF-16"` decoder: an optional byte order mark picks the byte
/// order (big-endian by default); unpaired surrogates and a trailing odd
/// byte decode to U+FFFD.
fn decode_utf16_java(bytes: &[u8]) -> Vec<u16> {
    let (big_endian, body) = match bytes {
        [0xFE, 0xFF, rest @ ..] => (true, rest),
        [0xFF, 0xFE, rest @ ..] => (false, rest),
        _ => (true, bytes),
    };
    let units = body.as_chunks::<2>().0.iter().map(|&p| {
        if big_endian {
            u16::from_be_bytes(p)
        } else {
            u16::from_le_bytes(p)
        }
    });
    let mut out: Vec<u16> = char::decode_utf16(units)
        .map(|r| r.unwrap_or(char::REPLACEMENT_CHARACTER))
        .flat_map(|c| {
            let mut buf = [0; 2];
            c.encode_utf16(&mut buf).to_vec()
        })
        .collect();
    if body.len() % 2 == 1 {
        out.push(0xFFFD);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Wtf8Buf {
        Wtf8Buf::from(s)
    }

    #[test]
    fn line_map_and_columns() {
        let ib = InputBuffer::new("ab\ncd\r\nef\rg", "t.as");
        // line starts: 0, 3, 7, 10; fake EOF line at 11
        assert_eq!(ib.line_map(), &[0, 3, 7, 10, 11]);
        assert_eq!(ib.get_ln_num(0), 1);
        assert_eq!(ib.get_ln_num(2), 1);
        assert_eq!(ib.get_ln_num(3), 2);
        assert_eq!(ib.get_ln_num(6), 2);
        assert_eq!(ib.get_ln_num(7), 3);
        assert_eq!(ib.get_ln_num(10), 4);
        assert_eq!(ib.get_ln_num(11), 5); // the fake line
        assert_eq!(ib.get_ln_num(-1), 1);
        assert_eq!(ib.get_col_pos(4), 2);
        assert_eq!(ib.get_col_pos(0), 1);
        assert_eq!(ib.get_col_pos(-1), 0);
        assert_eq!(ib.get_line_text(4), "cd");
        assert_eq!(ib.get_line_text(10), "g");
        assert_eq!(InputBuffer::get_line_pointer(3), "..^");
    }

    #[test]
    fn line_map_trailing_newline_and_empty() {
        let ib = InputBuffer::new("a\n", "t.as");
        assert_eq!(ib.line_map(), &[0, 2]);
        assert_eq!(ib.get_ln_num(2), 2);
        let ib = InputBuffer::new("", "t.as");
        assert_eq!(ib.line_map(), &[0]);
        assert_eq!(ib.get_ln_num(0), 1);
        assert_eq!(ib.get_line_text(0), "");
    }

    #[test]
    fn fragments_offset_lines_and_positions() {
        let mut ib = InputBuffer::new_fragment("x\ny", "f", 100, 10);
        ib.next_char();
        ib.text_mark();
        assert_eq!(ib.position_of_mark(), 100);
        assert_eq!(ib.position_of_next(), 101);
        assert_eq!(ib.get_ln_num(102), 12);
        assert_eq!(ib.get_ln_num(50), 11);
    }

    #[test]
    fn cursor_at_end_of_input() {
        let mut ib = InputBuffer::new("ab", "t.as");
        assert_eq!(ib.next_char(), u16::from(b'a'));
        assert_eq!(ib.next_char(), u16::from(b'b'));
        assert_eq!(ib.next_char(), 0);
        assert_eq!(ib.text_pos(), 3);
        assert_eq!(ib.next_char(), 0);
        assert_eq!(ib.text_pos(), 3);
        ib.retract();
        assert_eq!(ib.text_pos(), 2);
        ib.report_pos = false;
        assert_eq!(ib.position_of_mark(), -1);
    }

    fn escaped(src: &str) -> Wtf8Buf {
        let ib = InputBuffer::new(src, "t.as");
        ib.escape_string(0, ib.text_len())
    }

    #[test]
    fn string_escapes() {
        assert_eq!(escaped(r#""a\nb""#), w("\"a\nb\""));
        assert_eq!(escaped(r#""\b\f\r\t\v""#), w("\"\u{8}\u{c}\r\t\u{b}\""));
        assert_eq!(escaped(r#""\\""#), w("\"\\\""));
        assert_eq!(escaped(r#""\x41\x4""#), w("\"Ax4\""));
        assert_eq!(escaped(r#""\u0041\u004""#), w("\"Au004\""));
        assert_eq!(escaped(r#""\q""#), w("\"q\""));
        // QUIRK: an escaped quote keeps the quote, drops the backslash.
        assert_eq!(escaped(r#""a\"b""#), w("\"a\"b\""));
        assert_eq!(escaped("\"a\\\r\nb\""), w("\"ab\""));
        assert_eq!(escaped("\"a\\\nb\""), w("\"ab\""));
        // A lone surrogate survives as WTF-8.
        let mut lone = Wtf8Buf::from("\"");
        lone.push_code_unit(0xD800);
        lone.push_str("\"");
        assert_eq!(escaped(r#""\uD800""#), lone);
        // \uFFFF is not a defined character: the escape is not decoded.
        assert_eq!(escaped(r#""\uFFFF""#), w("\"uFFFF\""));
    }

    #[test]
    fn unicode_escapes() {
        let ib = InputBuffer::new(r"a\u0062c\u00zz", "t.as");
        assert_eq!(ib.escape_unicode(0, ib.text_len()), w("abcu00zz"));
        assert_eq!(ib.substring_replace_unicode_escapes(3, 3), None);
        assert_eq!(ib.substring_replace_unicode_escapes(0, 1), Some(w("a")));
    }

    #[test]
    fn next_char_class_escapes() {
        let mut ib = InputBuffer::new(r"\u0041x", "t.as");
        let c = ib.next_char();
        assert_eq!(ib.next_char_class(c, false), CharClass::Lu);
        assert_eq!(ib.text_pos(), 1);
        assert_eq!(ib.next_char_class(c, true), CharClass::Lu);
        assert_eq!(ib.text_pos(), 6);
        let mut ib = InputBuffer::new(r"\uZZ", "t.as");
        let c = ib.next_char();
        assert_eq!(ib.next_char_class(c, true), CharClass::Po);
        assert_eq!(ib.text_pos(), 2);
    }

    #[test]
    fn decoding() {
        let ib = InputBuffer::from_bytes(b"\xEF\xBB\xBFab", None, "t");
        assert_eq!(ib.source(), &[0x61, 0x62]);
        // Only a BOM with more than 3 bytes counts.
        let ib = InputBuffer::from_bytes(b"\xEF\xBB\xBF", None, "t");
        assert_eq!(ib.source(), &[0xFEFF]);
        let ib = InputBuffer::from_bytes(b"a\xFFb", None, "t");
        assert_eq!(ib.source(), &[0x61, 0xFFFD, 0x62]);
        // QUIRK: a UTF-16 BOM skips three bytes.
        let ib = InputBuffer::from_bytes(b"\xFF\xFEA\x00B\x00", None, "t");
        assert_eq!(ib.source(), &[0x0042, 0xFFFD]);
        let ib = InputBuffer::from_bytes(b"", None, "t");
        assert!(ib.is_empty());
    }
}
