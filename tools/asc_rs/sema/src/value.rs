// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of Value.java, ObjectValue.java (fields), ObjectValueWrapper.java (fields), QName.java, ParameterizedName.java
//!
//! The semantic value model (DESIGN.md §2.4). This file holds the *data*:
//! [`Value`], [`ObjectValue`] with every Java field, [`ObjKind`] (the Java
//! subclasses `TypeValue`, `NamespaceValue`/`UnresolvedNamespace`,
//! `ObjectValueWrapper`) and [`QName`]. The `ObjectValue` methods live in
//! [`crate::object`], `TypeValue` methods in [`crate::types`], namespace
//! methods in [`crate::namespace`].
//!
//! Java fields that only cache a derived value (`QName.fullname`,
//! `ParameterizedName.namepart`) are not stored: the Rust functions recompute
//! and intern them, which gives the same `Atom`.

use bitflags::bitflags;

use asc_syntax::ast::NumberUsageId;

use crate::idx::{Atom, BuilderId, LookupMap, NodeId, ObjId, SlotId, TypeInfoId};
use crate::jvm::Wtf8Buf;
use crate::names::Names;
use crate::namespace::{NamespaceData, NsId};
use crate::session::Sema;
use crate::types::{TypeData, TypeId};

/// Java `abstract class Value`: `Obj(ObjId)` or `Ref(RefId)` (with
/// `as_obj`, `as_ref`, `is_reference`). The canonical definition is in the
/// AST crate, which stores values on nodes and sits below sema.
/// `MetaDataEvaluator.KeylessValue`/`KeyValuePair` (the only other `Value`
/// subclasses) are [`crate::metadata::MetaValue`].
pub use asc_syntax::ast::Value;

bitflags! {
    /// `Value.flags` as used by `ObjectValue` (the `ReferenceValue` use of the
    /// same int is split into typed fields, see [`crate::reference`]), plus
    /// the Java `boolean` fields of `ObjectValue`.
    #[derive(Copy, Clone, PartialEq, Eq, Hash, Debug, Default)]
    pub struct ObjFlags: u32 {
        /// `Value.HAS_VALUE_Flag`
        const HAS_VALUE = 1;
        /// `Value.IS_PACKAGE_Flag`
        const IS_PACKAGE = 8;
        /// `ObjectValue.init_only_view`
        const INIT_ONLY_VIEW = 1 << 16;
    }
}

/// Java `ObjectValue` and its subclasses, one arena entry per Java object.
///
/// Every Java field is here. Java `null` collections are `Option`/empty as
/// noted per field.
#[derive(Clone, Debug)]
pub struct ObjectValue {
    /// `ObjectValue.name` (interned, `""` by default).
    pub name: Atom,
    /// `ObjectValue.value` (private, `""` by default; `HAS_VALUE` says whether
    /// `setValue` was called).
    pub value: Atom,
    /// `Value.flags` + `init_only_view`.
    pub flags: ObjFlags,
    /// `ObjectValue.builder`. Shared with the wrapped object by
    /// `ObjectValueWrapper` (DESIGN.md §0.3).
    pub builder: Option<BuilderId>,
    /// `ObjectValue.type`.
    pub ty: Option<TypeInfoId>,
    /// `ObjectValue.numberUsage`: a handle, because Java shares the
    /// `NumberUsage` object with the AST and mutates it (`Sema::number_usages`).
    pub number_usage: Option<NumberUsageId>,
    /// `ObjectValue.names` (`null` until the first `defineName`).
    pub names: Option<Names>,
    /// `ObjectValue.slots` (`Slots`, `null` = empty): **sorted ascending by
    /// `Slot.id`** (`Slots.put` is a binary insertion, `getByID` a binary
    /// search). Slots are shared between objects (`Builder.Inherit*`).
    pub slots: Vec<SlotId>,
    /// `ObjectValue._proto_`.
    pub proto: Option<ObjId>,
    /// `ObjectValue.base_objs` (base class and interfaces; `null` = empty;
    /// `addBaseObj` keeps it duplicate-free in insertion order).
    pub base_objs: Vec<ObjId>,
    /// `ObjectValue.protected_ns`.
    pub protected_ns: Option<NsId>,
    /// `ObjectValue.base_protected_ns`.
    pub base_protected_ns: Option<NsId>,
    /// `ObjectValue.slot_ids` (`SlotIDCache`, set by `clearInstance` with
    /// `save_slot_ids`).
    pub slot_ids: Option<SlotIdCache>,
    /// `ObjectValue.method_info` (`-1` until `FinishMethod`).
    pub method_info: i32,
    /// `ObjectValue.var_count`.
    pub var_count: i32,
    /// `ObjectValue.activation`.
    pub activation: Option<ObjId>,
    /// `ObjectValue.deferredClassMap` (`HashMap<TypeValue,ClassDefinitionNode>`,
    /// `null` until `getDeferredClassMap`). Only `put`/`get` (CodeGenerator),
    /// never iterated, so identity hashing does not matter (PORTING.md §1).
    pub deferred_class_map: Option<LookupMap<TypeId, NodeId>>,
    /// Which Java subclass this object is.
    pub kind: ObjKind,
}

