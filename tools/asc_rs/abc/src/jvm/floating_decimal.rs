// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of the JDK 8–18 `jdk.internal.math.FloatingDecimal` (double → String)
//!
//! `Double.toString(double)` as the JDK that built and ran asc prints it
//! (DESIGN.md §0.8, PORTING.md §3). JDK 19 replaced this algorithm by the
//! shortest-representation one (Raffaello Giulietti's); the old one is *not*
//! always shortest (`2.0E23` prints as `"1.9999999999999998E23"`), and folded constants are stored as
//! these strings, so the exact algorithm decides the output bytes.
//!
//! Ported from `BinaryToASCIIBuffer.dtoa`, `developLongDigits`, `roundup`,
//! `getChars` and `getBinaryToASCIIConverter(double, boolean)` with
//! `isCompatibleFormat = true`. The JDK is not part of the asc tree, so the
//! tags name the JDK method without a line number. `FDBigInteger` is replaced
//! by a small unsigned big integer with the same arithmetic results (its
//! normalisation shift scales every operand alike and cancels out).

use std::cmp::Ordering;

/// `EXP_SHIFT` (`DoubleConsts.SIGNIFICAND_WIDTH - 1`)
const EXP_SHIFT: i32 = 52;
/// `FRACT_HOB`: the hidden bit.
const FRACT_HOB: u64 = 1 << EXP_SHIFT;
/// `DoubleConsts.EXP_BIAS`
const EXP_BIAS: i32 = 1023;
/// `MAX_SMALL_BIN_EXP`
const MAX_SMALL_BIN_EXP: i32 = 62;
/// `MIN_SMALL_BIN_EXP` (`-(63 / 3)`)
const MIN_SMALL_BIN_EXP: i32 = -(63 / 3);
/// `FDBigInteger.LONG_5_POW.length` (5^0 … 5^26 fit a `long`)
const LONG_5_POW_LEN: i32 = 27;

/// `FDBigInteger.LONG_5_POW[i]` (`i < 27`).
// java: n/a — JDK FDBigInteger.LONG_5_POW table, computed
fn long_5_pow(i: i32) -> i64 {
    5i64.pow(i as u32)
}

/// `N_5_BITS[i]`: the bit length of 5^i (0 for i = 0).
// java: n/a — JDK FloatingDecimal.N_5_BITS table, computed
fn n_5_bits(i: i32) -> i32 {
    if i == 0 {
        0
    } else {
        64 - long_5_pow(i).leading_zeros() as i32
    }
}

/// Length of `N_5_BITS` (the same 27 entries).
const N_5_BITS_LEN: i32 = LONG_5_POW_LEN;

/// `insignificantDigitsForPow2(p2)`: only called with `p2 <= 8` for doubles
/// (`binExp <= MAX_SMALL_BIN_EXP`, 53 significant bits), where the JDK table
/// is `floor(p2 * log10(2))`.
// java: FloatingDecimal.java (JDK 18) insignificantDigitsForPow2(int)
fn insignificant_digits_for_pow2(p2: i32) -> i32 {
    const INSIGNIFICANT_DIGITS_NUMBER: [i32; 10] = [0, 0, 0, 0, 1, 1, 1, 2, 2, 2];
    if p2 > 1 && (p2 as usize) < INSIGNIFICANT_DIGITS_NUMBER.len() {
        INSIGNIFICANT_DIGITS_NUMBER[p2 as usize]
    } else if p2 > 1 {
        // Unreachable for doubles (see the doc comment).
        (f64::from(p2) * std::f64::consts::LOG10_2).floor() as i32
    } else {
        0
    }
}

