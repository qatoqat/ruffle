// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of CodeGenerator.java (class)
//!
//! Owner: WP H3. The `evaluate` arms for `ClassDefinitionNode`, `InterfaceDefinitionNode`, `ClassNameNode`, `InheritanceNode`, `BinaryClassDefNode`, `BinaryInterfaceDefinitionNode`.
//! Each arm is a stub until ported; helper methods called only from
//! these arms are added here by the owner, in Java order.

use asc_sema::Cx;
use asc_sema::idx::NodeId;
use asc_sema::passes::unported_arm;
use asc_sema::value::Value;

use super::CodeGenerator;

impl CodeGenerator<'_> {
    // java: CodeGenerator.java:4313 evaluate(Context, ClassDefinitionNode)
    pub fn class_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4313 evaluate(Context, ClassDefinitionNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4553 evaluate(Context, InterfaceDefinitionNode)
    pub fn interface_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4553 evaluate(Context, InterfaceDefinitionNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4650 evaluate(Context, ClassNameNode)
    pub fn class_name(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4650 evaluate(Context, ClassNameNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4663 evaluate(Context, InheritanceNode)
    pub fn inheritance(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4663 evaluate(Context, InheritanceNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4909 evaluate(Context, BinaryClassDefNode)
    pub fn binary_class_def(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4909 evaluate(Context, BinaryClassDefNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4914 evaluate(Context, BinaryInterfaceDefinitionNode)
    pub fn binary_interface_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4914 evaluate(Context, BinaryInterfaceDefinitionNode)",
            id,
        )
    }
}
