// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of NumberUsage.java, NumberConstant.java and subclasses, ActionBlockEmitter.java (number literals)
//!
//! - [`NumberUsage`]: the `use Number`/`use int`/… pragma state.
//! - [`NumberConstantExt`]: the `NumberConstant` virtuals (`intValue`,
//!   `uintValue`, `doubleValue`, `number_type`, `toString`) on the enum,
//!   which the AST crate defines.
//! - The number-literal parser that Java keeps in `ActionBlockEmitter`
//!   (`getValueOfNumberLiteral`, `getDoubleValueOrInt`, `unHex`), moved
//!   here so that sema does not depend on codegen (DESIGN.md §0.6). Folded
//!   constants are strings that are re-parsed here, so this decides values
//!   and their int/uint/double type (PORTING.md §3.2).
//!
//! `Boxing.java` has no callers and is not ported. Decimal (`use decimal`,
//! the `m` suffix) is unsupported (DESIGN.md §1 non-goals).

use asc_abc::jvm;

use crate::cx::Cx;
use crate::idx::Atom;
use crate::types::TypeId;

/// Java `NumberConstant` (`Int`, `Uint`, `Double`, …); defined in the AST
/// crate, which stores it on `LiteralNumberNode`.
pub use asc_syntax::ast::NumberConstant;

/// `NumberUsage.use_*`
pub mod usage {
    pub const USE_NUMBER: i32 = 0;
    pub const USE_DECIMAL: i32 = 1;
    pub const USE_DOUBLE: i32 = 2;
    pub const USE_INT: i32 = 3;
    pub const USE_UINT: i32 = 4;
}

/// `NumberUsage.round_*`
pub mod rounding {
    pub const ROUND_CEILING: i32 = 0;
    pub const ROUND_UP: i32 = 1;
    pub const ROUND_HALF_UP: i32 = 2;
    pub const ROUND_HALF_EVEN: i32 = 3;
    pub const ROUND_HALF_DOWN: i32 = 4;
    pub const ROUND_DOWN: i32 = 5;
    pub const ROUND_FLOOR: i32 = 6;
}

/// Java `NumberUsage` (`use Number`/`use int`/… pragmas). Shared and mutated
/// through handles (`Sema::number_usages`, `NumberUsageId`).
///
/// The copy constructor `NumberUsage(NumberUsage)` is `Copy`; the plain
/// getters and `set_rounding`/`set_precision` are field accesses
/// (NAMING.md A2).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct NumberUsage {
    /// `usage`
    pub usage: i32,
    /// `rounding`
    pub rounding: i32,
    /// `precision`
    pub precision: i32,
    /// `floating_usage` (only for converting floating literals)
    pub floating_usage: i32,
}

impl NumberUsage {
    /// `use Number`, `HALF_EVEN`, precision 34.
    // java: NumberUsage.java:73 NumberUsage()
    pub fn new() -> Self {
        NumberUsage {
            usage: usage::USE_NUMBER,
            rounding: rounding::ROUND_HALF_EVEN,
            precision: 34,
            floating_usage: usage::USE_NUMBER,
        }
    }

    /// Also sets `floating_usage` for `Number`, `decimal` and `double`.
    // java: NumberUsage.java:101 set_usage(int)
    pub fn set_usage(&mut self, u: i32) {
        self.usage = u;
        if u <= usage::USE_DOUBLE {
            self.floating_usage = u;
        }
    }

    // java: NumberUsage.java:137 is_default()
    pub fn is_default(&self) -> bool {
        self.usage == usage::USE_NUMBER
            && self.rounding == rounding::ROUND_HALF_EVEN
            && self.precision == 34
    }

    /// The usage bits, plus rounding and precision when decimal is possible.
    // java: NumberUsage.java:141 encode()
    pub fn encode(&self) -> i32 {
        let mut ret = self.usage;
        if self.usage <= usage::USE_DECIMAL {
            ret |= self.rounding << 3;
            if self.precision < 34 {
                ret |= self.precision << 6;
            }
        }
        ret
    }
}

impl Default for NumberUsage {
    // java: NumberUsage.java:73 NumberUsage()
    fn default() -> Self {
        Self::new()
    }
}

