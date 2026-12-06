// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! The parser: `Parser.java` (Zone I, bound by the AST contract: it must
//! build exactly the nodes, in the order and with the positions, that the
//! Java parser builds through the NodeFactory).
//!
//! # Ownership (C1–C3 split by function groups)
//!
//! | File | Owner | Java |
//! |---|---|---|
//! | `mod.rs` | **C1** | the `Parser` state, construction, errors and error recovery, token helpers (`shift`, `match`, `lookahead`, semicolons), token sets and precedences (Parser.java:1–700) |
//! | `expr.rs` | C1 | identifiers, qualified identifiers, primary/postfix/new/unary/binary/conditional/assignment expressions, arguments, literals (array, object, regexp, vector), types (Parser.java:700–3275) |
//! | `xml.rs` | C1 | XML/E4X literals (`parseXMLLiteral` …) |
//! | `stmt.rs` | C2 | statements (Parser.java:3275–4200) |
//! | `defs.rs` | C3 | definitions: variables, functions, classes, interfaces, namespaces, packages |
//! | `directives.rs` | C3 | directives, pragmas, `include`, config namespaces, `parseProgram` |
//!
//! Every file adds methods to the one [`Parser`] (`impl Parser<'_>`).
//! C2/C3: add your `mod` line to the module list below and your state needs
//! (fields, options) to [`Parser`] / [`ParseOptions`]; both are additive
//! edits to this file. `stubs.rs` holds `unported_panic!` placeholders for
//! the C2/C3 methods C1 calls; delete a placeholder when you port the method.
//!
//! # Shape
//!
//! - The parser borrows what the Java `Context` gives it: the AST arena
//!   (with the session's NodeFactory state), the interner, the
//!   [`FactoryEnv`] and the [`FactoryHost`] callbacks. Factory calls go
//!   through [`Parser::nf`], which wraps the host so that
//!   `cx.parser.error(code)` from inside the NodeFactory is reported at the
//!   scanner's mark, as in Java.
//! - Java's `ctx.input` is the scanner's input; [`Parser::into_input`] gives
//!   it back so the driver can keep it as the file's input.
//! - Errors never unwind: like Java, they report and recover
//!   (`skiperror`), and the grammar functions return what Java returns.
//!   Java `null` results are `None`.

use crate::ast::Ast;
use crate::ast::factory::{FactoryEnv, FactoryHost, Nf};
use crate::diag::{
    Diagnostic, ErrorCode, MessageStyle, SourceLoc, fill_template, shell_error_string,
};
use crate::idx::{Atom, FileId, Interner, LookupSet, NodeId, RefId};
use crate::input::InputBuffer;
use crate::jvm::Wtf8;
use crate::scanner::{Scanner, ScannerOptions};
use crate::token::TokenKind;

mod defs;
mod directives;
mod expr;
mod stmt;
mod stubs;
mod xml;

pub use directives::{IncludeHost, java_canonical_path};

#[cfg(test)]
mod tests;

use crate::features;

/// The `mode` argument of the grammar functions (`abbrevIfElse_mode` …
/// `noIn_mode`). The three `abbrev*` modes double as token classes in
/// `lookaheadSemicolon`/`matchSemicolon` (Java: "lookahead uses this
/// value").
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum Mode {
    /// `abbrevIfElse_mode` (= `ELSE_TOKEN`)
    AbbrevIfElse,
    /// `abbrevDoWhile_mode` (= `WHILE_TOKEN`)
    AbbrevDoWhile,
    /// `abbrevFunction_mode` (= `FUNCTION_TOKEN`)
    AbbrevFunction,
    /// `abbrev_mode`
    Abbrev,
    /// `full_mode`
    Full,
    /// `allowIn_mode`
    AllowIn,
    /// `noIn_mode`
    NoIn,
}

impl Mode {
    /// The token class a mode compares equal to in Java (`lt == mode`).
    pub fn token(self) -> Option<TokenKind> {
        match self {
            Mode::AbbrevIfElse => Some(TokenKind::Else),
            Mode::AbbrevDoWhile => Some(TokenKind::While),
            Mode::AbbrevFunction => Some(TokenKind::Function),
            Mode::Abbrev | Mode::Full | Mode::AllowIn | Mode::NoIn => None,
        }
    }
}

/// Java `Parser.ParseError`: how an error is reported and recovered from.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(crate) enum ParseError {
    /// Java's `catch_parameter` kind; no Java call site uses it.
    #[allow(dead_code)]
    CatchParameter,
    Syntax,
    Expression,
    Eos,
    Xml,
}

