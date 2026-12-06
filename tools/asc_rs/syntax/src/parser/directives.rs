// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Directives, attributes, pragmas, metadata, `include`, the configuration
//! values and the program: `Parser.java:3545` (`parseMetaData`) and
//! `Parser.java:4193–5130`, `:6200`, `:6332`, `:6410` (owner: C3).
//!
//! Zone I, bound by the AST contract: each grammar function builds the nodes
//! Java builds, through the same NodeFactory calls, in the same order and
//! with the same positions (Java evaluates arguments left to right, so a
//! `scanner.input.positionOfMark()` argument is read after the arguments to
//! its left were parsed). The short NodeFactory overloads pass `pos = -1`.
//! Every fn carries its `// java:` tag for traceability.
//!
//! # `include`
//!
//! `parseIncludeDirective` reads the included file itself and parses it with
//! a second `Parser` in a new `Context`. The semantic side provides those
//! services through [`IncludeHost`] ([`FactoryHost::includes`]): the path
//! stack (`ctx.path()`, `statics.includePaths`), file reading, the new
//! context and its input. The child parser shares the AST, the interner,
//! the `config_namespaces` stack and the host; diagnostics of the included
//! file carry its `FileId`.
//!
//! Differences from Java with no effect on asc output:
//! - Java's `parseDirective` swallows any exception thrown while parsing a
//!   directive (`catch (Exception)` → `null`); only malformed input reaches
//!   such an exception (an NPE after an error was already reported). Ours
//!   reports the internal error instead.
//! - After an include, Java's NodeFactory keeps the included file's
//!   `Context` as its current context, so a NodeFactory error later in the
//!   including file is attributed to the included one. Ours restores the
//!   including file, so `Node::file` stays right.

use std::path::{Component, MAIN_SEPARATOR, MAIN_SEPARATOR_STR, Path, PathBuf};

use super::{Mode, ParseError, ParseOptions, Parser, features};
use crate::ast::factory::FactoryHost;
use crate::ast::{ExpressionStatement, Identifier, Program, StatementList, query};
use crate::diag::{Diagnostic, ErrorCode, MessageStyle};
use crate::idx::{Atom, FileId, LookupSet, NodeId, RefId};
use crate::input::InputBuffer;
use crate::scanner::{Scanner, ScannerOptions};
use crate::token::TokenKind;

/// The `Context`/`ContextStatics`/file-system services `include` needs
/// (Parser.java:4756 `parseIncludeDirective`). Implemented by the driver
/// side, which owns the files and the source loader.
pub trait IncludeHost {
    /// `ctx.path()`: the directory includes are resolved against.
    fn path(&self) -> Option<String>;
    /// `ctx.setPath(path)`.
    fn set_path(&mut self, path: Option<String>);
    /// `ctx.statics.includePaths`: the include trail (stops recursion).
    fn include_paths(&mut self) -> &mut Vec<String>;
    /// `new File(path).getCanonicalPath()`, or `getAbsolutePath()` if that
    /// throws. The default resolves symbolic links through the file system
    /// and otherwise normalises lexically, as Java does for a missing file.
    fn canonical_path(&mut self, path: &str) -> String {
        java_canonical_path(path)
    }
    /// `new FileInputStream(path)` read to the end.
    fn read_file(&mut self, path: &str) -> std::io::Result<Vec<u8>>;
    /// `new Context(ctx.statics)`: a context for the included file.
    fn new_context(&mut self, origin: &str) -> FileId;
    /// The included file's `cx.input` (set by Java's `Scanner`
    /// constructor), handed over after its parse.
    fn set_input(&mut self, file: FileId, input: InputBuffer);
}

/// `new File(path).getCanonicalPath()` (falling back to the absolute path):
/// `fs::canonicalize` when the file exists, else the lexically normalised
/// absolute path.
// java: n/a — java.io.File.getCanonicalPath for IncludeHost::canonical_path
pub fn java_canonical_path(path: &str) -> String {
    if let Ok(p) = std::fs::canonicalize(path) {
        return p.to_string_lossy().into_owned();
    }
    let abs = std::path::absolute(path).unwrap_or_else(|_| PathBuf::from(path));
    let mut out = PathBuf::new();
    for c in abs.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out.to_string_lossy().into_owned()
}

/// The host of an included file's parser: `cx.error(pos, code)` from the
/// NodeFactory goes to the included file's context (Java's factory context
/// is the new `Context`), everything else to the including host.
struct IncludedFileHost<'h> {
    inner: &'h mut dyn FactoryHost,
    file: FileId,
    style: MessageStyle,
}

impl FactoryHost for IncludedFileHost<'_> {
    fn error(&mut self, pos: i32, code: ErrorCode) {
        let d = Diagnostic::error(
            Some(self.file),
            u32::try_from(pos).ok(),
            code,
            &[],
            self.style,
        );
        self.inner.report_diagnostic(d);
    }

    fn parser_error(&mut self, code: ErrorCode) {
        // The parser's own host wrapper reports `cx.parser.error` itself.
        self.inner.parser_error(code);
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

    fn includes(&mut self) -> Option<&mut dyn IncludeHost> {
        self.inner.includes()
    }
}