/// `estimateDecExp(fractBits, binExp)`: the JDK computes `floor(d)` of this
/// estimate bit by bit; `f64::floor` gives the same integer.
// java: FloatingDecimal.java (JDK 18) estimateDecExp(long,int)
// The JDK's literal, not `LOG10_2`: the estimate must round the same way.
#[allow(clippy::approx_constant)]
fn estimate_dec_exp(fract_bits: u64, bin_exp: i32) -> i32 {
    const EXP_ONE: u64 = 0x3ff0_0000_0000_0000;
    const SIGNIF_BIT_MASK: u64 = 0x000f_ffff_ffff_ffff;
    let d2 = f64::from_bits(EXP_ONE | (fract_bits & SIGNIF_BIT_MASK));
    let d = (d2 - 1.5) * 0.289529654 + 0.176091259 + f64::from(bin_exp) * 0.301029995663981;
    d.floor() as i32
}

/// `BinaryToASCIIBuffer`: the digit buffer and its exponent.
struct Buffer {
    /// `digits` (20 chars); the significant ones are
    /// `digits[first_digit_index .. first_digit_index + n_digits]`.
    digits: [u8; 20],
    /// `decExponent`: value = 0.d1d2… × 10^dec_exponent.
    dec_exponent: i32,
    first_digit_index: usize,
    n_digits: usize,
}

impl Buffer {
    // java: FloatingDecimal.java (JDK 18) BinaryToASCIIBuffer.BinaryToASCIIBuffer()
    fn new() -> Self {
        Buffer {
            digits: [b'0'; 20],
            dec_exponent: 0,
            first_digit_index: 0,
            n_digits: 0,
        }
    }

    // java: FloatingDecimal.java (JDK 18) BinaryToASCIIBuffer.developLongDigits(int,long,int)
    fn develop_long_digits(&mut self, mut dec_exponent: i32, mut lvalue: i64, insignificant: i32) {
        if insignificant != 0 {
            // Discard non-significant low-order bits, while rounding.
            let pow10 = long_5_pow(insignificant) << insignificant;
            let residue = lvalue % pow10;
            lvalue /= pow10;
            dec_exponent += insignificant;
            if residue >= (pow10 >> 1) {
                lvalue += 1;
            }
        }
        let mut digitno = self.digits.len() - 1;
        // The JDK has an `int` and a `long` copy of this loop; they compute
        // the same digits.
        let mut c = (lvalue % 10) as u8;
        lvalue /= 10;
        while c == 0 {
            dec_exponent += 1;
            c = (lvalue % 10) as u8;
            lvalue /= 10;
        }
        while lvalue != 0 {
            self.digits[digitno] = c + b'0';
            digitno -= 1;
            dec_exponent += 1;
            c = (lvalue % 10) as u8;
            lvalue /= 10;
        }
        self.digits[digitno] = c + b'0';
        self.dec_exponent = dec_exponent + 1;
        self.first_digit_index = digitno;
        self.n_digits = self.digits.len() - digitno;
    }

    /// Increments the last digit, carrying. QUIRK (JDK): trailing zeros made
    /// by the carry stay in the buffer and are printed.
    // java: FloatingDecimal.java (JDK 18) BinaryToASCIIBuffer.roundup()
    fn roundup(&mut self) {
        let mut i = self.first_digit_index + self.n_digits - 1;
        let mut q = self.digits[i];
        if q == b'9' {
            while q == b'9' && i > self.first_digit_index {
                self.digits[i] = b'0';
                i -= 1;
                q = self.digits[i];
            }
            if q == b'9' {
                // Carry out: high-order 1, rest 0s, larger exponent.
                self.dec_exponent += 1;
                self.digits[self.first_digit_index] = b'1';
                return;
            }
        }
        self.digits[i] = q + 1;
    }

