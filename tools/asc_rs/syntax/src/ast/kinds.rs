// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! `ast_kinds!`: the one list of node kinds (DESIGN.md §2.3).
//!
//! From one table this file generates [`NodeKind`] (one variant per concrete
//! `*Node.java`), the `Copy` discriminant [`NodeTag`], `tag()`,
//! [`NodeTag::java_class`], the [`Children`] walk, and the typed accessors
//! [`Ast::get`]/[`Ast::get_mut`]/[`Ast::try_get`]/[`Ast::try_get_mut`].
//!
//! # Typed accessors
//!
//! Every payload type implements [`Payload`], which lists the node kinds
//! that a Java cast to that class accepts. Superclass payloads accept their
//! subclasses through the embedded field, exactly like a Java cast:
//!
//! ```
//! # use asc_syntax::ast::*;
//! # use asc_syntax::idx::{Atom, FileId, Idx};
//! let mut ast = Ast::new();
//! let file = FileId::from_index(0);
//! let ident = Identifier { name: Atom::EMPTY, r#ref: None, auth_orig_type_token: None };
//! let q = ast.alloc(file, 3, NodeKind::QualifiedIdentifier(QualifiedIdentifier {
//!     ident, qualifier: None, is_config_name: false,
//! }));
//! assert_eq!(ast.get::<Identifier>(q).name, Atom::EMPTY);   // (IdentifierNode) q
//! assert!(ast.try_get::<Selector>(q).is_none());              // q instanceof SelectorNode
//! let QualifiedIdentifier { qualifier, .. } = *ast.get(q);    // type inferred from the pattern
//! assert!(qualifier.is_none());
//! ```
//!
//! `get`/`get_mut` panic on a kind mismatch: that is a Java
//! `ClassCastException`, an internal compiler error (DESIGN.md §2.3).

use smallvec::SmallVec;

use super::*;
use crate::idx::NodeId;

/// The children of a node, as returned by [`Ast::children`].
pub type ChildIds = SmallVec<[NodeId; 4]>;

/// The syntax children of a payload.
///
/// `children` are the owned syntax edges, in Java field-declaration order
/// (which is also the order the trivial Java evaluators visit them in).
/// Back pointers (`pkgdef`, `def`), aliases (`metaData`, `use_stmts`,
/// `pkg_node`) and pass-built lists (`fexprs`, `clsdefs`, …) are not
/// children. A pass whose Java arm visits a different set or order ports the
/// arm instead of using this walk.
pub trait Children {
    fn push_children(&self, out: &mut ChildIds);
}

impl Children for NodeId {
    fn push_children(&self, out: &mut ChildIds) {
        out.push(*self);
    }
}

impl<T: Children> Children for Option<T> {
    fn push_children(&self, out: &mut ChildIds) {
        if let Some(x) = self {
            x.push_children(out);
        }
    }
}

impl<T: Children> Children for Vec<T> {
    fn push_children(&self, out: &mut ChildIds) {
        for x in self {
            x.push_children(out);
        }
    }
}

impl<T: Children + ?Sized> Children for Box<T> {
    fn push_children(&self, out: &mut ChildIds) {
        (**self).push_children(out);
    }
}

/// `children!(Payload => field, field, …)` implements [`Children`] by
/// visiting the listed fields in order.
macro_rules! children {
    ($t:ty => $($f:ident),* $(,)?) => {
        impl $crate::ast::kinds::Children for $t {
            #[allow(unused_variables)]
            fn push_children(&self, out: &mut $crate::ast::kinds::ChildIds) {
                $( $crate::ast::kinds::Children::push_children(&self.$f, out); )*
            }
        }
    };
}
pub(crate) use children;

/// How Java's `node.evaluate(cx, evaluator)` dispatches this node kind, for
/// the pass dispatch tables (DESIGN.md §2.9, NAMING.md R2).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum EvalOverload {
    /// `evaluator.evaluate(cx, (ThisClass) this)`: the pass has its own arm.
    Own,
    /// The class inherits `evaluate` or has no `Evaluator` overload of its
    /// own, so Java calls the overload of this superclass.
    As(NodeTag),
    /// Java calls `evaluate(Context, Node)` (no specific overload exists).
    Generic,
    /// `Node.evaluate` returns `null` without calling the evaluator.
    Skip,
}

