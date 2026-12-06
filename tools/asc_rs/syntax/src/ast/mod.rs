// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! The arena AST (DESIGN.md §2.3). Frozen interface, owned by WP0b: changes
//! go through the integrator (DESIGN.md §4).
//!
//! # Model
//!
//! - One [`Ast`] per session holds every node of every file in an append-only
//!   arena addressed by [`NodeId`]. After FlowAnalyzer the Java AST is a DAG
//!   (DESIGN.md §0.1); ids make the sharing explicit and safe.
//! - [`Node`] carries the `Node.java` fields (position, flags, block) plus the
//!   file, and a [`NodeKind`]: **one variant per concrete `*Node.java`**,
//!   named after the Java class without `Node` (`IfStatementNode` →
//!   `NodeKind::IfStatement`). [`NodeTag`] is the `Copy` discriminant.
//! - Java abstract bases and superclasses become payload structs embedded in
//!   the subclass payload: `DefinitionNode` → [`DefCommon`] (field `def`),
//!   `SelectorNode` → [`Selector`] (field `sel`), `IdentifierNode` →
//!   [`Identifier`] (field `ident`), and so on. Subclasses that add no field
//!   share the payload type (`InterfaceDefinitionNode` →
//!   `NodeKind::InterfaceDefinition(Box<ClassDefinition>)`).
//! - Typed accessors live in [`kinds`]: `ast.if_statement(id)`,
//!   `ast.if_statement_mut(id)`, `ast.try_if_statement(id)`. Accessors named
//!   after a Java superclass accept every subclass, as a Java cast would:
//!   `ast.selector(id)` works on `GetExpression`, `CallExpression`, …; the
//!   panicking accessors are the Java `ClassCastException` (an ICE).
//! - Every Java instance field of every `*Node.java` has a home, recorded by a
//!   `// java-field: Class.field -> rust` comment that
//!   `scripts/gen_ast_fields.py check` verifies.
//!
//! # Field typing rules
//!
//! - `Node` field → `Option<NodeId>` (Java `null` is allowed almost
//!   everywhere); `NodeId` only where Java can never store `null` (the
//!   constructor dereferences it, or every factory path supplies it).
//! - `String` → [`Atom`] (asc interns almost all node strings; the interner
//!   keeps lone surrogates).
//! - `ObjectValue`/`TypeValue` → [`ObjId`], `ReferenceValue` → [`RefId`],
//!   `Slot` → [`SlotId`], `TypeInfo` → [`TypeInfoId`], `Block` → [`BlockId`],
//!   `MetaData` → [`MetaId`], `Value` → [`Value`].
//! - `int` holding a token class → [`TokenKind`]; other `int`s stay `i32`.
//! - `Context cx` → [`Node::file`] (the context the node was created in), or a
//!   `FileId` field where Java stores a different context.
//! - **Shared mutable collections.** Java passes keep pointers to some node
//!   collections on their own stacks and mutate them through either path
//!   (`usednamespaces_sets.push_back(node.used_namespaces)`,
//!   `node.fexprs = fexprs_sets.back()`, `fa_unresolved_sets.push_back(…)`).
//!   Those fields are handles into side arenas of the [`Ast`]
//!   ([`NsListId`], [`NodeListId`], [`RefSetId`]) or of the semantic model
//!   ([`NumberUsageId`], [`MultinamesId`]), so the aliasing is kept exactly.
//!   Where Java allocates the collection in the field initializer, the field
//!   is a plain handle allocated with the node; where Java starts with
//!   `null`, it is an `Option`.

use std::ops::{Index, IndexMut};

use bitflags::bitflags;
use indexmap::IndexSet;

use crate::idx::{BlockId, FileId, IndexVec, NodeId, ObjId, RefId};

pub mod def;
pub mod directive;
pub mod expr;
pub mod factory;
pub mod kinds;
pub mod query;
pub mod stmt;
pub mod synthetic;

pub use crate::idx::{Atom, MetaId, SlotId, TypeInfoId};
pub use crate::token::TokenKind;
pub use def::*;
pub use directive::*;
pub use expr::*;
pub use factory::NodeFactory;
pub use kinds::{ChildIds, Children, EvalOverload, NodeKind, NodeTag, Payload};
pub use stmt::*;
pub use synthetic::*;

asc_abc::define_id! {
    /// A shared `Namespaces` list ([`Ast::ns_lists`]).
    pub NsListId;
    /// A shared `ObjectList<…Node>` ([`Ast::node_lists`]).
    pub NodeListId;
    /// A shared `Set<ReferenceValue>` ([`Ast::ref_sets`]).
    pub RefSetId;
    /// A `NumberUsage` object, owned by the semantic model. Java shares one
    /// object between the FlowAnalyzer `number_usage_stack` and the nodes, and
    /// `use` pragmas mutate it after nodes captured it, so nodes keep a handle.
    pub NumberUsageId;
    /// A `Multinames` object, owned by the semantic model (shared with the
    /// FlowAnalyzer `importednames_sets`).
    pub MultinamesId;
}

/// Java `abstract class Value` as stored on nodes: an `ObjectValue` or a
/// `ReferenceValue`.
///
/// This is the canonical definition; `asc_sema::value` re-exports it (the AST
/// crate sits below sema in the crate DAG).
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum Value {
    Obj(ObjId),
    Ref(RefId),
}

impl Value {
    /// `val instanceof ObjectValue ? (ObjectValue) val : null`.
    pub fn as_obj(self) -> Option<ObjId> {
        match self {
            Value::Obj(o) => Some(o),
            Value::Ref(_) => None,
        }
    }

