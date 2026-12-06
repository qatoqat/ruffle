// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Expression node payloads (DESIGN.md §3 `ast::expr`): identifiers,
//! member/selector expressions, operators, literals.
//!
//! Every Java field is listed with a `// java-field:` comment (checked by
//! `scripts/gen_ast_fields.py check`). Pass-written annotations sit next to
//! the syntax fields, as in Java (DESIGN.md §2.3).

use bitflags::bitflags;

use super::kinds::children;
use super::{NumberConstant, NumberUsageId, Value};
use crate::idx::{Atom, NodeId, ObjId, RefId, SlotId, TypeInfoId};
use crate::token::TokenKind;

// ---------------------------------------------------------------------------
// Identifiers

/// `IdentifierNode` (and the identifier part of its subclasses).
///
/// `is_attr`/`is_any` are [`super::NodeFlags::IS_ATTR`]/`IS_ANY` on the node.
#[derive(Clone, Debug)]
pub struct Identifier {
    // java-field: IdentifierNode.name -> name
    pub name: Atom,
    // java-field: IdentifierNode.ref -> r#ref
    pub r#ref: Option<RefId>,
    // java-field: IdentifierNode.authOrigTypeToken -> auth_orig_type_token
    /// Authoring-tool only (`setOrigTypeToken`); Java `-1` is `None`.
    pub auth_orig_type_token: Option<TokenKind>,
}
children!(Identifier =>);

/// `IdentifierErrorNode extends IdentifierNode`.
#[derive(Clone, Debug)]
pub struct IdentifierError {
    pub ident: Identifier,
    // java-field: IdentifierErrorNode.value -> value
    pub value: Atom,
}
children!(IdentifierError => ident);

/// `QualifiedIdentifierNode extends IdentifierNode`.
#[derive(Clone, Debug)]
pub struct QualifiedIdentifier {
    pub ident: Identifier,
    // java-field: QualifiedIdentifierNode.qualifier -> qualifier
    pub qualifier: Option<NodeId>,
    // java-field: QualifiedIdentifierNode.is_config_name -> is_config_name
    pub is_config_name: bool,
}
children!(QualifiedIdentifier => ident, qualifier);

/// `QualifiedExpressionNode extends QualifiedIdentifierNode` (`q::[expr]`).
#[derive(Clone, Debug)]
pub struct QualifiedExpression {
    pub qual: QualifiedIdentifier,
    // java-field: QualifiedExpressionNode.expr -> expr
    pub expr: Option<NodeId>,
    // java-field: QualifiedExpressionNode.nss -> nss
    /// Set by FlowAnalyzer; `None` is Java `null`.
    pub nss: Option<Vec<ObjId>>,
}
children!(QualifiedExpression => qual, expr);

/// `TypeIdentifierNode extends IdentifierNode` (`Vector.<T>`).
#[derive(Clone, Debug)]
pub struct TypeIdentifier {
    pub ident: Identifier,
    // java-field: TypeIdentifierNode.base -> base
    pub base: Option<NodeId>,
    // java-field: TypeIdentifierNode.typeArgs -> type_args
    pub type_args: Option<NodeId>,
}
children!(TypeIdentifier => ident, base, type_args);

/// `TypeExpressionNode` (a type annotation, with nullability).
#[derive(Copy, Clone, Debug)]
pub struct TypeExpression {
    // java-field: TypeExpressionNode.nullable_annotation -> nullable_annotation
    pub nullable_annotation: bool,
    // java-field: TypeExpressionNode.is_nullable -> is_nullable
    pub is_nullable: bool,
    // java-field: TypeExpressionNode.expr -> expr
    pub expr: Option<NodeId>,
}
children!(TypeExpression => expr);

/// `ThisExpressionNode` (no fields).
#[derive(Copy, Clone, Debug, Default)]
pub struct ThisExpression;
children!(ThisExpression =>);

/// `SuperExpressionNode`.
#[derive(Copy, Clone, Debug)]
pub struct SuperExpression {
    // java-field: SuperExpressionNode.expr -> expr
    pub expr: Option<NodeId>,
}
children!(SuperExpression => expr);

// ---------------------------------------------------------------------------
// Member and selector expressions

