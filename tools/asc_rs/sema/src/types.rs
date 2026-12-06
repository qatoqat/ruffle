// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of TypeValue.java, TypeInfo.java, Type.java
//!
//! `TypeValue` is an [`ObjectValue`](crate::value::ObjectValue) whose kind is
//! [`ObjKind::Type`](crate::value::ObjKind::Type) holding a [`TypeData`];
//! [`TypeId`] is the checked handle. `TypeInfo` (a type plus nullability) is
//! its own arena ([`TypeInfoId`]). Owner of the bodies: WP D1.

use crate::cx::Cx;
use crate::idx::{Atom, BuilderId, Interner, ObjId, TypeInfoId};
use crate::namespace::NsKind;
use crate::session::Sema;
use crate::value::QName;

/// A checked handle to a `TypeValue` (an object whose kind is
/// `ObjKind::Type`). Created only by [`Sema::as_type`] / [`Sema::try_type`]
/// and the constructors in this module.
#[derive(Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct TypeId(pub(crate) ObjId);

impl TypeId {
    // java: n/a — a TypeValue is an ObjectValue
    pub fn obj(self) -> ObjId {
        self.0
    }
}

/// The `TypeValue` fields (Java `TypeValue extends ObjectValue`).
#[derive(Clone, Debug)]
pub struct TypeData {
    /// `TypeValue.name` (the `QName`; `ObjectValue.name` holds its string).
    pub qname: QName,
    /// `TypeValue.prototype`
    pub prototype: Option<ObjId>,
    /// `TypeValue.baseclass`
    pub baseclass: Option<TypeId>,
    /// `TypeValue.is_parameterized`
    pub is_parameterized: bool,
    /// `TypeValue.indexed_type`
    pub indexed_type: Option<TypeId>,
    /// `TypeValue.type_id` (`RuntimeConstants.TYPE_*`)
    pub type_id: i32,
    /// `TypeValue.resolved`
    pub resolved: bool,
    /// `TypeValue.is_nullable` (default `true`)
    pub is_nullable: bool,
    /// `TypeValue.default_typeinfo`, created lazily by `getDefaultTypeInfo`
    /// (it captures `is_nullable` at that moment, so it stays lazy).
    pub default_ti: Option<TypeInfoId>,
    /// `TypeValue.explicit_nullable_typeinfo`
    pub nullable_ti: Option<TypeInfoId>,
    /// `TypeValue.explicit_nonnullable_typeinfo`
    pub nonnullable_ti: Option<TypeInfoId>,
    /// `TypeValue.parameterizedTypes` (`HashMap<String,TypeValue>`, lookup
    /// only; `null` until the first `addParameterizedType`).
    pub parameterized: Option<asc_abc::idx::LookupMap<Atom, TypeId>>,
}

impl TypeData {
    /// Field defaults shared by the `TypeValue` constructors.
    // java: TypeValue.java:155 TypeValue(Context,Builder,QName,int) + :167
    pub fn new(qname: QName, type_id: i32) -> Self {
        TypeData {
            qname,
            prototype: None,
            baseclass: None,
            is_parameterized: false,
            indexed_type: None,
            type_id,
            resolved: false,
            is_nullable: true,
            default_ti: None,
            nullable_ti: None,
            nonnullable_ti: None,
            parameterized: None,
        }
    }
}

/// Java `TypeInfo`: a `TypeValue` seen with a nullability.
#[derive(Clone, Debug)]
pub struct TypeInfo {
    /// `TypeInfo.is_nullable`
    pub is_nullable: bool,
    /// `TypeInfo.is_default`
    pub is_default: bool,
    /// `TypeInfo.annotate_names` (never read in asc 1.0; kept for completeness)
    pub annotate_names: bool,
    /// `TypeInfo.type` (`null` only for `new TypeInfo(null, …)`)
    pub ty: Option<TypeId>,
    /// `TypeInfo.prototype` (lazily refreshed from the type by `getPrototype`)
    pub prototype: Option<ObjId>,
    /// `TypeInfo.name` (lazily computed by `getName`)
    pub name: Option<QName>,
}