macro_rules! ast_kinds {
    ($( $(#[$m:meta])* $v:ident($p:ty) = $java:literal, )*) => {
        /// The concrete node: one variant per concrete `*Node.java`.
        #[derive(Clone, Debug)]
        pub enum NodeKind {
            $( $(#[$m])* #[doc = concat!("`", $java, "`")] $v($p), )*
        }

        /// The `Copy` discriminant of [`NodeKind`].
        #[derive(Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
        pub enum NodeTag {
            $( #[doc = concat!("`", $java, "`")] $v, )*
        }

        impl NodeKind {
            #[inline]
            pub fn tag(&self) -> NodeTag {
                match self {
                    $( NodeKind::$v(_) => NodeTag::$v, )*
                }
            }
        }

        impl Children for NodeKind {
            fn push_children(&self, out: &mut ChildIds) {
                match self {
                    $( NodeKind::$v(p) => p.push_children(out), )*
                }
            }
        }

        impl NodeTag {
            /// Every tag, in declaration (alphabetical Java class) order.
            pub const ALL: &'static [NodeTag] = &[ $( NodeTag::$v, )* ];

            /// The Java class name (`"IfStatementNode"`).
            pub fn java_class(self) -> &'static str {
                match self {
                    $( NodeTag::$v => $java, )*
                }
            }
        }
    };
}

ast_kinds! {
    ApplyTypeExpr(ApplyTypeExpr) = "ApplyTypeExprNode",
    ArgumentList(Box<ArgumentList>) = "ArgumentListNode",
    AttributeList(Box<AttributeList>) = "AttributeListNode",
    BinaryClassDef(Box<ClassDefinition>) = "BinaryClassDefNode",
    BinaryExpression(BinaryExpression) = "BinaryExpressionNode",
    BinaryFunctionDefinition(Box<FunctionDefinition>) = "BinaryFunctionDefinitionNode",
    BinaryInterfaceDefinition(Box<ClassDefinition>) = "BinaryInterfaceDefinitionNode",
    BinaryProgram(Box<BinaryProgram>) = "BinaryProgramNode",
    Block(BlockStmt) = "BlockNode",
    Box(BoxExpr) = "BoxNode",
    BreakStatement(BreakStatement) = "BreakStatementNode",
    CallExpression(CallExpression) = "CallExpressionNode",
    CaseLabel(CaseLabel) = "CaseLabelNode",
    CatchClause(CatchClause) = "CatchClauseNode",
    ClassDefinition(Box<ClassDefinition>) = "ClassDefinitionNode",
    ClassName(ClassName) = "ClassNameNode",
    Coerce(Coerce) = "CoerceNode",
    Comment(Comment) = "CommentNode",
    ConditionalExpression(ConditionalExpression) = "ConditionalExpressionNode",
    ConfigNamespaceDefinition(Box<NamespaceDefinition>) = "ConfigNamespaceDefinitionNode",
    ContinueStatement(ContinueStatement) = "ContinueStatementNode",
    DefaultXmlNamespace(DefaultXmlNamespace) = "DefaultXMLNamespaceNode",
    DeleteExpression(DeleteExpression) = "DeleteExpressionNode",
    DoStatement(DoStatement) = "DoStatementNode",
    DocComment(DocComment) = "DocCommentNode",
    EmptyElement(EmptyElement) = "EmptyElementNode",
    EmptyStatement(EmptyStatement) = "EmptyStatementNode",
    Error(ParseError) = "ErrorNode",
    ExpressionStatement(ExpressionStatement) = "ExpressionStatementNode",
    FinallyClause(FinallyClause) = "FinallyClauseNode",
    ForStatement(ForStatement) = "ForStatementNode",
    FunctionCommon(Box<FunctionCommon>) = "FunctionCommonNode",
    FunctionDefinition(Box<FunctionDefinition>) = "FunctionDefinitionNode",
    FunctionName(FunctionName) = "FunctionNameNode",
    FunctionSignature(FunctionSignature) = "FunctionSignatureNode",
    GetExpression(GetExpression) = "GetExpressionNode",
    HasNext(HasNext) = "HasNextNode",
    Identifier(Identifier) = "IdentifierNode",
    IdentifierError(IdentifierError) = "IdentifierErrorNode",
    IfStatement(IfStatement) = "IfStatementNode",
    Import(Import) = "ImportNode",
    ImportDirective(ImportDirective) = "ImportDirectiveNode",
    IncludeDirective(IncludeDirective) = "IncludeDirectiveNode",
    Increment(Increment) = "IncrementNode",
    Inheritance(Inheritance) = "InheritanceNode",
    InterfaceDefinition(Box<ClassDefinition>) = "InterfaceDefinitionNode",
    Invoke(Invoke) = "InvokeNode",
    LabeledStatement(LabeledStatement) = "LabeledStatementNode",
    List(Box<List>) = "ListNode",
    ListError(Box<ListError>) = "ListErrorNode",
    LiteralArray(LiteralArray) = "LiteralArrayNode",
    LiteralBoolean(LiteralBoolean) = "LiteralBooleanNode",
    LiteralField(LiteralField) = "LiteralFieldNode",
    LiteralNull(LiteralNull) = "LiteralNullNode",
    LiteralNumber(LiteralNumber) = "LiteralNumberNode",
    LiteralObject(LiteralObject) = "LiteralObjectNode",
    LiteralRegExp(LiteralRegExp) = "LiteralRegExpNode",
    LiteralString(LiteralString) = "LiteralStringNode",
    LiteralVector(LiteralVector) = "LiteralVectorNode",
    LiteralXml(LiteralXml) = "LiteralXMLNode",
    LoadRegister(LoadRegister) = "LoadRegisterNode",
    MemberExpression(MemberExpression) = "MemberExpressionNode",
    MetaData(MetaData) = "MetaDataNode",
    NamespaceDefinition(Box<NamespaceDefinition>) = "NamespaceDefinitionNode",
    PackageDefinition(Box<PackageDefinition>) = "PackageDefinitionNode",
    PackageIdentifiers(Box<PackageIdentifiers>) = "PackageIdentifiersNode",
    PackageName(PackageName) = "PackageNameNode",
    Parameter(Parameter) = "ParameterNode",
    ParameterList(Box<ParameterList>) = "ParameterListNode",
    ParenExpression(ParenExpression) = "ParenExpressionNode",
    ParenListExpression(ParenListExpression) = "ParenListExpressionNode",
    Pragma(Pragma) = "PragmaNode",
    PragmaExpression(PragmaExpression) = "PragmaExpressionNode",
    Program(Box<Program>) = "ProgramNode",
    QualifiedExpression(Box<QualifiedExpression>) = "QualifiedExpressionNode",
    QualifiedIdentifier(QualifiedIdentifier) = "QualifiedIdentifierNode",
    Register(Register) = "RegisterNode",
    RestExpression(RestExpression) = "RestExpressionNode",
    RestParameter(RestParameter) = "RestParameterNode",
    ReturnStatement(ReturnStatement) = "ReturnStatementNode",
    SetExpression(SetExpression) = "SetExpressionNode",
    StatementList(Box<StatementList>) = "StatementListNode",
    StoreRegister(StoreRegister) = "StoreRegisterNode",
    SuperExpression(SuperExpression) = "SuperExpressionNode",
    SuperStatement(SuperStatement) = "SuperStatementNode",
    SwitchStatement(SwitchStatement) = "SwitchStatementNode",
    ThisExpression(ThisExpression) = "ThisExpressionNode",
    ThrowStatement(ThrowStatement) = "ThrowStatementNode",
    ToObject(ToObject) = "ToObjectNode",
    TryStatement(TryStatement) = "TryStatementNode",
    TypeExpression(TypeExpression) = "TypeExpressionNode",
    TypeIdentifier(TypeIdentifier) = "TypeIdentifierNode",
    TypedIdentifier(TypedIdentifier) = "TypedIdentifierNode",
    UnaryExpression(UnaryExpression) = "UnaryExpressionNode",
    UntypedVariableBinding(UntypedVariableBinding) = "UntypedVariableBindingNode",
    UseDirective(UseDirective) = "UseDirectiveNode",
    UseNumeric(UseNumeric) = "UseNumericNode",
    UsePragma(UsePragma) = "UsePragmaNode",
    UsePrecision(UsePrecision) = "UsePrecisionNode",
    UseRounding(UseRounding) = "UseRoundingNode",
    VariableBinding(VariableBinding) = "VariableBindingNode",
    VariableDefinition(VariableDefinition) = "VariableDefinitionNode",
    WhileStatement(WhileStatement) = "WhileStatementNode",
    WithStatement(WithStatement) = "WithStatementNode",
}

impl NodeTag {
    /// Which `Evaluator.evaluate` overload Java reaches for this node kind
    /// (checked against `Evaluator.java` and every `*Node.evaluate`).
    pub fn eval_overload(self) -> EvalOverload {
        match self {
            // No `evaluate` of their own: IdentifierNode's / ListNode's.
            NodeTag::IdentifierError => EvalOverload::As(NodeTag::Identifier),
            NodeTag::ListError => EvalOverload::As(NodeTag::List),
            // `evaluator.evaluate(cx, this)` with no exact overload: Java picks
            // the most specific one, `evaluate(Context, IdentifierNode)`.
            NodeTag::TypeIdentifier => EvalOverload::As(NodeTag::Identifier),
            // Only `evaluate(Context, Node)` matches.
            NodeTag::Block | NodeTag::UsePragma => EvalOverload::Generic,
            // `CommentNode` inherits `Node.evaluate`; `EmptyStatementNode`
            // overrides it to return null.
            NodeTag::Comment | NodeTag::EmptyStatement => EvalOverload::Skip,
            _ => EvalOverload::Own,
        }
    }
}

// ---------------------------------------------------------------------------
// Typed accessors

/// A payload type and the node kinds whose Java class can be cast to it.
pub trait Payload: Sized + 'static {
    /// The Java class a successful cast stands for.
    const JAVA_CLASS: &'static str;
    fn from_kind(kind: &NodeKind) -> Option<&Self>;
    fn from_kind_mut(kind: &mut NodeKind) -> Option<&mut Self>;
}

/// `payload!(Type = "JavaClass" { Variant, Variant.field.field, … })`.
macro_rules! payload {
    (@ref $p:ident) => { $p };
    (@ref $p:ident $(. $f:ident)+) => { &$p $(. $f)+ };
    (@mut $p:ident) => { $p };
    (@mut $p:ident $(. $f:ident)+) => { &mut $p $(. $f)+ };
    ($( $t:ty = $java:literal { $( $v:ident $(. $f:ident)* ),+ $(,)? } )*) => { $(
        impl Payload for $t {
            const JAVA_CLASS: &'static str = $java;

            #[allow(clippy::needless_borrow)]
            fn from_kind(kind: &NodeKind) -> Option<&Self> {
                match kind {
                    $( NodeKind::$v(p) => {
                        let r: &$t = payload!(@ref p $(. $f)*);
                        Some(r)
                    } )+
                    #[allow(unreachable_patterns)]
                    _ => None,
                }
            }

            fn from_kind_mut(kind: &mut NodeKind) -> Option<&mut Self> {
                match kind {
                    $( NodeKind::$v(p) => {
                        let r: &mut $t = payload!(@mut p $(. $f)*);
                        Some(r)
                    } )+
                    #[allow(unreachable_patterns)]
                    _ => None,
                }
            }
        }
    )* };
}

payload! {
    // Java superclasses: a cast accepts every subclass.
    Identifier = "IdentifierNode" {
        Identifier, IdentifierError.ident, QualifiedIdentifier.ident,
        QualifiedExpression.qual.ident, TypeIdentifier.ident,
    }
    QualifiedIdentifier = "QualifiedIdentifierNode" {
        QualifiedIdentifier, QualifiedExpression.qual,
    }
    Selector = "SelectorNode" {
        ApplyTypeExpr.sel, CallExpression.sel, DeleteExpression.sel, GetExpression.sel,
        Increment.sel, Invoke.sel, SetExpression.sel,
    }
    DefCommon = "DefinitionNode" {
        BinaryClassDef.def, BinaryFunctionDefinition.def, BinaryInterfaceDefinition.def,
        ClassDefinition.def, ConfigNamespaceDefinition.def, FunctionDefinition.def,
        ImportDirective.def, IncludeDirective.def, InterfaceDefinition.def,
        NamespaceDefinition.def, PackageDefinition.def, UseDirective.def,
        VariableDefinition.def,
    }
    ClassDefinition = "ClassDefinitionNode" {
        ClassDefinition, InterfaceDefinition, BinaryClassDef, BinaryInterfaceDefinition,
    }
    FunctionDefinition = "FunctionDefinitionNode" {
        FunctionDefinition, BinaryFunctionDefinition,
    }
    NamespaceDefinition = "NamespaceDefinitionNode" {
        NamespaceDefinition, ConfigNamespaceDefinition,
    }
    Program = "ProgramNode" { Program, BinaryProgram.program }
    List = "ListNode" { List, ListError.list }
    Parameter = "ParameterNode" { Parameter, RestParameter.param }
    UsePragma = "UsePragmaNode" {
        UsePragma, UseNumeric.pragma, UsePrecision.pragma, UseRounding.pragma,
    }
    MetaData = "MetaDataNode" { MetaData, DocComment.meta }

    // Classes without subclasses.
    ApplyTypeExpr = "ApplyTypeExprNode" { ApplyTypeExpr }
    ArgumentList = "ArgumentListNode" { ArgumentList }
    AttributeList = "AttributeListNode" { AttributeList }
    BinaryExpression = "BinaryExpressionNode" { BinaryExpression }
    BinaryProgram = "BinaryProgramNode" { BinaryProgram }
    BlockStmt = "BlockNode" { Block }
    BoxExpr = "BoxNode" { Box }
    BreakStatement = "BreakStatementNode" { BreakStatement }
    CallExpression = "CallExpressionNode" { CallExpression }
    CaseLabel = "CaseLabelNode" { CaseLabel }
    CatchClause = "CatchClauseNode" { CatchClause }
    ClassName = "ClassNameNode" { ClassName }
    Coerce = "CoerceNode" { Coerce }
    Comment = "CommentNode" { Comment }
    ConditionalExpression = "ConditionalExpressionNode" { ConditionalExpression }
    ContinueStatement = "ContinueStatementNode" { ContinueStatement }
    DefaultXmlNamespace = "DefaultXMLNamespaceNode" { DefaultXmlNamespace }
    DeleteExpression = "DeleteExpressionNode" { DeleteExpression }
    DoStatement = "DoStatementNode" { DoStatement }
    DocComment = "DocCommentNode" { DocComment }
    EmptyElement = "EmptyElementNode" { EmptyElement }
    EmptyStatement = "EmptyStatementNode" { EmptyStatement }
    ParseError = "ErrorNode" { Error }
    ExpressionStatement = "ExpressionStatementNode" { ExpressionStatement }
    FinallyClause = "FinallyClauseNode" { FinallyClause }
    ForStatement = "ForStatementNode" { ForStatement }
    FunctionCommon = "FunctionCommonNode" { FunctionCommon }
    FunctionName = "FunctionNameNode" { FunctionName }
    FunctionSignature = "FunctionSignatureNode" { FunctionSignature }
    GetExpression = "GetExpressionNode" { GetExpression }
    HasNext = "HasNextNode" { HasNext }
    IdentifierError = "IdentifierErrorNode" { IdentifierError }
    IfStatement = "IfStatementNode" { IfStatement }
    Import = "ImportNode" { Import }
    ImportDirective = "ImportDirectiveNode" { ImportDirective }
    IncludeDirective = "IncludeDirectiveNode" { IncludeDirective }
    Increment = "IncrementNode" { Increment }
    Inheritance = "InheritanceNode" { Inheritance }
    Invoke = "InvokeNode" { Invoke }
    LabeledStatement = "LabeledStatementNode" { LabeledStatement }
    ListError = "ListErrorNode" { ListError }
    LiteralArray = "LiteralArrayNode" { LiteralArray }
    LiteralBoolean = "LiteralBooleanNode" { LiteralBoolean }
    LiteralField = "LiteralFieldNode" { LiteralField }
    LiteralNull = "LiteralNullNode" { LiteralNull }
    LiteralNumber = "LiteralNumberNode" { LiteralNumber }
    LiteralObject = "LiteralObjectNode" { LiteralObject }
    LiteralRegExp = "LiteralRegExpNode" { LiteralRegExp }
    LiteralString = "LiteralStringNode" { LiteralString }
    LiteralVector = "LiteralVectorNode" { LiteralVector }
    LiteralXml = "LiteralXMLNode" { LiteralXml }
    LoadRegister = "LoadRegisterNode" { LoadRegister }
    MemberExpression = "MemberExpressionNode" { MemberExpression }
    PackageDefinition = "PackageDefinitionNode" { PackageDefinition }
    PackageIdentifiers = "PackageIdentifiersNode" { PackageIdentifiers }
    PackageName = "PackageNameNode" { PackageName }
    ParameterList = "ParameterListNode" { ParameterList }
    ParenExpression = "ParenExpressionNode" { ParenExpression }
    ParenListExpression = "ParenListExpressionNode" { ParenListExpression }
    Pragma = "PragmaNode" { Pragma }
    PragmaExpression = "PragmaExpressionNode" { PragmaExpression }
    QualifiedExpression = "QualifiedExpressionNode" { QualifiedExpression }
    Register = "RegisterNode" { Register }
    RestExpression = "RestExpressionNode" { RestExpression }
    RestParameter = "RestParameterNode" { RestParameter }
    ReturnStatement = "ReturnStatementNode" { ReturnStatement }
    SetExpression = "SetExpressionNode" { SetExpression }
    StatementList = "StatementListNode" { StatementList }
    StoreRegister = "StoreRegisterNode" { StoreRegister }
    SuperExpression = "SuperExpressionNode" { SuperExpression }
    SuperStatement = "SuperStatementNode" { SuperStatement }
    SwitchStatement = "SwitchStatementNode" { SwitchStatement }
    ThisExpression = "ThisExpressionNode" { ThisExpression }
    ThrowStatement = "ThrowStatementNode" { ThrowStatement }
    ToObject = "ToObjectNode" { ToObject }
    TryStatement = "TryStatementNode" { TryStatement }
    TypeExpression = "TypeExpressionNode" { TypeExpression }
    TypeIdentifier = "TypeIdentifierNode" { TypeIdentifier }
    TypedIdentifier = "TypedIdentifierNode" { TypedIdentifier }
    UnaryExpression = "UnaryExpressionNode" { UnaryExpression }
    UntypedVariableBinding = "UntypedVariableBindingNode" { UntypedVariableBinding }
    UseDirective = "UseDirectiveNode" { UseDirective }
    UseNumeric = "UseNumericNode" { UseNumeric }
    UsePrecision = "UsePrecisionNode" { UsePrecision }
    UseRounding = "UseRoundingNode" { UseRounding }
    VariableBinding = "VariableBindingNode" { VariableBinding }
    VariableDefinition = "VariableDefinitionNode" { VariableDefinition }
    WhileStatement = "WhileStatementNode" { WhileStatement }
    WithStatement = "WithStatementNode" { WithStatement }
}

#[cold]
#[track_caller]
fn cast_failed(target: &str, tag: NodeTag, id: NodeId) -> ! {
    panic!(
        "asc: internal error: ClassCastException: {} ({id:?}) cannot be cast to {target}",
        tag.java_class()
    )
}

impl Ast {
    /// `(T) node`: the payload, or an ICE panic on a kind mismatch.
    #[track_caller]
    pub fn get<T: Payload>(&self, id: NodeId) -> &T {
        let node = &self[id];
        match T::from_kind(&node.kind) {
            Some(p) => p,
            None => cast_failed(T::JAVA_CLASS, node.tag(), id),
        }
    }

    /// `(T) node` for writing.
    #[track_caller]
    pub fn get_mut<T: Payload>(&mut self, id: NodeId) -> &mut T {
        let tag = self[id].tag();
        match T::from_kind_mut(&mut self[id].kind) {
            Some(p) => p,
            None => cast_failed(T::JAVA_CLASS, tag, id),
        }
    }

    /// `node instanceof T ? (T) node : null`.
    pub fn try_get<T: Payload>(&self, id: NodeId) -> Option<&T> {
        T::from_kind(&self[id].kind)
    }

    /// `node instanceof T ? (T) node : null`, for writing.
    pub fn try_get_mut<T: Payload>(&mut self, id: NodeId) -> Option<&mut T> {
        T::from_kind_mut(&mut self[id].kind)
    }

    /// `node instanceof T`.
    pub fn is<T: Payload>(&self, id: NodeId) -> bool {
        self.try_get::<T>(id).is_some()
    }

    /// The node's tag (no borrow held afterwards).
    #[inline]
    pub fn tag(&self, id: NodeId) -> NodeTag {
        self[id].tag()
    }

    /// The syntax children of a node (see [`Children`]).
    pub fn children(&self, id: NodeId) -> ChildIds {
        let mut out = ChildIds::new();
        self[id].kind.push_children(&mut out);
        out
    }
}
