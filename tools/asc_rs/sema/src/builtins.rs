// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of the well-known objects of ObjectValue.java (statics) and ContextStatics.java (`_xxxType` caches)
//!
//! Two groups (DESIGN.md §2.10 "Statics"):
//! - the `ObjectValue` statics (`undefinedValue`, `nullValue`, the attribute
//!   marker objects, …), created eagerly by [`Builtins::new`] exactly as
//!   `ObjectValue.init()` does; they allocate no slot ids;
//! - the `ContextStatics` caches behind `cx.publicNamespace()`,
//!   `cx.noType()`, `cx.booleanType()`, …, created **lazily, on first
//!   call**, by the `Cx` accessors. Their creation runs builders that
//!   allocate slot ids and disp ids, so the first-call order is
//!   byte-deciding (GlobalBuilder.build forces it). Hence `Option`s.
//!
//! The lazy creation bodies are the free functions below; the `Cx`
//! accessors (`crate::cx`) return the cached object or call them.
//!
//! ORDERING: mirrors ObjectValue.init() and the lazy Context.xxxType()
//! accessors; do not reorder. Owner of the lazy creation: WP D2.

use crate::builder;
use crate::cx::Cx;
use crate::idx::{Atom, IndexVec, Interner, LookupMap, ObjId};
use crate::namespace::{NsId, NsKind, new_namespace_value};
use crate::object;
use crate::runtime::*;
use crate::session::{Sema, Statics};
use crate::types::{self, TypeId};
use crate::value::{ObjKind, ObjectValue, QName};

/// Well-known objects of one session.
#[derive(Clone, Debug)]
pub struct Builtins {
    // ---- ObjectValue statics (eager, ObjectValue.init() order) ----
    /// `ObjectValue.undefinedValue`
    pub undefined: ObjId,
    /// `ObjectValue.nullValue`
    pub null: ObjId,
    /// `ObjectValue.enumerableNamespace` (a plain object, not a namespace)
    pub enumerable_namespace: ObjId,
    /// `ObjectValue.labelNamespace` (private, name `"label namespace"`)
    pub label_namespace: NsId,
    /// `ObjectValue.loopLabelNamespace` (private, name `"loop label namespace name"`)
    pub loop_label_namespace: NsId,
    /// `ObjectValue.objectPrototype`
    pub object_prototype: ObjId,
    /// `ObjectValue.internalNamespace` (a plain object)
    pub internal_namespace: ObjId,
    /// `ObjectValue.intrinsicAttribute`
    pub intrinsic_attribute: ObjId,
    /// `ObjectValue.intrinsicNamespace`
    pub intrinsic_namespace: ObjId,
    /// `ObjectValue.staticAttribute`
    pub static_attribute: ObjId,
    /// `ObjectValue.dynamicAttribute`
    pub dynamic_attribute: ObjId,
    /// `ObjectValue.finalAttribute`
    pub final_attribute: ObjId,
    /// `ObjectValue.virtualAttribute`
    pub virtual_attribute: ObjId,
    /// `ObjectValue.overrideAttribute`
    pub override_attribute: ObjId,
    /// `ObjectValue.nativeAttribute`
    pub native_attribute: ObjId,

    // ---- ContextStatics caches (lazy, see module docs) ----
    /// `_publicNamespace`
    pub public_namespace: Option<NsId>,
    /// `_AS3Namespace`
    pub as3_namespace: Option<NsId>,
    /// `_anyNamespace`
    pub any_namespace: Option<NsId>,
    /// `_noType` (`*`)
    pub no_type: Option<TypeId>,
    /// `_objectType`
    pub object_type: Option<TypeId>,
    /// `_arrayType`
    pub array_type: Option<TypeId>,
    /// `_voidType`
    pub void_type: Option<TypeId>,
    /// `_nullType`
    pub null_type: Option<TypeId>,
    /// `_booleanType`
    pub boolean_type: Option<TypeId>,
    /// `_stringType`
    pub string_type: Option<TypeId>,
    /// `_typeType` (`Class`)
    pub type_type: Option<TypeId>,
    /// `_functionType`
    pub function_type: Option<TypeId>,
    /// `_intType`
    pub int_type: Option<TypeId>,
    /// `_uintType`
    pub uint_type: Option<TypeId>,
    /// `_doubleType`
    pub double_type: Option<TypeId>,
    /// `_numberType`
    pub number_type: Option<TypeId>,
    /// `_decimalType` (only with `es4_numerics`; unsupported)
    pub decimal_type: Option<TypeId>,
    /// `_xmlType`
    pub xml_type: Option<TypeId>,
    /// `_xmlListType`
    pub xml_list_type: Option<TypeId>,
    /// `_regExpType`
    pub reg_exp_type: Option<TypeId>,
    /// `_vectorType`
    pub vector_type: Option<TypeId>,
    /// `_vectorObjType` (`Vector.<*>`)
    pub vector_obj_type: Option<TypeId>,
    /// `_booleanTrue`
    pub boolean_true: Option<ObjId>,
    /// `_booleanFalse`
    pub boolean_false: Option<ObjId>,
}