impl TypeInfo {
    /// `TypeInfo(TypeValue type, boolean nullable, boolean is_default)`; the
    /// caller passes `type.prototype` (Java reads it in the constructor).
    /// The one-argument constructor is `nullable = true, is_default = false`.
    // java: TypeInfo.java:42 TypeInfo(TypeValue,boolean,boolean) + :36
    pub fn new(
        ty: Option<TypeId>,
        prototype: Option<ObjId>,
        nullable: bool,
        is_default: bool,
    ) -> Self {
        TypeInfo {
            is_nullable: nullable,
            is_default,
            annotate_names: false,
            ty,
            prototype,
            name: None,
        }
    }

    // java: TypeInfo.java:51 clearInstance()
    pub fn clear_instance(&mut self) {
        self.prototype = None;
        self.name = None;
    }

    /// `getTypeValue()`; panics like a Java NPE when the type is `null`.
    // java: TypeInfo.java:62 getTypeValue()
    pub fn get_type_value(&self) -> TypeId {
        self.ty.expect("asc: TypeInfo without a TypeValue")
    }
}

// ---- TypeInfo methods that need the type ----

/// `t == intType || uintType || doubleType || numberType || (es4_numerics &&
/// decimalType)`, short-circuiting like Java: each `cx.xxxType()` may create
/// its type on first call.
// java: TypeValue.java:246 isNumeric(Context) (shared with TypeInfo.java:72)
fn is_numeric_type(cx: &mut Cx, t: Option<TypeId>) -> bool {
    t == Some(cx.int_type())
        || t == Some(cx.uint_type())
        || t == Some(cx.double_type())
        || t == Some(cx.number_type())
        || (cx.sema.statics.es4_numerics && t == cx.decimal_type())
}

// java: TypeInfo.java:72 isNumeric(Context)
pub fn ti_is_numeric(cx: &mut Cx, ti: TypeInfoId) -> bool {
    let t = cx.sema.type_infos[ti].ty;
    is_numeric_type(cx, t)
}

// java: TypeInfo.java:77 getTypeId()
pub fn ti_get_type_id(sema: &Sema, ti: TypeInfoId) -> i32 {
    let t = sema.type_infos[ti].get_type_value();
    sema.type_data(t).type_id
}

// java: TypeInfo.java:83 includes(Context, TypeInfo)
pub fn ti_includes(cx: &mut Cx, ti: TypeInfoId, other: TypeInfoId) -> bool {
    let this = &cx.sema.type_infos[ti];
    let that = &cx.sema.type_infos[other];
    if cx.sema.statics.es4_nullability && !this.is_nullable && that.is_nullable {
        false
    } else {
        let (t, o) = (this.get_type_value(), that.ty);
        includes(cx, t, o)
    }
}

/// `getName()` without a `Context`: the plain type name.
// java: TypeInfo.java:95 getName()
pub fn ti_get_name(sema: &mut Sema, ti: TypeInfoId) -> QName {
    if let Some(n) = &sema.type_infos[ti].name {
        return n.clone();
    }
    let t = sema.type_infos[ti].get_type_value();
    let name = sema.type_data(t).qname.clone();
    sema.type_infos[ti].name = Some(name.clone());
    name
}

/// `getName(Context)`: with `es4_nullability`, non-default infos get a
/// `?`/`!` suffix. Not merged with [`ti_get_name`]: the first call caches
/// the name, so which overload runs first decides the cached value.
// java: TypeInfo.java:104 getName(Context)
pub fn ti_get_name_cx(cx: &mut Cx, ti: TypeInfoId) -> QName {
    if let Some(n) = &cx.sema.type_infos[ti].name {
        return n.clone();
    }
    let info = &cx.sema.type_infos[ti];
    let (is_default, is_nullable) = (info.is_default, info.is_nullable);
    let t = info.get_type_value();
    let mut name = cx.sema.type_data(t).qname.clone();
    if cx.sema.statics.es4_nullability && !is_default {
        // `new QName(name.ns, name.name + "?")`: a plain QName even for a
        // ParameterizedName.
        let mut s = crate::jvm::Wtf8Buf::new();
        s.push_wtf8(cx.atoms.wtf8(name.name));
        s.push_str(if is_nullable { "?" } else { "!" });
        name = QName::new(name.ns, cx.atoms.intern_wtf8(&s));
    }
    cx.sema.type_infos[ti].name = Some(name.clone());
    name
}

