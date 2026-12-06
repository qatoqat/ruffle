// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ClassBuilder.java
//!
//! `ClassBuilder`: class (static) objects.
//! Owner of the bodies: WP D2.
//!
//! Unlike `Builder`, the class builder records every name with `Name` (the
//! Java `if (method_id >= 0)` guards are commented out), and it erases the
//! method id / var index of everything it binds while it, or its base class
//! builder, is intrinsic.

use super::base::{
    EMPTY_TOKEN, GET_TOKEN, SET_TOKEN, VAR_TOKEN, check_slot_index, default_ti, id_or_minus_one,
    set_final_override, slot_mut,
};
use super::{Builder, BuilderKind, ClassB, Piece};
use crate::cx::Cx;
use crate::idx::{Atom, BuilderId, ObjId};
use crate::namespace::NsId;
use crate::object;
use crate::slot::call_seq::CALL_THIS_METHOD;
use crate::types::TypeId;
use crate::value::QName;

// java: ClassBuilder.java:64 ClassBuilder(QName,ObjectValue,ObjectValue)
pub fn new(
    classname: QName,
    protected_namespace: Option<NsId>,
    static_protected_namespace: Option<NsId>,
) -> Builder {
    let mut b = Builder::new(BuilderKind::Class(ClassB {
        basebui: None,
        is_interface: false,
        protected_namespace,
        static_protected_namespace,
    }));
    b.c.classname = Some(classname);
    b
}

/// `is_intrinsic || basebui != null && basebui.is_intrinsic`.
// java: n/a — the condition repeated in every ClassBuilder binding method
fn erases_ids(cx: &Cx, bui: BuilderId) -> bool {
    let b = &cx.sema.builders[bui];
    let basebui = b.as_class().and_then(|c| c.basebui);
    b.c.is_intrinsic || basebui.is_some_and(|base| cx.sema.builders[base].c.is_intrinsic)
}

/// Every class object except `Class` itself gets the `prototype` getter and
/// uses up the first two disp ids (`prototype$get`/`prototype$set`).
// java: ClassBuilder.java:73 build(Context,ObjectValue)
pub fn build(cx: &mut Cx, bui: BuilderId, ob: ObjId) {
    {
        let file = cx.get_id();
        let c = &mut cx.sema.builders[bui].c;
        c.object_value = Some(ob);
        c.context_id = Some(file);
    }
    let classname = cx.sema.builders[bui].c.classname.clone();
    let classname = super::qname_to_string(cx, classname.as_ref());
    if cx.atoms.str(classname) == "Class" {
        return;
    }

    let c = &mut cx.sema.builders[bui].c;
    c.var_offset = 0;
    c.reg_offset = 1; // this, in cinit

    // private : Attribute
    let nss = [cx.public_namespace()];

    // use up the first two disp_id's because Class has two instance methods
    // (get/set prototype)
    let prototype_get = cx.atoms.intern("prototype$get");
    let meth_id = super::method(cx, bui, ob, prototype_get, &nss, false);
    let prototype = cx.atoms.intern("prototype");
    super::explicit_get(
        cx, bui, ob, prototype, &nss, None, true, false, None, meth_id, None,
    );
    let prototype_set = cx.atoms.intern("prototype$set");
    super::method(cx, bui, ob, prototype_set, &nss, false);
}

// java: ClassBuilder.java:139 ExplicitGet(Context,ObjectValue,String,Namespaces,TypeValue,boolean,boolean,int,int,int) + :134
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

// java: ClassBuilder.java:172 ExplicitSet(Context,ObjectValue,String,ObjectValue,TypeValue,boolean,boolean,int,int,int) + :167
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

// java: ClassBuilder.java:200 ExplicitSet(Context,ObjectValue,String,Namespaces,TypeValue,boolean,boolean,int,int,int) + :195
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

