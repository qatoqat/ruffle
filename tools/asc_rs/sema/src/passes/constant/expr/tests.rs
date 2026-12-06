// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Unit tests for the ConstantEvaluator expression and operator arms and
//! the constant folder (WP G2).

use std::path::PathBuf;

use asc_syntax::ast::{
    BinaryExpression, Coerce, ConditionalExpression, List, LiteralBoolean, LiteralNull,
    LiteralNumber, LiteralString, NodeKind, UnaryExpression,
};
use asc_syntax::diag::DiagCode;
use asc_syntax::token::TokenKind;

use super::super::ConstantEvaluator;
use crate::Cx;
use crate::diag::ErrorCode;
use crate::idx::{FileId, NodeId, ObjId};
use crate::numeric::{NumberConstant, NumberUsage, usage};
use crate::runtime::*;
use crate::session::{Options, Session};
use crate::types::{self, TypeId};
use crate::value::Value;

fn session() -> (Session, FileId) {
    let mut sess = Session::new(Options::default());
    let f = sess.add_file(PathBuf::from("a.as"));
    (sess, f)
}

/// The global object, as `Compiler.compile` creates it (this sets up the
/// builtin operator slots on the global prototype).
fn global_object(cx: &mut Cx) -> ObjId {
    let gb = cx.sema.new_builder(crate::builder::global::new());
    crate::object::new_built(cx, gb, None)
}

fn setup(cx: &mut Cx) -> ConstantEvaluator {
    let f = cx.get_id();
    cx.ast.nf.set_context(f);
    global_object(cx);
    ConstantEvaluator::new(cx)
}

fn num(cx: &mut Cx, f: FileId, text: &str) -> NodeId {
    let value = cx.atoms.intern(text);
    let nu = cx.sema.number_usages.push(NumberUsage::new());
    cx.ast.alloc(
        f,
        1,
        NodeKind::LiteralNumber(LiteralNumber {
            r#type: None,
            value,
            numeric_value: None,
            number_usage: Some(nu),
            void_result: false,
        }),
    )
}

fn string(cx: &mut Cx, f: FileId, text: &str) -> NodeId {
    let value = cx.atoms.intern(text);
    cx.ast.alloc(
        f,
        1,
        NodeKind::LiteralString(LiteralString {
            value,
            delimiter: Default::default(),
            void_result: false,
        }),
    )
}

fn boolean(cx: &mut Cx, f: FileId, value: bool) -> NodeId {
    cx.ast.alloc(
        f,
        1,
        NodeKind::LiteralBoolean(LiteralBoolean {
            value,
            void_result: false,
        }),
    )
}

fn binary(cx: &mut Cx, f: FileId, op: TokenKind, lhs: NodeId, rhs: NodeId) -> NodeId {
    let nu = cx.sema.number_usages.push(NumberUsage::new());
    cx.ast.alloc(
        f,
        7,
        NodeKind::BinaryExpression(BinaryExpression {
            lhs,
            rhs,
            op,
            slot: None,
            lhstype: None,
            rhstype: None,
            number_usage: Some(nu),
            void_result: false,
        }),
    )
}

fn unary(cx: &mut Cx, f: FileId, op: TokenKind, expr: NodeId) -> NodeId {
    let nu = cx.sema.number_usages.push(NumberUsage::new());
    cx.ast.alloc(
        f,
        3,
        NodeKind::UnaryExpression(UnaryExpression {
            expr,
            op,
            r#ref: None,
            slot: None,
            number_usage: Some(nu),
            void_result: false,
        }),
    )
}

/// The folded constant: its value text and type.
fn constant(cx: &mut Cx, v: Option<Value>) -> (String, TypeId) {
    let o = v.and_then(Value::as_obj).expect("a constant");
    assert!(crate::object::has_value(cx.sema, o), "not a constant");
    let text = cx
        .atoms
        .str(crate::object::get_value(cx.sema, o))
        .to_owned();
    let ti = crate::object::get_type(cx, o);
    (text, cx.sema.type_infos[ti].get_type_value())
}

fn prototype_of(cx: &Cx, t: TypeId) -> Option<Value> {
    cx.sema.type_data(t).prototype.map(Value::Obj)
}

fn errors(cx: &Cx) -> Vec<DiagCode> {
    cx.diags.iter().map(|d| d.code).collect()
}

