// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ActionBlockEmitter.java (infos)
//!
//! Owner: WP I2. Method/metadata/class/package infos and disp ids.
//!
//! ORDERING: mirrors ActionBlockEmitter.GetMethodInfo / GetMetadataInfo /
//! GetClassInfo / GetPackageInfo (first-call order decides the method_info,
//! metadata, class and script indices); do not reorder.
//!
//! Java often encodes "in place" into a table element and then calls
//! `ab.addBytesToTable(table, thatElement)`: the element is already in the
//! table, so that call never appends, and its result is ignored. The port
//! encodes into `table[i]` and drops the `addBytesToTable` call.

use asc_sema::Cx;
use asc_sema::cx::NO_POS;
use asc_sema::idx::{Atom, MetaId, SlotId};
use asc_sema::jvm::Wtf8Buf;
use asc_sema::metadata::MetaValue;
use asc_sema::namespace::NsId;
use asc_sema::unit::InfoId;
use asc_sema::value::QName;

use super::AbcEmitter;
use crate::factory;

/// Java `lhs.equals(rhs)` for `QName`/`ParameterizedName`: the namespace by
/// identity, the name by value; a `ParameterizedName` is equal only to a
/// `ParameterizedName`, but a plain `QName` also equals a `ParameterizedName`
/// with the same namespace and name (Java's `equals` is asymmetric).
// java: QName.java:34 equals(Object) + ParameterizedName.java:51
pub(super) fn qname_equals(lhs: &QName, rhs: &QName) -> bool {
    // `ns.equals(…)` on a null namespace is a Java NPE.
    let ns = lhs
        .ns
        .expect("asc: NPE: QName.equals with a null namespace");
    let base = Some(ns) == rhs.ns && lhs.name == rhs.name;
    match (&lhs.type_params, &rhs.type_params) {
        (None, _) => base,
        (Some(_), None) => false,
        (Some(lp), Some(rp)) => {
            if !base || lp.len() != rp.len() {
                return false;
            }
            // QUIRK: Java compares every parameter with `rp.type_params.at(1)`
            // (an `IndexOutOfBoundsException` when there is only one).
            lp.iter().all(|p| {
                let r1 = rp.get(1).expect(
                    "asc: ParameterizedName.equals reads type_params.at(1) (IndexOutOfBounds)",
                );
                qname_equals(p, r1)
            })
        }
    }
}

impl AbcEmitter {
    // java: ActionBlockEmitter.java:1159 MakeDispatchMethod(Context)
    pub fn make_dispatch_method(&mut self, cx: &mut Cx) {
        let _ = cx;
    }

    /// The method_info index of the internal method `name`, creating an
    /// empty method_info the first time (`StartMethod` asks first, so the
    /// order of `StartMethod` calls numbers the methods).
    // java: ActionBlockEmitter.java:1173 GetMethodInfo(String)
    pub fn get_method_info(&mut self, cx: &mut Cx, name: Atom) -> i32 {
        let id = match cx.sema.units[self.unit].lookup_method_info(name) {
            InfoId::Existing(id) => return id,
            InfoId::New(id) => id,
        };
        self.ab.methods.push(Vec::new());
        if cx.sema.units[self.unit].method_infos.len() != self.ab.methods.len() {
            cx.internal_error(
                NO_POS,
                "internal error: internal method name and info out of sync",
            );
        }
        id
    }

    /// The metadata index of the metadata key `name` (see
    /// [`AbcEmitter::add_metadata_info`]), creating an empty entry the first
    /// time.
    // java: ActionBlockEmitter.java:1193 GetMetadataInfo(String)
    pub fn get_metadata_info(&mut self, cx: &mut Cx, name: Atom) -> i32 {
        let id = match cx.sema.units[self.unit].lookup_metadata_info(name) {
            InfoId::Existing(id) => return id,
            InfoId::New(id) => id,
        };
        self.ab.metadata.push(Vec::new());
        if cx.sema.units[self.unit].metadata_infos.len() != self.ab.metadata.len() {
            cx.internal_error(
                NO_POS,
                "internal error: internal metadata name and info out of sync",
            );
        }
        id
    }

