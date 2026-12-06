// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ActionBlockEmitter.java (regs)
//!
//! Owner: WP I4. Registers, temps, stack/scope depth, locals and globals, scope stack.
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
    // java: ActionBlockEmitter.java:1966 allocateTemp()
    pub fn allocate_temp(&mut self) -> i32 {
        asc_abc::unported_panic!("ActionBlockEmitter.java:1966 allocateTemp()")
    }
    // java: ActionBlockEmitter.java:1982 Kill(int)
    pub fn kill(&mut self, t: i32) {
        let _ = t;
        asc_abc::unported_panic!("ActionBlockEmitter.java:1982 Kill(int)")
    }
    // java: ActionBlockEmitter.java:1995 freeTemp(int)
    pub fn free_temp(&mut self, t: i32) {
        let _ = t;
        asc_abc::unported_panic!("ActionBlockEmitter.java:1995 freeTemp(int)")
    }
    // java: ActionBlockEmitter.java:2010 getTempCount()
    pub fn get_temp_count(&mut self) -> i32 {
        asc_abc::unported_panic!("ActionBlockEmitter.java:2010 getTempCount()")
    }
    // java: ActionBlockEmitter.java:2015 stack(int)
    pub fn stack(&mut self, size: i32) {
        let _ = size;
        asc_abc::unported_panic!("ActionBlockEmitter.java:2015 stack(int)")
    }
    // java: ActionBlockEmitter.java:2024 scope(int)
    pub fn scope(&mut self, delta: i32) {
        let _ = delta;
        asc_abc::unported_panic!("ActionBlockEmitter.java:2024 scope(int)")
    }
    // java: ActionBlockEmitter.java:2036 saveStackDepth()
    pub fn save_stack_depth(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:2036 saveStackDepth()")
    }
    // java: ActionBlockEmitter.java:2042 restoreStackDepth()
    pub fn restore_stack_depth(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:2042 restoreStackDepth()")
    }
    // java: ActionBlockEmitter.java:2055 getIP()
    pub fn get_ip(&mut self) -> i32 {
        asc_abc::unported_panic!("ActionBlockEmitter.java:2055 getIP()")
    }
    // java: ActionBlockEmitter.java:3845 GetGlobalScope()
    pub fn get_global_scope(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:3845 GetGlobalScope()")
    }
    // java: ActionBlockEmitter.java:3875 GetBaseObject(int)
    pub fn get_base_object(&mut self, cx: &mut Cx, scope_index: i32) {
        let _ = (cx, scope_index);
        asc_abc::unported_panic!("ActionBlockEmitter.java:3875 GetBaseObject(int)")
    }
    // java: ActionBlockEmitter.java:3901 GetScopeChain()
    pub fn get_scope_chain(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:3901 GetScopeChain()")
    }
    // java: ActionBlockEmitter.java:3924 GetScopeOnTop()
    pub fn get_scope_on_top(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:3924 GetScopeOnTop()")
    }
    // java: ActionBlockEmitter.java:4862 LoadGlobal(int, int)
    pub fn load_global(&mut self, cx: &mut Cx, var_index: i32, type_id: i32) {
        let _ = (cx, var_index, type_id);
        asc_abc::unported_panic!("ActionBlockEmitter.java:4862 LoadGlobal(int, int)")
    }
    // java: ActionBlockEmitter.java:4890 LoadGlobal(String)
    pub fn load_global_named(&mut self, cx: &mut Cx, name: Atom) {
        let _ = (cx, name);
        asc_abc::unported_panic!("ActionBlockEmitter.java:4890 LoadGlobal(String)")
    }
    // java: ActionBlockEmitter.java:4914 LoadRegister(int, int)
    pub fn load_register(&mut self, cx: &mut Cx, reg: i32, type_id: i32) {
        let _ = (cx, reg, type_id);
        asc_abc::unported_panic!("ActionBlockEmitter.java:4914 LoadRegister(int, int)")
    }
    // java: ActionBlockEmitter.java:4940 LoadThis()
    pub fn load_this(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:4940 LoadThis()")
    }
    // java: ActionBlockEmitter.java:4966 LoadSuper()
    pub fn load_super(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:4966 LoadSuper()")
    }
    // java: ActionBlockEmitter.java:4992 LoadVar(int)
    pub fn load_var(&mut self, cx: &mut Cx, var_index: i32) {
        let _ = (cx, var_index);
        asc_abc::unported_panic!("ActionBlockEmitter.java:4992 LoadVar(int)")
    }
    // java: ActionBlockEmitter.java:5298 NewActivation()
    pub fn new_activation(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:5298 NewActivation()")
    }
    // java: ActionBlockEmitter.java:6020 StoreGlobal(int, int)
    pub fn store_global(&mut self, cx: &mut Cx, var_index: i32, type_id: i32) {
        let _ = (cx, var_index, type_id);
        asc_abc::unported_panic!("ActionBlockEmitter.java:6020 StoreGlobal(int, int)")
    }
    // java: ActionBlockEmitter.java:6047 StoreGlobal(String)
    pub fn store_global_named(&mut self, cx: &mut Cx, name: Atom) {
        let _ = (cx, name);
        asc_abc::unported_panic!("ActionBlockEmitter.java:6047 StoreGlobal(String)")
    }
    // java: ActionBlockEmitter.java:6080 StoreRegister(int, int, String)
    pub fn store_register(&mut self, cx: &mut Cx, reg: i32, ty: i32, var_name: Atom) {
        let _ = (cx, reg, ty, var_name);
        asc_abc::unported_panic!("ActionBlockEmitter.java:6080 StoreRegister(int, int, String)")
    }
    // java: ActionBlockEmitter.java:6106 HasNext(int, int)
    pub fn has_next(&mut self, cx: &mut Cx, object_register: i32, index_register: i32) {
        let _ = (cx, object_register, index_register);
        asc_abc::unported_panic!("ActionBlockEmitter.java:6106 HasNext(int, int)")
    }
    // java: ActionBlockEmitter.java:6132 StoreVar(int)
    pub fn store_var(&mut self, cx: &mut Cx, var_index: i32) {
        let _ = (cx, var_index);
        asc_abc::unported_panic!("ActionBlockEmitter.java:6132 StoreVar(int)")
    }
    // java: ActionBlockEmitter.java:6405 PushScope()
    pub fn push_scope(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:6405 PushScope()")
    }
    // java: ActionBlockEmitter.java:6432 PushWith()
    pub fn push_with(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:6432 PushWith()")
    }
    // java: ActionBlockEmitter.java:6459 PopScope()
    pub fn pop_scope(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:6459 PopScope()")
    }
    // java: ActionBlockEmitter.java:6482 PopWith()
    pub fn pop_with(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:6482 PopWith()")
    }
}
