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

// java: TypeInfo.java:72 isNumeric(Context)
pub fn ti_is_numeric(cx: &mut Cx, ti: TypeInfoId) -> bool {
    let _ = (cx, ti);
    asc_abc::unported_panic!("TypeInfo.java:72 isNumeric(Context)")
}

// java: TypeInfo.java:77 getTypeId()
pub fn ti_get_type_id(sema: &Sema, ti: TypeInfoId) -> i32 {
    let _ = (sema, ti);
    asc_abc::unported_panic!("TypeInfo.java:77 getTypeId()")
}

// java: TypeInfo.java:83 includes(Context, TypeInfo)
pub fn ti_includes(cx: &mut Cx, ti: TypeInfoId, other: TypeInfoId) -> bool {
    let _ = (cx, ti, other);
    asc_abc::unported_panic!("TypeInfo.java:83 includes(Context, TypeInfo)")
}

/// `getName()` without a `Context`: the plain type name.
// java: TypeInfo.java:95 getName()
pub fn ti_get_name(sema: &mut Sema, ti: TypeInfoId) -> QName {
    let _ = (sema, ti);
    asc_abc::unported_panic!("TypeInfo.java:95 getName()")
}

/// `getName(Context)`: with `es4_nullability`, non-default infos get a
/// `?`/`!` suffix. Not merged with [`ti_get_name`]: the first call caches
/// the name, so which overload runs first decides the cached value.
// java: TypeInfo.java:104 getName(Context)
pub fn ti_get_name_cx(cx: &mut Cx, ti: TypeInfoId) -> QName {
    let _ = (cx, ti);
    asc_abc::unported_panic!("TypeInfo.java:104 getName(Context)")
}

// java: TypeInfo.java:117 getBuilder()
pub fn ti_get_builder(sema: &Sema, ti: TypeInfoId) -> Option<BuilderId> {
    let _ = (sema, ti);
    asc_abc::unported_panic!("TypeInfo.java:117 getBuilder()")
}

// java: TypeInfo.java:122 getPrototype()
pub fn ti_get_prototype(sema: &mut Sema, ti: TypeInfoId) -> Option<ObjId> {
    let _ = (sema, ti);
    asc_abc::unported_panic!("TypeInfo.java:122 getPrototype()")
}

// java: TypeInfo.java:130 isInterface()
pub fn ti_is_interface(sema: &Sema, ti: TypeInfoId) -> bool {
    let _ = (sema, ti);
    asc_abc::unported_panic!("TypeInfo.java:130 isInterface()")
}

// ---- TypeValue ----

/// Create a new `TypeValue`, or re-init the user-defined one of the same
/// name (keeps every pointer to it valid across recompiles).
// java: TypeValue.java:52 defineTypeValue(Context, Builder, QName, int)
pub fn define_type_value(cx: &mut Cx, builder: BuilderId, name: QName, type_id: i32) -> TypeId {
    let _ = (cx, builder, name, type_id);
    asc_abc::unported_panic!("TypeValue.java:52 defineTypeValue(Context, Builder, QName, int)")
}

/// The `TypeValue` for a name, creating an unresolved placeholder if needed
/// (used by AbcParser for forward references).
// java: TypeValue.java:104 getTypeValue(Context, QName)
pub fn get_type_value(cx: &mut Cx, name: &QName) -> TypeId {
    let _ = (cx, name);
    asc_abc::unported_panic!("TypeValue.java:104 getTypeValue(Context, QName)")
}

/// `new TypeValue(cx, builder, name, type_id)`: allocates the object and runs
/// `clearInstance` (which calls `builder.build`).
// java: TypeValue.java:155 TypeValue(Context, Builder, QName, int)
pub fn new_type_value(cx: &mut Cx, builder: BuilderId, name: QName, type_id: i32) -> TypeId {
    let _ = (cx, builder, name, type_id);
    asc_abc::unported_panic!("TypeValue.java:155 TypeValue(Context, Builder, QName, int)")
}

/// The private placeholder constructor `TypeValue(Context, QName)`.
// java: TypeValue.java:167 TypeValue(Context, QName)
pub fn new_type_value_unresolved(cx: &mut Cx, name: QName) -> TypeId {
    let _ = (cx, name);
    asc_abc::unported_panic!("TypeValue.java:167 TypeValue(Context, QName)")
}

