// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Unit tests for the FlowAnalyzer expression arms (WP F2).

use std::path::PathBuf;

use asc_syntax::ast::{GetExpression, Identifier, List, MemberExpression, Selector, query};
use asc_syntax::diag::DiagCode;

use super::*;
use crate::flow::graph::FlowGraph;
use crate::idx::{Atom, FileId};
use crate::names::Multinames;
use crate::session::{Options, Session};

fn session() -> (Session, FileId) {
    let mut sess = Session::new(Options::default());
    let f = sess.add_file(PathBuf::from("a.as"));
    sess.ast.nf.set_context(f);
    (sess, f)
}

fn analyzer(cx: &mut Cx) -> FlowAnalyzer {
    let fg = FlowGraph::new(cx, Atom::EMPTY);
    FlowAnalyzer::new(fg)
}

/// Opens a namespace scope as `evaluate(ProgramNode)` does: one used
/// namespace (`ns`) and an empty imported-names table.
fn open_scope(fa: &mut FlowAnalyzer, cx: &mut Cx, ns: NsId) {
    let used = cx.ast.new_ns_list();
    cx.ast.ns_lists[used].push(ns.obj());
    fa.usednamespaces_sets.push(used);
    let imported = cx.sema.multinames.push(Multinames::new());
    fa.importednames_sets.push(imported);
    fa.default_namespaces.push(ns);
    let rt = cx.ast.new_ref_set();
    fa.rt_unresolved_sets.push(rt);
    let nsu = cx.ast.new_ref_set();
    fa.ns_unresolved_sets.push(nsu);
}

fn errors(cx: &Cx) -> Vec<(DiagCode, Option<u32>)> {
    cx.diags.iter().map(|d| (d.code, d.pos)).collect()
}

#[test]
fn identifier_binds_open_and_imported_namespaces_once() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut fa = analyzer(&mut cx);
    let a = cx.atoms.intern("a");
    let b = cx.atoms.intern("b");
    let ns_a = cx.get_namespace(a, NsKind::Public);
    let ns_b = cx.get_namespace(b, NsKind::Public);
    open_scope(&mut fa, &mut cx, ns_a);
    let x = cx.atoms.intern("x");
    let imported = *fa.importednames_sets.last().unwrap();
    cx.sema.multinames[imported].put(cx.atoms, x, vec![ns_b]);

    let id = cx.nf(|nf| nf.identifier(x, 5));
    cx.ast[id].flags.insert(NodeFlags::IS_ATTR);
    let v = fa.eval(&mut cx, id);
    let r = v.and_then(Value::as_ref).expect("a reference");
    let rv = &cx.sema.refs[r];
    assert_eq!(rv.name, x);
    assert_eq!(cx.sema.ns_sets.get(rv.namespaces), &[ns_a, ns_b]);
    assert!(rv.flags.contains(reference::RefFlags::IS_ATTRID));
    assert_eq!(rv.src_position, 5);
    assert_eq!(rv.get_kind(), GET);
    // The open namespace list itself is not changed.
    let used = *fa.usednamespaces_sets.last().unwrap();
    assert_eq!(cx.ast.ns_lists[used], vec![ns_a.obj()]);

    // A second evaluation (FA runs twice) keeps the reference.
    assert_eq!(fa.eval(&mut cx, id), Some(Value::Ref(r)));
    assert!(cx.diags.is_empty());
}

#[test]
fn identifier_outside_a_scope_is_an_ice_not_a_panic() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut fa = analyzer(&mut cx);
    let x = cx.atoms.intern("x");
    let id = cx.nf(|nf| nf.identifier(x, 1));
    assert_eq!(fa.eval(&mut cx, id), None);
    assert_eq!(errors(&cx), vec![(DiagCode::Ice, Some(1))]);
}

