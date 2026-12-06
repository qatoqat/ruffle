// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of Builder.java
//!
//! The `Builder` base-class bodies (the default arm of every dispatcher in `super`).
//! Owner of the bodies: WP D2.
//!
//! Java calls between builder methods are virtual; here they go through the
//! dispatchers in [`super`] (`super::name`, `super::variable`, …) unless the
//! Java code calls `super.X` or the method is `final`.
//!
//! The `if (!Builder.removeBuilderNames)` blocks are dead (the constant is
//! `true`) and are not ported (PORTING.md §5.4).
//!
//! ORDERING: every slot id is allocated here or in the subclass files, in
//! the order the Java calls `addMethodSlot`/`addVariableSlot`/
//! `addSlotImplicit`/`addSlotOverload`; do not reorder.

use crate::cx::Cx;
use crate::idx::{Atom, BuilderId, ObjId, SlotId};
use crate::names::{NameKind, Names};
use crate::namespace::NsId;
use crate::object;
use crate::runtime;
use crate::slot::{Slot, SlotFlags, call_seq};
use crate::types::{self, TypeId};
use asc_syntax::token::TokenKind;

/// Java token ints used as name kinds (see `crate::reference`).
pub(crate) const GET_TOKEN: i32 = TokenKind::Get as i32;
pub(crate) const SET_TOKEN: i32 = TokenKind::Set as i32;
pub(crate) const VAR_TOKEN: i32 = TokenKind::Var as i32;
pub(crate) const EMPTY_TOKEN: i32 = TokenKind::Empty as i32;
pub(crate) const NEW_TOKEN: i32 = TokenKind::New as i32;

// ---- Rust-only helpers ----

/// `ob.getSlot(cx, id)`, which every builder method dereferences at once (a
/// missing slot is a Java NPE).
// java: n/a — `ob.getSlot(cx, id)` followed by a dereference
pub(crate) fn slot_mut<'c>(cx: &'c mut Cx, ob: ObjId, id: i32) -> &'c mut Slot {
    let s = object::get_slot(cx, ob, id).expect("asc: builder slot id has no slot");
    &mut cx.sema.slots[s]
}

/// Java `-1` for "no id" as an `Option`.
// java: n/a — `int` id with `-1` = none
pub(crate) fn id_or_minus_one(id: Option<i32>) -> i32 {
    id.unwrap_or(-1)
}

/// `type.getDefaultTypeInfo()` on a type that must not be `null`.
// java: n/a — `type.getDefaultTypeInfo()` (NPE on a null type)
pub(crate) fn default_ti(cx: &mut Cx, ty: Option<TypeId>) -> crate::idx::TypeInfoId {
    let ty = ty.expect("asc: getDefaultTypeInfo() on a null type");
    types::get_default_type_info(cx.sema, ty)
}

/// `slot.setFinal(is_final); slot.setOverride(is_override);`
// java: n/a — Slot.setFinal + Slot.setOverride
pub(crate) fn set_final_override(slot: &mut Slot, is_final: bool, is_override: bool) {
    slot.flags.set(SlotFlags::FINAL, is_final);
    slot.flags.set(SlotFlags::OVERRIDE, is_override);
}

/// The builder's `objectValue` (Java NPEs when `build` has not run).
// java: n/a — field read `Builder.objectValue`
pub(crate) fn object_value(cx: &Cx, bui: BuilderId) -> ObjId {
    cx.sema.builders[bui]
        .c
        .object_value
        .expect("asc: builder used before build()")
}

// ---- Builder methods ----

// java: Builder.java:135 UnaryOperator(Context,ObjectValue,TypeValue,int,int)
pub fn unary_operator(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    ty: Option<TypeId>,
    call_seq: u8,
    slot_id: i32,
) {
    let _ = bui;
    cx.sema.statics.push_expected_slot_id(slot_id);
    let id = object::add_method_slot(cx, ob, ty);
    check_slot_index(Some(slot_id), id);
    slot_mut(cx, ob, slot_id).attrs(call_seq, runtime::get_unary_op(slot_id));
}

// java: Builder.java:143 UnaryOverload(Context,ObjectValue,int,TypeValue,TypeValue,int,int)
pub fn unary_overload(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    slot_id: i32,
    ty: Option<TypeId>,
    opd_type: TypeId,
    call_seq: u8,
    over_id: i32,
) {
    let _ = bui;
    cx.sema.statics.push_expected_slot_id(over_id);
    let id = object::add_slot_overload_unary(cx, ob, slot_id, ty, opd_type);
    check_slot_index(Some(over_id), id);
    slot_mut(cx, ob, over_id).attrs(call_seq, runtime::get_unary_op(over_id));
}

