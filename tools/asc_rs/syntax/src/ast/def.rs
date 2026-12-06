// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Definition node payloads (DESIGN.md §3 `ast::def`): classes, functions,
//! variables, namespaces, packages, attributes.
//!
//! Every Java field is listed with a `// java-field:` comment (checked by
//! `scripts/gen_ast_fields.py check`). Java `Context cx` fields are
//! [`super::Node::file`]: the factory stores the context it was given there.

use bitflags::bitflags;

use super::kinds::children;
use super::{MultinamesId, NodeListId, NsListId};
use crate::idx::{Atom, BlockId, NodeId, ObjId, RefId, TypeInfoId};
use crate::token::TokenKind;

/// `abstract class DefinitionNode`, embedded as `def` in every definition
/// payload. `skip` is [`super::NodeFlags::SKIP`].
#[derive(Copy, Clone, Debug, Default)]
pub struct DefCommon {
    // java-field: DefinitionNode.attrs -> attrs
    pub attrs: Option<NodeId>,
    // java-field: DefinitionNode.metaData -> meta_data
    /// A `StatementListNode` of the `MetaDataNode`s attached by
    /// `addMetaDataNode`; the same nodes also sit in the enclosing statement
    /// list, so this is not a child.
    pub meta_data: Option<NodeId>,
    // java-field: DefinitionNode.pkgdef -> pkgdef
    /// The enclosing `PackageDefinitionNode` (a back pointer).
    pub pkgdef: Option<NodeId>,
}
children!(DefCommon => attrs);

// ---------------------------------------------------------------------------
// Classes and interfaces

/// `ClassDefinitionNode.state`. Discriminants are the Java constants.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug, Default)]
#[repr(i32)]
pub enum ClassState {
    /// `ClassDefinitionNode.INIT`
    #[default]
    Init = 0,
    /// `ClassDefinitionNode.INHERIT`
    Inherit = 1,
    /// `ClassDefinitionNode.MAIN`
    Main = 2,
}

