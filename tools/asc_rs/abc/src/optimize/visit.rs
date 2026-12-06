// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! The low-level ABC visitor (`Visitor.java`; `OpcodeVisitor.java` and
//! `DefaultVisitor.java` only serve the out-of-scope `Printer`).
//!
//! [`Decoder`](super::decoder::Decoder) drives a visitor through the ABC
//! sections and, per method body, through the opcodes (twice for the
//! Encoder: `opcodePass` 1 collects jump targets, 2 encodes). The only
//! implementation in asc is [`Encoder`](super::encoder::Encoder), so a trait is
//! justified only by that double pass (DESIGN.md §3); it is split in two so the
//! section and opcode halves of the Encoder live in different files
//! (`encoder.rs`, `peephole.rs`). Every method defaults to a no-op.

// Java-shaped callbacks (`startInstance` has eight parameters).
#![allow(clippy::too_many_arguments)]

/// The section callbacks of `Visitor.java`.
#[allow(unused_variables)]
pub trait AbcVisitor: OpcodeVisitor {
    // java: Visitor.java:27 methodInfo(int, int[], int, int, int[], int[], int[])
    fn method_info(
        &mut self,
        _return_type: i32,
        _param_types: &[i32],
        _native_name: i32,
        _flags: i32,
        _values: &[i32],
        _value_kinds: &[i32],
        _param_names: &[i32],
    ) {
    }
    // java: Visitor.java:29 metadataInfo(int, int, int[], int[])
    fn metadata_info(&mut self, _index: i32, _name: i32, _keys: &[i32], _values: &[i32]) {}
    // java: Visitor.java:31 startInstance(int, int, boolean, boolean, boolean, int[], int, int)
    fn start_instance(
        &mut self,
        _name: i32,
        _super_name: i32,
        _is_dynamic: bool,
        _is_final: bool,
        _is_interface: bool,
        _interfaces: &[i32],
        _iinit: i32,
        _protected_namespace: i32,
    ) {
    }
    // java: Visitor.java:33 endInstance()
    fn end_instance(&mut self) {}
    // java: Visitor.java:35 startClass(int, int)
    fn start_class(&mut self, _name: i32, _cinit: i32) {}
    // java: Visitor.java:37 endClass()
    fn end_class(&mut self) {}
    // java: Visitor.java:39 startScript(int)
    fn start_script(&mut self, _init_id: i32) {}
    // java: Visitor.java:41 endScript()
    fn end_script(&mut self) {}
    // java: Visitor.java:43 startMethodBody(int, int, int, int, int, int, long)
    fn start_method_body(
        &mut self,
        _method_info: i32,
        _max_stack: i32,
        _max_regs: i32,
        _scope_depth: i32,
        _max_scope: i32,
        _code_start: i32,
        _code_length: i64,
    ) {
    }
    // java: Visitor.java:45 endMethodBody()
    fn end_method_body(&mut self) {}
    // java: Visitor.java:47 startOpcodes(int)
    fn start_opcodes(&mut self, _method_info: i32) {}
    // java: Visitor.java:49 endOpcodes()
    fn end_opcodes(&mut self) {}
    // java: Visitor.java:51 exception(long, long, long, int, int)
    fn exception(&mut self, _start: i64, _end: i64, _target: i64, _ty: i32, _name: i32) {}
    // java: Visitor.java:53 startExceptions(int)
    fn start_exceptions(&mut self, _exception_count: i32) {}
    // java: Visitor.java:55 endExceptions()
    fn end_exceptions(&mut self) {}
    // java: Visitor.java:57 traitCount(int)
    fn trait_count(&mut self, _trait_count: i32) {}
    // java: Visitor.java:59 slotTrait(int, int, int, int, int, int, int[])
    fn slot_trait(
        &mut self,
        _kind: i32,
        _name: i32,
        _slot_id: i32,
        _ty: i32,
        _value: i32,
        _value_kind: i32,
        _metadata: &[i32],
    ) {
    }
    // java: Visitor.java:61 methodTrait(int, int, int, int, int[])
    fn method_trait(
        &mut self,
        _kind: i32,
        _name: i32,
        _disp_id: i32,
        _method_info: i32,
        _metadata: &[i32],
    ) {
    }
    // java: Visitor.java:63 classTrait(int, int, int, int, int[])
    fn class_trait(
        &mut self,
        _kind: i32,
        _name: i32,
        _slot_id: i32,
        _class_index: i32,
        _metadata: &[i32],
    ) {
    }
    // java: Visitor.java:65 functionTrait(int, int, int, int, int[])
    fn function_trait(
        &mut self,
        _kind: i32,
        _name: i32,
        _slot_id: i32,
        _method_info: i32,
        _metadata: &[i32],
    ) {
    }
}

