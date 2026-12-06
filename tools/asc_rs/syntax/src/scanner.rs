// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! The lexer: `Scanner.java` and `States.java`.
//!
//! The scanner is a state machine over an [`InputBuffer`]. It keeps one
//! current token (class, text, and the last non-comment class, which decides
//! whether `/` starts a regular expression). The parser drives the XML states
//! itself: it saves and restores the state with [`Scanner::push_state`] /
//! [`Scanner::pop_state`] and sets [`Scanner::state`] to [`State::XmlText`]
//! inside element content (Parser.java `parseXMLElementContent`).
//!
//! Zone I, but the token stream is observable (positions, texts, error
//! recovery), so every state transition, `retract`, and error follows the
//! Java code. `CONFIG` namespaces need nothing from the scanner: `config` is
//! not a reserved word here, and `CONFIG::x` lexes as identifier, `::`,
//! identifier (the parser recognises the pattern).
//!
//! # Diagnostics
//!
//! Java reports scanner errors through `Context.localizedError` as they
//! happen. The scanner has no `Context`, so it queues them, with their
//! location already resolved as Java resolves it; the parser must move them
//! to the session ([`Scanner::take_diagnostics`]) after every
//! [`Scanner::next_token`] (and after [`Scanner::get_current_token_text`] /
//! [`Scanner::get_current_string_token_text`], which can report an internal
//! error), so that the report order matches Java's.

use crate::chars::{self, CharClass};
use crate::diag::{
    Diagnostic, ErrorCode, MessageStyle, SourceLoc, fill_template, shell_error_string,
};
use crate::idx::FileId;
use crate::input::InputBuffer;
use crate::jvm::{Wtf8, Wtf8Buf};
use crate::token::TokenKind;

#[cfg(test)]
mod tests;

/// Scanner states (`States.java`; the discriminants are the Java values).
///
/// `SlashEqual`, `BlockCommentStar`, `StartXml`, `StartXmlName` and `EndXml`
/// exist in Java but no transition reaches them; `next_token` reports
/// "invalid scanner state" for them, as Java's `default:` arm does.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
#[repr(i32)]
pub enum State {
    Error = -1,
    Start = 0,
    Dot,
    SlashEqual,
    Slash,
    A,
    Zero,
    DecimalInteger,
    Decimal,
    ExponentStart,
    Exponent,
    HexInteger,
    SlashRegexp,
    Regexp,
    BlockCommentStart,
    BlockComment,
    BlockCommentStar,
    DocComment,
    DocCommentStar,
    DocCommentTag,
    DocCommentValue,
    StartXml,
    StartXmlName,
    XmlLiteral,
    EndXml,
    EndXmlName,
    XmlCommentOrCdataStart,
    XmlCdata,
    XmlComment,
    XmlPi,
    XmlText,
}

/// Construction options (the Java constructor arguments and the
/// `Context` state the scanner reads).
#[derive(Clone, Debug)]
pub struct ScannerOptions {
    /// `save_comments`: return comments as tokens (Java's 3-argument
    /// constructors pass `true`; the parser passes
    /// `save_comment_nodes | emit_doc_info`).
    pub save_comments: bool,
    /// `ctx.statics.es4_numerics`: numeric literal suffixes `d m i u`
    /// belong to the literal. `false` in every supported configuration.
    pub es4_numerics: bool,
    /// How messages are spelled (`ContextStatics.useVerboseErrors`).
    pub style: MessageStyle,
    /// The file being scanned, recorded on the diagnostics.
    pub file: Option<FileId>,
}

impl Default for ScannerOptions {
    fn default() -> Self {
        Self {
            save_comments: true,
            es4_numerics: false,
            style: MessageStyle::default(),
            file: None,
        }
    }
}

/// Java `Scanner.Tok`: the current token.
#[derive(Clone, Debug, Default)]
struct Tok {
    /// `id` (Java's initial `0` is `None`).
    id: Option<TokenKind>,
    /// The last non-comment token class (`lookback`).
    lookback: Option<TokenKind>,
    text: Option<Wtf8Buf>,
}

/// The result of one state step in [`Scanner::next_token`].
enum Step {
    /// `continue` the state loop.
    Next,
    /// `return` this token class.
    Done(TokenKind),
}

/// The locals of Java's `nexttoken`, which live across state steps.
struct Locals {
    /// `doctagname`
    doc_tag_name: Vec<u16>,
    /// `doctextbuf`
    doc_text_buf: Option<Vec<u16>>,
    /// `startofxml`: the cursor when `nexttoken` was entered.
    start_of_xml: i32,
    /// `blockcommentbuf`
    block_comment_buf: Vec<u16>,
    /// `regexp_flags`
    regexp_flags: u8,
    /// `maybe_reserved`
    maybe_reserved: bool,
    /// `c`: the last character read.
    c: u16,
}

/// Java `Scanner`.
#[derive(Debug)]
pub struct Scanner {
    /// The input (`input`; Java also stores it in `cx.input`).
    pub input: InputBuffer,
    current: Tok,
    is_first_token_on_line: bool,
    save_comments: bool,
    es4_numerics: bool,
    style: MessageStyle,
    file: Option<FileId>,
    /// The current state; the parser sets [`State::XmlText`] and
    /// [`State::Start`] directly.
    pub state: State,
    level: i32,
    in_xml: i32,
    states: Vec<State>,
    levels: Vec<i32>,
    diagnostics: Vec<Diagnostic>,
}

const fn ascii(c: u16) -> u8 {
    if c < 0x80 { c as u8 } else { 0xFF }
}

