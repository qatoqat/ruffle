// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Diagnostics (DESIGN.md §2.10): the error/warning codes, the message
//! formatting of `Context.error`, the [`Diagnostics`] sink, asc's two text
//! renderings, and the [`unported!`](crate::unported) / [`ice!`](crate::ice)
//! macros.
//!
//! Zone I. The message *text* follows Java exactly (`Context.replaceStringArg`,
//! `shellErrorString`, `CompilerHandler.error`), because the corpus compares
//! asc's diagnostics.
//!
//! # How a diagnostic flows
//!
//! Java formats the message and resolves the line and column at the moment it
//! reports (`Context.error` → `localizedError` → the handler). Here a reporter
//! builds a [`Diagnostic`] with a formatted [`Diagnostic::message`], fills
//! [`Diagnostic::loc`] from its file's input if it has one, and pushes it into
//! [`Diagnostics`], which counts errors like `ContextStatics.errCount`.
//!
//! - `Cx::error` (WP0c) is `Context.error`: [`Diagnostic::error`] + location.
//! - The scanner and parser format their own messages (they differ from
//!   `Context.error` in arity and prefixes) with [`shell_error_string`] and
//!   [`fill_template`], and build the diagnostic with [`Diagnostic::coded`].
//! - `cx.internalError` is [`Diagnostic::internal`].
//! - Rust-only: [`unported!`](crate::unported) for code not ported yet,
//!   [`ice!`](crate::ice) for broken invariants (where Java would throw an NPE).
//!   Both count as errors, so the driver stops before emitting wrong output.

mod codes;

use std::fmt;

use crate::idx::{FileId, NodeId};
use crate::jvm::utf16_len;

pub use self::codes::{ErrorCode, WarningCode};
pub use crate::{ice, unported};

impl ErrorCode {
    /// Every error code, sorted by code.
    pub fn all() -> impl ExactSizeIterator<Item = ErrorCode> {
        codes::ERROR_TABLE.iter().map(|e| e.0)
    }

    /// The Java `int` value (`ErrorConstants.kError_*`).
    pub fn code(self) -> u32 {
        self as u32
    }

    /// The code for a Java `int`, if it is an error constant.
    pub fn from_code(code: u32) -> Option<Self> {
        let i = codes::ERROR_TABLE
            .binary_search_by_key(&code, |e| e.0.code())
            .ok()?;
        Some(codes::ERROR_TABLE[i].0)
    }

    fn entry(self) -> &'static (ErrorCode, &'static str, &'static str) {
        let i = codes::ERROR_TABLE
            .binary_search_by_key(&self.code(), |e| e.0.code())
            .expect("asc: ERROR_TABLE covers every ErrorCode");
        &codes::ERROR_TABLE[i]
    }

    /// The Java constant name, such as `kError_UnfoundProperty`.
    pub fn java_name(self) -> &'static str {
        self.entry().1
    }

    /// The English message template (`Context.errorString`), with `%s`
    /// placeholders.
    pub fn message(self) -> &'static str {
        self.entry().2
    }
}

impl WarningCode {
    /// Every warning code, sorted by code.
    pub fn all() -> impl ExactSizeIterator<Item = WarningCode> {
        codes::WARNING_TABLE.iter().map(|e| e.0)
    }

    /// The Java `int` value (`WarningConstants.k*`).
    pub fn code(self) -> u32 {
        self as u32
    }

    /// The code for a Java `int`, if it is a warning constant.
    pub fn from_code(code: u32) -> Option<Self> {
        let i = codes::WARNING_TABLE
            .binary_search_by_key(&code, |e| e.0.code())
            .ok()?;
        Some(codes::WARNING_TABLE[i].0)
    }

    fn entry(self) -> &'static (WarningCode, &'static str, &'static str) {
        let i = codes::WARNING_TABLE
            .binary_search_by_key(&self.code(), |e| e.0.code())
            .expect("asc: WARNING_TABLE covers every WarningCode");
        &codes::WARNING_TABLE[i]
    }

    /// The Java constant name, such as `kWarning_NoTypeDecl`.
    pub fn java_name(self) -> &'static str {
        self.entry().1
    }

    /// The English message template, with `%s` placeholders.
    pub fn message(self) -> &'static str {
        self.entry().2
    }
}

