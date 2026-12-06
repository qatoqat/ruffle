// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ConstantEvaluator.java (stmt)
//!
//! Owner: WP G3. The `evaluate` arms for `StatementListNode`, `EmptyStatementNode`, `ExpressionStatementNode`, `LabeledStatementNode`, `IfStatementNode`, `SwitchStatementNode`, `CaseLabelNode`, `DoStatementNode`, `WhileStatementNode`, `ForStatementNode`, `WithStatementNode`, `ContinueStatementNode`, `BreakStatementNode`, `ReturnStatementNode`, `ThrowStatementNode`, `TryStatementNode`, `CatchClauseNode`, `FinallyClauseNode`, `SuperStatementNode`, `DefaultXMLNamespaceNode`.
//! Helper functions used only by these arms follow them.

use asc_syntax::ast::query::{self, ScopeBuilder};
use asc_syntax::ast::{
    ArgumentList, CallExpression, CaseLabel, CatchClause, DefaultXmlNamespace, DoStatement,
    ExpressionStatement, FinallyClause, ForStatement, IfStatement, LabeledStatement,
    ReturnStatement, StatementList, SuperStatement, SwitchStatement, ThrowStatement, TryStatement,
    VariableDefinition, WhileStatement, WithStatement,
};
use asc_syntax::token::TokenKind;

use crate::Cx;
use crate::builder::BuilderTag;
use crate::diag::ErrorCode;
use crate::flow::defuse;
use crate::idx::{NodeId, TypeInfoId};
use crate::reference;
use crate::slot::param;
use crate::types::{self, TypeId};
use crate::value::{Value, dispatch};

use super::ConstantEvaluator;
use super::call_member::{
    expected_num_args, no_type_info, no_type_proto, prototype, slot_signature,
};

impl ConstantEvaluator {
    // java: ConstantEvaluator.java:2253 evaluate(Context, StatementListNode)
    pub fn statement_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let mut n = 0;
        while n < cx.ast.get::<StatementList>(id).items.len() {
            let item = cx.ast.get::<StatementList>(id).items[n];
            if !self.doing_method {
                self.doing_method = true;
            }

            if let Some(item) = item {
                // Nodes from imported .abc files have no blocks, though they
                // are synthetic.
                let terminal = cx.ast[item]
                    .block
                    .is_some_and(|b| cx.sema.blocks[b].is_terminal);
                if terminal {
                    // Unreachable: remove it. cn: but keep variable
                    // definitions: declarations within a switch are hoisted
                    // to the top of the switch's statement list although no
                    // path enters their block, and they still need
                    // evaluating (slot typing, compile-time constants).
                    if !cx.ast.is::<VariableDefinition>(item) {
                        let empty = cx.nf(|nf| nf.empty_statement());
                        cx.ast.get_mut::<StatementList>(id).items[n] = Some(empty);
                    }
                } else {
                    self.eval(cx, item);
                }
            }
            n += 1;
        }