#[test]
fn unqualified_qualified_identifier_uses_the_default_namespace() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut fa = analyzer(&mut cx);
    let a = cx.atoms.intern("a");
    let ns_a = cx.get_namespace(a, NsKind::Internal);
    open_scope(&mut fa, &mut cx, ns_a);
    let x = cx.atoms.intern("x");
    let id = cx.nf(|nf| nf.qualified_identifier(None, x, 3));
    let r = fa.eval(&mut cx, id).and_then(Value::as_ref).unwrap();
    let rv = &cx.sema.refs[r];
    assert_eq!(cx.sema.ns_sets.get(rv.namespaces), &[ns_a]);
    assert!(rv.flags.contains(reference::RefFlags::HAS_QUALIFIER));
}

#[test]
fn private_qualifier_outside_a_class_is_an_error() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut fa = analyzer(&mut cx);
    let a = cx.atoms.intern("a");
    let ns_a = cx.get_namespace(a, NsKind::Public);
    open_scope(&mut fa, &mut cx, ns_a);
    let private = cx.atoms.intern("private");
    let x = cx.atoms.intern("x");
    let q = cx.nf(|nf| {
        let p = nf.identifier(private, 1);
        let g = nf.get_expression_from_ident(p, 1);
        nf.member_expression(None, g, 1)
    });
    let id = cx.nf(|nf| nf.qualified_identifier(Some(q), x, 10));
    let r = fa.eval(&mut cx, id).and_then(Value::as_ref);
    assert!(r.is_some());
    // As in Java, the failed `private` leaves no namespace, so "undefined
    // namespace" follows at the same qualifier.
    let codes: Vec<_> = cx
        .diags
        .iter()
        .map(|d| (d.message.clone(), d.pos))
        .collect();
    assert_eq!(codes.len(), 2, "{codes:?}");
    assert!(codes[0].0.contains("#1013"), "{codes:?}");
    assert!(codes[1].0.contains("#1043"), "{codes:?}");
    assert_eq!(codes[0].1, codes[1].1);
}

#[test]
fn literal_boolean_is_the_boolean_object() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut fa = analyzer(&mut cx);
    let t = cx.nf(|nf| nf.literal_boolean(true, 1));
    let fl = cx.nf(|nf| nf.literal_boolean(false, 1));
    let bt = cx.boolean_true();
    let bf = cx.boolean_false();
    assert_eq!(fa.eval(&mut cx, t), Some(Value::Obj(bt)));
    assert_eq!(fa.eval(&mut cx, fl), Some(Value::Obj(bf)));
    assert!(fa.fg.has_leader);
}

#[test]
fn unbound_member_expression_is_unresolved_and_unbound() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut fa = analyzer(&mut cx);
    let a = cx.atoms.intern("a");
    let ns_a = cx.get_namespace(a, NsKind::Public);
    open_scope(&mut fa, &mut cx, ns_a);
    let global = cx
        .sema
        .objects
        .push(crate::value::ObjectValue::new(crate::value::ObjKind::Plain));
    cx.push_scope(global);
    let x = cx.atoms.intern("x");
    let m = cx.nf(|nf| {
        let i = nf.identifier(x, 1);
        let g = nf.get_expression_from_ident(i, 1);
        nf.member_expression(None, g, 1)
    });
    let v = fa.eval(&mut cx, m);
    let r = v
        .and_then(Value::as_ref)
        .expect("get expressions are lvalues");
    assert_eq!(cx.ast.get::<MemberExpression>(m).r#ref, Some(r));
    let sel = cx.ast.get::<MemberExpression>(m).selector;
    assert!(cx.ast.is::<GetExpression>(sel));
    assert_eq!(cx.ast.get::<Selector>(sel).r#ref, Some(r));
    assert_eq!(cx.sema.refs[r].slot, None);
    assert!(fa.unresolved.contains(&r));
}

#[test]
fn list_records_every_value_and_returns_the_last() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut fa = analyzer(&mut cx);
    let l = cx.nf(|nf| {
        let t = nf.literal_boolean(true, 1);
        let n = nf.literal_null(2);
        let l = nf.list(None, Some(t), 1);
        nf.list(Some(l), Some(n), 2)
    });
    assert_eq!(fa.eval(&mut cx, l), None);
    let bt = cx.boolean_true();
    assert_eq!(
        cx.ast.get::<List>(l).values,
        vec![Some(Value::Obj(bt)), None]
    );
    // FlowAnalyzer runs twice: values accumulate, as in Java.
    fa.eval(&mut cx, l);
    assert_eq!(cx.ast.get::<List>(l).values.len(), 4);
}

