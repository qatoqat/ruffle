// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ConstantEvaluator.java (ops)
//!
//! Owner: WP G2. The `evaluate` arms for `UnaryExpressionNode`,
//! `BinaryExpressionNode`, and the constant folder `computeBinaryExpr`.
//!
//! ORDERING: mirrors ConstantEvaluator.java:1353–2104; do not reorder. Every
//! `cx.xxxType()` may create its type on first use and every `cx.coerce`
//! may allocate nodes, report errors and rewrite list/conditional nodes in
//! place, even where Java drops its result.
//!
//! Folded constants are strings (PORTING.md §3): `Double.toString` is
//! [`jvm::double_to_string`], `Integer.toString`/`Long.toString` are Rust's
//! integer `to_string` (identical for integers).

use asc_abc::jvm;
use asc_syntax::ast::{BinaryExpression, NumberUsageId, UnaryExpression, query};
use asc_syntax::token::TokenKind;

use crate::Cx;
use crate::diag::ErrorCode;
use crate::idx::{Atom, NodeId, ObjId, SlotId, TypeInfoId};
use crate::numeric::{self, NumberConstantExt, NumberUsage, usage};
use crate::runtime::*;
use crate::types::{self, TypeId};
use crate::value::{Value, dispatch};

use super::ConstantEvaluator;
use super::expr::type_info_prototype;

/// `currentNumberType` from a node's `numberUsage` (`null` = `Number`, as
/// `doubleType`). `decimalType()` is `null` without es4 numerics.
// java: ConstantEvaluator.java:1360-1377 (and :1680-1697) the numberUsage switch
fn current_number_type(cx: &mut Cx, nu: Option<NumberUsageId>) -> Option<TypeId> {
    match nu.map(|u| cx.sema.number_usages[u].usage) {
        Some(usage::USE_INT) => Some(cx.int_type()),
        Some(usage::USE_UINT) => Some(cx.uint_type()),
        Some(usage::USE_DECIMAL) => cx.decimal_type(),
        _ => Some(cx.double_type()),
    }
}

/// The `Context.coerce(Node, TypeInfo[], TypeValue)` overload:
/// `expected.getDefaultTypeInfo()`, or `null`.
// java: Context.java:648 coerce(Node,TypeInfo[],TypeValue)
fn coerce_to_type(
    cx: &mut Cx,
    expr: NodeId,
    actual: &mut Option<TypeInfoId>,
    expected: Option<TypeId>,
) -> NodeId {
    let expected = expected.map(|t| types::get_default_type_info(cx.sema, t));
    cx.coerce(expr, actual, expected, false, false)
}

/// `TypeInfo.getTypeValue()` of a possibly `null` info.
// java: n/a — `t != null ? t.getTypeValue() : null`
fn type_value(cx: &Cx, ti: Option<TypeInfoId>) -> Option<TypeId> {
    ti.map(|t| cx.sema.type_infos[t].get_type_value())
}

/// `ti.getName(cx).toString()` for diagnostics.
// java: n/a — TypeInfo.getName(Context).toString()
fn type_name(cx: &mut Cx, ti: TypeInfoId) -> String {
    let n = types::ti_get_name_cx(cx, ti).to_java_string(cx.sema, cx.atoms);
    cx.atoms.str(n).to_owned()
}

/// The static type and constant value of an operand: the slot type of a
/// reference (else the value's type), and the constant value when it has
/// one.
// java: ConstantEvaluator.java:1571-1577 (lhs) and :1583-1589 (rhs)
fn operand(cx: &mut Cx, val: Value) -> (Option<TypeInfoId>, Option<Value>, Option<Value>) {
    let const_val = dispatch::get_value(cx, val);
    let s = match val {
        Value::Ref(r) => crate::reference::get_slot(cx, r, TokenKind::Get as i32),
        Value::Obj(_) => None,
    };
    // Get the static type from the reference value, or literal.
    let ty = match s {
        Some(s) => cx.sema.slots[s].ty,
        None => dispatch::get_type(cx, val),
    };
    let folded = const_val.filter(|&c| dispatch::has_value(cx.sema, c));
    (ty, const_val, folded)
}

/// `slot.getType().getPrototype()`.
// java: n/a — Slot.getType().getPrototype()
fn slot_type_prototype(cx: &mut Cx, slot: SlotId) -> Option<Value> {
    let ti = cx.sema.slots[slot]
        .ty
        .expect("asc: NPE: operator slot without a type");
    type_info_prototype(cx, ti)
}

