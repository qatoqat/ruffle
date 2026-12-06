// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Statement and program-level node payloads (DESIGN.md §3 `ast::stmt`).
//!
//! Every Java field is listed with a `// java-field:` comment (checked by
//! `scripts/gen_ast_fields.py check`).

use super::kinds::children;
use super::{NodeListId, NsListId, NumberUsageId, RefSetId, Value};
use crate::idx::{Atom, BlockId, NodeId, ObjId, RefId};
use crate::token::TokenKind;

// ---------------------------------------------------------------------------
// Programs and lists

/// `ProgramNode.state`: FlowAnalyzer runs twice on the same program
/// (DESIGN.md §0.7). Discriminants are the Java constants.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug, Default)]
#[repr(i32)]
pub enum ProgramState {
    /// `ProgramNode.Inheritance` (the initial state)
    #[default]
    Inheritance = 1,
    /// `ProgramNode.Else`
    Else = 2,
    /// `ProgramNode.Done`
    Done = 3,
}

/// `ProgramNode` (also the base of `BinaryProgramNode`). `cx` is
/// [`super::Node::file`].
#[derive(Clone, Debug)]
pub struct Program {
    // java-field: ProgramNode.statements -> statements
    pub statements: Option<NodeId>,
    // java-field: ProgramNode.fexprs -> fexprs
    /// FlowAnalyzer assigns its `fexprs_sets.last()` here.
    pub fexprs: Option<NodeListId>,
    // java-field: ProgramNode.clsdefs -> clsdefs
    pub clsdefs: Option<NodeListId>,
    // java-field: ProgramNode.pkgdefs -> pkgdefs
    pub pkgdefs: NodeListId,
    // java-field: ProgramNode.imports -> imports
    /// `Compiler.compile` replaces it with the `-import` programs.
    pub imports: NodeListId,
    // java-field: ProgramNode.temp_count -> temp_count
    pub temp_count: i32,
    // java-field: ProgramNode.var_count -> var_count
    pub var_count: i32,
    // java-field: ProgramNode.blocks -> blocks
    pub blocks: Option<Vec<BlockId>>,
    // java-field: ProgramNode.cx -> Node.file
    // java-field: ProgramNode.has_unnamed_package -> has_unnamed_package
    pub has_unnamed_package: bool,
    // java-field: ProgramNode.frame -> frame
    pub frame: Option<ObjId>,
    // java-field: ProgramNode.importFrame -> import_frame
    pub import_frame: Option<ObjId>,
    // java-field: ProgramNode.default_namespace -> default_namespace
    pub default_namespace: Option<ObjId>,
    // java-field: ProgramNode.public_namespace -> public_namespace
    pub public_namespace: Option<ObjId>,
    // java-field: ProgramNode.state -> state
    pub state: ProgramState,
    // java-field: ProgramNode.used_def_namespaces -> used_def_namespaces
    pub used_def_namespaces: NsListId,
    // java-field: ProgramNode.import_def_unresolved -> import_def_unresolved
    pub import_def_unresolved: RefSetId,
    // java-field: ProgramNode.package_unresolved -> package_unresolved
    pub package_unresolved: RefSetId,
    // java-field: ProgramNode.ns_unresolved -> ns_unresolved
    pub ns_unresolved: RefSetId,
    // java-field: ProgramNode.fa_unresolved -> fa_unresolved
    pub fa_unresolved: RefSetId,
    // java-field: ProgramNode.ce_unresolved -> ce_unresolved
    pub ce_unresolved: RefSetId,
    // java-field: ProgramNode.body_unresolved -> body_unresolved
    pub body_unresolved: RefSetId,
    // java-field: ProgramNode.rt_unresolved -> rt_unresolved
    pub rt_unresolved: RefSetId,
}
children!(Program => statements);

/// `BinaryProgramNode extends ProgramNode`: a program decoded from an
/// imported ABC.
#[derive(Clone, Debug)]
pub struct BinaryProgram {
    pub program: Program,
    // java-field: BinaryProgramNode.toplevelDefinitions -> toplevel_definitions
    /// `List<QName>` as (namespace object, name). Unused by asc itself.
    pub toplevel_definitions: Vec<(ObjId, Atom)>,
}
children!(BinaryProgram => program);

