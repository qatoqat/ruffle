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
/// The `--dump-slots` table (DESIGN.md §6.4, WP S).
pub use asc_sema::dump_slots;
/// asc.util.graph (moved to asc_sema: FlowAnalyzer uses it too).
pub use asc_sema::tsort;

pub mod compile;
mod hooks;
pub mod loader;
pub mod options;
pub mod render;
pub mod script;
pub mod swf;

use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;

use asc_sema::diag::{Diagnostic, Severity};
use asc_sema::session::Session;

pub use compile::{compile, parse_only};
pub use loader::{FsLoader, MemLoader, SourceLoader};
pub use options::{ArgError, MainEnd, MainInvocation, MainJob, Options, Source, parse_main_args};
pub use script::compile_scripts;
pub use swf::{SwfError, SwfFile};

/// A successful compilation: the ABC bytes (after `-optimize` if requested)
/// and the warnings.
#[derive(Clone, Debug, Default)]
pub struct Output {
    /// The ABC file contents.
    pub abc: Vec<u8>,
    /// Warnings (asc reports them even on success).
    pub warnings: Vec<Diagnostic>,
    /// Where asc would write the ABC: `<pathspec>/<scriptname>.abc` for
    /// `Main` (next to the canonical main file), `<outdir>/<out>.abc` for
    /// `ScriptCompiler`. `None` when asc writes nothing (an empty ABC).
    pub out_path: Option<PathBuf>,
    /// Lines asc prints to stderr/stdout besides diagnostics and the final
    /// summary (`ScriptCompiler`'s "… not resolved" and "Warning, unable to
    /// open file …", the circular-reference report), in order.
    pub log: Vec<String>,
    /// With [`Options::dump_slots`]: the traits of every script and class,
    /// read after FlowAnalyzer (the compile stops there; `abc` is empty).
    pub slots: Option<dump_slots::SlotTable>,
    /// With [`Options::swf`] and an ABC: the SWF `Compiler.makeSwf` writes,
    /// or why it wrote none. `ScriptCompiler` then writes no ABC
    /// (`out_path` is `None`).
    pub swf: Option<Result<SwfFile, SwfError>>,
}

/// A failed compilation: every diagnostic, in report order.
/// `Display` renders them as `asc.jar`'s `Main` prints them.
#[derive(Clone, Debug, Default)]
pub struct Failure {
    pub diagnostics: Vec<Diagnostic>,
    /// As [`Output::log`].
    pub log: Vec<String>,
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
            log: Vec::new(),
        }
    }
}

/// The stack every compile needs (DESIGN.md §2.10: the passes recurse once
/// per nesting level).
pub const COMPILER_STACK_SIZE: usize = 256 << 20;

/// Runs `f` on a new thread with [`COMPILER_STACK_SIZE`] of stack and waits
/// for it. A panic in `f` is returned as `Err` with its payload.
pub fn run_on_compiler_stack<R: Send>(f: impl FnOnce() -> R + Send) -> std::thread::Result<R> {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .name("asc".into())
            .stack_size(COMPILER_STACK_SIZE)
            .spawn_scoped(s, f)
            .expect("asc-rs: cannot spawn the compiler thread")
            .join()
    })
}

/// The message of a panic payload (`panic!` with a literal or a format).
pub fn panic_message(p: &(dyn std::any::Any + Send)) -> String {
    p.downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| p.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "(non-string panic)".to_owned())
}

/// A panic turned into a diagnostic: `asc_abc::unported_panic!` becomes
/// `Unported`, anything else an ICE.
fn panic_diagnostic(p: &(dyn std::any::Any + Send)) -> Diagnostic {
    let msg = panic_message(p);
    match msg.strip_prefix("asc: unported: ") {
        Some(what) => Diagnostic::unported(None, None, what),
        None => Diagnostic::ice(None, None, msg),
    }
}

/// Runs a driver body. A returned diagnostic (a step that cannot go on) or a
/// panic (an unported callee or an ICE) is recorded in the session's
/// diagnostics, after everything reported so far, and gives `None`.
fn guarded<T>(
    sess: &mut Session,
    body: impl FnOnce(&mut Session) -> Result<T, Diagnostic>,
) -> Option<T> {
    match catch_unwind(AssertUnwindSafe(|| body(&mut *sess))) {
        Ok(Ok(t)) => Some(t),
        Ok(Err(d)) => {
            sess.diags.push(d);
            None
        }
        Err(p) => {
            sess.diags.push(panic_diagnostic(&*p));
            None
        }
    }
}

/// What a driver hands to [`finish`] on success.
struct Emitted {
    abc: Vec<u8>,
    out_path: Option<PathBuf>,
    /// [`Output::slots`]
    slots: Option<dump_slots::SlotTable>,
    /// [`Output::swf`]
    swf: Option<Result<SwfFile, SwfError>>,
}

/// The end of every compile: resolve the diagnostics' locations, then
/// success (no errors and an ABC) or failure.
fn finish(
    mut sess: Session,
    emitted: Option<Emitted>,
    log: Vec<String>,
) -> Result<Output, Failure> {
    // A panic while resolving (an unported InputBuffer) leaves the
    // remaining locations unresolved; the messages still print.
    let _ = catch_unwind(AssertUnwindSafe(|| render::resolve_locations(&mut sess)));
    match emitted {
        Some(e) if !sess.diags.has_errors() => Ok(Output {
            abc: e.abc,
            warnings: sess
                .diags
                .take()
                .into_iter()
                .filter(|d| d.severity == Severity::Warning)
                .collect(),
            out_path: e.out_path,
            log,
            slots: e.slots,
            swf: e.swf,
        }),
        _ => Err(Failure {
            diagnostics: sess.diags.take(),
            log,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drivers_compile_an_empty_package() {
        let mut loader = MemLoader::new();
        loader.insert("a.as", "package {}");
        let opts = Options::default();
        let out = compile(&opts, Source::new("a.as"), &loader).unwrap();
        assert!(!out.abc.is_empty());
        let out = compile_scripts(&opts, &[Source::new("a.as")], &loader).unwrap();
        assert!(!out.abc.is_empty());
        // `-AS3` without `-import playerglobal.abc` has no AS3 namespace:
        // Java's #1004, not a port failure.
        let as3 = Options {
            as3: true,
            ..Options::default()
        };
        let f = compile(&as3, Source::new("a.as"), &loader).unwrap_err();
        assert!(
            !f.diagnostics.iter().any(Diagnostic::is_port_failure),
            "{f}"
        );
        assert!(f.to_string().contains("Error #1004"), "{f}");
        assert!(Options::from_main_args(&["a.as".into()]).is_ok());
    }

    #[test]
    fn panics_become_diagnostics() {
        let d = panic_diagnostic(&"asc: unported: X.java:1 y()");
        assert_eq!(d.code, asc_sema::diag::DiagCode::Unported);
        assert_eq!(d.message, "asc-rs: unported: X.java:1 y()");
        let d = panic_diagnostic(&String::from("boom"));
        assert_eq!(d.code, asc_sema::diag::DiagCode::Ice);
    }

    #[test]
    fn the_compiler_stack_runs_closures_that_borrow() {
        let v = [1, 2, 3];
        assert_eq!(run_on_compiler_stack(|| v.iter().sum::<i32>()).unwrap(), 6);
        assert!(run_on_compiler_stack(|| panic!("x")).is_err());
    }
}
