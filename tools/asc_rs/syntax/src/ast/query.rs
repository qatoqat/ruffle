// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of Node.java and the methods of the *Node.java classes
//!
//! The virtual methods of `Node` and its subclasses (DESIGN.md §2.3): one
//! free function per Java method, one `match` on the node tag per function,
//! following Java's inheritance (a subclass without an override takes its
//! superclass's arm). Methods that only read or write a field are not ported
//! (NAMING.md A2): use the field.
//!
//! Not here, by design:
//! - `getGenBits`/`getKillBits`/`getRef`/`inTerminalBlock` need the flow
//!   graph's `BitSet`, `Slot.def_bits`, `ReferenceValue` and `Block`: they are
//!   `asc_sema` functions (owner F1, `ReferenceValue` creation D3).
//! - `MetaDataNode.getValue/getId/getValues/count` read the `MetaData`
//!   (owner D4).
//! - `toCanonicalString`, `DocCommentNode.emit*` (asdoc output, out of
//!   scope), `Node.tally` (profiling), `toString` (debug only).
//! - Package-private methods that nothing calls (`isBranch`,
//!   `UnaryExpressionNode.isbooleaneanExpression`,
//!   `ParenListExpressionNode.isListExpression`).

use super::factory::Nf;
use super::*;
use crate::idx::{Interner, NodeId, ObjId};
use crate::jvm::Wtf8Buf;

// ---------------------------------------------------------------------------
// Positions

/// `setPosition(int)` as a stored value: negative positions become 0, and
/// Java keeps only 26 bits (`flags |= position << 2` masked by
/// `POSITION_MASK` on read).
// java: Node.java:346 setPosition(int)
pub fn java_position(position: i32) -> u32 {
    if position < 0 {
        0
    } else {
        // QUIRK: positions above 2^26-1 wrap, as Java's bit packing does.
        (position as u32) & POSITION_MAX
    }
}

/// `node.pos(p)` / `setPosition(p)`.
// java: Node.java:346 setPosition(int) + :136 pos(int)
pub fn set_position(ast: &mut Ast, id: NodeId, position: i32) {
    ast[id].pos = java_position(position);
}

/// The virtual `pos()`. Lists report their last item's position.
// java: Node.java:142 pos()
pub fn pos(ast: &Ast, id: NodeId) -> u32 {
    match &ast[id].kind {
        // java: ArgumentListNode.java:58 pos()
        NodeKind::ArgumentList(p) => match p.items.last() {
            Some(last) => pos(ast, last.expect("asc: NPE in ArgumentListNode.pos()")),
            None => 0,
        },
        // java: AttributeListNode.java:89 pos()
        NodeKind::AttributeList(p) => p.items.last().map_or(0, |&last| pos(ast, last)),
        // java: EmptyStatementNode.java:48 pos()
        NodeKind::EmptyStatement(_) => 0,
        // java: ListNode.java:61 pos()
        NodeKind::List(_) | NodeKind::ListError(_) => match ast.get::<List>(id).items.last() {
            Some(last) => pos(ast, last.expect("asc: NPE in ListNode.pos()")),
            None => 0,
        },
        // java: PackageIdentifiersNode.java:62 pos()
        NodeKind::PackageIdentifiers(p) => p.list.last().map_or(0, |&last| pos(ast, last)),
        // java: UntypedVariableBindingNode.java:52 pos()
        NodeKind::UntypedVariableBinding(p) => pos(
            ast,
            p.identifier
                .expect("asc: NPE in UntypedVariableBindingNode.pos()"),
        ),
        // java: VariableBindingNode.java:71 pos()
        NodeKind::VariableBinding(p) => {
            let identifier = ast.get::<TypedIdentifier>(p.variable).identifier;
            pos(ast, identifier)
        }
        _ => ast[id].pos,
    }
}

/// `setPositionNonterminal(expr, pos)` (`setPositionNonterminal(expr)` passes
/// `-1`). A no-op on `EmptyStatementNode`.
// java: Node.java:290 setPositionNonterminal(Node,int) + :285
pub fn set_position_nonterminal(ast: &mut Ast, id: NodeId, expr: Option<NodeId>, position: i32) {
    if ast.tag(id) == NodeTag::EmptyStatement {
        return; // java: EmptyStatementNode.java:44-45 (empty overrides)
    }
    if position >= 0 {
        set_position(ast, id, position);
    } else if let Some(expr) = expr {
        let p = pos(ast, expr);
        ast[id].pos = java_position(p as i32);
    } else {
        set_position(ast, id, 0); // This is an internal error
    }
    // `getPosition() <= 0`: positions are never negative once stored.
    if ast[id].pos == 0 {
        set_position(ast, id, 0); // ISSUE: should not get here
    }
}

/// `setPositionTerminal(pos)`. A no-op on `EmptyStatementNode`.
// java: Node.java:311 setPositionTerminal(int)
pub fn set_position_terminal(ast: &mut Ast, id: NodeId, position: i32) {
    if ast.tag(id) == NodeTag::EmptyStatement {
        return; // java: EmptyStatementNode.java:46 (empty override)
    }
    set_position(ast, id, position.max(0));
}

/// Marks compiler-generated code (position 0).
// java: Node.java:323 setIsSynthetic()
pub fn set_is_synthetic(ast: &mut Ast, id: NodeId) {
    set_position(ast, id, 0);
}

// java: Node.java:332 isSynthetic()
pub fn is_synthetic(ast: &Ast, id: NodeId) -> bool {
    ast[id].pos == 0
}

// ---------------------------------------------------------------------------
// Structure

/// `first()`: `None` is Java `null` (an empty statement list).
// java: Node.java:126 first()
pub fn first(ast: &Ast, id: NodeId) -> Option<NodeId> {
    match &ast[id].kind {
        // java: ClassDefinitionNode.java:113 first()
        NodeKind::ClassDefinition(p)
        | NodeKind::InterfaceDefinition(p)
        | NodeKind::BinaryClassDef(p)
        | NodeKind::BinaryInterfaceDefinition(p) => {
            first(ast, p.statements.expect("asc: NPE in first()"))
        }
        // java: FunctionDefinitionNode.java:70 first()
        NodeKind::FunctionDefinition(p) | NodeKind::BinaryFunctionDefinition(p) => {
            first(ast, fexpr_body(ast, p.fexpr))
        }
        // java: StatementListNode.java:67 first()
        NodeKind::StatementList(p) => p.items.first().copied().flatten(),
        _ => Some(id),
    }
}