impl Builtins {
    /// `ObjectValue.init()`: allocate the static objects in Java order.
    // java: ObjectValue.java:93 init()
    pub fn new(objects: &mut IndexVec<ObjId, ObjectValue>, atoms: &mut Interner) -> Self {
        let mut plain = || objects.push(ObjectValue::new(ObjKind::Plain));
        let undefined = plain();
        let null = plain();
        let enumerable_namespace = plain();

        let mut label = new_namespace_value(NsKind::Private);
        label.name = atoms.intern("label namespace");
        let label_namespace = NsId(objects.push(label));
        let mut loop_label = new_namespace_value(NsKind::Private);
        loop_label.name = atoms.intern("loop label namespace name");
        let loop_label_namespace = NsId(objects.push(loop_label));

        let mut plain = || objects.push(ObjectValue::new(ObjKind::Plain));
        Builtins {
            undefined,
            null,
            enumerable_namespace,
            label_namespace,
            loop_label_namespace,
            object_prototype: plain(),
            internal_namespace: plain(),
            intrinsic_attribute: plain(),
            intrinsic_namespace: plain(),
            static_attribute: plain(),
            dynamic_attribute: plain(),
            final_attribute: plain(),
            virtual_attribute: plain(),
            override_attribute: plain(),
            native_attribute: plain(),
            public_namespace: None,
            as3_namespace: None,
            any_namespace: None,
            no_type: None,
            object_type: None,
            array_type: None,
            void_type: None,
            null_type: None,
            boolean_type: None,
            string_type: None,
            type_type: None,
            function_type: None,
            int_type: None,
            uint_type: None,
            double_type: None,
            number_type: None,
            decimal_type: None,
            xml_type: None,
            xml_list_type: None,
            reg_exp_type: None,
            vector_type: None,
            vector_obj_type: None,
            boolean_true: None,
            boolean_false: None,
        }
    }
}

// ---- ContextStatics.getNamespace ----

/// The interned namespace object for `(name, kind)`: one per name in each
/// of the five kind tables (protected, static protected, internal and
/// private have their own; public and explicit share one). A new one gets
/// `name` both as its name and as its compile-time value. The API version
/// mark is stripped from `name` first.
// java: ContextStatics.java:386 getNamespace(String, byte)
pub fn get_namespace(cx: &mut Cx, name: Atom, ns_kind: NsKind) -> NsId {
    let name = crate::cx::strip_version(cx.atoms, name);
    get_namespace_unversioned(cx.sema, name, ns_kind)
}

/// [`get_namespace`] for a `name` that carries no API version mark (so
/// stripping it needs no interner), e.g. `""` for `AS3Namespace()` while
/// the parser holds the interner.
// java: ContextStatics.java:386 getNamespace(String, byte) (after stripVersion)
pub fn get_namespace_unversioned(sema: &mut Sema, name: Atom, ns_kind: NsKind) -> NsId {
    if let Some(&val) = namespace_map(&mut sema.statics, ns_kind).get(&name) {
        return val;
    }
    let val = sema.new_namespace(ns_kind);
    object::set_value(sema, val.obj(), name); // to indicate that this is a ct const value
    sema.objects[val.obj()].name = name;
    namespace_map(&mut sema.statics, ns_kind).insert(name, val);
    val
}

/// The table `getNamespace` interns a namespace of `ns_kind` in.
// java: n/a — the `switch (ns_kind)` of ContextStatics.getNamespace
fn namespace_map(statics: &mut Statics, ns_kind: NsKind) -> &mut LookupMap<Atom, NsId> {
    match ns_kind {
        NsKind::Internal => &mut statics.internal_namespaces,
        NsKind::Private => &mut statics.private_namespaces,
        NsKind::Protected => &mut statics.protected_namespaces,
        NsKind::StaticProtected => &mut statics.static_protected_namespaces,
        NsKind::Public | NsKind::Explicit => &mut statics.namespaces,
    }
}

// ---- lazy namespaces (Context.publicNamespace() …) ----