/// The `NumberConstant` virtual methods.
pub trait NumberConstantExt {
    /// `number_type()`: a `usage::USE_*` constant.
    // java: NumberConstant.java:26 number_type()
    fn number_type(&self) -> i32;
    // java: NumberConstant.java:28 intValue()
    fn int_value(&self) -> i32;
    /// `uintValue()` (Java `long`)
    // java: NumberConstant.java:30 uintValue()
    fn uint_value(&self) -> i64;
    // java: NumberConstant.java:32 doubleValue()
    fn double_value(&self) -> f64;
    /// `toString()` (Java formatting, PORTING.md §3.1).
    // java: NumberConstant.java:36 toString()
    fn to_java_string(&self) -> String;
}

impl NumberConstantExt for NumberConstant {
    // java: IntNumberConstant.java:52 number_type() + UintNumberConstant.java:50 + DoubleNumberConstant.java:48
    fn number_type(&self) -> i32 {
        match self {
            NumberConstant::Int(_) => usage::USE_INT,
            NumberConstant::Uint(_) => usage::USE_UINT,
            NumberConstant::Double(_) => usage::USE_DOUBLE,
            NumberConstant::Decimal => usage::USE_DECIMAL,
        }
    }

    /// `Double`: `(int)val`, saturating (PORTING.md §3.3); `Uint`: the low
    /// 32 bits.
    // java: IntNumberConstant.java:41 intValue() + UintNumberConstant.java:45 + DoubleNumberConstant.java:43
    fn int_value(&self) -> i32 {
        match *self {
            NumberConstant::Int(i) => i,
            NumberConstant::Uint(v) => jvm::l2i(v),
            NumberConstant::Double(d) => jvm::d2i(d),
            NumberConstant::Decimal => {
                asc_abc::unported_panic!("DecimalNumberConstant.intValue() (decimal)")
            }
        }
    }

    /// `Int`: the `int` sign-extended (QUIRK: "AS3 just returns the bits",
    /// so `-1` stays `-1`); `Double`: `(int)(long)val` sign-extended.
    // java: IntNumberConstant.java:46 uintValue() + UintNumberConstant.java:55 + DoubleNumberConstant.java:53
    fn uint_value(&self) -> i64 {
        match *self {
            NumberConstant::Int(i) => i64::from(i),
            NumberConstant::Uint(v) => v,
            NumberConstant::Double(d) => i64::from(jvm::l2i(jvm::d2l(d))),
            NumberConstant::Decimal => {
                asc_abc::unported_panic!("DecimalNumberConstant.uintValue() (decimal)")
            }
        }
    }

    // java: IntNumberConstant.java:31 doubleValue() + UintNumberConstant.java:40 + DoubleNumberConstant.java:38
    fn double_value(&self) -> f64 {
        match *self {
            NumberConstant::Int(i) => f64::from(i),
            NumberConstant::Uint(v) => v as f64,
            NumberConstant::Double(d) => d,
            NumberConstant::Decimal => {
                asc_abc::unported_panic!("DecimalNumberConstant.doubleValue() (decimal)")
            }
        }
    }

    /// `String.valueOf` of the value; QUIRK: Java formatting, so `1.5e21` is
    /// `"1.5E21"` and `-0` is `"-0.0"` (PORTING.md §3.1).
    // java: IntNumberConstant.java:57 toString() + UintNumberConstant.java:60 + DoubleNumberConstant.java:62
    fn to_java_string(&self) -> String {
        match *self {
            NumberConstant::Int(i) => i.to_string(),
            NumberConstant::Uint(v) => v.to_string(),
            // `Double.isNaN(val) ? "NaN" : String.valueOf(val)`; the same.
            NumberConstant::Double(d) => jvm::double_to_string(d),
            NumberConstant::Decimal => {
                asc_abc::unported_panic!("DecimalNumberConstant.toString() (decimal)")
            }
        }
    }
}

