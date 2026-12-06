// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of FlowAnalyzer.java (package import)
//!
//! Owner: WP F5. The `evaluate` arms for `PackageDefinitionNode`, `PackageNameNode`, `PackageIdentifiersNode`, `IncludeDirectiveNode`, `ImportNode`, `ImportDirectiveNode`, `PragmaNode`, `UsePrecisionNode`, `UseNumericNode`, `UseRoundingNode`, `PragmaExpressionNode`.
//! Each arm is a stub until ported; helper methods called only from
//! these arms are added here by the owner, in Java order.

use crate::Cx;
use crate::idx::NodeId;
use crate::passes::unported_arm;
use crate::value::Value;

use super::FlowAnalyzer;

impl FlowAnalyzer {
    // java: FlowAnalyzer.java:2895 evaluate(Context, PackageDefinitionNode)
    pub fn package_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:2895 evaluate(Context, PackageDefinitionNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:2974 evaluate(Context, PackageNameNode)
    pub fn package_name(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:2974 evaluate(Context, PackageNameNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:2979 evaluate(Context, PackageIdentifiersNode)
    pub fn package_identifiers(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:2979 evaluate(Context, PackageIdentifiersNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:5547 evaluate(Context, IncludeDirectiveNode)
    pub fn include_directive(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:5547 evaluate(Context, IncludeDirectiveNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:5569 evaluate(Context, ImportNode)
    pub fn import(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:5569 evaluate(Context, ImportNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:5722 evaluate(Context, ImportDirectiveNode)
    pub fn import_directive(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:5722 evaluate(Context, ImportDirectiveNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:6081 evaluate(Context, PragmaNode)
    pub fn pragma(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:6081 evaluate(Context, PragmaNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:6097 evaluate(Context, UsePrecisionNode)
    pub fn use_precision(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:6097 evaluate(Context, UsePrecisionNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:6117 evaluate(Context, UseNumericNode)
    pub fn use_numeric(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:6117 evaluate(Context, UseNumericNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:6132 evaluate(Context, UseRoundingNode)
    pub fn use_rounding(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:6132 evaluate(Context, UseRoundingNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:6148 evaluate(Context, PragmaExpressionNode)
    pub fn pragma_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:6148 evaluate(Context, PragmaExpressionNode)",
            id,
        )
    }
}