/// `reservedWord.get(s)`.
// java: Scanner.java:57 reservedWord
fn reserved_word(s: &Wtf8) -> Option<TokenKind> {
    use TokenKind as T;
    Some(match s.as_str()? {
        "as" => T::As,
        "break" => T::Break,
        "case" => T::Case,
        "catch" => T::Catch,
        "class" => T::Class,
        "const" => T::Const,
        "continue" => T::Continue,
        "default" => T::Default,
        "delete" => T::Delete,
        "do" => T::Do,
        "else" => T::Else,
        "extends" => T::Extends,
        "false" => T::False,
        "finally" => T::Finally,
        "for" => T::For,
        "function" => T::Function,
        "get" => T::Get,
        "if" => T::If,
        "implements" => T::Implements,
        "import" => T::Import,
        "in" => T::In,
        "include" => T::Include,
        "instanceof" => T::Instanceof,
        "interface" => T::Interface,
        "is" => T::Is,
        "namespace" => T::Namespace,
        "new" => T::New,
        "null" => T::Null,
        "package" => T::Package,
        "private" => T::Private,
        "protected" => T::Protected,
        "public" => T::Public,
        "return" => T::Return,
        "set" => T::Set,
        "super" => T::Super,
        "switch" => T::Switch,
        "this" => T::This,
        "throw" => T::Throw,
        "true" => T::True,
        "try" => T::Try,
        "typeof" => T::Typeof,
        "use" => T::Use,
        "var" => T::Var,
        "void" => T::Void,
        "while" => T::While,
        "with" => T::With,
        _ => return None,
    })
}

impl Scanner {
    /// `Scanner(Context, String/InputStream, …, save_comments)` and
    /// `Scanner(Context, InputBuffer)`: a scanner over `input`
    /// (`init(cx, save_comments)`).
    // java: Scanner.java:113 init(Context,boolean) + :127-153
    pub fn new(input: InputBuffer, opts: ScannerOptions) -> Self {
        Self {
            input,
            current: Tok::default(),
            is_first_token_on_line: false,
            save_comments: opts.save_comments,
            es4_numerics: opts.es4_numerics,
            style: opts.style,
            file: opts.file,
            state: State::Start,
            level: 0,
            in_xml: 0,
            states: Vec::new(),
            levels: Vec::new(),
            diagnostics: Vec::new(),
        }
    }

    /// Gives the input back (Java's `cx.input` keeps it after parsing; the
    /// line table is needed for diagnostics and debug lines).
    pub fn into_input(self) -> InputBuffer {
        self.input
    }

    /// The queued diagnostics, in report order (see the module docs).
    pub fn take_diagnostics(&mut self) -> Vec<Diagnostic> {
        std::mem::take(&mut self.diagnostics)
    }

    /// `nextchar()`.
    // java: Scanner.java:159 nextchar()
    fn next_char(&mut self) -> u16 {
        self.input.next_char()
    }

    /// `retract()`: puts the last character back.
    // java: Scanner.java:170 retract()
    pub fn retract(&mut self) {
        self.input.retract();
    }

    /// `pos()`: the input cursor.
    // java: Scanner.java:179 pos()
    fn pos(&self) -> i32 {
        self.input.text_pos()
    }

    /// `mark()`: the token starts at the character just read.
    // java: Scanner.java:187 mark()
    fn mark(&mut self) {
        self.input.text_mark();
    }

    // java: Scanner.java:193 makeCommentToken(int,String)
    fn make_comment_token(&mut self, id: TokenKind, text: Wtf8Buf) -> Step {
        self.current.id = Some(id);
        // lookback stays: comments don't count.
        self.current.text = Some(text);
        Step::Done(id)
    }

    /// `makeToken(int, String)` and `makeToken(int)` (text `None`).
    // java: Scanner.java:201 makeToken(int,String) + :209
    fn make_token(&mut self, id: TokenKind, text: Option<Wtf8Buf>) -> Step {
        self.current.id = Some(id);
        self.current.lookback = Some(id);
        self.current.text = text;
        Step::Done(id)
    }

    /// The class of the current token (`None` before the first token).
    pub fn current_token(&self) -> Option<TokenKind> {
        self.current.id
    }

    /// The text of the current token without the internal-error check.
    pub fn current_token_text(&self) -> Option<&Wtf8> {
        self.current.text.as_deref()
    }

    /// `getCurrentTokenText()`: the text of an identifier, literal or
    /// comment token. Reports an internal error for a token without text.
    // java: Scanner.java:221 getCurrentTokenText()
    pub fn get_current_token_text(&mut self) -> Option<Wtf8Buf> {
        if self.current.text.is_none() {
            self.error_internal("Scanner internal: current token not a pseudo-terminal");
        }
        self.current.text.clone()
    }

    /// `getCurrentTokenTextOrTypeText(id)`: the current token's text, or the
    /// class name of `id` (`Token.getTokenClassName`).
    // java: Scanner.java:235 getCurrentTokenTextOrTypeText(int)
    pub fn get_current_token_text_or_type_text(&self, id: TokenKind) -> Wtf8Buf {
        match &self.current.text {
            Some(t) => t.clone(),
            None => Wtf8Buf::from(id.class_name()),
        }
    }

    /// `getCurrentStringTokenText(boolean[])`: the text of a string literal
    /// without its quotes, and whether it was single-quoted. `None` where
    /// Java would throw (not a string token).
    // java: Scanner.java:249 getCurrentStringTokenText(boolean[])
    pub fn get_current_string_token_text(&mut self) -> Option<(Wtf8Buf, bool)> {
        if self.current.id != Some(TokenKind::StringLiteral) || self.current.text.is_none() {
            self.error_internal("internal: string token expected.");
        }
        let full = self.current.text.as_deref()?;
        let units: Vec<u16> = full.code_units().collect();
        let single = units.first() == Some(&u16::from(b'\''));
        let inner = match units.len() {
            0 | 1 => &[][..],
            n => &units[1..n - 1],
        };
        Some((Wtf8Buf::from_utf16(inner), single))
    }

    /// `error(int kind, String arg)`: reports at the token start, then
    /// [`Self::skip_error`].
    // java: Scanner.java:266 error(int,String) + :297
    fn error(&mut self, kind: ErrorCode, arg: &str) {
        let err_pos = self.input.position_of_mark();
        let msg = shell_error_string(kind, self.style);
        let message = fill_template(&msg, &[arg]);
        let loc = self.loc_at(err_pos);
        let d = Diagnostic::coded(
            self.file,
            u32::try_from(err_pos).ok(),
            kind,
            &[arg],
            message,
        )
        .with_loc(loc);
        self.diagnostics.push(d);
        self.skip_error(kind);
    }

