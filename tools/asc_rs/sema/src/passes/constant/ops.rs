// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ConstantEvaluator.java (ops)
//!
//! Owner: WP G2. The `evaluate` arms for `UnaryExpressionNode`, `BinaryExpressionNode`.
//! Each arm is a stub until ported; helper methods called only from
//! these arms are added here by the owner, in Java order.

use crate::Cx;
use crate::idx::NodeId;
use crate::passes::unported_arm;
use crate::value::Value;

use super::ConstantEvaluator;

impl ConstantEvaluator {
    // java: ConstantEvaluator.java:1353 evaluate(Context, UnaryExpressionNode)
    pub fn unary_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:1353 evaluate(Context, UnaryExpressionNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:1560 evaluate(Context, BinaryExpressionNode)
    pub fn binary_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:1560 evaluate(Context, BinaryExpressionNode)",
            id,
        )
    }
}
