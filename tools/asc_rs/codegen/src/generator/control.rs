// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of CodeGenerator.java (control)
//!
//! Owner: WP H3. The `evaluate` arms for `LabeledStatementNode`, `IfStatementNode`, `SwitchStatementNode`, `CaseLabelNode`, `DoStatementNode`, `WhileStatementNode`, `ForStatementNode`, `WithStatementNode`, `ContinueStatementNode`, `BreakStatementNode`, `ReturnStatementNode`, `ThrowStatementNode`, `TryStatementNode`, `CatchClauseNode`, `FinallyClauseNode`,
//! and the helpers `LoopEnd(Context, Node)`, `isFinallyPresent`,
//! `isAnyFinallyPresent`, `isInsideFinally`. (`If(Context, Node)` is H1's,
//! in `expr.rs`.)
//!
//! ORDERING: the jump layout (DESIGN.md §2.12) mirrors the emitter calls of
//! each Java arm; do not reorder them.

use asc_sema::Cx;
use asc_sema::flow::defuse::in_terminal_block;
use asc_sema::idx::{Atom, NodeId, SlotId, TypeInfoId};
use asc_sema::reference;
use asc_sema::runtime::*;
use asc_sema::value::{QName, Value};
use asc_syntax::ast::{
    BinaryExpression, BreakStatement, CaseLabel, CatchClause, Coerce, ContinueStatement,
    DoStatement, FinallyClause, ForStatement, LabeledStatement, List, NumberConstant, Parameter,
    ReturnStatement, SwitchStatement, ThrowStatement, TokenKind, TryStatement, WhileStatement,
    WithStatement,
};

use super::{CodeGenerator, ExceptionState};

/// `cx.noType().name` (or any type's `name`).
// java: n/a — `TypeValue.name`
fn type_name(cx: &Cx, t: asc_sema::types::TypeId) -> QName {
    cx.sema.type_data(t).qname.clone()
}

/// The builder of scope `i` (`cx.scope(i).builder`).
// java: n/a — `cx.scope(i).builder` (an NPE when the scope has none)
fn scope_builder(cx: &Cx, scope: asc_sema::idx::ObjId) -> asc_sema::idx::BuilderId {
    cx.sema.objects[scope]
        .builder
        .expect("asc: NPE: scope without a builder")
}