    fn loc_at(&self, pos: i32) -> SourceLoc {
        SourceLoc {
            origin: self.input.origin.clone(),
            line: self.input.get_ln_num(pos),
            col: self.input.get_col_pos(pos),
            source: self.input.get_line_text(pos),
        }
    }

    /// `error(String msg)`: `ctx.internalError(msg)` (reported at position
    /// 0, as `localizedError` clamps Java's `-1`), then a general lexical
    /// error with `msg` as its argument.
    // java: Scanner.java:291 error(String)
    fn error_internal(&mut self, msg: &str) {
        let loc = self.loc_at(0);
        self.diagnostics
            .push(Diagnostic::internal(self.file, Some(0), msg).with_loc(loc));
        self.error(ErrorCode::LexicalGeneral, msg);
    }

    /// `skiperror(kind)`: skips input after an error. A general lexical
    /// error skips nothing; an unterminated string skips to the next `'`
    /// (QUIRK: also for double-quoted strings) or the end; anything else
    /// skips to `;`, a line end or the end.
    // java: Scanner.java:312 skiperror(int) + :307
    fn skip_error(&mut self, kind: ErrorCode) {
        match kind {
            ErrorCode::LexicalGeneral => {}
            ErrorCode::LexicalLineTerminatorInSingleQuotedStringLiteral
            | ErrorCode::LexicalLineTerminatorInDoubleQuotedStringLiteral => loop {
                let nc = self.next_char();
                if nc == u16::from(b'\'') || nc == 0 {
                    return;
                }
            },
            _ => loop {
                let nc = self.next_char();
                if matches!(ascii(nc), b';' | b'\n' | b'\r' | 0) {
                    return;
                }
            },
        }
    }

    /// `followsLineTerminator()`: whether a line terminator came before the
    /// current token (since the last `next_token(true)`).
    // java: Scanner.java:349 followsLineTerminator()
    pub fn follows_line_terminator(&self) -> bool {
        self.is_first_token_on_line
    }

    /// `pushState()`: saves the state and the XML nesting level, and starts
    /// over in [`State::Start`].
    // java: Scanner.java:370 pushState()
    pub fn push_state(&mut self) {
        self.states.push(self.state);
        self.levels.push(self.level);
        self.state = State::Start;
        self.level = 0;
        self.in_xml += 1;
    }

    /// `popState()`: restores what [`Self::push_state`] saved.
    // java: Scanner.java:379 popState()
    pub fn pop_state(&mut self) {
        // Java's IntList.removeLast on an empty list throws.
        self.state = self
            .states
            .pop()
            .expect("asc: Scanner.popState without pushState");
        self.level = self
            .levels
            .pop()
            .expect("asc: Scanner.popState without pushState");
        if self.in_xml > 0 {
            self.in_xml -= 1;
        }
    }

    /// `getDocTextBuffer(doctagname)`: `<tag><![CDATA[`.
    // java: Scanner.java:386 getDocTextBuffer(String)
    fn get_doc_text_buffer(doc_tag_name: &[u16]) -> Vec<u16> {
        let mut buf: Vec<u16> = "<".encode_utf16().collect();
        buf.extend_from_slice(doc_tag_name);
        buf.extend("><![CDATA[".encode_utf16());
        buf
    }

    /// `nexttoken(resetState)`: scans the next token and returns its class.
    /// `reset_state` clears the "follows a line terminator" flag (the parser
    /// passes `false` while it skips comment tokens).
    // java: Scanner.java:404 nexttoken(boolean)
    pub fn next_token(&mut self, reset_state: bool) -> TokenKind {
        let mut l = Locals {
            doc_tag_name: "description".encode_utf16().collect(),
            doc_text_buf: None,
            start_of_xml: self.pos(),
            block_comment_buf: Vec::new(),
            regexp_flags: 0,
            maybe_reserved: false,
            c: 0,
        };
        if reset_state {
            self.is_first_token_on_line = false;
        }
        loop {
            let step = match self.state {
                State::Start => self.start_state(&mut l),
                State::A => self.a_state(&mut l),
                State::Zero => self.zero_state(),
                State::HexInteger => self.hex_integer_state(),
                State::Dot => self.dot_state(),
                State::DecimalInteger => self.decimal_integer_state(),
                State::Decimal => self.decimal_state(),
                State::ExponentStart => self.exponent_start_state(),
                State::Exponent => self.exponent_state(),
                State::Slash => self.slash_state(&mut l),
                State::SlashRegexp => self.slash_regexp_state(&mut l),
                State::Regexp => self.regexp_state(&mut l),
                State::XmlCommentOrCdataStart => self.xml_comment_or_cdata_start_state(),
                State::XmlCdata => self.xml_cdata_state(&l),
                State::XmlComment => self.xml_comment_state(&mut l),
                State::XmlPi => self.xml_pi_state(&mut l),
                State::XmlText => self.xml_text_state(&l),
                State::XmlLiteral => self.xml_literal_state(&l),
                State::EndXmlName => self.end_xml_name_state(&mut l),
                State::BlockCommentStart => self.block_comment_start_state(&mut l),
                State::DocComment => self.doc_comment_state(&mut l),
                State::DocCommentStar => self.doc_comment_star_state(&mut l),
                State::DocCommentTag => self.doc_comment_tag_state(&mut l),
                State::DocCommentValue => self.doc_comment_value_state(),
                State::BlockComment => self.block_comment_state(&mut l),
                State::Error => {
                    self.error(ErrorCode::LexicalGeneral, "");
                    self.skip_error(ErrorCode::LexicalGeneral);
                    self.state = State::Start;
                    Step::Next
                }
                State::SlashEqual
                | State::BlockCommentStar
                | State::StartXml
                | State::StartXmlName
                | State::EndXml => {
                    self.error_internal("invalid scanner state");
                    self.state = State::Start;
                    return self.finish(TokenKind::Eos, None);
                }
            };
            if let Step::Done(id) = step {
                return id;
            }
        }
    }

    fn finish(&mut self, id: TokenKind, text: Option<Wtf8Buf>) -> TokenKind {
        self.make_token(id, text);
        id
    }