// ---- number literals (moved from ActionBlockEmitter, DESIGN.md §0.6) ----
// ConfigurationEvaluator and ConstantEvaluator call
// `cx.getEmitter().getValueOfNumberLiteral(…)` in Java; here they call these
// functions. `getDecimalValueOrInt` is not ported (decimal is unsupported).

/// Java's `NumberFormatException` out of `Double.valueOf` in
/// `getDoubleValueOrInt`. Only ConfigurationEvaluator (`toNumber`) catches
/// it; for every other caller it is an internal error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NumberFormatError {
    /// The string `Double.valueOf` rejected.
    pub input: String,
}

/// Which `cx.xxxType()` `getDoubleValueOrInt` stores in `ppType[0]`
/// (Rust only: lets the parse run without a `Cx`).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum LiteralType {
    Int,
    Uint,
    Double,
}

/// `ActionBlockEmitter.MAXUINT`
const MAXUINT: i64 = i32::MAX as i64 + i32::MAX as i64 + 1;

/// The value of a numeric literal's text under `usage` (`null` = `None`);
/// `ty` is Java's `TypeValue[] type` in/out parameter (`type[0]`). A
/// `NumberFormatException` (malformed text) is reported as an internal
/// error and yields NaN; ConfigurationEvaluator, which catches it in Java,
/// uses [`try_get_value_of_number_literal`].
// java: ActionBlockEmitter.java:1687 getValueOfNumberLiteral(String, TypeValue[], NumberUsage)
pub fn get_value_of_number_literal(
    cx: &mut Cx,
    s: Atom,
    ty: &mut Option<TypeId>,
    usage: Option<NumberUsage>,
) -> NumberConstant {
    match try_get_value_of_number_literal(cx, s, ty, usage) {
        Ok(v) => v,
        Err(e) => number_format_ice(cx, &e),
    }
}

/// [`get_value_of_number_literal`] with Java's `NumberFormatException` as an
/// `Err`.
// java: ActionBlockEmitter.java:1687 getValueOfNumberLiteral(String, TypeValue[], NumberUsage)
pub fn try_get_value_of_number_literal(
    cx: &mut Cx,
    s: Atom,
    ty: &mut Option<TypeId>,
    number_usage: Option<NumberUsage>,
) -> Result<NumberConstant, NumberFormatError> {
    if !cx.sema.statics.es4_numerics {
        // Do things the old way.
        return try_get_double_value_or_int(cx, s, false, ty);
    }

    // `use int`/`use uint`/… and the i/u/d/m literal suffixes (es4 only).
    let mut ftype: Option<TypeId> = None; // force type of an integral literal
    let mut floating_ftype: Option<TypeId>; // use this if floating
    let mut force_type: bool;
    match number_usage {
        None => {
            // Can happen when processing imports.
            floating_ftype = Some(cx.double_type());
            force_type = false;
        }
        Some(nu) => {
            floating_ftype = if nu.floating_usage == usage::USE_DECIMAL {
                cx.decimal_type()
            } else {
                Some(cx.double_type())
            };
            force_type = true; // until proven otherwise
            match nu.usage {
                usage::USE_INT => ftype = Some(cx.int_type()),
                usage::USE_DOUBLE => ftype = Some(cx.double_type()),
                usage::USE_UINT => ftype = Some(cx.uint_type()),
                usage::USE_DECIMAL => ftype = cx.decimal_type(),
                _ => force_type = false,
            }
        }
    }

    let units: Vec<u16> = cx.atoms.wtf8(s).code_units().collect();
    let mut text = units.as_slice();
    // A suffix that forces the type of the literal.
    let last = *text
        .last()
        .expect("asc: getValueOfNumberLiteral of an empty string");
    let suffix_type = match last {
        // From the scanner; only on integer literals (no dot or "e").
        0x69 /* 'i' */ => Some(Some(cx.int_type())),
        0x75 /* 'u' */ => Some(Some(cx.uint_type())),
        0x6D /* 'm' */ => {
            let d = cx.decimal_type();
            floating_ftype = d;
            Some(d)
        }
        // Hex numbers cannot end in a 'd' suffix ('d' is a hex digit).
        0x64 /* 'd' */ if !text.contains(&0x78) && !text.contains(&0x58) => {
            let d = Some(cx.double_type());
            floating_ftype = d;
            Some(d)
        }
        _ => None,
    };
    if let Some(t) = suffix_type {
        ftype = t;
        force_type = true;
        text = &text[..text.len() - 1];
    }

    let double_type = Some(cx.double_type());
    let decimal_type = cx.decimal_type();
    if force_type {
        if ftype == double_type {
            return double_value_or_int_units(cx, text, true, ty);
        } else if ftype == decimal_type {
            asc_abc::unported_panic!(
                "ActionBlockEmitter.java:1436 getDecimalValueOrInt(String, boolean, TypeValue[]) (decimal)"
            );
        }
    }
    // Either not force_type, or forced to int or uint.
    let mut result = if floating_ftype == decimal_type {
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:1436 getDecimalValueOrInt(String, boolean, TypeValue[]) (decimal)"
        )
    } else {
        double_value_or_int_units(cx, text, false, ty)?
    };
    if force_type {
        *ty = ftype; // either int or uint at this point
        if ftype == Some(cx.int_type()) {
            if !matches!(result, NumberConstant::Int(_)) {
                result = NumberConstant::Int(result.int_value());
            }
        } else if !matches!(result, NumberConstant::Uint(_)) {
            result = NumberConstant::Uint(result.uint_value());
        }
    }
    Ok(result)
}