// ---------------------------------------------------------------------------
// Message formatting
// ---------------------------------------------------------------------------

/// How messages are spelled. Java keeps these as `static` flags on
/// `ContextStatics`; here they belong to the session's [`Diagnostics`].
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct MessageStyle {
    /// `ContextStatics.useVerboseErrors` (default `true`): prefix
    /// `[Compiler] Error #<code>: `.
    pub verbose: bool,
    /// `ContextStatics.useSanityStyleErrors` (`-sanity`): print the code and
    /// the arguments instead of the message.
    pub sanity: bool,
}

impl Default for MessageStyle {
    fn default() -> Self {
        Self {
            verbose: true,
            sanity: false,
        }
    }
}

/// `Context.shellErrorString(int)`: the template, with the verbose prefix if
/// enabled.
pub fn shell_error_string(code: ErrorCode, style: MessageStyle) -> String {
    if style.verbose {
        format!("[Compiler] Error #{}: {}", code.code(), code.message())
    } else {
        code.message().to_owned()
    }
}

/// `Context.replaceStringArg(StringBuilder, String, int, String)`.
///
/// `start == None` is Java's `-1` ("no more `%` to replace"). Copies the
/// template from `start` up to the next `%`, then `arg`, and returns the
/// position after the two-character placeholder. Without a further `%` it
/// copies the rest of the template and returns `None`.
pub fn replace_string_arg(
    out: &mut String,
    template: &str,
    start: Option<usize>,
    arg: &str,
) -> Option<usize> {
    let start = start?;
    match template[start..].find('%') {
        Some(rel) => {
            let subst = start + rel;
            out.push_str(&template[start..subst]);
            out.push_str(arg);
            // Java skips two UTF-16 units: `%` and the `s` after it.
            let after = template[subst + 1..]
                .chars()
                .next()
                .map_or(0, char::len_utf8);
            Some(subst + 1 + after)
        }
        None => {
            out.push_str(&template[start..]);
            None
        }
    }
}

/// The `replaceStringArg` chain every Java reporter runs: one call per
/// argument, then the remainder of the template if a placeholder was the last
/// thing replaced.
///
/// The number of arguments matters. `Context.error` always passes three (unused
/// ones are `""`), the parser two and the scanner one; a template with more `%s`
/// than arguments keeps the extra `%s` verbatim.
pub fn fill_template(template: &str, args: &[&str]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut next = Some(0);
    for arg in args {
        next = replace_string_arg(&mut out, template, next, arg);
    }
    if let Some(next) = next {
        out.push_str(&template[next..]);
    }
    out
}

/// The message `Context.error(int, int, String, String, String)` builds.
/// `args` holds at most three arguments; missing ones are `""`, as in the
/// Java overloads.
pub fn context_error_message(code: ErrorCode, args: &[&str], style: MessageStyle) -> String {
    assert!(
        args.len() <= 3,
        "asc: Context.error takes at most 3 arguments"
    );
    let arg = |i: usize| args.get(i).copied().unwrap_or("");
    if style.sanity {
        format!(
            "code={}; arg1={}; arg2={}; arg3={}",
            code.code(),
            arg(0),
            arg(1),
            arg(2)
        )
    } else {
        fill_template(&shell_error_string(code, style), &[arg(0), arg(1), arg(2)])
    }
}

// ---------------------------------------------------------------------------
// Diagnostic
// ---------------------------------------------------------------------------

/// Whether a diagnostic counts towards the error count.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum Severity {
    Error,
    Warning,
}

/// What a diagnostic is about.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum DiagCode {
    /// A coded error (`Context.error`, or the scanner/parser `error`).
    Error(ErrorCode),
    /// A coded warning (LintEvaluator only, which is out of scope).
    Warning(WarningCode),
    /// `Context.internalError`: asc's own internal error, reported with
    /// `kError_InternalError` and an unlocalized message. Part of asc's
    /// behaviour, so its text must match.
    Internal,
    /// Rust only: the Java code at this point is not ported yet.
    Unported,
    /// Rust only: an invariant broke where Java would throw (NPE,
    /// `ClassCastException`) or report an internal error of its own.
    Ice,
}

