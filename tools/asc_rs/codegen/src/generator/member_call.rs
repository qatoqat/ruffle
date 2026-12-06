// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of CodeGenerator.java (member call)
//!
//! Owner: WP H2. The `evaluate` arms for `MemberExpressionNode`, `CallExpressionNode`, `InvokeNode`, `SetExpressionNode`, `DeleteExpressionNode`, `ApplyTypeExprNode`, `GetExpressionNode`, `IncrementNode`, `ArgumentListNode`.
//! Each arm is a stub until ported; helper methods called only from
//! these arms are added here by the owner, in Java order.
//!
//! Java's `CodeGenerator` calls the `Emitter` base methods, which only
//! forward to `impl` (the file's `ActionBlockEmitter`); here they are calls
//! on `self.em`. `PreStoreGlobal` has no `ActionBlockEmitter` override, so it
//! is a no-op and is not called.

use asc_sema::Cx;
use asc_sema::cx::NO_POS;
use asc_sema::diag::ErrorCode;
use asc_sema::features::TARGET_AVM2;
use asc_sema::idx::{Atom, BuilderId, NodeId, RefId, SlotId, TypeInfoId};
use asc_sema::jvm::Wtf8Buf;
use asc_sema::namespace::NsId;
use asc_sema::numeric::NumberUsage;
use asc_sema::reference::{self, RefFlags};
use asc_sema::runtime::{
    TYPE_DOUBLE, TYPE_NONE, UNARY_DECREMENT_OP_I, UNARY_GET, UNARY_INCREMENT_LOCAL_OP_I,
    UNARY_INCREMENT_OP_I, UNARY_PUT,
};
use asc_sema::slot::SlotFlags;
use asc_sema::slot::call_seq::{CALL_ARGS, CALL_CLOSURE, CALL_ENV_THIS_ARGS, PUSH_ARGS, PUSH_ENV};
use asc_sema::types::{get_default_type_info, ti_get_name_cx, ti_get_type_id};
use asc_sema::value::Value;
use asc_syntax::ast::{
    ApplyTypeExpr, ArgumentList, CallExpression, DeleteExpression, GetExpression, Identifier,
    Increment, Invoke, List, MemberExpression, NodeTag, NumberUsageId, QualifiedExpression,
    SelFlags, SelMode, Selector, SetExpression, query,
};
use asc_syntax::token::TokenKind;

use super::{CodeGenerator, LazyTemp};
use crate::emitter::AbcEmitter;

const GET_TOKEN: i32 = TokenKind::Get as i32;
const SET_TOKEN: i32 = TokenKind::Set as i32;
const EMPTY_TOKEN: i32 = TokenKind::Empty as i32;
const NEW_TOKEN: i32 = TokenKind::New as i32;

/// `Slot.DISP_*` as used by `evaluate(CallExpressionNode)`: how the call is
/// made. The values never reach the output; only the opcode choice does.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum Disp {
    /// `DISP_undefined`
    Undefined,
    /// `DISP_CallProperty`
    CallProperty,
    /// `DISP_ConstructProperty`
    ConstructProperty,
    /// `DISP_CallClosure`
    CallClosure,
    /// `DISP_ConstructClosure`
    ConstructClosure,
    /// `DISP_CallPropLex`
    CallPropLex,
    /// `DISP_CallFinal`
    CallFinal,
}

/// `Slot.THIS_*`: where the `this` argument of a call comes from.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum This {
    /// `THIS_undefined`
    Undefined,
    /// `THIS_Global`
    Global,
    /// `THIS_Scope`
    Scope,
    /// `THIS_Base`
    Base,
    /// `THIS_Temp`
    Temp,
    /// `THIS_None`
    None,
}

/// What a `QualifiedExpressionNode` selector name (`ns::[expr]`) carries.
#[derive(Clone, Debug)]
struct Qen {
    /// `qen.expr`
    expr: Option<NodeId>,
    /// `qen.nss` (set by FlowAnalyzer)
    nss: Option<Vec<NsId>>,
    /// `qen.qualifier != null`
    has_qualifier: bool,
}

impl LazyTemp {
    /// The temp register, allocated on first use.
    // java: CodeGenerator.java:1937 LazyTemp.get()
    pub(super) fn get(&mut self, em: &mut AbcEmitter) -> i32 {
        if self.index == -1 {
            self.index = em.allocate_temp();
        }
        self.index
    }

    // java: CodeGenerator.java:1946 LazyTemp.free()
    pub(super) fn free(&mut self, em: &mut AbcEmitter) {
        if self.index != -1 {
            em.free_temp(self.index);
            self.index = -1;
        }
    }
}

