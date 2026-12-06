// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ObjectValue.java (methods), ObjectValueWrapper.java
//!
//! The `ObjectValue` methods, as free functions over an [`ObjId`]. The data
//! is [`crate::value::ObjectValue`].
//!
//! Conventions (for every function here):
//! - A Java method with a `Context` parameter takes `cx: &mut Cx`; one
//!   without takes `sema: &Sema` / `&mut Sema`.
//! - These are the **virtual** entry points: each body first matches on
//!   the object's [`ObjTag`](crate::value::ObjTag) and routes the
//!   `ObjectValueWrapper` (delegate to the wrapped object), `TypeValue`
//!   (`hasName*` resolve first; `getType`, `proto`, `isDynamic` overrides) and
//!   `NamespaceValue` (`is*`, `getNamespaceKind`, `isConfigNS`) overrides.
//! - Token kinds are Java `int`s (see `crate::reference`).
//!
//! ORDERING: mirrors ObjectValue.addVariableSlot/addMethodSlot/nextSlotID
//! (slot ids) and defineName/defineNames (Names insertion order); do not
//! reorder. Owner of the bodies: WP D1.

use crate::cx::Cx;
use crate::idx::{Atom, BuilderId, NodeId, ObjId, SlotId, TypeInfoId};
use crate::names::Names;
use crate::namespace::{NsId, NsKind};
use crate::session::Sema;
use crate::types::TypeId;
use asc_syntax::ast::NumberUsageId;

// ---- constructors ----

/// `new ObjectValue()`: a plain object in the arena.
// java: ObjectValue.java:170 ObjectValue()
pub fn new_plain(sema: &mut Sema) -> ObjId {
    sema.objects
        .push(crate::value::ObjectValue::new(crate::value::ObjKind::Plain))
}

/// `new ObjectValue(TypeValue type)`: `this.type = type.getDefaultTypeInfo()`.
// java: ObjectValue.java:182 ObjectValue(TypeValue)
pub fn new_typed(sema: &mut Sema, ty: Option<TypeId>) -> ObjId {
    let _ = (sema, ty);
    asc_abc::unported_panic!("ObjectValue.java:182 ObjectValue(TypeValue)")
}

/// `new ObjectValue(String value, TypeValue type)`.
// java: ObjectValue.java:194 ObjectValue(String, TypeValue)
pub fn new_value(sema: &mut Sema, value: Atom, ty: Option<TypeId>) -> ObjId {
    let _ = (sema, value, ty);
    asc_abc::unported_panic!("ObjectValue.java:194 ObjectValue(String, TypeValue)")
}

/// `new ObjectValue(String value, TypeInfo type)`.
// java: ObjectValue.java:207 ObjectValue(String, TypeInfo)
pub fn new_value_ti(sema: &mut Sema, value: Atom, ti: TypeInfoId) -> ObjId {
    let _ = (sema, value, ti);
    asc_abc::unported_panic!("ObjectValue.java:207 ObjectValue(String, TypeInfo)")
}

/// `new ObjectValue(cx, builder, type)`: allocates, then `clearInstance`
/// runs `builder.build(cx, this)` (which may allocate slot ids).
// java: ObjectValue.java:220 ObjectValue(Context, Builder, TypeValue)
pub fn new_built(cx: &mut Cx, builder: BuilderId, ty: Option<TypeId>) -> ObjId {
    let _ = (cx, builder, ty);
    asc_abc::unported_panic!("ObjectValue.java:220 ObjectValue(Context, Builder, TypeValue)")
}

/// `new ObjectValueWrapper(wrapped)`: a fresh plain-default object whose
/// kind is `Wrapper(wrapped)`; callers then set `builder` and `ty`.
// java: ObjectValueWrapper.java:29 ObjectValueWrapper(ObjectValue)
pub fn new_wrapper(sema: &mut Sema, wrapped: ObjId) -> ObjId {
    sema.objects.push(crate::value::ObjectValue::new(
        crate::value::ObjKind::Wrapper(wrapped),
    ))
}