impl DiagCode {
    /// The `code` Java passes to the handler. Rust-only kinds use
    /// `kError_InternalError`.
    pub fn java_code(self) -> i32 {
        match self {
            DiagCode::Error(c) => c.code() as i32,
            DiagCode::Warning(c) => c.code() as i32,
            DiagCode::Internal | DiagCode::Unported | DiagCode::Ice => {
                ErrorCode::InternalError.code() as i32
            }
        }
    }
}

/// A resolved source location: what Java hands to the handler next to the
/// message.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SourceLoc {
    /// `Context.getErrorOrigin()` (or `InputBuffer.origin` in the scanner and
    /// parser): the path as given on the command line.
    pub origin: String,
    /// 1-based line (`InputBuffer.getLnNum`); `-1` without an input.
    pub line: i32,
    /// 1-based column (`InputBuffer.getColPos`); `-1` without an input.
    pub col: i32,
    /// `InputBuffer.getLineText`; empty when Java passes `""`.
    pub source: String,
}

/// One reported diagnostic.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: DiagCode,
    /// The file being compiled when it was reported (Java's current
    /// `Context`). `None` for session-level diagnostics.
    pub file: Option<FileId>,
    /// UTF-16 offset in that file. `None` is Java's `-1`, which
    /// `localizedError` clamps to 0 when it resolves the location.
    pub pos: Option<u32>,
    /// The `%s` arguments as passed (for tooling and the sanity style).
    pub args: Vec<String>,
    /// The final message text, as Java hands it to the handler.
    pub message: String,
    /// Line, column and source text, filled in by the reporter (see the
    /// module docs). `None` renders the message alone. Boxed to keep
    /// `Diagnostic` small: it is the error type of many `Result`s.
    pub loc: Option<Box<SourceLoc>>,
}

impl Diagnostic {
    /// `Context.error(pos, error, arg1, arg2, arg3)`: an error with the message
    /// formatted as `Context.error` does. The caller fills [`Self::loc`].
    pub fn error(
        file: Option<FileId>,
        pos: Option<u32>,
        code: ErrorCode,
        args: &[&str],
        style: MessageStyle,
    ) -> Self {
        let message = context_error_message(code, args, style);
        Self::coded(file, pos, code, args, message)
    }

    /// A coded error whose message the caller formatted itself (scanner and
    /// parser `error`, see [`fill_template`]).
    pub fn coded(
        file: Option<FileId>,
        pos: Option<u32>,
        code: ErrorCode,
        args: &[&str],
        message: String,
    ) -> Self {
        Self {
            severity: Severity::Error,
            code: DiagCode::Error(code),
            file,
            pos,
            args: args.iter().map(|&a| a.to_owned()).collect(),
            message,
            loc: None,
        }
    }

    /// A warning with its template filled from `args`.
    pub fn warning(
        file: Option<FileId>,
        pos: Option<u32>,
        code: WarningCode,
        args: &[&str],
    ) -> Self {
        Self {
            severity: Severity::Warning,
            code: DiagCode::Warning(code),
            file,
            pos,
            args: args.iter().map(|&a| a.to_owned()).collect(),
            message: fill_template(code.message(), args),
            loc: None,
        }
    }

    /// `Context.internalError(pos, msg)`: the message is used verbatim.
    pub fn internal(file: Option<FileId>, pos: Option<u32>, msg: impl Into<String>) -> Self {
        Self::uncoded(DiagCode::Internal, file, pos, msg.into())
    }

    /// Rust only: `what` (a Java method in `// java:` tag form, or a pass and
    /// node kind) has not been ported. Counts as an error.
    pub fn unported(file: Option<FileId>, pos: Option<u32>, what: &str) -> Self {
        Self::uncoded(
            DiagCode::Unported,
            file,
            pos,
            format!("asc-rs: unported: {what}"),
        )
    }

    /// Rust only: an internal compiler error. Counts as an error.
    pub fn ice(file: Option<FileId>, pos: Option<u32>, msg: impl fmt::Display) -> Self {
        Self::uncoded(
            DiagCode::Ice,
            file,
            pos,
            format!("asc-rs: internal error: {msg}"),
        )
    }

    fn uncoded(code: DiagCode, file: Option<FileId>, pos: Option<u32>, message: String) -> Self {
        Self {
            severity: Severity::Error,
            code,
            file,
            pos,
            args: Vec::new(),
            message,
            loc: None,
        }
    }

