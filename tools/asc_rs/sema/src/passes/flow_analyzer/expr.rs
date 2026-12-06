// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of FlowAnalyzer.java (expr)
//!
//! Owner: WP F2. The `evaluate` arms for `IdentifierNode`, `QualifiedIdentifierNode`, `QualifiedExpressionNode`, `ThisExpressionNode`, `LiteralBooleanNode`, `LiteralNullNode`, `LiteralNumberNode`, `LiteralStringNode`, `LiteralRegExpNode`, `LiteralObjectNode`, `LiteralFieldNode`, `LiteralArrayNode`, `LiteralVectorNode`, `MemberExpressionNode`, `ApplyTypeExprNode`, `CallExpressionNode`, `InvokeNode`, `SetExpressionNode`, `DeleteExpressionNode`, `GetExpressionNode`, `IncrementNode`, `UnaryExpressionNode`, `BinaryExpressionNode`, `ConditionalExpressionNode`, `ArgumentListNode`, `ListNode`, `ToObjectNode`, `LoadRegisterNode`, `StoreRegisterNode`, `RegisterNode`, `HasNextNode`, `BoxNode`, `CoerceNode`, `SuperExpressionNode`, `RestExpressionNode`, `ErrorNode`, `ParenListExpressionNode`, `ParenExpressionNode`, `LiteralXMLNode`, `EmptyElementNode`, `TypeExpressionNode`.
//! Each arm is a stub until ported; helper methods called only from
//! these arms are added here by the owner, in Java order.

use crate::Cx;
use crate::idx::NodeId;
use crate::passes::unported_arm;
use crate::value::Value;

use super::FlowAnalyzer;

impl FlowAnalyzer {
    // java: FlowAnalyzer.java:193 evaluate(Context, IdentifierNode)
    pub fn identifier(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:193 evaluate(Context, IdentifierNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:225 evaluate(Context, QualifiedIdentifierNode)
    pub fn qualified_identifier(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:225 evaluate(Context, QualifiedIdentifierNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:385 evaluate(Context, QualifiedExpressionNode)
    pub fn qualified_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:385 evaluate(Context, QualifiedExpressionNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:399 evaluate(Context, ThisExpressionNode)
    pub fn this_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:399 evaluate(Context, ThisExpressionNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:431 evaluate(Context, LiteralBooleanNode)
    pub fn literal_boolean(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:431 evaluate(Context, LiteralBooleanNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:449 evaluate(Context, LiteralNullNode)
    pub fn literal_null(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:449 evaluate(Context, LiteralNullNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:465 evaluate(Context, LiteralNumberNode)
    pub fn literal_number(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:465 evaluate(Context, LiteralNumberNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:482 evaluate(Context, LiteralStringNode)
    pub fn literal_string(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:482 evaluate(Context, LiteralStringNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:498 evaluate(Context, LiteralRegExpNode)
    pub fn literal_reg_exp(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:498 evaluate(Context, LiteralRegExpNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:514 evaluate(Context, LiteralObjectNode)
    pub fn literal_object(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:514 evaluate(Context, LiteralObjectNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:535 evaluate(Context, LiteralFieldNode)
    pub fn literal_field(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:535 evaluate(Context, LiteralFieldNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:578 evaluate(Context, LiteralArrayNode)
    pub fn literal_array(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:578 evaluate(Context, LiteralArrayNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:599 evaluate(Context, LiteralVectorNode)
    pub fn literal_vector(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:599 evaluate(Context, LiteralVectorNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:621 evaluate(Context, MemberExpressionNode)
    pub fn member_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:621 evaluate(Context, MemberExpressionNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:718 evaluate(Context, ApplyTypeExprNode)
    pub fn apply_type_expr(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:718 evaluate(Context, ApplyTypeExprNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:768 evaluate(Context, CallExpressionNode)
    pub fn call_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:768 evaluate(Context, CallExpressionNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:832 evaluate(Context, InvokeNode)
    pub fn invoke(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:832 evaluate(Context, InvokeNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:860 evaluate(Context, SetExpressionNode)
    pub fn set_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:860 evaluate(Context, SetExpressionNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:908 evaluate(Context, DeleteExpressionNode)
    pub fn delete_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:908 evaluate(Context, DeleteExpressionNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:929 evaluate(Context, GetExpressionNode)
    pub fn get_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:929 evaluate(Context, GetExpressionNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:954 evaluate(Context, IncrementNode)
    pub fn increment(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:954 evaluate(Context, IncrementNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:996 evaluate(Context, UnaryExpressionNode)
    pub fn unary_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:996 evaluate(Context, UnaryExpressionNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:1017 evaluate(Context, BinaryExpressionNode)
    pub fn binary_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:1017 evaluate(Context, BinaryExpressionNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:1039 evaluate(Context, ConditionalExpressionNode)
    pub fn conditional_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:1039 evaluate(Context, ConditionalExpressionNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:1061 evaluate(Context, ArgumentListNode)
    pub fn argument_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:1061 evaluate(Context, ArgumentListNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:1087 evaluate(Context, ListNode)
    pub fn list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(cx, "FlowAnalyzer.java:1087 evaluate(Context, ListNode)", id)
    }
    // java: FlowAnalyzer.java:4202 evaluate(Context, ToObjectNode)
    pub fn to_object(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:4202 evaluate(Context, ToObjectNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:4208 evaluate(Context, LoadRegisterNode)
    pub fn load_register(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:4208 evaluate(Context, LoadRegisterNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:4217 evaluate(Context, StoreRegisterNode)
    pub fn store_register(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:4217 evaluate(Context, StoreRegisterNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:4227 evaluate(Context, RegisterNode)
    pub fn register(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:4227 evaluate(Context, RegisterNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:4232 evaluate(Context, HasNextNode)
    pub fn has_next(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:4232 evaluate(Context, HasNextNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:4237 evaluate(Context, BoxNode)
    pub fn box_(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(cx, "FlowAnalyzer.java:4237 evaluate(Context, BoxNode)", id)
    }
    // java: FlowAnalyzer.java:4242 evaluate(Context, CoerceNode)
    pub fn coerce(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:4242 evaluate(Context, CoerceNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:5791 evaluate(Context, SuperExpressionNode)
    pub fn super_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:5791 evaluate(Context, SuperExpressionNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:6065 evaluate(Context, RestExpressionNode)
    pub fn rest_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:6065 evaluate(Context, RestExpressionNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:6071 evaluate(Context, ErrorNode)
    pub fn error(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:6071 evaluate(Context, ErrorNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:6166 evaluate(Context, ParenListExpressionNode)
    pub fn paren_list_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:6166 evaluate(Context, ParenListExpressionNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:6172 evaluate(Context, ParenExpressionNode)
    pub fn paren_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:6172 evaluate(Context, ParenExpressionNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:6178 evaluate(Context, LiteralXMLNode)
    pub fn literal_xml(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:6178 evaluate(Context, LiteralXMLNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:6203 evaluate(Context, EmptyElementNode)
    pub fn empty_element(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:6203 evaluate(Context, EmptyElementNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:6483 evaluate(Context, TypeExpressionNode)
    pub fn type_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:6483 evaluate(Context, TypeExpressionNode)",
            id,
        )
    }
}
