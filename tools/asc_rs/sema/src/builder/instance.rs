// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of InstanceBuilder.java
//!
//! `InstanceBuilder`: instance traits (prototype objects).
//! Owner of the bodies: WP D2.
//!
//! Like `ClassBuilder`, it records every name with `Name` and erases ids
//! while it, or its base instance builder, is intrinsic. Its `Method`
//! offsets local method ids by `method_offset` (the base class's methods).

use super::base::{
    EMPTY_TOKEN, GET_TOKEN, SET_TOKEN, VAR_TOKEN, check_slot_index, default_ti, id_or_minus_one,
    set_final_override, slot_mut,
};
use super::{Builder, BuilderKind, InstanceB, Piece};
use crate::cx::Cx;
use crate::idx::{Atom, BuilderId, ObjId};
use crate::namespace::NsId;
use crate::object;
use crate::slot::call_seq::CALL_THIS_METHOD;
use crate::slot::dispatch_kind::{DISPATCH_FINAL, DISPATCH_VIRTUAL};
use crate::types::TypeId;
use crate::value::QName;

// java: InstanceBuilder.java:40 InstanceBuilder(QName)
pub fn new(classname: QName) -> Builder {
    let mut b = Builder::new(BuilderKind::Instance(InstanceB {
        has_ctor: false,
        calls_super_ctor: false,
        ctor_name: None,
        basebui: None,
        can_early_bind: true,
        interface_refs: Vec::new(),
    }));
    b.c.local_method_count = 0;
    b.c.classname = Some(classname);
    b
}

/// `is_intrinsic || basebui != null && basebui.is_intrinsic`.
// java: n/a — the condition repeated in every InstanceBuilder binding method
fn erases_ids(cx: &Cx, bui: BuilderId) -> bool {
    let b = &cx.sema.builders[bui];
    let basebui = b.as_instance().and_then(|i| i.basebui);
    b.c.is_intrinsic || basebui.is_some_and(|base| cx.sema.builders[base].c.is_intrinsic)
}

/// `"temp$" + classname + "$" + name`.
// java: n/a — the string concatenation in InstanceBuilder.ExplicitCall
fn temp_method_name(cx: &mut Cx, bui: BuilderId, name: Atom) -> Atom {
    let classname = cx.sema.builders[bui].c.classname.clone();
    let classname = super::qname_to_string(cx, classname.as_ref());
    super::concat(
        cx.atoms,
        &[
            Piece::Str("temp$"),
            Piece::Atom(classname),
            Piece::Str("$"),
            Piece::Atom(name),
        ],
    )
}

// java: InstanceBuilder.java:49 build(Context,ObjectValue)
pub fn build(cx: &mut Cx, bui: BuilderId, ob: ObjId) {
    let file = cx.get_id();
    let c = &mut cx.sema.builders[bui].c;
    c.object_value = Some(ob);
    c.context_id = Some(file);
    c.var_offset = 0;
    c.reg_offset = 1; // this, in iinit
}

// java: InstanceBuilder.java:101 ExplicitGet(Context,ObjectValue,String,Namespaces,TypeValue,boolean,boolean,int,int,int)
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
    let _ = var_id;
    let slot_id = object::add_method_slot(cx, ob, ty);
    check_slot_index(expected_id, slot_id);
    object::define_names(cx, ob, GET_TOKEN, name, nss, slot_id);
    let erase = erases_ids(cx, bui);
    let slot = slot_mut(cx, ob, slot_id);
    slot.attrs(CALL_THIS_METHOD, id_or_minus_one(method_id));
    set_final_override(slot, is_final, is_override);

    if erase {
        slot.set_method_id(-1); // erase the method_id
    }

    // do backend binding
    for &n in nss {
        super::name(cx, bui, GET_TOKEN, name, n);
    }
    slot_id
}

// java: InstanceBuilder.java:129 ExplicitSet(Context,ObjectValue,String,ObjectValue,TypeValue,boolean,boolean,int,int,int)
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
    let _ = var_id;
    let slot_id = object::add_method_slot(cx, ob, ty);
    check_slot_index(expected_id, slot_id);
    object::define_name(cx, ob, SET_TOKEN, name, ns, slot_id);
    let erase = erases_ids(cx, bui);
    let slot = slot_mut(cx, ob, slot_id);
    slot.attrs(CALL_THIS_METHOD, id_or_minus_one(method_id));
    set_final_override(slot, is_final, is_override);

    if erase {
        slot.set_method_id(-1); // erase the method_id
    }

    super::name(cx, bui, SET_TOKEN, name, ns);
    slot_id
}

// java: InstanceBuilder.java:158 ExplicitSet(Context,ObjectValue,String,Namespaces,TypeValue,boolean,boolean,int,int,int) + :153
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
    let _ = var_id;
    let slot_id = object::add_method_slot(cx, ob, ty);
    check_slot_index(expected_id, slot_id);
    object::define_names(cx, ob, SET_TOKEN, name, nss, slot_id);
    let erase = erases_ids(cx, bui);
    let slot = slot_mut(cx, ob, slot_id);
    slot.attrs(CALL_THIS_METHOD, id_or_minus_one(method_id));
    set_final_override(slot, is_final, is_override);

    if erase {
        slot.set_method_id(-1); // erase the method_id
    }

    // do backend binding
    for &n in nss {
        super::name(cx, bui, SET_TOKEN, name, n);
    }
    slot_id
}