    /// `start_state`: skips white space and dispatches on the first
    /// character of a token.
    fn start_state(&mut self, l: &mut Locals) -> Step {
        use TokenKind as T;
        let c = self.next_char();
        l.c = c;
        self.mark();
        match c {
            // QUIRK: Java compares the next char with 0xffffffbb, which a
            // `char` never equals, so this always ends in the error state
            // after reading one more character.
            0xFFEF => {
                self.next_char();
                self.state = State::Error;
                return Step::Next;
            }
            0x0085 | 0x00A0 => return Step::Next,
            _ => {}
        }
        match ascii(c) {
            b'a'..=b'z' => {
                l.maybe_reserved = true;
                self.state = State::A;
                Step::Next
            }
            b'A'..=b'Z' | b'_' | b'$' => {
                self.state = State::A;
                Step::Next
            }
            b'@' => self.make_token(T::AtSign, None),
            b'\'' | b'"' => self.string_literal(c),
            b'-' => match ascii(self.next_char()) {
                b'-' => self.make_token(T::MinusMinus, None),
                b'=' => self.make_token(T::MinusAssign, None),
                _ => {
                    self.retract();
                    self.make_token(T::Minus, None)
                }
            },
            b'!' => {
                if self.next_char() == u16::from(b'=') {
                    if self.next_char() == u16::from(b'=') {
                        return self.make_token(T::StrictNotEquals, None);
                    }
                    self.retract();
                    return self.make_token(T::NotEquals, None);
                }
                self.retract();
                self.make_token(T::Not, None)
            }
            b'%' => {
                if self.next_char() == u16::from(b'=') {
                    return self.make_token(T::ModulusAssign, None);
                }
                self.retract();
                self.make_token(T::Modulus, None)
            }
            b'&' => {
                let c = self.next_char();
                l.c = c;
                if c == u16::from(b'=') {
                    return self.make_token(T::BitwiseAndAssign, None);
                }
                if c == u16::from(b'&') {
                    if self.next_char() == u16::from(b'=') {
                        return self.make_token(T::LogicalAndAssign, None);
                    }
                    self.retract();
                    return self.make_token(T::LogicalAnd, None);
                }
                self.retract();
                self.make_token(T::BitwiseAnd, None)
            }
            // `#` is a `use` pragma only with HAS_HASHPRAGMAS (false).
            b'#' => {
                self.state = State::Error;
                Step::Next
            }
            b'(' => self.make_token(T::LeftParen, None),
            b')' => self.make_token(T::RightParen, None),
            b'*' => {
                if self.next_char() == u16::from(b'=') {
                    return self.make_token(T::MultAssign, None);
                }
                self.retract();
                self.make_token(T::Mult, None)
            }
            b',' => self.make_token(T::Comma, None),
            b'.' => {
                self.state = State::Dot;
                Step::Next
            }
            b'/' => {
                self.state = State::Slash;
                Step::Next
            }
            b':' => {
                if self.next_char() == u16::from(b':') {
                    return self.make_token(T::DoubleColon, None);
                }
                self.retract();
                self.make_token(T::Colon, None)
            }
            b';' => self.make_token(T::SemiColon, None),
            b'?' => self.make_token(T::QuestionMark, None),
            b'[' => self.make_token(T::LeftBracket, None),
            b']' => self.make_token(T::RightBracket, None),
            b'^' => {
                if self.next_char() == u16::from(b'=') {
                    return self.make_token(T::BitwiseXorAssign, None);
                }
                self.retract();
                self.make_token(T::BitwiseXor, None)
            }
            b'{' => self.make_token(T::LeftBrace, None),
            b'|' => {
                let c = self.next_char();
                l.c = c;
                if c == u16::from(b'=') {
                    return self.make_token(T::BitwiseOrAssign, None);
                }
                if c == u16::from(b'|') {
                    if self.next_char() == u16::from(b'=') {
                        return self.make_token(T::LogicalOrAssign, None);
                    }
                    self.retract();
                    return self.make_token(T::LogicalOr, None);
                }
                self.retract();
                self.make_token(T::BitwiseOr, None)
            }
            b'}' => self.make_token(T::RightBrace, None),
            b'~' => self.make_token(T::BitwiseNot, None),
            b'+' => {
                let c = self.next_char();
                l.c = c;
                if c == u16::from(b'+') {
                    return self.make_token(T::PlusPlus, None);
                }
                if c == u16::from(b'=') {
                    return self.make_token(T::PlusAssign, None);
                }
                self.retract();
                self.make_token(T::Plus, None)
            }
            b'<' => match ascii(self.next_char()) {
                b'<' => {
                    if self.next_char() == u16::from(b'=') {
                        return self.make_token(T::LeftShiftAssign, None);
                    }
                    self.retract();
                    self.make_token(T::LeftShift, None)
                }
                b'=' => self.make_token(T::LessThanOrEquals, None),
                b'/' => self.make_token(T::XmlTagStartEnd, None),
                b'!' => {
                    self.state = State::XmlCommentOrCdataStart;
                    Step::Next
                }
                b'?' => {
                    self.state = State::XmlPi;
                    Step::Next
                }
                _ => {
                    self.retract();
                    self.make_token(T::LessThan, None)
                }
            },
            b'=' => {
                if self.next_char() == u16::from(b'=') {
                    if self.next_char() == u16::from(b'=') {
                        return self.make_token(T::StrictEquals, None);
                    }
                    self.retract();
                    return self.make_token(T::Equals, None);
                }
                self.retract();
                self.make_token(T::Assign, None)
            }
            b'>' => {
                self.state = State::Start;
                match ascii(self.next_char()) {
                    b'>' => match ascii(self.next_char()) {
                        b'>' => {
                            if self.next_char() == u16::from(b'=') {
                                return self.make_token(T::UnsignedRightShiftAssign, None);
                            }
                            self.retract();
                            self.make_token(T::UnsignedRightShift, None)
                        }
                        b'=' => self.make_token(T::RightShiftAssign, None),
                        _ => {
                            self.retract();
                            self.make_token(T::RightShift, None)
                        }
                    },
                    b'=' => self.make_token(T::GreaterThanOrEquals, None),
                    _ => {
                        self.retract();
                        self.make_token(T::GreaterThan, None)
                    }
                }
            }
            b'0' => {
                self.state = State::Zero;
                Step::Next
            }
            b'1'..=b'9' => {
                self.state = State::DecimalInteger;
                Step::Next
            }
            // ASCII white space.
            b' ' | b'\t' | 0x0B | 0x0C => Step::Next,
            // ASCII line terminators.
            b'\n' | b'\r' => {
                self.is_first_token_on_line = true;
                Step::Next
            }
            0 => self.make_token(T::Eos, None),
            _ => match self.input.next_char_class(c, true) {
                CharClass::Lu
                | CharClass::Ll
                | CharClass::Lt
                | CharClass::Lm
                | CharClass::Lo
                | CharClass::Nl => {
                    l.maybe_reserved = false;
                    self.state = State::A;
                    Step::Next
                }
                // Unicode white space and control characters.
                CharClass::Zs | CharClass::Cc | CharClass::Cf => Step::Next,
                // Unicode line terminators.
                CharClass::Zl | CharClass::Zp => {
                    self.is_first_token_on_line = true;
                    Step::Next
                }
                _ => {
                    self.state = State::Error;
                    Step::Next
                }
            },
        }
    }

