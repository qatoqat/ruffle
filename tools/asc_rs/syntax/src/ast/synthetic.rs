// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Payloads of the synthetic nodes that only desugarings and passes create
//! (DESIGN.md §3 `ast::synthetic`): registers, coercions, boxing.
//!
//! Every Java field is listed with a `// java-field:` comment (checked by
//! `scripts/gen_ast_fields.py check`).

use super::kinds::children;
use crate::idx::{NodeId, ObjId, TypeInfoId};

/// `BoxNode`.
#[derive(Copy, Clone, Debug)]
pub struct BoxExpr {
    // java-field: BoxNode.expr -> expr
    pub expr: NodeId,
    // java-field: BoxNode.actual -> actual
    /// The `TypeValue` of the boxed value.
    pub actual: Option<ObjId>,
    // java-field: BoxNode.void_result -> void_result
    pub void_result: bool,
}
children!(BoxExpr => expr);

/// `CoerceNode` (inserted by `Context.coerce`).
#[derive(Copy, Clone, Debug)]
pub struct Coerce {
    // java-field: CoerceNode.expr -> expr
    pub expr: NodeId,
    // java-field: CoerceNode.actual -> actual
    pub actual: Option<TypeInfoId>,
    // java-field: CoerceNode.expected -> expected
    pub expected: Option<TypeInfoId>,
    // java-field: CoerceNode.void_result -> void_result
    pub void_result: bool,
    // java-field: CoerceNode.is_explicit -> is_explicit
    pub is_explicit: bool,
}
children!(Coerce => expr);

/// `HasNextNode` (the `for in` desugaring).
#[derive(Copy, Clone, Debug)]
pub struct HasNext {
    // java-field: HasNextNode.objectRegister -> object_register
    pub object_register: NodeId,
    // java-field: HasNextNode.indexRegister -> index_register
    pub index_register: NodeId,
}
children!(HasNext => object_register, index_register);

/// `LoadRegisterNode`.
#[derive(Copy, Clone, Debug)]
pub struct LoadRegister {
    // java-field: LoadRegisterNode.reg -> reg
    /// A `RegisterNode`, often shared with other load/store nodes.
    pub reg: NodeId,
    // java-field: LoadRegisterNode.type -> r#type
    /// A `TypeValue`.
    pub r#type: Option<ObjId>,
    // java-field: LoadRegisterNode.void_result -> void_result
    pub void_result: bool,
}
children!(LoadRegister => reg);

/// `StoreRegisterNode`.
#[derive(Copy, Clone, Debug)]
pub struct StoreRegister {
    // java-field: StoreRegisterNode.reg -> reg
    pub reg: NodeId,
    // java-field: StoreRegisterNode.expr -> expr
    pub expr: NodeId,
    // java-field: StoreRegisterNode.type -> r#type
    /// A `TypeValue`.
    pub r#type: Option<ObjId>,
    // java-field: StoreRegisterNode.void_result -> void_result
    pub void_result: bool,
}
children!(StoreRegister => reg, expr);

/// `RegisterNode` (a temp register; `index` is assigned by FlowAnalyzer).
#[derive(Copy, Clone, Debug)]
pub struct Register {
    // java-field: RegisterNode.index -> index
    /// `-1` until allocated.
    pub index: i32,
    // java-field: RegisterNode.type -> r#type
    pub r#type: Option<ObjId>,
    // java-field: RegisterNode.void_result -> void_result
    pub void_result: bool,
}
children!(Register =>);

impl Default for Register {
    /// `new RegisterNode()`: index `-1`.
    fn default() -> Self {
        Register {
            index: -1,
            r#type: None,
            void_result: false,
        }
    }
}

/// `ToObjectNode`.
#[derive(Copy, Clone, Debug)]
pub struct ToObject {
    // java-field: ToObjectNode.expr -> expr
    pub expr: NodeId,
}
children!(ToObject => expr);
