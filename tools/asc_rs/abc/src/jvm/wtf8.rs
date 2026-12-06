// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! WTF-8 strings: UTF-8 extended with lone surrogates, so that every Java
//! `String` (a sequence of UTF-16 code units) has an exact representation.
//!
//! Lone surrogates come from `\uD800`-style escapes in ActionScript string
//! literals and must survive until they are encoded (Java writes them as `?`,
//! see [`super::utf8_java`]).

use std::borrow::{Borrow, Cow};
use std::fmt;
use std::ops::Deref;

/// A borrowed WTF-8 string. Well-formed by construction: surrogate pairs are
/// always encoded as one 4-byte supplementary code point.
#[derive(PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct Wtf8([u8]);

impl Wtf8 {
    /// Views a UTF-8 string as WTF-8 (always valid).
    pub fn new(s: &str) -> &Wtf8 {
        Self::from_wtf8_bytes(s.as_bytes())
    }

    /// Validates `bytes` as well-formed WTF-8.
    pub fn from_bytes(bytes: &[u8]) -> Option<&Wtf8> {
        is_well_formed(bytes).then(|| Self::from_wtf8_bytes(bytes))
    }

    /// Wraps bytes the caller knows are well-formed WTF-8.
    pub(crate) fn from_wtf8_bytes(bytes: &[u8]) -> &Wtf8 {
        debug_assert!(is_well_formed(bytes));
        // SAFETY: `Wtf8` is `repr(transparent)` over `[u8]`, so the layouts and
        // pointer metadata agree. Well-formedness is an API invariant only, not
        // a memory-safety requirement.
        unsafe { &*(bytes as *const [u8] as *const Wtf8) }
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// The string as UTF-8, unless it holds a lone surrogate.
    pub fn as_str(&self) -> Option<&str> {
        std::str::from_utf8(&self.0).ok()
    }

    /// UTF-8 with every lone surrogate replaced by one U+FFFD.
    pub fn to_string_lossy(&self) -> Cow<'_, str> {
        match self.as_str() {
            Some(s) => Cow::Borrowed(s),
            None => Cow::Owned(
                self.code_points()
                    .map(|cp| char::from_u32(cp).unwrap_or(char::REPLACEMENT_CHARACTER))
                    .collect(),
            ),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The UTF-16 code units, as Java's `String.charAt` sees them.
    pub fn code_units(&self) -> CodeUnits<'_> {
        CodeUnits {
            bytes: &self.0,
            pending_trail: None,
        }
    }

    /// The code points; lone surrogates appear as themselves (`0xD800..=0xDFFF`).
    pub fn code_points(&self) -> impl Iterator<Item = u32> + '_ {
        let mut i = 0;
        std::iter::from_fn(move || (i < self.0.len()).then(|| decode_at(&self.0, &mut i)))
    }
}

impl fmt::Display for Wtf8 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_string_lossy())
    }
}

impl fmt::Debug for Wtf8 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("\"")?;
        for cp in self.code_points() {
            match char::from_u32(cp) {
                Some(c) => write!(f, "{}", c.escape_debug())?,
                None => write!(f, "\\u{{{cp:X}}}")?,
            }
        }
        f.write_str("\"")
    }
}

impl ToOwned for Wtf8 {
    type Owned = Wtf8Buf;

    fn to_owned(&self) -> Wtf8Buf {
        Wtf8Buf(self.0.to_vec())
    }
}

impl AsRef<Wtf8> for str {
    fn as_ref(&self) -> &Wtf8 {
        Wtf8::new(self)
    }
}

/// Iterator over the UTF-16 code units of a [`Wtf8`].
#[derive(Clone)]
pub struct CodeUnits<'a> {
    bytes: &'a [u8],
    pending_trail: Option<u16>,
}

impl Iterator for CodeUnits<'_> {
    type Item = u16;

    fn next(&mut self) -> Option<u16> {
        if let Some(t) = self.pending_trail.take() {
            return Some(t);
        }
        if self.bytes.is_empty() {
            return None;
        }
        let mut i = 0;
        let cp = decode_at(self.bytes, &mut i);
        self.bytes = &self.bytes[i..];
        if cp > 0xFFFF {
            let c = cp - 0x1_0000;
            self.pending_trail = Some(0xDC00 | (c & 0x3FF) as u16);
            Some(0xD800 | (c >> 10) as u16)
        } else {
            Some(cp as u16)
        }
    }
}