// java: ObjectValue.java:251 clearInstance(Context, Builder, TypeValue, String, boolean)
pub fn clear_instance(
    cx: &mut Cx,
    ob: ObjId,
    builder: BuilderId,
    ty: Option<TypeId>,
    name: Atom,
    save_slot_ids: bool,
) {
    let _ = (cx, ob, builder, ty, name, save_slot_ids);
    asc_abc::unported_panic!(
        "ObjectValue.java:251 clearInstance(Context, Builder, TypeValue, String, boolean)"
    )
}

/// Sets `_proto_` (the class-object `build` call is commented out in Java).
// java: ObjectValue.java:282 initInstance(ObjectValue, TypeValue)
pub fn init_instance(
    sema: &mut Sema,
    ob: ObjId,
    proto_object: Option<ObjId>,
    class_object: Option<TypeId>,
) {
    let _ = class_object;
    sema.objects[ob].proto = proto_object;
}

// ---- names ----

/// Puts slot `-1` for the name (it does not remove the entry).
// java: ObjectValue.java:311 removeName(Context, int, String, ObjectValue) + ObjectValueWrapper.java:35
pub fn remove_name(cx: &mut Cx, ob: ObjId, kind: i32, name: Atom, qualifier: NsId) -> bool {
    let _ = (cx, ob, kind, name, qualifier);
    asc_abc::unported_panic!("ObjectValue.java:311 removeName(Context, int, String, ObjectValue)")
}

// java: ObjectValue.java:324 hasName(Context, int, String, ObjectValue) + TypeValue.java:410 + ObjectValueWrapper.java:40
pub fn has_name(cx: &mut Cx, ob: ObjId, kind: i32, name: Atom, qualifier: NsId) -> bool {
    let _ = (cx, ob, kind, name, qualifier);
    asc_abc::unported_panic!("ObjectValue.java:324 hasName(Context, int, String, ObjectValue)")
}

// java: ObjectValue.java:349 hasNameUnqualified(Context, String, int) + TypeValue.java:418 + ObjectValueWrapper.java:45
pub fn has_name_unqualified(cx: &mut Cx, ob: ObjId, name: Atom, kind: i32) -> bool {
    let _ = (cx, ob, name, kind);
    asc_abc::unported_panic!("ObjectValue.java:349 hasNameUnqualified(Context, String, int)")
}

/// The namespaces of `namespaces` under which `name` is defined, or `None`.
/// Java temporarily replaces the protected namespace *inside the caller's
/// list* while searching the base objects and restores it afterwards, hence
/// `&mut`. The 4-argument overload passes `search_base_objs = true` (R3).
// java: ObjectValue.java:381 hasNames(Context, int, String, Namespaces, boolean) + :376 + TypeValue.java:426 + ObjectValueWrapper.java:49
pub fn has_names(
    cx: &mut Cx,
    ob: ObjId,
    kind: i32,
    name: Atom,
    namespaces: &mut [NsId],
    search_base_objs: bool,
) -> Option<Vec<NsId>> {
    let _ = (cx, ob, kind, name, namespaces, search_base_objs);
    asc_abc::unported_panic!(
        "ObjectValue.java:381 hasNames(Context, int, String, Namespaces, boolean)"
    )
}

/// The slot for `name` (call `has_name` first, as Java requires).
// java: ObjectValue.java:480 get(Context, String, ObjectValue) + ObjectValueWrapper.java:54
pub fn get(cx: &mut Cx, ob: ObjId, name: Atom, qualifier: NsId) -> Option<SlotId> {
    let _ = (cx, ob, name, qualifier);
    asc_abc::unported_panic!("ObjectValue.java:480 get(Context, String, ObjectValue)")
}

/// The private `get(name, qualifier, type)`: slot index from this object's
/// names, then the base objects (with the protected namespace swapped).
// java: ObjectValue.java:485 get(String, ObjectValue, int)
pub fn get_index(
    sema: &Sema,
    ob: ObjId,
    name: Atom,
    qualifier: NsId,
    ty: crate::names::NameKind,
) -> i32 {
    let _ = (sema, ob, name, qualifier, ty);
    asc_abc::unported_panic!("ObjectValue.java:485 get(String, ObjectValue, int)")
}

