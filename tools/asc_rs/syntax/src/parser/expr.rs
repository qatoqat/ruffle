// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Expressions: `Parser.java:695–3260` and `parseTypeExpressionList`
//! (:6051) (owner: C1). XML literals are in `xml.rs`.
//!
//! Zone I, bound by the AST contract: every grammar function builds the
//! nodes Java builds, through the same NodeFactory calls, in the same order
//! and with the same positions. Positions need care because Java evaluates
//! call arguments left to right: in
//! `nodeFactory.unaryExpression(op, parseUnaryExpression(), scanner.input.positionOfMark())`
//! the mark is read *after* the operand was parsed, while `pos` locals are
//! read before. The ports keep each order. The short NodeFactory overloads
//! pass `pos = -1` (`literalString(String)` passes 0).
//!
//! # Java `null` results
//!
//! Java's expression functions return `null` only after reporting an error
//! (`parsePrimaryExpressionOrExpressionQualifiedIdentifier` on `(a,b)::x`,
//! `parsePostfixIncrement` without `++`/`--`). Those two return an
//! `ErrorNode` here instead (marked `DIVERGENCE`): the AST of a file with
//! errors is never compiled, and Java goes on to NPE on several of the paths
//! a `null` takes. Every other expression function returns a node in Java
//! too, so they return [`NodeId`].
//!
//! Every fn carries its `// java:` tag for traceability (not lint-enforced
//! in a Zone I file).

use super::{Mode, ParseError, Parser};
use crate::ast::{
    ArgumentList, Atom, GetExpression, Identifier, NodeKind, NodeTag, QualifiedIdentifier, SelMode,
    Selector, query,
};
use crate::diag::ErrorCode;
use crate::features::{
    HAS_ATTRIBUTEIDENTIFIERS, HAS_DESCENDOPERATORS, HAS_EXPRESSIONQUALIFIEDIDS,
    HAS_LOGICALASSIGNMENT, HAS_NONIDENTFIELDNAMES, HAS_QUALIFIEDIDENTIFIERS,
    HAS_REGULAREXPRESSIONS, HAS_WILDCARDSELECTOR, HAS_XMLLITERALS,
};
use crate::idx::NodeId;
use crate::token::TokenKind;

/// `Parser.PUBLIC` … (`"…".intern()` constants).
pub(crate) mod names {
    pub const PUBLIC: &str = "public";
    pub const PRIVATE: &str = "private";
    pub const PROTECTED: &str = "protected";
    pub const ASTERISK: &str = "*";
    pub const DEFAULT: &str = "default";
    pub const GET: &str = "get";
    pub const SET: &str = "set";
    pub const NAMESPACE: &str = "namespace";
    pub const VECTOR: &str = "Vector";
}

