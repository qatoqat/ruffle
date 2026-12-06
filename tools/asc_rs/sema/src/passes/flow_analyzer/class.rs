// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of FlowAnalyzer.java (class)
//!
//! Owner: WP F5. The `evaluate` arms for `ClassDefinitionNode`, `BinaryClassDefNode`, `BinaryInterfaceDefinitionNode`, `InterfaceDefinitionNode`, `ClassNameNode`, `InheritanceNode`.
//! Each arm is a stub until ported; helper methods called only from
//! these arms are added here by the owner, in Java order.

use crate::Cx;
use crate::idx::NodeId;
use crate::passes::unported_arm;
use crate::value::Value;

use super::FlowAnalyzer;

impl FlowAnalyzer {
    // java: FlowAnalyzer.java:4261 evaluate(Context, ClassDefinitionNode)
    pub fn class_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:4261 evaluate(Context, ClassDefinitionNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:5008 evaluate(Context, BinaryClassDefNode)
    pub fn binary_class_def(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:5008 evaluate(Context, BinaryClassDefNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:5110 evaluate(Context, BinaryInterfaceDefinitionNode)
    pub fn binary_interface_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:5110 evaluate(Context, BinaryInterfaceDefinitionNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:5247 evaluate(Context, InterfaceDefinitionNode)
    pub fn interface_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:5247 evaluate(Context, InterfaceDefinitionNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:5288 evaluate(Context, ClassNameNode)
    pub fn class_name(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:5288 evaluate(Context, ClassNameNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:5302 evaluate(Context, InheritanceNode)
    pub fn inheritance(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:5302 evaluate(Context, InheritanceNode)",
            id,
        )
    }
}