/// `last()`: `None` is Java `null` (an empty statement list).
// java: Node.java:131 last()
pub fn last(ast: &Ast, id: NodeId) -> Option<NodeId> {
    match &ast[id].kind {
        // java: ClassDefinitionNode.java:118 last()
        NodeKind::ClassDefinition(p)
        | NodeKind::InterfaceDefinition(p)
        | NodeKind::BinaryClassDef(p)
        | NodeKind::BinaryInterfaceDefinition(p) => {
            last(ast, p.statements.expect("asc: NPE in last()"))
        }
        // java: FunctionDefinitionNode.java:75 last()
        NodeKind::FunctionDefinition(p) | NodeKind::BinaryFunctionDefinition(p) => {
            last(ast, fexpr_body(ast, p.fexpr))
        }
        // java: StatementListNode.java:93 last()
        NodeKind::StatementList(p) => p.items.last().copied().flatten(),
        _ => Some(id),
    }
}

/// `fexpr.body` of a function definition.
// java: n/a — shared by FunctionDefinitionNode.first()/last()
fn fexpr_body(ast: &Ast, fexpr: NodeId) -> NodeId {
    ast.get::<FunctionCommon>(fexpr)
        .body
        .expect("asc: NPE: FunctionCommonNode.body")
}

/// `size()` of the list-like nodes. `ParameterListNode` caches its count in
/// `count` (so a list changed after the first call keeps the old size, as in
/// Java).
// java: ListNode.java:56 size()
pub fn size(ast: &mut Ast, id: NodeId) -> i32 {
    let len = |n: usize| i32::try_from(n).expect("asc: list too long");
    match &ast[id].kind {
        // java: ArgumentListNode.java:53 size()
        NodeKind::ArgumentList(p) => len(p.items.len()),
        // java: AttributeListNode.java:84 size()
        NodeKind::AttributeList(p) => len(p.items.len()),
        NodeKind::List(_) | NodeKind::ListError(_) => len(ast.get::<List>(id).items.len()),
        // java: PackageIdentifiersNode.java:57 size()
        NodeKind::PackageIdentifiers(p) => len(p.list.len()),
        // java: ParameterNode.java:62 size()
        NodeKind::Parameter(_) => 1,
        // java: RestParameterNode.java:49 size()
        NodeKind::RestParameter(_) => 0,
        // java: FunctionSignatureNode.java:71 size()
        NodeKind::FunctionSignature(p) => match p.parameter {
            Some(parameter) => size(ast, parameter),
            None => 0,
        },
        // java: ParameterListNode.java:57 size()
        NodeKind::ParameterList(p) => {
            if p.count >= 0 {
                return p.count;
            }
            let items = p.items.clone();
            let mut count = 0;
            for item in items {
                count += size(ast, item);
            }
            ast.get_mut::<ParameterList>(id).count = count;
            count
        }
        _ => panic!("asc: size() on {}", ast.tag(id).java_class()),
    }
}

/// `countVars()`: the number of `var`s a statement declares (for slot
/// pre-allocation).
// java: Node.java:275 countVars()
pub fn count_vars(ast: &Ast, id: NodeId) -> i32 {
    let opt = |n: Option<NodeId>| n.map_or(0, |n| count_vars(ast, n));
    let req = |n: Option<NodeId>| count_vars(ast, n.expect("asc: NPE in countVars()"));
    match &ast[id].kind {
        // java: CatchClauseNode.java:56 countVars()
        NodeKind::CatchClause(p) => 1 + opt(p.statements),
        // java: DoStatementNode.java:51 countVars()
        NodeKind::DoStatement(p) => req(p.statements),
        // java: FinallyClauseNode.java:51 countVars()
        NodeKind::FinallyClause(p) => req(p.statements),
        // java: ForStatementNode.java:74 countVars()
        NodeKind::ForStatement(p) => opt(p.initialize) + opt(p.statement),
        // java: FunctionDefinitionNode.java:106 countVars()
        NodeKind::FunctionDefinition(p) | NodeKind::BinaryFunctionDefinition(p) => {
            i32::from(ast.get::<FunctionName>(p.name).kind == TokenKind::Empty)
        }
        // java: IfStatementNode.java:57 countVars()
        NodeKind::IfStatement(p) => opt(p.then_actions) + opt(p.else_actions),
        // java: LabeledStatementNode.java:54 countVars()
        NodeKind::LabeledStatement(p) => req(p.statement),
        // java: StatementListNode.java:77 countVars()
        NodeKind::StatementList(p) => p.items.iter().map(|&n| opt(n)).sum(),
        // java: SwitchStatementNode.java:52 countVars()
        NodeKind::SwitchStatement(p) => req(p.statements),
        // java: TryStatementNode.java:55 countVars()
        NodeKind::TryStatement(p) => opt(p.tryblock) + opt(p.catchlist) + opt(p.finallyblock),
        // java: VariableDefinitionNode.java:120 countVars()
        NodeKind::VariableDefinition(p) => {
            i32::try_from(ast.get::<List>(p.list).items.len()).expect("asc: list too long")
        }
        // java: WhileStatementNode.java:56 countVars()
        NodeKind::WhileStatement(p) => opt(p.statement),
        // java: WithStatementNode.java:51 countVars()
        NodeKind::WithStatement(p) => opt(p.statement),
        _ => 0,
    }
}

/// `StatementListNode.definesCV()`: whether a non-`var` expression statement
/// defines the completion value.
// java: StatementListNode.java:134 definesCV()
pub fn defines_cv(ast: &Ast, id: NodeId) -> bool {
    let items = &ast.get::<StatementList>(id).items;
    items.iter().any(|&n| {
        let n = n.expect("asc: NPE in StatementListNode.definesCV()");
        ast.try_get::<ExpressionStatement>(n)
            .is_some_and(|e| !e.is_var_stmt)
    })
}