/// `ClassDefinitionNode`; also the payload of `InterfaceDefinitionNode`,
/// `BinaryClassDefNode` and `BinaryInterfaceDefinitionNode`, which add no
/// fields (the [`super::NodeTag`] tells them apart).
#[derive(Clone, Debug)]
pub struct ClassDefinition {
    pub def: DefCommon,
    // java-field: ClassDefinitionNode.name -> name
    pub name: NodeId,
    // java-field: ClassDefinitionNode.statements -> statements
    pub statements: Option<NodeId>,
    // java-field: ClassDefinitionNode.baseclass -> baseclass
    pub baseclass: Option<NodeId>,
    // java-field: ClassDefinitionNode.baseref -> baseref
    pub baseref: Option<RefId>,
    // java-field: ClassDefinitionNode.interfaces -> interfaces
    pub interfaces: Option<NodeId>,
    // java-field: ClassDefinitionNode.ref -> r#ref
    pub r#ref: Option<RefId>,
    // java-field: ClassDefinitionNode.fexprs -> fexprs
    pub fexprs: Option<NodeListId>,
    // java-field: ClassDefinitionNode.clsdefs -> clsdefs
    pub clsdefs: Option<NodeListId>,
    // java-field: ClassDefinitionNode.instanceinits -> instanceinits
    pub instanceinits: Option<NodeListId>,
    // java-field: ClassDefinitionNode.staticfexprs -> staticfexprs
    pub staticfexprs: Option<NodeListId>,
    // java-field: ClassDefinitionNode.var_count -> var_count
    pub var_count: i32,
    // java-field: ClassDefinitionNode.temp_count -> temp_count
    pub temp_count: i32,
    // java-field: ClassDefinitionNode.cframe -> cframe
    /// The class `TypeValue`.
    pub cframe: Option<ObjId>,
    // java-field: ClassDefinitionNode.iframe -> iframe
    pub iframe: Option<ObjId>,
    // java-field: ClassDefinitionNode.is_dynamic -> is_dynamic
    /// Unused by asc (the builder flag decides).
    pub is_dynamic: i32,
    // java-field: ClassDefinitionNode.cx -> Node.file
    // java-field: ClassDefinitionNode.debug_name -> debug_name
    pub debug_name: Option<Atom>,
    // java-field: ClassDefinitionNode.package_name -> package_name
    pub package_name: Atom,
    // java-field: ClassDefinitionNode.owns_cframe -> owns_cframe
    pub owns_cframe: bool,
    // java-field: ClassDefinitionNode.needs_init -> needs_init
    pub needs_init: bool,
    // java-field: ClassDefinitionNode.deferred_subclasses -> deferred_subclasses
    pub deferred_subclasses: Option<NodeListId>,
    // java-field: ClassDefinitionNode.init -> init
    pub init: Option<NodeId>,
    // java-field: ClassDefinitionNode.needs_prototype_ns -> needs_prototype_ns
    pub needs_prototype_ns: bool,
    // java-field: ClassDefinitionNode.version -> version
    /// API version, `-1` when unversioned.
    pub version: i32,
    // java-field: ClassDefinitionNode.imported_names -> imported_names
    /// Java allocates it with the node; the semantic model allocates it on
    /// first use.
    pub imported_names: Option<MultinamesId>,
    // java-field: ClassDefinitionNode.used_namespaces -> used_namespaces
    pub used_namespaces: NsListId,
    // java-field: ClassDefinitionNode.used_def_namespaces -> used_def_namespaces
    pub used_def_namespaces: NsListId,
    // java-field: ClassDefinitionNode.private_namespace -> private_namespace
    pub private_namespace: Option<ObjId>,
    // java-field: ClassDefinitionNode.default_namespace -> default_namespace
    pub default_namespace: Option<ObjId>,
    // java-field: ClassDefinitionNode.public_namespace -> public_namespace
    pub public_namespace: Option<ObjId>,
    // java-field: ClassDefinitionNode.protected_namespace -> protected_namespace
    pub protected_namespace: Option<ObjId>,
    // java-field: ClassDefinitionNode.static_protected_namespace -> static_protected_namespace
    pub static_protected_namespace: Option<ObjId>,
    // java-field: ClassDefinitionNode.is_default_nullable -> is_default_nullable
    pub is_default_nullable: bool,
    // java-field: ClassDefinitionNode.state -> state
    pub state: ClassState,
    // java-field: ClassDefinitionNode.namespaces -> namespaces
    pub namespaces: NsListId,
}
children!(ClassDefinition => def, name, baseclass, interfaces, statements);

/// `ClassNameNode` (parser intermediate for `pkg.Name`).
#[derive(Copy, Clone, Debug)]
pub struct ClassName {
    // java-field: ClassNameNode.pkgname -> pkgname
    pub pkgname: Option<NodeId>,
    // java-field: ClassNameNode.ident -> ident
    pub ident: Option<NodeId>,
    // java-field: ClassNameNode.non_nullable -> non_nullable
    pub non_nullable: bool,
}
children!(ClassName => pkgname, ident);

/// `InheritanceNode` (`extends B implements I, J`).
#[derive(Copy, Clone, Debug)]
pub struct Inheritance {
    // java-field: InheritanceNode.baseclass -> baseclass
    pub baseclass: Option<NodeId>,
    // java-field: InheritanceNode.interfaces -> interfaces
    pub interfaces: Option<NodeId>,
}
children!(Inheritance => baseclass, interfaces);

// ---------------------------------------------------------------------------
// Functions

