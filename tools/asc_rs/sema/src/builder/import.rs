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
use crate::diag::ErrorCode;
use crate::idx::{Atom, BuilderId, NodeId, ObjId, RefId};
use crate::namespace::NsId;
use crate::types::TypeId;
use crate::value::QName;
use asc_syntax::ast::factory::{FactoryEnv, FactoryHost, Nf};

// java: ImportBuilder.java:30 ImportBuilder(QName)
pub fn new(name: QName) -> Builder {
    let mut b = Builder::new(BuilderKind::Import);
    b.c.classname = Some(name);
    b
}

/// The factory callbacks for [`base_node`]: `identifier`, `getExpression`
/// and `memberExpression` never report errors or create references.
struct NoCallbacks;

impl FactoryHost for NoCallbacks {
    // java: n/a — never reached from the ImportBuilder factory calls
    fn error(&mut self, _pos: i32, _code: ErrorCode) {
        panic!("asc: ImportBuilder's factory calls do not report errors");
    }

    // java: n/a — never reached from the ImportBuilder factory calls
    fn parser_error(&mut self, _code: ErrorCode) {
        panic!("asc: ImportBuilder's factory calls do not report errors");
    }

    // java: n/a — never reached from the ImportBuilder factory calls
    fn as3_reference(&mut self, _name: Atom) -> RefId {
        panic!("asc: ImportBuilder's factory calls do not create references");
    }
}

/// `nf.memberExpression(null, nf.getExpression(nf.identifier(classname.toString(), pos)))`
/// on `cx.getNodeFactory()` (which also makes the current file the
/// factory's context).
///
/// The factory runs on a view built here; the builtin types it reads exist
/// by then (the global object's `GlobalBuilder` forced them).
// java: n/a — the base node expression repeated in ImportBuilder
fn base_node(cx: &mut Cx, bui: BuilderId, pos: i32) -> NodeId {
    let classname = cx.sema.builders[bui].c.classname.clone();
    let classname = super::qname_to_string(cx, classname.as_ref());

    let no_type = cx
        .sema
        .b
        .no_type
        .expect("asc: ImportBuilder used before noType() exists");
    let int_type = cx
        .sema
        .b
        .int_type
        .expect("asc: ImportBuilder used before intType() exists");
    let env = FactoryEnv {
        no_type: no_type.obj(),
        no_type_ti: crate::types::get_default_type_info(cx.sema, no_type),
        int_type: int_type.obj(),
        script_assist_parsing: cx.fs().script_assist_parsing,
        es4_numerics: cx.sema.statics.es4_numerics,
    };
    cx.ast.nf.set_context(cx.file);
    let mut host = NoCallbacks;
    let mut nf = Nf {
        ast: cx.ast,
        atoms: cx.atoms,
        env: &env,
        host: &mut host,
    };
    let ident = nf.identifier(classname, pos);
    let get = nf.get_expression_from_ident(ident, -1);
    nf.member_expression(None, get, -1)
}

/// Builds the object like a package (`var_offset 0`, `reg_offset 1`) and
/// runs a fresh `GlobalBuilder` over it.
// java: ImportBuilder.java:35 build(Context,ObjectValue)
pub fn build(cx: &mut Cx, bui: BuilderId, ob: ObjId) {
    let file = cx.get_id();
    let c = &mut cx.sema.builders[bui].c;
    c.object_value = Some(ob);
    c.context_id = Some(file);
    c.var_offset = 0;
    c.reg_offset = 1; // this, in $init

    let globbui = cx.sema.new_builder(super::global::new());
    super::build(cx, globbui, ob);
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
    let _ = (expected_id, method_id, var_id);
    let slot_id = super::base::explicit_get(
        cx,
        bui,
        ob,
        name,
        nss,
        ty,
        is_final,
        is_override,
        None,
        None,
        None,
    );
    let s = crate::object::get_slot(cx, ob, slot_id).expect("asc: builder slot id has no slot");
    let node = base_node(cx, bui, -1);
    cx.sema.slots[s].aux_mut().base_node = Some(node);
    slot_id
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
    let _ = (expected_id, method_id, var_id);
    let slot_id = super::base::explicit_set(
        cx,
        bui,
        ob,
        name,
        nss,
        ty,
        is_final,
        is_override,
        None,
        None,
        None,
    );
    let s = crate::object::get_slot(cx, ob, slot_id).expect("asc: builder slot id has no slot");
    let node = base_node(cx, bui, -1);
    cx.sema.slots[s].aux_mut().base_node = Some(node);
    slot_id
}

/// QUIRK: the type is added to the slot's `types` twice (once by
/// `Builder.ExplicitVar`, once here); the identifier's position is `0`, not
/// `-1` as in the other forms.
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
    let _ = (method_id, var_id);
    let slot_id = super::base::explicit_var(cx, bui, ob, name, nss, ty, expected_id, None, None);
    let s = crate::object::get_slot(cx, ob, slot_id).expect("asc: builder slot id has no slot");
    let ti = super::base::default_ti(cx, ty);
    cx.sema.slots[s].add_type(ti);
    let node = base_node(cx, bui, 0);
    cx.sema.slots[s].aux_mut().base_node = Some(node);
    slot_id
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
    let _ = (expected_id, method_id, var_id);
    let function_type = if cx.use_static_semantics() {
        Some(cx.function_type())
    } else {
        ty
    };
    let slot_id = super::base::explicit_call(
        cx,
        bui,
        ob,
        name,
        nss,
        function_type,
        is_final,
        is_override,
        None,
        None,
        None,
    );
    let s = crate::object::get_slot(cx, ob, slot_id).expect("asc: builder slot id has no slot");
    if cx.use_static_semantics() {
        cx.sema.slots[s]
            .flags
            .set(crate::slot::SlotFlags::CONST, true);
    }
    let node = base_node(cx, bui, -1);
    cx.sema.slots[s].aux_mut().base_node = Some(node);
    slot_id
}

// java: ImportBuilder.java:46 Variable(Context,ObjectValue)
pub fn variable(cx: &mut Cx, bui: BuilderId, ob: ObjId) -> Option<i32> {
    // If building an intrinsic instance, then do nothing here.
    if cx.sema.builders[bui].c.is_intrinsic {
        return None;
    }

    // front-end
    super::base::variable(cx, bui, ob)
}

/// Always `0` (or `None` when intrinsic): imported methods have no disp id
/// here. The Java parameter is named `is_final` and is unused.
// java: ImportBuilder.java:65 Method(Context,ObjectValue,String,Namespaces,boolean)
pub fn method(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    name: Atom,
    nss: &[NsId],
    is_intrinsic: bool,
) -> Option<i32> {
    let _ = (ob, name, nss, is_intrinsic);
    // If building an intrinsic instance, then do nothing here
    if cx.sema.builders[bui].c.is_intrinsic {
        return None;
    }
    Some(0) // cx.getEmitter()->GetMethodId(classname+"$"+name,namespaces);
}

/// A no-op: imported names are not recorded.
// java: ImportBuilder.java:138 Name(Context,int,String,ObjectValue)
pub fn name(cx: &mut Cx, bui: BuilderId, kind: i32, name: Atom, qualifier: NsId) {
    let _ = (cx, bui, kind, name, qualifier);
}