/// An owned WTF-8 string.
#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub struct Wtf8Buf(Vec<u8>);

impl Wtf8Buf {
    pub fn new() -> Self {
        Self(Vec::new())
    }

    /// Builds a string from UTF-16 code units, pairing surrogates like Java.
    pub fn from_utf16(units: &[u16]) -> Self {
        let mut s = Self::new();
        for &u in units {
            s.push_code_unit(u);
        }
        s
    }

    pub fn push_str(&mut self, s: &str) {
        self.push_wtf8(Wtf8::new(s));
    }

    pub fn push_char(&mut self, c: char) {
        self.push_code_point(c as u32);
    }

    /// Appends another WTF-8 string, joining a trailing lead surrogate with a
    /// leading trail surrogate into one code point.
    pub fn push_wtf8(&mut self, s: &Wtf8) {
        let mut rest = s.as_bytes();
        if let Some(first) = s.code_points().next()
            && (0xDC00..=0xDFFF).contains(&first)
        {
            self.push_code_unit(first as u16);
            rest = &rest[3..];
        }
        self.0.extend_from_slice(rest);
    }

    /// Appends one UTF-16 code unit. A trail surrogate that follows a lead
    /// surrogate is combined with it into a supplementary code point.
    pub fn push_code_unit(&mut self, unit: u16) {
        if (0xDC00..=0xDFFF).contains(&unit)
            && let Some(lead) = self.trailing_lead_surrogate()
        {
            self.0.truncate(self.0.len() - 3);
            let cp = 0x1_0000 + (((lead as u32) - 0xD800) << 10) + ((unit as u32) - 0xDC00);
            self.push_code_point(cp);
            return;
        }
        self.push_code_point(unit as u32);
    }

    fn trailing_lead_surrogate(&self) -> Option<u16> {
        match self.0.as_slice() {
            [.., 0xED, b2 @ 0xA0..=0xAF, b3] => {
                Some(0xD000 | (((*b2 as u16) & 0x3F) << 6) | ((*b3 as u16) & 0x3F))
            }
            _ => None,
        }
    }

    /// Generalized UTF-8 encoding (surrogates allowed).
    fn push_code_point(&mut self, cp: u32) {
        let b = &mut self.0;
        match cp {
            0..=0x7F => b.push(cp as u8),
            0x80..=0x7FF => {
                b.extend_from_slice(&[0xC0 | (cp >> 6) as u8, 0x80 | (cp & 0x3F) as u8])
            }
            0x800..=0xFFFF => b.extend_from_slice(&[
                0xE0 | (cp >> 12) as u8,
                0x80 | ((cp >> 6) & 0x3F) as u8,
                0x80 | (cp & 0x3F) as u8,
            ]),
            _ => b.extend_from_slice(&[
                0xF0 | (cp >> 18) as u8,
                0x80 | ((cp >> 12) & 0x3F) as u8,
                0x80 | ((cp >> 6) & 0x3F) as u8,
                0x80 | (cp & 0x3F) as u8,
            ]),
        }
    }

    pub fn as_wtf8(&self) -> &Wtf8 {
        Wtf8::from_wtf8_bytes(&self.0)
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.0
    }
}

impl Deref for Wtf8Buf {
    type Target = Wtf8;

    fn deref(&self) -> &Wtf8 {
        self.as_wtf8()
    }
}

impl Borrow<Wtf8> for Wtf8Buf {
    fn borrow(&self) -> &Wtf8 {
        self.as_wtf8()
    }
}

impl AsRef<Wtf8> for Wtf8Buf {
    fn as_ref(&self) -> &Wtf8 {
        self.as_wtf8()
    }
}

impl From<&str> for Wtf8Buf {
    fn from(s: &str) -> Self {
        Self(s.as_bytes().to_vec())
    }
}

impl From<String> for Wtf8Buf {
    fn from(s: String) -> Self {
        Self(s.into_bytes())
    }
}

