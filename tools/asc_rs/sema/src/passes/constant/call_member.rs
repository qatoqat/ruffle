// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ConstantEvaluator.java (call member)
//!
//! Owner: WP G3. The `evaluate` arms for `ApplyTypeExprNode`, `CallExpressionNode`, `InvokeNode`, `DeleteExpressionNode`, `GetExpressionNode`, `SetExpressionNode`, `MemberExpressionNode`, `IncrementNode`, `ArgumentListNode`.
//! Helper functions used only by these arms follow them.

use asc_syntax::ast::query;
use asc_syntax::ast::{
    ApplyTypeExpr, ArgumentList, CallExpression, ClassDefinition, Coerce, DeleteExpression,
    FunctionCommon, GetExpression, Increment, Invoke, MemberExpression, QualifiedExpression,
    QualifiedIdentifier, SelMode, Selector, SetExpression,
};
use asc_syntax::token::TokenKind;

use crate::Cx;
use crate::builder::BuilderTag;
use crate::diag::ErrorCode;
use crate::flow::bitset;
use crate::flow::defuse;
use crate::idx::{Atom, NodeId, ObjId, RefId, SlotId, TypeInfoId};
use crate::namespace::NsId;
use crate::numeric::usage;
use crate::object;
use crate::reference::{self, RefFlags};
use crate::runtime::{
    SLOT_GLOBAL_DECREMENT_OP, SLOT_GLOBAL_DELETE_OP, SLOT_GLOBAL_INCREMENT_OP,
    UNARY_CHECK_FILTER_OP, UNARY_HAS_MORE_NAMES, UNARY_NEXT_NAME, UNARY_NEXT_VALUE,
    UNARY_TO_XML_ATTR_STRING, UNARY_TO_XML_STRING,
};
use crate::slot::{SlotFlags, SlotKind, param};
use crate::types::{self, TypeId};
use crate::value::{Value, dispatch};

use super::ConstantEvaluator;

const GET: i32 = TokenKind::Get as i32;
const SET: i32 = TokenKind::Set as i32;
const NEW: i32 = TokenKind::New as i32;
const EMPTY: i32 = TokenKind::Empty as i32;

impl ConstantEvaluator {
    // java: ConstantEvaluator.java:481 evaluate(Context, ApplyTypeExprNode)
    pub fn apply_type_expr(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        no_type_info(cx); // `TypeInfo type = cx.noType().getDefaultTypeInfo();`
        let kind = EMPTY;
        let r = cx.ast.get::<ApplyTypeExpr>(id).sel.r#ref;
        if let Some(r) = r {
            let expr = sel_expr(cx, id);
            let val = self.eval(cx, expr);
            self.calc_use_definitions(cx, r);

            reference::get_slot(cx, r, kind);
            reference::get_type(cx, r, kind);

            if cx.use_static_semantics() {
                let t = val
                    .and_then(Value::as_obj)
                    .and_then(|o| cx.sema.try_type(o));
                let no_type = cx.no_type();
                if let Some(t) = t
                    && t != no_type
                    && !cx.sema.type_data(t).is_parameterized
                {
                    cx.internal_error(crate::cx::NO_POS, "Illegal use of parameterized type");
                }
            }
        }
        r.map(Value::Ref)
    }

    // java: ConstantEvaluator.java:508 evaluate(Context, CallExpressionNode)
    pub fn call_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let call = *cx.ast.get::<CallExpression>(id);
        let pos = query::pos(cx.ast, id);
        let mut slot: Option<SlotId> = None;
        let mut ty = Some(no_type_info(cx));
        let kind = if call.is_new { NEW } else { EMPTY };

        if let Some(r) = call.sel.r#ref {
            self.calc_use_definitions(cx, r);