// java: Builder.java:151 BinaryOperator(Context,ObjectValue,TypeValue,int)
pub fn binary_operator(cx: &mut Cx, bui: BuilderId, ob: ObjId, ty: Option<TypeId>, slot_id: i32) {
    let _ = bui;
    cx.sema.statics.push_expected_slot_id(slot_id);
    let id = object::add_method_slot(cx, ob, ty);
    check_slot_index(Some(slot_id), id);
    slot_mut(cx, ob, slot_id).attrs(call_seq::CALL_BINARY, runtime::get_binary_op(slot_id));
}

// java: Builder.java:159 BinaryOverload(Context,ObjectValue,int,TypeValue,TypeValue,TypeValue,int)
pub fn binary_overload(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    slot_id: i32,
    ty: Option<TypeId>,
    lhs_type: TypeId,
    rhs_type: TypeId,
    over_id: i32,
) {
    let _ = bui;
    cx.sema.statics.push_expected_slot_id(over_id);
    let id = object::add_slot_overload_binary(cx, ob, slot_id, ty, lhs_type, rhs_type);
    check_slot_index(Some(over_id), id);
    slot_mut(cx, ob, over_id).attrs(call_seq::CALL_BINARY, runtime::get_binary_op(over_id));
}

/// Note: unlike the `Namespaces` form, this one ignores `is_final` and
/// `is_override` (the slot keeps the default `OVERRIDE` flag).
// java: Builder.java:177 ExplicitGet(Context,ObjectValue,String,ObjectValue,TypeValue,boolean,boolean,int,int,int) + :167 + :172
pub fn explicit_get_single_ns(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    name: Atom,
    ns: NsId,
    ty: Option<TypeId>,
    is_final: bool,
    is_override: bool,
    expected_id: Option<i32>,
    method_id: Option<i32>,
    var_id: Option<i32>,
) -> i32 {
    let _ = (bui, is_final, is_override, var_id);
    let slot_id = object::add_method_slot(cx, ob, ty);
    check_slot_index(expected_id, slot_id);
    object::define_name(cx, ob, GET_TOKEN, name, ns, slot_id);
    slot_mut(cx, ob, slot_id).attrs(call_seq::CALL_THIS_METHOD, id_or_minus_one(method_id));
    slot_id
}

// java: Builder.java:199 ExplicitGet(Context,ObjectValue,String,Namespaces,TypeValue,boolean,boolean,int,int,int) + :194
pub fn explicit_get(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    name: Atom,
    nss: &[NsId],
    ty: Option<TypeId>,
    is_final: bool,
    is_override: bool,
    expected_id: Option<i32>,
    method_id: Option<i32>,
    var_id: Option<i32>,
) -> i32 {
    let _ = (bui, var_id);
    let slot_id = object::add_method_slot(cx, ob, ty);
    check_slot_index(expected_id, slot_id);
    object::define_names(cx, ob, GET_TOKEN, name, nss, slot_id);
    let slot = slot_mut(cx, ob, slot_id);
    slot.attrs(call_seq::CALL_THIS_METHOD, id_or_minus_one(method_id));
    set_final_override(slot, is_final, is_override);
    slot_id
}

// java: Builder.java:235 ExplicitSet(Context,ObjectValue,String,ObjectValue,TypeValue,boolean,boolean,int,int,int) + :225 + :230
pub fn explicit_set_single_ns(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    name: Atom,
    ns: NsId,
    ty: Option<TypeId>,
    is_final: bool,
    is_override: bool,
    expected_id: Option<i32>,
    method_id: Option<i32>,
    var_id: Option<i32>,
) -> i32 {
    let _ = (bui, var_id);
    let slot_id = object::add_method_slot(cx, ob, ty);
    check_slot_index(expected_id, slot_id);
    object::define_name(cx, ob, SET_TOKEN, name, ns, slot_id);
    let slot = slot_mut(cx, ob, slot_id);
    slot.attrs(call_seq::CALL_THIS_METHOD, id_or_minus_one(method_id));
    set_final_override(slot, is_final, is_override);
    slot_id
}