    /// The `'\''`/`'"'` case of `start_state`: a string literal, with its
    /// quotes, escapes decoded.
    fn string_literal(&mut self, start_quote: u16) -> Step {
        let mut needs_escape = false;
        loop {
            let mut c = self.next_char();
            if c == start_quote {
                break;
            }
            if c == u16::from(b'\\') {
                needs_escape = true;
                c = self.next_char();
                // An escaped line end strips CR LF or LF.
                if c == u16::from(b'\r') {
                    c = self.next_char();
                }
                if c == u16::from(b'\n') {
                    continue;
                }
            } else if c == u16::from(b'\r') || c == u16::from(b'\n') {
                if start_quote == u16::from(b'\'') {
                    self.error(
                        ErrorCode::LexicalLineTerminatorInSingleQuotedStringLiteral,
                        "",
                    );
                } else {
                    self.error(
                        ErrorCode::LexicalLineTerminatorInDoubleQuotedStringLiteral,
                        "",
                    );
                }
                break;
            } else if c == 0 {
                self.error(ErrorCode::LexicalEndOfStreamInStringLiteral, "");
                return self.make_token(TokenKind::Eos, None);
            }
        }
        let text = self.input.copy_replace_string_escapes(needs_escape);
        self.make_token(TokenKind::StringLiteral, Some(text))
    }

    /// `A_state`: the rest of an identifier or reserved word.
    fn a_state(&mut self, l: &mut Locals) -> Step {
        // QUIRK (Java comment): "really should only be true if the word
        // started with a backslash"; `c` is the first character.
        let mut needs_escape = l.c == u16::from(b'\\');
        loop {
            let c = self.next_char();
            l.c = c;
            match ascii(c) {
                b'a'..=b'z' => continue,
                b'A'..=b'Z' | b'0'..=b'9' | b'$' | b'_' => {
                    l.maybe_reserved = false;
                    continue;
                }
                _ => {}
            }
            if c <= 0x7F {
                if c == u16::from(b'\\') {
                    needs_escape = true;
                } else {
                    self.retract();
                    break;
                }
            }
            // Outside ASCII, or an escape sequence.
            match self.input.next_char_class(c, false) {
                CharClass::Lu
                | CharClass::Ll
                | CharClass::Lt
                | CharClass::Lm
                | CharClass::Lo
                | CharClass::Nl
                | CharClass::Mn
                | CharClass::Mc
                | CharClass::Nd
                | CharClass::Pc => {
                    l.maybe_reserved = false;
                    self.input.next_char_class(c, true);
                    continue;
                }
                _ => {}
            }
            self.retract();
            break;
        }
        self.state = State::Start;
        let s = self.input.copy_replace_unicode_escapes(needs_escape);
        if l.maybe_reserved
            && let Some(id) = reserved_word(&s)
        {
            return self.make_token(id, None);
        }
        self.make_token(TokenKind::Identifier, Some(s))
    }

    /// Returns a number literal ending before the character just read, or,
    /// with `es4_numerics`, including it (a `d m i u` suffix).
    fn number_with_suffix(&mut self) -> Step {
        if !self.es4_numerics {
            self.retract();
        }
        self.state = State::Start;
        let text = self.input.copy();
        self.make_token(TokenKind::NumberLiteral, Some(text))
    }

    /// Returns a number literal ending before the character just read.
    fn number_end(&mut self) -> Step {
        self.retract();
        self.state = State::Start;
        let text = self.input.copy();
        self.make_token(TokenKind::NumberLiteral, Some(text))
    }

    /// `zero_state`: after `0`.
    fn zero_state(&mut self) -> Step {
        match ascii(self.next_char()) {
            b'x' | b'X' => {
                match ascii(self.next_char()) {
                    b'0'..=b'9' | b'a'..=b'f' | b'A'..=b'F' => self.state = State::HexInteger,
                    _ => {
                        self.state = State::Start;
                        self.error(ErrorCode::LexicalGeneral, "");
                    }
                }
                Step::Next
            }
            b'.' => {
                self.state = State::Decimal;
                Step::Next
            }
            b'0'..=b'9' => {
                self.state = State::DecimalInteger;
                Step::Next
            }
            b'E' | b'e' => {
                self.state = State::ExponentStart;
                Step::Next
            }
            b'd' | b'm' | b'i' | b'u' => self.number_with_suffix(),
            _ => self.number_end(),
        }
    }

    /// `hexinteger_state`: after `0x` and a hex digit.
    fn hex_integer_state(&mut self) -> Step {
        match ascii(self.next_char()) {
            b'0'..=b'9' | b'a'..=b'f' | b'A'..=b'F' => Step::Next,
            b'u' | b'i' => self.number_with_suffix(),
            _ => self.number_end(),
        }
    }

