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
//!   Java methods that are `final` or `private` in `ObjectValue` (the slot
//!   allocators, `addBaseObj`, the private `get`) are not virtual: on a
//!   wrapper they act on the wrapper's **own** fields, as in Java (the
//!   wrapper's overrides of them are commented out).
//! - Token kinds are Java `int`s (see `crate::reference`).
//!
//! ORDERING: mirrors ObjectValue.addVariableSlot/addMethodSlot/nextSlotID
//! (slot ids) and defineName/defineNames (Names insertion order); do not
//! reorder. Owner of the bodies: WP D1.

use crate::cx::Cx;
use crate::idx::{Atom, BuilderId, Interner, NodeId, ObjId, SlotId, TypeInfoId};
use crate::names::{NameKind, Names};
use crate::namespace::{NsId, NsKind};
use crate::session::Sema;
use crate::slot::Slot;
use crate::types::{self, TypeId};
use crate::value::{ObjFlags, ObjKind, ObjTag, SlotIdCache};
use asc_syntax::ast::NumberUsageId;
use asc_syntax::token::TokenKind;

/// The wrapped object if `ob` is an `ObjectValueWrapper`.
// java: n/a — `this instanceof ObjectValueWrapper ? wrapped : null`
fn wrapped(sema: &Sema, ob: ObjId) -> Option<ObjId> {
    match sema.objects[ob].kind {
        ObjKind::Wrapper(w) => Some(w),
        _ => None,
    }
}

/// `this` if it is a `TypeValue`.
// java: n/a — `this instanceof TypeValue`
fn as_type(sema: &Sema, ob: ObjId) -> Option<TypeId> {
    sema.try_type(ob)
}

/// `kind != Tokens.SET_TOKEN` for the `init_only_view` checks.
// java: n/a — `kind != Tokens.SET_TOKEN`
fn is_not_set(kind: i32) -> bool {
    kind != TokenKind::Set as i32
}

/// `TypeValue.hasName*` overrides: `if (!resolved) resolve(cx)`.
// java: TypeValue.java:410 hasName(Context,int,String,ObjectValue) (the resolve prologue)
fn resolve_if_type(cx: &mut Cx, ob: ObjId) {
    if let Some(t) = as_type(cx.sema, ob)
        && !cx.sema.type_data(t).resolved
    {
        types::resolve(cx, t);
    }
}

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
    let ob = new_plain(sema);
    let ti = ty.map(|t| types::get_default_type_info(sema, t));
    sema.objects[ob].ty = ti;
    ob
}

/// `new ObjectValue(String value, TypeValue type)`.
// java: ObjectValue.java:194 ObjectValue(String, TypeValue)
pub fn new_value(sema: &mut Sema, value: Atom, ty: Option<TypeId>) -> ObjId {
    let ob = new_plain(sema);
    set_value(sema, ob, value);
    let ti = ty.map(|t| types::get_default_type_info(sema, t));
    sema.objects[ob].ty = ti;
    ob
}

/// `new ObjectValue(String value, TypeInfo type)`.
// java: ObjectValue.java:207 ObjectValue(String, TypeInfo)
pub fn new_value_ti(sema: &mut Sema, value: Atom, ti: TypeInfoId) -> ObjId {
    let ob = new_plain(sema);
    set_value(sema, ob, value);
    sema.objects[ob].ty = Some(ti);
    ob
}

/// `new ObjectValue(cx, builder, type)`: allocates, then `clearInstance`
/// runs `builder.build(cx, this)` (which may allocate slot ids).
// java: ObjectValue.java:220 ObjectValue(Context, Builder, TypeValue)
pub fn new_built(cx: &mut Cx, builder: BuilderId, ty: Option<TypeId>) -> ObjId {
    let ob = new_plain(cx.sema);
    clear_instance(cx, ob, builder, ty, Atom::EMPTY, false);
    ob
}

/// `new ObjectValueWrapper(wrapped)`: a fresh plain-default object whose
/// kind is `Wrapper(wrapped)`; callers then set `builder` and `ty`.
// java: ObjectValueWrapper.java:29 ObjectValueWrapper(ObjectValue)
pub fn new_wrapper(sema: &mut Sema, wrapped: ObjId) -> ObjId {
    sema.objects.push(crate::value::ObjectValue::new(
        crate::value::ObjKind::Wrapper(wrapped),
    ))
}

/// Resets the object, then runs `builder.build`. `init_only_view` is a
/// separate Java field and survives (only `flags` is zeroed). Without
/// `save_slot_ids` an earlier slot-id cache is kept, as in Java.
// java: ObjectValue.java:251 clearInstance(Context, Builder, TypeValue, String, boolean)
pub fn clear_instance(
    cx: &mut Cx,
    ob: ObjId,
    builder: BuilderId,
    ty: Option<TypeId>,
    name: Atom,
    save_slot_ids: bool,
) {
    let cache = {
        let slots = &cx.sema.objects[ob].slots;
        (save_slot_ids && !slots.is_empty()).then(|| SlotIdCache::new(cx.sema, slots))
    };
    let ti = ty.map(|t| types::get_default_type_info(cx.sema, t));
    let o = &mut cx.sema.objects[ob];
    o.flags &= ObjFlags::INIT_ONLY_VIEW;
    o.value = Atom::EMPTY;
    o.names = None;
    if cache.is_some() {
        o.slot_ids = cache;
    }
    o.slots = Vec::new();
    o.deferred_class_map = None;
    o.base_objs = Vec::new();
    o.protected_ns = None;
    o.base_protected_ns = None;
    o.builder = Some(builder);
    o.ty = ti;
    o.proto = None;
    o.var_count = 0;
    o.number_usage = None;
    o.activation = None;
    o.method_info = -1;
    crate::builder::build(cx, builder, ob);
    cx.sema.objects[ob].name = name;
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
    if let Some(w) = wrapped(cx.sema, ob) {
        return remove_name(cx, w, kind, name, qualifier);
    }
    if let Some(mut names) = cx.sema.objects[ob].names.take() {
        names.put(
            cx.sema,
            name,
            qualifier,
            Names::get_type_from_kind(kind),
            -1,
        );
        cx.sema.objects[ob].names = Some(names);
    }
    true
}