impl CodeGenerator<'_> {
    // java: CodeGenerator.java:2532 evaluate(Context, LabeledStatementNode)
    pub fn labeled_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let LabeledStatement {
            statement,
            loop_index,
            is_loop_label,
            ..
        } = *cx.ast.get::<LabeledStatement>(id);
        if let Some(statement) = statement {
            // If the label is a loop label, then let the loop handle the
            // patchbreak/continue.  Since the label and the loop share the
            // same loop index this will work out fine (and actually creates
            // problems if we try and do it in both places).
            if !is_loop_label {
                self.em.label_statement_begin(cx);
            }
            self.eval(cx, statement);
            if !is_loop_label {
                self.em.label_statement_end(cx, loop_index);
            }
        }
        None
    }

    // java: CodeGenerator.java:2668 evaluate(Context, IfStatementNode)
    pub fn if_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let asc_syntax::ast::IfStatement {
            condition,
            then_actions,
            else_actions,
            is_true,
            is_false,
        } = *cx.ast.get::<asc_syntax::ast::IfStatement>(id);

        if is_true {
            if let Some(then_actions) = then_actions {
                self.eval(cx, then_actions);
            }
        } else if is_false {
            if let Some(else_actions) = else_actions {
                self.eval(cx, else_actions);
            }
        } else {
            self.if_(cx, condition);
            if let Some(then_actions) = then_actions {
                // If this block defines _cv, and there is no else that does,
                // then pop the current value off the stack to keep it balanced

                self.eval(cx, then_actions);
            }
            if let Some(else_actions) = else_actions {
                let then_falls_through =
                    then_actions.is_none_or(|t| !in_terminal_block(cx.ast, cx.sema, t));
                if then_falls_through {
                    self.em.else_(cx); // jump past else actions
                }

                let ip = self.em.get_ip();
                self.em.patch_if(cx, ip); // patch target of if jump
                self.eval(cx, else_actions);

                let then_falls_through =
                    then_actions.is_none_or(|t| !in_terminal_block(cx.ast, cx.sema, t));
                if then_falls_through {
                    let ip = self.em.get_ip();
                    self.em.patch_else(cx, ip); // patch target of else jump
                }
            } else {
                let ip = self.em.get_ip();
                self.em.patch_if(cx, ip); // patch target of if jump
            }
        }

        None
    }

    /// The statements first (behind a jump), then the case dispatch: each
    /// `case` value is compared with the governing value (`ifstrictne`) and
    /// pushes its index, and `lookupswitch` jumps to the case.
    // java: CodeGenerator.java:2726 evaluate(Context, SwitchStatementNode)
    pub fn switch_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let SwitchStatement {
            expr,
            statements,
            loop_index,
        } = *cx.ast.get::<SwitchStatement>(id);

        let reg_offset = self.get_register_offset(cx);

        self.case_exprs.push(Vec::new());
        self.em.switch_begin(cx); // jump past statements
        if let Some(statements) = statements {
            self.eval(cx, statements);
        }

        // See if there is a default case. If not, then add one.
        {
            let case_expr = self
                .case_exprs
                .last_mut()
                .expect("asc: case_exprs was pushed above");
            if case_expr.iter().all(Option::is_some) {
                case_expr.push(None);
                self.em.case_label(true); // default, just in case there wasn't one yet.
            }
        }

        // ISSUE (Java): use a flag to determine if the last case has a break
        // statement.

        self.em.break_(cx, loop_index); // Last chance break, in case there isn't one
        let ip = self.em.get_ip();
        self.em.patch_switch_begin(cx, ip); // patches initial jump past statements
        let expr = expr.expect("asc: NPE: SwitchStatementNode.expr is null");
        self.eval(cx, expr); // leaves value of governing expr on stack

        {
            let temp_reg = self.em.allocate_temp();
            self.em
                .store_register(cx, reg_offset + temp_reg, TYPE_NONE, Atom::EMPTY);
            let mut case_index: i32 = 0;
            let mut default_index = 0;
            let mut patch_else: Vec<bool> = Vec::new();

            let case_exprs_size = self.case_exprs.last().map_or(0, Vec::len) as i32;
            if case_exprs_size != 0 {
                case_index = 0;
                while case_index < case_exprs_size {
                    let expr = self
                        .case_exprs
                        .last()
                        .expect("asc: case_exprs is not empty")[case_index as usize];
                    if let Some(expr) = expr {
                        // skip default ( expr == 0 )
                        // do operands
                        self.eval(cx, expr);
                        self.em.load_register(cx, reg_offset + temp_reg, TYPE_NONE);
                        self.em.if_(cx, IF_STRICTNE);
                    } else {
                        self.em.push_boolean(cx, false);
                        self.em.if_(cx, IF_FALSE);
                        default_index = case_index;
                    }
                    self.em.push_case_index(cx, case_index);
                    if expr.is_none_or(|e| !in_terminal_block(cx.ast, cx.sema, e)) {
                        self.em.else_(cx); // jump past else actions
                        patch_else.push(true);
                    } else {
                        patch_else.push(false);
                    }

                    let ip = self.em.get_ip();
                    self.em.patch_if(cx, ip); // patch target of if jump
                    case_index += 1;
                }
            }
            self.em.push_case_index(cx, default_index);
            while case_index != 0 {
                case_index -= 1;
                if patch_else.last() == Some(&true) {
                    let ip = self.em.get_ip();
                    self.em.patch_else(cx, ip); // patch target of else jumps
                }
                patch_else.pop();

                // this is like nested ifs:
                //     if(...) 0;
                //       else if(...) 1;
                //     else if(...) 2;
                //     else if(...) 3;
                //     else 4; // default;
                // you keep trying conditions until you find one that is true
                // and then evaluate the statement and jump to the end.
            }
            self.case_exprs.pop();
            self.em.free_temp(temp_reg); // temp_reg
        }
        self.em.switch_table(cx); // jumps to addr for case index
        self.em.patch_break(cx, loop_index); // patches jump past switch table
        // Even though there are no continues in switch statements, do this to
        // pop the empty continue_addrs vector.

        None
    }

    // java: CodeGenerator.java:2840 evaluate(Context, CaseLabelNode)
    pub fn case_label(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let CaseLabel { label } = *cx.ast.get::<CaseLabel>(id);
        self.case_exprs
            .last_mut()
            .expect("asc: NPE: CaseLabelNode outside a switch")
            .push(label);
        let _ = cx;
        self.em.case_label(label.is_none()); // indicate if is default
        None
    }

    // java: CodeGenerator.java:2857 evaluate(Context, DoStatementNode)
    pub fn do_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let DoStatement {
            statements,
            expr,
            loop_index,
        } = *cx.ast.get::<DoStatement>(id);

        self.em.loop_begin(cx);
        let ip = self.em.get_ip();
        self.em.patch_loop_begin(cx, ip);
        if let Some(statements) = statements {
            self.eval(cx, statements);
        }
        self.em.patch_continue(cx, loop_index);
        self.loop_end(cx, expr);
        self.em.patch_break(cx, loop_index);

        None
    }

    /// The loop's closing conditional jump. A comparison as the last item
    /// of the condition list jumps on the comparison itself (`iflt`, …);
    /// otherwise the condition is evaluated and followed by `iftrue`. No
    /// condition loops forever (`pushtrue; iftrue`).
    // java: CodeGenerator.java:2881 LoopEnd(Context, Node)
    pub fn loop_end(&mut self, cx: &mut Cx, expr: Option<NodeId>) {
        let Some(expr) = expr else {
            self.em.push_boolean(cx, true);
            self.em.loop_end(cx, IF_TRUE);
            return;
        };

        let mut kind = IF_TRUE;

        // check if the condition matches one of the supported if comparisions
        let mut ben: Option<NodeId> = None;

        if let Some(ln) = cx.ast.try_get::<List>(expr) {
            let temp = *ln
                .items
                .last()
                .expect("asc: ListNode.items.last() on an empty list");
            if let Some(temp) = temp {
                if let Some(cn) = cx.ast.try_get::<Coerce>(temp) {
                    let e = cn.expr;
                    ben = cx.ast.is::<BinaryExpression>(e).then_some(e);
                } else {
                    ben = cx.ast.is::<BinaryExpression>(temp).then_some(temp);
                }
            }
        }

        // All `HAS_IF_*` are true (PORTING.md §5.4): only the `then` arms exist.
        if let Some(ben) = ben {
            let slot: SlotId = cx
                .ast
                .get::<BinaryExpression>(ben)
                .slot
                .expect("asc: NPE: BinaryExpressionNode.slot is null in LoopEnd()");
            kind = match cx.sema.slots[slot].get_method_id() {
                BINARY_LESS_THAN_OP => IF_LT,
                BINARY_GREATER_THAN_OP => IF_GT,
                BINARY_LESS_THAN_OR_EQUAL_OP => IF_LE,
                BINARY_GREATER_THAN_OR_EQUAL_OP => IF_GE,
                BINARY_EQUALS_OP_II | BINARY_EQUALS_OP => IF_EQ,
                BINARY_NOT_EQUALS_OP_II | BINARY_NOT_EQUALS_OP => IF_NE,
                BINARY_STRICT_EQUALS_OP_II | BINARY_STRICT_EQUALS_OP => IF_STRICTEQ,
                BINARY_STRICT_NOT_EQUALS_OP_II | BINARY_STRICT_NOT_EQUALS_OP => IF_STRICTNE,
                _ => IF_TRUE,
            };
        }
        match kind {
            IF_LT | IF_GE | IF_LE | IF_GT | IF_EQ | IF_NE | IF_STRICTEQ | IF_STRICTNE | IF_NLT
            | IF_NGE | IF_NLE | IF_NGT => {
                let ben = ben.expect("asc: a comparison kind implies a BinaryExpressionNode");
                let BinaryExpression { lhs, rhs, .. } = *cx.ast.get::<BinaryExpression>(ben);
                self.eval(cx, lhs);
                self.eval(cx, rhs);
                self.em.loop_end(cx, kind);
            }
            _ => {
                self.eval(cx, expr);
                self.em.loop_end(cx, IF_TRUE);
            }
        }
    }

    // java: CodeGenerator.java:2999 evaluate(Context, WhileStatementNode)
    pub fn while_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let WhileStatement {
            expr,
            statement,
            loop_index,
        } = *cx.ast.get::<WhileStatement>(id);

        self.em.loop_begin(cx);
        if let Some(statement) = statement {
            self.eval(cx, statement);
        }
        let ip = self.em.get_ip();
        self.em.patch_loop_begin(cx, ip);
        self.em.patch_continue(cx, loop_index);
        self.loop_end(cx, expr);
        self.em.patch_break(cx, loop_index);

        None
    }

    // java: CodeGenerator.java:3023 evaluate(Context, ForStatementNode)
    pub fn for_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let ForStatement {
            initialize,
            test,
            increment,
            statement,
            loop_index,
            ..
        } = *cx.ast.get::<ForStatement>(id);

        let temp_count = self.em.get_temp_count();

        if let Some(initialize) = initialize {
            self.eval(cx, initialize);
        }
        self.em.loop_begin(cx);
        if let Some(statement) = statement {
            self.eval(cx, statement);
        }
        self.em.patch_continue(cx, loop_index);
        if let Some(increment) = increment {
            self.eval(cx, increment);
        }
        let ip = self.em.get_ip();
        self.em.patch_loop_begin(cx, ip);
        self.loop_end(cx, test);
        self.em.patch_break(cx, loop_index);

        // ISSUE (Java): This is a hack to free temps allocated dynamically in
        // the constituent nodes. Design a cleaner way to free this nodes

        let mut i = self.em.get_temp_count();
        while i > temp_count {
            self.em.free_temp(i - 2);
            i -= 1;
        }

        None
    }

    // java: CodeGenerator.java:3065 evaluate(Context, WithStatementNode)
    pub fn with_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let WithStatement {
            expr,
            statement,
            activation,
        } = *cx.ast.get::<WithStatement>(id);

        if let Some(expr) = expr {
            self.eval(cx, expr);
        }

        let reg_offset = self.get_register_offset(cx);
        let with_object_reg = self.em.allocate_temp();

        // Save the with object in case we need to restore the scope in an
        // exception handler
        self.em.dup(cx);
        self.em
            .store_register(cx, reg_offset + with_object_reg, TYPE_NONE, Atom::EMPTY);

        let activation = activation.expect("asc: NPE: WithStatementNode.activation is null");
        let with_builder = scope_builder(cx, activation);
        cx.sema.builders[with_builder].c.temp_reg = Some(with_object_reg);

        cx.push_scope(activation);

        self.em.push_with(cx);

        if let Some(statement) = statement {
            let saved_in_with = self.in_with;
            self.in_with = true;

            let save_with_depth = cx.sema.statics.with_depth;
            cx.sema.statics.with_depth = cx.get_scope_depth() as i32 - 1;

            self.eval(cx, statement);

            self.in_with = saved_in_with;

            cx.sema.statics.with_depth = save_with_depth;
        }

        self.em.pop_with(cx);

        cx.pop_scope();

        self.em.free_temp(with_object_reg);

        None
    }

    // java: CodeGenerator.java:3120 evaluate(Context, ContinueStatementNode)
    pub fn continue_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let ContinueStatement { loop_index, .. } = *cx.ast.get::<ContinueStatement>(id);
        self.em.continue_(cx, loop_index);
        None
    }

    // java: CodeGenerator.java:3136 evaluate(Context, BreakStatementNode)
    pub fn break_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let BreakStatement { loop_index, .. } = *cx.ast.get::<BreakStatement>(id);
        self.em.break_(cx, loop_index);
        None
    }

    /// Pops the catch scope, if any, and kills its register (before a
    /// finally call out of a catch block).
    // java: n/a — the `if (cx.scope().builder instanceof CatchBuilder)` block of the Return/Throw arms
    fn pop_catch_scope(&mut self, cx: &mut Cx) {
        let bui = scope_builder(cx, cx.scope());
        if cx.sema.builders[bui].tag() == asc_sema::builder::BuilderTag::Catch {
            let temp_reg = cx.sema.builders[bui].c.temp_reg.unwrap_or(-1);
            self.em.pop_scope(cx);
            self.em.kill(temp_reg);
        }
    }

    // java: CodeGenerator.java:3152 evaluate(Context, ReturnStatementNode)
    pub fn return_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let ReturnStatement { expr, .. } = *cx.ast.get::<ReturnStatement>(id);

        if let Some(expr) = expr {
            self.eval(cx, expr);
        }

        if self.is_any_finally_present() {
            // Pop catch scope if needed
            self.pop_catch_scope(cx);

            let mut reg_offset = -1;
            let mut temp_index_reg = -1;
            if expr.is_some() {
                // Save the object to be returned, can't leave it on the stack
                // because then stack depths wouldn't match when jumping to the
                // finally block at the normal end of the try block
                reg_offset = self.get_register_offset(cx);
                temp_index_reg = self.em.allocate_temp();
                let no_type = cx.no_type();
                let name = type_name(cx, no_type);
                self.em.check_type(cx, &name);
                self.em
                    .store_register(cx, reg_offset + temp_index_reg, TYPE_NONE, Atom::EMPTY);
            }
            // Invoke finally handler
            self.em.call_finally(cx, -1);

            if expr.is_some() {
                // Restore the return value
                self.em
                    .load_register(cx, reg_offset + temp_index_reg, TYPE_NONE);
                // Nuke the temp
                self.em.free_temp(temp_index_reg);
            }
        }
        if expr.is_some() {
            // return value is on stack
            self.em.return_(cx, TYPE_NONE);
        } else {
            // no return value expr
            self.em.return_(cx, TYPE_VOID);
        }

        None
    }

    // java: CodeGenerator.java:3214 evaluate(Context, ThrowStatementNode)
    pub fn throw_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let ThrowStatement { expr, .. } = *cx.ast.get::<ThrowStatement>(id);

        if let Some(expr) = expr {
            self.eval(cx, expr);
        }

        let ignore_throws = self.exception_state.is_some_and(|s| s.ignore_throws);
        if self.is_finally_present() && !ignore_throws {
            // Pop catch scope if needed
            self.pop_catch_scope(cx);

            // Save the object to be thrown, can't leave it on the stack
            // because then stack depths wouldn't match when jumping to the
            // finally block at the normal end of the try block
            let reg_offset = self.get_register_offset(cx);
            let temp_index_reg = self.em.allocate_temp();
            let no_type = cx.no_type();
            let name = type_name(cx, no_type);
            self.em.check_type(cx, &name);
            self.em
                .store_register(cx, reg_offset + temp_index_reg, TYPE_NONE, Atom::EMPTY);

            // Invoke finally handler
            self.em.call_finally(cx, 1);

            // Restore the exception object
            self.em
                .load_register(cx, reg_offset + temp_index_reg, TYPE_NONE);
            // Nuke the temp
            self.em.free_temp(temp_index_reg);
        }

        self.em.throw(cx);

        None
    }

    // java: CodeGenerator.java:3263 evaluate(Context, TryStatementNode)
    pub fn try_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let TryStatement {
            tryblock,
            catchlist,
            finallyblock,
            ..
        } = *cx.ast.get::<TryStatement>(id);

        let inside_finally = self.is_inside_finally();
        let save_exception_state = self.exception_state;
        let mut state = ExceptionState::default();

        // propagate any outer try/finally's since returns/breaks may have to
        // call them as well as this finally
        if let Some(saved) = save_exception_state {
            state.any_finally_present = saved.any_finally_present;
        }
        self.exception_state = Some(state);

        if finallyblock.is_some() {
            self.state_mut().any_finally_present = true;
            self.em.try_(cx, true);
        }

        self.em.try_(cx, false);

        let reg_offset = self.get_register_offset(cx);
        let mut temp_index_reg = -2;

        self.state_mut().ignore_throws = true;
        if let Some(tryblock) = tryblock {
            if inside_finally {
                // We're nested inside a finally, which will have a return
                // index pushed on the stack store it in a register so we don't
                // get an unbalanced stack when jumping past the catch blocks
                temp_index_reg = self.em.allocate_temp();
                let no_type = cx.no_type();
                let name = type_name(cx, no_type);
                self.em.check_type(cx, &name);
                self.em
                    .store_register(cx, reg_offset + temp_index_reg, TYPE_INT, Atom::EMPTY);
            }

            self.eval(cx, tryblock);
        }

        self.em.catch_clauses_begin(cx);

        if let Some(catchlist) = catchlist {
            self.eval(cx, catchlist);
        }

        // This is where the ends of try and catch blocks jump to.
        self.em.catch_clauses_end(cx);

        self.state_mut().ignore_throws = false;

        // Finish up with the inner try block
        self.em.finally_clause_begin();
        self.em.finally_clause_end(cx);

        // Prep for finally block if present
        if let Some(finallyblock) = finallyblock {
            // Jump index
            self.em.push_number(cx, NumberConstant::Int(-1), TYPE_INT);

            self.em.catch_clauses_begin(cx);

            self.state_mut().finally_present = true;
            let FinallyClause { default_catch, .. } = *cx.ast.get::<FinallyClause>(finallyblock);
            let default_catch =
                default_catch.expect("asc: NPE: FinallyClauseNode.default_catch is null");
            self.eval(cx, default_catch);

            self.em.catch_clauses_end(cx);

            self.em.finally_clause_begin();

            self.state_mut().finally_present = false;
            self.state_mut().inside_finally = true;
            self.eval(cx, finallyblock);

            self.em.finally_clause_end(cx);
        }

        if temp_index_reg > -2 {
            // Put the return index back on the stack
            self.em
                .load_register(cx, reg_offset + temp_index_reg, TYPE_INT);
            let int_type = cx.int_type();
            let name = type_name(cx, int_type);
            self.em.check_type(cx, &name);
            // Nuke the temp
            self.em.free_temp(temp_index_reg);
        }

        // Pop exception state
        self.exception_state = save_exception_state;

        None
    }

    /// The current `exceptionState` (set by the enclosing `try`).
    // java: n/a — `exceptionState.x = …` inside the TryStatementNode arm
    fn state_mut(&mut self) -> &mut ExceptionState {
        self.exception_state
            .as_mut()
            .expect("asc: exceptionState is set by the try arm")
    }

    // java: CodeGenerator.java:3363 evaluate(Context, CatchClauseNode)
    pub fn catch_clause(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let CatchClause {
            parameter,
            statements,
            activation,
            ..
        } = *cx.ast.get::<CatchClause>(id);

        let reg_offset = self.get_register_offset(cx);

        // get scope relative offsets
        let obj = activation.expect("asc: NPE: CatchClauseNode.activation is null");
        let bui = scope_builder(cx, obj);
        let var_offset = cx.sema.builders[bui].c.var_offset;

        let mut slot: Option<SlotId> = None;
        let ty: Option<TypeInfoId>;
        let mut qname: Option<QName> = None;

        cx.push_scope(obj);

        if let Some(parameter) =
            parameter.and_then(|p| cx.ast.try_get::<Parameter>(p).map(|p| p.r#ref))
        {
            // get param info
            let r = parameter.expect("asc: NPE: ParameterNode.ref is null");
            slot = reference::get_slot(cx, r, TokenKind::Get as i32);
            ty = slot.and_then(|s| cx.sema.slots[s].ty);

            let public = cx.public_namespace();
            qname = Some(QName::new(Some(public), cx.sema.refs[r].name));
        } else {
            let no_type = cx.no_type();
            ty = Some(asc_sema::types::get_default_type_info(cx.sema, no_type));
        }

        let ty = ty.expect("asc: NPE: catch parameter without a type");
        let tv = cx.sema.type_infos[ty].get_type_value();
        self.em.catch(cx, Some(tv), qname.as_ref());

        // Restore "this" if in a method that uses this
        if self.frame().with_this {
            self.em.load_this(cx);
            self.em.push_scope(cx);
        }

        // Restore scopes
        let first_inner_scope = self.frame().first_inner_scope;
        let n = cx.get_scope_depth() as i32;
        let mut i = first_inner_scope;
        while i < n {
            let builder = scope_builder(cx, cx.scope_at(i));
            if let Some(temp_reg) = cx.sema.builders[builder].c.temp_reg.filter(|&t| t != -1) {
                self.em.load_register(cx, temp_reg + reg_offset, TYPE_NONE);
                if cx.sema.builders[builder].tag() == asc_sema::builder::BuilderTag::With {
                    self.em.push_with(cx);
                } else {
                    self.em.push_scope(cx);
                }
            }
            i += 1;
        }

        // Generate code to push the exception scope's activation object
        let catch_index = self.frame().catch_index;
        self.em.new_catch(cx, catch_index);
        self.em.dup(cx);

        // Store the catch activation object
        let temp_activation_reg = self.em.allocate_temp();
        cx.sema.builders[bui].c.temp_reg = Some(temp_activation_reg);
        self.em
            .store_register(cx, reg_offset + temp_activation_reg, TYPE_NONE, Atom::EMPTY);

        if qname.is_some() {
            self.em.dup(cx);
        }

        self.em.push_scope(cx);

        if qname.is_some() {
            // Store the exception variable
            self.em.swap(cx);
            let slot = slot.expect("asc: NPE: catch parameter without a slot");
            let var_index = cx.sema.slots[slot].get_var_index();
            self.em.store_var(cx, var_index + var_offset);
        }

        self.frame().catch_index += 1;

        if let Some(statements) = statements {
            self.eval(cx, statements);
        }

        if self.is_finally_present() {
            self.em.push_number(cx, NumberConstant::Int(-1), TYPE_INT);
        }

        self.em.pop_scope(cx);
        self.em.free_temp(temp_activation_reg);

        cx.pop_scope();

        None // throw;
    }

    // java: CodeGenerator.java:3475 evaluate(Context, FinallyClauseNode)
    pub fn finally_clause(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let FinallyClause { statements, .. } = *cx.ast.get::<FinallyClause>(id);
        let statements = statements.expect("asc: NPE: FinallyClauseNode.statements is null");
        self.eval(cx, statements);
        None
    }

    // java: CodeGenerator.java:5111 isFinallyPresent()
    pub fn is_finally_present(&self) -> bool {
        self.exception_state.is_some_and(|s| s.finally_present)
    }

    // java: CodeGenerator.java:5116 isAnyFinallyPresent()
    pub fn is_any_finally_present(&self) -> bool {
        self.exception_state.is_some_and(|s| s.any_finally_present)
    }

    // java: CodeGenerator.java:5121 isInsideFinally()
    pub fn is_inside_finally(&self) -> bool {
        self.exception_state.is_some_and(|s| s.inside_finally)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use asc_sema::idx::Atom;
    use asc_sema::session::{Options, Session};
    use asc_syntax::ast::{EmptyStatement, IfStatement, NodeKind};

    use super::*;
    use crate::emitter::AbcEmitter;

    /// Runs `k` with a fresh session, file and generator.
    fn with_cg(
        build: impl FnOnce(&mut Session, asc_sema::idx::FileId) -> NodeId,
    ) -> (Vec<u8>, usize) {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        let id = build(&mut sess, f);
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let mut cg = CodeGenerator::new(&mut em);
        assert!(cg.eval(&mut cx, id).is_none());
        let code = cg.em.ab.code.clone();
        (code, sess.diags.len())
    }

    fn empty(sess: &mut Session, f: asc_sema::idx::FileId) -> NodeId {
        sess.ast
            .alloc(f, 0, NodeKind::EmptyStatement(EmptyStatement))
    }

    /// `while (…)` without a condition: `jump` to the test, `label`, the
    /// test `pushtrue; iftrue` back to the label.
    #[test]
    fn while_without_condition_loops_on_pushtrue() {
        let (code, diags) = with_cg(|sess, f| {
            sess.ast.alloc(
                f,
                0,
                NodeKind::WhileStatement(WhileStatement {
                    expr: None,
                    statement: None,
                    loop_index: 0,
                }),
            )
        });
        assert_eq!(diags, 0);
        assert_eq!(
            code,
            [0x10, 1, 0, 0, 0x09, 0x26, 0x11, 0xfa, 0xff, 0xff],
            "jump +1; label; pushtrue; iftrue -6"
        );
    }

    /// A `do` loop patches its begin jump to the body right away.
    #[test]
    fn do_without_condition_has_the_while_layout() {
        let (code, diags) = with_cg(|sess, f| {
            let body = empty(sess, f);
            sess.ast.alloc(
                f,
                0,
                NodeKind::DoStatement(DoStatement {
                    statements: Some(body),
                    expr: None,
                    loop_index: 0,
                }),
            )
        });
        assert_eq!(diags, 0);
        assert_eq!(code, [0x10, 1, 0, 0, 0x09, 0x26, 0x11, 0xfa, 0xff, 0xff]);
    }

    /// `for (;;) {}`: no temps to free, the while layout.
    #[test]
    fn for_without_clauses_has_the_while_layout() {
        let (code, diags) = with_cg(|sess, f| {
            sess.ast.alloc(
                f,
                0,
                NodeKind::ForStatement(ForStatement {
                    initialize: None,
                    test: None,
                    increment: None,
                    statement: None,
                    is_forin: false,
                    loop_index: 0,
                }),
            )
        });
        assert_eq!(diags, 0);
        assert_eq!(code, [0x10, 1, 0, 0, 0x09, 0x26, 0x11, 0xfa, 0xff, 0xff]);
    }

    /// A condition folded by ConstantEvaluator (`is_true`/`is_false`) emits
    /// only the taken branch, without jumps.
    #[test]
    fn folded_if_emits_only_the_taken_branch() {
        for (is_true, is_false) in [(true, false), (false, true)] {
            let (code, diags) = with_cg(|sess, f| {
                let cond = empty(sess, f);
                let then_actions = sess.ast.alloc(
                    f,
                    0,
                    NodeKind::WhileStatement(WhileStatement {
                        expr: None,
                        statement: None,
                        loop_index: 0,
                    }),
                );
                sess.ast.alloc(
                    f,
                    0,
                    NodeKind::IfStatement(IfStatement {
                        condition: cond,
                        then_actions: Some(then_actions),
                        else_actions: None,
                        is_true,
                        is_false,
                    }),
                )
            });
            assert_eq!(diags, 0);
            let expected: &[u8] = if is_true {
                &[0x10, 1, 0, 0, 0x09, 0x26, 0x11, 0xfa, 0xff, 0xff]
            } else {
                &[]
            };
            assert_eq!(code, expected);
        }
    }

    #[test]
    fn exception_state_queries_default_to_false() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let mut cg = CodeGenerator::new(&mut em);
        assert!(!cg.is_finally_present());
        assert!(!cg.is_any_finally_present());
        assert!(!cg.is_inside_finally());
        cg.exception_state = Some(ExceptionState {
            finally_present: true,
            any_finally_present: true,
            inside_finally: true,
            ignore_throws: false,
        });
        assert!(cg.is_finally_present());
        assert!(cg.is_any_finally_present());
        assert!(cg.is_inside_finally());
    }
}