/// `SelectorNode.getIdentifier()`: `expr` if it is an `IdentifierNode`.
// java: SelectorNode.java:122 getIdentifier()
pub fn get_identifier(ast: &Ast, id: NodeId) -> Option<NodeId> {
    ast.get::<Selector>(id)
        .expr
        .filter(|&e| ast.is::<Identifier>(e))
}

// ---------------------------------------------------------------------------
// Kind predicates (Node.isXxx())

// java: Node.java:160 isExpressionStatement()
pub fn is_expression_statement(ast: &Ast, id: NodeId) -> bool {
    ast.tag(id) == NodeTag::ExpressionStatement
}

// java: Node.java:165 isCallExpression()
pub fn is_call_expression(ast: &Ast, id: NodeId) -> bool {
    ast.tag(id) == NodeTag::CallExpression
}

// java: Node.java:170 isApplyTypeExpression()
pub fn is_apply_type_expression(ast: &Ast, id: NodeId) -> bool {
    ast.tag(id) == NodeTag::ApplyTypeExpr
}

/// QUIRK: no node overrides `isNewExpression()`, so it is always false (a
/// `new` is a `CallExpressionNode` with `is_new`).
// java: Node.java:175 isNewExpression()
pub fn is_new_expression(_ast: &Ast, _id: NodeId) -> bool {
    false
}

// java: Node.java:180 isFullSuperExpression()
pub fn is_full_super_expression(ast: &Ast, id: NodeId) -> bool {
    // java: SuperExpressionNode.java:53 isFullSuperExpression()
    ast.try_get::<SuperExpression>(id)
        .is_some_and(|p| p.expr.is_some())
}

// java: Node.java:185 isMemberExpression()
pub fn is_member_expression(ast: &Ast, id: NodeId) -> bool {
    ast.tag(id) == NodeTag::MemberExpression
}

// java: Node.java:190 isGetExpression()
pub fn is_get_expression(ast: &Ast, id: NodeId) -> bool {
    ast.tag(id) == NodeTag::GetExpression
}

// java: Node.java:195 isSetExpression()
pub fn is_set_expression(ast: &Ast, id: NodeId) -> bool {
    ast.tag(id) == NodeTag::SetExpression
}

// java: Node.java:200 isFunctionExpression()
pub fn is_function_expression(ast: &Ast, id: NodeId) -> bool {
    ast.tag(id) == NodeTag::FunctionCommon
}

// java: Node.java:205 isBooleanExpression()
pub fn is_boolean_expression(ast: &Ast, id: NodeId) -> bool {
    use TokenKind as T;
    match &ast[id].kind {
        // java: BinaryExpressionNode.java:63 isBooleanExpression()
        NodeKind::BinaryExpression(p) => matches!(
            p.op,
            T::NotEquals
                | T::StrictNotEquals
                | T::LogicalAnd
                | T::LogicalXor
                | T::LogicalXorAssign
                | T::LogicalOr
                | T::LessThan
                | T::LessThanOrEquals
                | T::Equals
                | T::StrictEquals
                | T::GreaterThan
                | T::GreaterThanOrEquals
        ),
        // java: LiteralBooleanNode.java:60 isBooleanExpression()
        NodeKind::LiteralBoolean(_) => true,
        _ => false,
    }
}

/// `ListNode` and `ListErrorNode`.
// java: Node.java:210 isList()
pub fn is_list(ast: &Ast, id: NodeId) -> bool {
    ast.is::<List>(id)
}

/// `IdentifierNode` and its subclasses.
// java: Node.java:215 isIdentifier()
pub fn is_identifier(ast: &Ast, id: NodeId) -> bool {
    ast.is::<Identifier>(id)
}

// java: Node.java:220 isLabel()
pub fn is_label(ast: &Ast, id: NodeId) -> bool {
    match &ast[id].kind {
        // java: AttributeListNode.java:126 isLabel()
        NodeKind::AttributeList(p) => p.items.len() == 1 && is_label(ast, p.items[0]),
        // java: ListNode.java:112 isLabel()
        NodeKind::List(_) | NodeKind::ListError(_) => {
            let items = &ast.get::<List>(id).items;
            items.len() == 1 && is_label(ast, items[0].expect("asc: NPE in ListNode.isLabel()"))
        }
        // java: MemberExpressionNode.java:106 isLabel()
        NodeKind::MemberExpression(p) => {
            p.base.is_none()
                && is_get_expression(ast, p.selector)
                && !ast
                    .get::<Selector>(p.selector)
                    .expr
                    .is_some_and(|e| ast.is::<QualifiedIdentifier>(e))
        }
        _ => false,
    }
}

// java: Node.java:225 isDefinition()
pub fn is_definition(ast: &Ast, id: NodeId) -> bool {
    match &ast[id].kind {
        // java: PackageDefinitionNode.java:91 isDefinition()
        NodeKind::PackageDefinition(_) => false,
        // java: ForStatementNode.java:69 isDefinition()
        NodeKind::ForStatement(p) => p.initialize.is_some_and(|i| is_definition(ast, i)),
        // java: PackageIdentifiersNode.java:68 isDefinition()
        NodeKind::PackageIdentifiers(p) => p.is_definition,
        // java: DefinitionNode.java:45 isDefinition() (+ FunctionDefinitionNode.java:111)
        _ => ast.is::<DefCommon>(id),
    }
}

// java: Node.java:230 isConst()
pub fn is_const(ast: &Ast, id: NodeId) -> bool {
    matches!(
        ast.tag(id),
        // java: ClassDefinitionNode.java:123 isConst()
        NodeTag::ClassDefinition
            | NodeTag::InterfaceDefinition
            | NodeTag::BinaryClassDef
            | NodeTag::BinaryInterfaceDefinition
            // java: FunctionDefinitionNode.java:116 isConst()
            | NodeTag::FunctionDefinition
            | NodeTag::BinaryFunctionDefinition
            // java: ImportDirectiveNode.java:59 isConst()
            | NodeTag::ImportDirective
            // java: NamespaceDefinitionNode.java:61 isConst()
            | NodeTag::NamespaceDefinition
            | NodeTag::ConfigNamespaceDefinition
            // java: PackageDefinitionNode.java:86 isConst()
            | NodeTag::PackageDefinition
    )
}