impl ConstantEvaluator {
    /// Coerces the operand for its operator, picks the (overloaded) global
    /// operator slot and records it in the node; the result is a prototype
    /// of the operator's result type (`void` for `void`).
    // java: ConstantEvaluator.java:1353 evaluate(Context, UnaryExpressionNode)
    pub fn unary_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let UnaryExpression {
            expr,
            op,
            number_usage,
            ..
        } = *cx.ast.get::<UnaryExpression>(id);
        let mut slot_index = 0;
        let mut val = self.eval(cx, expr);
        let mut ty: Option<TypeInfoId> = val.and_then(|v| dispatch::get_type(cx, v));

        let current_number_type = current_number_type(cx, number_usage);
        let number_ti = |cx: &mut Cx| {
            let t = current_number_type.expect("asc: NPE: currentNumberType (decimalType) is null");
            Some(types::get_default_type_info(cx.sema, t))
        };

        match op {
            TokenKind::Void => slot_index = SLOT_GLOBAL_VOID_OP,
            TokenKind::Typeof => slot_index = SLOT_GLOBAL_TYPEOF_OP,
            TokenKind::Plus => {
                slot_index = SLOT_GLOBAL_UNARY_PLUS_OP;
                let e = number_ti(cx);
                cx.coerce(expr, &mut ty, e, false, false);
            }
            TokenKind::Minus => {
                slot_index = SLOT_GLOBAL_UNARY_MINUS_OP;
                let e = number_ti(cx);
                cx.coerce(expr, &mut ty, e, false, false);
            }
            TokenKind::BitwiseNot => {
                slot_index = SLOT_GLOBAL_BITWISE_NOT_OP;
                let e = number_ti(cx);
                cx.coerce(expr, &mut ty, e, false, false);
            }
            TokenKind::Not => {
                slot_index = SLOT_GLOBAL_LOGICAL_NOT_OP;
                let b = cx.boolean_type();
                coerce_to_type(cx, expr, &mut ty, Some(b));
            }
            _ => cx.internal_error(crate::cx::NO_POS, "unrecognized unary operator"),
        }

