// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! `asc_abc`: the smallest asc-rs crate. It holds what every other crate shares:
//!
//! - [`idx`]: typed ids, [`idx::IndexVec`], the string [`idx::Interner`] and
//!   [`idx::Atom`] (DESIGN.md §2.2);
//! - [`jvm`]: Java string, number and `HashMap` semantics that reach the output
//!   bytes (DESIGN.md §2.8);
//!
//! - [`bytes`]: the ABC byte encodings (`BytecodeBuffer`'s read/write primitives);
//!
//! and the ABC constants and the optimizer (DESIGN.md §3).

pub mod bytes;
pub mod consts;
pub mod idx;
pub mod jvm;
pub mod optimize;

/// Body of a function whose Java original has not been ported yet.
///
/// For pure helpers that have no `Cx` to report an `unported` diagnostic to
/// (`asc_sema::diag::unported!` is the pass-side variant). It panics with a
/// recognisable message; the corpus runner catches panics per item, so this
/// never silently produces wrong output.
///
/// ```should_panic
/// fn double_to_string(_d: f64) -> String {
///     asc_abc::unported_panic!("Double.toString(double)")
/// }
/// double_to_string(1.0);
/// ```
#[macro_export]
macro_rules! unported_panic {
    ($java:expr) => {
        panic!("asc: unported: {}", $java)
    };
}