// java: Node.java:235 isLabeledStatement()
pub fn is_labeled_statement(ast: &Ast, id: NodeId) -> bool {
    ast.tag(id) == NodeTag::LabeledStatement
}

// java: Node.java:240 isLiteral()
pub fn is_literal(ast: &Ast, id: NodeId) -> bool {
    matches!(
        ast.tag(id),
        NodeTag::LiteralArray
            | NodeTag::LiteralBoolean
            | NodeTag::LiteralField
            | NodeTag::LiteralNull
            | NodeTag::LiteralNumber
            | NodeTag::LiteralObject
            | NodeTag::LiteralRegExp
            | NodeTag::LiteralString
            | NodeTag::LiteralVector
            | NodeTag::LiteralXml
    )
}

// java: Node.java:245 isLiteralNumber()
pub fn is_literal_number(ast: &Ast, id: NodeId) -> bool {
    ast.tag(id) == NodeTag::LiteralNumber
}

/// QUIRK: `LiteralNumberNode.isLiteralInteger()` returns false, so this is
/// false for every tree; ported for the call sites.
// java: Node.java:250 isLiteralInteger()
pub fn is_literal_integer(ast: &Ast, id: NodeId) -> bool {
    match &ast[id].kind {
        // java: ArgumentListNode.java:63 isLiteralInteger()
        NodeKind::ArgumentList(p) => {
            p.items.len() == 1
                && is_literal_integer(ast, p.items[0].expect("asc: NPE in isLiteralInteger()"))
        }
        // java: BoxNode.java:51 isLiteralInteger()
        NodeKind::Box(p) => is_literal_integer(ast, p.expr),
        // java: LiteralNumberNode.java:71 isLiteralInteger()
        _ => false,
    }
}

// java: Node.java:255 isStatementList()
pub fn is_statement_list(ast: &Ast, id: NodeId) -> bool {
    ast.tag(id) == NodeTag::StatementList
}

// java: Node.java:260 isAttribute()
pub fn is_attribute(ast: &Ast, id: NodeId) -> bool {
    match &ast[id].kind {
        // QUIRK: AttributeListNode returns false as soon as one item IS an
        // attribute (the test is inverted compared to ListNode).
        // java: AttributeListNode.java:102 isAttribute()
        NodeKind::AttributeList(p) => !p.items.iter().any(|&n| is_attribute(ast, n)),
        // java: ExpressionStatementNode.java:124 isAttribute()
        NodeKind::ExpressionStatement(p) => is_attribute(ast, p.expr),
        // java: GetExpressionNode.java:33 isAttribute()
        NodeKind::GetExpression(_) => true,
        // java: IdentifierNode.java:90 isAttribute() (+ QualifiedExpressionNode.java:55)
        NodeKind::Identifier(_)
        | NodeKind::IdentifierError(_)
        | NodeKind::QualifiedIdentifier(_)
        | NodeKind::QualifiedExpression(_)
        | NodeKind::TypeIdentifier(_) => true,
        // java: ListNode.java:99 isAttribute()
        NodeKind::List(_) | NodeKind::ListError(_) => ast
            .get::<List>(id)
            .items
            .iter()
            .all(|&n| is_attribute(ast, n.expect("asc: NPE in ListNode.isAttribute()"))),
        // java: MemberExpressionNode.java:101 isAttribute()
        NodeKind::MemberExpression(p) => is_attribute(ast, p.selector),
        _ => false,
    }
}

// java: Node.java:265 isDeleteExpression()
pub fn is_delete_expression(ast: &Ast, id: NodeId) -> bool {
    ast.tag(id) == NodeTag::DeleteExpression
}

/// `hasAttribute(String name)` (`name` is interned, compared by identity in
/// Java).
// java: Node.java:270 hasAttribute(String)
pub fn has_attribute(ast: &Ast, id: NodeId, name: Atom) -> bool {
    match &ast[id].kind {
        // java: AttributeListNode.java:114 hasAttribute(String)
        NodeKind::AttributeList(p) => p.items.iter().any(|&n| has_attribute(ast, n, name)),
        // java: GetExpressionNode.java:75 hasAttribute(String)
        NodeKind::GetExpression(p) => {
            let expr = p
                .sel
                .expr
                .expect("asc: NPE in GetExpressionNode.hasAttribute()");
            ast.get::<Identifier>(expr).name == name
        }
        // java: IdentifierNode.java:100 hasAttribute(String)
        NodeKind::Identifier(_)
        | NodeKind::IdentifierError(_)
        | NodeKind::QualifiedIdentifier(_)
        | NodeKind::QualifiedExpression(_)
        | NodeKind::TypeIdentifier(_) => ast.get::<Identifier>(id).name == name,
        // java: ListNode.java:121 hasAttribute(String)
        NodeKind::List(_) | NodeKind::ListError(_) => ast
            .get::<List>(id)
            .items
            .iter()
            .any(|&n| has_attribute(ast, n.expect("asc: NPE in ListNode.hasAttribute()"), name)),
        // java: MemberExpressionNode.java:119 hasAttribute(String)
        NodeKind::MemberExpression(p) => p.base.is_none() && has_attribute(ast, p.selector, name),
        // java: TypeExpressionNode.java:77 hasAttribute(String)
        NodeKind::TypeExpression(p) => has_attribute(
            ast,
            p.expr
                .expect("asc: NPE in TypeExpressionNode.hasAttribute()"),
            name,
        ),
        // java: VariableDefinitionNode.java:55 hasAttribute(String)
        NodeKind::VariableDefinition(p) => p.def.attrs.is_some_and(|a| has_attribute(ast, a, name)),
        _ => false,
    }
}