// java: TypeInfo.java:117 getBuilder()
pub fn ti_get_builder(sema: &Sema, ti: TypeInfoId) -> Option<BuilderId> {
    let t = sema.type_infos[ti].get_type_value();
    sema.objects[t.0].builder
}

/// The cached prototype, refreshed from the type while it is `null`.
// java: TypeInfo.java:122 getPrototype()
pub fn ti_get_prototype(sema: &mut Sema, ti: TypeInfoId) -> Option<ObjId> {
    if sema.type_infos[ti].prototype.is_none() {
        let p = sema.type_infos[ti]
            .ty
            .and_then(|t| sema.type_data(t).prototype);
        sema.type_infos[ti].prototype = p;
    }
    sema.type_infos[ti].prototype
}

// java: TypeInfo.java:130 isInterface()
pub fn ti_is_interface(sema: &Sema, ti: TypeInfoId) -> bool {
    let t = sema.type_infos[ti].get_type_value();
    crate::object::is_interface(sema, t.0)
}

// ---- TypeValue ----

/// Create a new `TypeValue`, or re-init the user-defined one of the same
/// name (keeps every pointer to it valid across recompiles).
// java: TypeValue.java:52 defineTypeValue(Context, Builder, QName, int)
pub fn define_type_value(cx: &mut Cx, builder: BuilderId, name: QName, type_id: i32) -> TypeId {
    let fullname = name.to_java_string(cx.sema, cx.atoms);
    match cx.user_defined(fullname) {
        None => {
            let t = new_type_value(cx, builder, name, type_id);
            cx.set_user_defined(fullname, t);
            cx.sema.type_data_mut(t).resolved = true;
            t
        }
        Some(t) => {
            // Set early: clearInstance calls Builder.build, which can call
            // back into this type.
            cx.sema.type_data_mut(t).resolved = true;
            crate::object::clear_instance(cx, t.0, builder, None, fullname, false);
            let td = cx.sema.type_data_mut(t);
            td.type_id = type_id;
            // The prototype is kept (the object value is reused).
            td.qname = name;
            td.baseclass = None;
            let tis = [td.default_ti, td.nonnullable_ti, td.nullable_ti];
            cx.sema.objects[t.0].ty = None;
            for ti in tis.into_iter().flatten() {
                cx.sema.type_infos[ti].clear_instance();
            }
            t
        }
    }
}

/// The `TypeValue` for a name, creating an unresolved placeholder if needed
/// (used by AbcParser for forward references).
// java: TypeValue.java:104 getTypeValue(Context, QName)
pub fn get_type_value(cx: &mut Cx, name: &QName) -> TypeId {
    let fullname = name.to_java_string(cx.sema, cx.atoms);
    if let Some(t) = cx.user_defined(fullname) {
        return t;
    }
    let mut ty = None;
    if let Some(params) = &name.type_params
        && cx.atoms.str(name.name) == "Vector"
    {
        let indexed_name = params
            .first()
            .expect("asc: IndexOutOfBounds: Vector name without a type parameter");
        let indexed_full = indexed_name.to_java_string(cx.sema, cx.atoms);
        let indexed_type = if cx.is_builtin(indexed_full) {
            cx.builtin(indexed_full)
                .expect("asc: isBuiltin implies builtin")
        } else {
            get_type_value(cx, indexed_name)
        };
        ty = get_parameterized_type(cx.sema, indexed_type, fullname);
        if ty.is_none() {
            let t = new_type_value_unresolved(cx, name.clone());
            cx.sema.type_data_mut(t).indexed_type = Some(indexed_type);
            add_parameterized_type(cx.sema, indexed_type, fullname, t);
            ty = Some(t);
        }
    }
    let t = match ty {
        Some(t) => t,
        None => new_type_value_unresolved(cx, name.clone()),
    };
    cx.set_user_defined(fullname, t);
    t
}

