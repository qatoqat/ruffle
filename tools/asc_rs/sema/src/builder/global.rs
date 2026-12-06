// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of GlobalBuilder.java
//!
//! `GlobalBuilder extends PackageBuilder`: the global object; `build` forces the builtin types in Java order and defines the global attribute names.
//! Owner of the bodies: WP D2.
//!
//! ORDERING: mirrors GlobalBuilder.build (the forced type creation order)
//! and initGlobalObject (the operator slot ids, the attribute slots); do not
//! reorder.

use super::{Builder, BuilderKind, GlobalB};
use crate::cx::Cx;
use crate::idx::{Atom, BuilderId, ObjId};
use crate::namespace::NsId;
use crate::object;
use crate::runtime::*;
use crate::slot::call_seq::{CALL_EMPTY, CALL_METHOD, CALL_THIS_UNARY, CALL_UNARY};
use crate::types::TypeId;
use crate::value::Value;

/// `new GlobalBuilder()` (`is_in_package = false`).
// java: GlobalBuilder.java:38 GlobalBuilder()
pub fn new() -> Builder {
    Builder::new(BuilderKind::Global(GlobalB {
        is_in_package: false,
    }))
}

/// A builtin type named in the operator table of `initGlobalObject`.
#[derive(Copy, Clone)]
enum T {
    Boolean,
    No,
    String,
    Int,
    Uint,
    Double,
    Decimal,
    Void,
}

/// One builder call of `initGlobalObject`. The types are fetched in
/// argument order (result type first), as Java evaluates them; the first
/// fetch of a type creates it, which allocates slot ids.
#[derive(Copy, Clone)]
enum Op {
    /// `UnaryOperator(cx, ob, type, call_seq, slot_id)`
    Unary(T, u8, i32),
    /// `UnaryOverload(cx, ob, slot_id, type, opd_type, call_seq, over_id)`
    UnaryOverload(i32, T, T, u8, i32),
    /// `BinaryOperator(cx, ob, type, slot_id)`
    Binary(T, i32),
    /// `BinaryOverload(cx, ob, slot_id, type, lhs_type, rhs_type, over_id)`
    BinaryOverload(i32, T, T, T, i32),
}