    // java: FloatingDecimal.java (JDK 18) BinaryToASCIIBuffer.dtoa(int,long,int,boolean)
    fn dtoa(&mut self, bin_exp: i32, mut fract_bits: u64, n_significant_bits: i32) {
        // isCompatibleFormat is always true for Double.toString.
        let tail_zeros = fract_bits.trailing_zeros() as i32;
        // Number of significant bits to the right of the point.
        let n_fract_bits = EXP_SHIFT + 1 - tail_zeros;
        let n_tiny_bits = 0.max(n_fract_bits - bin_exp - 1);
        if (MIN_SMALL_BIN_EXP..=MAX_SMALL_BIN_EXP).contains(&bin_exp)
            && n_tiny_bits < LONG_5_POW_LEN
            && n_fract_bits + n_5_bits(n_tiny_bits) < 64
            && n_tiny_bits == 0
        {
            // An integer that fits a long.
            let insignificant = if bin_exp > n_significant_bits {
                insignificant_digits_for_pow2(bin_exp - n_significant_bits - 1)
            } else {
                0
            };
            if bin_exp >= EXP_SHIFT {
                fract_bits <<= bin_exp - EXP_SHIFT;
            } else {
                fract_bits >>= EXP_SHIFT - bin_exp;
            }
            self.develop_long_digits(0, fract_bits as i64, insignificant);
            return;
        }

        // The hard case: d = (B / S) × 10^decExp with 1 <= B/S < 10, and
        // M = half an ULP scaled like B.
        let mut dec_exp = estimate_dec_exp(fract_bits, bin_exp);
        let b5 = 0.max(-dec_exp);
        let mut b2 = b5 + n_tiny_bits + bin_exp;
        let s5 = 0.max(dec_exp);
        let mut s2 = s5 + n_tiny_bits;
        let m5 = b5;
        let mut m2 = b2 - n_significant_bits;

        fract_bits >>= tail_zeros;
        b2 -= n_fract_bits - 1;
        let common2factor = b2.min(s2);
        b2 -= common2factor;
        s2 -= common2factor;
        m2 -= common2factor;

        // HACK (JDK): for exact powers of two the next smaller number is only
        // half as far away.
        if n_fract_bits == 1 {
            m2 -= 1;
        }
        if m2 < 0 {
            // We cannot scale M down far enough: scale the others up.
            b2 -= m2;
            s2 -= m2;
            m2 = 0;
        }

        let mut ndigit = 0usize;
        let mut low: bool;
        let mut high: bool;
        let low_digit_difference: i64;
        let mut q: i32;

        // Binary digits needed to represent B and 10*S, approximately.
        let bbits = n_fract_bits
            + b2
            + if b5 < N_5_BITS_LEN {
                n_5_bits(b5)
            } else {
                b5 * 3
            };
        let ten_sbits = s2
            + 1
            + if s5 + 1 < N_5_BITS_LEN {
                n_5_bits(s5 + 1)
            } else {
                (s5 + 1) * 3
            };
        if bbits < 64 && ten_sbits < 64 {
            if bbits < 32 && ten_sbits < 32 {
                // All ints (Java `int` arithmetic, wrapping).
                let mut b = (fract_bits as i32)
                    .wrapping_mul(long_5_pow(b5) as i32)
                    .wrapping_shl(b2 as u32);
                let s = (long_5_pow(s5) as i32).wrapping_shl(s2 as u32);
                let mut m = (long_5_pow(m5) as i32).wrapping_shl(m2 as u32);
                let tens = s.wrapping_mul(10);
                q = b / s;
                b = 10i32.wrapping_mul(b % s);
                m = m.wrapping_mul(10);
                low = b < m;
                high = b.wrapping_add(m) > tens;
                if q == 0 && !high {
                    // Our decExp estimate was too high: drop the leading 0.
                    dec_exp -= 1;
                } else {
                    self.digits[ndigit] = b'0' + q as u8;
                    ndigit += 1;
                }
                // HACK (JDK): E-form needs at least one digit after the point.
                if !(-3..8).contains(&dec_exp) {
                    high = false;
                    low = false;
                }
                while !low && !high {
                    q = b / s;
                    b = 10i32.wrapping_mul(b % s);
                    m = m.wrapping_mul(10);
                    if m > 0 {
                        low = b < m;
                        high = b.wrapping_add(m) > tens;
                    } else {
                        // m overflowed.
                        low = true;
                        high = true;
                    }
                    self.digits[ndigit] = b'0' + q as u8;
                    ndigit += 1;
                }
                low_digit_difference = i64::from(b.wrapping_shl(1).wrapping_sub(tens));
            } else {
                // All longs (Java `long` arithmetic, wrapping).
                let mut b = (fract_bits as i64)
                    .wrapping_mul(long_5_pow(b5))
                    .wrapping_shl(b2 as u32);
                let s = long_5_pow(s5).wrapping_shl(s2 as u32);
                let mut m = long_5_pow(m5).wrapping_shl(m2 as u32);
                let tens = s.wrapping_mul(10);
                q = (b / s) as i32;
                b = 10i64.wrapping_mul(b % s);
                m = m.wrapping_mul(10);
                low = b < m;
                high = b.wrapping_add(m) > tens;
                if q == 0 && !high {
                    dec_exp -= 1;
                } else {
                    self.digits[ndigit] = b'0' + q as u8;
                    ndigit += 1;
                }
                if !(-3..8).contains(&dec_exp) {
                    high = false;
                    low = false;
                }
                while !low && !high {
                    q = (b / s) as i32;
                    b = 10i64.wrapping_mul(b % s);
                    m = m.wrapping_mul(10);
                    if m > 0 {
                        low = b < m;
                        high = b.wrapping_add(m) > tens;
                    } else {
                        low = true;
                        high = true;
                    }
                    self.digits[ndigit] = b'0' + q as u8;
                    ndigit += 1;
                }
                low_digit_difference = b.wrapping_shl(1).wrapping_sub(tens);
            }
        } else {
            // FDBigInteger arithmetic.
            let s_val = BigUint::pow52(s5, s2);
            let mut b_val = BigUint::from_u64(fract_bits).mul_pow52(b5, b2);
            let mut m_val = BigUint::pow52(m5 + 1, m2 + 1);
            let ten_s_val = BigUint::pow52(s5 + 1, s2 + 1);
            q = b_val.quo_rem_iteration(&s_val);
            low = b_val.cmp(&m_val) == Ordering::Less;
            // `tenSval.addAndCmp(Bval, Mval) <= 0`: 10S <= B + M.
            high = ten_s_val.cmp(&b_val.add(&m_val)) != Ordering::Greater;
            if q == 0 && !high {
                dec_exp -= 1;
            } else {
                self.digits[ndigit] = b'0' + q as u8;
                ndigit += 1;
            }
            if !(-3..8).contains(&dec_exp) {
                high = false;
                low = false;
            }
            while !low && !high {
                q = b_val.quo_rem_iteration(&s_val);
                m_val = m_val.mul_small(10);
                low = b_val.cmp(&m_val) == Ordering::Less;
                high = ten_s_val.cmp(&b_val.add(&m_val)) != Ordering::Greater;
                self.digits[ndigit] = b'0' + q as u8;
                ndigit += 1;
            }
            low_digit_difference = if high && low {
                match b_val.shl(1).cmp(&ten_s_val) {
                    Ordering::Less => -1,
                    Ordering::Equal => 0,
                    Ordering::Greater => 1,
                }
            } else {
                0
            };
        }
        self.dec_exponent = dec_exp + 1;
        self.first_digit_index = 0;
        self.n_digits = ndigit;
        // The last digit is rounded by the stopping condition.
        if high {
            if low {
                if low_digit_difference == 0 {
                    // A tie: round to an even digit.
                    if (self.digits[self.first_digit_index + self.n_digits - 1] & 1) != 0 {
                        self.roundup();
                    }
                } else if low_digit_difference > 0 {
                    self.roundup();
                }
            } else {
                self.roundup();
            }
        }
    }