/// `new TypeValue(cx, builder, name, type_id)`: allocates the object and runs
/// `clearInstance` (which calls `builder.build`).
///
/// Java runs `builder.build` from the `ObjectValue` constructor, before the
/// `TypeValue` field initialisers and constructor body: during `build` the
/// type has `type_id == 0`, `name == ""`, and afterwards the initialisers
/// reset `is_nullable` and the cached type infos.
// java: TypeValue.java:155 TypeValue(Context, Builder, QName, int)
pub fn new_type_value(cx: &mut Cx, builder: BuilderId, name: QName, type_id: i32) -> TypeId {
    let ob = cx
        .sema
        .objects
        .push(crate::value::ObjectValue::new(crate::value::ObjKind::Type(
            Box::new(TypeData::new(name.clone(), 0)),
        )));
    let t = TypeId(ob);
    crate::object::clear_instance(cx, ob, builder, None, Atom::EMPTY, false);
    // Field initialisers (after the super constructor).
    {
        let td = cx.sema.type_data_mut(t);
        td.default_ti = None;
        td.nullable_ti = None;
        td.nonnullable_ti = None;
        td.is_nullable = true;
    }
    // Constructor body.
    let full = name.to_java_string(cx.sema, cx.atoms);
    let td = cx.sema.type_data_mut(t);
    td.type_id = type_id;
    td.prototype = None;
    td.qname = name;
    td.baseclass = None;
    td.resolved = false;
    let o = &mut cx.sema.objects[ob];
    o.ty = None;
    o.name = full;
    t
}

/// The private placeholder constructor `TypeValue(Context, QName)`:
/// `super((TypeValue) null)`, so no builder, no type and an empty
/// `ObjectValue.name`.
// java: TypeValue.java:167 TypeValue(Context, QName)
pub fn new_type_value_unresolved(cx: &mut Cx, name: QName) -> TypeId {
    let ob = cx
        .sema
        .objects
        .push(crate::value::ObjectValue::new(crate::value::ObjKind::Type(
            Box::new(TypeData::new(name, 0)),
        )));
    TypeId(ob)
}

/// `TypeValue.getType(cx)` (always `typeType`'s default info).
// java: TypeValue.java:174 getType(Context)
pub fn get_type(cx: &mut Cx, t: TypeId) -> TypeInfoId {
    let _ = t;
    let tt = cx.type_type();
    get_default_type_info(cx.sema, tt)
}

/// `TypeValue.toString()`: the qualified name, or `""`.
// java: TypeValue.java:191 toString()
pub fn to_java_string(sema: &Sema, atoms: &mut Interner, t: TypeId) -> Atom {
    sema.type_data(t).qname.to_java_string(sema, atoms)
}

/// `type == null` is the `*` type.
// java: TypeValue.java:196 includes(Context, TypeValue)
pub fn includes(cx: &mut Cx, t: TypeId, other: Option<TypeId>) -> bool {
    if t == cx.no_type() {
        return true;
    }
    if !cx.sema.type_data(t).resolved {
        resolve(cx, t);
    }
    if !crate::object::is_interface(cx.sema, t.0) {
        let mut ty = other;
        while let Some(o) = ty {
            if o == t {
                return true;
            }
            ty = cx.sema.type_data(o).baseclass;
        }
    } else if let Some(o) = other {
        // `other == null` is the `*` type.
        let sema = &*cx.sema;
        for proto in crate::walkers::InterfaceWalker::new(sema, o.0, true) {
            let ti = sema.objects[proto]
                .ty
                .expect("asc: NPE: interface prototype without a type");
            if sema.type_infos[ti].get_type_value() == t {
                return true;
            }
        }
    }
    false
}