#[test]
fn literals_have_their_values_and_types() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut ce = setup(&mut cx);

    let n = num(&mut cx, f, "42");
    let v = ce.eval(&mut cx, n);
    let int_type = cx.int_type();
    assert_eq!(constant(&mut cx, v), ("42".to_owned(), int_type));
    let lit = *cx.ast.get::<LiteralNumber>(n);
    assert_eq!(lit.numeric_value, Some(NumberConstant::Int(42)));
    assert_eq!(lit.r#type, Some(int_type.obj()));

    let n = num(&mut cx, f, "1.5");
    let v = ce.eval(&mut cx, n);
    let number_type = cx.number_type();
    assert_eq!(constant(&mut cx, v), ("1.5".to_owned(), number_type));

    let s = string(&mut cx, f, "hello");
    let v = ce.eval(&mut cx, s);
    let string_type = cx.string_type();
    assert_eq!(constant(&mut cx, v), ("hello".to_owned(), string_type));
    // Literal strings are not nullable.
    let o = v.and_then(Value::as_obj).unwrap();
    let ti = cx.sema.objects[o].ty.unwrap();
    assert!(!cx.sema.type_infos[ti].is_nullable);

    let b = boolean(&mut cx, f, true);
    assert_eq!(ce.eval(&mut cx, b), Some(Value::Obj(cx.boolean_true())));

    let null = cx
        .ast
        .alloc(f, 1, NodeKind::LiteralNull(LiteralNull::default()));
    let null_type = cx.null_type();
    assert_eq!(ce.eval(&mut cx, null), prototype_of(&cx, null_type));
    assert!(errors(&cx).is_empty(), "{:?}", errors(&cx));
}

#[test]
fn arithmetic_on_number_literals_folds_through_double() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut ce = setup(&mut cx);
    let number_type = cx.number_type();

    // Without es4 numerics every fold is a double: `1 + 2` is "3.0".
    for (op, l, r, expect) in [
        (TokenKind::Plus, "1", "2", "3.0"),
        (TokenKind::Minus, "1", "2", "-1.0"),
        (TokenKind::Mult, "1.5", "4", "6.0"),
        (TokenKind::Div, "1", "0", "Infinity"),
        (TokenKind::Div, "0", "0", "NaN"),
        (TokenKind::Modulus, "7", "0", "NaN"),
        (TokenKind::Modulus, "-7", "2", "-1.0"),
        (TokenKind::Mult, "1e20", "100", "1.0E22"),
        (TokenKind::Div, "1", "3", "0.3333333333333333"),
    ] {
        let (l, r) = (num(&mut cx, f, l), num(&mut cx, f, r));
        let b = binary(&mut cx, f, op, l, r);
        let v = ce.eval(&mut cx, b);
        assert_eq!(
            constant(&mut cx, v),
            (expect.to_owned(), number_type),
            "{op:?}"
        );
        // The operator slot is recorded for the code generator.
        assert!(cx.ast.get::<BinaryExpression>(b).slot.is_some());
    }
    assert!(errors(&cx).is_empty(), "{:?}", errors(&cx));
}

#[test]
fn folded_constants_fold_again() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut ce = setup(&mut cx);
    let number_type = cx.number_type();

    // (1 + 2) * 3: the inner fold "3.0" is re-parsed.
    let (a, b, c) = (
        num(&mut cx, f, "1"),
        num(&mut cx, f, "2"),
        num(&mut cx, f, "3"),
    );
    let inner = binary(&mut cx, f, TokenKind::Plus, a, b);
    let outer = binary(&mut cx, f, TokenKind::Mult, inner, c);
    let v = ce.eval(&mut cx, outer);
    assert_eq!(constant(&mut cx, v), ("9.0".to_owned(), number_type));
}

#[test]
fn non_numeric_operands_are_not_folded() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut ce = setup(&mut cx);

    // "a" + 1: both constants, not both numbers: `*`'s prototype.
    let (s, n) = (string(&mut cx, f, "a"), num(&mut cx, f, "1"));
    let b = binary(&mut cx, f, TokenKind::Plus, s, n);
    let v = ce.eval(&mut cx, b);
    let no_type = cx.no_type();
    assert_eq!(v, prototype_of(&cx, no_type));

    // A comparison of constants is not folded either.
    let (l, r) = (num(&mut cx, f, "1"), num(&mut cx, f, "2"));
    let b = binary(&mut cx, f, TokenKind::LessThan, l, r);
    let v = ce.eval(&mut cx, b);
    assert_eq!(v, prototype_of(&cx, no_type));
}