impl fmt::Display for Wtf8Buf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self.as_wtf8(), f)
    }
}

impl fmt::Debug for Wtf8Buf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_wtf8(), f)
    }
}

/// Decodes the (generalized UTF-8) code point at `*i` and advances `*i`.
/// `bytes` must be well-formed WTF-8.
fn decode_at(bytes: &[u8], i: &mut usize) -> u32 {
    let b0 = bytes[*i] as u32;
    let cont = |k: usize| (bytes[*i + k] as u32) & 0x3F;
    let (cp, len) = match b0 {
        0x00..=0x7F => (b0, 1),
        0xC0..=0xDF => (((b0 & 0x1F) << 6) | cont(1), 2),
        0xE0..=0xEF => (((b0 & 0x0F) << 12) | (cont(1) << 6) | cont(2), 3),
        _ => (
            ((b0 & 0x07) << 18) | (cont(1) << 12) | (cont(2) << 6) | cont(3),
            4,
        ),
    };
    *i += len;
    cp
}

fn is_well_formed(bytes: &[u8]) -> bool {
    let mut i = 0;
    let mut prev_lead = false;
    while i < bytes.len() {
        let b0 = bytes[i];
        let (len, second) = match b0 {
            0x00..=0x7F => (1, 0x80..=0xBF),
            0xC2..=0xDF => (2, 0x80..=0xBF),
            0xE0 => (3, 0xA0..=0xBF),
            0xE1..=0xEF => (3, 0x80..=0xBF), // 0xED: surrogates allowed
            0xF0 => (4, 0x90..=0xBF),
            0xF1..=0xF3 => (4, 0x80..=0xBF),
            0xF4 => (4, 0x80..=0x8F),
            _ => return false,
        };
        if i + len > bytes.len() {
            return false;
        }
        if len > 1 {
            if !second.contains(&bytes[i + 1]) {
                return false;
            }
            if !bytes[i + 2..i + len]
                .iter()
                .all(|b| (0x80..=0xBF).contains(b))
            {
                return false;
            }
        }
        let mut j = i;
        let cp = decode_at(bytes, &mut j);
        if prev_lead && (0xDC00..=0xDFFF).contains(&cp) {
            return false; // a pair must be encoded as one code point
        }
        prev_lead = (0xD800..=0xDBFF).contains(&cp);
        i += len;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_units_split_supplementary() {
        let s = Wtf8::new("a\u{1F600}é");
        assert_eq!(
            s.code_units().collect::<Vec<_>>(),
            [0x61, 0xD83D, 0xDE00, 0xE9]
        );
    }

    #[test]
    fn surrogates_pair_up_when_pushed() {
        let s = Wtf8Buf::from_utf16(&[0xD83D, 0xDE00]);
        assert_eq!(s.as_str(), Some("\u{1F600}"));
        let lone = Wtf8Buf::from_utf16(&[0x41, 0xD800, 0x42, 0xDC00]);
        assert_eq!(lone.as_str(), None);
        assert_eq!(
            lone.code_units().collect::<Vec<_>>(),
            [0x41, 0xD800, 0x42, 0xDC00]
        );
        assert_eq!(lone.to_string_lossy(), "A\u{FFFD}B\u{FFFD}");
        let mut joined = Wtf8Buf::from_utf16(&[0xD83D]);
        joined.push_wtf8(&Wtf8Buf::from_utf16(&[0xDE00, 0x41]));
        assert_eq!(joined.as_str(), Some("\u{1F600}A"));
    }

    #[test]
    fn validation() {
        assert!(Wtf8::from_bytes("plain \u{1F600}".as_bytes()).is_some());
        assert!(Wtf8::from_bytes(&[0xED, 0xA0, 0x80]).is_some()); // lone D800
        // Encoded pair D83D DE00 as two 3-byte sequences is not well-formed.
        assert!(Wtf8::from_bytes(&[0xED, 0xA0, 0xBD, 0xED, 0xB8, 0x80]).is_none());
        assert!(Wtf8::from_bytes(&[0xC0, 0x80]).is_none());
        assert!(Wtf8::from_bytes(&[0xE2, 0x82]).is_none());
    }
}