    // java: FloatingDecimal.java (JDK 18) BinaryToASCIIBuffer.getChars(char[])
    fn get_chars(&self, is_negative: bool, out: &mut String) {
        let digits = &self.digits[self.first_digit_index..self.first_digit_index + self.n_digits];
        let push_digits = |out: &mut String, d: &[u8]| {
            out.extend(d.iter().map(|&c| char::from(c)));
        };
        if is_negative {
            out.push('-');
        }
        let dec_exponent = self.dec_exponent;
        let n_digits = self.n_digits;
        if dec_exponent > 0 && dec_exponent < 8 {
            // ddd.ddd
            let char_length = n_digits.min(dec_exponent as usize);
            push_digits(out, &digits[..char_length]);
            if char_length < dec_exponent as usize {
                out.extend(std::iter::repeat_n(
                    '0',
                    dec_exponent as usize - char_length,
                ));
                out.push_str(".0");
            } else {
                out.push('.');
                if char_length < n_digits {
                    push_digits(out, &digits[char_length..]);
                } else {
                    out.push('0');
                }
            }
        } else if dec_exponent <= 0 && dec_exponent > -3 {
            out.push_str("0.");
            out.extend(std::iter::repeat_n('0', (-dec_exponent) as usize));
            push_digits(out, digits);
        } else {
            out.push(char::from(digits[0]));
            out.push('.');
            if n_digits > 1 {
                push_digits(out, &digits[1..]);
            } else {
                out.push('0');
            }
            out.push('E');
            let e = if dec_exponent <= 0 {
                out.push('-');
                -dec_exponent + 1
            } else {
                dec_exponent - 1
            };
            out.push_str(&e.to_string());
        }
    }
}