#[test]
fn compute_binary_expr_with_int_and_uint_usages() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut ce = setup(&mut cx);
    let (int_type, uint_type, number_type) = (cx.int_type(), cx.uint_type(), cx.double_type());

    let mut fold = |cx: &mut Cx, op, l: &str, r: &str, u: i32| {
        let lt = Some(cx.int_type());
        let lv = cx.atoms.intern(l);
        let lv = crate::object::new_value(cx.sema, lv, lt);
        let rv = cx.atoms.intern(r);
        let rv = crate::object::new_value(cx.sema, rv, lt);
        let mut nu = NumberUsage::new();
        nu.set_usage(u);
        let v = ce.compute_binary_expr(cx, op, lv, rv, Some(nu));
        v.map(|v| constant(cx, Some(v)))
    };

    // `use int` forces the type, with int wrap-around.
    let r = fold(&mut cx, TokenKind::Div, "7", "2", usage::USE_INT);
    assert_eq!(r, Some(("3".to_owned(), int_type)));
    let r = fold(&mut cx, TokenKind::Plus, "2147483647", "1", usage::USE_INT);
    assert_eq!(r, Some(("-2147483648".to_owned(), int_type)));
    let r = fold(&mut cx, TokenKind::Modulus, "5", "0", usage::USE_INT);
    assert_eq!(r, Some(("NaN".to_owned(), number_type)));
    // `use uint` truncates to 32 bits; division by zero gives a double.
    let r = fold(&mut cx, TokenKind::Minus, "1", "2", usage::USE_UINT);
    assert_eq!(r, Some(("4294967295".to_owned(), uint_type)));
    let r = fold(&mut cx, TokenKind::Div, "1", "0", usage::USE_UINT);
    assert_eq!(r, Some(("Infinity".to_owned(), number_type)));
    let r = fold(&mut cx, TokenKind::Div, "0", "0", usage::USE_UINT);
    assert_eq!(r, Some(("NaN".to_owned(), number_type)));
    assert!(errors(&cx).is_empty(), "{:?}", errors(&cx));

    // Java throws ArithmeticException on `int / 0`: an ICE here.
    let r = fold(&mut cx, TokenKind::Div, "1", "0", usage::USE_INT);
    assert_eq!(r, None);
    assert_eq!(errors(&cx), vec![DiagCode::Ice]);

    // Not an arithmetic operator: `*`'s prototype.
    let no_type = cx.no_type();
    let lv = crate::object::new_value(cx.sema, crate::idx::Atom::EMPTY, Some(int_type));
    let v = ce.compute_binary_expr(&mut cx, TokenKind::LessThan, lv, lv, None);
    assert_eq!(v, prototype_of(&cx, no_type));
}

#[test]
fn strict_mode_reports_incompatible_comparisons() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    cx.sema.statics.use_static_semantics = true;
    let mut ce = setup(&mut cx);

    // null == 1: null against a non-nullable number.
    let null = cx
        .ast
        .alloc(f, 1, NodeKind::LiteralNull(LiteralNull::default()));
    let one = num(&mut cx, f, "1");
    let b = binary(&mut cx, f, TokenKind::Equals, null, one);
    ce.eval(&mut cx, b);
    assert_eq!(
        errors(&cx),
        vec![DiagCode::Error(ErrorCode::IncompatableValueComparison)]
    );
    let d = cx.diags.iter().next().unwrap();
    assert_eq!(d.pos, Some(7));
    assert!(
        d.message.contains("Null") && d.message.contains("int"),
        "{}",
        d.message
    );

    // "a" == 1: unrelated types.
    let (s, one) = (string(&mut cx, f, "a"), num(&mut cx, f, "1"));
    let b = binary(&mut cx, f, TokenKind::StrictEquals, s, one);
    ce.eval(&mut cx, b);
    assert_eq!(cx.diags.iter().count(), 2);

    // 1 < 2.5 (both numeric) and true == "a" (Boolean) are fine.
    let (l, r) = (num(&mut cx, f, "1"), num(&mut cx, f, "2.5"));
    let b = binary(&mut cx, f, TokenKind::LessThan, l, r);
    ce.eval(&mut cx, b);
    let (l, r) = (boolean(&mut cx, f, true), string(&mut cx, f, "a"));
    let b = binary(&mut cx, f, TokenKind::Equals, l, r);
    ce.eval(&mut cx, b);
    assert_eq!(cx.diags.iter().count(), 2);
}