    /// The class index of `name` (linear search with Java `QName.equals`),
    /// creating empty class and instance infos the first time.
    // java: ActionBlockEmitter.java:1227 GetClassInfo(QName)
    pub fn get_class_info(&mut self, cx: &mut Cx, name: &QName) -> i32 {
        if let Some(i) = self.class_infos.iter().position(|c| qname_equals(c, name)) {
            return i as i32;
        }
        let i = self.class_infos.len() as i32;
        self.class_infos.push(name.clone());
        self.ab.classes.push(Vec::new());
        self.ab.instances.push(Vec::new());
        if self.class_infos.len() != self.ab.classes.len() {
            cx.internal_error(
                NO_POS,
                "internal error: internal class name and info out of sync",
            );
        }
        i
    }

    /// The script index of the program `name`, creating an empty script
    /// info the first time; with `dont_add`, `-1` when absent.
    // java: ActionBlockEmitter.java:1254 GetPackageInfo(String, boolean)
    pub fn get_package_info(&mut self, cx: &mut Cx, name: Atom, dont_add: bool) -> i32 {
        if let Some(i) = self.package_infos.iter().position(|&p| p == name) {
            return i as i32;
        }
        if dont_add {
            return -1;
        }
        let i = self.package_infos.len() as i32;
        self.package_infos.push(name);
        self.ab.scripts.push(Vec::new());
        if self.package_infos.len() != self.ab.scripts.len() {
            cx.internal_error(
                NO_POS,
                "internal error: internal class name and info out of sync",
            );
        }
        i
    }

    /// The 1-based disp id of `name` (the namespaces are unused).
    // java: ActionBlockEmitter.java:1285 GetMethodId(String, Namespaces)
    pub fn get_method_id(&mut self, cx: &mut Cx, name: Atom, unused: &[NsId]) -> i32 {
        let _ = unused;
        cx.sema.units[self.unit].get_method_id(name)
    }

    // java: ActionBlockEmitter.java:1300 GetMethodName(int)
    pub fn get_method_name(&mut self, cx: &mut Cx, n: i32) -> Atom {
        match cx.sema.units[self.unit].get_method_name(n) {
            Some(name) => name,
            None => {
                cx.internal_error(NO_POS, "invalid method name");
                Atom::EMPTY
            }
        }
    }

    /// The metadata indices of a slot's `[…]` metadata; empty stands for
    /// Java's `null` (no metadata, or no slot).
    // java: ActionBlockEmitter.java:2650 addMetadata(Slot)
    pub fn add_metadata_for_slot(&mut self, cx: &mut Cx, slot: SlotId) -> Vec<i32> {
        let metadata = cx.sema.slots[slot]
            .aux()
            .and_then(|a| a.metadata.clone())
            .unwrap_or_default();
        self.add_metadata(cx, &metadata)
    }

    /// One metadata index per entry, in order; empty stands for Java's
    /// `null` (Java returns `null` for an empty list too, so an empty result
    /// is never "an empty list").
    // java: ActionBlockEmitter.java:2658 addMetadata(ArrayList)
    pub fn add_metadata(&mut self, cx: &mut Cx, metadata: &[MetaId]) -> Vec<i32> {
        let mut indices = Vec::with_capacity(metadata.len());
        for &m in metadata {
            let md = cx.sema.metadata[m].clone();
            let values = md.values.unwrap_or_default();
            indices.push(self.add_metadata_info_opt(cx, md.id, &values));
        }
        indices
    }

    /// Adds the strings of one metadata entry and returns its metadata
    /// index. Entries are shared by their key `id + (key + value)…`; the
    /// bytes are written by the first entry with that key.
    // java: ActionBlockEmitter.java:2677 addMetadataInfo(String, Value[])
    pub fn add_metadata_info(&mut self, cx: &mut Cx, id: Atom, values: &[MetaValue]) -> i32 {
        self.add_metadata_info_opt(cx, Some(id), values)
    }