/// The Java subclass of an [`ObjectValue`].
#[derive(Clone, Debug)]
pub enum ObjKind {
    /// Plain `ObjectValue`.
    Plain,
    /// `TypeValue`.
    Type(Box<TypeData>),
    /// `NamespaceValue` / `UnresolvedNamespace`.
    Namespace(NamespaceData),
    /// `ObjectValueWrapper` (field `wrapped`). Almost every method delegates
    /// to the wrapped object; `builder`, `ty` and `getType` are its own.
    Wrapper(ObjId),
}

/// Copyable discriminant of [`ObjKind`], for `match` without holding a borrow.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum ObjTag {
    Plain,
    Type,
    Namespace,
    Wrapper,
}

impl ObjKind {
    // java: n/a — copyable discriminant for dispatch
    pub fn tag(&self) -> ObjTag {
        match self {
            ObjKind::Plain => ObjTag::Plain,
            ObjKind::Type(_) => ObjTag::Type,
            ObjKind::Namespace(_) => ObjTag::Namespace,
            ObjKind::Wrapper(_) => ObjTag::Wrapper,
        }
    }
}

impl ObjectValue {
    /// The field defaults every Java constructor starts from
    /// (`ObjectValue()`: `method_info = -1`, everything else null/0/"").
    // java: ObjectValue.java:170 ObjectValue()
    pub fn new(kind: ObjKind) -> Self {
        ObjectValue {
            name: Atom::EMPTY,
            value: Atom::EMPTY,
            flags: ObjFlags::empty(),
            builder: None,
            ty: None,
            number_usage: None,
            names: None,
            slots: Vec::new(),
            proto: None,
            base_objs: Vec::new(),
            protected_ns: None,
            base_protected_ns: None,
            slot_ids: None,
            method_info: -1,
            var_count: 0,
            activation: None,
            deferred_class_map: None,
            kind,
        }
    }

    /// `this instanceof TypeValue ? (TypeValue)this : null` on the data.
    // java: n/a — typed view of ObjKind::Type
    pub fn type_data(&self) -> Option<&TypeData> {
        match &self.kind {
            ObjKind::Type(t) => Some(t),
            _ => None,
        }
    }

    // java: n/a — typed view of ObjKind::Type
    pub fn type_data_mut(&mut self) -> Option<&mut TypeData> {
        match &mut self.kind {
            ObjKind::Type(t) => Some(t),
            _ => None,
        }
    }

    /// `this instanceof NamespaceValue ? (NamespaceValue)this : null` on the data.
    // java: n/a — typed view of ObjKind::Namespace
    pub fn ns_data(&self) -> Option<&NamespaceData> {
        match &self.kind {
            ObjKind::Namespace(n) => Some(n),
            _ => None,
        }
    }

    // java: n/a — typed view of ObjKind::Namespace
    pub fn ns_data_mut(&mut self) -> Option<&mut NamespaceData> {
        match &mut self.kind {
            ObjKind::Namespace(n) => Some(n),
            _ => None,
        }
    }
}

/// Java `ObjectValue.SlotIDCache` (private static inner class): replays the
/// slot ids of a recompiled object so that its slots get the same ids again.
#[derive(Clone, Debug, Default)]
pub struct SlotIdCache {
    /// `slot_id_boundaries` (pairs `lo, hi` of contiguous id ranges).
    pub slot_id_boundaries: Vec<i32>,
    /// `cur_range_index`
    pub cur_range_index: i32,
    /// `cur_slot_id`
    pub cur_slot_id: i32,
}