/// `0` if already defined, else `1`.
// java: ObjectValue.java:552 defineName(Context, int, String, ObjectValue, int) + ObjectValueWrapper.java:69
pub fn define_name(
    cx: &mut Cx,
    ob: ObjId,
    kind: i32,
    name: Atom,
    qualifier: NsId,
    slot_index: i32,
) -> i32 {
    let _ = (cx, ob, kind, name, qualifier, slot_index);
    asc_abc::unported_panic!(
        "ObjectValue.java:552 defineName(Context, int, String, ObjectValue, int)"
    )
}

/// The names table, created if missing.
// java: ObjectValue.java:573 getNamesAndCreate() + ObjectValueWrapper.java:74
pub fn get_names_and_create(sema: &mut Sema, ob: ObjId) -> &mut Names {
    let _ = (sema, ob);
    asc_abc::unported_panic!("ObjectValue.java:573 getNamesAndCreate()")
}

// java: ObjectValue.java:580 defineNames(Context, int, String, Namespaces, int) + ObjectValueWrapper.java:79
pub fn define_names(
    cx: &mut Cx,
    ob: ObjId,
    kind: i32,
    name: Atom,
    namespaces: &[NsId],
    slot_index: i32,
) -> bool {
    let _ = (cx, ob, kind, name, namespaces, slot_index);
    asc_abc::unported_panic!(
        "ObjectValue.java:580 defineNames(Context, int, String, Namespaces, int)"
    )
}

/// The names table (the wrapper's is the wrapped object's).
// java: ObjectValue.java:848 getNames() + ObjectValueWrapper.java:231
pub fn get_names(sema: &Sema, ob: ObjId) -> Option<&Names> {
    let _ = (sema, ob);
    asc_abc::unported_panic!("ObjectValue.java:848 getNames()")
}

// ---- slots ----

/// Allocates a `VariableSlot` with the next slot id; returns the id.
// java: ObjectValue.java:609 addVariableSlot(Context, TypeValue, int) + ObjectValueWrapper.java:84
pub fn add_variable_slot(cx: &mut Cx, ob: ObjId, ty: Option<TypeId>, var_index: i32) -> i32 {
    let _ = (cx, ob, ty, var_index);
    asc_abc::unported_panic!("ObjectValue.java:609 addVariableSlot(Context, TypeValue, int)")
}

/// Allocates a `MethodSlot` with the next slot id; returns the id.
// java: ObjectValue.java:622 addMethodSlot(Context, TypeValue) + ObjectValueWrapper.java:97
pub fn add_method_slot(cx: &mut Cx, ob: ObjId, ty: Option<TypeId>) -> i32 {
    let _ = (cx, ob, ty);
    asc_abc::unported_panic!("ObjectValue.java:622 addMethodSlot(Context, TypeValue)")
}

/// The replayed id (`slot_ids`) or `cx.statics.getNextSlotID()`.
// java: ObjectValue.java:635 nextSlotID(Context)
pub fn next_slot_id(cx: &mut Cx, ob: ObjId) -> i32 {
    let _ = (cx, ob);
    asc_abc::unported_panic!("ObjectValue.java:635 nextSlotID(Context)")
}

/// Insert `slot` into the id-sorted list (no-op if its id is present).
// java: ObjectValue.java:645 addSlot(Slot) + ObjectValueWrapper.java:110
pub fn add_slot(sema: &mut Sema, ob: ObjId, slot: SlotId) {
    let _ = (sema, ob, slot);
    asc_abc::unported_panic!("ObjectValue.java:645 addSlot(Slot)")
}

// java: ObjectValue.java:654 addSlotImplicit(Context, int, int, TypeValue) + ObjectValueWrapper.java:119
pub fn add_slot_implicit(
    cx: &mut Cx,
    ob: ObjId,
    slot_index: i32,
    kind: i32,
    ty: Option<TypeId>,
) -> i32 {
    let _ = (cx, ob, slot_index, kind, ty);
    asc_abc::unported_panic!("ObjectValue.java:654 addSlotImplicit(Context, int, int, TypeValue)")
}

