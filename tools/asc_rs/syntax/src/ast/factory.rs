// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of NodeFactory.java
//!
//! The NodeFactory (DESIGN.md §2.3, §3): it drives desugarings and builds
//! synthetic nodes, so it is ported faithfully (owner: C4).
//!
//! # Shape
//!
//! - [`NodeFactory`] is the Java object's state. Java keeps one factory per
//!   session (`ContextStatics.nodeFactory`) and re-targets it with
//!   `setContext(cx)`; ours lives in [`Ast::nf`] and
//!   [`NodeFactory::set_context`] sets the current file.
//! - [`Nf`] is the split borrow the constructors run on: the AST, the
//!   interner, the few `Context` values the factory reads
//!   ([`FactoryEnv`]), and the context callbacks ([`FactoryHost`]). Parser and passes
//!   build one with `Nf { ast, atoms, env, host }`.
//! - Each constructor allocates its nodes in Java's evaluation order (Java
//!   evaluates call arguments left to right), so node ids follow the order
//!   of the Java `new`s. Ids never reach the output, but the order makes
//!   traces comparable.
//!
//! # Overloads (NAMING.md R3, R8)
//!
//! - `x(…)` / `x(…, int pos)` pairs are one fn with `pos: i32`; pass `-1`
//!   where Java used the short form.
//! - Subtype overloads: `get_expression_from_ident`, `set_expression_from_get`,
//!   `identifier_from_ident`, `package_name_from_ids`,
//!   `statement_list_concat`, `literal_number_int`, `literal_string_interned`,
//!   `identifier_interned`; `literalString(String, int, boolean)` is
//!   `literal_string_quoted`. Java picks the overload from the *static*
//!   argument type, and so do the calls in this file: for example
//!   `statementList(null, null)` in `program` is the
//!   `(StatementListNode, StatementListNode)` overload.
//! - Java `Context cx` parameters are `cx: FileId`: that node's
//!   [`super::Node::file`] (Java `node.cx`).
//! - `String` parameters are [`Atom`]s (the parser interns them); `int op`/
//!   `int kind` token classes are [`TokenKind`].
//!
//! # Feature flags and statics
//!
//! `Features.TRANSLATE_COMPOUND_NAMES` (true), `USE_DEFINED_NAME_AS_INTERNAL_NAME`,
//! `SPECIAL_FUNCTION_SYNTAX` and `COMPILE_TIME_IF` (false) are constants in
//! asc, and `ContextStatics.omitTrace` is never set by asc (only by the Flex
//! compiler), so their dead branches are not ported.

use super::query;
use super::*;
use crate::diag::ErrorCode;
use crate::idx::{Atom, FileId, Interner, LookupMap, LookupSet, NodeId, ObjId, RefId, TypeInfoId};
use crate::jvm::Wtf8Buf;
use crate::token::TokenKind;

/// What `NodeFactory` reads from its `Context` besides the AST.
#[derive(Copy, Clone, Debug)]
pub struct FactoryEnv {
    /// `cx.noType()` (the `*` type).
    pub no_type: ObjId,
    /// `cx.noType().getDefaultTypeInfo()`.
    pub no_type_ti: TypeInfoId,
    /// `cx.intType()`.
    pub int_type: ObjId,
    /// `cx.scriptAssistParsing` (an authoring-tool mode; false for asc).
    pub script_assist_parsing: bool,
    /// `cx.statics.es4_numerics`.
    pub es4_numerics: bool,
}

/// The `Context` services the factory and the parser call back into.
///
/// asc_syntax sits below asc_sema, so the semantic side (`Cx`) implements
/// this; the calls happen at the same points as in Java, which keeps the
/// order of diagnostics and of semantic allocations (the AS3 namespace is
/// first created while parsing, see [`FactoryHost::as3_reference`]).
pub trait FactoryHost {
    /// `cx.error(pos, code)`.
    // java: Context.java:251 error(int,int)
    fn error(&mut self, pos: i32, code: ErrorCode);
    /// `cx.parser.error(code)`: reported at the parser's current position.
    // java: Parser.java:262 error(int)
    fn parser_error(&mut self, code: ErrorCode);
    /// `new ReferenceValue(ctx, null, name, ctx.AS3Namespace())` followed by
    /// `setIsAttributeIdentifier(false)`, for `Parser.generateAs3UseDirective`.
    /// Creates the AS3 namespace on first use, as Java does.
    // java: Parser.java:6210 generateAs3UseDirective(Context) (ReferenceValue construction)
    fn as3_reference(&mut self, name: Atom) -> RefId;

    /// Records a diagnostic the parser or scanner built itself (their
    /// `error` methods format the message and resolve the location from the
    /// scanner's input, then call `ctx.localizedError`; `ctx.error(pos, code,
    /// args…)` from the parser comes here too, with `loc: None`).
    ///
    /// Additive (C1). The default panics: every host that drives the parser
    /// must implement it (`Cx`: push into the session's diagnostics).
    // java: Context.java:492 localizedError(String,int,int,String,String,int)
    fn report_diagnostic(&mut self, d: crate::diag::Diagnostic) {
        panic!("asc: this FactoryHost cannot record parser diagnostics: {d}")
    }

    /// `ctx.errorCount()`: the session-wide error count (the parser only
    /// reports "extra characters after the end of the program" as a first
    /// error). Additive (C1); the default panics like [`Self::report_diagnostic`].
    // java: Context.java:798 errorCount()
    fn error_count(&self) -> u32 {
        panic!("asc: this FactoryHost cannot count errors")
    }

    /// The services `include` needs (`ctx.path()`, the include trail, file
    /// reading, `new Context(ctx.statics)`); `None` when the host cannot
    /// read included files (the parser then reports `include` as
    /// unported). Additive (C3).
    // java: Parser.java:4756 parseIncludeDirective() (its Context/File services)
    fn includes(&mut self) -> Option<&mut dyn crate::parser::IncludeHost> {
        None
    }
}

/// Java `NodeFactory` state (one per session, in [`Ast::nf`]).
#[derive(Debug, Default)]
pub struct NodeFactory {
    /// The current context (`setContext`): the file new nodes belong to.
    pub cx: Option<FileId>,
    /// The set of dot expressions treated as a single name (lookup only).
    pub compound_names: LookupSet<Atom>,
    pub has_arguments: bool,
    pub has_rest: bool,
    pub has_unnamed_package: bool,
    pub has_dxns: bool,
    /// A `PackageDefinitionNode`.
    pub current_package: Option<NodeId>,
    /// A `StatementListNode` of the `use` directives in effect.
    pub use_stmts: Option<NodeId>,
    /// A `DefaultXMLNamespaceNode`.
    pub dxns: Option<NodeId>,
    pub create_default_doc_comments: bool,
    /// `ObjectList<ObjectList<ClassDefinitionNode>>`.
    pub clsdefs_sets: Vec<Vec<NodeId>>,
    pub needs_prototype_ns: bool,
    /// `TreeMap<String,Integer>`, only looked up: next suffix per function
    /// name for internal names.
    pub fun_names: LookupMap<Atom, i32>,
    /// `TreeMap<String,PackageDefinitionNode>`, only looked up.
    pub pkg_names: LookupMap<Atom, NodeId>,
    /// `ObjectList<PackageDefinitionNode>`: packages in definition order.
    pub pkg_defs: Vec<NodeId>,
    /// `TreeMap<String,Integer>`, only looked up.
    pub namespace_names: LookupMap<Atom, i32>,
    /// The shared `EmptyStatementNode` (Java's static singleton), created on
    /// first use.
    pub empty_statement: Option<NodeId>,
}

impl NodeFactory {
    // java: NodeFactory.java:81 init(ObjectList<String>)
    pub fn init(&mut self, names: &[Atom]) {
        for &n in names {
            self.compound_names.insert(n);
        }
    }

    // java: NodeFactory.java:87 createDefaultDocComments(boolean)
    pub fn create_default_doc_comments(&mut self, val: bool) {
        self.create_default_doc_comments = val;
    }

    // java: NodeFactory.java:2591 setContext(Context)
    pub fn set_context(&mut self, cx: FileId) {
        self.cx = Some(cx);
    }

    // java: NodeFactory.java:366 StartClassDefs()
    pub fn start_class_defs(&mut self) {
        self.clsdefs_sets.push(Vec::new());
        self.needs_prototype_ns = true;
    }

    // java: NodeFactory.java:372 FinishClassDefs()
    pub fn finish_class_defs(&mut self) {
        self.clsdefs_sets
            .pop()
            .expect("asc: FinishClassDefs without StartClassDefs");
    }

    // java: NodeFactory.java:377 classNeedsPrototypeNamespace()
    pub fn class_needs_prototype_namespace(&mut self) -> bool {
        let temp = self.needs_prototype_ns;
        self.needs_prototype_ns = false;
        temp
    }
}

/// The borrowed view the factory constructors run on.
pub struct Nf<'a> {
    pub ast: &'a mut Ast,
    pub atoms: &'a mut Interner,
    pub env: &'a FactoryEnv,
    pub host: &'a mut dyn FactoryHost,
}

/// `NumberUsage.use_*` (the `UseNumericNode.numeric_mode` values).
mod number_usage {
    pub const USE_NUMBER: i32 = 0;
    pub const USE_DECIMAL: i32 = 1;
    pub const USE_DOUBLE: i32 = 2;
    pub const USE_INT: i32 = 3;
    pub const USE_UINT: i32 = 4;
    /// `NumberUsage.round_*` (the `UseRoundingNode.mode` values).
    pub const ROUND_CEILING: i32 = 0;
    pub const ROUND_UP: i32 = 1;
    pub const ROUND_HALF_UP: i32 = 2;
    pub const ROUND_HALF_EVEN: i32 = 3;
    pub const ROUND_HALF_DOWN: i32 = 4;
    pub const ROUND_DOWN: i32 = 5;
    pub const ROUND_FLOOR: i32 = 6;
    /// `NumberUsage.roundingModeName`.
    pub const ROUNDING_MODE_NAME: [&str; 7] = [
        "CEILING",
        "UP",
        "HALF_UP",
        "HALF_EVEN",
        "HALF_DOWN",
        "DOWN",
        "FLOOR",
    ];
    /// `UseNumericNode.numeric_mode_names`.
    pub const NUMERIC_MODE_NAMES: [&str; 5] = ["Number", "decimal", "double", "int", "uint"];
}

