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

use asc_sema::diag::{Diagnostic, Diagnostics, SourceLoc};
use asc_sema::idx::FileId;
use asc_sema::session::Session;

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

/// `Compiler.doCompile`'s summary after a failed compile (stderr): a blank
/// line, then `1 error found` or `N errors found`. Empty for no errors.
// java: Compiler.java:410 doCompile(…) (error count lines)
pub fn error_summary(error_count: u32) -> String {
    match error_count {
        0 => String::new(),
        1 => "\n1 error found\n".to_owned(),
        n => format!("\n{n} errors found\n"),
    }
}

/// `Compiler.doCompile`'s line after writing `<scriptname>.abc` (stderr): a
/// blank line, then `<scriptname>.abc, <n> bytes written` unless `quiet`
/// (`-sanity`, or a `-swf` that reports the SWF instead).
// java: Compiler.java:477 doCompile(…) (bytes written)
pub fn bytes_written(scriptname: &str, len: usize, quiet: bool) -> String {
    if quiet {
        "\n".to_owned()
    } else {
        format!("\n{scriptname}.abc, {len} bytes written\n")
    }
}

/// Fills in the line, column and source text of every diagnostic that has
/// a file but no location yet, as `Context.localizedError(pos, msg, code)`
/// does when it reports: `getErrorOrigin()`, `getInputLine(pos)`,
/// `getInputCol(pos)` and `getErrorLineText(pos)` of the file the error was
/// reported in (`-1`, `-1` and `""` for a file without input). Java resolves
/// at report time; a file's input never changes after it is parsed, so
/// resolving at the end gives the same text.
// java: Context.java:288 localizedError(int, String, int)
pub fn resolve_locations(sess: &mut Session) {
    // First compute every location (this calls into the input buffers and
    // may panic while they are unported; the diagnostics stay intact).
    let wanted: Vec<Option<(FileId, u32)>> = sess
        .diags
        .iter()
        .map(|d| match (d.file, &d.loc) {
            (Some(file), None) if !d.is_port_failure() => Some((file, d.pos.unwrap_or(0))),
            _ => None,
        })
        .collect();
    let mut locs = Vec::with_capacity(wanted.len());
    for w in wanted {
        locs.push(w.map(|(file, pos)| source_loc(sess, file, pos)));
    }
    // Then put them in. Rebuilding the sink keeps the error count: it is the
    // number of error diagnostics pushed.
    let style = sess.diags.style;
    let list = sess.diags.take();
    let mut diags = Diagnostics::new(style);
    for (mut d, loc) in list.into_iter().zip(locs) {
        if let Some(loc) = loc {
            d.loc = Some(Box::new(loc));
        }
        diags.push(d);
    }
    sess.diags = diags;
}

/// `localizedError`'s location of `pos` in `file`.
fn source_loc(sess: &mut Session, file: FileId, pos: u32) -> SourceLoc {
    let has_input = sess.files[file].input.is_some();
    let cx = sess.cx(file);
    let origin = cx.atoms.str(cx.get_error_origin()).to_owned();
    if has_input {
        SourceLoc {
            origin,
            line: cx.get_input_line(pos),
            col: cx.get_input_col(pos),
            source: cx.get_error_line_text(pos),
        }
    } else {
        SourceLoc {
            origin,
            line: -1,
            col: -1,
            source: String::new(),
        }
    }
}