/// The operator part of `initGlobalObject`, in Java order. The `bool` is
/// `true` for the calls under `if (cx.statics.es4_numerics)`.
///
/// QUIRK: the `void` typeof overload reuses `SLOT_Global_TypeofOp_U` (the
/// `uint` one), and the decimal `++`/`--`/unary `-`/binary overloads reuse
/// their operator's own slot id; `SLOT_Global_TypeofOp_N` is never used.
#[rustfmt::skip]
const OPERATORS: &[(bool, Op)] = {
    use Op::{Binary, BinaryOverload, Unary, UnaryOverload};
    use T::{Boolean, Decimal, Double, Int, No, String, Uint, Void};
    &[
        // delete
        (false, Unary(Boolean, CALL_THIS_UNARY, SLOT_GLOBAL_DELETE_OP)),
        // void
        (false, Unary(No, CALL_UNARY, SLOT_GLOBAL_VOID_OP)),
        // typeof
        (false, Unary(String, CALL_UNARY, SLOT_GLOBAL_TYPEOF_OP)),
        (false, UnaryOverload(SLOT_GLOBAL_TYPEOF_OP, String, Boolean, CALL_EMPTY, SLOT_GLOBAL_TYPEOF_OP_B)),
        (false, UnaryOverload(SLOT_GLOBAL_TYPEOF_OP, String, Int, CALL_EMPTY, SLOT_GLOBAL_TYPEOF_OP_I)),
        (false, UnaryOverload(SLOT_GLOBAL_TYPEOF_OP, String, Uint, CALL_EMPTY, SLOT_GLOBAL_TYPEOF_OP_U)),
        (false, UnaryOverload(SLOT_GLOBAL_TYPEOF_OP, String, Double, CALL_EMPTY, SLOT_GLOBAL_TYPEOF_OP_D)),
        (true, UnaryOverload(SLOT_GLOBAL_TYPEOF_OP, String, Decimal, CALL_EMPTY, SLOT_GLOBAL_TYPEOF_OP_M)),
        (false, UnaryOverload(SLOT_GLOBAL_TYPEOF_OP, String, String, CALL_EMPTY, SLOT_GLOBAL_TYPEOF_OP_S)),
        (false, UnaryOverload(SLOT_GLOBAL_TYPEOF_OP, String, Void, CALL_EMPTY, SLOT_GLOBAL_TYPEOF_OP_U)),
        // ++
        (false, Unary(Double, CALL_UNARY, SLOT_GLOBAL_INCREMENT_OP)),
        (false, UnaryOverload(SLOT_GLOBAL_INCREMENT_OP, Int, Int, CALL_EMPTY, SLOT_GLOBAL_INCREMENT_OP_I)),
        (true, UnaryOverload(SLOT_GLOBAL_INCREMENT_OP, Decimal, Decimal, CALL_EMPTY, SLOT_GLOBAL_INCREMENT_OP)),
        (false, Unary(Double, CALL_UNARY, SLOT_GLOBAL_INCREMENT_LOCAL_OP)),
        (false, UnaryOverload(SLOT_GLOBAL_INCREMENT_LOCAL_OP, Int, Int, CALL_EMPTY, SLOT_GLOBAL_INCREMENT_LOCAL_OP_I)),
        (true, UnaryOverload(SLOT_GLOBAL_INCREMENT_LOCAL_OP, Decimal, Decimal, CALL_EMPTY, SLOT_GLOBAL_INCREMENT_LOCAL_OP)),
        // --
        (false, Unary(Double, CALL_UNARY, SLOT_GLOBAL_DECREMENT_OP)),
        (true, UnaryOverload(SLOT_GLOBAL_DECREMENT_OP, Decimal, Decimal, CALL_EMPTY, SLOT_GLOBAL_DECREMENT_OP)),
        (false, UnaryOverload(SLOT_GLOBAL_DECREMENT_OP, Int, Int, CALL_EMPTY, SLOT_GLOBAL_DECREMENT_OP_I)),
        (false, Unary(Double, CALL_UNARY, SLOT_GLOBAL_DECREMENT_LOCAL_OP)),
        (false, UnaryOverload(SLOT_GLOBAL_DECREMENT_LOCAL_OP, Int, Int, CALL_EMPTY, SLOT_GLOBAL_DECREMENT_LOCAL_OP_I)),
        // unary +
        (false, Unary(Double, CALL_UNARY, SLOT_GLOBAL_UNARY_PLUS_OP)),
        (true, UnaryOverload(SLOT_GLOBAL_UNARY_PLUS_OP, Decimal, Decimal, CALL_UNARY, SLOT_GLOBAL_UNARY_PLUS_OP_M)),
        (false, UnaryOverload(SLOT_GLOBAL_UNARY_PLUS_OP, Int, Int, CALL_UNARY, SLOT_GLOBAL_UNARY_PLUS_OP_I)),
        // binary +
        (false, Binary(No, SLOT_GLOBAL_BINARY_PLUS_OP)),
        // unary -
        (false, Unary(Double, CALL_UNARY, SLOT_GLOBAL_UNARY_MINUS_OP)),
        (true, UnaryOverload(SLOT_GLOBAL_UNARY_MINUS_OP, Decimal, Decimal, CALL_UNARY, SLOT_GLOBAL_UNARY_MINUS_OP)),
        (false, UnaryOverload(SLOT_GLOBAL_UNARY_MINUS_OP, Int, Int, CALL_UNARY, SLOT_GLOBAL_UNARY_MINUS_OP_I)),
        // binary -
        (false, Binary(Double, SLOT_GLOBAL_BINARY_MINUS_OP)),
        (true, BinaryOverload(SLOT_GLOBAL_BINARY_MINUS_OP, Decimal, Decimal, Decimal, SLOT_GLOBAL_BINARY_MINUS_OP)),
        // ~
        (false, Unary(Int, CALL_UNARY, SLOT_GLOBAL_BITWISE_NOT_OP)),
        (false, UnaryOverload(SLOT_GLOBAL_BITWISE_NOT_OP, Int, Int, CALL_UNARY, SLOT_GLOBAL_BITWISE_NOT_OP_I)),
        // !
        (false, Unary(Boolean, CALL_UNARY, SLOT_GLOBAL_LOGICAL_NOT_OP)),
        (false, UnaryOverload(SLOT_GLOBAL_LOGICAL_NOT_OP, Boolean, Boolean, CALL_UNARY, SLOT_GLOBAL_LOGICAL_NOT_OP_B)),
        (false, UnaryOverload(SLOT_GLOBAL_LOGICAL_NOT_OP, Boolean, Int, CALL_UNARY, SLOT_GLOBAL_LOGICAL_NOT_OP_I)),
        // *
        (false, Binary(Double, SLOT_GLOBAL_MULTIPLY_OP)),
        (true, BinaryOverload(SLOT_GLOBAL_MULTIPLY_OP, Decimal, Decimal, Decimal, SLOT_GLOBAL_MULTIPLY_OP)),
        // /
        (false, Binary(Double, SLOT_GLOBAL_DIVIDE_OP)),
        (true, BinaryOverload(SLOT_GLOBAL_DIVIDE_OP, Decimal, Decimal, Decimal, SLOT_GLOBAL_DIVIDE_OP)),
        // %
        (false, Binary(Double, SLOT_GLOBAL_MODULUS_OP)),
        (true, BinaryOverload(SLOT_GLOBAL_MODULUS_OP, Decimal, Decimal, Decimal, SLOT_GLOBAL_MODULUS_OP)),
        // <<
        (false, Binary(Int, SLOT_GLOBAL_LEFT_SHIFT_OP)),
        (false, BinaryOverload(SLOT_GLOBAL_LEFT_SHIFT_OP, Int, Int, Int, SLOT_GLOBAL_LEFT_SHIFT_OP_II)),
        // >>
        (false, Binary(Int, SLOT_GLOBAL_RIGHT_SHIFT_OP)),
        (false, BinaryOverload(SLOT_GLOBAL_RIGHT_SHIFT_OP, Int, Int, Int, SLOT_GLOBAL_RIGHT_SHIFT_OP_II)),
        // >>>
        (false, Binary(Uint, SLOT_GLOBAL_UNSIGNED_RIGHT_SHIFT_OP)),
        (false, BinaryOverload(SLOT_GLOBAL_UNSIGNED_RIGHT_SHIFT_OP, Int, Int, Int, SLOT_GLOBAL_UNSIGNED_RIGHT_SHIFT_OP_II)),
        // < > <= >= instanceof in is
        (false, Binary(Boolean, SLOT_GLOBAL_LESS_THAN_OP)),
        (false, Binary(Boolean, SLOT_GLOBAL_GREATER_THAN_OP)),
        (false, Binary(Boolean, SLOT_GLOBAL_LESS_THAN_OR_EQUAL_OP)),
        (false, Binary(Boolean, SLOT_GLOBAL_GREATER_THAN_OR_EQUAL_OP)),
        (false, Binary(Boolean, SLOT_GLOBAL_INSTANCEOF_OP)),
        (false, Binary(Boolean, SLOT_GLOBAL_IN_OP)),
        (false, Binary(Boolean, SLOT_GLOBAL_IS_OP)),
        (false, Binary(Boolean, SLOT_GLOBAL_IS_LATE_OP)),
        // == != === !==
        (false, Binary(Boolean, SLOT_GLOBAL_EQUALS_OP)),
        (false, BinaryOverload(SLOT_GLOBAL_EQUALS_OP, Boolean, Int, Int, SLOT_GLOBAL_EQUALS_OP_II)),
        (false, Binary(Boolean, SLOT_GLOBAL_NOT_EQUALS_OP)),
        (false, BinaryOverload(SLOT_GLOBAL_NOT_EQUALS_OP, Boolean, Int, Int, SLOT_GLOBAL_NOT_EQUALS_OP_II)),
        (false, Binary(Boolean, SLOT_GLOBAL_STRICT_EQUALS_OP)),
        (false, BinaryOverload(SLOT_GLOBAL_STRICT_EQUALS_OP, Boolean, Int, Int, SLOT_GLOBAL_STRICT_EQUALS_OP_II)),
        (false, Binary(Boolean, SLOT_GLOBAL_STRICT_NOT_EQUALS_OP)),
        (false, BinaryOverload(SLOT_GLOBAL_STRICT_NOT_EQUALS_OP, Boolean, Int, Int, SLOT_GLOBAL_STRICT_NOT_EQUALS_OP_II)),
        // & ^ |
        (false, Binary(Int, SLOT_GLOBAL_BITWISE_AND_OP)),
        (false, BinaryOverload(SLOT_GLOBAL_BITWISE_AND_OP, Int, Int, Int, SLOT_GLOBAL_BITWISE_AND_OP_II)),
        (false, Binary(Int, SLOT_GLOBAL_BITWISE_XOR_OP)),
        (false, BinaryOverload(SLOT_GLOBAL_BITWISE_XOR_OP, Int, Int, Int, SLOT_GLOBAL_BITWISE_XOR_OP_II)),
        (false, Binary(Int, SLOT_GLOBAL_BITWISE_OR_OP)),
        (false, BinaryOverload(SLOT_GLOBAL_BITWISE_OR_OP, Int, Int, Int, SLOT_GLOBAL_BITWISE_OR_OP_II)),
        // && || (result is one of the operand types)
        (false, Binary(No, SLOT_GLOBAL_LOGICAL_AND_OP)),
        (false, BinaryOverload(SLOT_GLOBAL_LOGICAL_AND_OP, Int, Int, Int, SLOT_GLOBAL_LOGICAL_AND_OP_II)),
        (false, Binary(No, SLOT_GLOBAL_LOGICAL_OR_OP)),
        (false, BinaryOverload(SLOT_GLOBAL_LOGICAL_OR_OP, Int, Int, Int, SLOT_GLOBAL_LOGICAL_OR_OP_II)),
        // as (result is the rhs type)
        (false, Binary(No, SLOT_GLOBAL_AS_OP)),
        (false, Binary(No, SLOT_GLOBAL_AS_LATE_OP)),
    ]
};

