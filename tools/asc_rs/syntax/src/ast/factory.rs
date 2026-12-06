// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of NodeFactory.java
//!
//! The NodeFactory (DESIGN.md §2.3, §3): it drives desugarings and builds
//! synthetic nodes, so it is ported faithfully (owner: C4). This file is the
//! frozen skeleton (WP0b): the factory state, the borrowed view [`Nf`] and one
//! signature per Java method. Bodies marked `unported_panic!` are C4's.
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
//!
//! # Overloads (NAMING.md R3, R8)
//!
//! - `x(…)` / `x(…, int pos)` pairs are one fn with `pos: i32`; pass `-1`
//!   where Java used the short form.
//! - Subtype overloads: `get_expression_from_ident`, `set_expression_from_get`,
//!   `identifier_from_ident`, `package_name_from_ids`,
//!   `statement_list_concat`, `literal_number_int`, `literal_string_interned`,
//!   `identifier_interned`; `literalString(String, int, boolean)` is
//!   `literal_string_quoted`.
//! - Java `Context cx` parameters are `cx: FileId`: that node's
//!   [`super::Node::file`] (Java `node.cx`).
//! - `String` parameters are [`Atom`]s (the parser interns them); `int op`/
//!   `int kind` token classes are [`TokenKind`].

use super::{Ast, NodeKind};
use crate::diag::ErrorCode;
use crate::idx::{Atom, FileId, Interner, LookupMap, LookupSet, NodeId, ObjId, RefId, TypeInfoId};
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

macro_rules! unported {
    ($java:literal) => {
        asc_abc::unported_panic!(concat!("NodeFactory.", $java))
    };
}