/// `names.containsKey(name, qualifier, type)` where Java may pass a `null`
/// qualifier (a `null` `base_protected_ns` swapped in for the protected
/// namespace).
// java: n/a — Names.containsKey(String, ObjectValue, int) with a possibly null namespace
fn names_contains(sema: &Sema, names: &Names, name: Atom, q: Option<NsId>, ty: NameKind) -> bool {
    match q {
        Some(q) => names.contains_key_in_ns(sema, name, q, ty),
        None => {
            // Java reads `namespace.name` of the null qualifier as soon as
            // the hash bucket is non-empty (NPE); an empty bucket gives false.
            assert!(
                names.find(name, ty).is_none(),
                "asc: NPE: null qualifier in Names.find (ObjectValue protected ns swap)"
            );
            false
        }
    }
}

/// `names.get(name, qualifier, type)` with a possibly `null` qualifier.
// java: n/a — Names.get(String, ObjectValue, int) with a possibly null namespace
fn names_get(sema: &Sema, names: &Names, name: Atom, q: Option<NsId>, ty: NameKind) -> i32 {
    match q {
        Some(q) => names.get(sema, name, q, ty),
        None => {
            assert!(
                names.find(name, ty).is_none(),
                "asc: NPE: null qualifier in Names.find (ObjectValue protected ns swap)"
            );
            -1
        }
    }
}

// java: ObjectValue.java:324 hasName(Context, int, String, ObjectValue) + TypeValue.java:410 + ObjectValueWrapper.java:40
pub fn has_name(cx: &mut Cx, ob: ObjId, kind: i32, name: Atom, qualifier: NsId) -> bool {
    has_name_opt(cx, ob, kind, name, Some(qualifier))
}

/// The virtual `hasName` with Java's possibly-`null` qualifier.
// java: ObjectValue.java:324 hasName(Context, int, String, ObjectValue) + TypeValue.java:410 + ObjectValueWrapper.java:40
fn has_name_opt(cx: &mut Cx, ob: ObjId, kind: i32, name: Atom, qualifier: Option<NsId>) -> bool {
    if let Some(w) = wrapped(cx.sema, ob) {
        return has_name_opt(cx, w, kind, name, qualifier);
    }
    resolve_if_type(cx, ob);

    let o = &cx.sema.objects[ob];
    let init_only_view = o.flags.contains(ObjFlags::INIT_ONLY_VIEW);
    if init_only_view && is_not_set(kind) {
        return false;
    }
    let mut ret = o.names.as_ref().is_some_and(|names| {
        names_contains(
            cx.sema,
            names,
            name,
            qualifier,
            Names::get_type_from_kind(kind),
        )
    });

    // When in init only mode, only set slots defined in this object should
    // be visible.
    if !init_only_view && !ret && !o.base_objs.is_empty() {
        let qualifier = if qualifier == o.protected_ns {
            o.base_protected_ns
        } else {
            qualifier
        };
        let base_objs = o.base_objs.clone();
        for b in base_objs {
            if ret {
                break;
            }
            ret = has_name_opt(cx, b, kind, name, qualifier);
        }
    }
    ret
}

// java: ObjectValue.java:349 hasNameUnqualified(Context, String, int) + TypeValue.java:418 + ObjectValueWrapper.java:45
pub fn has_name_unqualified(cx: &mut Cx, ob: ObjId, name: Atom, kind: i32) -> bool {
    if let Some(w) = wrapped(cx.sema, ob) {
        return has_name_unqualified(cx, w, name, kind);
    }
    resolve_if_type(cx, ob);

    let o = &cx.sema.objects[ob];
    let init_only_view = o.flags.contains(ObjFlags::INIT_ONLY_VIEW);
    if init_only_view && is_not_set(kind) {
        return false;
    }
    let mut ret = o
        .names
        .as_ref()
        .is_some_and(|names| names.exist(name, Names::get_type_from_kind(kind)));

    if !init_only_view && !ret && !o.base_objs.is_empty() {
        let base_objs = o.base_objs.clone();
        for b in base_objs {
            if ret {
                break;
            }
            ret = has_name_unqualified(cx, b, name, kind);
        }
    }
    ret
}

