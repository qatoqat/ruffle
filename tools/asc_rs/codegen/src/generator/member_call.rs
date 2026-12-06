// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of CodeGenerator.java (member call)
//!
//! Owner: WP H2. The `evaluate` arms for `MemberExpressionNode`, `CallExpressionNode`, `InvokeNode`, `SetExpressionNode`, `DeleteExpressionNode`, `ApplyTypeExprNode`, `GetExpressionNode`, `IncrementNode`, `ArgumentListNode`.
//! Each arm is a stub until ported; helper methods called only from
//! these arms are added here by the owner, in Java order.

use asc_sema::Cx;
use asc_sema::idx::NodeId;
use asc_sema::passes::unported_arm;
use asc_sema::value::Value;

use super::CodeGenerator;

impl CodeGenerator<'_> {
    // java: CodeGenerator.java:472 evaluate(Context, MemberExpressionNode)
    pub fn member_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:472 evaluate(Context, MemberExpressionNode)",
            id,
        )
    }
    // java: CodeGenerator.java:764 evaluate(Context, CallExpressionNode)
    pub fn call_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:764 evaluate(Context, CallExpressionNode)",
            id,
        )
    }
    // java: CodeGenerator.java:1115 evaluate(Context, InvokeNode)
    pub fn invoke(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:1115 evaluate(Context, InvokeNode)",
            id,
        )
    }
    // java: CodeGenerator.java:1149 evaluate(Context, SetExpressionNode)
    pub fn set_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:1149 evaluate(Context, SetExpressionNode)",
            id,
        )
    }
    // java: CodeGenerator.java:1458 evaluate(Context, DeleteExpressionNode)
    pub fn delete_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:1458 evaluate(Context, DeleteExpressionNode)",
            id,
        )
    }
    // java: CodeGenerator.java:1608 evaluate(Context, ApplyTypeExprNode)
    pub fn apply_type_expr(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:1608 evaluate(Context, ApplyTypeExprNode)",
            id,
        )
    }
    // java: CodeGenerator.java:1687 evaluate(Context, GetExpressionNode)
    pub fn get_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:1687 evaluate(Context, GetExpressionNode)",
            id,
        )
    }
    // java: CodeGenerator.java:1958 evaluate(Context, IncrementNode)
    pub fn increment(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:1958 evaluate(Context, IncrementNode)",
            id,
        )
    }
    // java: CodeGenerator.java:2382 evaluate(Context, ArgumentListNode)
    pub fn argument_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:2382 evaluate(Context, ArgumentListNode)",
            id,
        )
    }
}
