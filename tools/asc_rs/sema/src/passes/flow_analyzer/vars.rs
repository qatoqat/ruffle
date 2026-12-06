// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of FlowAnalyzer.java (vars)
//!
//! Owner: WP F3. The `evaluate` arms for `VariableDefinitionNode`, `VariableBindingNode`, `TypedIdentifierNode`, `UntypedVariableBindingNode`.
//! Each arm is a stub until ported; helper methods called only from
//! these arms are added here by the owner, in Java order.

use crate::Cx;
use crate::idx::NodeId;
use crate::passes::unported_arm;
use crate::value::Value;

use super::FlowAnalyzer;

impl FlowAnalyzer {
    // java: FlowAnalyzer.java:2995 evaluate(Context, VariableDefinitionNode)
    pub fn variable_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:2995 evaluate(Context, VariableDefinitionNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:3180 evaluate(Context, VariableBindingNode)
    pub fn variable_binding(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:3180 evaluate(Context, VariableBindingNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:6154 evaluate(Context, TypedIdentifierNode)
    pub fn typed_identifier(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:6154 evaluate(Context, TypedIdentifierNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:6160 evaluate(Context, UntypedVariableBindingNode)
    pub fn untyped_variable_binding(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:6160 evaluate(Context, UntypedVariableBindingNode)",
            id,
        )
    }
}