// java: ObjectValue.java:662 addSlotOverload(Context, int, TypeValue, TypeValue) + ObjectValueWrapper.java:127
pub fn add_slot_overload_unary(
    cx: &mut Cx,
    ob: ObjId,
    slot_index: i32,
    ty: Option<TypeId>,
    t1: TypeId,
) -> i32 {
    let _ = (cx, ob, slot_index, ty, t1);
    asc_abc::unported_panic!(
        "ObjectValue.java:662 addSlotOverload(Context, int, TypeValue, TypeValue)"
    )
}

// java: ObjectValue.java:672 addSlotOverload(Context, int, TypeValue, TypeValue, TypeValue) + ObjectValueWrapper.java:137
pub fn add_slot_overload_binary(
    cx: &mut Cx,
    ob: ObjId,
    slot_index: i32,
    ty: Option<TypeId>,
    t1: TypeId,
    t2: TypeId,
) -> i32 {
    let _ = (cx, ob, slot_index, ty, t1, t2);
    asc_abc::unported_panic!(
        "ObjectValue.java:672 addSlotOverload(Context, int, TypeValue, TypeValue, TypeValue)"
    )
}

/// The slot with Java id `index` here or in a base object.
// java: ObjectValue.java:690 getSlot(Context, int) + ObjectValueWrapper.java:149
pub fn get_slot(cx: &mut Cx, ob: ObjId, index: i32) -> Option<SlotId> {
    let _ = (cx, ob, index);
    asc_abc::unported_panic!("ObjectValue.java:690 getSlot(Context, int)")
}

/// `qualifier == null` means the public namespace.
// java: ObjectValue.java:715 getSlotIndex(Context, int, String, ObjectValue) + ObjectValueWrapper.java:154
pub fn get_slot_index(
    cx: &mut Cx,
    ob: ObjId,
    kind: i32,
    name: Atom,
    qualifier: Option<NsId>,
) -> i32 {
    let _ = (cx, ob, kind, name, qualifier);
    asc_abc::unported_panic!("ObjectValue.java:715 getSlotIndex(Context, int, String, ObjectValue)")
}

// java: ObjectValue.java:745 getImplicitIndex(Context, int, int) + ObjectValueWrapper.java:159
pub fn get_implicit_index(cx: &mut Cx, ob: ObjId, slot_index: i32, kind: i32) -> i32 {
    let _ = (cx, ob, slot_index, kind);
    asc_abc::unported_panic!("ObjectValue.java:745 getImplicitIndex(Context, int, int)")
}

// java: ObjectValue.java:752 getOverloadIndex(Context, int, TypeValue) + ObjectValueWrapper.java:164
pub fn get_overload_index_unary(
    cx: &mut Cx,
    ob: ObjId,
    slot_index: i32,
    t1: Option<TypeId>,
) -> i32 {
    let _ = (cx, ob, slot_index, t1);
    asc_abc::unported_panic!("ObjectValue.java:752 getOverloadIndex(Context, int, TypeValue)")
}

/// `null` types become `cx.noType()`.
// java: ObjectValue.java:758 getOverloadIndex(Context, int, TypeValue, TypeValue) + ObjectValueWrapper.java:169
pub fn get_overload_index_binary(
    cx: &mut Cx,
    ob: ObjId,
    slot_index: i32,
    t1: Option<TypeId>,
    t2: Option<TypeId>,
) -> i32 {
    let _ = (cx, ob, slot_index, t1, t2);
    asc_abc::unported_panic!(
        "ObjectValue.java:758 getOverloadIndex(Context, int, TypeValue, TypeValue)"
    )
}

/// `var_count++` (the wrapper's own counter: its `addVar` is commented out,
/// so it inherits this one).
// java: ObjectValue.java:771 addVar(Context)
pub fn add_var(sema: &mut Sema, ob: ObjId) -> i32 {
    let o = &mut sema.objects[ob];
    let v = o.var_count;
    o.var_count += 1;
    v
}