/// The namespaces of `namespaces` under which `name` is defined, or `None`.
/// Java temporarily replaces the protected namespace *inside the caller's
/// list* while searching the base objects and restores it afterwards, hence
/// `&mut`. The 4-argument overload passes `search_base_objs = true` (R3).
///
/// Only the 4-argument overload is delegated by `ObjectValueWrapper`, so a
/// wrapper searched with `search_base_objs = false` answers from its own
/// (empty) names table, as in Java.
// java: ObjectValue.java:381 hasNames(Context, int, String, Namespaces, boolean) + :376 + TypeValue.java:426 + ObjectValueWrapper.java:49
pub fn has_names(
    cx: &mut Cx,
    ob: ObjId,
    kind: i32,
    name: Atom,
    namespaces: &mut [NsId],
    search_base_objs: bool,
) -> Option<Vec<NsId>> {
    if search_base_objs && let Some(w) = wrapped(cx.sema, ob) {
        return has_names(cx, w, kind, name, namespaces, true);
    }
    resolve_if_type(cx, ob);

    let o = &cx.sema.objects[ob];
    let init_only_view = o.flags.contains(ObjFlags::INIT_ONLY_VIEW);
    if init_only_view && is_not_set(kind) {
        return None;
    }
    let protected_ns = o.protected_ns;
    let base_protected_ns = o.base_protected_ns;

    let mut has_namespaces: Option<Vec<NsId>> = None;
    let mut protected_index: Option<usize> = None;
    let mut searched_protected = false;
    let mut matched_protected = false;
    if let Some(names) = &o.names {
        let ty = Names::get_type_from_kind(kind);
        // fail fast for more than one namespace case
        if !(namespaces.len() > 1 && !names.contains_key(name, ty)) {
            searched_protected = true;
            for (i, &qual) in namespaces.iter().enumerate() {
                if names.contains_key_in_ns(cx.sema, name, qual, ty) {
                    has_namespaces.get_or_insert_with(Vec::new).push(qual);
                    if Some(qual) == protected_ns {
                        matched_protected = true;
                    }
                }
                if Some(qual) == protected_ns {
                    protected_index = Some(i);
                }
            }
        }
    }

    if !init_only_view && !o.base_objs.is_empty() && search_base_objs {
        let base_objs = o.base_objs.clone();
        if !searched_protected
            && protected_ns.is_some()
            && !matched_protected
            && let Some(i) = namespaces.iter().position(|&n| Some(n) == protected_ns)
        {
            protected_index = Some(i);
        }
        // Replace the protected namespace with the base class's, only if it
        // was not matched here (a match here overrides the base slots).
        let swap = protected_index.filter(|_| !matched_protected);
        if let Some(i) = swap {
            namespaces[i] = base_protected_ns
                .expect("asc: NPE: null base_protected_ns swapped into a Namespaces list");
        }
        for b in base_objs {
            if let Some(temp) = has_names(cx, b, kind, name, namespaces, true) {
                match &mut has_namespaces {
                    None => has_namespaces = Some(temp),
                    Some(h) => h.extend(temp),
                }
            }
        }
        // Restore the caller's list (Java `finally`).
        if let Some(i) = swap {
            namespaces[i] = protected_ns.expect("asc: protected_index implies protected_ns");
        }
    }
    has_namespaces
}

/// The slot for `name` (call `has_name` first, as Java requires).
// java: ObjectValue.java:480 get(Context, String, ObjectValue) + ObjectValueWrapper.java:54
pub fn get(cx: &mut Cx, ob: ObjId, name: Atom, qualifier: NsId) -> Option<SlotId> {
    if let Some(w) = wrapped(cx.sema, ob) {
        return get(cx, w, name, qualifier);
    }
    let index = get_index(cx.sema, ob, name, qualifier, NameKind::Get);
    get_slot(cx, ob, index)
}

/// The private `get(name, qualifier, type)`: slot index from this object's
/// names, then the base objects (with the protected namespace swapped).
/// Private in Java, so never dispatched (not even on a wrapper).
// java: ObjectValue.java:485 get(String, ObjectValue, int)
pub fn get_index(sema: &Sema, ob: ObjId, name: Atom, qualifier: NsId, ty: NameKind) -> i32 {
    get_index_opt(sema, ob, name, Some(qualifier), ty)
}

/// [`get_index`] with Java's possibly-`null` qualifier.
// java: ObjectValue.java:485 get(String, ObjectValue, int)
fn get_index_opt(sema: &Sema, ob: ObjId, name: Atom, qualifier: Option<NsId>, ty: NameKind) -> i32 {
    let o = &sema.objects[ob];
    let mut ret = match &o.names {
        Some(names) => names_get(sema, names, name, qualifier, ty),
        None => -1,
    };
    if ret == -1 && !o.base_objs.is_empty() {
        let qualifier = if qualifier == o.protected_ns {
            o.base_protected_ns
        } else {
            qualifier
        };
        for &b in &o.base_objs {
            if ret != -1 {
                break;
            }
            ret = get_index_opt(sema, b, name, qualifier, ty);
        }
    }
    ret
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
    if let Some(w) = wrapped(cx.sema, ob) {
        return define_name(cx, w, kind, name, qualifier, slot_index);
    }
    cx.sema.objects[ob].names.get_or_insert_with(Names::new);

    if has_name(cx, ob, kind, name, qualifier) {
        0
    } else {
        let mut names = cx.sema.objects[ob].names.take().unwrap_or_default();
        names.put(
            cx.sema,
            name,
            qualifier,
            Names::get_type_from_kind(kind),
            slot_index,
        );
        cx.sema.objects[ob].names = Some(names);
        1
    }
}

/// The names table, created if missing.
// java: ObjectValue.java:573 getNamesAndCreate() + ObjectValueWrapper.java:74
pub fn get_names_and_create(sema: &mut Sema, ob: ObjId) -> &mut Names {
    let mut target = ob;
    while let Some(w) = wrapped(sema, target) {
        target = w;
    }
    sema.objects[target].names.get_or_insert_with(Names::new)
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
    if let Some(w) = wrapped(cx.sema, ob) {
        return define_names(cx, w, kind, name, namespaces, slot_index);
    }
    let mut names = cx.sema.objects[ob].names.take().unwrap_or_default();
    let ty = Names::get_type_from_kind(kind);
    for &it in namespaces {
        names.put(cx.sema, name, it, ty, slot_index);
    }
    cx.sema.objects[ob].names = Some(names);
    true
}