    /// Sets [`Self::loc`].
    pub fn with_loc(mut self, loc: SourceLoc) -> Self {
        self.loc = Some(Box::new(loc));
        self
    }

    /// True for diagnostics that only exist because the port is incomplete or
    /// broken (`Unported`, `Ice`).
    pub fn is_port_failure(&self) -> bool {
        matches!(self.code, DiagCode::Unported | DiagCode::Ice)
    }

    /// Renders as asc does through `Main` (a default `CompilerHandler`).
    pub fn render(&self, out: &mut String) {
        match &self.loc {
            Some(loc) => compiler_handler_error(out, &self.message, loc),
            None => {
                out.push('\n');
                out.push_str(&self.message);
                out.push('\n');
            }
        }
    }

    /// Renders as asc does without a handler (`ScriptCompiler`, through
    /// `Context.missingHandler`).
    pub fn render_missing_handler(&self, out: &mut String) {
        match &self.loc {
            Some(loc) => missing_handler(out, &self.message, loc),
            None => {
                out.push_str(&self.message);
                out.push_str("\n\n");
            }
        }
    }
}

/// [`Diagnostic::render`].
impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut s = String::new();
        self.render(&mut s);
        f.write_str(&s)
    }
}

/// `InputBuffer.getLinePointer(int)`: `col - 1` dots and a caret.
pub fn line_pointer(col: i32) -> String {
    let dots = usize::try_from(col - 1).unwrap_or(0);
    let mut s = ".".repeat(dots);
    s.push('^');
    s
}

/// `CompilerHandler.error(String, int, int, String, String)`, printing to
/// `System.err` (`println` ends lines with `\n`).
fn compiler_handler_error(out: &mut String, msg: &str, loc: &SourceLoc) {
    let source_len = utf16_len(loc.source.as_str());
    let size = if loc.col > 70 {
        // Position of error.
        usize::try_from(loc.col + 10).unwrap_or(0)
    } else if source_len > 70 {
        // Total line length.
        70
    } else {
        source_len
    };
    let mut source = loc.source.clone();
    if size < source_len {
        source = utf16_prefix(&loc.source, size);
        source.push_str("...");
    }

    out.push('\n');
    out.push_str(msg);
    out.push('\n');
    // Only print position info if ln is a real value.
    if loc.line >= 0 {
        out.push_str(&format!(
            "   {}, Ln {}, Col {}: \n",
            loc.origin, loc.line, loc.col
        ));
    }
    if !source.is_empty() {
        out.push_str("   ");
        out.push_str(&source);
        out.push('\n');
        out.push_str("   ");
        out.push_str(&line_pointer(loc.col));
        out.push('\n');
    }
}

/// `Context.missingHandler(String, int, int, Object, String)`.
fn missing_handler(out: &mut String, msg: &str, loc: &SourceLoc) {
    out.push_str(msg);
    out.push('\n');
    out.push_str(&format!(
        "   {}, Ln {}, Col {}: \n",
        loc.origin, loc.line, loc.col
    ));
    if !loc.source.is_empty() {
        out.push_str("   ");
        out.push_str(&loc.source);
        out.push('\n');
        out.push_str("   ");
        out.push_str(&line_pointer(loc.col));
        out.push('\n');
    }
    out.push('\n');
}

/// `s.substring(0, units)` in UTF-16 units.
///
/// QUIRK: if the cut splits a surrogate pair, Java keeps the lone high
/// surrogate, which `System.err` then prints as `?`.
fn utf16_prefix(s: &str, units: usize) -> String {
    let mut out = String::new();
    let mut n = 0;
    for c in s.chars() {
        let w = c.len_utf16();
        if n + w > units {
            if n < units {
                out.push('?');
            }
            break;
        }
        out.push(c);
        n += w;
    }
    out
}

// ---------------------------------------------------------------------------
// The sink
// ---------------------------------------------------------------------------

/// The session's diagnostic sink. Java prints through the handler as it goes
/// and keeps only `ContextStatics.errCount`; here the diagnostics are kept in
/// report order and rendered by the driver.
///
/// The error count is session-wide, as `ContextStatics.errCount` is shared by
/// every `Context` of a compilation (so `cx.errorCount()` in `ScriptCompiler`
/// counts the errors of all files).
#[derive(Clone, Default, Debug)]
pub struct Diagnostics {
    list: Vec<Diagnostic>,
    error_count: u32,
    /// How coded messages are spelled.
    pub style: MessageStyle,
}

