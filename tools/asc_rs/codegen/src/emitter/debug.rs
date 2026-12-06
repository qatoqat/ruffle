// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ActionBlockEmitter.java (debug), DebugInfo.java
//!
//! Owner: WP I4. Debug info: lines, files, slots, positions (DebugInfo.java).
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

/// Java `DebugInfo`: the pending debug line/file of the emitter.
#[derive(Clone, Debug)]
pub struct DebugInfo {
    /// `debug_linenum` (`-1`)
    pub debug_linenum: i32,
    /// `debug_linenum_dirty`
    pub debug_linenum_dirty: bool,
    /// `debug_file` (`null` = `None`)
    pub debug_file: Option<Atom>,
    /// `suppress_debug_method`
    pub suppress_debug_method: bool,
    /// `debug_file_dirty`
    pub debug_file_dirty: bool,
}

impl Default for DebugInfo {
    // java: DebugInfo.java:25 DebugInfo() (field initialisers)
    fn default() -> Self {
        DebugInfo {
            debug_linenum: -1,
            debug_linenum_dirty: false,
            debug_file: None,
            suppress_debug_method: false,
            debug_file_dirty: false,
        }
    }
}

impl AbcEmitter {
    // java: ActionBlockEmitter.java:2065 showLineNumber()
    pub fn show_line_number(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:2065 showLineNumber()")
    }
    // java: ActionBlockEmitter.java:2398 DebugSlot(String, int, int)
    pub fn debug_slot(&mut self, cx: &mut Cx, name: Atom, slot: i32, linenum: i32) {
        let _ = (cx, name, slot, linenum);
        asc_abc::unported_panic!("ActionBlockEmitter.java:2398 DebugSlot(String, int, int)")
    }
    // java: ActionBlockEmitter.java:2407 DebugFile(String)
    pub fn debug_file(&mut self, cx: &mut Cx, name: Atom) {
        let _ = (cx, name);
        asc_abc::unported_panic!("ActionBlockEmitter.java:2407 DebugFile(String)")
    }
    // java: ActionBlockEmitter.java:2416 DebugLine(int)
    pub fn debug_line(&mut self, pos: i32) {
        let _ = pos;
        asc_abc::unported_panic!("ActionBlockEmitter.java:2416 DebugLine(int)")
    }
    // java: ActionBlockEmitter.java:8466 setOrigin(String)
    pub fn set_origin(&mut self, cx: &mut Cx, origin: Atom) {
        let _ = (cx, origin);
        asc_abc::unported_panic!("ActionBlockEmitter.java:8466 setOrigin(String)")
    }
    // java: ActionBlockEmitter.java:8476 setPosition(int, int, int)
    pub fn set_position(&mut self, ln_num: i32, col_pos: i32, pos: i32) {
        let _ = (ln_num, col_pos, pos);
        asc_abc::unported_panic!("ActionBlockEmitter.java:8476 setPosition(int, int, int)")
    }
    // java: ActionBlockEmitter.java:8496 clearPositionInfo()
    pub fn clear_position_info(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:8496 clearPositionInfo()")
    }
    // java: ActionBlockEmitter.java:8505 flushDebugInfo()
    pub fn flush_debug_info(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:8505 flushDebugInfo()")
    }
}
