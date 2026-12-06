// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! WP B acceptance: token dumps of the whole corpus without errors
//! (playerglobal `.as`, the `.as` files of every Asc test, and the glacier
//! launcher when it is checked out), plus committed token-dump snapshots.
//!
//! The parser drives the scanner's XML states, so the dump driver here
//! mimics the scanner calls of Parser.java `parseXMLLiteral`,
//! `parseXMLElement`, `parseXMLName`, `parseXMLAttribute` and
//! `parseXMLElementContent`. Whether a `<` starts an XML literal is decided
//! by the previous token (the parser decides it by grammar position); this
//! is good enough for the corpus.
//!
//! Re-bless the snapshots with `ASC_BLESS=1 cargo test -p asc_syntax --test lexer_corpus`.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use asc_syntax::input::InputBuffer;
use asc_syntax::scanner::{Scanner, ScannerOptions, State};
use asc_syntax::token::TokenKind;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn collect_as(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            collect_as(&p, out);
        } else if p.extension().is_some_and(|e| e == "as") {
            out.push(p);
        }
    }
}

fn find_asc_test_dirs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            find_asc_test_dirs(&p, out);
        } else if p.file_name().is_some_and(|n| n == "test.toml")
            && std::fs::read_to_string(&p).is_ok_and(|t| t.contains("type = \"Asc\""))
        {
            out.push(dir.to_owned());
        }
    }
}

/// Every corpus `.as` file.
fn corpus() -> Vec<PathBuf> {
    let root = repo_root();
    let mut files = Vec::new();
    collect_as(&root.join("core/src/avm2/globals"), &mut files);
    let mut dirs = Vec::new();
    find_asc_test_dirs(&root.join("tests/tests/swfs"), &mut dirs);
    for d in dirs {
        collect_as(&d, &mut files);
    }
    if let Some(home) = std::env::var_os("HOME") {
        let launcher = Path::new(&home).join("Code/rust/glacier/launcher");
        if let Ok(rd) = std::fs::read_dir(&launcher) {
            let mut l: Vec<PathBuf> = rd
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|e| e == "as"))
                .collect();
            l.sort();
            files.extend(l);
        }
    }
    files.sort();
    files.dedup();
    files
}

/// A token dump driver with the parser's XML scanner calls.
struct Driver {
    s: Scanner,
    out: String,
    errors: Vec<String>,
    /// The parser's one-token lookahead (`nextToken`, EMPTY = `None`).
    la: Option<TokenKind>,
    /// The last token consumed, for the XML-start heuristic.
    prev: Option<TokenKind>,
}

impl Driver {
    fn new(input: InputBuffer, save_comments: bool) -> Self {
        let s = Scanner::new(
            input,
            ScannerOptions {
                save_comments,
                ..ScannerOptions::default()
            },
        );
        Self {
            s,
            out: String::new(),
            errors: Vec::new(),
            la: None,
            prev: None,
        }
    }

    fn drain(&mut self) {
        for d in self.s.take_diagnostics() {
            let loc = d
                .loc
                .as_ref()
                .expect("scanner diagnostics carry a location");
            self.errors
                .push(format!("{}:{}: {}", loc.line, loc.col, d.message));
            let _ = writeln!(self.out, "error {}:{} {}", loc.line, loc.col, d.message);
        }
    }

    /// `Parser.lookahead()`: scans (skipping comments, as `getNextToken`)
    /// if no token is buffered.
    fn lookahead(&mut self) -> TokenKind {
        if let Some(t) = self.la {
            return t;
        }
        let mut t = self.s.next_token(true);
        self.drain();
        while matches!(
            t,
            TokenKind::SlashSlashComment | TokenKind::BlockComment | TokenKind::DocComment
        ) {
            self.record(t);
            t = self.s.next_token(false);
            self.drain();
        }
        self.record(t);
        self.la = Some(t);
        t
    }