            slot = reference::get_slot(cx, r, kind);
            ty = Some(reference::get_type(cx, r, kind));
            if cx.use_static_semantics() && slot.is_none() {
                slot = reference::get_slot(cx, r, GET);
                // Check for function/Class valued properties and getter
                // functions which return functions/Classes.
                if let Some(s) = slot {
                    let t = slot_type_value(cx, s);
                    // Note: you can call a Class valued var, it acts like
                    // an explicit cast.
                    if t != Some(cx.type_type())
                        && t != Some(cx.function_type())
                        && t != Some(cx.object_type())
                        && t != Some(cx.no_type())
                    {
                        slot = None;
                        // Don't permanently bind to the get slot.
                        cx.sema.refs[r].slot = None;
                    }
                }

                if slot.is_none() {
                    let name = cx.sema.refs[r].name;
                    let base = cx.sema.refs[r].base;
                    match base {
                        None => {
                            if cx.sema.statics.with_depth == -1 {
                                let name = atom_str(cx, name);
                                cx.error(pos, ErrorCode::StrictPlainUndefinedMethod, &[&name]);
                            }
                        }
                        // Note: Function is dynamic, but methods of a class
                        // are MethodClosures, a non-dynamic subclass of
                        // Function; the builder tells a global function
                        // from the others.
                        Some(base) if is_sealed_base(cx, base) => {
                            let is_type = cx.sema.try_type(base).is_some();
                            let typed = is_type
                                || cx.sema.objects[base].ty.is_some_and(|ti| {
                                    let tv = cx.sema.type_infos[ti].get_type_value();
                                    tv != cx.no_type()
                                });
                            if typed {
                                let class_name = if is_type {
                                    "Class".to_owned()
                                } else {
                                    type_name(cx, base)
                                };
                                let code = if object::has_name_unqualified(cx, base, name, GET) {
                                    ErrorCode::InaccessibleMethodReference
                                } else {
                                    ErrorCode::StrictUndefinedMethod
                                };
                                let name = atom_str(cx, name);
                                cx.error(pos, code, &[&name, &class_name]);
                            }
                        }
                        Some(_) => {}
                    }
                }
                if slot.is_some() {
                    // Don't permanently bind to the get slot.
                    cx.sema.refs[r].slot = None;
                    slot = None;
                }
            }
            if slot.is_none() && call.is_new {
                let call_slot = reference::get_slot(cx, r, EMPTY);
                let get_slot = reference::get_slot(cx, r, GET);
                if let (Some(_), Some(g)) = (call_slot, get_slot)
                    && cx.sema.slots[g].declared_by.is_some_and(|d| {
                        matches!(
                            builder_tag(cx, d),
                            Some(BuilderTag::Class | BuilderTag::Instance)
                        )
                    })
                {
                    cx.error(pos, ErrorCode::MethodIsNotAConstructor, &[]);
                }
            }
            if call.is_new
                && let Some(s) = slot
                && let Some(sty) = cx.sema.slots[s].ty
                && let Some(bui) = types::ti_get_builder(cx.sema, sty)
                && cx.sema.builders[bui]
                    .as_class()
                    .is_some_and(|c| c.is_interface)
            {
                cx.error(pos, ErrorCode::CannotInstantiateInterface, &[]);
            }
        } else {
            let expr = sel_expr(cx, id);
            self.eval(cx, expr);
        }

        let mut call_of_class = false;
        if !call.is_new
            && let Some(r) = call.sel.r#ref
        {
            // cn: in !, global Functions have new slots. Only classes have
            // non-object types for their new slot.
            let new_slot = reference::get_slot(cx, r, NEW);
            if let Some(ns) = new_slot
                && let Some(t) = slot_type_value(cx, ns)
                && t != cx.no_type()
            {
                call_of_class = true;
            }
        }

        if call_of_class {
            // Special treatment of calling a class closure as a function.
            if let Some(args) = call.args {
                if cx.use_static_semantics()
                    && cx.ast.get::<ArgumentList>(args).expected_types.is_none()
                {
                    let t = no_type_info(cx);
                    let a = cx.ast.get_mut::<ArgumentList>(args);
                    a.add_type(Some(t));
                    a.add_decl_style(i32::from(param::PARAM_REQUIRED));
                }
                self.eval(cx, args);
            } else if cx.use_static_semantics() {
                // Explicit cast without an argument. Date() returns
                // (new Date()).toString(), so calling it with no arguments
                // is no error.
                let r = call
                    .sel
                    .r#ref
                    .expect("asc: callOfClass implies a reference");
                if cx.atoms.str(cx.sema.refs[r].name) != "Date" {
                    cx.error(pos, ErrorCode::WrongNumberOfArguments, &["1"]);
                }
            }
        } else if let Some(args) = call.args {
            if let Some(s) = slot {
                let (types, styles) = slot_signature(cx, s);
                let a = cx.ast.get_mut::<ArgumentList>(args);
                a.expected_types = types;
                a.decl_styles = styles;
            }
            if cx.use_static_semantics()
                && call.is_new
                && let Some(r) = call.sel.r#ref
                && reference::get_slot(cx, r, NEW).is_some()
                && cx.ast.get::<ArgumentList>(args).decl_styles.is_none()
            {
                // Calling the default constructor of a class with no
                // constructor declared: no arguments should be supplied.
                cx.error(pos, ErrorCode::WrongNumberOfArguments, &["0"]);
            }
            self.eval(cx, args);
        } else if let Some(s) = slot
            && let Some(styles) = cx.sema.slots[s].get_decl_styles()
            && !styles.is_empty()
            && styles[0] == param::PARAM_REQUIRED
            && cx.use_static_semantics()
        {
            // The function expects arguments.
            let expected = expected_num_args(styles);
            cx.error(pos, ErrorCode::WrongNumberOfArguments, &[&expected]);
        }

        let mut ty = ty.expect("asc: CallExpression type is never null here");
        // A new expression will never result in null, so it's "non-nullable".
        if call.is_new {
            let tv = cx.sema.type_infos[ty].get_type_value();
            ty = types::get_type_info(cx.sema, tv, false);
        }

        prototype(cx, ty)
    }

    // java: ConstantEvaluator.java:671 evaluate(Context, InvokeNode)
    pub fn invoke(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let inv = *cx.ast.get::<Invoke>(id);
        let name = cx.atoms.str(inv.name).to_owned();

        let (index, arg_type, ty) = match name.as_str() {
            "[[HasMoreNames]]" => (UNARY_HAS_MORE_NAMES, cx.int_type(), cx.int_type()),
            "[[NextValue]]" => (UNARY_NEXT_VALUE, cx.int_type(), cx.no_type()),
            "[[NextName]]" => (UNARY_NEXT_NAME, cx.int_type(), cx.string_type()),
            "[[ToXMLString]]" => (UNARY_TO_XML_STRING, cx.no_type(), cx.string_type()),
            "[[ToXMLAttrString]]" => (UNARY_TO_XML_ATTR_STRING, cx.no_type(), cx.string_type()),
            "[[CheckFilterOperand]]" => (UNARY_CHECK_FILTER_OP, cx.no_type(), cx.no_type()),
            // Java `assert(false)` is off in the jar: keep the node as is.
            _ => {
                let ty = cx.no_type();
                if let Some(args) = inv.args {
                    self.eval(cx, args);
                }
                return cx.sema.type_data(ty).prototype.map(Value::Obj);
            }
        };
        let args = inv.args.expect("asc: NPE: InvokeNode without args");
        cx.ast.get_mut::<Invoke>(id).index = index;
        let arg_ti = types::get_default_type_info(cx.sema, arg_type);
        cx.ast.get_mut::<ArgumentList>(args).add_type(Some(arg_ti));

        // `slot` is always null here, so the expected types stay as set.
        self.eval(cx, args);

        cx.sema.type_data(ty).prototype.map(Value::Obj)
    }

    // java: ConstantEvaluator.java:730 evaluate(Context, DeleteExpressionNode)
    pub fn delete_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let r = cx.ast.get::<DeleteExpression>(id).sel.r#ref;
        if let Some(r) = r {
            self.calc_use_definitions(cx, r);
            if cx.use_static_semantics() {
                let expr_pos = query::pos(cx.ast, sel_expr(cx, id));
                let slot = reference::get_slot(cx, r, GET);
                if slot.is_none()
                    && let Some(base) = cx.sema.refs[r].base
                    && is_sealed_base(cx, base)
                {
                    report_undefined_property(cx, expr_pos, r, base);
                }

                let base = cx.sema.refs[r].base;
                let is_dynamic = base.is_some_and(|b| object::is_dynamic(cx.sema, b));

                if slot.is_some() && !self.in_with && !is_dynamic {
                    let name = atom_str(cx, cx.sema.refs[r].name);
                    cx.error(
                        expr_pos,
                        ErrorCode::StrictAttemptToDeleteFixedProperty,
                        &[&name],
                    );
                }
            }
        } else {
            // If it's not a reference, then evaluate it.
            let expr = sel_expr(cx, id);
            self.eval(cx, expr);
        }

        let global = cx
            .builtin_scope()
            .expect("asc: NPE: DeleteExpressionNode without a builtin scope");
        let slot = object::get_slot(cx, global, SLOT_GLOBAL_DELETE_OP);
        // Save the slot in the node for later use by the code generator.
        cx.ast.get_mut::<DeleteExpression>(id).slot = slot;

        let slot = slot.expect("asc: NPE: no global delete operator slot");
        let ty = cx.sema.slots[slot]
            .ty
            .expect("asc: NPE: global delete operator slot without a type");
        prototype(cx, ty)
    }

    // java: ConstantEvaluator.java:785 evaluate(Context, GetExpressionNode)
    pub fn get_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let sel = cx.ast.get::<GetExpression>(id).sel;
        let val;
        if let Some(r) = sel.r#ref {
            self.calc_use_definitions(cx, r);

            if reference::used_before_initialized(cx.sema, r)
                && let Some(s) = reference::get_slot(cx, r, GET)
            {
                cx.sema.slots[s].flags.insert(SlotFlags::NEEDS_INIT);
            }

            val = Some(Value::Ref(r));
            reference::get_type(cx, r, GET);
            if cx.use_static_semantics() {
                let slot = reference::get_slot(cx, r, GET);
                if slot.is_none()
                    && let Some(base) = cx.sema.refs[r].base
                    && is_sealed_base(cx, base)
                {
                    let pos = query::pos(cx.ast, id);
                    report_undefined_property(cx, pos, r, base);
                }
            }
        } else if let Some(base) = sel.base
            && sel.mode == SelMode::LeftBracket
        {
            let expr = sel_expr(cx, id);
            self.eval(cx, expr);
            val = indexed_prototype(cx, base);
        } else {
            // Without a reference, node.expr is a general expression that
            // needs to be evaluated here.
            let expr = sel_expr(cx, id);
            self.eval(cx, expr);
            val = no_type_proto(cx);
        }
        val
    }

    // java: ConstantEvaluator.java:841 evaluate(Context, SetExpressionNode)
    pub fn set_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        // Without a type annotation, the expected type of the definition is
        // the union of types of all uses of this definition, except if this
        // is an indexed put, then it is Object because we can't be sure we
        // have seen all assignments.
        let set = cx.ast.get::<SetExpression>(id).clone();
        let pos = query::pos(cx.ast, id);
        let args = set.args.expect("asc: NPE: SetExpressionNode without args");
        let expr = set
            .sel
            .expr
            .expect("asc: NPE: SetExpressionNode without expr");

        if set.sel.base.is_none() && !query::is_lvalue(cx.ast, expr) {
            cx.error(pos, ErrorCode::AssignmentToNonRefVar, &[]);
        } else if let Some(r) = set.sel.r#ref {
            if set.is_initializer {
                self.calc_use_definitions(cx, r);
                if !reference::used_before_initialized(cx.sema, r) {
                    // If the slot is set before it is declared/initialized,
                    // init it at the top of the method so that the types
                    // agree at branch targets:
                    //
                    //   if( something() )
                    //     x = "blah";
                    //   var x : String = "hi";
                    //
                    // Otherwise the types of x at the end of the if block
                    // would be * and String, a verify error.
                    if let Some(s) = reference::get_slot(cx, r, GET) {
                        cx.sema.slots[s].flags.insert(SlotFlags::NEEDS_INIT);
                    }
                }
            }

            let slot = reference::get_slot(cx, r, SET);
            reference::get_type(cx, r, SET);

            let t = match slot {
                Some(s) => {
                    // The var index tells a setter. For slots inherited
                    // during abc import, this is only accurate for the
                    // original slot.
                    let s = &cx.sema.slots[s];
                    if s.get_var_index() < 0 && s.types.len() == 1 {
                        Some(s.types[0]) // setter: the parameter type
                    } else {
                        s.ty
                    }
                }
                None => Some(no_type_info(cx)),
            };
            cx.ast.get_mut::<ArgumentList>(args).add_type(t);
        } else if let Some(base) = set.sel.base
            && set.sel.mode == SelMode::LeftBracket
        {
            self.eval(cx, expr);
            let mut t = no_type_info(cx);
            if let Some(bti) = cx.sema.objects[base].ty {
                let tv = cx.sema.type_infos[bti].get_type_value();
                t = match cx.sema.type_data(tv).indexed_type {
                    Some(it) => types::get_default_type_info(cx.sema, it),
                    None => no_type_info(cx),
                };
            }
            cx.ast.get_mut::<ArgumentList>(args).add_type(Some(t));
        } else {
            self.eval(cx, expr); // Only do this if there is no ref.
            let t = no_type_info(cx);
            cx.ast.get_mut::<ArgumentList>(args).add_type(Some(t));
        }

        let val = self.eval(cx, args);
        let ty = match val {
            Some(v) => dispatch::get_type(cx, v),
            None => Some(no_type_info(cx)),
        };

        if cx.use_static_semantics()
            && let Some(r) = set.sel.r#ref
        {
            self.check_set_expression(cx, id, r, args, val);
        }

        let gen_mask = bitset::def_mask(set.gen_bits);
        cx.set_def_type(gen_mask.as_ref(), ty);

        let kill = defuse::get_kill_bits(cx.ast, cx.sema, id);
        let gen_bits = defuse::get_gen_bits(cx.ast, cx.sema, id);
        self.reset_rch_bits(cx, kill.as_ref(), gen_bits.as_ref());

        if let Some(r) = set.sel.r#ref {
            self.calc_use_definitions(cx, r);
        }

        cx.ast.get_mut::<SetExpression>(id).value_type = ty; // for use at code gen time

        val
    }

    /// The `-strict` checks of an assignment through a reference: to a
    /// class, a function, a constant, a read-only or an undefined property.
    // java: ConstantEvaluator.java:925 evaluate(Context, SetExpressionNode) (the useStaticSemantics block)
    fn check_set_expression(
        &self,
        cx: &mut Cx,
        id: NodeId,
        r: RefId,
        args: NodeId,
        val: Option<Value>,
    ) {
        let pos = query::pos(cx.ast, id);
        let name = cx.sema.refs[r].name;
        let slot = reference::get_slot(cx, r, SET);

        // The number of kill bits that reach this definition (should be 0).
        let kill = defuse::get_kill_bits(cx.ast, cx.sema, id);
        let rchkill_bits_count = bitset::and_count(self.rch_bits.as_ref(), kill.as_ref());
        let scope_index = cx.sema.refs[r].get_scope_index();
        let base_index = cx.get_scopes().len() as i32 - 1;

        let const_slot = slot.filter(|&s| cx.sema.slots[s].flags.contains(SlotFlags::CONST));
        let const_type = const_slot.map(|s| {
            let ti = cx.sema.slots[s]
                .ty
                .expect("asc: NPE: const slot without a type");
            cx.sema.type_infos[ti].get_type_value()
        });

        if let Some(s) = const_slot
            && const_type == Some(cx.type_type())
        {
            // The synthetic assignment invented for a class definition:
            // authors can't assign a var directly to a class.
            let first = first_arg(cx, args);
            if !cx.ast.is::<ClassDefinition>(first)
                // Only a class slot has a value.
                && cx.sema.slots[s].get_object_value().is_some()
            {
                let name = atom_str(cx, name);
                cx.error(pos, ErrorCode::AssignmentToDefinedClass, &[&name]);
            }
        } else if let Some(s) = const_slot
            && const_type == Some(cx.function_type())
        {
            let first = first_arg(cx, args);
            // The synthetic assignment invented for a function definition?
            let is_fdn = cx
                .ast
                .try_get::<FunctionCommon>(first)
                .is_some_and(|f| f.def.is_some());
            if !is_fdn {
                // If the base type is XML or XMLList, ignore: the property
                // may evaluate to a non-function at runtime (e.g. `.name`).
                let is_xml_prop = is_xml_base(cx, r);
                if !is_xml_prop && cx.sema.slots[s].get_object_value().is_some() {
                    let name = atom_str(cx, name);
                    cx.error(pos, ErrorCode::AssignmentToDefinedFunction, &[&name]);
                }
            }
        } else if let Some(s) = const_slot
            && (cx.sema.slots[s].flags.contains(SlotFlags::IMPORTED)
                || scope_index != base_index
                || dispatch::has_value(cx.sema, val.expect("asc: NPE: assignment value is null"))
                || rchkill_bits_count > 0)
        {
            cx.error(pos, ErrorCode::AssignmentToConstVar, &[]);
        } else if slot.is_none() {
            // If there is no set but there is a get, then the property is
            // read only. Post an error.
            if let Some(s) = reference::get_slot(cx, r, GET) {
                let is_function = cx.sema.slots[s].ty.is_some_and(|ti| {
                    cx.sema.type_infos[ti].get_type_value() == cx.function_type()
                });
                // Only the slot of a non-anonymous function has a value.
                if is_function && cx.sema.slots[s].get_object_value().is_some() {
                    let first = first_arg(cx, args);
                    let cn = cx.ast.try_get::<Coerce>(first).copied();
                    // Not the synthetic assignment invented for a function
                    // definition: authors can't assign a var directly to a
                    // function.
                    if !query::is_synthetic(cx.ast, first)
                        || cn.is_some_and(|c| !cx.ast.is::<FunctionCommon>(c.expr))
                    {
                        let is_xml_prop = is_xml_base(cx, r);
                        if !is_xml_prop {
                            let pos = if pos == 0 {
                                query::pos(cx.ast, sel_expr(cx, id))
                            } else {
                                pos
                            };
                            let name = atom_str(cx, name);
                            cx.error(pos, ErrorCode::AssignmentToDefinedFunction, &[&name]);
                        }
                    }
                } else {
                    cx.error(pos, ErrorCode::PropertyIsReadOnly, &[]);
                }
            } else if let Some(base) = cx.sema.refs[r].base
                && is_sealed_base(cx, base)
            {
                let expr_pos = query::pos(cx.ast, sel_expr(cx, id));
                report_undefined_property(cx, expr_pos, r, base);
            }
        }
    }

    // java: ConstantEvaluator.java:1196 evaluate(Context, MemberExpressionNode)
    pub fn member_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let m = *cx.ast.get::<MemberExpression>(id);
        let selector = m.selector;

        if let Some(base_node) = m.base {
            let base = self.eval(cx, base_node);
            // cn: if base is a conditional or otherwise untypeable, force
            // coerce to Object, i.e. (a > b ? "1" : 22.22).toString().
            let ty = match base {
                None => {
                    let mut actual = None;
                    let expected = no_type_info(cx);
                    let coerced = cx.coerce(base_node, &mut actual, Some(expected), false, true);
                    cx.ast.get_mut::<MemberExpression>(id).base = Some(coerced);
                    let ty = no_type_info(cx);
                    if let Some(r) = m.r#ref {
                        cx.sema.refs[r].base = types::ti_get_prototype(cx.sema, ty);
                    }
                    ty
                }
                Some(b) => dispatch::get_type(cx, b).expect("asc: Value.getType is never null"),
            };

            if let Some(base) = base {
                if let Some(r) = m.r#ref {
                    if cx.sema.type_infos[ty].get_type_value() == cx.type_type() {
                        let val = dispatch::get_value(cx, base);
                        cx.sema.refs[r].base = val.and_then(Value::as_obj);
                    } else {
                        cx.sema.refs[r].base = types::ti_get_prototype(cx.sema, ty);
                    }

                    if types::ti_is_interface(cx.sema, ty)
                        && !cx.sema.refs[r].flags.contains(RefFlags::HAS_QUALIFIER)
                    {
                        // An unqualified reference through an interface type
                        // gets all the interface namespaces.
                        let tv = cx.sema.type_infos[ty].get_type_value();
                        let namespaces: Vec<NsId> =
                            crate::walkers::InterfaceWalker::new(cx.sema, tv.obj(), true)
                                .map(|proto| {
                                    let ti = cx.sema.objects[proto]
                                        .ty
                                        .expect("asc: NPE: interface prototype without a type");
                                    // QUIRK: the interface TypeValue itself is
                                    // the qualifier (a plain ObjectValue used
                                    // as a namespace, see Sema::ns_kind).
                                    NsId(cx.sema.type_infos[ti].get_type_value().obj())
                                })
                                .collect();
                        cx.sema.refs[r].namespaces = cx.sema.ns_sets.intern(&namespaces);
                    }
                } else if cx.ast.get::<Selector>(selector).mode == SelMode::LeftBracket {
                    let proto = types::ti_get_prototype(cx.sema, ty);
                    cx.ast.get_mut::<Selector>(selector).base = proto;
                }
            }
        } else if let Some(r) = m.r#ref {
            if cx.use_static_semantics() {
                self.check_unbound_member(cx, selector, r);
            }
            let sel = *cx.ast.get::<Selector>(selector);
            if sel.is_package && cx.sema.refs[r].get_slot_index(GET) < 0 {
                let expr_pos = query::pos(cx.ast, sel_expr(cx, selector));
                let name = atom_str(cx, cx.sema.refs[r].name);
                cx.error(expr_pos, ErrorCode::IllegalPackageReference, &[&name]);
            }
        }

        let val = self.eval(cx, selector);

        // If the base is an XML or XMLList, return type * to avoid possibly
        // bogus -strict type coercion errors.
        let base = cx.ast.get::<MemberExpression>(id).base;
        if let Some(b) = base
            && let Some(mb_ref) = cx.ast.try_get::<MemberExpression>(b).map(|m| m.r#ref)
        {
            let s = mb_ref.and_then(|r| reference::get_slot(cx, r, GET));
            let slot_type = s.and_then(|s| slot_type_value(cx, s));
            if slot_type == Some(cx.xml_type()) || slot_type == Some(cx.xml_list_type()) {
                // A property like .name may resolve to a method slot, but
                // might be a dynamically defined xml attribute or child.
                return no_type_proto(cx);
            }
        }

        val
    }

    /// The `-strict` "property not found" checks of a member expression
    /// without a base.
    // java: ConstantEvaluator.java:1260 evaluate(Context, MemberExpressionNode) (the useStaticSemantics block)
    fn check_unbound_member(&self, cx: &mut Cx, selector: NodeId, r: RefId) {
        let mut is_dynamic = false;
        if let Some(base) = cx.sema.refs[r].base {
            // Only global Functions are dynamic; methods of a class are
            // MethodClosures, a non-dynamic subclass of Function.
            is_dynamic = object::is_dynamic(cx.sema, base)
                && !{
                    let ti = object::get_type(cx, base);
                    cx.sema.type_infos[ti].get_type_value() == cx.function_type()
                        && builder_tag(cx, base) == Some(BuilderTag::Global)
                };
        }

        let is_set = cx.ast.is::<SetExpression>(selector);
        let ref_type = if is_set { SET } else { GET };
        let slot = reference::get_slot(cx, r, ref_type);
        // cn: Function is declared dynamic in Function.as, but it's not
        // dynamic in !
        if slot.is_some() || self.in_with || is_dynamic {
            return;
        }

        let name = cx.sema.refs[r].name;
        let sel_expr_id = sel_expr(cx, selector);
        let expr_pos = query::pos(cx.ast, sel_expr_id);
        let is_qualified = cx.ast.is::<QualifiedIdentifier>(sel_expr_id);

        let scopes = cx.get_scopes().to_vec();
        let mut found = false;
        for scope in scopes {
            if builder_tag(cx, scope) == Some(BuilderTag::Instance)
                // If it was qualified, fall through to the normal unfound
                // property error.
                && !is_qualified
                && object::has_name_unqualified(cx, scope, name, GET)
            {
                let ti = cx.sema.objects[scope]
                    .ty
                    .expect("asc: NPE: instance scope without a type");
                let class_name = qname_string(cx, ti);
                let n = atom_str(cx, name);
                cx.error(
                    expr_pos,
                    ErrorCode::InaccessiblePropertyReference,
                    &[&n, &class_name],
                );
                found = true;
                break;
            }
        }
        // Bad function calls have already been reported by the call.
        if found || cx.ast.is::<CallExpression>(selector) {
            return;
        }

        let mut qualified_pkg_name: Option<Atom> = None;
        if is_qualified {
            let ns = cx.sema.ns_sets.get(cx.sema.refs[r].namespaces)[0];
            if object::is_package(cx.sema, ns.obj()) {
                qualified_pkg_name = Some(cx.sema.ns_name(ns));
            }
        }
        if is_set {
            let slot = reference::get_slot(cx, r, GET);
            let is_defined_function = slot.is_some_and(|s| {
                slot_type_value(cx, s).is_some_and(|t| t == cx.function_type())
                    && cx.sema.slots[s].get_object_value().is_some()
            });
            // Attempting to set a function is caught by the
            // SetExpressionNode.
            if !is_defined_function {
                let n = atom_str(cx, name);
                match qualified_pkg_name {
                    Some(pkg) => {
                        let pkg = atom_str(cx, pkg);
                        cx.error(expr_pos, ErrorCode::UnfoundPackageProperty, &[&n, &pkg]);
                    }
                    None => cx.error(expr_pos, ErrorCode::UnfoundProperty, &[&n]),
                }
            }
        } else {
            let n = reference::get_diagnostic_type_name(cx.sema, r);
            let n = atom_str(cx, n);
            match qualified_pkg_name {
                Some(pkg) => {
                    let pkg = atom_str(cx, pkg);
                    cx.error(expr_pos, ErrorCode::UnfoundPackageProperty, &[&n, &pkg]);
                }
                None => cx.error(expr_pos, ErrorCode::UnfoundProperty, &[&n]),
            }
        }
    }

    // java: ConstantEvaluator.java:1463 evaluate(Context, IncrementNode)
    pub fn increment(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let inc = *cx.ast.get::<Increment>(id);
        let pos = query::pos(cx.ast, id);
        let expr = sel_expr(cx, id);
        let mut val = self.eval(cx, expr);
        if !matches!(inc.sel.mode, SelMode::Dot | SelMode::Empty) {
            val = None;
        }

        let ty = match val {
            Some(v) => dispatch::get_type(cx, v),
            None => None,
        };

        let invalid_operand = if inc.op == TokenKind::PlusPlus {
            ErrorCode::InvalidIncrementOperand
        } else {
            ErrorCode::InvalidDecrementOperand
        };
        if let Some(r) = inc.sel.r#ref {
            self.calc_use_definitions(cx, r);
            let slot = reference::get_slot(cx, r, GET);
            if cx.use_static_semantics()
                && slot.is_none()
                && let Some(base) = cx.sema.refs[r].base
                && is_sealed_base(cx, base)
            {
                report_undefined_property(cx, pos, r, base);
            }

            // FIXME (Java, tpr): the VariableSlot test is there because vars
            // don't get a set slot.
            if let Some(s) = slot
                && !matches!(cx.sema.slots[s].kind, SlotKind::Variable { .. })
                && reference::get_slot(cx, r, SET).is_none()
            {
                cx.error(pos, invalid_operand, &[]);
            }
        } else {
            let qen = query::get_identifier(cx.ast, id)
                .and_then(|i| cx.ast.try_get::<QualifiedExpression>(i));
            if qen.is_some_and(|q| q.nss.is_some()) {
                // A case we just don't handle; might need a more
                // descriptive message.
                cx.error(pos, invalid_operand, &[]);
            }
        }

        let global = cx
            .builtin_scope()
            .expect("asc: NPE: IncrementNode without a builtin scope");
        let mut slot_index = match inc.op {
            // [ed] re-enable incrementlocal only when no coercion is needed.
            TokenKind::PlusPlus => SLOT_GLOBAL_INCREMENT_OP,
            TokenKind::MinusMinus => SLOT_GLOBAL_DECREMENT_OP,
            // Java `assert(false)` is off in the jar.
            _ => 0,
        };

        // Overloading does not work correctly for uints.
        if let Some(t) = ty {
            let tv = cx.sema.type_infos[t].get_type_value();
            if tv != cx.uint_type() {
                slot_index = object::get_overload_index_unary(cx, global, slot_index, Some(tv));
            }
        }
        let node_slot = object::get_slot(cx, global, slot_index);
        cx.ast.get_mut::<Increment>(id).slot = node_slot;

        let s = val
            .and_then(Value::as_ref)
            .and_then(|r| reference::get_slot(cx, r, GET));
        // The static type from the reference value, or the literal.
        let mut atype = match (s, val) {
            (Some(s), _) => cx.sema.slots[s].ty,
            (None, Some(v)) => dispatch::get_type(cx, v),
            (None, None) => Some(no_type_info(cx)),
        };

        let current_number_type = match inc.number_usage.map(|u| cx.sema.number_usages[u].usage) {
            Some(usage::USE_INT) => cx.int_type(),
            Some(usage::USE_UINT) => cx.uint_type(),
            Some(usage::USE_DECIMAL) => cx
                .decimal_type()
                .expect("asc: NPE: decimalType() is null without es4 numerics"),
            _ => cx.double_type(),
        };
        let expected = types::get_default_type_info(cx.sema, current_number_type);
        // QUIRK: the coerced node is dropped (Java does not store the result).
        let expr = sel_expr(cx, id);
        cx.coerce(expr, &mut atype, Some(expected), false, false);

        ty.and_then(|t| prototype(cx, t))
    }

    // java: ConstantEvaluator.java:2135 evaluate(Context, ArgumentListNode)
    pub fn argument_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let mut result: Option<Value> = None;
        let mut actual: Option<TypeInfoId>;

        let (items_size, types_size, has_styles) = {
            let a = cx.ast.get::<ArgumentList>(id);
            (
                a.items.len(),
                a.expected_types.as_ref().map_or(0, Vec::len),
                a.decl_styles.as_ref().is_some_and(|s| !s.is_empty()),
            )
        };
        let item_at = |cx: &Cx, i: usize| {
            cx.ast.get::<ArgumentList>(id).items[i].expect("asc: NPE: null argument")
        };
        let type_at = |cx: &Cx, i: usize| {
            cx.ast
                .get::<ArgumentList>(id)
                .expected_types
                .as_ref()
                .expect("asc: NPE: ArgumentListNode.expected_types is null")[i]
        };
        let style_at = |cx: &Cx, i: usize| -> u8 {
            *cx.ast
                .get::<ArgumentList>(id)
                .decl_styles
                .as_ref()
                .expect("asc: NPE: ArgumentListNode.decl_styles is null")
                .get(i)
                .expect("asc: ArrayIndexOutOfBoundsException in ByteList.at")
        };

        if has_styles {
            // Parameter types were declared for this function: match them
            // against the arguments supplied.
            let mut param_count = 0usize;
            let (mut val_index, mut type_index) = (0usize, 0usize);

            // void is used for a class based method which declares no
            // arguments.
            let first_is_void = match type_at(cx, 0) {
                Some(t) => cx.sema.type_infos[t].get_type_value() == cx.void_type(),
                None => true,
            };
            if !first_is_void {
                while val_index < items_size && type_index < types_size {
                    let item = item_at(cx, val_index);
                    let ty = type_at(cx, type_index);

                    let val = self.eval(cx, item);
                    actual = None;
                    if let Some(v) = val {
                        actual = dispatch::get_type(cx, v);
                    }

                    if style_at(cx, param_count) != param::PARAM_REST {
                        let c = cx.coerce(item, &mut actual, ty, false, false);
                        cx.ast.get_mut::<ArgumentList>(id).items[val_index] = Some(c);
                        result = ty.and_then(|t| prototype(cx, t));
                        param_count += 1;
                    } else {
                        let no = no_type_info(cx);
                        let c = cx.coerce(item, &mut actual, Some(no), false, false);
                        cx.ast.get_mut::<ArgumentList>(id).items[val_index] = Some(c);
                        result = actual.and_then(|t| prototype(cx, t));
                        type_index = type_index.wrapping_sub(1);
                    }
                    val_index += 1;
                    type_index = type_index.wrapping_add(1);
                }
            }
            if cx.use_static_semantics() {
                let too_many_args = val_index < items_size;
                let too_few_args =
                    type_index < types_size && style_at(cx, param_count) == param::PARAM_REQUIRED;

                if too_many_args || too_few_args {
                    let mut expected_num_args = if style_at(cx, 0) == param::PARAM_VOID {
                        0
                    } else {
                        types_size
                    };
                    if too_few_args {
                        while expected_num_args > 0 {
                            if style_at(cx, expected_num_args - 1) == param::PARAM_REQUIRED {
                                break;
                            }
                            expected_num_args -= 1;
                        }
                    } else if expected_num_args == 1 && style_at(cx, 0) == param::PARAM_VOID {
                        expected_num_args = 0;
                    }

                    let code = if too_few_args {
                        ErrorCode::WrongNumberOfArguments
                    } else {
                        ErrorCode::TooManyArguments
                    };
                    let pos = query::pos(cx.ast, id);
                    cx.error(pos, code, &[&expected_num_args.to_string()]);
                }
            }
            while val_index < items_size {
                // Too few arguments: still evaluate the remaining ones.
                let item = item_at(cx, val_index);
                self.eval(cx, item);
                val_index += 1;
            }
        } else {
            for i in 0..items_size {
                let item = item_at(cx, i);

                let val = self.eval(cx, item);
                actual = match val {
                    Some(v) => dispatch::get_type(cx, v),
                    None => None,
                };

                let expected = if i >= types_size {
                    None
                } else {
                    type_at(cx, i)
                };

                let c = cx.coerce(item, &mut actual, expected, false, false);
                cx.ast.get_mut::<ArgumentList>(id).items[i] = Some(c);
                result = match expected.or(actual) {
                    Some(t) => prototype(cx, t),
                    None => None,
                };
            }
        }

        result
    }
}