impl CodeGenerator<'_> {
    /// Scope `index` is a function's activation inside the current method.
    // java: CodeGenerator.java:467 isLocalScope(Context, int)
    fn is_local_scope(&mut self, cx: &Cx, index: i32) -> bool {
        index >= 0
            && index >= self.frame().first_inner_scope
            && scope_builder(cx, index).is_some_and(|b| cx.sema.builders[b].is_activation())
    }

    // java: CodeGenerator.java:472 evaluate(Context, MemberExpressionNode)
    pub fn member_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        // Generate code to load the base object onto the stack.
        let MemberExpression {
            base,
            selector,
            r#ref: r,
            ..
        } = *cx.ast.get::<MemberExpression>(id);

        let base_index = r.map_or(-1, |r| cx.sema.refs[r].get_scope_index());

        // This is an alias to node.<selector>.ref, so the evaluator for
        // node.<selector> has access to the same info.
        let slot = match r {
            Some(r) => {
                let kind = if cx.ast.tag(selector) == NodeTag::SetExpression {
                    SET_TOKEN
                } else {
                    GET_TOKEN
                };
                reference::get_slot(cx, r, kind)
            }
            None => None,
        };

        let scope_depth = cx.get_scopes().len() as i32 - 1;

        if let Some(base) = base {
            // typeof requires a non-strict FindProperty mode for the leaf
            // property, but not for any base properties.
            let old_in_typeof = self.in_typeof;
            self.in_typeof = false;

            // If there is a base expression: evaluate it, get its value, and
            // convert it to an object.
            self.eval(cx, base);
            let is_super = cx.ast.tag(base) == NodeTag::SuperExpression;
            let is_this = cx.ast.tag(base) == NodeTag::ThisExpression;
            let flags = &mut cx.ast.get_mut::<Selector>(selector).flags;
            flags.set(SelFlags::SUPER, is_super);
            flags.set(SelFlags::THIS, is_this);
            if let Some(r) = r {
                cx.sema.refs[r].set_scope_index(-2); // -2 means there is a base reference
            }
            self.in_typeof = old_in_typeof;
        } else if slot.is_some_and(|s| {
            let v = cx.sema.slots[s].get_value();
            is_class_initializer_reference(self.in_anonymous_function, cx, v)
        }) {
            // Special case for $cinit functions that reference the class
            // being initialized. See bug #113887.
        } else if base_index == 0
            && (query::is_call_expression(cx.ast, selector)
                || query::is_apply_type_expression(cx.ast, selector))
        {
            // Find globals in case they are imported.
            let is_attribute = query::is_attribute_identifier(cx.ast, selector);
            let is_strict = !query::is_set_expression(cx.ast, selector)
                && !query::is_delete_expression(cx.ast, selector)
                && !self.in_typeof;
            let r = r.expect("asc: NPE: base index 0 without a reference");
            let (name, nss, is_qualified) = ref_name(cx, r);
            self.em
                .find_property(cx, name, &nss, is_strict, is_qualified, is_attribute);
        } else if base_index == 0 || self.is_local_scope(cx, base_index) {
            // Do nothing. This is a global or local variable and does not
            // need a base object on the stack.
        } else {
            // Otherwise, the base index is less than zero and we need to
            // generate code to get the base object.

            // Lexical get throws an error when the symbol is not found, set
            // does not.
            let is_strict = !query::is_set_expression(cx.ast, selector)
                && !query::is_delete_expression(cx.ast, selector)
                && !self.in_typeof;
            if let Some(r) = r {
                let is_attribute = query::is_attribute_identifier(cx.ast, selector);
                if cx.abc_version(TARGET_AVM2)
                    && self.es.doing_class
                    && base_index == scope_depth - 1
                    && scope_builder(cx, base_index)
                        .is_some_and(|b| cx.sema.builders[b].as_instance().is_some())
                    && slot.is_some_and(|s| {
                        cx.sema.slots[s].declared_by == Some(cx.scope_at(base_index))
                    })
                {
                    // Use LoadThis if we know that we're accessing a property
                    // declared in the class we're compiling. This is smaller
                    // than using FindProperty.
                    self.em.load_this(cx);
                } else {
                    let (name, nss, is_qualified) = ref_name(cx, r);
                    self.em
                        .find_property(cx, name, &nss, is_strict, is_qualified, is_attribute);
                }
            } else if let Some(ident) = query::get_identifier(cx.ast, selector) {
                // Must be a qualified identifier: if it is qualified, then
                // evaluate the qualifier.
                self.eval_selector_expr(cx, selector);

                let qen = qen_of(cx, ident);
                let is_attribute = query::is_attribute_identifier(cx.ast, selector);
                if let Some(qen) = qen {
                    self.eval(
                        cx,
                        qen.expr.expect("asc: NPE: QualifiedExpressionNode.expr"),
                    );
                    if let Some(nss) = qen.nss {
                        self.em
                            .find_property_late(cx, false, is_attribute, false, &nss);
                    } else if qen.has_qualifier {
                        self.em.to_string(cx);
                        self.em.find_property_late(
                            cx,
                            true, // is_strict
                            is_attribute,
                            true, // is_qualified
                            &[],  // namespaces (null)
                        );
                    }
                } else if query::is_qualified(cx.ast, selector) {
                    // Runtime-qualified name
                    let name = cx.ast.get::<Identifier>(ident).name;
                    self.em.find_property_rt_ns(cx, name, true, is_attribute);
                } else {
                    // Qualify with our currently open namespaces.
                    let name = cx.ast.get::<Identifier>(ident).name;
                    let used = self.used_namespaces(cx);
                    self.em
                        .find_property(cx, name, &used, true, false, is_attribute);
                }
            }
            // Otherwise, do the search when we do the selector.
        }

        // Generate code to select and invoke the slot.
        self.eval(cx, selector);
        None
    }

    // java: CodeGenerator.java:764 evaluate(Context, CallExpressionNode)
    pub fn call_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let CallExpression {
            sel,
            args,
            is_new,
            void_result,
        } = *cx.ast.get::<CallExpression>(id);

        let slot_kind = if is_new { NEW_TOKEN } else { EMPTY_TOKEN };
        let mut disp_kind = Disp::Undefined;
        let mut call_seq = CALL_CLOSURE; // default
        let mut this_kind = This::Undefined;

        let mut method_name = Atom::EMPTY;

        let is_super = sel.flags.contains(SelFlags::SUPER);
        let is_qualified = query::is_qualified(cx.ast, id);
        let is_attribute = query::is_attribute_identifier(cx.ast, id);

        let mut base_index = -1;
        let scope_depth = cx.get_scopes().len() as i32 - 1;

        let mut is_localref = false;

        match sel.r#ref {
            None => {
                call_seq = CALL_ENV_THIS_ARGS;
                (disp_kind, this_kind) = if is_new {
                    (Disp::ConstructClosure, This::None)
                } else if sel.flags.contains(SelFlags::RVALUE) {
                    (Disp::CallClosure, This::Global)
                } else {
                    (Disp::CallClosure, This::Base)
                };
            }
            Some(r) => {
                let slot = reference::get_slot(cx, r, GET_TOKEN);
                let _expr_type = ref_type(cx, r); // binds and caches the type
                base_index = cx.sema.refs[r].get_scope_index();

                let basebui = if base_index >= 0 {
                    scope_builder(cx, base_index)
                } else {
                    None
                };

                is_localref = self.is_local_scope(cx, base_index);
                let is_outerfunc = base_index != 0
                    && base_index < self.frame().first_inner_scope
                    && basebui.is_some_and(|b| cx.sema.builders[b].is_activation());
                let is_globalref = base_index == 0;
                let is_dotref = base_index == -2;
                let is_lexref = !(is_localref || is_dotref);
                let is_cinit_ref = slot.is_some_and(|s| {
                    let v = cx.sema.slots[s].get_value();
                    is_class_initializer_reference(self.in_anonymous_function, cx, v)
                });

                if is_cinit_ref {
                    // Special case for $cinit functions that reference the
                    // class being initialized. See bug #113887.
                    self.em.load_this(cx);

                    call_seq = CALL_ARGS;
                    disp_kind = if is_new {
                        Disp::ConstructClosure
                    } else {
                        Disp::CallClosure
                    };
                    this_kind = if is_new { This::None } else { This::Scope };
                } else if is_localref {
                    call_seq = CALL_ENV_THIS_ARGS;
                    disp_kind = Disp::CallClosure;
                    this_kind = This::Global;
                } else if is_globalref || is_dotref {
                    // Some global refs could be turned into CallFinal.
                    call_seq = CALL_ARGS;
                    disp_kind = if is_new {
                        Disp::ConstructProperty
                    } else {
                        Disp::CallProperty
                    };
                    this_kind = if is_new { This::None } else { This::Base };
                } else if is_lexref {
                    // Some of these can be turned into CallFinal.
                    call_seq = CALL_ARGS;
                    disp_kind = if is_new {
                        Disp::ConstructProperty
                    } else if is_outerfunc {
                        Disp::CallPropLex
                    } else {
                        Disp::CallProperty
                    };
                    this_kind = if is_new { This::None } else { This::Base };
                } else {
                    cx.internal_error(NO_POS, "missing call case");
                }

                // If it is monomorphic and lexical and in an inner scope,
                // then call final.
                let method_slot = reference::get_slot(cx, r, slot_kind);
                if base_index > 0
                    && let Some(ms) = method_slot
                {
                    // Has an implied method (call or construct), so use it.
                    // For now, we just do this for functions.
                    let ms = &cx.sema.slots[ms];
                    if is_outerfunc && !self.in_with && ms.get_method_id() >= 0 {
                        call_seq = ms.call_seq;
                        method_name = ms.get_method_name();
                        disp_kind = Disp::CallFinal;
                        this_kind = This::Global;
                    }
                }

                if is_new {
                    this_kind = This::None; // if it's a new expression, clear this_kind
                }
            }
        }

        let mut temp_this_reg = -1;
        let reg_offset = self.em.get_register_offset(cx);
        let var_offset = scope_var_offset(cx, scope_depth);

        // Save this, which was on the stack when we entered this function.
        match this_kind {
            This::Global | This::Scope | This::None => {} // do nothing
            This::Base => {
                if call_seq & PUSH_ENV != 0 {
                    // Need to save base in temp.
                    this_kind = This::Temp;
                    temp_this_reg = self.em.allocate_temp();
                    self.em.dup(cx);
                    self.em
                        .store_register(cx, reg_offset + temp_this_reg, TYPE_NONE, Atom::EMPTY);
                }
            }
            This::Undefined | This::Temp => cx.internal_error(NO_POS, "invalid this_kind"),
        }

        let size = args.map_or(0, |a| arg_count(cx, a));

        // Get the function object.
        if call_seq & PUSH_ENV != 0 {
            match sel.r#ref {
                None => {
                    if sel.flags.contains(SelFlags::RVALUE) {
                        // Literal function expression:
                        // x = function () { return 10 } ()
                        self.eval_selector_expr(cx, id);
                    } else if let Some(ident) = query::get_identifier(cx.ast, id) {
                        // Runtime qualified identifier: o.ns::[expr]
                        self.eval_selector_expr(cx, id); // if it is qualified, then eval the qualifier

                        match qen_of(cx, ident) {
                            Some(qen) => {
                                self.eval(
                                    cx,
                                    qen.expr.expect("asc: NPE: QualifiedExpressionNode.expr"),
                                );
                                if let Some(nss) = qen.nss {
                                    self.em.get_property_late(
                                        cx,
                                        false,
                                        is_super,
                                        is_attribute,
                                        &nss,
                                    );
                                } else if qen.has_qualifier {
                                    self.em.to_string(cx);
                                    let used = self.used_namespaces(cx);
                                    self.em.get_property_late(
                                        cx,
                                        true,
                                        is_super,
                                        is_attribute,
                                        &used,
                                    );
                                } else {
                                    let used = self.used_namespaces(cx);
                                    self.em.get_property_late(
                                        cx,
                                        false,
                                        is_super,
                                        is_attribute,
                                        &used,
                                    );
                                }
                            }
                            None => {
                                let name = cx.ast.get::<Identifier>(ident).name;
                                self.em.get_property_rt_ns(cx, name, is_super, is_attribute);
                            }
                        }
                    } else {
                        // Indexed member expression: x = o['foo']()
                        self.eval_selector_expr(cx, id);
                        let used = self.used_namespaces(cx);
                        self.em
                            .get_property_late(cx, is_qualified, is_super, is_attribute, &used);
                    }
                }
                Some(r) => {
                    if is_localref {
                        // Fixed local
                        if self.frame().register_scope_index != base_index {
                            self.get_activation_object(cx, base_index);
                            let s = get_slot_expect(cx, r, GET_TOKEN);
                            let var_index = cx.sema.slots[s].get_var_index();
                            self.em.load_var(cx, var_offset + var_index);
                        } else {
                            // cn: don't use expr_type here. It's the type of
                            // what the function returns. Use the get slot's
                            // type instead.
                            let s = get_slot_expect(cx, r, GET_TOKEN);
                            let var_index = cx.sema.slots[s].get_var_index();
                            let s = get_slot_expect(cx, r, GET_TOKEN);
                            let type_id = slot_type_id(cx, s);
                            self.em.load_register(cx, reg_offset + var_index, type_id);
                        }
                    } else {
                        let (name, nss, ref_qualified) = ref_name(cx, r);
                        self.em
                            .get_property(cx, name, &nss, ref_qualified, is_super, is_attribute);
                    }
                }
            }
        }

        // Push the args.
        if call_seq & PUSH_ENV != 0 {
            self.em.get_scope_chain(cx);
        }

        match this_kind {
            This::Global => self.em.get_global_scope(cx),
            This::Scope => self.em.get_base_object(cx, base_index), // never used
            This::Base | This::None => {} // already on the stack / nothing
            This::Temp => self
                .em
                .load_register(cx, reg_offset + temp_this_reg, TYPE_NONE),
            This::Undefined => cx.internal_error(NO_POS, "invalid this_kind"),
        }

        if call_seq & PUSH_ARGS != 0
            && let Some(args) = args
        {
            self.eval(cx, args);
        }

        // Call the function.
        match disp_kind {
            Disp::CallProperty | Disp::CallPropLex | Disp::ConstructProperty => {
                let r = sel
                    .r#ref
                    .expect("asc: NPE: property call without a reference");
                let (name, nss, ref_qualified) = ref_name(cx, r);
                if disp_kind == Disp::ConstructProperty {
                    self.em.construct_property(
                        cx,
                        name,
                        &nss,
                        size,
                        ref_qualified,
                        is_super,
                        is_attribute,
                    );
                } else {
                    self.em.call_property(
                        cx,
                        name,
                        &nss,
                        size,
                        ref_qualified,
                        is_super,
                        is_attribute,
                        disp_kind == Disp::CallPropLex,
                    );
                }
            }
            Disp::CallClosure | Disp::ConstructClosure => self.em.invoke_closure(cx, is_new, size),
            Disp::CallFinal => {
                let method_info = self.em.get_method_info(cx, method_name);
                self.em.invoke_method(cx, false, method_info, size); // DISPATCH_final
            }
            Disp::Undefined => cx.internal_error(NO_POS, "invalid disp_kind"),
        }

        if void_result {
            self.em.pop(cx);
        }

        if temp_this_reg != -1 {
            self.em.free_temp(temp_this_reg);
        }

        None
    }

    // java: CodeGenerator.java:1115 evaluate(Context, InvokeNode)
    pub fn invoke(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let Invoke {
            sel, args, index, ..
        } = *cx.ast.get::<Invoke>(id);

        if sel
            .r#ref
            .is_none_or(|r| cx.sema.refs[r].get_scope_index() == 0)
        {
            // Found. It's a global (base must have been 'this').
            self.em.get_global_scope(cx);
        }

        // Push the args.
        let size = args.map_or(0, |a| arg_count(cx, a));
        if let Some(args) = args {
            self.eval(cx, args);
        }

        // Call the operator.
        let used = self.used_namespaces(cx);
        self.em.invoke_unary(cx, index, size - 1, -1, &used, None);
        None
    }

    // java: CodeGenerator.java:1149 evaluate(Context, SetExpressionNode)
    pub fn set_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let SetExpression {
            sel,
            args,
            is_constinit: node_is_constinit,
            void_result,
            ..
        } = *cx.ast.get::<SetExpression>(id);

        let mut temp_val_reg = 0;

        let is_qualified = query::is_qualified(cx.ast, id);
        let is_attribute = query::is_attribute_identifier(cx.ast, id);
        let is_super = sel.flags.contains(SelFlags::SUPER);

        let args = || args.expect("asc: NPE: SetExpressionNode.args");

        if sel.mode == SelMode::DoubleDot {
            // work in progress
            cx.internal_error(NO_POS, "Descendant assigment not yet supported");
        } else if sel.r#ref.is_none() {
            let mut reg_offset = -1;
            // Compute the name.
            self.eval_selector_expr(cx, id);

            let is_constinit = self.is_ctor && sel.flags.contains(SelFlags::THIS);

            let ident = query::get_identifier(cx.ast, id);
            if ident.is_none() && matches!(sel.mode, SelMode::Empty | SelMode::LeftBracket) {
                // Push the value on the stack.
                self.eval(cx, args());
                reg_offset = self.em.get_register_offset(cx);
                if !void_result {
                    temp_val_reg = self.em.allocate_temp();
                    self.em.dup(cx);
                    let no_type_id = no_type_id(cx);
                    self.em
                        .store_register(cx, reg_offset + temp_val_reg, no_type_id, Atom::EMPTY);
                }
                let used = self.used_namespaces(cx);
                self.em.set_property_late(
                    cx,
                    is_qualified,
                    is_super,
                    is_attribute,
                    &used,
                    is_constinit,
                );
            } else if let Some(ident) = ident {
                match qen_of(cx, ident) {
                    Some(qen) => {
                        self.eval(
                            cx,
                            qen.expr.expect("asc: NPE: QualifiedExpressionNode.expr"),
                        );
                        if qen.has_qualifier {
                            self.em.to_string(cx); // must be string
                        }

                        self.eval(cx, args());
                        reg_offset = self.em.get_register_offset(cx);
                        if !void_result {
                            temp_val_reg = self.em.allocate_temp();
                            self.em.dup(cx);
                            let no_type_id = no_type_id(cx);
                            self.em.store_register(
                                cx,
                                reg_offset + temp_val_reg,
                                no_type_id,
                                Atom::EMPTY,
                            );
                        }

                        let used;
                        let (qualified, nss): (bool, &[NsId]) = match &qen.nss {
                            Some(nss) => (false, nss),
                            None => {
                                used = self.used_namespaces(cx);
                                (qen.has_qualifier, &used)
                            }
                        };
                        self.em.set_property_late(
                            cx,
                            qualified,
                            is_super,
                            is_attribute,
                            nss,
                            is_constinit,
                        );
                    }
                    None => {
                        self.eval(cx, args());
                        reg_offset = self.em.get_register_offset(cx);
                        if !void_result {
                            temp_val_reg = self.em.allocate_temp();
                            self.em.dup(cx);
                            let no_type_id = no_type_id(cx);
                            self.em.store_register(
                                cx,
                                reg_offset + temp_val_reg,
                                no_type_id,
                                Atom::EMPTY,
                            );
                        }

                        let name = cx.ast.get::<Identifier>(ident).name;
                        self.em.set_property_rt_ns(cx, name, is_super, is_attribute);
                    }
                }
            } else {
                let pos = query::pos(cx.ast, id);
                cx.internal_error(pos, "internal error: lhs is not a reference");
            }

            if !void_result {
                let no_type_id = no_type_id(cx);
                self.em
                    .load_register(cx, reg_offset + temp_val_reg, no_type_id);
                self.em.free_temp(temp_val_reg);
            }
        } else {
            let r = sel.r#ref.expect("asc: checked above");
            let slot = reference::get_slot(cx, r, SET_TOKEN);
            let expr_type = ref_type(cx, r);
            let base_index = cx.sema.refs[r].get_scope_index();
            let slot_index = cx.sema.refs[r].get_slot_index(SET_TOKEN);
            let scope_depth = cx.get_scopes().len() as i32 - 1;

            let reg_offset = self.em.get_register_offset(cx);
            let var_offset = scope_var_offset(cx, scope_depth);

            // The builder of the lexical scope, null for an object reference.
            let bui = if base_index > 0 {
                scope_builder(cx, base_index)
            } else {
                None
            };

            let is_constinit = node_is_constinit
                || (self.is_ctor && sel.flags.contains(SelFlags::THIS))
                || bui.is_some_and(|b| cx.sema.builders[b].as_instance().is_some());
            let is_const = slot.is_some_and(|s| cx.sema.slots[s].flags.contains(SlotFlags::CONST));

            let is_localref = self.is_local_scope(cx, base_index);
            let is_globalref = base_index == 0;
            let is_dotref = base_index == -2;
            let is_unbound_lexref = base_index == -1;
            let is_unbound_dotref = is_dotref && slot_index < 0;
            let is_unbound_globalref = is_globalref && slot_index < 0;
            let is_unbound_ref = is_unbound_dotref || is_unbound_lexref || is_unbound_globalref;

            let expr_type_id = ti_get_type_id(cx.sema, expr_type);
            let (name, nss, ref_qualified) = ref_name(cx, r);

            if is_unbound_ref {
                // If it is a global ref, then the base object is not yet on
                // the stack. Push it now.
                if is_globalref {
                    self.em.get_global_scope(cx);
                }

                // Push the value on the stack.
                self.eval(cx, args());

                if !void_result {
                    self.em.dup(cx);
                    temp_val_reg = self.em.allocate_temp();
                    self.em.store_register(
                        cx,
                        reg_offset + temp_val_reg,
                        expr_type_id,
                        Atom::EMPTY,
                    );
                }
                self.em.set_property(
                    cx,
                    name,
                    &nss,
                    ref_qualified,
                    is_super,
                    is_attribute,
                    is_constinit,
                );
            } else if is_globalref {
                // Found, global variable.
                let s = slot.expect("asc: NPE: bound global reference without a set slot");
                let mut var_index = cx.sema.slots[s].get_var_index();
                let declared_by = cx.sema.slots[s].declared_by;
                if declared_by != Some(cx.scope_at(0)) {
                    var_index = -1;
                }
                let method_id = cx.sema.slots[s].get_method_id();

                if method_id >= 0 || var_index < 0 {
                    // Need to put global on stack.
                    // QUIRK: Java passes (is_qualified, is_super) as
                    // (is_strict, is_qualified) here (CodeGenerator.java:1330).
                    self.em
                        .find_property(cx, name, &nss, ref_qualified, is_super, is_attribute);
                } else if is_const {
                    self.em.get_base_object(cx, 0);
                }

                // Push the value.
                self.eval(cx, args());

                if !void_result {
                    self.em.dup(cx);
                    temp_val_reg = self.em.allocate_temp();
                    self.em.store_register(
                        cx,
                        reg_offset + temp_val_reg,
                        expr_type_id,
                        Atom::EMPTY,
                    );
                }

                if method_id >= 0 && cx.global_scope() == declared_by {
                    // If it is a setter, invoke it.
                    let method_name = cx.sema.slots[s].get_method_name();
                    let method_info = self.em.get_method_info(cx, method_name);
                    self.em.invoke_method(cx, false, method_info, 1);

                    // callstatic leaves a value on the stack; a void setter
                    // doesn't return anything, so pop this pseudo return value
                    // to keep the stack balanced.
                    if void_result {
                        self.em.pop(cx);
                    }
                } else if var_index >= 0 && !is_const {
                    // A variable with a known index: store it.
                    self.em.store_global(cx, var_index, expr_type_id);
                } else {
                    // Otherwise, just do a generic store global by name.
                    self.em.set_property(
                        cx,
                        name,
                        &nss,
                        ref_qualified,
                        is_super,
                        is_attribute,
                        is_constinit,
                    );
                }
            } else if is_localref {
                // Found, local variable.
                let s = slot.expect("asc: NPE: bound local reference without a set slot");
                if is_const && !is_constinit {
                    let msg = illegal_const_write_message(cx, name);
                    self.em.push_string(cx, msg);
                    self.em.throw(cx);
                }

                let method_id = cx.sema.slots[s].get_method_id();
                if method_id >= 0 || self.frame().register_scope_index != base_index {
                    self.get_activation_object(cx, base_index);
                }
                self.eval(cx, args());
                if !void_result {
                    self.em.dup(cx);
                    temp_val_reg = self.em.allocate_temp();
                    self.em.store_register(
                        cx,
                        reg_offset + temp_val_reg,
                        expr_type_id,
                        Atom::EMPTY,
                    );
                }

                if method_id >= 0 {
                    self.em.invoke_method(cx, true, method_id, 1);
                } else {
                    // This CheckType is too conservative: an explicit coerce
                    // before setting a local, in case the VM doesn't know the
                    // type that we know here (e.g. calling through an
                    // interface).
                    let ty = cx.sema.slots[s].ty.expect("asc: NPE: Slot.getType()");
                    let type_name = ti_get_name_cx(cx, ty);
                    self.em.check_type(cx, &type_name);
                    let var_index = cx.sema.slots[s].get_var_index();
                    if self.frame().register_scope_index != base_index {
                        self.em.store_var(cx, var_offset + var_index);
                    } else {
                        self.em
                            .store_register(cx, reg_offset + var_index, expr_type_id, name);
                    }
                }
            } else {
                // A dot ref or a lexical ref (not global or local). Found:
                // push the slot index. (Java computes the unused base object
                // `node.ref.getBase()`/`cx.scope(...)` here.)
                self.eval(cx, args());
                if !void_result {
                    self.em.dup(cx);
                    temp_val_reg = self.em.allocate_temp();
                    self.em.store_register(
                        cx,
                        reg_offset + temp_val_reg,
                        expr_type_id,
                        Atom::EMPTY,
                    );
                }

                self.em.set_property(
                    cx,
                    name,
                    &nss,
                    ref_qualified,
                    is_super,
                    is_attribute,
                    is_constinit,
                );
            }

            // Every branch ends with this.
            if !void_result {
                self.em
                    .load_register(cx, reg_offset + temp_val_reg, expr_type_id);
                self.em.free_temp(temp_val_reg);
            }
        }

        None
    }

    // java: CodeGenerator.java:1458 evaluate(Context, DeleteExpressionNode)
    pub fn delete_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let DeleteExpression {
            sel, void_result, ..
        } = *cx.ast.get::<DeleteExpression>(id);

        let is_qualified = query::is_qualified(cx.ast, id);
        let is_attribute = query::is_attribute_identifier(cx.ast, id);
        let is_super = sel.flags.contains(SelFlags::SUPER);

        if sel.mode == SelMode::DoubleDot {
            // o..id
            // o..ns::id
            if is_super {
                let pos = query::pos(cx.ast, id);
                cx.error(pos, ErrorCode::CannotDeleteSuperDecendants, &[]);
            }

            if sel.base.is_some() {
                // Need to pop the base object that was pushed on the stack.
                self.em.pop(cx);
            }

            if !void_result {
                self.em.push_boolean(cx, true);
            }
        } else if sel.r#ref.is_none() {
            if sel.mode == SelMode::LeftBracket {
                // Dynamic deletion ["blah"]
                self.eval_selector_expr(cx, id);
                let used = self.used_namespaces(cx);
                self.em
                    .delete_property_late(cx, is_qualified, is_super, is_attribute, &used);
            } else if let Some(ident) = query::get_identifier(cx.ast, id) {
                // A literal, as in 'delete imAvariable'.
                self.eval_selector_expr(cx, id);
                match qen_of(cx, ident) {
                    Some(qen) => {
                        self.eval(
                            cx,
                            qen.expr.expect("asc: NPE: QualifiedExpressionNode.expr"),
                        );
                        if let Some(nss) = qen.nss {
                            self.em
                                .delete_property_late(cx, false, is_super, is_attribute, &nss);
                        } else if qen.has_qualifier {
                            self.em.to_string(cx);
                            let used = self.used_namespaces(cx);
                            self.em
                                .delete_property_late(cx, true, is_super, is_attribute, &used);
                        } else {
                            let used = self.used_namespaces(cx);
                            self.em
                                .delete_property_late(cx, false, is_super, is_attribute, &used);
                        }
                    }
                    None => {
                        let name = cx.ast.get::<Identifier>(ident).name;
                        if sel.base.is_none() {
                            self.em.find_property_rt_ns(cx, name, true, is_attribute);
                        }
                        self.em
                            .delete_property_rt_ns(cx, name, is_super, is_attribute);
                    }
                }
            } else {
                // We don't know what we're getting, e.g. 'delete
                // arrayVar.pop()'. cn: delete removes properties, not values,
                // so this only evaluates the expression (and deletes the
                // property its value names at runtime).
                if sel.base.is_none() {
                    // No base object was pushed.
                    self.em.get_global_scope(cx);
                }
                self.eval_selector_expr(cx, id);
                let used = self.used_namespaces(cx);
                self.em
                    .delete_property_late(cx, is_qualified, is_super, is_attribute, &used);
            }
            // Every branch ends with this.
            if void_result {
                self.em.pop(cx);
            }
        } else {
            let r = sel.r#ref.expect("asc: checked above");
            let base_index = cx.sema.refs[r].get_scope_index();

            if base_index >= self.frame().first_inner_scope {
                if base_index != 0
                    && !scope_builder(cx, base_index)
                        .is_some_and(|b| cx.sema.builders[b].is_activation())
                {
                    self.em.pop(cx); // this
                }
                // Else this is a local or global declared var and no 'this'
                // was pushed.

                if !void_result {
                    // Parameters and declared vars are DontDelete.
                    self.em.push_boolean(cx, false);
                }
            } else {
                if base_index == 0 {
                    // In this case, no base object was put on the stack by the
                    // outer MemberExpressionNode.
                    self.em.get_global_scope(cx);
                }
                let (name, nss, ref_qualified) = ref_name(cx, r);
                self.em
                    .delete_property(cx, name, &nss, ref_qualified, is_super, is_attribute);
                if void_result {
                    self.em.pop(cx);
                }
            }
        }
        None
    }

    // java: CodeGenerator.java:1608 evaluate(Context, ApplyTypeExprNode)
    pub fn apply_type_expr(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let ApplyTypeExpr { sel, type_args } = *cx.ast.get::<ApplyTypeExpr>(id);

        let is_super = sel.flags.contains(SelFlags::SUPER);
        let is_qualified = query::is_qualified(cx.ast, id);
        let is_attribute = query::is_attribute_identifier(cx.ast, id);

        if let Some(r) = sel.r#ref {
            let ident = query::get_identifier(cx.ast, id)
                .expect("asc: NPE: ApplyTypeExprNode.getIdentifier()");
            let name = cx.ast.get::<Identifier>(ident).name;
            let nss = ref_nss(cx, r);
            self.em
                .get_property(cx, name, &nss, is_qualified, is_super, is_attribute);
        } else if let Some(ident) = query::get_identifier(cx.ast, id) {
            self.eval_selector_expr(cx, id); // if it is qualified, then eval the qualifier

            match qen_of(cx, ident) {
                Some(qen) => {
                    self.eval(
                        cx,
                        qen.expr.expect("asc: NPE: QualifiedExpressionNode.expr"),
                    );
                    if let Some(nss) = qen.nss {
                        self.em
                            .get_property_late(cx, false, is_super, is_attribute, &nss);
                    } else if qen.has_qualifier {
                        self.em.to_string(cx);
                        let used = self.used_namespaces(cx);
                        self.em
                            .get_property_late(cx, true, is_super, is_attribute, &used);
                    } else {
                        let used = self.used_namespaces(cx);
                        self.em
                            .get_property_late(cx, false, is_super, is_attribute, &used);
                    }
                }
                None => {
                    let name = cx.ast.get::<Identifier>(ident).name;
                    self.em.get_property_rt_ns(cx, name, is_super, is_attribute);
                }
            }
        } else {
            self.eval_selector_expr(cx, id);
        }

        let type_args = type_args.expect("asc: NPE: ApplyTypeExprNode.typeArgs");
        let size = cx.ast.get::<List>(type_args).items.len();
        for i in 0..size {
            let list = cx.ast.get::<List>(type_args);
            let item = list.items[i];
            let val = list.values[i];
            let r = val.and_then(Value::as_ref);
            if r.is_some_and(|r| cx.atoms.str(cx.sema.refs[r].name) == "*") {
                // Use null for '*'.
                self.em.push_null(cx);
            } else {
                self.eval(cx, item.expect("asc: NPE: null type argument"));
            }
        }

        self.em.apply_type(cx, size as i32);
        None
    }

    // java: CodeGenerator.java:1687 evaluate(Context, GetExpressionNode)
    pub fn get_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        // GetExpressions occur in a dot or bracket operation. They are always
        // embedded in a MemberExpressionNode and therefore code to load the
        // base object onto the stack has already been generated. The job of
        // this method is to generate the code to select the slot and invoke
        // it.
        let GetExpression { sel } = *cx.ast.get::<GetExpression>(id);

        let is_qualified = query::is_qualified(cx.ast, id);
        let is_attribute = query::is_attribute_identifier(cx.ast, id);
        let is_super = sel.flags.contains(SelFlags::SUPER);
        let is_void_result = sel.flags.contains(SelFlags::VOID_RESULT);

        if sel.mode == SelMode::DoubleDot {
            if let Some(r) = sel.r#ref {
                let (name, nss, ref_qualified) = ref_name(cx, r);
                self.em
                    .get_descendants(cx, name, &nss, ref_qualified, false, is_attribute);
            } else {
                self.eval_selector_expr(cx, id); // if it is qualified, then eval the qualifier

                let ident = query::get_identifier(cx.ast, id);
                match ident.and_then(|i| qen_of(cx, i)) {
                    Some(qen) => {
                        self.eval(
                            cx,
                            qen.expr.expect("asc: NPE: QualifiedExpressionNode.expr"),
                        );
                        let used = self.used_namespaces(cx);
                        if qen.has_qualifier {
                            self.em.to_string(cx);
                            self.em.get_descendants_late(cx, true, is_attribute, &used);
                        } else {
                            self.em.get_descendants_late(cx, false, is_attribute, &used);
                        }
                    }
                    None => {
                        let ident = ident.expect("asc: NPE: GetExpressionNode.getIdentifier()");
                        let name = cx.ast.get::<Identifier>(ident).name;
                        self.em
                            .get_descendants_rt_ns(cx, name, is_super, is_attribute);
                    }
                }
            }

            if is_void_result {
                self.em.pop(cx);
            }
        } else if sel.r#ref.is_none() {
            // o[expr], or (o.ns::[expr]) the qualifier.
            self.eval_selector_expr(cx, id);
            if sel.mode == SelMode::LeftBracket {
                let used = self.used_namespaces(cx);
                self.em
                    .get_property_late(cx, is_qualified, is_super, is_attribute, &used);
            } else {
                // Runtime qualified identifier: o.ns::[expr]

                let ident = query::get_identifier(cx.ast, id);
                match ident.and_then(|i| qen_of(cx, i)) {
                    Some(qen) => {
                        self.eval(
                            cx,
                            qen.expr.expect("asc: NPE: QualifiedExpressionNode.expr"),
                        );
                        if let Some(nss) = qen.nss {
                            // ns::[expr]
                            self.em
                                .get_property_late(cx, false, is_super, is_attribute, &nss);
                        } else if qen.has_qualifier {
                            self.em.to_string(cx);
                            let used = self.used_namespaces(cx);
                            self.em
                                .get_property_late(cx, true, is_super, is_attribute, &used);
                        } else {
                            let used = self.used_namespaces(cx);
                            self.em
                                .get_property_late(cx, false, is_super, is_attribute, &used);
                        }
                    }
                    None => {
                        let ident = ident.expect("asc: NPE: GetExpressionNode.getIdentifier()");
                        let name = cx.ast.get::<Identifier>(ident).name;
                        self.em.get_property_rt_ns(cx, name, is_super, is_attribute);
                    }
                }
            }

            if is_void_result {
                self.em.pop(cx);
            }
        } else {
            let r = sel.r#ref.expect("asc: checked above");
            let slot = reference::get_slot(cx, r, GET_TOKEN);
            let expr_type = ref_type(cx, r);
            let base_index = cx.sema.refs[r].get_scope_index();
            let slot_index = cx.sema.refs[r].get_slot_index(GET_TOKEN);
            let scope_depth = cx.get_scopes().len() as i32 - 1;

            let is_localref = self.is_local_scope(cx, base_index);
            let is_globalref = base_index == 0;
            let is_dotref = base_index == -2;
            let is_unbound_lexref = base_index == -1;
            let is_unbound_dotref = is_dotref && slot_index < 0;
            let is_unbound_globalref = is_globalref && slot_index < 0;
            let is_unbound_ref = is_unbound_dotref || is_unbound_lexref || is_unbound_globalref;

            let (name, nss, ref_qualified) = ref_name(cx, r);

            if is_unbound_ref {
                // The slot was not found.
                if reference::get_slot(cx, r, SET_TOKEN).is_some() {
                    let pos = query::pos(cx.ast, id);
                    cx.error(pos, ErrorCode::PropertyIsWriteOnly, &[]);
                }

                // If the base_index is 0 then push the base object.
                if is_globalref {
                    self.em.get_global_scope(cx);
                }

                // Otherwise, we don't know the base or the slot, so just do a
                // general property ref.
                self.em
                    .get_property(cx, name, &nss, ref_qualified, is_super, is_attribute);
                if is_void_result {
                    self.em.pop(cx);
                }
            } else if is_globalref {
                // Found. It's a global. To bind to var indexes at compile time
                // the var index has to be owned by the base object, not one of
                // its prototypes.

                // Fixed global
                let _ = slot;
                let s = get_slot_expect(cx, r, GET_TOKEN);
                let method_id = cx.sema.slots[s].get_method_id();
                let declared_by = cx.sema.slots[s].declared_by;
                if method_id >= 0 && cx.global_scope() == declared_by {
                    // The property has a global getter and is defined in the
                    // same source file: invoke the method directly.
                    self.em.get_global_scope(cx);
                    let method_name = cx.sema.slots[s].get_method_name();
                    let method_info = self.em.get_method_info(cx, method_name);
                    self.em.invoke_method(cx, false, method_info, 0);
                    if is_void_result {
                        self.em.pop(cx);
                    }
                } else if cx.sema.slots[s].get_value() == Some(Value::Obj(cx.scope_at(scope_depth)))
                {
                    // Special case for $cinit functions that reference the
                    // class being initialized. See bug #113887.
                    self.em.load_this(cx);
                } else if !is_void_result {
                    // A variable: load it.
                    let mut var_index = cx.sema.slots[s].get_var_index();
                    if declared_by != Some(cx.scope_at(0)) {
                        var_index = -1;
                    }
                    if var_index >= 0 {
                        let type_id = ti_get_type_id(cx.sema, expr_type);
                        self.em.load_global(cx, var_index, type_id);
                    } else {
                        // Imported slot
                        self.em
                            .find_property(cx, name, &nss, true, ref_qualified, is_attribute);
                        self.em
                            .get_property(cx, name, &nss, ref_qualified, is_super, is_attribute);
                    }
                }
            } else if is_localref {
                let reg_offset = self.em.get_register_offset(cx);
                let var_offset = scope_var_offset(cx, scope_depth);

                // Found. It's a local.
                let s = slot.expect("asc: NPE: bound local reference without a get slot");
                if cx.sema.slots[s].get_method_id() >= 0 {
                    self.get_activation_object(cx, base_index);
                    self.em
                        .get_property(cx, name, &nss, ref_qualified, is_super, is_attribute);
                    if is_void_result {
                        self.em.pop(cx);
                    }
                } else if !is_void_result {
                    let var_index = cx.sema.slots[s].get_var_index();
                    if self.frame().register_scope_index != base_index {
                        self.get_activation_object(cx, base_index);
                        self.em.load_var(cx, var_offset + var_index);
                    } else {
                        let type_id = ti_get_type_id(cx.sema, expr_type);
                        self.em.load_register(cx, reg_offset + var_index, type_id);
                    }
                }
            } else {
                // Found. It's a property or closure access via slot index.
                // Control should not get here if the reference is to a var
                // that might be hidden at runtime; then the slot index is -1
                // and a dynamic lookup is generated as above.
                self.em
                    .get_property(cx, name, &nss, ref_qualified, is_super, is_attribute);
                if is_void_result {
                    self.em.pop(cx);
                }
            }
        }

        None
    }

    // java: CodeGenerator.java:1958 evaluate(Context, IncrementNode)
    pub fn increment(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let Increment {
            sel,
            is_postfix,
            slot: node_slot,
            number_usage,
            void_result,
            ..
        } = *cx.ast.get::<Increment>(id);

        let is_attribute = query::is_attribute_identifier(cx.ast, id);
        let is_super = sel.flags.contains(SelFlags::SUPER);
        let number_usage = number_usage_of(cx, number_usage);

        let mut temp_base_reg = LazyTemp::default();
        let mut temp_name_reg = LazyTemp::default();
        let mut temp_val_reg = LazyTemp::default();
        let mut reg = -1;

        let no_type = cx.no_type();
        let mut ty = get_default_type_info(cx.sema, no_type);

        let scope_depth = cx.get_scopes().len() as i32 - 1;
        let reg_offset = self.em.get_register_offset(cx);
        let var_offset = scope_var_offset(cx, scope_depth);

        let node_slot = node_slot.expect("asc: NPE: IncrementNode.slot");

        match sel.r#ref {
            None => {
                // Indexed member expression
                self.em.dup(cx);
                let t = temp_base_reg.get(self.em);
                self.em
                    .store_register(cx, reg_offset + t, TYPE_NONE, Atom::EMPTY);
                self.eval_selector_expr(cx, id);
                self.em.dup(cx);
                let t = temp_name_reg.get(self.em);
                self.em
                    .store_register(cx, reg_offset + t, TYPE_NONE, Atom::EMPTY);

                let used = self.used_namespaces(cx);
                self.em
                    .invoke_unary(cx, UNARY_GET, 0, -1, &used, number_usage);

                if is_postfix && !void_result {
                    // Postfix result
                    self.em.to_double(cx, TYPE_DOUBLE); // ES3 11.3.2 step 6
                    self.em.dup(cx);
                }
            }
            Some(r) => {
                // Member expression
                let slot = reference::get_slot(cx, r, GET_TOKEN);
                ty = ref_type(cx, r);
                let type_id = ti_get_type_id(cx.sema, ty);

                // If we are calling the int version of increment/decrement,
                // there is no point in calling ToNumber on the operand: we know
                // that we are incrementing an int, and increment_i/decrement_i
                // undo it anyway.
                let method_id = cx.sema.slots[node_slot].get_method_id();
                // QUIRK: Java tests UNARY_IncrementLocalOp_I twice and never
                // UNARY_DecrementLocalOp_I (CodeGenerator.java:2011).
                let already_int = method_id == UNARY_INCREMENT_OP_I
                    || method_id == UNARY_INCREMENT_LOCAL_OP_I
                    || method_id == UNARY_DECREMENT_OP_I
                    || method_id == UNARY_INCREMENT_LOCAL_OP_I;

                let base_index = cx.sema.refs[r].get_scope_index();
                let slot_index = cx.sema.refs[r].get_slot_index(GET_TOKEN);
                let (name, nss, ref_qualified) = ref_name(cx, r);
                if slot_index < 0 || base_index < 0 {
                    // Dynamic reference
                    if base_index == 0 {
                        self.em.get_global_scope(cx);
                    }
                    self.em.dup(cx);
                    let t = temp_base_reg.get(self.em);
                    self.em
                        .store_register(cx, reg_offset + t, TYPE_NONE, Atom::EMPTY);
                    self.em
                        .get_property(cx, name, &nss, ref_qualified, is_super, is_attribute);
                } else if base_index == 0 {
                    // Found slot, invoke it: fixed global.
                    let s = slot.expect("asc: NPE: bound global reference without a slot");
                    let var_index = cx.sema.slots[s].get_var_index();
                    self.em.load_global(cx, var_index, type_id);
                } else if self.is_local_scope(cx, base_index) {
                    let s = get_slot_expect(cx, r, GET_TOKEN);
                    reg = cx.sema.slots[s].get_var_index();
                    if self.frame().register_scope_index != base_index {
                        self.get_activation_object(cx, base_index);
                        let s = get_slot_expect(cx, r, GET_TOKEN);
                        let var_index = cx.sema.slots[s].get_var_index();
                        self.em.load_var(cx, var_offset + var_index);
                    } else {
                        let s = get_slot_expect(cx, r, GET_TOKEN);
                        let var_index = cx.sema.slots[s].get_var_index();
                        self.em.load_register(cx, reg_offset + var_index, type_id);
                    }
                } else {
                    // Fixed property. (Java computes the unused base object
                    // `node.ref.getBase()`/`cx.scope(...)` here.)
                    self.em.dup(cx);
                    let t = temp_base_reg.get(self.em);
                    self.em
                        .store_register(cx, reg_offset + t, TYPE_NONE, Atom::EMPTY);
                    self.em
                        .get_property(cx, name, &nss, ref_qualified, is_super, is_attribute);
                }
                if is_postfix && !void_result {
                    // Postfix result
                    if !already_int {
                        self.em.to_double(cx, TYPE_DOUBLE); // ES3 11.3.2 step 6
                    }
                    self.em.dup(cx);
                }
            }
        }

        // Increment the value.
        let method_id = cx.sema.slots[node_slot].get_method_id();
        let used = self.used_namespaces(cx);
        self.em
            .invoke_unary(cx, method_id, 0, reg_offset + reg, &used, number_usage);

        // Put the new value back.
        let type_id = ti_get_type_id(cx.sema, ty);
        let prefix_result = !is_postfix && !void_result;
        match sel.r#ref {
            None => {
                if prefix_result {
                    self.em.dup(cx);
                }

                // Save the incremented value in a temp.
                let t = temp_val_reg.get(self.em);
                self.em
                    .store_register(cx, reg_offset + t, type_id, Atom::EMPTY);

                // Indexed member expression
                let t = temp_base_reg.get(self.em);
                self.em.load_register(cx, reg_offset + t, TYPE_NONE); // base object
                let t = temp_name_reg.get(self.em);
                self.em.load_register(cx, reg_offset + t, TYPE_NONE);
                let t = temp_val_reg.get(self.em);
                self.em.load_register(cx, reg_offset + t, TYPE_NONE); // value
                let used = self.used_namespaces(cx);
                self.em
                    .invoke_unary(cx, UNARY_PUT, 1, -1, &used, number_usage);
            }
            Some(r) => {
                // Member expression
                let slot = reference::get_slot(cx, r, GET_TOKEN);
                let base_index = cx.sema.refs[r].get_scope_index();
                let slot_index = cx.sema.refs[r].get_slot_index(SET_TOKEN);
                let (name, nss, ref_qualified) = ref_name(cx, r);
                if slot_index < 0 || base_index < 0 {
                    if prefix_result {
                        self.em.dup(cx);
                    }

                    // Save the incremented value in a temp.
                    let t = temp_val_reg.get(self.em);
                    self.em
                        .store_register(cx, reg_offset + t, type_id, Atom::EMPTY);

                    // Dynamic reference
                    let t = temp_base_reg.get(self.em);
                    self.em.load_register(cx, reg_offset + t, TYPE_NONE);
                    let t = temp_val_reg.get(self.em);
                    self.em.load_register(cx, reg_offset + t, TYPE_NONE);
                    self.em.set_property(
                        cx,
                        name,
                        &nss,
                        ref_qualified,
                        is_super,
                        is_attribute,
                        false,
                    );
                } else if base_index == 0 {
                    if prefix_result {
                        self.em.dup(cx);
                    }

                    // Save the incremented value in a temp.
                    let t = temp_val_reg.get(self.em);
                    self.em
                        .store_register(cx, reg_offset + t, type_id, Atom::EMPTY);

                    // Fixed global. (`PreStoreGlobal` is a no-op for ABC.)
                    let s = slot.expect("asc: NPE: bound global reference without a slot");
                    let t = temp_val_reg.get(self.em);
                    self.em.load_register(cx, reg_offset + t, type_id);
                    let var_index = cx.sema.slots[s].get_var_index();
                    self.em.store_global(cx, var_index, type_id);
                } else if self.is_local_scope(cx, base_index) {
                    if prefix_result {
                        self.em.dup(cx);
                    }
                    let s = get_slot_expect(cx, r, GET_TOKEN);
                    let slot_ty = cx.sema.slots[s].ty.expect("asc: NPE: Slot.getType()");
                    let type_name = ti_get_name_cx(cx, slot_ty);
                    self.em.check_type(cx, &type_name);
                    if self.frame().register_scope_index != base_index {
                        self.get_activation_object(cx, base_index);
                        self.em.swap(cx);
                        let s = get_slot_expect(cx, r, GET_TOKEN);
                        let var_index = cx.sema.slots[s].get_var_index();
                        self.em.store_var(cx, var_offset + var_index);
                    } else {
                        let s = get_slot_expect(cx, r, GET_TOKEN);
                        let var_index = cx.sema.slots[s].get_var_index();
                        self.em
                            .store_register(cx, reg_offset + var_index, type_id, Atom::EMPTY);
                    }
                } else {
                    if prefix_result {
                        self.em.dup(cx);
                    }

                    // Fixed property
                    let t = temp_val_reg.get(self.em);
                    self.em
                        .store_register(cx, reg_offset + t, type_id, Atom::EMPTY);
                    let t = temp_base_reg.get(self.em);
                    self.em.load_register(cx, reg_offset + t, TYPE_NONE);
                    let t = temp_val_reg.get(self.em);
                    self.em.load_register(cx, reg_offset + t, TYPE_NONE);
                    self.em.set_property(
                        cx,
                        name,
                        &nss,
                        ref_qualified,
                        is_super,
                        is_attribute,
                        false,
                    );
                }
            }
        }

        temp_val_reg.free(self.em);
        temp_base_reg.free(self.em);
        temp_name_reg.free(self.em);

        None
    }

    /// Generates code for an argument list: every item value is pushed (left
    /// to right unless `traverse_argslist_right_to_left`).
    // java: CodeGenerator.java:2382 evaluate(Context, ArgumentListNode)
    pub fn argument_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let size = cx.ast.get::<ArgumentList>(id).items.len();
        for k in 0..size {
            let i = if self.traverse_argslist_right_to_left {
                size - 1 - k
            } else {
                k
            };
            let item = cx.ast.get::<ArgumentList>(id).items[i];
            self.eval(cx, item.expect("asc: NPE: null argument"));
        }
        None
    }

    // ---- helpers ----

    /// `used_namespaces_sets.back()`, as qualifiers.
    // java: n/a — `used_namespaces_sets.back()` (ObjectList.back)
    fn used_namespaces(&self, cx: &Cx) -> Vec<NsId> {
        let set = *self
            .used_namespaces_sets
            .last()
            .expect("asc: used_namespaces_sets is empty");
        cx.ast.ns_lists[set]
            .iter()
            .map(|&o| NsId::from_qualifier(o))
            .collect()
    }

    /// `node.expr.evaluate(cx, this)` for a selector node.
    // java: n/a — `SelectorNode.expr.evaluate(cx, this)`
    fn eval_selector_expr(&mut self, cx: &mut Cx, sel: NodeId) {
        let expr = cx
            .ast
            .get::<Selector>(sel)
            .expr
            .expect("asc: NPE: SelectorNode.expr");
        self.eval(cx, expr);
    }
}