// java: Context.java:1011 publicNamespace()
pub fn public_namespace(cx: &mut Cx) -> NsId {
    if let Some(ns) = cx.sema.b.public_namespace {
        return ns;
    }
    let ns = get_namespace(cx, Atom::EMPTY, NsKind::Public);
    cx.sema.b.public_namespace = Some(ns);
    ns
}

/// QUIRK: the same object as the public namespace (`getNamespace("")`).
// java: Context.java:1020 AS3Namespace()
pub fn as3_namespace(cx: &mut Cx) -> NsId {
    if let Some(ns) = cx.sema.b.as3_namespace {
        return ns;
    }
    let ns = get_namespace(cx, Atom::EMPTY, NsKind::Public);
    cx.sema.b.as3_namespace = Some(ns);
    ns
}

// java: Context.java:1029 anyNamespace()
pub fn any_namespace(cx: &mut Cx) -> NsId {
    if let Some(ns) = cx.sema.b.any_namespace {
        return ns;
    }
    let star = cx.atoms.intern("*");
    let ns = get_namespace(cx, star, NsKind::Public);
    cx.sema.b.any_namespace = Some(ns);
    ns
}

// ---- lazy types (Context.noType() …) ----

/// Which `Builtins` cache a builtin type goes into.
type TypeField = fn(&mut Builtins) -> &mut Option<TypeId>;

/// The common body of the `Context.xxxType()` accessors: the class object
/// (`TypeValue` built by a `ClassBuilder` with the type's protected and
/// static protected namespaces) is cached first, then `between` runs (only
/// `doubleType` uses it), then the prototype is built by an
/// `InstanceBuilder`. Returns the type, its `QName.toString()` and its
/// prototype.
// java: n/a — the shared body of Context.java:1038–1331 (noType … vectorObjType)
fn new_builtin_type(
    cx: &mut Cx,
    field: TypeField,
    ns: NsId,
    name: &str,
    type_id: i32,
    between: impl FnOnce(&mut Cx, TypeId),
) -> (TypeId, Atom, ObjId) {
    let name = cx.atoms.intern(name);
    let qname = QName::new(Some(ns), name);
    let qname_str = qname.to_java_string(cx.sema, cx.atoms);
    let protected_namespace = get_namespace(cx, qname_str, NsKind::Protected);
    let static_protected_namespace = get_namespace(cx, qname_str, NsKind::StaticProtected);
    let class_builder = cx.sema.new_builder(builder::class::new(
        qname.clone(),
        Some(protected_namespace),
        Some(static_protected_namespace),
    ));
    let ty = types::new_type_value(cx, class_builder, qname.clone(), type_id);
    *field(&mut cx.sema.b) = Some(ty);
    between(cx, ty);
    let instance_builder = cx.sema.new_builder(builder::instance::new(qname));
    let prototype = object::new_built(cx, instance_builder, Some(ty));
    cx.sema.type_data_mut(ty).prototype = Some(prototype);
    (ty, qname_str, prototype)
}

/// The usual accessor: a public type registered in `builtins` by its
/// simple name.
// java: n/a — the shape of most Context.xxxType() accessors
fn public_builtin_type(cx: &mut Cx, field: TypeField, name: &str, type_id: i32) -> TypeId {
    if let Some(t) = *field(&mut cx.sema.b) {
        return t;
    }
    let ns = public_namespace(cx);
    let (ty, _, _) = new_builtin_type(cx, field, ns, name, type_id, |_, _| {});
    let key = cx.atoms.intern(name);
    cx.sema.statics.builtins.insert(key, ty);
    ty
}

/// `*`; its prototype's builder is dynamic (there is no class definition).
// java: Context.java:1038 noType()
pub fn no_type(cx: &mut Cx) -> TypeId {
    if let Some(t) = cx.sema.b.no_type {
        return t;
    }
    let ns = public_namespace(cx);
    let (ty, _, prototype) =
        new_builtin_type(cx, |b| &mut b.no_type, ns, "*", TYPE_NONE, |_, _| {});
    let key = cx.atoms.intern("*");
    cx.sema.statics.builtins.insert(key, ty);
    let pb = cx.sema.objects[prototype]
        .builder
        .expect("asc: a built prototype has a builder");
    cx.sema.builders[pb].c.is_dynamic = true; // do this here since there is no class definition
    ty
}

// java: Context.java:1054 objectType()
pub fn object_type(cx: &mut Cx) -> TypeId {
    public_builtin_type(cx, |b| &mut b.object_type, "Object", TYPE_OBJECT)
}