        if op == TokenKind::Void {
            let t = cx.void_type();
            val = super::expr::type_prototype(cx, t);
        } else {
            match val {
                Some(v) => {
                    // tharwood 7/28/2008: if the value can be further
                    // evaluated, that value usually has the same or a more
                    // specific type. However, the secondary value may be
                    // undefined, in which case avm uses the type of the
                    // original value. Mimic that logic here.
                    if let Some(const_val) = dispatch::get_value(cx, v) {
                        let const_val_type = dispatch::get_type(cx, const_val)
                            .expect("asc: a value always has a type");
                        let void_type = cx.void_type();
                        if cx.sema.type_infos[const_val_type].get_type_value() != void_type {
                            ty = Some(const_val_type);
                        }
                    }
                }
                None => ty = None,
            }

            let global = cx.builtin_scope().expect("asc: NPE: builtinScope()");
            // Overloading does not work correctly for uints.
            let ty_val = type_value(cx, ty);
            if ty.is_some() && ty_val != Some(cx.uint_type()) {
                slot_index =
                    crate::object::get_overload_index_unary(cx, global, slot_index, ty_val);
            }

            let slot = crate::object::get_slot(cx, global, slot_index)
                .expect("asc: NPE: no global operator slot");

            // Now we know the type expected by the unary operator. Coerce
            // it. cn: but not for typeof, which should return 'undefined'
            // for an undefined variable: don't coerce the potentially
            // undefined expr to Object.
            if op != TokenKind::Typeof {
                let expected = cx.sema.slots[slot].types.first().copied();
                let e = cx.coerce(expr, &mut ty, expected, false, false);
                cx.ast.get_mut::<UnaryExpression>(id).expr = e;
            }

            // Save the slot for the code generator.
            cx.ast.get_mut::<UnaryExpression>(id).slot = Some(slot);

            val = slot_type_prototype(cx, slot);
        }
        val
    }

    /// Checks comparisons of incompatible types (strict mode), coerces the
    /// operands for the operator, picks the (overloaded) global operator
    /// slot and records it and the operand types in the node; folds two
    /// constants through [`Self::compute_binary_expr`], else the result is
    /// a prototype of the result type.
    // java: ConstantEvaluator.java:1560 evaluate(Context, BinaryExpressionNode)
    pub fn binary_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let BinaryExpression {
            lhs,
            rhs,
            op,
            number_usage,
            ..
        } = *cx.ast.get::<BinaryExpression>(id);
        let mut val = None;
        let mut lhsval = None;
        let mut rhsval = None;
        let mut result_type: Option<TypeInfoId> = None;

        let mut lhstype: Option<TypeInfoId> = None;
        let mut rhstype: Option<TypeInfoId> = None;
        // Java's `if (node.lhs != null)` / `(node.rhs != null)`: never null.
        if let Some(v) = self.eval(cx, lhs) {
            let (ty, _, folded) = operand(cx, v);
            lhstype = ty;
            lhsval = folded;
        }
        if let Some(v) = self.eval(cx, rhs) {
            let (ty, const_val, folded) = operand(cx, v);
            rhstype = ty;
            rhsval = folded;

            if op == TokenKind::As {
                // Save rhsval as the result of "as".
                let typeval = match const_val
                    .and_then(Value::as_obj)
                    .and_then(|o| cx.sema.try_type(o))
                {
                    Some(t) => t,
                    None => cx.object_type(),
                };
                result_type = Some(types::get_default_type_info(cx.sema, typeval));
            }
        }

        let mut slot_index = 0;

        // Null types are o.k.: they mean no type checking or op-code
        // overriding.
        if cx.use_static_semantics()
            && let (Some(lt), Some(rt)) = (lhstype, rhstype)
            && matches!(
                op,
                TokenKind::Equals
                    | TokenKind::NotEquals
                    | TokenKind::LessThan
                    | TokenKind::GreaterThan
                    | TokenKind::LessThanOrEquals
                    | TokenKind::GreaterThanOrEquals
                    | TokenKind::StrictNotEquals
                    | TokenKind::StrictEquals
            )
        {
            Self::check_comparison(cx, id, lt, rt);
        }

        let lhstypeval = type_value(cx, lhstype);
        let rhstypeval = type_value(cx, rhstype);

        let current_number_type = current_number_type(cx, number_usage);

        // Now process op as normal.
        match op {
            TokenKind::Mult => {
                slot_index = SLOT_GLOBAL_MULTIPLY_OP;
                // RES (Java): this is probably wrong with uint as a full citizen.
                if (lhstypeval == Some(cx.int_type()) || lhstypeval == Some(cx.uint_type()))
                    && (rhstypeval == Some(cx.int_type()) || rhstypeval == Some(cx.uint_type()))
                {
                    let int_type = cx.int_type();
                    result_type = Some(types::get_default_type_info(cx.sema, int_type));
                }
                coerce_to_type(cx, lhs, &mut lhstype, current_number_type);
                coerce_to_type(cx, rhs, &mut rhstype, current_number_type);
            }
            TokenKind::Div => {
                slot_index = SLOT_GLOBAL_DIVIDE_OP;
                coerce_to_type(cx, lhs, &mut lhstype, current_number_type);
                coerce_to_type(cx, rhs, &mut rhstype, current_number_type);
            }
            TokenKind::Modulus => {
                slot_index = SLOT_GLOBAL_MODULUS_OP;
                coerce_to_type(cx, lhs, &mut lhstype, current_number_type);
                coerce_to_type(cx, rhs, &mut rhstype, current_number_type);
            }
            TokenKind::Plus => {
                // cn (Java): string + string folding is disabled (bug 124260).
                slot_index = SLOT_GLOBAL_BINARY_PLUS_OP;
                if (lhstypeval == Some(cx.xml_list_type()) || lhstypeval == Some(cx.xml_type()))
                    && (rhstypeval == Some(cx.xml_list_type()) || rhstypeval == Some(cx.xml_type()))
                {
                    let t = cx.xml_list_type();
                    result_type = Some(types::get_default_type_info(cx.sema, t));
                } else if lhstypeval.is_some_and(|t| types::is_numeric(cx, t))
                    && rhstypeval.is_some_and(|t| types::is_numeric(cx, t))
                {
                    let t = current_number_type
                        .expect("asc: NPE: currentNumberType (decimalType) is null");
                    result_type = Some(types::get_default_type_info(cx.sema, t));
                } else if lhstypeval == Some(cx.string_type())
                    || rhstypeval == Some(cx.string_type())
                {
                    // Anything + a string is a string.
                    let t = cx.string_type();
                    result_type = Some(types::get_default_type_info(cx.sema, t));
                } else {
                    // Can't tell: could be number, string or xmllist.
                    let t = cx.no_type();
                    result_type = Some(types::get_default_type_info(cx.sema, t));
                }
            }
            TokenKind::Minus => {
                slot_index = SLOT_GLOBAL_BINARY_MINUS_OP;
                coerce_to_type(cx, lhs, &mut lhstype, current_number_type);
                coerce_to_type(cx, rhs, &mut rhstype, current_number_type);
                if (lhstypeval == Some(cx.int_type()) || lhstypeval == Some(cx.uint_type()))
                    && (rhstypeval == Some(cx.int_type()) || rhstypeval == Some(cx.uint_type()))
                {
                    let int_type = cx.int_type();
                    result_type = Some(types::get_default_type_info(cx.sema, int_type));
                }
            }
            TokenKind::LeftShift => {
                slot_index = SLOT_GLOBAL_LEFT_SHIFT_OP;
                coerce_to_type(cx, lhs, &mut lhstype, current_number_type);
                coerce_to_type(cx, rhs, &mut rhstype, current_number_type);
            }
            TokenKind::RightShift => {
                slot_index = SLOT_GLOBAL_RIGHT_SHIFT_OP;
                coerce_to_type(cx, lhs, &mut lhstype, current_number_type);
                coerce_to_type(cx, rhs, &mut rhstype, current_number_type);
            }
            TokenKind::UnsignedRightShift => {
                slot_index = SLOT_GLOBAL_UNSIGNED_RIGHT_SHIFT_OP;
                coerce_to_type(cx, lhs, &mut lhstype, current_number_type);
                coerce_to_type(cx, rhs, &mut rhstype, current_number_type);
            }
            TokenKind::LessThan => slot_index = SLOT_GLOBAL_LESS_THAN_OP,
            TokenKind::GreaterThan => slot_index = SLOT_GLOBAL_GREATER_THAN_OP,
            TokenKind::LessThanOrEquals => slot_index = SLOT_GLOBAL_LESS_THAN_OR_EQUAL_OP,
            TokenKind::GreaterThanOrEquals => slot_index = SLOT_GLOBAL_GREATER_THAN_OR_EQUAL_OP,
            TokenKind::Instanceof => slot_index = SLOT_GLOBAL_INSTANCEOF_OP,
            TokenKind::In => slot_index = SLOT_GLOBAL_IN_OP,
            TokenKind::Is => {
                slot_index = SLOT_GLOBAL_IS_LATE_OP;
                let t = cx.type_type();
                coerce_to_type(cx, rhs, &mut rhstype, Some(t));
            }
            TokenKind::As => {
                slot_index = SLOT_GLOBAL_AS_LATE_OP;
                let t = cx.type_type();
                coerce_to_type(cx, rhs, &mut rhstype, Some(t));
            }
            TokenKind::Equals => slot_index = SLOT_GLOBAL_EQUALS_OP,
            TokenKind::NotEquals => slot_index = SLOT_GLOBAL_NOT_EQUALS_OP,
            TokenKind::StrictEquals => slot_index = SLOT_GLOBAL_STRICT_EQUALS_OP,
            TokenKind::StrictNotEquals => slot_index = SLOT_GLOBAL_STRICT_NOT_EQUALS_OP,
            TokenKind::BitwiseAnd => {
                slot_index = SLOT_GLOBAL_BITWISE_AND_OP;
                coerce_to_type(cx, lhs, &mut lhstype, current_number_type);
                coerce_to_type(cx, rhs, &mut rhstype, current_number_type);
            }
            TokenKind::BitwiseXor => {
                slot_index = SLOT_GLOBAL_BITWISE_XOR_OP;
                coerce_to_type(cx, lhs, &mut lhstype, current_number_type);
                coerce_to_type(cx, rhs, &mut rhstype, current_number_type);
            }
            TokenKind::BitwiseOr => {
                slot_index = SLOT_GLOBAL_BITWISE_OR_OP;
                coerce_to_type(cx, lhs, &mut lhstype, current_number_type);
                coerce_to_type(cx, rhs, &mut rhstype, current_number_type);
            }
            TokenKind::LogicalAnd => {
                slot_index = SLOT_GLOBAL_LOGICAL_AND_OP;
                if lhstype == rhstype {
                    result_type = lhstype;
                }
            }
            TokenKind::LogicalOr => {
                slot_index = SLOT_GLOBAL_LOGICAL_OR_OP;
                if lhstype == rhstype {
                    result_type = lhstype;
                }
            }
            TokenKind::Empty => {
                // Do nothing: already folded.
            }
            _ => cx.internal_error(crate::cx::NO_POS, "unrecognized binary operator"),
        }

        if op != TokenKind::Empty {
            let global = cx.builtin_scope().expect("asc: NPE: builtinScope()");
            // Overloading does not work correctly for uints.
            let uint_type = cx.uint_type();
            if lhstypeval != Some(uint_type) && rhstypeval != Some(uint_type) {
                slot_index = crate::object::get_overload_index_binary(
                    cx, global, slot_index, lhstypeval, rhstypeval,
                );
            }
            let slot = crate::object::get_slot(cx, global, slot_index)
                .expect("asc: NPE: no global operator slot");

            // Now we know the types expected by the overloaded operator.
            // Coerce the operands.
            let expected = cx.sema.slots[slot].types.first().copied();
            let l = cx.coerce(lhs, &mut lhstype, expected, false, false);
            cx.ast.get_mut::<BinaryExpression>(id).lhs = l;
            let expected = if cx.sema.slots[slot].types.is_empty() {
                None
            } else {
                Some(
                    *cx.sema.slots[slot]
                        .types
                        .get(1)
                        .expect("asc: IndexOutOfBounds: binary operator slot with one type"),
                )
            };
            let r = cx.coerce(rhs, &mut rhstype, expected, false, false);

            let n = cx.ast.get_mut::<BinaryExpression>(id);
            n.rhs = r;
            n.lhstype = lhstype;
            n.rhstype = rhstype;
            // Save the slot for the code generator.
            n.slot = Some(slot);

            if let (Some(Value::Obj(lv)), Some(Value::Obj(rv))) = (lhsval, rhsval) {
                let nu = number_usage.map(|u| cx.sema.number_usages[u]);
                val = self.compute_binary_expr(cx, op, lv, rv, nu);
            } else if let Some(rt) = result_type {
                val = type_info_prototype(cx, rt);
            } else {
                val = slot_type_prototype(cx, slot);
            }
        }

        val
    }

    /// The strict-mode check for comparisons between incompatible types
    /// (the `switch (node.op)` under `useStaticSemantics()`).
    // java: ConstantEvaluator.java:1594-1653 evaluate(Context, BinaryExpressionNode) (comparison check)
    #[allow(clippy::if_same_then_else)] // keeps Java's two separate null checks
    fn check_comparison(cx: &mut Cx, id: NodeId, lt: TypeInfoId, rt: TypeInfoId) {
        let ltv = cx.sema.type_infos[lt].get_type_value();
        let rtv = cx.sema.type_infos[rt].get_type_value();
        let pos = query::pos(cx.ast, id);
        let report = |cx: &mut Cx| {
            let (l, r) = (type_name(cx, lt), type_name(cx, rt));
            cx.error(pos, ErrorCode::IncompatableValueComparison, &[&l, &r]);
        };

        if ltv == cx.no_type()
            || rtv == cx.no_type()
            || ltv == cx.boolean_type()
            || rtv == cx.boolean_type()
            || types::ti_is_interface(cx.sema, lt)
            || types::ti_is_interface(cx.sema, rt)
            || types::ti_includes(cx, lt, rt)
            || types::ti_includes(cx, rt, lt)
        {
            // No problem. Why boolean? Since everything implicitly converts
            // to boolean, `if (s)` should be equivalent to `if (s == true)`.
        } else if ltv == cx.null_type() || rtv == cx.null_type() {
            // A comparison between null and a non-nullable type.
            if ltv == cx.null_type() && (types::is_numeric(cx, rtv) || rtv == cx.boolean_type()) {
                report(cx);
            } else if rtv == cx.null_type()
                && (types::is_numeric(cx, ltv) || ltv == cx.boolean_type())
            {
                report(cx);
            }
            // else no problem
        } else if (ltv == cx.xml_type() && rtv == cx.string_type())
            || (rtv == cx.string_type() && ltv == cx.xml_type())
        {
            // E4X allows XML to be compared directly with Strings
            // (`<a>test</a> == "test"` is true).
        } else if !(types::is_numeric(cx, ltv) && types::is_numeric(cx, rtv)) {
            // A comparison between unrelated types (unless both are numbers).
            report(cx);
        }
    }

    /// Folds `lv op rv` for two constants: the arithmetic operators on two
    /// numbers give a number constant (as a string, re-parsed when used),
    /// `+` on anything else gives `*`'s prototype; other operators give
    /// `*`'s prototype. `null` when nothing is folded.
    ///
    /// `numberUsage` is `null` only if the parser did not set one; Java
    /// then throws, so this is an ICE (`expect`).
    // java: ConstantEvaluator.java:1885 computeBinaryExpr(Context, int, ObjectValue, ObjectValue, NumberUsage)
    pub fn compute_binary_expr(
        &mut self,
        cx: &mut Cx,
        op: TokenKind,
        lv: ObjId,
        rv: ObjId,
        number_usage: Option<NumberUsage>,
    ) -> Option<Value> {
        let mut val: Option<ObjId> = None;
        let lt = crate::object::get_type(cx, lv);
        let rt = crate::object::get_type(cx, rv);

        let ltval = cx.sema.type_infos[lt].ty;
        let rtval = cx.sema.type_infos[rt].ty;

        match op {
            TokenKind::Minus
            | TokenKind::Mult
            | TokenKind::Div
            | TokenKind::Plus
            | TokenKind::Modulus => {
                if ltval.is_some_and(|t| types::is_numeric(cx, t))
                    && types::is_numeric(
                        cx,
                        rtval.expect("asc: NPE: computeBinaryExpr rhs type without a TypeValue"),
                    )
                {
                    let number_usage =
                        number_usage.expect("asc: NPE: BinaryExpressionNode.numberUsage");
                    let mut ltype = None;
                    let mut rtype = None;
                    let l_str = crate::object::get_value(cx.sema, lv);
                    let lval = numeric::get_value_of_number_literal(
                        cx,
                        l_str,
                        &mut ltype,
                        Some(number_usage),
                    );
                    let r_str = crate::object::get_value(cx.sema, rv);
                    let rval = numeric::get_value_of_number_literal(
                        cx,
                        r_str,
                        &mut rtype,
                        Some(number_usage),
                    );

                    let mut force_type = true;
                    let mut usage = number_usage.usage;
                    if usage == usage::USE_NUMBER {
                        // In this case the types of the operands determine the
                        // type of the result.
                        force_type = false;
                        usage = Self::fold_usage(cx, ltype, rtype, lval, rval);
                        if !cx.sema.statics.es4_numerics {
                            usage = usage::USE_DOUBLE;
                        }
                    }
                    match usage {
                        usage::USE_DECIMAL => {
                            // We won't be here unless es4_numerics is true.
                            return crate::unported!(
                                cx,
                                "ConstantEvaluator.java:1941 computeBinaryExpr (decimal folding)"
                            );
                        }
                        usage::USE_DOUBLE => {
                            let (ld, rd) = (lval.double_value(), rval.double_value());
                            let d = match op {
                                TokenKind::Minus => ld - rd,
                                TokenKind::Plus => ld + rd,
                                TokenKind::Mult => ld * rd,
                                TokenKind::Div => ld / rd,
                                // Rust's `%` on f64 is Java's (fmod).
                                TokenKind::Modulus => ld % rd,
                                _ => f64::NAN,
                            };
                            let double_type = cx.double_type();
                            val = Some(new_number(cx, &jvm::double_to_string(d), double_type));
                        }
                        usage::USE_INT => {
                            let (li, ri) = (lval.int_value(), rval.int_value());
                            let (ld, rd) = (lval.double_value(), rval.double_value());
                            let (i, d) = match op {
                                TokenKind::Minus => (li.wrapping_sub(ri), ld - rd),
                                TokenKind::Plus => (li.wrapping_add(ri), ld + rd),
                                TokenKind::Mult => (li.wrapping_mul(ri), ld * rd),
                                TokenKind::Div => {
                                    if ri == 0 {
                                        // Java throws ArithmeticException here
                                        // (only MODULUS is guarded,
                                        // PORTING.md §3.3).
                                        crate::ice!(
                                            cx,
                                            None,
                                            "ArithmeticException: / by zero in int constant folding"
                                        );
                                        return None;
                                    }
                                    (li.wrapping_div(ri), ld / rd)
                                }
                                TokenKind::Modulus => {
                                    if ri == 0 {
                                        let double_type = cx.double_type();
                                        return Some(Value::Obj(new_number(
                                            cx,
                                            "NaN",
                                            double_type,
                                        )));
                                    }
                                    (li.wrapping_rem(ri), ld % rd)
                                }
                                _ => (0, 0.0),
                            };
                            val = Some(if force_type || jvm::d2i(d) == i {
                                let int_type = cx.int_type();
                                new_number(cx, &i.to_string(), int_type)
                            } else {
                                let double_type = cx.double_type();
                                new_number(cx, &jvm::double_to_string(d), double_type)
                            });
                        }
                        usage::USE_UINT => {
                            let (ld, rd) = (lval.uint_value(), rval.uint_value());
                            let d = match op {
                                TokenKind::Minus => ld.wrapping_sub(rd),
                                TokenKind::Plus => ld.wrapping_add(rd),
                                TokenKind::Mult => ld.wrapping_mul(rd),
                                TokenKind::Div => {
                                    if rd == 0 {
                                        // Divide by 0.
                                        let sval = if ld == 0 {
                                            "NaN"
                                        } else if ld < 0 {
                                            "-Infinity"
                                        } else {
                                            "Infinity"
                                        };
                                        let double_type = cx.double_type();
                                        return Some(Value::Obj(new_number(cx, sval, double_type)));
                                    }
                                    ld.wrapping_div(rd)
                                }
                                TokenKind::Modulus => {
                                    if rd == 0 {
                                        let double_type = cx.double_type();
                                        return Some(Value::Obj(new_number(
                                            cx,
                                            "NaN",
                                            double_type,
                                        )));
                                    }
                                    ld.wrapping_rem(rd)
                                }
                                _ => 0,
                            };
                            val = Some(if force_type || (0..=0xFFFF_FFFF).contains(&d) {
                                // Truncate to 32 bits in the forceType case.
                                let d = d & 0xFFFF_FFFF;
                                let uint_type = cx.uint_type();
                                new_number(cx, &d.to_string(), uint_type)
                            } else {
                                let dval =
                                    if op == TokenKind::Mult && !(0..=0xFFFF_FFFF).contains(&d) {
                                        // Could be from overflow in multiply:
                                        // redo in double.
                                        lval.double_value() * rval.double_value()
                                    } else {
                                        d as f64
                                    };
                                let double_type = cx.double_type();
                                new_number(cx, &jvm::double_to_string(dval), double_type)
                            });
                        }
                        _ => {}
                    }
                } else if op == TokenKind::Plus {
                    let no_type = cx.no_type();
                    val = cx.sema.type_data(no_type).prototype;
                }
            }
            _ => {
                let no_type = cx.no_type();
                val = cx.sema.type_data(no_type).prototype;
            }
        }

        val.map(Value::Obj)
    }

    /// The `use_Number` case of `computeBinaryExpr`: the operand types pick
    /// the usage of the fold (overridden by `use_double` without es4
    /// numerics, by the caller).
    // java: ConstantEvaluator.java:1909-1937 computeBinaryExpr (usage from the operand types)
    fn fold_usage(
        cx: &mut Cx,
        ltype: Option<TypeId>,
        rtype: Option<TypeId>,
        lval: numeric::NumberConstant,
        rval: numeric::NumberConstant,
    ) -> i32 {
        if cx.sema.statics.es4_numerics
            && (ltype == cx.decimal_type() || rtype == cx.decimal_type())
        {
            usage::USE_DECIMAL
        } else if ltype == Some(cx.double_type())
            || rtype == Some(cx.double_type())
            || ltype == Some(cx.number_type())
            || rtype == Some(cx.number_type())
        {
            usage::USE_DOUBLE
        } else if ltype == Some(cx.int_type()) || rtype == Some(cx.uint_type()) {
            if lval.int_value() >= 0 {
                usage::USE_UINT
            } else {
                usage::USE_DOUBLE
            }
        } else if ltype == Some(cx.uint_type()) || rtype == Some(cx.int_type()) {
            if rval.int_value() >= 0 {
                usage::USE_UINT
            } else {
                usage::USE_DOUBLE
            }
        } else {
            usage::USE_INT
        }
    }
}

/// `new ObjectValue(text, type)` for a folded number.
// java: ObjectValue.java:194 ObjectValue(String, TypeValue) (folded constants)
fn new_number(cx: &mut Cx, text: &str, ty: TypeId) -> ObjId {
    let text: Atom = cx.atoms.intern(text);
    crate::object::new_value(cx.sema, text, Some(ty))
}