impl Nf<'_> {
    /// Allocates a node in the factory's current context, like a Java
    /// `new XxxNode(…)` (position `-1` unless the constructor sets one).
    // java: n/a — the `new XxxNode(…)` allocation every factory method does
    pub fn alloc(&mut self, pos: i32, kind: NodeKind) -> NodeId {
        let file = self
            .ast
            .nf
            .cx
            .expect("asc: NodeFactory used without a context");
        self.ast.alloc(file, pos, kind)
    }

    /// Allocates a node that Java gives an explicit `Context` (`node.cx`).
    // java: n/a — allocation for constructors that take `Context cx`
    pub fn alloc_in(&mut self, cx: FileId, pos: i32, kind: NodeKind) -> NodeId {
        self.ast.alloc(cx, pos, kind)
    }

    // -----------------------------------------------------------------------
    // Private helpers (Java constructors and repeated idioms)

    /// `new XxxNode(…)` then `node.setPositionNonterminal(expr, pos)`.
    // java: n/a — `new` + Node.java:290 setPositionNonterminal(Node,int)
    fn alloc_nonterminal(&mut self, kind: NodeKind, expr: Option<NodeId>, pos: i32) -> NodeId {
        let id = self.alloc(-1, kind);
        query::set_position_nonterminal(self.ast, id, expr, pos);
        id
    }

    /// `new XxxNode(…)` then `node.setPositionTerminal(pos)`.
    // java: n/a — `new` + Node.java:311 setPositionTerminal(int)
    fn alloc_terminal(&mut self, kind: NodeKind, pos: i32) -> NodeId {
        let id = self.alloc(-1, kind);
        query::set_position_terminal(self.ast, id, pos);
        id
    }

    /// `name == "lit"` on interned Java strings (`ARGUMENTS == node.name`).
    // java: n/a — identity comparison of an interned string with a literal
    fn is_atom(&self, name: Atom, lit: &str) -> bool {
        self.atoms.get(lit) == Some(name)
    }

    /// `if (ARGUMENTS == name) this.has_arguments = true;`
    // java: n/a — shared tail of identifier(…) and qualifiedIdentifier(…)
    fn note_arguments(&mut self, name: Atom) {
        if self.is_atom(name, "arguments") {
            self.ast.nf.has_arguments = true;
        }
    }

    /// `new IdentifierNode(name, intern, pos)`: sets `IS_ANY` for `*`.
    /// (Java compares the parameter by identity with the interned `"*"`;
    /// every in-scope caller passes interned names, so this is `==`.)
    // java: IdentifierNode.java:46 IdentifierNode(String,boolean,int)
    fn new_identifier(
        &mut self,
        name: Atom,
        qualified: Option<Option<NodeId>>,
        pos: i32,
    ) -> NodeId {
        let ident = Identifier {
            name,
            r#ref: None,
            auth_orig_type_token: None,
        };
        let kind = match qualified {
            None => NodeKind::Identifier(ident),
            // java: QualifiedIdentifierNode.java:31 QualifiedIdentifierNode(Node,String,int)
            Some(qualifier) => NodeKind::QualifiedIdentifier(QualifiedIdentifier {
                ident,
                qualifier,
                is_config_name: false,
            }),
        };
        let id = self.alloc(pos, kind);
        if self.is_atom(name, "*") {
            self.ast[id].flags.insert(NodeFlags::IS_ANY);
        }
        id
    }

    /// `DefinitionNode(pkgdef, attrs, pos)` with `pkgdef = current_package`.
    // java: n/a — DefinitionNode.java:37 DefinitionNode(PackageDefinitionNode,AttributeListNode,int) with current_package
    fn def_common(&self, attrs: Option<NodeId>) -> DefCommon {
        DefCommon {
            attrs,
            meta_data: None,
            pkgdef: self.ast.nf.current_package,
        }
    }

    /// `stmt instanceof StatementListNode ? stmt : statementList(null, stmt)`
    /// for a non-null `stmt` (do/while/with/if/for bodies).
    // java: n/a — the body-wrapping idiom of doStatement, ifStatement, forStatement, …
    fn wrap_statement(&mut self, stmt: Option<NodeId>) -> Option<NodeId> {
        match stmt {
            Some(s) if !self.ast.is::<StatementList>(s) => {
                Some(self.statement_list(None, Some(s), -1))
            }
            other => other,
        }
    }

    /// The `ClassDefinitionNode` constructor for the four class-like kinds.
    // java: ClassDefinitionNode.java:76 ClassDefinitionNode(Context,PackageDefinitionNode,AttributeListNode,IdentifierNode,Node,ListNode,StatementListNode)
    #[allow(clippy::too_many_arguments)]
    fn new_class_definition(
        &mut self,
        cx: FileId,
        tag: NodeTag,
        attrs: Option<NodeId>,
        name: NodeId,
        baseclass: Option<NodeId>,
        interfaces: Option<NodeId>,
        statements: Option<NodeId>,
    ) -> NodeId {
        let used_namespaces = self.ast.new_ns_list();
        let used_def_namespaces = self.ast.new_ns_list();
        let namespaces = self.ast.new_ns_list();
        let payload = Box::new(ClassDefinition {
            def: self.def_common(attrs),
            name,
            statements,
            baseclass,
            baseref: None,
            interfaces,
            r#ref: None,
            fexprs: None,
            clsdefs: None,
            instanceinits: None,
            staticfexprs: None,
            var_count: 0,
            temp_count: 0,
            cframe: None,
            iframe: None,
            is_dynamic: 0,
            debug_name: None,
            package_name: Atom::EMPTY,
            owns_cframe: false,
            needs_init: false,
            deferred_subclasses: None,
            init: None,
            needs_prototype_ns: true,
            version: -1,
            imported_names: None,
            used_namespaces,
            used_def_namespaces,
            private_namespace: None,
            default_namespace: None,
            public_namespace: None,
            protected_namespace: None,
            static_protected_namespace: None,
            is_default_nullable: true,
            state: ClassState::Init,
            namespaces,
        });
        let kind = match tag {
            NodeTag::ClassDefinition => NodeKind::ClassDefinition(payload),
            NodeTag::InterfaceDefinition => NodeKind::InterfaceDefinition(payload),
            NodeTag::BinaryClassDef => NodeKind::BinaryClassDef(payload),
            NodeTag::BinaryInterfaceDefinition => NodeKind::BinaryInterfaceDefinition(payload),
            _ => unreachable!("asc: not a class definition tag: {tag:?}"),
        };
        self.alloc_in(cx, -1, kind)
    }

    /// `identifier = qualifiedIdentifier(attrs, identifier.name, identifier.pos())`.
    // java: n/a — the name fix-up of classDefinition/functionDefinition/variableBinding (NodeFactory.java:400)
    fn qualify_name(&mut self, attrs: Option<NodeId>, identifier: NodeId) -> NodeId {
        let name = self.ast.get::<Identifier>(identifier).name;
        let pos = query::pos(self.ast, identifier) as i32;
        self.qualified_identifier(attrs, name, pos)
    }

    /// The `ProgramNode` constructor plus the field initializers.
    // java: ProgramNode.java:64 ProgramNode(Context,StatementListNode)
    fn new_program(&mut self, statements: Option<NodeId>) -> Program {
        let pkgdefs = self.ast.new_node_list();
        let imports = self.ast.new_node_list();
        let used_def_namespaces = self.ast.new_ns_list();
        Program {
            statements,
            fexprs: None,
            clsdefs: None,
            pkgdefs,
            imports,
            temp_count: 0,
            var_count: 0,
            blocks: None,
            has_unnamed_package: false,
            frame: None,
            import_frame: None,
            default_namespace: None,
            public_namespace: None,
            state: ProgramState::Inheritance,
            used_def_namespaces,
            import_def_unresolved: self.ast.new_ref_set(),
            package_unresolved: self.ast.new_ref_set(),
            ns_unresolved: self.ast.new_ref_set(),
            fa_unresolved: self.ast.new_ref_set(),
            ce_unresolved: self.ast.new_ref_set(),
            body_unresolved: self.ast.new_ref_set(),
            rt_unresolved: self.ast.new_ref_set(),
        }
    }

    /// The shared tail of `program`/`binaryProgram`: `pkgdefs.addAll(pkg_defs)`
    /// and `has_unnamed_package`.
    // java: n/a — NodeFactory.java:1776-1777 / :1799-1800
    fn fill_program(&mut self, node: NodeId) {
        let pkgdefs = self.ast.get::<Program>(node).pkgdefs;
        let defs = self.ast.nf.pkg_defs.clone();
        self.ast.node_lists[pkgdefs].extend(defs);
        let has_unnamed_package = self.ast.nf.has_unnamed_package;
        self.ast.get_mut::<Program>(node).has_unnamed_package = has_unnamed_package;
    }

    /// A default `DocCommentNode` for `def`:
    /// `dcn = docComment(literalArray(null), pos); dcn.def = def; dcn.is_default = true`.
    // java: n/a — NodeFactory.java:1986-1989 / :2015-2018
    fn default_doc_comment(&mut self, def: NodeId, pos: i32) -> NodeId {
        let data = self.literal_array(None, -1);
        let dcn = self.doc_comment(Some(data), pos);
        let doc = self.ast.get_mut::<DocComment>(dcn);
        doc.meta.def = Some(def);
        doc.is_default = true;
        dcn
    }

    // -----------------------------------------------------------------------
    // Nodes

    // java: NodeFactory.java:98 argumentList(ArgumentListNode,Node,int) + :93
    pub fn argument_list(
        &mut self,
        list: Option<NodeId>,
        item: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        let mut item = item;
        if let Some(it) = item.filter(|&it| query::is_identifier(self.ast, it)) {
            let get = self.get_expression_from_ident(it, -1);
            item = Some(self.member_expression(None, get, pos));
        }

        match list {
            Some(list) => {
                self.ast.get_mut::<ArgumentList>(list).items.push(item);
                list
            }
            None => {
                // `new ArgumentListNode(item, 0)`
                let kind = NodeKind::ArgumentList(Box::new(ArgumentList {
                    items: vec![item],
                    expected_types: None,
                    decl_styles: None,
                    is_bracket_selector: false,
                }));
                self.alloc_nonterminal(kind, item, pos)
            }
        }
    }

    // java: NodeFactory.java:125 assignmentExpression(Node,int,Node,int) + :120
    pub fn assignment_expression(
        &mut self,
        lhs: NodeId,
        op: TokenKind,
        rhs: NodeId,
        pos: i32,
    ) -> NodeId {
        let (mut lhs, mut op, mut rhs) = (lhs, op, rhs);
        let mut is_constinit = false;

        if op == TokenKind::Const {
            op = TokenKind::Assign;
            is_constinit = true;
        }

        let prev_op = op;

        if op != TokenKind::Assign {
            // Strip parentheses off the lhs expression; these cause trouble
            // in the operator-assignment variants, when an obfuscated
            // MemberExpression gets re-used on both sides of the assignment.
            while query::is_list(self.ast, lhs) && self.ast.get::<List>(lhs).items.len() == 1 {
                lhs = self.ast.get::<List>(lhs).items[0].expect("asc: NPE: null list item");
            }

            op = match op {
                TokenKind::MultAssign => TokenKind::Mult,
                TokenKind::DivAssign => TokenKind::Div,
                TokenKind::ModulusAssign => TokenKind::Modulus,
                TokenKind::PlusAssign => TokenKind::Plus,
                TokenKind::MinusAssign => TokenKind::Minus,
                TokenKind::LeftShiftAssign => TokenKind::LeftShift,
                TokenKind::RightShiftAssign => TokenKind::RightShift,
                TokenKind::UnsignedRightShiftAssign => TokenKind::UnsignedRightShift,
                TokenKind::BitwiseAndAssign => TokenKind::BitwiseAnd,
                TokenKind::BitwiseXorAssign => TokenKind::BitwiseXor,
                TokenKind::BitwiseOrAssign => TokenKind::BitwiseOr,
                TokenKind::LogicalAndAssign => TokenKind::LogicalAnd,
                TokenKind::LogicalXorAssign => TokenKind::LogicalXor,
                TokenKind::LogicalOrAssign => TokenKind::LogicalOr,
                _ => TokenKind::Error,
            };

            // `lhs` now sits under both the binary expression and the set
            // expression (PORTING.md §2.1 A9).
            rhs = self.binary_expression(op, lhs, rhs, -1);
        }

        let node = if query::is_member_expression(self.ast, lhs) {
            // Put the assignment expression in the slot part of the member expr.
            let MemberExpression { base, selector, .. } = *self.ast.get::<MemberExpression>(lhs);
            if query::is_get_expression(self.ast, selector) {
                if query::is_indexed_member_expression(self.ast, lhs) {
                    let args = self.argument_list(None, Some(rhs), -1);
                    let set = self.set_expression_from_get(selector, Some(args), is_constinit, -1);
                    self.indexed_member_expression(base, set, -1)
                } else {
                    let args = self.argument_list(None, Some(rhs), -1);
                    let rhs_pos = query::pos(self.ast, rhs) as i32;
                    let set =
                        self.set_expression_from_get(selector, Some(args), is_constinit, rhs_pos);
                    self.member_expression(base, set, -1)
                }
            } else {
                self.error(
                    pos,
                    ErrorCode::AssignmentTargetNotRefVal as i32,
                    Atom::EMPTY,
                )
            }
        } else {
            let args = self.argument_list(None, Some(rhs), -1);
            let set = self.set_expression(lhs, Some(args), is_constinit, -1);
            self.member_expression(None, set, -1)
        };

        // required by flash pro
        if self.env.script_assist_parsing {
            // QUIRK: Java casts first, so an ErrorNode here is a
            // ClassCastException.
            let expr_node = self.ast.get_mut::<MemberExpression>(node);
            if prev_op != op {
                expr_node.auth_orig_token = Some(prev_op);
            }
        }
        query::set_position_nonterminal(self.ast, node, Some(lhs), pos);
        node
    }

    // java: NodeFactory.java:214 attributeList(Node,AttributeListNode,int) + :209
    pub fn attribute_list(&mut self, item: NodeId, list: Option<NodeId>, pos: i32) -> NodeId {
        match list {
            Some(list) => {
                self.ast.get_mut::<AttributeList>(list).items.push(item);
                list
            }
            None => {
                let kind = NodeKind::AttributeList(Box::new(AttributeList::new(item)));
                self.alloc_nonterminal(kind, Some(item), pos)
            }
        }
    }

    // java: NodeFactory.java:235 binaryExpression(int,Node,Node,int) + :230
    pub fn binary_expression(
        &mut self,
        op: TokenKind,
        lhs: NodeId,
        rhs: NodeId,
        pos: i32,
    ) -> NodeId {
        let kind = NodeKind::BinaryExpression(BinaryExpression {
            lhs,
            rhs,
            op,
            slot: None,
            lhstype: None,
            rhstype: None,
            number_usage: None,
            void_result: false,
        });
        self.alloc_nonterminal(kind, Some(lhs), pos)
    }

    // java: NodeFactory.java:247 block(AttributeListNode,StatementListNode,int) + :242
    pub fn block(
        &mut self,
        attributes: Option<NodeId>,
        statements: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        let kind = NodeKind::Block(BlockStmt {
            attributes,
            statements,
        });
        self.alloc_nonterminal(kind, attributes, pos)
    }

    // java: NodeFactory.java:259 breakStatement(IdentifierNode,int) + :254
    pub fn break_statement(&mut self, id: Option<NodeId>, pos: i32) -> NodeId {
        let kind = NodeKind::BreakStatement(BreakStatement { id, loop_index: 0 });
        self.alloc_terminal(kind, pos)
    }

    // java: NodeFactory.java:271 callExpression(Node,ArgumentListNode,int) + :266
    pub fn call_expression(&mut self, expr: NodeId, args: Option<NodeId>, pos: i32) -> NodeId {
        // (The `ContextStatics.omitTrace` branch is dead in asc: see the
        // module documentation.)

        // If it is a member expression, then extract the expression inside
        // the selector and place it in the new call expression.
        if query::is_member_expression(self.ast, expr) {
            let memb_selector = self.ast.get::<MemberExpression>(expr).selector;
            if let Some(get) = self.ast.try_get::<GetExpression>(memb_selector) {
                let get_sel = get.sel;
                let sel = Selector {
                    mode: get_sel.mode,
                    is_package: get_sel.is_package,
                    ..Selector::new(get_sel.expr)
                };
                let call = self.alloc_nonterminal(new_call(sel, args), Some(expr), pos);
                self.ast.get_mut::<MemberExpression>(expr).selector = call;
                return expr;
            }
        }
        let mut sel = Selector::new(Some(expr));
        sel.flags.insert(SelFlags::RVALUE);
        self.alloc_nonterminal(new_call(sel, args), Some(expr), pos)
    }

    // java: NodeFactory.java:344 caseLabel(Node,int) + :339
    pub fn case_label(&mut self, label: Option<NodeId>, pos: i32) -> NodeId {
        // Because default has no label
        self.alloc_terminal(NodeKind::CaseLabel(CaseLabel { label }), pos)
    }

    // java: NodeFactory.java:357 catchClause(Node,StatementListNode,int) + :352
    pub fn catch_clause(
        &mut self,
        parameter: Option<NodeId>,
        block: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        let kind = NodeKind::CatchClause(CatchClause {
            parameter,
            statements: block,
            typeref: None,
            finally_inserted: false,
            default_namespace: None,
            activation: None,
        });
        self.alloc_nonterminal(kind, parameter, pos)
    }

    // java: NodeFactory.java:366 StartClassDefs()
    pub fn start_class_defs(&mut self) {
        self.ast.nf.start_class_defs();
    }

    // java: NodeFactory.java:372 FinishClassDefs()
    pub fn finish_class_defs(&mut self) {
        self.ast.nf.finish_class_defs();
    }

    // java: NodeFactory.java:397 classDefinition(Context,AttributeListNode,IdentifierNode,InheritanceNode,StatementListNode,boolean,int) + :387-396
    #[allow(clippy::too_many_arguments)]
    pub fn class_definition(
        &mut self,
        cx: FileId,
        attrs: Option<NodeId>,
        identifier: NodeId,
        inheritance: Option<NodeId>,
        block: Option<NodeId>,
        non_nullable: bool,
        pos: i32,
    ) -> NodeId {
        // make the identifier qualified with the attributes so it can be
        // turned into a qualified identifier during flow analysis
        let identifier = self.qualify_name(attrs, identifier);
        let (baseclass, interfaces) = self.unpack_inheritance(inheritance);
        let node = self.new_class_definition(
            cx,
            NodeTag::ClassDefinition,
            attrs,
            identifier,
            baseclass,
            interfaces,
            block,
        );

        self.ast
            .get_mut::<ClassDefinition>(node)
            .is_default_nullable = !non_nullable;

        query::set_position_nonterminal(self.ast, node, Some(identifier), pos);

        // `node.clsdefs = clsdefs_sets.last(); clsdefs_sets.removeLast();`:
        // the popped list is referenced by nobody else afterwards.
        let clsdefs = self
            .ast
            .nf
            .clsdefs_sets
            .pop()
            .expect("asc: classDefinition without StartClassDefs");
        let clsdefs = self.ast.node_lists.push(clsdefs);
        self.ast.get_mut::<ClassDefinition>(node).clsdefs = Some(clsdefs);
        if let Some(last) = self.ast.nf.clsdefs_sets.last_mut() {
            last.push(node);
        }
        node
    }

    /// `inheritance != null ? inheritance.baseclass/interfaces : null`.
    // java: n/a — NodeFactory.java:401-402 (and :427-428)
    fn unpack_inheritance(&self, inheritance: Option<NodeId>) -> (Option<NodeId>, Option<NodeId>) {
        match inheritance {
            Some(i) => {
                let Inheritance {
                    baseclass,
                    interfaces,
                } = *self.ast.get::<Inheritance>(i);
                (baseclass, interfaces)
            }
            None => (None, None),
        }
    }

    // java: NodeFactory.java:423 binaryClassDefinition(Context,AttributeListNode,IdentifierNode,InheritanceNode,StatementListNode,int) + :418
    pub fn binary_class_definition(
        &mut self,
        cx: FileId,
        attrs: Option<NodeId>,
        identifier: NodeId,
        inheritance: Option<NodeId>,
        block: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        let identifier = self.qualify_name(attrs, identifier);
        let (baseclass, interfaces) = self.unpack_inheritance(inheritance);
        let node = self.new_class_definition(
            cx,
            NodeTag::BinaryClassDef,
            attrs,
            identifier,
            baseclass,
            interfaces,
            block,
        );
        query::set_position_nonterminal(self.ast, node, Some(identifier), pos);
        node
    }

    // java: NodeFactory.java:440 interfaceDefinition(Context,AttributeListNode,IdentifierNode,ListNode,StatementListNode,int) + :435
    pub fn interface_definition(
        &mut self,
        cx: FileId,
        attrs: Option<NodeId>,
        identifier: NodeId,
        interfaces: Option<NodeId>,
        block: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        let identifier = self.qualify_name(attrs, identifier);
        let node = self.new_class_definition(
            cx,
            NodeTag::InterfaceDefinition,
            attrs,
            identifier,
            None,
            interfaces,
            block,
        );
        query::set_position_nonterminal(self.ast, node, Some(identifier), pos);

        let clsdefs = self.ast.new_node_list();
        self.ast.get_mut::<ClassDefinition>(node).clsdefs = Some(clsdefs);
        if let Some(last) = self.ast.nf.clsdefs_sets.last_mut() {
            last.push(node);
        }
        node
    }

    // java: NodeFactory.java:461 binaryInterfaceDefinition(Context,AttributeListNode,IdentifierNode,ListNode,StatementListNode,int) + :456
    pub fn binary_interface_definition(
        &mut self,
        cx: FileId,
        attrs: Option<NodeId>,
        identifier: NodeId,
        interfaces: Option<NodeId>,
        block: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        let identifier = self.qualify_name(attrs, identifier);
        let node = self.new_class_definition(
            cx,
            NodeTag::BinaryInterfaceDefinition,
            attrs,
            identifier,
            None,
            interfaces,
            block,
        );
        query::set_position_nonterminal(self.ast, node, Some(identifier), pos);
        node
    }

    // java: NodeFactory.java:476 className(PackageNameNode,IdentifierNode,int) + :471
    pub fn class_name(
        &mut self,
        pkgname: Option<NodeId>,
        ident: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        let kind = NodeKind::ClassName(ClassName {
            pkgname,
            ident,
            non_nullable: false,
        });
        self.alloc_nonterminal(kind, ident, pos)
    }

    // java: NodeFactory.java:489 conditionalExpression(Node,Node,Node,int) + :483
    pub fn conditional_expression(
        &mut self,
        cond: NodeId,
        thenexpr: NodeId,
        elseexpr: NodeId,
        pos: i32,
    ) -> NodeId {
        let kind = NodeKind::ConditionalExpression(ConditionalExpression {
            condition: cond,
            thenexpr,
            elseexpr,
            thenvalue: None,
            elsevalue: None,
        });
        self.alloc_nonterminal(kind, Some(cond), pos)
    }

    // java: NodeFactory.java:501 continueStatement(IdentifierNode,int) + :496
    pub fn continue_statement(&mut self, id: Option<NodeId>, pos: i32) -> NodeId {
        let kind = NodeKind::ContinueStatement(ContinueStatement { id, loop_index: 0 });
        self.alloc_terminal(kind, pos)
    }

    // java: NodeFactory.java:513 doStatement(Node,Node,int) + :508
    pub fn do_statement(&mut self, stmt: Option<NodeId>, expr: Option<NodeId>, pos: i32) -> NodeId {
        let stmt = self.wrap_statement(stmt);
        let kind = NodeKind::DoStatement(DoStatement {
            statements: stmt,
            expr,
            loop_index: 0,
        });
        self.alloc_nonterminal(kind, stmt, pos)
    }

    // java: NodeFactory.java:533 emptyElement(int) + :528
    pub fn empty_element(&mut self, pos: i32) -> NodeId {
        self.alloc_terminal(NodeKind::EmptyElement(EmptyElement), pos)
    }

    /// The shared `EmptyStatementNode` (Java's singleton). It belongs to the
    /// file that was current when it was first asked for.
    // java: NodeFactory.java:540 emptyStatement()
    pub fn empty_statement(&mut self) -> NodeId {
        if let Some(e) = self.ast.nf.empty_statement {
            return e;
        }
        // java: EmptyStatementNode.java:33 getInstance() (`new EmptyStatementNode()`)
        let e = self.alloc(-1, NodeKind::EmptyStatement(EmptyStatement));
        self.ast.nf.empty_statement = Some(e);
        e
    }

    // java: NodeFactory.java:550 expressionStatement(Node,int) + :545
    pub fn expression_statement(&mut self, expr: NodeId, pos: i32) -> NodeId {
        let kind = NodeKind::ExpressionStatement(ExpressionStatement {
            expr,
            gen_bits: None,
            r#ref: None,
            expected_type: None,
            is_var_stmt: false,
        });
        self.alloc_nonterminal(kind, Some(expr), pos)
    }

    /// The `for (x in o)` / `for each (x in o)` desugaring: two temp
    /// registers, a `hasnext` test and an assignment of `[[NextName]]` /
    /// `[[NextValue]]` at the head of the body (PORTING.md §2.1 A10, A11).
    // java: NodeFactory.java:562 forInStatement(boolean,Node,Node,Node,int) + :557
    pub fn for_in_statement(
        &mut self,
        is_each: bool,
        expr1: NodeId,
        expr2: NodeId,
        stmt: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        if self.env.script_assist_parsing {
            return self.for_in_statement_script_assist(expr1, expr2, stmt);
        }
        let mut stmt = stmt;
        if let Some(s) = stmt.filter(|&s| !query::is_statement_list(self.ast, s)) {
            stmt = Some(self.statement_list(None, Some(s), -1));
        }

        let mut expr1 = expr1;
        let mut vard = None;
        if query::is_definition(self.ast, expr1) {
            vard = Some(expr1);
            // extract the variable binding
            let list = self.ast.get::<VariableDefinition>(expr1).list;
            let varb = self
                .ast
                .get::<List>(list)
                .items
                .last()
                .copied()
                .flatten()
                .expect("asc: NPE: for-in definition without a binding");
            let var = self.ast.get::<VariableBinding>(varb).variable;
            expr1 = self.ast.get::<TypedIdentifier>(var).identifier;
        } else {
            expr1 = self
                .ast
                .get::<List>(expr1)
                .items
                .last()
                .copied()
                .flatten()
                .expect("asc: NPE: for-in without a loop variable");
        }

        let ndx_reg = self.register(pos);
        let obj_reg = self.register(pos);

        // Coerce the object to type *, since it will be mutated by OP_hasnext
        let no_type_ti = self.env.no_type_ti;
        let untyped_expr = self.coerce(expr2, None, Some(no_type_ti), true, pos);

        let (no_type, int_type) = (Some(self.env.no_type), Some(self.env.int_type));
        let zero = self.atoms.intern("0");
        let zero = self.literal_number(zero, pos);
        let store_ndx = self.store_register(ndx_reg, zero, int_type, pos);
        let init = self.list(None, Some(store_ndx), -1);
        let store_obj = self.store_register(obj_reg, untyped_expr, no_type, pos);
        let init = self.list(Some(init), Some(store_obj), -1);

        let test = self.has_next(obj_reg, ndx_reg, pos);

        // Both branches load the registers first; only the invoked name and
        // the invoke position differ.
        let load_obj = self.load_register(obj_reg, no_type, pos);
        let load_ndx = self.load_register(ndx_reg, int_type, pos);
        let args = self.argument_list(None, Some(load_ndx), -1);
        let (name, invoke_pos) = if is_each {
            ("[[NextValue]]", pos)
        } else {
            ("[[NextName]]", query::pos(self.ast, expr1) as i32)
        };
        let name = self.atoms.intern(name);
        let invoke = self.invoke(name, Some(args), invoke_pos);
        let next = self.member_expression(Some(load_obj), invoke, -1);
        let assign = self.assignment_expression(expr1, TokenKind::Assign, next, -1);
        let incr = self.expression_statement(assign, -1);

        let head = self.statement_list(None, Some(incr), -1);
        let stmt = self.statement_list(Some(head), stmt, -1);
        let for_pos = if pos == -1 {
            query::pos(self.ast, expr1) as i32
        } else {
            pos
        };
        let mut node = self.for_statement(Some(init), Some(test), None, Some(stmt), true, for_pos);

        if let Some(vard) = vard {
            let stmtlist = self.statement_list(None, Some(vard), -1);
            let stmtlist = self.statement_list(Some(stmtlist), Some(node), -1);
            self.ast.get_mut::<StatementList>(stmtlist).is_loop = true;
            node = stmtlist;
        }

        node
    }

    /// The `cx.scriptAssistParsing` branch of `forInStatement`: no desugaring.
    // java: NodeFactory.java:562 forInStatement(boolean,Node,Node,Node,int) (scriptAssistParsing branch, :625-662)
    fn for_in_statement_script_assist(
        &mut self,
        expr1: NodeId,
        expr2: NodeId,
        stmt: Option<NodeId>,
    ) -> NodeId {
        let mut stmt = stmt;
        if let Some(s) = stmt.filter(|&s| !query::is_statement_list(self.ast, s)) {
            stmt = Some(self.statement_list(None, Some(s), -1));
        }
        let mut expr1 = Some(expr1);
        let mut vard = None;
        if query::is_definition(self.ast, expr1.expect("non-null")) {
            vard = expr1;
            expr1 = None;
        }
        // Java overwrites its `pos` parameter here (`expr2` is never null).
        let pos = match expr1 {
            Some(e) => query::pos(self.ast, e) as i32,
            None => query::pos(self.ast, expr2) as i32,
        };
        // tbd is_each
        let kind = new_for(expr1, Some(expr2), None, stmt, true);
        let node = self.alloc_nonterminal(kind, expr1, pos);
        self.finish_for(node, vard, stmt)
    }

    /// The common tail of `forStatement`: the `var` definition goes in front
    /// of the loop and the enclosing statement list is marked as a loop.
    // java: n/a — NodeFactory.java:689-703 (also :646-659)
    fn finish_for(&mut self, node: NodeId, vard: Option<NodeId>, stmt: Option<NodeId>) -> NodeId {
        match vard {
            Some(vard) => {
                let stmtlist = self.statement_list(None, Some(vard), -1);
                let stmtlist = self.statement_list(Some(stmtlist), Some(node), -1);
                self.ast.get_mut::<StatementList>(stmtlist).is_loop = true;
                stmtlist
            }
            None => {
                if let Some(list) = stmt.and_then(|s| self.ast.try_get_mut::<StatementList>(s)) {
                    list.is_loop = true;
                }
                node
            }
        }
    }

    // java: NodeFactory.java:674 forStatement(Node,Node,Node,Node,boolean,int) + :669
    pub fn for_statement(
        &mut self,
        expr1: Option<NodeId>,
        expr2: Option<NodeId>,
        expr3: Option<NodeId>,
        stmt: Option<NodeId>,
        is_forin: bool,
        pos: i32,
    ) -> NodeId {
        let mut stmt = stmt;
        if let Some(s) = stmt.filter(|&s| !query::is_statement_list(self.ast, s)) {
            stmt = Some(self.statement_list(None, Some(s), -1));
        }
        let mut expr1 = expr1;
        let mut vard = None;
        if expr1.is_some_and(|e| query::is_definition(self.ast, e)) {
            vard = expr1;
            expr1 = None;
        }

        let node = self.alloc_nonterminal(new_for(expr1, expr2, expr3, stmt, is_forin), expr1, pos);
        self.finish_for(node, vard, stmt)
    }

    // java: NodeFactory.java:717 functionDefinition(Context,AttributeListNode,FunctionNameNode,FunctionCommonNode,int) + :712
    pub fn function_definition(
        &mut self,
        cx: FileId,
        attrs: Option<NodeId>,
        name: NodeId,
        fexpr: NodeId,
        pos: i32,
    ) -> NodeId {
        self.new_function_definition(cx, false, attrs, name, fexpr, pos)
    }

    // java: NodeFactory.java:728 binaryFunctionDefinition(Context,AttributeListNode,FunctionNameNode,FunctionCommonNode,int)
    pub fn binary_function_definition(
        &mut self,
        cx: FileId,
        attrs: Option<NodeId>,
        name: NodeId,
        fexpr: NodeId,
        pos: i32,
    ) -> NodeId {
        self.new_function_definition(cx, true, attrs, name, fexpr, pos)
    }

    /// The body shared by `functionDefinition` and `binaryFunctionDefinition`
    /// (they differ only in the node class), including the
    /// `FunctionDefinitionNode` constructor's `fexpr.def = this`.
    // java: NodeFactory.java:717 functionDefinition(Context,AttributeListNode,FunctionNameNode,FunctionCommonNode,int) + FunctionDefinitionNode.java:44 FunctionDefinitionNode(Context,PackageDefinitionNode,AttributeListNode,FunctionNameNode,FunctionCommonNode)
    fn new_function_definition(
        &mut self,
        cx: FileId,
        binary: bool,
        attrs: Option<NodeId>,
        name: NodeId,
        fexpr: NodeId,
        pos: i32,
    ) -> NodeId {
        // fix up the name with the namespace attribute
        let old = self
            .ast
            .get::<FunctionName>(name)
            .identifier
            .expect("asc: NPE: function name without identifier");
        let identifier = self.qualify_name(attrs, old);
        self.ast.get_mut::<FunctionName>(name).identifier = Some(identifier);
        let fc = self.ast.get_mut::<FunctionCommon>(fexpr);
        fc.identifier = identifier;
        fc.fn_flags.insert(FunFlags::IS_FUNDEF);

        let payload = Box::new(FunctionDefinition {
            def: self.def_common(attrs),
            name,
            fexpr,
            fixed_count: 0,
            fun: None,
            r#ref: None,
            init: None,
            needs_init: false,
            is_prototype: false,
            version: -1,
        });
        let kind = if binary {
            NodeKind::BinaryFunctionDefinition(payload)
        } else {
            NodeKind::FunctionDefinition(payload)
        };
        let node = self.alloc_in(cx, -1, kind);
        self.ast.get_mut::<FunctionCommon>(fexpr).def = Some(node);
        query::set_position_nonterminal(self.ast, node, Some(name), pos);
        node
    }

    /// `input_mark` is `cx.input.positionOfMark()`, or `None` when Java's
    /// `cx.input` is null (a `BinaryFunctionDefinition` from an ABC import).
    ///
    /// ORDERING: mirrors NodeFactory.functionCommon `fun_names`; do not
    /// reorder. The internal name is `name$N`, N counting the functions of
    /// that name seen so far in the session (`anonymous$0`, …).
    // java: NodeFactory.java:744 functionCommon(Context,IdentifierNode,FunctionSignatureNode,StatementListNode,int) + :739
    pub fn function_common(
        &mut self,
        cx: FileId,
        identifier: Option<NodeId>,
        signature: Option<NodeId>,
        body: Option<NodeId>,
        pos: i32,
        input_mark: Option<i32>,
    ) -> NodeId {
        let identifier = match identifier {
            Some(i) => i,
            None => {
                let name = if self.env.script_assist_parsing {
                    Atom::EMPTY
                } else {
                    self.atoms.intern("anonymous")
                };
                self.identifier(name, pos)
            }
        };
        let ident_name = self.ast.get::<Identifier>(identifier).name;

        // USE_DEFINED_NAME_AS_INTERNAL_NAME is false: always `name$num`.
        let num = *self.ast.nf.fun_names.get_or_insert_with(ident_name, || 0);
        let mut internal_name = Wtf8Buf::new();
        internal_name.push_wtf8(self.atoms.wtf8(ident_name));
        internal_name.push_str(&format!("${num}"));
        self.ast.nf.fun_names.insert(ident_name, num + 1);
        let internal_name = self.atoms.intern_wtf8(&internal_name);

        // ISSUE: refactor to make use of internal_name and identifier clearer.
        let mut body = body;
        let mut user_body = false;
        // Input is null if this is from a BinaryFunctionDefinition imported from .abc
        if let Some(mark) = input_mark {
            let rtn = if self.env.script_assist_parsing {
                let zero = self.atoms.intern("0");
                let zero = self.literal_number(zero, 0);
                let void = self.unary_expression(TokenKind::Void, zero, 0);
                let rtn = self.return_statement(Some(void), 0);
                // So that we can identify this later and avoid creating bogus ! type errors
                query::set_is_synthetic(self.ast, rtn);
                rtn
            } else {
                let rtn = self.return_statement(None, 0);
                query::set_is_synthetic(self.ast, rtn);
                // Set the position of the default return to be the closing brace.
                query::set_position_terminal(self.ast, rtn, mark);
                rtn
            };

            match body {
                None => {
                    body = Some(self.statement_list(None, Some(rtn), -1));
                    user_body = false;
                }
                Some(b) => {
                    self.ast.get_mut::<StatementList>(b).items.push(Some(rtn));
                    user_body = true;
                }
            }
        }

        // java: FunctionCommonNode.java:72 FunctionCommonNode(Context,StatementListNode,String,IdentifierNode,FunctionSignatureNode,StatementListNode,boolean)
        let mut fn_flags = FunFlags::empty();
        fn_flags.set(FunFlags::USER_DEFINED_BODY, user_body);
        let nf = &self.ast.nf;
        // order is important, rest overrides arguments
        let needs_arguments = if nf.has_rest {
            asc_abc::consts::METHOD_NEEDREST
        } else if nf.has_arguments {
            asc_abc::consts::METHOD_ARGUMENTS
        } else {
            0
        };
        let kind = NodeKind::FunctionCommon(Box::new(FunctionCommon {
            def: None,
            identifier,
            signature,
            body,
            internal_name,
            kind: TokenKind::Empty,
            use_stmts: None,
            default_dxns: None,
            fn_flags,
            void_result: false,
            sem: FunctionSem {
                needs_arguments,
                ..FunctionSem::default()
            },
        }));
        let fexpr = self.alloc_in(cx, -1, kind);
        query::set_position_nonterminal(self.ast, fexpr, signature, pos);
        fexpr
    }

    // java: NodeFactory.java:836 functionName(int,IdentifierNode,int) + :831
    pub fn function_name(&mut self, kind: TokenKind, name: Option<NodeId>, pos: i32) -> NodeId {
        let node = NodeKind::FunctionName(FunctionName {
            identifier: name,
            kind,
        });
        self.alloc_nonterminal(node, name, pos)
    }

    // java: NodeFactory.java:848 functionSignature(ParameterListNode,Node,int) + :843
    pub fn function_signature(
        &mut self,
        parameter: Option<NodeId>,
        result: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        self.alloc_terminal(new_signature(parameter, result, None), pos)
    }

    // java: NodeFactory.java:855 constructorSignature(ParameterListNode,ListNode,int)
    pub fn constructor_signature(
        &mut self,
        parameter: Option<NodeId>,
        initializers: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        self.alloc_terminal(new_signature(parameter, None, initializers), pos)
    }

    // java: NodeFactory.java:867 getExpression(Node,int) + :862
    pub fn get_expression(&mut self, expr: NodeId, pos: i32) -> NodeId {
        let kind = NodeKind::GetExpression(GetExpression {
            sel: Selector::new(Some(expr)),
        });
        self.alloc_nonterminal(kind, Some(expr), pos)
    }

    // java: NodeFactory.java:879 getExpression(IdentifierNode,int) + :874
    pub fn get_expression_from_ident(&mut self, ident: NodeId, pos: i32) -> NodeId {
        let kind = NodeKind::GetExpression(GetExpression {
            sel: Selector::new(Some(ident)),
        });
        self.alloc_nonterminal(kind, Some(ident), pos)
    }

    // java: NodeFactory.java:910 identifier(String,int) + :886
    pub fn identifier(&mut self, name: Atom, pos: i32) -> NodeId {
        let node = self.new_identifier(name, None, pos);
        query::set_position_terminal(self.ast, node, pos);
        self.note_arguments(name);
        node
    }

    /// `intern` has no effect: every [`Atom`] is interned.
    // java: NodeFactory.java:896 identifier(String,boolean,int) + :891
    pub fn identifier_interned(&mut self, name: Atom, intern: bool, pos: i32) -> NodeId {
        let _ = intern;
        let node = self.new_identifier(name, None, pos);
        self.note_arguments(name);
        node
    }

    // java: NodeFactory.java:923 identifier(IdentifierNode,int)
    pub fn identifier_from_ident(&mut self, ident: NodeId, pos: i32) -> NodeId {
        let name = self.ast.get::<Identifier>(ident).name;
        let node = match self.ast.try_get::<QualifiedIdentifier>(ident) {
            Some(qualid) => {
                let qualifier = qualid.qualifier;
                self.qualified_identifier(qualifier, name, pos)
            }
            None => self.identifier(name, pos),
        };
        let is_attr = self.ast[ident].flags.contains(NodeFlags::IS_ATTR);
        self.ast[node].flags.set(NodeFlags::IS_ATTR, is_attr);
        node
    }

    // java: NodeFactory.java:939 applyTypeExpr(Node,ListNode,int)
    pub fn apply_type_expr(&mut self, expr: NodeId, type_args: Option<NodeId>, pos: i32) -> NodeId {
        // If it is a member expression, then extract the expression inside
        // the selector and place it in the new call expression.
        if query::is_member_expression(self.ast, expr) {
            let memb_selector = self.ast.get::<MemberExpression>(expr).selector;
            if let Some(get) = self.ast.try_get::<GetExpression>(memb_selector) {
                let get_sel = get.sel;
                let sel = Selector {
                    mode: get_sel.mode,
                    is_package: get_sel.is_package,
                    ..Selector::new(get_sel.expr)
                };
                let apply = self.alloc_nonterminal(new_apply(sel, type_args), Some(expr), pos);
                self.ast.get_mut::<MemberExpression>(expr).selector = apply;
                expr
            } else {
                let mut sel = Selector::new(Some(expr));
                sel.flags.insert(SelFlags::RVALUE);
                self.alloc_nonterminal(new_apply(sel, type_args), Some(expr), pos)
            }
        } else if query::is_identifier(self.ast, expr) {
            // A Vector literal.
            let mut sel = Selector::new(Some(expr));
            sel.flags.insert(SelFlags::RVALUE);
            self.alloc_nonterminal(new_apply(sel, type_args), Some(expr), pos)
        } else {
            let arg = node_to_string(self.ast, self.atoms, expr);
            let arg = self.atoms.intern(&arg);
            self.error(pos, ErrorCode::ParserKeywordInsteadOfTypeExpr as i32, arg)
        }
    }

    // java: NodeFactory.java:995 ifStatement(ListNode,Node,Node,int) + :990
    pub fn if_statement(
        &mut self,
        test: NodeId,
        tblock: Option<NodeId>,
        eblock: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        // (COMPILE_TIME_IF is false in asc.)
        let tblock = self.wrap_statement(tblock);
        let eblock = self.wrap_statement(eblock);
        let kind = NodeKind::IfStatement(IfStatement {
            condition: test,
            then_actions: tblock,
            else_actions: eblock,
            is_true: false,
            is_false: false,
        });
        self.alloc_nonterminal(kind, Some(test), pos)
    }

    /// `init` is unused, as in Java.
    // java: NodeFactory.java:1053 importDirective(AttributeListNode,PackageNameNode,PackageNameNode,int,Context) + :1048
    pub fn import_directive(
        &mut self,
        attrs: Option<NodeId>,
        name: Option<NodeId>,
        init: Option<NodeId>,
        pos: i32,
        cx: FileId,
    ) -> NodeId {
        let _ = init;
        let name_node = name.expect("asc: NPE: import without a package name");
        let ids = self
            .ast
            .get::<PackageName>(name_node)
            .id
            .expect("asc: NPE: import of a package URL");
        let id = query::to_identifier_string(self.ast, self.atoms, ids);
        let pkg_node = self.ast.nf.pkg_names.get(&id).copied();

        let kind = NodeKind::ImportDirective(ImportDirective {
            def: self.def_common(attrs),
            name,
            pkg_node,
            r#ref: None,
            package_retrieved: false,
        });
        let node = self.alloc_in(cx, -1, kind);
        query::set_position_nonterminal(self.ast, node, name, pos);
        node
    }

    /// `cx` is the context the included file was parsed in
    /// ([`super::IncludeDirective::cx`]).
    // java: NodeFactory.java:1074 includeDirective(Context,LiteralStringNode,ProgramNode,int) + :1069
    pub fn include_directive(
        &mut self,
        cx: FileId,
        filespec: Option<NodeId>,
        program: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        // `super(null, null, -1)`: no package, no attributes.
        let kind = NodeKind::IncludeDirective(IncludeDirective {
            def: DefCommon::default(),
            filespec,
            program,
            cx,
            in_this_include: false,
        });
        self.alloc_nonterminal(kind, filespec, pos)
    }

    /// `cx` is not stored: `ImportNode` has no context.
    // java: NodeFactory.java:1085 Import(Context,LiteralStringNode,ProgramNode,int) + :1081
    pub fn import(
        &mut self,
        cx: FileId,
        filespec: Option<NodeId>,
        program: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        let _ = cx;
        let kind = NodeKind::Import(Import { filespec, program });
        self.alloc_nonterminal(kind, filespec, pos)
    }

    // java: NodeFactory.java:1097 increment(int,Node,boolean,int) + :1092
    pub fn increment(&mut self, op: TokenKind, expr: NodeId, is_postfix: bool, pos: i32) -> NodeId {
        let kind = new_increment(Selector::new(Some(expr)), op, is_postfix);
        self.alloc_nonterminal(kind, Some(expr), pos)
    }

    // java: NodeFactory.java:1109 inheritance(Node,ListNode,int) + :1104
    pub fn inheritance(
        &mut self,
        baseclass: Option<NodeId>,
        interfaces: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        let kind = NodeKind::Inheritance(Inheritance {
            baseclass,
            interfaces,
        });
        self.alloc_nonterminal(kind, baseclass, pos)
    }

    /// A labeled block becomes `label: if (true) { … }` so that `break label`
    /// has a statement to leave.
    // java: NodeFactory.java:1121 labeledStatement(Node,Node,int) + :1116
    pub fn labeled_statement(
        &mut self,
        label: NodeId,
        statement: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        let stmt_is_loop = statement.is_some_and(|s| match &self.ast[s].kind {
            NodeKind::ForStatement(_) | NodeKind::WhileStatement(_) | NodeKind::DoStatement(_) => {
                true
            }
            NodeKind::StatementList(l) => l.is_loop,
            _ => false,
        });

        let is_list = statement.is_some_and(|s| self.ast.is::<StatementList>(s));
        let statement = if !self.env.script_assist_parsing && is_list {
            let t = self.literal_boolean(true, -1);
            let test = self.list(None, Some(t), -1);
            self.if_statement(test, statement, None, -1)
        } else {
            match statement {
                Some(s) => s,
                None => self.empty_statement(),
            }
        };
        let kind = NodeKind::LabeledStatement(LabeledStatement {
            label: Some(label),
            statement: Some(statement),
            loop_index: 0,
            is_loop_label: stmt_is_loop,
        });
        self.alloc_nonterminal(kind, Some(label), pos)
    }

    /// List gets consed on nil, added to end otherwise. Always returns list
    /// start.
    // java: NodeFactory.java:1150 list(ListNode,Node,int) + :1145
    pub fn list(&mut self, list: Option<NodeId>, item: Option<NodeId>, pos: i32) -> NodeId {
        let mut item = item;
        if let Some(it) = item.filter(|&it| query::is_identifier(self.ast, it)) {
            let get = self.get_expression_from_ident(it, -1);
            item = Some(self.member_expression(None, get, -1));
        }

        match list {
            Some(list) => {
                self.ast.get_mut::<List>(list).items.push(item);
                list
            }
            None => {
                // `new ListNode(null, item, 0)`
                let kind = NodeKind::List(Box::new(List {
                    items: vec![item],
                    values: Vec::new(),
                }));
                self.alloc_nonterminal(kind, item, pos)
            }
        }
    }

    // java: NodeFactory.java:1177 literalArray(ArgumentListNode,int) + :1172
    pub fn literal_array(&mut self, elementlist: Option<NodeId>, pos: i32) -> NodeId {
        let kind = NodeKind::LiteralArray(LiteralArray {
            elementlist,
            value: None,
            void_result: false,
        });
        self.alloc_nonterminal(kind, elementlist, pos)
    }

    // java: NodeFactory.java:1189 literalBoolean(boolean,int) + :1184
    pub fn literal_boolean(&mut self, value: bool, pos: i32) -> NodeId {
        let kind = NodeKind::LiteralBoolean(LiteralBoolean {
            value,
            void_result: false,
        });
        self.alloc_terminal(kind, pos)
    }

    // java: NodeFactory.java:1201 literalField(Node,Node,int) + :1196
    pub fn literal_field(
        &mut self,
        name: Option<NodeId>,
        value: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        let kind = NodeKind::LiteralField(LiteralField {
            name,
            value,
            r#ref: None,
        });
        self.alloc_nonterminal(kind, name, pos)
    }

    // java: NodeFactory.java:1213 literalNumber(int,int) + :1208
    pub fn literal_number_int(&mut self, i: i32, pos: i32) -> NodeId {
        let value = self.atoms.intern(&i.to_string());
        self.literal_number(value, pos)
    }

    // java: NodeFactory.java:1223 literalNull(int) + :1218
    pub fn literal_null(&mut self, pos: i32) -> NodeId {
        self.alloc_terminal(NodeKind::LiteralNull(LiteralNull::default()), pos)
    }

    // java: NodeFactory.java:1235 literalNumber(String,int) + :1230
    pub fn literal_number(&mut self, value: Atom, pos: i32) -> NodeId {
        let kind = NodeKind::LiteralNumber(LiteralNumber {
            r#type: None,
            value,
            numeric_value: None,
            number_usage: None,
            void_result: false,
        });
        self.alloc_terminal(kind, pos)
    }

    // java: NodeFactory.java:1247 literalObject(ArgumentListNode,int) + :1242
    pub fn literal_object(&mut self, fieldlist: Option<NodeId>, pos: i32) -> NodeId {
        let kind = NodeKind::LiteralObject(LiteralObject {
            fieldlist,
            void_result: false,
        });
        self.alloc_nonterminal(kind, fieldlist, pos)
    }

    // java: NodeFactory.java:1254 literalRegExp(String,int)
    pub fn literal_reg_exp(&mut self, value: Atom, pos: i32) -> NodeId {
        let kind = NodeKind::LiteralRegExp(LiteralRegExp {
            value,
            void_result: false,
        });
        self.alloc_terminal(kind, pos)
    }

    // java: NodeFactory.java:1261 literalVector(Node,ArgumentListNode,int)
    pub fn literal_vector(
        &mut self,
        vector_type: Option<NodeId>,
        initializer_list: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        let kind = NodeKind::LiteralVector(LiteralVector {
            elementlist: initializer_list,
            r#type: vector_type,
            void_result: false,
            value: None,
        });
        self.alloc_terminal(kind, pos)
    }

    // java: NodeFactory.java:1268 literalXML(ListNode,boolean,int)
    pub fn literal_xml(&mut self, list: Option<NodeId>, is_xmllist: bool, pos: i32) -> NodeId {
        let kind = NodeKind::LiteralXml(LiteralXml {
            list,
            is_xmllist,
            void_result: false,
        });
        self.alloc_terminal(kind, pos)
    }

    /// `literalString(value, intern)`: no position, **double-quote**
    /// delimiter (Java passes `singleQuoted = false`). `intern` has no effect:
    /// every [`Atom`] is interned.
    // java: NodeFactory.java:1281 literalString(String,boolean)
    pub fn literal_string_interned(&mut self, value: Atom, intern: bool) -> NodeId {
        let _ = intern;
        self.alloc(-1, new_string(value, Delimiter::DoubleQuote))
    }

    // java: NodeFactory.java:1287 literalString(String,int) + :1276
    pub fn literal_string(&mut self, value: Atom, pos: i32) -> NodeId {
        self.alloc_terminal(new_string(value, Delimiter::Other), pos)
    }

    // java: NodeFactory.java:1294 literalString(String,int,boolean)
    pub fn literal_string_quoted(
        &mut self,
        value: Atom,
        pos: i32,
        is_single_quoted: bool,
    ) -> NodeId {
        let delimiter = if is_single_quoted {
            Delimiter::SingleQuote
        } else {
            Delimiter::DoubleQuote
        };
        self.alloc_terminal(new_string(value, delimiter), pos)
    }

    // java: NodeFactory.java:1306 indexedMemberExpression(Node,SelectorNode,int) + :1301
    pub fn indexed_member_expression(
        &mut self,
        base: Option<NodeId>,
        selector: NodeId,
        pos: i32,
    ) -> NodeId {
        let node = self.member_expression(base, selector, pos);
        let selector = self.ast.get::<MemberExpression>(node).selector;
        self.ast.get_mut::<Selector>(selector).mode = SelMode::LeftBracket;
        node
    }

    // java: NodeFactory.java:1313 typeExpression(Node,boolean,boolean,int)
    pub fn type_expression(
        &mut self,
        expr: Option<NodeId>,
        nullable: bool,
        explicit: bool,
        pos: i32,
    ) -> NodeId {
        let kind = NodeKind::TypeExpression(TypeExpression {
            nullable_annotation: explicit,
            is_nullable: nullable,
            expr,
        });
        self.alloc_nonterminal(kind, expr, pos)
    }

    /// Also translates compound names: `a.b.c` where `a.b.c` (or `a.b`) is a
    /// package name becomes one identifier `"a.b.c"` (or `"a.b"::c`).
    // java: NodeFactory.java:1326 memberExpression(Node,SelectorNode,int) + :1321
    pub fn member_expression(
        &mut self,
        base: Option<NodeId>,
        selector: NodeId,
        pos: i32,
    ) -> NodeId {
        let mut base = base;
        let mut selector = selector;

        // TRANSLATE_COMPOUND_NAMES is true in asc.
        if let Some(b) = base.filter(|&b| query::is_member_expression(self.ast, b)) {
            let mut memb = b;
            let memb_selector = self.ast.get::<MemberExpression>(memb).selector;
            if query::is_get_expression(self.ast, memb_selector)
            /*&& memb.base == null*/
            {
                let mut getx = Some(memb_selector);
                // Finish this
                if query::is_get_expression(self.ast, selector) {
                    let pname = query::get_identifier(self.ast, selector);
                    let mut bname: Option<NodeId> = None;

                    // calculate the dotted base name, walk up the
                    // MemberExpressionNodes and add each identifier as part
                    // of a dotted string to get to something that might be a
                    // package name (like a.b.c)
                    let mut base_name: Option<Wtf8Buf> = None;
                    while let Some(g) = getx {
                        bname = query::get_identifier(self.ast, g);
                        if let Some(bn) = bname {
                            let bn_name = self.atoms.wtf8(self.ast.get::<Identifier>(bn).name);
                            let mut s = Wtf8Buf::new();
                            s.push_wtf8(bn_name);
                            if let Some(rest) = &base_name {
                                s.push_str(".");
                                s.push_wtf8(rest);
                            }
                            let qualifier = self
                                .ast
                                .try_get::<QualifiedIdentifier>(bn)
                                .and_then(|q| q.qualifier);
                            if let Some(lit) =
                                qualifier.and_then(|q| self.ast.try_get::<LiteralString>(q))
                            {
                                let mut prefixed = Wtf8Buf::new();
                                prefixed.push_wtf8(self.atoms.wtf8(lit.value));
                                prefixed.push_str(".");
                                prefixed.push_wtf8(&s);
                                s = prefixed;
                            }
                            base_name = Some(s);
                        }
                        let memb_base = self.ast.get::<MemberExpression>(memb).base;
                        match memb_base.filter(|&mb| self.ast.is::<MemberExpression>(mb)) {
                            Some(mb) => {
                                memb = mb;
                                let s = self.ast.get::<MemberExpression>(memb).selector;
                                getx = query::is_get_expression(self.ast, s).then_some(s);
                            }
                            None => getx = None,
                        }
                    }
                    if let (Some(base_name), Some(pname)) = (base_name, pname) {
                        let pname_name = self.ast.get::<Identifier>(pname).name;
                        let mut compound = Wtf8Buf::new();
                        compound.push_wtf8(&base_name);
                        compound.push_str(".");
                        compound.push_wtf8(self.atoms.wtf8(pname_name));
                        let compound_name = self.atoms.intern_wtf8(&compound);
                        let base_atom = self.atoms.intern_wtf8(&base_name);
                        if self.ast.nf.compound_names.contains(&compound_name) {
                            let sel_pos = query::pos(self.ast, selector) as i32;
                            let ident = self.identifier(compound_name, sel_pos);
                            selector = self.get_expression_from_ident(ident, -1);
                            // selector.is_package = true;
                            base = self.ast.get::<MemberExpression>(memb).base;
                        } else if self.ast.nf.compound_names.contains(&base_atom) {
                            let bname = bname.expect("asc: NPE: compound base without identifier");
                            let bname_name = self.ast.get::<Identifier>(bname).name;
                            let memb_pos = query::pos(self.ast, memb) as i32;
                            let nsn = self.literal_string(bname_name, memb_pos);
                            let sel_pos = query::pos(self.ast, selector) as i32;
                            let q = self.qualified_identifier(Some(nsn), pname_name, sel_pos);
                            selector = self.get_expression_from_ident(q, -1);
                            base = self.ast.get::<MemberExpression>(memb).base;
                        }
                    }
                }
            }
        }

        // If not already done, convert an identifier node that is the base
        // into a member expression.
        if let Some(b) = base.filter(|&b| query::is_identifier(self.ast, b)) {
            let get = self.get_expression_from_ident(b, -1);
            base = Some(self.member_expression(None, get, -1));
        }

        if base.is_none() {
            let sel = self.ast.get_mut::<Selector>(selector);
            sel.mode = SelMode::Empty;
            let ident = sel.expr.filter(|&e| self.ast.is::<Identifier>(e));
            if let Some(ident) = ident {
                let name = self.ast.get::<Identifier>(ident).name;
                if self.ast.nf.compound_names.contains(&name) {
                    self.ast.get_mut::<Selector>(selector).is_package = true;
                }
            }
        }

        let kind = NodeKind::MemberExpression(MemberExpression {
            base,
            selector,
            r#ref: None,
            auth_orig_token: None,
        });
        self.alloc_nonterminal(kind, Some(selector), pos)
    }

    // java: NodeFactory.java:1420 namespaceDefinition(AttributeListNode,IdentifierNode,Node,int) + :1415
    pub fn namespace_definition(
        &mut self,
        attributes: Option<NodeId>,
        identifier: NodeId,
        value: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        let name = self.ast.get::<Identifier>(identifier).name;
        // The counter is only ever initialized (the code that used it is
        // commented out in Java).
        self.ast.nf.namespace_names.get_or_insert_with(name, || 0);

        let kind = NodeKind::NamespaceDefinition(Box::new(
            self.new_namespace_definition(attributes, identifier, value),
        ));
        self.alloc_nonterminal(kind, Some(identifier), pos)
    }

    // java: NamespaceDefinitionNode.java:37 NamespaceDefinitionNode(PackageDefinitionNode,AttributeListNode,IdentifierNode,Node)
    fn new_namespace_definition(
        &self,
        attributes: Option<NodeId>,
        identifier: NodeId,
        value: Option<NodeId>,
    ) -> NamespaceDefinition {
        NamespaceDefinition {
            def: self.def_common(attributes),
            name: identifier,
            value,
            r#ref: None,
            debug_name: None,
            qualifiedname: None,
            needs_init: false,
            gen_bits: None,
        }
    }

    // java: NodeFactory.java:1449 configNamespaceDefinition(AttributeListNode,IdentifierNode,int)
    pub fn config_namespace_definition(
        &mut self,
        attributes: Option<NodeId>,
        identifier: NodeId,
        pos: i32,
    ) -> NodeId {
        let kind = NodeKind::ConfigNamespaceDefinition(Box::new(
            self.new_namespace_definition(attributes, identifier, None),
        ));
        self.alloc_nonterminal(kind, Some(identifier), pos)
    }

    // java: NodeFactory.java:1461 newExpression(Node,int) + :1456
    pub fn new_expression(&mut self, expr: NodeId, pos: i32) -> NodeId {
        if query::is_member_expression(self.ast, expr) {
            let memb_selector = self.ast.get::<MemberExpression>(expr).selector;
            if query::is_call_expression(self.ast, memb_selector) {
                self.ast.get_mut::<CallExpression>(memb_selector).is_new = true;
            } else {
                // `assert(false)` (assertions are off in asc's JVM). Put the
                // call expression in the slot of the member expr.
                // QUIRK: this path does not set `is_new`.
                let get_sel = self
                    .ast
                    .try_get::<GetExpression>(memb_selector)
                    .expect("asc: NPE: internal error in CallExpression factory")
                    .sel;
                let sel = Selector {
                    mode: get_sel.mode,
                    ..Selector::new(get_sel.expr)
                };
                let call = self.alloc_nonterminal(new_call(sel, None), Some(expr), pos);
                self.ast.get_mut::<MemberExpression>(expr).selector = call;
            }
            expr
        } else if query::is_call_expression(self.ast, expr) {
            self.ast.get_mut::<CallExpression>(expr).is_new = true;
            expr
        } else {
            // `assert(false)` (assertions are off in asc's JVM).
            let sel = Selector {
                mode: SelMode::Empty,
                ..Selector::new(Some(expr))
            };
            let call = self.alloc_nonterminal(new_call(sel, None), Some(expr), pos);
            self.ast.get_mut::<CallExpression>(call).is_new = true;
            call
        }
    }

    /// `startPackage(cx, attrs, name)` passes `-1`, or
    /// `cx.input.positionOfNext()` in script-assist mode: the caller does that.
    // java: NodeFactory.java:1525 startPackage(Context,AttributeListNode,PackageNameNode,int) + :1517
    pub fn start_package(
        &mut self,
        cx: FileId,
        attrs: Option<NodeId>,
        name: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        let name = match name {
            Some(n) => n,
            None => {
                let ident = self.identifier(Atom::EMPTY, 0);
                let ids = self.package_identifiers(None, ident, false, -1);
                self.package_name_from_ids(ids, -1)
            }
        };

        let ids = self
            .ast
            .get::<PackageName>(name)
            .id
            .expect("asc: NPE: package name without identifiers");
        let id = query::to_identifier_string(self.ast, self.atoms, ids);

        let fexprs = self.ast.new_node_list();
        let clsdefs = self.ast.new_node_list();
        let used_namespaces = self.ast.new_ns_list();
        let used_def_namespaces = self.ast.new_ns_list();
        // java: PackageDefinitionNode.java:50 PackageDefinitionNode(Context,AttributeListNode,PackageNameNode,StatementListNode)
        let kind = NodeKind::PackageDefinition(Box::new(PackageDefinition {
            def: DefCommon {
                attrs,
                meta_data: None,
                pkgdef: None,
            },
            r#ref: None,
            name: Some(name),
            statements: None,
            fexprs,
            clsdefs,
            default_namespace: None,
            public_namespace: None,
            internal_namespace: None,
            used_namespaces,
            used_def_namespaces,
            imported_names: None,
            var_count: 0,
            temp_count: 0,
            package_retrieved: false,
            in_this_pkg: false,
        }));
        let node = self.alloc_in(cx, 0, kind);
        query::set_position_nonterminal(self.ast, node, Some(name), pos);
        self.ast.nf.pkg_names.insert(id, node);
        self.ast.nf.pkg_defs.push(node);

        if self.ast.nf.current_package.is_some() {
            self.host.parser_error(ErrorCode::NestedPackage);
        }

        self.ast.nf.current_package = Some(node);
        node
    }

    /// `None` where Java returns `null` (a nested package already reported).
    /// Brackets the statements with the package node itself (start and end
    /// markers).
    // java: NodeFactory.java:1555 finishPackage(Context,StatementListNode,int) + :1550
    pub fn finish_package(
        &mut self,
        cx: FileId,
        statements: Option<NodeId>,
        pos: i32,
    ) -> Option<NodeId> {
        let _ = (cx, pos);
        // nested package definition can cause this. Error has already been reported
        let node = self.ast.nf.current_package.take()?;

        // wrap statements in matching package nodes
        let statements = match statements {
            Some(s) => s,
            None => self.statement_list_concat(None, None),
        };

        let items = &mut self.ast.get_mut::<StatementList>(statements).items;
        items.insert(0, Some(node));
        items.push(Some(node));

        self.ast.get_mut::<PackageDefinition>(node).statements = Some(statements);
        self.ast.nf.use_stmts = None;
        Some(node)
    }

    // java: NodeFactory.java:1583 packageName(LiteralStringNode,int) + :1578
    pub fn package_name(&mut self, url: NodeId, pos: i32) -> NodeId {
        let kind = NodeKind::PackageName(PackageName {
            url: Some(url),
            id: None,
        });
        self.alloc_nonterminal(kind, Some(url), pos)
    }

    // java: NodeFactory.java:1595 packageName(PackageIdentifiersNode,int) + :1590
    pub fn package_name_from_ids(&mut self, id: NodeId, pos: i32) -> NodeId {
        query::clear_identifier_string(self.ast, id); // clear the string so it will regen
        let compound_name = query::to_identifier_string(self.ast, self.atoms, id);
        self.ast.nf.compound_names.insert(compound_name);

        let kind = NodeKind::PackageName(PackageName {
            url: None,
            id: Some(id),
        });
        self.alloc_nonterminal(kind, Some(id), pos)
    }

    // java: NodeFactory.java:1611 packageIdentifiers(PackageIdentifiersNode,IdentifierNode,boolean,int) + :1606
    pub fn package_identifiers(
        &mut self,
        node: Option<NodeId>,
        item: NodeId,
        is_definition: bool,
        pos: i32,
    ) -> NodeId {
        match node {
            Some(node) => {
                self.ast.get_mut::<PackageIdentifiers>(node).list.push(item);
                query::clear_identifier_string(self.ast, node); // clear the string so it will regen
                // The result is unused; the call refills the caches.
                query::to_identifier_string(self.ast, self.atoms, node);
                node
            }
            None => {
                let kind = NodeKind::PackageIdentifiers(Box::new(PackageIdentifiers {
                    list: vec![item],
                    pkg_part: None,
                    def_part: None,
                    is_definition,
                }));
                let node = self.alloc(0, kind);
                // `node.setPositionNonterminal(node, pos)`: its own (last item's) position.
                query::set_position_nonterminal(self.ast, node, Some(node), pos);
                node
            }
        }
    }

    // java: NodeFactory.java:1648 parameter(int,IdentifierNode,Node,Node,int) + :1633-1643
    pub fn parameter(
        &mut self,
        kind: TokenKind,
        identifier: Option<NodeId>,
        r#type: Option<NodeId>,
        init: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        let node = NodeKind::Parameter(new_parameter(kind, identifier, r#type, init));
        self.alloc_nonterminal(node, identifier, pos)
    }

    // java: NodeFactory.java:1660 parameterList(ParameterListNode,ParameterNode,int) + :1655
    pub fn parameter_list(&mut self, list: Option<NodeId>, item: NodeId, pos: i32) -> NodeId {
        match list {
            Some(list) => {
                self.ast.get_mut::<ParameterList>(list).items.push(item);
                list
            }
            None => {
                let kind = NodeKind::ParameterList(Box::new(ParameterList {
                    items: vec![item],
                    types: Vec::new(),
                    decl_styles: Vec::new(),
                    count: -1,
                }));
                self.alloc_nonterminal(kind, Some(item), pos)
            }
        }
    }

    // java: NodeFactory.java:1683 parenExpression(Node,int) + :1678
    pub fn paren_expression(&mut self, expr: Option<NodeId>, pos: i32) -> NodeId {
        let kind = NodeKind::ParenExpression(ParenExpression { expr });
        self.alloc_nonterminal(kind, expr, pos)
    }

    // java: NodeFactory.java:1695 parenListExpression(Node,int) + :1690
    pub fn paren_list_expression(&mut self, expr: Option<NodeId>, pos: i32) -> NodeId {
        let kind = NodeKind::ParenListExpression(ParenListExpression { expr });
        self.alloc_nonterminal(kind, expr, pos)
    }

    /// `x++`/`x--`: the member's get selector is replaced in place by an
    /// `IncrementNode` that keeps its mode (PORTING.md §2.1 A12).
    // java: NodeFactory.java:1702 postfixExpression(int,Node,int)
    pub fn postfix_expression(&mut self, op: TokenKind, expr: NodeId, pos: i32) -> NodeId {
        let mut member = None;
        if query::is_list(self.ast, expr) {
            let last = self
                .ast
                .get::<List>(expr)
                .items
                .last()
                .copied()
                .flatten()
                .expect("asc: NPE: empty list in postfixExpression");
            if query::is_member_expression(self.ast, last) {
                member = Some(last);
            }
        } else if query::is_member_expression(self.ast, expr) {
            member = Some(expr);
        }

        let get = member.and_then(|m| {
            let s = self.ast.get::<MemberExpression>(m).selector;
            query::is_get_expression(self.ast, s).then_some(s)
        });
        match (member, get) {
            (Some(member), Some(get)) => {
                let get_sel = self.ast.get::<GetExpression>(get).sel;
                let sel = Selector {
                    mode: get_sel.mode,
                    ..Selector::new(get_sel.expr)
                };
                let inc = self.alloc_terminal(new_increment(sel, op, true), pos);
                self.ast.get_mut::<MemberExpression>(member).selector = inc;
                let base = self.ast.get::<MemberExpression>(member).base;
                if query::is_indexed_member_expression(self.ast, member) {
                    self.indexed_member_expression(base, inc, -1)
                } else {
                    self.member_expression(base, inc, -1)
                }
            }
            _ => {
                // todo: should be an cx.error, not an ErrorNode?
                let at = self.ast[expr].pos as i32;
                self.error(
                    at,
                    ErrorCode::IncrementOperatorNotAReference as i32,
                    Atom::EMPTY,
                )
            }
        }
    }

    // java: NodeFactory.java:1746 pragmaExpression(IdentifierNode,Node,int)
    pub fn pragma_expression(
        &mut self,
        identifier: Option<NodeId>,
        arg: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        let kind = NodeKind::PragmaExpression(PragmaExpression { identifier, arg });
        self.alloc_terminal(kind, pos)
    }

    // java: NodeFactory.java:1753 pragma(ListNode,int)
    pub fn pragma(&mut self, list: Option<NodeId>, pos: i32) -> NodeId {
        self.alloc_terminal(NodeKind::Pragma(Pragma { list }), pos)
    }

    // java: NodeFactory.java:1765 program(Context,StatementListNode,int) + :1760
    pub fn program(&mut self, cx: FileId, statements: Option<NodeId>, pos: i32) -> NodeId {
        let statements = self.program_statements(statements);
        let program = self.new_program(Some(statements));
        let node = self.alloc_in(cx, -1, NodeKind::Program(Box::new(program)));
        query::set_position_nonterminal(self.ast, node, Some(statements), pos);
        self.fill_program(node);
        self.ast.nf.use_stmts = None;
        node
    }

    /// `if (statements == null) { statements = statementList(null,null); statements.was_empty = true; }`
    /// (the `(StatementListNode, StatementListNode)` overload).
    // java: n/a — NodeFactory.java:1767-1771 / :1791-1795
    fn program_statements(&mut self, statements: Option<NodeId>) -> NodeId {
        match statements {
            Some(s) => s,
            None => {
                let s = self.statement_list_concat(None, None);
                self.ast.get_mut::<StatementList>(s).was_empty = true;
                s
            }
        }
    }

    // java: NodeFactory.java:1789 binaryProgram(Context,StatementListNode,int) + :1784
    pub fn binary_program(&mut self, cx: FileId, statements: Option<NodeId>, pos: i32) -> NodeId {
        let statements = self.program_statements(statements);
        let program = self.new_program(Some(statements));
        let kind = NodeKind::BinaryProgram(Box::new(BinaryProgram {
            program,
            toplevel_definitions: Vec::new(),
        }));
        let node = self.alloc_in(cx, -1, kind);
        query::set_position_nonterminal(self.ast, node, Some(statements), pos);
        self.fill_program(node);
        node
    }

    // java: NodeFactory.java:1811 qualifiedIdentifier(Node,String,int) + :1806
    pub fn qualified_identifier(
        &mut self,
        qualifier: Option<NodeId>,
        name: Atom,
        pos: i32,
    ) -> NodeId {
        let node = self.new_identifier(name, Some(qualifier), pos);
        query::set_position_terminal(self.ast, node, pos);
        self.note_arguments(name);
        node
    }

    // java: NodeFactory.java:1824 qualifiedExpression(Node,Node,int)
    pub fn qualified_expression(
        &mut self,
        qualifier: Option<NodeId>,
        expr: NodeId,
        pos: i32,
    ) -> NodeId {
        // java: QualifiedExpressionNode.java:31 QualifiedExpressionNode(Node,Node,int): `super(qualifier, null, pos)`
        let kind = NodeKind::QualifiedExpression(Box::new(QualifiedExpression {
            qual: QualifiedIdentifier {
                ident: Identifier {
                    name: Atom::EMPTY,
                    r#ref: None,
                    auth_orig_type_token: None,
                },
                qualifier,
                is_config_name: false,
            },
            expr: Some(expr),
            nss: None,
        }));
        self.alloc_nonterminal(kind, Some(expr), pos)
    }

    /// The non-null form of [`Nf::rest_parameter_opt`].
    // java: NodeFactory.java:1836 restParameter(ParameterNode,int) + :1831
    pub fn rest_parameter(&mut self, expr: NodeId, pos: i32) -> NodeId {
        self.rest_parameter_opt(Some(expr), pos)
            .expect("asc: restParameter with a parameter returns a node")
    }

    /// `...` without a name reports `kError_RestParameterNotNamed` at
    /// `pos - 1` and returns `None` (Java `null`).
    // java: NodeFactory.java:1836 restParameter(ParameterNode,int) + :1831
    pub fn rest_parameter_opt(&mut self, expr: Option<NodeId>, pos: i32) -> Option<NodeId> {
        self.ast.nf.has_rest = true;

        match expr {
            None => {
                self.host
                    .error(pos.wrapping_sub(1), ErrorCode::RestParameterNotNamed);
                None
            }
            Some(expr) => {
                // java: RestParameterNode.java:30 RestParameterNode(ParameterNode)
                let p = *self.ast.get::<Parameter>(expr);
                let kind = NodeKind::RestParameter(RestParameter {
                    param: new_parameter(p.kind, p.identifier, p.r#type, p.init),
                    parameter: expr,
                });
                Some(self.alloc_nonterminal(kind, Some(expr), pos))
            }
        }
    }

    // java: NodeFactory.java:1858 restExpression(Node,int) + :1853
    pub fn rest_expression(&mut self, expr: Option<NodeId>, pos: i32) -> NodeId {
        let kind = NodeKind::RestExpression(RestExpression { expr });
        self.alloc_nonterminal(kind, expr, pos)
    }

    // java: NodeFactory.java:1870 returnStatement(Node,int) + :1865
    pub fn return_statement(&mut self, expr: Option<NodeId>, pos: i32) -> NodeId {
        let kind = NodeKind::ReturnStatement(ReturnStatement {
            expr,
            finally_inserted: false,
        });
        self.alloc_nonterminal(kind, expr, pos)
    }

    // java: NodeFactory.java:1882 setExpression(Node,ArgumentListNode,boolean,int) + :1877
    pub fn set_expression(
        &mut self,
        expr: NodeId,
        args: Option<NodeId>,
        is_constinit: bool,
        pos: i32,
    ) -> NodeId {
        let kind = NodeKind::SetExpression(SetExpression {
            sel: Selector::new(Some(expr)),
            args,
            value_type: None,
            is_constinit,
            is_initializer: false,
            gen_bits: None,
            void_result: false,
        });
        self.alloc_nonterminal(kind, Some(expr), pos)
    }

    /// A computed target with side effects (`f()[i] += 1`) is evaluated once:
    /// it goes through a temp register, and `get.expr` is overwritten in
    /// place with a load of that register (PORTING.md §2.1 A9, A11).
    // java: NodeFactory.java:1895 setExpression(GetExpressionNode,ArgumentListNode,boolean,int) + :1890
    pub fn set_expression_from_get(
        &mut self,
        get: NodeId,
        args: Option<NodeId>,
        is_constinit: bool,
        pos: i32,
    ) -> NodeId {
        let get_expr = self
            .ast
            .get::<GetExpression>(get)
            .sel
            .expr
            .expect("asc: NPE: GetExpressionNode without expr");
        if query::get_identifier(self.ast, get).is_some() {
            self.set_expression(get_expr, args, is_constinit, pos)
        } else if query::has_side_effect(self.ast, get_expr) {
            let no_type = Some(self.env.no_type);
            let reg = self.register(-1);
            let store = self.store_register(reg, get_expr, no_type, -1);
            let expr = self.list(None, Some(store), -1);
            let load = self.load_register(reg, no_type, -1);
            let expr = self.list(Some(expr), Some(load), -1);

            let load = self.load_register(reg, no_type, -1);
            self.ast.get_mut::<GetExpression>(get).sel.expr = Some(load);
            self.set_expression(expr, args, is_constinit, pos)
        } else {
            self.set_expression(get_expr, args, is_constinit, pos)
        }
    }

    /// Appends `item`, with the asdoc bookkeeping: metadata in front of a
    /// definition is attached to it (PORTING.md §2.1 A13), optionally a
    /// default doc comment is added, and an include directive is spliced in
    /// as `include, <included statements…>, include`.
    // java: NodeFactory.java:1929 statementList(StatementListNode,Node,int) + :1924
    pub fn statement_list(
        &mut self,
        list: Option<NodeId>,
        item: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        let is_def = item.is_some_and(|i| self.ast.is::<DefCommon>(i));
        let is_include = item.is_some_and(|i| self.ast.tag(i) == NodeTag::IncludeDirective);
        let create_default_doc_comments = self.ast.nf.create_default_doc_comments;

        match list {
            Some(list) => {
                // some forms of metaData can have DocComments associated with
                // them. They are also associated with a definition
                if let Some(meta) = item.filter(|&i| self.ast.tag(i) == NodeTag::MetaData) {
                    for i in (0..self.ast.get::<StatementList>(list).items.len()).rev() {
                        let Some(n) = self.ast.get::<StatementList>(list).items[i] else {
                            continue;
                        };
                        if let Some(doc) = self.ast.try_get_mut::<DocComment>(n) {
                            if doc.meta_data.is_none() {
                                doc.meta_data = Some(meta);
                            }
                            break;
                        } else if self.ast.is::<MetaData>(n) || self.ast.is::<DefCommon>(n) {
                            break;
                        }
                    }
                }

                let mut has_doc = false;

                if let Some(def) = item.filter(|_| is_def && !is_include) {
                    for i in (0..self.ast.get::<StatementList>(list).items.len()).rev() {
                        let n = self.ast.get::<StatementList>(list).items[i];
                        match n.filter(|&n| self.ast.is::<MetaData>(n)) {
                            Some(n) => {
                                if self.ast.get::<MetaData>(n).def.is_none() {
                                    self.ast.get_mut::<MetaData>(n).def = Some(def);
                                    query::add_meta_data_node(self.ast, def, n);
                                    // cn: Some metadata like [Style] can have its own
                                    // docCommentNode which is not associated with the
                                    // definition that metadata is. Don't mark as true
                                    // if we are preceded by a docComment that belongs
                                    // to a piece of metaData
                                    if self
                                        .ast
                                        .try_get::<DocComment>(n)
                                        .is_some_and(|doc| doc.meta_data.is_none())
                                    {
                                        has_doc = true;
                                    }
                                }
                            }
                            None => {
                                // cn: includeStatementNodes bracket included nodes.
                                // Included file could contain metadata, skip bracket.
                                let is_include_bracket =
                                    n.is_some_and(|n| self.ast.tag(n) == NodeTag::IncludeDirective);
                                if !is_include_bracket {
                                    break;
                                }
                            }
                        }
                    }
                    if !has_doc && create_default_doc_comments {
                        let dcn = self.default_doc_comment(def, pos);
                        // cn: ensure docComment is the first piece of metaData.
                        // Necessary for DocCommentNode.emit to skip over duplicates
                        // when more than one docComment is specified for a single
                        // definition.
                        match self.ast.get::<DefCommon>(def).meta_data {
                            None => query::add_meta_data_node(self.ast, def, dcn),
                            Some(md) => self
                                .ast
                                .get_mut::<StatementList>(md)
                                .items
                                .insert(0, Some(dcn)),
                        }
                        self.ast
                            .get_mut::<StatementList>(list)
                            .items
                            .push(Some(dcn));
                    }
                }

                if !self.env.script_assist_parsing && is_include {
                    let idn = item.expect("checked above");
                    let included = self.included_statements(idn);
                    let items = &mut self.ast.get_mut::<StatementList>(list).items;
                    items.push(Some(idn));
                    // first element of a program statementlist may be a
                    // synthetically inserted "void 0" used as the default cv
                    // value. cn: that is no longer true, add all the elements.
                    items.extend(included);
                    items.push(Some(idn));
                } else {
                    self.ast.get_mut::<StatementList>(list).items.push(item);
                }
                list
            }
            None => {
                let item_pos = item.map_or(-1, |i| query::pos(self.ast, i) as i32);
                let node = if let Some(def) = item.filter(|_| is_def && create_default_doc_comments)
                {
                    let dcn = self.default_doc_comment(def, pos);
                    query::add_meta_data_node(self.ast, def, dcn);

                    let node =
                        self.alloc_nonterminal(new_statement_list(Some(dcn)), item, item_pos);
                    self.ast.get_mut::<StatementList>(node).items.push(item);
                    node
                } else {
                    self.alloc_nonterminal(new_statement_list(item), item, item_pos)
                };

                if !self.env.script_assist_parsing && is_include {
                    let idn = item.expect("checked above");
                    let included = self.included_statements(idn);
                    let items = &mut self.ast.get_mut::<StatementList>(node).items;
                    items.extend(included);
                    items.push(Some(idn));
                }
                node
            }
        }
    }

    /// `idn.program.statements.items` of an include directive.
    // java: n/a — NodeFactory.java:2006 / :2034
    fn included_statements(&self, idn: NodeId) -> Vec<Option<NodeId>> {
        let program = self
            .ast
            .get::<IncludeDirective>(idn)
            .program
            .expect("asc: NPE: include directive without program");
        let statements = self
            .ast
            .get::<Program>(program)
            .statements
            .expect("asc: NPE: included program without statements");
        self.ast.get::<StatementList>(statements).items.clone()
    }

    // java: NodeFactory.java:2043 statementList(StatementListNode,StatementListNode)
    pub fn statement_list_concat(
        &mut self,
        first: Option<NodeId>,
        second: Option<NodeId>,
    ) -> NodeId {
        let first = match first {
            Some(f) => f,
            None => {
                let second_pos = second.map_or(-1, |s| query::pos(self.ast, s) as i32);
                self.alloc_nonterminal(new_statement_list(None), second, second_pos)
            }
        };

        if let Some(second) = second {
            let items = self.ast.get::<StatementList>(second).items.clone();
            self.ast.get_mut::<StatementList>(first).items.extend(items);
        }

        first
    }

    // java: NodeFactory.java:2059 superExpression(Node,int)
    pub fn super_expression(&mut self, expr: Option<NodeId>, pos: i32) -> NodeId {
        self.alloc_terminal(NodeKind::SuperExpression(SuperExpression { expr }), pos)
    }

    // java: NodeFactory.java:2071 superStatement(CallExpressionNode,int) + :2066
    pub fn super_statement(&mut self, call: NodeId, pos: i32) -> NodeId {
        let kind = NodeKind::SuperStatement(SuperStatement {
            call: Some(call),
            baseobj: None,
        });
        self.alloc_nonterminal(kind, Some(call), pos)
    }

    // java: NodeFactory.java:2083 switchStatement(Node,StatementListNode,int) + :2078
    pub fn switch_statement(
        &mut self,
        expr: Option<NodeId>,
        statements: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        let kind = NodeKind::SwitchStatement(SwitchStatement {
            expr,
            statements,
            loop_index: 0,
        });
        self.alloc_nonterminal(kind, expr, pos)
    }

    // java: NodeFactory.java:2090 thisExpression(int)
    pub fn this_expression(&mut self, pos: i32) -> NodeId {
        self.alloc_terminal(NodeKind::ThisExpression(ThisExpression), pos)
    }

    // java: NodeFactory.java:2097 throwStatement(Node,int)
    pub fn throw_statement(&mut self, list: Option<NodeId>, pos: i32) -> NodeId {
        let kind = NodeKind::ThrowStatement(ThrowStatement {
            expr: list,
            finally_inserted: false,
        });
        self.alloc_terminal(kind, pos)
    }

    // java: NodeFactory.java:2109 tryStatement(StatementListNode,StatementListNode,FinallyClauseNode,int) + :2104
    pub fn try_statement(
        &mut self,
        tryblock: Option<NodeId>,
        catchlist: Option<NodeId>,
        finallyblock: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        let tryblock = match tryblock {
            Some(t) => t,
            None => {
                let empty = self.empty_statement();
                self.statement_list(None, Some(empty), -1)
            }
        };
        let kind = NodeKind::TryStatement(TryStatement {
            tryblock: Some(tryblock),
            catchlist,
            finallyblock,
            finally_inserted: false,
            loop_index: 0,
        });
        self.alloc_nonterminal(kind, Some(tryblock), pos)
    }

    /// Also builds the default catch-all clause (`catch { throw; }`) that
    /// makes the finally block run on exceptions.
    // java: NodeFactory.java:2125 finallyClause(StatementListNode,int) + :2120
    pub fn finally_clause(&mut self, block: Option<NodeId>, pos: i32) -> NodeId {
        let block = match block {
            Some(b) => b,
            None => {
                let empty = self.empty_statement();
                self.statement_list(None, Some(empty), -1)
            }
        };

        // default catch_clause so that finally will work.
        let rethrow = self.throw_statement(None, 0);
        let rethrow = self.statement_list(None, Some(rethrow), -1);
        let catch_clause = self.catch_clause(None, Some(rethrow), -1);

        let kind = NodeKind::FinallyClause(FinallyClause {
            statements: Some(block),
            default_catch: Some(catch_clause),
        });
        self.alloc_nonterminal(kind, Some(block), pos)
    }

    // java: NodeFactory.java:2145 typedIdentifier(Node,Node,int) + :2140
    pub fn typed_identifier(
        &mut self,
        identifier: NodeId,
        r#type: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        let kind = NodeKind::TypedIdentifier(TypedIdentifier {
            identifier,
            r#type,
            no_anno: false,
        });
        self.alloc_nonterminal(kind, Some(identifier), pos)
    }

    /// `delete`, `++` and `--` return a member expression whose selector is
    /// replaced in place (PORTING.md §2.1 A12); `-literal` folds into the
    /// literal; everything else is a `UnaryExpressionNode`.
    // java: NodeFactory.java:2157 unaryExpression(int,Node,int) + :2152
    pub fn unary_expression(&mut self, op: TokenKind, expr: NodeId, pos: i32) -> NodeId {
        let mut expr = expr;

        if op == TokenKind::Delete {
            let mut member = None;
            if query::is_member_expression(self.ast, expr) {
                member = self.ast.is::<MemberExpression>(expr).then_some(expr);
            } else if query::is_list(self.ast, expr) {
                let item = self
                    .ast
                    .get::<List>(expr)
                    .items
                    .last()
                    .copied()
                    .flatten()
                    .expect("asc: NPE: empty list in delete");
                member = self.ast.is::<MemberExpression>(item).then_some(item);
            }
            // else: Its just a regular old expression

            let get = member.and_then(|m| {
                let s = self.ast.get::<MemberExpression>(m).selector;
                query::is_get_expression(self.ast, s).then_some(s)
            });
            match (member, get) {
                (Some(member), Some(get)) => {
                    let get_sel = self.ast.get::<GetExpression>(get).sel;
                    let sel = Selector {
                        mode: get_sel.mode,
                        ..Selector::new(get_sel.expr)
                    };
                    let del = self.alloc_nonterminal(new_delete(sel, op), Some(expr), pos);
                    self.ast.get_mut::<MemberExpression>(member).selector = del;
                    let base = self.ast.get::<MemberExpression>(member).base;
                    // ISSUE: eliminate IndexedMemberExpression
                    if query::is_indexed_member_expression(self.ast, member) {
                        self.indexed_member_expression(base, del, -1)
                    } else {
                        self.member_expression(base, del, -1)
                    }
                }
                _ => {
                    // expr does not result in a reference, evaluate the
                    // expression and return true.
                    let sel = Selector::new(Some(expr));
                    self.alloc_nonterminal(new_delete(sel, op), Some(expr), pos)
                }
            }
        } else if op == TokenKind::PlusPlus || op == TokenKind::MinusMinus {
            while query::is_list(self.ast, expr) {
                if query::size(self.ast, expr) != 1 {
                    // QUIRK: Java calls `error(errCode, pos)` against the
                    // signature `error(int pos, int errCode)`: the node gets the
                    // error code as its position and the position as its code.
                    let code = if op == TokenKind::PlusPlus {
                        ErrorCode::InvalidIncrementOperand
                    } else {
                        ErrorCode::InvalidDecrementOperand
                    };
                    return self.error(code as i32, pos, Atom::EMPTY);
                }
                expr = self.ast.get::<List>(expr).items[0].expect("asc: NPE: null list item");
            }

            let member = query::is_member_expression(self.ast, expr).then_some(expr);
            let get = member.and_then(|m| {
                let s = self.ast.get::<MemberExpression>(m).selector;
                query::is_get_expression(self.ast, s).then_some(s)
            });
            match (member, get) {
                (Some(member), Some(get)) => {
                    let get_expr = self.ast.get::<GetExpression>(get).sel.expr;
                    // QUIRK: unlike postfixExpression, the get's mode is not
                    // copied, so `++a[i]` loses the bracket mode and is never
                    // an indexed member expression below.
                    let sel = Selector::new(get_expr);
                    let inc =
                        self.alloc_nonterminal(new_increment(sel, op, false), Some(expr), pos);
                    self.ast.get_mut::<MemberExpression>(member).selector = inc;
                    let base = self.ast.get::<MemberExpression>(member).base;
                    if query::is_indexed_member_expression(self.ast, member) {
                        self.indexed_member_expression(base, inc, -1)
                    } else {
                        self.member_expression(base, inc, -1)
                    }
                }
                _ => {
                    let node = self.error(
                        pos,
                        ErrorCode::IncrementOperatorNotAReference as i32,
                        Atom::EMPTY,
                    );
                    query::set_position_nonterminal(self.ast, node, Some(expr), pos);
                    node
                }
            }
        } else if query::is_literal_number(self.ast, expr)
            && (op == TokenKind::Plus || op == TokenKind::Minus)
        {
            if op == TokenKind::Minus {
                query::negate(self.ast, self.atoms, expr);
            } else if self.env.script_assist_parsing {
                let value = self.ast.get::<LiteralNumber>(expr).value;
                let mut s = Wtf8Buf::new();
                s.push_str("+");
                s.push_wtf8(self.atoms.wtf8(value));
                let value = self.atoms.intern_wtf8(&s);
                self.ast.get_mut::<LiteralNumber>(expr).value = value;
            }
            expr
        } else {
            let kind = NodeKind::UnaryExpression(UnaryExpression {
                expr,
                op,
                r#ref: None,
                slot: None,
                number_usage: None,
                void_result: false,
            });
            self.alloc_nonterminal(kind, Some(expr), pos)
        }
    }

    /// Also appends the directive to `use_stmts`.
    // java: NodeFactory.java:2285 useDirective(AttributeListNode,Node,int) + :2279
    pub fn use_directive(
        &mut self,
        attrs: Option<NodeId>,
        expr: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        let kind = NodeKind::UseDirective(UseDirective {
            def: self.def_common(attrs),
            expr,
            r#ref: None,
        });
        let node = self.alloc_nonterminal(kind, expr, pos);
        let use_stmts = self.ast.nf.use_stmts;
        self.ast.nf.use_stmts = Some(self.statement_list(use_stmts, Some(node), -1));
        node
    }

    // java: NodeFactory.java:2299 usePragma(Node,Node,int) + :2293
    pub fn use_pragma(&mut self, id: Option<NodeId>, argument: Option<NodeId>, pos: i32) -> NodeId {
        use number_usage::*;
        let pragma = UsePragma {
            identifier: id,
            argument,
        };
        let mut kind = None;
        if let Some(ident) = id.filter(|&i| self.ast.is::<Identifier>(i) && self.env.es4_numerics) {
            let idval = query::to_identifier_string(self.ast, self.atoms, ident);
            let numeric = |mode| {
                Some(NodeKind::UseNumeric(UseNumeric {
                    pragma,
                    numeric_mode: mode,
                }))
            };
            kind = match self.atoms.str(idval) {
                "precision" => Some(NodeKind::UsePrecision(UsePrecision {
                    pragma,
                    precision: self.use_precision(argument),
                })),
                "rounding" => Some(NodeKind::UseRounding(UseRounding {
                    pragma,
                    mode: self.use_rounding(argument),
                })),
                "decimal" => numeric(USE_DECIMAL),
                "double" => numeric(USE_DOUBLE),
                "int" => numeric(USE_INT),
                "uint" => numeric(USE_UINT),
                "Number" => numeric(USE_NUMBER),
                _ => None,
            };
        }
        // nothing matched
        let kind = kind.unwrap_or(NodeKind::UsePragma(pragma));
        //use_stmts = statementList(use_stmts,node);
        self.alloc_terminal(kind, pos)
    }

    /// `UsePrecisionNode.precision`: 34 unless the argument is a number
    /// literal (`intValue()`, which throws on a non-integer literal).
    // java: UsePrecisionNode.java:33 UsePrecisionNode(Node,Node)
    fn use_precision(&self, argument: Option<NodeId>) -> i32 {
        match argument.filter(|&a| self.ast.is::<LiteralNumber>(a)) {
            Some(a) => query::int_value(self.ast, self.atoms, a)
                .expect("asc: NumberFormatException in UsePrecisionNode"),
            None => 34, // until proven otherwise
        }
    }

    /// `UseRoundingNode.mode` from the argument identifier.
    // java: UseRoundingNode.java:34 UseRoundingNode(Node,Node)
    fn use_rounding(&mut self, argument: Option<NodeId>) -> i32 {
        use number_usage::*;
        let mut mode = ROUND_HALF_EVEN; // until proven otherwise
        if let Some(arg) = argument.filter(|&a| self.ast.is::<Identifier>(a)) {
            let arg = query::to_identifier_string(self.ast, self.atoms, arg);
            mode = match self.atoms.str(arg) {
                "HALF_EVEN" => ROUND_HALF_EVEN,
                "DOWN" => ROUND_DOWN,
                "FLOOR" => ROUND_FLOOR,
                "UP" => ROUND_UP,
                "CEILING" => ROUND_CEILING,
                "HALF_UP" => ROUND_HALF_UP,
                "HALF_DOWN" => ROUND_HALF_DOWN,
                // should report error if something else
                _ => mode,
            };
        }
        // should report error if not identifier
        mode
    }

    // java: NodeFactory.java:2340 variableBinding(AttributeListNode,int,TypedIdentifierNode,Node,int) + :2335
    pub fn variable_binding(
        &mut self,
        attrs: Option<NodeId>,
        kind: TokenKind,
        identifier: NodeId,
        initializer: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        let old = self.ast.get::<TypedIdentifier>(identifier).identifier;
        let q = self.qualify_name(attrs, old);
        self.ast.get_mut::<TypedIdentifier>(identifier).identifier = q;
        // java: VariableBindingNode.java:38 VariableBindingNode(PackageDefinitionNode,AttributeListNode,int,TypedIdentifierNode,Node)
        let node = NodeKind::VariableBinding(VariableBinding {
            variable: identifier,
            initializer,
            r#ref: None,
            typeref: None,
            attrs,
            debug_name: None,
            kind,
            in_package: self.ast.nf.current_package.is_some(),
        });
        self.alloc_nonterminal(node, Some(identifier), pos)
    }

    // java: NodeFactory.java:2354 variableDefinition(AttributeListNode,int,ListNode,int) + :2348
    pub fn variable_definition(
        &mut self,
        attrs: Option<NodeId>,
        kind: TokenKind,
        list: NodeId,
        pos: i32,
    ) -> NodeId {
        let node = NodeKind::VariableDefinition(VariableDefinition {
            def: self.def_common(attrs),
            kind,
            list,
        });
        self.alloc_nonterminal(node, Some(list), pos)
    }

    // java: NodeFactory.java:2366 withStatement(Node,Node,int) + :2361
    pub fn with_statement(
        &mut self,
        expr: Option<NodeId>,
        stmt: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        let stmt = self.wrap_statement(stmt);
        let kind = NodeKind::WithStatement(WithStatement {
            expr,
            statement: stmt,
            activation: None,
        });
        self.alloc_nonterminal(kind, expr, pos)
    }

    // java: NodeFactory.java:2387 whileStatement(Node,Node,int) + :2381
    pub fn while_statement(
        &mut self,
        expr: Option<NodeId>,
        stmt: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        let stmt = self.wrap_statement(stmt);
        let kind = NodeKind::WhileStatement(WhileStatement {
            expr,
            statement: stmt,
            loop_index: 0,
        });
        self.alloc_nonterminal(kind, expr, pos)
    }

    // Begin nodes that are created during semantic analysis.

    // java: NodeFactory.java:2404 invoke(String,ArgumentListNode,int)
    pub fn invoke(&mut self, name: Atom, args: Option<NodeId>, pos: i32) -> NodeId {
        let kind = NodeKind::Invoke(Invoke {
            sel: Selector::new(None),
            name,
            args,
            index: 0,
        });
        self.alloc_terminal(kind, pos)
    }

    /// `error(pos, code)` passes `arg = Atom::EMPTY`; `error(code)` also
    /// `pos = -1`.
    // java: NodeFactory.java:2416 error(int,int,String) + :2411,2423
    pub fn error(&mut self, pos: i32, err_code: i32, arg: Atom) -> NodeId {
        let kind = NodeKind::Error(ParseError {
            error_arg: arg,
            error_code: err_code,
        });
        self.alloc_terminal(kind, pos)
    }

    // java: NodeFactory.java:2430 hasNext(RegisterNode,RegisterNode,int)
    pub fn has_next(
        &mut self,
        object_register: NodeId,
        index_register: NodeId,
        pos: i32,
    ) -> NodeId {
        let kind = NodeKind::HasNext(HasNext {
            object_register,
            index_register,
        });
        self.alloc_terminal(kind, pos)
    }

    // java: NodeFactory.java:2439 loadRegister(RegisterNode,TypeValue,int)
    pub fn load_register(&mut self, reg: NodeId, r#type: Option<ObjId>, pos: i32) -> NodeId {
        let kind = NodeKind::LoadRegister(LoadRegister {
            reg,
            r#type,
            void_result: false,
        });
        self.alloc_terminal(kind, pos)
    }

    // java: NodeFactory.java:2446 storeRegister(RegisterNode,Node,TypeValue,int)
    pub fn store_register(
        &mut self,
        reg: NodeId,
        expr: NodeId,
        r#type: Option<ObjId>,
        pos: i32,
    ) -> NodeId {
        let kind = NodeKind::StoreRegister(StoreRegister {
            reg,
            expr,
            r#type,
            void_result: false,
        });
        self.alloc_nonterminal(kind, Some(expr), pos)
    }

    // java: NodeFactory.java:2453 toObject(Node,int)
    pub fn to_object(&mut self, expr: NodeId, pos: i32) -> NodeId {
        self.alloc_nonterminal(NodeKind::ToObject(ToObject { expr }), Some(expr), pos)
    }

    // java: NodeFactory.java:2465 box(Node,TypeValue,int) + :2460
    pub fn box_(&mut self, expr: NodeId, actual: Option<ObjId>, pos: i32) -> NodeId {
        let kind = NodeKind::Box(BoxExpr {
            expr,
            actual,
            void_result: false,
        });
        self.alloc_nonterminal(kind, Some(expr), pos)
    }

    /// Does not wrap a coerce node with another redundant one.
    // java: NodeFactory.java:2477 coerce(Node,TypeInfo,TypeInfo,boolean,int) + :2472
    pub fn coerce(
        &mut self,
        expr: NodeId,
        actual: Option<TypeInfoId>,
        expected: Option<TypeInfoId>,
        is_explicit: bool,
        pos: i32,
    ) -> NodeId {
        if let Some(cn) = self.ast.try_get::<Coerce>(expr)
            && cn.actual == actual
            && cn.expected == expected
            && (cn.is_explicit || !is_explicit)
        {
            // don't wrap a coerce node with another redundant one
            return expr;
        }
        let kind = NodeKind::Coerce(Coerce {
            expr,
            actual,
            expected,
            void_result: false,
            is_explicit,
        });
        self.alloc_nonterminal(kind, Some(expr), pos)
    }

    // java: NodeFactory.java:2493 metaData(LiteralArrayNode,int)
    pub fn meta_data(&mut self, data: Option<NodeId>, pos: i32) -> NodeId {
        let kind = NodeKind::MetaData(MetaData {
            data,
            md: None,
            def: None,
        });
        self.alloc_terminal(kind, pos)
    }

    // java: NodeFactory.java:2500 docComment(LiteralArrayNode,int)
    pub fn doc_comment(&mut self, data: Option<NodeId>, pos: i32) -> NodeId {
        let kind = NodeKind::DocComment(DocComment {
            meta: MetaData {
                data,
                md: None,
                def: None,
            },
            meta_data: None,
            is_default: false,
        });
        self.alloc_terminal(kind, pos)
    }

    // java: NodeFactory.java:2507 comment(String,int,int)
    pub fn comment(&mut self, val: Atom, ctype: TokenKind, pos: i32) -> NodeId {
        let kind = NodeKind::Comment(Comment {
            r#type: ctype,
            comment: val,
        });
        self.alloc_terminal(kind, pos)
    }

    /// Also records the node as the factory's current `dxns`.
    // java: NodeFactory.java:2514 defaultXMLNamespace(Node,int)
    pub fn default_xml_namespace(&mut self, expr: Option<NodeId>, pos: i32) -> NodeId {
        let kind = NodeKind::DefaultXmlNamespace(DefaultXmlNamespace { expr, r#ref: None });
        let node = self.alloc_terminal(kind, pos);
        self.ast.nf.dxns = Some(node);
        self.ast.nf.has_dxns = true;
        node
    }

    // java: NodeFactory.java:2523 register(int)
    pub fn register(&mut self, pos: i32) -> NodeId {
        self.alloc_terminal(NodeKind::Register(Register::default()), pos)
    }

    /// `xml.(expr)`: a loop over `expr1` that appends each element for
    /// which `expr2` holds (evaluated `with` the element) to a fresh
    /// XMLList, followed by a load of that list (PORTING.md §2.1 A11).
    // java: NodeFactory.java:2530 filterOperator(Node,Node,int)
    pub fn filter_operator(&mut self, expr1: NodeId, expr2: NodeId, pos: i32) -> NodeId {
        if self.env.script_assist_parsing {
            let get = self.get_expression(expr2, -1);
            return self.member_expression(Some(expr1), get, -1);
        }

        let var_reg = self.register(pos); // p in for each ( var p in o ) { }
        let tmp_reg = self.register(pos); // holds the XMLList result
        let ndx_reg = self.register(pos);
        let obj_reg = self.register(pos); // expr1

        let (no_type, int_type) = (Some(self.env.no_type), Some(self.env.int_type));

        let args = self.argument_list(None, Some(expr1), -1);
        let name = self.atoms.intern("[[CheckFilterOperand]]");
        let check_filter = self.invoke(name, Some(args), pos);

        // Coerce the object to type *, since it will be mutated by OP_hasnext
        let no_type_ti = self.env.no_type_ti;
        let untyped_expr = self.coerce(check_filter, None, Some(no_type_ti), true, pos);

        let zero = self.atoms.intern("0");
        let zero = self.literal_number(zero, pos);
        let store_ndx = self.store_register(ndx_reg, zero, int_type, pos);
        let init = self.list(None, Some(store_ndx), -1);
        let store_obj = self.store_register(obj_reg, untyped_expr, no_type, pos);
        let init = self.list(Some(init), Some(store_obj), -1);
        let empty = self.literal_string(Atom::EMPTY, pos);
        let xml_parts = self.list(None, Some(empty), -1);
        let xml = self.literal_xml(Some(xml_parts), true /*is_xmllist*/, pos);
        let store_tmp = self.store_register(tmp_reg, xml, no_type, pos);
        let init = self.list(Some(init), Some(store_tmp), -1);

        let test = self.has_next(obj_reg, ndx_reg, pos);

        let load_obj = self.load_register(obj_reg, no_type, pos);
        let load_ndx = self.load_register(ndx_reg, int_type, pos);
        let args = self.argument_list(None, Some(load_ndx), -1);
        let name = self.atoms.intern("[[NextValue]]");
        let next = self.invoke(name, Some(args), pos);
        let next = self.member_expression(Some(load_obj), next, -1);
        let store_var = self.store_register(var_reg, next, no_type, pos);
        let incr = self.expression_statement(store_var, -1);
        // treat as var statement, don't save result for cv
        self.ast.get_mut::<ExpressionStatement>(incr).is_var_stmt = true;

        // tmp[ndx] = var
        let load_ndx = self.load_register(ndx_reg, int_type, pos);
        let load_var = self.load_register(var_reg, no_type, pos);
        let args = self.argument_list(None, Some(load_var), -1);
        let setx = self.set_expression(load_ndx, Some(args), /*is_constinit=*/ false, -1);
        self.ast.get_mut::<Selector>(setx).mode = SelMode::Empty; // synthetic

        let load_tmp = self.load_register(tmp_reg, no_type, pos);
        let append = self.member_expression(Some(load_tmp), setx, pos);
        let append = self.expression_statement(append, pos);
        let stmt2 = self.statement_list(None, Some(append), pos);

        let stmt = self.statement_list(None, Some(incr), -1);
        let load_var = self.load_register(var_reg, no_type, pos);
        let cond = self.list(None, Some(expr2), -1);
        let filter = self.if_statement(cond, Some(stmt2), None, -1);
        let with = self.with_statement(Some(load_var), Some(filter), -1);
        let stmt = self.statement_list(Some(stmt), Some(with), -1);

        let node = self.for_statement(
            Some(init),
            Some(test),
            None,
            Some(stmt),
            false, /*is_forin*/
            pos,
        );
        // force alloc of tmp_reg
        let head = self.statement_list(None, Some(tmp_reg), pos);
        let head = self.statement_list(Some(head), Some(node), -1);
        let result = self.load_register(tmp_reg, no_type, pos);
        self.statement_list(Some(head), Some(result), -1)
    }
}

// ---------------------------------------------------------------------------
// Payload constructors (Java constructors without side effects)

// java: CallExpressionNode.java:31 CallExpressionNode(Node,ArgumentListNode)
fn new_call(sel: Selector, args: Option<NodeId>) -> NodeKind {
    NodeKind::CallExpression(CallExpression {
        sel,
        args,
        is_new: false,
        void_result: false,
    })
}

// java: ApplyTypeExprNode.java:30 ApplyTypeExprNode(Node,ListNode)
fn new_apply(sel: Selector, type_args: Option<NodeId>) -> NodeKind {
    NodeKind::ApplyTypeExpr(ApplyTypeExpr { sel, type_args })
}

// java: IncrementNode.java:33 IncrementNode(int,Node,boolean)
fn new_increment(sel: Selector, op: TokenKind, is_postfix: bool) -> NodeKind {
    NodeKind::Increment(Increment {
        sel,
        op,
        is_postfix,
        slot: None,
        number_usage: None,
        void_result: false,
    })
}

// java: DeleteExpressionNode.java:31 DeleteExpressionNode(int,Node)
fn new_delete(sel: Selector, op: TokenKind) -> NodeKind {
    NodeKind::DeleteExpression(DeleteExpression {
        sel,
        op,
        slot: None,
        void_result: false,
    })
}

// java: ForStatementNode.java:34 ForStatementNode(Node,Node,Node,Node,boolean)
fn new_for(
    initialize: Option<NodeId>,
    test: Option<NodeId>,
    increment: Option<NodeId>,
    statement: Option<NodeId>,
    is_forin: bool,
) -> NodeKind {
    NodeKind::ForStatement(ForStatement {
        initialize,
        test,
        increment,
        statement,
        is_forin,
        loop_index: 0,
    })
}

// java: FunctionSignatureNode.java:37 FunctionSignatureNode(ParameterListNode,Node) + :48
fn new_signature(
    parameter: Option<NodeId>,
    result: Option<NodeId>,
    inits: Option<NodeId>,
) -> NodeKind {
    NodeKind::FunctionSignature(FunctionSignature {
        parameter,
        result,
        r#type: None,
        typeref: None,
        inits,
        no_anno: false,
        void_anno: false,
    })
}

// java: ParameterNode.java:37 ParameterNode(int,IdentifierNode,Node,Node)
fn new_parameter(
    kind: TokenKind,
    identifier: Option<NodeId>,
    r#type: Option<NodeId>,
    init: Option<NodeId>,
) -> Parameter {
    Parameter {
        kind,
        identifier,
        r#type,
        init,
        r#ref: None,
        typeref: None,
        attrs: None,
        no_anno: false,
    }
}

// java: LiteralStringNode.java:67 LiteralStringNode(String,boolean,boolean)
fn new_string(value: Atom, delimiter: Delimiter) -> NodeKind {
    NodeKind::LiteralString(LiteralString {
        value,
        delimiter,
        void_result: false,
    })
}

// java: StatementListNode.java:40 StatementListNode(Node)
fn new_statement_list(item: Option<NodeId>) -> NodeKind {
    NodeKind::StatementList(Box::new(StatementList {
        items: item.into_iter().map(Some).collect(),
        ..StatementList::default()
    }))
}

/// Java `node.toString()` with `Node.useDebugToStrings == false` (it reaches
/// the `kError_Parser_keywordInsteadOfTypeExpr` message). Most classes
/// return their name without `Node`; the exceptions are spelled out.
// java: Node.java:146 toString() (and every *Node.toString() override)
fn node_to_string(ast: &Ast, atoms: &Interner, id: NodeId) -> String {
    use number_usage::{NUMERIC_MODE_NAMES, ROUNDING_MODE_NAME};
    let s = match &ast[id].kind {
        NodeKind::ApplyTypeExpr(_) => "ApplyTypeExpression",
        NodeKind::Box(_) | NodeKind::Coerce(_) => "Node",
        NodeKind::Comment(c) => return atoms.str(c.comment).to_owned(),
        NodeKind::ConfigNamespaceDefinition(_) => "NamespaceDefinition",
        NodeKind::DocComment(_) => "MetaData",
        NodeKind::FunctionName(_) => "functionname",
        NodeKind::ImportDirective(_) => "importdirective",
        NodeKind::Import(_) => "ImportNode",
        NodeKind::Increment(_) => "IncrementNode",
        NodeKind::Inheritance(_) => "inheritance",
        NodeKind::StatementList(l) => {
            let last = l
                .items
                .last()
                .copied()
                .flatten()
                .expect("asc: NPE in StatementListNode.toString()");
            return node_to_string(ast, atoms, last);
        }
        NodeKind::TypeExpression(_) => "TypeEpression", // QUIRK: Java's typo
        NodeKind::UntypedVariableBinding(_) => "VariableBinding",
        NodeKind::UseNumeric(u) => {
            return format!(
                "UsePrecision {}",
                NUMERIC_MODE_NAMES[u.numeric_mode as usize]
            );
        }
        NodeKind::UsePrecision(u) => return format!("UsePrecision {}", u.precision),
        NodeKind::UseRounding(u) => {
            return format!("UseRounding {}", ROUNDING_MODE_NAME[u.mode as usize]);
        }
        NodeKind::VariableDefinition(_) => "VarDefinition",
        NodeKind::Error(_) => "Error",
        _ => {
            let class = ast[id].tag().java_class();
            return class.strip_suffix("Node").unwrap_or(class).to_owned();
        }
    };
    s.to_owned()
}

#[cfg(test)]
#[path = "factory_tests.rs"]
mod tests;