/// `StatementListNode`.
#[derive(Clone, Debug, Default)]
pub struct StatementList {
    // java-field: StatementListNode.items -> items
    /// Java allows (and checks for) `null` items.
    pub items: Vec<Option<NodeId>>,
    // java-field: StatementListNode.dominates_program_endpoint -> dominates_program_endpoint
    pub dominates_program_endpoint: bool,
    // java-field: StatementListNode.was_empty -> was_empty
    pub was_empty: bool,
    // java-field: StatementListNode.is_loop -> is_loop
    pub is_loop: bool,
    // java-field: StatementListNode.is_block -> is_block
    pub is_block: bool,
    // java-field: StatementListNode.has_pragma -> has_pragma
    pub has_pragma: bool,
    // java-field: StatementListNode.numberUsage -> number_usage
    pub number_usage: Option<NumberUsageId>,
    // java-field: StatementListNode.default_namespace -> default_namespace
    pub default_namespace: Option<ObjId>,
    // java-field: StatementListNode.config_attrs -> config_attrs
    /// Attributes of a `CONFIG::x { … }` block (not a child: owned elsewhere).
    pub config_attrs: Option<NodeId>,
}
children!(StatementList => items);

/// `BlockNode` (an attributed block).
#[derive(Copy, Clone, Debug)]
pub struct BlockStmt {
    // java-field: BlockNode.attributes -> attributes
    pub attributes: Option<NodeId>,
    // java-field: BlockNode.statements -> statements
    pub statements: Option<NodeId>,
}
children!(BlockStmt => attributes, statements);

/// `ListNode` (comma expressions, attribute and type-argument lists).
#[derive(Clone, Debug, Default)]
pub struct List {
    // java-field: ListNode.items -> items
    /// Java allows `null` items (`NodeFactory.list(list, null)`).
    pub items: Vec<Option<NodeId>>,
    // java-field: ListNode.values -> values
    pub values: Vec<Option<Value>>,
}
children!(List => items);

/// `ListErrorNode extends ListNode`.
#[derive(Clone, Debug)]
pub struct ListError {
    pub list: List,
    // java-field: ListErrorNode.value -> value
    pub value: Atom,
}
children!(ListError => list);

/// `EmptyStatementNode`. Java uses one shared instance
/// (`EmptyStatementNode.getInstance()`); so does
/// [`super::factory::Nf::empty_statement`].
#[derive(Copy, Clone, Debug, Default)]
pub struct EmptyStatement;
children!(EmptyStatement =>);

/// `EmptyElementNode` (an elision in an array literal).
#[derive(Copy, Clone, Debug, Default)]
pub struct EmptyElement;
children!(EmptyElement =>);

/// `ErrorNode` (a parse error placeholder).
#[derive(Copy, Clone, Debug)]
pub struct ParseError {
    // java-field: ErrorNode.errorArg -> error_arg
    pub error_arg: Atom,
    // java-field: ErrorNode.errorCode -> error_code
    /// The `ErrorConstants.kError_*` value.
    pub error_code: i32,
}
children!(ParseError =>);

/// `CommentNode` (kept only when comments are requested).
#[derive(Copy, Clone, Debug)]
pub struct Comment {
    // java-field: CommentNode.type -> r#type
    /// The comment token class (`getType()`).
    pub r#type: TokenKind,
    // java-field: CommentNode.comment -> comment
    pub comment: Atom,
}
children!(Comment =>);

/// `MetaDataNode` (`[Name(key="value")]`; also the base of `DocCommentNode`).
#[derive(Copy, Clone, Debug)]
pub struct MetaData {
    // java-field: MetaDataNode.data -> data
    pub data: Option<NodeId>,
    // java-field: MetaDataNode.md -> md
    /// The parsed `MetaData`, set by MetaDataEvaluator.
    pub md: Option<crate::idx::MetaId>,
    // java-field: MetaDataNode.def -> def
    /// The definition this metadata belongs to (a back pointer).
    pub def: Option<NodeId>,
}
children!(MetaData => data);

/// `DocCommentNode extends MetaDataNode`.
#[derive(Copy, Clone, Debug)]
pub struct DocComment {
    pub meta: MetaData,
    // java-field: DocCommentNode.metaData -> meta_data
    /// The metadata this comment documents (an alias, not a child).
    pub meta_data: Option<NodeId>,
    // java-field: DocCommentNode.is_default -> is_default
    pub is_default: bool,
}
children!(DocComment => meta);

// ---------------------------------------------------------------------------
// Statements

