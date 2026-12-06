// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of Builder.java
//!
//! The `Builder` base-class bodies (the default arm of every dispatcher in `super`).
//! Owner of the bodies: WP D2.

use crate::cx::Cx;
use crate::idx::{Atom, BuilderId, ObjId, SlotId};
use crate::namespace::NsId;
use crate::types::TypeId;

// java: Builder.java:135 UnaryOperator(Context,ObjectValue,TypeValue,int,int)
pub fn unary_operator(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    ty: Option<TypeId>,
    call_seq: u8,
    slot_id: i32,
) {
    let _ = (cx, bui, ob, ty, call_seq, slot_id);
    asc_abc::unported_panic!(
        "Builder.java:135 UnaryOperator(Context,ObjectValue,TypeValue,int,int)"
    )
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
    let _ = (cx, bui, ob, slot_id, ty, opd_type, call_seq, over_id);
    asc_abc::unported_panic!(
        "Builder.java:143 UnaryOverload(Context,ObjectValue,int,TypeValue,TypeValue,int,int)"
    )
}

// java: Builder.java:151 BinaryOperator(Context,ObjectValue,TypeValue,int)
pub fn binary_operator(cx: &mut Cx, bui: BuilderId, ob: ObjId, ty: Option<TypeId>, slot_id: i32) {
    let _ = (cx, bui, ob, ty, slot_id);
    asc_abc::unported_panic!("Builder.java:151 BinaryOperator(Context,ObjectValue,TypeValue,int)")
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
    let _ = (cx, bui, ob, slot_id, ty, lhs_type, rhs_type, over_id);
    asc_abc::unported_panic!(
        "Builder.java:159 BinaryOverload(Context,ObjectValue,int,TypeValue,TypeValue,TypeValue,int)"
    )
}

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
    let _ = (
        cx,
        bui,
        ob,
        name,
        ns,
        ty,
        is_final,
        is_override,
        expected_id,
        method_id,
        var_id,
    );
    asc_abc::unported_panic!(
        "Builder.java:177 ExplicitGet(Context,ObjectValue,String,ObjectValue,TypeValue,boolean,boolean,int,int,int)"
    )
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
    let _ = (
        cx,
        bui,
        ob,
        name,
        nss,
        ty,
        is_final,
        is_override,
        expected_id,
        method_id,
        var_id,
    );
    asc_abc::unported_panic!(
        "Builder.java:199 ExplicitGet(Context,ObjectValue,String,Namespaces,TypeValue,boolean,boolean,int,int,int)"
    )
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
    let _ = (
        cx,
        bui,
        ob,
        name,
        ns,
        ty,
        is_final,
        is_override,
        expected_id,
        method_id,
        var_id,
    );
    asc_abc::unported_panic!(
        "Builder.java:235 ExplicitSet(Context,ObjectValue,String,ObjectValue,TypeValue,boolean,boolean,int,int,int)"
    )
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
    let _ = (
        cx,
        bui,
        ob,
        name,
        nss,
        ty,
        is_final,
        is_override,
        expected_id,
        method_id,
        var_id,
    );
    asc_abc::unported_panic!(
        "Builder.java:261 ExplicitSet(Context,ObjectValue,String,Namespaces,TypeValue,boolean,boolean,int,int,int)"
    )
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
    let _ = (cx, bui, ob, name, ns, ty, expected_id, method_id, var_id);
    asc_abc::unported_panic!(
        "Builder.java:292 ExplicitVar(Context,ObjectValue,String,ObjectValue,TypeValue,int,int,int)"
    )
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
    let _ = (cx, bui, ob, name, nss, ty, expected_id, method_id, var_id);
    asc_abc::unported_panic!(
        "Builder.java:314 ExplicitVar(Context,ObjectValue,String,Namespaces,TypeValue,int,int,int)"
    )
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
    let _ = (cx, bui, ob, name, ns, ty, expected_id, method_id, var_id);
    asc_abc::unported_panic!(
        "Builder.java:341 ImplicitVar(Context,ObjectValue,String,ObjectValue,TypeValue,int,int,int)"
    )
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
    let _ = (cx, bui, ob, slot_id, ty, call_seq, method_id, expected_id);
    asc_abc::unported_panic!(
        "Builder.java:354 ImplicitCall(Context,ObjectValue,int,TypeValue,int,int,int)"
    )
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
    let _ = (
        cx,
        bui,
        ob,
        name,
        ns,
        ty,
        is_final,
        is_override,
        expected_id,
        method_id,
        var_id,
    );
    asc_abc::unported_panic!(
        "Builder.java:369 ExplicitCall(Context,ObjectValue,String,ObjectValue,TypeValue,boolean,boolean,int,int,int)"
    )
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
    let _ = (
        cx,
        bui,
        ob,
        name,
        nss,
        ty,
        is_final,
        is_override,
        expected_id,
        method_id,
        var_id,
    );
    asc_abc::unported_panic!(
        "Builder.java:387 ExplicitCall(Context,ObjectValue,String,Namespaces,TypeValue,boolean,boolean,int,int,int)"
    )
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
    let _ = (cx, bui, ob, slot_id, ty, call_seq, method_id, expected_id);
    asc_abc::unported_panic!(
        "Builder.java:412 ImplicitConstruct(Context,ObjectValue,int,TypeValue,int,int,int)"
    )
}

