// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of FlowAnalyzer.java (stmt)
//!
//! Owner: WP F3. The `evaluate` arms for `StatementListNode`, `EmptyStatementNode`, `ExpressionStatementNode`, `LabeledStatementNode`, `IfStatementNode`, `SwitchStatementNode`, `CaseLabelNode`, `DoStatementNode`, `WhileStatementNode`, `ForStatementNode`, `WithStatementNode`, `ContinueStatementNode`, `BreakStatementNode`, `ReturnStatementNode`, `ThrowStatementNode`, `TryStatementNode`, `CatchClauseNode`, `FinallyClauseNode`, `SuperStatementNode`, `DefaultXMLNamespaceNode`.
//! Each arm is a stub until ported; helper methods called only from
//! these arms are added here by the owner, in Java order.

use crate::Cx;
use crate::idx::NodeId;
use crate::passes::unported_arm;
use crate::value::Value;

use super::FlowAnalyzer;

impl FlowAnalyzer {
    // java: FlowAnalyzer.java:1115 evaluate(Context, StatementListNode)
    pub fn statement_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:1115 evaluate(Context, StatementListNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:1396 evaluate(Context, EmptyStatementNode)
    pub fn empty_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:1396 evaluate(Context, EmptyStatementNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:1410 evaluate(Context, ExpressionStatementNode)
    pub fn expression_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:1410 evaluate(Context, ExpressionStatementNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:1441 evaluate(Context, LabeledStatementNode)
    pub fn labeled_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:1441 evaluate(Context, LabeledStatementNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:1522 evaluate(Context, IfStatementNode)
    pub fn if_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:1522 evaluate(Context, IfStatementNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:1579 evaluate(Context, SwitchStatementNode)
    pub fn switch_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:1579 evaluate(Context, SwitchStatementNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:1673 evaluate(Context, CaseLabelNode)
    pub fn case_label(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:1673 evaluate(Context, CaseLabelNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:1711 evaluate(Context, DoStatementNode)
    pub fn do_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:1711 evaluate(Context, DoStatementNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:1747 evaluate(Context, WhileStatementNode)
    pub fn while_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:1747 evaluate(Context, WhileStatementNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:1784 evaluate(Context, ForStatementNode)
    pub fn for_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:1784 evaluate(Context, ForStatementNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:1835 evaluate(Context, WithStatementNode)
    pub fn with_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:1835 evaluate(Context, WithStatementNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:1879 evaluate(Context, ContinueStatementNode)
    pub fn continue_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:1879 evaluate(Context, ContinueStatementNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:1933 evaluate(Context, BreakStatementNode)
    pub fn break_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:1933 evaluate(Context, BreakStatementNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:1980 evaluate(Context, ReturnStatementNode)
    pub fn return_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:1980 evaluate(Context, ReturnStatementNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:2022 evaluate(Context, ThrowStatementNode)
    pub fn throw_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:2022 evaluate(Context, ThrowStatementNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:2053 evaluate(Context, TryStatementNode)
    pub fn try_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:2053 evaluate(Context, TryStatementNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:2088 evaluate(Context, CatchClauseNode)
    pub fn catch_clause(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:2088 evaluate(Context, CatchClauseNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:2161 evaluate(Context, FinallyClauseNode)
    pub fn finally_clause(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:2161 evaluate(Context, FinallyClauseNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:5815 evaluate(Context, SuperStatementNode)
    pub fn super_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:5815 evaluate(Context, SuperStatementNode)",
            id,
        )
    }
    // java: FlowAnalyzer.java:6208 evaluate(Context, DefaultXMLNamespaceNode)
    pub fn default_xml_namespace(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "FlowAnalyzer.java:6208 evaluate(Context, DefaultXMLNamespaceNode)",
            id,
        )
    }
}