// java: Context.java:1069 arrayType()
pub fn array_type(cx: &mut Cx) -> TypeId {
    public_builtin_type(cx, |b| &mut b.array_type, "Array", TYPE_ARRAY)
}

/// Its prototype's value is `"undefined"`.
// java: Context.java:1084 voidType()
pub fn void_type(cx: &mut Cx) -> TypeId {
    valued_builtin_type(cx, |b| &mut b.void_type, "void", TYPE_VOID, "undefined")
}

/// Its prototype's value is `"null"`.
// java: Context.java:1100 nullType()
pub fn null_type(cx: &mut Cx) -> TypeId {
    valued_builtin_type(cx, |b| &mut b.null_type, "Null", TYPE_NULL, "null")
}

/// `voidType`/`nullType`: the prototype also gets a compile-time value.
// java: n/a — the shape of Context.voidType()/nullType()
fn valued_builtin_type(
    cx: &mut Cx,
    field: TypeField,
    name: &str,
    type_id: i32,
    value: &str,
) -> TypeId {
    if let Some(t) = *field(&mut cx.sema.b) {
        return t;
    }
    let ns = public_namespace(cx);
    let (ty, _, prototype) = new_builtin_type(cx, field, ns, name, type_id, |_, _| {});
    let value = cx.atoms.intern(value);
    object::set_value(cx.sema, prototype, value);
    let key = cx.atoms.intern(name);
    cx.sema.statics.builtins.insert(key, ty);
    ty
}

// java: Context.java:1116 booleanType()
pub fn boolean_type(cx: &mut Cx) -> TypeId {
    public_builtin_type(cx, |b| &mut b.boolean_type, "Boolean", TYPE_BOOLEAN)
}

// java: Context.java:1131 stringType()
pub fn string_type(cx: &mut Cx) -> TypeId {
    public_builtin_type(cx, |b| &mut b.string_type, "String", TYPE_STRING)
}

/// `Class`.
// java: Context.java:1146 typeType()
pub fn type_type(cx: &mut Cx) -> TypeId {
    public_builtin_type(cx, |b| &mut b.type_type, "Class", TYPE_TYPE)
}

// java: Context.java:1161 functionType()
pub fn function_type(cx: &mut Cx) -> TypeId {
    public_builtin_type(cx, |b| &mut b.function_type, "Function", TYPE_FUNCTION)
}

// java: Context.java:1176 intType()
pub fn int_type(cx: &mut Cx) -> TypeId {
    public_builtin_type(cx, |b| &mut b.int_type, "int", TYPE_INT)
}

// java: Context.java:1191 uintType()
pub fn uint_type(cx: &mut Cx) -> TypeId {
    public_builtin_type(cx, |b| &mut b.uint_type, "uint", TYPE_UINT)
}

/// `Number` (type id `TYPE_double`).
// java: Context.java:1206 numberType()
pub fn number_type(cx: &mut Cx) -> TypeId {
    public_builtin_type(cx, |b| &mut b.number_type, "Number", TYPE_DOUBLE)
}

/// `Number` unless `es4_numerics` (then a separate `double` type whose base
/// class is `Object`).
// java: Context.java:1222 doubleType()
pub fn double_type(cx: &mut Cx) -> TypeId {
    if !cx.sema.statics.es4_numerics {
        // to deal with old Global.abc files without double defined.
        return number_type(cx);
    }
    if let Some(t) = cx.sema.b.double_type {
        return t;
    }
    let ns = public_namespace(cx);
    let (ty, _, _) = new_builtin_type(
        cx,
        |b| &mut b.double_type,
        ns,
        "double",
        TYPE_DOUBLE,
        |cx, ty| {
            let object = object_type(cx);
            cx.sema.type_data_mut(ty).baseclass = Some(object); // since this is not in older Global.abc
        },
    );
    let key = cx.atoms.intern("double");
    cx.sema.statics.builtins.insert(key, ty);
    ty
}

/// `None` unless `es4_numerics` (decimal itself is unsupported, DESIGN §1).
// java: Context.java:1240 decimalType()
pub fn decimal_type(cx: &mut Cx) -> Option<TypeId> {
    // leave null unless es4_numerics
    if cx.sema.b.decimal_type.is_none() && cx.sema.statics.es4_numerics {
        public_builtin_type(cx, |b| &mut b.decimal_type, "decimal", TYPE_DECIMAL);
    }
    cx.sema.b.decimal_type
}

// java: Context.java:1256 xmlType()
pub fn xml_type(cx: &mut Cx) -> TypeId {
    public_builtin_type(cx, |b| &mut b.xml_type, "XML", TYPE_XML)
}

