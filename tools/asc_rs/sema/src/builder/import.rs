// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ImportBuilder.java
//!
//! `ImportBuilder`: imported definitions get a base node `memberExpression(null, getExpression(identifier(classname)))`; `Name` is a no-op.
//! Owner of the bodies: WP D2.

use super::{Builder, BuilderKind};
use crate::cx::Cx;
use crate::idx::{Atom, BuilderId, ObjId};
use crate::namespace::NsId;
use crate::types::TypeId;
use crate::value::QName;

// java: ImportBuilder.java:30 ImportBuilder(QName)
pub fn new(name: QName) -> Builder {
    let mut b = Builder::new(BuilderKind::Import);
    b.c.classname = Some(name);
    b
}

// java: ImportBuilder.java:35 build(Context,ObjectValue)
pub fn build(cx: &mut Cx, bui: BuilderId, ob: ObjId) {
    let _ = (cx, bui, ob);
    asc_abc::unported_panic!("ImportBuilder.java:35 build(Context,ObjectValue)")
}

// java: ImportBuilder.java:96 ExplicitGet(Context,ObjectValue,String,Namespaces,TypeValue,boolean,boolean,int,int,int) + :91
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
        "ImportBuilder.java:96 ExplicitGet(Context,ObjectValue,String,Namespaces,TypeValue,boolean,boolean,int,int,int)"
    )
}

// java: ImportBuilder.java:111 ExplicitSet(Context,ObjectValue,String,Namespaces,TypeValue,boolean,boolean,int,int,int) + :105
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
        "ImportBuilder.java:111 ExplicitSet(Context,ObjectValue,String,Namespaces,TypeValue,boolean,boolean,int,int,int)"
    )
}

// java: ImportBuilder.java:81 ExplicitVar(Context,ObjectValue,String,Namespaces,TypeValue,int,int,int) + :76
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
        "ImportBuilder.java:81 ExplicitVar(Context,ObjectValue,String,Namespaces,TypeValue,int,int,int)"
    )
}

// java: ImportBuilder.java:126 ExplicitCall(Context,ObjectValue,String,Namespaces,TypeValue,boolean,boolean,int,int,int) + :120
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
        "ImportBuilder.java:126 ExplicitCall(Context,ObjectValue,String,Namespaces,TypeValue,boolean,boolean,int,int,int)"
    )
}

// java: ImportBuilder.java:46 Variable(Context,ObjectValue)
pub fn variable(cx: &mut Cx, bui: BuilderId, ob: ObjId) -> Option<i32> {
    let _ = (cx, bui, ob);
    asc_abc::unported_panic!("ImportBuilder.java:46 Variable(Context,ObjectValue)")
}

// java: ImportBuilder.java:65 Method(Context,ObjectValue,String,Namespaces,boolean)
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
        "ImportBuilder.java:65 Method(Context,ObjectValue,String,Namespaces,boolean)"
    )
}

// java: ImportBuilder.java:138 Name(Context,int,String,ObjectValue)
pub fn name(cx: &mut Cx, bui: BuilderId, kind: i32, name: Atom, qualifier: NsId) {
    let _ = (cx, bui, kind, name, qualifier);
    asc_abc::unported_panic!("ImportBuilder.java:138 Name(Context,int,String,ObjectValue)")
}
