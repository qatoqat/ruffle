// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ActionBlockEmitter.java (pools)
//!
//! Owner: WP I1. Constant-pool helpers: namespaces, namespace sets, multinames, value indices.
//! Every method is a signature stub (`unported_panic!`) until ported.

#[allow(unused_imports)]
use std::collections::BTreeSet;

#[allow(unused_imports)]
use asc_sema::Cx;
#[allow(unused_imports)]
use asc_sema::idx::{Atom, MetaId, ObjId, SlotId, TypeInfoId};
#[allow(unused_imports)]
use asc_sema::metadata::MetaValue;
#[allow(unused_imports)]
use asc_sema::names::Qualifiers;
#[allow(unused_imports)]
use asc_sema::namespace::NsId;
#[allow(unused_imports)]
use asc_sema::numeric::{NumberConstant, NumberUsage};
#[allow(unused_imports)]
use asc_sema::types::TypeId;
#[allow(unused_imports)]
use asc_sema::value::QName;

use super::AbcEmitter;

impl AbcEmitter {
    // java: ActionBlockEmitter.java:485 addClassName(QName)
    pub fn add_class_name(&mut self, cx: &mut Cx, name: &QName) -> i32 {
        let _ = (cx, name);
        asc_abc::unported_panic!("ActionBlockEmitter.java:485 addClassName(QName)")
    }
    // java: ActionBlockEmitter.java:531 markURI(ObjectValue, int)
    pub fn mark_uri(&mut self, cx: &mut Cx, ns: NsId, v: i32) -> Atom {
        let _ = (cx, ns, v);
        asc_abc::unported_panic!("ActionBlockEmitter.java:531 markURI(ObjectValue, int)")
    }
    // java: ActionBlockEmitter.java:555 isVersionedNamespace(ObjectValue)
    pub fn is_versioned_namespace(&mut self, cx: &mut Cx, ns: NsId) -> bool {
        let _ = (cx, ns);
        asc_abc::unported_panic!("ActionBlockEmitter.java:555 isVersionedNamespace(ObjectValue)")
    }
    // java: ActionBlockEmitter.java:574 addNamespace(ObjectValue, int)
    pub fn add_namespace(&mut self, cx: &mut Cx, ns: NsId, v: i32) -> i32 {
        let _ = (cx, ns, v);
        asc_abc::unported_panic!("ActionBlockEmitter.java:574 addNamespace(ObjectValue, int)")
    }
    // java: ActionBlockEmitter.java:613 makeNamespaceSet(ObjectList)
    pub fn make_namespace_set(&mut self, cx: &mut Cx, namespaces: &[NsId]) -> i32 {
        let _ = (cx, namespaces);
        asc_abc::unported_panic!("ActionBlockEmitter.java:613 makeNamespaceSet(ObjectList)")
    }
    // java: ActionBlockEmitter.java:632 makeVersionedNamespaceSet(ObjectValue, TreeSet)
    pub fn make_versioned_namespace_set(
        &mut self,
        cx: &mut Cx,
        ns: NsId,
        versions: &BTreeSet<i32>,
    ) -> i32 {
        let _ = (cx, ns, versions);
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:632 makeVersionedNamespaceSet(ObjectValue, TreeSet)"
        )
    }
    // java: ActionBlockEmitter.java:656 makeMultiname(String, ObjectList)
    pub fn make_multiname(&mut self, cx: &mut Cx, name: Atom, namespaces: &[NsId]) -> i32 {
        let _ = (cx, name, namespaces);
        asc_abc::unported_panic!("ActionBlockEmitter.java:656 makeMultiname(String, ObjectList)")
    }
    // java: ActionBlockEmitter.java:826 getValueIndex(ObjectValue)
    pub fn get_value_index(&mut self, cx: &mut Cx, obj: ObjId) -> i32 {
        let _ = (cx, obj);
        asc_abc::unported_panic!("ActionBlockEmitter.java:826 getValueIndex(ObjectValue)")
    }
    // java: ActionBlockEmitter.java:879 getValueKind(ObjectValue)
    pub fn get_value_kind(&mut self, cx: &mut Cx, obj: ObjId) -> i32 {
        let _ = (cx, obj);
        asc_abc::unported_panic!("ActionBlockEmitter.java:879 getValueKind(ObjectValue)")
    }
}