/// `cx.xxxType()` for a table entry (creating the type on first use).
// java: n/a — the `cx.xxxType()` argument expressions of initGlobalObject
fn fetch(cx: &mut Cx, t: T) -> TypeId {
    match t {
        T::Boolean => cx.boolean_type(),
        T::No => cx.no_type(),
        T::String => cx.string_type(),
        T::Int => cx.int_type(),
        T::Uint => cx.uint_type(),
        T::Double => cx.double_type(),
        T::Void => cx.void_type(),
        T::Decimal => cx
            .decimal_type()
            .expect("asc: decimalType() is null without es4_numerics"),
    }
}

/// The global attribute names `initGlobalObject` defines, with their values.
#[derive(Copy, Clone)]
enum AttrValue {
    PublicNamespace,
    Intrinsic,
    Native,
    Static,
    Dynamic,
    Final,
    Virtual,
    Override,
    VoidType,
}

/// The private `initGlobalObject` helper of `build`: the operator slots,
/// then the attribute getters (`public`, `intrinsic`, …, `void`).
// java: GlobalBuilder.java:91 initGlobalObject(Context,ObjectValue)
pub fn init_global_object(cx: &mut Cx, bui: BuilderId, ob: ObjId) {
    let es4_numerics = cx.sema.statics.es4_numerics;
    for &(es4_only, op) in OPERATORS {
        if es4_only && !es4_numerics {
            continue;
        }
        match op {
            Op::Unary(t, call_seq, slot_id) => {
                let ty = fetch(cx, t);
                super::unary_operator(cx, bui, ob, Some(ty), call_seq, slot_id);
            }
            Op::UnaryOverload(slot_id, t, opd, call_seq, over_id) => {
                let ty = fetch(cx, t);
                let opd = fetch(cx, opd);
                super::unary_overload(cx, bui, ob, slot_id, Some(ty), opd, call_seq, over_id);
            }
            Op::Binary(t, slot_id) => {
                let ty = fetch(cx, t);
                super::binary_operator(cx, bui, ob, Some(ty), slot_id);
            }
            Op::BinaryOverload(slot_id, t, lhs, rhs, over_id) => {
                let ty = fetch(cx, t);
                let lhs = fetch(cx, lhs);
                let rhs = fetch(cx, rhs);
                super::binary_overload(cx, bui, ob, slot_id, Some(ty), lhs, rhs, over_id);
            }
        }
    }

    const ATTRIBUTES: &[(&str, AttrValue)] = &[
        ("public", AttrValue::PublicNamespace),
        ("intrinsic", AttrValue::Intrinsic),
        ("native", AttrValue::Native),
        ("static", AttrValue::Static),
        ("dynamic", AttrValue::Dynamic),
        ("final", AttrValue::Final),
        ("virtual", AttrValue::Virtual),
        ("override", AttrValue::Override),
        // builtin type void doesn't have a class
        ("void", AttrValue::VoidType),
    ];
    for &(name, value) in ATTRIBUTES {
        let name = cx.atoms.intern(name);
        let public = cx.public_namespace();
        let no_type = cx.no_type();
        // ExplicitGet(cx, ob, name, cx.publicNamespace(), cx.noType(), true, false)
        let slot_id = super::explicit_get_single_ns(
            cx,
            bui,
            ob,
            name,
            public,
            Some(no_type),
            true,
            false,
            None,
            None,
            None,
        );
        let b = &cx.sema.b;
        let value = match value {
            AttrValue::PublicNamespace => public.obj(),
            AttrValue::Intrinsic => b.intrinsic_attribute,
            AttrValue::Native => b.native_attribute,
            AttrValue::Static => b.static_attribute,
            AttrValue::Dynamic => b.dynamic_attribute,
            AttrValue::Final => b.final_attribute,
            AttrValue::Virtual => b.virtual_attribute,
            AttrValue::Override => b.override_attribute,
            AttrValue::VoidType => cx.void_type().obj(),
        };
        super::base::slot_mut(cx, ob, slot_id).value = Some(Value::Obj(value));
    }
}