/// `getDoubleValueOrInt(str, force, ppType)`: see
/// [`get_value_of_number_literal`] for the error handling.
// java: ActionBlockEmitter.java:1547 getDoubleValueOrInt(String, boolean, TypeValue[])
pub fn get_double_value_or_int(
    cx: &mut Cx,
    s: Atom,
    force: bool,
    ty: &mut Option<TypeId>,
) -> NumberConstant {
    match try_get_double_value_or_int(cx, s, force, ty) {
        Ok(v) => v,
        Err(e) => number_format_ice(cx, &e),
    }
}

/// [`get_double_value_or_int`] with Java's `NumberFormatException` as an
/// `Err` (`ty` is left alone then, as in Java).
// java: ActionBlockEmitter.java:1547 getDoubleValueOrInt(String, boolean, TypeValue[])
pub fn try_get_double_value_or_int(
    cx: &mut Cx,
    s: Atom,
    force: bool,
    ty: &mut Option<TypeId>,
) -> Result<NumberConstant, NumberFormatError> {
    let units: Vec<u16> = cx.atoms.wtf8(s).code_units().collect();
    double_value_or_int_units(cx, &units, force, ty)
}

/// Runs the parse and sets `ty` to the type it chose (Java assigns
/// `ppType[0] = cx.xxxType()` once per path, so the lazy type is created at
/// the same point).
// java: n/a — getDoubleValueOrInt's `ppType[0] = cx.xxxType()` assignments
fn double_value_or_int_units(
    cx: &mut Cx,
    units: &[u16],
    force: bool,
    ty: &mut Option<TypeId>,
) -> Result<NumberConstant, NumberFormatError> {
    let (value, lit) = double_value_or_int(units, force, cx.sema.statics.es4_numerics)?;
    *ty = Some(match lit {
        LiteralType::Int => cx.int_type(),
        LiteralType::Uint => cx.uint_type(),
        LiteralType::Double => cx.double_type(),
    });
    Ok(value)
}