// java: Node.java:361 hasSideEffect()
pub fn has_side_effect(ast: &Ast, id: NodeId) -> bool {
    match &ast[id].kind {
        // java: ArgumentListNode.java:94 hasSideEffect()
        NodeKind::ArgumentList(p) => p.items.iter().any(|&n| {
            has_side_effect(
                ast,
                n.expect("asc: NPE in ArgumentListNode.hasSideEffect()"),
            )
        }),
        // java: IncrementNode.java:86 hasSideEffect()
        NodeKind::Increment(_) => true,
        // java: MemberExpressionNode.java:135 hasSideEffect()
        NodeKind::MemberExpression(p) => has_side_effect(ast, p.selector),
        // java: SetExpressionNode.java:123 hasSideEffect()
        NodeKind::SetExpression(_) => true,
        // java: TypeExpressionNode.java:82 hasSideEffect()
        NodeKind::TypeExpression(p) => has_side_effect(
            ast,
            p.expr
                .expect("asc: NPE in TypeExpressionNode.hasSideEffect()"),
        ),
        _ => false,
    }
}

// java: Node.java:366 isLValue()
pub fn is_lvalue(ast: &Ast, id: NodeId) -> bool {
    match &ast[id].kind {
        // java: GetExpressionNode.java:106 isLValue()
        NodeKind::GetExpression(_) => true,
        // java: IdentifierNode.java:143 isLValue()
        NodeKind::Identifier(_)
        | NodeKind::IdentifierError(_)
        | NodeKind::QualifiedIdentifier(_)
        | NodeKind::QualifiedExpression(_)
        | NodeKind::TypeIdentifier(_) => true,
        // java: ListNode.java:134 isLValue()
        NodeKind::List(_) | NodeKind::ListError(_) => {
            let items = &ast.get::<List>(id).items;
            items.len() == 1 && is_lvalue(ast, items[0].expect("asc: NPE in ListNode.isLValue()"))
        }
        // java: MemberExpressionNode.java:140 isLValue()
        NodeKind::MemberExpression(p) => is_lvalue(ast, p.selector),
        // java: StoreRegisterNode.java:64 isLValue()
        NodeKind::StoreRegister(_) => true,
        // java: TypeExpressionNode.java:87 isLValue()
        NodeKind::TypeExpression(p) => is_lvalue(
            ast,
            p.expr.expect("asc: NPE in TypeExpressionNode.isLValue()"),
        ),
        _ => false,
    }
}

// java: Node.java:371 isConfigurationName()
pub fn is_configuration_name(ast: &Ast, id: NodeId) -> bool {
    match &ast[id].kind {
        // java: ExpressionStatementNode.java:134 isConfigurationName()
        NodeKind::ExpressionStatement(p) => is_configuration_name(ast, p.expr),
        // java: GetExpressionNode.java:111 isConfigurationName()
        NodeKind::GetExpression(p) => is_configuration_name(
            ast,
            p.sel
                .expr
                .expect("asc: NPE in GetExpressionNode.isConfigurationName()"),
        ),
        // java: ListNode.java:139 isConfigurationName()
        NodeKind::List(_) | NodeKind::ListError(_) => {
            let items = &ast.get::<List>(id).items;
            items.len() == 1
                && is_configuration_name(
                    ast,
                    items[0].expect("asc: NPE in ListNode.isConfigurationName()"),
                )
        }
        // java: MemberExpressionNode.java:145 isConfigurationName()
        NodeKind::MemberExpression(p) => is_configuration_name(ast, p.selector),
        // java: QualifiedIdentifierNode.java:63 isConfigurationName()
        NodeKind::QualifiedIdentifier(_) | NodeKind::QualifiedExpression(_) => {
            ast.get::<QualifiedIdentifier>(id).is_config_name
        }
        _ => false,
    }
}

/// `isInterface()` of the class definition kinds.
// java: ClassDefinitionNode.java:128 isInterface()
pub fn is_interface(ast: &Ast, id: NodeId) -> bool {
    match ast.tag(id) {
        // java: InterfaceDefinitionNode.java:46 isInterface()
        NodeTag::InterfaceDefinition => true,
        // java: BinaryInterfaceDefinitionNode.java:45 isInterface()
        NodeTag::BinaryInterfaceDefinition => true,
        NodeTag::ClassDefinition | NodeTag::BinaryClassDef => false,
        t => panic!("asc: isInterface() on {}", t.java_class()),
    }
}

// ---------------------------------------------------------------------------
// Selector and identifier predicates

/// `isQualified()` of the selector kinds: the selected name is a
/// `QualifiedIdentifierNode` with a qualifier.
// java: SelectorNode.java:56 isQualified()
pub fn is_qualified(ast: &Ast, id: NodeId) -> bool {
    match ast.tag(id) {
        // java: CallExpressionNode.java:71, DeleteExpressionNode.java:62,
        // GetExpressionNode.java:84, IncrementNode.java:65,
        // SetExpressionNode.java:78 isQualified()
        NodeTag::CallExpression
        | NodeTag::DeleteExpression
        | NodeTag::GetExpression
        | NodeTag::Increment
        | NodeTag::SetExpression => selector_ident(ast, id)
            .and_then(|e| ast.try_get::<QualifiedIdentifier>(e))
            .is_some_and(|q| q.qualifier.is_some()),
        _ => false,
    }
}

/// `isAttributeIdentifier()` of the selector kinds (`@name`).
// java: SelectorNode.java:57 isAttributeIdentifier()
pub fn is_attribute_identifier(ast: &Ast, id: NodeId) -> bool {
    match ast.tag(id) {
        // java: GetExpressionNode.java:90 isAttributeIdentifier()
        NodeTag::GetExpression => {
            match selector_ident(ast, id).filter(|&e| ast.is::<Identifier>(e)) {
                Some(e) => ast[e].flags.contains(NodeFlags::IS_ATTR),
                None => ast.get::<Selector>(id).flags.contains(SelFlags::ATTR),
            }
        }
        // java: CallExpressionNode.java:77, DeleteExpressionNode.java:68,
        // IncrementNode.java:71, SetExpressionNode.java:84 isAttributeIdentifier()
        NodeTag::CallExpression
        | NodeTag::DeleteExpression
        | NodeTag::Increment
        | NodeTag::SetExpression => selector_ident(ast, id)
            .filter(|&e| ast.is::<Identifier>(e))
            .is_some_and(|e| ast[e].flags.contains(NodeFlags::IS_ATTR)),
        _ => false,
    }
}

