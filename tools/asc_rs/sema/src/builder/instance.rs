// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of InstanceBuilder.java
//!
//! `InstanceBuilder`: instance traits (prototype objects).
//! Owner of the bodies: WP D2.

use super::{Builder, BuilderKind, InstanceB};
use crate::cx::Cx;
use crate::idx::{Atom, BuilderId, ObjId};
use crate::namespace::NsId;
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

// java: InstanceBuilder.java:49 build(Context,ObjectValue)
pub fn build(cx: &mut Cx, bui: BuilderId, ob: ObjId) {
    let _ = (cx, bui, ob);
    asc_abc::unported_panic!("InstanceBuilder.java:49 build(Context,ObjectValue)")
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
        "InstanceBuilder.java:101 ExplicitGet(Context,ObjectValue,String,Namespaces,TypeValue,boolean,boolean,int,int,int)"
    )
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
        "InstanceBuilder.java:129 ExplicitSet(Context,ObjectValue,String,ObjectValue,TypeValue,boolean,boolean,int,int,int)"
    )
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
        "InstanceBuilder.java:158 ExplicitSet(Context,ObjectValue,String,Namespaces,TypeValue,boolean,boolean,int,int,int)"
    )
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
    let _ = (cx, bui, ob, name, ns, ty, expected_id, method_id, var_id);
    asc_abc::unported_panic!(
        "InstanceBuilder.java:191 ExplicitVar(Context,ObjectValue,String,ObjectValue,TypeValue,int,int,int)"
    )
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
    let _ = (cx, bui, ob, name, nss, ty, expected_id, method_id, var_id);
    asc_abc::unported_panic!(
        "InstanceBuilder.java:216 ExplicitVar(Context,ObjectValue,String,Namespaces,TypeValue,int,int,int)"
    )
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
    let _ = (cx, bui, ob, slot_id, ty, call_seq, method_id, expected_id);
    asc_abc::unported_panic!(
        "InstanceBuilder.java:318 ImplicitCall(Context,ObjectValue,int,TypeValue,int,int,int)"
    )
}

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
        "InstanceBuilder.java:282 ExplicitCall(Context,ObjectValue,String,ObjectValue,TypeValue,boolean,boolean,int,int,int)"
    )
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
        "InstanceBuilder.java:242 ExplicitCall(Context,ObjectValue,String,Namespaces,TypeValue,boolean,boolean,int,int,int)"
    )
}

// java: InstanceBuilder.java:57 Variable(Context,ObjectValue)
pub fn variable(cx: &mut Cx, bui: BuilderId, ob: ObjId) -> Option<i32> {
    let _ = (cx, bui, ob);
    asc_abc::unported_panic!("InstanceBuilder.java:57 Variable(Context,ObjectValue)")
}

// java: InstanceBuilder.java:84 Method(Context,ObjectValue,String,Namespaces,boolean)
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
        "InstanceBuilder.java:84 Method(Context,ObjectValue,String,Namespaces,boolean)"
    )
}
