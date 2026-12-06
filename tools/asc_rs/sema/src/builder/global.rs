// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of GlobalBuilder.java
//!
//! `GlobalBuilder extends PackageBuilder`: the global object; `build` forces the builtin types in Java order and defines the global attribute names.
//! Owner of the bodies: WP D2.

use super::{Builder, BuilderKind, GlobalB};
use crate::cx::Cx;
use crate::idx::{Atom, BuilderId, ObjId};
use crate::namespace::NsId;
use crate::types::TypeId;

/// `new GlobalBuilder()` (`is_in_package = false`).
// java: GlobalBuilder.java:38 GlobalBuilder()
pub fn new() -> Builder {
    Builder::new(BuilderKind::Global(GlobalB {
        is_in_package: false,
    }))
}

/// The private `initGlobalObject` helper of `build`.
// java: GlobalBuilder.java:91 initGlobalObject(Context,ObjectValue)
pub fn init_global_object(cx: &mut Cx, bui: BuilderId, ob: ObjId) {
    let _ = (cx, bui, ob);
    asc_abc::unported_panic!("GlobalBuilder.java:91 initGlobalObject(Context,ObjectValue)")
}

// Not ported: `Method(Context,ObjectValue,String,Namespaces)` (GlobalBuilder.java:291)
// is an *overload* of `Builder.Method` (no `is_intrinsic`), not an override,
// and nothing calls it. `useStaticBuiltins` is the constant `true`.

// java: GlobalBuilder.java:43 build(Context,ObjectValue)
pub fn build(cx: &mut Cx, bui: BuilderId, ob: ObjId) {
    let _ = (cx, bui, ob);
    asc_abc::unported_panic!("GlobalBuilder.java:43 build(Context,ObjectValue)")
}

// java: GlobalBuilder.java:303 ExplicitCall(Context,ObjectValue,String,Namespaces,TypeValue,boolean,boolean,int,int,int)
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
        "GlobalBuilder.java:303 ExplicitCall(Context,ObjectValue,String,Namespaces,TypeValue,boolean,boolean,int,int,int)"
    )
}
