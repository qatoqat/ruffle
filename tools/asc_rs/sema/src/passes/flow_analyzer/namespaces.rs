// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of FlowAnalyzer.java (namespaces)
//!
//! Owner: WP F5. The `evaluate` arms for `AttributeListNode`, `ConfigNamespaceDefinitionNode`, `NamespaceDefinitionNode`, `UseDirectiveNode`.
//! Each arm is a stub until ported; helper methods called only from
//! these arms are added here by the owner, in Java order.

use crate::Cx;
use crate::idx::NodeId;
use crate::passes::unported_arm;
use crate::value::Value;

use super::FlowAnalyzer;

impl FlowAnalyzer {
    // java: FlowAnalyzer.java:5315 evaluate(Context, AttributeListNode)
    pub fn attribute_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:5315 evaluate(Context, AttributeListNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:5857 evaluate(Context, ConfigNamespaceDefinitionNode)
    pub fn config_namespace_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:5857 evaluate(Context, ConfigNamespaceDefinitionNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:5863 evaluate(Context, NamespaceDefinitionNode)
    pub fn namespace_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:5863 evaluate(Context, NamespaceDefinitionNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:6003 evaluate(Context, UseDirectiveNode)
    pub fn use_directive(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:6003 evaluate(Context, UseDirectiveNode)",
            id,
        )
    }
}