/// `FunctionDefinitionNode`; also the payload of
/// `BinaryFunctionDefinitionNode` (no extra fields).
#[derive(Copy, Clone, Debug)]
pub struct FunctionDefinition {
    pub def: DefCommon,
    // java-field: FunctionDefinitionNode.name -> name
    pub name: NodeId,
    // java-field: FunctionDefinitionNode.fexpr -> fexpr
    pub fexpr: NodeId,
    // java-field: FunctionDefinitionNode.fixedCount -> fixed_count
    pub fixed_count: i32,
    // java-field: FunctionDefinitionNode.fun -> fun
    pub fun: Option<ObjId>,
    // java-field: FunctionDefinitionNode.ref -> r#ref
    pub r#ref: Option<RefId>,
    // java-field: FunctionDefinitionNode.cx -> Node.file
    // java-field: FunctionDefinitionNode.init -> init
    pub init: Option<NodeId>,
    // java-field: FunctionDefinitionNode.needs_init -> needs_init
    pub needs_init: bool,
    // java-field: FunctionDefinitionNode.is_prototype -> is_prototype
    pub is_prototype: bool,
    // java-field: FunctionDefinitionNode.version -> version
    /// API version, `-1` when unversioned.
    pub version: i32,
}
children!(FunctionDefinition => def, name, fexpr);

bitflags! {
    /// `FunctionCommonNode.flags`.
    #[derive(Copy, Clone, PartialEq, Eq, Hash, Debug, Default)]
    pub struct FunFlags: u8 {
        /// `USER_DEFINED_BODY_Flag` (`isUserDefinedBody`)
        const USER_DEFINED_BODY = 1;
        /// `IS_FUNDEF_Flag` (`isFunctionDefinition`)
        const IS_FUNDEF = 2;
        /// `WITH_USED_Flag` (`isWithUsed`)
        const WITH_USED = 4;
        /// `IS_NATIVE_Flag` (`isNative`)
        const IS_NATIVE = 8;
        /// `EXCEPTIONS_USED_Flag` (`isExceptionsUsed`)
        const EXCEPTIONS_USED = 16;
        /// `NAMED_INNER_Flag` (`isNamedInnerFunc`)
        const NAMED_INNER = 32;
    }
}

/// `FunctionCommonNode`: the part shared by function definitions and
/// function expressions. `cx` is [`super::Node::file`].
#[derive(Clone, Debug)]
pub struct FunctionCommon {
    // java-field: FunctionCommonNode.def -> def
    /// The `FunctionDefinitionNode` that owns this (a back pointer).
    pub def: Option<NodeId>,
    // java-field: FunctionCommonNode.identifier -> identifier
    pub identifier: NodeId,
    // java-field: FunctionCommonNode.signature -> signature
    pub signature: Option<NodeId>,
    // java-field: FunctionCommonNode.body -> body
    pub body: Option<NodeId>,
    // java-field: FunctionCommonNode.internal_name -> internal_name
    pub internal_name: Atom,
    // java-field: FunctionCommonNode.cx -> Node.file
    // java-field: FunctionCommonNode.kind -> kind
    /// `GET_TOKEN`, `SET_TOKEN` or `EMPTY_TOKEN`.
    pub kind: TokenKind,
    // java-field: FunctionCommonNode.use_stmts -> use_stmts
    /// The `use` statements in effect (an alias of statements elsewhere).
    pub use_stmts: Option<NodeId>,
    // java-field: FunctionCommonNode.default_dxns -> default_dxns
    pub default_dxns: Option<NodeId>,
    // java-field: FunctionCommonNode.flags -> fn_flags
    pub fn_flags: FunFlags,
    // java-field: FunctionCommonNode.void_result -> void_result
    pub void_result: bool,
    /// The annotations written by the passes.
    pub sem: FunctionSem,
}
children!(FunctionCommon => identifier, signature, body);

