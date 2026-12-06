// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ActionBlockEmitter.java (control)
//!
//! Owner: WP I4. Jumps, loops, switch and their patch stacks.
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
    // java: ActionBlockEmitter.java:2107 Break(int)
    pub fn break_(&mut self, cx: &mut Cx, loop_index: i32) {
        let _ = (cx, loop_index);
        asc_abc::unported_panic!("ActionBlockEmitter.java:2107 Break(int)")
    }
    // java: ActionBlockEmitter.java:2194 CaseLabel(boolean)
    pub fn case_label(&mut self, is_default: bool) {
        let _ = is_default;
        asc_abc::unported_panic!("ActionBlockEmitter.java:2194 CaseLabel(boolean)")
    }
    // java: ActionBlockEmitter.java:2312 Continue(int)
    pub fn continue_(&mut self, cx: &mut Cx, loop_index: i32) {
        let _ = (cx, loop_index);
        asc_abc::unported_panic!("ActionBlockEmitter.java:2312 Continue(int)")
    }
    // java: ActionBlockEmitter.java:2973 Else()
    pub fn else_(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:2973 Else()")
    }
    // java: ActionBlockEmitter.java:4216 If(int)
    pub fn if_(&mut self, cx: &mut Cx, kind: i32) {
        let _ = (cx, kind);
        asc_abc::unported_panic!("ActionBlockEmitter.java:4216 If(int)")
    }
    // java: ActionBlockEmitter.java:5021 LabelStatementBegin()
    pub fn label_statement_begin(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:5021 LabelStatementBegin()")
    }
    // java: ActionBlockEmitter.java:5034 LabelStatementEnd(int)
    pub fn label_statement_end(&mut self, cx: &mut Cx, loop_index: i32) {
        let _ = (cx, loop_index);
        asc_abc::unported_panic!("ActionBlockEmitter.java:5034 LabelStatementEnd(int)")
    }
    // java: ActionBlockEmitter.java:5047 LoopBegin()
    pub fn loop_begin(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:5047 LoopBegin()")
    }
    // java: ActionBlockEmitter.java:5082 LoopEnd(int)
    pub fn loop_end(&mut self, cx: &mut Cx, kind: i32) {
        let _ = (cx, kind);
        asc_abc::unported_panic!("ActionBlockEmitter.java:5082 LoopEnd(int)")
    }
    // java: ActionBlockEmitter.java:5373 PatchBreak(int)
    pub fn patch_break(&mut self, cx: &mut Cx, loop_index: i32) {
        let _ = (cx, loop_index);
        asc_abc::unported_panic!("ActionBlockEmitter.java:5373 PatchBreak(int)")
    }
    // java: ActionBlockEmitter.java:5416 PatchContinue(int)
    pub fn patch_continue(&mut self, cx: &mut Cx, loop_index: i32) {
        let _ = (cx, loop_index);
        asc_abc::unported_panic!("ActionBlockEmitter.java:5416 PatchContinue(int)")
    }
    // java: ActionBlockEmitter.java:5458 PatchElse(int)
    pub fn patch_else(&mut self, cx: &mut Cx, target: i32) {
        let _ = (cx, target);
        asc_abc::unported_panic!("ActionBlockEmitter.java:5458 PatchElse(int)")
    }
    // java: ActionBlockEmitter.java:5488 PatchIf(int)
    pub fn patch_if(&mut self, cx: &mut Cx, target: i32) {
        let _ = (cx, target);
        asc_abc::unported_panic!("ActionBlockEmitter.java:5488 PatchIf(int)")
    }
    // java: ActionBlockEmitter.java:5525 PatchLoopBegin(int)
    pub fn patch_loop_begin(&mut self, cx: &mut Cx, target: i32) {
        let _ = (cx, target);
        asc_abc::unported_panic!("ActionBlockEmitter.java:5525 PatchLoopBegin(int)")
    }
    // java: ActionBlockEmitter.java:5559 PatchSwitchBegin(int)
    pub fn patch_switch_begin(&mut self, cx: &mut Cx, addr: i32) {
        let _ = (cx, addr);
        asc_abc::unported_panic!("ActionBlockEmitter.java:5559 PatchSwitchBegin(int)")
    }
    // java: ActionBlockEmitter.java:5706 PushCaseIndex(int)
    pub fn push_case_index(&mut self, cx: &mut Cx, index: i32) {
        let _ = (cx, index);
        asc_abc::unported_panic!("ActionBlockEmitter.java:5706 PushCaseIndex(int)")
    }
    // java: ActionBlockEmitter.java:5990 Return(int)
    pub fn return_(&mut self, cx: &mut Cx, type_id: i32) {
        let _ = (cx, type_id);
        asc_abc::unported_panic!("ActionBlockEmitter.java:5990 Return(int)")
    }
    // java: ActionBlockEmitter.java:6158 SwitchBegin()
    pub fn switch_begin(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:6158 SwitchBegin()")
    }
    // java: ActionBlockEmitter.java:6197 SwitchTable()
    pub fn switch_table(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:6197 SwitchTable()")
    }
}