// ---- helpers (Rust only) ----

/// `node.args.items.get(0)` of an assignment.
// java: n/a — `node.args.items.get(0)` with Java's NPE
fn first_arg(cx: &Cx, args: NodeId) -> NodeId {
    cx.ast.get::<ArgumentList>(args).items[0]
        .expect("asc: NPE: null first argument of a SetExpressionNode")
}

/// `node.expr` of a selector node (Java would NPE on `null`).
// java: n/a — `SelectorNode.expr` read with Java's NPE
fn sel_expr(cx: &Cx, id: NodeId) -> NodeId {
    cx.ast
        .get::<Selector>(id)
        .expr
        .expect("asc: NPE: SelectorNode.expr is null")
}

/// `cx.noType().getDefaultTypeInfo()`.
// java: n/a — `cx.noType().getDefaultTypeInfo()`
pub(super) fn no_type_info(cx: &mut Cx) -> TypeInfoId {
    let no_type = cx.no_type();
    types::get_default_type_info(cx.sema, no_type)
}

/// `cx.noType().prototype`.
// java: n/a — `cx.noType().prototype`
pub(super) fn no_type_proto(cx: &mut Cx) -> Option<Value> {
    let no_type = cx.no_type();
    cx.sema.type_data(no_type).prototype.map(Value::Obj)
}