#[allow(unused_variables)]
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

    // java: NodeFactory.java:98 argumentList(ArgumentListNode,Node,int) + :93
    pub fn argument_list(
        &mut self,
        list: Option<NodeId>,
        item: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        unported!("argumentList")
    }

    // java: NodeFactory.java:125 assignmentExpression(Node,int,Node,int) + :120
    pub fn assignment_expression(
        &mut self,
        lhs: NodeId,
        op: TokenKind,
        rhs: NodeId,
        pos: i32,
    ) -> NodeId {
        unported!("assignmentExpression")
    }

    // java: NodeFactory.java:214 attributeList(Node,AttributeListNode,int) + :209
    pub fn attribute_list(&mut self, item: NodeId, list: Option<NodeId>, pos: i32) -> NodeId {
        unported!("attributeList")
    }

    // java: NodeFactory.java:235 binaryExpression(int,Node,Node,int) + :230
    pub fn binary_expression(
        &mut self,
        op: TokenKind,
        lhs: NodeId,
        rhs: NodeId,
        pos: i32,
    ) -> NodeId {
        unported!("binaryExpression")
    }

    // java: NodeFactory.java:247 block(AttributeListNode,StatementListNode,int) + :242
    pub fn block(
        &mut self,
        attributes: Option<NodeId>,
        statements: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        unported!("block")
    }

    // java: NodeFactory.java:259 breakStatement(IdentifierNode,int) + :254
    pub fn break_statement(&mut self, id: Option<NodeId>, pos: i32) -> NodeId {
        unported!("breakStatement")
    }

    // java: NodeFactory.java:271 callExpression(Node,ArgumentListNode,int) + :266
    pub fn call_expression(&mut self, expr: NodeId, args: Option<NodeId>, pos: i32) -> NodeId {
        unported!("callExpression")
    }

    // java: NodeFactory.java:344 caseLabel(Node,int) + :339
    pub fn case_label(&mut self, label: Option<NodeId>, pos: i32) -> NodeId {
        unported!("caseLabel")
    }

    // java: NodeFactory.java:357 catchClause(Node,StatementListNode,int) + :352
    pub fn catch_clause(
        &mut self,
        parameter: Option<NodeId>,
        block: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        unported!("catchClause")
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
        unported!("classDefinition")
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
        unported!("binaryClassDefinition")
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
        unported!("interfaceDefinition")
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
        unported!("binaryInterfaceDefinition")
    }

    // java: NodeFactory.java:476 className(PackageNameNode,IdentifierNode,int) + :471
    pub fn class_name(
        &mut self,
        pkgname: Option<NodeId>,
        ident: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        unported!("className")
    }

    // java: NodeFactory.java:489 conditionalExpression(Node,Node,Node,int) + :483
    pub fn conditional_expression(
        &mut self,
        cond: NodeId,
        thenexpr: NodeId,
        elseexpr: NodeId,
        pos: i32,
    ) -> NodeId {
        unported!("conditionalExpression")
    }

    // java: NodeFactory.java:501 continueStatement(IdentifierNode,int) + :496
    pub fn continue_statement(&mut self, id: Option<NodeId>, pos: i32) -> NodeId {
        unported!("continueStatement")
    }

    // java: NodeFactory.java:513 doStatement(Node,Node,int) + :508
    pub fn do_statement(&mut self, stmt: Option<NodeId>, expr: Option<NodeId>, pos: i32) -> NodeId {
        unported!("doStatement")
    }

    // java: NodeFactory.java:533 emptyElement(int) + :528
    pub fn empty_element(&mut self, pos: i32) -> NodeId {
        unported!("emptyElement")
    }

    /// The shared `EmptyStatementNode` (Java's singleton).
    // java: NodeFactory.java:540 emptyStatement()
    pub fn empty_statement(&mut self) -> NodeId {
        unported!("emptyStatement")
    }

    // java: NodeFactory.java:550 expressionStatement(Node,int) + :545
    pub fn expression_statement(&mut self, expr: NodeId, pos: i32) -> NodeId {
        unported!("expressionStatement")
    }

    // java: NodeFactory.java:562 forInStatement(boolean,Node,Node,Node,int) + :557
    pub fn for_in_statement(
        &mut self,
        is_each: bool,
        expr1: NodeId,
        expr2: NodeId,
        stmt: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        unported!("forInStatement")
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
        unported!("forStatement")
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
        unported!("functionDefinition")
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
        unported!("binaryFunctionDefinition")
    }

    /// `input_mark` is `cx.input.positionOfMark()`, or `None` when Java's
    /// `cx.input` is null (a `BinaryFunctionDefinition` from an ABC import).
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
        unported!("functionCommon")
    }

    // java: NodeFactory.java:836 functionName(int,IdentifierNode,int) + :831
    pub fn function_name(&mut self, kind: TokenKind, name: Option<NodeId>, pos: i32) -> NodeId {
        unported!("functionName")
    }

    // java: NodeFactory.java:848 functionSignature(ParameterListNode,Node,int) + :843
    pub fn function_signature(
        &mut self,
        parameter: Option<NodeId>,
        result: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        unported!("functionSignature")
    }

    // java: NodeFactory.java:855 constructorSignature(ParameterListNode,ListNode,int)
    pub fn constructor_signature(
        &mut self,
        parameter: Option<NodeId>,
        initializers: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        unported!("constructorSignature")
    }

    // java: NodeFactory.java:867 getExpression(Node,int) + :862
    pub fn get_expression(&mut self, expr: NodeId, pos: i32) -> NodeId {
        unported!("getExpression")
    }

    // java: NodeFactory.java:879 getExpression(IdentifierNode,int) + :874
    pub fn get_expression_from_ident(&mut self, ident: NodeId, pos: i32) -> NodeId {
        unported!("getExpression")
    }

    // java: NodeFactory.java:910 identifier(String,int) + :886
    pub fn identifier(&mut self, name: Atom, pos: i32) -> NodeId {
        unported!("identifier")
    }

    // java: NodeFactory.java:896 identifier(String,boolean,int) + :891
    pub fn identifier_interned(&mut self, name: Atom, intern: bool, pos: i32) -> NodeId {
        unported!("identifier")
    }

    // java: NodeFactory.java:923 identifier(IdentifierNode,int)
    pub fn identifier_from_ident(&mut self, ident: NodeId, pos: i32) -> NodeId {
        unported!("identifier")
    }

    // java: NodeFactory.java:939 applyTypeExpr(Node,ListNode,int)
    pub fn apply_type_expr(&mut self, expr: NodeId, type_args: Option<NodeId>, pos: i32) -> NodeId {
        unported!("applyTypeExpr")
    }

    // java: NodeFactory.java:995 ifStatement(ListNode,Node,Node,int) + :990
    pub fn if_statement(
        &mut self,
        test: NodeId,
        tblock: Option<NodeId>,
        eblock: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        unported!("ifStatement")
    }

    // java: NodeFactory.java:1053 importDirective(AttributeListNode,PackageNameNode,PackageNameNode,int,Context) + :1048
    pub fn import_directive(
        &mut self,
        attrs: Option<NodeId>,
        name: Option<NodeId>,
        init: Option<NodeId>,
        pos: i32,
        cx: FileId,
    ) -> NodeId {
        unported!("importDirective")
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
        unported!("includeDirective")
    }

    // java: NodeFactory.java:1085 Import(Context,LiteralStringNode,ProgramNode,int) + :1081
    pub fn import(
        &mut self,
        cx: FileId,
        filespec: Option<NodeId>,
        program: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        unported!("Import")
    }

    // java: NodeFactory.java:1097 increment(int,Node,boolean,int) + :1092
    pub fn increment(&mut self, op: TokenKind, expr: NodeId, is_postfix: bool, pos: i32) -> NodeId {
        unported!("increment")
    }

    // java: NodeFactory.java:1109 inheritance(Node,ListNode,int) + :1104
    pub fn inheritance(
        &mut self,
        baseclass: Option<NodeId>,
        interfaces: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        unported!("inheritance")
    }

    // java: NodeFactory.java:1121 labeledStatement(Node,Node,int) + :1116
    pub fn labeled_statement(
        &mut self,
        label: NodeId,
        statement: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        unported!("labeledStatement")
    }

    // java: NodeFactory.java:1150 list(ListNode,Node,int) + :1145
    pub fn list(&mut self, list: Option<NodeId>, item: Option<NodeId>, pos: i32) -> NodeId {
        unported!("list")
    }

    // java: NodeFactory.java:1177 literalArray(ArgumentListNode,int) + :1172
    pub fn literal_array(&mut self, elementlist: Option<NodeId>, pos: i32) -> NodeId {
        unported!("literalArray")
    }

    // java: NodeFactory.java:1189 literalBoolean(boolean,int) + :1184
    pub fn literal_boolean(&mut self, value: bool, pos: i32) -> NodeId {
        unported!("literalBoolean")
    }

    // java: NodeFactory.java:1201 literalField(Node,Node,int) + :1196
    pub fn literal_field(
        &mut self,
        name: Option<NodeId>,
        value: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        unported!("literalField")
    }

    // java: NodeFactory.java:1213 literalNumber(int,int) + :1208
    pub fn literal_number_int(&mut self, i: i32, pos: i32) -> NodeId {
        unported!("literalNumber")
    }

    // java: NodeFactory.java:1223 literalNull(int) + :1218
    pub fn literal_null(&mut self, pos: i32) -> NodeId {
        unported!("literalNull")
    }

    // java: NodeFactory.java:1235 literalNumber(String,int) + :1230
    pub fn literal_number(&mut self, value: Atom, pos: i32) -> NodeId {
        unported!("literalNumber")
    }

    // java: NodeFactory.java:1247 literalObject(ArgumentListNode,int) + :1242
    pub fn literal_object(&mut self, fieldlist: Option<NodeId>, pos: i32) -> NodeId {
        unported!("literalObject")
    }

    // java: NodeFactory.java:1254 literalRegExp(String,int)
    pub fn literal_reg_exp(&mut self, value: Atom, pos: i32) -> NodeId {
        unported!("literalRegExp")
    }

    // java: NodeFactory.java:1261 literalVector(Node,ArgumentListNode,int)
    pub fn literal_vector(
        &mut self,
        vector_type: Option<NodeId>,
        initializer_list: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        unported!("literalVector")
    }

    // java: NodeFactory.java:1268 literalXML(ListNode,boolean,int)
    pub fn literal_xml(&mut self, list: Option<NodeId>, is_xmllist: bool, pos: i32) -> NodeId {
        unported!("literalXML")
    }

    /// `literalString(value, intern)`: no position, **double-quote**
    /// delimiter (Java passes `singleQuoted = false`).
    // java: NodeFactory.java:1281 literalString(String,boolean)
    pub fn literal_string_interned(&mut self, value: Atom, intern: bool) -> NodeId {
        unported!("literalString")
    }

    // java: NodeFactory.java:1287 literalString(String,int) + :1276
    pub fn literal_string(&mut self, value: Atom, pos: i32) -> NodeId {
        unported!("literalString")
    }

    // java: NodeFactory.java:1294 literalString(String,int,boolean)
    pub fn literal_string_quoted(
        &mut self,
        value: Atom,
        pos: i32,
        is_single_quoted: bool,
    ) -> NodeId {
        unported!("literalString")
    }

    // java: NodeFactory.java:1306 indexedMemberExpression(Node,SelectorNode,int) + :1301
    pub fn indexed_member_expression(
        &mut self,
        base: Option<NodeId>,
        selector: NodeId,
        pos: i32,
    ) -> NodeId {
        unported!("indexedMemberExpression")
    }

    // java: NodeFactory.java:1313 typeExpression(Node,boolean,boolean,int)
    pub fn type_expression(
        &mut self,
        expr: Option<NodeId>,
        nullable: bool,
        explicit: bool,
        pos: i32,
    ) -> NodeId {
        unported!("typeExpression")
    }

    // java: NodeFactory.java:1326 memberExpression(Node,SelectorNode,int) + :1321
    pub fn member_expression(
        &mut self,
        base: Option<NodeId>,
        selector: NodeId,
        pos: i32,
    ) -> NodeId {
        unported!("memberExpression")
    }

    // java: NodeFactory.java:1420 namespaceDefinition(AttributeListNode,IdentifierNode,Node,int) + :1415
    pub fn namespace_definition(
        &mut self,
        attributes: Option<NodeId>,
        identifier: NodeId,
        value: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        unported!("namespaceDefinition")
    }

    // java: NodeFactory.java:1449 configNamespaceDefinition(AttributeListNode,IdentifierNode,int)
    pub fn config_namespace_definition(
        &mut self,
        attributes: Option<NodeId>,
        identifier: NodeId,
        pos: i32,
    ) -> NodeId {
        unported!("configNamespaceDefinition")
    }

    // java: NodeFactory.java:1461 newExpression(Node,int) + :1456
    pub fn new_expression(&mut self, expr: NodeId, pos: i32) -> NodeId {
        unported!("newExpression")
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
        unported!("startPackage")
    }

    /// `None` where Java returns `null` (a nested package already reported).
    // java: NodeFactory.java:1555 finishPackage(Context,StatementListNode,int) + :1550
    pub fn finish_package(
        &mut self,
        cx: FileId,
        statements: Option<NodeId>,
        pos: i32,
    ) -> Option<NodeId> {
        unported!("finishPackage")
    }

    // java: NodeFactory.java:1583 packageName(LiteralStringNode,int) + :1578
    pub fn package_name(&mut self, url: NodeId, pos: i32) -> NodeId {
        unported!("packageName")
    }

    // java: NodeFactory.java:1595 packageName(PackageIdentifiersNode,int) + :1590
    pub fn package_name_from_ids(&mut self, id: NodeId, pos: i32) -> NodeId {
        unported!("packageName")
    }

    // java: NodeFactory.java:1611 packageIdentifiers(PackageIdentifiersNode,IdentifierNode,boolean,int) + :1606
    pub fn package_identifiers(
        &mut self,
        node: Option<NodeId>,
        item: NodeId,
        is_definition: bool,
        pos: i32,
    ) -> NodeId {
        unported!("packageIdentifiers")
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
        unported!("parameter")
    }

    // java: NodeFactory.java:1660 parameterList(ParameterListNode,ParameterNode,int) + :1655
    pub fn parameter_list(&mut self, list: Option<NodeId>, item: NodeId, pos: i32) -> NodeId {
        unported!("parameterList")
    }

    // java: NodeFactory.java:1683 parenExpression(Node,int) + :1678
    pub fn paren_expression(&mut self, expr: Option<NodeId>, pos: i32) -> NodeId {
        unported!("parenExpression")
    }

    // java: NodeFactory.java:1695 parenListExpression(Node,int) + :1690
    pub fn paren_list_expression(&mut self, expr: Option<NodeId>, pos: i32) -> NodeId {
        unported!("parenListExpression")
    }

    // java: NodeFactory.java:1702 postfixExpression(int,Node,int)
    pub fn postfix_expression(&mut self, op: TokenKind, expr: NodeId, pos: i32) -> NodeId {
        unported!("postfixExpression")
    }

    // java: NodeFactory.java:1746 pragmaExpression(IdentifierNode,Node,int)
    pub fn pragma_expression(
        &mut self,
        identifier: Option<NodeId>,
        arg: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        unported!("pragmaExpression")
    }

    // java: NodeFactory.java:1753 pragma(ListNode,int)
    pub fn pragma(&mut self, list: Option<NodeId>, pos: i32) -> NodeId {
        unported!("pragma")
    }

    // java: NodeFactory.java:1765 program(Context,StatementListNode,int) + :1760
    pub fn program(&mut self, cx: FileId, statements: Option<NodeId>, pos: i32) -> NodeId {
        unported!("program")
    }

    // java: NodeFactory.java:1789 binaryProgram(Context,StatementListNode,int) + :1784
    pub fn binary_program(&mut self, cx: FileId, statements: Option<NodeId>, pos: i32) -> NodeId {
        unported!("binaryProgram")
    }

    // java: NodeFactory.java:1811 qualifiedIdentifier(Node,String,int) + :1806
    pub fn qualified_identifier(
        &mut self,
        qualifier: Option<NodeId>,
        name: Atom,
        pos: i32,
    ) -> NodeId {
        unported!("qualifiedIdentifier")
    }

    // java: NodeFactory.java:1824 qualifiedExpression(Node,Node,int)
    pub fn qualified_expression(
        &mut self,
        qualifier: Option<NodeId>,
        expr: NodeId,
        pos: i32,
    ) -> NodeId {
        unported!("qualifiedExpression")
    }

    // java: NodeFactory.java:1836 restParameter(ParameterNode,int) + :1831
    pub fn rest_parameter(&mut self, expr: NodeId, pos: i32) -> NodeId {
        unported!("restParameter")
    }

    // java: NodeFactory.java:1858 restExpression(Node,int) + :1853
    pub fn rest_expression(&mut self, expr: Option<NodeId>, pos: i32) -> NodeId {
        unported!("restExpression")
    }

    // java: NodeFactory.java:1870 returnStatement(Node,int) + :1865
    pub fn return_statement(&mut self, expr: Option<NodeId>, pos: i32) -> NodeId {
        unported!("returnStatement")
    }

    // java: NodeFactory.java:1882 setExpression(Node,ArgumentListNode,boolean,int) + :1877
    pub fn set_expression(
        &mut self,
        expr: NodeId,
        args: Option<NodeId>,
        is_constinit: bool,
        pos: i32,
    ) -> NodeId {
        unported!("setExpression")
    }

    // java: NodeFactory.java:1895 setExpression(GetExpressionNode,ArgumentListNode,boolean,int) + :1890
    pub fn set_expression_from_get(
        &mut self,
        get: NodeId,
        args: Option<NodeId>,
        is_constinit: bool,
        pos: i32,
    ) -> NodeId {
        unported!("setExpression")
    }

    // java: NodeFactory.java:1929 statementList(StatementListNode,Node,int) + :1924
    pub fn statement_list(
        &mut self,
        list: Option<NodeId>,
        item: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        unported!("statementList")
    }

    // java: NodeFactory.java:2043 statementList(StatementListNode,StatementListNode)
    pub fn statement_list_concat(
        &mut self,
        first: Option<NodeId>,
        second: Option<NodeId>,
    ) -> NodeId {
        unported!("statementList")
    }

    // java: NodeFactory.java:2059 superExpression(Node,int)
    pub fn super_expression(&mut self, expr: Option<NodeId>, pos: i32) -> NodeId {
        unported!("superExpression")
    }

    // java: NodeFactory.java:2071 superStatement(CallExpressionNode,int) + :2066
    pub fn super_statement(&mut self, call: NodeId, pos: i32) -> NodeId {
        unported!("superStatement")
    }

    // java: NodeFactory.java:2083 switchStatement(Node,StatementListNode,int) + :2078
    pub fn switch_statement(
        &mut self,
        expr: Option<NodeId>,
        statements: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        unported!("switchStatement")
    }

    // java: NodeFactory.java:2090 thisExpression(int)
    pub fn this_expression(&mut self, pos: i32) -> NodeId {
        unported!("thisExpression")
    }

    // java: NodeFactory.java:2097 throwStatement(Node,int)
    pub fn throw_statement(&mut self, list: Option<NodeId>, pos: i32) -> NodeId {
        unported!("throwStatement")
    }

    // java: NodeFactory.java:2109 tryStatement(StatementListNode,StatementListNode,FinallyClauseNode,int) + :2104
    pub fn try_statement(
        &mut self,
        tryblock: Option<NodeId>,
        catchlist: Option<NodeId>,
        finallyblock: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        unported!("tryStatement")
    }

    // java: NodeFactory.java:2125 finallyClause(StatementListNode,int) + :2120
    pub fn finally_clause(&mut self, block: Option<NodeId>, pos: i32) -> NodeId {
        unported!("finallyClause")
    }

    // java: NodeFactory.java:2145 typedIdentifier(Node,Node,int) + :2140
    pub fn typed_identifier(
        &mut self,
        identifier: NodeId,
        r#type: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        unported!("typedIdentifier")
    }

    // java: NodeFactory.java:2157 unaryExpression(int,Node,int) + :2152
    pub fn unary_expression(&mut self, op: TokenKind, expr: NodeId, pos: i32) -> NodeId {
        unported!("unaryExpression")
    }

    // java: NodeFactory.java:2285 useDirective(AttributeListNode,Node,int) + :2279
    pub fn use_directive(
        &mut self,
        attrs: Option<NodeId>,
        expr: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        unported!("useDirective")
    }

    // java: NodeFactory.java:2299 usePragma(Node,Node,int) + :2293
    pub fn use_pragma(&mut self, id: Option<NodeId>, argument: Option<NodeId>, pos: i32) -> NodeId {
        unported!("usePragma")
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
        unported!("variableBinding")
    }

    // java: NodeFactory.java:2354 variableDefinition(AttributeListNode,int,ListNode,int) + :2348
    pub fn variable_definition(
        &mut self,
        attrs: Option<NodeId>,
        kind: TokenKind,
        list: NodeId,
        pos: i32,
    ) -> NodeId {
        unported!("variableDefinition")
    }

    // java: NodeFactory.java:2366 withStatement(Node,Node,int) + :2361
    pub fn with_statement(
        &mut self,
        expr: Option<NodeId>,
        stmt: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        unported!("withStatement")
    }

    // java: NodeFactory.java:2387 whileStatement(Node,Node,int) + :2381
    pub fn while_statement(
        &mut self,
        expr: Option<NodeId>,
        stmt: Option<NodeId>,
        pos: i32,
    ) -> NodeId {
        unported!("whileStatement")
    }

    // java: NodeFactory.java:2404 invoke(String,ArgumentListNode,int)
    pub fn invoke(&mut self, name: Atom, args: Option<NodeId>, pos: i32) -> NodeId {
        unported!("invoke")
    }

    /// `error(pos, code)` passes `arg = Atom::EMPTY`; `error(code)` also
    /// `pos = -1`.
    // java: NodeFactory.java:2416 error(int,int,String) + :2411,2423
    pub fn error(&mut self, pos: i32, err_code: i32, arg: Atom) -> NodeId {
        unported!("error")
    }

    // java: NodeFactory.java:2430 hasNext(RegisterNode,RegisterNode,int)
    pub fn has_next(
        &mut self,
        object_register: NodeId,
        index_register: NodeId,
        pos: i32,
    ) -> NodeId {
        unported!("hasNext")
    }

    // java: NodeFactory.java:2439 loadRegister(RegisterNode,TypeValue,int)
    pub fn load_register(&mut self, reg: NodeId, r#type: Option<ObjId>, pos: i32) -> NodeId {
        unported!("loadRegister")
    }

    // java: NodeFactory.java:2446 storeRegister(RegisterNode,Node,TypeValue,int)
    pub fn store_register(
        &mut self,
        reg: NodeId,
        expr: NodeId,
        r#type: Option<ObjId>,
        pos: i32,
    ) -> NodeId {
        unported!("storeRegister")
    }

    // java: NodeFactory.java:2453 toObject(Node,int)
    pub fn to_object(&mut self, expr: NodeId, pos: i32) -> NodeId {
        unported!("toObject")
    }

    // java: NodeFactory.java:2465 box(Node,TypeValue,int) + :2460
    pub fn box_(&mut self, expr: NodeId, actual: Option<ObjId>, pos: i32) -> NodeId {
        unported!("box")
    }

    // java: NodeFactory.java:2477 coerce(Node,TypeInfo,TypeInfo,boolean,int) + :2472
    pub fn coerce(
        &mut self,
        expr: NodeId,
        actual: Option<TypeInfoId>,
        expected: Option<TypeInfoId>,
        is_explicit: bool,
        pos: i32,
    ) -> NodeId {
        unported!("coerce")
    }

    // java: NodeFactory.java:2493 metaData(LiteralArrayNode,int)
    pub fn meta_data(&mut self, data: Option<NodeId>, pos: i32) -> NodeId {
        unported!("metaData")
    }

    // java: NodeFactory.java:2500 docComment(LiteralArrayNode,int)
    pub fn doc_comment(&mut self, data: Option<NodeId>, pos: i32) -> NodeId {
        unported!("docComment")
    }

    // java: NodeFactory.java:2507 comment(String,int,int)
    pub fn comment(&mut self, val: Atom, ctype: TokenKind, pos: i32) -> NodeId {
        unported!("comment")
    }

    // java: NodeFactory.java:2514 defaultXMLNamespace(Node,int)
    pub fn default_xml_namespace(&mut self, expr: Option<NodeId>, pos: i32) -> NodeId {
        unported!("defaultXMLNamespace")
    }

    // java: NodeFactory.java:2523 register(int)
    pub fn register(&mut self, pos: i32) -> NodeId {
        unported!("register")
    }

    // java: NodeFactory.java:2530 filterOperator(Node,Node,int)
    pub fn filter_operator(&mut self, expr1: NodeId, expr2: NodeId, pos: i32) -> NodeId {
        unported!("filterOperator")
    }
}