/// The names table (the wrapper's is the wrapped object's).
// java: ObjectValue.java:848 getNames() + ObjectValueWrapper.java:231
pub fn get_names(sema: &Sema, ob: ObjId) -> Option<&Names> {
    match wrapped(sema, ob) {
        Some(w) => get_names(sema, w),
        None => sema.objects[ob].names.as_ref(),
    }
}

// ---- slots ----

/// `Slots.put`: binary insertion by `Slot.id`; a no-op if the id is present.
// java: Slots.java:26 put(Slot)
fn slots_put(sema: &mut Sema, ob: ObjId, slot: SlotId) {
    let id = sema.slots[slot].id;
    let list = &sema.objects[ob].slots;
    let mut lo: i32 = -1;
    let mut hi = list.len() as i32;
    while hi - lo > 1 {
        let pivot = (lo + hi) >> 1;
        let test_id = sema.slots[list[pivot as usize]].id;
        if id == test_id {
            // Slot is already present
            return;
        } else if id < test_id {
            hi = pivot;
        } else {
            lo = pivot;
        }
    }
    sema.objects[ob].slots.insert(hi as usize, slot);
}

/// `Slots.getByID`: the exact Java binary search (with its fail-fast range
/// check), so a list whose ids were changed after insertion behaves the same.
// java: Slots.java:52 getByID(int)
fn slots_get_by_id(sema: &Sema, list: &[SlotId], id: i32) -> Option<SlotId> {
    let at = |i: i32| sema.slots[list[i as usize]].id;
    let mut lo: i32 = 0;
    let mut hi = list.len() as i32 - 1;
    // fail fast if the id is not in the range of slot ids in this object
    if hi > lo && (id < at(lo) || id > at(hi)) {
        return None;
    }
    while lo <= hi {
        let pivot = (lo + hi) >> 1;
        let test_id = at(pivot);
        if id == test_id {
            return Some(list[pivot as usize]);
        } else if id < test_id {
            hi = pivot - 1;
        } else {
            lo = pivot + 1;
        }
    }
    None
}

/// Allocates a `VariableSlot` with the next slot id; returns the id.
/// `final` in Java: a wrapper gets the slot in its own table.
// java: ObjectValue.java:609 addVariableSlot(Context, TypeValue, int)
pub fn add_variable_slot(cx: &mut Cx, ob: ObjId, ty: Option<TypeId>, var_index: i32) -> i32 {
    let id = next_slot_id(cx, ob);
    let ti = ty.map(|t| types::get_default_type_info(cx.sema, t));
    let mut slot = Slot::new_variable(ti, id, var_index);
    slot.declared_by = Some(ob);
    let sid = cx.sema.slots.push(slot);
    slots_put(cx.sema, ob, sid);
    id
}

/// Allocates a `MethodSlot` with the next slot id; returns the id.
/// `final` in Java: a wrapper gets the slot in its own table.
// java: ObjectValue.java:622 addMethodSlot(Context, TypeValue)
pub fn add_method_slot(cx: &mut Cx, ob: ObjId, ty: Option<TypeId>) -> i32 {
    let id = next_slot_id(cx, ob);
    let ti = ty.map(|t| types::get_default_type_info(cx.sema, t));
    let mut slot = Slot::new_method(ti, id);
    slot.declared_by = Some(ob);
    let sid = cx.sema.slots.push(slot);
    slots_put(cx.sema, ob, sid);
    id
}

/// The replayed id (`slot_ids`) or `cx.statics.getNextSlotID()`.
// java: ObjectValue.java:635 nextSlotID(Context)
pub fn next_slot_id(cx: &mut Cx, ob: ObjId) -> i32 {
    let Sema {
        objects, statics, ..
    } = &mut *cx.sema;
    match objects[ob].slot_ids.as_mut() {
        Some(cache) => cache.get_next_slot_id(statics),
        None => statics.get_next_slot_id(),
    }
}

/// Insert `slot` into the id-sorted list (no-op if its id is present).
/// `final` in Java: a wrapper gets the slot in its own table.
// java: ObjectValue.java:645 addSlot(Slot)
pub fn add_slot(sema: &mut Sema, ob: ObjId, slot: SlotId) {
    slots_put(sema, ob, slot);
}

// java: ObjectValue.java:654 addSlotImplicit(Context, int, int, TypeValue)
pub fn add_slot_implicit(
    cx: &mut Cx,
    ob: ObjId,
    slot_index: i32,
    kind: i32,
    ty: Option<TypeId>,
) -> i32 {
    let index = add_method_slot(cx, ob, ty);
    let s = get_slot(cx, ob, slot_index).expect("asc: NPE: addSlotImplicit on a missing slot");
    cx.sema.slots[s].implicit(kind, index);
    index
}

// java: ObjectValue.java:662 addSlotOverload(Context, int, TypeValue, TypeValue)
pub fn add_slot_overload_unary(
    cx: &mut Cx,
    ob: ObjId,
    slot_index: i32,
    ty: Option<TypeId>,
    t1: TypeId,
) -> i32 {
    let index = add_method_slot(cx, ob, ty);
    let s = get_slot(cx, ob, slot_index).expect("asc: NPE: addSlotOverload on a missing slot");
    cx.sema.slots[s].overload_unary(t1, index);
    // Set the expected type of the operands.
    let slot = get_slot(cx, ob, index).expect("asc: NPE: overload slot not found");
    let ti1 = types::get_default_type_info(cx.sema, t1);
    cx.sema.slots[slot].add_type(ti1);
    index
}

