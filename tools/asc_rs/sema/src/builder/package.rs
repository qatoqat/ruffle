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
use crate::object;
use crate::slot::call_seq::CALL_THIS_METHOD;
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

/// Also runs a fresh `GlobalBuilder` over `ob` (which defines `_cv` and links
/// the global prototype).
// java: PackageBuilder.java:39 build(Context,ObjectValue)
pub fn build(cx: &mut Cx, bui: BuilderId, ob: ObjId) {
    let file = cx.get_id();
    let c = &mut cx.sema.builders[bui].c;
    c.object_value = Some(ob);
    c.context_id = Some(file);
    c.var_offset = 0;
    c.reg_offset = 1; // this, in init

    let globbui = cx.sema.new_builder(super::global::new());
    super::build(cx, globbui, ob);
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
    // Do the frontend binding
    let function_type = if cx.use_static_semantics() {
        Some(cx.function_type())
    } else {
        ty
    };
    let slot_id = super::base::explicit_get(
        cx,
        bui,
        ob,
        name,
        nss,
        function_type,
        true,  // is_final
        false, // is_override
        expected_id,
        None,
        var_id,
    );
    super::base::slot_mut(cx, ob, slot_id).set_getter(false);
    let implied_id = object::add_slot_implicit(cx, ob, slot_id, super::base::EMPTY_TOKEN, ty); // ISSUE: clean up

    let method_name = method_name(cx, bui, name);
    let slot = super::base::slot_mut(cx, ob, implied_id);
    slot.attrs(CALL_THIS_METHOD, super::base::id_or_minus_one(method_id));
    super::base::set_final_override(slot, is_final, is_override);
    slot.set_method_name(method_name);
    slot.set_getter(false);
    // this isn't right

    // do backend binding
    if super::base::id_or_minus_one(method_id) >= 0 {
        for &n in nss {
            super::name(cx, bui, super::base::EMPTY_TOKEN, name, n);
        }
    }
    slot_id
}

/// `classname + "$" + name` (Java prints a `null` classname as `null`).
// java: n/a — the string concatenation in PackageBuilder/ClassBuilder.ExplicitCall
pub(crate) fn method_name(cx: &mut Cx, bui: BuilderId, name: Atom) -> Atom {
    use super::Piece;
    let classname = cx.sema.builders[bui].c.classname.clone();
    let prefix = super::qname_to_string(cx, classname.as_ref());
    super::concat(
        cx.atoms,
        &[Piece::Atom(prefix), Piece::Str("$"), Piece::Atom(name)],
    )
}

// java: PackageBuilder.java:50 Variable(Context,ObjectValue)
pub fn variable(cx: &mut Cx, bui: BuilderId, ob: ObjId) -> Option<i32> {
    // If building an intrinsic instance, then do nothing here.
    if cx.sema.builders[bui].c.is_intrinsic {
        return None;
    }

    // front-end
    super::base::variable(cx, bui, ob)
}