// ---- properties ----

/// `_proto_`; `null` for a `TypeValue`; the wrapped object's for a wrapper.
// java: ObjectValue.java:780 proto() + TypeValue.java:237 + ObjectValueWrapper.java:189
pub fn proto(sema: &Sema, ob: ObjId) -> Option<ObjId> {
    let _ = (sema, ob);
    asc_abc::unported_panic!("ObjectValue.java:780 proto()")
}

/// `type`, else `noType`'s default info; `typeType` for a `TypeValue`; the
/// wrapper's own `type` (possibly `null`, an ICE here).
// java: ObjectValue.java:785 getType(Context) + TypeValue.java:174 + ObjectValueWrapper.java:194
pub fn get_type(cx: &mut Cx, ob: ObjId) -> TypeInfoId {
    let _ = (cx, ob);
    asc_abc::unported_panic!("ObjectValue.java:785 getType(Context)")
}

/// `builder.is_dynamic`; always `false` for a `TypeValue`.
// java: ObjectValue.java:794 isDynamic() + TypeValue.java:251 + ObjectValueWrapper.java:199
pub fn is_dynamic(sema: &Sema, ob: ObjId) -> bool {
    let _ = (sema, ob);
    asc_abc::unported_panic!("ObjectValue.java:794 isDynamic()")
}

// java: ObjectValue.java:795 isFinal() + ObjectValueWrapper.java:200
pub fn is_final(sema: &Sema, ob: ObjId) -> bool {
    let _ = (sema, ob);
    asc_abc::unported_panic!("ObjectValue.java:795 isFinal()")
}

/// `name.compareTo(o.name)` (`Comparable`; ascending, unlike `qual_cmp`).
// java: ObjectValue.java:802 compareTo(Object)
pub fn compare_to(sema: &Sema, atoms: &crate::idx::Interner, a: ObjId, b: ObjId) -> i32 {
    let _ = (sema, atoms, a, b);
    asc_abc::unported_panic!("ObjectValue.java:802 compareTo(Object)")
}

/// Creates the map on first use.
// java: ObjectValue.java:816 getDeferredClassMap()
pub fn get_deferred_class_map(
    sema: &mut Sema,
    ob: ObjId,
) -> &mut crate::idx::LookupMap<TypeId, NodeId> {
    sema.objects[ob]
        .deferred_class_map
        .get_or_insert_with(Default::default)
}

/// `getValue()` (the `ObjectValue` string, `toString()` outside debug mode).
// java: ObjectValue.java:861 getValue() + :825 + ObjectValueWrapper.java:236
pub fn get_value(sema: &Sema, ob: ObjId) -> Atom {
    let _ = (sema, ob);
    asc_abc::unported_panic!("ObjectValue.java:861 getValue()")
}

/// Sets `HAS_VALUE`.
// java: ObjectValue.java:866 setValue(String) + ObjectValueWrapper.java:241
pub fn set_value(sema: &mut Sema, ob: ObjId, value: Atom) {
    let _ = (sema, ob, value);
    asc_abc::unported_panic!("ObjectValue.java:866 setValue(String)")
}

// java: ObjectValue.java:872 hasValue() + ObjectValueWrapper.java:246
pub fn has_value(sema: &Sema, ob: ObjId) -> bool {
    let _ = (sema, ob);
    asc_abc::unported_panic!("ObjectValue.java:872 hasValue()")
}

/// `getValue().equals("true")`.
// java: ObjectValue.java:877 booleanValue() + ObjectValueWrapper.java:251
pub fn boolean_value(sema: &Sema, atoms: &crate::idx::Interner, ob: ObjId) -> bool {
    let _ = (sema, atoms, ob);
    asc_abc::unported_panic!("ObjectValue.java:877 booleanValue()")
}

