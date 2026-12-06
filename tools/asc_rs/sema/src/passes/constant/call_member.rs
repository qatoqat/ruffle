// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ConstantEvaluator.java (call member)
//!
//! Owner: WP G3. The `evaluate` arms for `ApplyTypeExprNode`, `CallExpressionNode`, `InvokeNode`, `DeleteExpressionNode`, `GetExpressionNode`, `SetExpressionNode`, `MemberExpressionNode`, `IncrementNode`, `ArgumentListNode`.
//! Each arm is a stub until ported; helper methods called only from
//! these arms are added here by the owner, in Java order.

use crate::Cx;
use crate::idx::NodeId;
use crate::passes::unported_arm;
use crate::value::Value;

use super::ConstantEvaluator;

impl ConstantEvaluator {
    // java: ConstantEvaluator.java:481 evaluate(Context, ApplyTypeExprNode)
    pub fn apply_type_expr(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:481 evaluate(Context, ApplyTypeExprNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:508 evaluate(Context, CallExpressionNode)
    pub fn call_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:508 evaluate(Context, CallExpressionNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:671 evaluate(Context, InvokeNode)
    pub fn invoke(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:671 evaluate(Context, InvokeNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:730 evaluate(Context, DeleteExpressionNode)
    pub fn delete_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:730 evaluate(Context, DeleteExpressionNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:785 evaluate(Context, GetExpressionNode)
    pub fn get_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:785 evaluate(Context, GetExpressionNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:841 evaluate(Context, SetExpressionNode)
    pub fn set_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:841 evaluate(Context, SetExpressionNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:1196 evaluate(Context, MemberExpressionNode)
    pub fn member_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:1196 evaluate(Context, MemberExpressionNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:1463 evaluate(Context, IncrementNode)
    pub fn increment(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:1463 evaluate(Context, IncrementNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:2135 evaluate(Context, ArgumentListNode)
    pub fn argument_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:2135 evaluate(Context, ArgumentListNode)",
            id,
        )
    }
}