/// `isClassInitializerReference(cx, value)`: `value` is the class being
/// initialized by the enclosing `$cinit`, and the code is not in an
/// anonymous function inside it (bug #137176). Only H2's arms call it; it is
/// a free fn (with `in_anonymous_function` passed in) so that it cannot clash
/// with a method of the same name in another generator file.
// java: CodeGenerator.java:5049 isClassInitializerReference(Context, Value)
fn is_class_initializer_reference(
    in_anonymous_function: bool,
    cx: &Cx,
    value: Option<Value>,
) -> bool {
    let Some(value) = value.and_then(Value::as_obj) else {
        return false;
    };
    let ob = &cx.sema.objects[value];
    let is_class_type = ob.type_data().is_some()
        && ob
            .builder
            .is_some_and(|b| cx.sema.builders[b].as_class().is_some());
    if !is_class_type || in_anonymous_function {
        return false;
    }
    for i in (0..cx.get_scopes().len() as i32).rev() {
        let scope = cx.scope_at(i);
        let builder = cx.sema.objects[scope].builder.map(|b| &cx.sema.builders[b]);
        if builder.is_some_and(|b| b.as_instance().is_some()) {
            return false;
        }
        if scope == value {
            return true;
        } else if builder.is_some_and(|b| b.as_class().is_some()) {
            // We hit a TypeValue, but not the one we are looking for: stop,
            // we have found the class we are initializing and it is not the
            // one we are looking for (bug #137604).
            return false;
        }
    }
    false
}