impl SlotIdCache {
    // java: ObjectValue.java:977 SlotIDCache.SlotIDCache(Slots)
    pub fn new(sema: &Sema, slots: &[SlotId]) -> Self {
        let mut cache = SlotIdCache {
            slot_id_boundaries: Vec::new(),
            cur_range_index: 0,
            cur_slot_id: -1,
        };
        cache.init(sema, slots);
        cache
    }

    /// Records the contiguous id ranges of `slots` (sorted by id) as
    /// `lo, hi` pairs.
    // java: ObjectValue.java:981 SlotIDCache.init(Slots)
    pub fn init(&mut self, sema: &Sema, slots: &[SlotId]) {
        self.cur_range_index = 0;
        self.cur_slot_id = -1;
        if slots.is_empty() {
            return;
        }
        let id_at = |i: usize| sema.slots[slots[i]].id;
        let lo_id = id_at(0);
        let hi_id = id_at(slots.len() - 1);
        if slots.len() as i32 - 1 == hi_id.wrapping_sub(lo_id) {
            // Contiguous slot ids
            self.slot_id_boundaries = vec![lo_id, hi_id];
        } else {
            // Some non contiguous slot ids.
            let mut b = Vec::with_capacity(6);
            let mut last_id = lo_id;
            let mut start_id = lo_id;
            for i in 1..slots.len() {
                let id = id_at(i);
                if id != last_id.wrapping_add(1) {
                    b.push(start_id);
                    b.push(last_id);
                    start_id = id;
                }
                last_id = id;
            }
            b.push(start_id);
            b.push(last_id);
            self.slot_id_boundaries = b;
        }
        self.cur_slot_id = self.slot_id_boundaries[0];
    }

    /// Takes the session statics (for `cx.statics.getNextSlotID()`), not the
    /// whole `Context`.
    // java: ObjectValue.java:1021 SlotIDCache.getNextSlotID(Context)
    pub fn get_next_slot_id(&mut self, statics: &mut crate::session::Statics) -> i32 {
        let b = &self.slot_id_boundaries;
        let last = *b
            .last()
            .expect("asc: NPE: SlotIDCache without slot id ranges");
        let len = b.len() as i32;
        let mut slot_id = -1;
        if self.cur_slot_id > last {
            slot_id = statics.get_next_slot_id();
        }
        while slot_id == -1 && self.cur_range_index < len - 1 {
            let hi = b[(self.cur_range_index + 1) as usize];
            if self.cur_slot_id > hi {
                self.cur_range_index += 2;
                if self.cur_range_index < len - 1 {
                    self.cur_slot_id = b[self.cur_range_index as usize];
                }
            } else {
                slot_id = self.cur_slot_id;
                self.cur_slot_id += 1;
            }
        }
        if slot_id == -1 {
            slot_id = statics.get_next_slot_id();
        }
        slot_id
    }
}

/// Java `QName` and `ParameterizedName` (`type_params` is `Some` exactly for a
/// `ParameterizedName`, even when empty).
///
/// `equals`/`hashCode` are derived: Java compares `ns` by identity (an
/// `ObjectValue` does not override `equals`), which is `NsId` equality, and
/// the name by value, which is `Atom` equality.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct QName {
    /// `QName.ns` (`null` is possible: `toString` checks it).
    pub ns: Option<NsId>,
    /// `QName.name`
    pub name: Atom,
    /// `ParameterizedName.type_params`.
    pub type_params: Option<Box<[QName]>>,
}

impl QName {
    // java: QName.java:28 QName(ObjectValue,String)
    pub fn new(ns: Option<NsId>, name: Atom) -> Self {
        QName {
            ns,
            name,
            type_params: None,
        }
    }

    /// `ParameterizedName(ObjectList<QName> type_names, ObjectValue ns, String name)`.
    /// The `(ns, name, ObjectList<TypeValue>)` constructor maps the types to
    /// their `name` first; callers do that with [`crate::types`].
    // java: ParameterizedName.java:45 ParameterizedName(ObjectList<QName>,ObjectValue,String) + :37
    pub fn new_parameterized(type_names: Vec<QName>, ns: Option<NsId>, name: Atom) -> Self {
        QName {
            ns,
            name,
            type_params: Some(type_names.into_boxed_slice()),
        }
    }

