// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Java semantics that reach the output bytes (DESIGN.md §0.8, §2.8).
//!
//! Zone F rule F5: every number or string that ends up in the ABC goes through
//! these helpers, never through Rust's own formatting, ordering or hashing.
//! Frozen interface, owned by WP0a; bodies marked `unported_panic!` belong to
//! the work package named in their doc comment.

mod floating_decimal;
mod hash_map;
mod parse_double;
mod wtf8;

use std::cmp::Ordering;

pub use hash_map::{JavaHash, JavaHashMap, JavaHashSet};
pub use wtf8::{CodeUnits, Wtf8, Wtf8Buf};

// ---------------------------------------------------------------------------
// Strings

/// Anything that is a sequence of UTF-16 code units, i.e. a Java `String`.
pub trait Utf16Units {
    fn utf16_units(&self) -> impl Iterator<Item = u16> + '_;
}

impl Utf16Units for str {
    fn utf16_units(&self) -> impl Iterator<Item = u16> + '_ {
        self.encode_utf16()
    }
}

impl Utf16Units for String {
    fn utf16_units(&self) -> impl Iterator<Item = u16> + '_ {
        self.encode_utf16()
    }
}

impl Utf16Units for Box<str> {
    fn utf16_units(&self) -> impl Iterator<Item = u16> + '_ {
        self.encode_utf16()
    }
}

impl Utf16Units for Wtf8 {
    fn utf16_units(&self) -> impl Iterator<Item = u16> + '_ {
        self.code_units()
    }
}

impl Utf16Units for Wtf8Buf {
    fn utf16_units(&self) -> impl Iterator<Item = u16> + '_ {
        self.code_units()
    }
}

impl Utf16Units for [u16] {
    fn utf16_units(&self) -> impl Iterator<Item = u16> + '_ {
        self.iter().copied()
    }
}

/// Java `String.compareTo`: lexicographic over UTF-16 code units, then by
/// length. Differs from `str::cmp` when a supplementary character meets one in
/// U+E000..U+FFFF (the `-apiversioning` marks live there).
pub fn utf16_cmp<A, B>(a: &A, b: &B) -> Ordering
where
    A: Utf16Units + ?Sized,
    B: Utf16Units + ?Sized,
{
    a.utf16_units().cmp(b.utf16_units())
}

/// The exact `int` that Java `a.compareTo(b)` returns: the difference of the
/// first differing code units, else the difference of the lengths.
pub fn compare_to<A, B>(a: &A, b: &B) -> i32
where
    A: Utf16Units + ?Sized,
    B: Utf16Units + ?Sized,
{
    let mut ia = a.utf16_units();
    let mut ib = b.utf16_units();
    loop {
        match (ia.next(), ib.next()) {
            (Some(x), Some(y)) if x == y => {}
            (Some(x), Some(y)) => return x as i32 - y as i32,
            (None, None) => return 0,
            // Length difference; the common prefix cancels out.
            (Some(_), None) => return 1 + ia.count() as i32,
            (None, Some(_)) => return -(1 + ib.count() as i32),
        }
    }
}

/// Java `String.hashCode`: `s[0]*31^(n-1) + … + s[n-1]` over UTF-16 code
/// units, with `int` wrap-around.
pub fn string_hash<S: Utf16Units + ?Sized>(s: &S) -> i32 {
    s.utf16_units()
        .fold(0i32, |h, u| h.wrapping_mul(31).wrapping_add(u as i32))
}

/// Java `String.length()`.
pub fn utf16_len<S: Utf16Units + ?Sized>(s: &S) -> usize {
    s.utf16_units().count()
}

/// Java `String.charAt(i)`; `None` where Java throws.
pub fn char_at<S: Utf16Units + ?Sized>(s: &S, i: usize) -> Option<u16> {
    s.utf16_units().nth(i)
}