/// The builder of scope `index` (`cx.scope(index).builder`, may be null).
// java: n/a — `cx.scope(index).builder`
fn scope_builder(cx: &Cx, index: i32) -> Option<BuilderId> {
    cx.sema.objects[cx.scope_at(index)].builder
}

/// `cx.scope(scope_depth).builder.var_offset` (Java NPE without a builder).
// java: n/a — `cx.scope(n).builder.var_offset`
fn scope_var_offset(cx: &Cx, scope_depth: i32) -> i32 {
    let b = scope_builder(cx, scope_depth).expect("asc: NPE: scope without a builder");
    cx.sema.builders[b].c.var_offset
}

/// `node.ref.name`, `node.ref.getImmutableNamespaces()` and
/// `node.ref.isQualified()`.
// java: n/a — ReferenceValue field reads (name, getImmutableNamespaces, isQualified)
fn ref_name(cx: &Cx, r: RefId) -> (Atom, Vec<NsId>, bool) {
    let rv = &cx.sema.refs[r];
    (
        rv.name,
        cx.sema.ns_sets.get(rv.namespaces).to_vec(),
        rv.flags.contains(RefFlags::HAS_QUALIFIER),
    )
}

/// `node.ref.getImmutableNamespaces()`.
// java: ReferenceValue.java:722 getImmutableNamespaces()
fn ref_nss(cx: &Cx, r: RefId) -> Vec<NsId> {
    cx.sema.ns_sets.get(cx.sema.refs[r].namespaces).to_vec()
}