// Not ported: `Method(Context,ObjectValue,String,Namespaces)` (GlobalBuilder.java:291)
// is an *overload* of `Builder.Method` (no `is_intrinsic`), not an override,
// and nothing calls it. `useStaticBuiltins` is the constant `true`.

/// Forces the builtin types in Java order (they must exist before
/// `global.abc` is processed), shares one global prototype per session
/// (`useStaticBuiltins`), and defines the `_cv` temporary.
// java: GlobalBuilder.java:43 build(Context,ObjectValue)
pub fn build(cx: &mut Cx, bui: BuilderId, ob: ObjId) {
    {
        let file = cx.get_id();
        let c = &mut cx.sema.builders[bui].c;
        c.object_value = Some(ob);
        c.context_id = Some(file);
    }

    // force creation of builtin types we need to check against. This must
    // happen before global.abc is processed.
    cx.type_type();
    cx.no_type();
    cx.object_type(); // force the initialization in the right order
    cx.array_type();
    cx.function_type();
    cx.uint_type();
    cx.string_type();
    cx.number_type();
    cx.double_type();
    if cx.sema.statics.es4_numerics {
        cx.decimal_type();
    }
    cx.null_type();
    cx.void_type();
    cx.xml_type();
    cx.xml_list_type();
    cx.reg_exp_type();
    cx.vector_type();
    cx.vector_obj_type();

    // useStaticBuiltins
    let proto = match cx.sema.statics.global_prototype {
        Some(p) => p,
        None => {
            let p = object::new_plain(cx.sema);
            cx.sema.statics.global_prototype = Some(p);
            init_global_object(cx, bui, p);
            p
        }
    };
    cx.sema.objects[ob].proto = Some(proto);

    // _cv - A temporary that holds the internal value returned at the end of
    // the script. We actually just use the top of the operand stack to store
    // its value, but we need a way to reason about its type so we create a
    // variable slot for it.
    let cv = cx.atoms.intern("_cv");
    // QUIRK: `ObjectValue.internalNamespace` is a plain `ObjectValue`, not a
    // `NamespaceValue`; as a qualifier it reads as kind public, name "".
    let internal = NsId(cx.sema.b.internal_namespace);
    let no_type = cx.no_type();
    super::implicit_var(
        cx,
        bui,
        ob,
        cv,
        internal,
        Some(no_type),
        Some(SLOT_GLOBAL_CV),
        None,
        None,
    );

    let c = &mut cx.sema.builders[bui].c;
    c.var_offset = 0;
    c.reg_offset = 1; // this, in global$init
}