/// The context-free part of `getDoubleValueOrInt`: the value of `s`
/// (UTF-16 units of a Java `String`) and the type it gets.
///
/// QUIRK (PORTING.md §3.2): the integral path does not validate its digits
/// (`c - '0'`, `Character.digit` = -1), so short non-numeric strings from
/// config values give garbage numbers rather than an error.
// java: ActionBlockEmitter.java:1547 getDoubleValueOrInt(String, boolean, TypeValue[])
pub fn double_value_or_int(
    s: &[u16],
    force: bool,
    es4_numerics: bool,
) -> Result<(NumberConstant, LiteralType), NumberFormatError> {
    let is = |lit: &str| s.iter().copied().eq(lit.encode_utf16());
    if is("NaN") {
        return Ok((NumberConstant::Double(f64::NAN), LiteralType::Double));
    } else if is("Infinity") {
        return Ok((NumberConstant::Double(f64::INFINITY), LiteralType::Double));
    } else if is("-Infinity") {
        return Ok((
            NumberConstant::Double(f64::NEG_INFINITY),
            LiteralType::Double,
        ));
    }
    let has = |c: u8| s.contains(&u16::from(c));
    let value_of = |units: &[u16]| -> Result<f64, NumberFormatError> {
        let text = String::from_utf16_lossy(units);
        jvm::parse_double(&text).ok_or(NumberFormatError { input: text })
    };

    let mut sum: f64 = 0.0;
    let mut is_int = false;
    if (has(b'.') || has(b'e') || has(b'E') || s.len() > 10) && !(has(b'x') || has(b'X')) {
        // Looks like floating, and not hex.
        sum = value_of(s)?;
    } else {
        // Looks like an integral value. It could be hex.
        is_int = true;
        let mut base = 10;
        let mut start_index = 0;
        let len = s.len();
        let mut negative = false;
        if len > 1 {
            let c0 = s[0];
            if c0 == u16::from(b'-') || c0 == u16::from(b'+') {
                start_index += 1;
                if c0 == u16::from(b'-') {
                    negative = true;
                }
            }
        }
        if len > 2 && s[start_index] == u16::from(b'0') {
            start_index += 1;
            let c0 = s[start_index];
            if c0 == u16::from(b'x') || c0 == u16::from(b'X') {
                base = 16;
                start_index += 1;
            }
        }
        // Skip leading zeros.
        while start_index < len.saturating_sub(1) && s[start_index] == u16::from(b'0') {
            start_index += 1;
        }
        // Count bits of precision from the first nonzero digit.
        let str2 = &s[start_index.min(len)..];
        let len = str2.len();
        let mut new_digit: i32 = 0;
        if base == 10 {
            for &c in str2 {
                new_digit = i32::from(c) - i32::from(b'0');
                sum = sum * f64::from(base) + f64::from(new_digit);
            }
            if sum > 2147483647.0 {
                // After this, error creeps into the calculation above.
                sum = value_of(str2)?;
            }
        } else {
            let mut end = 0;
            // 4 bits per digit (the loop takes 14 digits, end*4 < 53).
            while end * 4 < 53 {
                if end >= len {
                    break; // out of bits before 52
                }
                new_digit = un_hex(str2[end]);
                sum = sum * f64::from(base) + f64::from(new_digit);
                end += 1;
            }
            if end < len {
                // More than 53 bits of precision: may round the last digit.
                let bit53 = new_digit & 0x1;
                new_digit = un_hex(str2[end]);
                // The 54th bit is the first one dropped from the mantissa.
                let bit54 = (new_digit & 0x8) >> 3;
                let mut round_up = (new_digit & 0x7) != 0; // any bit after bit54
                let mut factor = f64::from(base);
                end += 1;
                while end < len {
                    new_digit = un_hex(str2[end]);
                    round_up |= new_digit != 0;
                    factor *= f64::from(base);
                    end += 1;
                }
                round_up = bit54 != 0 && (bit53 != 0 || round_up);
                sum += if round_up { 1.0 } else { 0.0 };
                sum *= factor;
            }
        }
        if negative {
            if sum == 0.0 {
                // `Double.valueOf("-0")`; -0 cannot be an int.
                sum = -0.0;
                is_int = false;
            } else {
                sum = -sum;
            }
        }
    }
    if !force && is_int {
        // Integral: see if it fits a smaller type.
        let ival = jvm::d2l(sum);
        if (i64::from(i32::MIN)..=i64::from(i32::MAX)).contains(&ival) {
            return Ok((NumberConstant::Int(ival as i32), LiteralType::Int));
        } else if es4_numerics && (0..=MAXUINT).contains(&ival) {
            // Not uint unless ES4.
            return Ok((NumberConstant::Uint(ival), LiteralType::Uint));
        }
    }
    // Not integral, or too big for uint and int. Canonicalise NaN and
    // Infinity (the sign of an infinity comes from the text).
    let d = if sum.is_nan() {
        f64::NAN
    } else if sum.is_infinite() {
        if s.first() == Some(&u16::from(b'-')) {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        }
    } else {
        sum
    };
    Ok((NumberConstant::Double(d), LiteralType::Double))
}