        Some(Value::Obj(cx.sema.b.undefined))
    }

    // java: ConstantEvaluator.java:2326 evaluate(Context, EmptyStatementNode)
    pub fn empty_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = id;
        no_type_proto(cx)
    }

    // java: ConstantEvaluator.java:2331 evaluate(Context, ExpressionStatementNode)
    pub fn expression_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let es = *cx.ast.get::<ExpressionStatement>(id);
        let result = self.eval(cx, es.expr);
        let mut ty = match result {
            Some(v) => dispatch::get_type(cx, v),
            None => Some(no_type_info(cx)),
        };
        let expected = es.expected_type.map(|o| {
            let t = cx.sema.as_type(o);
            default_ti(cx, t)
        });
        let e = cx.coerce(es.expr, &mut ty, expected, false, false);
        cx.ast.get_mut::<ExpressionStatement>(id).expr = e;

        // Expression statements define the completion value (cv). Update
        // the reaching definitions.
        let kill = defuse::get_kill_bits(cx.ast, cx.sema, id);
        let gen_bits = defuse::get_gen_bits(cx.ast, cx.sema, id);
        self.reset_rch_bits(cx, kill.as_ref(), gen_bits.as_ref());

        result
    }

    // java: ConstantEvaluator.java:2351 evaluate(Context, LabeledStatementNode)
    pub fn labeled_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if let Some(statement) = cx.ast.get::<LabeledStatement>(id).statement {
            self.eval(cx, statement);
        }
        no_type_proto(cx)
    }

    // java: ConstantEvaluator.java:2361 evaluate(Context, IfStatementNode)
    pub fn if_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let node = *cx.ast.get::<IfStatement>(id);
        if node.is_true {
            if let Some(t) = node.then_actions {
                self.eval(cx, t);
            }
        } else if node.is_false {
            if let Some(e) = node.else_actions {
                self.eval(cx, e);
            }
        } else {
            let c = self.coerce_condition(cx, node.condition);
            cx.ast.get_mut::<IfStatement>(id).condition = c;
            if let Some(t) = node.then_actions {
                self.eval(cx, t);
            }
            if let Some(e) = node.else_actions {
                self.eval(cx, e);
            }
        }
        no_type_proto(cx)
    }

    // java: ConstantEvaluator.java:2400 evaluate(Context, SwitchStatementNode)
    pub fn switch_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let node = *cx.ast.get::<SwitchStatement>(id);
        if let Some(expr) = node.expr {
            let val = self.eval(cx, expr);
            let mut ty = value_type_or_any(cx, val);
            let no_type = cx.no_type();
            let expected = default_ti(cx, no_type);
            let e = cx.coerce(expr, &mut ty, Some(expected), false, false);
            cx.ast.get_mut::<SwitchStatement>(id).expr = Some(e);
        }
        if let Some(statements) = node.statements {
            self.eval(cx, statements);
        }
        no_type_proto(cx)
    }

    // java: ConstantEvaluator.java:2417 evaluate(Context, CaseLabelNode)
    pub fn case_label(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if let Some(label) = cx.ast.get::<CaseLabel>(id).label {
            self.eval(cx, label);
        }
        no_type_proto(cx)
    }

    // java: ConstantEvaluator.java:2429 evaluate(Context, DoStatementNode)
    pub fn do_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let node = *cx.ast.get::<DoStatement>(id);
        if let Some(expr) = node.expr {
            let e = self.coerce_condition(cx, expr);
            cx.ast.get_mut::<DoStatement>(id).expr = Some(e);
        }
        if let Some(statements) = node.statements {
            self.eval(cx, statements);
        }
        no_type_proto(cx)
    }

    // java: ConstantEvaluator.java:2444 evaluate(Context, WhileStatementNode)
    pub fn while_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let node = *cx.ast.get::<WhileStatement>(id);
        if let Some(statement) = node.statement {
            self.eval(cx, statement);
        }
        if let Some(expr) = node.expr {
            // Coerce the condition expression to native bool.
            let e = self.coerce_condition(cx, expr);
            cx.ast.get_mut::<WhileStatement>(id).expr = Some(e);
        }
        no_type_proto(cx)
    }

    // java: ConstantEvaluator.java:2462 evaluate(Context, ForStatementNode)
    pub fn for_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let node = *cx.ast.get::<ForStatement>(id);
        if let Some(mut init) = node.initialize {
            if query::is_definition(cx.ast, init) {
                let scope = scope_builder(cx);
                let es = cx.nf(|nf| query::initializer_statement(nf, init, scope));
                init = cx
                    .ast
                    .try_get::<ExpressionStatement>(es)
                    .expect("asc: ClassCastException: for initializer is not an ExpressionStatementNode")
                    .expr;
                cx.ast.get_mut::<ForStatement>(id).initialize = Some(init);
            }
            self.eval(cx, init);
            query::void_result(cx.ast, init);
        }
        if let Some(statement) = node.statement {
            self.eval(cx, statement);
        }
        if let Some(increment) = node.increment {
            self.eval(cx, increment);
            query::void_result(cx.ast, increment);
        }
        if let Some(test) = node.test {
            // Coerce the condition expression to native bool.
            let t = self.coerce_condition(cx, test);
            cx.ast.get_mut::<ForStatement>(id).test = Some(t);
        }
        no_type_proto(cx)
    }

    // java: ConstantEvaluator.java:2494 evaluate(Context, WithStatementNode)
    pub fn with_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let node = *cx.ast.get::<WithStatement>(id);
        if let Some(expr) = node.expr {
            self.eval(cx, expr);
        }

        if let Some(statement) = node.statement {
            let activation = node
                .activation
                .expect("asc: NPE: WithStatementNode.activation is null");
            cx.push_scope(activation);

            let saved_in_with = self.in_with;
            self.in_with = true;

            let save_with_depth = cx.sema.statics.with_depth;
            cx.sema.statics.with_depth = cx.get_scopes().len() as i32 - 1;

            self.eval(cx, statement);

            self.in_with = saved_in_with;

            cx.sema.statics.with_depth = save_with_depth;

            cx.pop_scope();
        }

        no_type_proto(cx)
    }

    // java: ConstantEvaluator.java:2523 evaluate(Context, ContinueStatementNode)
    pub fn continue_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = id;
        no_type_proto(cx)
    }

    // java: ConstantEvaluator.java:2528 evaluate(Context, BreakStatementNode)
    pub fn break_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = id;
        no_type_proto(cx)
    }

    // java: ConstantEvaluator.java:2533 evaluate(Context, ReturnStatementNode)
    pub fn return_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let node = *cx.ast.get::<ReturnStatement>(id);
        let pos = query::pos(cx.ast, id);
        if let Some(expr) = node.expr {
            let val = self.eval(cx, expr);
            let mut ty = match val {
                Some(v) => dispatch::get_type(cx, v),
                None => None,
            };
            let return_type = return_type(self);
            let return_tv = cx.sema.type_infos[return_type].get_type_value();
            let void_type = cx.void_type();
            if return_tv == void_type {
                if ty.is_none_or(|t| cx.sema.type_infos[t].get_type_value() != void_type) {
                    cx.error(pos, ErrorCode::ReturnTypeMustBeUndefined, &[]);
                }
                // etierney 7/7/05: don't null the expression; it may have
                // side effects and so should still be evaluated (bug 108487).
                return cx.sema.type_data(void_type).prototype.map(Value::Obj);
            }
            if ty.is_some_and(|t| cx.sema.type_infos[t].get_type_value() == void_type)
                && return_tv != cx.no_type()
                && query::is_synthetic(cx.ast, id)
                && cx.use_static_semantics()
            {
                // Error on the missing return, not the type mismatch error
                // coerce would cause below.
                cx.error(pos, ErrorCode::MustReturnValue, &[]);
            } else {
                let e = cx.coerce(expr, &mut ty, Some(return_type), false, false);
                cx.ast.get_mut::<ReturnStatement>(id).expr = Some(e);
            }
        } else {
            // If a return type is required, signal an error.
            if cx.use_static_semantics()
                && let Some(rt) = self.return_type
                && cx.sema.type_infos[rt].get_type_value() != cx.void_type()
                && cx.sema.type_infos[rt].get_type_value() != cx.no_type()
            {
                cx.error(pos, ErrorCode::MustReturnValue, &[]);
            }
        }
        let return_type = return_type(self);
        prototype(cx, return_type)
    }

    // java: ConstantEvaluator.java:3454 evaluate(Context, ThrowStatementNode)
    pub fn throw_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if let Some(expr) = cx.ast.get::<ThrowStatement>(id).expr {
            self.eval(cx, expr);
        }
        no_type_proto(cx)
    }

    // java: ConstantEvaluator.java:3463 evaluate(Context, TryStatementNode)
    pub fn try_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let node = *cx.ast.get::<TryStatement>(id);
        if let Some(t) = node.tryblock {
            self.eval(cx, t);
        }
        if let Some(c) = node.catchlist {
            self.eval(cx, c);
        }
        if let Some(f) = node.finallyblock {
            self.eval(cx, f);
        }
        no_type_proto(cx)
    }

    // java: ConstantEvaluator.java:3480 evaluate(Context, CatchClauseNode)
    pub fn catch_clause(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let node = *cx.ast.get::<CatchClause>(id);
        let activation = node
            .activation
            .expect("asc: NPE: CatchClauseNode.activation is null");
        cx.push_scope(activation);

        if let Some(p) = node.parameter {
            self.eval(cx, p);
        }
        if let Some(s) = node.statements {
            // Evaluate the statements.
            self.eval(cx, s);
        }

        cx.pop_scope();

        no_type_proto(cx)
    }

    // java: ConstantEvaluator.java:3499 evaluate(Context, FinallyClauseNode)
    pub fn finally_clause(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let node = *cx.ast.get::<FinallyClause>(id);
        let default_catch = node
            .default_catch
            .expect("asc: NPE: FinallyClauseNode.default_catch is null");
        self.eval(cx, default_catch);
        if let Some(s) = node.statements {
            self.eval(cx, s);
        }
        no_type_proto(cx)
    }

    // java: ConstantEvaluator.java:3990 evaluate(Context, SuperStatementNode)
    pub fn super_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let node = *cx.ast.get::<SuperStatement>(id);
        let mut slot = None;

        if let Some(baseobj) = node.baseobj {
            let name = cx.atoms.intern("$construct");
            let public = cx.public_namespace();
            let r =
                reference::new_single_ns(cx, Some(baseobj), name, public, TokenKind::Get as i32);
            slot = reference::get_slot(cx, r, TokenKind::Empty as i32);
            reference::get_type(cx, r, TokenKind::Empty as i32);

            // cn: if the base class has no explicit constructor, decl_styles
            // is never initialized. Initialize it now to detect a wrong
            // number of arguments.
            if let Some(s) = slot
                && cx.sema.slots[s].types.is_empty()
                && cx.sema.slots[s]
                    .get_decl_styles()
                    .is_none_or(<[u8]>::is_empty)
            {
                let void_type = cx.void_type();
                let void_ti = default_ti(cx, void_type);
                let s = &mut cx.sema.slots[s];
                s.add_decl_style(param::PARAM_VOID);
                s.add_type(void_ti);
            }
        }

        let call = node
            .call
            .expect("asc: NPE: SuperStatementNode.call is null");
        let args = cx.ast.get::<CallExpression>(call).args;
        if let Some(args) = args {
            if let Some(s) = slot {
                let (types, styles) = slot_signature(cx, s);
                let a = cx.ast.get_mut::<ArgumentList>(args);
                a.expected_types = types;
                a.decl_styles = styles;
            }

            self.eval(cx, args);
        } else if cx.use_static_semantics()
            && let Some(s) = slot
            && let Some(styles) = cx.sema.slots[s].get_decl_styles()
            && !styles.is_empty()
            && styles[0] == param::PARAM_REQUIRED
        {
            let expected = expected_num_args(styles);
            let pos = query::pos(cx.ast, id);
            cx.error(pos, ErrorCode::WrongNumberOfArguments, &[&expected]);
        }
        Some(Value::Obj(cx.sema.b.undefined))
    }

    // java: ConstantEvaluator.java:4172 evaluate(Context, DefaultXMLNamespaceNode)
    pub fn default_xml_namespace(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if let Some(expr) = cx.ast.get::<DefaultXmlNamespace>(id).expr {
            let val = self.eval(cx, expr);
            cx.ast.get_mut::<DefaultXmlNamespace>(id).r#ref = val.and_then(Value::as_ref);
        }
        None
    }

    /// Evaluate a loop or `if` condition and coerce it explicitly to
    /// `Boolean`; returns the (possibly new) condition node.
    // java: n/a — the condition coercion shared by ConstantEvaluator.java:2382, :2433, :2455, :2486
    fn coerce_condition(&mut self, cx: &mut Cx, cond: NodeId) -> NodeId {
        let val = self.eval(cx, cond);
        let mut ty = value_type_or_any(cx, val);
        let boolean = cx.boolean_type();
        let expected = default_ti(cx, boolean);
        cx.coerce(cond, &mut ty, Some(expected), true, false)
    }
}