/// The opcode callbacks of `Visitor.java` (`target` and every `OP_*`).
#[allow(unused_variables)]
pub trait OpcodeVisitor {
    // java: Visitor.java:67 target(int)
    fn target(&mut self, _pos: i32) {}
    // java: Visitor.java:69 OP_returnvoid()
    fn op_returnvoid(&mut self) {}
    // java: Visitor.java:71 OP_returnvalue()
    fn op_returnvalue(&mut self) {}
    // java: Visitor.java:73 OP_nop()
    fn op_nop(&mut self) {}
    // java: Visitor.java:75 OP_bkpt()
    fn op_bkpt(&mut self) {}
    // java: Visitor.java:77 OP_timestamp()
    fn op_timestamp(&mut self) {}
    // java: Visitor.java:79 OP_debugline(int)
    fn op_debugline(&mut self, _linenum: i32) {}
    // java: Visitor.java:81 OP_bkptline()
    fn op_bkptline(&mut self) {}
    // java: Visitor.java:83 OP_debug(int, int, int, int)
    fn op_debug(&mut self, _di_local: i32, _index: i32, _slot: i32, _linenum: i32) {}
    // java: Visitor.java:85 OP_debugfile(int)
    fn op_debugfile(&mut self, _index: i32) {}
    // java: Visitor.java:87 OP_jump(int, int)
    fn op_jump(&mut self, _jump: i32, _pos: i32) {}
    // java: Visitor.java:89 OP_pushnull()
    fn op_pushnull(&mut self) {}
    // java: Visitor.java:91 OP_pushundefined()
    fn op_pushundefined(&mut self) {}
    // java: Visitor.java:93 OP_pushstring(int)
    fn op_pushstring(&mut self, _index: i32) {}
    // java: Visitor.java:95 OP_pushnamespace(int)
    fn op_pushnamespace(&mut self, _index: i32) {}
    // java: Visitor.java:97 OP_pushint(int)
    fn op_pushint(&mut self, _index: i32) {}
    // java: Visitor.java:99 OP_pushuint(int)
    fn op_pushuint(&mut self, _index: i32) {}
    // java: Visitor.java:101 OP_pushdouble(int)
    fn op_pushdouble(&mut self, _index: i32) {}
    // java: Visitor.java:103 OP_getlocal(int)
    fn op_getlocal(&mut self, _index: i32) {}
    // java: Visitor.java:105 OP_pushtrue()
    fn op_pushtrue(&mut self) {}
    // java: Visitor.java:107 OP_pushfalse()
    fn op_pushfalse(&mut self) {}
    // java: Visitor.java:109 OP_pushnan()
    fn op_pushnan(&mut self) {}
    // java: Visitor.java:111 OP_pop()
    fn op_pop(&mut self) {}
    // java: Visitor.java:113 OP_dup()
    fn op_dup(&mut self) {}
    // java: Visitor.java:115 OP_swap()
    fn op_swap(&mut self) {}
    // java: Visitor.java:117 OP_pushdecimal(int)
    fn op_pushdecimal(&mut self, _index: i32) {}
    // java: Visitor.java:119 OP_pushdnan()
    fn op_pushdnan(&mut self) {}
    // java: Visitor.java:121 OP_convert_s()
    fn op_convert_s(&mut self) {}
    // java: Visitor.java:123 OP_esc_xelem()
    fn op_esc_xelem(&mut self) {}
    // java: Visitor.java:125 OP_esc_xattr()
    fn op_esc_xattr(&mut self) {}
    // java: Visitor.java:127 OP_checkfilter()
    fn op_checkfilter(&mut self) {}
    // java: Visitor.java:129 OP_convert_d()
    fn op_convert_d(&mut self) {}
    // java: Visitor.java:131 OP_convert_b()
    fn op_convert_b(&mut self) {}
    // java: Visitor.java:133 OP_convert_o()
    fn op_convert_o(&mut self) {}
    // java: Visitor.java:135 OP_convert_m()
    fn op_convert_m(&mut self) {}
    // java: Visitor.java:137 OP_convert_m_p(int)
    fn op_convert_m_p(&mut self, _param: i32) {}
    // java: Visitor.java:139 OP_negate_p(int)
    fn op_negate_p(&mut self, _param: i32) {}
    // java: Visitor.java:141 OP_negate()
    fn op_negate(&mut self) {}
    // java: Visitor.java:143 OP_negate_i()
    fn op_negate_i(&mut self) {}
    // java: Visitor.java:145 OP_increment_p(int)
    fn op_increment_p(&mut self, _param: i32) {}
    // java: Visitor.java:147 OP_increment()
    fn op_increment(&mut self) {}
    // java: Visitor.java:149 OP_increment_i()
    fn op_increment_i(&mut self) {}
    // java: Visitor.java:151 OP_inclocal(int)
    fn op_inclocal(&mut self, _index: i32) {}
    // java: Visitor.java:153 OP_inclocal_p(int, int)
    fn op_inclocal_p(&mut self, _param: i32, _index: i32) {}
    // java: Visitor.java:155 OP_kill(int)
    fn op_kill(&mut self, _index: i32) {}
    // java: Visitor.java:157 OP_inclocal_i(int)
    fn op_inclocal_i(&mut self, _index: i32) {}
    // java: Visitor.java:159 OP_decrement()
    fn op_decrement(&mut self) {}
    // java: Visitor.java:161 OP_decrement_p(int)
    fn op_decrement_p(&mut self, _param: i32) {}
    // java: Visitor.java:163 OP_decrement_i()
    fn op_decrement_i(&mut self) {}
    // java: Visitor.java:165 OP_declocal(int)
    fn op_declocal(&mut self, _index: i32) {}
    // java: Visitor.java:167 OP_declocal_p(int, int)
    fn op_declocal_p(&mut self, _param: i32, _index: i32) {}
    // java: Visitor.java:169 OP_declocal_i(int)
    fn op_declocal_i(&mut self, _index: i32) {}
    // java: Visitor.java:171 OP_typeof()
    fn op_typeof(&mut self) {}
    // java: Visitor.java:173 OP_not()
    fn op_not(&mut self) {}
    // java: Visitor.java:175 OP_bitnot()
    fn op_bitnot(&mut self) {}
    // java: Visitor.java:177 OP_setlocal(int)
    fn op_setlocal(&mut self, _index: i32) {}
    // java: Visitor.java:179 OP_add()
    fn op_add(&mut self) {}
    // java: Visitor.java:181 OP_add_i()
    fn op_add_i(&mut self) {}
    // java: Visitor.java:183 OP_subtract()
    fn op_subtract(&mut self) {}
    // java: Visitor.java:185 OP_subtract_i()
    fn op_subtract_i(&mut self) {}
    // java: Visitor.java:187 OP_multiply()
    fn op_multiply(&mut self) {}
    // java: Visitor.java:189 OP_multiply_i()
    fn op_multiply_i(&mut self) {}
    // java: Visitor.java:191 OP_divide()
    fn op_divide(&mut self) {}
    // java: Visitor.java:193 OP_modulo()
    fn op_modulo(&mut self) {}
    // java: Visitor.java:195 OP_add_p(int)
    fn op_add_p(&mut self, _param: i32) {}
    // java: Visitor.java:197 OP_subtract_p(int)
    fn op_subtract_p(&mut self, _param: i32) {}
    // java: Visitor.java:199 OP_multiply_p(int)
    fn op_multiply_p(&mut self, _param: i32) {}
    // java: Visitor.java:201 OP_divide_p(int)
    fn op_divide_p(&mut self, _param: i32) {}
    // java: Visitor.java:203 OP_modulo_p(int)
    fn op_modulo_p(&mut self, _param: i32) {}
    // java: Visitor.java:205 OP_lshift()
    fn op_lshift(&mut self) {}
    // java: Visitor.java:207 OP_rshift()
    fn op_rshift(&mut self) {}
    // java: Visitor.java:209 OP_urshift()
    fn op_urshift(&mut self) {}
    // java: Visitor.java:211 OP_bitand()
    fn op_bitand(&mut self) {}
    // java: Visitor.java:213 OP_bitor()
    fn op_bitor(&mut self) {}
    // java: Visitor.java:215 OP_bitxor()
    fn op_bitxor(&mut self) {}
    // java: Visitor.java:217 OP_equals()
    fn op_equals(&mut self) {}
    // java: Visitor.java:219 OP_strictequals()
    fn op_strictequals(&mut self) {}
    // java: Visitor.java:221 OP_lookupswitch(int, int[], int, int)
    fn op_lookupswitch(
        &mut self,
        _default_pos: i32,
        _case_pos: &[i32],
        _this_pos: i32,
        _case_table_pos: i32,
    ) {
    }
    // java: Visitor.java:223 OP_iftrue(int, int)
    fn op_iftrue(&mut self, _offset: i32, _next_pos: i32) {}
    // java: Visitor.java:225 OP_iffalse(int, int)
    fn op_iffalse(&mut self, _offset: i32, _next_pos: i32) {}
    // java: Visitor.java:227 OP_ifeq(int, int)
    fn op_ifeq(&mut self, _offset: i32, _next_pos: i32) {}
    // java: Visitor.java:229 OP_ifne(int, int)
    fn op_ifne(&mut self, _offset: i32, _next_pos: i32) {}
    // java: Visitor.java:231 OP_ifstricteq(int, int)
    fn op_ifstricteq(&mut self, _offset: i32, _next_pos: i32) {}
    // java: Visitor.java:233 OP_ifstrictne(int, int)
    fn op_ifstrictne(&mut self, _offset: i32, _next_pos: i32) {}
    // java: Visitor.java:235 OP_iflt(int, int)
    fn op_iflt(&mut self, _offset: i32, _next_pos: i32) {}
    // java: Visitor.java:237 OP_ifle(int, int)
    fn op_ifle(&mut self, _offset: i32, _next_pos: i32) {}
    // java: Visitor.java:239 OP_ifgt(int, int)
    fn op_ifgt(&mut self, _offset: i32, _next_pos: i32) {}
    // java: Visitor.java:241 OP_ifge(int, int)
    fn op_ifge(&mut self, _offset: i32, _next_pos: i32) {}
    // java: Visitor.java:243 OP_lessthan()
    fn op_lessthan(&mut self) {}
    // java: Visitor.java:245 OP_lessequals()
    fn op_lessequals(&mut self) {}
    // java: Visitor.java:247 OP_greaterthan()
    fn op_greaterthan(&mut self) {}
    // java: Visitor.java:249 OP_greaterequals()
    fn op_greaterequals(&mut self) {}
    // java: Visitor.java:251 OP_newobject(int)
    fn op_newobject(&mut self, _size: i32) {}
    // java: Visitor.java:253 OP_newarray(int)
    fn op_newarray(&mut self, _size: i32) {}
    // java: Visitor.java:255 OP_getproperty(int)
    fn op_getproperty(&mut self, _index: i32) {}
    // java: Visitor.java:257 OP_setproperty(int)
    fn op_setproperty(&mut self, _index: i32) {}
    // java: Visitor.java:259 OP_initproperty(int)
    fn op_initproperty(&mut self, _index: i32) {}
    // java: Visitor.java:261 OP_getdescendants(int)
    fn op_getdescendants(&mut self, _index: i32) {}
    // java: Visitor.java:263 OP_findpropstrict(int)
    fn op_findpropstrict(&mut self, _index: i32) {}
    // java: Visitor.java:265 OP_findproperty(int)
    fn op_findproperty(&mut self, _index: i32) {}
    // java: Visitor.java:267 OP_finddef(int)
    fn op_finddef(&mut self, _index: i32) {}
    // java: Visitor.java:269 OP_nextname()
    fn op_nextname(&mut self) {}
    // java: Visitor.java:271 OP_nextvalue()
    fn op_nextvalue(&mut self) {}
    // java: Visitor.java:273 OP_hasnext()
    fn op_hasnext(&mut self) {}
    // java: Visitor.java:275 OP_hasnext2(int, int)
    fn op_hasnext2(&mut self, _object_register: i32, _index_register: i32) {}
    // java: Visitor.java:277 OP_getlex(int)
    fn op_getlex(&mut self, _index: i32) {}
    // java: Visitor.java:279 OP_deleteproperty(int)
    fn op_deleteproperty(&mut self, _index: i32) {}
    // java: Visitor.java:281 OP_setslot(int)
    fn op_setslot(&mut self, _index: i32) {}
    // java: Visitor.java:283 OP_getslot(int)
    fn op_getslot(&mut self, _index: i32) {}
    // java: Visitor.java:285 OP_setglobalslot(int)
    fn op_setglobalslot(&mut self, _index: i32) {}
    // java: Visitor.java:287 OP_getglobalslot(int)
    fn op_getglobalslot(&mut self, _index: i32) {}
    // java: Visitor.java:289 OP_call(int)
    fn op_call(&mut self, _size: i32) {}
    // java: Visitor.java:291 OP_construct(int)
    fn op_construct(&mut self, _size: i32) {}
    // java: Visitor.java:293 OP_applytype(int)
    fn op_applytype(&mut self, _size: i32) {}
    // java: Visitor.java:295 OP_newfunction(int)
    fn op_newfunction(&mut self, _id: i32) {}
    // java: Visitor.java:297 OP_newclass(int)
    fn op_newclass(&mut self, _id: i32) {}
    // java: Visitor.java:299 OP_callstatic(int, int)
    fn op_callstatic(&mut self, _id: i32, _argc: i32) {}
    // java: Visitor.java:301 OP_callmethod(int, int)
    fn op_callmethod(&mut self, _id: i32, _argc: i32) {}
    // java: Visitor.java:303 OP_callproperty(int, int)
    fn op_callproperty(&mut self, _index: i32, _argc: i32) {}
    // java: Visitor.java:305 OP_callproplex(int, int)
    fn op_callproplex(&mut self, _index: i32, _argc: i32) {}
    // java: Visitor.java:307 OP_constructprop(int, int)
    fn op_constructprop(&mut self, _index: i32, _argc: i32) {}
    // java: Visitor.java:309 OP_callsuper(int, int)
    fn op_callsuper(&mut self, _index: i32, _argc: i32) {}
    // java: Visitor.java:311 OP_getsuper(int)
    fn op_getsuper(&mut self, _index: i32) {}
    // java: Visitor.java:313 OP_setsuper(int)
    fn op_setsuper(&mut self, _index: i32) {}
    // java: Visitor.java:315 OP_constructsuper(int)
    fn op_constructsuper(&mut self, _argc: i32) {}
    // java: Visitor.java:317 OP_pushshort(int)
    fn op_pushshort(&mut self, _n: i32) {}
    // java: Visitor.java:319 OP_astype(int)
    fn op_astype(&mut self, _index: i32) {}
    // java: Visitor.java:321 OP_astypelate()
    fn op_astypelate(&mut self) {}
    // java: Visitor.java:323 OP_coerce(int)
    fn op_coerce(&mut self, _index: i32) {}
    // java: Visitor.java:325 OP_coerce_b()
    fn op_coerce_b(&mut self) {}
    // java: Visitor.java:327 OP_coerce_o()
    fn op_coerce_o(&mut self) {}
    // java: Visitor.java:329 OP_coerce_a()
    fn op_coerce_a(&mut self) {}
    // java: Visitor.java:331 OP_coerce_i()
    fn op_coerce_i(&mut self) {}
    // java: Visitor.java:333 OP_coerce_u()
    fn op_coerce_u(&mut self) {}
    // java: Visitor.java:335 OP_coerce_d()
    fn op_coerce_d(&mut self) {}
    // java: Visitor.java:337 OP_coerce_s()
    fn op_coerce_s(&mut self) {}
    // java: Visitor.java:339 OP_istype(int)
    fn op_istype(&mut self, _index: i32) {}
    // java: Visitor.java:341 OP_istypelate()
    fn op_istypelate(&mut self) {}
    // java: Visitor.java:343 OP_pushbyte(int)
    fn op_pushbyte(&mut self, _n: i32) {}
    // java: Visitor.java:345 OP_getscopeobject(int)
    fn op_getscopeobject(&mut self, _index: i32) {}
    // java: Visitor.java:347 OP_pushscope()
    fn op_pushscope(&mut self) {}
    // java: Visitor.java:349 OP_popscope()
    fn op_popscope(&mut self) {}
    // java: Visitor.java:351 OP_convert_i()
    fn op_convert_i(&mut self) {}
    // java: Visitor.java:353 OP_convert_u()
    fn op_convert_u(&mut self) {}
    // java: Visitor.java:355 OP_throw()
    fn op_throw(&mut self) {}
    // java: Visitor.java:357 OP_instanceof()
    fn op_instanceof(&mut self) {}
    // java: Visitor.java:359 OP_in()
    fn op_in(&mut self) {}
    // java: Visitor.java:361 OP_dxns(int)
    fn op_dxns(&mut self, _index: i32) {}
    // java: Visitor.java:363 OP_dxnslate()
    fn op_dxnslate(&mut self) {}
    // java: Visitor.java:365 OP_ifnlt(int, int)
    fn op_ifnlt(&mut self, _offset: i32, _next_pos: i32) {}
    // java: Visitor.java:367 OP_ifnle(int, int)
    fn op_ifnle(&mut self, _offset: i32, _next_pos: i32) {}
    // java: Visitor.java:369 OP_ifngt(int, int)
    fn op_ifngt(&mut self, _offset: i32, _next_pos: i32) {}
    // java: Visitor.java:371 OP_ifnge(int, int)
    fn op_ifnge(&mut self, _offset: i32, _next_pos: i32) {}
    // java: Visitor.java:373 OP_pushwith()
    fn op_pushwith(&mut self) {}
    // java: Visitor.java:375 OP_newactivation()
    fn op_newactivation(&mut self) {}
    // java: Visitor.java:377 OP_newcatch(int)
    fn op_newcatch(&mut self, _index: i32) {}
    // java: Visitor.java:379 OP_deldescendants()
    fn op_deldescendants(&mut self) {}
    // java: Visitor.java:381 OP_getglobalscope()
    fn op_getglobalscope(&mut self) {}
    // java: Visitor.java:383 OP_getlocal0()
    fn op_getlocal0(&mut self) {}
    // java: Visitor.java:385 OP_getlocal1()
    fn op_getlocal1(&mut self) {}
    // java: Visitor.java:387 OP_getlocal2()
    fn op_getlocal2(&mut self) {}
    // java: Visitor.java:389 OP_getlocal3()
    fn op_getlocal3(&mut self) {}
    // java: Visitor.java:391 OP_setlocal0()
    fn op_setlocal0(&mut self) {}
    // java: Visitor.java:393 OP_setlocal1()
    fn op_setlocal1(&mut self) {}
    // java: Visitor.java:395 OP_setlocal2()
    fn op_setlocal2(&mut self) {}
    // java: Visitor.java:397 OP_setlocal3()
    fn op_setlocal3(&mut self) {}
    // java: Visitor.java:399 OP_label()
    fn op_label(&mut self) {}
    // java: Visitor.java:401 OP_pushconstant(int)
    fn op_pushconstant(&mut self, _id: i32) {}
    // java: Visitor.java:403 OP_callsupervoid(int, int)
    fn op_callsupervoid(&mut self, _index: i32, _argc: i32) {}
    // java: Visitor.java:405 OP_callpropvoid(int, int)
    fn op_callpropvoid(&mut self, _index: i32, _argc: i32) {}
    // java: Visitor.java:407 OP_li8()
    fn op_li8(&mut self) {}
    // java: Visitor.java:409 OP_li16()
    fn op_li16(&mut self) {}
    // java: Visitor.java:411 OP_li32()
    fn op_li32(&mut self) {}
    // java: Visitor.java:413 OP_lf32()
    fn op_lf32(&mut self) {}
    // java: Visitor.java:415 OP_lf64()
    fn op_lf64(&mut self) {}
    // java: Visitor.java:417 OP_si8()
    fn op_si8(&mut self) {}
    // java: Visitor.java:419 OP_si16()
    fn op_si16(&mut self) {}
    // java: Visitor.java:421 OP_si32()
    fn op_si32(&mut self) {}
    // java: Visitor.java:423 OP_sf32()
    fn op_sf32(&mut self) {}
    // java: Visitor.java:425 OP_sf64()
    fn op_sf64(&mut self) {}
    // java: Visitor.java:427 OP_sxi1()
    fn op_sxi1(&mut self) {}
    // java: Visitor.java:429 OP_sxi8()
    fn op_sxi8(&mut self) {}
    // java: Visitor.java:431 OP_sxi16()
    fn op_sxi16(&mut self) {}
}