/// `typeInfo.getPrototype()` as a value.
// java: n/a — `TypeInfo.getPrototype()` (TypeInfo.java:122) as a `Value`
pub(super) fn prototype(cx: &mut Cx, ti: TypeInfoId) -> Option<Value> {
    types::ti_get_prototype(cx.sema, ti).map(Value::Obj)
}

/// `slot.getType() != null ? slot.getType().getTypeValue() : null`.
// java: n/a — `slot.getType().getTypeValue()` with a null check
fn slot_type_value(cx: &Cx, s: SlotId) -> Option<TypeId> {
    cx.sema.slots[s]
        .ty
        .map(|ti| cx.sema.type_infos[ti].get_type_value())
}

/// The builder kind of an object (`null` builder: no kind).
// java: n/a — `ob.builder instanceof XxxBuilder`
fn builder_tag(cx: &Cx, ob: ObjId) -> Option<BuilderTag> {
    cx.sema.objects[ob].builder.map(|b| cx.sema.builder_tag(b))
}

/// An interned string for a message argument.
// java: n/a — `String` message argument
fn atom_str(cx: &Cx, a: Atom) -> String {
    cx.atoms.str(a).to_owned()
}

/// `typeInfo.getName(cx).toString()`.
// java: n/a — `TypeInfo.getName(Context).toString()`
fn qname_string(cx: &mut Cx, ti: TypeInfoId) -> String {
    let q = types::ti_get_name_cx(cx, ti);
    let a = q.to_java_string(cx.sema, cx.atoms);
    atom_str(cx, a)
}