// ---- helpers (Rust only) ----

/// `return_type`, where Java dereferences it.
// java: n/a — `return_type.xxx()` with Java's NPE
fn return_type(ce: &ConstantEvaluator) -> TypeInfoId {
    ce.return_type
        .expect("asc: NPE: ConstantEvaluator.return_type is null")
}

/// `val != null ? val.getType(cx) : cx.noType().getDefaultTypeInfo()`.
// java: n/a — repeated expression of the statement arms
fn value_type_or_any(cx: &mut Cx, val: Option<Value>) -> Option<TypeInfoId> {
    match val {
        Some(v) => dispatch::get_type(cx, v),
        None => Some(no_type_info(cx)),
    }
}

/// `t.getDefaultTypeInfo()` (the `TypeValue` overloads of `cx.coerce`).
// java: n/a — `TypeValue.getDefaultTypeInfo()` (TypeValue.java:259)
fn default_ti(cx: &mut Cx, t: TypeId) -> TypeInfoId {
    types::get_default_type_info(cx.sema, t)
}

/// What `initializerStatement` asks of `cx.scope().builder`
/// (`CatchBuilder` extends `ActivationBuilder`).
// java: n/a — the `instanceof` tests of FunctionDefinitionNode.java:88
fn scope_builder(cx: &Cx) -> ScopeBuilder {
    let scope = cx.scope();
    match cx.sema.objects[scope]
        .builder
        .map(|b| cx.sema.builder_tag(b))
    {
        Some(BuilderTag::Activation | BuilderTag::Catch) => ScopeBuilder::Activation,
        Some(BuilderTag::Class | BuilderTag::Instance) => ScopeBuilder::ClassOrInstance,
        _ => ScopeBuilder::Other,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use asc_syntax::ast::{EmptyStatement, LiteralString, NodeKind, NodeTag};
    use asc_syntax::diag::DiagCode;

    use super::*;
    use crate::flow::graph::Block;
    use crate::idx::{FileId, ObjId};
    use crate::session::{Options, Session};

    /// A ConstantEvaluator over a file with the global object built.
    fn setup(cx: &mut Cx) -> ConstantEvaluator {
        let f = cx.get_id();
        cx.ast.nf.set_context(f);
        let gb = cx.sema.new_builder(crate::builder::global::new());
        let global = crate::object::new_built(cx, gb, None);
        cx.push_scope(global);
        ConstantEvaluator::new(cx)
    }

    fn string(cx: &mut Cx, f: FileId, pos: i32) -> NodeId {
        let value = cx.atoms.intern("s");
        cx.ast.alloc(
            f,
            pos,
            NodeKind::LiteralString(LiteralString {
                value,
                delimiter: Default::default(),
                void_result: false,
            }),
        )
    }

    fn errors(cx: &Cx) -> Vec<DiagCode> {
        cx.diags.iter().map(|d| d.code).collect()
    }

    #[test]
    fn statement_list_drops_unreachable_statements() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        let mut cx = sess.cx(f);
        let mut ce = setup(&mut cx);

        let dead = cx.sema.blocks.push(Block {
            is_terminal: true,
            ..Block::new()
        });
        let live = string(&mut cx, f, 1);
        let gone = string(&mut cx, f, 2);
        cx.ast[gone].block = Some(dead);
        let list = cx.ast.alloc(
            f,
            1,
            NodeKind::StatementList(Box::new(StatementList {
                items: vec![Some(live), None, Some(gone)],
                ..StatementList::default()
            })),
        );

        let v = ce.statement_list(&mut cx, list);
        assert_eq!(v, Some(Value::Obj(cx.sema.b.undefined)));
        assert!(ce.doing_method);
        let items = cx.ast.get::<StatementList>(list).items.clone();
        assert_eq!(items[0], Some(live));
        assert_eq!(items[1], None);
        let empty = items[2].expect("replaced");
        assert_eq!(cx.ast.tag(empty), NodeTag::EmptyStatement);
        assert!(cx.diags.is_empty(), "{:?}", errors(&cx));
    }

    #[test]
    fn if_condition_is_coerced_to_boolean() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        let mut cx = sess.cx(f);
        let mut ce = setup(&mut cx);

        let cond = string(&mut cx, f, 1);
        let then = string(&mut cx, f, 2);
        let node = cx.ast.alloc(
            f,
            1,
            NodeKind::IfStatement(IfStatement {
                condition: cond,
                then_actions: Some(then),
                else_actions: None,
                is_true: false,
                is_false: false,
            }),
        );
        ce.if_statement(&mut cx, node);
        let c = cx.ast.get::<IfStatement>(node).condition;
        assert_ne!(c, cond);
        assert_eq!(cx.ast.tag(c), NodeTag::Coerce);
        assert!(cx.diags.is_empty(), "{:?}", errors(&cx));

        // A condition FlowAnalyzer folded to true is not evaluated.
        let cond2 = string(&mut cx, f, 1);
        let node2 = cx.ast.alloc(
            f,
            1,
            NodeKind::IfStatement(IfStatement {
                condition: cond2,
                then_actions: None,
                else_actions: None,
                is_true: true,
                is_false: false,
            }),
        );
        ce.if_statement(&mut cx, node2);
        assert_eq!(cx.ast.get::<IfStatement>(node2).condition, cond2);
    }

    #[test]
    fn return_value_from_a_void_function_is_an_error() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        let mut cx = sess.cx(f);
        let mut ce = setup(&mut cx);
        let void_type = cx.void_type();
        ce.return_type = Some(default_ti(&mut cx, void_type));

        let expr = string(&mut cx, f, 4);
        let ret = cx.ast.alloc(
            f,
            4,
            NodeKind::ReturnStatement(ReturnStatement {
                expr: Some(expr),
                finally_inserted: false,
            }),
        );
        let v = ce.return_statement(&mut cx, ret);
        assert_eq!(v, cx.sema.type_data(void_type).prototype.map(Value::Obj));
        assert_eq!(
            errors(&cx),
            vec![DiagCode::Error(ErrorCode::ReturnTypeMustBeUndefined)]
        );
        // The expression is kept (it may have side effects).
        assert_eq!(cx.ast.get::<ReturnStatement>(ret).expr, Some(expr));
    }

    #[test]
    fn missing_return_value_is_an_error_in_strict_mode() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        let mut cx = sess.cx(f);
        cx.sema.statics.use_static_semantics = true;
        let mut ce = setup(&mut cx);
        let string_type = cx.string_type();
        ce.return_type = Some(default_ti(&mut cx, string_type));

        let ret = cx.ast.alloc(
            f,
            4,
            NodeKind::ReturnStatement(ReturnStatement {
                expr: None,
                finally_inserted: false,
            }),
        );
        ce.return_statement(&mut cx, ret);
        assert_eq!(
            errors(&cx),
            vec![DiagCode::Error(ErrorCode::MustReturnValue)]
        );
    }

    #[test]
    fn with_statement_restores_its_state() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        let mut cx = sess.cx(f);
        let mut ce = setup(&mut cx);
        let activation: ObjId = crate::object::new_plain(cx.sema);
        let body = cx.ast.alloc(f, 2, NodeKind::EmptyStatement(EmptyStatement));
        let expr = string(&mut cx, f, 1);
        let node = cx.ast.alloc(
            f,
            1,
            NodeKind::WithStatement(WithStatement {
                expr: Some(expr),
                statement: Some(body),
                activation: Some(activation),
            }),
        );
        let depth = cx.get_scopes().len();
        ce.with_statement(&mut cx, node);
        assert!(!ce.in_with);
        assert_eq!(cx.sema.statics.with_depth, -1);
        assert_eq!(cx.get_scopes().len(), depth);
    }
}