/// `MemberExpressionNode`: `base . selector`.
#[derive(Copy, Clone, Debug)]
pub struct MemberExpression {
    // java-field: MemberExpressionNode.base -> base
    pub base: Option<NodeId>,
    // java-field: MemberExpressionNode.selector -> selector
    /// A selector node (`GetExpression`, `CallExpression`, …).
    pub selector: NodeId,
    // java-field: MemberExpressionNode.ref -> r#ref
    pub r#ref: Option<RefId>,
    // java-field: MemberExpressionNode.authOrigToken -> auth_orig_token
    /// Authoring-tool only (`setOrigToken`); Java `-1` is `None`.
    pub auth_orig_token: Option<TokenKind>,
}
children!(MemberExpression => base, selector);

/// `SelectorNode.getMode()`/`setMode(int)`: the token that introduced the
/// selector. The discriminants are the Java token values.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
#[repr(i32)]
pub enum SelMode {
    /// `DOT_TOKEN` (`a.b`, the Java default)
    Dot = TokenKind::Dot as i32,
    /// `DOUBLEDOT_TOKEN` (`a..b`)
    DoubleDot = TokenKind::DoubleDot as i32,
    /// `LEFTBRACKET_TOKEN` (`a[b]`)
    LeftBracket = TokenKind::LeftBracket as i32,
    /// `LEFTPAREN_TOKEN` (compared against, never set by asc)
    LeftParen = TokenKind::LeftParen as i32,
    /// `EMPTY_TOKEN` (bare name / synthetic)
    Empty = TokenKind::Empty as i32,
}

impl SelMode {
    /// The token class this mode stands for.
    pub fn token(self) -> TokenKind {
        match self {
            SelMode::Dot => TokenKind::Dot,
            SelMode::DoubleDot => TokenKind::DoubleDot,
            SelMode::LeftBracket => TokenKind::LeftBracket,
            SelMode::LeftParen => TokenKind::LeftParen,
            SelMode::Empty => TokenKind::Empty,
        }
    }
}

bitflags! {
    /// `SelectorNode.flags` (the mode bits are [`Selector::mode`]).
    #[derive(Copy, Clone, PartialEq, Eq, Hash, Debug, Default)]
    pub struct SelFlags: u8 {
        /// `RVALUE_Flag`
        const RVALUE = 1;
        /// `ATTR_Flag`
        const ATTR = 2;
        /// `SUPER_Flag`
        const SUPER = 4;
        /// `VOID_RESULT_Flag`
        const VOID_RESULT = 8;
        /// `THIS_Flag`
        const THIS = 16;
    }
}

/// `abstract class SelectorNode`, embedded as `sel` in every selector payload.
///
/// `skip` is [`super::NodeFlags::SKIP`].
#[derive(Copy, Clone, Debug)]
pub struct Selector {
    // java-field: SelectorNode.base -> base
    pub base: Option<ObjId>,
    // java-field: SelectorNode.flags -> flags + mode
    pub flags: SelFlags,
    pub mode: SelMode,
    // java-field: SelectorNode.ref -> r#ref
    pub r#ref: Option<RefId>,
    // java-field: SelectorNode.expr -> expr
    /// `None` for `InvokeNode`, which never sets it.
    pub expr: Option<NodeId>,
    // java-field: SelectorNode.is_package -> is_package
    pub is_package: bool,
}
children!(Selector => expr);

impl Selector {
    /// `new SelectorNode()` state with `expr` set: mode `DOT_TOKEN`, no flags.
    pub fn new(expr: Option<NodeId>) -> Self {
        Selector {
            base: None,
            flags: SelFlags::empty(),
            mode: SelMode::Dot,
            r#ref: None,
            expr,
            is_package: false,
        }
    }
}

/// `GetExpressionNode` (no fields of its own).
#[derive(Copy, Clone, Debug)]
pub struct GetExpression {
    pub sel: Selector,
}
children!(GetExpression => sel);

