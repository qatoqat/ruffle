// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ActionBlockEmitter.java (traits)
//!
//! Owner: WP I2. Traits (`addSlotTrait`, `addMethodTrait`, `FinishTraits`) and API versioning.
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
    // java: ActionBlockEmitter.java:2421 getVersionFromOldMetadata(String)
    pub fn get_version_from_old_metadata(&mut self, cx: &mut Cx, s: Atom) -> i32 {
        let _ = (cx, s);
        asc_abc::unported_panic!("ActionBlockEmitter.java:2421 getVersionFromOldMetadata(String)")
    }
    // java: ActionBlockEmitter.java:2468 apiVersionsOfSlot(Slot, String, ObjectValue)
    pub fn api_versions_of_slot(
        &mut self,
        cx: &mut Cx,
        slot: SlotId,
        name: Atom,
        ns: NsId,
    ) -> BTreeSet<i32> {
        let _ = (cx, slot, name, ns);
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:2468 apiVersionsOfSlot(Slot, String, ObjectValue)"
        )
    }
    // java: ActionBlockEmitter.java:2510 addSlotTrait(ObjectValue, ObjectList, String, Qualifiers)
    pub fn add_slot_trait(
        &mut self,
        cx: &mut Cx,
        obj: ObjId,
        traits: &mut Vec<Vec<u8>>,
        name: Atom,
        quals: &Qualifiers,
    ) {
        let _ = (cx, obj, traits, name, quals);
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:2510 addSlotTrait(ObjectValue, ObjectList, String, Qualifiers)"
        )
    }
    // java: ActionBlockEmitter.java:2728 addMethodTrait(int, ObjectValue, ObjectList, String, Qualifiers)
    pub fn add_method_trait(
        &mut self,
        cx: &mut Cx,
        kind: i32,
        obj: ObjId,
        traits: &mut Vec<Vec<u8>>,
        name: Atom,
        quals: &Qualifiers,
    ) {
        let _ = (cx, kind, obj, traits, name, quals);
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:2728 addMethodTrait(int, ObjectValue, ObjectList, String, Qualifiers)"
        )
    }
    // java: ActionBlockEmitter.java:2872 FinishTraits(ObjectValue, ObjectList)
    pub fn finish_traits(&mut self, cx: &mut Cx, obj: ObjId, traits: &mut Vec<Vec<u8>>) {
        let _ = (cx, obj, traits);
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:2872 FinishTraits(ObjectValue, ObjectList)"
        )
    }
    // java: ActionBlockEmitter.java:8527 apiVersioning()
    pub fn api_versioning(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:8527 apiVersioning()")
    }
}