// java: TypeValue.java:242 getPrintableName()
pub fn get_printable_name(sema: &Sema, t: TypeId) -> Atom {
    sema.type_data(t).qname.name
}

// java: TypeValue.java:246 isNumeric(Context)
pub fn is_numeric(cx: &mut Cx, t: TypeId) -> bool {
    is_numeric_type(cx, Some(t))
}

/// Created on first use with the type's nullability *at that moment*.
// java: TypeValue.java:259 getDefaultTypeInfo()
pub fn get_default_type_info(sema: &mut Sema, t: TypeId) -> TypeInfoId {
    if let Some(ti) = sema.type_data(t).default_ti {
        return ti;
    }
    let td = sema.type_data(t);
    let info = TypeInfo::new(Some(t), td.prototype, td.is_nullable, true);
    let ti = sema.type_infos.push(info);
    sema.type_data_mut(t).default_ti = Some(ti);
    ti
}

/// Also creates the `ObjectValueWrapper` nullable prototype (DESIGN.md §0.3)
/// whenever the info's prototype is still the type's own prototype.
// java: TypeValue.java:266 getTypeInfo(boolean)
pub fn get_type_info(sema: &mut Sema, t: TypeId, nullable: bool) -> TypeInfoId {
    let td = sema.type_data(t);
    let cached = if nullable {
        td.nullable_ti
    } else {
        td.nonnullable_ti
    };
    let ti = match cached {
        Some(ti) => ti,
        None => {
            let info = TypeInfo::new(Some(t), td.prototype, nullable, false);
            let ti = sema.type_infos.push(info);
            let td = sema.type_data_mut(t);
            if nullable {
                td.nullable_ti = Some(ti);
            } else {
                td.nonnullable_ti = Some(ti);
            }
            ti
        }
    };
    let prototype = sema.type_data(t).prototype;
    if ti_get_prototype(sema, ti) == prototype {
        // A dummy prototype object for the new TypeInfo to point to.
        let proto = prototype.expect("asc: NPE: getTypeInfo on a type without a prototype");
        let w = crate::object::new_wrapper(sema, proto);
        sema.objects[w].builder = sema.objects[proto].builder;
        sema.objects[w].ty = Some(ti);
        sema.type_infos[ti].prototype = Some(w);
    }
    ti
}

// java: TypeValue.java:294 addParameterizedType(String, TypeValue)
pub fn add_parameterized_type(sema: &mut Sema, t: TypeId, name: Atom, ty: TypeId) {
    sema.type_data_mut(t)
        .parameterized
        .get_or_insert_with(Default::default)
        .insert(name, ty);
}

// java: TypeValue.java:304 getParameterizedType(String)
pub fn get_parameterized_type(sema: &Sema, t: TypeId, name: Atom) -> Option<TypeId> {
    sema.type_data(t)
        .parameterized
        .as_ref()
        .and_then(|m| m.get(&name).copied())
}

/// `this.builder.is_final = uninstantiated_type.builder.is_final`.
// java: TypeValue.java:322 copyInstantiationData(TypeValue)
pub fn copy_instantiation_data(sema: &mut Sema, t: TypeId, uninstantiated: TypeId) {
    let from = sema.objects[uninstantiated.0]
        .builder
        .expect("asc: NPE: uninstantiated type without a builder");
    let to = sema.objects[t.0]
        .builder
        .expect("asc: NPE: instantiated type without a builder");
    sema.builders[to].c.is_final = sema.builders[from].c.is_final;
}