/// `isAny()` (`*`) of identifiers, member expressions and selectors.
// java: IdentifierNode.java:138 isAny()
pub fn is_any(ast: &Ast, id: NodeId) -> bool {
    match ast.tag(id) {
        NodeTag::Identifier
        | NodeTag::IdentifierError
        | NodeTag::QualifiedIdentifier
        | NodeTag::QualifiedExpression
        | NodeTag::TypeIdentifier => ast[id].flags.contains(NodeFlags::IS_ANY),
        // java: MemberExpressionNode.java:116 isAny()
        NodeTag::MemberExpression => is_any(ast, ast.get::<MemberExpression>(id).selector),
        // java: CallExpressionNode.java:82, DeleteExpressionNode.java:73,
        // GetExpressionNode.java:95, IncrementNode.java:76, SetExpressionNode.java:89 isAny()
        NodeTag::CallExpression
        | NodeTag::DeleteExpression
        | NodeTag::GetExpression
        | NodeTag::Increment
        | NodeTag::SetExpression => selector_ident(ast, id)
            .filter(|&e| ast.is::<Identifier>(e))
            .is_some_and(|e| ast[e].flags.contains(NodeFlags::IS_ANY)),
        // java: SelectorNode.java:58 isAny()
        _ => false,
    }
}

/// The selector's `expr`.
// java: n/a — `expr` of a SelectorNode, shared by the predicates above
fn selector_ident(ast: &Ast, id: NodeId) -> Option<NodeId> {
    ast.get::<Selector>(id).expr
}

/// `MemberExpressionNode.isIndexedMemberExpression()` (`a[b]`).
// java: MemberExpressionNode.java:74 isIndexedMemberExpression()
pub fn is_indexed_member_expression(ast: &Ast, id: NodeId) -> bool {
    let selector = ast.get::<MemberExpression>(id).selector;
    ast.get::<Selector>(selector).mode == SelMode::LeftBracket
}

// ---------------------------------------------------------------------------
// Mutating virtuals

/// `voidResult()`: the value of this expression is discarded.
// java: Node.java:342 voidResult()
pub fn void_result(ast: &mut Ast, id: NodeId) {
    let expr_of = |n: Option<NodeId>| n.expect("asc: NPE in voidResult()");
    match &mut ast[id].kind {
        // java: BinaryExpressionNode.java:87 voidResult()
        NodeKind::BinaryExpression(p) => p.void_result = true,
        // java: BoxNode.java:59 voidResult()
        NodeKind::Box(p) => {
            p.void_result = true;
            let e = p.expr;
            void_result(ast, e);
        }
        // java: CallExpressionNode.java:55 voidResult()
        NodeKind::CallExpression(p) => p.void_result = true,
        // java: CoerceNode.java:56 voidResult()
        NodeKind::Coerce(p) => {
            p.void_result = true;
            let e = p.expr;
            void_result(ast, e);
        }
        // java: ConditionalExpressionNode.java:55 voidResult()
        NodeKind::ConditionalExpression(p) => {
            let (t, e) = (p.thenexpr, p.elseexpr);
            void_result(ast, t);
            void_result(ast, e);
        }
        // java: DeleteExpressionNode.java:56 voidResult()
        NodeKind::DeleteExpression(p) => p.void_result = true,
        // java: ExpressionStatementNode.java:129 voidResult()
        NodeKind::ExpressionStatement(p) => {
            let e = p.expr;
            void_result(ast, e);
        }
        // java: FunctionCommonNode.java:183 voidResult()
        NodeKind::FunctionCommon(p) => p.void_result = true,
        // java: GetExpressionNode.java:100 voidResult()
        NodeKind::GetExpression(p) => {
            p.sel.flags.insert(SelFlags::VOID_RESULT); // super.voidResult()
            let e = expr_of(p.sel.expr);
            void_result(ast, e);
        }
        // java: IncrementNode.java:59 voidResult()
        NodeKind::Increment(p) => {
            p.void_result = true;
            let e = expr_of(p.sel.expr);
            void_result(ast, e);
        }
        // java: ListNode.java:86 voidResult()
        NodeKind::List(_) | NodeKind::ListError(_) => {
            let last = ast
                .get::<List>(id)
                .items
                .last()
                .copied()
                .flatten()
                .expect("asc: NPE in ListNode.voidResult()");
            void_result(ast, last);
        }
        // java: LiteralArrayNode.java:57 voidResult()
        NodeKind::LiteralArray(p) => p.void_result = true,
        // java: LiteralBooleanNode.java:55 voidResult()
        NodeKind::LiteralBoolean(p) => p.void_result = true,
        // java: LiteralNullNode.java:53 voidResult()
        NodeKind::LiteralNull(p) => p.void_result = true,
        // java: LiteralNumberNode.java:56 voidResult()
        NodeKind::LiteralNumber(p) => p.void_result = true,
        // java: LiteralObjectNode.java:56 voidResult()
        NodeKind::LiteralObject(p) => p.void_result = true,
        // java: LiteralRegExpNode.java:56 voidResult()
        NodeKind::LiteralRegExp(p) => p.void_result = true,
        // java: LiteralStringNode.java:104 voidResult()
        NodeKind::LiteralString(p) => p.void_result = true,
        // java: LiteralVectorNode.java:61 voidResult()
        NodeKind::LiteralVector(p) => p.void_result = true,
        // java: LiteralXMLNode.java:58 voidResult()
        NodeKind::LiteralXml(p) => p.void_result = true,
        // java: LoadRegisterNode.java:52 voidResult() (empty on purpose)
        NodeKind::LoadRegister(_) => {}
        // java: MemberExpressionNode.java:64 voidResult()
        NodeKind::MemberExpression(p) => {
            let s = p.selector;
            void_result(ast, s);
        }
        // java: ParenExpressionNode.java:49 voidResult()
        NodeKind::ParenExpression(p) => {
            let e = expr_of(p.expr);
            void_result(ast, e);
        }
        // java: ParenListExpressionNode.java:48 voidResult()
        NodeKind::ParenListExpression(p) => {
            let e = expr_of(p.expr);
            void_result(ast, e);
        }
        // java: RegisterNode.java:51 voidResult()
        NodeKind::Register(p) => p.void_result = true,
        // java: SetExpressionNode.java:67 voidResult()
        NodeKind::SetExpression(p) => {
            p.void_result = true;
            let e = expr_of(p.sel.expr);
            void_result(ast, e);
        }
        // java: StatementListNode.java:150 voidResult()
        NodeKind::StatementList(p) => {
            let items = p.items.clone();
            for n in &items {
                void_result(ast, n.expect("asc: NPE in StatementListNode.voidResult()"));
            }
            let last = items
                .last()
                .copied()
                .flatten()
                .expect("asc: StatementListNode.voidResult() on an empty list");
            if let Some(load) = ast.try_get_mut::<LoadRegister>(last) {
                load.void_result = true;
            }
        }
        // java: StoreRegisterNode.java:54 voidResult()
        NodeKind::StoreRegister(p) => p.void_result = true,
        // java: TypeExpressionNode.java:60 voidResult()
        NodeKind::TypeExpression(p) => {
            let e = expr_of(p.expr);
            void_result(ast, e);
        }
        // java: UnaryExpressionNode.java:60 voidResult()
        NodeKind::UnaryExpression(p) => p.void_result = true,
        // java: SelectorNode.java:112 voidResult() (ApplyTypeExpr, Invoke)
        NodeKind::ApplyTypeExpr(_) | NodeKind::Invoke(_) => {
            ast.get_mut::<Selector>(id)
                .flags
                .insert(SelFlags::VOID_RESULT);
        }
        _ => {}
    }
}