    /// `dot_state`: after `.`.
    fn dot_state(&mut self) -> Step {
        use TokenKind as T;
        match ascii(self.next_char()) {
            b'0'..=b'9' => {
                self.state = State::Decimal;
                Step::Next
            }
            b'.' => {
                self.state = State::Start;
                if self.next_char() == u16::from(b'.') {
                    return self.make_token(T::TripleDot, None);
                }
                self.retract();
                self.make_token(T::DoubleDot, None)
            }
            b'<' => {
                self.state = State::Start;
                self.make_token(T::DotLessThan, None)
            }
            _ => {
                self.retract();
                self.state = State::Start;
                self.make_token(T::Dot, None)
            }
        }
    }

    /// `decimalinteger_state`: digits before any `.` or exponent.
    fn decimal_integer_state(&mut self) -> Step {
        match ascii(self.next_char()) {
            b'0'..=b'9' => Step::Next,
            b'.' => {
                self.state = State::Decimal;
                Step::Next
            }
            b'd' | b'm' | b'u' | b'i' => self.number_with_suffix(),
            b'E' | b'e' => {
                self.state = State::ExponentStart;
                Step::Next
            }
            _ => self.number_end(),
        }
    }

    /// `decimal_state`: digits after the `.`.
    fn decimal_state(&mut self) -> Step {
        match ascii(self.next_char()) {
            b'0'..=b'9' => Step::Next,
            b'd' | b'm' => self.number_with_suffix(),
            b'E' | b'e' => {
                self.state = State::ExponentStart;
                Step::Next
            }
            _ => self.number_end(),
        }
    }

    /// `exponentstart_state`: after `e`. Anything but a digit or sign is a
    /// general lexical error and drops the literal.
    fn exponent_start_state(&mut self) -> Step {
        match ascii(self.next_char()) {
            b'0'..=b'9' | b'+' | b'-' => self.state = State::Exponent,
            _ => {
                self.error(ErrorCode::LexicalGeneral, "");
                self.state = State::Start;
            }
        }
        Step::Next
    }

    /// `exponent_state`: exponent digits.
    fn exponent_state(&mut self) -> Step {
        match ascii(self.next_char()) {
            b'0'..=b'9' => Step::Next,
            b'd' | b'm' => self.number_with_suffix(),
            _ => self.number_end(),
        }
    }

    /// `slash_state`: after `/`: a comment, `/>` inside XML, division, or
    /// the start of a regular expression (decided by the last token).
    fn slash_state(&mut self, l: &mut Locals) -> Step {
        use TokenKind as T;
        let c = self.next_char();
        l.c = c;
        match ascii(c) {
            b'/' => {
                // Line comment.
                self.state = State::Start;
                loop {
                    let c = self.next_char();
                    l.c = c;
                    if c == 0 {
                        break;
                    }
                    if c == u16::from(b'\r') || c == u16::from(b'\n') {
                        self.is_first_token_on_line = true;
                        if !self.save_comments {
                            break;
                        }
                        // The newline is not part of the comment (Sec 7.3).
                        self.retract();
                        let text = self.input.copy_replace_unicode_escapes(true);
                        return self.make_comment_token(T::SlashSlashComment, text);
                    }
                }
                Step::Next
            }
            b'*' => {
                if !self.save_comments {
                    loop {
                        let c = self.next_char();
                        l.c = c;
                        if c == 0 {
                            break;
                        }
                        if c == u16::from(b'\r') || c == u16::from(b'\n') {
                            self.is_first_token_on_line = true;
                        }
                        if c == u16::from(b'*') {
                            let c = self.next_char();
                            l.c = c;
                            if c == u16::from(b'/') {
                                break;
                            }
                            self.retract();
                        }
                    }
                    self.state = State::Start;
                } else {
                    l.block_comment_buf.extend("/*".encode_utf16());
                    self.state = State::BlockCommentStart;
                }
                Step::Next
            }
            b'>' if self.in_xml > 0 => {
                self.state = State::Start;
                self.make_token(T::XmlTagEndEnd, None)
            }
            // `>` outside XML falls through.
            _ => {
                let lb = self.current.lookback;
                if matches!(
                    lb,
                    Some(
                        T::Identifier
                            | T::NumberLiteral
                            | T::RightParen
                            | T::RightBrace
                            | T::RightBracket
                    )
                ) {
                    self.state = State::Start;
                    if c == u16::from(b'=') {
                        return self.make_token(T::DivAssign, None);
                    }
                    self.retract();
                    return self.make_token(T::Div, None);
                }
                self.state = State::SlashRegexp;
                self.retract();
                Step::Next
            }
        }
    }

    /// `slashregexp_state`: the body of `/…/`.
    fn slash_regexp_state(&mut self, l: &mut Locals) -> Step {
        match ascii(self.next_char()) {
            b'\\' => {
                self.next_char();
            }
            b'/' => {
                l.regexp_flags = 0;
                self.state = State::Regexp;
            }
            0 | b'\n' | b'\r' => {
                self.error(ErrorCode::LexicalGeneral, "");
                self.state = State::Start;
            }
            _ => {}
        }
        Step::Next
    }

    /// `regexp_state`: the flags `g i m s x`, each at most once. Any other
    /// identifier character (QUIRK: including the `0` read at the end of the
    /// input) is a general lexical error and drops the literal.
    fn regexp_state(&mut self, l: &mut Locals) -> Step {
        let c = self.next_char();
        l.c = c;
        let bit = match ascii(c) {
            b'g' => 0x01,
            b'i' => 0x02,
            b'm' => 0x04,
            b's' => 0x08,
            b'x' => 0x10,
            _ => {
                if chars::is_java_identifier_part(c) {
                    self.error(ErrorCode::LexicalGeneral, "");
                    self.state = State::Start;
                    return Step::Next;
                }
                self.retract();
                self.state = State::Start;
                let text = self.input.copy_replace_unicode_escapes(true);
                return self.make_token(TokenKind::RegexpLiteral, Some(text));
            }
        };
        if l.regexp_flags & bit == 0 {
            l.regexp_flags |= bit;
        } else {
            self.error(ErrorCode::LexicalGeneral, "");
            self.state = State::Start;
        }
        Step::Next
    }

