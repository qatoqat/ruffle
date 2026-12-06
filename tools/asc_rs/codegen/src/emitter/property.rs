// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ActionBlockEmitter.java (property)
//!
//! Owner: WP I3. Property access (NAMING.md R6 triads `x`, `x_rt_ns`, `x_late`), `CheckType`, default xml namespace.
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
    // java: ActionBlockEmitter.java:2243 CheckType(QName)
    pub fn check_type(&mut self, cx: &mut Cx, name: &QName) {
        let _ = (cx, name);
        asc_abc::unported_panic!("ActionBlockEmitter.java:2243 CheckType(QName)")
    }
    // java: ActionBlockEmitter.java:2995 GetProperty(boolean, boolean, boolean, Namespaces)
    pub fn get_property_late(
        &mut self,
        cx: &mut Cx,
        is_qualified: bool,
        is_super: bool,
        is_attr: bool,
        used_def_namespaces: &[NsId],
    ) {
        let _ = (cx, is_qualified, is_super, is_attr, used_def_namespaces);
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:2995 GetProperty(boolean, boolean, boolean, Namespaces)"
        )
    }
    // java: ActionBlockEmitter.java:3037 GetProperty(String, boolean, boolean)
    pub fn get_property_rt_ns(&mut self, cx: &mut Cx, name: Atom, is_super: bool, is_attr: bool) {
        let _ = (cx, name, is_super, is_attr);
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:3037 GetProperty(String, boolean, boolean)"
        )
    }
    // java: ActionBlockEmitter.java:3111 GetProperty(String, Namespaces, boolean, boolean, boolean)
    pub fn get_property(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        qualifiers: &[NsId],
        is_qualified: bool,
        is_super: bool,
        is_attr: bool,
    ) {
        let _ = (cx, name, qualifiers, is_qualified, is_super, is_attr);
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:3111 GetProperty(String, Namespaces, boolean, boolean, boolean)"
        )
    }
    // java: ActionBlockEmitter.java:3170 SetProperty(boolean, boolean, boolean, Namespaces, boolean)
    pub fn set_property_late(
        &mut self,
        cx: &mut Cx,
        is_qualified: bool,
        is_super: bool,
        is_attr: bool,
        used_def_namespaces: &[NsId],
        is_constinit: bool,
    ) {
        let _ = (
            cx,
            is_qualified,
            is_super,
            is_attr,
            used_def_namespaces,
            is_constinit,
        );
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:3170 SetProperty(boolean, boolean, boolean, Namespaces, boolean)"
        )
    }
    // java: ActionBlockEmitter.java:3217 SetProperty(String, boolean, boolean)
    pub fn set_property_rt_ns(&mut self, cx: &mut Cx, name: Atom, is_super: bool, is_attr: bool) {
        let _ = (cx, name, is_super, is_attr);
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:3217 SetProperty(String, boolean, boolean)"
        )
    }
    // java: ActionBlockEmitter.java:3260 SetProperty(String, Namespaces, boolean, boolean, boolean, boolean)
    pub fn set_property(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        qualifiers: &[NsId],
        is_qualified: bool,
        is_super: bool,
        is_attr: bool,
        is_constinit: bool,
    ) {
        let _ = (
            cx,
            name,
            qualifiers,
            is_qualified,
            is_super,
            is_attr,
            is_constinit,
        );
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:3260 SetProperty(String, Namespaces, boolean, boolean, boolean, boolean)"
        )
    }
    // java: ActionBlockEmitter.java:3325 DeleteProperty(boolean, boolean, boolean, Namespaces)
    pub fn delete_property_late(
        &mut self,
        cx: &mut Cx,
        is_qualified: bool,
        is_super: bool,
        is_attr: bool,
        used_def_namespaces: &[NsId],
    ) {
        let _ = (cx, is_qualified, is_super, is_attr, used_def_namespaces);
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:3325 DeleteProperty(boolean, boolean, boolean, Namespaces)"
        )
    }
    // java: ActionBlockEmitter.java:3367 DeleteProperty(String, boolean, boolean)
    pub fn delete_property_rt_ns(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        is_super: bool,
        is_attr: bool,
    ) {
        let _ = (cx, name, is_super, is_attr);
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:3367 DeleteProperty(String, boolean, boolean)"
        )
    }
    // java: ActionBlockEmitter.java:3410 DeleteProperty(String, Namespaces, boolean, boolean, boolean)
    pub fn delete_property(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        qualifiers: &[NsId],
        is_qualified: bool,
        is_super: bool,
        is_attr: bool,
    ) {
        let _ = (cx, name, qualifiers, is_qualified, is_super, is_attr);
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:3410 DeleteProperty(String, Namespaces, boolean, boolean, boolean)"
        )
    }
    // java: ActionBlockEmitter.java:3468 GetDescendants(boolean, boolean, Namespaces)
    pub fn get_descendants_late(
        &mut self,
        cx: &mut Cx,
        is_qualified: bool,
        is_attr: bool,
        used_def_namespaces: &[NsId],
    ) {
        let _ = (cx, is_qualified, is_attr, used_def_namespaces);
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:3468 GetDescendants(boolean, boolean, Namespaces)"
        )
    }
    // java: ActionBlockEmitter.java:3503 GetDescendants(String, boolean, boolean)
    pub fn get_descendants_rt_ns(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        is_super: bool,
        is_attr: bool,
    ) {
        let _ = (cx, name, is_super, is_attr);
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:3503 GetDescendants(String, boolean, boolean)"
        )
    }
    // java: ActionBlockEmitter.java:3546 GetDescendants(String, Namespaces, boolean, boolean, boolean)
    pub fn get_descendants(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        qualifiers: &[NsId],
        is_qualified: bool,
        is_super: bool,
        is_attr: bool,
    ) {
        let _ = (cx, name, qualifiers, is_qualified, is_super, is_attr);
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:3546 GetDescendants(String, Namespaces, boolean, boolean, boolean)"
        )
    }
    // java: ActionBlockEmitter.java:3604 DeleteDescendants(String, boolean, boolean)
    pub fn delete_descendants_rt_ns(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        is_super: bool,
        is_attr: bool,
    ) {
        let _ = (cx, name, is_super, is_attr);
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:3604 DeleteDescendants(String, boolean, boolean)"
        )
    }
    // java: ActionBlockEmitter.java:3647 DeleteDescendants(String, Namespaces, boolean, boolean, boolean)
    pub fn delete_descendants(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        qualifiers: &[NsId],
        is_qualified: bool,
        is_super: bool,
        is_attr: bool,
    ) {
        let _ = (cx, name, qualifiers, is_qualified, is_super, is_attr);
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:3647 DeleteDescendants(String, Namespaces, boolean, boolean, boolean)"
        )
    }
    // java: ActionBlockEmitter.java:3705 FindProperty(String, Namespaces, boolean, boolean, boolean)
    pub fn find_property(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        qualifiers: &[NsId],
        is_strict: bool,
        is_qualified: bool,
        is_attr: bool,
    ) {
        let _ = (cx, name, qualifiers, is_strict, is_qualified, is_attr);
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:3705 FindProperty(String, Namespaces, boolean, boolean, boolean)"
        )
    }
    // java: ActionBlockEmitter.java:3761 FindProperty(String, boolean, boolean)
    pub fn find_property_rt_ns(&mut self, cx: &mut Cx, name: Atom, is_strict: bool, is_attr: bool) {
        let _ = (cx, name, is_strict, is_attr);
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:3761 FindProperty(String, boolean, boolean)"
        )
    }
    // java: ActionBlockEmitter.java:3803 FindProperty(boolean, boolean, boolean, Namespaces)
    pub fn find_property_late(
        &mut self,
        cx: &mut Cx,
        is_strict: bool,
        is_attr: bool,
        is_qualified: bool,
        used_def_namespaces: &[NsId],
    ) {
        let _ = (cx, is_strict, is_attr, is_qualified, used_def_namespaces);
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:3803 FindProperty(boolean, boolean, boolean, Namespaces)"
        )
    }
    // java: ActionBlockEmitter.java:6532 DefaultXMLNamespace()
    pub fn default_xml_namespace_late(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:6532 DefaultXMLNamespace()")
    }
    // java: ActionBlockEmitter.java:6554 DefaultXMLNamespace(String)
    pub fn default_xml_namespace(&mut self, cx: &mut Cx, name: Atom) {
        let _ = (cx, name);
        asc_abc::unported_panic!("ActionBlockEmitter.java:6554 DefaultXMLNamespace(String)")
    }
}