// java: ObjectValue.java:882 setPackage(boolean) + ObjectValueWrapper.java:256
pub fn set_package(sema: &mut Sema, ob: ObjId, package_flag: bool) {
    let _ = (sema, ob, package_flag);
    asc_abc::unported_panic!("ObjectValue.java:882 setPackage(boolean)")
}

// java: ObjectValue.java:887 isPackage() + ObjectValueWrapper.java:261
pub fn is_package(sema: &Sema, ob: ObjId) -> bool {
    let _ = (sema, ob);
    asc_abc::unported_panic!("ObjectValue.java:887 isPackage()")
}

// java: ObjectValue.java:833 isInterface() + ObjectValueWrapper.java:221
pub fn is_interface(sema: &Sema, ob: ObjId) -> bool {
    let _ = (sema, ob);
    asc_abc::unported_panic!("ObjectValue.java:833 isInterface()")
}

// java: ObjectValue.java:838 canEarlyBind() + ObjectValueWrapper.java:226
pub fn can_early_bind(sema: &Sema, ob: ObjId) -> bool {
    let _ = (sema, ob);
    asc_abc::unported_panic!("ObjectValue.java:838 canEarlyBind()")
}

// java: ObjectValue.java:902 isInternal() + NamespaceValue.java:41
pub fn is_internal(sema: &Sema, ob: ObjId) -> bool {
    let _ = (sema, ob);
    asc_abc::unported_panic!("ObjectValue.java:902 isInternal()")
}

// java: ObjectValue.java:907 isProtected() + NamespaceValue.java:46
pub fn is_protected(sema: &Sema, ob: ObjId) -> bool {
    let _ = (sema, ob);
    asc_abc::unported_panic!("ObjectValue.java:907 isProtected()")
}

// java: ObjectValue.java:912 isPrivate() + NamespaceValue.java:51
pub fn is_private(sema: &Sema, ob: ObjId) -> bool {
    let _ = (sema, ob);
    asc_abc::unported_panic!("ObjectValue.java:912 isPrivate()")
}

/// `NS_PUBLIC` for a non-namespace object.
// java: ObjectValue.java:917 getNamespaceKind() + NamespaceValue.java:61
pub fn get_namespace_kind(sema: &Sema, ob: ObjId) -> NsKind {
    let _ = (sema, ob);
    asc_abc::unported_panic!("ObjectValue.java:917 getNamespaceKind()")
}

// java: ObjectValue.java:922 isConfigNS() + NamespaceValue.java:56
pub fn is_config_ns(sema: &Sema, ob: ObjId) -> bool {
    let _ = (sema, ob);
    asc_abc::unported_panic!("ObjectValue.java:922 isConfigNS()")
}

/// Appends unless already present.
// java: ObjectValue.java:930 addBaseObj(ObjectValue)
pub fn add_base_obj(sema: &mut Sema, ob: ObjId, base: ObjId) {
    let _ = (sema, ob, base);
    asc_abc::unported_panic!("ObjectValue.java:930 addBaseObj(ObjectValue)")
}

// java: ObjectValue.java:945 setProtectedNamespaces(ObjectValue, ObjectValue)
pub fn set_protected_namespaces(
    sema: &mut Sema,
    ob: ObjId,
    protected_ns: Option<NsId>,
    base_protected: Option<NsId>,
) {
    let o = &mut sema.objects[ob];
    o.protected_ns = protected_ns;
    o.base_protected_ns = base_protected;
}

// java: ObjectValue.java:853 setNumberUsage(NumberUsage)
pub fn set_number_usage(sema: &mut Sema, ob: ObjId, usage: Option<NumberUsageId>) {
    sema.objects[ob].number_usage = usage;
}

// Not ported: `init()`/`clear()` (the statics are `Builtins`, created by
// `Builtins::new`), the copy constructor (Flex symbol table only), `equals`
// (`ObjId ==`), `setVar`/`getVar` and the wrapper's `addMethod`/
// `getFirstSlotIndex` (commented out in Java), `getNumberUsage`,
// `setInitOnly`/`isInitOnly` (`ObjFlags::INIT_ONLY_VIEW`), and
// `toString()` in debug mode.
