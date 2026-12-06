// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Definitions: variables, functions (names, signatures, parameters,
//! constructor initializers), classes, interfaces, namespaces and packages:
//! `Parser.java:5131–6200`, `:6221`, `:6365` (owner: C3).
//!
//! Zone I, bound by the AST contract (see `directives.rs`): the NodeFactory
//! calls, their order and their positions follow Java. Java's out-parameter
//! pairs `boolean no_anno[], void_anno[]` are returned as a tuple. Every fn
//! carries its `// java:` tag for traceability.

use super::{Mode, ParseError, Parser, features};
use crate::ast::{
    CallExpression, ClassName, FunctionSignature, Identifier, NamespaceDefinition, Parameter,
    StatementList, TypedIdentifier, query,
};
use crate::diag::ErrorCode;
use crate::idx::NodeId;
use crate::token::TokenKind;

/// The annotation flags of a result signature (`no_anno`, `void_anno`).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct Annotation {
    /// No `:` annotation at all.
    pub no_anno: bool,
    /// `: void`.
    pub void_anno: bool,
}

impl Parser<'_> {
    /// ```text
    /// VariableDefinition
    ///     ('const' | 'var')? VariableBindingList[mode]
    /// ```
    ///
    /// Always `Some` (Java never returns `null`).
    // java: Parser.java:5131 parseVariableDefinition(AttributeListNode,int)
    pub fn parse_variable_definition(
        &mut self,
        first: Option<NodeId>,
        mode: Mode,
    ) -> Option<NodeId> {
        let mut kind = TokenKind::Var;
        match self.lookahead() {
            TokenKind::Const => {
                kind = TokenKind::Const;
                self.shift();
            }
            TokenKind::Var => self.shift(),
            _ => {}
        }

        let t = self.parse_variable_binding_list(first, kind, mode);
        Some(self.nf(|nf| nf.variable_definition(first, kind, t, -1)))
    }

    /// ```text
    /// VariableBindingList
    ///     VariableBinding,*
    /// ```
    // java: Parser.java:5167 parseVariableBindingList(AttributeListNode,int,int)
    fn parse_variable_binding_list(
        &mut self,
        attrs: Option<NodeId>,
        kind: TokenKind,
        mode: Mode,
    ) -> NodeId {
        let mut result = None;
        loop {
            let t = self.parse_variable_binding(attrs, kind, mode);
            result = Some(self.nf(|nf| nf.list(result, Some(t), -1)));
            if self.lookahead() != TokenKind::Comma {
                break;
            }
            self.shift();
        }
        result.expect("at least one binding")
    }

    /// ```text
    /// VariableBinding
    ///     TypedIdentifier VariableInitialization?
    /// ```
    // java: Parser.java:5202 parseVariableBinding(AttributeListNode,int,int)
    fn parse_variable_binding(
        &mut self,
        attrs: Option<NodeId>,
        kind: TokenKind,
        mode: Mode,
    ) -> NodeId {
        let first = self.parse_typed_identifier(mode);
        let second = self.parse_variable_initialization(mode);
        self.nf(|nf| nf.variable_binding(attrs, kind, first, second, -1))
    }

    /// ```text
    /// VariableInitialization
    ///     (empty)
    ///     '=' AssignmentExpression    -- iff followed by ',' | ';' | <eol>
    /// ```
    ///
    /// On error the assignment expression is thrown away.
    // java: Parser.java:5229 parseVariableInitialization(int)
    fn parse_variable_initialization(&mut self, mode: Mode) -> Option<NodeId> {
        if self.lookahead() != TokenKind::Assign {
            return None;
        }
        self.shift();
        let t = self.parse_assignment_expression(mode);
        if self.lookahead() == TokenKind::Comma
            || self.lookahead_semicolon(mode)
            || (self.env.script_assist_parsing && self.lookahead() == TokenKind::In)
        {
            Some(t)
        } else {
            None
        }
    }

    /// ```text
    /// TypedIdentifier
    ///     Identifier (':' ('*' | TypeExpression))?
    /// ```
    // java: Parser.java:5264 parseTypedIdentifier(int)
    pub fn parse_typed_identifier(&mut self, mode: Mode) -> NodeId {
        let first = self.parse_identifier();
        let mut second = None;
        let mut no_anno = true;

        if self.lookahead() == TokenKind::Colon {
            self.shift();
            no_anno = false;

            let lt = self.lookahead();
            if lt == TokenKind::Mult || lt == TokenKind::MultAssign {
                if lt == TokenKind::Mult {
                    self.shift();
                } else {
                    // Assume that '*=' meant '*' '='.
                    self.change_lookahead(TokenKind::Assign);
                }
                if self.env.script_assist_parsing {
                    let star = self.intern("*");
                    second = Some(self.nf(|nf| nf.identifier_interned(star, false, -1)));
                }
            } else if !self.error_if_next_token_is_keyword_instead_of_type_expression() {
                second = self.parse_type_expression(mode);
            }
        }

        let result = self.nf(|nf| nf.typed_identifier(first, second, -1));
        self.ast.get_mut::<TypedIdentifier>(result).no_anno = no_anno;
        result
    }

    /// ```text
    /// FunctionDefinition
    ///     'function' FunctionName FunctionCommon
    /// ```
    // java: Parser.java:5320 parseFunctionDefinition(AttributeListNode)
    pub fn parse_function_definition(&mut self, first: Option<NodeId>) -> NodeId {
        self.shift(); // match(FUNCTION_TOKEN)

        let second = self.parse_function_name();
        let ident = self
            .ast
            .get::<crate::ast::FunctionName>(second)
            .identifier
            .expect("asc: function name without identifier");
        let third = self.parse_function_common(Some(ident));
        let file = self.file;
        self.nf(|nf| nf.function_definition(file, first, second, third, -1))
    }

    /// ```text
    /// FunctionName
    ///     Identifier
    ///     'get' lookahead('(')  |  'get' Identifier
    ///     'set' lookahead('(')  |  'set' Identifier
    /// ```
    // java: Parser.java:5350 parseFunctionName()
    pub fn parse_function_name(&mut self) -> NodeId {
        let lt = self.lookahead();
        if lt == TokenKind::Get || lt == TokenKind::Set {
            self.shift();
            if self.lookahead() == TokenKind::LeftParen {
                // `function get(…) {…}`
                let name = self.intern(if lt == TokenKind::Get { "get" } else { "set" });
                let pos = self.pos();
                self.nf(|nf| {
                    let ident = nf.identifier_interned(name, false, pos);
                    nf.function_name(TokenKind::Empty, Some(ident), -1)
                })
            } else {
                let ident = self.parse_identifier();
                self.nf(|nf| nf.function_name(lt, Some(ident), -1))
            }
        } else {
            let ident = self.parse_identifier();
            self.nf(|nf| nf.function_name(TokenKind::Empty, Some(ident), -1))
        }
    }

    /// ```text
    /// ResultSignature
    ///     (':' ('*' | 'void' | TypeExpression[allowIn]))?
    /// ```
    // java: Parser.java:5402 parseResultSignature(boolean[],boolean[])
    fn parse_result_signature(&mut self) -> (Option<NodeId>, Annotation) {
        let mut result = None;
        let mut anno = Annotation {
            no_anno: true,
            void_anno: false,
        };

        if self.lookahead() == TokenKind::Colon {
            anno.no_anno = false;
            self.shift();
            match self.lookahead() {
                TokenKind::Mult => {
                    self.shift();
                    if self.env.script_assist_parsing {
                        let star = self.intern("*");
                        let pos = self.pos();
                        result = Some(self.nf(|nf| nf.identifier_interned(star, false, pos)));
                    }
                }
                TokenKind::MultAssign => {
                    // An error: convert to '=' for (potentially) better
                    // syntax error reporting.
                    self.change_lookahead(TokenKind::Assign);
                }
                TokenKind::Void => {
                    self.shift();
                    anno.void_anno = true;
                }
                _ => {
                    self.error_if_next_token_is_keyword_instead_of_type_expression();
                    result = self.parse_type_expression(Mode::AllowIn);
                }
            }
        }
        (result, anno)
    }

    /// ```text
    /// FunctionSignature
    ///     '(' Parameters ')' ResultSignature
    /// ```
    // java: Parser.java:5457 parseFunctionSignature()
    pub fn parse_function_signature(&mut self) -> NodeId {
        self.match_token(TokenKind::LeftParen);
        let first = self.parse_parameters();
        self.match_token(TokenKind::RightParen);

        let (second, anno) = self.parse_result_signature();

        let pos = self.pos();
        let result = self.nf(|nf| nf.function_signature(first, second, pos));
        let sig = self.ast.get_mut::<FunctionSignature>(result);
        sig.no_anno = anno.no_anno;
        sig.void_anno = anno.void_anno;
        result
    }

    /// ```text
    /// ConstructorSignature
    ///     '(' Parameters ')' ConstructorInitializer
    /// ```
    // java: Parser.java:5493 parseConstructorSignature()
    pub fn parse_constructor_signature(&mut self) -> NodeId {
        self.match_token(TokenKind::LeftParen);
        let first = self.parse_parameters();
        self.match_token(TokenKind::RightParen);

        let (second, anno) = self.parse_constructor_initializer();

        let pos = self.pos();
        let (result, no_anno, void_anno) = if anno.void_anno {
            let r = self.nf(|nf| nf.function_signature(first, None, pos));
            (r, false, true)
        } else {
            let r = self.nf(|nf| nf.constructor_signature(first, second, pos));
            (r, true, false)
        };
        let sig = self.ast.get_mut::<FunctionSignature>(result);
        sig.no_anno = no_anno;
        sig.void_anno = void_anno;
        result
    }

    /// ```text
    /// ConstructorInitializer
    ///     ':' 'void'
    ///     ':' InitializerList SuperInitializer?
    /// ```
    // java: Parser.java:5538 parseConstructorInitializer(boolean[],boolean[])
    fn parse_constructor_initializer(&mut self) -> (Option<NodeId>, Annotation) {
        let mut result = None;
        let mut anno = Annotation {
            no_anno: true,
            void_anno: false,
        };

        if self.lookahead() == TokenKind::Colon {
            self.shift();
            if self.lookahead() == TokenKind::Void {
                // `:void` is allowed, as in Flex 2.0/AS3.
                self.shift();
                anno.no_anno = false;
                anno.void_anno = true;
                return (None, anno);
            }
            result = self.parse_initializer_list();
            if self.lookahead() == TokenKind::Super {
                let sup = self.parse_super_initializer();
                result = Some(self.nf(|nf| nf.list(result, Some(sup), -1)));
            }
        }
        (result, anno)
    }

    /// ```text
    /// SuperInitializer
    ///     'super' Arguments
    /// ```
    // java: Parser.java:5580 parseSuperInitializer()
    fn parse_super_initializer(&mut self) -> NodeId {
        self.shift(); // match(SUPER_TOKEN)

        let pos = self.pos();
        let first = self.nf(|nf| nf.super_expression(None, pos));
        let n = self.parse_arguments(first);

        if !self.ast.is::<CallExpression>(n) {
            self.internal_error("Internal error in parseSuperInitializer()");
        }
        self.nf(|nf| nf.super_statement(n, -1))
    }

    /// ```text
    /// InitializerList
    ///     Initializer,*
    /// ```
    // java: Parser.java:5612 parseInitializerList()
    fn parse_initializer_list(&mut self) -> Option<NodeId> {
        let mut result = None;
        loop {
            if self.lookahead() == TokenKind::Super {
                break;
            }
            let t = self.parse_initializer();
            result = Some(self.nf(|nf| nf.list(result, Some(t), -1)));
            if self.lookahead() != TokenKind::Comma {
                break;
            }
            self.shift();
        }
        result
    }

    /// ```text
    /// Initializer
    ///     Identifier '=' VariableInitialization
    /// ```
    // java: Parser.java:5650 parseInitializer()
    fn parse_initializer(&mut self) -> NodeId {
        let first = self.parse_identifier();

        if self.lookahead() != TokenKind::Assign {
            let pos = query::pos(self.ast, first) as i32;
            self.ctx_error(pos, ErrorCode::ParserDefinitionOrDirectiveExpected, &[]);
        }

        let second = self.parse_variable_initialization(Mode::AllowIn);
        // Java: assignmentExpression(first, ASSIGN, null) dereferences the
        // missing right-hand side (an error was reported above).
        let second = second.expect("asc: NPE: constructor initializer without a value");
        self.nf(|nf| nf.assignment_expression(first, TokenKind::Assign, second, -1))
    }

    /// ```text
    /// Parameters
    ///     (empty) | ParameterList
    /// ```
    // java: Parser.java:5685 parseParameters()
    fn parse_parameters(&mut self) -> Option<NodeId> {
        if self.lookahead() != TokenKind::RightParen {
            self.parse_parameter_list()
        } else {
            None
        }
    }

    /// ```text
    /// ParameterList
    ///     InitializedParameter,* ('...' RestParameter)?
    /// InitializedParameter
    ///     Parameter | Parameter '=' NonAssignmentExpression
    /// ```
    // java: Parser.java:5715 parseParameterList()
    fn parse_parameter_list(&mut self) -> Option<NodeId> {
        let mut result = None;
        loop {
            if self.lookahead() == TokenKind::TripleDot {
                // For an unnamed `...`, Java appends `null` to the list (or
                // throws an NPE positioning a new list on it); the error was
                // reported and the compile fails, so the item is left out.
                if let Some(rest) = self.parse_rest_parameter() {
                    result = Some(self.nf(|nf| nf.parameter_list(result, rest, -1)));
                }
                break;
            }

            let t = self.parse_parameter();
            if self.lookahead() == TokenKind::Assign {
                self.shift();
                let init = self.parse_non_assignment_expression(Mode::AllowIn);
                self.ast.get_mut::<Parameter>(t).init = Some(init);
            }
            result = Some(self.nf(|nf| nf.parameter_list(result, t, -1)));

            if self.lookahead() != TokenKind::Comma {
                break;
            }
            self.shift();
        }
        result
    }

    /// ```text
    /// RestParameter
    ///     '...' Parameter?
    /// ```
    ///
    /// `None` for an unnamed `...` (the NodeFactory reports it).
    // java: Parser.java:5760 parseRestParameter()
    fn parse_rest_parameter(&mut self) -> Option<NodeId> {
        self.shift(); // match(TRIPLEDOT_TOKEN)

        let mut first = None;
        if matches!(
            self.lookahead(),
            TokenKind::Const | TokenKind::Identifier | TokenKind::Get | TokenKind::Set
        ) {
            first = Some(self.parse_parameter());
        }

        let pos = self.pos();
        self.nf(|nf| nf.rest_parameter_opt(first, pos))
    }

    /// ```text
    /// Parameter
    ///     'const'? Identifier (':' TypeSpecification)?
    /// TypeSpecification
    ///     '*' | '*=' (as '*' '=') | TypeExpression[allowIn]
    /// ```
    // java: Parser.java:5798 parseParameter()
    pub fn parse_parameter(&mut self) -> NodeId {
        let mut third = None;
        let mut no_anno = true;

        let mut first = TokenKind::Var;
        if features::HAS_CONSTPARAMETERS && self.lookahead() == TokenKind::Const {
            first = TokenKind::Const;
            self.shift();
        }

        let second = self.parse_identifier();

        if self.lookahead() == TokenKind::Colon {
            no_anno = false;
            self.shift();
            if self.lookahead() == TokenKind::Mult {
                self.shift();
                self.ast.get_mut::<Identifier>(second).auth_orig_type_token = Some(TokenKind::Mult);
            } else if self.lookahead() == TokenKind::MultAssign {
                // Morph into an ordinary looking initializer.
                self.change_lookahead(TokenKind::Assign);
                self.ast.get_mut::<Identifier>(second).auth_orig_type_token =
                    Some(TokenKind::MultAssign);
            } else if !self.error_if_next_token_is_keyword_instead_of_type_expression() {
                third = self.parse_type_expression(Mode::AllowIn);
            }
        }

        let result = self.nf(|nf| nf.parameter(first, Some(second), third, None, -1));
        self.ast.get_mut::<Parameter>(result).no_anno = no_anno;
        result
    }

    /// Reports a reserved word where a type expression or identifier was
    /// expected (and skips it); `true` when it did.
    // java: Parser.java:5854 errorIfNextTokenIsKeywordInsteadOfTypeExpression()
    pub fn error_if_next_token_is_keyword_instead_of_type_expression(&mut self) -> bool {
        let lt = self.lookahead();

        if lt == TokenKind::Void {
            self.error_args(
                ParseError::Syntax,
                ErrorCode::ParserKeywordInsteadOfTypeExpr,
                lt.class_name(),
                "",
            );
            self.match_token(TokenKind::Void);
            true
        } else if lt != TokenKind::Identifier && super::in_xml_token_set(lt) {
            self.error_args(
                ParseError::Syntax,
                ErrorCode::ParserKeywordInsteadOfTypeExpr,
                lt.class_name(),
                "",
            );
            let lt = self.lookahead();
            if super::in_xml_token_set(lt) {
                self.shift();
            } else {
                self.match_token(lt);
            }
            true
        } else if self.dialect(8) && lt == TokenKind::Identifier && self.current_token_is("Object")
        {
            self.error(ErrorCode::ColonObjectAnnoOutOfService);
            true
        } else {
            false
        }
    }

    /// ```text
    /// ClassDefinition
    ///     'class' ClassName Inheritance Block
    /// ```
    // java: Parser.java:5891 parseClassDefinition(AttributeListNode,int)
    pub fn parse_class_definition(&mut self, attrs: Option<NodeId>, mode: Mode) -> NodeId {
        let _ = mode;
        self.shift(); // match(CLASS_TOKEN)

        let last = self.block_kind_stack.last().copied();
        if last != Some(TokenKind::Package) && last != Some(TokenKind::Empty) {
            self.error(ErrorCode::InvalidClassNesting);
        }

        self.block_kind_stack.push(TokenKind::Class);

        let first = self.parse_class_name();
        let ClassName {
            pkgname,
            ident,
            non_nullable,
        } = *self.ast.get::<ClassName>(first);
        let ident = ident.expect("asc: class name without identifier");

        let temp_class_name = self.current_class_name;
        self.current_class_name = Some(self.ast.get::<Identifier>(ident).name);

        let file = self.file;
        if pkgname.is_some() {
            self.nf(|nf| nf.start_package(file, None, pkgname, -1));
        }

        self.nf(|nf| nf.start_class_defs());
        let second = self.parse_inheritance();
        let mut third = self.parse_block(None);

        if third.is_none() {
            // The class had an empty body: an empty list represents `{ }`.
            third = Some(self.nf(|nf| nf.statement_list_concat(None, None)));
        }

        let result =
            self.nf(|nf| nf.class_definition(file, attrs, ident, second, third, non_nullable, -1));
        self.block_kind_stack.pop();
        self.current_class_name = temp_class_name;

        if pkgname.is_some() {
            self.nf(|nf| nf.finish_package(file, None, -1));
        }
        result
    }

    /// ```text
    /// ClassName
    ///     CompoundName (('!' | '?')[es4_nullability])?
    /// CompoundName
    ///     Identifier | CompoundName '.' Identifier
    /// ```
    // java: Parser.java:5953 parseClassName()
    fn parse_class_name(&mut self) -> NodeId {
        let mut first = self.parse_identifier();

        let result = if features::HAS_COMPOUNDCLASSNAMES {
            // QUIRK: `isDefinition = true` makes the last collected
            // identifier the "definition part", so `class a.b.C` is put in
            // package `a`.
            let mut list = None;
            while self.lookahead() == TokenKind::Dot {
                self.shift();
                list = Some(self.nf(|nf| nf.package_identifiers(list, first, true, -1)));
                first = self.parse_identifier();
            }
            self.nf(|nf| {
                let pkgname = list.map(|l| nf.package_name_from_ids(l, -1));
                nf.class_name(pkgname, Some(first), -1)
            })
        } else {
            self.nf(|nf| nf.class_name(None, Some(first), -1))
        };

        if self.opts.es4_nullability {
            if self.lookahead() == TokenKind::Not {
                self.shift();
                self.ast.get_mut::<ClassName>(result).non_nullable = true;
            } else if self.lookahead() == TokenKind::QuestionMark {
                // Classes are nullable by default.
                self.shift();
            }
        }
        result
    }

    /// ```text
    /// Inheritance
    ///     ('extends' TypeExpression[allowIn])? ('implements' TypeExpressionList)?
    /// ```
    // java: Parser.java:6009 parseInheritance()
    fn parse_inheritance(&mut self) -> Option<NodeId> {
        let mut first = None;
        let mut second = None;

        if self.lookahead() == TokenKind::Extends {
            self.shift();
            first = Some(self.parse_typename());
        }

        if self.lookahead() == TokenKind::Implements {
            self.shift();
            second = Some(self.parse_typename_list());
        }

        if first.is_some() || second.is_some() {
            Some(self.nf(|nf| nf.inheritance(first, second, -1)))
        } else {
            None
        }
    }

    /// ```text
    /// InterfaceDefinition
    ///     'interface' ClassName ('extends' TypeNameList)? Block
    /// ```
    // java: Parser.java:6086 parseInterfaceDefinition(AttributeListNode,int)
    pub fn parse_interface_definition(&mut self, attrs: Option<NodeId>, mode: Mode) -> NodeId {
        let _ = mode;
        self.shift(); // match(INTERFACE_TOKEN)

        self.block_kind_stack.push(TokenKind::Interface);

        let first = self.parse_class_name();
        let ClassName { pkgname, ident, .. } = *self.ast.get::<ClassName>(first);
        let ident = ident.expect("asc: interface name without identifier");

        let file = self.file;
        if pkgname.is_some() {
            self.nf(|nf| nf.start_package(file, None, pkgname, -1));
        }

        let mut second = None;
        if self.lookahead() == TokenKind::Extends {
            self.shift();
            second = Some(self.parse_typename_list());
        }

        let third = self.parse_block(None);
        let result = self.nf(|nf| nf.interface_definition(file, attrs, ident, second, third, -1));

        self.block_kind_stack.pop();

        if pkgname.is_some() {
            self.nf(|nf| nf.finish_package(file, None, -1));
        }
        result
    }

    /// ```text
    /// NamespaceDefinition
    ///     'namespace' Identifier ('=' (String | SimpleTypeIdentifier | AssignmentExpression[allowIn]))?
    /// ConfigNamespaceDefinition
    ///     'config' 'namespace' Identifier
    /// ```
    // java: Parser.java:6136 parseNamespaceDefinition(AttributeListNode)
    pub fn parse_namespace_definition(&mut self, first: Option<NodeId>) -> NodeId {
        self.shift(); // match(NAMESPACE_TOKEN)

        let second = self.parse_identifier();

        let config = self.intern("config");
        let is_config = first.is_some_and(|f| {
            self.ast.get::<crate::ast::AttributeList>(f).items.len() == 1
                && query::has_attribute(self.ast, f, config)
        });

        if is_config {
            // The attribute list is not passed on ("pointless complexity
            // abounds").
            let result = self.nf(|nf| nf.config_namespace_definition(None, second, -1));
            let name_node = self.ast.get::<NamespaceDefinition>(result).name;
            let name = self.ast.get::<Identifier>(name_node).name;
            self.config_namespaces
                .last_mut()
                .expect("asc: config_namespaces is empty")
                .insert(name);
            result
        } else {
            let mut third = None;
            if self.lookahead() == TokenKind::Assign {
                self.shift();
                if self.opts.es4_nullability {
                    if self.lookahead() == TokenKind::StringLiteral {
                        self.shift();
                        let (text, single) = self.string_token_text();
                        let pos = self.pos();
                        third = Some(self.nf(|nf| nf.literal_string_quoted(text, pos, single)));
                    } else {
                        third = Some(self.parse_simple_type_identifier());
                    }
                } else {
                    third = Some(self.parse_assignment_expression(Mode::AllowIn));
                }
            }
            self.nf(|nf| nf.namespace_definition(first, second, third, -1))
        }
    }

    /// ```text
    /// PackageDefinition
    ///     'package' PackageName? Block
    /// ```
    ///
    /// Inserts the synthetic `use namespace AS3`, `-use` namespaces and the
    /// `__AS3__.vec.Vector` import after the start marker, in Java's order.
    /// `None` after an erroneously nested package (reported).
    // java: Parser.java:6221 parsePackageDefinition()
    pub fn parse_package_definition(&mut self) -> Option<NodeId> {
        if self.within_package {
            self.error(ErrorCode::NestedPackage);
        }
        self.within_package = true;

        // Init the default xml namespace.
        self.ast.nf.dxns = None;

        self.block_kind_stack.push(TokenKind::Package);

        self.shift(); // match(PACKAGE_TOKEN)

        let conf_ns = self
            .config_namespaces
            .last()
            .expect("asc: config_namespaces is empty")
            .clone();
        self.config_namespaces.push(conf_ns);

        let has_packagename = self.lookahead() != TokenKind::LeftBrace;
        let first = if has_packagename {
            Some(self.parse_package_name(false))
        } else {
            None
        };

        let file = self.file;
        self.nf(|nf| nf.start_package(file, None, first, -1));

        // Synthetic use directives must be created between start and
        // finishPackage, so their pkgdef is set.
        let as3_use_directive = self.generate_as3_use_directive();
        let mut use_directives = Vec::new();
        for name in self.opts.use_namespaces.clone() {
            use_directives.push(self.generate_use_directive(name));
        }

        let import_directive = if self.opts.es4_vectors {
            Some(self.generate_vector_import())
        } else {
            None
        };

        let block = self.parse_block(None);
        let result = self.nf(|nf| nf.finish_package(file, block, -1));

        // "Use/import statement ordering matters" (Java comment). An earlier
        // insert at 1 ends up after a later one.
        if let Some(result) = result {
            let stmts = self
                .ast
                .get::<crate::ast::PackageDefinition>(result)
                .statements
                .expect("asc: package without statements");
            let items = &mut self.ast.get_mut::<StatementList>(stmts).items;
            // After the first statement, the package start marker.
            if self.opts.dialect == 10 {
                items.insert(1, Some(as3_use_directive));
            }
            // The import goes after the use directives when there is no
            // package name…
            if !has_packagename && let Some(import) = import_directive {
                items.insert(1, Some(import));
            }
            for &u in &use_directives {
                items.insert(1, Some(u));
            }
            // …and before them otherwise ("why? who knows...").
            if has_packagename && let Some(import) = import_directive {
                items.insert(1, Some(import));
            }
        }

        self.block_kind_stack.pop();
        self.config_namespaces.pop();

        self.within_package = false;
        result
    }

    /// ```text
    /// PackageName
    ///     String | PackageIdentifier
    /// PackageIdentifier
    ///     Identifier | PackageIdentifier '.' PropertyIdentifier
    /// ```
    // java: Parser.java:6365 parsePackageName(boolean)
    pub fn parse_package_name(&mut self, is_definition: bool) -> NodeId {
        if self.lookahead() == TokenKind::StringLiteral {
            self.shift();
            let (text, single) = self.string_token_text();
            let pos = self.pos();
            self.nf(|nf| {
                let first = nf.literal_string_quoted(text, pos, single);
                nf.package_name(first, -1)
            })
        } else {
            let ident = self.parse_identifier();
            let mut first = self.nf(|nf| nf.package_identifiers(None, ident, is_definition, -1));
            while self.lookahead() == TokenKind::Dot {
                self.shift();
                let ident = self.parse_property_identifier();
                first = self.nf(|nf| nf.package_identifiers(Some(first), ident, is_definition, -1));
            }
            self.nf(|nf| nf.package_name_from_ids(first, -1))
        }
    }
}

#[cfg(test)]
#[path = "c3_tests.rs"]
mod tests;
