// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ActionBlockEmitter.java (ops)
//!
//! Owner: WP I3/I4. Simple high-level instructions and every raw writer `op_*` (NAMING.md R5): one per Java `Xxx(ByteList code, …)`; they write to `self.ab.code`, so the Java `code` parameter is dropped.
//! The `bytecodeFactory.show_bytecode` / `show_instructions` listing output is not ported.
//!
//! ORDERING: mirrors the ActionBlockEmitter raw writers; each calls `stack(n)`
//! before writing (max_stack, DESIGN.md §2.12) except where Java does not.

use asc_abc::consts::op;
use asc_sema::Cx;
use asc_sema::features::TARGET_AVM1;
use asc_sema::idx::Atom;
use asc_sema::namespace::NsId;
use asc_sema::numeric::{NumberConstant, NumberConstantExt};
use asc_sema::runtime::{TYPE_DECIMAL, TYPE_DOUBLE, TYPE_INT, TYPE_UINT};
use asc_sema::value::QName;

use super::{AbcEmitter, DI_LOCAL, InstrKind};
use crate::factory;

impl AbcEmitter {
    // java: ActionBlockEmitter.java:2947 Dup()
    pub fn dup(&mut self, cx: &mut Cx) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_ip = self.get_ip();
        self.last_in = InstrKind::Push;
        self.op_dup();
    }
    // java: ActionBlockEmitter.java:4514 ApplyType(ByteList, int)
    pub fn op_apply_type(&mut self, size: i32) {
        self.stack(1 - size - 1 /* implicit_args */); // no scope chain for now
        self.ab.code.push(op::APPLYTYPE);
        factory::int(&mut self.ab.code, i64::from(size));
    }
    // java: ActionBlockEmitter.java:5208 NewArray(int)
    pub fn new_array(&mut self, cx: &mut Cx, size: i32) {
        self.show_line_number();
        self.flush_debug_info(cx);
        self.last_in = InstrKind::Other;
        self.op_newarray(size);
    }
    // java: ActionBlockEmitter.java:5235 NewClassObject(QName)
    pub fn new_class_object(&mut self, cx: &mut Cx, name: &QName) {
        self.show_line_number();
        self.flush_debug_info(cx);
        self.last_ip = self.get_ip();
        self.last_in = InstrKind::Other;
        let info = self.get_class_info(cx, name);
        self.op_newclass(info);
    }
    // java: ActionBlockEmitter.java:5268 NewFunctionObject(String)
    pub fn new_function_object(&mut self, cx: &mut Cx, name: Atom) {
        self.show_line_number();
        self.flush_debug_info(cx);
        self.last_ip = self.get_ip();
        self.last_in = InstrKind::Other;
        let method_info = self.get_method_info(cx, name);
        self.op_newfunction(method_info);
    }
    // java: ActionBlockEmitter.java:5348 NewObject(int)
    pub fn new_object(&mut self, cx: &mut Cx, size: i32) {
        self.show_line_number();
        self.flush_debug_info(cx);
        self.last_in = InstrKind::Other;
        self.op_newobject(size);
    }
    // java: ActionBlockEmitter.java:5595 Pop()
    pub fn pop(&mut self, cx: &mut Cx) {
        self.show_line_number();
        self.flush_debug_info(cx);
        // (Java's commented-out peephole that erased the last push is not
        // ported: it is dead code.)
        self.op_pop();
        self.last_in = InstrKind::Other;
    }
    // java: ActionBlockEmitter.java:5647 PushBoolean(boolean)
    pub fn push_boolean(&mut self, cx: &mut Cx, value: bool) {
        self.show_line_number();
        self.flush_debug_info(cx);
        self.last_ip = self.get_ip();
        self.last_in = InstrKind::Push;
        if value {
            self.op_pushtrue();
        } else {
            self.op_pushfalse();
        }
    }
    // java: ActionBlockEmitter.java:5680 PushEmpty()
    pub fn push_empty(&mut self, cx: &mut Cx) {
        self.show_line_number();
        self.flush_debug_info(cx);
        self.last_ip = self.get_ip();
        self.last_in = InstrKind::Push;
        self.op_pushnull();
    }
    // java: ActionBlockEmitter.java:5728 PushNull()
    pub fn push_null(&mut self, cx: &mut Cx) {
        self.show_line_number();
        self.flush_debug_info(cx);
        self.last_ip = self.get_ip();
        self.last_in = InstrKind::Push;
        self.op_pushnull();
    }
    /// Push a numeric literal with the shortest encoding Java picks
    /// (`pushbyte`/`pushshort`, else a pool constant).
    // java: ActionBlockEmitter.java:5754 PushNumber(NumberConstant, int)
    pub fn push_number(&mut self, cx: &mut Cx, val: NumberConstant, type_id: i32) {
        self.show_line_number();
        self.flush_debug_info(cx);
        self.last_ip = self.get_ip();
        self.last_in = InstrKind::Push;

        // QUIRK: `abcVersion(TARGET_AVM1)` is always true (abc_version >= 0),
        // so uint literals take the int path.
        if type_id == TYPE_INT || (type_id == TYPE_UINT && cx.abc_version(TARGET_AVM1)) {
            let ival = val.int_value();
            self.push_int_value(ival);
        } else if type_id == TYPE_UINT {
            let ival = val.uint_value();
            if (ival & 0x7F) == ival {
                // Pushbyte sign extends
                self.op_pushbyte(ival as i32);
            } else if (ival & 0x7FFFF) == ival {
                // QUIRK: Java masks with 0x7FFFF (19 bits), not 0x7FFF.
                self.op_pushshort(ival as i32);
            } else {
                // `ConstantUintInfo((int)ival)`: the pool key is the low 32 bits.
                let index = self.ab.pools.uint.add(ival as i32 as u32) as i32;
                self.op_pushuint(index);
            }
        } else if type_id == TYPE_DOUBLE {
            let dval = val.double_value();
            if dval.is_nan() {
                self.op_pushnan();
            } else if dval != 0.0 && !dval.is_infinite() && dval == f64::from(val.int_value()) {
                // QUIRK: `dval != -0` compares with the int 0, so 0.0 (and
                // -0.0) go to the double pool.
                // it's an int.  see if there is simpler way to get on stack
                let ival = val.int_value();
                self.push_int_value(ival);
            } else {
                // not an integer
                let index = self.ab.pools.double.add(factory::double_key(dval)) as i32;
                self.op_pushdouble(index);
            }
        } else if type_id == TYPE_DECIMAL {
            asc_abc::unported_panic!(
                "ActionBlockEmitter.java:5840 PushNumber(NumberConstant, int) decimal constant (decimal is unsupported)"
            )
        }
    }
    /// The shared `int` arm of `PushNumber` (Java repeats it inline twice).
    // java: n/a — the `(byte)ival == ival` / `(short)ival == ival` / `addIntConstant` arm repeated in ActionBlockEmitter.java:5781 and :5820 PushNumber
    fn push_int_value(&mut self, ival: i32) {
        if ival as i8 as i32 == ival {
            self.op_pushbyte(ival);
        } else if ival as i16 as i32 == ival {
            self.op_pushshort(ival);
        } else {
            let index = self.ab.pools.int.add(ival) as i32;
            self.op_pushint(index);
        }
    }
    /// DEPRECATED in Java: adds the namespace constant and emits nothing.
    // java: ActionBlockEmitter.java:5854 NewNamespace(ObjectValue)
    pub fn new_namespace(&mut self, cx: &mut Cx, ns: NsId) {
        self.show_line_number();
        self.flush_debug_info(cx);
        self.last_ip = self.get_ip();
        self.last_in = InstrKind::Other;
        self.add_namespace(cx, ns, -1);
    }
    /// No `flushDebugInfo` here (Java).
    // java: ActionBlockEmitter.java:5880 PushString(String)
    pub fn push_string(&mut self, cx: &mut Cx, str: Atom) {
        self.show_line_number();
        self.last_ip = self.get_ip();
        self.last_in = InstrKind::Push;
        let str_index = self.add_utf8(cx, str);
        self.op_pushstring(str_index);
    }
    /// No `flushDebugInfo` here (Java).
    // java: ActionBlockEmitter.java:5909 PushNamespace(ObjectValue)
    pub fn push_namespace(&mut self, cx: &mut Cx, ns: NsId) {
        self.show_line_number();
        self.last_ip = self.get_ip();
        self.last_in = InstrKind::Push;
        let ns_index = self.add_namespace(cx, ns, -1);
        self.op_pushnamespace(ns_index);
    }
    // java: ActionBlockEmitter.java:5937 PushUndefined()
    pub fn push_undefined(&mut self, cx: &mut Cx) {
        self.show_line_number();
        self.flush_debug_info(cx);
        self.last_ip = self.get_ip();
        self.last_in = InstrKind::Push;
        self.op_pushundefined();
    }
    // java: ActionBlockEmitter.java:5963 PushUninitialized()
    pub fn push_uninitialized(&mut self, cx: &mut Cx) {
        self.show_line_number();
        self.flush_debug_info(cx);
        self.last_ip = self.get_ip();
        self.last_in = InstrKind::Push;
        self.op_pushuninitialized();
    }
    // java: ActionBlockEmitter.java:6241 ToBoolean(int)
    pub fn to_boolean(&mut self, cx: &mut Cx, type_id: i32) {
        let _ = type_id;
        self.show_line_number();
        self.flush_debug_info(cx);
        self.last_in = InstrKind::Other;
        self.op_convert_b();
    }
    /// Emits nothing (Java).
    // java: ActionBlockEmitter.java:6261 ToNativeBool()
    pub fn to_native_bool(&mut self, cx: &mut Cx) {
        self.show_line_number();
        self.flush_debug_info(cx);
    }
    /// The conversion is written before `flushDebugInfo` (Java order).
    // java: ActionBlockEmitter.java:6273 ToInt()
    pub fn to_int(&mut self, cx: &mut Cx) {
        self.show_line_number();
        self.op_convert_i();
        self.flush_debug_info(cx);
    }
    // java: ActionBlockEmitter.java:6287 ToUint()
    pub fn to_uint(&mut self, cx: &mut Cx) {
        self.show_line_number();
        // QUIRK: Java emits convert_i here (`Convert_u` is commented out).
        self.op_convert_i();
        self.flush_debug_info(cx);
    }
    // java: ActionBlockEmitter.java:6302 ToDouble(int)
    pub fn to_double(&mut self, cx: &mut Cx, type_id: i32) {
        let _ = type_id;
        self.show_line_number();
        self.flush_debug_info(cx);
        self.last_in = InstrKind::Other;
        self.op_convert_d();
    }
    // java: ActionBlockEmitter.java:6321 ToDecimal(int)
    pub fn to_decimal(&mut self, cx: &mut Cx, type_id: i32) {
        let _ = type_id;
        self.show_line_number();
        self.flush_debug_info(cx);
        self.last_in = InstrKind::Other;
        self.op_convert_m();
    }
    // java: ActionBlockEmitter.java:6349 ToObject()
    pub fn to_object(&mut self, cx: &mut Cx) {
        self.show_line_number();
        self.flush_debug_info(cx);
        self.last_in = InstrKind::Other;
        self.op_convert_o();
    }
    // java: ActionBlockEmitter.java:6378 ToString()
    pub fn to_string(&mut self, cx: &mut Cx) {
        self.show_line_number();
        self.flush_debug_info(cx);
        // (Java: `if (true) { … }`)
        self.last_in = InstrKind::Other;
        self.op_convert_s();
    }
    // java: ActionBlockEmitter.java:6509 Swap()
    pub fn swap(&mut self, cx: &mut Cx) {
        self.show_line_number();
        self.flush_debug_info(cx);
        self.op_swap();
        self.last_ip = self.get_ip();
    }
    // java: ActionBlockEmitter.java:6591 Bkpt(ByteList)
    pub fn op_bkpt(&mut self) {
        self.stack(0);
        self.ab.code.push(op::BKPT);
    }
    // java: ActionBlockEmitter.java:6639 Nop(ByteList)
    pub fn op_nop(&mut self) {
        self.stack(0);
        self.ab.code.push(op::NOP);
    }
    // java: ActionBlockEmitter.java:6650 Throw(ByteList)
    pub fn op_throw(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::THROW);
    }
    // java: ActionBlockEmitter.java:6661 Jump(ByteList)
    pub fn op_jump(&mut self) {
        self.stack(0);
        self.ab.code.push(op::JUMP);
        factory::int24(&mut self.ab.code, 0);
    }
    // java: ActionBlockEmitter.java:6673 Label(ByteList)
    pub fn op_label(&mut self) {
        self.stack(0);
        self.ab.code.push(op::LABEL);
    }
    // java: ActionBlockEmitter.java:6689 Iftrue(ByteList, int)
    pub fn op_iftrue(&mut self, offset: i32) {
        self.stack(-1);
        self.ab.code.push(op::IFTRUE);
        factory::int24(&mut self.ab.code, offset);
    }
    // java: ActionBlockEmitter.java:6706 Iffalse(ByteList, int)
    pub fn op_iffalse(&mut self, offset: i32) {
        self.stack(-1);
        self.ab.code.push(op::IFFALSE);
        factory::int24(&mut self.ab.code, offset);
    }
    // java: ActionBlockEmitter.java:6723 Ifeq(ByteList, int)
    pub fn op_ifeq(&mut self, offset: i32) {
        self.stack(-2);
        self.ab.code.push(op::IFEQ);
        factory::int24(&mut self.ab.code, offset);
    }
    // java: ActionBlockEmitter.java:6740 Ifne(ByteList, int)
    pub fn op_ifne(&mut self, offset: i32) {
        self.stack(-2);
        self.ab.code.push(op::IFNE);
        factory::int24(&mut self.ab.code, offset);
    }
    // java: ActionBlockEmitter.java:6757 Iflt(ByteList, int)
    pub fn op_iflt(&mut self, offset: i32) {
        self.stack(-2);
        self.ab.code.push(op::IFLT);
        factory::int24(&mut self.ab.code, offset);
    }
    // java: ActionBlockEmitter.java:6774 Ifle(ByteList, int)
    pub fn op_ifle(&mut self, offset: i32) {
        self.stack(-2);
        self.ab.code.push(op::IFLE);
        factory::int24(&mut self.ab.code, offset);
    }
    // java: ActionBlockEmitter.java:6791 Ifgt(ByteList, int)
    pub fn op_ifgt(&mut self, offset: i32) {
        self.stack(-2);
        self.ab.code.push(op::IFGT);
        factory::int24(&mut self.ab.code, offset);
    }
    // java: ActionBlockEmitter.java:6808 Ifge(ByteList, int)
    pub fn op_ifge(&mut self, offset: i32) {
        self.stack(-2);
        self.ab.code.push(op::IFGE);
        factory::int24(&mut self.ab.code, offset);
    }
    // java: ActionBlockEmitter.java:6825 Ifstricteq(ByteList, int)
    pub fn op_ifstricteq(&mut self, offset: i32) {
        self.stack(-2);
        self.ab.code.push(op::IFSTRICTEQ);
        factory::int24(&mut self.ab.code, offset);
    }
    // java: ActionBlockEmitter.java:6842 Ifstrictne(ByteList, int)
    pub fn op_ifstrictne(&mut self, offset: i32) {
        self.stack(-2);
        self.ab.code.push(op::IFSTRICTNE);
        factory::int24(&mut self.ab.code, offset);
    }
    // java: ActionBlockEmitter.java:6859 Ifnlt(ByteList, int)
    pub fn op_ifnlt(&mut self, offset: i32) {
        self.stack(-2);
        self.ab.code.push(op::IFNLT);
        factory::int24(&mut self.ab.code, offset);
    }
    // java: ActionBlockEmitter.java:6876 Ifnle(ByteList, int)
    pub fn op_ifnle(&mut self, offset: i32) {
        self.stack(-2);
        self.ab.code.push(op::IFNLE);
        factory::int24(&mut self.ab.code, offset);
    }
    // java: ActionBlockEmitter.java:6893 Ifngt(ByteList, int)
    pub fn op_ifngt(&mut self, offset: i32) {
        self.stack(-2);
        self.ab.code.push(op::IFNGT);
        factory::int24(&mut self.ab.code, offset);
    }
    // java: ActionBlockEmitter.java:6910 Ifnge(ByteList, int)
    pub fn op_ifnge(&mut self, offset: i32) {
        self.stack(-2);
        self.ab.code.push(op::IFNGE);
        factory::int24(&mut self.ab.code, offset);
    }
    // java: ActionBlockEmitter.java:6922 Lookupswitch(ByteList)
    pub fn op_lookupswitch(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::LOOKUPSWITCH);
    }
    // java: ActionBlockEmitter.java:6934 Pushnull(ByteList)
    pub fn op_pushnull(&mut self) {
        self.stack(1);
        self.ab.code.push(op::PUSHNULL);
    }
    // java: ActionBlockEmitter.java:6945 Pushundefined(ByteList)
    pub fn op_pushundefined(&mut self) {
        self.stack(1);
        self.ab.code.push(op::PUSHUNDEFINED);
    }
    // java: ActionBlockEmitter.java:6956 Pushuninitialized(ByteList)
    pub fn op_pushuninitialized(&mut self) {
        self.stack(1);
        self.ab.code.push(op::PUSHUNINITIALIZED);
    }
    // java: ActionBlockEmitter.java:6967 Pushstring(ByteList, int)
    pub fn op_pushstring(&mut self, id: i32) {
        self.stack(1);
        self.ab.code.push(op::PUSHSTRING);
        factory::int(&mut self.ab.code, i64::from(id));
    }
    // java: ActionBlockEmitter.java:6979 Pushnamespace(ByteList, int)
    pub fn op_pushnamespace(&mut self, id: i32) {
        self.stack(1);
        self.ab.code.push(op::PUSHNAMESPACE);
        factory::int(&mut self.ab.code, i64::from(id));
    }
    // java: ActionBlockEmitter.java:6991 Pushuint(ByteList, int)
    pub fn op_pushuint(&mut self, id: i32) {
        self.stack(1);
        self.ab.code.push(op::PUSHUINT);
        factory::int(&mut self.ab.code, i64::from(id));
    }
    // java: ActionBlockEmitter.java:7003 Pushdouble(ByteList, int)
    pub fn op_pushdouble(&mut self, id: i32) {
        self.stack(1);
        self.ab.code.push(op::PUSHDOUBLE);
        factory::int(&mut self.ab.code, i64::from(id));
    }
    // java: ActionBlockEmitter.java:7015 Pushdecimal(ByteList, int)
    pub fn op_pushdecimal(&mut self, id: i32) {
        self.stack(1);
        self.ab.code.push(op::PUSHDECIMAL);
        factory::int(&mut self.ab.code, i64::from(id));
    }
    // java: ActionBlockEmitter.java:7027 Pushint(ByteList, int)
    pub fn op_pushint(&mut self, id: i32) {
        self.stack(1);
        self.ab.code.push(op::PUSHINT);
        factory::int(&mut self.ab.code, i64::from(id));
    }
    // java: ActionBlockEmitter.java:7038 Pushbyte(ByteList, int)
    pub fn op_pushbyte(&mut self, n: i32) {
        self.stack(1);
        self.ab.code.push(op::PUSHBYTE);
        factory::byte(&mut self.ab.code, n);
    }
    // java: ActionBlockEmitter.java:7050 Pushshort(ByteList, int)
    pub fn op_pushshort(&mut self, n: i32) {
        self.stack(1);
        self.ab.code.push(op::PUSHSHORT);
        factory::int(&mut self.ab.code, i64::from(n));
    }
    // java: ActionBlockEmitter.java:7062 Pushtrue(ByteList)
    pub fn op_pushtrue(&mut self) {
        self.stack(1);
        self.ab.code.push(op::PUSHTRUE);
    }
    // java: ActionBlockEmitter.java:7073 Pushfalse(ByteList)
    pub fn op_pushfalse(&mut self) {
        self.stack(1);
        self.ab.code.push(op::PUSHFALSE);
    }
    // java: ActionBlockEmitter.java:7084 Pushnan(ByteList)
    pub fn op_pushnan(&mut self) {
        self.stack(1);
        self.ab.code.push(op::PUSHNAN);
    }
    // java: ActionBlockEmitter.java:7095 Pop(ByteList)
    pub fn op_pop(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::POP);
    }
    // java: ActionBlockEmitter.java:7106 Dup(ByteList)
    pub fn op_dup(&mut self) {
        self.stack(1);
        self.ab.code.push(op::DUP);
    }
    // java: ActionBlockEmitter.java:7117 Swap(ByteList)
    pub fn op_swap(&mut self) {
        self.stack(0);
        self.ab.code.push(op::SWAP);
    }
    // java: ActionBlockEmitter.java:7128 Newfunction(ByteList, int)
    pub fn op_newfunction(&mut self, id: i32) {
        self.stack(1);
        self.ab.code.push(op::NEWFUNCTION);
        factory::int(&mut self.ab.code, i64::from(id));
    }
    // java: ActionBlockEmitter.java:7140 Newclass(ByteList, int)
    pub fn op_newclass(&mut self, class_info: i32) {
        self.stack(0);
        self.ab.code.push(op::NEWCLASS);
        factory::int(&mut self.ab.code, i64::from(class_info));
    }
    // java: ActionBlockEmitter.java:7152 Callfunction(ByteList, boolean, int)
    pub fn op_callfunction(&mut self, isnew: bool, size: i32) {
        if !isnew {
            self.stack(1 - size - 2 /* implicit_args */);
            self.ab.code.push(op::CALL);
        } else {
            self.stack(1 - size - 1 /* this+implicit_args */);
            self.ab.code.push(op::CONSTRUCT);
        }
        factory::int(&mut self.ab.code, i64::from(size));
    }
    // java: ActionBlockEmitter.java:7176 Callstatic(ByteList, int, int)
    pub fn op_callstatic(&mut self, index: i32, size: i32) {
        self.stack(1 - size - 1);
        self.ab.code.push(op::CALLSTATIC);
        factory::int(&mut self.ab.code, i64::from(index));
        factory::int(&mut self.ab.code, i64::from(size));
    }
    // java: ActionBlockEmitter.java:7189 Callmethod(ByteList, int, int)
    pub fn op_callmethod(&mut self, index: i32, size: i32) {
        self.stack(1 - size - 1 /* this */);
        self.ab.code.push(op::CALLMETHOD);
        factory::int(&mut self.ab.code, i64::from(index));
        factory::int(&mut self.ab.code, i64::from(size));
    }
    // java: ActionBlockEmitter.java:7202 Callsuper(ByteList, int, int)
    pub fn op_callsuper(&mut self, index: i32, size: i32) {
        self.stack(1 - size - 1 /* this */);
        self.ab.code.push(op::CALLSUPER);
        factory::int(&mut self.ab.code, i64::from(index));
        factory::int(&mut self.ab.code, i64::from(size));
    }
    // java: ActionBlockEmitter.java:7215 Constructsuper(ByteList, int)
    pub fn op_constructsuper(&mut self, size: i32) {
        self.stack(-size - 1);
        self.ab.code.push(op::CONSTRUCTSUPER);
        factory::int(&mut self.ab.code, i64::from(size));
    }
    // java: ActionBlockEmitter.java:7227 Callproperty(ByteList, int, int)
    pub fn op_callproperty(&mut self, index: i32, size: i32) {
        self.stack(1 - size - 1 /* this */);
        self.ab.code.push(op::CALLPROPERTY);
        factory::int(&mut self.ab.code, i64::from(index));
        factory::int(&mut self.ab.code, i64::from(size));
    }
    // java: ActionBlockEmitter.java:7240 Callproplex(ByteList, int, int)
    pub fn op_callproplex(&mut self, index: i32, size: i32) {
        self.stack(1 - size - 1 /* this */);
        self.ab.code.push(op::CALLPROPLEX);
        factory::int(&mut self.ab.code, i64::from(index));
        factory::int(&mut self.ab.code, i64::from(size));
    }
    // java: ActionBlockEmitter.java:7253 Constructproperty(ByteList, int, int)
    pub fn op_constructproperty(&mut self, index: i32, size: i32) {
        self.stack(1 - size - 1 /* this */);
        self.ab.code.push(op::CONSTRUCTPROP);
        factory::int(&mut self.ab.code, i64::from(index));
        factory::int(&mut self.ab.code, i64::from(size));
    }
    // java: ActionBlockEmitter.java:7266 Returnvoid(ByteList)
    pub fn op_returnvoid(&mut self) {
        self.stack(0);
        self.ab.code.push(op::RETURNVOID);
    }
    // java: ActionBlockEmitter.java:7277 Returnvalue(ByteList)
    pub fn op_returnvalue(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::RETURNVALUE);
    }
    // java: ActionBlockEmitter.java:7288 Newactivation(ByteList)
    pub fn op_newactivation(&mut self) {
        self.stack(1);
        self.ab.code.push(op::NEWACTIVATION);
    }
    // java: ActionBlockEmitter.java:7299 Newcatch(ByteList, int)
    pub fn op_newcatch(&mut self, index: i32) {
        self.stack(1);
        self.ab.code.push(op::NEWCATCH);
        factory::int(&mut self.ab.code, i64::from(index));
    }
    // java: ActionBlockEmitter.java:7313 Newobject(ByteList, int)
    pub fn op_newobject(&mut self, size: i32) {
        self.stack(1 - size * 2);
        self.ab.code.push(op::NEWOBJECT);
        factory::int(&mut self.ab.code, i64::from(size));
    }
    // java: ActionBlockEmitter.java:7325 Newarray(ByteList, int)
    pub fn op_newarray(&mut self, size: i32) {
        self.stack(1 - size);
        self.ab.code.push(op::NEWARRAY);
        factory::int(&mut self.ab.code, i64::from(size));
    }
    // java: ActionBlockEmitter.java:7337 Getlocal(ByteList, int)
    pub fn op_getlocal(&mut self, index: i32) {
        self.stack(1);
        if index <= 3 {
            factory::byte(&mut self.ab.code, i32::from(op::GETLOCAL0) + index);
        } else {
            self.ab.code.push(op::GETLOCAL);
            factory::int(&mut self.ab.code, i64::from(index));
        }
    }
    // java: ActionBlockEmitter.java:7360 Setlocal(ByteList, int)
    pub fn op_setlocal(&mut self, index: i32) {
        self.stack(-1);
        if index <= 3 {
            factory::byte(&mut self.ab.code, i32::from(op::SETLOCAL0) + index);
        } else {
            self.ab.code.push(op::SETLOCAL);
            factory::int(&mut self.ab.code, i64::from(index));
        }
    }
    // java: ActionBlockEmitter.java:7383 Getglobalscope(ByteList)
    pub fn op_getglobalscope(&mut self) {
        self.stack(1);
        self.ab.code.push(op::GETGLOBALSCOPE);
    }
    // java: ActionBlockEmitter.java:7394 Getscopeobject(ByteList, int)
    pub fn op_getscopeobject(&mut self, index: i32) {
        self.stack(1);
        self.ab.code.push(op::GETSCOPEOBJECT);
        factory::byte(&mut self.ab.code, index);
    }
    // java: ActionBlockEmitter.java:7406 Getproperty(ByteList, int)
    pub fn op_getproperty(&mut self, index: i32) {
        self.stack(0);
        self.ab.code.push(op::GETPROPERTY);
        factory::int(&mut self.ab.code, i64::from(index));
    }
    // java: ActionBlockEmitter.java:7418 Getsuper(ByteList, int)
    pub fn op_getsuper(&mut self, index: i32) {
        self.stack(0);
        self.ab.code.push(op::GETSUPER);
        factory::int(&mut self.ab.code, i64::from(index));
    }
    // java: ActionBlockEmitter.java:7430 Descendants(ByteList, int)
    pub fn op_descendants(&mut self, index: i32) {
        self.stack(0);
        self.ab.code.push(op::GETDESCENDANTS);
        factory::int(&mut self.ab.code, i64::from(index));
    }
    // java: ActionBlockEmitter.java:7442 Deletedescendants(ByteList, int)
    pub fn op_deletedescendants(&mut self, index: i32) {
        self.stack(0);
        self.ab.code.push(op::DELDESCENDANTS);
        factory::int(&mut self.ab.code, i64::from(index));
    }
    // java: ActionBlockEmitter.java:7454 Delproperty(ByteList, int)
    pub fn op_delproperty(&mut self, index: i32) {
        self.stack(0);
        self.ab.code.push(op::DELETEPROPERTY);
        factory::int(&mut self.ab.code, i64::from(index));
    }
    // java: ActionBlockEmitter.java:7480 Setproperty(ByteList, int)
    pub fn op_setproperty(&mut self, index: i32) {
        // (no `stack` call: the callers account for it)
        self.ab.code.push(op::SETPROPERTY);
        factory::int(&mut self.ab.code, i64::from(index));
    }
    // java: ActionBlockEmitter.java:7491 Initproperty(ByteList, int)
    pub fn op_initproperty(&mut self, index: i32) {
        // (no `stack` call: the callers account for it)
        self.ab.code.push(op::INITPROPERTY);
        factory::int(&mut self.ab.code, i64::from(index));
    }
    // java: ActionBlockEmitter.java:7502 Setsuper(ByteList, int)
    pub fn op_setsuper(&mut self, property: i32) {
        // (no `stack` call: the callers account for it)
        self.ab.code.push(op::SETSUPER);
        factory::int(&mut self.ab.code, i64::from(property));
    }
    // java: ActionBlockEmitter.java:7513 Pushwith(ByteList)
    pub fn op_pushwith(&mut self) {
        self.stack(-1);
        self.scope(1);
        self.ab.code.push(op::PUSHWITH);
    }
    // java: ActionBlockEmitter.java:7525 Pushscope(ByteList)
    pub fn op_pushscope(&mut self) {
        self.stack(-1);
        self.scope(1);
        self.ab.code.push(op::PUSHSCOPE);
    }
    // java: ActionBlockEmitter.java:7537 Popscope(ByteList)
    pub fn op_popscope(&mut self) {
        self.stack(0);
        self.scope(-1);
        self.ab.code.push(op::POPSCOPE);
    }
    // java: ActionBlockEmitter.java:7549 Nextname(ByteList)
    pub fn op_nextname(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::NEXTNAME);
    }
    // java: ActionBlockEmitter.java:7560 Nextvalue(ByteList)
    pub fn op_nextvalue(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::NEXTVALUE);
    }
    // java: ActionBlockEmitter.java:7571 Descendants(ByteList)
    pub fn op_descendants_late(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::GETDESCENDANTS);
    }
    // java: ActionBlockEmitter.java:7582 Hasnext(ByteList)
    pub fn op_hasnext(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::HASNEXT);
    }
    // java: ActionBlockEmitter.java:7593 Hasnext2(ByteList, int, int)
    pub fn op_hasnext2(&mut self, object_register: i32, index_register: i32) {
        self.stack(1);
        self.ab.code.push(op::HASNEXT2);
        factory::int(&mut self.ab.code, i64::from(object_register));
        factory::int(&mut self.ab.code, i64::from(index_register));
    }
    // java: ActionBlockEmitter.java:7606 Convert_s(ByteList)
    pub fn op_convert_s(&mut self) {
        self.stack(0);
        self.ab.code.push(op::CONVERT_S);
    }
    // java: ActionBlockEmitter.java:7617 Esc_xelem(ByteList)
    pub fn op_esc_xelem(&mut self) {
        self.stack(0);
        self.ab.code.push(op::ESC_XELEM);
    }
    // java: ActionBlockEmitter.java:7628 Esc_xattr(ByteList)
    pub fn op_esc_xattr(&mut self) {
        self.stack(0);
        self.ab.code.push(op::ESC_XATTR);
    }
    // java: ActionBlockEmitter.java:7639 CheckFilter(ByteList)
    pub fn op_checkfilter(&mut self) {
        self.stack(0);
        self.ab.code.push(op::CHECKFILTER);
    }
    // java: ActionBlockEmitter.java:7650 Convert_i(ByteList)
    pub fn op_convert_i(&mut self) {
        self.stack(0);
        self.ab.code.push(op::CONVERT_I);
    }
    // java: ActionBlockEmitter.java:7661 Convert_u(ByteList)
    pub fn op_convert_u(&mut self) {
        self.stack(0);
        self.ab.code.push(op::CONVERT_U);
    }
    // java: ActionBlockEmitter.java:7672 Convert_d(ByteList)
    pub fn op_convert_d(&mut self) {
        self.stack(0);
        self.ab.code.push(op::CONVERT_D);
    }
    // java: ActionBlockEmitter.java:7683 Convert_m(ByteList)
    pub fn op_convert_m(&mut self) {
        self.stack(0);
        self.ab.code.push(op::CONVERT_M);
    }
    // java: ActionBlockEmitter.java:7694 Convert_m_p(ByteList, int)
    pub fn op_convert_m_p(&mut self, decimal_params: i32) {
        self.stack(0);
        self.ab.code.push(op::CONVERT_M_P);
        factory::int(&mut self.ab.code, i64::from(decimal_params));
    }
    // java: ActionBlockEmitter.java:7706 Convert_b(ByteList)
    pub fn op_convert_b(&mut self) {
        self.stack(0);
        self.ab.code.push(op::CONVERT_B);
    }
    // java: ActionBlockEmitter.java:7717 Convert_o(ByteList)
    pub fn op_convert_o(&mut self) {
        self.stack(0);
        self.ab.code.push(op::CONVERT_O);
    }
    // java: ActionBlockEmitter.java:7728 Coerce(ByteList, int)
    pub fn op_coerce(&mut self, name: i32) {
        self.stack(0);
        self.ab.code.push(op::COERCE);
        factory::int(&mut self.ab.code, i64::from(name));
    }
    // java: ActionBlockEmitter.java:7740 Coerce_a(ByteList)
    pub fn op_coerce_a(&mut self) {
        self.stack(0);
        self.ab.code.push(op::COERCE_A);
    }
    // java: ActionBlockEmitter.java:7751 Coerce_s(ByteList)
    pub fn op_coerce_s(&mut self) {
        self.stack(0);
        self.ab.code.push(op::COERCE_S);
    }
    // java: ActionBlockEmitter.java:7762 Astype(ByteList, int)
    pub fn op_astype(&mut self, name: i32) {
        self.stack(0);
        self.ab.code.push(op::ASTYPE);
        factory::int(&mut self.ab.code, i64::from(name));
    }
    // java: ActionBlockEmitter.java:7774 Astypelate(ByteList)
    pub fn op_astypelate(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::ASTYPELATE);
    }
    // java: ActionBlockEmitter.java:7785 Negate(ByteList)
    pub fn op_negate(&mut self) {
        self.stack(0);
        self.ab.code.push(op::NEGATE);
    }
    // java: ActionBlockEmitter.java:7796 Negate_i(ByteList)
    pub fn op_negate_i(&mut self) {
        self.stack(0);
        self.ab.code.push(op::NEGATE_I);
    }
    // java: ActionBlockEmitter.java:7807 Negate_p(ByteList, int)
    pub fn op_negate_p(&mut self, param: i32) {
        self.stack(0);
        self.ab.code.push(op::NEGATE_P);
        factory::int(&mut self.ab.code, i64::from(param));
    }
    // java: ActionBlockEmitter.java:7819 Increment(ByteList)
    pub fn op_increment(&mut self) {
        self.stack(0);
        self.ab.code.push(op::INCREMENT);
    }
    // java: ActionBlockEmitter.java:7830 Increment_p(ByteList, int)
    pub fn op_increment_p(&mut self, decimal_params: i32) {
        self.stack(0);
        self.ab.code.push(op::INCREMENT_P);
        factory::int(&mut self.ab.code, i64::from(decimal_params));
    }
    // java: ActionBlockEmitter.java:7842 Increment_i(ByteList)
    pub fn op_increment_i(&mut self) {
        self.stack(0);
        self.ab.code.push(op::INCREMENT_I);
    }
    // java: ActionBlockEmitter.java:7853 Inclocal(ByteList, int)
    pub fn op_inclocal(&mut self, index: i32) {
        self.stack(0);
        self.ab.code.push(op::INCLOCAL);
        factory::int(&mut self.ab.code, i64::from(index));
    }
    // java: ActionBlockEmitter.java:7865 Inclocal_p(ByteList, int, int)
    pub fn op_inclocal_p(&mut self, index: i32, decimal_params: i32) {
        self.stack(0);
        self.ab.code.push(op::INCLOCAL_P);
        factory::int(&mut self.ab.code, i64::from(decimal_params));
        factory::int(&mut self.ab.code, i64::from(index));
    }
    // java: ActionBlockEmitter.java:7878 Inclocal_i(ByteList, int)
    pub fn op_inclocal_i(&mut self, index: i32) {
        self.stack(0);
        self.ab.code.push(op::INCLOCAL_I);
        factory::int(&mut self.ab.code, i64::from(index));
    }
    // java: ActionBlockEmitter.java:7890 Decrement(ByteList)
    pub fn op_decrement(&mut self) {
        self.stack(0);
        self.ab.code.push(op::DECREMENT);
    }
    // java: ActionBlockEmitter.java:7901 Decrement_p(ByteList, int)
    pub fn op_decrement_p(&mut self, decimal_params: i32) {
        self.stack(0);
        self.ab.code.push(op::DECREMENT_P);
        factory::int(&mut self.ab.code, i64::from(decimal_params));
    }
    // java: ActionBlockEmitter.java:7913 Decrement_i(ByteList)
    pub fn op_decrement_i(&mut self) {
        self.stack(0);
        self.ab.code.push(op::DECREMENT_I);
    }
    // java: ActionBlockEmitter.java:7924 Declocal(ByteList, int)
    pub fn op_declocal(&mut self, index: i32) {
        self.stack(0);
        self.ab.code.push(op::DECLOCAL);
        factory::int(&mut self.ab.code, i64::from(index));
    }
    // java: ActionBlockEmitter.java:7936 Declocal_p(ByteList, int, int)
    pub fn op_declocal_p(&mut self, index: i32, decimal_params: i32) {
        self.stack(0);
        self.ab.code.push(op::DECLOCAL_P);
        factory::int(&mut self.ab.code, i64::from(decimal_params));
        factory::int(&mut self.ab.code, i64::from(index));
    }
    // java: ActionBlockEmitter.java:7949 Declocal_i(ByteList, int)
    pub fn op_declocal_i(&mut self, index: i32) {
        self.stack(0);
        self.ab.code.push(op::DECLOCAL_I);
        factory::int(&mut self.ab.code, i64::from(index));
    }
    // java: ActionBlockEmitter.java:7961 Typeof(ByteList)
    pub fn op_typeof(&mut self) {
        self.stack(0);
        self.ab.code.push(op::TYPEOF);
    }
    // java: ActionBlockEmitter.java:7972 Not(ByteList)
    pub fn op_not(&mut self) {
        self.stack(0);
        self.ab.code.push(op::NOT);
    }
    // java: ActionBlockEmitter.java:7983 Add(ByteList)
    pub fn op_add(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::ADD);
    }
    // java: ActionBlockEmitter.java:7993 Add_p(ByteList, int)
    pub fn op_add_p(&mut self, decimal_params: i32) {
        self.stack(-1);
        self.ab.code.push(op::ADD_P);
        factory::int(&mut self.ab.code, i64::from(decimal_params));
    }
    // java: ActionBlockEmitter.java:8004 Add_i(ByteList)
    pub fn op_add_i(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::ADD_I);
    }
    // java: ActionBlockEmitter.java:8015 Subtract(ByteList)
    pub fn op_subtract(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::SUBTRACT);
    }
    // java: ActionBlockEmitter.java:8025 Subtract_p(ByteList, int)
    pub fn op_subtract_p(&mut self, decimal_params: i32) {
        self.stack(-1);
        self.ab.code.push(op::SUBTRACT_P);
        factory::int(&mut self.ab.code, i64::from(decimal_params));
    }
    // java: ActionBlockEmitter.java:8036 Subtract_i(ByteList)
    pub fn op_subtract_i(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::SUBTRACT_I);
    }
    // java: ActionBlockEmitter.java:8047 Multiply(ByteList)
    pub fn op_multiply(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::MULTIPLY);
    }
    // java: ActionBlockEmitter.java:8057 Multiply_p(ByteList, int)
    pub fn op_multiply_p(&mut self, decimal_params: i32) {
        self.stack(-1);
        self.ab.code.push(op::MULTIPLY_P);
        factory::int(&mut self.ab.code, i64::from(decimal_params));
    }
    // java: ActionBlockEmitter.java:8068 Multiply_i(ByteList)
    pub fn op_multiply_i(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::MULTIPLY_I);
    }
    // java: ActionBlockEmitter.java:8079 Divide(ByteList)
    pub fn op_divide(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::DIVIDE);
    }
    // java: ActionBlockEmitter.java:8089 Divide_p(ByteList, int)
    pub fn op_divide_p(&mut self, decimal_params: i32) {
        self.stack(-1);
        self.ab.code.push(op::DIVIDE_P);
        factory::int(&mut self.ab.code, i64::from(decimal_params));
    }
    // java: ActionBlockEmitter.java:8101 Modulo(ByteList)
    pub fn op_modulo(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::MODULO);
    }
    // java: ActionBlockEmitter.java:8112 Modulo_p(ByteList, int)
    pub fn op_modulo_p(&mut self, decimal_params: i32) {
        self.stack(-1);
        self.ab.code.push(op::MODULO_P);
        factory::int(&mut self.ab.code, i64::from(decimal_params));
    }
    // java: ActionBlockEmitter.java:8124 Lshift(ByteList)
    pub fn op_lshift(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::LSHIFT);
    }
    // java: ActionBlockEmitter.java:8135 Rshift(ByteList)
    pub fn op_rshift(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::RSHIFT);
    }
    // java: ActionBlockEmitter.java:8146 Urshift(ByteList)
    pub fn op_urshift(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::URSHIFT);
    }
    // java: ActionBlockEmitter.java:8157 Bitand(ByteList)
    pub fn op_bitand(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::BITAND);
    }
    // java: ActionBlockEmitter.java:8168 Bitor(ByteList)
    pub fn op_bitor(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::BITOR);
    }
    // java: ActionBlockEmitter.java:8179 Bitxor(ByteList)
    pub fn op_bitxor(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::BITXOR);
    }
    // java: ActionBlockEmitter.java:8190 Equals(ByteList)
    pub fn op_equals(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::EQUALS);
    }
    // java: ActionBlockEmitter.java:8201 Strictequals(ByteList)
    pub fn op_strictequals(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::STRICTEQUALS);
    }
    // java: ActionBlockEmitter.java:8212 Lessthan(ByteList)
    pub fn op_lessthan(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::LESSTHAN);
    }
    // java: ActionBlockEmitter.java:8223 Lessequals(ByteList)
    pub fn op_lessequals(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::LESSEQUALS);
    }
    // java: ActionBlockEmitter.java:8234 Greaterthan(ByteList)
    pub fn op_greaterthan(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::GREATERTHAN);
    }
    // java: ActionBlockEmitter.java:8245 Greaterequals(ByteList)
    pub fn op_greaterequals(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::GREATEREQUALS);
    }
    // java: ActionBlockEmitter.java:8256 Instanceof(ByteList)
    pub fn op_instanceof(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::INSTANCEOF);
    }
    // java: ActionBlockEmitter.java:8267 In(ByteList)
    pub fn op_in(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::IN);
    }
    // java: ActionBlockEmitter.java:8278 Istype(ByteList, int)
    pub fn op_istype(&mut self, ty: i32) {
        self.stack(0);
        self.ab.code.push(op::ISTYPE);
        factory::int(&mut self.ab.code, i64::from(ty));
    }
    // java: ActionBlockEmitter.java:8290 Istypelate(ByteList)
    pub fn op_istypelate(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::ISTYPELATE);
    }
    // java: ActionBlockEmitter.java:8303 finddef(ByteList, int)
    pub fn op_finddef(&mut self, mname: i32) {
        self.stack(1);
        self.ab.code.push(op::FINDDEF);
        factory::int(&mut self.ab.code, i64::from(mname));
    }
    // java: ActionBlockEmitter.java:8315 Findpropstrict(ByteList, int)
    pub fn op_findpropstrict(&mut self, index: i32) {
        self.stack(1);
        self.ab.code.push(op::FINDPROPSTRICT);
        factory::int(&mut self.ab.code, i64::from(index));
    }
    // java: ActionBlockEmitter.java:8327 Findproperty(ByteList, int)
    pub fn op_findproperty(&mut self, index: i32) {
        self.stack(1);
        self.ab.code.push(op::FINDPROPERTY);
        factory::int(&mut self.ab.code, i64::from(index));
    }
    // java: ActionBlockEmitter.java:8339 Getslot(ByteList, int)
    pub fn op_getslot(&mut self, index: i32) {
        self.stack(0);
        self.ab.code.push(op::GETSLOT);
        factory::int(&mut self.ab.code, i64::from(index));
    }
    // java: ActionBlockEmitter.java:8351 Setslot(ByteList, int)
    pub fn op_setslot(&mut self, index: i32) {
        self.stack(-2);
        self.ab.code.push(op::SETSLOT);
        factory::int(&mut self.ab.code, i64::from(index));
    }
    // java: ActionBlockEmitter.java:8363 Bitnot(ByteList)
    pub fn op_bitnot(&mut self) {
        self.stack(0);
        self.ab.code.push(op::BITNOT);
    }
    // java: ActionBlockEmitter.java:8378 DebugLocal(ByteList, int, int, int)
    pub fn op_debuglocal(&mut self, index: i32, slot: i32, linenum: i32) {
        self.ab.code.push(op::DEBUG);
        factory::byte(&mut self.ab.code, DI_LOCAL); // type of OP_debug is info about local
        factory::int(&mut self.ab.code, i64::from(index));
        factory::byte(&mut self.ab.code, slot);
        factory::int(&mut self.ab.code, i64::from(linenum));
    }
    // java: ActionBlockEmitter.java:8391 DebugFile(ByteList, int)
    pub fn op_debugfile(&mut self, index: i32) {
        self.ab.code.push(op::DEBUGFILE);
        factory::int(&mut self.ab.code, i64::from(index));
    }
    // java: ActionBlockEmitter.java:8402 DebugLine(ByteList, int)
    pub fn op_debugline(&mut self, linenum: i32) {
        self.ab.code.push(op::DEBUGLINE);
        factory::int(&mut self.ab.code, i64::from(linenum));
    }
    // java: ActionBlockEmitter.java:8413 Dxnslate(ByteList)
    pub fn op_dxnslate(&mut self) {
        self.stack(-1);
        self.ab.code.push(op::DXNSLATE);
    }
    // java: ActionBlockEmitter.java:8424 Dxns(ByteList, int)
    pub fn op_dxns(&mut self, index: i32) {
        self.stack(1);
        self.ab.code.push(op::DXNS);
        factory::int(&mut self.ab.code, i64::from(index));
    }
    // java: ActionBlockEmitter.java:8436 Kill(ByteList, int)
    pub fn op_kill(&mut self, index: i32) {
        self.ab.code.push(op::KILL);
        factory::int(&mut self.ab.code, i64::from(index));
    }
}