/// `SetExpressionNode`.
#[derive(Clone, Debug)]
pub struct SetExpression {
    pub sel: Selector,
    // java-field: SetExpressionNode.args -> args
    pub args: Option<NodeId>,
    // java-field: SetExpressionNode.value_type -> value_type
    pub value_type: Option<TypeInfoId>,
    // java-field: SetExpressionNode.is_constinit -> is_constinit
    pub is_constinit: bool,
    // java-field: SetExpressionNode.is_initializer -> is_initializer
    pub is_initializer: bool,
    // java-field: SetExpressionNode.gen_bits -> gen_bits
    /// The def number `FlowGraphEmitter.NewDef` returned (Java: a `BitSet`
    /// with that single bit; `None` is `null`, also when `MAX_DEF_BITS` was
    /// exceeded).
    pub gen_bits: Option<u32>,
    // java-field: SetExpressionNode.void_result -> void_result
    pub void_result: bool,
}
children!(SetExpression => sel, args);

/// `CallExpressionNode` (`f(args)` and, with `is_new`, `new f(args)`).
#[derive(Copy, Clone, Debug)]
pub struct CallExpression {
    pub sel: Selector,
    // java-field: CallExpressionNode.args -> args
    pub args: Option<NodeId>,
    // java-field: CallExpressionNode.is_new -> is_new
    pub is_new: bool,
    // java-field: CallExpressionNode.void_result -> void_result
    pub void_result: bool,
}
children!(CallExpression => sel, args);

/// `InvokeNode`: a call of an internal method by name (`[[NextName]]`, …).
#[derive(Copy, Clone, Debug)]
pub struct Invoke {
    pub sel: Selector,
    // java-field: InvokeNode.name -> name
    pub name: Atom,
    // java-field: InvokeNode.args -> args
    pub args: Option<NodeId>,
    // java-field: InvokeNode.index -> index
    pub index: i32,
}
children!(Invoke => sel, args);

/// `DeleteExpressionNode`.
#[derive(Copy, Clone, Debug)]
pub struct DeleteExpression {
    pub sel: Selector,
    // java-field: DeleteExpressionNode.op -> op
    pub op: TokenKind,
    // java-field: DeleteExpressionNode.slot -> slot
    pub slot: Option<SlotId>,
    // java-field: DeleteExpressionNode.void_result -> void_result
    pub void_result: bool,
}
children!(DeleteExpression => sel);

/// `IncrementNode` (`++`/`--`, prefix or postfix).
#[derive(Copy, Clone, Debug)]
pub struct Increment {
    pub sel: Selector,
    // java-field: IncrementNode.op -> op
    pub op: TokenKind,
    // java-field: IncrementNode.isPostfix -> is_postfix
    pub is_postfix: bool,
    // java-field: IncrementNode.slot -> slot
    pub slot: Option<SlotId>,
    // java-field: IncrementNode.numberUsage -> number_usage
    pub number_usage: Option<NumberUsageId>,
    // java-field: IncrementNode.void_result -> void_result
    pub void_result: bool,
}
children!(Increment => sel);

/// `ApplyTypeExprNode` (`expr.<typeArgs>`).
#[derive(Copy, Clone, Debug)]
pub struct ApplyTypeExpr {
    pub sel: Selector,
    // java-field: ApplyTypeExprNode.typeArgs -> type_args
    pub type_args: Option<NodeId>,
}
children!(ApplyTypeExpr => sel, type_args);

/// `ArgumentListNode`.
#[derive(Clone, Debug)]
pub struct ArgumentList {
    // java-field: ArgumentListNode.items -> items
    /// Java allows `null` items.
    pub items: Vec<Option<NodeId>>,
    // java-field: ArgumentListNode.expected_types -> expected_types
    /// `addType` creates the list on first use; `None` is Java `null`.
    pub expected_types: Option<Vec<Option<TypeInfoId>>>,
    // java-field: ArgumentListNode.decl_styles -> decl_styles
    /// `addDeclStyle` creates the list on first use (`(byte)style`).
    pub decl_styles: Option<Vec<u8>>,
    // java-field: ArgumentListNode.is_bracket_selector -> is_bracket_selector
    pub is_bracket_selector: bool,
}
children!(ArgumentList => items);

// ---------------------------------------------------------------------------
// Operators