/// QUIRK: defines only the `GET` name (the `Namespaces` form defines both).
// java: ClassBuilder.java:233 ExplicitVar(Context,ObjectValue,String,ObjectValue,TypeValue,int,int,int) + :228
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
    let erase = erases_ids(cx, bui);
    let slot = slot_mut(cx, ob, slot_id);
    slot.attrs(CALL_THIS_METHOD, id_or_minus_one(method_id));

    if erase {
        slot.set_var_index(-1); // erase the var_index
    }

    super::name(cx, bui, VAR_TOKEN, name, ns);
    slot_id
}

// java: ClassBuilder.java:259 ExplicitVar(Context,ObjectValue,String,Namespaces,TypeValue,int,int,int) + :254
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

// java: ClassBuilder.java:127 ImplicitCall(Context,ObjectValue,int,TypeValue,int,int,int)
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

/// A final `Function`-typed getter plus the implicit call slot that carries
/// the method (named `classname$name`).
// java: ClassBuilder.java:287 ExplicitCall(Context,ObjectValue,String,Namespaces,TypeValue,boolean,boolean,int,int,int)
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
        true,
        false,
        expected_id,
        method_id,
        var_id,
    );
    slot_mut(cx, ob, slot_id).set_getter(false);
    let implied_id = object::add_slot_implicit(cx, ob, slot_id, EMPTY_TOKEN, ty); // ISSUE: clean up

    let classname = cx.sema.builders[bui].c.classname.clone();
    let prefix = super::qname_to_string(cx, classname.as_ref());
    let method_name = super::concat(
        cx.atoms,
        &[Piece::Atom(prefix), Piece::Str("$"), Piece::Atom(name)],
    );
    let erase = erases_ids(cx, bui);
    let slot = slot_mut(cx, ob, implied_id);
    slot.attrs(CALL_THIS_METHOD, id_or_minus_one(method_id));
    set_final_override(slot, is_final, is_override);
    slot.set_method_name(method_name);
    slot.set_getter(false);
    // this isn't right

    if erase {
        slot.set_method_id(-1); // erase the method_id
    }

    // Do the backend binding
    for &n in nss {
        super::name(cx, bui, EMPTY_TOKEN, name, n);
    }
    slot_id
}

// java: ClassBuilder.java:97 Variable(Context,ObjectValue)
pub fn variable(cx: &mut Cx, bui: BuilderId, ob: ObjId) -> Option<i32> {
    // If building an intrinsic instance, then do nothing here.
    if cx.sema.builders[bui].c.is_intrinsic {
        return None;
    }

    // front-end
    super::base::variable(cx, bui, ob)
}

/// A local method id (`GetMethodId`), not an emitter disp id.
// java: ClassBuilder.java:118 Method(Context,ObjectValue,String,Namespaces,boolean)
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
    Some(super::get_method_id(cx, bui, name, nss))
}

#[cfg(test)]
mod tests {
    use crate::builder;
    use crate::idx::Atom;
    use crate::object;
    use crate::runtime::TYPE_OBJECT;
    use crate::session::{Options, Session};
    use crate::types;
    use crate::value::QName;
    use std::path::PathBuf;