// java: Builder.java:261 ExplicitSet(Context,ObjectValue,String,Namespaces,TypeValue,boolean,boolean,int,int,int) + :256
pub fn explicit_set(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    name: Atom,
    nss: &[NsId],
    ty: Option<TypeId>,
    is_final: bool,
    is_override: bool,
    expected_id: Option<i32>,
    method_id: Option<i32>,
    var_id: Option<i32>,
) -> i32 {
    let _ = (bui, var_id);
    let slot_id = object::add_method_slot(cx, ob, ty);
    check_slot_index(expected_id, slot_id);
    object::define_names(cx, ob, SET_TOKEN, name, nss, slot_id);
    let slot = slot_mut(cx, ob, slot_id);
    slot.attrs(call_seq::CALL_THIS_METHOD, id_or_minus_one(method_id));
    set_final_override(slot, is_final, is_override);
    slot_id
}

// java: Builder.java:292 ExplicitVar(Context,ObjectValue,String,ObjectValue,TypeValue,int,int,int) + :287
pub fn explicit_var_single_ns(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    name: Atom,
    ns: NsId,
    ty: Option<TypeId>,
    expected_id: Option<i32>,
    method_id: Option<i32>,
    var_id: Option<i32>,
) -> i32 {
    let slot_id = object::add_variable_slot(cx, ob, ty, id_or_minus_one(var_id));
    let s = object::get_slot(cx, ob, slot_id).expect("asc: builder slot id has no slot");
    let ti = default_ti(cx, ty);
    cx.sema.slots[s].add_type(ti);
    check_slot_index(expected_id, slot_id);
    object::define_name(cx, ob, GET_TOKEN, name, ns, slot_id);
    object::define_name(cx, ob, SET_TOKEN, name, ns, slot_id);
    slot_mut(cx, ob, slot_id).attrs(call_seq::CALL_THIS_METHOD, id_or_minus_one(method_id));

    if id_or_minus_one(var_id) >= 0 {
        super::name(cx, bui, VAR_TOKEN, name, ns);
    }
    slot_id
}

// java: Builder.java:314 ExplicitVar(Context,ObjectValue,String,Namespaces,TypeValue,int,int,int) + :309
pub fn explicit_var(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    name: Atom,
    nss: &[NsId],
    ty: Option<TypeId>,
    expected_id: Option<i32>,
    method_id: Option<i32>,
    var_id: Option<i32>,
) -> i32 {
    let slot_id = object::add_variable_slot(cx, ob, ty, id_or_minus_one(var_id));
    let s = object::get_slot(cx, ob, slot_id).expect("asc: builder slot id has no slot");
    let ti = default_ti(cx, ty);
    cx.sema.slots[s].add_type(ti);
    check_slot_index(expected_id, slot_id);
    object::define_names(cx, ob, GET_TOKEN, name, nss, slot_id);
    object::define_names(cx, ob, SET_TOKEN, name, nss, slot_id);
    slot_mut(cx, ob, slot_id).attrs(call_seq::CALL_THIS_METHOD, id_or_minus_one(method_id));

    // do backend binding
    if id_or_minus_one(var_id) >= 0 {
        for &n in nss {
            super::name(cx, bui, VAR_TOKEN, name, n);
        }
    }
    slot_id
}

// java: Builder.java:341 ImplicitVar(Context,ObjectValue,String,ObjectValue,TypeValue,int,int,int) + :336
pub fn implicit_var(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    name: Atom,
    ns: NsId,
    ty: Option<TypeId>,
    expected_id: Option<i32>,
    method_id: Option<i32>,
    var_id: Option<i32>,
) -> i32 {
    let _ = bui;
    cx.sema
        .statics
        .push_expected_slot_id(id_or_minus_one(expected_id));

    let slot_id = object::add_variable_slot(cx, ob, ty, id_or_minus_one(var_id));
    check_slot_index(expected_id, slot_id);
    object::define_name(cx, ob, GET_TOKEN, name, ns, slot_id);
    object::define_name(cx, ob, SET_TOKEN, name, ns, slot_id);
    slot_mut(cx, ob, slot_id).attrs(call_seq::CALL_THIS_METHOD, id_or_minus_one(method_id));
    slot_id
}

