// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Character classes (`CharacterClasses.java`) and the `java.lang.Character`
//! queries the lexer relies on.
//!
//! asc's Java branch classifies a UTF-16 code unit with
//! `Character.getType(char)` and maps the result onto the
//! `CharacterClasses` constants (InputBuffer.java:359
//! `javaTypeOfToCharacterClass`). The commented-out C++ table in
//! `CharacterClasses.java` is not used. The generated [`table`] holds the BMP
//! general categories of Unicode 13.0.0, the tables of JDK 18 that built the
//! jar (`scripts/gen_chars.py`).

mod table;

/// A Unicode general category, with the discriminants of the
/// `CharacterClasses` constants (`nu` = 0 is never produced).
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum CharClass {
    /// Letter, uppercase.
    Lu = 0x01,
    /// Letter, lowercase.
    Ll = 0x02,
    /// Letter, titlecase.
    Lt = 0x03,
    /// Mark, non-spacing.
    Mn = 0x04,
    /// Mark, spacing combining.
    Mc = 0x05,
    /// Mark, enclosing.
    Me = 0x06,
    /// Number, decimal digit.
    Nd = 0x07,
    /// Number, letter.
    Nl = 0x08,
    /// Number, other.
    No = 0x09,
    /// Separator, space.
    Zs = 0x0A,
    /// Separator, line.
    Zl = 0x0B,
    /// Separator, paragraph.
    Zp = 0x0C,
    /// Other, control.
    Cc = 0x0D,
    /// Other, format.
    Cf = 0x0E,
    /// Other, surrogate.
    Cs = 0x0F,
    /// Other, private use.
    Co = 0x10,
    /// Other, not assigned.
    Cn = 0x11,
    /// Letter, modifier.
    Lm = 0x12,
    /// Letter, other.
    Lo = 0x13,
    /// Punctuation, connector.
    Pc = 0x14,
    /// Punctuation, dash.
    Pd = 0x15,
    /// Punctuation, open.
    Ps = 0x16,
    /// Punctuation, close.
    Pe = 0x17,
    /// Punctuation, initial quote.
    Pi = 0x18,
    /// Punctuation, final quote.
    Pf = 0x19,
    /// Punctuation, other.
    Po = 0x1A,
    /// Symbol, math.
    Sm = 0x1B,
    /// Symbol, currency.
    Sc = 0x1C,
    /// Symbol, modifier.
    Sk = 0x1D,
    /// Symbol, other.
    So = 0x1E,
}

impl CharClass {
    fn from_u8(v: u8) -> CharClass {
        use CharClass::{
            Cc, Cf, Cn, Co, Cs, Ll, Lm, Lo, Lt, Lu, Mc, Me, Mn, Nd, Nl, No, Pc, Pd, Pe, Pf, Pi, Po,
            Ps, Sc, Sk, Sm, So, Zl, Zp, Zs,
        };
        match v {
            0x01 => Lu,
            0x02 => Ll,
            0x03 => Lt,
            0x04 => Mn,
            0x05 => Mc,
            0x06 => Me,
            0x07 => Nd,
            0x08 => Nl,
            0x09 => No,
            0x0A => Zs,
            0x0B => Zl,
            0x0C => Zp,
            0x0D => Cc,
            0x0E => Cf,
            0x0F => Cs,
            0x10 => Co,
            0x11 => Cn,
            0x12 => Lm,
            0x13 => Lo,
            0x14 => Pc,
            0x15 => Pd,
            0x16 => Ps,
            0x17 => Pe,
            0x18 => Pi,
            0x19 => Pf,
            0x1A => Po,
            0x1B => Sm,
            0x1C => Sc,
            0x1D => Sk,
            0x1E => So,
            _ => unreachable!("asc: generated category table holds {v:#x}"),
        }
    }

    /// Any letter category (`Character.isLetter`).
    pub fn is_letter(self) -> bool {
        matches!(
            self,
            CharClass::Lu | CharClass::Ll | CharClass::Lt | CharClass::Lm | CharClass::Lo
        )
    }
}

/// `javaTypeOfToCharacterClass(Character.getType(c))`: the class of one
/// UTF-16 code unit.
// java: InputBuffer.java:359 javaTypeOfToCharacterClass(int)
pub fn char_class(c: u16) -> CharClass {
    let runs = &table::CATEGORY_RUNS;
    // The first run starts at 0, so the partition point is at least 1.
    let i = runs.partition_point(|&(start, _)| start <= c) - 1;
    CharClass::from_u8(runs[i].1)
}

/// `Character.isDefined(char)`: any category but "not assigned".
pub fn is_defined(c: u16) -> bool {
    char_class(c) != CharClass::Cn
}

/// `Character.digit(char, radix)` for `2 <= radix <= 36`: the value of a
/// decimal digit (any `Nd`), a Latin letter `a`–`z`/`A`–`Z`, or a fullwidth
/// Latin letter (U+FF21–FF3A, U+FF41–FF5A), if it is below `radix`.
pub fn digit(c: u16, radix: u32) -> Option<u32> {
    let value = match c {
        0x41..=0x5A => u32::from(c - 0x41) + 10,
        0x61..=0x7A => u32::from(c - 0x61) + 10,
        0xFF21..=0xFF3A => u32::from(c - 0xFF21) + 10,
        0xFF41..=0xFF5A => u32::from(c - 0xFF41) + 10,
        _ => {
            let runs = &table::DECIMAL_RUNS;
            let i = runs.partition_point(|&(first, _, _)| first <= c);
            let &(first, last, v) = runs.get(i.checked_sub(1)?)?;
            if c > last {
                return None;
            }
            u32::from(v) + u32::from(c - first)
        }
    };
    (value < radix).then_some(value)
}

