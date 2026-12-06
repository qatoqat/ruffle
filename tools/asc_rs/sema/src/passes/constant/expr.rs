// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ConstantEvaluator.java (expr)
//!
//! Owner: WP G2. The `evaluate` arms for `IdentifierNode`, `QualifiedIdentifierNode`, `QualifiedExpressionNode`, `ThisExpressionNode`, `LiteralBooleanNode`, `LiteralNumberNode`, `LiteralStringNode`, `LiteralNullNode`, `LiteralRegExpNode`, `ParenExpressionNode`, `ParenListExpressionNode`, `LiteralObjectNode`, `LiteralFieldNode`, `LiteralArrayNode`, `LiteralVectorNode`, `ConditionalExpressionNode`, `ListNode`, `ErrorNode`, `ToObjectNode`, `LoadRegisterNode`, `StoreRegisterNode`, `RegisterNode`, `HasNextNode`, `BoxNode`, `CoerceNode`, `SuperExpressionNode`, `RestExpressionNode`, `LiteralXMLNode`, `EmptyElementNode`, `TypeExpressionNode`.
//! `checkLiteralConversion` (called only by the `LiteralVectorNode` arm) is
//! in `dataflow.rs` (WP G3).

use asc_syntax::ast::{
    ArgumentList, BoxExpr, Coerce, ConditionalExpression, Identifier, List, LiteralArray,
    LiteralBoolean, LiteralField, LiteralNumber, LiteralObject, LiteralString, LiteralVector,
    LiteralXml, LoadRegister, ParseError, QualifiedExpression, QualifiedIdentifier, StoreRegister,
    SuperExpression, ToObject, TypeExpression, query,
};

use crate::Cx;
use crate::diag::ErrorCode;
use crate::idx::NodeId;
use crate::numeric;
use crate::passes::this_ctx;
use crate::types::{self, TypeId};
use crate::value::{Value, dispatch};

use super::ConstantEvaluator;

/// `t.prototype` as a `Value` (`null` stays `None`).
// java: n/a — field read `TypeValue.prototype`
pub(super) fn type_prototype(cx: &Cx, t: TypeId) -> Option<Value> {
    cx.sema.type_data(t).prototype.map(Value::Obj)
}

/// `TypeInfo.getPrototype()` as a `Value`.
// java: n/a — TypeInfo.java:122 getPrototype() wrapped as a Value
pub(super) fn type_info_prototype(cx: &mut Cx, ti: crate::idx::TypeInfoId) -> Option<Value> {
    types::ti_get_prototype(cx.sema, ti).map(Value::Obj)
}

impl ConstantEvaluator {
    /// Computes the reference's use-definitions from the reaching
    /// definitions, and returns the reference.
    // java: ConstantEvaluator.java:449 evaluate(Context, IdentifierNode)
    pub fn identifier(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let r = cx.ast.get::<Identifier>(id).r#ref;
        if let Some(r) = r {
            self.calc_use_definitions(cx, r);
        }
        r.map(Value::Ref)
    }

    // java: ConstantEvaluator.java:459 evaluate(Context, QualifiedIdentifierNode)
    pub fn qualified_identifier(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if let Some(q) = cx.ast.get::<QualifiedIdentifier>(id).qualifier {
            self.eval(cx, q);
        }
        None
    }

