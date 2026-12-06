// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of NumberUsage.java (data), NumberConstant and subclasses (re-exported)
//!
//! Placeholder from WP0c with the data types the semantic model holds. The
//! number helpers (`getValueOfNumberLiteral`, `Boxing`, …) are WP D3's.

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
}

impl Default for NumberUsage {
    // java: NumberUsage.java:73 NumberUsage()
    fn default() -> Self {
        Self::new()
    }
}

// ---- number literals (moved from ActionBlockEmitter, DESIGN.md §0.6) ----
// Signatures from WP0d; owner of the bodies: WP D3. ConfigurationEvaluator
// and ConstantEvaluator call `cx.getEmitter().getValueOfNumberLiteral(…)` in
// Java; here they call these functions. `getDecimalValueOrInt` is not
// ported (decimal is unsupported).

/// The value of a numeric literal's text under `usage` (`null` = `None`);
/// `ty` is Java's `TypeValue[] type` in/out parameter (`type[0]`).
// java: ActionBlockEmitter.java:1687 getValueOfNumberLiteral(String, TypeValue[], NumberUsage)
pub fn get_value_of_number_literal(
    cx: &mut crate::Cx,
    s: crate::idx::Atom,
    ty: &mut Option<crate::types::TypeId>,
    usage: Option<NumberUsage>,
) -> NumberConstant {
    let _ = (cx, s, ty, usage);
    asc_abc::unported_panic!(
        "ActionBlockEmitter.java:1687 getValueOfNumberLiteral(String, TypeValue[], NumberUsage)"
    )
}

// java: ActionBlockEmitter.java:1547 getDoubleValueOrInt(String, boolean, TypeValue[])
pub fn get_double_value_or_int(
    cx: &mut crate::Cx,
    s: crate::idx::Atom,
    force: bool,
    ty: &mut Option<crate::types::TypeId>,
) -> NumberConstant {
    let _ = (cx, s, force, ty);
    asc_abc::unported_panic!(
        "ActionBlockEmitter.java:1547 getDoubleValueOrInt(String, boolean, TypeValue[])"
    )
}

/// The value of a hex digit, or `-1`.
// java: ActionBlockEmitter.java:1416 unHex(char)
pub fn un_hex(c: u16) -> i32 {
    let _ = c;
    asc_abc::unported_panic!("ActionBlockEmitter.java:1416 unHex(char)")
}
