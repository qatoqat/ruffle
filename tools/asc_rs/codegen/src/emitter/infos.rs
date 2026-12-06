// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ActionBlockEmitter.java (infos)
//!
//! Owner: WP I2. Method/metadata/class/package infos and disp ids.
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
    // java: ActionBlockEmitter.java:1159 MakeDispatchMethod(Context)
    pub fn make_dispatch_method(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:1159 MakeDispatchMethod(Context)")
    }
    // java: ActionBlockEmitter.java:1173 GetMethodInfo(String)
    pub fn get_method_info(&mut self, cx: &mut Cx, name: Atom) -> i32 {
        let _ = (cx, name);
        asc_abc::unported_panic!("ActionBlockEmitter.java:1173 GetMethodInfo(String)")
    }
    // java: ActionBlockEmitter.java:1193 GetMetadataInfo(String)
    pub fn get_metadata_info(&mut self, cx: &mut Cx, name: Atom) -> i32 {
        let _ = (cx, name);
        asc_abc::unported_panic!("ActionBlockEmitter.java:1193 GetMetadataInfo(String)")
    }
    // java: ActionBlockEmitter.java:1227 GetClassInfo(QName)
    pub fn get_class_info(&mut self, cx: &mut Cx, name: &QName) -> i32 {
        let _ = (cx, name);
        asc_abc::unported_panic!("ActionBlockEmitter.java:1227 GetClassInfo(QName)")
    }
    // java: ActionBlockEmitter.java:1254 GetPackageInfo(String, boolean)
    pub fn get_package_info(&mut self, cx: &mut Cx, name: Atom, dont_add: bool) -> i32 {
        let _ = (cx, name, dont_add);
        asc_abc::unported_panic!("ActionBlockEmitter.java:1254 GetPackageInfo(String, boolean)")
    }
    // java: ActionBlockEmitter.java:1285 GetMethodId(String, Namespaces)
    pub fn get_method_id(&mut self, cx: &mut Cx, name: Atom, unused: &[NsId]) -> i32 {
        let _ = (cx, name, unused);
        asc_abc::unported_panic!("ActionBlockEmitter.java:1285 GetMethodId(String, Namespaces)")
    }
    // java: ActionBlockEmitter.java:1300 GetMethodName(int)
    pub fn get_method_name(&mut self, cx: &mut Cx, n: i32) -> Atom {
        let _ = (cx, n);
        asc_abc::unported_panic!("ActionBlockEmitter.java:1300 GetMethodName(int)")
    }
    // java: ActionBlockEmitter.java:2650 addMetadata(Slot)
    pub fn add_metadata_for_slot(&mut self, cx: &mut Cx, slot: SlotId) -> Vec<i32> {
        let _ = (cx, slot);
        asc_abc::unported_panic!("ActionBlockEmitter.java:2650 addMetadata(Slot)")
    }
    // java: ActionBlockEmitter.java:2658 addMetadata(ArrayList)
    pub fn add_metadata(&mut self, cx: &mut Cx, metadata: &[MetaId]) -> Vec<i32> {
        let _ = (cx, metadata);
        asc_abc::unported_panic!("ActionBlockEmitter.java:2658 addMetadata(ArrayList)")
    }
    // java: ActionBlockEmitter.java:2677 addMetadataInfo(String, Value[])
    pub fn add_metadata_info(&mut self, cx: &mut Cx, id: Atom, values: &[MetaValue]) -> i32 {
        let _ = (cx, id, values);
        asc_abc::unported_panic!("ActionBlockEmitter.java:2677 addMetadataInfo(String, Value[])")
    }
}
