// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ActivationBuilder.java
//!
//! `ActivationBuilder`: function activations (nested functions become variables).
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
    let file = cx.get_id();
    let c = &mut cx.sema.builders[bui].c;
    c.object_value = Some(ob);
    c.context_id = Some(file);
    c.var_offset = 0;
    c.reg_offset = 1; // this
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
    let _ = (is_final, is_override);
    // Do the frontend binding
    let mut var_id = var_id;
    // this is secret code for: it is a real method (not intrinsic) that
    // doesn't have an implementation yet
    if super::base::id_or_minus_one(method_id) >= 0 || super::base::id_or_minus_one(var_id) < 0 {
        // allocate a new var
        var_id = super::variable(cx, bui, ob);
    }
    // otherwise, reuse the one passed in

    let function_type = if cx.use_static_semantics() {
        Some(cx.function_type())
    } else {
        ty
    };
    super::base::explicit_var(
        cx,
        bui,
        ob,
        name,
        nss,
        function_type,
        expected_id,
        None,
        var_id,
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
    let _ = ob;
    // If building an intrinsic instance, then do nothing here
    if cx.sema.builders[bui].c.is_intrinsic || is_intrinsic {
        return None;
    }
    Some(super::get_method_id(cx, bui, name, nss))
}