    fn record(&mut self, t: TokenKind) {
        let pos = self.s.input.position_of_mark();
        let ln = self.s.input.get_ln_num(pos);
        let col = self.s.input.get_col_pos(pos);
        let nl = if self.s.follows_line_terminator() {
            "!"
        } else {
            ""
        };
        let _ = write!(self.out, "{nl}{ln}:{col} {t:?}");
        if let Some(text) = self.s.current_token_text() {
            let _ = write!(self.out, " {:?}", text.to_string_lossy());
        }
        self.out.push('\n');
    }

    /// `shift()`: consumes the buffered token.
    fn shift(&mut self) -> TokenKind {
        let t = self.lookahead();
        self.la = None;
        self.prev = Some(t);
        t
    }

    /// `match(t)`: consumes `t`, or records a mismatch.
    fn expect(&mut self, t: TokenKind) {
        let got = self.shift();
        if got != t {
            self.errors
                .push(format!("driver: expected {t:?}, got {got:?}"));
        }
    }

    /// Does a `<` here start an XML literal (a primary expression)?
    fn xml_can_start(&self) -> bool {
        use TokenKind as T;
        !matches!(
            self.prev,
            Some(
                T::Identifier
                    | T::NumberLiteral
                    | T::StringLiteral
                    | T::RegexpLiteral
                    | T::RightParen
                    | T::RightBracket
                    | T::RightBrace
                    | T::This
                    | T::Super
                    | T::True
                    | T::False
                    | T::Null
                    | T::PlusPlus
                    | T::MinusMinus
                    | T::New
                    | T::Get
                    | T::Set
                    | T::XmlLiteral
            )
        )
    }

    /// Tokens up to `stop` (consumed) or the end, with XML literals.
    fn tokens_until(&mut self, stop: Option<TokenKind>) {
        let mut depth = 0;
        loop {
            let t = self.lookahead();
            match t {
                TokenKind::Eos => return,
                TokenKind::LeftBrace => depth += 1,
                TokenKind::RightBrace if depth == 0 && stop == Some(TokenKind::RightBrace) => {
                    self.shift();
                    return;
                }
                TokenKind::RightBrace => depth -= 1,
                TokenKind::LessThan | TokenKind::XmlMarkup if self.xml_can_start() => {
                    self.xml_literal();
                    self.prev = Some(TokenKind::XmlLiteral);
                    continue;
                }
                _ => {}
            }
            self.shift();
        }
    }

    /// `parseXMLLiteral`.
    fn xml_literal(&mut self) {
        if self.lookahead() == TokenKind::XmlMarkup {
            self.shift();
            return;
        }
        self.s.push_state();
        self.xml_element();
        self.s.pop_state();
    }

    /// `{ ExpressionList }` with the scanner state saved around it.
    fn braced_expression(&mut self) {
        self.shift(); // {
        self.s.push_state();
        self.prev = None;
        self.tokens_until(Some(TokenKind::RightBrace));
        self.s.pop_state();
    }

    /// `parseXMLElement`.
    fn xml_element(&mut self) {
        use TokenKind as T;
        self.expect(T::LessThan);
        if self.lookahead() != T::GreaterThan {
            self.xml_name();
            self.xml_attributes();
        }
        if self.lookahead() == T::GreaterThan {
            self.shift();
            self.xml_element_content();
            if self.lookahead() == T::Eos {
                self.errors.push("driver: no matching tag".into());
                return;
            }
            self.expect(T::XmlTagStartEnd);
            if self.lookahead() != T::GreaterThan {
                self.xml_name();
            }
            self.expect(T::GreaterThan);
        } else {
            self.expect(T::XmlTagEndEnd);
        }
    }

    fn in_xml_token_set(t: TokenKind) -> bool {
        // Parser.inXMLTokenSet: identifiers and every reserved word.
        let v = t as i32;
        t == TokenKind::Identifier
            || (TokenKind::With as i32..=TokenKind::Abstract as i32).contains(&v)
    }

    /// `parseXMLName`.
    fn xml_name(&mut self) {
        use TokenKind as T;
        let lt = self.lookahead();
        if lt == T::LeftBrace {
            self.braced_expression();
            return;
        }
        if Self::in_xml_token_set(lt) || lt == T::Colon {
            self.shift();
        } else {
            self.errors.push(format!("driver: invalid xml name {lt:?}"));
            self.shift();
            return;
        }
        while matches!(self.lookahead(), T::Dot | T::Minus | T::Colon) {
            self.shift();
            let lt = self.lookahead();
            if Self::in_xml_token_set(lt) {
                self.shift();
            } else {
                self.errors
                    .push(format!("driver: missing xml tag name {lt:?}"));
                return;
            }
        }
    }