    // java: ConstantEvaluator.java:468 evaluate(Context, QualifiedExpressionNode)
    pub fn qualified_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if let Some(q) = cx.ast.get::<QualifiedIdentifier>(id).qualifier {
            self.eval(cx, q);
        }
        if let Some(e) = cx.ast.get::<QualifiedExpression>(id).expr {
            self.eval(cx, e);
        }
        None
    }

    /// The instance scope (second from the top) in an instance method, the
    /// global object in global code, else `Object.prototype`.
    // java: ConstantEvaluator.java:1035 evaluate(Context, ThisExpressionNode)
    pub fn this_expression(&mut self, cx: &mut Cx, _id: NodeId) -> Option<Value> {
        let scope_depth = cx.get_scopes().len() as i32 - 1;
        let this_value = match *self
            .this_contexts
            .last()
            .expect("asc: this_contexts.last() on an empty list")
        {
            this_ctx::INSTANCE_THIS => cx.scope_at(scope_depth - 1),
            this_ctx::GLOBAL_THIS => cx.scope_at(0),
            _ => cx.sema.b.object_prototype,
        };
        Some(Value::Obj(this_value))
    }

    // java: ConstantEvaluator.java:1062 evaluate(Context, LiteralBooleanNode)
    pub fn literal_boolean(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let o = if cx.ast.get::<LiteralBoolean>(id).value {
            cx.boolean_true()
        } else {
            cx.boolean_false()
        };
        Some(Value::Obj(o))
    }

    /// Parses the literal (setting `numericValue` and the int/uint/Number
    /// `type`) and returns a constant of that type.
    // java: ConstantEvaluator.java:1067 evaluate(Context, LiteralNumberNode)
    pub fn literal_number(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let LiteralNumber {
            value,
            number_usage,
            ..
        } = *cx.ast.get::<LiteralNumber>(id);
        let usage = number_usage.map(|u| cx.sema.number_usages[u]);
        let mut ty = None;
        let numeric_value = numeric::get_value_of_number_literal(cx, value, &mut ty, usage);
        let n = cx.ast.get_mut::<LiteralNumber>(id);
        n.numeric_value = Some(numeric_value);
        n.r#type = ty.map(TypeId::obj);
        let ret = crate::object::new_value(cx.sema, value, ty);
        crate::object::set_number_usage(cx.sema, ret, number_usage);
        Some(Value::Obj(ret))
    }

    /// Literal strings can't be null.
    // java: ConstantEvaluator.java:1080 evaluate(Context, LiteralStringNode)
    pub fn literal_string(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let value = cx.ast.get::<LiteralString>(id).value;
        let string_type = cx.string_type();
        let ti = types::get_type_info(cx.sema, string_type, false);
        Some(Value::Obj(crate::object::new_value_ti(cx.sema, value, ti)))
    }

    // java: ConstantEvaluator.java:1085 evaluate(Context, LiteralNullNode)
    pub fn literal_null(&mut self, cx: &mut Cx, _id: NodeId) -> Option<Value> {
        let t = cx.null_type();
        type_prototype(cx, t)
    }

    // java: ConstantEvaluator.java:1090 evaluate(Context, LiteralRegExpNode)
    pub fn literal_reg_exp(&mut self, cx: &mut Cx, _id: NodeId) -> Option<Value> {
        let t = cx.reg_exp_type();
        type_prototype(cx, t)
    }

    /// Java `assert(false)` (assertions are off in asc): returns `null`.
    // java: ConstantEvaluator.java:1095 evaluate(Context, ParenExpressionNode)
    pub fn paren_expression(&mut self, _cx: &mut Cx, _id: NodeId) -> Option<Value> {
        None
    }

    /// Java `assert(false)` (assertions are off in asc): returns `null`.
    // java: ConstantEvaluator.java:1101 evaluate(Context, ParenListExpressionNode)
    pub fn paren_list_expression(&mut self, _cx: &mut Cx, _id: NodeId) -> Option<Value> {
        None
    }

    // java: ConstantEvaluator.java:1107 evaluate(Context, LiteralObjectNode)
    pub fn literal_object(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if let Some(f) = cx.ast.get::<LiteralObject>(id).fieldlist {
            self.eval(cx, f);
        }
        let t = cx.object_type();
        type_prototype(cx, t)
    }

    /// Coerces the name and the value to `*` (ISSUE in Java: the real type
    /// of the name is string + number).
    // java: ConstantEvaluator.java:1118 evaluate(Context, LiteralFieldNode)
    pub fn literal_field(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        {
            let name = cx
                .ast
                .get::<LiteralField>(id)
                .name
                .expect("asc: NPE: LiteralFieldNode.name");
            let val = self.eval(cx, name);
            let mut ty = val.and_then(|v| dispatch::get_type(cx, v));
            let no_type = cx.no_type();
            let expected = types::get_default_type_info(cx.sema, no_type);
            let name = cx.coerce(name, &mut ty, Some(expected), false, false);
            cx.ast.get_mut::<LiteralField>(id).name = Some(name);
        }
        {
            let value = cx
                .ast
                .get::<LiteralField>(id)
                .value
                .expect("asc: NPE: LiteralFieldNode.value");
            let val = self.eval(cx, value);
            let mut ty = val.and_then(|v| dispatch::get_type(cx, v));
            // Give object fields a standard ecma type.
            let no_type = cx.no_type();
            let expected = types::get_default_type_info(cx.sema, no_type);
            let value = cx.coerce(value, &mut ty, Some(expected), false, false);
            cx.ast.get_mut::<LiteralField>(id).value = Some(value);
        }
        let t = cx.no_type();
        type_prototype(cx, t)
    }

    // java: ConstantEvaluator.java:1143 evaluate(Context, LiteralArrayNode)
    pub fn literal_array(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if let Some(e) = cx.ast.get::<LiteralArray>(id).elementlist {
            let v = self.eval(cx, e);
            cx.ast.get_mut::<LiteralArray>(id).value = v;
        }
        let t = cx.array_type();
        type_prototype(cx, t)
    }

    /// `new <T>[…]`: checks the element type, gives every element the
    /// expected type `T` (required), checks literal conversions in strict
    /// mode, and returns the type reference.
    // java: ConstantEvaluator.java:1152 evaluate(Context, LiteralVectorNode)
    pub fn literal_vector(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let LiteralVector {
            elementlist,
            r#type,
            ..
        } = *cx.ast.get::<LiteralVector>(id);
        let type_node = r#type.expect("asc: NPE: LiteralVectorNode.type");
        let initializer_typeref = self
            .eval(cx, type_node)
            .expect("asc: NPE: LiteralVectorNode type evaluated to null");
        let intializer_typevalue = dispatch::get_value(cx, initializer_typeref);

        if cx.use_static_semantics() && intializer_typevalue.is_none() {
            let pos = query::pos(cx.ast, type_node);
            match initializer_typeref {
                Value::Ref(r) => {
                    let name = crate::reference::get_diagnostic_type_name(cx.sema, r);
                    let name = cx.atoms.str(name).to_owned();
                    cx.error(pos, ErrorCode::UnknownType, &[&name]);
                }
                Value::Obj(_) => cx.error(pos, ErrorCode::UnknownType, &[]),
            }
        }

        if let Some(elementlist) = elementlist {
            if let Some(tv) = intializer_typevalue
                .and_then(Value::as_obj)
                .and_then(|o| cx.sema.try_type(o))
            {
                let indexed = cx
                    .sema
                    .type_data(tv)
                    .indexed_type
                    .expect("asc: NPE: Vector type without indexed_type");
                let vector_element_type = types::get_default_type_info(cx.sema, indexed);

                let list = cx.ast.get_mut::<ArgumentList>(elementlist);
                let start = list.expected_types.as_ref().map_or(0, Vec::len);
                for _ in start..list.items.len() {
                    list.add_type(Some(vector_element_type));
                    list.add_decl_style(i32::from(crate::slot::param::PARAM_REQUIRED));
                }

                if cx.use_static_semantics() {
                    let dest = cx.sema.type_infos[vector_element_type].get_type_value();
                    self.check_literal_conversion(cx, dest, elementlist);
                }
            }

            let v = self.eval(cx, elementlist);
            cx.ast.get_mut::<LiteralVector>(id).value = v;
        }
        Some(initializer_typeref)
    }

    /// Coerces the condition to Boolean (explicitly) and records the values
    /// of both branches for `Context.coerce`.
    // java: ConstantEvaluator.java:2106 evaluate(Context, ConditionalExpressionNode)
    pub fn conditional_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        // Java's `if (node.condition != null)` etc.: the fields are never
        // null here (the parser always sets all three).
        let condition = cx.ast.get::<ConditionalExpression>(id).condition;
        let val = self.eval(cx, condition);
        let mut ty = match val {
            Some(v) => dispatch::get_type(cx, v),
            None => {
                let no_type = cx.no_type();
                Some(types::get_default_type_info(cx.sema, no_type))
            }
        };
        let boolean_type = cx.boolean_type();
        let expected = types::get_default_type_info(cx.sema, boolean_type);
        let condition = cx.coerce(condition, &mut ty, Some(expected), true, false);
        cx.ast.get_mut::<ConditionalExpression>(id).condition = condition;

        // ISSUE (Java): what should be the rules for type compatibility
        // between the two results? Context.coerce pushes coercions into
        // each branch.
        let thenexpr = cx.ast.get::<ConditionalExpression>(id).thenexpr;
        let thenvalue = self.eval(cx, thenexpr);
        cx.ast.get_mut::<ConditionalExpression>(id).thenvalue = thenvalue;

        let elseexpr = cx.ast.get::<ConditionalExpression>(id).elseexpr;
        let elsevalue = self.eval(cx, elseexpr);
        cx.ast.get_mut::<ConditionalExpression>(id).elsevalue = elsevalue;

        None
    }

    /// The value of the last item; every other item's result is discarded.
    // java: ConstantEvaluator.java:2233 evaluate(Context, ListNode)
    pub fn list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let mut val = None;
        let size = cx.ast.get::<List>(id).items.len();
        for i in 0..size {
            let item = cx.ast.get::<List>(id).items[i].expect("asc: NPE: null ListNode item");
            val = self.eval(cx, item);
            if i + 1 != size {
                query::void_result(cx.ast, item);
            }
        }
        val
    }

    // java: ConstantEvaluator.java:3418 evaluate(Context, ErrorNode)
    pub fn error(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let ParseError {
            error_arg,
            error_code,
        } = *cx.ast.get::<ParseError>(id);
        let pos = query::pos(cx.ast, id);
        let arg = cx.atoms.str(error_arg).to_owned();
        match u32::try_from(error_code)
            .ok()
            .and_then(ErrorCode::from_code)
        {
            Some(code) => cx.error(pos, code, &[&arg]),
            None => crate::ice!(cx, pos, "ErrorNode with unknown error code {error_code}"),
        }
        let t = cx.no_type();
        type_prototype(cx, t)
    }

    // java: ConstantEvaluator.java:3424 evaluate(Context, ToObjectNode)
    pub fn to_object(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let expr = cx.ast.get::<ToObject>(id).expr;
        let v = self
            .eval(cx, expr)
            .expect("asc: NPE: ToObjectNode.expr evaluated to null");
        let mut actual = dispatch::get_type(cx, v);
        let no_type = cx.no_type();
        let expected = types::get_default_type_info(cx.sema, no_type);
        let expr = cx.coerce(expr, &mut actual, Some(expected), false, false);
        cx.ast.get_mut::<ToObject>(id).expr = expr;
        let actual = actual.expect("asc: NPE: ToObjectNode without an actual type");
        type_info_prototype(cx, actual)
    }

    // java: ConstantEvaluator.java:3431 evaluate(Context, LoadRegisterNode)
    pub fn load_register(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let t = cx
            .ast
            .get::<LoadRegister>(id)
            .r#type
            .expect("asc: NPE: LoadRegisterNode.type");
        let t = cx.sema.as_type(t);
        type_prototype(cx, t)
    }

    // java: ConstantEvaluator.java:3436 evaluate(Context, StoreRegisterNode)
    pub fn store_register(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let StoreRegister { expr, r#type, .. } = *cx.ast.get::<StoreRegister>(id);
        let t = cx
            .sema
            .as_type(r#type.expect("asc: NPE: StoreRegisterNode.type"));
        let val = self.eval(cx, expr);
        let mut ty = val.and_then(|v| dispatch::get_type(cx, v));
        let expected = types::get_default_type_info(cx.sema, t);
        let expr = cx.coerce(expr, &mut ty, Some(expected), false, false);
        cx.ast.get_mut::<StoreRegister>(id).expr = expr;
        type_prototype(cx, t)
    }

    // java: ConstantEvaluator.java:3444 evaluate(Context, RegisterNode)
    pub fn register(&mut self, cx: &mut Cx, _id: NodeId) -> Option<Value> {
        let t = cx.void_type();
        type_prototype(cx, t)
    }

    // java: ConstantEvaluator.java:3449 evaluate(Context, HasNextNode)
    pub fn has_next(&mut self, cx: &mut Cx, _id: NodeId) -> Option<Value> {
        let t = cx.boolean_type();
        type_prototype(cx, t)
    }

    // java: ConstantEvaluator.java:3510 evaluate(Context, BoxNode)
    pub fn box_(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let expr = cx.ast.get::<BoxExpr>(id).expr;
        self.eval(cx, expr);
        let t = cx.no_type();
        type_prototype(cx, t)
    }

    // java: ConstantEvaluator.java:3516 evaluate(Context, CoerceNode)
    pub fn coerce(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let Coerce { expr, expected, .. } = *cx.ast.get::<Coerce>(id);
        self.eval(cx, expr);
        let expected = expected.expect("asc: NPE: CoerceNode.expected");
        type_info_prototype(cx, expected)
    }

    /// The base class prototype of the explicit `super(expr)` type, or of
    /// the class two scopes down; else `Object.prototype`.
    // java: ConstantEvaluator.java:3962 evaluate(Context, SuperExpressionNode)
    pub fn super_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let mut super_value = Value::Obj(cx.sema.b.object_prototype);

        // All error cases are handled by the flow analyzer.
        let this_value = match cx.ast.get::<SuperExpression>(id).expr {
            Some(expr) => self
                .eval(cx, expr)
                .and_then(Value::as_obj)
                .and_then(|o| cx.sema.try_type(o)),
            None => {
                let scope_depth = cx.get_scopes().len() as i32 - 1;
                let val = cx.scope_at(scope_depth - 2);
                cx.sema.try_type(val)
            }
        };

        if let Some(base) = this_value.and_then(|t| cx.sema.type_data(t).baseclass) {
            // `this_value.baseclass.prototype` (Java would return `null` for
            // a base class without a prototype).
            super_value = type_prototype(cx, base)?;
        }
        Some(super_value)
    }

    // java: ConstantEvaluator.java:4034 evaluate(Context, RestExpressionNode)
    pub fn rest_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let pos = query::pos(cx.ast, id);
        cx.internal_error(pos, "RestExpressionNode not yet implemented");
        None
    }

    // java: ConstantEvaluator.java:4117 evaluate(Context, LiteralXMLNode)
    pub fn literal_xml(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let LiteralXml {
            list, is_xmllist, ..
        } = *cx.ast.get::<LiteralXml>(id);
        if let Some(list) = list {
            self.eval(cx, list);
        }
        let t = if is_xmllist {
            cx.xml_list_type()
        } else {
            cx.xml_type()
        };
        type_prototype(cx, t)
    }

    // java: ConstantEvaluator.java:4168 evaluate(Context, EmptyElementNode)
    pub fn empty_element(&mut self, _cx: &mut Cx, _id: NodeId) -> Option<Value> {
        None
    }

    // java: ConstantEvaluator.java:4193 evaluate(Context, TypeExpressionNode)
    pub fn type_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let expr = cx
            .ast
            .get::<TypeExpression>(id)
            .expr
            .expect("asc: NPE: TypeExpressionNode.expr");
        self.eval(cx, expr)
    }
}

#[cfg(test)]
mod tests;