/// `base.getType(cx).getName(cx).toString()`.
// java: n/a — `ObjectValue.getType(Context).getName(Context).toString()`
fn type_name(cx: &mut Cx, base: ObjId) -> String {
    let ti = object::get_type(cx, base);
    qname_string(cx, ti)
}

/// `!base.isDynamic() || (base.getType(cx).getTypeValue() == cx.functionType()
/// && !(base.builder instanceof GlobalBuilder))`: properties of `base` can
/// be checked at compile time (only global Functions are dynamic; methods
/// of a class are MethodClosures, a non-dynamic subclass of Function).
// java: n/a — the condition repeated in ConstantEvaluator.java:550, :741, :808, :1006, :1482
fn is_sealed_base(cx: &mut Cx, base: ObjId) -> bool {
    if !object::is_dynamic(cx.sema, base) {
        return true;
    }
    let ti = object::get_type(cx, base);
    cx.sema.type_infos[ti].get_type_value() == cx.function_type()
        && builder_tag(cx, base) != Some(BuilderTag::Global)
}

/// `kError_InaccessiblePropertyReference` when `base` has the name in some
/// other namespace, else `kError_UndefinedProperty`.
// java: n/a — the error pair repeated in ConstantEvaluator.java:743, :810, :1008, :1484
fn report_undefined_property(cx: &mut Cx, pos: u32, r: RefId, base: ObjId) {
    let name = cx.sema.refs[r].name;
    let code = if object::has_name_unqualified(cx, base, name, GET) {
        ErrorCode::InaccessiblePropertyReference
    } else {
        ErrorCode::UndefinedProperty
    };
    let class_name = type_name(cx, base);
    let name = atom_str(cx, name);
    cx.error(pos, code, &[&name, &class_name]);
}