/// The pass-written fields of `FunctionCommonNode` (DESIGN.md §2.3).
#[derive(Clone, Debug)]
pub struct FunctionSem {
    // java-field: FunctionCommonNode.fixedCount -> sem.fixed_count
    pub fixed_count: i32,
    // java-field: FunctionCommonNode.fun -> sem.fun
    pub fun: Option<ObjId>,
    // java-field: FunctionCommonNode.ref -> sem.r#ref
    pub r#ref: Option<RefId>,
    // java-field: FunctionCommonNode.fexprs -> sem.fexprs
    pub fexprs: Option<NodeListId>,
    // java-field: FunctionCommonNode.var_count -> sem.var_count
    pub var_count: i32,
    // java-field: FunctionCommonNode.temp_count -> sem.temp_count
    pub temp_count: i32,
    // java-field: FunctionCommonNode.blocks -> sem.blocks
    pub blocks: Option<Vec<BlockId>>,
    // java-field: FunctionCommonNode.with_depth -> sem.with_depth
    /// `-1` until FlowAnalyzer sets it.
    pub with_depth: i32,
    // java-field: FunctionCommonNode.scope_chain -> sem.scope_chain
    pub scope_chain: Option<Vec<ObjId>>,
    // java-field: FunctionCommonNode.debug_name -> sem.debug_name
    /// Java initializes it to `""`.
    pub debug_name: Atom,
    // java-field: FunctionCommonNode.needsArguments -> sem.needs_arguments
    /// `METHOD_Arguments`/`METHOD_Needrest` bits, or 0.
    pub needs_arguments: i32,
    // java-field: FunctionCommonNode.namespace_ids -> sem.namespace_ids
    pub namespace_ids: Option<Vec<Atom>>,
    // java-field: FunctionCommonNode.imported_names -> sem.imported_names
    pub imported_names: Option<MultinamesId>,
    // java-field: FunctionCommonNode.used_namespaces -> sem.used_namespaces
    pub used_namespaces: Option<NsListId>,
    // java-field: FunctionCommonNode.private_namespace -> sem.private_namespace
    pub private_namespace: Option<ObjId>,
    // java-field: FunctionCommonNode.default_namespace -> sem.default_namespace
    pub default_namespace: Option<ObjId>,
    // java-field: FunctionCommonNode.public_namespace -> sem.public_namespace
    pub public_namespace: Option<ObjId>,
}

impl Default for FunctionSem {
    /// The state `new FunctionCommonNode(...)` leaves the fields in.
    fn default() -> Self {
        FunctionSem {
            fixed_count: 0,
            fun: None,
            r#ref: None,
            fexprs: None,
            var_count: 0,
            temp_count: 0,
            blocks: None,
            with_depth: -1,
            scope_chain: None,
            debug_name: Atom::EMPTY,
            needs_arguments: 0,
            namespace_ids: None,
            imported_names: None,
            used_namespaces: None,
            private_namespace: None,
            default_namespace: None,
            public_namespace: None,
        }
    }
}

/// `FunctionNameNode` (`get`/`set`/plain name of a function definition).
#[derive(Copy, Clone, Debug)]
pub struct FunctionName {
    // java-field: FunctionNameNode.identifier -> identifier
    pub identifier: Option<NodeId>,
    // java-field: FunctionNameNode.kind -> kind
    /// `GET_TOKEN`, `SET_TOKEN` or `EMPTY_TOKEN`.
    pub kind: TokenKind,
}
children!(FunctionName => identifier);

/// `FunctionSignatureNode`.
#[derive(Copy, Clone, Debug)]
pub struct FunctionSignature {
    // java-field: FunctionSignatureNode.parameter -> parameter
    pub parameter: Option<NodeId>,
    // java-field: FunctionSignatureNode.result -> result
    pub result: Option<NodeId>,
    // java-field: FunctionSignatureNode.type -> r#type
    pub r#type: Option<TypeInfoId>,
    // java-field: FunctionSignatureNode.typeref -> typeref
    pub typeref: Option<RefId>,
    // java-field: FunctionSignatureNode.inits -> inits
    /// Constructor initializer list (`constructorSignature`).
    pub inits: Option<NodeId>,
    // java-field: FunctionSignatureNode.no_anno -> no_anno
    pub no_anno: bool,
    // java-field: FunctionSignatureNode.void_anno -> void_anno
    pub void_anno: bool,
}
children!(FunctionSignature => parameter, result, inits);

/// `ParameterListNode`.
#[derive(Clone, Debug)]
pub struct ParameterList {
    // java-field: ParameterListNode.items -> items
    pub items: Vec<NodeId>,
    // java-field: ParameterListNode.types -> types
    pub types: Vec<Option<TypeInfoId>>,
    // java-field: ParameterListNode.decl_styles -> decl_styles
    pub decl_styles: Vec<u8>,
    // java-field: ParameterListNode.count -> count
    /// Cache of `size()`; `-1` until computed.
    pub count: i32,
}
children!(ParameterList => items);