/// `expectedType(TypeValue)`: the type the statement's value is expected to
/// have.
// java: Node.java:338 expectedType(TypeValue)
pub fn expected_type(ast: &mut Ast, id: NodeId, ty: Option<ObjId>) {
    match &mut ast[id].kind {
        // java: ExpressionStatementNode.java:103 expectedType(TypeValue)
        NodeKind::ExpressionStatement(p) => {
            p.expected_type = ty;
            let e = p.expr;
            expected_type(ast, e, ty);
        }
        // java: ForStatementNode.java:57 expectedType(TypeValue)
        NodeKind::ForStatement(p) => {
            let s = p
                .statement
                .expect("asc: NPE in ForStatementNode.expectedType()");
            expected_type(ast, s, ty);
        }
        _ => {}
    }
}

/// `DefinitionNode.addMetaDataNode(Node)`: attaches metadata to a definition,
/// creating the `metaData` statement list on first use.
// java: DefinitionNode.java:60 addMetaDataNode(Node)
pub fn add_meta_data_node(ast: &mut Ast, def: NodeId, node: NodeId) {
    match ast.get::<DefCommon>(def).meta_data {
        None => {
            // `new StatementListNode(node)`: position -1, the definition's file.
            let file = ast[def].file;
            let list = ast.alloc(
                file,
                -1,
                NodeKind::StatementList(Box::new(StatementList {
                    items: vec![Some(node)],
                    ..StatementList::default()
                })),
            );
            ast.get_mut::<DefCommon>(def).meta_data = Some(list);
        }
        Some(list) => ast.get_mut::<StatementList>(list).items.push(Some(node)),
    }
}

impl ArgumentList {
    // java: ArgumentListNode.java:80 addType(TypeInfo)
    pub fn add_type(&mut self, ty: Option<TypeInfoId>) {
        self.expected_types.get_or_insert_with(Vec::new).push(ty);
    }

    /// QUIRK: Java stores `(byte) style`.
    // java: ArgumentListNode.java:87 addDeclStyle(int)
    pub fn add_decl_style(&mut self, style: i32) {
        self.decl_styles
            .get_or_insert_with(Vec::new)
            .push(style as u8);
    }
}

// ---------------------------------------------------------------------------
// Strings

/// `toIdentifierString()` of identifiers and package identifiers
/// (`a.b.c`; the last part of a definition goes to `def_part`).
// java: PackageIdentifiersNode.java:92 toIdentifierString() + IdentifierNode.java:118
pub fn to_identifier_string(ast: &mut Ast, atoms: &mut Interner, id: NodeId) -> Atom {
    if let Some(ident) = ast.try_get::<Identifier>(id) {
        return ident.name;
    }
    let p = ast.get::<PackageIdentifiers>(id);
    if let Some(pkg_part) = p.pkg_part {
        return pkg_part;
    }
    let (list, is_def) = (p.list.clone(), p.is_definition);
    let asterisk = atoms.intern("*");
    let mut buf = Wtf8Buf::new();
    let mut def_part = None;
    let len = list.len();
    for (x, &item) in list.iter().enumerate() {
        let name = ast.get::<Identifier>(item).name;
        if x == len - 1 && is_def {
            def_part = Some(if name != asterisk { name } else { Atom::EMPTY });
        } else {
            if !buf.is_empty() {
                buf.push_str(".");
            }
            buf.push_wtf8(atoms.wtf8(name));
        }
    }
    let pkg_part = atoms.intern_wtf8(&buf);
    let p = ast.get_mut::<PackageIdentifiers>(id);
    if def_part.is_some() {
        p.def_part = def_part;
    }
    p.pkg_part = Some(pkg_part);
    pkg_part
}

// java: PackageIdentifiersNode.java:78 clearIdentifierString()
pub fn clear_identifier_string(ast: &mut Ast, id: NodeId) {
    let p = ast.get_mut::<PackageIdentifiers>(id);
    p.pkg_part = None;
    p.def_part = None;
}

