// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! `Double.parseDouble(String)` / `Double.valueOf(String)` (JDK 8–18
//! `FloatingDecimal.readJavaFormatString` and `parseHexString`).
//!
//! Zone I: what matters is the accepted syntax (which strings throw
//! `NumberFormatException`) and the value, which the JDK rounds correctly
//! (round half to even) since JDK 8, as does Rust's `str::parse::<f64>`. The
//! syntax check below follows the JDK's scanner; the decimal value is then
//! computed by Rust from a normalised string, the hexadecimal one here.

/// `Double.parseDouble(s)`; `None` where Java throws `NumberFormatException`.
pub fn parse_double(s: &str) -> Option<f64> {
    // `String.trim()`: strips every char <= U+0020 at both ends.
    let s = s.trim_matches(|c: char| c <= ' ');
    let b = s.as_bytes();
    let len = b.len();
    if len == 0 {
        return None;
    }
    let mut i = 0;
    let mut is_negative = false;
    match b[0] {
        b'-' => {
            is_negative = true;
            i += 1;
        }
        b'+' => i += 1,
        _ => {}
    }
    let sign = if is_negative { -1.0 } else { 1.0 };
    match *b.get(i)? {
        b'N' => return (&s[i..] == "NaN").then_some(f64::NAN),
        b'I' => return (&s[i..] == "Infinity").then_some(sign * f64::INFINITY),
        b'0' if matches!(b.get(i + 1), Some(b'x' | b'X')) => {
            return parse_hex(&s[i + 2..]).map(|v| sign * v);
        }
        _ => {}
    }

    // Mantissa: digits with at most one '.', at least one digit.
    let mant_start = i;
    let mut n_digits = 0;
    let mut dec_seen = false;
    while i < len {
        match b[i] {
            b'0'..=b'9' => n_digits += 1,
            b'.' if !dec_seen => dec_seen = true,
            b'.' => return None, // "multiple points"
            _ => break,
        }
        i += 1;
    }
    if n_digits == 0 {
        return None;
    }
    let mantissa = &s[mant_start..i];

    // Exponent: [eE][+-]?digits.
    let mut exponent = "";
    if i < len && matches!(b[i], b'e' | b'E') {
        i += 1;
        let exp_start = i;
        if matches!(b.get(i)?, b'+' | b'-') {
            i += 1;
        }
        let digits_at = i;
        while i < len && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == digits_at {
            return None;
        }
        exponent = &s[exp_start..i];
    }

    // An optional final type suffix, nothing else.
    if i < len && (i != len - 1 || !matches!(b[i], b'f' | b'F' | b'd' | b'D')) {
        return None;
    }

    let mut normalised = String::with_capacity(mantissa.len() + exponent.len() + 3);
    if is_negative {
        normalised.push('-');
    }
    if mantissa.starts_with('.') {
        normalised.push('0');
    }
    normalised.push_str(mantissa);
    if mantissa.ends_with('.') {
        normalised.push('0');
    }
    if !exponent.is_empty() {
        normalised.push('e');
        normalised.push_str(exponent);
    }
    normalised.parse::<f64>().ok()
}

/// `parseHexString` after the `0x`: `(hex+ '.'? | hex* '.' hex+) [pP] [+-]? digit+ [fFdD]?`,
/// correctly rounded (half to even), unsigned.
fn parse_hex(s: &str) -> Option<f64> {
    let b = s.as_bytes();
    let mut i = 0;
    // Significand: the first 64 significant bits, plus a sticky bit.
    let mut acc: u64 = 0;
    let mut sticky = false;
    // Binary exponent correction for the digits kept/dropped.
    let mut exp_adj: i64 = 0;
    let mut n_digits = 0;
    let mut dec_seen = false;
    while i < b.len() {
        let c = b[i];
        if c == b'.' {
            if dec_seen {
                return None;
            }
            dec_seen = true;
        } else if let Some(v) = char::from(c).to_digit(16) {
            n_digits += 1;
            if acc >> 60 == 0 {
                acc = (acc << 4) | u64::from(v);
                if dec_seen {
                    exp_adj -= 4;
                }
            } else {
                // No room: the digit only matters as a sticky bit.
                sticky |= v != 0;
                if !dec_seen {
                    exp_adj += 4;
                }
            }
        } else {
            break;
        }
        i += 1;
    }
    if n_digits == 0 || !matches!(b.get(i), Some(b'p' | b'P')) {
        return None;
    }
    i += 1;
    let mut exp_negative = false;
    if let Some(&c @ (b'+' | b'-')) = b.get(i) {
        exp_negative = c == b'-';
        i += 1;
    }
    let digits_at = i;
    let mut exp: i64 = 0;
    while i < b.len() && b[i].is_ascii_digit() {
        exp = (exp * 10 + i64::from(b[i] - b'0')).min(1 << 40);
        i += 1;
    }
    if i == digits_at {
        return None;
    }
    if i < b.len() && (i != b.len() - 1 || !matches!(b[i], b'f' | b'F' | b'd' | b'D')) {
        return None;
    }
    if acc == 0 {
        return Some(0.0);
    }
    let exp = if exp_negative { -exp } else { exp } + exp_adj;

    // value = acc × 2^exp (+ sticky below acc's last bit).
    let n_bits = 64 - i64::from(acc.leading_zeros());
    let top = exp + n_bits - 1; // unbiased exponent of the leading bit
    if top > 1023 {
        return Some(f64::INFINITY);
    }
    // Bits of precision available at this magnitude (subnormals have fewer).
    let prec = if top >= -1022 { 53 } else { 53 - (-1022 - top) };
    if prec <= 0 {
        // Below half the smallest subnormal, or exactly a tie / above it.
        if prec == 0 {
            // acc's leading bit is worth half of 2^-1074.
            let rest = acc & !(1u64 << (n_bits - 1));
            return Some(if rest != 0 || sticky { 5e-324 } else { 0.0 });
        }
        return Some(0.0);
    }
    let shift = n_bits - prec;
    let (mut m, mut e) = (acc, exp);
    if shift > 0 {
        let dropped = acc & ((1u64 << shift) - 1);
        let half = 1u64 << (shift - 1);
        m = acc >> shift;
        e += shift;
        let above_half = dropped > half || (dropped == half && sticky);
        let tie = dropped == half && !sticky;
        if above_half || (tie && m & 1 == 1) {
            m += 1;
        }
    }
    // m × 2^e is representable (m <= 2^53): scale in two exact steps.
    let scale = |x: f64, k: i64| -> f64 {
        let k = k.clamp(-1100, 1100) as i32;
        let (k1, k2) = (k / 2, k - k / 2);
        x * pow2(k1) * pow2(k2)
    };
    Some(scale(m as f64, e))
}