impl Parser<'_> {
    /// `node.pos()`.
    pub(crate) fn node_pos(&self, id: NodeId) -> i32 {
        query::pos(self.ast, id) as i32
    }

    /// `scanner.getCurrentStringTokenText(is_single_quoted)`: the enclosed
    /// text, interned, and whether it was single-quoted.
    pub(crate) fn current_string_token(&mut self) -> (Atom, bool) {
        let text = self.scanner.get_current_string_token_text();
        self.flush_scanner_diagnostics();
        match text {
            Some((t, single)) => (self.atoms.intern_wtf8(&t), single),
            // Java throws (ICE) on a non-string token; the scanner reported it.
            None => (Atom::EMPTY, false),
        }
    }

    /// `nodeFactory.memberExpression(base, nodeFactory.getExpression(ident))`
    /// (the `IdentifierNode` overload of `getExpression`).
    fn member_of_ident(&mut self, base: Option<NodeId>, ident: NodeId) -> NodeId {
        self.nf(|nf| {
            let get = nf.get_expression_from_ident(ident, -1);
            nf.member_expression(base, get, -1)
        })
    }

    /// `nodeFactory.error(pos, code)`.
    pub(crate) fn error_node(&mut self, pos: i32, code: ErrorCode) -> NodeId {
        self.nf(|nf| nf.error(pos, code.code() as i32, Atom::EMPTY))
    }

    // -----------------------------------------------------------------------
    // Identifiers

    /// `Identifier: 'get' | 'set' | 'namespace' | identifier`.
    // java: Parser.java:695 parseIdentifier()
    pub fn parse_identifier(&mut self) -> NodeId {
        let name = self.parse_identifier_string();
        let pos = self.pos();
        self.nf(|nf| nf.identifier_interned(name, false, pos))
    }

    // java: Parser.java:713 parseIdentifierString()
    pub fn parse_identifier_string(&mut self) -> Atom {
        use TokenKind as T;
        match self.lookahead() {
            T::Get => {
                self.shift();
                self.intern(names::GET)
            }
            T::Set => {
                self.shift();
                self.intern(names::SET)
            }
            T::Namespace => {
                self.shift();
                self.intern(names::NAMESPACE)
            }
            T::Identifier => {
                self.shift();
                self.current_token_atom()
            }
            _ => {
                if self.match_token(T::Identifier) == T::Identifier {
                    self.current_token_atom()
                } else {
                    self.intern("expected identifer")
                }
            }
        }
    }

    /// `PropertyIdentifier: 'default' | 'get' | 'set' | 'namespace' |
    /// identifier | '*'`.
    // java: Parser.java:769 parsePropertyIdentifier()
    pub fn parse_property_identifier(&mut self) -> NodeId {
        let pos = self.pos();
        let name = self.parse_property_identifier_string();
        self.nf(|nf| nf.identifier_interned(name, false, pos))
    }

    // java: Parser.java:788 parsePropertyIdentifierString()
    pub fn parse_property_identifier_string(&mut self) -> Atom {
        use TokenKind as T;
        let lt = self.lookahead();
        match lt {
            T::Default => {
                self.shift();
                self.intern(names::DEFAULT)
            }
            T::Get => {
                self.shift();
                self.intern(names::GET)
            }
            T::Set => {
                self.shift();
                self.intern(names::SET)
            }
            T::Namespace => {
                self.shift();
                self.intern(names::NAMESPACE)
            }
            T::Identifier => {
                self.shift();
                self.current_token_atom()
            }
            _ => {
                if HAS_WILDCARDSELECTOR && (lt == T::Mult || lt == T::MultAssign) {
                    if lt == T::Mult {
                        self.shift();
                    } else {
                        // For `*=`, rewrite it as `*` `=`.
                        self.change_lookahead(T::Assign);
                    }
                    self.intern(names::ASTERISK)
                } else if self.match_token(T::Identifier) == T::Identifier {
                    self.current_token_atom()
                } else {
                    self.intern("expected property identifier")
                }
            }
        }
    }

    /// `Qualifier: PropertyIdentifier | 'public' | 'private' | 'protected'`.
    // java: Parser.java:862 parseQualifier()
    pub fn parse_qualifier(&mut self) -> NodeId {
        use TokenKind as T;
        let name = match self.lookahead() {
            T::Public => names::PUBLIC,
            T::Private => names::PRIVATE,
            T::Protected => names::PROTECTED,
            _ => return self.parse_property_identifier(),
        };
        self.shift();
        let name = self.intern(name);
        let pos = self.pos();
        self.nf(|nf| nf.identifier_interned(name, false, pos))
    }

    /// ```text
    /// SimpleQualifiedIdentifier
    ///     '@' Brackets
    ///     '@'? Qualifier '::' Brackets
    ///     '@'? Qualifier '::' PropertyIdentifier
    ///     '@'? Qualifier
    /// ```
    // java: Parser.java:910 parseSimpleQualifiedIdentifier()
    pub fn parse_simple_qualified_identifier(&mut self) -> NodeId {
        use TokenKind as T;
        let mut is_attr = false;

        if HAS_ATTRIBUTEIDENTIFIERS && self.lookahead() == T::AtSign {
            self.shift();
            is_attr = true;
        }

        let result = if is_attr && self.lookahead() == T::LeftBracket {
            // @[ . expr]
            let men = self.parse_brackets(None);
            let expr = self.bracket_expr(men);
            let pos = self.node_pos(expr);
            self.nf(|nf| nf.qualified_expression(None, expr, pos))
        } else {
            let first = self.parse_qualifier();

            if HAS_QUALIFIEDIDENTIFIERS && self.lookahead() == T::DoubleColon {
                self.shift();
                let temp = self.member_of_ident(None, first);

                // Note that this also allows id::[expr] (the @ is not checked).
                if self.lookahead() == T::LeftBracket {
                    // @ns::[ . expr]
                    let men = self.parse_brackets(None);
                    let expr = self.bracket_expr(men);
                    let pos = self.node_pos(expr);
                    self.nf(|nf| nf.qualified_expression(Some(temp), expr, pos))
                } else {
                    let name = self.parse_property_identifier_string();
                    let pos = self.pos();
                    let qualid = self.nf(|nf| nf.qualified_identifier(Some(temp), name, pos));
                    let first_name = self.ast.get::<Identifier>(first).name;
                    let is_config = self
                        .config_namespaces
                        .last()
                        .expect("asc: config_namespaces is empty")
                        .contains(&first_name);
                    if is_config {
                        self.ast
                            .get_mut::<QualifiedIdentifier>(qualid)
                            .is_config_name = true;
                    }
                    self.ast.get_mut::<Identifier>(qualid).auth_orig_type_token =
                        Some(T::DoubleColon);
                    qualid
                }
            } else {
                first
            }
        };

        self.set_attr(result, is_attr);
        result
    }

    /// `men.selector.expr` of the member expression `parseBrackets` built
    /// (Java: `((GetExpressionNode) men.selector).expr`, then `.pos()`).
    fn bracket_expr(&self, men: NodeId) -> NodeId {
        let selector = self.ast.get::<crate::ast::MemberExpression>(men).selector;
        self.ast
            .get::<GetExpression>(selector)
            .sel
            .expr
            .expect("asc: NPE in parseSimpleQualifiedIdentifier (empty brackets)")
    }

    /// `IdentifierNode.setAttr(boolean)`.
    // java: IdentifierNode.java:122 setAttr(boolean)
    fn set_attr(&mut self, ident: NodeId, is_attr: bool) {
        self.ast[ident]
            .flags
            .set(crate::ast::NodeFlags::IS_ATTR, is_attr);
    }

    /// `ExpressionQualifiedIdentifier: '@'? ParenExpression '::'
    /// PropertyIdentifier`.
    // java: Parser.java:981 parseExpressionQualifiedIdentifier()
    pub fn parse_expression_qualified_identifier(&mut self) -> NodeId {
        let mut is_attr = false;
        if HAS_ATTRIBUTEIDENTIFIERS && self.lookahead() == TokenKind::AtSign {
            self.shift();
            is_attr = true;
        }

        let first = self.parse_paren_expression();
        self.match_token(TokenKind::DoubleColon);
        let name = self.parse_property_identifier_string();
        let pos = self.pos();
        let result = self.nf(|nf| nf.qualified_identifier(Some(first), name, pos));
        self.set_attr(result, is_attr);
        result
    }

    /// `QualifiedIdentifier: ExpressionQualifiedIdentifier |
    /// SimpleQualifiedIdentifier`.
    // java: Parser.java:1016 parseQualifiedIdentifier()
    pub fn parse_qualified_identifier(&mut self) -> NodeId {
        if HAS_EXPRESSIONQUALIFIEDIDS && self.lookahead() == TokenKind::LeftParen {
            self.parse_expression_qualified_identifier()
        } else {
            self.parse_simple_qualified_identifier()
        }
    }

    // -----------------------------------------------------------------------
    // Primary expressions

    /// PrimaryExpression.
    // java: Parser.java:1039 parsePrimaryExpression()
    pub fn parse_primary_expression(&mut self) -> NodeId {
        use TokenKind as T;
        let lt = self.lookahead();
        let pos = self.pos();

        match lt {
            T::Null => {
                self.shift();
                self.nf(|nf| nf.literal_null(pos))
            }
            T::True | T::False => {
                self.shift();
                self.nf(|nf| nf.literal_boolean(lt == T::True, pos))
            }
            T::Private | T::Public | T::Protected => {
                self.shift();
                let name = self.intern(match lt {
                    T::Private => names::PRIVATE,
                    T::Public => names::PUBLIC,
                    _ => names::PROTECTED,
                });
                self.nf(|nf| nf.identifier_interned(name, false, pos))
            }
            T::NumberLiteral => {
                self.shift();
                let text = self.current_token_atom();
                self.nf(|nf| nf.literal_number(text, pos))
            }
            T::StringLiteral => {
                self.shift();
                let (text, single) = self.current_string_token();
                self.nf(|nf| nf.literal_string_quoted(text, pos, single))
            }
            T::This => {
                self.shift();
                self.nf(|nf| nf.this_expression(pos))
            }
            T::LeftParen => self.parse_paren_expression_list(),
            T::LeftBracket => self.parse_array_literal(),
            T::LeftBrace => self.parse_object_literal(),
            T::Function => {
                self.shift();
                let first = if self.lookahead() == T::Identifier {
                    Some(self.parse_identifier())
                } else {
                    None
                };
                self.parse_function_common(first)
            }
            T::Package => {
                let result = if self.within_package {
                    self.error(ErrorCode::NestedPackage);
                    self.error_node(pos, ErrorCode::NestedPackage)
                } else {
                    let found = self.current_token_text_or_type_text(self.next_token);
                    self.error_args(
                        ParseError::Syntax,
                        ErrorCode::ParserExpectedPrimaryExprBefore,
                        &found,
                        "",
                    );
                    self.error_node(pos, ErrorCode::ParserExpectedPrimaryExprBefore)
                };
                self.skip_error(T::LeftBrace);
                self.skip_error(T::RightBrace);
                result
            }
            T::Catch | T::Finally | T::Else => {
                let found = self.current_token_text_or_type_text(self.next_token);
                self.error_args(
                    ParseError::Syntax,
                    ErrorCode::ParserExpectedPrimaryExprBefore,
                    &found,
                    "",
                );
                self.skip_error(T::LeftBrace);
                self.skip_error(T::RightBrace);
                let pos = self.pos();
                self.error_node(pos, ErrorCode::ParserExpectedPrimaryExprBefore)
            }
            T::XmlMarkup | T::LessThan => {
                if HAS_XMLLITERALS {
                    self.parse_xml_literal()
                } else {
                    self.parse_typename()
                }
            }
            T::RegexpLiteral => {
                if HAS_REGULAREXPRESSIONS {
                    self.shift();
                    let text = self.current_token_atom();
                    self.nf(|nf| nf.literal_reg_exp(text, pos))
                } else {
                    self.parse_typename()
                }
            }
            _ => self.parse_typename(),
        }
    }

    /// `ParenExpression: '(' AssignmentExpression ')'`.
    // java: Parser.java:1551 parseParenExpression()
    pub fn parse_paren_expression(&mut self) -> NodeId {
        self.match_token(TokenKind::LeftParen);
        let mark = self.pos();
        let result = self.parse_assignment_expression(Mode::AllowIn);
        query::set_position(self.ast, result, mark);
        self.match_token(TokenKind::RightParen);
        result
    }

    /// `ParenExpressionList: '(' ExpressionList ')'`.
    // java: Parser.java:1579 parseParenExpressionList()
    pub fn parse_paren_expression_list(&mut self) -> NodeId {
        self.match_token(TokenKind::LeftParen);
        let result = self.parse_expression_list(Mode::AllowIn);
        self.match_token(TokenKind::RightParen);
        result
    }

    /// ```text
    /// PrimaryExpressionOrExpressionQualifiedIdentifier
    ///     ParenExpressionList ('::' Identifier)?
    ///     PrimaryExpression
    /// ```
    // java: Parser.java:1604 parsePrimaryExpressionOrExpressionQualifiedIdentifier()
    pub fn parse_primary_expression_or_expression_qualified_identifier(&mut self) -> NodeId {
        if self.lookahead() != TokenKind::LeftParen {
            return self.parse_primary_expression();
        }

        let first = self.parse_paren_expression_list();
        let mut result = first;

        if HAS_EXPRESSIONQUALIFIEDIDS && self.lookahead() == TokenKind::DoubleColon {
            self.shift();
            let items = &self.ast.get::<crate::ast::List>(first).items;
            if items.len() != 1 {
                self.error(ErrorCode::ParserExpectingASingleExpressionWithinParenthesis);
                // DIVERGENCE: Java returns `null` here (see the module docs).
                let pos = self.pos();
                result = self.error_node(
                    pos,
                    ErrorCode::ParserExpectingASingleExpressionWithinParenthesis,
                );
                self.skip_error_kind(ParseError::Expression);
            } else {
                let last = items[0];
                let name = self.parse_identifier_string();
                let pos = self.pos();
                result = self.nf(|nf| {
                    let q = nf.qualified_identifier(last, name, pos);
                    let get = nf.get_expression(q, -1);
                    nf.member_expression(None, get, -1)
                });
            }
        }
        result
    }

    /// ```text
    /// FunctionCommon
    ///     (ConstructorSignature | FunctionSignature) (Block | Semicolon)
    /// ```
    ///
    /// In a class, with `es4_nullability`, a function named after the class
    /// is a constructor.
    // java: Parser.java:1655 parseFunctionCommon(IdentifierNode)
    pub fn parse_function_common(&mut self, first: Option<NodeId>) -> NodeId {
        // For nested functions.
        let saved_has_arguments = self.ast.nf.has_arguments;
        let saved_has_rest = self.ast.nf.has_rest;
        let saved_has_dxns = self.ast.nf.has_dxns;

        // Set by Identifier/RestParameterNode, captured by FunctionCommon.
        self.ast.nf.has_arguments = false;
        self.ast.nf.has_rest = false;
        self.ast.nf.has_dxns = false;

        let is_ctor = self.opts.es4_nullability
            && self.block_kind_stack.last() == Some(&TokenKind::Class)
            && first.is_some_and(|f| {
                Some(self.ast.get::<Identifier>(f).name) == self.current_class_name
            });

        self.block_kind_stack.push(TokenKind::Function);

        let second = if is_ctor {
            self.parse_constructor_signature()
        } else {
            self.parse_function_signature()
        };

        let saved_dxns = self.ast.nf.dxns;

        let mut third = None;
        if self.lookahead() == TokenKind::LeftBrace {
            third = self.parse_block(None);
            // `!AVMPLUS` (append a return) is dead: AVMPLUS is true.
            if third.is_none() {
                // Function had an empty body. Create an empty list for { }.
                third = Some(self.nf(|nf| nf.statement_list_concat(None, None)));
            }
        } else {
            self.match_semicolon(Mode::AbbrevFunction);
        }

        // Appends a default return at the position of the } (in
        // nodeFactory.functionCommon).
        let pos = match first {
            Some(f) => self.node_pos(f),
            None => self.node_pos(second),
        };
        let file = self.file;
        let mark = self.pos();
        let result =
            self.nf(|nf| nf.function_common(file, first, Some(second), third, pos, Some(mark)));
        let default_dxns = if self.ast.nf.has_dxns {
            None
        } else {
            saved_dxns
        };
        self.ast
            .get_mut::<crate::ast::FunctionCommon>(result)
            .default_dxns = default_dxns;

        self.ast.nf.has_arguments = saved_has_arguments;
        self.ast.nf.has_rest = saved_has_rest;
        self.ast.nf.has_dxns = saved_has_dxns;

        self.block_kind_stack.pop();
        result
    }

    /// `ObjectLiteral: '{' LiteralField,* '}'`.
    // java: Parser.java:1734 parseObjectLiteral()
    pub fn parse_object_literal(&mut self) -> NodeId {
        let mut first = None;
        let pos = self.pos();

        self.match_token(TokenKind::LeftBrace);

        if self.lookahead() == TokenKind::RightBrace {
            self.shift();
        } else {
            loop {
                let t = self.parse_literal_field();
                first = Some(self.nf(|nf| nf.argument_list(first, Some(t), -1)));
                if self.lookahead() != TokenKind::Comma {
                    break;
                }
                self.shift();
            }
            self.match_token(TokenKind::RightBrace);
        }

        self.nf(|nf| nf.literal_object(first, pos))
    }

    /// `LiteralField: FieldOrConfigName (FieldOrConfigName)? ':'
    /// AssignmentExpression` (the second name follows a config name:
    /// `{ CONFIG::Debug y: val }`).
    // java: Parser.java:1786 parseLiteralField()
    pub fn parse_literal_field(&mut self) -> NodeId {
        let mut l = None;
        let mut first = self.parse_field_or_config_name();
        if query::is_configuration_name(self.ast, first) && self.lookahead() != TokenKind::Colon {
            // A configuration name: parse the actual name.
            l = Some(self.nf(|nf| nf.list(None, Some(first), -1)));
            first = self.parse_field_or_config_name();
        }
        self.match_token(TokenKind::Colon);

        let second = self.parse_assignment_expression(Mode::AllowIn);
        let mut result = self.nf(|nf| nf.literal_field(Some(first), Some(second), -1));

        if let Some(l) = l {
            result = self.nf(|nf| nf.list(Some(l), Some(result), -1));
        }
        result
    }

    /// `FieldOrConfigName: string | number | ParenExpression | Identifier
    /// ('::' Identifier)?`.
    // java: Parser.java:1834 parseFieldOrConfigName()
    pub fn parse_field_or_config_name(&mut self) -> NodeId {
        use TokenKind as T;
        let lt = self.lookahead();

        if HAS_NONIDENTFIELDNAMES && lt == T::StringLiteral {
            self.shift();
            let (text, single) = self.current_string_token();
            let pos = self.pos();
            self.nf(|nf| nf.literal_string_quoted(text, pos, single))
        } else if HAS_NONIDENTFIELDNAMES && lt == T::NumberLiteral {
            self.shift();
            let text = self.current_token_atom();
            let pos = self.pos();
            self.nf(|nf| nf.literal_number(text, pos))
        } else if HAS_NONIDENTFIELDNAMES && lt == T::LeftParen {
            self.parse_paren_expression()
        } else {
            let ident = self.parse_identifier();
            let name = self.ast.get::<Identifier>(ident).name;
            let is_config = self
                .config_namespaces
                .last()
                .expect("asc: config_namespaces is empty")
                .contains(&name);
            if is_config && self.lookahead() == T::DoubleColon {
                self.shift();
                let name = self.parse_identifier_string();
                let pos = self.pos();
                let qualid = self.nf(|nf| nf.qualified_identifier(Some(ident), name, pos));
                self.ast
                    .get_mut::<QualifiedIdentifier>(qualid)
                    .is_config_name = true;
                qualid
            } else {
                ident
            }
        }
    }

    /// `ArrayLiteral: '[' ElementList? ']'`.
    // java: Parser.java:1891 parseArrayLiteral()
    pub fn parse_array_literal(&mut self) -> NodeId {
        let mut initializer_list = None;
        let pos = self.pos();

        self.match_token(TokenKind::LeftBracket);
        if self.lookahead() != TokenKind::RightBracket {
            initializer_list = self.parse_element_list(true);
        }
        let result = self.nf(|nf| nf.literal_array(initializer_list, pos));
        self.match_token(TokenKind::RightBracket);
        result
    }

    /// `VectorLiteral: '<' TypeExpressionList '>' '[' ElementList ']'`.
    // java: Parser.java:1923 parseVectorLiteral()
    pub fn parse_vector_literal(&mut self) -> NodeId {
        let mut initializer_list = None;
        let pos = self.pos();

        self.match_token(TokenKind::LessThan);
        let type_list = self.parse_type_expression_list();
        let vector = self.intern(names::VECTOR);
        let vector_type = self.nf(|nf| {
            let id = nf.identifier_interned(vector, false, pos);
            nf.apply_type_expr(id, type_list, pos)
        });
        self.match_token(TokenKind::GreaterThan);

        self.match_token(TokenKind::LeftBracket);
        if self.lookahead() != TokenKind::RightBracket {
            initializer_list = self.parse_element_list(false);
        }
        self.match_token(TokenKind::RightBracket);

        self.nf(|nf| nf.literal_vector(Some(vector_type), initializer_list, pos))
    }

    /// `ElementList: LiteralElement,*`.
    // java: Parser.java:1960 parseElementList(boolean)
    pub fn parse_element_list(&mut self, allow_empty: bool) -> Option<NodeId> {
        let mut result = None;
        loop {
            if let Some(t) = self.parse_literal_element(allow_empty) {
                result = Some(self.nf(|nf| nf.argument_list(result, Some(t), -1)));
            }
            if self.lookahead() != TokenKind::Comma {
                break;
            }
            self.shift();
        }
        result
    }

    /// `LiteralElement: AssignmentExpression (AssignmentExpression)? |
    /// empty` (the second expression follows a config name:
    /// `[…, CONFIG::Debug 4, …]`).
    // java: Parser.java:1998 parseLiteralElement(boolean)
    pub fn parse_literal_element(&mut self, allow_empty: bool) -> Option<NodeId> {
        let lt = self.lookahead();

        if lt == TokenKind::Comma && allow_empty {
            let pos = self.pos();
            Some(self.nf(|nf| nf.empty_element(pos)))
        } else if lt == TokenKind::RightBracket {
            None
        } else {
            let first = self.parse_assignment_expression(Mode::AllowIn);
            let lt = self.lookahead();
            if query::is_configuration_name(self.ast, first)
                && lt != TokenKind::Comma
                && lt != TokenKind::RightBracket
            {
                let list = self.nf(|nf| nf.list(None, Some(first), -1));
                let second = self.parse_assignment_expression(Mode::AllowIn);
                Some(self.nf(|nf| nf.list(Some(list), Some(second), -1)))
            } else {
                Some(first)
            }
        }
    }

    /// `SuperExpression: 'super' ParenExpression?`.
    // java: Parser.java:2047 parseSuperExpression()
    pub fn parse_super_expression(&mut self) -> NodeId {
        let pos = self.pos();
        self.shift(); // match(SUPER_TOKEN)
        let mut first = None;
        if self.lookahead() == TokenKind::LeftParen {
            first = Some(self.parse_paren_expression());
        }
        self.nf(|nf| nf.super_expression(first, pos))
    }

    // -----------------------------------------------------------------------
    // Operators

    /// `precedence(token, mode)`: `in` has no precedence in `noIn` mode
    /// (`for (<decl|expr> in …`).
    // java: Parser.java:2084 precedence(int,int)
    fn precedence(token: TokenKind, mode: Mode) -> i32 {
        if token == TokenKind::In && mode == Mode::NoIn {
            return 0;
        }
        super::binary_precedence(token)
    }

    /// `BinaryExpression: UnaryExpression (%prec(op) BinaryExpression)?`:
    /// an operator precedence parser (precedence climbing).
    // java: Parser.java:2096 parseBinaryExpression(int,int)
    pub fn parse_binary_expression(&mut self, mode: Mode, prec: i32) -> NodeId {
        let mut result = self.parse_unary_expression();

        let mut op = self.lookahead();
        let mut p1 = Self::precedence(op, mode);
        let mut p2 = p1;
        while p1 >= prec {
            while p2 == p1 {
                self.shift();
                let t = self.parse_binary_expression(mode, p1 + 1);
                result = self.nf(|nf| nf.binary_expression(op, result, t, -1));
                op = self.lookahead();
                p2 = Self::precedence(op, mode);
            }
            p1 -= 1;
        }
        result
    }

    /// PostfixExpression.
    // java: Parser.java:2132 parsePostfixExpression()
    pub fn parse_postfix_expression(&mut self) -> NodeId {
        use TokenKind as T;
        let lt = self.lookahead();

        let first = match lt {
            T::Public
            | T::Private
            | T::Protected
            | T::Default
            | T::Get
            | T::Set
            | T::Identifier
            | T::Namespace
            | T::Mult
            | T::AtSign => {
                let mut first = self.parse_attribute_expression();
                let lt = self.lookahead();
                if (lt == T::PlusPlus || lt == T::MinusMinus)
                    && !self.lookahead_semicolon(Mode::Full)
                {
                    first = self.parse_postfix_increment(first);
                }
                first
            }
            T::Null
            | T::True
            | T::False
            | T::NumberLiteral
            | T::StringLiteral
            | T::This
            | T::RegexpLiteral
            | T::LeftParen
            | T::LeftBracket
            | T::LeftBrace
            | T::Function => self.parse_primary_expression_or_expression_qualified_identifier(),
            T::Super => self.parse_super_expression(),
            T::New => {
                let mut first = self.parse_short_new_expression();

                // A LiteralVectorNode shares some syntax with a new call,
                // but it is its own constructor.
                if self.ast.tag(first) != NodeTag::LiteralVector {
                    if self.lookahead() == T::LeftParen {
                        first = self.parse_arguments(first);
                    } else {
                        first = self.nf(|nf| nf.call_expression(first, None, -1));
                    }

                    // Translates call to new.
                    first = self.nf(|nf| nf.new_expression(first, -1));
                    if !self.lookahead_semicolon(Mode::Full)
                        && (self.lookahead() == T::PlusPlus || self.lookahead() == T::MinusMinus)
                    {
                        first = self.parse_postfix_increment(first);
                    }
                }
                first
            }
            _ => {
                let mut first = self.parse_full_new_subexpression();
                if self.lookahead() == T::LeftParen {
                    first = self.parse_arguments(first);
                }
                first
            }
        };

        self.parse_full_postfix_expression_prime(first)
    }

    /// `PostfixIncrement: first ('++' | '--')`.
    // java: Parser.java:2215 parsePostfixIncrement(Node)
    pub fn parse_postfix_increment(&mut self, first: NodeId) -> NodeId {
        let lt = self.lookahead();
        if lt == TokenKind::PlusPlus || lt == TokenKind::MinusMinus {
            self.shift();
            let pos = self.pos();
            self.nf(|nf| nf.postfix_expression(lt, first, pos))
        } else {
            self.error(ErrorCode::ParserExpectingIncrOrDecrOperator);
            // DIVERGENCE: Java returns `null` here (see the module docs).
            let pos = self.pos();
            let result = self.error_node(pos, ErrorCode::ParserExpectingIncrOrDecrOperator);
            self.skip_error_kind(ParseError::Syntax);
            result
        }
    }

    /// FullPostfixExpressionPrime: property operators, arguments and
    /// postfix increments, repeated.
    // java: Parser.java:2258 parseFullPostfixExpressionPrime(Node)
    pub fn parse_full_postfix_expression_prime(&mut self, first: NodeId) -> NodeId {
        use TokenKind as T;
        // Java recurses once per suffix; a loop gives the same result.
        let mut first = first;
        loop {
            let lt = self.lookahead();
            if lt == T::Dot
                || lt == T::LeftBracket
                || lt == T::DotLessThan
                || (HAS_DESCENDOPERATORS && lt == T::DoubleDot)
            {
                first = self.parse_property_operator(first);
            } else if lt == T::LeftParen {
                first = self.parse_arguments(first);
            } else if !self.lookahead_semicolon(Mode::Full)
                && (lt == T::PlusPlus || lt == T::MinusMinus)
            {
                first = self.parse_postfix_increment(first);
            } else {
                return first;
            }
        }
    }

    /// ```text
    /// AttributeExpression
    ///     SimpleQualifiedIdentifier
    ///     AttributeExpression PropertyOperator
    ///     AttributeExpression Arguments
    /// ```
    // java: Parser.java:2299 parseAttributeExpression()
    pub fn parse_attribute_expression(&mut self) -> NodeId {
        use TokenKind as T;
        let ident = self.parse_simple_qualified_identifier();
        let first = self.member_of_ident(None, ident);

        let lt = self.lookahead();
        if lt == T::Dot
            || lt == T::LeftBracket
            || lt == T::DoubleDot
            || lt == T::LeftParen
            || lt == T::AtSign
        {
            self.parse_attribute_expression_prime(first)
        } else {
            first
        }
    }

    // java: Parser.java:2347 parseAttributeExpressionPrime(Node)
    fn parse_attribute_expression_prime(&mut self, first: NodeId) -> NodeId {
        use TokenKind as T;
        // Java recurses once per suffix; a loop gives the same result.
        let mut first = first;
        loop {
            let lt = self.lookahead();
            if lt == T::Dot || lt == T::DoubleDot || lt == T::LeftBracket || lt == T::DotLessThan {
                first = self.parse_property_operator(first);
            } else if lt == T::LeftParen {
                first = self.parse_arguments(first);
            } else {
                return first;
            }
        }
    }

    /// `FullNewExpression: 'new' FullNewSubexpression Arguments`.
    // java: Parser.java:2407 parseFullNewExpression()
    fn parse_full_new_expression(&mut self) -> NodeId {
        self.shift(); // match(NEW_TOKEN)
        let first = self.parse_full_new_subexpression();
        let call = self.parse_arguments(first);
        self.nf(|nf| nf.new_expression(call, -1))
    }

    /// ```text
    /// FullNewSubexpression
    ///     PrimaryExpression FullNewSubexpressionPrime
    ///     QualifiedIdentifier FullNewSubexpressionPrime
    ///     FullNewExpression FullNewSubexpressionPrime
    ///     SuperExpression PropertyOperator FullNewSubexpressionPrime
    /// ```
    // java: Parser.java:2434 parseFullNewSubexpression()
    pub fn parse_full_new_subexpression(&mut self) -> NodeId {
        use TokenKind as T;
        match self.lookahead() {
            T::New => {
                let first = self.parse_full_new_expression();
                if self.ast.tag(first) == NodeTag::LiteralVector {
                    first
                } else {
                    self.parse_full_new_subexpression_prime(first)
                }
            }
            T::Super => {
                let first = self.parse_super_expression();
                let first = self.parse_property_operator(first);
                self.parse_full_new_subexpression_prime(first)
            }
            T::LeftParen => {
                let first = self.parse_primary_expression_or_expression_qualified_identifier();
                self.parse_full_new_subexpression_prime(first)
            }
            T::Public
            | T::Private
            | T::Protected
            | T::Default
            | T::Get
            | T::Set
            | T::Namespace
            | T::Mult
            | T::Identifier
            | T::AtSign => {
                let ident = self.parse_qualified_identifier();
                let first = self.member_of_ident(None, ident);
                self.parse_full_new_subexpression_prime(first)
            }
            _ => {
                let first = self.parse_primary_expression();
                self.parse_full_new_subexpression_prime(first)
            }
        }
    }

    /// `FullNewSubexpressionPrime: PropertyOperator
    /// FullNewSubexpressionPrime | empty`.
    // java: Parser.java:2491 parseFullNewSubexpressionPrime(Node)
    fn parse_full_new_subexpression_prime(&mut self, first: NodeId) -> NodeId {
        use TokenKind as T;
        // Java recurses once per suffix; a loop gives the same result.
        let mut first = first;
        loop {
            let lt = self.lookahead();
            if lt == T::Dot
                || lt == T::LeftBracket
                || lt == T::DotLessThan
                || (HAS_DESCENDOPERATORS && lt == T::DoubleDot)
                || lt == T::AtSign
            {
                first = self.parse_property_operator(first);
            } else {
                return first;
            }
        }
    }

    /// `ShortNewExpression: 'new' VectorLiteral | 'new'
    /// ShortNewSubexpression`.
    // java: Parser.java:2522 parseShortNewExpression()
    pub fn parse_short_new_expression(&mut self) -> NodeId {
        self.match_token(TokenKind::New);
        if self.lookahead() == TokenKind::LessThan {
            self.parse_vector_literal()
        } else {
            self.parse_short_new_subexpression()
        }
    }

    /// `ShortNewSubexpression: FullNewSubexpression | ShortNewExpression
    /// Arguments?`.
    // java: Parser.java:2555 parseShortNewSubexpression()
    fn parse_short_new_subexpression(&mut self) -> NodeId {
        if self.lookahead() == TokenKind::New {
            let mut result = self.parse_short_new_expression();
            if self.lookahead() == TokenKind::LeftParen {
                result = self.parse_arguments(result);
            }
            self.nf(|nf| nf.new_expression(result, -1))
        } else {
            self.parse_full_new_subexpression()
        }
    }

    /// ```text
    /// PropertyOperator
    ///     '.' '(' ExpressionList[allowIn] ')'
    ///     '.' QualifiedIdentifier
    ///     Brackets
    ///     '..' QualifiedIdentifier
    ///     '.<' TemplatizedTypeExpression '>'
    /// ```
    ///
    /// Java returns `null` for any other token; every caller checks the
    /// token first, except FullNewSubexpressionPrime for `@` (see the
    /// last arm).
    // java: Parser.java:2596 parsePropertyOperator(Node)
    pub fn parse_property_operator(&mut self, first: NodeId) -> NodeId {
        use TokenKind as T;
        match self.lookahead() {
            T::Dot => {
                self.shift();
                if self.lookahead() == T::LeftParen {
                    self.shift();
                    let list = self.parse_expression_list(Mode::AllowIn);
                    let pos = self.node_pos(first);
                    let result = self.nf(|nf| nf.filter_operator(first, list, pos));
                    self.match_token(T::RightParen);
                    result
                } else {
                    let ident = self.parse_qualified_identifier();
                    self.member_of_ident(Some(first), ident)
                }
            }
            T::LeftBracket => self.parse_brackets(Some(first)),
            T::DoubleDot => {
                self.shift();
                let ident = self.parse_qualified_identifier();
                self.nf(|nf| {
                    let selector = nf.get_expression_from_ident(ident, -1);
                    nf.ast.get_mut::<Selector>(selector).mode = SelMode::DoubleDot;
                    nf.member_expression(Some(first), selector, -1)
                })
            }
            T::DotLessThan => self.parse_templatized_type_expression(first),
            // QUIRK: Java returns `null` for an `@` after a full new
            // subexpression (`new a@b`); FullNewSubexpressionPrime then
            // recurses on the unconsumed `@` until the stack overflows.
            _ => panic!("asc: StackOverflowError in parseFullNewSubexpressionPrime ('@')"),
        }
    }

    /// `Brackets: '[' ArgumentsWithRest[allowIn] ']'`.
    // java: Parser.java:2649 parseBrackets(Node)
    pub fn parse_brackets(&mut self, first: Option<NodeId>) -> NodeId {
        self.match_token(TokenKind::LeftBracket);

        let second = if self.lookahead() == TokenKind::RightBracket {
            self.error(ErrorCode::LexicalSyntaxError);
            None
        } else {
            let second = self.parse_arguments_with_rest(Mode::AllowIn);
            self.ast.get_mut::<ArgumentList>(second).is_bracket_selector = true;
            Some(second)
        };

        self.match_token(TokenKind::RightBracket);
        self.nf(|nf| {
            let get = match second {
                Some(second) => nf.get_expression(second, -1),
                // `getExpression(null)`: a GetExpressionNode without an
                // expression (after the error above).
                None => nf.alloc(
                    -1,
                    NodeKind::GetExpression(GetExpression {
                        sel: Selector::new(None),
                    }),
                ),
            };
            nf.indexed_member_expression(first, get, -1)
        })
    }

    /// `Arguments: '(' ArgumentsWithRest[allowIn]? ')'`: builds the call.
    // java: Parser.java:2688 parseArguments(Node)
    pub fn parse_arguments(&mut self, first: NodeId) -> NodeId {
        self.match_token(TokenKind::LeftParen);
        let args = if self.lookahead() == TokenKind::RightParen {
            None
        } else {
            Some(self.parse_arguments_with_rest(Mode::AllowIn))
        };
        self.match_token(TokenKind::RightParen);
        self.nf(|nf| nf.call_expression(first, args, -1))
    }

    /// `ArgumentsWithRest: ('...'? AssignmentExpression),+`.
    // java: Parser.java:2714 parseArgumentsWithRest(int)
    pub fn parse_arguments_with_rest(&mut self, mode: Mode) -> NodeId {
        let mut result: Option<NodeId> = None;
        loop {
            let t = if self.lookahead() == TokenKind::TripleDot {
                self.shift(); // match(TRIPLEDOT_TOKEN)
                let e = self.parse_assignment_expression(Mode::AllowIn);
                self.nf(|nf| nf.rest_expression(Some(e), -1))
            } else {
                self.parse_assignment_expression(mode)
            };
            result = Some(self.nf(|nf| nf.argument_list(result, Some(t), -1)));
            if self.lookahead() != TokenKind::Comma {
                break;
            }
            self.shift();
        }
        result.expect("asc: ArgumentsWithRest has at least one argument")
    }

    /// ```text
    /// UnaryExpression
    ///     'delete' PostfixExpression
    ///     ('typeof' | '++' | '--' | '+' | '~' | '!') UnaryExpression
    ///     'void' UnaryExpression?
    ///     '-' (NegMinLongLiteral | UnaryExpression)
    /// ```
    // java: Parser.java:2770 parseUnaryExpression()
    pub fn parse_unary_expression(&mut self) -> NodeId {
        use TokenKind as T;
        let op = self.lookahead();
        match op {
            T::Delete => {
                self.shift();
                self.lookahead();
                let e = self.parse_postfix_expression();
                let pos = self.pos();
                self.nf(|nf| nf.unary_expression(op, e, pos))
            }
            T::Typeof | T::PlusPlus | T::MinusMinus | T::Plus | T::BitwiseNot | T::Not => {
                self.shift();
                self.lookahead();
                let e = self.parse_unary_expression();
                let pos = self.pos();
                self.nf(|nf| nf.unary_expression(op, e, pos))
            }
            T::Void => {
                self.shift();
                let la = self.lookahead();
                let pos = self.pos();
                if la == T::Comma || la == T::SemiColon || la == T::RightParen {
                    let zero = self.intern("0");
                    self.nf(|nf| {
                        let lit = nf.literal_number(zero, pos);
                        nf.unary_expression(op, lit, pos)
                    })
                } else {
                    let e = self.parse_unary_expression();
                    self.nf(|nf| nf.unary_expression(op, e, pos))
                }
            }
            T::Minus => {
                self.shift();
                if self.lookahead() == T::NegMinLongLiteral {
                    self.shift();
                    let text = self.current_token_atom();
                    let pos = self.pos();
                    let lit = self.nf(|nf| nf.literal_number(text, pos));
                    let pos = self.pos();
                    self.nf(|nf| nf.unary_expression(op, lit, pos))
                } else {
                    let e = self.parse_unary_expression();
                    let pos = self.pos();
                    self.nf(|nf| nf.unary_expression(op, e, pos))
                }
            }
            _ => self.parse_postfix_expression(),
        }
    }

    /// `ConditionalExpression: BinaryExpression ('?' AssignmentExpression ':'
    /// AssignmentExpression)?`.
    // java: Parser.java:2840 parseConditionalExpression(int)
    pub fn parse_conditional_expression(&mut self, mode: Mode) -> NodeId {
        let first = self.parse_binary_expression(mode, 4);
        if self.lookahead() != TokenKind::QuestionMark {
            return first;
        }
        self.shift();
        let second = self.parse_assignment_expression(mode);
        self.match_token(TokenKind::Colon);
        let third = self.parse_assignment_expression(mode);
        self.nf(|nf| nf.conditional_expression(first, second, third, -1))
    }

    /// `NonAssignmentExpression: BinaryExpression ('?'
    /// NonAssignmentExpression ':' NonAssignmentExpression)?`.
    // java: Parser.java:2872 parseNonAssignmentExpression(int)
    pub fn parse_non_assignment_expression(&mut self, mode: Mode) -> NodeId {
        let first = self.parse_binary_expression(mode, 4);
        if self.lookahead() != TokenKind::QuestionMark {
            return first;
        }
        self.shift();
        let second = self.parse_non_assignment_expression(mode);
        self.match_token(TokenKind::Colon);
        let third = self.parse_non_assignment_expression(mode);
        self.nf(|nf| nf.conditional_expression(first, second, third, -1))
    }

    /// `AssignmentExpression(mode): ConditionalExpression
    /// AssignmentExpressionSuffix(mode)?`.
    // java: Parser.java:2915 parseAssignmentExpression(int)
    pub fn parse_assignment_expression(&mut self, mode: Mode) -> NodeId {
        let first = self.parse_conditional_expression(mode);
        self.parse_assignment_expression_suffix(mode, first)
    }

    /// The assignment operators, right-associative.
    // java: Parser.java:2933 parseAssignmentExpressionSuffix(int,Node)
    pub fn parse_assignment_expression_suffix(&mut self, mode: Mode, first: NodeId) -> NodeId {
        use TokenKind as T;
        let lt = self.lookahead();
        let assign = match lt {
            T::LogicalAndAssign | T::LogicalXorAssign | T::LogicalOrAssign => HAS_LOGICALASSIGNMENT,
            T::Assign
            | T::MultAssign
            | T::DivAssign
            | T::ModulusAssign
            | T::PlusAssign
            | T::MinusAssign
            | T::LeftShiftAssign
            | T::RightShiftAssign
            | T::UnsignedRightShiftAssign
            | T::BitwiseAndAssign
            | T::BitwiseXorAssign
            | T::BitwiseOrAssign => true,
            _ => false,
        };
        if !assign {
            return first;
        }
        self.shift();
        let third = self.parse_assignment_expression(mode);
        self.nf(|nf| nf.assignment_expression(first, lt, third, -1))
    }

    /// `ExpressionList: AssignmentExpression,*` (a `ListNode`).
    // java: Parser.java:2977 parseExpressionList(int)
    pub fn parse_expression_list(&mut self, mode: Mode) -> NodeId {
        let mut result: Option<NodeId> = None;
        loop {
            let t = self.parse_assignment_expression(mode);
            result = Some(self.nf(|nf| nf.list(result, Some(t), -1)));
            if self.lookahead() != TokenKind::Comma {
                break;
            }
            self.shift();
        }
        result.expect("asc: ExpressionList has at least one expression")
    }

    /// `, AssignmentExpression` repeated, appended to `list` (only used by
    /// the super statement).
    // java: Parser.java:3007 parseListExpressionPrime(int,ListNode)
    pub fn parse_list_expression_prime(
        &mut self,
        mode: Mode,
        list: Option<NodeId>,
    ) -> Option<NodeId> {
        while self.lookahead() == TokenKind::Comma {
            self.shift();
            let t = self.parse_assignment_expression(mode);
            self.nf(|nf| nf.list(list, Some(t), -1));
        }
        list
    }

    // -----------------------------------------------------------------------
    // Types

    /// `NonAttributeQualifiedExpression: '(' ExpressionQualifiedIdentifier ')'
    /// | SimpleQualifiedIdentifier`.
    // java: Parser.java:3041 parseNonAttributeQualifiedExpression()
    fn parse_non_attribute_qualified_expression(&mut self) -> NodeId {
        if self.lookahead() == TokenKind::LeftParen {
            self.parse_expression_qualified_identifier()
        } else {
            self.parse_simple_qualified_identifier()
        }
    }

    /// `SimpleTypeIdentifier: NonAttributeQualifiedExpression ('.'
    /// NonAttributeQualifiedExpression)*`, each wrapped in a get and a
    /// member expression.
    // java: Parser.java:3069 parseSimpleTypeIdentifier()
    pub fn parse_simple_type_identifier(&mut self) -> NodeId {
        let mut result: Option<NodeId> = None;
        loop {
            let t = self.parse_non_attribute_qualified_expression();
            let pos = self.node_pos(t);
            result = Some(self.nf(|nf| {
                let get = nf.get_expression(t, pos);
                nf.member_expression(result, get, pos)
            }));
            if self.lookahead() != TokenKind::Dot {
                break;
            }
            self.shift();
        }
        result.expect("asc: SimpleTypeIdentifier has at least one name")
    }

    /// `TemplatizedTypeExpression: '.<' TypeExpressionList '>'`; the closing
    /// `>` may be the first character of `>>>`, `>>>=`, `>>`, `>>=` or `>=`.
    // java: Parser.java:3107 parseTemplatizedTypeExpression(Node)
    pub fn parse_templatized_type_expression(&mut self, first: NodeId) -> NodeId {
        use TokenKind as T;
        self.shift(); // match(DOTLESSTHAN_TOKEN)
        let list = self.parse_type_expression_list();
        let pos = self.pos();
        let result = self.nf(|nf| nf.apply_type_expr(first, list, pos));

        match self.lookahead() {
            // Each consumes one '>'.
            T::UnsignedRightShiftAssign => self.change_lookahead(T::RightShiftAssign),
            T::UnsignedRightShift => self.change_lookahead(T::RightShift),
            T::RightShift => self.change_lookahead(T::GreaterThan),
            T::RightShiftAssign => self.change_lookahead(T::GreaterThanOrEquals),
            T::GreaterThanOrEquals => self.change_lookahead(T::Assign),
            _ => {
                self.match_token(T::GreaterThan);
            }
        }
        result
    }

    /// `Typename: SimpleTypeIdentifier TemplatizedTypeExpression?`.
    // java: Parser.java:3148 parseTypename()
    pub fn parse_typename(&mut self) -> NodeId {
        let first = self.parse_simple_type_identifier();
        if self.lookahead() == TokenKind::DotLessThan {
            self.parse_templatized_type_expression(first)
        } else {
            first
        }
    }

    /// `TypenameList: Typename,*`.
    // java: Parser.java:3176 parseTypenameList()
    pub fn parse_typename_list(&mut self) -> NodeId {
        let mut result: Option<NodeId> = None;
        loop {
            let t = self.parse_typename();
            result = Some(self.nf(|nf| nf.list(result, Some(t), -1)));
            if self.lookahead() != TokenKind::Comma {
                break;
            }
            self.shift();
        }
        result.expect("asc: TypenameList has at least one name")
    }

    /// `TypeExpression: "Object" | Typename ('!' | '?')?`. `None` (the
    /// dialect-7 `Object`) means `*`.
    // java: Parser.java:3202 parseTypeExpression(int)
    pub fn parse_type_expression(&mut self, mode: Mode) -> Option<NodeId> {
        let _ = mode;
        if self.dialect(7)
            && self.next_token == TokenKind::Identifier
            && self.current_token_is("Object")
        {
            self.match_token(TokenKind::Identifier);
            return None; // means *
        }

        let first = self.parse_typename();
        let mut is_nullable = true;
        let mut is_explicit = false;
        match self.lookahead() {
            TokenKind::Not => {
                self.shift();
                is_nullable = false;
                is_explicit = true;
            }
            TokenKind::QuestionMark => {
                self.shift();
                is_nullable = true;
                is_explicit = true;
            }
            _ => {}
        }
        Some(self.nf(|nf| nf.type_expression(Some(first), is_nullable, is_explicit, -1)))
    }

    /// `TypeExpressionList: TypeExpression,*`. Owner C1 (types): called by
    /// `parseVectorLiteral` and `parseTemplatizedTypeExpression`. A
    /// dialect-7 `Object` (a `null` type expression) adds no item.
    // java: Parser.java:6051 parseTypeExpressionList()
    pub fn parse_type_expression_list(&mut self) -> Option<NodeId> {
        let mut result = None;
        loop {
            if let Some(t) = self.parse_type_expression(Mode::AllowIn) {
                result = Some(self.nf(|nf| nf.list(result, Some(t), -1)));
            }
            if self.lookahead() != TokenKind::Comma {
                break;
            }
            self.shift();
        }
        result
    }
}
