// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Diagnostic rendering per entry point (Zone I; owner: WP K).
//!
//! `Main` (asc.jar) prints through `CompilerHandler` ([`Diagnostic::render`],
//! also `Failure`'s `Display`); `ScriptCompiler` has no handler and prints
//! through `Context.missingHandler` ([`Diagnostic::render_missing_handler`]).
//! See `asc_sema::diag`.

use asc_sema::diag::Diagnostic;

/// How a driver prints its diagnostics.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum RenderStyle {
    /// `java -jar asc.jar` (`CompilerHandler`)
    #[default]
    Main,
    /// `ScriptCompiler` (`Context.missingHandler`)
    ScriptCompiler,
}

/// All diagnostics as the given entry point prints them.
pub fn render_all(diags: &[Diagnostic], style: RenderStyle) -> String {
    let mut out = String::new();
    for d in diags {
        match style {
            RenderStyle::Main => d.render(&mut out),
            RenderStyle::ScriptCompiler => d.render_missing_handler(&mut out),
        }
    }
    out
}