/// `Double.toString(d)` (JDK 8–18).
// java: FloatingDecimal.java (JDK 18) toJavaFormatString(double) + getBinaryToASCIIConverter(double,boolean)
pub fn double_to_string(d: f64) -> String {
    let d_bits = d.to_bits();
    let is_negative = (d_bits >> 63) != 0;
    let mut fract_bits = d_bits & 0x000f_ffff_ffff_ffff;
    let mut bin_exp = ((d_bits >> EXP_SHIFT) & 0x7ff) as i32;
    if bin_exp == 0x7ff {
        return if fract_bits == 0 {
            if is_negative { "-Infinity" } else { "Infinity" }
        } else {
            "NaN"
        }
        .to_owned();
    }
    let n_significant_bits;
    if bin_exp == 0 {
        if fract_bits == 0 {
            return if is_negative { "-0.0" } else { "0.0" }.to_owned();
        }
        // Normalise a denormal.
        let leading_zeros = fract_bits.leading_zeros() as i32;
        let shift = leading_zeros - (63 - EXP_SHIFT);
        fract_bits <<= shift;
        bin_exp = 1 - shift;
        n_significant_bits = 64 - leading_zeros;
    } else {
        fract_bits |= FRACT_HOB;
        n_significant_bits = EXP_SHIFT + 1;
    }
    bin_exp -= EXP_BIAS;
    let mut buf = Buffer::new();
    buf.dtoa(bin_exp, fract_bits, n_significant_bits);
    let mut out = String::with_capacity(26);
    buf.get_chars(is_negative, &mut out);
    out
}

/// The arithmetic of `FDBigInteger` that `dtoa` needs: an unsigned big
/// integer, little-endian 32-bit words, no leading zero words.
#[derive(Clone, Debug, PartialEq, Eq)]
struct BigUint(Vec<u32>);

impl BigUint {
    // java: n/a — FDBigInteger replacement
    fn from_u64(v: u64) -> Self {
        let mut r = BigUint(vec![v as u32, (v >> 32) as u32]);
        r.trim();
        r
    }

    // java: n/a — FDBigInteger replacement
    fn trim(&mut self) {
        while self.0.last() == Some(&0) {
            self.0.pop();
        }
    }

    /// `FDBigInteger.valueOfPow52(p5, p2)`: 5^p5 × 2^p2.
    // java: n/a — FDBigInteger.valueOfPow52 replacement
    fn pow52(p5: i32, p2: i32) -> Self {
        BigUint::from_u64(1).mul_pow52(p5, p2)
    }

