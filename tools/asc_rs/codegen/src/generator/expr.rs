// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of CodeGenerator.java (expr)
//!
//! Owner: WP H1. The `evaluate` arms for `QualifiedIdentifierNode`, `QualifiedExpressionNode`, `ThisExpressionNode`, `LiteralBooleanNode`, `LiteralNullNode`, `LiteralNumberNode`, `LiteralStringNode`, `LiteralRegExpNode`, `LiteralObjectNode`, `LiteralFieldNode`, `LiteralArrayNode`, `LiteralVectorNode`, `EmptyElementNode`, `UnaryExpressionNode`, `BinaryExpressionNode`, `ConditionalExpressionNode`, `ListNode`, `IdentifierNode`, `ToObjectNode`, `LoadRegisterNode`, `StoreRegisterNode`, `RegisterNode`, `HasNextNode`, `BoxNode`, `CoerceNode`, `SuperExpressionNode`, `LiteralXMLNode`, `ErrorNode`, `RestExpressionNode`, `ParenListExpressionNode`, `ParenExpressionNode`, `TypeExpressionNode`.
//! Each arm is a stub until ported; helper methods called only from
//! these arms are added here by the owner, in Java order.

use asc_sema::Cx;
use asc_sema::idx::NodeId;
use asc_sema::passes::unported_arm;
use asc_sema::value::Value;

use super::CodeGenerator;

impl CodeGenerator<'_> {
    // java: CodeGenerator.java:137 evaluate(Context, QualifiedIdentifierNode)
    pub fn qualified_identifier(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:137 evaluate(Context, QualifiedIdentifierNode)",
            id,
        )
    }
    // java: CodeGenerator.java:157 evaluate(Context, QualifiedExpressionNode)
    pub fn qualified_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:157 evaluate(Context, QualifiedExpressionNode)",
            id,
        )
    }
    // java: CodeGenerator.java:177 evaluate(Context, ThisExpressionNode)
    pub fn this_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:177 evaluate(Context, ThisExpressionNode)",
            id,
        )
    }
    // java: CodeGenerator.java:200 evaluate(Context, LiteralBooleanNode)
    pub fn literal_boolean(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:200 evaluate(Context, LiteralBooleanNode)",
            id,
        )
    }
    // java: CodeGenerator.java:219 evaluate(Context, LiteralNullNode)
    pub fn literal_null(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:219 evaluate(Context, LiteralNullNode)",
            id,
        )
    }
    // java: CodeGenerator.java:238 evaluate(Context, LiteralNumberNode)
    pub fn literal_number(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:238 evaluate(Context, LiteralNumberNode)",
            id,
        )
    }
    // java: CodeGenerator.java:257 evaluate(Context, LiteralStringNode)
    pub fn literal_string(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:257 evaluate(Context, LiteralStringNode)",
            id,
        )
    }
    // java: CodeGenerator.java:276 evaluate(Context, LiteralRegExpNode)
    pub fn literal_reg_exp(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:276 evaluate(Context, LiteralRegExpNode)",
            id,
        )
    }
    // java: CodeGenerator.java:314 evaluate(Context, LiteralObjectNode)
    pub fn literal_object(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:314 evaluate(Context, LiteralObjectNode)",
            id,
        )
    }
    // java: CodeGenerator.java:340 evaluate(Context, LiteralFieldNode)
    pub fn literal_field(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:340 evaluate(Context, LiteralFieldNode)",
            id,
        )
    }
    // java: CodeGenerator.java:367 evaluate(Context, LiteralArrayNode)
    pub fn literal_array(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:367 evaluate(Context, LiteralArrayNode)",
            id,
        )
    }
    // java: CodeGenerator.java:404 evaluate(Context, LiteralVectorNode)
    pub fn literal_vector(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:404 evaluate(Context, LiteralVectorNode)",
            id,
        )
    }
    // java: CodeGenerator.java:453 evaluate(Context, EmptyElementNode)
    pub fn empty_element(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:453 evaluate(Context, EmptyElementNode)",
            id,
        )
    }
    // java: CodeGenerator.java:2201 evaluate(Context, UnaryExpressionNode)
    pub fn unary_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:2201 evaluate(Context, UnaryExpressionNode)",
            id,
        )
    }
    // java: CodeGenerator.java:2258 evaluate(Context, BinaryExpressionNode)
    pub fn binary_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:2258 evaluate(Context, BinaryExpressionNode)",
            id,
        )
    }
    // java: CodeGenerator.java:2343 evaluate(Context, ConditionalExpressionNode)
    pub fn conditional_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:2343 evaluate(Context, ConditionalExpressionNode)",
            id,
        )
    }
    // java: CodeGenerator.java:2414 evaluate(Context, ListNode)
    pub fn list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:2414 evaluate(Context, ListNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4105 evaluate(Context, IdentifierNode)
    pub fn identifier(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4105 evaluate(Context, IdentifierNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4140 evaluate(Context, ToObjectNode)
    pub fn to_object(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4140 evaluate(Context, ToObjectNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4147 evaluate(Context, LoadRegisterNode)
    pub fn load_register(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4147 evaluate(Context, LoadRegisterNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4158 evaluate(Context, StoreRegisterNode)
    pub fn store_register(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4158 evaluate(Context, StoreRegisterNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4171 evaluate(Context, RegisterNode)
    pub fn register(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4171 evaluate(Context, RegisterNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4180 evaluate(Context, HasNextNode)
    pub fn has_next(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4180 evaluate(Context, HasNextNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4190 evaluate(Context, BoxNode)
    pub fn box_(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(cx, "CodeGenerator.java:4190 evaluate(Context, BoxNode)", id)
    }
    // java: CodeGenerator.java:4210 evaluate(Context, CoerceNode)
    pub fn coerce(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4210 evaluate(Context, CoerceNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4715 evaluate(Context, SuperExpressionNode)
    pub fn super_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4715 evaluate(Context, SuperExpressionNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4812 evaluate(Context, LiteralXMLNode)
    pub fn literal_xml(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4812 evaluate(Context, LiteralXMLNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4860 evaluate(Context, ErrorNode)
    pub fn error(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4860 evaluate(Context, ErrorNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4866 evaluate(Context, RestExpressionNode)
    pub fn rest_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4866 evaluate(Context, RestExpressionNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4877 evaluate(Context, ParenListExpressionNode)
    pub fn paren_list_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4877 evaluate(Context, ParenListExpressionNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4883 evaluate(Context, ParenExpressionNode)
    pub fn paren_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4883 evaluate(Context, ParenExpressionNode)",
            id,
        )
    }
    // java: CodeGenerator.java:5126 evaluate(Context, TypeExpressionNode)
    pub fn type_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:5126 evaluate(Context, TypeExpressionNode)",
            id,
        )
    }
}