/// `ExpressionStatementNode`. `skip` is [`super::NodeFlags::SKIP`].
#[derive(Copy, Clone, Debug)]
pub struct ExpressionStatement {
    // java-field: ExpressionStatementNode.expr -> expr
    pub expr: NodeId,
    // java-field: ExpressionStatementNode.gen_bits -> gen_bits
    /// The def number from `FlowGraphEmitter.NewDef` (see
    /// [`super::SetExpression::gen_bits`]).
    pub gen_bits: Option<u32>,
    // java-field: ExpressionStatementNode.ref -> r#ref
    pub r#ref: Option<RefId>,
    // java-field: ExpressionStatementNode.expected_type -> expected_type
    pub expected_type: Option<ObjId>,
    // java-field: ExpressionStatementNode.is_var_stmt -> is_var_stmt
    pub is_var_stmt: bool,
}
children!(ExpressionStatement => expr);

/// `IfStatementNode`.
#[derive(Copy, Clone, Debug)]
pub struct IfStatement {
    // java-field: IfStatementNode.condition -> condition
    pub condition: NodeId,
    // java-field: IfStatementNode.thenactions -> then_actions
    pub then_actions: Option<NodeId>,
    // java-field: IfStatementNode.elseactions -> else_actions
    pub else_actions: Option<NodeId>,
    // java-field: IfStatementNode.is_true -> is_true
    pub is_true: bool,
    // java-field: IfStatementNode.is_false -> is_false
    pub is_false: bool,
}
children!(IfStatement => condition, then_actions, else_actions);

/// `WhileStatementNode`.
#[derive(Copy, Clone, Debug)]
pub struct WhileStatement {
    // java-field: WhileStatementNode.expr -> expr
    pub expr: Option<NodeId>,
    // java-field: WhileStatementNode.statement -> statement
    pub statement: Option<NodeId>,
    // java-field: WhileStatementNode.loop_index -> loop_index
    pub loop_index: i32,
}
children!(WhileStatement => expr, statement);

/// `DoStatementNode`.
#[derive(Copy, Clone, Debug)]
pub struct DoStatement {
    // java-field: DoStatementNode.statements -> statements
    pub statements: Option<NodeId>,
    // java-field: DoStatementNode.expr -> expr
    pub expr: Option<NodeId>,
    // java-field: DoStatementNode.loop_index -> loop_index
    pub loop_index: i32,
}
children!(DoStatement => statements, expr);

/// `ForStatementNode` (`for`, and the desugared `for in`/`for each`).
#[derive(Copy, Clone, Debug)]
pub struct ForStatement {
    // java-field: ForStatementNode.initialize -> initialize
    pub initialize: Option<NodeId>,
    // java-field: ForStatementNode.test -> test
    pub test: Option<NodeId>,
    // java-field: ForStatementNode.increment -> increment
    pub increment: Option<NodeId>,
    // java-field: ForStatementNode.statement -> statement
    pub statement: Option<NodeId>,
    // java-field: ForStatementNode.is_forin -> is_forin
    pub is_forin: bool,
    // java-field: ForStatementNode.loop_index -> loop_index
    pub loop_index: i32,
}
children!(ForStatement => initialize, test, increment, statement);

/// `SwitchStatementNode`.
#[derive(Copy, Clone, Debug)]
pub struct SwitchStatement {
    // java-field: SwitchStatementNode.expr -> expr
    pub expr: Option<NodeId>,
    // java-field: SwitchStatementNode.statements -> statements
    pub statements: Option<NodeId>,
    // java-field: SwitchStatementNode.loop_index -> loop_index
    pub loop_index: i32,
}
children!(SwitchStatement => expr, statements);

/// `CaseLabelNode` (`label` is `None` for `default:`).
#[derive(Copy, Clone, Debug)]
pub struct CaseLabel {
    // java-field: CaseLabelNode.label -> label
    pub label: Option<NodeId>,
}
children!(CaseLabel => label);

/// `LabeledStatementNode`.
#[derive(Copy, Clone, Debug)]
pub struct LabeledStatement {
    // java-field: LabeledStatementNode.label -> label
    pub label: Option<NodeId>,
    // java-field: LabeledStatementNode.statement -> statement
    pub statement: Option<NodeId>,
    // java-field: LabeledStatementNode.loop_index -> loop_index
    pub loop_index: i32,
    // java-field: LabeledStatementNode.is_loop_label -> is_loop_label
    pub is_loop_label: bool,
}
children!(LabeledStatement => label, statement);