/// Type id `TYPE_object`.
// java: Context.java:1271 regExpType()
pub fn reg_exp_type(cx: &mut Cx) -> TypeId {
    public_builtin_type(cx, |b| &mut b.reg_exp_type, "RegExp", TYPE_OBJECT)
}

// java: Context.java:1286 xmlListType()
pub fn xml_list_type(cx: &mut Cx) -> TypeId {
    public_builtin_type(cx, |b| &mut b.xml_list_type, "XMLList", TYPE_XML)
}

/// `__AS3__.vec:Vector`, parameterized; registered under its qualified name.
// java: Context.java:1301 vectorType()
pub fn vector_type(cx: &mut Cx) -> TypeId {
    if let Some(t) = cx.sema.b.vector_type {
        return t;
    }
    let vec = cx.atoms.intern("__AS3__.vec");
    let ns = get_namespace(cx, vec, NsKind::Public);
    let (ty, qname_str, _) = new_builtin_type(
        cx,
        |b| &mut b.vector_type,
        ns,
        "Vector",
        TYPE_OBJECT,
        |_, _| {},
    );
    cx.sema.type_data_mut(ty).is_parameterized = true;
    cx.sema.statics.builtins.insert(qname_str, ty);
    ty
}

/// `Vector$object` in the internal `__AS3__.vec` namespace (`Vector.<*>`);
/// registered under its qualified name.
// java: Context.java:1317 vectorObjType()
pub fn vector_obj_type(cx: &mut Cx) -> TypeId {
    if let Some(t) = cx.sema.b.vector_obj_type {
        return t;
    }
    let vec = cx.atoms.intern("__AS3__.vec");
    let ns = get_namespace(cx, vec, NsKind::Internal);
    let (ty, qname_str, _) = new_builtin_type(
        cx,
        |b| &mut b.vector_obj_type,
        ns,
        "Vector$object",
        TYPE_OBJECT,
        |_, _| {},
    );
    cx.sema.statics.builtins.insert(qname_str, ty);
    ty
}

// java: Context.java:1372 booleanTrue()
pub fn boolean_true(cx: &mut Cx) -> ObjId {
    if let Some(o) = cx.sema.b.boolean_true {
        return o;
    }
    let value = cx.atoms.intern("true");
    let boolean = boolean_type(cx);
    let o = object::new_value(cx.sema, value, Some(boolean));
    cx.sema.b.boolean_true = Some(o);
    o
}

// java: Context.java:1381 booleanFalse()
pub fn boolean_false(cx: &mut Cx) -> ObjId {
    if let Some(o) = cx.sema.b.boolean_false {
        return o;
    }
    let value = cx.atoms.intern("false");
    let boolean = boolean_type(cx);
    let o = object::new_value(cx.sema, value, Some(boolean));
    cx.sema.b.boolean_false = Some(o);
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn init_order_and_label_namespaces() {
        let mut objects = IndexVec::new();
        let mut atoms = Interner::new();
        let b = Builtins::new(&mut objects, &mut atoms);
        assert_eq!(objects.len(), 15);
        assert!(b.undefined < b.null && b.null < b.enumerable_namespace);
        assert!(b.label_namespace.obj() < b.loop_label_namespace.obj());
        assert!(b.loop_label_namespace.obj() < b.object_prototype);
        assert!(
            b.virtual_attribute < b.override_attribute && b.override_attribute < b.native_attribute
        );
        let label = &objects[b.label_namespace.obj()];
        assert_eq!(atoms.str(label.name), "label namespace");
        assert_eq!(label.ns_data().map(|n| n.ns_kind), Some(NsKind::Private));
        assert_eq!(objects[b.undefined].method_info, -1);
    }

    #[test]
    fn abc_version_sets_the_es4_flags() {
        use crate::features::{TARGET_AVM1, TARGET_AVM2};
        use crate::session::Statics;
        let mut s = Statics::new();
        s.set_abc_version(TARGET_AVM1);
        assert!(!s.es4_vectors && !s.es4_numerics && !s.es4_nullability);
        assert_eq!(s.abc_version, TARGET_AVM1);
        s.set_abc_version(TARGET_AVM2);
        assert!(s.es4_vectors && !s.es4_numerics && !s.es4_nullability);
        assert_eq!(s.abc_version, TARGET_AVM2);
        assert_eq!(Statics::get_target_avm(9), TARGET_AVM1);
        assert_eq!(Statics::get_target_avm(10), TARGET_AVM2);
    }
}
