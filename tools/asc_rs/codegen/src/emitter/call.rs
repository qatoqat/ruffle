// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ActionBlockEmitter.java (call)
//!
//! Owner: WP I3. Calls, constructs and operators.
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
    // java: ActionBlockEmitter.java:4342 InvokeBinary(int, NumberUsage)
    pub fn invoke_binary(&mut self, cx: &mut Cx, op_index: i32, number_usage: Option<NumberUsage>) {
        let _ = (cx, op_index, number_usage);
        asc_abc::unported_panic!("ActionBlockEmitter.java:4342 InvokeBinary(int, NumberUsage)")
    }
    // java: ActionBlockEmitter.java:4494 ApplyType(int)
    pub fn apply_type(&mut self, cx: &mut Cx, size: i32) {
        let _ = (cx, size);
        asc_abc::unported_panic!("ActionBlockEmitter.java:4494 ApplyType(int)")
    }
    // java: ActionBlockEmitter.java:4526 InvokeClosure(boolean, int)
    pub fn invoke_closure(&mut self, cx: &mut Cx, as_construct: bool, size: i32) {
        let _ = (cx, as_construct, size);
        asc_abc::unported_panic!("ActionBlockEmitter.java:4526 InvokeClosure(boolean, int)")
    }
    // java: ActionBlockEmitter.java:4548 ConstructProperty(String, ObjectList, int, boolean, boolean, boolean)
    pub fn construct_property(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        qualifiers: &[NsId],
        size: i32,
        is_qualified: bool,
        is_super: bool,
        is_attr: bool,
    ) {
        let _ = (cx, name, qualifiers, size, is_qualified, is_super, is_attr);
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:4548 ConstructProperty(String, ObjectList, int, boolean, boolean, boolean)"
        )
    }
    // java: ActionBlockEmitter.java:4553 CallProperty(String, ObjectList, int, boolean, boolean, boolean, boolean)
    pub fn call_property(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        qualifiers: &[NsId],
        size: i32,
        is_qualified: bool,
        is_super: bool,
        is_attr: bool,
        is_lex: bool,
    ) {
        let _ = (
            cx,
            name,
            qualifiers,
            size,
            is_qualified,
            is_super,
            is_attr,
            is_lex,
        );
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:4553 CallProperty(String, ObjectList, int, boolean, boolean, boolean, boolean)"
        )
    }
    // java: ActionBlockEmitter.java:4558 callPropertyCommon(String, ObjectList, int, boolean, boolean, boolean, boolean, boolean)
    pub fn call_property_common(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        qualifiers: &[NsId],
        size: i32,
        is_qualified: bool,
        is_super: bool,
        is_attr: bool,
        is_new: bool,
        is_lex: bool,
    ) {
        let _ = (
            cx,
            name,
            qualifiers,
            size,
            is_qualified,
            is_super,
            is_attr,
            is_new,
            is_lex,
        );
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:4558 callPropertyCommon(String, ObjectList, int, boolean, boolean, boolean, boolean, boolean)"
        )
    }
    // java: ActionBlockEmitter.java:4637 InvokeMethod(boolean, int, int)
    pub fn invoke_method(&mut self, cx: &mut Cx, local_dispatch: bool, method_id: i32, size: i32) {
        let _ = (cx, local_dispatch, method_id, size);
        asc_abc::unported_panic!("ActionBlockEmitter.java:4637 InvokeMethod(boolean, int, int)")
    }
    // java: ActionBlockEmitter.java:4662 InvokeSuper(boolean, int)
    pub fn invoke_super(&mut self, cx: &mut Cx, construct: bool, size: i32) {
        let _ = (cx, construct, size);
        asc_abc::unported_panic!("ActionBlockEmitter.java:4662 InvokeSuper(boolean, int)")
    }
    // java: ActionBlockEmitter.java:4692 InvokeUnary(int, int, int, Namespaces, NumberUsage)
    pub fn invoke_unary(
        &mut self,
        cx: &mut Cx,
        operator_id: i32,
        size: i32,
        data: i32,
        used_def_namespaces: &[NsId],
        number_usage: Option<NumberUsage>,
    ) {
        let _ = (
            cx,
            operator_id,
            size,
            data,
            used_def_namespaces,
            number_usage,
        );
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:4692 InvokeUnary(int, int, int, Namespaces, NumberUsage)"
        )
    }
}