/// `BreakStatementNode`.
#[derive(Copy, Clone, Debug)]
pub struct BreakStatement {
    // java-field: BreakStatementNode.id -> id
    pub id: Option<NodeId>,
    // java-field: BreakStatementNode.loop_index -> loop_index
    pub loop_index: i32,
}
children!(BreakStatement => id);

/// `ContinueStatementNode`.
#[derive(Copy, Clone, Debug)]
pub struct ContinueStatement {
    // java-field: ContinueStatementNode.id -> id
    pub id: Option<NodeId>,
    // java-field: ContinueStatementNode.loop_index -> loop_index
    pub loop_index: i32,
}
children!(ContinueStatement => id);

/// `ReturnStatementNode`.
#[derive(Copy, Clone, Debug)]
pub struct ReturnStatement {
    // java-field: ReturnStatementNode.expr -> expr
    pub expr: Option<NodeId>,
    // java-field: ReturnStatementNode.finallyInserted -> finally_inserted
    pub finally_inserted: bool,
}
children!(ReturnStatement => expr);

/// `ThrowStatementNode`.
#[derive(Copy, Clone, Debug)]
pub struct ThrowStatement {
    // java-field: ThrowStatementNode.expr -> expr
    pub expr: Option<NodeId>,
    // java-field: ThrowStatementNode.finallyInserted -> finally_inserted
    pub finally_inserted: bool,
}
children!(ThrowStatement => expr);

/// `TryStatementNode`. `skip` is [`super::NodeFlags::SKIP`].
#[derive(Copy, Clone, Debug)]
pub struct TryStatement {
    // java-field: TryStatementNode.tryblock -> tryblock
    pub tryblock: Option<NodeId>,
    // java-field: TryStatementNode.catchlist -> catchlist
    pub catchlist: Option<NodeId>,
    // java-field: TryStatementNode.finallyblock -> finallyblock
    pub finallyblock: Option<NodeId>,
    // java-field: TryStatementNode.finallyInserted -> finally_inserted
    pub finally_inserted: bool,
    // java-field: TryStatementNode.loop_index -> loop_index
    pub loop_index: i32,
}
children!(TryStatement => tryblock, catchlist, finallyblock);

/// `CatchClauseNode`.
#[derive(Copy, Clone, Debug)]
pub struct CatchClause {
    // java-field: CatchClauseNode.parameter -> parameter
    pub parameter: Option<NodeId>,
    // java-field: CatchClauseNode.statements -> statements
    pub statements: Option<NodeId>,
    // java-field: CatchClauseNode.typeref -> typeref
    pub typeref: Option<RefId>,
    // java-field: CatchClauseNode.finallyInserted -> finally_inserted
    pub finally_inserted: bool,
    // java-field: CatchClauseNode.default_namespace -> default_namespace
    pub default_namespace: Option<ObjId>,
    // java-field: CatchClauseNode.activation -> activation
    pub activation: Option<ObjId>,
}
children!(CatchClause => parameter, statements);

/// `FinallyClauseNode`.
#[derive(Copy, Clone, Debug)]
pub struct FinallyClause {
    // java-field: FinallyClauseNode.statements -> statements
    pub statements: Option<NodeId>,
    // java-field: FinallyClauseNode.default_catch -> default_catch
    /// The synthetic catch-all clause built for the finally block.
    pub default_catch: Option<NodeId>,
}
children!(FinallyClause => statements, default_catch);

/// `WithStatementNode`.
#[derive(Copy, Clone, Debug)]
pub struct WithStatement {
    // java-field: WithStatementNode.expr -> expr
    pub expr: Option<NodeId>,
    // java-field: WithStatementNode.statement -> statement
    pub statement: Option<NodeId>,
    // java-field: WithStatementNode.activation -> activation
    pub activation: Option<ObjId>,
}
children!(WithStatement => expr, statement);

/// `SuperStatementNode` (`super(args)` in a constructor).
#[derive(Copy, Clone, Debug)]
pub struct SuperStatement {
    // java-field: SuperStatementNode.call -> call
    pub call: Option<NodeId>,
    // java-field: SuperStatementNode.baseobj -> baseobj
    pub baseobj: Option<ObjId>,
}
children!(SuperStatement => call);