/// `node.ref.getType(cx)` (`getType(cx, getKind())`).
// java: n/a — ReferenceValue.getType(Context) forwarding (R3)
fn ref_type(cx: &mut Cx, r: RefId) -> TypeInfoId {
    let kind = cx.sema.refs[r].get_kind();
    reference::get_type(cx, r, kind)
}

/// `node.ref.getSlot(cx, kind)` where Java dereferences it without a check.
// java: n/a — ReferenceValue.getSlot(Context, int) on a bound reference
fn get_slot_expect(cx: &mut Cx, r: RefId, kind: i32) -> SlotId {
    reference::get_slot(cx, r, kind).expect("asc: NPE: reference without a slot")
}

/// `slot.getType().getTypeId()`.
// java: n/a — Slot.getType().getTypeId()
fn slot_type_id(cx: &Cx, s: SlotId) -> i32 {
    let ty = cx.sema.slots[s].ty.expect("asc: NPE: Slot.getType()");
    ti_get_type_id(cx.sema, ty)
}

/// `cx.noType().getTypeId()`.
// java: n/a — Context.noType().getTypeId()
fn no_type_id(cx: &mut Cx) -> i32 {
    let t = cx.no_type();
    cx.sema.type_data(t).type_id
}

/// `node.args.size()` of an `ArgumentListNode`.
// java: ArgumentListNode.java:52 size()
fn arg_count(cx: &Cx, args: NodeId) -> i32 {
    cx.ast.get::<ArgumentList>(args).items.len() as i32
}