/// Instantiates an unresolved `Vector.<T>` placeholder from AbcParser.
// java: TypeValue.java:359 resolve(Context)
pub fn resolve(cx: &mut Cx, t: TypeId) -> bool {
    if cx.sema.type_data(t).resolved {
        return true;
    }
    let td = cx.sema.type_data(t);
    if td.indexed_type.is_some() && td.qname.is_parameterized() {
        let pname = td.qname.clone();
        instantiate_parameterized_type(cx, &pname);
    }
    cx.sema.type_data(t).resolved
}

/// Instantiate `Vector.<T>`: define the type, build class and instance, copy
/// the slots of `Vector.<*>` (`FlowAnalyzer.inheritClassSlotsStatic`).
// java: TypeValue.java:385 instantiateParameterizedType(Context, ParameterizedName)
pub fn instantiate_parameterized_type(cx: &mut Cx, pname: &QName) -> TypeId {
    let cframe = get_type_value(cx, pname);
    if cx.sema.type_data(cframe).resolved {
        return cframe;
    }
    let full = pname.to_java_string(cx.sema, cx.atoms);
    let prot_ns = cx.get_namespace(full, NsKind::Protected);
    let static_prot_ns = cx.get_namespace(full, NsKind::StaticProtected);

    // This should fill in this type.
    let cbui = cx.sema.new_builder(crate::builder::class::new(
        pname.clone(),
        Some(prot_ns),
        Some(static_prot_ns),
    ));
    let cframe = define_type_value(cx, cbui, pname.clone(), crate::runtime::TYPE_OBJECT);
    let tt = cx.type_type();
    let tt_ti = get_default_type_info(cx.sema, tt);
    cx.sema.objects[cframe.0].ty = Some(tt_ti);
    let ibui = cx
        .sema
        .new_builder(crate::builder::instance::new(pname.clone()));
    let iframe = crate::object::new_built(cx, ibui, Some(cframe));
    cx.sema.type_data_mut(cframe).prototype = Some(iframe);

    // TODO (Java): allow for other parameterized types some day.
    let uninstantiated_generic = cx.vector_obj_type();
    let _ = uninstantiated_generic;
    // FlowAnalyzer.inheritClassSlotsStatic(cframe, iframe, uninstantiated_generic, cx)
    // then cframe.copyInstantiationData(uninstantiated_generic): the FA helper
    // is owned by WP F5 and not ported yet.
    asc_abc::unported_panic!(
        "FlowAnalyzer.java:5121 inheritClassSlotsStatic(TypeValue, ObjectValue, TypeValue, Context) (from TypeValue.instantiateParameterizedType)"
    )
}

// Not ported: `TypeValue.init()/clear()` (empty statics), `build(Context,
// ObjectValue)` (empty), `proto()` (returns null: handled in
// `object::proto`), `isDynamic()` (returns false: handled in
// `object::is_dynamic`), `getTypeId()` (field `type_id`), the copy
// constructor and `copyType()` (Flex symbol table only). The `hasName`,
// `hasNameUnqualified` and `hasNames` overrides (resolve first) are arms of
// the dispatchers in `crate::object`.

impl Sema {
    /// Checked view: `o` must be a `TypeValue` (else an ICE, like Java's
    /// `ClassCastException`).
    // java: n/a — checked cast `(TypeValue) o`
    pub fn as_type(&self, o: ObjId) -> TypeId {
        match self.objects[o].type_data() {
            Some(_) => TypeId(o),
            None => panic!("asc: {o:?} is not a TypeValue"),
        }
    }

    /// `o instanceof TypeValue ? (TypeValue) o : null`.
    // java: n/a — `instanceof TypeValue`
    pub fn try_type(&self, o: ObjId) -> Option<TypeId> {
        self.objects[o].type_data().map(|_| TypeId(o))
    }

    // java: n/a — field access `((TypeValue) t).…`
    pub fn type_data(&self, t: TypeId) -> &crate::types::TypeData {
        self.objects[t.0]
            .type_data()
            .expect("asc: TypeId always names a TypeValue")
    }