/// `ParameterNode` (also the base of `RestParameterNode`).
#[derive(Copy, Clone, Debug)]
pub struct Parameter {
    // java-field: ParameterNode.kind -> kind
    /// `VAR_TOKEN` or `CONST_TOKEN`.
    pub kind: TokenKind,
    // java-field: ParameterNode.identifier -> identifier
    pub identifier: Option<NodeId>,
    // java-field: ParameterNode.type -> r#type
    pub r#type: Option<NodeId>,
    // java-field: ParameterNode.init -> init
    pub init: Option<NodeId>,
    // java-field: ParameterNode.ref -> r#ref
    pub r#ref: Option<RefId>,
    // java-field: ParameterNode.typeref -> typeref
    pub typeref: Option<RefId>,
    // java-field: ParameterNode.attrs -> attrs
    pub attrs: Option<NodeId>,
    // java-field: ParameterNode.no_anno -> no_anno
    pub no_anno: bool,
}
children!(Parameter => identifier, r#type, init);

/// `RestParameterNode extends ParameterNode` (`...rest`). The constructor
/// copies the wrapped parameter's fields into `param`.
#[derive(Copy, Clone, Debug)]
pub struct RestParameter {
    pub param: Parameter,
    // java-field: RestParameterNode.parameter -> parameter
    /// The wrapped `ParameterNode` (its fields are copied into `param`).
    pub parameter: NodeId,
}
children!(RestParameter => param);

// ---------------------------------------------------------------------------
// Variables

/// `VariableDefinitionNode` (`var`/`const` with one or more bindings).
/// Its `cx` is never set inside asc (`setContext` is only called by
/// external tools), so it is not stored.
#[derive(Copy, Clone, Debug)]
pub struct VariableDefinition {
    pub def: DefCommon,
    // java-field: VariableDefinitionNode.kind -> kind
    /// `VAR_TOKEN` or `CONST_TOKEN`.
    pub kind: TokenKind,
    // java-field: VariableDefinitionNode.list -> list
    /// A `ListNode` of `VariableBindingNode`s.
    pub list: NodeId,
    // java-field: VariableDefinitionNode.cx -> (dropped: always null in asc; Node.file is the context)
}
children!(VariableDefinition => def, list);

/// `VariableBindingNode` (`name:Type = init`).
#[derive(Copy, Clone, Debug)]
pub struct VariableBinding {
    // java-field: VariableBindingNode.variable -> variable
    /// A `TypedIdentifierNode`.
    pub variable: NodeId,
    // java-field: VariableBindingNode.initializer -> initializer
    pub initializer: Option<NodeId>,
    // java-field: VariableBindingNode.ref -> r#ref
    pub r#ref: Option<RefId>,
    // java-field: VariableBindingNode.typeref -> typeref
    pub typeref: Option<RefId>,
    // java-field: VariableBindingNode.attrs -> attrs
    pub attrs: Option<NodeId>,
    // java-field: VariableBindingNode.debug_name -> debug_name
    pub debug_name: Option<Atom>,
    // java-field: VariableBindingNode.kind -> kind
    pub kind: TokenKind,
    /// `PACKAGE_FLAG` in `Node.flags` (`inPackage()`): the binding was
    /// created with a non-null `pkgdef`.
    pub in_package: bool,
}
children!(VariableBinding => variable, initializer);

/// `UntypedVariableBindingNode`.
#[derive(Copy, Clone, Debug)]
pub struct UntypedVariableBinding {
    // java-field: UntypedVariableBindingNode.identifier -> identifier
    pub identifier: Option<NodeId>,
    // java-field: UntypedVariableBindingNode.initializer -> initializer
    pub initializer: Option<NodeId>,
    // java-field: UntypedVariableBindingNode.ref -> r#ref
    pub r#ref: Option<RefId>,
}
children!(UntypedVariableBinding => identifier, initializer);

/// `TypedIdentifierNode` (`name:Type`).
#[derive(Copy, Clone, Debug)]
pub struct TypedIdentifier {
    // java-field: TypedIdentifierNode.identifier -> identifier
    /// An identifier node. `VariableDefinitionNode.initializerStatement`
    /// replaces it with a `QualifiedIdentifierNode` that is also used by the
    /// init statement (DESIGN.md §0.1).
    pub identifier: NodeId,
    // java-field: TypedIdentifierNode.type -> r#type
    pub r#type: Option<NodeId>,
    // java-field: TypedIdentifierNode.no_anno -> no_anno
    pub no_anno: bool,
}
children!(TypedIdentifier => identifier, r#type);

// ---------------------------------------------------------------------------
// Namespaces and packages

/// `NamespaceDefinitionNode`; also the payload of
/// `ConfigNamespaceDefinitionNode` (no extra fields).
#[derive(Copy, Clone, Debug)]
pub struct NamespaceDefinition {
    pub def: DefCommon,
    // java-field: NamespaceDefinitionNode.name -> name
    pub name: NodeId,
    // java-field: NamespaceDefinitionNode.value -> value
    pub value: Option<NodeId>,
    // java-field: NamespaceDefinitionNode.ref -> r#ref
    pub r#ref: Option<RefId>,
    // java-field: NamespaceDefinitionNode.debug_name -> debug_name
    pub debug_name: Option<Atom>,
    // java-field: NamespaceDefinitionNode.qualifiedname -> qualifiedname
    /// The `QName` as (namespace object, name).
    pub qualifiedname: Option<(ObjId, Atom)>,
    // java-field: NamespaceDefinitionNode.needs_init -> needs_init
    pub needs_init: bool,
    // java-field: NamespaceDefinitionNode.gen_bits -> gen_bits
    /// The def number from `FlowGraphEmitter.NewDef` (see
    /// [`super::SetExpression::gen_bits`]).
    pub gen_bits: Option<u32>,
}
children!(NamespaceDefinition => def, name, value);

/// `PackageDefinitionNode`. `cx` is [`super::Node::file`].
#[derive(Clone, Debug)]
pub struct PackageDefinition {
    pub def: DefCommon,
    // java-field: PackageDefinitionNode.ref -> r#ref
    pub r#ref: Option<RefId>,
    // java-field: PackageDefinitionNode.name -> name
    pub name: Option<NodeId>,
    // java-field: PackageDefinitionNode.statements -> statements
    pub statements: Option<NodeId>,
    // java-field: PackageDefinitionNode.fexprs -> fexprs
    pub fexprs: NodeListId,
    // java-field: PackageDefinitionNode.clsdefs -> clsdefs
    pub clsdefs: NodeListId,
    // java-field: PackageDefinitionNode.defaultNamespace -> default_namespace
    pub default_namespace: Option<ObjId>,
    // java-field: PackageDefinitionNode.publicNamespace -> public_namespace
    pub public_namespace: Option<ObjId>,
    // java-field: PackageDefinitionNode.internalNamespace -> internal_namespace
    pub internal_namespace: Option<ObjId>,
    // java-field: PackageDefinitionNode.used_namespaces -> used_namespaces
    pub used_namespaces: NsListId,
    // java-field: PackageDefinitionNode.used_def_namespaces -> used_def_namespaces
    pub used_def_namespaces: NsListId,
    // java-field: PackageDefinitionNode.imported_names -> imported_names
    /// Java allocates it with the node; the semantic model allocates it on
    /// first use.
    pub imported_names: Option<MultinamesId>,
    // java-field: PackageDefinitionNode.var_count -> var_count
    pub var_count: i32,
    // java-field: PackageDefinitionNode.temp_count -> temp_count
    pub temp_count: i32,
    // java-field: PackageDefinitionNode.cx -> Node.file
    // java-field: PackageDefinitionNode.package_retrieved -> package_retrieved
    pub package_retrieved: bool,
    // java-field: PackageDefinitionNode.in_this_pkg -> in_this_pkg
    pub in_this_pkg: bool,
}
children!(PackageDefinition => def, name);

/// `PackageIdentifiersNode` (`a.b.c`).
#[derive(Clone, Debug)]
pub struct PackageIdentifiers {
    // java-field: PackageIdentifiersNode.list -> list
    pub list: Vec<NodeId>,
    // java-field: PackageIdentifiersNode.pkg_part -> pkg_part
    /// Cache filled by `toIdentifierString`.
    pub pkg_part: Option<Atom>,
    // java-field: PackageIdentifiersNode.def_part -> def_part
    /// Cache filled by `toIdentifierString`.
    pub def_part: Option<Atom>,
    /// `IS_DEFINITION_FLAG` in `Node.flags` (`isDefinition()`).
    pub is_definition: bool,
}
children!(PackageIdentifiers => list);

/// `PackageNameNode` (either a URL string or package identifiers).
#[derive(Copy, Clone, Debug)]
pub struct PackageName {
    // java-field: PackageNameNode.url -> url
    pub url: Option<NodeId>,
    // java-field: PackageNameNode.id -> id
    pub id: Option<NodeId>,
}
children!(PackageName => url, id);

// ---------------------------------------------------------------------------
// Attributes

/// `AttributeListNode`.
#[derive(Clone, Debug)]
pub struct AttributeList {
    // java-field: AttributeListNode.items -> items
    pub items: Vec<NodeId>,
    // java-field: AttributeListNode.hasIntrinsic -> has_intrinsic
    pub has_intrinsic: bool,
    // java-field: AttributeListNode.hasStatic -> has_static
    pub has_static: bool,
    // java-field: AttributeListNode.hasFinal -> has_final
    pub has_final: bool,
    // java-field: AttributeListNode.hasVirtual -> has_virtual
    pub has_virtual: bool,
    // java-field: AttributeListNode.hasOverride -> has_override
    pub has_override: bool,
    // java-field: AttributeListNode.hasDynamic -> has_dynamic
    pub has_dynamic: bool,
    // java-field: AttributeListNode.hasNative -> has_native
    pub has_native: bool,
    // java-field: AttributeListNode.hasPrivate -> has_private
    pub has_private: bool,
    // java-field: AttributeListNode.hasProtected -> has_protected
    pub has_protected: bool,
    // java-field: AttributeListNode.hasPublic -> has_public
    pub has_public: bool,
    // java-field: AttributeListNode.hasInternal -> has_internal
    pub has_internal: bool,
    // java-field: AttributeListNode.hasConst -> has_const
    pub has_const: bool,
    // java-field: AttributeListNode.hasFalse -> has_false
    pub has_false: bool,
    // java-field: AttributeListNode.hasPrototype -> has_prototype
    pub has_prototype: bool,
    // java-field: AttributeListNode.compileDefinition -> compile_definition
    /// `true` unless a `CONFIG::x` attribute is false.
    pub compile_definition: bool,
    // java-field: AttributeListNode.namespaces -> namespaces
    pub namespaces: Vec<ObjId>,
    // java-field: AttributeListNode.namespace_ids -> namespace_ids
    pub namespace_ids: Vec<Atom>,
    // java-field: AttributeListNode.userNamespace -> user_namespace
    pub user_namespace: Option<ObjId>,
}
children!(AttributeList => items);

impl AttributeList {
    /// `new AttributeListNode(item, pos)` field state (the item list holds
    /// `item`; every `has*` is false; `compileDefinition` is true).
    pub fn new(item: NodeId) -> Self {
        AttributeList {
            items: vec![item],
            has_intrinsic: false,
            has_static: false,
            has_final: false,
            has_virtual: false,
            has_override: false,
            has_dynamic: false,
            has_native: false,
            has_private: false,
            has_protected: false,
            has_public: false,
            has_internal: false,
            has_const: false,
            has_false: false,
            has_prototype: false,
            compile_definition: true,
            namespaces: Vec::new(),
            namespace_ids: Vec::new(),
            user_namespace: None,
        }
    }
}