    #[test]
    fn class_methods_share_local_ids_and_get_class_prefixed_names() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("A.as"));
        let mut cx = sess.cx(f);
        let public = cx.public_namespace();
        let nss = [public];
        let a = cx.atoms.intern("A");
        let qname = QName::new(Some(public), a);
        let cb = cx.sema.new_builder(super::new(qname.clone(), None, None));
        let next = cx.sema.statics.next_slot_id;
        let ty = types::new_type_value(&mut cx, cb, qname, TYPE_OBJECT);
        let ob = ty.obj();
        // build(): `prototype` getter with disp id 1, `prototype$set` uses 2.
        assert_eq!(cx.sema.builders[cb].c.local_method_count, 2);
        let prototype = cx.atoms.intern("prototype");
        let pslot = object::get_slot_index(
            &mut cx,
            ob,
            super::super::base::GET_TOKEN,
            prototype,
            Some(public),
        );
        assert_eq!(pslot, next);
        let s = object::get_slot(&mut cx, ob, pslot).expect("prototype");
        assert_eq!(cx.sema.slots[s].get_method_id(), 1);

        let m = cx.atoms.intern("m");
        let id = builder::method(&mut cx, cb, ob, m, &nss, false);
        assert_eq!(id, Some(3));
        let fun = cx.function_type();
        let slot_id = builder::explicit_call(
            &mut cx,
            cb,
            ob,
            m,
            &nss,
            Some(fun),
            false,
            false,
            None,
            id,
            None,
        );
        // The getter carries the method id, so GetMethodId finds it again.
        assert_eq!(builder::get_method_id(&mut cx, cb, m, &nss), 3);
        assert_eq!(cx.sema.builders[cb].c.local_method_count, 3);
        // The implied call slot is named `A$m` and is not a getter.
        let s = object::get_slot(&mut cx, ob, slot_id).expect("getter");
        let implied = cx.sema.slots[s].implies(super::super::base::EMPTY_TOKEN);
        assert_eq!(implied, slot_id + 1);
        let s = object::get_slot(&mut cx, ob, implied).expect("implied");
        let s = &cx.sema.slots[s];
        assert_eq!(cx.atoms.str(s.get_method_name()), "A$m");
        assert!(!s.is_getter());
        assert_eq!(s.get_method_id(), 3);
        // Intrinsic methods get no id.
        assert_eq!(builder::method(&mut cx, cb, ob, m, &nss, true), None);
        let _ = Atom::EMPTY;
    }

    #[test]
    fn intrinsic_base_erases_method_ids() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("B.as"));
        let mut cx = sess.cx(f);
        let public = cx.public_namespace();
        let b = cx.atoms.intern("B");
        let base = cx
            .sema
            .new_builder(super::new(QName::new(Some(public), b), None, None));
        cx.sema.builders[base].c.is_intrinsic = true;
        let qname = QName::new(Some(public), cx.atoms.intern("C"));
        let cb = cx.sema.new_builder(super::new(qname.clone(), None, None));
        let ty = types::new_type_value(&mut cx, cb, qname, TYPE_OBJECT);
        cx.sema.builders[cb]
            .as_class_mut()
            .expect("class builder")
            .basebui = Some(base);
        let g = cx.atoms.intern("g");
        let id = builder::explicit_get(
            &mut cx,
            cb,
            ty.obj(),
            g,
            &[public],
            None,
            true,
            false,
            None,
            Some(9),
            None,
        );
        let s = object::get_slot(&mut cx, ty.obj(), id).expect("getter");
        assert_eq!(cx.sema.slots[s].get_method_id(), -1);
    }

    #[test]
    fn instance_method_ids_are_offset() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("D.as"));
        let mut cx = sess.cx(f);
        let public = cx.public_namespace();
        let qname = QName::new(Some(public), cx.atoms.intern("D"));
        let ib = cx.sema.new_builder(builder::instance::new(qname));
        let ob = object::new_built(&mut cx, ib, None);
        cx.sema.builders[ib].c.method_offset = 5;
        let m = cx.atoms.intern("m");
        let n = cx.atoms.intern("n");
        assert_eq!(
            builder::method(&mut cx, ib, ob, m, &[public], false),
            Some(6)
        );
        assert_eq!(
            builder::method(&mut cx, ib, ob, n, &[public], false),
            Some(7)
        );
        assert_eq!(cx.sema.builders[ib].c.method_count, 2);
        // An intrinsic instance builder hands out var index 0.
        cx.sema.builders[ib].c.is_intrinsic = true;
        assert_eq!(builder::variable(&mut cx, ib, ob), Some(0));
        assert_eq!(builder::method(&mut cx, ib, ob, m, &[public], false), None);
    }
}