/// `Character.isIdentifierIgnorable(char)`: the ISO control characters that
/// are not whitespace, and every format (`Cf`) character.
pub fn is_identifier_ignorable(c: u16) -> bool {
    matches!(c, 0x00..=0x08 | 0x0E..=0x1B | 0x7F..=0x9F) || char_class(c) == CharClass::Cf
}

/// `Character.isJavaIdentifierPart(char)`: a letter, currency symbol,
/// connector punctuation, digit, letter number, spacing or non-spacing mark,
/// or an identifier-ignorable character.
///
/// Note that `'\0'` is identifier-ignorable, so this is `true` for the `0`
/// the input buffer returns at the end of the input.
pub fn is_java_identifier_part(c: u16) -> bool {
    let class = char_class(c);
    class.is_letter()
        || matches!(
            class,
            CharClass::Sc
                | CharClass::Pc
                | CharClass::Nd
                | CharClass::Nl
                | CharClass::Mc
                | CharClass::Mn
        )
        || is_identifier_ignorable(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories_match_java() {
        // Values checked against Character.getType (JDK 18).
        assert_eq!(char_class(b'a'.into()), CharClass::Ll);
        assert_eq!(char_class(b'Z'.into()), CharClass::Lu);
        assert_eq!(char_class(b'0'.into()), CharClass::Nd);
        assert_eq!(char_class(b'_'.into()), CharClass::Pc);
        assert_eq!(char_class(b'$'.into()), CharClass::Sc);
        assert_eq!(char_class(b'\\'.into()), CharClass::Po);
        assert_eq!(char_class(0), CharClass::Cc);
        assert_eq!(char_class(0x00A0), CharClass::Zs);
        assert_eq!(char_class(0x00AA), CharClass::Lo);
        assert_eq!(char_class(0x00B5), CharClass::Ll);
        assert_eq!(char_class(0x01C5), CharClass::Lt);
        assert_eq!(char_class(0x02B0), CharClass::Lm);
        assert_eq!(char_class(0x0300), CharClass::Mn);
        assert_eq!(char_class(0x2028), CharClass::Zl);
        assert_eq!(char_class(0x2029), CharClass::Zp);
        assert_eq!(char_class(0x200B), CharClass::Cf);
        assert_eq!(char_class(0xFEFF), CharClass::Cf);
        assert_eq!(char_class(0x4E00), CharClass::Lo); // CJK range start
        assert_eq!(char_class(0x9FFC), CharClass::Lo); // CJK range end in 13.0
        assert_eq!(char_class(0x9FFD), CharClass::Cn); // assigned only in 14.0
        assert_eq!(char_class(0xAC00), CharClass::Lo); // Hangul
        assert_eq!(char_class(0xD800), CharClass::Cs);
        assert_eq!(char_class(0xDFFF), CharClass::Cs);
        assert_eq!(char_class(0xE000), CharClass::Co);
        assert_eq!(char_class(0xFFFE), CharClass::Cn);
        assert_eq!(char_class(0xFFFF), CharClass::Cn);
        assert_eq!(char_class(0x2160), CharClass::Nl);
        assert!(!is_defined(0xFFFF));
        assert!(is_defined(0xD800));
    }

    #[test]
    fn digits_match_java() {
        assert_eq!(digit(b'7'.into(), 16), Some(7));
        assert_eq!(digit(b'f'.into(), 16), Some(15));
        assert_eq!(digit(b'F'.into(), 16), Some(15));
        assert_eq!(digit(b'g'.into(), 16), None);
        assert_eq!(digit(b'z'.into(), 36), Some(35));
        assert_eq!(digit(0x0663, 16), Some(3)); // ARABIC-INDIC DIGIT THREE
        assert_eq!(digit(0xFF10, 16), Some(0)); // FULLWIDTH DIGIT ZERO
        assert_eq!(digit(0xFF26, 16), Some(15)); // FULLWIDTH F
        assert_eq!(digit(0xFF47, 16), None); // FULLWIDTH g
        assert_eq!(digit(b'/'.into(), 16), None);
        assert_eq!(digit(b':'.into(), 16), None);
        assert_eq!(digit(0x00B2, 16), None); // SUPERSCRIPT TWO is No
    }

    #[test]
    fn identifier_part_matches_java() {
        for c in [b'a', b'Z', b'0', b'_', b'$'] {
            assert!(is_java_identifier_part(c.into()));
        }
        for c in [b' ', b'-', b'.', b':', b'/', b'\\', b'\n'] {
            assert!(!is_java_identifier_part(c.into()), "{c}");
        }
        assert!(is_java_identifier_part(0)); // ignorable
        assert!(is_java_identifier_part(0x7F));
        assert!(is_java_identifier_part(0x200B)); // Cf
        assert!(is_java_identifier_part(0x0300)); // Mn
        assert!(is_java_identifier_part(0x00A2)); // Sc
        assert!(!is_java_identifier_part(0x00A0));
    }
}