    /// `FDBigInteger.valueOfMulPow52(value, p5, p2)`: self × 5^p5 × 2^p2.
    // java: n/a — FDBigInteger.valueOfMulPow52 replacement
    fn mul_pow52(mut self, p5: i32, p2: i32) -> Self {
        let mut p5 = p5;
        // 5^13 is the largest power of five below 2^32.
        while p5 >= 13 {
            self = self.mul_small(1_220_703_125);
            p5 -= 13;
        }
        if p5 > 0 {
            self = self.mul_small(5u32.pow(p5 as u32));
        }
        self.shl(p2.max(0) as u32)
    }

    // java: n/a — FDBigInteger replacement
    fn mul_small(self, m: u32) -> Self {
        let mut carry = 0u64;
        let mut out = Vec::with_capacity(self.0.len() + 1);
        for w in self.0 {
            let p = u64::from(w) * u64::from(m) + carry;
            out.push(p as u32);
            carry = p >> 32;
        }
        if carry != 0 {
            out.push(carry as u32);
        }
        let mut r = BigUint(out);
        r.trim();
        r
    }

    // java: n/a — FDBigInteger.leftShift replacement
    fn shl(&self, n: u32) -> Self {
        let words = (n / 32) as usize;
        let bits = n % 32;
        let mut out = vec![0u32; words];
        if bits == 0 {
            out.extend_from_slice(&self.0);
        } else {
            let mut carry = 0u32;
            for &w in &self.0 {
                out.push((w << bits) | carry);
                carry = w >> (32 - bits);
            }
            if carry != 0 {
                out.push(carry);
            }
        }
        let mut r = BigUint(out);
        r.trim();
        r
    }

    // java: n/a — FDBigInteger.add replacement
    fn add(&self, other: &Self) -> Self {
        let n = self.0.len().max(other.0.len());
        let mut out = Vec::with_capacity(n + 1);
        let mut carry = 0u64;
        for i in 0..n {
            let a = u64::from(self.0.get(i).copied().unwrap_or(0));
            let b = u64::from(other.0.get(i).copied().unwrap_or(0));
            let s = a + b + carry;
            out.push(s as u32);
            carry = s >> 32;
        }
        if carry != 0 {
            out.push(carry as u32);
        }
        BigUint(out)
    }

    /// `self -= other`, `other <= self`.
    // java: n/a — FDBigInteger replacement
    fn sub_assign(&mut self, other: &Self) {
        let mut borrow = 0i64;
        for i in 0..self.0.len() {
            let b = i64::from(other.0.get(i).copied().unwrap_or(0));
            let mut d = i64::from(self.0[i]) - b - borrow;
            if d < 0 {
                d += 1 << 32;
                borrow = 1;
            } else {
                borrow = 0;
            }
            self.0[i] = d as u32;
        }
        debug_assert_eq!(borrow, 0);
        self.trim();
    }

    // java: n/a — FDBigInteger.cmp replacement
    fn cmp(&self, other: &Self) -> Ordering {
        self.0
            .len()
            .cmp(&other.0.len())
            .then_with(|| self.0.iter().rev().cmp(other.0.iter().rev()))
    }

    /// `FDBigInteger.quoRemIteration(S)`: returns `q = self / s` (a decimal
    /// digit) and sets `self = 10 × (self % s)`.
    // java: n/a — FDBigInteger.quoRemIteration replacement
    fn quo_rem_iteration(&mut self, s: &Self) -> i32 {
        let mut q = 0;
        while self.cmp(s) != Ordering::Less {
            self.sub_assign(s);
            q += 1;
        }
        debug_assert!(q < 10, "asc: dtoa digit {q} >= 10");
        *self = std::mem::replace(self, BigUint(Vec::new())).mul_small(10);
        q
    }
}

#[cfg(test)]
mod tests {
    use super::double_to_string as s;

