// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of CodeGenerator.java (stmt)
//!
//! Owner: WP H3. The `evaluate` arms for `StatementListNode`, `EmptyStatementNode`, `ExpressionStatementNode`, `VariableDefinitionNode`, `VariableBindingNode`, `SuperStatementNode`, `TypedIdentifierNode`, `UntypedVariableBindingNode`, `DefaultXMLNamespaceNode`.
//! Each arm is a stub until ported; helper methods called only from
//! these arms are added here by the owner, in Java order.

use asc_sema::Cx;
use asc_sema::idx::NodeId;
use asc_sema::passes::unported_arm;
use asc_sema::value::Value;

use super::CodeGenerator;

impl CodeGenerator<'_> {
    // java: CodeGenerator.java:2438 evaluate(Context, StatementListNode)
    pub fn statement_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:2438 evaluate(Context, StatementListNode)",
            id,
        )
    }
    // java: CodeGenerator.java:2478 evaluate(Context, EmptyStatementNode)
    pub fn empty_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:2478 evaluate(Context, EmptyStatementNode)",
            id,
        )
    }
    // java: CodeGenerator.java:2494 evaluate(Context, ExpressionStatementNode)
    pub fn expression_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:2494 evaluate(Context, ExpressionStatementNode)",
            id,
        )
    }
    // java: CodeGenerator.java:3491 evaluate(Context, VariableDefinitionNode)
    pub fn variable_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:3491 evaluate(Context, VariableDefinitionNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4110 evaluate(Context, VariableBindingNode)
    pub fn variable_binding(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4110 evaluate(Context, VariableBindingNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4728 evaluate(Context, SuperStatementNode)
    pub fn super_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4728 evaluate(Context, SuperStatementNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4800 evaluate(Context, TypedIdentifierNode)
    pub fn typed_identifier(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4800 evaluate(Context, TypedIdentifierNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4806 evaluate(Context, UntypedVariableBindingNode)
    pub fn untyped_variable_binding(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4806 evaluate(Context, UntypedVariableBindingNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4919 evaluate(Context, DefaultXMLNamespaceNode)
    pub fn default_xml_namespace(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4919 evaluate(Context, DefaultXMLNamespaceNode)",
            id,
        )
    }
}