    /// `parseXMLAttributes` / `parseXMLAttribute`.
    fn xml_attributes(&mut self) {
        use TokenKind as T;
        while !matches!(self.lookahead(), T::GreaterThan | T::XmlTagEndEnd | T::Eos) {
            self.xml_name();
            if self.lookahead() == T::Assign {
                self.shift();
                match self.lookahead() {
                    T::StringLiteral => {
                        self.shift();
                    }
                    T::LeftBrace => self.braced_expression(),
                    other => {
                        self.errors
                            .push(format!("driver: bad attribute value {other:?}"));
                        return;
                    }
                }
            }
        }
    }

    /// `parseXMLElementContent`.
    fn xml_element_content(&mut self) {
        use TokenKind as T;
        self.s.push_state();
        self.s.state = State::XmlText;
        loop {
            let lt = self.lookahead();
            match lt {
                T::XmlTagStartEnd | T::Eos => break,
                T::LeftBrace => self.braced_expression(),
                T::LessThan => {
                    self.s.state = State::Start;
                    self.xml_element();
                }
                T::XmlMarkup | T::XmlText => {
                    self.shift();
                }
                other => {
                    self.errors
                        .push(format!("driver: unexpected {other:?} in XML content"));
                    self.s.pop_state();
                    return;
                }
            }
            self.s.state = State::XmlText;
        }
        self.s.pop_state();
    }
}

/// The token dump of one file and its errors.
fn dump_file(path: &Path, save_comments: bool) -> (String, Vec<String>) {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let input = InputBuffer::from_bytes(&bytes, None, path.to_string_lossy());
    let mut d = Driver::new(input, save_comments);
    d.tokens_until(None);
    (d.out, d.errors)
}

#[test]
fn corpus_lexes_without_errors() {
    let files = corpus();
    let root = repo_root();
    assert!(
        files.len() > 500,
        "corpus not found under {} ({} files)",
        root.display(),
        files.len()
    );
    let mut failures = Vec::new();
    let mut tokens = 0usize;
    for f in &files {
        for save_comments in [false, true] {
            let (out, errors) = dump_file(f, save_comments);
            tokens += out.lines().count();
            if !errors.is_empty() {
                failures.push(format!(
                    "{} (save_comments={save_comments}): {}",
                    f.display(),
                    errors.join("; ")
                ));
            }
        }
    }
    eprintln!("lexed {} files, {tokens} tokens", files.len());
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// Hand-picked corpus files whose dumps are committed under
/// `tests/snapshots/`.
const SNAPSHOTS: &[(&str, &str)] = &[
    (
        "hello",
        "tests/tests/swfs/avm2/uncaught_error_basic/Test.as",
    ),
    (
        "xml_literals",
        "tests/tests/swfs/from_avmplus/regress/bug_539328/Test.as",
    ),
    ("playerglobal_toplevel", "core/src/avm2/globals/Toplevel.as"),
];

#[test]
fn snapshots() {
    let root = repo_root();
    let snap_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots");
    let bless = std::env::var_os("ASC_BLESS").is_some();
    let mut stale = Vec::new();
    for (name, rel) in SNAPSHOTS {
        let path = root.join(rel);
        if !path.exists() {
            continue;
        }
        let (out, errors) = dump_file(&path, true);
        assert!(errors.is_empty(), "{rel}: {errors:?}");
        let snap = snap_dir.join(format!("{name}.tokens"));
        if bless {
            std::fs::create_dir_all(&snap_dir).unwrap();
            std::fs::write(&snap, &out).unwrap();
            continue;
        }
        let expected = std::fs::read_to_string(&snap).unwrap_or_default();
        if expected != out {
            stale.push(name.to_string());
        }
    }
    assert!(
        stale.is_empty(),
        "snapshots differ (re-bless with ASC_BLESS=1): {stale:?}"
    );
}