    #[test]
    fn specials() {
        assert_eq!(s(f64::NAN), "NaN");
        assert_eq!(s(f64::INFINITY), "Infinity");
        assert_eq!(s(f64::NEG_INFINITY), "-Infinity");
        assert_eq!(s(0.0), "0.0");
        assert_eq!(s(-0.0), "-0.0");
    }

    /// Outputs of `Double.toString` on JDK 8–18.
    #[test]
    fn jdk_vectors() {
        let cases: &[(f64, &str)] = &[
            (1.0, "1.0"),
            (-1.0, "-1.0"),
            (3.0, "3.0"),
            (10.0, "10.0"),
            (100.0, "100.0"),
            (0.5, "0.5"),
            (0.1, "0.1"),
            (0.25, "0.25"),
            (1.5, "1.5"),
            (123.456, "123.456"),
            (1234567.0, "1234567.0"),
            (9999999.0, "9999999.0"),
            (1.0e7, "1.0E7"),
            (12345678.0, "1.2345678E7"),
            (123456789.0, "1.23456789E8"),
            (2147483647.0, "2.147483647E9"),
            (4294967295.0, "4.294967295E9"),
            (-2147483648.0, "-2.147483648E9"),
            (1.0e21, "1.0E21"),
            (1.5e21, "1.5E21"),
            (1.0e100, "1.0E100"),
            (0.001, "0.001"),
            (0.01, "0.01"),
            (1.0e-4, "1.0E-4"),
            (1.0e-5, "1.0E-5"),
            (1.0e-10, "1.0E-10"),
            (0.3, "0.3"),
            (0.1 + 0.2, "0.30000000000000004"),
            (1.0 / 3.0, "0.3333333333333333"),
            (2.0 / 3.0, "0.6666666666666666"),
            (100.0 / 3.0, "33.333333333333336"),
            (std::f64::consts::PI, "3.141592653589793"),
            (std::f64::consts::E, "2.718281828459045"),
            (f64::MAX, "1.7976931348623157E308"),
            (f64::MIN_POSITIVE, "2.2250738585072014E-308"),
            (5e-324, "4.9E-324"),
            (9.223372036854776e18, "9.223372036854776E18"),
            (9007199254740992.0, "9.007199254740992E15"),
            (9007199254740993.0, "9.007199254740992E15"),
            (1.0e16, "1.0E16"),
            (1.2345e-7, "1.2345E-7"),
            (65536.0, "65536.0"),
            (0.125, "0.125"),
            (1e-3 * 7.0, "0.007"),
            // JDK-4511638 / JDK-8202555 (the CSR that replaced the algorithm):
            // not always the shortest string.
            (2.0e23, "1.9999999999999998E23"),
        ];
        for &(d, want) in cases {
            assert_eq!(s(d), want, "Double.toString({d:e})");
        }
    }

    /// Java guarantees that `Double.parseDouble(Double.toString(d)) == d`,
    /// and that the output has at most 17 significant digits; check it over
    /// every path (int, long, big integer; normal, subnormal, huge).
    #[test]
    fn round_trips() {
        let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
        for i in 0..200_000u32 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let bits = if i % 4 == 0 {
                // Small integers and short decimals hit the easy paths.
                (f64::from(i % 5000) / [1.0, 10.0, 100.0, 1000.0][(i % 16 / 4) as usize]).to_bits()
            } else {
                x
            };
            let d = f64::from_bits(bits);
            if !d.is_finite() {
                continue;
            }
            let t = s(d);
            let back: f64 = t.parse().expect("parsable");
            assert_eq!(back.to_bits(), d.to_bits(), "{t}");
            let mant = t.split('E').next().unwrap_or(&t);
            let digits = mant
                .trim_start_matches('-')
                .trim_start_matches(['0', '.'])
                .chars()
                .filter(char::is_ascii_digit)
                .count();
            assert!(digits <= 18, "{t}");
        }
    }
}