/// `Parser.CONFIG`
pub const CONFIG: &str = "CONFIG";

impl Parser<'_> {
    /// `scanner.getCurrentStringTokenText(is_single_quoted)`, interned.
    // java: n/a — Scanner.getCurrentStringTokenText(boolean[]) with diagnostics forwarded
    pub(super) fn string_token_text(&mut self) -> (Atom, bool) {
        let text = self.scanner.get_current_string_token_text();
        self.flush_scanner_diagnostics();
        match text {
            Some((t, single)) => (self.atoms.intern_wtf8(&t), single),
            None => (Atom::EMPTY, false),
        }
    }

    /// Reports `ctx.internalError(msg)`.
    // java: Context.java internalError(String)
    pub(crate) fn internal_error(&mut self, msg: &str) {
        let d = Diagnostic::internal(Some(self.file), None, msg);
        self.host.report_diagnostic(d);
    }

    /// ```text
    /// MetaData
    ///     Doccomment
    ///     XMLLiteral
    ///     ArrayLiteral
    /// ```
    ///
    /// Always `Some` (Java never returns `null`); the `Option` suits the
    /// statement callers.
    // java: Parser.java:3545 parseMetaData()
    pub fn parse_meta_data(&mut self) -> Option<NodeId> {
        let pos = self.pos();

        let result = if self.lookahead() == TokenKind::DocComment {
            self.shift();
            let text = self.current_token_atom();
            self.nf(|nf| {
                let s = nf.literal_string(text, pos);
                let list = nf.list(None, Some(s), -1);
                let first = nf.literal_xml(Some(list), false, pos);
                let get = nf.get_expression(first, -1);
                let x = nf.member_expression(None, get, pos);
                let args = nf.argument_list(None, Some(x), -1);
                let array = nf.literal_array(Some(args), pos);
                nf.doc_comment(Some(array), pos)
            })
        } else if self.lookahead() == TokenKind::XmlLiteral {
            let xml = self.parse_xml_literal();
            self.nf(|nf| {
                let args = nf.argument_list(None, Some(xml), -1);
                let array = nf.literal_array(Some(args), -1);
                nf.meta_data(Some(array), pos)
            })
        } else {
            let array = self.parse_array_literal();
            self.nf(|nf| nf.meta_data(Some(array), pos))
        };
        Some(result)
    }

    /// ```text
    /// Directive
    ///     EmptyStatement
    ///     Statement
    ///     AnnotatableDirective
    ///     Attributes [no line break] AnnotatableDirective
    ///     Attributes [no line break] { Directives }
    ///     'default' 'xml' 'namespace' '=' NonAssignmentExpression
    /// ```
    // java: Parser.java:4193 parseDirective(AttributeListNode,int)
    pub fn parse_directive(&mut self, first: Option<NodeId>, mode: Mode) -> Option<NodeId> {
        use TokenKind as T;
        let lt = self.lookahead();
        match lt {
            T::SemiColon => {
                self.match_noninsertable_semicolon(mode);
                Some(self.nf(|nf| nf.empty_statement()))
            }
            T::Interface if !features::HAS_INTERFACEDEFINITIONS => {
                // 'interface' is treated as an identifier on this path.
                self.parse_annotated_directive_or_statement(mode)
            }
            T::Interface
            | T::Var
            | T::Const
            | T::Function
            | T::Class
            | T::Namespace
            | T::Import
            | T::Include
            | T::Use => self.parse_annotatable_directive_or_pragma_or_include(first, mode),
            T::Default => {
                // default xml namespace = <expr>
                self.shift();
                if self.match_token(T::Identifier) == T::Identifier
                    && !self.current_token_is("xml")
                    && self.lookahead() == T::Namespace
                {
                    self.error(ErrorCode::ParserExpectedXMLBeforeNameSpace);
                }
                self.match_token(T::Namespace);
                self.match_token(T::Assign);
                let expr = self.parse_non_assignment_expression(Mode::AllowIn);
                Some(self.nf(|nf| nf.default_xml_namespace(Some(expr), 0)))
            }
            _ => self.parse_annotated_directive_or_statement(mode),
        }
    }

    /// ```text
    /// AnnotatedDirectiveOrStatement
    ///     [ true, false, private, public, Identifier ] Attributes [no line break] AnnotatableDirective
    ///     [ true, false, private, public, Identifier ] Attributes [no line break] { Directives }
    ///     Statement
    /// ```
    // java: Parser.java:4269 parseAnnotatedDirectiveOrStatement(int)
    pub fn parse_annotated_directive_or_statement(&mut self, mode: Mode) -> Option<NodeId> {
        use TokenKind as T;
        let mut lt = self.lookahead();

        if super::in_statement_token_set(lt) {
            return self.parse_statement(mode);
        }

        let mut temp = if features::HAS_SQUAREBRACKETATTRS && lt == T::LeftBracket {
            // Unreachable: '[' is in the statement token set.
            self.shift();
            let t = self.parse_assignment_expression(Mode::AllowIn);
            self.match_token(T::RightBracket);
            t
        } else {
            self.parse_labeled_or_expression_statement(mode)
        };

        if query::is_labeled_statement(self.ast, temp) {
            // No semicolon necessary after a labeled statement.
            return Some(temp);
        }

        let directive_string = self.current_token_text_or_type_text(self.next_token);
        let mut result = None;

        if self.lookahead_semicolon(mode) && !query::is_configuration_name(self.ast, temp) {
            // In full mode it cannot be an attribute.
            self.match_semicolon(mode);
            result = Some(temp);

            if let Some(es) = self.ast.try_get::<ExpressionStatement>(temp) {
                temp = es.expr;
            }

            let is_attribute_keyword = self.check_attribute(temp);
            if is_attribute_keyword {
                let which = self.which_attribute(temp);
                self.error_args(
                    ParseError::Syntax,
                    ErrorCode::ParserExpectingAnnotatableDirectiveAfterAttributes,
                    &which,
                    &directive_string,
                );
            }
        } else if query::is_attribute(self.ast, temp) {
            // An expression statement: work on its expression.
            let mut estmt = None;
            if let Some(es) = self.ast.try_get::<ExpressionStatement>(temp) {
                estmt = Some(temp);
                temp = es.expr;
            }

            let is_attribute_keyword = self.check_attribute(temp);

            let first = match self.lookahead() {
                T::True | T::False | T::Private | T::Public | T::Protected | T::Identifier => {
                    let rest = self.parse_attribute_list();
                    self.nf(|nf| nf.attribute_list(temp, rest, -1))
                }
                _ => self.nf(|nf| nf.attribute_list(temp, None, -1)),
            };

            lt = self.lookahead();
            match lt {
                T::Var
                | T::Const
                | T::Function
                | T::Class
                | T::Namespace
                | T::Import
                | T::Use
                | T::Interface
                | T::DocComment => {
                    result =
                        self.parse_annotatable_directive_or_pragma_or_include(Some(first), mode);
                }
                _ => {
                    if query::is_configuration_name(self.ast, temp) && lt == T::LeftBrace {
                        result = self
                            .parse_annotatable_directive_or_pragma_or_include(Some(first), mode);
                    } else if lt == T::Package {
                        self.error(ErrorCode::AttributesOnPackage);
                        result = self.parse_package_definition();
                    } else if is_attribute_keyword || query::size(self.ast, first) > 1 {
                        let which = self.which_attribute(temp);
                        self.error_args(
                            ParseError::Syntax,
                            ErrorCode::ParserExpectingAnnotatableDirectiveAfterAttributes,
                            &which,
                            &directive_string,
                        );
                        self.skip_error(T::SemiColon);
                    } else {
                        // `CONFIG::foo` alone (Flex code fragments), and
                        // states Java calls "a best guess" (`x::y::z;`).
                        result = estmt;
                    }
                }
            }
        } else if self.host.error_count() == 0 {
            // Don't check if an error has already occurred.
            self.match_semicolon(mode);
        }

        result
    }

    /// ```text
    /// AnnotatedSubstatementsOrStatement
    ///     lookahead(StatementTokenSet) ? Statement
    ///                                  : LabeledOrExpressionStatement optSemicolon
    /// ```
    // java: Parser.java:4417 parseAnnotatedSubstatementsOrStatement(int)
    pub fn parse_annotated_substatements_or_statement(&mut self, mode: Mode) -> Option<NodeId> {
        if super::in_statement_token_set(self.lookahead()) {
            return self.parse_statement(mode);
        }

        let t = self.parse_labeled_or_expression_statement(mode);
        let mut result = None;
        if query::is_labeled_statement(self.ast, t) {
            // The following semicolon is optional after a labeled statement.
            result = Some(t);
            if self.lookahead() == TokenKind::SemiColon {
                self.shift();
            }
        } else if self.lookahead_semicolon(mode) {
            // In full mode it cannot be an attribute.
            self.match_semicolon(mode);
            result = Some(t);
        } else if query::is_attribute(self.ast, t) {
            self.error(ErrorCode::InvalidAttribute);
        } else {
            // Force a syntax error.
            self.match_token(TokenKind::SemiColon);
        }
        result
    }

    /// ```text
    /// AnnotatableDirectiveOrPragmaOrInclude
    ///     VariableDefinition optSemicolon | FunctionDefinition | ClassDefinition
    ///     InterfaceDefinition | NamespaceDefinition optSemicolon
    ///     ImportDirective optSemicolon | UseDirectiveOrPragma optSemicolon
    ///     IncludeDirective optSemicolon | Block
    /// ```
    // java: Parser.java:4483 parseAnnotatableDirectiveOrPragmaOrInclude(AttributeListNode,int)
    pub fn parse_annotatable_directive_or_pragma_or_include(
        &mut self,
        first: Option<NodeId>,
        mode: Mode,
    ) -> Option<NodeId> {
        use TokenKind as T;
        match self.lookahead() {
            T::Const | T::Var => {
                let result = self.parse_variable_definition(first, mode);
                self.match_semicolon(mode);
                result
            }
            T::Function => Some(self.parse_function_definition(first)),
            T::Class => Some(self.parse_class_definition(first, mode)),
            T::Interface => Some(self.parse_interface_definition(first, mode)),
            T::Namespace => {
                let result = self.parse_namespace_definition(first);
                self.match_semicolon(mode);
                Some(result)
            }
            T::Import => {
                let result = self.parse_import_directive(first);
                self.match_semicolon(mode);
                Some(result)
            }
            T::Use => {
                let result = self.parse_use_directive(first);
                self.match_semicolon(mode);
                result
            }
            T::Include => {
                let result = self.parse_include_directive();
                self.match_semicolon(mode);
                result
            }
            T::LeftBrace => {
                let stmts = self.parse_block(None);
                // QUIRK: an empty block is `null` in Java, so
                // `stmts.config_attrs = first` throws an NPE there, which
                // `parseDirective` swallows (the directive becomes `null`).
                if let Some(s) = stmts {
                    self.ast.get_mut::<StatementList>(s).config_attrs = first;
                }
                self.match_semicolon(mode);
                stmts
            }
            _ => {
                self.error(ErrorCode::ParserDefinitionOrDirectiveExpected);
                self.skip_error(T::SemiColon);
                None
            }
        }
    }

    /// ```text
    /// Directives
    ///     Directive*
    /// ```
    ///
    /// Appends to `list` (a `StatementListNode`) and returns it; `None` when
    /// there was nothing.
    // java: Parser.java:4559 parseDirectives(AttributeListNode,StatementListNode)
    pub fn parse_directives(
        &mut self,
        first: Option<NodeId>,
        mut list: Option<NodeId>,
    ) -> Option<NodeId> {
        loop {
            let lt = self.lookahead();
            if lt == TokenKind::RightBrace || lt == TokenKind::Eos {
                break;
            }

            let Some(t) = self.parse_directive(first, Mode::Abbrev) else {
                break;
            };

            if let Some(sln) = self.ast.try_get::<StatementList>(t) {
                // Remove gratuitous nestings, unless the inner list may be
                // compiled out (conditional compilation) or has pragmas.
                if sln.config_attrs.is_none() && !sln.has_pragma {
                    match list {
                        None => list = Some(t),
                        Some(l) => {
                            let items = sln.items.clone();
                            self.ast.get_mut::<StatementList>(l).items.extend(items);
                        }
                    }
                } else {
                    list = Some(self.nf(|nf| nf.statement_list(list, Some(t), -1)));
                }
            } else {
                list = Some(self.nf(|nf| nf.statement_list(list, Some(t), -1)));
            }
        }
        list
    }

    /// ```text
    /// UseDirective
    ///     'use' 'namespace' NonAssignmentExpression
    ///     'use' 'include' IncludeDirective
    ///     'use' PragmaItemList
    /// ```
    // java: Parser.java:4624 parseUseDirective(AttributeListNode)
    pub fn parse_use_directive(&mut self, first: Option<NodeId>) -> Option<NodeId> {
        self.shift(); // match(USE_TOKEN)

        if self.lookahead() == TokenKind::Namespace {
            self.shift();
            let expr = self.parse_non_assignment_expression(Mode::AllowIn);
            Some(self.nf(|nf| nf.use_directive(first, Some(expr), -1)))
        } else if self.lookahead() == TokenKind::Include {
            // AS3 `#include`
            self.parse_include_directive()
        } else if self.env.es4_numerics {
            let list = self.parse_pragma_item_list(Mode::AllowIn);
            let pos = self.pos();
            Some(self.nf(|nf| nf.pragma(list, pos)))
        } else {
            // "Do what we used to do": better than an unlocalized internal
            // error.
            self.error(ErrorCode::UndefinedNamespace);
            None
        }
    }

    /// ```text
    /// PragmaItem
    ///     id (id | true | false | number | string)?
    /// ```
    // java: Parser.java:4673 parsePragmaItem(int)
    fn parse_pragma_item(&mut self, mode: Mode) -> NodeId {
        use TokenKind as T;
        let id = self.parse_identifier();
        let lt = self.lookahead();
        let pos = self.pos();

        let argument = if lt == T::Comma || self.lookahead_semicolon(mode) {
            None
        } else if lt == T::True {
            self.shift();
            Some(self.nf(|nf| nf.literal_boolean(true, pos)))
        } else if lt == T::False {
            self.shift();
            Some(self.nf(|nf| nf.literal_boolean(false, pos)))
        } else if lt == T::NumberLiteral {
            self.shift();
            let text = self.current_token_atom();
            Some(self.nf(|nf| nf.literal_number(text, pos)))
        } else if lt == T::StringLiteral {
            self.shift();
            let (text, single) = self.string_token_text();
            Some(self.nf(|nf| nf.literal_string_quoted(text, pos, single)))
        } else {
            Some(self.parse_identifier())
        };

        let pos = self.pos();
        self.nf(|nf| nf.use_pragma(Some(id), argument, pos))
    }

    /// ```text
    /// PragmaItemList
    ///     PragmaItem,*
    /// ```
    // java: Parser.java:4725 parsePragmaItemList(int)
    fn parse_pragma_item_list(&mut self, mode: Mode) -> Option<NodeId> {
        let mut result = None;
        loop {
            let t = self.parse_pragma_item(mode);
            result = Some(self.nf(|nf| nf.list(result, Some(t), -1)));
            if self.lookahead() != TokenKind::Comma {
                break;
            }
            self.shift();
        }
        result
    }

    /// ```text
    /// IncludeDirective
    ///     'include' [no line break] String
    /// ```
    ///
    /// Parses the included file as a program in a new context and returns
    /// the `IncludeDirectiveNode`; `None` when the file cannot be opened or
    /// includes itself (Java returns `null` after the error).
    // java: Parser.java:4756 parseIncludeDirective()
    pub fn parse_include_directive(&mut self) -> Option<NodeId> {
        self.shift(); // match(INCLUDE)

        let mut is_single_quoted = false;
        let mut filespec = None;
        if self.lookahead() == TokenKind::StringLiteral {
            self.shift();
            let text = self.scanner.get_current_string_token_text();
            self.flush_scanner_diagnostics();
            if let Some((t, single)) = text {
                is_single_quoted = single;
                // String.trim(): strips code units <= ' '.
                let s = t.to_string_lossy();
                filespec = Some(s.trim_matches(|c: char| c <= ' ').to_owned());
            }
        } else {
            self.match_token(TokenKind::StringLiteral);
        }

        // `ctx.handler.findFileInclude(…)`: asc's CompilerHandler returns
        // null, so the file system path is always taken.
        let Some(filespec) = filespec else {
            // Java: NPE on `filespec.replace(…)` (escapes as a crash of the
            // compiler); an error was reported already.
            self.internal_error("asc: NPE in parseIncludeDirective: include without a file name");
            return None;
        };

        if self.host.includes().is_none() {
            let d = Diagnostic::unported(
                Some(self.file),
                u32::try_from(self.pos()).ok(),
                "Parser.java:4756 parseIncludeDirective() (the driver provides no IncludeHost)",
            );
            self.host.report_diagnostic(d);
            return None;
        }

        let script_assist = self.env.script_assist_parsing;
        let (fixed_filespec, parent_path, bytes) = {
            let inc = self.host.includes().expect("checked above");
            let filespec = filespec.replace('/', MAIN_SEPARATOR_STR);
            let fixed = if Path::new(&filespec).is_absolute() {
                // absolute path
                absolute_path(&filespec)
            } else {
                // must be a relative path
                format!(
                    "{}{MAIN_SEPARATOR}{filespec}",
                    inc.path().unwrap_or_default()
                )
            };
            let fixed = inc.canonical_path(&fixed);
            let parent = match fixed.rfind(MAIN_SEPARATOR) {
                Some(i) => fixed[..i].to_owned(),
                None => String::new(),
            };
            let bytes = if script_assist {
                None
            } else {
                Some(inc.read_file(&fixed))
            };
            (fixed, parent, bytes)
        };

        let bytes = match bytes {
            Some(Ok(b)) => Some(b),
            Some(Err(_)) => {
                self.error_args(
                    ParseError::Syntax,
                    ErrorCode::ParserUnableToOpenFile,
                    &fixed_filespec,
                    "",
                );
                return None;
            }
            None => None,
        };

        // Check the include trail, to stop infinite recursion.
        let includes_itself = {
            let inc = self.host.includes().expect("checked above");
            if inc.include_paths().contains(&fixed_filespec) {
                true
            } else {
                inc.include_paths().push(fixed_filespec.clone());
                false
            }
        };
        if includes_itself {
            self.error_args(
                ParseError::Syntax,
                ErrorCode::ParserFileIncludesItself,
                &fixed_filespec,
                "",
            );
            return None;
        }

        // Resolve includes inside the included file against its directory.
        let old_path = {
            let inc = self.host.includes().expect("checked above");
            let old = inc.path();
            inc.set_path(Some(parent_path));
            old
        };

        let pos = self.pos();
        let spec_atom = self.atoms.intern(&fixed_filespec);
        let first = self.nf(|nf| nf.literal_string_quoted(spec_atom, pos, is_single_quoted));

        let Some(bytes) = bytes else {
            // Script-assist parsing: the include is not read.
            let inc = self.host.includes().expect("checked above");
            inc.set_path(old_path);
            inc.include_paths().pop();
            let file = self.file;
            return Some(self.nf(|nf| nf.include_directive(file, Some(first), None, -1)));
        };

        let cx = self
            .host
            .includes()
            .expect("checked above")
            .new_context(&fixed_filespec);
        let input =
            InputBuffer::from_bytes(&bytes, self.opts.encoding.as_deref(), &*fixed_filespec);
        let second = self.parse_included_program(cx, input);

        {
            let inc = self.host.includes().expect("checked above");
            inc.set_path(old_path);
            // Now the file name can be removed from the trail.
            inc.include_paths().pop();
        }

        Some(self.nf(|nf| nf.include_directive(cx, Some(first), Some(second), -1)))
    }

    /// `new Parser(cx, in, fixed_filespec, encoding, create_doc_info,
    /// save_comment_nodes, block_kind_stack, true)` sharing
    /// `config_namespaces`, then `parseProgram()`.
    // java: Parser.java:4870 parseIncludeDirective() (the nested parser)
    fn parse_included_program(&mut self, cx: FileId, input: InputBuffer) -> NodeId {
        let opts = ParseOptions {
            block_kind_stack: Some(self.block_kind_stack.clone()),
            is_include: true,
            ..self.opts.clone()
        };
        let style = self.opts.style;
        let config_namespaces = std::mem::take(&mut self.config_namespaces);

        // `cx.getNodeFactory()` in the nested Parser's `init`.
        self.ast.nf.set_context(cx);
        let (program, config_namespaces, input) = {
            let mut host = IncludedFileHost {
                inner: &mut *self.host,
                file: cx,
                style,
            };
            let mut p = Parser::new(
                &mut *self.ast,
                &mut *self.atoms,
                self.env,
                &mut host,
                input,
                opts,
            );
            p.config_namespaces = config_namespaces;
            let program = p.parse_program();
            let config_namespaces = std::mem::take(&mut p.config_namespaces);
            (program, config_namespaces, p.into_input())
        };
        self.config_namespaces = config_namespaces;
        self.ast.nf.set_context(self.file);

        if let Some(inc) = self.host.includes() {
            inc.set_input(cx, input);
        }
        program
    }

    /// `checkAttribute(node)`: reports attributes that are invalid where
    /// they appear, and says whether `node` is an attribute keyword.
    // java: Parser.java:4913 checkAttribute(Node)
    pub(crate) fn check_attribute(&mut self, node: NodeId) -> bool {
        use TokenKind as T;
        let token_id = *self
            .block_kind_stack
            .last()
            .expect("asc: empty block_kind_stack");
        let has = |p: &mut Self, name: &str| {
            let a = p.atoms.intern(name);
            query::has_attribute(p.ast, node, a)
        };
        let pos = query::pos(self.ast, node) as i32;

        if token_id != T::Error && token_id != T::Class && token_id != T::Interface {
            if has(self, "private") {
                self.ctx_error(pos, ErrorCode::InvalidPrivate, &[]);
            } else if has(self, "protected") {
                self.ctx_error(pos, ErrorCode::InvalidProtected, &[]);
            } else if has(self, "static") {
                self.ctx_error(pos, ErrorCode::InvalidStatic, &[]);
            } else if token_id != T::Package && token_id != T::Empty && has(self, "internal") {
                self.ctx_error(pos, ErrorCode::InvalidInternal, &[]);
            } else if token_id != T::Package && has(self, "public") {
                self.ctx_error(pos, ErrorCode::InvalidPublic, &[]);
            }
        }

        if has(self, "prototype") {
            self.ctx_error(pos, ErrorCode::PrototypeIsAnInvalidAttribute, &[]);
        }

        [
            "static",
            "public",
            "private",
            "protected",
            "internal",
            "native",
            "final",
            "override",
            "prototype",
        ]
        .iter()
        .any(|name| has(self, name))
    }

    /// `which_attribute(t)`: the attribute named in the "expecting an
    /// annotatable directive" message ("empirically derived, fragile code").
    // java: Parser.java:4957 which_attribute(Node)
    fn which_attribute(&mut self, t: NodeId) -> String {
        if query::is_list(self.ast, t) {
            let t1 = self.ast.get::<crate::ast::List>(t).items[0];
            if let Some(t1) = t1.filter(|&t1| query::is_member_expression(self.ast, t1)) {
                let selector = self.ast.get::<crate::ast::MemberExpression>(t1).selector;
                if let Some(t2) = query::get_identifier(self.ast, selector) {
                    let s = query::to_identifier_string(self.ast, self.atoms, t2);
                    return self.atoms.str(s).to_owned();
                }
            }
        }

        for name in [
            "static",
            "public",
            "private",
            "protected",
            "internal",
            "native",
            "final",
            "override",
            "prototype",
        ] {
            let a = self.atoms.intern(name);
            if query::has_attribute(self.ast, t, a) {
                return name.to_owned();
            }
        }
        "<unknown>".to_owned()
    }

    /// ```text
    /// AttributeList
    ///     attribute*
    /// attribute
    ///     id | 'private' | 'protected' ('::' id)? | 'public' ('::' id)?
    ///     '[' arrayliteral ']' | 'false' | 'true'
    /// ```
    // java: Parser.java:5005 parseAttributeList()
    pub fn parse_attribute_list(&mut self) -> Option<NodeId> {
        use TokenKind as T;
        let mut result = None;

        loop {
            let lt = self.lookahead();
            let pos = self.pos();

            let t = match lt {
                T::True => {
                    self.shift();
                    self.nf(|nf| nf.literal_boolean(true, pos))
                }
                T::False => {
                    self.shift();
                    self.nf(|nf| nf.literal_boolean(false, pos))
                }
                T::Private | T::Protected | T::Public => {
                    self.shift();
                    let name = self.intern(match lt {
                        T::Private => "private",
                        T::Protected => "protected",
                        _ => "public",
                    });
                    let mut t = self.nf(|nf| nf.identifier_interned(name, false, pos));
                    if self.lookahead() == T::DoubleColon {
                        self.shift();
                        let ident = self.parse_identifier_string();
                        let pos = self.pos();
                        t = self.nf(|nf| nf.qualified_identifier(Some(t), ident, pos));
                    }
                    t
                }
                T::LeftBracket => self.parse_array_literal(),
                T::Identifier => self.parse_simple_type_identifier(),
                _ => break,
            };

            self.check_attribute(t);
            result = Some(self.nf(|nf| nf.attribute_list(t, result, -1)));
        }
        result
    }

    /// ```text
    /// ImportDirective
    ///     'import' PackageName
    ///     'import' Identifier '=' PackageName
    /// ```
    // java: Parser.java:5095 parseImportDirective(AttributeListNode)
    pub fn parse_import_directive(&mut self, first: Option<NodeId>) -> NodeId {
        let stmt_pos = self.pos();

        self.shift(); // match(IMPORT_TOKEN)
        let second = self.parse_package_name(true);
        let mut third = None;
        if self.lookahead() == TokenKind::Assign {
            // QUIRK: the '=' is not consumed, so the alias form re-parses
            // from '=' (Java: "ISSUE: second should be a simple identifier").
            third = Some(self.parse_package_name(true));
        }

        let file = self.file;
        self.nf(|nf| nf.import_directive(first, Some(second), third, stmt_pos, file))
    }

    /// `generateAs3UseDirective(ctx)`: `use namespace AS3`, with the
    /// identifier's reference bound to the AS3 namespace (created on first
    /// use, during parsing, as in Java).
    // java: Parser.java:6200 generateAs3UseDirective(Context)
    pub fn generate_as3_use_directive(&mut self) -> NodeId {
        let as3 = self.intern("AS3");
        self.nf(|nf| {
            let ident = nf.identifier_interned(as3, false, -1);
            let r = nf.host.as3_reference(as3);
            nf.ast.get_mut::<Identifier>(ident).r#ref = Some(r);
            let get = nf.get_expression_from_ident(ident, -1);
            let member = nf.member_expression(None, get, -1);
            nf.use_directive(None, Some(member), -1)
        })
    }

    /// `use namespace <name>` for a `-use` namespace (`ctx.statics.use_namespaces`).
    // java: Parser.java:6268 parsePackageDefinition() (useDirective(null, memberExpression(…identifier(u)…)))
    pub(crate) fn generate_use_directive(&mut self, name: Atom) -> NodeId {
        self.nf(|nf| {
            let ident = nf.identifier(name, -1);
            let get = nf.get_expression_from_ident(ident, -1);
            let member = nf.member_expression(None, get, -1);
            nf.use_directive(None, Some(member), -1)
        })
    }

    /// `import __AS3__.vec.Vector;` (inserted with `es4_vectors`).
    // java: Parser.java:6279 parsePackageDefinition() (the es4_vectors import)
    pub(crate) fn generate_vector_import(&mut self) -> NodeId {
        let names = [
            self.intern("__AS3__"),
            self.intern("vec"),
            self.intern("Vector"),
        ];
        let file = self.file;
        self.nf(|nf| {
            let mut pin = None;
            for name in names {
                let ident = nf.identifier_interned(name, false, -1);
                pin = Some(nf.package_identifiers(pin, ident, true, -1));
            }
            let name = nf.package_name_from_ids(pin.expect("three identifiers"), -1);
            nf.import_directive(None, Some(name), None, -1, file)
        })
    }

    /// `parseConfigValues()`: parses the `-define` values
    /// (`ctx.getConfigVarCode()`, [`ParseOptions::config_var_code`]) as
    /// directives with a scanner of their own whose nodes get no position.
    // java: Parser.java:6332 parseConfigValues()
    pub fn parse_config_values(&mut self) -> Option<NodeId> {
        let code = self.opts.config_var_code.clone()?;

        let mut input = InputBuffer::new(&code, "");
        // Don't give positions to generated nodes: they have no source.
        input.report_pos = false;
        let scanner = Scanner::new(
            input,
            ScannerOptions {
                save_comments: true,
                es4_numerics: self.env.es4_numerics,
                style: self.opts.style,
                file: Some(self.file),
            },
        );
        let orig = std::mem::replace(&mut self.scanner, scanner);
        let orig_next_token = self.next_token;

        let configs = self.parse_directives(None, None);

        self.scanner = orig;
        self.next_token = orig_next_token;
        configs
    }

    /// ```text
    /// Program
    ///     Directives
    ///     PackageDefinition
    /// ```
    ///
    /// The whole file: packages (with their metadata) first, then the other
    /// directives, then the synthetic `use namespace AS3`, `-use`
    /// namespaces, `import __AS3__.vec.Vector`, `-define` values and the
    /// `CONFIG` namespace, as Java inserts them.
    // java: Parser.java:6410 parseProgram()
    pub fn parse_program(&mut self) -> NodeId {
        use TokenKind as T;
        let mut first = None;
        let mut second = None;
        let mut configs = None;

        if !self.parsing_include {
            let mut set = LookupSet::default();
            set.insert(self.intern(CONFIG));
            self.config_namespaces.push(set);
            configs = self.parse_config_values();
        }

        while matches!(self.lookahead(), T::Package | T::DocComment) {
            let mut meta = None;
            if matches!(
                self.lookahead(),
                T::DocComment | T::LeftBracket | T::XmlLiteral
            ) {
                meta = self.parse_meta_data();
                second = Some(self.nf(|nf| nf.statement_list(second, meta, -1)));
            }

            if self.lookahead() == T::Package {
                let pkgdef = self.parse_package_definition();
                first = Some(self.nf(|nf| nf.statement_list(first, pkgdef, -1)));
                if let Some(meta) = meta {
                    // Java: NPE when the package is null (nested package).
                    let pkgdef = pkgdef.expect("asc: NPE: metadata on an erroneous package");
                    self.ast.get_mut::<crate::ast::MetaData>(meta).def = Some(pkgdef);
                    query::add_meta_data_node(self.ast, pkgdef, meta);
                }

                // Merge the package statements with the existing statements.
                // The package is null after an erroneously nested package
                // (the error was reported).
                if let Some(pkgdef) = pkgdef {
                    let stmts = self
                        .ast
                        .get::<crate::ast::PackageDefinition>(pkgdef)
                        .statements;
                    second = Some(self.nf(|nf| nf.statement_list_concat(second, stmts)));
                }
            }
        }
        let _ = first;

        second = self.parse_directives(None, second);

        // Not for includes: that would break metadata parsing.
        if self.dialect(10)
            && !self.parsing_include
            && let Some(second) = second
        {
            let udn = self.generate_as3_use_directive();
            self.ast
                .get_mut::<StatementList>(second)
                .items
                .insert(0, Some(udn));
        }

        if !self.opts.use_namespaces.is_empty()
            && !self.parsing_include
            && let Some(second) = second
        {
            for name in self.opts.use_namespaces.clone() {
                let udn2 = self.generate_use_directive(name);
                self.ast
                    .get_mut::<StatementList>(second)
                    .items
                    .insert(0, Some(udn2));
            }
        }

        if self.opts.es4_vectors
            && !self.parsing_include
            && let Some(second) = second
        {
            let idn = self.generate_vector_import();
            self.ast
                .get_mut::<StatementList>(second)
                .items
                .insert(0, Some(idn));
        }

        let file = self.file;
        let pos = self.pos();
        let result = self.nf(|nf| nf.program(file, second, pos));
        self.match_token(T::Eos);

        // `clearUnusedBuffers()`: nothing to free; script-assist comment
        // copying does not apply to asc.

        if !self.parsing_include {
            // Add the tool-chain values.
            let stmts = self
                .ast
                .get::<Program>(result)
                .statements
                .expect("asc: program without statements");
            if let Some(configs) = configs {
                let items = self.ast.get::<StatementList>(configs).items.clone();
                self.ast
                    .get_mut::<StatementList>(stmts)
                    .items
                    .splice(0..0, items);
            }
            // The default CONFIG namespace.
            let config = self.intern(CONFIG);
            let configdef = self.nf(|nf| {
                let ident = nf.identifier_interned(config, false, -1);
                nf.config_namespace_definition(None, ident, -1)
            });
            self.ast
                .get_mut::<StatementList>(stmts)
                .items
                .insert(0, Some(configdef));
            self.config_namespaces.pop();
        }

        result
    }
}

/// `new File(path).getAbsolutePath()`.
// java: n/a — java.io.File.getAbsolutePath
fn absolute_path(path: &str) -> String {
    std::path::absolute(path)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| path.to_owned())
}
