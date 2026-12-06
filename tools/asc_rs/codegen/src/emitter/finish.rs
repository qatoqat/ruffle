// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ActionBlockEmitter.java (finish)
//!
//! Owner: WP I1/I2. Classes, programs (scripts) and the final `emit`.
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
    // java: ActionBlockEmitter.java:665 StartClass(String)
    pub fn start_class(&mut self, cx: &mut Cx, filename: Atom) {
        let _ = (cx, filename);
        asc_abc::unported_panic!("ActionBlockEmitter.java:665 StartClass(String)")
    }
    // java: ActionBlockEmitter.java:675 FinishClass(Context, QName, QName, boolean, boolean, boolean, boolean)
    pub fn finish_class(
        &mut self,
        cx: &mut Cx,
        name: &QName,
        basename: Option<&QName>,
        is_dynamic: bool,
        is_final: bool,
        is_interface: bool,
        is_nullable: bool,
    ) {
        let _ = (
            cx,
            name,
            basename,
            is_dynamic,
            is_final,
            is_interface,
            is_nullable,
        );
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:675 FinishClass(Context, QName, QName, boolean, boolean, boolean, boolean)"
        )
    }
    // java: ActionBlockEmitter.java:779 StartProgram(String)
    pub fn start_program(&mut self, cx: &mut Cx, name: Atom) {
        let _ = (cx, name);
        asc_abc::unported_panic!("ActionBlockEmitter.java:779 StartProgram(String)")
    }
    // java: ActionBlockEmitter.java:790 emit(ByteList)
    pub fn emit(&mut self) -> Vec<u8> {
        asc_abc::unported_panic!("ActionBlockEmitter.java:790 emit(ByteList)")
    }
    // java: ActionBlockEmitter.java:2837 FinishProgram(Context, String, int)
    pub fn finish_program(&mut self, cx: &mut Cx, name: Atom, init_info: i32) {
        let _ = (cx, name, init_info);
        asc_abc::unported_panic!("ActionBlockEmitter.java:2837 FinishProgram(Context, String, int)")
    }
    // java: ActionBlockEmitter.java:8531 reorderMainScript()
    pub fn reorder_main_script(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:8531 reorderMainScript()")
    }
}