    /// The text of an XML markup token: from the start of this
    /// `next_token` call to the cursor.
    fn xml_markup(&mut self, l: &Locals) -> Step {
        self.state = State::Start;
        let text = self
            .input
            .substring_replace_unicode_escapes(l.start_of_xml, self.pos());
        self.make_token(TokenKind::XmlMarkup, text)
    }

    /// `xmlcommentorcdatastart_state`: after `<!`.
    fn xml_comment_or_cdata_start_state(&mut self) -> Step {
        match ascii(self.next_char()) {
            // `&&` short-circuits: reading stops at the first mismatch.
            b'[' if b"CDATA[".iter().all(|&b| self.next_char() == u16::from(b)) => {
                self.state = State::XmlCdata;
                return Step::Next;
            }
            b'-' if self.next_char() == u16::from(b'-') => {
                self.state = State::XmlComment;
                return Step::Next;
            }
            _ => {}
        }
        self.error(ErrorCode::LexicalGeneral, "");
        self.state = State::Start;
        Step::Next
    }

    /// `xmlcdata_state`: inside `<![CDATA[`, up to `]]>`.
    fn xml_cdata_state(&mut self, l: &Locals) -> Step {
        match ascii(self.next_char()) {
            b']' => {
                if self.next_char() == u16::from(b']') && self.next_char() == u16::from(b'>') {
                    return self.xml_markup(l);
                }
            }
            0 => {
                self.error(ErrorCode::LexicalGeneral, "");
                self.state = State::Start;
            }
            _ => {}
        }
        Step::Next
    }

    /// `xmlcomment_state`: inside `<!--`, up to `-->`.
    fn xml_comment_state(&mut self, l: &mut Locals) -> Step {
        let mut c;
        loop {
            c = self.next_char();
            if c == u16::from(b'-') || c == 0 {
                break;
            }
        }
        l.c = c;
        if c == u16::from(b'-') && self.next_char() != u16::from(b'-') {
            return Step::Next;
        }
        // Got `--`: `>` must follow.
        if self.next_char() == u16::from(b'>') {
            return self.xml_markup(l);
        }
        self.error(ErrorCode::LexicalGeneral, "");
        self.state = State::Start;
        Step::Next
    }

    /// `xmlpi_state`: inside `<?`, up to `?>`.
    fn xml_pi_state(&mut self, l: &mut Locals) -> Step {
        let mut c;
        loop {
            c = self.next_char();
            if c == u16::from(b'?') || c == 0 {
                break;
            }
        }
        l.c = c;
        if c == u16::from(b'?') && self.next_char() == u16::from(b'>') {
            return self.xml_markup(l);
        }
        if c == 0 {
            self.error(ErrorCode::LexicalGeneral, "");
            self.state = State::Start;
        }
        Step::Next
    }

    /// `xmltext_state`: element content, up to `<` or `{`. Without leading
    /// text, returns the punctuation (or markup) that follows instead.
    fn xml_text_state(&mut self, l: &Locals) -> Step {
        use TokenKind as T;
        match ascii(self.next_char()) {
            b'<' | b'{' => {
                self.retract();
                let text = self
                    .input
                    .substring_replace_unicode_escapes(l.start_of_xml, self.pos());
                if text.is_some() {
                    self.state = State::Start;
                    return self.make_token(T::XmlText, text);
                }
                // No leading text: avoid an empty text token.
                match ascii(self.next_char()) {
                    b'<' => match ascii(self.next_char()) {
                        b'/' => {
                            self.state = State::Start;
                            self.make_token(T::XmlTagStartEnd, None)
                        }
                        b'!' => {
                            self.state = State::XmlCommentOrCdataStart;
                            Step::Next
                        }
                        b'?' => {
                            self.state = State::XmlPi;
                            Step::Next
                        }
                        _ => {
                            self.retract();
                            self.state = State::Start;
                            self.make_token(T::LessThan, None)
                        }
                    },
                    b'{' => {
                        self.state = State::Start;
                        self.make_token(T::LeftBrace, None)
                    }
                    // Unreachable (the character was just put back); Java
                    // falls through into the end-of-input case.
                    _ => {
                        self.state = State::Start;
                        self.make_token(T::Eos, None)
                    }
                }
            }
            0 => {
                self.state = State::Start;
                self.make_token(T::Eos, None)
            }
            _ => Step::Next,
        }
    }

    /// `xmlliteral_state` (no transition in asc reaches it; ported as is).
    fn xml_literal_state(&mut self, l: &Locals) -> Step {
        match ascii(self.next_char()) {
            b'{' => {
                let text = self
                    .input
                    .substring_replace_unicode_escapes(l.start_of_xml, self.pos() - 1);
                self.make_token(TokenKind::XmlPart, text)
            }
            b'<' => {
                if self.next_char() == u16::from(b'/') {
                    self.level -= 1;
                    self.next_char();
                    self.mark();
                    self.retract();
                    self.state = State::EndXmlName;
                } else {
                    self.level += 1;
                    self.state = State::XmlLiteral;
                }
                Step::Next
            }
            b'/' => {
                if self.next_char() == u16::from(b'>') {
                    self.level -= 1;
                    if self.level == 0 {
                        self.state = State::Start;
                        let text = self
                            .input
                            .substring_replace_unicode_escapes(l.start_of_xml, self.pos() + 1);
                        return self.make_token(TokenKind::XmlLiteral, text);
                    }
                }
                Step::Next
            }
            0 => {
                self.retract();
                self.error(ErrorCode::LexicalNoMatchingTag, "");
                self.state = State::Start;
                Step::Next
            }
            _ => Step::Next,
        }
    }

    /// `endxmlname_state` (reached only from `xmlliteral_state`).
    fn end_xml_name_state(&mut self, l: &mut Locals) -> Step {
        let c = self.next_char();
        l.c = c;
        if chars::is_java_identifier_part(c) || c == u16::from(b':') {
            return Step::Next;
        }
        match ascii(c) {
            b'{' => {
                let text = self
                    .input
                    .substring_replace_unicode_escapes(l.start_of_xml, self.pos() - 1);
                self.make_token(TokenKind::XmlPart, text)
            }
            b'>' => {
                self.retract();
                self.next_char();
                if self.level == 0 {
                    let text = self
                        .input
                        .substring_replace_unicode_escapes(l.start_of_xml, self.pos() + 1);
                    self.state = State::Start;
                    return self.make_token(TokenKind::XmlLiteral, text);
                }
                self.state = State::XmlLiteral;
                Step::Next
            }
            _ => {
                self.state = State::XmlLiteral;
                Step::Next
            }
        }
    }