/// `TypeValue.getType(cx)` (always `typeType`'s default info).
// java: TypeValue.java:174 getType(Context)
pub fn get_type(cx: &mut Cx, t: TypeId) -> TypeInfoId {
    let _ = (cx, t);
    asc_abc::unported_panic!("TypeValue.java:174 getType(Context)")
}

/// `TypeValue.toString()`: the qualified name, or `""`.
// java: TypeValue.java:191 toString()
pub fn to_java_string(sema: &Sema, atoms: &mut Interner, t: TypeId) -> Atom {
    let _ = (sema, atoms, t);
    asc_abc::unported_panic!("TypeValue.java:191 toString()")
}

/// `type == null` is the `*` type.
// java: TypeValue.java:196 includes(Context, TypeValue)
pub fn includes(cx: &mut Cx, t: TypeId, other: Option<TypeId>) -> bool {
    let _ = (cx, t, other);
    asc_abc::unported_panic!("TypeValue.java:196 includes(Context, TypeValue)")
}

// java: TypeValue.java:242 getPrintableName()
pub fn get_printable_name(sema: &Sema, t: TypeId) -> Atom {
    let _ = (sema, t);
    asc_abc::unported_panic!("TypeValue.java:242 getPrintableName()")
}

// java: TypeValue.java:246 isNumeric(Context)
pub fn is_numeric(cx: &mut Cx, t: TypeId) -> bool {
    let _ = (cx, t);
    asc_abc::unported_panic!("TypeValue.java:246 isNumeric(Context)")
}

// java: TypeValue.java:259 getDefaultTypeInfo()
pub fn get_default_type_info(sema: &mut Sema, t: TypeId) -> TypeInfoId {
    let _ = (sema, t);
    asc_abc::unported_panic!("TypeValue.java:259 getDefaultTypeInfo()")
}

/// Also creates the `ObjectValueWrapper` nullable prototype (DESIGN.md §0.3).
// java: TypeValue.java:266 getTypeInfo(boolean)
pub fn get_type_info(sema: &mut Sema, t: TypeId, nullable: bool) -> TypeInfoId {
    let _ = (sema, t, nullable);
    asc_abc::unported_panic!("TypeValue.java:266 getTypeInfo(boolean)")
}

// java: TypeValue.java:294 addParameterizedType(String, TypeValue)
pub fn add_parameterized_type(sema: &mut Sema, t: TypeId, name: Atom, ty: TypeId) {
    let _ = (sema, t, name, ty);
    asc_abc::unported_panic!("TypeValue.java:294 addParameterizedType(String, TypeValue)")
}

// java: TypeValue.java:304 getParameterizedType(String)
pub fn get_parameterized_type(sema: &Sema, t: TypeId, name: Atom) -> Option<TypeId> {
    let _ = (sema, t, name);
    asc_abc::unported_panic!("TypeValue.java:304 getParameterizedType(String)")
}

// java: TypeValue.java:322 copyInstantiationData(TypeValue)
pub fn copy_instantiation_data(sema: &mut Sema, t: TypeId, uninstantiated: TypeId) {
    let _ = (sema, t, uninstantiated);
    asc_abc::unported_panic!("TypeValue.java:322 copyInstantiationData(TypeValue)")
}

// java: TypeValue.java:359 resolve(Context)
pub fn resolve(cx: &mut Cx, t: TypeId) -> bool {
    let _ = (cx, t);
    asc_abc::unported_panic!("TypeValue.java:359 resolve(Context)")
}

/// Instantiate `Vector.<T>`: define the type, build class and instance, copy
/// the slots of `Vector.<*>` (`FlowAnalyzer.inheritClassSlotsStatic`).
// java: TypeValue.java:385 instantiateParameterizedType(Context, ParameterizedName)
pub fn instantiate_parameterized_type(cx: &mut Cx, pname: &QName) -> TypeId {
    let _ = (cx, pname);
    asc_abc::unported_panic!(
        "TypeValue.java:385 instantiateParameterizedType(Context, ParameterizedName)"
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