/// `UnaryExpressionNode`.
#[derive(Copy, Clone, Debug)]
pub struct UnaryExpression {
    // java-field: UnaryExpressionNode.expr -> expr
    pub expr: NodeId,
    // java-field: UnaryExpressionNode.op -> op
    pub op: TokenKind,
    // java-field: UnaryExpressionNode.ref -> r#ref
    pub r#ref: Option<RefId>,
    // java-field: UnaryExpressionNode.slot -> slot
    pub slot: Option<SlotId>,
    // java-field: UnaryExpressionNode.numberUsage -> number_usage
    pub number_usage: Option<NumberUsageId>,
    // java-field: UnaryExpressionNode.void_result -> void_result
    pub void_result: bool,
}
children!(UnaryExpression => expr);

/// `BinaryExpressionNode`.
#[derive(Copy, Clone, Debug)]
pub struct BinaryExpression {
    // java-field: BinaryExpressionNode.lhs -> lhs
    pub lhs: NodeId,
    // java-field: BinaryExpressionNode.rhs -> rhs
    pub rhs: NodeId,
    // java-field: BinaryExpressionNode.op -> op
    pub op: TokenKind,
    // java-field: BinaryExpressionNode.slot -> slot
    pub slot: Option<SlotId>,
    // java-field: BinaryExpressionNode.lhstype -> lhstype
    pub lhstype: Option<TypeInfoId>,
    // java-field: BinaryExpressionNode.rhstype -> rhstype
    pub rhstype: Option<TypeInfoId>,
    // java-field: BinaryExpressionNode.numberUsage -> number_usage
    pub number_usage: Option<NumberUsageId>,
    // java-field: BinaryExpressionNode.void_result -> void_result
    pub void_result: bool,
}
children!(BinaryExpression => lhs, rhs);

/// `ConditionalExpressionNode` (`c ? a : b`).
#[derive(Copy, Clone, Debug)]
pub struct ConditionalExpression {
    // java-field: ConditionalExpressionNode.condition -> condition
    pub condition: NodeId,
    // java-field: ConditionalExpressionNode.thenexpr -> thenexpr
    pub thenexpr: NodeId,
    // java-field: ConditionalExpressionNode.elseexpr -> elseexpr
    pub elseexpr: NodeId,
    // java-field: ConditionalExpressionNode.thenvalue -> thenvalue
    pub thenvalue: Option<Value>,
    // java-field: ConditionalExpressionNode.elsevalue -> elsevalue
    pub elsevalue: Option<Value>,
}
children!(ConditionalExpression => condition, thenexpr, elseexpr);

/// `ParenExpressionNode`.
#[derive(Copy, Clone, Debug)]
pub struct ParenExpression {
    // java-field: ParenExpressionNode.expr -> expr
    pub expr: Option<NodeId>,
}
children!(ParenExpression => expr);

/// `ParenListExpressionNode`.
#[derive(Copy, Clone, Debug)]
pub struct ParenListExpression {
    // java-field: ParenListExpressionNode.expr -> expr
    pub expr: Option<NodeId>,
}
children!(ParenListExpression => expr);

/// `RestExpressionNode` (`...expr`).
#[derive(Copy, Clone, Debug)]
pub struct RestExpression {
    // java-field: RestExpressionNode.expr -> expr
    pub expr: Option<NodeId>,
}
children!(RestExpression => expr);

/// `DefaultXMLNamespaceNode` (`default xml namespace = expr`).
#[derive(Copy, Clone, Debug)]
pub struct DefaultXmlNamespace {
    // java-field: DefaultXMLNamespaceNode.expr -> expr
    pub expr: Option<NodeId>,
    // java-field: DefaultXMLNamespaceNode.ref -> r#ref
    pub r#ref: Option<RefId>,
}
children!(DefaultXmlNamespace => expr);

// ---------------------------------------------------------------------------
// Literals

/// `LiteralArrayNode`.
#[derive(Copy, Clone, Debug)]
pub struct LiteralArray {
    // java-field: LiteralArrayNode.elementlist -> elementlist
    pub elementlist: Option<NodeId>,
    // java-field: LiteralArrayNode.value -> value
    pub value: Option<Value>,
    // java-field: LiteralArrayNode.void_result -> void_result
    pub void_result: bool,
}
children!(LiteralArray => elementlist);

/// `LiteralBooleanNode`.
#[derive(Copy, Clone, Debug)]
pub struct LiteralBoolean {
    // java-field: LiteralBooleanNode.value -> value
    pub value: bool,
    // java-field: LiteralBooleanNode.void_result -> void_result
    pub void_result: bool,
}
children!(LiteralBoolean =>);