/// Outside a package: a variable slot holding the function (with the
/// implicit call/construct slots under `-strict`); inside a package
/// (`is_in_package`): the `PackageBuilder` binding.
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
    let is_in_package = match &cx.sema.builders[bui].kind {
        BuilderKind::Global(g) => g.is_in_package,
        _ => unreachable!("asc: GlobalBuilder.ExplicitCall on another builder"),
    };
    if is_in_package {
        return super::package::explicit_call(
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
    }

    // Do the frontend binding
    let mut var_id = var_id;
    // this is secret code for: it is a real method (not intrinsic) that
    // doesn't have an implementation yet
    if method_id.is_some_and(|m| m >= 0) || var_id.is_some_and(|v| v >= 0) {
        // allocate a new var
        var_id = super::variable(cx, bui, ob);
    }
    // otherwise, reuse the one passed in

    let slot_id = super::explicit_var(cx, bui, ob, name, nss, ty, expected_id, None, var_id);
    if cx.use_static_semantics() {
        super::implicit_call(cx, bui, ob, slot_id, ty, CALL_METHOD, None, None);
        let no_type = cx.no_type();
        super::implicit_construct(cx, bui, ob, slot_id, Some(no_type), CALL_METHOD, None, None);

        let function_type = cx.function_type();
        let ti = crate::types::get_default_type_info(cx.sema, function_type);
        let slot = super::base::slot_mut(cx, ob, slot_id);
        slot.flags.set(crate::slot::SlotFlags::CONST, true);
        slot.set_type(Some(ti));
    }
    slot_id
}