/// The `NumberUsage` a node refers to (`null` stays `None`).
// java: n/a — NumberUsage handle lookup
fn number_usage_of(cx: &Cx, u: Option<NumberUsageId>) -> Option<NumberUsage> {
    u.map(|u| cx.sema.number_usages[u])
}

/// `ident instanceof QualifiedExpressionNode ? (QualifiedExpressionNode) ident : null`.
// java: n/a — instanceof QualifiedExpressionNode + field reads
fn qen_of(cx: &Cx, ident: NodeId) -> Option<Qen> {
    cx.ast.try_get::<QualifiedExpression>(ident).map(|q| Qen {
        expr: q.expr,
        nss: q
            .nss
            .as_ref()
            .map(|nss| nss.iter().map(|&o| NsId::from_qualifier(o)).collect()),
        has_qualifier: q.qual.qualifier.is_some(),
    })
}

/// `"Illegal write to local const " + node.ref.name`.
// java: n/a — string concatenation (CodeGenerator.java:1382)
fn illegal_const_write_message(cx: &mut Cx, name: Atom) -> Atom {
    let mut s = Wtf8Buf::new();
    s.push_str("Illegal write to local const ");
    s.push_wtf8(cx.atoms.wtf8(name));
    cx.atoms.intern_wtf8(&s)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use asc_abc::consts::op;
    use asc_sema::builder::{Builder, BuilderKind, GlobalB};
    use asc_sema::diag::DiagCode;
    use asc_sema::idx::FileId;
    use asc_sema::object;
    use asc_sema::runtime::UNARY_INCREMENT_OP;
    use asc_sema::session::{Options, Session};
    use asc_sema::slot::Slot;
    use asc_sema::slot::call_seq::CALL_UNARY;
    use asc_syntax::ast::{LiteralString, NodeKind};

    use super::*;

    fn session() -> (Session, FileId) {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("t.as"));
        (sess, f)
    }

    /// A global scope (register offset 1) and an open namespace set.
    fn setup(cx: &mut Cx, cg: &mut CodeGenerator) {
        let ob = object::new_plain(cx.sema);
        let mut b = Builder::new(BuilderKind::Global(GlobalB::default()));
        b.c.reg_offset = 1;
        b.c.object_value = Some(ob);
        let bui = cx.sema.new_builder(b);
        cx.sema.objects[ob].builder = Some(bui);
        cx.push_scope(ob);
        let public = cx.public_namespace();
        let set = cx.ast.new_ns_list();
        cx.ast.ns_lists[set].push(public.obj());
        cg.used_namespaces_sets.push(set);
        cg.em.cur_locals = 1; // `this`
        cg.frame = Some(super::super::StackFrame::default());
    }

    fn alloc(cx: &mut Cx, kind: NodeKind) -> NodeId {
        let f = cx.file;
        cx.ast.alloc(f, 1, kind)
    }

    fn string(cx: &mut Cx, s: &str) -> NodeId {
        let value = cx.atoms.intern(s);
        alloc(
            cx,
            NodeKind::LiteralString(LiteralString {
                value,
                delimiter: Default::default(),
                void_result: false,
            }),
        )
    }

    fn args(cx: &mut Cx, items: &[NodeId]) -> NodeId {
        alloc(
            cx,
            NodeKind::ArgumentList(Box::new(ArgumentList {
                items: items.iter().map(|&i| Some(i)).collect(),
                expected_types: None,
                decl_styles: None,
                is_bracket_selector: false,
            })),
        )
    }

    fn bracket(expr: NodeId) -> Selector {
        let mut sel = Selector::new(Some(expr));
        sel.mode = SelMode::LeftBracket;
        sel
    }

    /// The opcodes of `code`, skipping the single-byte operands of the
    /// opcodes these tests produce.
    fn opcodes(code: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < code.len() {
            let o = code[i];
            out.push(o);
            i += 1;
            if matches!(
                o,
                op::PUSHSTRING
                    | op::GETPROPERTY
                    | op::SETPROPERTY
                    | op::DELETEPROPERTY
                    | op::CALL
                    | op::KILL
            ) {
                i += 1;
            }
        }
        out
    }

    fn pool_index(em: &AbcEmitter, s: &str) -> usize {
        em.ab
            .pools
            .utf8
            .iter()
            .position(|b| &b[..] == s.as_bytes())
            .expect("string in the pool")
    }

    #[test]
    fn argument_list_honours_the_traversal_order() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let mut cg = CodeGenerator::new(&mut em);
        let (a, b) = (string(&mut cx, "a"), string(&mut cx, "b"));
        let list = args(&mut cx, &[a, b]);
        cg.eval(&mut cx, list);
        assert!(pool_index(cg.em, "a") < pool_index(cg.em, "b"));

        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let mut cg = CodeGenerator::new(&mut em);
        cg.traverse_argslist_right_to_left = true;
        cg.eval(&mut cx, list);
        assert!(pool_index(cg.em, "b") < pool_index(cg.em, "a"));
    }

    #[test]
    fn indexed_call_saves_the_base_in_a_temp() {
        // o['f']() with o already on the stack: CALL_EnvThisArgs, THIS_Temp.
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let mut cg = CodeGenerator::new(&mut em);
        setup(&mut cx, &mut cg);
        let name = string(&mut cx, "f");
        let call = alloc(
            &mut cx,
            NodeKind::CallExpression(CallExpression {
                sel: bracket(name),
                args: None,
                is_new: false,
                void_result: true,
            }),
        );
        cg.eval(&mut cx, call);
        let code = &cg.em.ab.code;
        assert_eq!(
            opcodes(code),
            [
                op::DUP,
                op::SETLOCAL1,
                op::PUSHSTRING,
                op::GETPROPERTY,
                op::GETLOCAL1,
                op::CALL,
                op::POP,
                op::KILL,
            ]
        );
        assert_eq!(code[code.len() - 1], 1); // kill 1
        assert_eq!(cg.em.cur_locals, 1);
    }

    #[test]
    fn indexed_set_keeps_the_value_in_a_temp() {
        // o['k'] = 'v' as an expression (not void).
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let mut cg = CodeGenerator::new(&mut em);
        setup(&mut cx, &mut cg);
        let (k, v) = (string(&mut cx, "k"), string(&mut cx, "v"));
        let value = args(&mut cx, &[v]);
        let set = alloc(
            &mut cx,
            NodeKind::SetExpression(SetExpression {
                sel: bracket(k),
                args: Some(value),
                value_type: None,
                is_constinit: false,
                is_initializer: false,
                gen_bits: None,
                void_result: false,
            }),
        );
        cg.eval(&mut cx, set);
        assert_eq!(
            opcodes(&cg.em.ab.code),
            [
                op::PUSHSTRING,
                op::PUSHSTRING,
                op::DUP,
                op::SETLOCAL1,
                op::SETPROPERTY,
                op::GETLOCAL1,
                op::KILL,
            ]
        );
        assert!(pool_index(cg.em, "k") < pool_index(cg.em, "v"));
    }

    #[test]
    fn indexed_get_and_delete_pop_a_void_result() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let mut cg = CodeGenerator::new(&mut em);
        setup(&mut cx, &mut cg);
        let k = string(&mut cx, "k");
        let mut sel = bracket(k);
        sel.flags.insert(SelFlags::VOID_RESULT);
        let get = alloc(&mut cx, NodeKind::GetExpression(GetExpression { sel }));
        cg.eval(&mut cx, get);
        let del = alloc(
            &mut cx,
            NodeKind::DeleteExpression(DeleteExpression {
                sel: bracket(k),
                op: TokenKind::Delete,
                slot: None,
                void_result: true,
            }),
        );
        cg.eval(&mut cx, del);
        assert_eq!(
            opcodes(&cg.em.ab.code),
            [
                op::PUSHSTRING,
                op::GETPROPERTY,
                op::POP,
                op::PUSHSTRING,
                op::DELETEPROPERTY,
                op::POP,
            ]
        );
    }

    #[test]
    fn deleting_descendants_only_reports_super() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let mut cg = CodeGenerator::new(&mut em);
        setup(&mut cx, &mut cg);
        let k = string(&mut cx, "k");
        let mut sel = Selector::new(Some(k));
        sel.mode = SelMode::DoubleDot;
        sel.flags.insert(SelFlags::SUPER);
        let del = alloc(
            &mut cx,
            NodeKind::DeleteExpression(DeleteExpression {
                sel,
                op: TokenKind::Delete,
                slot: None,
                void_result: false,
            }),
        );
        cg.eval(&mut cx, del);
        assert_eq!(cg.em.ab.code, [op::PUSHTRUE]);
        assert!(
            cx.diags
                .iter()
                .any(|d| d.code == DiagCode::Error(ErrorCode::CannotDeleteSuperDecendants))
        );
    }

    #[test]
    fn indexed_postfix_increment_uses_three_lazy_temps() {
        // o['k']++ as an expression: base, name and value temps.
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let mut cg = CodeGenerator::new(&mut em);
        setup(&mut cx, &mut cg);
        let k = string(&mut cx, "k");
        let mut slot = Slot::new_method(None, -1);
        slot.attrs(CALL_UNARY, UNARY_INCREMENT_OP);
        let slot = cx.sema.slots.push(slot);
        let inc = alloc(
            &mut cx,
            NodeKind::Increment(Increment {
                sel: bracket(k),
                op: TokenKind::PlusPlus,
                is_postfix: true,
                slot: Some(slot),
                number_usage: None,
                void_result: false,
            }),
        );
        cg.eval(&mut cx, inc);
        let code = &cg.em.ab.code;
        assert_eq!(
            opcodes(code),
            [
                op::DUP,
                op::SETLOCAL1, // base
                op::PUSHSTRING,
                op::DUP,
                op::SETLOCAL2, // name
                op::GETPROPERTY,
                op::CONVERT_D,
                op::DUP,
                op::INCREMENT,
                op::SETLOCAL3, // value
                op::GETLOCAL1,
                op::GETLOCAL2,
                op::GETLOCAL3,
                op::SETPROPERTY,
                op::KILL, // value
                op::KILL, // base
                op::KILL, // name
            ]
        );
        let kills: Vec<u8> = code
            .windows(2)
            .filter(|w| w[0] == op::KILL)
            .map(|w| w[1])
            .collect();
        assert_eq!(kills, [3, 1, 2]);
        assert_eq!(cg.em.cur_locals, 1);
    }

    #[test]
    fn unbound_dot_calls_use_callproperty_and_constructprop() {
        // o.@f('a') and new o.@f('a'): a dot reference that never binds.
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let mut cg = CodeGenerator::new(&mut em);
        setup(&mut cx, &mut cg);
        let public = cx.public_namespace();
        let name = cx.atoms.intern("f");
        for is_new in [false, true] {
            let r = reference::new(&mut cx, None, name, &[public], GET_TOKEN);
            cx.sema.refs[r].flags.insert(RefFlags::IS_ATTRID);
            cx.sema.refs[r].set_scope_index(-2);
            let a = string(&mut cx, "a");
            let list = args(&mut cx, &[a]);
            let mut sel = Selector::new(None);
            sel.r#ref = Some(r);
            let call = alloc(
                &mut cx,
                NodeKind::CallExpression(CallExpression {
                    sel,
                    args: Some(list),
                    is_new,
                    void_result: false,
                }),
            );
            cg.eval(&mut cx, call);
        }
        let code = &cg.em.ab.code;
        assert_eq!(code[0], op::PUSHSTRING);
        assert_eq!(code[2], op::CALLPROPERTY);
        assert_eq!(code[4], 1); // argc
        assert_eq!(code[5], op::PUSHSTRING);
        assert_eq!(code[7], op::CONSTRUCTPROP);
        assert_eq!(code[9], 1);
        assert_eq!(code.len(), 10);
    }
}