// java: Builder.java:354 ImplicitCall(Context,ObjectValue,int,TypeValue,int,int,int)
pub fn implicit_call(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    slot_id: i32,
    ty: Option<TypeId>,
    call_seq: u8,
    method_id: Option<i32>,
    expected_id: Option<i32>,
) {
    let _ = bui;
    cx.sema
        .statics
        .push_expected_slot_id(id_or_minus_one(expected_id));

    let implied_id = object::add_slot_implicit(cx, ob, slot_id, EMPTY_TOKEN, ty);
    check_slot_index(expected_id, implied_id);
    let slot = slot_mut(cx, ob, implied_id);
    slot.attrs(call_seq, id_or_minus_one(method_id));
    slot.set_getter(false);
}

// java: Builder.java:369 ExplicitCall(Context,ObjectValue,String,ObjectValue,TypeValue,boolean,boolean,int,int,int) + :364
pub fn explicit_call_single_ns(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    name: Atom,
    ns: NsId,
    ty: Option<TypeId>,
    is_final: bool,
    is_override: bool,
    expected_id: Option<i32>,
    method_id: Option<i32>,
    var_id: Option<i32>,
) -> i32 {
    let _ = var_id;
    let function_type = if cx.use_static_semantics() {
        Some(cx.function_type())
    } else {
        ty
    };
    let slot_id = object::add_method_slot(cx, ob, function_type);
    check_slot_index(expected_id, slot_id);
    object::define_name(cx, ob, EMPTY_TOKEN, name, ns, slot_id);
    let slot = slot_mut(cx, ob, slot_id);
    slot.attrs(call_seq::CALL_THIS_METHOD, id_or_minus_one(method_id));
    set_final_override(slot, is_final, is_override);
    slot.set_getter(false);

    // do backend binding
    super::name(cx, bui, EMPTY_TOKEN, name, ns);
    slot_id
}

// java: Builder.java:387 ExplicitCall(Context,ObjectValue,String,Namespaces,TypeValue,boolean,boolean,int,int,int)
pub fn explicit_call(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    name: Atom,
    nss: &[NsId],
    ty: Option<TypeId>,
    is_final: bool,
    is_override: bool,
    expected_id: Option<i32>,
    method_id: Option<i32>,
    var_id: Option<i32>,
) -> i32 {
    let _ = var_id;
    let function_type = if cx.use_static_semantics() {
        Some(cx.function_type())
    } else {
        ty
    };
    let slot_id = object::add_method_slot(cx, ob, function_type);
    check_slot_index(expected_id, slot_id);
    object::define_names(cx, ob, GET_TOKEN, name, nss, slot_id);
    let slot = slot_mut(cx, ob, slot_id);
    slot.attrs(call_seq::CALL_THIS_METHOD, id_or_minus_one(method_id));
    set_final_override(slot, is_final, is_override);
    slot.set_getter(false);

    // do backend binding
    if id_or_minus_one(method_id) >= 0 {
        for &n in nss {
            super::name(cx, bui, EMPTY_TOKEN, name, n);
        }
    }
    slot_id
}

// java: Builder.java:412 ImplicitConstruct(Context,ObjectValue,int,TypeValue,int,int,int)
pub fn implicit_construct(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    slot_id: i32,
    ty: Option<TypeId>,
    call_seq: u8,
    method_id: Option<i32>,
    expected_id: Option<i32>,
) {
    let _ = bui;
    let implied_id = object::add_slot_implicit(cx, ob, slot_id, NEW_TOKEN, ty);
    check_slot_index(expected_id, implied_id);
    let slot = slot_mut(cx, ob, implied_id);
    slot.attrs(call_seq, id_or_minus_one(method_id));
    slot.set_getter(false);
}

/// `ob.addVar(cx)`: the next variable index of `ob`.
// java: Builder.java:420 Variable(Context,ObjectValue)
pub fn variable(cx: &mut Cx, bui: BuilderId, ob: ObjId) -> Option<i32> {
    let _ = bui;
    Some(object::add_var(cx.sema, ob))
}

/// `None` for intrinsics, else the emitter's 1-based disp id for `name`
/// (the namespaces are not consulted).
// java: Builder.java:425 Method(Context,ObjectValue,String,Namespaces,boolean)
pub fn method(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    name: Atom,
    nss: &[NsId],
    is_intrinsic: bool,
) -> Option<i32> {
    let _ = (ob, nss);
    if cx.sema.builders[bui].c.is_intrinsic || is_intrinsic {
        return None;
    }
    let unit = cx.get_emitter();
    Some(cx.sema.units[unit].get_method_id(name))
}