#[cfg(test)]
mod tests {
    use super::super::base::GET_TOKEN;
    use crate::builder;
    use crate::cx::Cx;
    use crate::idx::Atom;
    use crate::namespace::NsKind;
    use crate::object;
    use crate::runtime::*;
    use crate::session::{Options, Session};
    use crate::slot::call_seq;
    use crate::value::Value;
    use std::path::PathBuf;

    fn session() -> (Session, crate::idx::FileId) {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("Test.as"));
        (sess, f)
    }

    /// `new ObjectValue(cx, new GlobalBuilder(), null)`, as Compiler.compile does.
    fn global_object(cx: &mut Cx) -> crate::idx::ObjId {
        let gb = cx.sema.new_builder(builder::global::new());
        object::new_built(cx, gb, None)
    }

    fn get_slot_id(cx: &mut Cx, ob: crate::idx::ObjId, name: &str) -> i32 {
        let name = cx.atoms.intern(name);
        let public = cx.public_namespace();
        object::get_slot_index(cx, ob, GET_TOKEN, name, Some(public))
    }

    #[test]
    fn global_build_allocates_builtin_slot_ids_in_java_order() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let global = global_object(&mut cx);

        // Each builtin class object except `Class` gets a `prototype`
        // getter; the global counter hands out 1, 2, … in the forced order of
        // GlobalBuilder.build (typeType has none, doubleType is numberType).
        let order = [
            ("*", 1),
            ("Object", 2),
            ("Array", 3),
            ("Function", 4),
            ("uint", 5),
            ("String", 6),
            ("Number", 7),
            ("Null", 8),
            ("void", 9),
            ("XML", 10),
            ("XMLList", 11),
            ("RegExp", 12),
            ("__AS3__.vec:Vector", 13),
            ("__AS3__.vec:Vector$object", 14),
            // created inside initGlobalObject: Boolean (delete), int (typeof_I)
            ("Boolean", 15),
            ("int", 16),
        ];
        for (name, id) in order {
            let key = cx.atoms.intern(name);
            let ty = cx
                .builtin(key)
                .unwrap_or_else(|| panic!("{name} is a builtin"));
            assert_eq!(get_slot_id(&mut cx, ty.obj(), "prototype"), id, "{name}");
        }
        let class = cx.atoms.intern("Class");
        let class = cx.builtin(class).expect("Class");
        assert_eq!(get_slot_id(&mut cx, class.obj(), "prototype"), -1);
        assert_eq!(cx.double_type(), cx.number_type());

        // The attribute getters follow, on the shared global prototype.
        let proto = object::proto(cx.sema, global).expect("global prototype");
        assert_eq!(cx.sema.statics.global_prototype, Some(proto));
        for (i, name) in [
            "public",
            "intrinsic",
            "native",
            "static",
            "dynamic",
            "final",
            "virtual",
            "override",
            "void",
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(get_slot_id(&mut cx, proto, name), 17 + i as i32, "{name}");
        }
        let public_slot = object::get_slot(&mut cx, proto, 17).expect("public");
        let public = cx.public_namespace();
        assert_eq!(
            cx.sema.slots[public_slot].value,
            Some(Value::Obj(public.obj()))
        );
        let void_slot = object::get_slot(&mut cx, proto, 25).expect("void");
        let void = cx.void_type();
        assert_eq!(cx.sema.slots[void_slot].value, Some(Value::Obj(void.obj())));

        // Operator slots use the fixed negative ids and carry the operator code.
        let delete = object::get_slot(&mut cx, proto, SLOT_GLOBAL_DELETE_OP).expect("delete");
        let delete = &cx.sema.slots[delete];
        assert_eq!(delete.call_seq, call_seq::CALL_THIS_UNARY);
        assert_eq!(delete.get_method_id(), UNARY_DELETE_OP);
        let shl = object::get_slot(&mut cx, proto, SLOT_GLOBAL_LEFT_SHIFT_OP_II).expect("<<");
        assert_eq!(cx.sema.slots[shl].get_method_id(), BINARY_LEFT_SHIFT_OP_II);
        assert_eq!(cx.sema.slots[shl].call_seq, call_seq::CALL_BINARY);
        // The counter was not disturbed by the expected (negative) ids.
        assert_eq!(cx.sema.statics.next_slot_id, 26);

        // `_cv` lives on the global object itself, not on the prototype.
        let cv = cx.atoms.intern("_cv");
        let internal = crate::namespace::NsId(cx.sema.b.internal_namespace);
        assert_eq!(
            object::get_slot_index(&mut cx, global, GET_TOKEN, cv, Some(internal)),
            SLOT_GLOBAL_CV
        );
        let gb = cx.sema.objects[global].builder.expect("builder");
        assert_eq!(
            (
                cx.sema.builders[gb].c.var_offset,
                cx.sema.builders[gb].c.reg_offset
            ),
            (0, 1)
        );
    }

    #[test]
    fn second_global_object_shares_the_prototype() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let g1 = global_object(&mut cx);
        let next = cx.sema.statics.next_slot_id;
        let g2 = global_object(&mut cx);
        assert_eq!(object::proto(cx.sema, g1), object::proto(cx.sema, g2));
        // No new slot ids: the types exist and initGlobalObject runs once.
        assert_eq!(cx.sema.statics.next_slot_id, next);
    }

    #[test]
    fn namespaces_are_interned_per_kind() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let public = cx.public_namespace();
        // QUIRK: AS3Namespace() is getNamespace("") too.
        assert_eq!(cx.as3_namespace(), public);
        let any = cx.any_namespace();
        assert_ne!(any, public);
        let flash = cx.atoms.intern("flash.display");
        let p1 = cx.get_namespace(flash, NsKind::Public);
        let e1 = cx.get_namespace(flash, NsKind::Explicit);
        let i1 = cx.get_namespace(flash, NsKind::Internal);
        // Public and explicit share one table; the first kind wins.
        assert_eq!(p1, e1);
        assert_eq!(cx.sema.ns_kind(e1), NsKind::Public);
        assert_ne!(p1, i1);
        assert_eq!(cx.sema.ns_kind(i1), NsKind::Internal);
        assert_eq!(cx.sema.objects[i1.obj()].name, flash);
        assert_eq!(object::get_value(cx.sema, i1.obj()), flash);
        assert_eq!(cx.get_namespace(flash, NsKind::Internal), i1);
        assert_eq!(cx.sema.objects[public.obj()].name, Atom::EMPTY);
    }

    #[test]
    fn explicit_call_outside_a_package_is_a_variable() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let global = global_object(&mut cx);
        let gb = cx.sema.objects[global].builder.expect("builder");
        let public = cx.public_namespace();
        let fun = cx.function_type();
        let name = cx.atoms.intern("f");
        let next = cx.sema.statics.next_slot_id;
        let slot_id = builder::explicit_call(
            &mut cx,
            gb,
            global,
            name,
            &[public],
            Some(fun),
            false,
            false,
            None,
            Some(7),
            None,
        );
        assert_eq!(slot_id, next);
        let s = object::get_slot(&mut cx, global, slot_id).expect("slot");
        // A fresh var index from the global object, no method id.
        assert_eq!(cx.sema.slots[s].get_var_index(), 0);
        assert_eq!(cx.sema.slots[s].get_method_id(), -1);
        assert_eq!(cx.sema.objects[global].var_count, 1);
        // Not -strict: no implicit call slot.
        assert_eq!(cx.sema.slots[s].implies(super::super::base::EMPTY_TOKEN), 0);
    }

    #[test]
    fn boolean_constants_are_cached() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let t = cx.boolean_true();
        let fa = cx.boolean_false();
        assert_ne!(t, fa);
        assert_eq!(cx.boolean_true(), t);
        assert_eq!(cx.atoms.str(object::get_value(cx.sema, t)), "true");
        let ti = cx.sema.objects[fa].ty.expect("typed");
        assert_eq!(crate::types::ti_get_type_id(cx.sema, ti), TYPE_BOOLEAN);
    }
}
