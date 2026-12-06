// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Statements: `Parser.java:3267–4192` (owner: C2).
//!
//! Zone I, bound by the AST contract: every grammar function builds the
//! nodes Java builds, through the same NodeFactory calls, in the same
//! order and with the same positions. Two things decide the positions and
//! so need care:
//!
//! - Java evaluates call arguments left to right, so in
//!   `nodeFactory.continueStatement(parseIdentifier(), scanner.input.positionOfMark())`
//!   the mark is read *after* the identifier was parsed, while in
//!   `forInStatement(…, parseSubstatement(mode), pos)` the position was
//!   read into a local *before* the body. The ports keep each order.
//! - The short NodeFactory overloads pass `pos = -1`.
//!
//! Every fn carries its `// java:` tag for traceability (not lint-enforced
//! in a Zone I file). `Parser.parseMetaData` sits in this range of the Java
//! file but belongs to C3 (metadata), like the directive functions
//! (`parseDirective`, `parseDirectives`, `parseAnnotatedSubstatementsOrStatement`).

use super::{Mode, ParseError, Parser};
use crate::ast::{ArgumentList, CallExpression, List, NodeKind, SuperExpression, query};
use crate::diag::ErrorCode;
use crate::idx::{Atom, NodeId};
use crate::token::TokenKind;