// java: ObjectValue.java:672 addSlotOverload(Context, int, TypeValue, TypeValue, TypeValue)
pub fn add_slot_overload_binary(
    cx: &mut Cx,
    ob: ObjId,
    slot_index: i32,
    ty: Option<TypeId>,
    t1: TypeId,
    t2: TypeId,
) -> i32 {
    let index = add_method_slot(cx, ob, ty);
    let s = get_slot(cx, ob, slot_index).expect("asc: NPE: addSlotOverload on a missing slot");
    cx.sema.slots[s].overload_binary(t1, t2, index);
    // Set the expected types of the operands.
    let slot = get_slot(cx, ob, index).expect("asc: NPE: overload slot not found");
    let ti1 = types::get_default_type_info(cx.sema, t1);
    cx.sema.slots[slot].add_type(ti1);
    let ti2 = types::get_default_type_info(cx.sema, t2);
    cx.sema.slots[slot].add_type(ti2);
    index
}

/// The slot with Java id `index` here or in a base object.
// java: ObjectValue.java:690 getSlot(Context, int) + ObjectValueWrapper.java:149
pub fn get_slot(cx: &mut Cx, ob: ObjId, index: i32) -> Option<SlotId> {
    get_slot_sema(cx.sema, ob, index)
}

/// [`get_slot`] without the (unused) `Context`.
// java: ObjectValue.java:690 getSlot(Context, int) + ObjectValueWrapper.java:149
pub fn get_slot_sema(sema: &Sema, ob: ObjId, index: i32) -> Option<SlotId> {
    if let Some(w) = wrapped(sema, ob) {
        return get_slot_sema(sema, w, index);
    }
    let o = &sema.objects[ob];
    let mut ret = slots_get_by_id(sema, &o.slots, index);
    if ret.is_none() {
        for &b in &o.base_objs {
            if ret.is_some() {
                break;
            }
            ret = get_slot_sema(sema, b, index);
        }
    }
    ret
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
    if let Some(w) = wrapped(cx.sema, ob) {
        return get_slot_index(cx, w, kind, name, qualifier);
    }
    let mut index = -1;
    let qualifier = match qualifier {
        Some(q) => q,
        None => cx.public_namespace(),
    };
    let ty = Names::get_type_from_kind(kind);
    if !has_name_unqualified(cx, ob, name, kind) {
        if let Some(p) = proto(cx.sema, ob) {
            index = get_slot_index(cx, p, kind, name, Some(qualifier));
        }
    } else {
        index = get_index(cx.sema, ob, name, qualifier, ty);
    }
    index
}

// java: ObjectValue.java:745 getImplicitIndex(Context, int, int) + ObjectValueWrapper.java:159
pub fn get_implicit_index(cx: &mut Cx, ob: ObjId, slot_index: i32, kind: i32) -> i32 {
    if let Some(w) = wrapped(cx.sema, ob) {
        return get_implicit_index(cx, w, slot_index, kind);
    }
    let index = match get_slot(cx, ob, slot_index) {
        Some(s) => cx.sema.slots[s].implies(kind),
        None => 0,
    };
    if index != 0 { index } else { slot_index }
}

// java: ObjectValue.java:752 getOverloadIndex(Context, int, TypeValue) + ObjectValueWrapper.java:164
pub fn get_overload_index_unary(
    cx: &mut Cx,
    ob: ObjId,
    slot_index: i32,
    t1: Option<TypeId>,
) -> i32 {
    if let Some(w) = wrapped(cx.sema, ob) {
        return get_overload_index_unary(cx, w, slot_index, t1);
    }
    let s = get_slot(cx, ob, slot_index).expect("asc: NPE: getOverloadIndex on a missing slot");
    let index = crate::slot::dispatch_unary(cx.sema, s, t1);
    if index != 0 { index } else { slot_index }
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
    if let Some(w) = wrapped(cx.sema, ob) {
        return get_overload_index_binary(cx, w, slot_index, t1, t2);
    }
    // If there is no overload for these types, return the original slot_index.
    let t1 = match t1 {
        Some(t) => t,
        None => cx.no_type(),
    };
    let t2 = match t2 {
        Some(t) => t,
        None => cx.no_type(),
    };
    let s = get_slot(cx, ob, slot_index).expect("asc: NPE: getOverloadIndex on a missing slot");
    let index = crate::slot::dispatch_binary(cx, s, t1, t2);
    if index != 0 { index } else { slot_index }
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
    match sema.objects[ob].kind {
        ObjKind::Type(_) => None,
        ObjKind::Wrapper(w) => proto(sema, w),
        _ => sema.objects[ob].proto,
    }
}

/// `type`, else `noType`'s default info; `typeType` for a `TypeValue`; the
/// wrapper's own `type` (possibly `null`, an ICE here).
// java: ObjectValue.java:785 getType(Context) + TypeValue.java:174 + ObjectValueWrapper.java:194
pub fn get_type(cx: &mut Cx, ob: ObjId) -> TypeInfoId {
    match cx.sema.objects[ob].kind.tag() {
        ObjTag::Type => types::get_type(cx, cx.sema.as_type(ob)),
        ObjTag::Wrapper => cx.sema.objects[ob]
            .ty
            .expect("asc: NPE: ObjectValueWrapper without a type"),
        ObjTag::Plain | ObjTag::Namespace => match cx.sema.objects[ob].ty {
            Some(ti) => ti,
            None => {
                let no = cx.no_type();
                types::get_default_type_info(cx.sema, no)
            }
        },
    }
}

