//! String-valued AVM1 properties backed by a Rust enum (`TextField.autoSize`,
//! `TextFormat.align`, `MovieClip.lineStyle` caps, ...), each declared as one table.

use crate::string::WStr;

/// How a string-valued property matches the names in its table. Flash is not consistent
/// about this, so every table states the case behaviour Flash has for that property.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    /// Unit for unit: `"linearRGB"` does not match `"linearrgb"`.
    Sensitive,
    /// As [`WStr::eq_ignore_case`]: `"CENTER"` matches `"center"`.
    Insensitive,
}

impl Case {
    #[inline]
    pub fn eq(self, a: &WStr, b: &WStr) -> bool {
        match self {
            Case::Sensitive => a == b,
            Case::Insensitive => a.eq_ignore_case(b),
        }
    }
}

/// Declares one `(name, value)` table for a string-valued property:
///
/// ```ignore
/// str_enum! {
///     /// `TextFormat.align`. Case-insensitive.
///     Align: swf::TextAlign, Insensitive, names {
///         "left" => swf::TextAlign::Left,
///         "center" => swf::TextAlign::Center,
///     }
/// }
/// ```
///
/// This defines a unit struct `Align` with `Align::parse(&WStr) -> Option<swf::TextAlign>`,
/// which compares the names with the given [`Case`] in table order. With `names`, the table
/// must cover the whole type (it becomes an exhaustive `match`), and
/// `Align::name(value, context)` returns the interned name of a value. Leave `names` out
/// for properties that are only ever parsed.
macro_rules! str_enum {
    (
        $(#[$meta:meta])*
        $vis:vis $name:ident: $ty:ty, $case:ident {
            $($str:literal => $($value:ident)::+),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        $vis struct $name;

        impl $name {
            /// The value named `s`, if any.
            #[inline]
            $vis fn parse(s: &$crate::string::WStr) -> Option<$ty> {
                use $crate::avm1::str_enum::Case;
                $(
                    if Case::$case.eq(s, $crate::string::WStr::from_units($str.as_bytes())) {
                        return Some($($value)::+);
                    }
                )+
                None
            }
        }
    };
    (
        $(#[$meta:meta])*
        $vis:vis $name:ident: $ty:ty, $case:ident, names {
            $($str:literal => $($value:ident)::+),+ $(,)?
        }
    ) => {
        str_enum! {
            $(#[$meta])*
            $vis $name: $ty, $case {
                $($str => $($value)::+),+
            }
        }

        impl $name {
            /// The name of `value`.
            $vis fn name<'gc>(
                value: $ty,
                context: &impl $crate::string::HasStringContext<'gc>,
            ) -> $crate::string::AvmString<'gc> {
                match value {
                    $($($value)::+ => ::ruffle_macros::istr!(context, $str),)+
                }
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::Case;
    use crate::string::WStr;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Side {
        Left,
        Right,
    }

    str_enum! {
        Sensitive: Side, Sensitive {
            "left" => Side::Left,
            "right" => Side::Right,
        }
    }

    str_enum! {
        Insensitive: Side, Insensitive {
            "left" => Side::Left,
            "right" => Side::Right,
        }
    }

    #[test]
    fn parse_follows_the_declared_case() {
        let w = |s: &'static str| WStr::from_units(s.as_bytes());
        assert_eq!(Sensitive::parse(w("left")), Some(Side::Left));
        assert_eq!(Sensitive::parse(w("Right")), None);
        assert_eq!(Insensitive::parse(w("RIGHT")), Some(Side::Right));
        assert_eq!(Insensitive::parse(w("centre")), None);
        assert!(Case::Insensitive.eq(w("cEnTeR"), w("center")));
        assert!(!Case::Sensitive.eq(w("cEnTeR"), w("center")));
    }
}