// java: Builder.java:420 Variable(Context,ObjectValue)
pub fn variable(cx: &mut Cx, bui: BuilderId, ob: ObjId) -> Option<i32> {
    let _ = (cx, bui, ob);
    asc_abc::unported_panic!("Builder.java:420 Variable(Context,ObjectValue)")
}

// java: Builder.java:425 Method(Context,ObjectValue,String,Namespaces,boolean)
pub fn method(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    name: Atom,
    nss: &[NsId],
    is_intrinsic: bool,
) -> Option<i32> {
    let _ = (cx, bui, ob, name, nss, is_intrinsic);
    asc_abc::unported_panic!(
        "Builder.java:425 Method(Context,ObjectValue,String,Namespaces,boolean)"
    )
}

// java: Builder.java:447 GetMethodId(Context,String,Namespaces)
pub fn get_method_id(cx: &mut Cx, bui: BuilderId, name: Atom, nss: &[NsId]) -> i32 {
    let _ = (cx, bui, name, nss);
    asc_abc::unported_panic!("Builder.java:447 GetMethodId(Context,String,Namespaces)")
}

// java: Builder.java:491 Name(Context,int,String,ObjectValue)
pub fn name(cx: &mut Cx, bui: BuilderId, kind: i32, name: Atom, qualifier: NsId) {
    let _ = (cx, bui, kind, name, qualifier);
    asc_abc::unported_panic!("Builder.java:491 Name(Context,int,String,ObjectValue)")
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
    let _ = (cx, bui, ob, name, ns, explicit_slot, implicit_slot);
    asc_abc::unported_panic!(
        "Builder.java:511 InheritCall(Context,ObjectValue,String,ObjectValue,Slot,Slot)"
    )
}

// java: Builder.java:520 InheritGet(Context,ObjectValue,String,ObjectValue,Slot)
pub fn inherit_get(cx: &mut Cx, bui: BuilderId, ob: ObjId, name: Atom, ns: NsId, slot: SlotId) {
    let _ = (cx, bui, ob, name, ns, slot);
    asc_abc::unported_panic!(
        "Builder.java:520 InheritGet(Context,ObjectValue,String,ObjectValue,Slot)"
    )
}

// java: Builder.java:527 InheritSet(Context,ObjectValue,String,ObjectValue,Slot)
pub fn inherit_set(cx: &mut Cx, bui: BuilderId, ob: ObjId, name: Atom, ns: NsId, slot: SlotId) {
    let _ = (cx, bui, ob, name, ns, slot);
    asc_abc::unported_panic!(
        "Builder.java:527 InheritSet(Context,ObjectValue,String,ObjectValue,Slot)"
    )
}

// java: Builder.java:534 InheritVar(Context,ObjectValue,String,ObjectValue,Slot)
pub fn inherit_var(cx: &mut Cx, bui: BuilderId, ob: ObjId, name: Atom, ns: NsId, slot: SlotId) {
    let _ = (cx, bui, ob, name, ns, slot);
    asc_abc::unported_panic!(
        "Builder.java:534 InheritVar(Context,ObjectValue,String,ObjectValue,Slot)"
    )
}

/// Java `CHECK_SLOT_INDEX(a, b)`: `assert(false)` when `a != -1 && a != b`.
/// Java assertions are disabled in the shipped compiler, so this is a no-op
/// (kept as the call-site marker the Java code has).
// java: Builder.java:503 CHECK_SLOT_INDEX(int,int)
pub fn check_slot_index(a: Option<i32>, b: i32) {
    let _ = (a, b);
}