/// Java lets the `NumberFormatException` escape (asc crashes); report it as
/// an internal error and go on with NaN.
// java: n/a — uncaught NumberFormatException
fn number_format_ice(cx: &mut Cx, e: &NumberFormatError) -> NumberConstant {
    crate::ice!(
        cx,
        None,
        "NumberFormatException: For input string: \"{}\"",
        e.input
    );
    NumberConstant::Double(f64::NAN)
}

/// The value of a hex digit, or `-1` (`Character.digit(c, 16)`, which also
/// accepts the fullwidth forms U+FF10–FF19, U+FF21–FF26 and U+FF41–FF46).
/// Other Unicode decimal digits (`Nd`) are not accepted here; the scanner
/// only produces ASCII hex digits, and config strings do not reach this.
// java: ActionBlockEmitter.java:1416 unHex(char)
pub fn un_hex(c: u16) -> i32 {
    match c {
        0x30..=0x39 => i32::from(c) - 0x30,
        0x41..=0x46 => i32::from(c) - 0x41 + 10,
        0x61..=0x66 => i32::from(c) - 0x61 + 10,
        0xFF10..=0xFF19 => i32::from(c) - 0xFF10,
        0xFF21..=0xFF26 => i32::from(c) - 0xFF21 + 10,
        0xFF41..=0xFF46 => i32::from(c) - 0xFF41 + 10,
        _ => -1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lit(s: &str) -> (NumberConstant, LiteralType) {
        let u: Vec<u16> = s.encode_utf16().collect();
        double_value_or_int(&u, false, false).expect("valid")
    }

    #[test]
    fn integral_literals_are_ints() {
        assert_eq!(lit("0"), (NumberConstant::Int(0), LiteralType::Int));
        assert_eq!(lit("42"), (NumberConstant::Int(42), LiteralType::Int));
        assert_eq!(lit("-5"), (NumberConstant::Int(-5), LiteralType::Int));
        assert_eq!(lit("007"), (NumberConstant::Int(7), LiteralType::Int));
        assert_eq!(lit("0x10"), (NumberConstant::Int(16), LiteralType::Int));
        assert_eq!(lit("-0x10"), (NumberConstant::Int(-16), LiteralType::Int));
        assert_eq!(
            lit("2147483647"),
            (NumberConstant::Int(i32::MAX), LiteralType::Int)
        );
        // QUIRK: more than 10 characters always takes the floating path.
        assert_eq!(
            lit("-2147483648"),
            (NumberConstant::Double(-2147483648.0), LiteralType::Double)
        );
        assert_eq!(
            lit("-214748364"),
            (NumberConstant::Int(-214748364), LiteralType::Int)
        );
        // Without es4_numerics, uint-range values are doubles.
        assert_eq!(
            lit("2147483648"),
            (NumberConstant::Double(2147483648.0), LiteralType::Double)
        );
        assert_eq!(
            lit("0xFFFFFFFF"),
            (NumberConstant::Double(4294967295.0), LiteralType::Double)
        );
        let u: Vec<u16> = "0xFFFFFFFF".encode_utf16().collect();
        assert_eq!(
            double_value_or_int(&u, false, true),
            Ok((NumberConstant::Uint(4294967295), LiteralType::Uint))
        );
        // force keeps the double.
        let u: Vec<u16> = "3".encode_utf16().collect();
        assert_eq!(
            double_value_or_int(&u, true, false),
            Ok((NumberConstant::Double(3.0), LiteralType::Double))
        );
    }

    #[test]
    fn floating_and_folded_literals() {
        // Folded constants come back as Double.toString text (PORTING.md §3).
        assert_eq!(
            lit("3.0"),
            (NumberConstant::Double(3.0), LiteralType::Double)
        );
        assert_eq!(
            lit("1.0E21"),
            (NumberConstant::Double(1e21), LiteralType::Double)
        );
        assert_eq!(
            lit("12345678901"),
            (NumberConstant::Double(12345678901.0), LiteralType::Double)
        );
        assert_eq!(lit("NaN").1, LiteralType::Double);
        assert!(matches!(lit("NaN").0, NumberConstant::Double(d) if d.is_nan()));
        assert_eq!(
            lit("-Infinity"),
            (
                NumberConstant::Double(f64::NEG_INFINITY),
                LiteralType::Double
            )
        );
        let (v, t) = lit("-0");
        assert_eq!(t, LiteralType::Double);
        assert!(matches!(v, NumberConstant::Double(d) if d == 0.0 && d.is_sign_negative()));
        let (v, _) = lit("-0.0");
        assert!(matches!(v, NumberConstant::Double(d) if d.is_sign_negative()));
        assert_eq!(
            lit("1e400"),
            (NumberConstant::Double(f64::INFINITY), LiteralType::Double)
        );
        assert_eq!(
            lit("-1e400"),
            (
                NumberConstant::Double(f64::NEG_INFINITY),
                LiteralType::Double
            )
        );
        let u: Vec<u16> = "1.2.3".encode_utf16().collect();
        assert_eq!(
            double_value_or_int(&u, false, false),
            Err(NumberFormatError {
                input: "1.2.3".into()
            })
        );
    }

    #[test]
    fn hex_rounding_past_53_bits() {
        // 0x20000000000001 (54 bits) rounds to even, ..03 rounds up.
        assert_eq!(
            lit("0x20000000000001").0,
            NumberConstant::Double(9007199254740992.0)
        );
        assert_eq!(
            lit("0x20000000000003").0,
            NumberConstant::Double(9007199254740996.0)
        );
        assert_eq!(
            lit("0x7FFFFFFFFFFFFFFF").0,
            NumberConstant::Double(9223372036854775807.0)
        );
    }

    #[test]
    fn unvalidated_digits_quirk() {
        // 'a' - '0' = 49, 'b' - '0' = 50, 'c' - '0' = 51.
        assert_eq!(lit("abc").0, NumberConstant::Int(49 * 100 + 50 * 10 + 51));
        assert_eq!(un_hex(u16::from(b'g')), -1);
        assert_eq!(un_hex(u16::from(b'F')), 15);
        assert_eq!(un_hex(0xFF21), 10);
    }

    #[test]
    fn number_constant_values() {
        assert_eq!(NumberConstant::Double(1e10).int_value(), i32::MAX);
        assert_eq!(NumberConstant::Double(f64::NAN).int_value(), 0);
        assert_eq!(NumberConstant::Double(4294967295.0).uint_value(), -1);
        assert_eq!(NumberConstant::Double(-1.0).uint_value(), -1);
        assert_eq!(NumberConstant::Int(-1).uint_value(), -1);
        assert_eq!(NumberConstant::Uint(4294967295).int_value(), -1);
        assert_eq!(NumberConstant::Double(-0.0).to_java_string(), "-0.0");
        assert_eq!(NumberConstant::Double(1.5e21).to_java_string(), "1.5E21");
        assert_eq!(NumberConstant::Double(f64::NAN).to_java_string(), "NaN");
        assert_eq!(
            NumberConstant::Uint(4294967295).to_java_string(),
            "4294967295"
        );
        assert_eq!(NumberConstant::Int(-7).number_type(), usage::USE_INT);
    }

    #[test]
    fn number_usage() {
        let mut nu = NumberUsage::new();
        assert!(nu.is_default());
        assert_eq!(nu.encode(), rounding::ROUND_HALF_EVEN << 3);
        nu.set_usage(usage::USE_INT);
        assert_eq!(nu.floating_usage, usage::USE_NUMBER);
        assert_eq!(nu.encode(), usage::USE_INT);
        nu.set_usage(usage::USE_DOUBLE);
        assert_eq!(nu.floating_usage, usage::USE_DOUBLE);
        let mut d = NumberUsage::new();
        d.set_usage(usage::USE_DECIMAL);
        d.precision = 7;
        assert_eq!(d.encode(), 1 | (3 << 3) | (7 << 6));
    }
}