/// `LiteralFieldNode` (`name: value` in an object literal).
#[derive(Copy, Clone, Debug)]
pub struct LiteralField {
    // java-field: LiteralFieldNode.name -> name
    pub name: Option<NodeId>,
    // java-field: LiteralFieldNode.value -> value
    pub value: Option<NodeId>,
    // java-field: LiteralFieldNode.ref -> r#ref
    pub r#ref: Option<RefId>,
}
children!(LiteralField => name, value);

/// `LiteralNullNode`.
#[derive(Copy, Clone, Debug, Default)]
pub struct LiteralNull {
    // java-field: LiteralNullNode.void_result -> void_result
    pub void_result: bool,
}
children!(LiteralNull =>);

/// `LiteralNumberNode`.
#[derive(Copy, Clone, Debug)]
pub struct LiteralNumber {
    // java-field: LiteralNumberNode.type -> r#type
    /// The `TypeValue` chosen by ConstantEvaluator.
    pub r#type: Option<ObjId>,
    // java-field: LiteralNumberNode.value -> value
    /// The literal text (interned).
    pub value: Atom,
    // java-field: LiteralNumberNode.numericValue -> numeric_value
    pub numeric_value: Option<NumberConstant>,
    // java-field: LiteralNumberNode.numberUsage -> number_usage
    pub number_usage: Option<NumberUsageId>,
    // java-field: LiteralNumberNode.void_result -> void_result
    pub void_result: bool,
}
children!(LiteralNumber =>);

/// `LiteralObjectNode`.
#[derive(Copy, Clone, Debug)]
pub struct LiteralObject {
    // java-field: LiteralObjectNode.fieldlist -> fieldlist
    pub fieldlist: Option<NodeId>,
    // java-field: LiteralObjectNode.void_result -> void_result
    pub void_result: bool,
}
children!(LiteralObject => fieldlist);

/// `LiteralRegExpNode`.
#[derive(Copy, Clone, Debug)]
pub struct LiteralRegExp {
    // java-field: LiteralRegExpNode.value -> value
    pub value: Atom,
    // java-field: LiteralRegExpNode.void_result -> void_result
    pub void_result: bool,
}
children!(LiteralRegExp =>);

/// `LiteralStringNode.delimiterType`. Discriminants are the Java constants.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug, Default)]
#[repr(u8)]
pub enum Delimiter {
    /// `OTHER_DELIMITER`
    #[default]
    Other = 0,
    /// `DOUBLE_QUOTE_DELIMITER`
    DoubleQuote = 1,
    /// `SINGLE_QUOTE_DELIMITER`
    SingleQuote = 2,
}

/// `LiteralStringNode`.
#[derive(Copy, Clone, Debug)]
pub struct LiteralString {
    // java-field: LiteralStringNode.value -> value
    /// WTF-8: `\uD800` escapes survive until encoding (DESIGN.md §2.2).
    pub value: Atom,
    // java-field: LiteralStringNode.delimiterType -> delimiter
    pub delimiter: Delimiter,
    // java-field: LiteralStringNode.void_result -> void_result
    pub void_result: bool,
}
children!(LiteralString =>);

/// `LiteralVectorNode` (`new <T>[…]`).
#[derive(Copy, Clone, Debug)]
pub struct LiteralVector {
    // java-field: LiteralVectorNode.elementlist -> elementlist
    pub elementlist: Option<NodeId>,
    // java-field: LiteralVectorNode.type -> r#type
    pub r#type: Option<NodeId>,
    // java-field: LiteralVectorNode.void_result -> void_result
    pub void_result: bool,
    // java-field: LiteralVectorNode.value -> value
    pub value: Option<Value>,
}
children!(LiteralVector => r#type, elementlist);

/// `LiteralXMLNode`.
#[derive(Copy, Clone, Debug)]
pub struct LiteralXml {
    // java-field: LiteralXMLNode.list -> list
    pub list: Option<NodeId>,
    // java-field: LiteralXMLNode.is_xmllist -> is_xmllist
    pub is_xmllist: bool,
    // java-field: LiteralXMLNode.void_result -> void_result
    pub void_result: bool,
}
children!(LiteralXml => list);