#[cfg(test)]
mod tests {
    use super::super::property::tests::session;
    use super::*;

    #[test]
    fn writers_without_stack_effect_encode_their_operands() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        em.op_setproperty(1);
        em.op_initproperty(200);
        em.op_setsuper(3);
        em.op_debuglocal(4, 5, 6);
        em.op_debugfile(7);
        em.op_debugline(300);
        em.op_kill(2);
        assert_eq!(
            em.ab.code,
            [
                op::SETPROPERTY,
                1,
                op::INITPROPERTY,
                0xC8,
                0x01,
                op::SETSUPER,
                3,
                op::DEBUG,
                DI_LOCAL as u8,
                4,
                5,
                6,
                op::DEBUGFILE,
                7,
                op::DEBUGLINE,
                0xAC,
                0x02,
                op::KILL,
                2,
            ]
        );
        assert_eq!(em.cur_stack, 0);
    }

    #[test]
    fn raw_writers_track_the_stack() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        em.op_getlocal(0);
        em.op_getlocal(4);
        em.op_pushbyte(-1);
        em.op_newarray(3);
        em.op_callfunction(false, 0);
        em.op_iftrue(0);
        em.op_jump();
        em.op_pushscope();
        assert_eq!(
            em.ab.code,
            [
                op::GETLOCAL0,
                op::GETLOCAL,
                4,
                op::PUSHBYTE,
                0xFF,
                op::NEWARRAY,
                3,
                op::CALL,
                0,
                op::IFTRUE,
                0,
                0,
                0,
                op::JUMP,
                0,
                0,
                0,
                op::PUSHSCOPE,
            ]
        );
        // 1, 2, 3, 1 (newarray 3: 1 - 3), 0 (call 0: 1 - 0 - 2), -1, -1, -2
        assert_eq!(em.max_stack, 3);
        assert_eq!(em.cur_stack, -2);
        assert_eq!(em.cur_scope, 1);
    }

    #[test]
    fn push_number_picks_the_shortest_encoding() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        em.push_number(&mut cx, NumberConstant::Int(-128), TYPE_INT);
        em.push_number(&mut cx, NumberConstant::Int(300), TYPE_INT);
        em.push_number(&mut cx, NumberConstant::Int(70000), TYPE_INT);
        // QUIRK: uint takes the int path (abcVersion(TARGET_AVM1) is true).
        em.push_number(&mut cx, NumberConstant::Uint(4_000_000_000), TYPE_UINT);
        em.push_number(&mut cx, NumberConstant::Double(2.0), TYPE_DOUBLE);
        // QUIRK: 0.0 is not pushed as an int.
        em.push_number(&mut cx, NumberConstant::Double(0.0), TYPE_DOUBLE);
        em.push_number(&mut cx, NumberConstant::Double(f64::NAN), TYPE_DOUBLE);
        em.push_number(&mut cx, NumberConstant::Double(1.5), TYPE_DOUBLE);
        let ints: Vec<i32> = em.ab.pools.int.iter().copied().collect();
        // 4e9 as an int is -294967296.
        assert_eq!(ints, [70000, -294_967_296]);
        let doubles: Vec<u64> = em.ab.pools.double.iter().copied().collect();
        assert_eq!(doubles, [0f64.to_bits(), 1.5f64.to_bits()]);
        assert_eq!(
            em.ab.code,
            [
                op::PUSHBYTE,
                0x80,
                op::PUSHSHORT,
                0xAC,
                0x02,
                op::PUSHINT,
                1,
                op::PUSHINT,
                2,
                op::PUSHBYTE,
                2,
                op::PUSHDOUBLE,
                1,
                op::PUSHNAN,
                op::PUSHDOUBLE,
                2,
            ]
        );
        assert_eq!(em.last_in, InstrKind::Push);
    }
}