    // java: n/a — `instanceof ParameterizedName`
    pub fn is_parameterized(&self) -> bool {
        self.type_params.is_some()
    }

    /// `name + ".<" + each type parameter's toString() + ">"`, interned
    /// (no separator between the parameters, as in Java). Only meaningful
    /// for a `ParameterizedName`.
    // java: ParameterizedName.java:77 getNamePart()
    pub fn get_name_part(&self, sema: &Sema, atoms: &mut crate::idx::Interner) -> Atom {
        let params = self
            .type_params
            .as_deref()
            .expect("asc: getNamePart on a QName that is not a ParameterizedName");
        let parts: Vec<Atom> = params
            .iter()
            .map(|p| p.to_java_string(sema, atoms))
            .collect();
        let mut s = Wtf8Buf::new();
        s.push_wtf8(atoms.wtf8(self.name));
        s.push_str(".<");
        for p in parts {
            s.push_wtf8(atoms.wtf8(p));
        }
        s.push_str(">");
        atoms.intern_wtf8(&s)
    }

    /// `QName.toString()` / `ParameterizedName.toString()`: `ns.name + ":" +
    /// name` (or the name part), interned. Used for output and as map key.
    // java: QName.java:51 toString() + ParameterizedName.java:93
    pub fn to_java_string(&self, sema: &Sema, atoms: &mut crate::idx::Interner) -> Atom {
        let local = if self.is_parameterized() {
            self.get_name_part(sema, atoms)
        } else {
            self.name
        };
        match self.ns.map(|ns| sema.ns_name(ns)) {
            // public: just the name
            Some(ns_name) if ns_name != Atom::EMPTY => {
                let mut s = Wtf8Buf::new();
                s.push_wtf8(atoms.wtf8(ns_name));
                s.push_str(":");
                s.push_wtf8(atoms.wtf8(local));
                atoms.intern_wtf8(&s)
            }
            _ => local,
        }
    }
}

/// Value-level dispatch of the Java `Value` virtuals (`getValue`, `getType`,
/// …) to `ObjectValue`/`TypeValue`/`ReferenceValue`.
pub mod dispatch {
    use super::{ObjKind, Value};
    use crate::cx::Cx;
    use crate::idx::{Atom, Interner, TypeInfoId};
    use crate::session::Sema;
    use crate::types::TypeId;

    // java: Value.java:46 getValue(Context)
    pub fn get_value(cx: &mut Cx, v: Value) -> Option<Value> {
        match v {
            Value::Obj(_) => Some(v),
            Value::Ref(r) => crate::reference::get_value(cx, r),
        }
    }

    // java: Value.java:51 getType(Context)
    pub fn get_type(cx: &mut Cx, v: Value) -> Option<TypeInfoId> {
        match v {
            Value::Obj(o) => Some(crate::object::get_type(cx, o)),
            Value::Ref(r) => {
                let kind = cx.sema.refs[r].get_kind();
                Some(crate::reference::get_type(cx, r, kind))
            }
        }
    }

    /// `TypeValue.type_id` for a type (not through a wrapper, which does not
    /// override it), else 0.
    // java: Value.java:56 getTypeId() + TypeValue.java:186
    pub fn get_type_id(sema: &Sema, v: Value) -> i32 {
        match v {
            Value::Obj(o) => sema.objects[o].type_data().map_or(0, |t| t.type_id),
            Value::Ref(_) => 0,
        }
    }

    /// `ObjectValue.booleanValue()` (`getValue().equals("true")`, through a
    /// wrapper); `ReferenceValue` keeps `Value`'s `false`.
    // java: Value.java:71 booleanValue() + ObjectValue.java:877
    pub fn boolean_value(sema: &Sema, atoms: &Interner, v: Value) -> bool {
        match v {
            Value::Obj(o) => crate::object::boolean_value(sema, atoms, o),
            Value::Ref(_) => false,
        }
    }

