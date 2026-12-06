// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of FlowAnalyzer.java (function)
//!
//! Owner: WP F4. The `evaluate` arms for `FunctionCommonNode`, `FunctionDefinitionNode`, `BinaryFunctionDefinitionNode`, `FunctionNameNode`, `FunctionSignatureNode`, `RestParameterNode`, `ParameterNode`, `ParameterListNode`.
//! Each arm is a stub until ported; helper methods called only from
//! these arms are added here by the owner, in Java order.

use crate::Cx;
use crate::idx::NodeId;
use crate::passes::unported_arm;
use crate::value::Value;

use super::FlowAnalyzer;

impl FlowAnalyzer {
    // java: FlowAnalyzer.java:2182 evaluate(Context, FunctionCommonNode)
    pub fn function_common(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:2182 evaluate(Context, FunctionCommonNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:3497 evaluate(Context, FunctionDefinitionNode)
    pub fn function_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:3497 evaluate(Context, FunctionDefinitionNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:4057 evaluate(Context, BinaryFunctionDefinitionNode)
    pub fn binary_function_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:4057 evaluate(Context, BinaryFunctionDefinitionNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:4062 evaluate(Context, FunctionNameNode)
    pub fn function_name(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:4062 evaluate(Context, FunctionNameNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:4069 evaluate(Context, FunctionSignatureNode)
    pub fn function_signature(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:4069 evaluate(Context, FunctionSignatureNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:4092 evaluate(Context, RestParameterNode)
    pub fn rest_parameter(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:4092 evaluate(Context, RestParameterNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:4127 evaluate(Context, ParameterNode)
    pub fn parameter(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:4127 evaluate(Context, ParameterNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:4182 evaluate(Context, ParameterListNode)
    pub fn parameter_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:4182 evaluate(Context, ParameterListNode)",
            id,
        )
    }
}