impl Diagnostics {
    pub fn new(style: MessageStyle) -> Self {
        Self {
            list: Vec::new(),
            error_count: 0,
            style,
        }
    }

    /// Records `d`; errors bump the error count (`++statics.errCount`).
    pub fn push(&mut self, d: Diagnostic) {
        if d.severity == Severity::Error {
            self.error_count += 1;
        }
        self.list.push(d);
    }

    /// `Context.errorCount()`.
    pub fn error_count(&self) -> u32 {
        self.error_count
    }

    pub fn has_errors(&self) -> bool {
        self.error_count > 0
    }

    /// All diagnostics, in report order.
    pub fn iter(&self) -> std::slice::Iter<'_, Diagnostic> {
        self.list.iter()
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Fills [`Diagnostic::loc`] where it is missing and the diagnostic has a
    /// file. `resolve(file, pos)` gets `pos` clamped as `localizedError` does
    /// (`-1` → 0).
    pub fn resolve_locations(&mut self, mut resolve: impl FnMut(FileId, u32) -> SourceLoc) {
        for d in &mut self.list {
            if let (None, Some(file)) = (&d.loc, d.file) {
                d.loc = Some(Box::new(resolve(file, d.pos.unwrap_or(0))));
            }
        }
    }

    /// Takes the diagnostics out. The error count is kept.
    pub fn take(&mut self) -> Vec<Diagnostic> {
        std::mem::take(&mut self.list)
    }

    pub fn into_vec(self) -> Vec<Diagnostic> {
        self.list
    }
}

impl<'a> IntoIterator for &'a Diagnostics {
    type Item = &'a Diagnostic;
    type IntoIter = std::slice::Iter<'a, Diagnostic>;

    fn into_iter(self) -> Self::IntoIter {
        self.list.iter()
    }
}

// ---------------------------------------------------------------------------
// Reporting from passes: DiagContext + macros
// ---------------------------------------------------------------------------

/// Something that can report a diagnostic for "the current file": `Cx`
/// (WP0c implements it, resolving the location in [`DiagContext::report`]),
/// or a bare [`Diagnostics`].
pub trait DiagContext {
    /// Records `d`. An implementation with access to the input should fill
    /// [`Diagnostic::loc`] first, as Java resolves it at report time.
    fn report(&mut self, d: Diagnostic);

    /// The file currently being compiled.
    fn diag_file(&self) -> Option<FileId>;

    /// `node.pos()`, or `None` for synthetic nodes.
    fn node_pos(&self, _node: NodeId) -> Option<u32> {
        None
    }
}

impl DiagContext for Diagnostics {
    fn report(&mut self, d: Diagnostic) {
        self.push(d);
    }

    fn diag_file(&self) -> Option<FileId> {
        None
    }
}

/// Support for [`unported!`](crate::unported): reports and returns `()`.
#[doc(hidden)]
pub fn report_unported<C: DiagContext + ?Sized>(cx: &mut C, what: &str, node: Option<NodeId>) {
    let pos = node.and_then(|n| cx.node_pos(n));
    let file = cx.diag_file();
    cx.report(Diagnostic::unported(file, pos, what));
}

/// Support for [`unported!`](crate::unported): reports and returns `T::default()`.
#[doc(hidden)]
pub fn report_unported_default<C: DiagContext + ?Sized, T: Default>(cx: &mut C, what: &str) -> T {
    report_unported(cx, what, None);
    T::default()
}

/// Support for [`unported!`](crate::unported), dispatcher form.
#[doc(hidden)]
pub fn report_unported_node<C: DiagContext + ?Sized, T: Default>(
    cx: &mut C,
    pass: &str,
    tag: &dyn fmt::Debug,
    node: NodeId,
) -> T {
    report_unported(cx, &format!("{pass}: {tag:?} ({node:?})"), Some(node));
    T::default()
}

/// Support for [`ice!`](crate::ice).
#[doc(hidden)]
pub fn report_ice<C: DiagContext + ?Sized>(cx: &mut C, pos: Option<u32>, msg: fmt::Arguments<'_>) {
    let file = cx.diag_file();
    cx.report(Diagnostic::ice(file, pos, msg));
}

