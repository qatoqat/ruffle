// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of CodeGenerator.java (function)
//!
//! Owner: WP H3. The `evaluate` arms for `BinaryFunctionDefinitionNode`, `FunctionDefinitionNode`, `FunctionCommonNode`, `FunctionNameNode`, `FunctionSignatureNode`, `ParameterNode`, `ParameterListNode`, `RestParameterNode`.
//! Each arm is a stub until ported; helper methods called only from
//! these arms are added here by the owner, in Java order.

use asc_sema::Cx;
use asc_sema::idx::NodeId;
use asc_sema::passes::unported_arm;
use asc_sema::value::Value;

use super::CodeGenerator;

impl CodeGenerator<'_> {
    // java: CodeGenerator.java:3562 evaluate(Context, BinaryFunctionDefinitionNode)
    pub fn binary_function_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:3562 evaluate(Context, BinaryFunctionDefinitionNode)",
            id,
        )
    }
    // java: CodeGenerator.java:3567 evaluate(Context, FunctionDefinitionNode)
    pub fn function_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:3567 evaluate(Context, FunctionDefinitionNode)",
            id,
        )
    }
    // java: CodeGenerator.java:3601 evaluate(Context, FunctionCommonNode)
    pub fn function_common(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:3601 evaluate(Context, FunctionCommonNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4116 evaluate(Context, FunctionNameNode)
    pub fn function_name(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4116 evaluate(Context, FunctionNameNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4122 evaluate(Context, FunctionSignatureNode)
    pub fn function_signature(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4122 evaluate(Context, FunctionSignatureNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4128 evaluate(Context, ParameterNode)
    pub fn parameter(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4128 evaluate(Context, ParameterNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4134 evaluate(Context, ParameterListNode)
    pub fn parameter_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4134 evaluate(Context, ParameterListNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4872 evaluate(Context, RestParameterNode)
    pub fn rest_parameter(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4872 evaluate(Context, RestParameterNode)",
            id,
        )
    }
}
