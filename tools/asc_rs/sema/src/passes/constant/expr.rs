// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ConstantEvaluator.java (expr)
//!
//! Owner: WP G2. The `evaluate` arms for `IdentifierNode`, `QualifiedIdentifierNode`, `QualifiedExpressionNode`, `ThisExpressionNode`, `LiteralBooleanNode`, `LiteralNumberNode`, `LiteralStringNode`, `LiteralNullNode`, `LiteralRegExpNode`, `ParenExpressionNode`, `ParenListExpressionNode`, `LiteralObjectNode`, `LiteralFieldNode`, `LiteralArrayNode`, `LiteralVectorNode`, `ConditionalExpressionNode`, `ListNode`, `ErrorNode`, `ToObjectNode`, `LoadRegisterNode`, `StoreRegisterNode`, `RegisterNode`, `HasNextNode`, `BoxNode`, `CoerceNode`, `SuperExpressionNode`, `RestExpressionNode`, `LiteralXMLNode`, `EmptyElementNode`, `TypeExpressionNode`.
//! Each arm is a stub until ported; helper methods called only from
//! these arms are added here by the owner, in Java order.

use crate::Cx;
use crate::idx::NodeId;
use crate::passes::unported_arm;
use crate::value::Value;

use super::ConstantEvaluator;

impl ConstantEvaluator {
    // java: ConstantEvaluator.java:449 evaluate(Context, IdentifierNode)
    pub fn identifier(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:449 evaluate(Context, IdentifierNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:459 evaluate(Context, QualifiedIdentifierNode)
    pub fn qualified_identifier(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:459 evaluate(Context, QualifiedIdentifierNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:468 evaluate(Context, QualifiedExpressionNode)
    pub fn qualified_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:468 evaluate(Context, QualifiedExpressionNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:1035 evaluate(Context, ThisExpressionNode)
    pub fn this_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:1035 evaluate(Context, ThisExpressionNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:1062 evaluate(Context, LiteralBooleanNode)
    pub fn literal_boolean(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:1062 evaluate(Context, LiteralBooleanNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:1067 evaluate(Context, LiteralNumberNode)
    pub fn literal_number(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:1067 evaluate(Context, LiteralNumberNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:1080 evaluate(Context, LiteralStringNode)
    pub fn literal_string(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:1080 evaluate(Context, LiteralStringNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:1085 evaluate(Context, LiteralNullNode)
    pub fn literal_null(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:1085 evaluate(Context, LiteralNullNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:1090 evaluate(Context, LiteralRegExpNode)
    pub fn literal_reg_exp(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:1090 evaluate(Context, LiteralRegExpNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:1095 evaluate(Context, ParenExpressionNode)
    pub fn paren_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:1095 evaluate(Context, ParenExpressionNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:1101 evaluate(Context, ParenListExpressionNode)
    pub fn paren_list_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:1101 evaluate(Context, ParenListExpressionNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:1107 evaluate(Context, LiteralObjectNode)
    pub fn literal_object(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:1107 evaluate(Context, LiteralObjectNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:1118 evaluate(Context, LiteralFieldNode)
    pub fn literal_field(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:1118 evaluate(Context, LiteralFieldNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:1143 evaluate(Context, LiteralArrayNode)
    pub fn literal_array(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:1143 evaluate(Context, LiteralArrayNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:1152 evaluate(Context, LiteralVectorNode)
    pub fn literal_vector(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:1152 evaluate(Context, LiteralVectorNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:2106 evaluate(Context, ConditionalExpressionNode)
    pub fn conditional_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:2106 evaluate(Context, ConditionalExpressionNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:2233 evaluate(Context, ListNode)
    pub fn list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:2233 evaluate(Context, ListNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:3418 evaluate(Context, ErrorNode)
    pub fn error(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:3418 evaluate(Context, ErrorNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:3424 evaluate(Context, ToObjectNode)
    pub fn to_object(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:3424 evaluate(Context, ToObjectNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:3431 evaluate(Context, LoadRegisterNode)
    pub fn load_register(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:3431 evaluate(Context, LoadRegisterNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:3436 evaluate(Context, StoreRegisterNode)
    pub fn store_register(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:3436 evaluate(Context, StoreRegisterNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:3444 evaluate(Context, RegisterNode)
    pub fn register(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:3444 evaluate(Context, RegisterNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:3449 evaluate(Context, HasNextNode)
    pub fn has_next(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:3449 evaluate(Context, HasNextNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:3510 evaluate(Context, BoxNode)
    pub fn box_(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:3510 evaluate(Context, BoxNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:3516 evaluate(Context, CoerceNode)
    pub fn coerce(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:3516 evaluate(Context, CoerceNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:3962 evaluate(Context, SuperExpressionNode)
    pub fn super_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:3962 evaluate(Context, SuperExpressionNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:4034 evaluate(Context, RestExpressionNode)
    pub fn rest_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:4034 evaluate(Context, RestExpressionNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:4117 evaluate(Context, LiteralXMLNode)
    pub fn literal_xml(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:4117 evaluate(Context, LiteralXMLNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:4168 evaluate(Context, EmptyElementNode)
    pub fn empty_element(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:4168 evaluate(Context, EmptyElementNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:4193 evaluate(Context, TypeExpressionNode)
    pub fn type_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:4193 evaluate(Context, TypeExpressionNode)",
            id,
        )
    }
}