/// `builder.is_dynamic`; always `false` for a `TypeValue`.
// java: ObjectValue.java:794 isDynamic() + TypeValue.java:251 + ObjectValueWrapper.java:199
pub fn is_dynamic(sema: &Sema, ob: ObjId) -> bool {
    let o = &sema.objects[ob];
    match o.kind {
        ObjKind::Type(_) => false,
        // The wrapper's override reads its own (shared) builder: same body.
        _ => o.builder.is_some_and(|b| sema.builders[b].c.is_dynamic),
    }
}

// java: ObjectValue.java:795 isFinal() + ObjectValueWrapper.java:200
pub fn is_final(sema: &Sema, ob: ObjId) -> bool {
    sema.objects[ob]
        .builder
        .is_some_and(|b| sema.builders[b].c.is_final)
}

/// `name.compareTo(o.name)` (`Comparable`; ascending, unlike `qual_cmp`).
// java: ObjectValue.java:802 compareTo(Object)
pub fn compare_to(sema: &Sema, atoms: &Interner, a: ObjId, b: ObjId) -> i32 {
    crate::jvm::compare_to(
        atoms.wtf8(sema.objects[a].name),
        atoms.wtf8(sema.objects[b].name),
    )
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
    match wrapped(sema, ob) {
        Some(w) => get_value(sema, w),
        None => sema.objects[ob].value,
    }
}

/// Sets `HAS_VALUE`.
// java: ObjectValue.java:866 setValue(String) + ObjectValueWrapper.java:241
pub fn set_value(sema: &mut Sema, ob: ObjId, value: Atom) {
    if let Some(w) = wrapped(sema, ob) {
        return set_value(sema, w, value);
    }
    let o = &mut sema.objects[ob];
    o.flags |= ObjFlags::HAS_VALUE;
    o.value = value;
}

// java: ObjectValue.java:872 hasValue() + ObjectValueWrapper.java:246
pub fn has_value(sema: &Sema, ob: ObjId) -> bool {
    match wrapped(sema, ob) {
        Some(w) => has_value(sema, w),
        None => sema.objects[ob].flags.contains(ObjFlags::HAS_VALUE),
    }
}

/// `getValue().equals("true")`.
// java: ObjectValue.java:877 booleanValue() + ObjectValueWrapper.java:251
pub fn boolean_value(sema: &Sema, atoms: &Interner, ob: ObjId) -> bool {
    atoms.wtf8(get_value(sema, ob)).as_bytes() == b"true"
}

// java: ObjectValue.java:882 setPackage(boolean) + ObjectValueWrapper.java:256
pub fn set_package(sema: &mut Sema, ob: ObjId, package_flag: bool) {
    if let Some(w) = wrapped(sema, ob) {
        return set_package(sema, w, package_flag);
    }
    sema.objects[ob]
        .flags
        .set(ObjFlags::IS_PACKAGE, package_flag);
}

// java: ObjectValue.java:887 isPackage() + ObjectValueWrapper.java:261
pub fn is_package(sema: &Sema, ob: ObjId) -> bool {
    match wrapped(sema, ob) {
        Some(w) => is_package(sema, w),
        None => sema.objects[ob].flags.contains(ObjFlags::IS_PACKAGE),
    }
}

// java: ObjectValue.java:833 isInterface() + ObjectValueWrapper.java:221
pub fn is_interface(sema: &Sema, ob: ObjId) -> bool {
    if let Some(w) = wrapped(sema, ob) {
        return is_interface(sema, w);
    }
    sema.objects[ob]
        .builder
        .and_then(|b| sema.builders[b].as_class())
        .is_some_and(|c| c.is_interface)
}

// java: ObjectValue.java:838 canEarlyBind() + ObjectValueWrapper.java:226
pub fn can_early_bind(sema: &Sema, ob: ObjId) -> bool {
    if let Some(w) = wrapped(sema, ob) {
        return can_early_bind(sema, w);
    }
    sema.objects[ob]
        .builder
        .and_then(|b| sema.builders[b].as_instance())
        .is_none_or(|i| i.can_early_bind)
}

/// `ns_kind == kind` for a namespace, else `false` (the wrapper's overrides
/// are commented out).
// java: n/a — shared body of the NamespaceValue is* overrides
fn ns_kind_is(sema: &Sema, ob: ObjId, kind: NsKind) -> bool {
    sema.objects[ob]
        .ns_data()
        .is_some_and(|d| d.ns_kind == kind)
}

// java: ObjectValue.java:902 isInternal() + NamespaceValue.java:41
pub fn is_internal(sema: &Sema, ob: ObjId) -> bool {
    ns_kind_is(sema, ob, NsKind::Internal)
}

// java: ObjectValue.java:907 isProtected() + NamespaceValue.java:46
pub fn is_protected(sema: &Sema, ob: ObjId) -> bool {
    ns_kind_is(sema, ob, NsKind::Protected)
}

// java: ObjectValue.java:912 isPrivate() + NamespaceValue.java:51
pub fn is_private(sema: &Sema, ob: ObjId) -> bool {
    ns_kind_is(sema, ob, NsKind::Private)
}

/// `NS_PUBLIC` for a non-namespace object.
// java: ObjectValue.java:917 getNamespaceKind() + NamespaceValue.java:61
pub fn get_namespace_kind(sema: &Sema, ob: ObjId) -> NsKind {
    sema.objects[ob]
        .ns_data()
        .map_or(NsKind::Public, |d| d.ns_kind)
}