    /// [`AbcEmitter::add_metadata_info`] with Java's nullable `id`
    /// (`MetaData.id` may be `null`): Java then writes name index 0 and
    /// starts the key with `"null"`. (The `null` key of an id-less entry
    /// without values is also mapped to `"null"`.)
    // java: ActionBlockEmitter.java:2677 addMetadataInfo(String, Value[])
    pub fn add_metadata_info_opt(
        &mut self,
        cx: &mut Cx,
        id: Option<Atom>,
        values: &[MetaValue],
    ) -> i32 {
        let mut meta_data_key = Wtf8Buf::new();
        match id {
            Some(id) => meta_data_key.push_wtf8(cx.atoms.wtf8(id)),
            None => meta_data_key.push_str("null"),
        }
        let meta_name_index = match id {
            None => 0,
            Some(id) => self.add_utf8(cx, id),
        };
        let meta_values_count = values.len() as i32;
        let mut meta_keys = Vec::with_capacity(values.len());
        let mut meta_values = Vec::with_capacity(values.len());
        for val in values {
            let (key, value) = match *val {
                MetaValue::Keyless(obj) => (None, obj),
                MetaValue::KeyValue { key, obj } => (Some(key), obj),
                // `val.toString()` on a null element.
                MetaValue::Null => panic!("asc: NPE: null metadata value in addMetadataInfo"),
            };
            match key {
                Some(key) => {
                    meta_keys.push(self.add_utf8(cx, key));
                    meta_data_key.push_wtf8(cx.atoms.wtf8(key));
                }
                None => meta_keys.push(0),
            }
            meta_data_key.push_wtf8(cx.atoms.wtf8(value));
            meta_values.push(self.add_utf8(cx, value));
        }
        let key = cx.atoms.intern_wtf8(&meta_data_key);
        let meta_data_index = self.get_metadata_info(cx, key);
        let entry = &mut self.ab.metadata[meta_data_index as usize];
        if entry.is_empty() {
            // Only add the bytes if they weren't added by a previous trait.
            // Multiple traits can refer to the same metadata info.
            factory::metadata_info(
                entry,
                meta_name_index,
                meta_values_count,
                &meta_keys,
                &meta_values,
                meta_data_index,
            );
        }
        meta_data_index
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use asc_sema::idx::Interner;
    use asc_sema::namespace::NsKind;
    use asc_sema::session::Sema;

    fn two_ns() -> (Sema, NsId, NsId) {
        let mut atoms = Interner::new();
        let mut sema = Sema::new(&mut atoms);
        let a = sema.new_namespace(NsKind::Public);
        let b = sema.new_namespace(NsKind::Public);
        (sema, a, b)
    }

    #[test]
    fn qname_equality_is_by_ns_identity_and_name() {
        let (_sema, a, b) = two_ns();
        let mut atoms = Interner::new();
        let (x, y) = (atoms.intern("X"), atoms.intern("Y"));
        assert!(qname_equals(
            &QName::new(Some(a), x),
            &QName::new(Some(a), x)
        ));
        assert!(!qname_equals(
            &QName::new(Some(a), x),
            &QName::new(Some(b), x)
        ));
        assert!(!qname_equals(
            &QName::new(Some(a), x),
            &QName::new(Some(a), y)
        ));
    }

    #[test]
    fn qname_equality_is_asymmetric_with_parameterized_names() {
        let (_sema, a, _) = two_ns();
        let mut atoms = Interner::new();
        let v = atoms.intern("Vector");
        let plain = QName::new(Some(a), v);
        let empty = QName::new_parameterized(Vec::new(), Some(a), v);
        assert!(qname_equals(&plain, &empty));
        assert!(!qname_equals(&empty, &plain));
        assert!(qname_equals(&empty, &empty.clone()));
    }

    #[test]
    #[should_panic(expected = "at(1)")]
    fn parameterized_equality_quirk_reads_the_second_parameter() {
        let (_sema, a, _) = two_ns();
        let mut atoms = Interner::new();
        let (v, i) = (atoms.intern("Vector"), atoms.intern("int"));
        let p = QName::new_parameterized(vec![QName::new(Some(a), i)], Some(a), v);
        qname_equals(&p, &p.clone());
    }
}