// java: InstanceBuilder.java:191 ExplicitVar(Context,ObjectValue,String,ObjectValue,TypeValue,int,int,int) + :186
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
    let erase = erases_ids(cx, bui);
    let slot = slot_mut(cx, ob, slot_id);
    slot.attrs(CALL_THIS_METHOD, id_or_minus_one(method_id));

    if erase {
        slot.set_var_index(-1); // erase the var_index
    }

    super::name(cx, bui, VAR_TOKEN, name, ns);
    slot_id
}

// java: InstanceBuilder.java:216 ExplicitVar(Context,ObjectValue,String,Namespaces,TypeValue,int,int,int) + :211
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
    let erase = erases_ids(cx, bui);
    let slot = slot_mut(cx, ob, slot_id);
    slot.attrs(CALL_THIS_METHOD, id_or_minus_one(method_id));

    if erase {
        slot.set_var_index(-1); // erase the var_index
    }

    // do backend binding
    for &n in nss {
        super::name(cx, bui, VAR_TOKEN, name, n);
    }
    slot_id
}

// java: InstanceBuilder.java:318 ImplicitCall(Context,ObjectValue,int,TypeValue,int,int,int)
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
    // Do the frontend binding
    super::base::implicit_call(cx, bui, ob, slot_id, ty, call_seq, method_id, expected_id);
}

/// Unlike the `Namespaces` form, the implicit slot keeps its getter flag.
// java: InstanceBuilder.java:282 ExplicitCall(Context,ObjectValue,String,ObjectValue,TypeValue,boolean,boolean,int,int,int)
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
    // Do the frontend binding
    let function_type = cx.function_type();
    let slot_id = super::base::explicit_get_single_ns(
        cx,
        bui,
        ob,
        name,
        ns,
        Some(function_type),
        is_final,
        is_override,
        expected_id,
        method_id,
        var_id,
    );
    slot_mut(cx, ob, slot_id).set_getter(false);
    let implied_id = object::add_slot_implicit(cx, ob, slot_id, EMPTY_TOKEN, ty); // ISSUE: clean up

    slot_mut(cx, ob, implied_id).dispatch_kind = if is_final {
        DISPATCH_FINAL
    } else {
        DISPATCH_VIRTUAL
    };

    let method_name = temp_method_name(cx, bui, name);
    let erase = erases_ids(cx, bui);
    let slot = slot_mut(cx, ob, implied_id);
    slot.attrs(CALL_THIS_METHOD, id_or_minus_one(method_id));
    set_final_override(slot, is_final, is_override);
    slot.set_method_name(method_name);

    if erase {
        slot.set_method_id(-1); // erase the method_id
    }

    // Do the backend binding
    super::name(cx, bui, EMPTY_TOKEN, name, ns);
    slot_id
}

// java: InstanceBuilder.java:242 ExplicitCall(Context,ObjectValue,String,Namespaces,TypeValue,boolean,boolean,int,int,int)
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
    // Do the frontend binding
    let function_type = cx.function_type();
    let slot_id = super::base::explicit_get(
        cx,
        bui,
        ob,
        name,
        nss,
        Some(function_type),
        is_final,
        is_override,
        expected_id,
        method_id,
        var_id,
    );
    slot_mut(cx, ob, slot_id).set_getter(false);
    let implied_id = object::add_slot_implicit(cx, ob, slot_id, EMPTY_TOKEN, ty); // ISSUE: clean up

    slot_mut(cx, ob, implied_id).dispatch_kind = if is_final {
        DISPATCH_FINAL
    } else {
        DISPATCH_VIRTUAL
    };

    let method_name = temp_method_name(cx, bui, name);
    let erase = erases_ids(cx, bui);
    let slot = slot_mut(cx, ob, implied_id);
    slot.attrs(CALL_THIS_METHOD, id_or_minus_one(method_id));
    set_final_override(slot, is_final, is_override);
    slot.set_method_name(method_name);
    slot.set_getter(false);

    if erase {
        slot.set_method_id(-1); // erase the method_id
    }

    // Do the backend binding
    for &n in nss {
        super::name(cx, bui, EMPTY_TOKEN, name, n);
    }
    slot_id
}

/// QUIRK: an intrinsic instance builder returns var index `0`, not `-1`.
// java: InstanceBuilder.java:57 Variable(Context,ObjectValue)
pub fn variable(cx: &mut Cx, bui: BuilderId, ob: ObjId) -> Option<i32> {
    // If building an intrinsic instance or inheriting from one, then do
    // nothing here.
    if cx.sema.builders[bui].c.is_intrinsic {
        return Some(0);
    }

    // front-end
    super::base::variable(cx, bui, ob)
}

/// Allocate a method id: the local id (shared with a same-named base
/// method, see `GetMethodId`) offset by `method_offset`; tracks the highest
/// local id in `method_count`.
// java: InstanceBuilder.java:84 Method(Context,ObjectValue,String,Namespaces,boolean)
pub fn method(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    name: Atom,
    nss: &[NsId],
    is_intrinsic: bool,
) -> Option<i32> {
    let _ = ob;
    if cx.sema.builders[bui].c.is_intrinsic || is_intrinsic {
        return None;
    }

    let method_id = super::get_method_id(cx, bui, name, nss);

    let c = &mut cx.sema.builders[bui].c;
    if method_id > c.method_count {
        c.method_count = method_id;
    }
    Some(c.method_offset + method_id)
}
