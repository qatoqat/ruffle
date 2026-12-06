// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ConstantEvaluator.java (stmt)
//!
//! Owner: WP G3. The `evaluate` arms for `StatementListNode`, `EmptyStatementNode`, `ExpressionStatementNode`, `LabeledStatementNode`, `IfStatementNode`, `SwitchStatementNode`, `CaseLabelNode`, `DoStatementNode`, `WhileStatementNode`, `ForStatementNode`, `WithStatementNode`, `ContinueStatementNode`, `BreakStatementNode`, `ReturnStatementNode`, `ThrowStatementNode`, `TryStatementNode`, `CatchClauseNode`, `FinallyClauseNode`, `SuperStatementNode`, `DefaultXMLNamespaceNode`.
//! Each arm is a stub until ported; helper methods called only from
//! these arms are added here by the owner, in Java order.

use crate::Cx;
use crate::idx::NodeId;
use crate::passes::unported_arm;
use crate::value::Value;

use super::ConstantEvaluator;

impl ConstantEvaluator {
    // java: ConstantEvaluator.java:2253 evaluate(Context, StatementListNode)
    pub fn statement_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:2253 evaluate(Context, StatementListNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:2326 evaluate(Context, EmptyStatementNode)
    pub fn empty_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:2326 evaluate(Context, EmptyStatementNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:2331 evaluate(Context, ExpressionStatementNode)
    pub fn expression_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:2331 evaluate(Context, ExpressionStatementNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:2351 evaluate(Context, LabeledStatementNode)
    pub fn labeled_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:2351 evaluate(Context, LabeledStatementNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:2361 evaluate(Context, IfStatementNode)
    pub fn if_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:2361 evaluate(Context, IfStatementNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:2400 evaluate(Context, SwitchStatementNode)
    pub fn switch_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:2400 evaluate(Context, SwitchStatementNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:2417 evaluate(Context, CaseLabelNode)
    pub fn case_label(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:2417 evaluate(Context, CaseLabelNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:2429 evaluate(Context, DoStatementNode)
    pub fn do_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:2429 evaluate(Context, DoStatementNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:2444 evaluate(Context, WhileStatementNode)
    pub fn while_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:2444 evaluate(Context, WhileStatementNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:2462 evaluate(Context, ForStatementNode)
    pub fn for_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:2462 evaluate(Context, ForStatementNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:2494 evaluate(Context, WithStatementNode)
    pub fn with_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:2494 evaluate(Context, WithStatementNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:2523 evaluate(Context, ContinueStatementNode)
    pub fn continue_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:2523 evaluate(Context, ContinueStatementNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:2528 evaluate(Context, BreakStatementNode)
    pub fn break_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:2528 evaluate(Context, BreakStatementNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:2533 evaluate(Context, ReturnStatementNode)
    pub fn return_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:2533 evaluate(Context, ReturnStatementNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:3454 evaluate(Context, ThrowStatementNode)
    pub fn throw_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:3454 evaluate(Context, ThrowStatementNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:3463 evaluate(Context, TryStatementNode)
    pub fn try_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:3463 evaluate(Context, TryStatementNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:3480 evaluate(Context, CatchClauseNode)
    pub fn catch_clause(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:3480 evaluate(Context, CatchClauseNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:3499 evaluate(Context, FinallyClauseNode)
    pub fn finally_clause(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:3499 evaluate(Context, FinallyClauseNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:3990 evaluate(Context, SuperStatementNode)
    pub fn super_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:3990 evaluate(Context, SuperStatementNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:4172 evaluate(Context, DefaultXMLNamespaceNode)
    pub fn default_xml_namespace(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:4172 evaluate(Context, DefaultXMLNamespaceNode)",
            id,
        )
    }
}