    /// `blockcommentstart_state`: after `/*` (comments are saved).
    fn block_comment_start_state(&mut self, l: &mut Locals) -> Step {
        let c = self.next_char();
        l.c = c;
        l.block_comment_buf.push(c);
        match ascii(c) {
            b'*' => {
                if self.next_char() == u16::from(b'/') {
                    self.state = State::Start;
                    return self.make_comment_token(TokenKind::BlockComment, Wtf8Buf::new());
                }
                self.retract();
                self.state = State::DocComment;
            }
            0 => {
                self.error(ErrorCode::BlockCommentNotTerminated, "");
                self.state = State::Start;
            }
            b'\n' | b'\r' => {
                self.is_first_token_on_line = true;
                self.state = State::BlockComment;
            }
            _ => self.state = State::BlockComment,
        }
        Step::Next
    }

    /// `doccomment_state`: inside `/**`, collecting the ASDoc text as
    /// `<description><![CDATA[…]]></description>` plus one element per
    /// `@tag`.
    fn doc_comment_state(&mut self, l: &mut Locals) -> Step {
        let c = self.next_char();
        l.c = c;
        l.block_comment_buf.push(c);
        match ascii(c) {
            b'*' => self.state = State::DocCommentStar,
            b'@' => {
                let buf = l
                    .doc_text_buf
                    .get_or_insert_with(|| Self::get_doc_text_buffer(&l.doc_tag_name));
                if !l.doc_tag_name.is_empty() {
                    buf.extend("]]></".encode_utf16());
                    buf.extend_from_slice(&l.doc_tag_name);
                    buf.push(u16::from(b'>'));
                }
                l.doc_tag_name.clear();
                self.state = State::DocCommentTag;
            }
            b'\r' | b'\n' => {
                self.is_first_token_on_line = true;
                l.doc_text_buf
                    .get_or_insert_with(|| Self::get_doc_text_buffer(&l.doc_tag_name))
                    .push(u16::from(b'\n'));
            }
            0 => {
                self.error(ErrorCode::BlockCommentNotTerminated, "");
                self.state = State::Start;
            }
            _ => {
                l.doc_text_buf
                    .get_or_insert_with(|| Self::get_doc_text_buffer(&l.doc_tag_name))
                    .push(c);
            }
        }
        Step::Next
    }

    /// `doccommentstar_state`: after a `*` in a doc comment.
    fn doc_comment_star_state(&mut self, l: &mut Locals) -> Step {
        let c = self.next_char();
        l.c = c;
        l.block_comment_buf.push(c);
        match ascii(c) {
            b'/' => {
                let buf = l
                    .doc_text_buf
                    .get_or_insert_with(|| Self::get_doc_text_buffer(&l.doc_tag_name));
                if !l.doc_tag_name.is_empty() {
                    buf.extend("]]></".encode_utf16());
                    buf.extend_from_slice(&l.doc_tag_name);
                    buf.push(u16::from(b'>'));
                }
                let text = Wtf8Buf::from_utf16(buf);
                self.state = State::Start;
                return self.make_comment_token(TokenKind::DocComment, text);
            }
            b'*' => {}
            0 => {
                self.error(ErrorCode::BlockCommentNotTerminated, "");
                self.state = State::Start;
            }
            _ => self.state = State::DocComment,
        }
        Step::Next
    }

    /// `doccommenttag_state`: the name of an `@tag`.
    fn doc_comment_tag_state(&mut self, l: &mut Locals) -> Step {
        let c = self.next_char();
        l.c = c;
        match ascii(c) {
            b'*' => self.state = State::DocCommentStar,
            b' ' | b'\t' | b'\r' | b'\n' => {
                let buf = l
                    .doc_text_buf
                    .get_or_insert_with(|| Self::get_doc_text_buffer(&l.doc_tag_name));
                // Skip extra white space.
                loop {
                    let c = self.next_char();
                    l.c = c;
                    if c != u16::from(b' ') && c != u16::from(b'\t') {
                        break;
                    }
                }
                self.retract();
                if !l.doc_tag_name.is_empty() {
                    buf.extend("\n<".encode_utf16());
                    buf.extend_from_slice(&l.doc_tag_name);
                    buf.extend("><![CDATA[".encode_utf16());
                }
                self.state = State::DocComment;
            }
            0 => {
                self.error(ErrorCode::BlockCommentNotTerminated, "");
                self.state = State::Start;
            }
            _ => l.doc_tag_name.push(c),
        }
        Step::Next
    }

    /// `doccommentvalue_state` (no transition reaches it; ported as is).
    fn doc_comment_value_state(&mut self) -> Step {
        match ascii(self.next_char()) {
            b'*' => self.state = State::DocCommentStar,
            b'@' => self.state = State::DocCommentTag,
            0 => {
                self.error(ErrorCode::BlockCommentNotTerminated, "");
                self.state = State::Start;
            }
            _ => self.state = State::DocComment,
        }
        Step::Next
    }

    /// `blockcomment_state`: inside `/*`, up to `*/`.
    fn block_comment_state(&mut self, l: &mut Locals) -> Step {
        let c = self.next_char();
        l.c = c;
        l.block_comment_buf.push(c);
        match ascii(c) {
            b'*' => {
                let c = self.next_char();
                l.c = c;
                if c == u16::from(b'/') {
                    self.state = State::Start;
                    l.block_comment_buf.push(c);
                    let text = Wtf8Buf::from_utf16(&l.block_comment_buf);
                    return self.make_comment_token(TokenKind::BlockComment, text);
                }
                self.retract();
            }
            b'\r' | b'\n' => self.is_first_token_on_line = true,
            0 => {
                self.error(ErrorCode::BlockCommentNotTerminated, "");
                self.state = State::Start;
            }
            _ => {}
        }
        Step::Next
    }
}
