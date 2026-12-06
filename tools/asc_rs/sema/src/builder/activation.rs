// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ActivationBuilder.java
//!
//! `ActivationBuilder`: function activations (methods become variables).
//! Owner of the bodies: WP D2.

use super::{Builder, BuilderKind};
use crate::cx::Cx;
use crate::idx::{Atom, BuilderId, ObjId};
use crate::namespace::NsId;
use crate::types::TypeId;

// java: ActivationBuilder.java:30 ActivationBuilder()
pub fn new() -> Builder {
    Builder::new(BuilderKind::Activation)
}

// java: ActivationBuilder.java:34 build(Context,ObjectValue)
pub fn build(cx: &mut Cx, bui: BuilderId, ob: ObjId) {
    let _ = (cx, bui, ob);
    asc_abc::unported_panic!("ActivationBuilder.java:34 build(Context,ObjectValue)")
}

// java: ActivationBuilder.java:53 ExplicitCall(Context,ObjectValue,String,Namespaces,TypeValue,boolean,boolean,int,int,int)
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
        "ActivationBuilder.java:53 ExplicitCall(Context,ObjectValue,String,Namespaces,TypeValue,boolean,boolean,int,int,int)"
    )
}

// java: ActivationBuilder.java:42 Method(Context,ObjectValue,String,Namespaces,boolean)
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
        "ActivationBuilder.java:42 Method(Context,ObjectValue,String,Namespaces,boolean)"
    )
}
