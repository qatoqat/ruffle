// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Unit tests of the FlowAnalyzer statement and variable arms (WP F3).
//! The scenarios set up the analyzer state that `evaluate(ProgramNode)`
//! creates for a script (one global scope, an open namespace, empty
//! unresolved sets) and check hoisting, loop indices, the completion value
//! and the variable slots against what FlowAnalyzer.java does.

use std::path::PathBuf;

use asc_syntax::ast::{
    BreakStatement, ContinueStatement, ExpressionStatement, IfStatement, StatementList,
    SwitchStatement, VariableBinding, WithStatement,
};
use asc_syntax::diag::DiagCode;

use super::*;
use crate::flow::graph::FlowGraph;
use crate::idx::FileId;
use crate::names::Multinames;
use crate::namespace::NsId;
use crate::passes::super_ctx::SUPER_ERROR;
use crate::session::{Options, Session};
use crate::slot::SlotFlags;

fn session() -> (Session, FileId) {
    let mut sess = Session::new(Options::default());
    let f = sess.add_file(PathBuf::from("a.as"));
    (sess, f)
}

/// The global object as `Compiler.compile` creates it, pushed as the only
/// scope, and the analyzer state of a script body: `ns` is the default,
/// used and open-definition namespace.
fn setup(cx: &mut Cx) -> (FlowAnalyzer, ObjId, NsId) {
    let f = cx.get_id();
    cx.ast.nf.set_context(f);
    let gb = cx.sema.new_builder(builder::global::new());
    let global = object::new_built(cx, gb, None);
    cx.push_scope(global);

    let mut fa = FlowAnalyzer::new(FlowGraph::new(cx, Atom::EMPTY));
    let ns = cx.public_namespace();
    let used = cx.ast.new_ns_list();
    cx.ast.ns_lists[used].push(ns.obj());
    fa.usednamespaces_sets.push(used);
    let used_def = cx.ast.new_ns_list();
    cx.ast.ns_lists[used_def].push(ns.obj());
    fa.used_def_namespaces_sets.push(used_def);
    let imported = cx.sema.multinames.push(Multinames::new());
    fa.importednames_sets.push(imported);
    fa.default_namespaces.push(ns);
    for sets in [
        &mut fa.rt_unresolved_sets,
        &mut fa.ns_unresolved_sets,
        &mut fa.ce_unresolved_sets,
        &mut fa.body_unresolved_sets,
        &mut fa.fa_unresolved_sets,
    ] {
        sets.push(cx.ast.new_ref_set());
    }
    fa.region_name_stack.push(Atom::EMPTY);
    fa.fun_name_stack.push(Atom::EMPTY);
    fa.max_params_stack.push(0);
    fa.max_locals_stack.push(0);
    fa.max_temps_stack.push(0);
    fa.this_contexts.push(GLOBAL_THIS);
    fa.super_context.push(SUPER_ERROR);
    (fa, global, ns)
}

/// `setup` plus an open method (statements outside a statement list).
fn setup_in_method(cx: &mut Cx) -> (FlowAnalyzer, ObjId, NsId) {
    let (mut fa, global, ns) = setup(cx);
    fa.start_method(cx, Atom::EMPTY, 0, 0, 0, false, 0);
    (fa, global, ns)
}

fn diags(cx: &Cx) -> Vec<(DiagCode, Option<u32>)> {
    cx.diags.iter().map(|d| (d.code, d.pos)).collect()
}

fn assert_no_diags(cx: &Cx) {
    let all: Vec<_> = cx.diags.iter().map(|d| d.message.clone()).collect();
    assert!(all.is_empty(), "unexpected diagnostics: {all:?}");
}

/// `var x = 1;` (an untyped, unattributed binding) at `pos`.
fn var_x(cx: &mut Cx, pos: i32) -> (NodeId, NodeId) {
    let x = cx.atoms.intern("x");
    cx.nf(|nf| {
        let ident = nf.identifier(x, pos + 4);
        let ti = nf.typed_identifier(ident, None, pos + 4);
        let one = nf.literal_number_int(1, pos + 8);
        let vb = nf.variable_binding(None, TokenKind::Var, ti, Some(one), pos + 4);
        let list = nf.list(None, Some(vb), pos + 4);
        let vd = nf.variable_definition(None, TokenKind::Var, list, pos);
        (vd, vb)
    })
}