/// `LiteralNumberNode.intValue()`: `Integer.parseInt(value)`; `None` where
/// Java throws `NumberFormatException`.
// java: LiteralNumberNode.java:76 intValue()
pub fn int_value(ast: &Ast, atoms: &Interner, id: NodeId) -> Option<i32> {
    let s = atoms.str(ast.get::<LiteralNumber>(id).value);
    // Integer.parseInt: optional sign, then ASCII digits only.
    let digits = s.strip_prefix(['-', '+']).unwrap_or(s);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse::<i32>().ok()
}

/// `LiteralNumberNode.negate()`: toggles a leading `-` on the literal text.
// java: LiteralNumberNode.java:81 negate()
pub fn negate(ast: &mut Ast, atoms: &mut Interner, id: NodeId) {
    let value = ast.get::<LiteralNumber>(id).value;
    let s = atoms.str(value);
    let negated = match s.strip_prefix('-') {
        Some(rest) => rest.to_owned(),
        // QUIRK: Java's `value.charAt(0)` throws on an empty literal.
        None if s.is_empty() => panic!("asc: StringIndexOutOfBounds in LiteralNumberNode.negate()"),
        None => format!("-{s}"),
    };
    let atom = atoms.intern(&negated);
    ast.get_mut::<LiteralNumber>(id).value = atom;
}

// ---------------------------------------------------------------------------
// initializerStatement

/// The kind of `cx.scope().builder`, as `FunctionDefinitionNode.
/// initializerStatement` tests it.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum ScopeBuilder {
    /// `ActivationBuilder`
    Activation,
    /// `ClassBuilder` or `InstanceBuilder`
    ClassOrInstance,
    /// any other builder
    Other,
}

/// `initializerStatement(cx)`: the statement that initializes a hoisted
/// definition. `scope` describes `cx.scope().builder`.
// java: Node.java:280 initializerStatement(Context)
pub fn initializer_statement(nf: &mut Nf, id: NodeId, scope: ScopeBuilder) -> NodeId {
    match nf.ast.tag(id) {
        // java: ClassDefinitionNode.java:72 initializerStatement(Context)
        NodeTag::ClassDefinition
        | NodeTag::InterfaceDefinition
        | NodeTag::BinaryClassDef
        | NodeTag::BinaryInterfaceDefinition => id,
        // java: FunctionDefinitionNode.java:80 initializerStatement(Context)
        NodeTag::FunctionDefinition | NodeTag::BinaryFunctionDefinition => {
            let fd = *nf.ast.get::<FunctionDefinition>(id);
            let kind = nf.ast.get::<FunctionName>(fd.name).kind;
            // If this is a getter, setter or package, class or instance
            // method, then don't create a closure.
            if scope != ScopeBuilder::Activation
                && (scope == ScopeBuilder::ClassOrInstance
                    || fd.def.pkgdef.is_some()
                    || kind == TokenKind::Get
                    || kind == TokenKind::Set)
            {
                nf.empty_statement()
            } else {
                nf.ast.get_mut::<FunctionDefinition>(id).needs_init = true;
                id
            }
        }
        // java: NamespaceDefinitionNode.java:71 initializerStatement(Context)
        NodeTag::NamespaceDefinition | NodeTag::ConfigNamespaceDefinition => {
            nf.ast.get_mut::<NamespaceDefinition>(id).needs_init = true;
            id
        }
        // java: VariableDefinitionNode.java:64 initializerStatement(Context)
        NodeTag::VariableDefinition => variable_initializer_statement(nf, id),
        // java: ImportDirectiveNode.java:64, PackageDefinitionNode.java:81,
        // UseDirectiveNode.java:51 initializerStatement(Context) (same as Node)
        _ => nf.empty_statement(),
    }
}

/// `VariableDefinitionNode.initializerStatement`: one assignment per
/// initialized binding. Rewrites each simple binding's identifier into a
/// `QualifiedIdentifierNode` that the definition and the init statement then
/// share (DESIGN.md §0.1).
// java: VariableDefinitionNode.java:64 initializerStatement(Context)
fn variable_initializer_statement(nf: &mut Nf, id: NodeId) -> NodeId {
    let list = nf.ast.get::<VariableDefinition>(id).list;
    let mut init_list: Option<NodeId> = None;

    // QUIRK: VariableDefinitionNode does not override isConst(), so this is
    // always true, also for `const`.
    if !is_const(nf.ast, id) {
        let items = nf.ast.get::<List>(list).items.clone();
        for n in items {
            let binding = *nf
                .ast
                .get::<VariableBinding>(n.expect("asc: NPE: null variable binding"));
            let variable = binding.variable;

            // If it's a simple var declaration, then hoist to the regional
            // namespace ("public").
            if binding.attrs.is_none() && nf.ast.get::<TypedIdentifier>(variable).r#type.is_none() {
                let ident = nf.ast.get::<TypedIdentifier>(variable).identifier;
                let name = nf.ast.get::<Identifier>(ident).name;
                let ident_pos = pos(nf.ast, ident) as i32;
                // The qualifier is filled in when FA evaluates the binding.
                let q = nf.qualified_identifier(None, name, ident_pos);
                nf.ast.get_mut::<TypedIdentifier>(variable).identifier = q;
            }

            if let Some(initializer) = binding.initializer {
                let ident = nf.ast.get::<TypedIdentifier>(variable).identifier;
                let op = if binding.kind == TokenKind::Const {
                    TokenKind::Const
                } else {
                    TokenKind::Assign
                };
                let assign_node = nf.assignment_expression(ident, op, initializer, -1);
                if let Some(member) = nf.ast.try_get::<MemberExpression>(assign_node) {
                    let selector = member.selector;
                    if let Some(set) = nf.ast.try_get_mut::<SetExpression>(selector) {
                        set.is_initializer = true;
                    }
                }
                init_list = Some(nf.list(init_list, Some(assign_node), -1));
            }
        }
    }

    match init_list {
        Some(init_list) => {
            let init = nf.expression_statement(init_list, -1);
            // var statements always have an empty result
            nf.ast.get_mut::<ExpressionStatement>(init).is_var_stmt = true;
            init
        }
        None => nf.empty_statement(),
    }
}