    /// `ObjectValue.hasValue()` (`HAS_VALUE`); a reference has none.
    // java: Value.java:81 hasValue() + ObjectValue.java:872
    pub fn has_value(sema: &Sema, v: Value) -> bool {
        match v {
            Value::Obj(o) => crate::object::has_value(sema, o),
            Value::Ref(_) => false,
        }
    }

    /// Only `TypeValue` overrides it (its name). Every other value prints
    /// `Object.toString()`, `<class>@<identity hash>`; the hash is printed
    /// as `0`. `ObjectValueWrapper` does not forward it, so a wrapped type
    /// prints the wrapper.
    // java: Value.java:76 getPrintableName() + TypeValue.java:242
    pub fn get_printable_name(sema: &Sema, atoms: &mut Interner, v: Value) -> Atom {
        let class = match v {
            Value::Obj(o) => match &sema.objects[o].kind {
                ObjKind::Type(_) => return crate::types::get_printable_name(sema, TypeId(o)),
                ObjKind::Plain => "ObjectValue",
                ObjKind::Namespace(n) if n.unresolved.is_some() => "UnresolvedNamespace",
                ObjKind::Namespace(_) => "NamespaceValue",
                ObjKind::Wrapper(_) => "ObjectValueWrapper",
            },
            Value::Ref(_) => "ReferenceValue",
        };
        // NONDET-IN-JAVA: `Object.hashCode()` is the identity hash. No
        // caller reaches this (the only one passes a coercion's TypeValue).
        atoms.intern(&format!("macromedia.asc.semantics.{class}@0"))
    }
}

#[cfg(test)]
mod tests {
    use super::Value;
    use super::dispatch::{boolean_value, get_printable_name};
    use crate::namespace::NsKind;
    use crate::object;
    use crate::session::{Options, Session};
    use std::path::PathBuf;

    #[test]
    fn boolean_value_reads_the_value_through_wrappers_and_refs_are_false() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("t.as"));
        let cx = sess.cx(f);
        let ob = object::new_plain(cx.sema);
        assert!(!boolean_value(cx.sema, cx.atoms, Value::Obj(ob)));
        let t = cx.atoms.intern("true");
        object::set_value(cx.sema, ob, t);
        assert!(boolean_value(cx.sema, cx.atoms, Value::Obj(ob)));
        let w = object::new_wrapper(cx.sema, ob);
        assert!(boolean_value(cx.sema, cx.atoms, Value::Obj(w)));
        let tt = cx.atoms.intern("True");
        object::set_value(cx.sema, ob, tt);
        assert!(!boolean_value(cx.sema, cx.atoms, Value::Obj(w)));

        let ns = cx.sema.new_namespace(NsKind::Public);
        let x = cx.atoms.intern("x");
        let r = crate::reference::new_single_ns_in(cx.sema, None, x, ns, 0);
        assert!(!boolean_value(cx.sema, cx.atoms, Value::Ref(r)));
    }

    #[test]
    fn printable_name_is_the_type_name_else_the_java_class() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("t.as"));
        let mut cx = sess.cx(f);
        let int = cx.int_type();
        let a = get_printable_name(cx.sema, cx.atoms, Value::Obj(int.obj()));
        assert_eq!(cx.atoms.str(a), "int");

        let w = object::new_wrapper(cx.sema, int.obj());
        let a = get_printable_name(cx.sema, cx.atoms, Value::Obj(w));
        assert_eq!(
            cx.atoms.str(a),
            "macromedia.asc.semantics.ObjectValueWrapper@0"
        );
        let ob = object::new_plain(cx.sema);
        let a = get_printable_name(cx.sema, cx.atoms, Value::Obj(ob));
        assert_eq!(cx.atoms.str(a), "macromedia.asc.semantics.ObjectValue@0");
        let ns = cx.sema.new_namespace(NsKind::Public);
        let a = get_printable_name(cx.sema, cx.atoms, Value::Obj(ns.obj()));
        assert_eq!(cx.atoms.str(a), "macromedia.asc.semantics.NamespaceValue@0");
        let x = cx.atoms.intern("x");
        let r = crate::reference::new_single_ns_in(cx.sema, None, x, ns, 0);
        let a = get_printable_name(cx.sema, cx.atoms, Value::Ref(r));
        assert_eq!(cx.atoms.str(a), "macromedia.asc.semantics.ReferenceValue@0");
    }
}