/// What the parser reads from `Context`/`ContextStatics` and its
/// constructor arguments.
#[derive(Clone, Debug, Default)]
pub struct ParseOptions {
    /// `emit_doc_info` (`-doc`; false for asc).
    pub emit_doc_info: bool,
    /// `save_comment_nodes`.
    pub save_comment_nodes: bool,
    /// The `block_kind_stack` an include parser inherits (`None`: start
    /// with `[EMPTY_TOKEN]`).
    pub block_kind_stack: Option<Vec<TokenKind>>,
    /// `is_include` (`parsing_include`).
    pub is_include: bool,
    /// `ctx.statics.dialect` (`ctx.dialect(n)` is `dialect == n`).
    pub dialect: i32,
    /// `ctx.statics.es4_vectors`.
    pub es4_vectors: bool,
    /// `ctx.statics.es4_nullability`.
    pub es4_nullability: bool,
    /// `ctx.statics.use_namespaces`.
    pub use_namespaces: Vec<Atom>,
    /// `ctx.getConfigVarCode()`: the `-define` values as source text
    /// (`parseConfigValues`). Additive (C3).
    pub config_var_code: Option<String>,
    /// The source `encoding` the parser passes to an included file's
    /// `InputBuffer` (`null`: the default). Additive (C3).
    pub encoding: Option<String>,
    /// `ContextStatics.useVerboseErrors` / `useSanityStyleErrors`.
    pub style: MessageStyle,
}

/// Java `Parser`.
pub struct Parser<'a> {
    pub ast: &'a mut Ast,
    pub atoms: &'a mut Interner,
    pub env: &'a FactoryEnv,
    pub host: &'a mut dyn FactoryHost,
    pub scanner: Scanner,
    pub opts: ParseOptions,
    /// The file being parsed (`ctx`; the NodeFactory's current context).
    pub file: FileId,
    /// `nextToken`: the lookahead, [`TokenKind::Empty`] when consumed.
    pub(crate) next_token: TokenKind,
    pub(crate) create_doc_info: bool,
    pub(crate) save_comment_nodes: bool,
    /// `comments`: every comment node, when comments are saved.
    pub comments: Vec<NodeId>,
    /// `block_kind_stack`
    pub block_kind_stack: Vec<TokenKind>,
    /// `current_class_name`
    pub current_class_name: Option<Atom>,
    pub(crate) within_package: bool,
    pub(crate) parsing_include: bool,
    /// `config_namespaces`: Java `ObjectList<HashSet<String>>`, lookup only.
    pub config_namespaces: Vec<LookupSet<Atom>>,
    /// `is_xmllist`: set by `parseXMLElement` for `parseXMLLiteral`.
    pub(crate) is_xmllist: bool,
}

/// Wraps the caller's host while the NodeFactory runs, so that
/// `cx.parser.error(code)` is reported at the scanner's mark.
struct ParserHost<'h, 'i> {
    inner: &'h mut dyn FactoryHost,
    input: &'i InputBuffer,
    file: FileId,
    style: MessageStyle,
}

impl FactoryHost for ParserHost<'_, '_> {
    fn error(&mut self, pos: i32, code: ErrorCode) {
        self.inner.error(pos, code);
    }

    fn parser_error(&mut self, code: ErrorCode) {
        let d = parser_diagnostic(
            self.input,
            self.file,
            self.style,
            ParseError::Syntax,
            code,
            "",
            "",
            -1,
        );
        self.inner.report_diagnostic(d);
    }

    fn as3_reference(&mut self, name: Atom) -> RefId {
        self.inner.as3_reference(name)
    }

    fn report_diagnostic(&mut self, d: Diagnostic) {
        self.inner.report_diagnostic(d);
    }

    fn error_count(&self) -> u32 {
        self.inner.error_count()
    }
}

