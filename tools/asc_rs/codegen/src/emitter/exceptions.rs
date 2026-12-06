// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ActionBlockEmitter.java (exceptions)
//!
//! Owner: WP I4. Try/catch/finally.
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
    // java: ActionBlockEmitter.java:3947 Try(boolean)
    pub fn try_(&mut self, cx: &mut Cx, has_finally: bool) {
        let _ = (cx, has_finally);
        asc_abc::unported_panic!("ActionBlockEmitter.java:3947 Try(boolean)")
    }
    // java: ActionBlockEmitter.java:3974 CatchClausesBegin()
    pub fn catch_clauses_begin(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:3974 CatchClausesBegin()")
    }
    // java: ActionBlockEmitter.java:3998 CatchClausesEnd()
    pub fn catch_clauses_end(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:3998 CatchClausesEnd()")
    }
    // java: ActionBlockEmitter.java:4039 CallFinally(int)
    pub fn call_finally(&mut self, cx: &mut Cx, num_finallys: i32) {
        let _ = (cx, num_finallys);
        asc_abc::unported_panic!("ActionBlockEmitter.java:4039 CallFinally(int)")
    }
    // java: ActionBlockEmitter.java:4090 FinallyClauseBegin()
    pub fn finally_clause_begin(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:4090 FinallyClauseBegin()")
    }
    // java: ActionBlockEmitter.java:4102 FinallyClauseEnd()
    pub fn finally_clause_end(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:4102 FinallyClauseEnd()")
    }
    // java: ActionBlockEmitter.java:4150 Catch(TypeValue, QName)
    pub fn catch(&mut self, cx: &mut Cx, ty: Option<TypeId>, name: &QName) {
        let _ = (cx, ty, name);
        asc_abc::unported_panic!("ActionBlockEmitter.java:4150 Catch(TypeValue, QName)")
    }
    // java: ActionBlockEmitter.java:4190 Throw()
    pub fn throw(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:4190 Throw()")
    }
    // java: ActionBlockEmitter.java:5323 NewCatch(int)
    pub fn new_catch(&mut self, cx: &mut Cx, index: i32) {
        let _ = (cx, index);
        asc_abc::unported_panic!("ActionBlockEmitter.java:5323 NewCatch(int)")
    }
}