fn expr_stmt(cx: &mut Cx, pos: i32) -> NodeId {
    cx.nf(|nf| {
        let one = nf.literal_number_int(1, pos);
        let list = nf.list(None, Some(one), pos);
        nf.expression_statement(list, pos)
    })
}

#[test]
fn var_definition_is_hoisted_and_its_initializer_stays_in_place() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let (mut fa, global, ns) = setup(&mut cx);
    let (vd, vb) = var_x(&mut cx, 10);
    let sl = cx.nf(|nf| nf.statement_list(None, Some(vd), 10));

    assert_eq!(fa.eval(&mut cx, sl), None);
    assert_no_diags(&cx);

    // [def, init]: the definition is put at the head of the block, and the
    // initializer (a var statement) replaced it.
    let items = cx.ast.get::<StatementList>(sl).items.clone();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0], Some(vd));
    let init = items[1].expect("an initializer");
    assert!(cx.ast.get::<ExpressionStatement>(init).is_var_stmt);
    assert!(
        fa.es.doing_method,
        "the first non-definition starts the method"
    );

    // The variable is a slot of the global object, named in `ns`.
    let x = cx.atoms.intern("x");
    assert!(object::has_name(&mut cx, global, GET_TOKEN, x, ns));
    let r = cx
        .ast
        .get::<VariableBinding>(vb)
        .r#ref
        .expect("a reference");
    assert_eq!(cx.sema.refs[r].name, x);
    let index = object::get_slot_index(&mut cx, global, GET_TOKEN, x, Some(ns));
    let slot = object::get_slot(&mut cx, global, index).expect("a slot");
    // A top-level definition has no block yet, and it has an initializer.
    assert!(!cx.sema.slots[slot].flags.contains(SlotFlags::NEEDS_INIT));
    assert!(!cx.sema.slots[slot].flags.contains(SlotFlags::CONST));
    let debug_name = cx.ast.get::<VariableBinding>(vb).debug_name;
    assert_eq!(
        debug_name.map(|a| cx.atoms.str(a).to_owned()),
        Some("x".to_owned())
    );
}

#[test]
fn a_second_binding_of_the_same_name_reuses_the_slot() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let (mut fa, global, ns) = setup(&mut cx);
    let (vd1, _) = var_x(&mut cx, 10);
    let (vd2, _) = var_x(&mut cx, 30);
    let sl = cx.nf(|nf| {
        let sl = nf.statement_list(None, Some(vd1), 10);
        nf.statement_list(Some(sl), Some(vd2), 30)
    });
    let slots_before = cx.sema.objects[global].slots.len();

    fa.eval(&mut cx, sl);
    // An ed.3 redeclaration in the global scope is allowed.
    assert_no_diags(&cx);
    assert_eq!(cx.sema.objects[global].slots.len(), slots_before + 1);
    let x = cx.atoms.intern("x");
    assert!(object::has_name(&mut cx, global, GET_TOKEN, x, ns));
    // [vd1, vd2, init1, init2]
    let items = &cx.ast.get::<StatementList>(sl).items;
    assert_eq!(&items[..2], &[Some(vd1), Some(vd2)]);
}

#[test]
fn the_last_expression_statement_defines_the_completion_value() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let (mut fa, global, _) = setup(&mut cx);
    let es1 = expr_stmt(&mut cx, 1);
    let es2 = expr_stmt(&mut cx, 5);
    let sl = cx.nf(|nf| {
        let sl = nf.statement_list(None, Some(es1), 1);
        nf.statement_list(Some(sl), Some(es2), 5)
    });

    fa.eval(&mut cx, sl);
    assert_no_diags(&cx);
    assert_eq!(fa.endpoint_dominator, Some(es2));
    assert!(fa.define_cv);

    // es1 discards its value; es2 is a def of _cv.
    let s1 = *cx.ast.get::<ExpressionStatement>(es1);
    assert_eq!(s1.gen_bits, None);
    let void = cx.void_type();
    assert_eq!(s1.expected_type, Some(void.obj()));
    let s2 = *cx.ast.get::<ExpressionStatement>(es2);
    assert!(s2.gen_bits.is_some());
    assert_eq!(s2.expected_type, None);
    let cv = object::get_slot(&mut cx, global, SLOT_GLOBAL_CV).expect("_cv");
    assert!(cx.sema.slots[cv].def_bits.is_some());
}

