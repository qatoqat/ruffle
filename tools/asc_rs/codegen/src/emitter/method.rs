// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ActionBlockEmitter.java (method)
//!
//! Owner: WP I2. `StartMethod`/`FinishMethod` and method bodies.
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
    // java: ActionBlockEmitter.java:923 DefineSlotVariable(Context, String, String, int, TypeInfo, int)
    pub fn define_slot_variable(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        func_name: Atom,
        pos: i32,
        ty: Option<TypeInfoId>,
        slot_index: i32,
    ) {
        let _ = (cx, name, func_name, pos, ty, slot_index);
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:923 DefineSlotVariable(Context, String, String, int, TypeInfo, int)"
        )
    }
    // java: ActionBlockEmitter.java:936 StartMethod(String, int, int, int, boolean, int)
    pub fn start_method(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        param_count: i32,
        local_count: i32,
        temp_count: i32,
        needs_activation: bool,
        needs_arguments: i32,
    ) {
        let _ = (
            cx,
            name,
            param_count,
            local_count,
            temp_count,
            needs_activation,
            needs_arguments,
        );
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:936 StartMethod(String, int, int, int, boolean, int)"
        )
    }
    // java: ActionBlockEmitter.java:973 FinishMethod(Context, String, TypeInfo, ObjectList, ObjectValue, int, int, String, boolean, boolean, String[])
    pub fn finish_method(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        ty: Option<TypeInfoId>,
        types: &[Option<TypeInfoId>],
        activation: Option<ObjId>,
        needs_arguments: i32,
        scope_depth: i32,
        debug_name: Atom,
        is_native: bool,
        is_interface: bool,
        arg_names: &[Atom],
    ) -> i32 {
        let _ = (
            cx,
            name,
            ty,
            types,
            activation,
            needs_arguments,
            scope_depth,
            debug_name,
            is_native,
            is_interface,
            arg_names,
        );
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:973 FinishMethod(Context, String, TypeInfo, ObjectList, ObjectValue, int, int, String, boolean, boolean, String[])"
        )
    }
    // java: ActionBlockEmitter.java:8447 getRegisterOffset(Context)
    pub fn get_register_offset(&mut self, cx: &mut Cx) -> i32 {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:8447 getRegisterOffset(Context)")
    }
}