/// The reference's base is typed `XML` or `XMLList`.
// java: n/a — the isXMLProp test of ConstantEvaluator.java:967 and :995
fn is_xml_base(cx: &mut Cx, r: RefId) -> bool {
    let Some(base) = cx.sema.refs[r].base else {
        return false;
    };
    let ti = object::get_type(cx, base);
    let tv = cx.sema.type_infos[ti].get_type_value();
    if tv == cx.xml_type() {
        return true;
    }
    let ti = object::get_type(cx, base);
    let tv = cx.sema.type_infos[ti].get_type_value();
    tv == cx.xml_list_type()
}

/// `base.type.getTypeValue().indexed_type.prototype` (or `*`'s prototype)
/// for an indexed get on a typed base (`Vector.<T>`).
// java: n/a — ConstantEvaluator.java:820 the LEFTBRACKET_TOKEN branch of evaluate(Context, GetExpressionNode)
fn indexed_prototype(cx: &mut Cx, base: ObjId) -> Option<Value> {
    let mut val = no_type_proto(cx);
    if let Some(bti) = cx.sema.objects[base].ty {
        let tv = cx.sema.type_infos[bti].get_type_value();
        val = match cx.sema.type_data(tv).indexed_type {
            Some(it) => cx.sema.type_data(it).prototype.map(Value::Obj),
            None => no_type_proto(cx),
        };
    }
    val
}