#[test]
fn plain_break_and_continue_target_the_innermost_loop() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let (mut fa, _, _) = setup_in_method(&mut cx);
    let (brk, cont, w) = cx.nf(|nf| {
        let brk = nf.break_statement(None, 3);
        let cont = nf.continue_statement(None, 4);
        let body = nf.statement_list(None, Some(brk), 3);
        let body = nf.statement_list(Some(body), Some(cont), 4);
        let w = nf.while_statement(None, Some(body), 1);
        (brk, cont, w)
    });

    fa.eval(&mut cx, w);
    assert_no_diags(&cx);
    assert_eq!(cx.ast.get::<BreakStatement>(brk).loop_index, 0);
    assert_eq!(cx.ast.get::<ContinueStatement>(cont).loop_index, 0);
    assert_eq!(cx.ast.get::<WhileStatement>(w).loop_index, 0);
    assert_eq!((fa.loop_index, fa.inside_loop), (0, 0));
    assert!(fa.fg.break_addrs.is_empty() && fa.fg.continue_addrs.is_empty());
}

#[test]
fn break_and_continue_without_a_target_are_errors() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let (mut fa, _, _) = setup_in_method(&mut cx);
    let brk = cx.nf(|nf| nf.break_statement(None, 7));
    let cont = cx.nf(|nf| nf.continue_statement(None, 9));

    fa.eval(&mut cx, brk);
    fa.eval(&mut cx, cont);
    assert_eq!(cx.ast.get::<BreakStatement>(brk).loop_index, -1);
    assert_eq!(cx.ast.get::<ContinueStatement>(cont).loop_index, -1);
    assert_eq!(
        diags(&cx),
        vec![
            (DiagCode::Error(ErrorCode::BreakHasNoTarget), Some(7)),
            (DiagCode::Error(ErrorCode::ContinueHasNoTarget), Some(9)),
        ]
    );
}

#[test]
fn nested_loops_get_increasing_loop_indices() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let (mut fa, _, _) = setup_in_method(&mut cx);
    let (inner_brk, inner, outer) = cx.nf(|nf| {
        let brk = nf.break_statement(None, 5);
        let inner = nf.do_statement(Some(brk), None, 4);
        let outer = nf.for_statement(None, None, None, Some(inner), false, 1);
        (brk, inner, outer)
    });

    fa.eval(&mut cx, outer);
    assert_no_diags(&cx);
    // `for_statement` may wrap the loop; find the inner do statement's index.
    assert_eq!(
        cx.ast.get::<asc_syntax::ast::DoStatement>(inner).loop_index,
        1
    );
    assert_eq!(cx.ast.get::<BreakStatement>(inner_brk).loop_index, 1);
    assert_eq!((fa.loop_index, fa.inside_loop), (0, 0));
}

#[test]
fn switch_without_default_gets_one_and_restores_its_state() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let (mut fa, _, _) = setup_in_method(&mut cx);
    let (brk, sw) = cx.nf(|nf| {
        let e = nf.literal_number_int(1, 8);
        let e = nf.list(None, Some(e), 8);
        let one = nf.literal_number_int(1, 15);
        let case = nf.case_label(Some(one), 10);
        let brk = nf.break_statement(None, 18);
        let body = nf.statement_list(None, Some(case), 10);
        let body = nf.statement_list(Some(body), Some(brk), 18);
        (brk, nf.switch_statement(Some(e), Some(body), 1))
    });

    fa.eval(&mut cx, sw);
    assert_no_diags(&cx);
    assert_eq!(cx.ast.get::<SwitchStatement>(sw).loop_index, 0);
    assert_eq!(cx.ast.get::<BreakStatement>(brk).loop_index, 0);
    assert!(fa.case_exprs.is_empty());
    assert_eq!((fa.loop_index, fa.inside_switch), (0, 0));
    assert!(fa.fg.case_addrs.is_empty() && fa.fg.break_addrs.is_empty());
}

