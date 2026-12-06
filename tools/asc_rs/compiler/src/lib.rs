// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! `asc_compiler`: options, the compile drivers (`Compiler`, `ScriptCompiler`),
//! source loading, rendering and the library API (DESIGN.md §7).
//! Owned by WP0d (API) and the K work package (bodies).
//!
//! ```no_run
//! use asc_compiler::{compile, FsLoader, Options, Source};
//!
//! let opts = Options::from_main_args(&["-AS3".into(), "-md".into(), "Test.as".into()]).unwrap();
//! match compile(&opts, Source::new("Test.as"), &FsLoader) {
//!     Ok(out) => std::fs::write("Test.abc", out.abc).unwrap(),
//!     Err(failure) => eprint!("{failure}"),
//! }
//! ```

pub use asc_abc::{idx, jvm};
/// asc.util.graph (moved to asc_sema: FlowAnalyzer uses it too).
pub use asc_sema::tsort;

pub mod compile;
pub mod loader;
pub mod options;
pub mod render;
pub mod script;

use std::fmt;

use asc_sema::diag::Diagnostic;

pub use compile::compile;
pub use loader::{FsLoader, MemLoader, SourceLoader};
pub use options::{ArgError, Options, Source};
pub use script::compile_scripts;

/// A successful compilation: the ABC bytes (after `-optimize` if requested)
/// and the warnings.
#[derive(Clone, Debug, Default)]
pub struct Output {
    /// The ABC file contents.
    pub abc: Vec<u8>,
    /// Warnings (asc reports them even on success).
    pub warnings: Vec<Diagnostic>,
}

/// A failed compilation: every diagnostic, in report order.
/// `Display` renders them as `asc.jar`'s `Main` prints them.
#[derive(Clone, Debug, Default)]
pub struct Failure {
    pub diagnostics: Vec<Diagnostic>,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut s = String::new();
        for d in &self.diagnostics {
            d.render(&mut s);
        }
        f.write_str(&s)
    }
}

impl std::error::Error for Failure {}

impl From<Diagnostic> for Failure {
    fn from(d: Diagnostic) -> Self {
        Failure {
            diagnostics: vec![d],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unported_drivers_fail_with_a_port_diagnostic() {
        let loader = MemLoader::new();
        let opts = Options::default();
        let f = compile(&opts, Source::new("a.as"), &loader).unwrap_err();
        assert!(f.diagnostics[0].is_port_failure());
        assert!(f.to_string().contains("unported"), "{f}");
        let f = compile_scripts(&opts, &[Source::new("a.as")], &loader).unwrap_err();
        assert!(f.diagnostics[0].is_port_failure());
        assert!(
            Options::from_main_args(&["a.as".into()])
                .unwrap_err()
                .message
                .contains("unported")
        );
    }
}
