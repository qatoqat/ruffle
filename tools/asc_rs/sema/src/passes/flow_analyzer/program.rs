// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of FlowAnalyzer.java (program)
//!
//! Owner: WP F5. The `evaluate` arms for `BinaryProgramNode`, `ProgramNode`, `Node`, `MetaDataNode`, `DocCommentNode`.
//! Each arm is a stub until ported; helper methods called only from
//! these arms are added here by the owner, in Java order.

use crate::Cx;
use crate::idx::NodeId;
use crate::passes::unported_arm;
use crate::value::Value;

use super::FlowAnalyzer;

impl FlowAnalyzer {
    // java: FlowAnalyzer.java:2516 evaluate(Context, BinaryProgramNode)
    pub fn binary_program(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:2516 evaluate(Context, BinaryProgramNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:2585 evaluate(Context, ProgramNode)
    pub fn program(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:2585 evaluate(Context, ProgramNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:2989 evaluate(Context, Node)
    pub fn node(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(cx, "FlowAnalyzer.java:2989 evaluate(Context, Node)", id)
    }
    // java: FlowAnalyzer.java:6198 evaluate(Context, MetaDataNode)
    pub fn meta_data(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:6198 evaluate(Context, MetaDataNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:6217 evaluate(Context, DocCommentNode)
    pub fn doc_comment(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:6217 evaluate(Context, DocCommentNode)",
            id,
        )
    }
}