impl Parser<'_> {
    /// Statement (with its semicolon, except for blocks, labeled
    /// statements and the statements that end in a substatement).
    ///
    /// ```text
    /// Statement
    ///     SuperStatement Semicolon | Block | MetaData | IfStatement
    ///     SwitchStatement | DoStatement Semicolon | WhileStatement
    ///     ForStatement | WithStatement | ContinueStatement Semicolon
    ///     BreakStatement Semicolon | ReturnStatement Semicolon
    ///     ThrowStatement Semicolon | TryStatement
    ///     LabeledStatement | ExpressionStatement Semicolon
    /// ```
    ///
    /// Java returns `null` for a `try` without `catch` or `finally`, an
    /// empty block, and (from C3) metadata that cannot be parsed.
    // java: Parser.java:3267 parseStatement(int)
    pub fn parse_statement(&mut self, mode: Mode) -> Option<NodeId> {
        use TokenKind as T;
        match self.lookahead() {
            // `matchSemicolon` is inside parseSuperStatement (AS3 super
            // expressions).
            T::Super => Some(self.parse_super_statement(mode)),
            T::LeftBrace => self.parse_block(None),
            T::LeftBracket | T::XmlLiteral | T::DocComment => self.parse_meta_data(),
            T::If => Some(self.parse_if_statement(mode)),
            T::Switch => Some(self.parse_switch_statement()),
            T::Do => {
                let result = self.parse_do_statement();
                self.match_semicolon(mode);
                Some(result)
            }
            T::While => Some(self.parse_while_statement(mode)),
            T::For => self.parse_for_statement(mode),
            T::With => Some(self.parse_with_statement(mode)),
            T::Continue => {
                let result = self.parse_continue_statement();
                self.match_semicolon(mode);
                Some(result)
            }
            T::Break => {
                let result = self.parse_break_statement();
                self.match_semicolon(mode);
                Some(result)
            }
            T::Return => {
                let result = self.parse_return_statement();
                self.match_semicolon(mode);
                Some(result)
            }
            T::Throw => {
                let result = self.parse_throw_statement();
                self.match_semicolon(mode);
                Some(result)
            }
            T::Try => self.parse_try_statement(),
            _ => {
                let result = self.parse_labeled_or_expression_statement(mode);
                if !query::is_labeled_statement(self.ast, result) {
                    self.match_semicolon(mode);
                }
                Some(result)
            }
        }
    }

    /// ```text
    /// Substatement
    ///     ';'
    ///     VariableDefinition optSemicolon
    ///     AnnotatedSubstatementsOrStatement
    /// ```
    // java: Parser.java:3368 parseSubstatement(int)
    pub fn parse_substatement(&mut self, mode: Mode) -> Option<NodeId> {
        match self.lookahead() {
            TokenKind::SemiColon => {
                self.shift();
                Some(self.nf(|nf| nf.empty_statement()))
            }
            TokenKind::Var => {
                let result = self.parse_variable_definition(None, mode);
                self.match_semicolon(mode);
                result
            }
            _ => self.parse_annotated_substatements_or_statement(mode),
        }
    }

    /// ```text
    /// SuperStatement
    ///     'super' '(' Arguments ')' ';'
    ///     'super' '(' Arguments[1] ')' FullPostfixExpressionPrime ListExpressionPrime
    ///     'super' FullPostfixExpressionPrime ('=' AssignmentExpressionSuffix)? ListExpressionPrime
    /// ```
    ///
    /// Matches its own semicolon.
    // java: Parser.java:3408 parseSuperStatement(int)
    pub fn parse_super_statement(&mut self, mode: Mode) -> NodeId {
        self.shift(); // match(SUPER_TOKEN)
        let pos = self.pos();
        let first = self.nf(|nf| nf.super_expression(None, pos));

        let lt = self.lookahead();
        if lt == TokenKind::LeftParen {
            // super statement
            let call = self.parse_arguments(first);

            if self.lookahead_semicolon(mode) {
                let result = self.nf(|nf| nf.super_statement(call, -1));
                self.match_semicolon(mode);
                result
            } else {
                // super expression: `super(x).f()`
                match self.single_call_argument(call) {
                    Some(arg) => self.ast.get_mut::<SuperExpression>(first).expr = arg,
                    None => self.error(ErrorCode::ParserWrongNumberOfSuperArgs),
                }
                let t = self.parse_full_postfix_expression_prime(first);
                let list = self.nf(|nf| nf.list(None, Some(t), -1));
                let list = self.list_expression_prime_of(mode, list);
                let result = self.nf(|nf| nf.expression_statement(list, -1));
                self.match_semicolon(mode);
                result
            }
        } else if lt == TokenKind::Dot || lt == TokenKind::LeftBracket {
            // super expression: `super.f`, `super[x]`
            let mut t = self.parse_full_postfix_expression_prime(first);
            // ISSUE (Java): what about compound assignment?
            if self.lookahead() == TokenKind::Assign {
                t = self.parse_assignment_expression_suffix(mode, t);
            }
            let list = self.nf(|nf| nf.list(None, Some(t), -1));
            let list = self.list_expression_prime_of(mode, list);
            let result = self.nf(|nf| nf.expression_statement(list, -1));
            self.match_semicolon(mode);
            result
        } else {
            let lt = self.lookahead();
            let found = self.current_token_text_or_type_text(lt);
            self.error_args(
                ParseError::Eos,
                ErrorCode::ParserExpectedToken,
                TokenKind::LeftParen.class_name(),
                &found,
            );
            let result = self.nf(|nf| {
                nf.error(
                    -1,
                    ErrorCode::ParserExpectedToken.code() as i32,
                    Atom::EMPTY,
                )
            });
            self.skip_error(TokenKind::SemiColon);
            result
        }
    }

    /// `parseListExpressionPrime(mode, list)` on a list that exists: Java
    /// appends to it and returns it.
    // java: n/a — Parser.java:3007 parseListExpressionPrime(int,ListNode) with a non-null list
    fn list_expression_prime_of(&mut self, mode: Mode, list: NodeId) -> NodeId {
        self.parse_list_expression_prime(mode, Some(list))
            .expect("asc: parseListExpressionPrime returns its non-null list")
    }

    /// The `call.args.items.get(0)` of `super(x)` used as an expression,
    /// or `None` when Java reports kError_Parser_WrongNumberOfSuperArgs
    /// (`call == null || call.args == null || call.args.size() != 1`).
    /// The inner `Option` is the (possibly `null`) item itself.
    // java: Parser.java:3435 (the argument check of parseSuperStatement)
    fn single_call_argument(&self, call: NodeId) -> Option<Option<NodeId>> {
        let NodeKind::CallExpression(_) = self.ast[call].kind else {
            return None;
        };
        let args = self.ast.get::<CallExpression>(call).args?;
        let items = &self.ast.get::<ArgumentList>(args).items;
        (items.len() == 1).then(|| items[0])
    }

    /// ```text
    /// LabeledOrExpressionStatement
    ///     ExpressionList (':' Substatement[mode])?
    /// ```
    ///
    /// The caller matches the semicolon of an expression statement.
    // java: Parser.java:3476 parseLabeledOrExpressionStatement(int)
    pub fn parse_labeled_or_expression_statement(&mut self, mode: Mode) -> NodeId {
        let first = self.parse_expression_list(Mode::AllowIn);

        if self.lookahead() == TokenKind::Colon {
            if !query::is_label(self.ast, first) {
                self.error(ErrorCode::ParserLabelIsNotIdentifier);
            }
            self.shift();
            let statement = self.parse_substatement(mode);
            self.nf(|nf| nf.labeled_statement(first, statement, -1))
        } else {
            // matchSemicolon(mode) is left to the caller.
            self.nf(|nf| nf.expression_statement(first, -1))
        }
    }

    /// ```text
    /// Block
    ///     '{' Directives '}'
    /// ```
    ///
    /// `parseBlock()` is `parse_block(None)`. Java returns the
    /// `parseDirectives` result, `null` for an empty block.
    // java: Parser.java:3519 parseBlock(AttributeListNode) + :3514
    pub fn parse_block(&mut self, first: Option<NodeId>) -> Option<NodeId> {
        self.match_token(TokenKind::LeftBrace);
        let result = self.parse_directives(first, None);
        self.match_token(TokenKind::RightBrace);
        result
    }

    /// ```text
    /// IfStatement
    ///     'if' ParenListExpression Substatement
    ///     'if' ParenListExpression Substatement 'else' Substatement
    /// ```
    // java: Parser.java:3588 parseIfStatement(int)
    pub fn parse_if_statement(&mut self, mode: Mode) -> NodeId {
        self.shift(); // match(IF_TOKEN)

        let first = self.parse_paren_expression_list();
        let second = self.parse_substatement(Mode::AbbrevIfElse);
        let mut third = None;
        if self.lookahead() == TokenKind::Else {
            self.shift();
            third = self.parse_substatement(mode);
        }

        self.nf(|nf| nf.if_statement(first, second, third, -1))
    }

    /// ```text
    /// SwitchStatement
    ///     'switch' ParenListExpression '{' CaseStatements '}'
    /// ```
    // java: Parser.java:3622 parseSwitchStatement()
    pub fn parse_switch_statement(&mut self) -> NodeId {
        self.shift(); // match(SWITCH_TOKEN)

        let first = self.parse_paren_expression_list();

        self.match_token(TokenKind::LeftBrace);
        let second = self.parse_case_statements();
        self.match_token(TokenKind::RightBrace);

        self.nf(|nf| nf.switch_statement(Some(first), second, -1))
    }

    /// ```text
    /// CaseLabel
    ///     'case' ListExpression[allowIn] ':'
    ///     'default' ':'
    /// ```
    ///
    /// `None` (Java `null`) after kError_Parser_ExpectedCaseLabel.
    // java: Parser.java:3653 parseCaseLabel()
    pub fn parse_case_label(&mut self) -> Option<NodeId> {
        let mut result = None;
        match self.lookahead() {
            TokenKind::Case => {
                self.shift();
                let label = self.parse_expression_list(Mode::AllowIn);
                let pos = self.pos();
                result = Some(self.nf(|nf| nf.case_label(Some(label), pos)));
            }
            TokenKind::Default => {
                self.shift();
                let pos = self.pos();
                // A `null` label means the default case.
                result = Some(self.nf(|nf| nf.case_label(None, pos)));
            }
            _ => {
                self.error(ErrorCode::ParserExpectedCaseLabel);
                self.skip_error(TokenKind::RightBrace);
            }
        }
        self.match_token(TokenKind::Colon);
        result
    }

    /// ```text
    /// CaseStatements
    ///     empty
    ///     CaseLabel (CaseLabel | Directive)*
    /// ```
    ///
    /// The first item is always parsed as a case label (an error if it is
    /// not one).
    // java: Parser.java:3694 parseCaseStatements()
    pub fn parse_case_statements(&mut self) -> Option<NodeId> {
        let lt = self.lookahead();
        if lt == TokenKind::RightBrace || lt == TokenKind::Eos {
            return None;
        }

        let label = self.parse_case_label();
        let mut result = self.nf(|nf| nf.statement_list(None, label, -1));

        loop {
            let lt = self.lookahead();
            if lt == TokenKind::RightBrace || lt == TokenKind::Eos {
                break;
            }
            let t = if lt == TokenKind::Case || lt == TokenKind::Default {
                self.parse_case_label()
            } else {
                self.parse_directive(None, Mode::Full)
            };
            result = self.nf(|nf| nf.statement_list(Some(result), t, -1));
        }
        Some(result)
    }

    /// ```text
    /// DoStatement
    ///     'do' Substatement[abbrevDoWhile] 'while' ParenListExpression
    /// ```
    ///
    /// The caller matches the semicolon.
    // java: Parser.java:3731 parseDoStatement()
    pub fn parse_do_statement(&mut self) -> NodeId {
        self.shift(); // match(DO_TOKEN)
        let first = self.parse_substatement(Mode::AbbrevDoWhile);
        self.match_token(TokenKind::While);
        let expr = self.parse_paren_expression_list();
        self.nf(|nf| nf.do_statement(first, Some(expr), -1))
    }

    /// ```text
    /// WhileStatement
    ///     'while' ParenListExpression Substatement
    /// ```
    // java: Parser.java:3756 parseWhileStatement(int)
    pub fn parse_while_statement(&mut self, mode: Mode) -> NodeId {
        self.shift(); // match(WHILE_TOKEN)
        let first = self.parse_paren_expression_list();
        let second = self.parse_substatement(mode);
        self.nf(|nf| nf.while_statement(Some(first), second, -1))
    }

    /// ```text
    /// ForStatement
    ///     'for' '(' ForInitializer ';' OptionalExpression ';' OptionalExpression ')' Substatement
    ///     'for' ('each')? '(' ForInBinding 'in' ExpressionList[allowIn] ')' Substatement
    ///
    /// ForInitializer
    ///     empty | ExpressionList[noIn] | VariableDefinition[noIn]
    ///
    /// ForInBinding
    ///     PostfixExpression | VariableDefinition Kind VariableBinding[noIn]
    /// ```
    // java: Parser.java:3793 parseForStatement(int)
    pub fn parse_for_statement(&mut self, mode: Mode) -> Option<NodeId> {
        let mut is_each = false;

        self.shift(); // match(FOR_TOKEN)

        if self.lookahead() == TokenKind::Identifier {
            self.shift();
            if !self.current_token_is("each") {
                self.error(ErrorCode::ParserExpectedLeftParen);
            }
            is_each = true;
        }

        self.match_token(TokenKind::LeftParen);

        let first = match self.lookahead() {
            TokenKind::SemiColon => None,
            TokenKind::Const | TokenKind::Var => self.parse_variable_definition(None, Mode::NoIn),
            _ if is_each => {
                let e = self.parse_postfix_expression();
                Some(self.nf(|nf| nf.list(None, Some(e), -1)))
            }
            _ => Some(self.parse_expression_list(Mode::NoIn)),
        };

        let lt = self.lookahead();
        if lt == TokenKind::In {
            // ISSUE (Java): verify that first is a single expression or
            // variable definition.
            if first.is_some_and(|f| self.is_multi_item_for_in_initializer(f)) {
                self.error(ErrorCode::ParserInvalidForInInitializer);
            }

            self.match_token(TokenKind::In);
            let second = self.parse_expression_list(Mode::AllowIn);
            self.match_token(TokenKind::RightParen);

            let pos = self.pos();
            let stmt = self.parse_substatement(mode);
            // `first` is not null here: a `;` lookahead cannot be `in`.
            let first = first.expect("asc: for-in initializer is never null");
            Some(self.nf(|nf| nf.for_in_statement(is_each, first, second, stmt, pos)))
        } else if lt == TokenKind::Colon {
            // `for (x : y)`: reports `in` expected
            // (kError_Parser_EachWithoutIn in a comment in Java).
            self.match_token(TokenKind::In);
            self.skip_error(TokenKind::LeftBrace);
            self.parse_substatement(mode)
        } else {
            if is_each {
                self.error(ErrorCode::ParserEachWithoutIn);
            }

            self.match_token(TokenKind::SemiColon);

            let second = if self.lookahead() == TokenKind::SemiColon {
                None
            } else {
                Some(self.parse_expression_list(Mode::AllowIn))
            };
            self.match_token(TokenKind::SemiColon);

            let third = if self.lookahead() == TokenKind::RightParen {
                None
            } else {
                Some(self.parse_expression_list(Mode::AllowIn))
            };
            self.match_token(TokenKind::RightParen);

            let pos = self.pos();
            let stmt = self.parse_substatement(mode);
            Some(self.nf(|nf| nf.for_statement(first, second, third, stmt, false, pos)))
        }
    }

    /// `first instanceof VariableDefinitionNode && list.size() > 1`, or
    /// `first instanceof ListNode && size() > 1` (ListErrorNode is a
    /// ListNode).
    // java: Parser.java:3846 (the for-in initializer check of parseForStatement)
    fn is_multi_item_for_in_initializer(&self, first: NodeId) -> bool {
        match &self.ast[first].kind {
            NodeKind::VariableDefinition(def) => self.ast.get::<List>(def.list).items.len() > 1,
            NodeKind::List(_) | NodeKind::ListError(_) => {
                self.ast.get::<List>(first).items.len() > 1
            }
            _ => false,
        }
    }

    /// ```text
    /// WithStatement
    ///     'with' ParenListExpression Substatement
    /// ```
    // java: Parser.java:3890 parseWithStatement(int)
    pub fn parse_with_statement(&mut self, mode: Mode) -> NodeId {
        let pos = self.pos();
        self.shift(); // match(WITH_TOKEN)
        let first = self.parse_paren_expression_list();
        let stmt = self.parse_substatement(mode);
        self.nf(|nf| nf.with_statement(Some(first), stmt, pos))
    }

    /// ```text
    /// ContinueStatement
    ///     'continue'
    ///     'continue' [no line break] Identifier
    /// ```
    ///
    /// The caller matches the semicolon.
    // java: Parser.java:3916 parseContinueStatement()
    pub fn parse_continue_statement(&mut self) -> NodeId {
        let mut first = None;
        self.shift(); // match(CONTINUE_TOKEN)

        if !self.lookahead_semicolon(Mode::Full) {
            first = Some(self.parse_identifier());
        }

        let pos = self.pos();
        self.nf(|nf| nf.continue_statement(first, pos))
    }

    /// ```text
    /// BreakStatement
    ///     'break'
    ///     'break' [no line break] Identifier
    /// ```
    ///
    /// The caller matches the semicolon.
    // java: Parser.java:3947 parseBreakStatement()
    pub fn parse_break_statement(&mut self) -> NodeId {
        let mut first = None;
        self.shift(); // match(BREAK_TOKEN)

        if !self.lookahead_semicolon(Mode::Full) {
            first = Some(self.parse_identifier());
        }

        let pos = self.pos();
        self.nf(|nf| nf.break_statement(first, pos))
    }

    /// ```text
    /// ReturnStatement
    ///     'return' ([no line break] ExpressionList[allowIn])?
    /// ```
    ///
    /// The caller matches the semicolon.
    // java: Parser.java:3977 parseReturnStatement()
    pub fn parse_return_statement(&mut self) -> NodeId {
        let mut first = None;
        self.shift(); // match(RETURN_TOKEN)

        if !self.lookahead_semicolon(Mode::Full) {
            first = Some(self.parse_expression_list(Mode::AllowIn));
        }

        let pos = self.pos();
        self.nf(|nf| nf.return_statement(first, pos))
    }

    /// ```text
    /// ThrowStatement
    ///     'throw' [no line break] ExpressionList[allowIn]
    /// ```
    ///
    /// The caller matches the semicolon.
    // java: Parser.java:4009 parseThrowStatement()
    pub fn parse_throw_statement(&mut self) -> NodeId {
        let pos = self.pos();
        self.shift(); // match(THROW_TOKEN)

        self.lookahead(); // force read of next token

        if self.scanner.follows_line_terminator() {
            self.error_at(
                ParseError::Syntax,
                ErrorCode::ParserThrowWithoutExpression,
                "",
                "",
                pos,
            );
            // a dummy node
            self.nf(|nf| nf.throw_statement(None, pos))
        } else {
            let list = self.parse_expression_list(Mode::AllowIn);
            self.nf(|nf| nf.throw_statement(Some(list), pos))
        }
    }

    /// ```text
    /// TryStatement
    ///     'try' Block CatchClauses? FinallyClause?
    /// ```
    ///
    /// `None` (Java `null`) after kError_Parser_ExpectingCatchOrFinally.
    // java: Parser.java:4045 parseTryStatement()
    pub fn parse_try_statement(&mut self) -> Option<NodeId> {
        self.shift(); // match(TRY_TOKEN)
        let first = self.parse_block(None);

        match self.lookahead() {
            TokenKind::Catch => {
                let second = self.parse_catch_clauses();
                let finally = if self.lookahead() == TokenKind::Finally {
                    Some(self.parse_finally_clause())
                } else {
                    None
                };
                Some(self.nf(|nf| nf.try_statement(first, Some(second), finally, -1)))
            }
            TokenKind::Finally => {
                // finally with no catch clause: force feed a default catch
                // clause so finally works.
                let catch_clause = self.nf(|nf| {
                    let rethrow = nf.throw_statement(None, 0);
                    let body = nf.statement_list(None, Some(rethrow), -1);
                    let clause = nf.catch_clause(None, Some(body), -1);
                    nf.statement_list(None, Some(clause), -1)
                });
                let finally = self.parse_finally_clause();
                Some(self.nf(|nf| nf.try_statement(first, Some(catch_clause), Some(finally), -1)))
            }
            _ => {
                self.error(ErrorCode::ParserExpectingCatchOrFinally);
                self.skip_error(TokenKind::SemiColon);
                None
            }
        }
    }

    /// ```text
    /// CatchClauses
    ///     CatchClause+
    /// ```
    // java: Parser.java:4101 parseCatchClauses()
    pub fn parse_catch_clauses(&mut self) -> NodeId {
        let clause = self.parse_catch_clause();
        let mut result = self.nf(|nf| nf.statement_list(None, Some(clause), -1));
        while self.lookahead() == TokenKind::Catch {
            let clause = self.parse_catch_clause();
            result = self.nf(|nf| nf.statement_list(Some(result), Some(clause), -1));
        }
        result
    }

    /// ```text
    /// CatchClause
    ///     'catch' '(' Parameter ')' Block
    /// ```
    // java: Parser.java:4129 parseCatchClause()
    pub fn parse_catch_clause(&mut self) -> NodeId {
        self.shift(); // match(CATCH_TOKEN)

        self.match_token(TokenKind::LeftParen);
        let first = self.parse_parameter();
        self.match_token(TokenKind::RightParen);

        let block = self.parse_block(None);
        self.nf(|nf| nf.catch_clause(Some(first), block, -1))
    }

    /// ```text
    /// FinallyClause
    ///     'finally' Block
    /// ```
    // java: Parser.java:4157 parseFinallyClause()
    pub fn parse_finally_clause(&mut self) -> NodeId {
        self.shift(); // match(FINALLY_TOKEN)

        // No line break.
        let block = self.parse_block(None);
        self.nf(|nf| nf.finally_clause(block, -1))
    }
}

#[cfg(test)]
#[path = "stmt_tests.rs"]
mod tests;