/// Marks code whose Java original is not ported yet. It records an
/// [`DiagCode::Unported`] error (so the driver stops before emitting output)
/// and never panics.
///
/// The first argument is anything implementing
/// [`DiagContext`](crate::diag::DiagContext) by `&mut` (`cx: &mut Cx`, or
/// `&mut diags`). `what` names the Java method in `// java:` tag form.
///
/// - `unported!(cx, "Builder.java:292 ExplicitVar(…)")` evaluates to
///   `Default::default()` (`None`, `0`, `false`, `()`, …), for whole stub
///   bodies.
/// - `unported!(cx, "…" => expr)` evaluates to `expr`, for return types
///   without a useful `Default` (`NodeId`), or as a statement with `=> ()`.
/// - `unported!(cx, "FlowAnalyzer", tag, id)`: the dispatcher fallback arm
///   (DESIGN.md §2.9); takes the position from the node and evaluates to
///   `Default::default()`.
///
/// ```
/// use asc_syntax::diag::{DiagCode, Diagnostics};
/// use asc_syntax::unported;
///
/// fn fold(diags: &mut Diagnostics) -> Option<f64> {
///     unported!(diags, "ConstantEvaluator.java:1404 evaluate(Context, UnaryExpressionNode)")
/// }
/// let mut diags = Diagnostics::default();
/// assert_eq!(fold(&mut diags), None);
/// assert_eq!(diags.error_count(), 1);
/// assert_eq!(diags.iter().next().unwrap().code, DiagCode::Unported);
/// ```
#[macro_export]
macro_rules! unported {
    ($cx:expr, $pass:expr, $tag:expr, $node:expr $(,)?) => {
        $crate::diag::report_unported_node($cx, $pass, &$tag, $node)
    };
    ($cx:expr, $what:expr => $ret:expr $(,)?) => {{
        $crate::diag::report_unported($cx, $what, ::core::option::Option::None);
        $ret
    }};
    ($cx:expr, $what:expr $(,)?) => {
        $crate::diag::report_unported_default($cx, $what)
    };
}

