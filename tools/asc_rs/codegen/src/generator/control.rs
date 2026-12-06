// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of CodeGenerator.java (control)
//!
//! Owner: WP H3. The `evaluate` arms for `LabeledStatementNode`, `IfStatementNode`, `SwitchStatementNode`, `CaseLabelNode`, `DoStatementNode`, `WhileStatementNode`, `ForStatementNode`, `WithStatementNode`, `ContinueStatementNode`, `BreakStatementNode`, `ReturnStatementNode`, `ThrowStatementNode`, `TryStatementNode`, `CatchClauseNode`, `FinallyClauseNode`.
//! Each arm is a stub until ported; helper methods called only from
//! these arms are added here by the owner, in Java order.

use asc_sema::Cx;
use asc_sema::idx::NodeId;
use asc_sema::passes::unported_arm;
use asc_sema::value::Value;

use super::CodeGenerator;

impl CodeGenerator<'_> {
    // java: CodeGenerator.java:2532 evaluate(Context, LabeledStatementNode)
    pub fn labeled_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:2532 evaluate(Context, LabeledStatementNode)",
            id,
        )
    }
    // java: CodeGenerator.java:2668 evaluate(Context, IfStatementNode)
    pub fn if_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:2668 evaluate(Context, IfStatementNode)",
            id,
        )
    }
    // java: CodeGenerator.java:2726 evaluate(Context, SwitchStatementNode)
    pub fn switch_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:2726 evaluate(Context, SwitchStatementNode)",
            id,
        )
    }
    // java: CodeGenerator.java:2840 evaluate(Context, CaseLabelNode)
    pub fn case_label(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:2840 evaluate(Context, CaseLabelNode)",
            id,
        )
    }
    // java: CodeGenerator.java:2857 evaluate(Context, DoStatementNode)
    pub fn do_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:2857 evaluate(Context, DoStatementNode)",
            id,
        )
    }
    // java: CodeGenerator.java:2999 evaluate(Context, WhileStatementNode)
    pub fn while_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:2999 evaluate(Context, WhileStatementNode)",
            id,
        )
    }
    // java: CodeGenerator.java:3023 evaluate(Context, ForStatementNode)
    pub fn for_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:3023 evaluate(Context, ForStatementNode)",
            id,
        )
    }
    // java: CodeGenerator.java:3065 evaluate(Context, WithStatementNode)
    pub fn with_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:3065 evaluate(Context, WithStatementNode)",
            id,
        )
    }
    // java: CodeGenerator.java:3120 evaluate(Context, ContinueStatementNode)
    pub fn continue_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:3120 evaluate(Context, ContinueStatementNode)",
            id,
        )
    }
    // java: CodeGenerator.java:3136 evaluate(Context, BreakStatementNode)
    pub fn break_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:3136 evaluate(Context, BreakStatementNode)",
            id,
        )
    }
    // java: CodeGenerator.java:3152 evaluate(Context, ReturnStatementNode)
    pub fn return_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:3152 evaluate(Context, ReturnStatementNode)",
            id,
        )
    }
    // java: CodeGenerator.java:3214 evaluate(Context, ThrowStatementNode)
    pub fn throw_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:3214 evaluate(Context, ThrowStatementNode)",
            id,
        )
    }
    // java: CodeGenerator.java:3263 evaluate(Context, TryStatementNode)
    pub fn try_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:3263 evaluate(Context, TryStatementNode)",
            id,
        )
    }
    // java: CodeGenerator.java:3363 evaluate(Context, CatchClauseNode)
    pub fn catch_clause(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:3363 evaluate(Context, CatchClauseNode)",
            id,
        )
    }
    // java: CodeGenerator.java:3475 evaluate(Context, FinallyClauseNode)
    pub fn finally_clause(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:3475 evaluate(Context, FinallyClauseNode)",
            id,
        )
    }
}