#[test]
fn conditional_expression_splits_the_flow_graph() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut fa = analyzer(&mut cx);
    let c = cx.nf(|nf| {
        let a = nf.literal_null(1);
        let b = nf.literal_null(2);
        let d = nf.literal_null(3);
        nf.conditional_expression(a, b, d, 1)
    });
    let before = fa.fg.blocks.len();
    assert_eq!(fa.eval(&mut cx, c), None);
    // If (then block), Else (else block) and PatchElse (join block) enter
    // a block; PatchIf finds the else block still without a leader.
    assert_eq!(fa.fg.blocks.len(), before + 3);
    assert!(fa.fg.if_addrs.is_empty());
    assert!(fa.fg.else_addrs.is_empty());
}

#[test]
fn error_nodes_report_only_the_first() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut fa = analyzer(&mut cx);
    let code = ErrorCode::UndefinedNamespace.code() as i32;
    let e1 = cx.nf(|nf| nf.error(4, code, Atom::EMPTY));
    let e2 = cx.nf(|nf| nf.error(9, code, Atom::EMPTY));
    fa.eval(&mut cx, e1);
    fa.eval(&mut cx, e2);
    assert_eq!(cx.diags.len(), 1);
    assert_eq!(cx.diags.iter().next().unwrap().pos, Some(4));
}

#[test]
fn super_expression_ends_the_super_statement_window() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut fa = analyzer(&mut cx);
    fa.this_contexts.push(this_ctx::INSTANCE_THIS);
    fa.super_context.push(super_ctx::SUPER_STATEMENT);
    let s = cx.nf(|nf| nf.super_expression(None, 1));
    fa.eval(&mut cx, s);
    assert_eq!(fa.super_context, vec![super_ctx::SUPER_ERROR2]);
    assert!(cx.diags.is_empty());

    fa.this_contexts.push(this_ctx::GLOBAL_THIS);
    fa.eval(&mut cx, s);
    assert_eq!(cx.diags.len(), 1);
}

#[test]
fn this_in_a_static_context_is_an_error() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut fa = analyzer(&mut cx);
    let t = cx.nf(|nf| nf.this_expression(6));
    fa.this_contexts.push(this_ctx::INSTANCE_THIS);
    fa.eval(&mut cx, t);
    assert!(cx.diags.is_empty());
    fa.this_contexts.push(this_ctx::CINIT_THIS);
    fa.eval(&mut cx, t);
    assert_eq!(cx.diags.len(), 1);
}

#[test]
fn type_expression_annotates_the_reference() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut fa = analyzer(&mut cx);
    let a = cx.atoms.intern("a");
    let ns_a = cx.get_namespace(a, NsKind::Public);
    open_scope(&mut fa, &mut cx, ns_a);
    let x = cx.atoms.intern("T");
    let te = cx.nf(|nf| {
        let i = nf.identifier(x, 1);
        nf.type_expression(Some(i), false, true, 1)
    });
    let r = fa.eval(&mut cx, te).and_then(Value::as_ref).unwrap();
    let rv = &cx.sema.refs[r];
    assert!(rv.has_nullable_anno);
    assert!(!rv.is_nullable);
    let _ = query::pos(cx.ast, te);
    let _ = cx
        .ast
        .get::<Identifier>(cx.ast.get::<TypeExpression>(te).expr.unwrap());
}