#[test]
fn unary_operators_pick_their_slot_and_result_type() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut ce = setup(&mut cx);

    // -1 on an int: the int overload of unary minus, result int.
    let one = num(&mut cx, f, "1");
    let u = unary(&mut cx, f, TokenKind::Minus, one);
    let v = ce.eval(&mut cx, u);
    let slot = cx.ast.get::<UnaryExpression>(u).slot.expect("a slot");
    let global = cx.builtin_scope().unwrap();
    assert_eq!(
        crate::object::get_slot(&mut cx, global, SLOT_GLOBAL_UNARY_MINUS_OP_I),
        Some(slot)
    );
    let ti = cx.sema.slots[slot].ty.unwrap();
    assert_eq!(v, types::ti_get_prototype(cx.sema, ti).map(Value::Obj));

    // void x: void's prototype, no slot.
    let one = num(&mut cx, f, "1");
    let u = unary(&mut cx, f, TokenKind::Void, one);
    let v = ce.eval(&mut cx, u);
    let void_type = cx.void_type();
    assert_eq!(v, prototype_of(&cx, void_type));
    assert_eq!(cx.ast.get::<UnaryExpression>(u).slot, None);

    // !true: Boolean.
    let t = boolean(&mut cx, f, true);
    let u = unary(&mut cx, f, TokenKind::Not, t);
    let v = ce.eval(&mut cx, u);
    let bool_type = cx.boolean_type();
    let o = v.and_then(Value::as_obj).unwrap();
    let ti = crate::object::get_type(&mut cx, o);
    assert_eq!(cx.sema.type_infos[ti].get_type_value(), bool_type);
    assert!(errors(&cx).is_empty(), "{:?}", errors(&cx));
}

#[test]
fn list_returns_the_last_value_and_voids_the_others() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut ce = setup(&mut cx);

    let (a, b) = (num(&mut cx, f, "1"), string(&mut cx, f, "x"));
    let list = cx.ast.alloc(
        f,
        1,
        NodeKind::List(Box::new(List {
            items: vec![Some(a), Some(b)],
            values: Vec::new(),
        })),
    );
    let v = ce.eval(&mut cx, list);
    let string_type = cx.string_type();
    assert_eq!(constant(&mut cx, v), ("x".to_owned(), string_type));
    assert!(cx.ast.get::<LiteralNumber>(a).void_result);
    assert!(!cx.ast.get::<LiteralString>(b).void_result);
}

#[test]
fn conditional_coerces_the_condition_and_keeps_branch_values() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut ce = setup(&mut cx);

    let (c, t, e) = (
        num(&mut cx, f, "1"),
        string(&mut cx, f, "a"),
        num(&mut cx, f, "2"),
    );
    let cond = cx.ast.alloc(
        f,
        1,
        NodeKind::ConditionalExpression(ConditionalExpression {
            condition: c,
            thenexpr: t,
            elseexpr: e,
            thenvalue: None,
            elsevalue: None,
        }),
    );
    assert_eq!(ce.eval(&mut cx, cond), None);
    let n = *cx.ast.get::<ConditionalExpression>(cond);
    // An int condition gets an explicit coercion to Boolean.
    let co = *cx.ast.get::<Coerce>(n.condition);
    assert_eq!(co.expr, c);
    assert!(co.is_explicit);
    let bool_type = cx.boolean_type();
    let bool_ti = types::get_default_type_info(cx.sema, bool_type);
    assert_eq!(co.expected, Some(bool_ti));
    assert!(n.thenvalue.is_some() && n.elsevalue.is_some());
}

#[test]
fn error_nodes_report_their_error() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut ce = setup(&mut cx);
    let arg = cx.atoms.intern("x");
    let n = cx.ast.alloc(
        f,
        5,
        NodeKind::Error(asc_syntax::ast::ParseError {
            error_arg: arg,
            error_code: ErrorCode::UnknownType.code() as i32,
        }),
    );
    let v = ce.eval(&mut cx, n);
    let no_type = cx.no_type();
    assert_eq!(v, prototype_of(&cx, no_type));
    assert_eq!(errors(&cx), vec![DiagCode::Error(ErrorCode::UnknownType)]);
}