/// The diagnostic `Parser.error(kind, code, arg1, arg2, pos)` reports.
// java: Parser.java:267 error(ParseError,int,String,String,int)
#[allow(clippy::too_many_arguments)]
fn parser_diagnostic(
    input: &InputBuffer,
    file: FileId,
    style: MessageStyle,
    kind: ParseError,
    code: ErrorCode,
    arg1: &str,
    arg2: &str,
    pos: i32,
) -> Diagnostic {
    let message = if style.sanity {
        format!("code={}; arg1={arg1}; arg2={arg2}", code.code())
    } else {
        fill_template(&shell_error_string(code, style), &[arg1, arg2])
    };
    let pos = if pos < 0 {
        input.position_of_mark()
    } else {
        pos
    };
    let source = if matches!(kind, ParseError::Syntax | ParseError::Eos) {
        input.get_line_text(pos)
    } else {
        String::new()
    };
    let loc = SourceLoc {
        origin: input.origin.clone(),
        line: input.get_ln_num(pos),
        col: input.get_col_pos(pos),
        source,
    };
    Diagnostic::coded(
        Some(file),
        u32::try_from(pos).ok(),
        code,
        &[arg1, arg2],
        message,
    )
    .with_loc(loc)
}

impl<'a> Parser<'a> {
    /// `new Parser(cx, in, origin, encoding, emit_doc_info,
    /// save_comment_nodes, block_kind_stack, is_include)` over a decoded
    /// input (`init` + `new Scanner`). The NodeFactory's context must be
    /// the file being parsed (`ast.nf.set_context`).
    // java: Parser.java:398 init(Context,String,boolean,boolean,IntList) + :447
    pub fn new(
        ast: &'a mut Ast,
        atoms: &'a mut Interner,
        env: &'a FactoryEnv,
        host: &'a mut dyn FactoryHost,
        input: InputBuffer,
        opts: ParseOptions,
    ) -> Self {
        let file = ast
            .nf
            .cx
            .expect("asc: Parser created without a NodeFactory context");
        // `nodeFactory.createDefaultDocComments(emit_doc_info)`
        ast.nf.create_default_doc_comments(opts.emit_doc_info);
        let block_kind_stack = opts
            .block_kind_stack
            .clone()
            .unwrap_or_else(|| vec![TokenKind::Empty]);
        let scanner = Scanner::new(
            input,
            ScannerOptions {
                save_comments: opts.save_comment_nodes | opts.emit_doc_info,
                es4_numerics: env.es4_numerics,
                style: opts.style,
                file: Some(file),
            },
        );
        Self {
            ast,
            atoms,
            env,
            host,
            scanner,
            file,
            next_token: TokenKind::Empty,
            create_doc_info: opts.emit_doc_info,
            save_comment_nodes: opts.save_comment_nodes,
            comments: Vec::new(),
            block_kind_stack,
            current_class_name: None,
            within_package: false,
            parsing_include: opts.is_include,
            config_namespaces: Vec::new(),
            is_xmllist: false,
            opts,
        }
    }

    /// Gives back the scanner's input (Java's `ctx.input`).
    pub fn into_input(self) -> InputBuffer {
        self.scanner.into_input()
    }