/// Java `String.getBytes("UTF8")`: standard UTF-8, except that every lone
/// surrogate becomes `?` (0x3F).
pub fn utf8_java(s: &Wtf8) -> Vec<u8> {
    let bytes = s.as_bytes();
    if s.as_str().is_some() {
        return bytes.to_vec();
    }
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        // In WTF-8 a surrogate is exactly `ED A0..BF xx`.
        if bytes[i] == 0xED && (0xA0..=0xBF).contains(&bytes[i + 1]) {
            out.push(b'?');
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    out
}

/// A string key whose `Ord` is Java's `String.compareTo`, for `TreeMap<String, _>`
/// ports such as `Multinames` (DESIGN.md §2.4, §2.7).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct JavaStr<S = Box<str>>(pub S);

impl<S: Utf16Units + Eq> Ord for JavaStr<S> {
    fn cmp(&self, other: &Self) -> Ordering {
        utf16_cmp(&self.0, &other.0)
    }
}

impl<S: Utf16Units + Eq> PartialOrd for JavaStr<S> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

// ---------------------------------------------------------------------------
// Numbers

/// Java `Double.toString(double)` as in the JDK that built the jar (JDK 18):
/// the pre-JDK-19 `FloatingDecimal`, which is not always the shortest
/// representation (DESIGN.md §0.8). Also `String.valueOf(double)` and
/// `"" + d`.
pub fn double_to_string(d: f64) -> String {
    floating_decimal::double_to_string(d)
}

/// Java `Double.parseDouble(String)` / `Double.valueOf(String)`; `None` where
/// Java throws `NumberFormatException`.
pub fn parse_double(s: &str) -> Option<f64> {
    parse_double::parse_double(s)
}

/// ECMA-262 (3rd ed.) §9.8.1 `ToString(Number)`: the shortest round-trip
/// digits, laid out as ECMAScript does (`1e+21`, `1.5e-7`, `-0` → `"0"`).
///
/// asc itself never formats numbers this way (folded constants go through
/// [`double_to_string`], PORTING.md §3.1); this is for tools that print
/// what the AVM would (e.g. abcdiff). Rust's `{:e}` gives the shortest
/// round-trip digits, which is what §9.8.1 note 3 recommends and what the
/// AVM does.
pub fn number_to_string(d: f64) -> String {
    if d.is_nan() {
        return "NaN".to_owned();
    }
    if d == 0.0 {
        return "0".to_owned();
    }
    if d.is_infinite() {
        return if d < 0.0 { "-Infinity" } else { "Infinity" }.to_owned();
    }
    let mut out = String::new();
    if d < 0.0 {
        out.push('-');
    }
    // "d.ddddde±x": the digits s (k of them) and n = x + 1.
    let sci = format!("{:e}", d.abs());
    let (mant, exp) = sci.split_once('e').expect("asc: {:e} has an exponent");
    let digits: String = mant.chars().filter(|&c| c != '.').collect();
    let k = digits.len() as i32;
    let n = exp.parse::<i32>().expect("asc: {:e} exponent") + 1;
    if k <= n && n <= 21 {
        out.push_str(&digits);
        out.extend(std::iter::repeat_n('0', (n - k) as usize));
    } else if 0 < n && n <= 21 {
        out.push_str(&digits[..n as usize]);
        out.push('.');
        out.push_str(&digits[n as usize..]);
    } else if -6 < n && n <= 0 {
        out.push_str("0.");
        out.extend(std::iter::repeat_n('0', (-n) as usize));
        out.push_str(&digits);
    } else {
        out.push_str(&digits[..1]);
        if k > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        out.push('e');
        out.push(if n - 1 < 0 { '-' } else { '+' });
        out.push_str(&(n - 1).abs().to_string());
    }
    out
}

// java: NumericConversions.java:30 toUint32(double)
/// asc's `NumericConversions.toUint32`.
///
/// QUIRK: this is *not* ECMA ToUint32: it takes `floor(abs(d))`, so
/// `to_uint32(-1.0) == 1`, and the `(long)` cast saturates above `2^63`.
pub fn to_uint32(d: f64) -> i64 {
    if d.is_nan() || d.is_infinite() || d == 0.0 {
        return 0;
    }
    let result3 = d.abs().floor();
    // Java `(long)double` saturates like Rust `as`.
    (result3 as i64) % 4_294_967_296
}

// java: NumericConversions.java:39 toInt32(double)
/// asc's `NumericConversions.toInt32`: `signum(d) * toUint32(d)`, folded into
/// the `int` range.
pub fn to_int32(d: f64) -> i32 {
    let signum = if d.is_nan() || d == 0.0 {
        d
    } else {
        d.signum()
    };
    let result4 = (signum as i64) * to_uint32(d);
    if result4 >= 2_147_483_648 {
        (result4 - 4_294_967_296) as i32
    } else {
        // Java `(int)long` keeps the low 32 bits, like `as`.
        result4 as i32
    }
}

/// Java `(int)d`: truncation toward zero, saturating, NaN to 0 (same as `as`).
#[inline]
pub fn d2i(d: f64) -> i32 {
    d as i32
}

/// Java `(long)d`: truncation toward zero, saturating, NaN to 0 (same as `as`).
#[inline]
pub fn d2l(d: f64) -> i64 {
    d as i64
}

/// Java `Double.doubleToLongBits(d)`: the raw bits, except that every NaN
/// becomes the canonical `0x7ff8000000000000` (ByteCodeFactory.Double and
/// the double pool keys depend on this, PORTING.md §3).
#[inline]
pub fn double_to_long_bits(d: f64) -> i64 {
    if d.is_nan() {
        0x7ff8_0000_0000_0000
    } else {
        d.to_bits() as i64
    }
}

/// Java `(int)l`: keeps the low 32 bits.
#[inline]
pub fn l2i(l: i64) -> i32 {
    l as i32
}

/// Java `(byte)i`: keeps the low 8 bits.
#[inline]
pub fn i2b(i: i32) -> i8 {
    i as i8
}

/// Java `a << n` on `int` (shift distance masked to 5 bits).
#[inline]
pub fn shl(a: i32, n: i32) -> i32 {
    a.wrapping_shl(n as u32)
}

/// Java `a >> n` on `int` (arithmetic; shift distance masked to 5 bits).
#[inline]
pub fn shr(a: i32, n: i32) -> i32 {
    a.wrapping_shr(n as u32)
}

/// Java `a >>> n` on `int` (logical; shift distance masked to 5 bits).
#[inline]
pub fn ushr(a: i32, n: i32) -> i32 {
    (a as u32).wrapping_shr(n as u32) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn double_to_long_bits_canonicalises_nan() {
        assert_eq!(double_to_long_bits(1.0), 0x3ff0_0000_0000_0000);
        assert_eq!(double_to_long_bits(-0.0), i64::MIN);
        assert_eq!(
            double_to_long_bits(f64::from_bits(0x7ff0_0000_0000_0001)),
            0x7ff8_0000_0000_0000
        );
        assert_eq!(
            double_to_long_bits(f64::from_bits(0xfff8_0000_0000_0000)),
            0x7ff8_0000_0000_0000
        );
    }

    #[test]
    fn string_hash_jdk_vectors() {
        // Values printed by `String.hashCode()` on a JDK.
        assert_eq!(string_hash(""), 0);
        assert_eq!(string_hash("a"), 97);
        assert_eq!(string_hash("abc"), 96354);
        assert_eq!(string_hash("hello"), 99162322);
        assert_eq!(string_hash("Hello World"), -862545276);
        assert_eq!(string_hash("polygenelubricants"), i32::MIN);
        assert_eq!(string_hash("Aa"), string_hash("BB"));
        assert_eq!(string_hash("Aa"), 2112);
        assert_eq!(string_hash("\u{1F600}"), 1772899);
        assert_eq!(string_hash("\u{E000}"), 57344);
        assert_eq!(string_hash(&Wtf8Buf::from_utf16(&[0xD800])), 0xD800);
    }

    #[test]
    fn compare_to_jdk_vectors() {
        assert_eq!(compare_to("a", "b"), -1);
        assert_eq!(compare_to("abc", "ab"), 1);
        assert_eq!(compare_to("ab", "abcd"), -2);
        assert_eq!(compare_to("Apple", "apple"), -32);
        assert_eq!(compare_to("same", "same"), 0);
        assert_eq!(compare_to("", "xyz"), -3);
        // UTF-16 order, not code-point order: U+FFFF > U+10000 (D800 DC00).
        assert_eq!(compare_to("\u{FFFF}", "\u{10000}"), 0xFFFF - 0xD800);
        assert_eq!(utf16_cmp("\u{FFFF}", "\u{10000}"), Ordering::Greater);
        assert_eq!("\u{FFFF}".cmp("\u{10000}"), Ordering::Less);
        assert_eq!(utf16_cmp("\u{E000}", "\u{1F600}"), Ordering::Greater);
        assert_eq!(utf16_cmp("ab", "abc"), Ordering::Less);
    }

    #[test]
    fn java_str_orders_like_tree_map() {
        let mut v = [
            JavaStr::<Box<str>>("\u{1F600}".into()),
            JavaStr("\u{E001}".into()),
            JavaStr("b".into()),
            JavaStr("B".into()),
        ];
        v.sort();
        let got: Vec<&str> = v.iter().map(|s| &*s.0).collect();
        assert_eq!(got, ["B", "b", "\u{1F600}", "\u{E001}"]);
    }

    #[test]
    fn length_and_char_at() {
        assert_eq!(utf16_len("a\u{1F600}"), 3);
        assert_eq!(char_at("a\u{1F600}", 2), Some(0xDE00));
        assert_eq!(char_at("a", 1), None);
    }

    #[test]
    fn utf8_java_replaces_lone_surrogates() {
        assert_eq!(
            utf8_java(Wtf8::new("h\u{e9}\u{1F600}")),
            "h\u{e9}\u{1F600}".as_bytes()
        );
        let s = Wtf8Buf::from_utf16(&[0x61, 0xD800, 0xDFFF, 0x62, 0xDC00]);
        // D800 DFFF pair up (U+103FF); the final DC00 is lone.
        let mut expected = "a\u{103FF}b".as_bytes().to_vec();
        expected.push(b'?');
        assert_eq!(utf8_java(&s), expected);
        assert_eq!(utf8_java(&Wtf8Buf::from_utf16(&[0xDBFF, 0x41])), b"?A");
    }

    #[test]
    fn numeric_conversions_match_asc() {
        assert_eq!(to_uint32(f64::NAN), 0);
        assert_eq!(to_uint32(f64::INFINITY), 0);
        assert_eq!(to_uint32(-0.0), 0);
        assert_eq!(to_uint32(1.9), 1);
        assert_eq!(to_uint32(4294967297.0), 1);
        assert_eq!(to_uint32(-1.0), 1); // QUIRK: not ECMA
        assert_eq!(to_uint32(1e300), 4294967295); // (long) saturates at 2^63-1
        assert_eq!(to_int32(-1.0), -1);
        assert_eq!(to_int32(2147483648.0), -2147483648);
        assert_eq!(to_int32(4294967295.0), -1);
        assert_eq!(to_int32(-3e9), 1294967296);
        assert_eq!(to_int32(-2.5), -2);
        assert_eq!(to_int32(f64::NAN), 0);
    }

    #[test]
    fn number_to_string_is_ecma() {
        let cases: &[(f64, &str)] = &[
            (0.0, "0"),
            (-0.0, "0"),
            (1.0, "1"),
            (-1.5, "-1.5"),
            (100.0, "100"),
            (0.1, "0.1"),
            (1e21, "1e+21"),
            (1e20, "100000000000000000000"),
            (1.5e21, "1.5e+21"),
            (123456789012345680000.0, "123456789012345680000"),
            (0.000001, "0.000001"),
            (0.0000001, "1e-7"),
            (1.2345e-7, "1.2345e-7"),
            (0.1 + 0.2, "0.30000000000000004"),
            (f64::MAX, "1.7976931348623157e+308"),
            (5e-324, "5e-324"),
            (f64::NAN, "NaN"),
            (f64::NEG_INFINITY, "-Infinity"),
        ];
        for &(d, want) in cases {
            assert_eq!(number_to_string(d), want);
        }
    }

    #[test]
    fn int_ops_match_java() {
        assert_eq!(ushr(-1, 28), 15);
        assert_eq!(ushr(-1, 32), -1); // distance masked to 0
        assert_eq!(shr(-16, 2), -4);
        assert_eq!(shl(1, 33), 2);
        assert_eq!(i2b(200), -56);
        assert_eq!(d2i(1e20), i32::MAX);
        assert_eq!(d2i(f64::NAN), 0);
        assert_eq!(l2i(0x1_0000_0001), 1);
    }
}