    /// `val instanceof ReferenceValue ? (ReferenceValue) val : null`.
    pub fn as_ref(self) -> Option<RefId> {
        match self {
            Value::Ref(r) => Some(r),
            Value::Obj(_) => None,
        }
    }

    /// `Value.isReference()`.
    pub fn is_reference(self) -> bool {
        matches!(self, Value::Ref(_))
    }
}

/// Java `NumberConstant` and its subclasses (`LiteralNumberNode.numericValue`).
///
/// The canonical definition; `asc_sema::numeric` re-exports it and owns the
/// conversion methods. Decimal is unsupported (DESIGN.md §1 non-goals).
#[derive(Copy, Clone, PartialEq, Debug)]
pub enum NumberConstant {
    /// `IntNumberConstant(int)`
    Int(i32),
    /// `UintNumberConstant(long)`: Java stores the uint in a `long`.
    Uint(i64),
    /// `DoubleNumberConstant(double)`
    Double(f64),
    /// `DecimalNumberConstant`: never produced (decimal is reported as
    /// unsupported).
    Decimal,
}

bitflags! {
    /// The flag bits of `Node.flags` (the position bits are [`Node::pos`]),
    /// plus the `skip` booleans of the Lint-only `skipNode` API.
    #[derive(Copy, Clone, PartialEq, Eq, Hash, Debug, Default)]
    pub struct NodeFlags: u8 {
        /// `Node.IS_ANY_FLAG` (IdentifierNode `*`).
        const IS_ANY = 1;
        /// `Node.IS_ATTR_FLAG` (IdentifierNode `@x`).
        const IS_ATTR = 2;
        // java-field: DefinitionNode.skip -> Node.flags SKIP
        // java-field: SelectorNode.skip -> Node.flags SKIP
        // java-field: ExpressionStatementNode.skip -> Node.flags SKIP
        // java-field: TryStatementNode.skip -> Node.flags SKIP
        /// `skip` of DefinitionNode, SelectorNode, ExpressionStatementNode
        /// and TryStatementNode (`skipNode(boolean)`; only LintEvaluator
        /// reads it).
        const SKIP = 4;
    }
}

/// `Node.POSITION_MASK >> POSITION_SHIFT`: Java keeps the position in 26 bits
/// of `flags`.
pub const POSITION_MAX: u32 = 0xFFFFFFC >> 2;

/// One AST node: the `Node.java` fields plus the concrete node.
#[derive(Clone, Debug)]
pub struct Node {
    // java-field: Node.flags -> Node.pos + Node.flags
    /// `Node.getPosition()`: UTF-16 offset in the file. `0` means synthetic or
    /// unknown (`setIsSynthetic`, negative positions); see
    /// [`query::set_position`].
    pub pos: u32,
    /// The file (Java `Context`) the node was created in.
    pub file: FileId,
    pub flags: NodeFlags,
    // java-field: Node.block -> Node.block
    /// `Node.block`, set by FlowAnalyzer.
    pub block: Option<BlockId>,
    pub kind: NodeKind,
}

impl Node {
    /// The `Copy` discriminant: match on it without holding a borrow.
    #[inline]
    pub fn tag(&self) -> NodeTag {
        self.kind.tag()
    }
}

/// The session's AST arena plus the side arenas for shared collections and
/// the NodeFactory state (Java `ContextStatics.nodeFactory`, one per session).
#[derive(Debug, Default)]
pub struct Ast {
    nodes: IndexVec<NodeId, Node>,
    /// Shared `Namespaces` lists ([`NsListId`]).
    pub ns_lists: IndexVec<NsListId, Vec<ObjId>>,
    /// Shared node lists ([`NodeListId`]).
    pub node_lists: IndexVec<NodeListId, Vec<NodeId>>,
    /// Shared `Set<ReferenceValue>`s ([`RefSetId`]). Java uses identity-hashed
    /// `HashSet`s; ours iterate in insertion order (NONDET-IN-JAVA).
    pub ref_sets: IndexVec<RefSetId, IndexSet<RefId>>,
    /// The `NodeFactory` state.
    pub nf: NodeFactory,
}

impl Ast {
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends a node. `pos` goes through [`query::set_position`] semantics
    /// (negative → 0, 26-bit truncation).
    pub fn alloc(&mut self, file: FileId, pos: i32, kind: NodeKind) -> NodeId {
        self.nodes.push(Node {
            pos: query::java_position(pos),
            file,
            flags: NodeFlags::empty(),
            block: None,
            kind,
        })
    }

    /// Number of nodes allocated so far.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// The node, or `None` for an id from another arena.
    pub fn try_node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id)
    }

    /// Every node with its id, in allocation order.
    pub fn iter_enumerated(&self) -> impl DoubleEndedIterator<Item = (NodeId, &Node)> {
        self.nodes.iter_enumerated()
    }

    /// Allocates a shared `Namespaces` list (Java `new Namespaces()`).
    pub fn new_ns_list(&mut self) -> NsListId {
        self.ns_lists.push(Vec::new())
    }

    /// Allocates a shared node list (Java `new ObjectList<…Node>()`).
    pub fn new_node_list(&mut self) -> NodeListId {
        self.node_lists.push(Vec::new())
    }

    /// Allocates a shared `Set<ReferenceValue>` (Java `new HashSet<>()`).
    pub fn new_ref_set(&mut self) -> RefSetId {
        self.ref_sets.push(IndexSet::new())
    }
}

impl Index<NodeId> for Ast {
    type Output = Node;

    #[inline]
    fn index(&self, id: NodeId) -> &Node {
        &self.nodes[id]
    }
}

impl IndexMut<NodeId> for Ast {
    #[inline]
    fn index_mut(&mut self, id: NodeId) -> &mut Node {
        &mut self.nodes[id]
    }
}

#[cfg(test)]
mod tests;