/// `slot.getTypes()` / `slot.getDeclStyles()` as the argument list's
/// `expected_types` / `decl_styles` (Java shares the lists; nothing changes
/// them afterwards, so a copy is the same). An empty `types` list is Java's
/// `null`.
// java: n/a — `node.args.expected_types = slot.getTypes(); node.args.decl_styles = slot.getDeclStyles();`
pub(super) fn slot_signature(
    cx: &Cx,
    s: SlotId,
) -> (Option<Vec<Option<TypeInfoId>>>, Option<Vec<u8>>) {
    let slot = &cx.sema.slots[s];
    let types = (!slot.types.is_empty()).then(|| slot.types.iter().copied().map(Some).collect());
    let styles = slot.get_decl_styles().map(<[u8]>::to_vec);
    (types, styles)
}

/// The number of leading parameters up to the last required one, as the
/// `kError_WrongNumberOfArguments` argument.
// java: n/a — the expected_num_args loop of ConstantEvaluator.java:651 and :4020
pub(super) fn expected_num_args(styles: &[u8]) -> String {
    let mut n = styles.len();
    while n > 0 {
        if styles[n - 1] == param::PARAM_REQUIRED {
            break;
        }
        n -= 1;
    }
    n.to_string()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use asc_syntax::ast::{LiteralString, NodeKind};
    use asc_syntax::diag::DiagCode;

    use super::*;
    use crate::idx::FileId;
    use crate::session::{Options, Session};

    /// A ConstantEvaluator over a file with the global object built.
    fn setup(cx: &mut Cx) -> ConstantEvaluator {
        let f = cx.get_id();
        cx.ast.nf.set_context(f);
        let gb = cx.sema.new_builder(crate::builder::global::new());
        let global = object::new_built(cx, gb, None);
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

    fn args(cx: &mut Cx, f: FileId, items: Vec<NodeId>) -> NodeId {
        cx.ast.alloc(
            f,
            1,
            NodeKind::ArgumentList(Box::new(ArgumentList {
                items: items.into_iter().map(Some).collect(),
                expected_types: None,
                decl_styles: None,
                is_bracket_selector: false,
            })),
        )
    }

    fn errors(cx: &Cx) -> Vec<DiagCode> {
        cx.diags.iter().map(|d| d.code).collect()
    }

    #[test]
    fn too_many_arguments_are_reported_and_still_evaluated() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        let mut cx = sess.cx(f);
        cx.sema.statics.use_static_semantics = true;
        let mut ce = setup(&mut cx);

        let a = string(&mut cx, f, 1);
        let b = string(&mut cx, f, 2);
        let list = args(&mut cx, f, vec![a, b]);
        let string_type = cx.string_type();
        let sti = types::get_default_type_info(cx.sema, string_type);
        {
            let l = cx.ast.get_mut::<ArgumentList>(list);
            l.expected_types = Some(vec![Some(sti)]);
            l.decl_styles = Some(vec![param::PARAM_REQUIRED]);
        }
        let v = ce.argument_list(&mut cx, list);
        assert_eq!(v, prototype(&mut cx, sti));
        assert_eq!(
            errors(&cx),
            vec![DiagCode::Error(ErrorCode::TooManyArguments)]
        );
        assert_eq!(
            cx.diags.iter().next().map(|d| d.args.clone()),
            Some(vec!["1".to_owned()])
        );
    }

    #[test]
    fn without_declared_parameters_the_result_is_the_expected_type() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        let mut cx = sess.cx(f);
        let mut ce = setup(&mut cx);

        let a = string(&mut cx, f, 1);
        let list = args(&mut cx, f, vec![a]);
        let boolean = cx.boolean_type();
        let bti = types::get_default_type_info(cx.sema, boolean);
        cx.ast.get_mut::<ArgumentList>(list).add_type(Some(bti));
        let v = ce.argument_list(&mut cx, list);
        assert_eq!(v, prototype(&mut cx, bti));
        assert!(cx.ast.get::<ArgumentList>(list).items[0].is_some());
        assert!(cx.diags.is_empty(), "{:?}", errors(&cx));
    }

    #[test]
    fn assignment_to_a_non_reference_is_an_error() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        let mut cx = sess.cx(f);
        let mut ce = setup(&mut cx);

        let target = string(&mut cx, f, 1);
        let value = string(&mut cx, f, 5);
        let list = args(&mut cx, f, vec![value]);
        let set = cx.ast.alloc(
            f,
            3,
            NodeKind::SetExpression(SetExpression {
                sel: Selector::new(Some(target)),
                args: Some(list),
                value_type: None,
                is_constinit: false,
                is_initializer: false,
                gen_bits: None,
                void_result: false,
            }),
        );
        let v = ce.set_expression(&mut cx, set);
        assert!(v.is_some());
        assert_eq!(
            errors(&cx),
            vec![DiagCode::Error(ErrorCode::AssignmentToNonRefVar)]
        );
        // value_type is the type of the assigned value.
        let vt = cx
            .ast
            .get::<SetExpression>(set)
            .value_type
            .expect("value_type");
        assert_eq!(cx.sema.type_infos[vt].get_type_value(), cx.string_type());
    }

    #[test]
    fn expected_num_args_stops_at_the_last_required_parameter() {
        use param::{PARAM_OPTIONAL, PARAM_REQUIRED, PARAM_REST};
        assert_eq!(expected_num_args(&[PARAM_REQUIRED]), "1");
        assert_eq!(
            expected_num_args(&[PARAM_REQUIRED, PARAM_REQUIRED, PARAM_OPTIONAL]),
            "2"
        );
        assert_eq!(expected_num_args(&[PARAM_REQUIRED, PARAM_REST]), "1");
        assert_eq!(expected_num_args(&[PARAM_OPTIONAL]), "0");
        assert_eq!(expected_num_args(&[]), "0");
    }
}