#[test]
fn a_second_default_label_is_an_error() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let (mut fa, _, _) = setup_in_method(&mut cx);
    let sw = cx.nf(|nf| {
        let e = nf.literal_number_int(1, 8);
        let e = nf.list(None, Some(e), 8);
        let d1 = nf.case_label(None, 10);
        let d2 = nf.case_label(None, 20);
        let body = nf.statement_list(None, Some(d1), 10);
        let body = nf.statement_list(Some(body), Some(d2), 20);
        nf.switch_statement(Some(e), Some(body), 1)
    });

    fa.eval(&mut cx, sw);
    assert_eq!(
        diags(&cx),
        vec![(DiagCode::Error(ErrorCode::MultipleSwitchDefaults), Some(20))]
    );
}

#[test]
fn if_with_a_constant_condition_compiles_out_the_dead_branch() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let (mut fa, _, _) = setup_in_method(&mut cx);
    let blocks_before = fa.fg.blocks.len();
    let iff = cx.nf(|nf| {
        let t = nf.literal_boolean(false, 4);
        let test = nf.list(None, Some(t), 4);
        let then = expr_stmt_nf(nf, 10);
        let els = expr_stmt_nf(nf, 20);
        nf.if_statement(test, Some(then), Some(els), 1)
    });

    fa.eval(&mut cx, iff);
    assert_no_diags(&cx);
    let n = *cx.ast.get::<IfStatement>(iff);
    assert!(!n.is_true && n.is_false);
    // No flow-graph blocks were made for the branches.
    assert_eq!(fa.fg.blocks.len(), blocks_before);
}

fn expr_stmt_nf(nf: &mut asc_syntax::ast::factory::Nf<'_>, pos: i32) -> NodeId {
    let one = nf.literal_number_int(1, pos);
    let list = nf.list(None, Some(one), pos);
    nf.expression_statement(list, pos)
}

#[test]
fn return_from_the_global_init_is_an_error() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let (mut fa, _, _) = setup_in_method(&mut cx);
    fa.super_context.push(SUPER_STATEMENT);
    let ret = cx.nf(|nf| nf.return_statement(None, 4));

    fa.eval(&mut cx, ret);
    assert_eq!(
        diags(&cx),
        vec![(
            DiagCode::Error(ErrorCode::CannotReturnFromGlobalInit),
            Some(4)
        )]
    );
    // After a return, super() is no longer allowed.
    assert_eq!(fa.super_context.last(), Some(&SUPER_ERROR2));
}

#[test]
fn a_synthetic_throw_does_not_end_the_block() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let (mut fa, _, _) = setup_in_method(&mut cx);
    let synthetic = cx.nf(|nf| nf.throw_statement(None, -1));
    let real = cx.nf(|nf| nf.throw_statement(None, 6));

    let before = fa.fg.cur_block;
    fa.eval(&mut cx, synthetic);
    assert_eq!(fa.fg.cur_block, before);
    fa.eval(&mut cx, real);
    assert!(fa.fg.cur_block > before);
    assert_no_diags(&cx);
}

#[test]
fn with_pushes_a_scope_for_its_body_only() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let (mut fa, global, _) = setup_in_method(&mut cx);
    let w = cx.nf(|nf| {
        let e = nf.literal_number_int(1, 6);
        let e = nf.list(None, Some(e), 6);
        let body = expr_stmt_nf(nf, 10);
        nf.with_statement(Some(e), Some(body), 1)
    });

    fa.eval(&mut cx, w);
    assert_no_diags(&cx);
    let activation = cx
        .ast
        .get::<WithStatement>(w)
        .activation
        .expect("a with scope");
    assert_ne!(activation, global);
    let bui = cx.sema.objects[activation].builder.expect("a builder");
    assert_eq!(cx.sema.builder_tag(bui), BuilderTag::With);
    assert_eq!(cx.get_scopes(), &[global]);
    assert_eq!(cx.sema.statics.with_depth, -1);
}