/// The method id of a method of this name already declared by the built
/// object (looked up through its `GET` names), else `++local_method_count`.
// java: Builder.java:447 GetMethodId(Context,String,Namespaces)
pub fn get_method_id(cx: &mut Cx, bui: BuilderId, name: Atom, nss: &[NsId]) -> i32 {
    let ov = object_value(cx, bui);
    if object::get_names(cx.sema, ov).is_some() {
        for &ns in nss {
            // new way (removeBuilderNames)
            let slot_id = object::get_slot_index(cx, ov, GET_TOKEN, name, Some(ns));
            if slot_id > 0 {
                let s = object::get_slot(cx, ov, slot_id).expect("asc: slot index has no slot");
                let s = &cx.sema.slots[s];
                if s.get_method_id() != -1 && s.declared_by == Some(ov) {
                    return s.get_method_id();
                }
            }
        }
    }

    // We have a new name, so count it
    let b = &mut cx.sema.builders[bui].c;
    b.local_method_count += 1;
    b.local_method_count
}

/// Adds `name` to the built object's names with no slot, except for
/// variable and method kinds (`removeBuilderNames`).
// java: Builder.java:491 Name(Context,int,String,ObjectValue)
pub fn name(cx: &mut Cx, bui: BuilderId, kind: i32, name: Atom, qualifier: NsId) {
    let ty = Names::get_type_from_kind(kind);

    if super::REMOVE_BUILDER_NAMES && (ty == NameKind::Method || ty == NameKind::Var) {
        return;
    }

    // Add the qualifier to the qualifiers map, and set its value to index.
    let ov = object_value(cx, bui);
    super::with_names_and_create(cx.sema, ov, |names, sema| {
        names.put_mask(sema, name, qualifier, ty)
    });
}

// java: Builder.java:511 InheritCall(Context,ObjectValue,String,ObjectValue,Slot,Slot)
pub fn inherit_call(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    name: Atom,
    ns: NsId,
    explicit_slot: SlotId,
    implicit_slot: SlotId,
) {
    object::add_slot(cx.sema, ob, explicit_slot);
    object::add_slot(cx.sema, ob, implicit_slot);
    let id = cx.sema.slots[explicit_slot].id;
    object::define_name(cx, ob, GET_TOKEN, name, ns, id);
    super::name(cx, bui, GET_TOKEN, name, ns);
    super::name(cx, bui, EMPTY_TOKEN, name, ns);
}

// java: Builder.java:520 InheritGet(Context,ObjectValue,String,ObjectValue,Slot)
pub fn inherit_get(cx: &mut Cx, bui: BuilderId, ob: ObjId, name: Atom, ns: NsId, slot: SlotId) {
    object::add_slot(cx.sema, ob, slot);
    let id = cx.sema.slots[slot].id;
    object::define_name(cx, ob, GET_TOKEN, name, ns, id);
    super::name(cx, bui, GET_TOKEN, name, ns);
}

// java: Builder.java:527 InheritSet(Context,ObjectValue,String,ObjectValue,Slot)
pub fn inherit_set(cx: &mut Cx, bui: BuilderId, ob: ObjId, name: Atom, ns: NsId, slot: SlotId) {
    object::add_slot(cx.sema, ob, slot);
    let id = cx.sema.slots[slot].id;
    object::define_name(cx, ob, SET_TOKEN, name, ns, id);
    super::name(cx, bui, SET_TOKEN, name, ns);
}

// java: Builder.java:534 InheritVar(Context,ObjectValue,String,ObjectValue,Slot)
pub fn inherit_var(cx: &mut Cx, bui: BuilderId, ob: ObjId, name: Atom, ns: NsId, slot: SlotId) {
    object::add_slot(cx.sema, ob, slot);
    let id = cx.sema.slots[slot].id;
    object::define_name(cx, ob, GET_TOKEN, name, ns, id);
    object::define_name(cx, ob, SET_TOKEN, name, ns, id);

    if cx.sema.slots[slot].get_var_index() >= 0 {
        super::name(cx, bui, VAR_TOKEN, name, ns);
    }
}

/// Java `CHECK_SLOT_INDEX(a, b)`: `assert(false)` when `a != -1 && a != b`.
/// Java assertions are disabled in the shipped compiler, so this is a no-op
/// (kept as the call-site marker the Java code has).
// java: Builder.java:503 CHECK_SLOT_INDEX(int,int)
pub fn check_slot_index(a: Option<i32>, b: i32) {
    let _ = (a, b);
}