    // java: n/a — field access `((TypeValue) t).…`
    pub fn type_data_mut(&mut self, t: TypeId) -> &mut crate::types::TypeData {
        self.objects[t.0]
            .type_data_mut()
            .expect("asc: TypeId always names a TypeValue")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::namespace::NsKind;
    use crate::session::{Options, Session};
    use std::path::PathBuf;

    fn session() -> (Session, crate::idx::FileId) {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("t.as"));
        (sess, f)
    }

    fn named_ns(cx: &mut Cx, name: &str) -> crate::namespace::NsId {
        let n = cx.sema.new_namespace(NsKind::Public);
        cx.sema.objects[n.obj()].name = cx.atoms.intern(name);
        n
    }

    fn qn(cx: &mut Cx, ns: Option<crate::namespace::NsId>, name: &str) -> QName {
        QName::new(ns, cx.atoms.intern(name))
    }

    #[test]
    fn qname_and_parameterized_name_strings() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let pkg = named_ns(&mut cx, "flash.display");
        let public = named_ns(&mut cx, "");
        let vec_ns = named_ns(&mut cx, "__AS3__.vec");
        let sprite = qn(&mut cx, Some(pkg), "Sprite");
        let int = qn(&mut cx, Some(public), "int");
        let s = sprite.to_java_string(cx.sema, cx.atoms);
        assert_eq!(cx.atoms.str(s), "flash.display:Sprite");
        let s = int.to_java_string(cx.sema, cx.atoms);
        assert_eq!(cx.atoms.str(s), "int");
        let bare = qn(&mut cx, None, "x");
        let s = bare.to_java_string(cx.sema, cx.atoms);
        assert_eq!(cx.atoms.str(s), "x");
        let vector = cx.atoms.intern("Vector");
        let v = QName::new_parameterized(vec![sprite.clone()], Some(vec_ns), vector);
        let s = v.to_java_string(cx.sema, cx.atoms);
        assert_eq!(cx.atoms.str(s), "__AS3__.vec:Vector.<flash.display:Sprite>");
        let np = v.get_name_part(cx.sema, cx.atoms);
        assert_eq!(cx.atoms.str(np), "Vector.<flash.display:Sprite>");
        // No separator between several parameters (Java concatenates).
        let two = QName::new_parameterized(vec![sprite, int], Some(public), vector);
        let s = two.to_java_string(cx.sema, cx.atoms);
        assert_eq!(cx.atoms.str(s), "Vector.<flash.display:Spriteint>");
    }

    #[test]
    fn default_type_info_is_lazy_and_captures_nullability() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let name = qn(&mut cx, None, "T");
        let t = new_type_value_unresolved(&mut cx, name);
        cx.sema.type_data_mut(t).is_nullable = false;
        let ti = get_default_type_info(cx.sema, t);
        assert_eq!(get_default_type_info(cx.sema, t), ti);
        let info = &cx.sema.type_infos[ti];
        assert!(info.is_default && !info.is_nullable);
        assert_eq!(info.get_type_value(), t);
        // The unresolved placeholder has no builder and an empty object name.
        assert_eq!(cx.sema.objects[t.obj()].name, Atom::EMPTY);
        assert!(cx.sema.objects[t.obj()].builder.is_none());
        assert!(!cx.sema.type_data(t).resolved);
    }

    #[test]
    fn explicit_type_info_gets_a_wrapper_prototype_once() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let name = qn(&mut cx, None, "T");
        let t = new_type_value_unresolved(&mut cx, name);
        let proto = crate::object::new_plain(cx.sema);
        let bui = cx.sema.new_builder(crate::builder::Builder::new(
            crate::builder::BuilderKind::Ordinary,
        ));
        cx.sema.objects[proto].builder = Some(bui);
        cx.sema.type_data_mut(t).prototype = Some(proto);
        let ti = get_type_info(cx.sema, t, true);
        let w = ti_get_prototype(cx.sema, ti).expect("wrapper prototype");
        assert_ne!(w, proto);
        assert!(matches!(cx.sema.objects[w].kind, crate::value::ObjKind::Wrapper(p) if p == proto));
        assert_eq!(cx.sema.objects[w].builder, Some(bui));
        assert_eq!(cx.sema.objects[w].ty, Some(ti));
        let n = cx.sema.objects.len();
        assert_eq!(get_type_info(cx.sema, t, true), ti);
        assert_eq!(cx.sema.objects.len(), n);
        let non = get_type_info(cx.sema, t, false);
        assert_ne!(non, ti);
        assert!(!cx.sema.type_infos[non].is_nullable && !cx.sema.type_infos[non].is_default);
        // The default info keeps the type's own prototype.
        let d = get_default_type_info(cx.sema, t);
        assert_eq!(ti_get_prototype(cx.sema, d), Some(proto));
    }

    #[test]
    fn type_info_name_cache_depends_on_the_first_overload() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let name = qn(&mut cx, None, "T");
        let t = new_type_value_unresolved(&mut cx, name.clone());
        cx.sema.statics.es4_nullability = true;
        let a = cx
            .sema
            .type_infos
            .push(TypeInfo::new(Some(t), None, false, false));
        let b = cx
            .sema
            .type_infos
            .push(TypeInfo::new(Some(t), None, true, false));
        let d = get_default_type_info(cx.sema, t);
        let na = ti_get_name_cx(&mut cx, a);
        assert_eq!(cx.atoms.str(na.name), "T!");
        assert_eq!(ti_get_name(cx.sema, a), na);
        // getName() first caches the plain name.
        assert_eq!(ti_get_name(cx.sema, b), name);
        assert_eq!(ti_get_name_cx(&mut cx, b), name);
        assert_eq!(ti_get_name_cx(&mut cx, d), name);
    }

    #[test]
    fn get_type_value_creates_placeholders_and_vector_instances() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let public = named_ns(&mut cx, "");
        let vec_ns = named_ns(&mut cx, "__AS3__.vec");
        let int_name = qn(&mut cx, Some(public), "int");
        let int = new_type_value_unresolved(&mut cx, int_name.clone());
        let int_key = cx.atoms.intern("int");
        cx.sema.statics.builtins.insert(int_key, int);
        let foo = qn(&mut cx, Some(public), "Foo");
        let t = get_type_value(&mut cx, &foo);
        assert_eq!(get_type_value(&mut cx, &foo), t);
        let foo_key = cx.atoms.intern("Foo");
        assert_eq!(cx.user_defined(foo_key), Some(t));
        let vector = cx.atoms.intern("Vector");
        let vname = QName::new_parameterized(vec![int_name], Some(vec_ns), vector);
        let v = get_type_value(&mut cx, &vname);
        assert_eq!(cx.sema.type_data(v).indexed_type, Some(int));
        let full = cx.atoms.intern("__AS3__.vec:Vector.<int>");
        assert_eq!(get_parameterized_type(cx.sema, int, full), Some(v));
        assert_eq!(cx.user_defined(full), Some(v));
    }

    #[test]
    fn includes_walks_the_base_class_chain() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let names = ["*", "A", "B", "C"].map(|n| qn(&mut cx, None, n));
        let [star, a, b, c] = names.map(|n| {
            let t = new_type_value_unresolved(&mut cx, n);
            cx.sema.type_data_mut(t).resolved = true;
            t
        });
        cx.sema.b.no_type = Some(star);
        cx.sema.type_data_mut(b).baseclass = Some(a);
        cx.sema.type_data_mut(c).baseclass = Some(b);
        assert!(includes(&mut cx, a, Some(c)));
        assert!(includes(&mut cx, b, Some(b)));
        assert!(!includes(&mut cx, c, Some(a)));
        assert!(!includes(&mut cx, a, None));
        assert!(includes(&mut cx, star, None));
        let (ta, tc) = (
            get_default_type_info(cx.sema, a),
            get_default_type_info(cx.sema, c),
        );
        assert!(ti_includes(&mut cx, ta, tc));
        assert!(!ti_includes(&mut cx, tc, ta));
    }
}
