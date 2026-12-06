// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ActionBlockEmitter.java (ops)
//!
//! Owner: WP I3/I4. Simple high-level instructions and every raw writer `op_*` (NAMING.md R5): one per Java `Xxx(ByteList code, …)`; they write to `self.ab.code`, so the Java `code` parameter is dropped.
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
    // java: ActionBlockEmitter.java:2947 Dup()
    pub fn dup(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:2947 Dup()")
    }
    // java: ActionBlockEmitter.java:4514 ApplyType(ByteList, int)
    pub fn op_apply_type(&mut self, size: i32) {
        let _ = size;
        asc_abc::unported_panic!("ActionBlockEmitter.java:4514 ApplyType(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:5208 NewArray(int)
    pub fn new_array(&mut self, cx: &mut Cx, size: i32) {
        let _ = (cx, size);
        asc_abc::unported_panic!("ActionBlockEmitter.java:5208 NewArray(int)")
    }
    // java: ActionBlockEmitter.java:5235 NewClassObject(QName)
    pub fn new_class_object(&mut self, cx: &mut Cx, name: &QName) {
        let _ = (cx, name);
        asc_abc::unported_panic!("ActionBlockEmitter.java:5235 NewClassObject(QName)")
    }
    // java: ActionBlockEmitter.java:5268 NewFunctionObject(String)
    pub fn new_function_object(&mut self, cx: &mut Cx, name: Atom) {
        let _ = (cx, name);
        asc_abc::unported_panic!("ActionBlockEmitter.java:5268 NewFunctionObject(String)")
    }
    // java: ActionBlockEmitter.java:5348 NewObject(int)
    pub fn new_object(&mut self, cx: &mut Cx, size: i32) {
        let _ = (cx, size);
        asc_abc::unported_panic!("ActionBlockEmitter.java:5348 NewObject(int)")
    }
    // java: ActionBlockEmitter.java:5595 Pop()
    pub fn pop(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:5595 Pop()")
    }
    // java: ActionBlockEmitter.java:5647 PushBoolean(boolean)
    pub fn push_boolean(&mut self, cx: &mut Cx, value: bool) {
        let _ = (cx, value);
        asc_abc::unported_panic!("ActionBlockEmitter.java:5647 PushBoolean(boolean)")
    }
    // java: ActionBlockEmitter.java:5680 PushEmpty()
    pub fn push_empty(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:5680 PushEmpty()")
    }
    // java: ActionBlockEmitter.java:5728 PushNull()
    pub fn push_null(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:5728 PushNull()")
    }
    // java: ActionBlockEmitter.java:5754 PushNumber(NumberConstant, int)
    pub fn push_number(&mut self, cx: &mut Cx, val: NumberConstant, type_id: i32) {
        let _ = (cx, val, type_id);
        asc_abc::unported_panic!("ActionBlockEmitter.java:5754 PushNumber(NumberConstant, int)")
    }
    // java: ActionBlockEmitter.java:5854 NewNamespace(ObjectValue)
    pub fn new_namespace(&mut self, cx: &mut Cx, ns: NsId) {
        let _ = (cx, ns);
        asc_abc::unported_panic!("ActionBlockEmitter.java:5854 NewNamespace(ObjectValue)")
    }
    // java: ActionBlockEmitter.java:5880 PushString(String)
    pub fn push_string(&mut self, cx: &mut Cx, str: Atom) {
        let _ = (cx, str);
        asc_abc::unported_panic!("ActionBlockEmitter.java:5880 PushString(String)")
    }
    // java: ActionBlockEmitter.java:5909 PushNamespace(ObjectValue)
    pub fn push_namespace(&mut self, cx: &mut Cx, ns: NsId) {
        let _ = (cx, ns);
        asc_abc::unported_panic!("ActionBlockEmitter.java:5909 PushNamespace(ObjectValue)")
    }
    // java: ActionBlockEmitter.java:5937 PushUndefined()
    pub fn push_undefined(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:5937 PushUndefined()")
    }
    // java: ActionBlockEmitter.java:5963 PushUninitialized()
    pub fn push_uninitialized(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:5963 PushUninitialized()")
    }
    // java: ActionBlockEmitter.java:6241 ToBoolean(int)
    pub fn to_boolean(&mut self, cx: &mut Cx, type_id: i32) {
        let _ = (cx, type_id);
        asc_abc::unported_panic!("ActionBlockEmitter.java:6241 ToBoolean(int)")
    }
    // java: ActionBlockEmitter.java:6261 ToNativeBool()
    pub fn to_native_bool(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:6261 ToNativeBool()")
    }
    // java: ActionBlockEmitter.java:6273 ToInt()
    pub fn to_int(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:6273 ToInt()")
    }
    // java: ActionBlockEmitter.java:6287 ToUint()
    pub fn to_uint(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:6287 ToUint()")
    }
    // java: ActionBlockEmitter.java:6302 ToDouble(int)
    pub fn to_double(&mut self, cx: &mut Cx, type_id: i32) {
        let _ = (cx, type_id);
        asc_abc::unported_panic!("ActionBlockEmitter.java:6302 ToDouble(int)")
    }
    // java: ActionBlockEmitter.java:6321 ToDecimal(int)
    pub fn to_decimal(&mut self, cx: &mut Cx, type_id: i32) {
        let _ = (cx, type_id);
        asc_abc::unported_panic!("ActionBlockEmitter.java:6321 ToDecimal(int)")
    }
    // java: ActionBlockEmitter.java:6349 ToObject()
    pub fn to_object(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:6349 ToObject()")
    }
    // java: ActionBlockEmitter.java:6378 ToString()
    pub fn to_string(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:6378 ToString()")
    }
    // java: ActionBlockEmitter.java:6509 Swap()
    pub fn swap(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("ActionBlockEmitter.java:6509 Swap()")
    }
    // java: ActionBlockEmitter.java:6591 Bkpt(ByteList)
    pub fn op_bkpt(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:6591 Bkpt(ByteList)")
    }
    // java: ActionBlockEmitter.java:6639 Nop(ByteList)
    pub fn op_nop(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:6639 Nop(ByteList)")
    }
    // java: ActionBlockEmitter.java:6650 Throw(ByteList)
    pub fn op_throw(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:6650 Throw(ByteList)")
    }
    // java: ActionBlockEmitter.java:6661 Jump(ByteList)
    pub fn op_jump(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:6661 Jump(ByteList)")
    }
    // java: ActionBlockEmitter.java:6673 Label(ByteList)
    pub fn op_label(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:6673 Label(ByteList)")
    }
    // java: ActionBlockEmitter.java:6689 Iftrue(ByteList, int)
    pub fn op_iftrue(&mut self, offset: i32) {
        let _ = offset;
        asc_abc::unported_panic!("ActionBlockEmitter.java:6689 Iftrue(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:6706 Iffalse(ByteList, int)
    pub fn op_iffalse(&mut self, offset: i32) {
        let _ = offset;
        asc_abc::unported_panic!("ActionBlockEmitter.java:6706 Iffalse(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:6723 Ifeq(ByteList, int)
    pub fn op_ifeq(&mut self, offset: i32) {
        let _ = offset;
        asc_abc::unported_panic!("ActionBlockEmitter.java:6723 Ifeq(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:6740 Ifne(ByteList, int)
    pub fn op_ifne(&mut self, offset: i32) {
        let _ = offset;
        asc_abc::unported_panic!("ActionBlockEmitter.java:6740 Ifne(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:6757 Iflt(ByteList, int)
    pub fn op_iflt(&mut self, offset: i32) {
        let _ = offset;
        asc_abc::unported_panic!("ActionBlockEmitter.java:6757 Iflt(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:6774 Ifle(ByteList, int)
    pub fn op_ifle(&mut self, offset: i32) {
        let _ = offset;
        asc_abc::unported_panic!("ActionBlockEmitter.java:6774 Ifle(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:6791 Ifgt(ByteList, int)
    pub fn op_ifgt(&mut self, offset: i32) {
        let _ = offset;
        asc_abc::unported_panic!("ActionBlockEmitter.java:6791 Ifgt(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:6808 Ifge(ByteList, int)
    pub fn op_ifge(&mut self, offset: i32) {
        let _ = offset;
        asc_abc::unported_panic!("ActionBlockEmitter.java:6808 Ifge(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:6825 Ifstricteq(ByteList, int)
    pub fn op_ifstricteq(&mut self, offset: i32) {
        let _ = offset;
        asc_abc::unported_panic!("ActionBlockEmitter.java:6825 Ifstricteq(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:6842 Ifstrictne(ByteList, int)
    pub fn op_ifstrictne(&mut self, offset: i32) {
        let _ = offset;
        asc_abc::unported_panic!("ActionBlockEmitter.java:6842 Ifstrictne(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:6859 Ifnlt(ByteList, int)
    pub fn op_ifnlt(&mut self, offset: i32) {
        let _ = offset;
        asc_abc::unported_panic!("ActionBlockEmitter.java:6859 Ifnlt(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:6876 Ifnle(ByteList, int)
    pub fn op_ifnle(&mut self, offset: i32) {
        let _ = offset;
        asc_abc::unported_panic!("ActionBlockEmitter.java:6876 Ifnle(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:6893 Ifngt(ByteList, int)
    pub fn op_ifngt(&mut self, offset: i32) {
        let _ = offset;
        asc_abc::unported_panic!("ActionBlockEmitter.java:6893 Ifngt(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:6910 Ifnge(ByteList, int)
    pub fn op_ifnge(&mut self, offset: i32) {
        let _ = offset;
        asc_abc::unported_panic!("ActionBlockEmitter.java:6910 Ifnge(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:6922 Lookupswitch(ByteList)
    pub fn op_lookupswitch(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:6922 Lookupswitch(ByteList)")
    }
    // java: ActionBlockEmitter.java:6934 Pushnull(ByteList)
    pub fn op_pushnull(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:6934 Pushnull(ByteList)")
    }
    // java: ActionBlockEmitter.java:6945 Pushundefined(ByteList)
    pub fn op_pushundefined(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:6945 Pushundefined(ByteList)")
    }
    // java: ActionBlockEmitter.java:6956 Pushuninitialized(ByteList)
    pub fn op_pushuninitialized(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:6956 Pushuninitialized(ByteList)")
    }
    // java: ActionBlockEmitter.java:6967 Pushstring(ByteList, int)
    pub fn op_pushstring(&mut self, id: i32) {
        let _ = id;
        asc_abc::unported_panic!("ActionBlockEmitter.java:6967 Pushstring(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:6979 Pushnamespace(ByteList, int)
    pub fn op_pushnamespace(&mut self, id: i32) {
        let _ = id;
        asc_abc::unported_panic!("ActionBlockEmitter.java:6979 Pushnamespace(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:6991 Pushuint(ByteList, int)
    pub fn op_pushuint(&mut self, id: i32) {
        let _ = id;
        asc_abc::unported_panic!("ActionBlockEmitter.java:6991 Pushuint(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7003 Pushdouble(ByteList, int)
    pub fn op_pushdouble(&mut self, id: i32) {
        let _ = id;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7003 Pushdouble(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7015 Pushdecimal(ByteList, int)
    pub fn op_pushdecimal(&mut self, id: i32) {
        let _ = id;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7015 Pushdecimal(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7027 Pushint(ByteList, int)
    pub fn op_pushint(&mut self, id: i32) {
        let _ = id;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7027 Pushint(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7038 Pushbyte(ByteList, int)
    pub fn op_pushbyte(&mut self, n: i32) {
        let _ = n;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7038 Pushbyte(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7050 Pushshort(ByteList, int)
    pub fn op_pushshort(&mut self, n: i32) {
        let _ = n;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7050 Pushshort(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7062 Pushtrue(ByteList)
    pub fn op_pushtrue(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7062 Pushtrue(ByteList)")
    }
    // java: ActionBlockEmitter.java:7073 Pushfalse(ByteList)
    pub fn op_pushfalse(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7073 Pushfalse(ByteList)")
    }
    // java: ActionBlockEmitter.java:7084 Pushnan(ByteList)
    pub fn op_pushnan(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7084 Pushnan(ByteList)")
    }
    // java: ActionBlockEmitter.java:7095 Pop(ByteList)
    pub fn op_pop(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7095 Pop(ByteList)")
    }
    // java: ActionBlockEmitter.java:7106 Dup(ByteList)
    pub fn op_dup(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7106 Dup(ByteList)")
    }
    // java: ActionBlockEmitter.java:7117 Swap(ByteList)
    pub fn op_swap(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7117 Swap(ByteList)")
    }
    // java: ActionBlockEmitter.java:7128 Newfunction(ByteList, int)
    pub fn op_newfunction(&mut self, id: i32) {
        let _ = id;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7128 Newfunction(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7140 Newclass(ByteList, int)
    pub fn op_newclass(&mut self, class_info: i32) {
        let _ = class_info;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7140 Newclass(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7152 Callfunction(ByteList, boolean, int)
    pub fn op_callfunction(&mut self, isnew: bool, size: i32) {
        let _ = (isnew, size);
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:7152 Callfunction(ByteList, boolean, int)"
        )
    }
    // java: ActionBlockEmitter.java:7176 Callstatic(ByteList, int, int)
    pub fn op_callstatic(&mut self, index: i32, size: i32) {
        let _ = (index, size);
        asc_abc::unported_panic!("ActionBlockEmitter.java:7176 Callstatic(ByteList, int, int)")
    }
    // java: ActionBlockEmitter.java:7189 Callmethod(ByteList, int, int)
    pub fn op_callmethod(&mut self, index: i32, size: i32) {
        let _ = (index, size);
        asc_abc::unported_panic!("ActionBlockEmitter.java:7189 Callmethod(ByteList, int, int)")
    }
    // java: ActionBlockEmitter.java:7202 Callsuper(ByteList, int, int)
    pub fn op_callsuper(&mut self, index: i32, size: i32) {
        let _ = (index, size);
        asc_abc::unported_panic!("ActionBlockEmitter.java:7202 Callsuper(ByteList, int, int)")
    }
    // java: ActionBlockEmitter.java:7215 Constructsuper(ByteList, int)
    pub fn op_constructsuper(&mut self, size: i32) {
        let _ = size;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7215 Constructsuper(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7227 Callproperty(ByteList, int, int)
    pub fn op_callproperty(&mut self, index: i32, size: i32) {
        let _ = (index, size);
        asc_abc::unported_panic!("ActionBlockEmitter.java:7227 Callproperty(ByteList, int, int)")
    }
    // java: ActionBlockEmitter.java:7240 Callproplex(ByteList, int, int)
    pub fn op_callproplex(&mut self, index: i32, size: i32) {
        let _ = (index, size);
        asc_abc::unported_panic!("ActionBlockEmitter.java:7240 Callproplex(ByteList, int, int)")
    }
    // java: ActionBlockEmitter.java:7253 Constructproperty(ByteList, int, int)
    pub fn op_constructproperty(&mut self, index: i32, size: i32) {
        let _ = (index, size);
        asc_abc::unported_panic!(
            "ActionBlockEmitter.java:7253 Constructproperty(ByteList, int, int)"
        )
    }
    // java: ActionBlockEmitter.java:7266 Returnvoid(ByteList)
    pub fn op_returnvoid(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7266 Returnvoid(ByteList)")
    }
    // java: ActionBlockEmitter.java:7277 Returnvalue(ByteList)
    pub fn op_returnvalue(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7277 Returnvalue(ByteList)")
    }
    // java: ActionBlockEmitter.java:7288 Newactivation(ByteList)
    pub fn op_newactivation(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7288 Newactivation(ByteList)")
    }
    // java: ActionBlockEmitter.java:7299 Newcatch(ByteList, int)
    pub fn op_newcatch(&mut self, index: i32) {
        let _ = index;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7299 Newcatch(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7313 Newobject(ByteList, int)
    pub fn op_newobject(&mut self, size: i32) {
        let _ = size;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7313 Newobject(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7325 Newarray(ByteList, int)
    pub fn op_newarray(&mut self, size: i32) {
        let _ = size;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7325 Newarray(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7337 Getlocal(ByteList, int)
    pub fn op_getlocal(&mut self, index: i32) {
        let _ = index;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7337 Getlocal(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7360 Setlocal(ByteList, int)
    pub fn op_setlocal(&mut self, index: i32) {
        let _ = index;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7360 Setlocal(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7383 Getglobalscope(ByteList)
    pub fn op_getglobalscope(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7383 Getglobalscope(ByteList)")
    }
    // java: ActionBlockEmitter.java:7394 Getscopeobject(ByteList, int)
    pub fn op_getscopeobject(&mut self, index: i32) {
        let _ = index;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7394 Getscopeobject(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7406 Getproperty(ByteList, int)
    pub fn op_getproperty(&mut self, index: i32) {
        let _ = index;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7406 Getproperty(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7418 Getsuper(ByteList, int)
    pub fn op_getsuper(&mut self, index: i32) {
        let _ = index;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7418 Getsuper(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7430 Descendants(ByteList, int)
    pub fn op_descendants(&mut self, index: i32) {
        let _ = index;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7430 Descendants(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7442 Deletedescendants(ByteList, int)
    pub fn op_deletedescendants(&mut self, index: i32) {
        let _ = index;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7442 Deletedescendants(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7454 Delproperty(ByteList, int)
    pub fn op_delproperty(&mut self, index: i32) {
        let _ = index;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7454 Delproperty(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7480 Setproperty(ByteList, int)
    pub fn op_setproperty(&mut self, index: i32) {
        let _ = index;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7480 Setproperty(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7491 Initproperty(ByteList, int)
    pub fn op_initproperty(&mut self, index: i32) {
        let _ = index;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7491 Initproperty(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7502 Setsuper(ByteList, int)
    pub fn op_setsuper(&mut self, property: i32) {
        let _ = property;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7502 Setsuper(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7513 Pushwith(ByteList)
    pub fn op_pushwith(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7513 Pushwith(ByteList)")
    }
    // java: ActionBlockEmitter.java:7525 Pushscope(ByteList)
    pub fn op_pushscope(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7525 Pushscope(ByteList)")
    }
    // java: ActionBlockEmitter.java:7537 Popscope(ByteList)
    pub fn op_popscope(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7537 Popscope(ByteList)")
    }
    // java: ActionBlockEmitter.java:7549 Nextname(ByteList)
    pub fn op_nextname(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7549 Nextname(ByteList)")
    }
    // java: ActionBlockEmitter.java:7560 Nextvalue(ByteList)
    pub fn op_nextvalue(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7560 Nextvalue(ByteList)")
    }
    // java: ActionBlockEmitter.java:7571 Descendants(ByteList)
    pub fn op_descendants_late(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7571 Descendants(ByteList)")
    }
    // java: ActionBlockEmitter.java:7582 Hasnext(ByteList)
    pub fn op_hasnext(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7582 Hasnext(ByteList)")
    }
    // java: ActionBlockEmitter.java:7593 Hasnext2(ByteList, int, int)
    pub fn op_hasnext2(&mut self, object_register: i32, index_register: i32) {
        let _ = (object_register, index_register);
        asc_abc::unported_panic!("ActionBlockEmitter.java:7593 Hasnext2(ByteList, int, int)")
    }
    // java: ActionBlockEmitter.java:7606 Convert_s(ByteList)
    pub fn op_convert_s(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7606 Convert_s(ByteList)")
    }
    // java: ActionBlockEmitter.java:7617 Esc_xelem(ByteList)
    pub fn op_esc_xelem(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7617 Esc_xelem(ByteList)")
    }
    // java: ActionBlockEmitter.java:7628 Esc_xattr(ByteList)
    pub fn op_esc_xattr(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7628 Esc_xattr(ByteList)")
    }
    // java: ActionBlockEmitter.java:7639 CheckFilter(ByteList)
    pub fn op_checkfilter(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7639 CheckFilter(ByteList)")
    }
    // java: ActionBlockEmitter.java:7650 Convert_i(ByteList)
    pub fn op_convert_i(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7650 Convert_i(ByteList)")
    }
    // java: ActionBlockEmitter.java:7661 Convert_u(ByteList)
    pub fn op_convert_u(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7661 Convert_u(ByteList)")
    }
    // java: ActionBlockEmitter.java:7672 Convert_d(ByteList)
    pub fn op_convert_d(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7672 Convert_d(ByteList)")
    }
    // java: ActionBlockEmitter.java:7683 Convert_m(ByteList)
    pub fn op_convert_m(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7683 Convert_m(ByteList)")
    }
    // java: ActionBlockEmitter.java:7694 Convert_m_p(ByteList, int)
    pub fn op_convert_m_p(&mut self, decimal_params: i32) {
        let _ = decimal_params;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7694 Convert_m_p(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7706 Convert_b(ByteList)
    pub fn op_convert_b(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7706 Convert_b(ByteList)")
    }
    // java: ActionBlockEmitter.java:7717 Convert_o(ByteList)
    pub fn op_convert_o(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7717 Convert_o(ByteList)")
    }
    // java: ActionBlockEmitter.java:7728 Coerce(ByteList, int)
    pub fn op_coerce(&mut self, name: i32) {
        let _ = name;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7728 Coerce(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7740 Coerce_a(ByteList)
    pub fn op_coerce_a(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7740 Coerce_a(ByteList)")
    }
    // java: ActionBlockEmitter.java:7751 Coerce_s(ByteList)
    pub fn op_coerce_s(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7751 Coerce_s(ByteList)")
    }
    // java: ActionBlockEmitter.java:7762 Astype(ByteList, int)
    pub fn op_astype(&mut self, name: i32) {
        let _ = name;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7762 Astype(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7774 Astypelate(ByteList)
    pub fn op_astypelate(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7774 Astypelate(ByteList)")
    }
    // java: ActionBlockEmitter.java:7785 Negate(ByteList)
    pub fn op_negate(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7785 Negate(ByteList)")
    }
    // java: ActionBlockEmitter.java:7796 Negate_i(ByteList)
    pub fn op_negate_i(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7796 Negate_i(ByteList)")
    }
    // java: ActionBlockEmitter.java:7807 Negate_p(ByteList, int)
    pub fn op_negate_p(&mut self, param: i32) {
        let _ = param;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7807 Negate_p(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7819 Increment(ByteList)
    pub fn op_increment(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7819 Increment(ByteList)")
    }
    // java: ActionBlockEmitter.java:7830 Increment_p(ByteList, int)
    pub fn op_increment_p(&mut self, decimal_params: i32) {
        let _ = decimal_params;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7830 Increment_p(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7842 Increment_i(ByteList)
    pub fn op_increment_i(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7842 Increment_i(ByteList)")
    }
    // java: ActionBlockEmitter.java:7853 Inclocal(ByteList, int)
    pub fn op_inclocal(&mut self, index: i32) {
        let _ = index;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7853 Inclocal(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7865 Inclocal_p(ByteList, int, int)
    pub fn op_inclocal_p(&mut self, index: i32, decimal_params: i32) {
        let _ = (index, decimal_params);
        asc_abc::unported_panic!("ActionBlockEmitter.java:7865 Inclocal_p(ByteList, int, int)")
    }
    // java: ActionBlockEmitter.java:7878 Inclocal_i(ByteList, int)
    pub fn op_inclocal_i(&mut self, index: i32) {
        let _ = index;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7878 Inclocal_i(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7890 Decrement(ByteList)
    pub fn op_decrement(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7890 Decrement(ByteList)")
    }
    // java: ActionBlockEmitter.java:7901 Decrement_p(ByteList, int)
    pub fn op_decrement_p(&mut self, decimal_params: i32) {
        let _ = decimal_params;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7901 Decrement_p(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7913 Decrement_i(ByteList)
    pub fn op_decrement_i(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7913 Decrement_i(ByteList)")
    }
    // java: ActionBlockEmitter.java:7924 Declocal(ByteList, int)
    pub fn op_declocal(&mut self, index: i32) {
        let _ = index;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7924 Declocal(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7936 Declocal_p(ByteList, int, int)
    pub fn op_declocal_p(&mut self, index: i32, decimal_params: i32) {
        let _ = (index, decimal_params);
        asc_abc::unported_panic!("ActionBlockEmitter.java:7936 Declocal_p(ByteList, int, int)")
    }
    // java: ActionBlockEmitter.java:7949 Declocal_i(ByteList, int)
    pub fn op_declocal_i(&mut self, index: i32) {
        let _ = index;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7949 Declocal_i(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:7961 Typeof(ByteList)
    pub fn op_typeof(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7961 Typeof(ByteList)")
    }
    // java: ActionBlockEmitter.java:7972 Not(ByteList)
    pub fn op_not(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7972 Not(ByteList)")
    }
    // java: ActionBlockEmitter.java:7983 Add(ByteList)
    pub fn op_add(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:7983 Add(ByteList)")
    }
    // java: ActionBlockEmitter.java:7993 Add_p(ByteList, int)
    pub fn op_add_p(&mut self, decimal_params: i32) {
        let _ = decimal_params;
        asc_abc::unported_panic!("ActionBlockEmitter.java:7993 Add_p(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:8004 Add_i(ByteList)
    pub fn op_add_i(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:8004 Add_i(ByteList)")
    }
    // java: ActionBlockEmitter.java:8015 Subtract(ByteList)
    pub fn op_subtract(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:8015 Subtract(ByteList)")
    }
    // java: ActionBlockEmitter.java:8025 Subtract_p(ByteList, int)
    pub fn op_subtract_p(&mut self, decimal_params: i32) {
        let _ = decimal_params;
        asc_abc::unported_panic!("ActionBlockEmitter.java:8025 Subtract_p(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:8036 Subtract_i(ByteList)
    pub fn op_subtract_i(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:8036 Subtract_i(ByteList)")
    }
    // java: ActionBlockEmitter.java:8047 Multiply(ByteList)
    pub fn op_multiply(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:8047 Multiply(ByteList)")
    }
    // java: ActionBlockEmitter.java:8057 Multiply_p(ByteList, int)
    pub fn op_multiply_p(&mut self, decimal_params: i32) {
        let _ = decimal_params;
        asc_abc::unported_panic!("ActionBlockEmitter.java:8057 Multiply_p(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:8068 Multiply_i(ByteList)
    pub fn op_multiply_i(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:8068 Multiply_i(ByteList)")
    }
    // java: ActionBlockEmitter.java:8079 Divide(ByteList)
    pub fn op_divide(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:8079 Divide(ByteList)")
    }
    // java: ActionBlockEmitter.java:8089 Divide_p(ByteList, int)
    pub fn op_divide_p(&mut self, decimal_params: i32) {
        let _ = decimal_params;
        asc_abc::unported_panic!("ActionBlockEmitter.java:8089 Divide_p(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:8101 Modulo(ByteList)
    pub fn op_modulo(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:8101 Modulo(ByteList)")
    }
    // java: ActionBlockEmitter.java:8112 Modulo_p(ByteList, int)
    pub fn op_modulo_p(&mut self, decimal_params: i32) {
        let _ = decimal_params;
        asc_abc::unported_panic!("ActionBlockEmitter.java:8112 Modulo_p(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:8124 Lshift(ByteList)
    pub fn op_lshift(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:8124 Lshift(ByteList)")
    }
    // java: ActionBlockEmitter.java:8135 Rshift(ByteList)
    pub fn op_rshift(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:8135 Rshift(ByteList)")
    }
    // java: ActionBlockEmitter.java:8146 Urshift(ByteList)
    pub fn op_urshift(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:8146 Urshift(ByteList)")
    }
    // java: ActionBlockEmitter.java:8157 Bitand(ByteList)
    pub fn op_bitand(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:8157 Bitand(ByteList)")
    }
    // java: ActionBlockEmitter.java:8168 Bitor(ByteList)
    pub fn op_bitor(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:8168 Bitor(ByteList)")
    }
    // java: ActionBlockEmitter.java:8179 Bitxor(ByteList)
    pub fn op_bitxor(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:8179 Bitxor(ByteList)")
    }
    // java: ActionBlockEmitter.java:8190 Equals(ByteList)
    pub fn op_equals(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:8190 Equals(ByteList)")
    }
    // java: ActionBlockEmitter.java:8201 Strictequals(ByteList)
    pub fn op_strictequals(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:8201 Strictequals(ByteList)")
    }
    // java: ActionBlockEmitter.java:8212 Lessthan(ByteList)
    pub fn op_lessthan(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:8212 Lessthan(ByteList)")
    }
    // java: ActionBlockEmitter.java:8223 Lessequals(ByteList)
    pub fn op_lessequals(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:8223 Lessequals(ByteList)")
    }
    // java: ActionBlockEmitter.java:8234 Greaterthan(ByteList)
    pub fn op_greaterthan(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:8234 Greaterthan(ByteList)")
    }
    // java: ActionBlockEmitter.java:8245 Greaterequals(ByteList)
    pub fn op_greaterequals(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:8245 Greaterequals(ByteList)")
    }
    // java: ActionBlockEmitter.java:8256 Instanceof(ByteList)
    pub fn op_instanceof(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:8256 Instanceof(ByteList)")
    }
    // java: ActionBlockEmitter.java:8267 In(ByteList)
    pub fn op_in(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:8267 In(ByteList)")
    }
    // java: ActionBlockEmitter.java:8278 Istype(ByteList, int)
    pub fn op_istype(&mut self, ty: i32) {
        let _ = ty;
        asc_abc::unported_panic!("ActionBlockEmitter.java:8278 Istype(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:8290 Istypelate(ByteList)
    pub fn op_istypelate(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:8290 Istypelate(ByteList)")
    }
    // java: ActionBlockEmitter.java:8303 finddef(ByteList, int)
    pub fn op_finddef(&mut self, mname: i32) {
        let _ = mname;
        asc_abc::unported_panic!("ActionBlockEmitter.java:8303 finddef(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:8315 Findpropstrict(ByteList, int)
    pub fn op_findpropstrict(&mut self, index: i32) {
        let _ = index;
        asc_abc::unported_panic!("ActionBlockEmitter.java:8315 Findpropstrict(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:8327 Findproperty(ByteList, int)
    pub fn op_findproperty(&mut self, index: i32) {
        let _ = index;
        asc_abc::unported_panic!("ActionBlockEmitter.java:8327 Findproperty(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:8339 Getslot(ByteList, int)
    pub fn op_getslot(&mut self, index: i32) {
        let _ = index;
        asc_abc::unported_panic!("ActionBlockEmitter.java:8339 Getslot(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:8351 Setslot(ByteList, int)
    pub fn op_setslot(&mut self, index: i32) {
        let _ = index;
        asc_abc::unported_panic!("ActionBlockEmitter.java:8351 Setslot(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:8363 Bitnot(ByteList)
    pub fn op_bitnot(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:8363 Bitnot(ByteList)")
    }
    // java: ActionBlockEmitter.java:8378 DebugLocal(ByteList, int, int, int)
    pub fn op_debuglocal(&mut self, index: i32, slot: i32, linenum: i32) {
        let _ = (index, slot, linenum);
        asc_abc::unported_panic!("ActionBlockEmitter.java:8378 DebugLocal(ByteList, int, int, int)")
    }
    // java: ActionBlockEmitter.java:8391 DebugFile(ByteList, int)
    pub fn op_debugfile(&mut self, index: i32) {
        let _ = index;
        asc_abc::unported_panic!("ActionBlockEmitter.java:8391 DebugFile(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:8402 DebugLine(ByteList, int)
    pub fn op_debugline(&mut self, linenum: i32) {
        let _ = linenum;
        asc_abc::unported_panic!("ActionBlockEmitter.java:8402 DebugLine(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:8413 Dxnslate(ByteList)
    pub fn op_dxnslate(&mut self) {
        asc_abc::unported_panic!("ActionBlockEmitter.java:8413 Dxnslate(ByteList)")
    }
    // java: ActionBlockEmitter.java:8424 Dxns(ByteList, int)
    pub fn op_dxns(&mut self, index: i32) {
        let _ = index;
        asc_abc::unported_panic!("ActionBlockEmitter.java:8424 Dxns(ByteList, int)")
    }
    // java: ActionBlockEmitter.java:8436 Kill(ByteList, int)
    pub fn op_kill(&mut self, index: i32) {
        let _ = index;
        asc_abc::unported_panic!("ActionBlockEmitter.java:8436 Kill(ByteList, int)")
    }
}