    /// Runs NodeFactory code (`nodeFactory.xxx(…)`). Arguments must be
    /// computed before the call (the closure cannot borrow the parser).
    pub fn nf<R>(&mut self, f: impl FnOnce(&mut Nf<'_>) -> R) -> R {
        let mut host = ParserHost {
            inner: &mut *self.host,
            input: &self.scanner.input,
            file: self.file,
            style: self.opts.style,
        };
        let mut nf = Nf {
            ast: &mut *self.ast,
            atoms: &mut *self.atoms,
            env: self.env,
            host: &mut host,
        };
        f(&mut nf)
    }

    /// `ctx.dialect(n)`.
    pub fn dialect(&self, n: i32) -> bool {
        self.opts.dialect == n
    }

    /// `scanner.input.positionOfMark()`.
    pub fn pos(&self) -> i32 {
        self.scanner.input.position_of_mark()
    }

    /// Interns a string (`"…".intern()`).
    pub fn intern(&mut self, s: &str) -> Atom {
        self.atoms.intern(s)
    }

    /// `scanner.getCurrentTokenText()`, interned (`.intern()`); the scanner's
    /// internal error for a token without text is forwarded, and the result
    /// is `""` where Java would go on with `null`.
    pub fn current_token_atom(&mut self) -> Atom {
        let text = self.scanner.get_current_token_text();
        self.flush_scanner_diagnostics();
        match text {
            Some(t) => self.atoms.intern_wtf8(&t),
            None => Atom::EMPTY,
        }
    }

    /// The current token's text compared with an ASCII string
    /// (`scanner.getCurrentTokenText().equals(s)`), without interning.
    pub fn current_token_is(&mut self, s: &str) -> bool {
        let text = self.scanner.get_current_token_text();
        self.flush_scanner_diagnostics();
        text.as_deref().and_then(Wtf8::as_str) == Some(s)
    }

    /// `scanner.getCurrentTokenTextOrTypeText(id)` as a string for messages.
    pub fn current_token_text_or_type_text(&self, id: TokenKind) -> String {
        self.scanner
            .get_current_token_text_or_type_text(id)
            .to_string_lossy()
            .into_owned()
    }

    /// Moves the scanner's queued diagnostics into the session, in order.
    pub fn flush_scanner_diagnostics(&mut self) {
        for d in self.scanner.take_diagnostics() {
            self.host.report_diagnostic(d);
        }
    }

    // -----------------------------------------------------------------------
    // Errors

    /// `error(errCode)`: a syntax error at the mark.
    // java: Parser.java:262 error(int)
    pub fn error(&mut self, code: ErrorCode) {
        self.error_at(ParseError::Syntax, code, "", "", -1);
    }

    /// `error(kind, errCode, arg1)` / `error(kind, errCode, arg1, arg2)`.
    // java: Parser.java:264 error(ParseError,int,String) + :265
    pub(crate) fn error_args(&mut self, kind: ParseError, code: ErrorCode, arg1: &str, arg2: &str) {
        self.error_at(kind, code, arg1, arg2, -1);
    }

    /// `error(kind, errCode, arg1, arg2, pos)`: reports through
    /// `ctx.localizedError` (only syntax and end-of-input errors carry the
    /// source line). Java returns `null`.
    // java: Parser.java:267 error(ParseError,int,String,String,int)
    pub(crate) fn error_at(
        &mut self,
        kind: ParseError,
        code: ErrorCode,
        arg1: &str,
        arg2: &str,
        pos: i32,
    ) {
        let d = parser_diagnostic(
            &self.scanner.input,
            self.file,
            self.opts.style,
            kind,
            code,
            arg1,
            arg2,
            pos,
        );
        self.host.report_diagnostic(d);
    }

    /// `ctx.error(pos, code, args…)` from the parser. Without arguments it
    /// is the host's `error(pos, code)`; with arguments the location is
    /// resolved from the file's input later.
    // java: Context.java:251 error(int,int,String,String,String)
    pub fn ctx_error(&mut self, pos: i32, code: ErrorCode, args: &[&str]) {
        if args.is_empty() {
            self.host.error(pos, code);
        } else {
            let d = Diagnostic::error(
                Some(self.file),
                u32::try_from(pos).ok(),
                code,
                args,
                self.opts.style,
            );
            self.host.report_diagnostic(d);
        }
    }

    /// `skiperror(ParseError)`: skips input after an error.
    // java: Parser.java:308 skiperror(ParseError)
    pub(crate) fn skip_error_kind(&mut self, e: ParseError) {
        use TokenKind as T;
        match e {
            ParseError::CatchParameter => loop {
                self.get_next_token();
                if matches!(self.next_token, T::RightParen | T::Eos) {
                    break;
                }
            },
            ParseError::Xml | ParseError::Eos => loop {
                self.get_next_token();
                if self.next_token == T::Eos {
                    break;
                }
            },
            ParseError::Syntax | ParseError::Expression => loop {
                if matches!(
                    self.next_token,
                    T::LeftParen
                        | T::RightParen
                        | T::LeftBrace
                        | T::RightBrace
                        | T::LeftBracket
                        | T::RightBracket
                        | T::Comma
                        | T::SemiColon
                        | T::Eos
                ) {
                    break;
                }
                self.get_next_token();
            },
        }
    }

    /// `skiperror(int tokenId)`: skips to `token_id` (or a recovery point).
    // java: Parser.java:353 skiperror(int)
    pub(crate) fn skip_error(&mut self, token_id: TokenKind) {
        use TokenKind as T;
        loop {
            if self.next_token == token_id {
                if token_id == T::RightBrace {
                    // Ignore attribute errors: the blocks are probably
                    // messed up.
                    let size = self.block_kind_stack.len();
                    self.block_kind_stack.clear();
                    self.block_kind_stack.resize(size, T::Error);
                }
                break;
            } else if self.next_token == T::Eos
                // Don't stop eating until the right brace is found.
                || (self.next_token == T::SemiColon && token_id != T::RightBrace)
            {
                break;
            } else if (self.next_token == T::LeftBrace && token_id != T::RightBrace)
                || self.next_token == T::RightBrace
            {
                self.scanner.retract();
                break;
            }
            self.get_next_token();
        }
    }

    // -----------------------------------------------------------------------
    // Tokens

    /// `shift()`: consumes the lookahead.
    // java: Parser.java:494 shift()
    pub fn shift(&mut self) {
        self.next_token = TokenKind::Empty;
    }

    /// `match(expectedTokenClass)`: consumes the expected token, or reports
    /// and recovers. Returns the token class consumed.
    // java: Parser.java:506 match(int)
    pub fn match_token(&mut self, expected: TokenKind) -> TokenKind {
        let lt = self.lookahead();

        if lt == expected {
            self.shift();
            return lt;
        }

        if lt == TokenKind::Error {
            let result = self.next_token;
            self.shift();
            return result;
        }

        let result;
        if expected == TokenKind::Eos {
            if self.host.error_count() == 0 {
                // Only if this is the first error.
                self.error(ErrorCode::ParserExtraCharsAfterEndOfProgram);
            }
            self.skip_error(TokenKind::Eos);
            result = self.next_token;
            self.shift();
        } else {
            let found = self.current_token_text_or_type_text(self.next_token);
            self.error_args(
                ParseError::Eos,
                ErrorCode::ParserExpectedToken,
                expected.class_name(),
                &found,
            );
            self.skip_error(expected);
            result = self.next_token;
            if self.next_token != TokenKind::Eos {
                self.shift();
            }
        }
        result
    }

    /// `lookaheadSemicolon(mode)`: whether a semicolon may be inserted here.
    // java: Parser.java:555 lookaheadSemicolon(int)
    pub fn lookahead_semicolon(&mut self, mode: Mode) -> bool {
        let lt = self.lookahead();
        lt == TokenKind::SemiColon
            || lt == TokenKind::Eos
            || lt == TokenKind::RightBrace
            || Some(lt) == mode.token()
            || self.scanner.follows_line_terminator()
    }

    /// `matchSemicolon(mode)`: an optional semicolon.
    // java: Parser.java:567 matchSemicolon(int)
    pub fn match_semicolon(&mut self, mode: Mode) -> TokenKind {
        let mut result = TokenKind::Error;
        let lt = self.lookahead();

        if lt == TokenKind::SemiColon {
            self.shift();
            result = TokenKind::SemiColon;
        } else if lt == TokenKind::Eos
            || lt == TokenKind::RightBrace
            || self.scanner.follows_line_terminator()
            || (matches!(mode, Mode::AbbrevIfElse | Mode::AbbrevDoWhile)
                && Some(lt) == mode.token())
        {
            result = TokenKind::SemiColon;
        } else if lt != TokenKind::Error {
            if mode == Mode::AbbrevFunction {
                self.error(ErrorCode::ParserExpectedLeftBrace);
                self.skip_error(TokenKind::LeftBrace);
            } else {
                let found = self.current_token_text_or_type_text(self.next_token);
                self.error_args(
                    ParseError::Syntax,
                    ErrorCode::ParserExpectedSemicolon,
                    &found,
                    "",
                );
                self.skip_error(TokenKind::SemiColon);
            }
        }
        result
    }

    /// `matchNoninsertableSemicolon(mode)`.
    // java: Parser.java:608 matchNoninsertableSemicolon(int)
    pub fn match_noninsertable_semicolon(&mut self, mode: Mode) -> TokenKind {
        match self.lookahead() {
            TokenKind::SemiColon => {
                self.shift();
                return TokenKind::SemiColon;
            }
            TokenKind::Eos | TokenKind::RightBrace => return TokenKind::SemiColon,
            _ => {}
        }

        if matches!(mode, Mode::AbbrevIfElse | Mode::AbbrevDoWhile)
            && Some(self.lookahead()) == mode.token()
        {
            TokenKind::SemiColon
        } else {
            let found = self.current_token_text_or_type_text(self.next_token);
            self.error_args(
                ParseError::Syntax,
                ErrorCode::ParserExpectedSemicolon,
                &found,
                "",
            );
            self.skip_error(TokenKind::SemiColon);
            TokenKind::Error
        }
    }

    /// `getNextToken()`: the next non-comment token (comments become
    /// comment nodes when they are saved; doc comments are returned with
    /// `-doc`).
    // java: Parser.java:638 getNextToken()
    pub(crate) fn get_next_token(&mut self) {
        let mut tok = self.scanner.next_token(true);
        self.flush_scanner_diagnostics();

        while matches!(
            tok,
            TokenKind::SlashSlashComment | TokenKind::BlockComment | TokenKind::DocComment
        ) {
            if self.save_comment_nodes
                && (!self.env.script_assist_parsing || tok != TokenKind::DocComment)
            {
                let text = self.current_token_atom();
                let pos = self.pos();
                let comment = self.nf(|nf| nf.comment(text, tok, pos));
                self.comments.push(comment);
            }

            if tok == TokenKind::DocComment && self.create_doc_info {
                break;
            }

            tok = self.scanner.next_token(false);
            self.flush_scanner_diagnostics();
        }
        self.next_token = tok;
    }

    /// `changeLookahead(tok)`.
    // java: Parser.java:667 changeLookahead(int)
    pub(crate) fn change_lookahead(&mut self, tok: TokenKind) {
        self.next_token = tok;
    }

    /// `lookahead()`: the next token class, scanned on demand.
    // java: Parser.java:674 lookahead()
    pub fn lookahead(&mut self) -> TokenKind {
        if self.next_token == TokenKind::Empty {
            self.get_next_token();
        }
        self.next_token
    }
}

// ---------------------------------------------------------------------------
// Static tables

/// `inXMLTokenSet(id)`: tokens that are names inside XML literals.
// java: Parser.java:78 init_BitSets() + :176 inXMLTokenSet(int)
pub fn in_xml_token_set(id: TokenKind) -> bool {
    use TokenKind as T;
    matches!(
        id,
        T::Identifier
            | T::Abstract
            | T::As
            | T::Break
            | T::Case
            | T::Catch
            | T::Class
            | T::Const
            | T::Continue
            | T::Debugger
            | T::Default
            | T::Delete
            | T::Do
            | T::Else
            | T::Enum
            | T::Extends
            | T::False
            | T::Final
            | T::Finally
            | T::For
            | T::Function
            | T::Get
            | T::Goto
            | T::If
            | T::Implements
            | T::Import
            | T::In
            | T::Include
            | T::Instanceof
            | T::Interface
            | T::Is
            | T::Namespace
            | T::Config
            | T::Native
            | T::New
            | T::Null
            | T::Package
            | T::Private
            | T::Protected
            | T::Public
            | T::Return
            | T::Set
            | T::Static
            | T::Super
            | T::Switch
            | T::Synchronized
            | T::This
            | T::Throw
            | T::Throws
            | T::Transient
            | T::True
            | T::Try
            | T::Typeof
            | T::Use
            | T::Var
            | T::Void
            | T::Volatile
            | T::While
            | T::With
    )
}

/// `inStatementTokenSet(id)`: tokens that can only start a statement.
// java: Parser.java:78 init_BitSets() + :181 inStatementTokenSet(int)
pub fn in_statement_token_set(id: TokenKind) -> bool {
    use TokenKind as T;
    matches!(
        id,
        T::Super
            | T::LeftBrace
            | T::If
            | T::Switch
            | T::Do
            | T::While
            | T::For
            | T::With
            | T::Continue
            | T::Break
            | T::Return
            | T::Throw
            | T::Try
            | T::LeftBracket
            | T::DocComment
    )
}

/// `binary_precedence[-tok]` (0 for a token that is not a binary operator).
// java: Parser.java:187 init_binary_precedence()
pub fn binary_precedence(tok: TokenKind) -> i32 {
    use TokenKind as T;
    match tok {
        T::Comma => 1,
        T::Assign
        | T::BitwiseAndAssign
        | T::BitwiseOrAssign
        | T::BitwiseXorAssign
        | T::DivAssign
        | T::LeftShiftAssign
        | T::LogicalAndAssign
        | T::LogicalOrAssign
        | T::LogicalXorAssign
        | T::MinusAssign
        | T::MultAssign
        | T::ModulusAssign
        | T::PlusAssign
        | T::RightShiftAssign
        | T::UnsignedRightShiftAssign => 2,
        T::QuestionMark => 3,
        T::LogicalOr => 4,
        T::LogicalAnd => 5,
        T::BitwiseOr => 6,
        T::BitwiseXor => 7,
        T::BitwiseAnd => 8,
        T::Equals | T::NotEquals | T::StrictEquals | T::StrictNotEquals => 9,
        T::GreaterThan
        | T::GreaterThanOrEquals
        | T::LessThan
        | T::LessThanOrEquals
        | T::Instanceof
        | T::Is
        | T::As
        | T::In => 10,
        T::LeftShift | T::RightShift | T::UnsignedRightShift => 11,
        T::Minus | T::Plus => 12,
        T::Div | T::Modulus | T::Mult => 13,
        _ => 0,
    }
}