// java: ObjectValue.java:922 isConfigNS() + NamespaceValue.java:56
pub fn is_config_ns(sema: &Sema, ob: ObjId) -> bool {
    sema.objects[ob].ns_data().is_some_and(|d| d.config_ns)
}

/// Appends unless already present.
// java: ObjectValue.java:930 addBaseObj(ObjectValue)
pub fn add_base_obj(sema: &mut Sema, ob: ObjId, base: ObjId) {
    let base_objs = &mut sema.objects[ob].base_objs;
    if !base_objs.contains(&base) {
        base_objs.push(base);
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{Options, Session};
    use std::path::PathBuf;

    fn session() -> (Session, crate::idx::FileId) {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("t.as"));
        (sess, f)
    }

    fn named_ns(cx: &mut Cx, name: &str, kind: NsKind) -> NsId {
        let n = cx.sema.new_namespace(kind);
        cx.sema.objects[n.obj()].name = cx.atoms.intern(name);
        n
    }

    #[test]
    fn define_name_then_has_name_get_and_remove_name() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let ob = new_plain(cx.sema);
        let p = named_ns(&mut cx, "", NsKind::Public);
        let x = cx.atoms.intern("x");
        let var = TokenKind::Var as i32;
        let get_k = TokenKind::Get as i32;
        assert!(!has_name(&mut cx, ob, var, x, p));
        let id = add_variable_slot(&mut cx, ob, None, 0);
        assert_eq!(define_name(&mut cx, ob, var, x, p, id), 1);
        assert_eq!(define_name(&mut cx, ob, var, x, p, id), 0);
        assert!(has_name(&mut cx, ob, var, x, p));
        assert!(has_name_unqualified(&mut cx, ob, x, var));
        // A VAR name is not a GET name.
        assert!(!has_name(&mut cx, ob, get_k, x, p));
        assert_eq!(get_slot_index(&mut cx, ob, var, x, Some(p)), id);
        // removeName keeps the entry with slot -1.
        assert!(remove_name(&mut cx, ob, var, x, p));
        assert!(!has_name(&mut cx, ob, var, x, p));
        assert!(has_name_unqualified(&mut cx, ob, x, var));
        assert_eq!(get_names(cx.sema, ob).map(Names::size), Some(1));
        // A removed name can be defined again (same entry, new slot).
        assert_eq!(define_name(&mut cx, ob, var, x, p, 9), 1);
        assert_eq!(get_index(cx.sema, ob, x, p, NameKind::Var), 9);
        assert_eq!(get_names(cx.sema, ob).map(Names::size), Some(1));
    }

    #[test]
    fn remove_name_without_names_is_a_no_op() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let ob = new_plain(cx.sema);
        let p = named_ns(&mut cx, "", NsKind::Public);
        let x = cx.atoms.intern("x");
        assert!(remove_name(&mut cx, ob, TokenKind::Var as i32, x, p));
        assert!(get_names(cx.sema, ob).is_none());
    }

    #[test]
    fn slots_are_sorted_by_id_and_found_through_base_objects() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let base = new_plain(cx.sema);
        let ob = new_plain(cx.sema);
        let b1 = add_method_slot(&mut cx, base, None);
        let o1 = add_variable_slot(&mut cx, ob, None, 3);
        assert_eq!((b1, o1), (1, 2));
        cx.sema.statics.push_expected_slot_id(40);
        let o40 = add_method_slot(&mut cx, ob, None);
        cx.sema.statics.push_expected_slot_id(10);
        let o10 = add_method_slot(&mut cx, ob, None);
        assert_eq!((o40, o10), (40, 10));
        let ids: Vec<i32> = cx.sema.objects[ob]
            .slots
            .iter()
            .map(|&s| cx.sema.slots[s].id)
            .collect();
        assert_eq!(ids, vec![2, 10, 40]);
        assert_eq!(get_slot(&mut cx, ob, b1), None);
        add_base_obj(cx.sema, ob, base);
        add_base_obj(cx.sema, ob, base);
        assert_eq!(cx.sema.objects[ob].base_objs, vec![base]);
        let s = get_slot(&mut cx, ob, b1).expect("found in base");
        assert_eq!(cx.sema.slots[s].declared_by, Some(base));
        // addSlot with an id already present is a no-op.
        let dup = cx.sema.slots.push(Slot::new_method(None, 10));
        add_slot(cx.sema, ob, dup);
        assert_eq!(cx.sema.objects[ob].slots.len(), 3);
    }

    #[test]
    fn protected_namespace_is_swapped_for_base_lookups() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let base = new_plain(cx.sema);
        let ob = new_plain(cx.sema);
        let prot = named_ns(&mut cx, "Sub", NsKind::Protected);
        let base_prot = named_ns(&mut cx, "Base", NsKind::Protected);
        let p = named_ns(&mut cx, "", NsKind::Public);
        let x = cx.atoms.intern("x");
        let var = TokenKind::Var as i32;
        let id = add_variable_slot(&mut cx, base, None, 0);
        define_name(&mut cx, base, var, x, base_prot, id);
        add_base_obj(cx.sema, ob, base);
        set_protected_namespaces(cx.sema, ob, Some(prot), Some(base_prot));
        assert!(has_name(&mut cx, ob, var, x, prot));
        assert!(!has_name(&mut cx, ob, var, x, p));
        assert_eq!(get_index(cx.sema, ob, x, prot, NameKind::Var), id);
        // hasNames: the caller's list is restored afterwards.
        let mut nss = vec![p, prot];
        let found = has_names(&mut cx, ob, var, x, &mut nss, true);
        assert_eq!(found, Some(vec![base_prot]));
        assert_eq!(nss, vec![p, prot]);
        assert_eq!(has_names(&mut cx, ob, var, x, &mut nss, false), None);
    }

    #[test]
    fn has_names_collects_own_then_base_matches() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let base = new_plain(cx.sema);
        let ob = new_plain(cx.sema);
        let p = named_ns(&mut cx, "", NsKind::Public);
        let i = named_ns(&mut cx, "pkg", NsKind::Internal);
        let x = cx.atoms.intern("x");
        let m = TokenKind::Function as i32;
        define_names(&mut cx, base, m, x, &[p, i], 5);
        define_name(&mut cx, ob, m, x, i, 6);
        add_base_obj(cx.sema, ob, base);
        let mut nss = vec![p, i];
        assert_eq!(
            has_names(&mut cx, ob, m, x, &mut nss, true),
            Some(vec![i, p, i])
        );
    }

    #[test]
    fn init_only_view_hides_non_set_names_and_bases() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let ob = new_plain(cx.sema);
        let p = named_ns(&mut cx, "", NsKind::Public);
        let x = cx.atoms.intern("x");
        let set = TokenKind::Set as i32;
        define_name(&mut cx, ob, set, x, p, 1);
        cx.sema.objects[ob].flags |= ObjFlags::INIT_ONLY_VIEW;
        assert!(has_name(&mut cx, ob, set, x, p));
        assert!(!has_name(&mut cx, ob, TokenKind::Get as i32, x, p));
    }

    #[test]
    fn wrapper_delegates_names_and_values_but_owns_slots_and_type() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let inner = new_plain(cx.sema);
        let w = new_wrapper(cx.sema, inner);
        let p = named_ns(&mut cx, "", NsKind::Public);
        let x = cx.atoms.intern("x");
        let var = TokenKind::Var as i32;
        define_name(&mut cx, w, var, x, p, 3);
        assert!(get_names(cx.sema, inner).is_some());
        assert!(cx.sema.objects[w].names.is_none());
        assert!(has_name(&mut cx, w, var, x, p));
        let v = cx.atoms.intern("true");
        set_value(cx.sema, w, v);
        assert!(has_value(cx.sema, inner));
        assert!(boolean_value(cx.sema, cx.atoms, w));
        set_package(cx.sema, w, true);
        assert!(is_package(cx.sema, inner));
        // addMethodSlot is final: the wrapper keeps its own slot list, but
        // getSlot is delegated, so the wrapper cannot see its own slot.
        let id = add_method_slot(&mut cx, w, None);
        assert_eq!(cx.sema.objects[w].slots.len(), 1);
        assert_eq!(get_slot(&mut cx, w, id), None);
        // proto() delegates.
        let pr = new_plain(cx.sema);
        init_instance(cx.sema, inner, Some(pr), None);
        assert_eq!(proto(cx.sema, w), Some(pr));
        // A wrapper searched without base objects answers from its own table.
        let mut nss = vec![p];
        assert_eq!(has_names(&mut cx, w, var, x, &mut nss, false), None);
        assert_eq!(has_names(&mut cx, w, var, x, &mut nss, true), Some(vec![p]));
    }

    #[test]
    fn slot_id_cache_replays_saved_ids() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let ob = new_plain(cx.sema);
        for id in [5, 6, 7, 20, 21] {
            cx.sema.statics.push_expected_slot_id(id);
            add_method_slot(&mut cx, ob, None);
        }
        let s = &cx.sema.objects[ob].slots;
        let cache = SlotIdCache::new(cx.sema, s);
        assert_eq!(cache.slot_id_boundaries, vec![5, 7, 20, 21]);
        cx.sema.objects[ob].slot_ids = Some(cache);
        cx.sema.objects[ob].slots.clear();
        let ids: Vec<i32> = (0..7).map(|_| add_method_slot(&mut cx, ob, None)).collect();
        // The counter was never advanced by the expected ids, so new ids
        // continue at 1 once the ranges are used up.
        assert_eq!(ids, vec![5, 6, 7, 20, 21, 1, 2]);
    }

    #[test]
    fn compare_to_is_java_string_compare() {
        let (mut sess, f) = session();
        let cx = sess.cx(f);
        let a = new_plain(cx.sema);
        let b = new_plain(cx.sema);
        cx.sema.objects[a].name = cx.atoms.intern("ab");
        cx.sema.objects[b].name = cx.atoms.intern("b");
        assert_eq!(compare_to(cx.sema, cx.atoms, a, b), -1);
        cx.sema.objects[b].name = cx.atoms.intern("abcd");
        assert_eq!(compare_to(cx.sema, cx.atoms, a, b), -2);
    }

    #[test]
    fn namespace_predicates() {
        let (mut sess, f) = session();
        let cx = sess.cx(f);
        let plain = new_plain(cx.sema);
        let prot = cx.sema.new_namespace(NsKind::Protected).obj();
        assert_eq!(get_namespace_kind(cx.sema, plain), NsKind::Public);
        assert_eq!(get_namespace_kind(cx.sema, prot), NsKind::Protected);
        assert!(is_protected(cx.sema, prot));
        assert!(!is_private(cx.sema, prot) && !is_internal(cx.sema, prot));
        assert!(!is_protected(cx.sema, plain) && !is_config_ns(cx.sema, plain));
        let w = new_wrapper(cx.sema, prot);
        // The wrapper's namespace overrides are commented out in Java.
        assert!(!is_protected(cx.sema, w));
    }
}
