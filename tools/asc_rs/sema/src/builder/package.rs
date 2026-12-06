// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of PackageBuilder.java
//!
//! `PackageBuilder`: package objects (`build` also runs a temporary `GlobalBuilder` on the object).
//! Owner of the bodies: WP D2.

use super::{Builder, BuilderKind};
use crate::cx::Cx;
use crate::idx::{Atom, BuilderId, ObjId};
use crate::namespace::NsId;
use crate::types::TypeId;
use crate::value::QName;

/// `new PackageBuilder()` / `new PackageBuilder(QName name)`.
// java: PackageBuilder.java:34 PackageBuilder(QName) + :30
pub fn new(name: Option<QName>) -> Builder {
    let mut b = Builder::new(BuilderKind::Package);
    b.c.classname = name;
    b
}

// Not ported: `Method(Context,ObjectValue,String,Namespaces)` (PackageBuilder.java:69)
// is an *overload* of `Builder.Method` (no `is_intrinsic`), not an override,
// and nothing calls it.

// java: PackageBuilder.java:39 build(Context,ObjectValue)
pub fn build(cx: &mut Cx, bui: BuilderId, ob: ObjId) {
    let _ = (cx, bui, ob);
    asc_abc::unported_panic!("PackageBuilder.java:39 build(Context,ObjectValue)")
}

// java: PackageBuilder.java:79 ExplicitCall(Context,ObjectValue,String,Namespaces,TypeValue,boolean,boolean,int,int,int) + :74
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
        "PackageBuilder.java:79 ExplicitCall(Context,ObjectValue,String,Namespaces,TypeValue,boolean,boolean,int,int,int)"
    )
}

// java: PackageBuilder.java:50 Variable(Context,ObjectValue)
pub fn variable(cx: &mut Cx, bui: BuilderId, ob: ObjId) -> Option<i32> {
    let _ = (cx, bui, ob);
    asc_abc::unported_panic!("PackageBuilder.java:50 Variable(Context,ObjectValue)")
}