/// 2^k for |k| <= 550 (always a normal double).
fn pow2(k: i32) -> f64 {
    f64::from_bits(((1023 + k) as u64) << 52)
}

#[cfg(test)]
mod tests {
    use super::parse_double as p;

    #[test]
    fn java_syntax() {
        assert_eq!(p("1"), Some(1.0));
        assert_eq!(p("  1.5  "), Some(1.5));
        assert_eq!(p("\t\n-2.5e3\u{0}"), Some(-2500.0));
        assert_eq!(p("+.5"), Some(0.5));
        assert_eq!(p("5."), Some(5.0));
        assert_eq!(p("1e10"), Some(1e10));
        assert_eq!(p("1E+10"), Some(1e10));
        assert_eq!(p("1e-10"), Some(1e-10));
        assert_eq!(p("1.5f"), Some(1.5));
        assert_eq!(p("1.5D"), Some(1.5));
        assert_eq!(p("007"), Some(7.0));
        assert_eq!(p("NaN").map(f64::is_nan), Some(true));
        assert_eq!(p("-NaN").map(f64::is_nan), Some(true));
        assert_eq!(p("Infinity"), Some(f64::INFINITY));
        assert_eq!(p("-Infinity"), Some(f64::NEG_INFINITY));
        assert_eq!(p("+Infinity"), Some(f64::INFINITY));
        assert_eq!(p("-0").map(f64::to_bits), Some((-0.0f64).to_bits()));
        assert_eq!(p("1e400"), Some(f64::INFINITY));
        assert_eq!(p("1e-400"), Some(0.0));
        assert_eq!(p("1e99999999999999999999"), Some(f64::INFINITY));
        // NumberFormatException in Java:
        for bad in [
            "",
            " ",
            "-",
            ".",
            "e5",
            "1e",
            "1e+",
            "1..2",
            "1.2.3",
            "abc",
            "1x",
            "1.5ff",
            "1.5fd",
            "nan",
            "infinity",
            "Infinityx",
            "NaN1",
            "1_000",
            "--1",
            "1 2",
            "0x",
            "0x1",
            "0x1.8",
            "0xp1",
        ] {
            assert_eq!(p(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn hex_floats() {
        assert_eq!(p("0x1p0"), Some(1.0));
        assert_eq!(p("0x1.8p1"), Some(3.0));
        assert_eq!(p("-0X10P-4"), Some(-1.0));
        assert_eq!(p("0x.8p0"), Some(0.5));
        assert_eq!(p("0x1p-1074"), Some(5e-324));
        assert_eq!(p("0x1p-1075"), Some(0.0)); // tie, rounds to even (0)
        assert_eq!(p("0x1.0000000000001p-1075"), Some(5e-324));
        assert_eq!(p("0x1p1024"), Some(f64::INFINITY));
        assert_eq!(p("0x1.fffffffffffffp1023"), Some(f64::MAX));
        // 2^53 + 1 rounds to even (2^53), 2^53 + 3 rounds up.
        assert_eq!(p("0x20000000000001p0"), Some(9007199254740992.0));
        assert_eq!(p("0x20000000000003p0"), Some(9007199254740996.0));
        assert_eq!(
            p("0x200000000000010000000000000001p-64"),
            Some(9007199254740994.0)
        );
        assert_eq!(p("0x1p0f"), Some(1.0));
    }
}