/// Reports an internal compiler error (a Rust-side broken invariant where Java
/// would throw) as a [`DiagCode::Ice`] error and evaluates to `()`. Use it
/// instead of panicking on paths that depend on the input, so one bad file
/// does not end a corpus run. Java's own `cx.internalError` is
/// [`Diagnostic::internal`], not this.
///
/// `ice!(cx, pos, "format {}", args…)`, where `pos: Option<u32>` or `u32`.
///
/// ```
/// use asc_syntax::diag::Diagnostics;
/// use asc_syntax::ice;
///
/// let mut diags = Diagnostics::default();
/// ice!(&mut diags, 12, "slot {} has no type", 3);
/// assert_eq!(diags.iter().next().unwrap().message, "asc-rs: internal error: slot 3 has no type");
/// ```
#[macro_export]
macro_rules! ice {
    ($cx:expr, $pos:expr, $($fmt:tt)+) => {
        $crate::diag::report_ice(
            $cx,
            ::core::convert::Into::<::core::option::Option<u32>>::into($pos),
            ::core::format_args!($($fmt)+),
        )
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::idx::Idx;

    #[test]
    fn tables_match_the_java_constants() {
        assert_eq!(ErrorCode::all().len(), 178); // ErrorConstants.kNumErrorConstants
        assert_eq!(WarningCode::all().len(), 521); // kNumWarningConstants
        assert_eq!(ErrorCode::UnfoundProperty.code(), 1120);
        assert_eq!(
            ErrorCode::UnfoundProperty.message(),
            "Access of undefined property %s."
        );
        assert_eq!(
            ErrorCode::UnfoundProperty.java_name(),
            "kError_UnfoundProperty"
        );
        assert_eq!(
            ErrorCode::UnknownNamespace.java_name(),
            "kError_Unknown_Namespace"
        );
        assert_eq!(WarningCode::NoTypeDecl.code(), 1008);
        assert_eq!(
            WarningCode::NoTypeDeclSpecific.message(),
            "%s '%s' has no type declaration."
        );
        assert_eq!(
            WarningCode::UnsupportedPropDisplayObjectUnderAlpha.java_name(),
            "kUnsupportedProp_DisplayObject__alpha"
        );
        // Java escapes are decoded.
        assert_eq!(
            ErrorCode::ParserExpectingLeftBraceOrStringLiteral.message(),
            "Syntax Error: expecting a left brace({)or string literal(\"\")."
        );
    }

    #[test]
    fn from_code_round_trips() {
        for c in ErrorCode::all() {
            assert_eq!(ErrorCode::from_code(c.code()), Some(c));
        }
        for c in WarningCode::all() {
            assert_eq!(WarningCode::from_code(c.code()), Some(c));
        }
        assert_eq!(ErrorCode::from_code(1001), None);
        assert_eq!(ErrorCode::from_code(0), None);
    }

    #[test]
    fn replace_string_arg_matches_java() {
        assert_eq!(fill_template("a %s b %s c", &["X", "Y"]), "a X b Y c");
        // More arguments than placeholders: the rest of the template once.
        assert_eq!(fill_template("a %s b", &["X", "Y", "Z"]), "a X b");
        assert_eq!(fill_template("no args", &["X", "", ""]), "no args");
        // Fewer arguments than placeholders: the extra `%s` stays.
        assert_eq!(fill_template("%s and %s.", &["X"]), "X and %s.");
        // Placeholder at the very end.
        assert_eq!(fill_template("%s", &["X"]), "X");
        assert_eq!(fill_template("x%s", &["X", ""]), "xX");
        assert_eq!(fill_template("t", &[]), "t");
    }

    #[test]
    fn context_error_formats_like_java() {
        let verbose = MessageStyle::default();
        assert_eq!(
            context_error_message(ErrorCode::UnfoundProperty, &["foo"], verbose),
            "[Compiler] Error #1120: Access of undefined property foo."
        );
        // Unused placeholders become "" because Context.error pads to three args.
        assert_eq!(
            context_error_message(ErrorCode::UndefinedProperty, &["x"], verbose),
            "[Compiler] Error #1119: Access of possibly undefined property x through a reference with static type ."
        );
        let plain = MessageStyle {
            verbose: false,
            sanity: false,
        };
        assert_eq!(
            context_error_message(ErrorCode::BaseClassIsFinal, &[], plain),
            "Base class is final."
        );
        let sanity = MessageStyle {
            verbose: true,
            sanity: true,
        };
        assert_eq!(
            context_error_message(ErrorCode::UnfoundProperty, &["foo"], sanity),
            "code=1120; arg1=foo; arg2=; arg3="
        );
    }

    fn loc(source: &str, col: i32) -> SourceLoc {
        SourceLoc {
            origin: "t.as".to_owned(),
            line: 3,
            col,
            source: source.to_owned(),
        }
    }

    #[test]
    fn renders_like_compiler_handler() {
        let d = Diagnostic::error(
            None,
            Some(0),
            ErrorCode::UnfoundProperty,
            &["foo"],
            MessageStyle::default(),
        )
        .with_loc(loc("trace(foo);", 7));
        assert_eq!(
            d.to_string(),
            "\n[Compiler] Error #1120: Access of undefined property foo.\n   t.as, Ln 3, Col 7: \n   trace(foo);\n   ......^\n"
        );

        let mut s = String::new();
        d.render_missing_handler(&mut s);
        assert_eq!(
            s,
            "[Compiler] Error #1120: Access of undefined property foo.\n   t.as, Ln 3, Col 7: \n   trace(foo);\n   ......^\n\n"
        );
    }

    #[test]
    fn compiler_handler_truncates_long_lines() {
        let long = "x".repeat(100);
        let mut s = String::new();
        compiler_handler_error(&mut s, "m", &loc(&long, 5));
        assert!(s.contains(&format!("   {}...\n", "x".repeat(70))));

        let mut s = String::new();
        compiler_handler_error(&mut s, "m", &loc(&long, 80));
        assert!(s.contains(&format!("   {}...\n", "x".repeat(90))));

        // Splitting a surrogate pair leaves a `?`.
        let mut src = "a".repeat(69);
        src.push('\u{1F600}');
        src.push_str(&"b".repeat(10));
        assert_eq!(utf16_prefix(&src, 70), format!("{}?", "a".repeat(69)));

        // No position line when ln < 0; no source lines when source is empty.
        let mut s = String::new();
        let mut l = loc("", 1);
        l.line = -1;
        compiler_handler_error(&mut s, "m", &l);
        assert_eq!(s, "\nm\n");
    }

    #[test]
    fn line_pointer_matches_java() {
        assert_eq!(line_pointer(1), "^");
        assert_eq!(line_pointer(4), "...^");
        assert_eq!(line_pointer(0), "^");
        assert_eq!(line_pointer(-1), "^");
    }

    struct FakeCx {
        diags: Diagnostics,
        file: FileId,
    }

    impl DiagContext for FakeCx {
        fn report(&mut self, d: Diagnostic) {
            self.diags.push(d.with_loc(loc("", 1)));
        }
        fn diag_file(&self) -> Option<FileId> {
            Some(self.file)
        }
        fn node_pos(&self, node: NodeId) -> Option<u32> {
            Some(node.index() as u32 * 10)
        }
    }

    #[derive(Copy, Clone, Debug)]
    enum Tag {
        If,
        While,
    }

    fn stub_default(cx: &mut FakeCx) -> Option<u32> {
        unported!(
            cx,
            "FlowAnalyzer.java:1522 evaluate(Context, IfStatementNode)"
        )
    }

    fn stub_ret(cx: &mut FakeCx) -> u32 {
        unported!(cx, "X.java:1 y()" => 7)
    }

    fn dispatch(cx: &mut FakeCx, tag: Tag, id: NodeId) -> Option<u32> {
        match tag {
            Tag::While => Some(1),
            t => unported!(cx, "FlowAnalyzer", t, id),
        }
    }

    #[test]
    fn macros_report_and_return() {
        let file = FileId::from_index(0);
        let mut cx = FakeCx {
            diags: Diagnostics::default(),
            file,
        };
        assert_eq!(stub_default(&mut cx), None);
        assert_eq!(stub_ret(&mut cx), 7);
        let node = NodeId::from_index(4);
        assert_eq!(dispatch(&mut cx, Tag::While, node), Some(1));
        assert_eq!(dispatch(&mut cx, Tag::If, node), None);
        unported!(&mut cx, "statement form" => ());
        ice!(&mut cx, None, "bad {}", "kind");
        ice!(&mut cx, 3u32, "bad");

        assert_eq!(cx.diags.error_count(), 6);
        let v: Vec<_> = cx.diags.iter().collect();
        assert!(v.iter().all(|d| d.file == Some(file) && d.loc.is_some()));
        assert_eq!(
            v[0].message,
            "asc-rs: unported: FlowAnalyzer.java:1522 evaluate(Context, IfStatementNode)"
        );
        assert_eq!(v[0].pos, None);
        assert_eq!(v[2].code, DiagCode::Unported);
        assert_eq!(v[2].pos, Some(40));
        assert!(
            v[2].message
                .starts_with("asc-rs: unported: FlowAnalyzer: If (")
        );
        assert_eq!(v[4].code, DiagCode::Ice);
        assert_eq!(v[4].message, "asc-rs: internal error: bad kind");
        assert_eq!(v[5].pos, Some(3));
        assert!(v.iter().all(|d| d.is_port_failure()));
        assert_eq!(
            v[4].code.java_code(),
            ErrorCode::InternalError.code() as i32
        );
    }

    #[test]
    fn sink_counts_errors_only() {
        let mut diags = Diagnostics::default();
        diags.push(Diagnostic::warning(
            None,
            None,
            WarningCode::NoTypeDeclSpecific,
            &["variable", "x"],
        ));
        assert_eq!(diags.error_count(), 0);
        assert_eq!(
            diags.iter().next().unwrap().message,
            "variable 'x' has no type declaration."
        );
        diags.push(Diagnostic::internal(
            Some(FileId::from_index(1)),
            None,
            "invalid this_kind",
        ));
        assert_eq!(diags.error_count(), 1);
        diags.resolve_locations(|f, pos| SourceLoc {
            origin: format!("{}", f.index()),
            line: 1,
            col: pos as i32 + 1,
            source: String::new(),
        });
        let d = diags.iter().nth(1).unwrap();
        assert_eq!(d.message, "invalid this_kind");
        assert_eq!(d.loc.as_ref().map(|l| l.col), Some(1));
        assert!(diags.iter().next().unwrap().loc.is_none());
        let taken = diags.take();
        assert_eq!(taken.len(), 2);
        assert!(diags.is_empty());
        assert_eq!(diags.error_count(), 1);
    }
}
