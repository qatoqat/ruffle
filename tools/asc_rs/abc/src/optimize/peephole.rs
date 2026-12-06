// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of Encoder.java (the opcode callbacks and the peephole window)
//!
//! Owner: WP A2 (signatures: WP0d). Every `OP_*` callback re-encodes one
//! opcode with output pool indices and, with `peepHole`, rewrites the last
//! few opcodes through the window (`opat`, `setOpcodeAt`, `rewind`).
//!
//! ORDERING: the pool indices are assigned by the first reference in these
//! callbacks (`IndexHistory.getIndex`); do not reorder the calls.

use super::encoder::Encoder;
use super::visit::OpcodeVisitor;

impl Encoder {
    // java: Encoder.java:802 clearWindow()
    pub fn clear_window(&mut self) {
        crate::unported_panic!("Encoder.java:802 clearWindow()")
    }
    // java: Encoder.java:809 beginop(int)
    pub fn beginop(&mut self, opcode: i32) {
        let _ = opcode;
        crate::unported_panic!("Encoder.java:809 beginop(int)")
    }
    // java: Encoder.java:818 opat(int)
    pub fn opat(&mut self, i: i32) -> i32 {
        let _ = i;
        crate::unported_panic!("Encoder.java:818 opat(int)")
    }
    // java: Encoder.java:832 setOpcodeAt(int, int)
    pub fn set_opcode_at(&mut self, i: i32, opcode: i32) {
        let _ = (i, opcode);
        crate::unported_panic!("Encoder.java:832 setOpcodeAt(int, int)")
    }
    // java: Encoder.java:844 readByteAt(int)
    pub fn read_byte_at(&mut self, i: i32) -> i32 {
        let _ = i;
        crate::unported_panic!("Encoder.java:844 readByteAt(int)")
    }
    // java: Encoder.java:854 readIntAt(int)
    pub fn read_int_at(&mut self, i: i32) -> i32 {
        let _ = i;
        crate::unported_panic!("Encoder.java:854 readIntAt(int)")
    }
    // java: Encoder.java:864 rewind(int)
    pub fn rewind(&mut self, i: i32) {
        let _ = i;
        crate::unported_panic!("Encoder.java:864 rewind(int)")
    }
}

impl OpcodeVisitor for Encoder {
    // java: Encoder.java:874 target(int)
    fn target(&mut self, old_pos: i32) {
        let _ = old_pos;
        crate::unported_panic!("Encoder.java:874 target(int)")
    }
    // java: Encoder.java:883 OP_returnvoid()
    fn op_returnvoid(&mut self) {
        crate::unported_panic!("Encoder.java:883 OP_returnvoid()")
    }
    // java: Encoder.java:898 OP_returnvalue()
    fn op_returnvalue(&mut self) {
        crate::unported_panic!("Encoder.java:898 OP_returnvalue()")
    }
    // java: Encoder.java:941 OP_nop()
    fn op_nop(&mut self) {
        crate::unported_panic!("Encoder.java:941 OP_nop()")
    }
    // java: Encoder.java:949 OP_bkpt()
    fn op_bkpt(&mut self) {
        crate::unported_panic!("Encoder.java:949 OP_bkpt()")
    }
    // java: Encoder.java:957 OP_timestamp()
    fn op_timestamp(&mut self) {
        crate::unported_panic!("Encoder.java:957 OP_timestamp()")
    }
    // java: Encoder.java:965 OP_debugline(int)
    fn op_debugline(&mut self, linenum: i32) {
        let _ = linenum;
        crate::unported_panic!("Encoder.java:965 OP_debugline(int)")
    }
    // java: Encoder.java:977 OP_bkptline()
    fn op_bkptline(&mut self) {
        crate::unported_panic!("Encoder.java:977 OP_bkptline()")
    }
    // java: Encoder.java:985 OP_debug(int, int, int, int)
    fn op_debug(&mut self, di_local: i32, index: i32, slot: i32, linenum: i32) {
        let _ = (di_local, index, slot, linenum);
        crate::unported_panic!("Encoder.java:985 OP_debug(int, int, int, int)")
    }
    // java: Encoder.java:1002 OP_debugfile(int)
    fn op_debugfile(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:1002 OP_debugfile(int)")
    }
    // java: Encoder.java:1014 OP_jump(int, int)
    fn op_jump(&mut self, offset: i32, pos: i32) {
        let _ = (offset, pos);
        crate::unported_panic!("Encoder.java:1014 OP_jump(int, int)")
    }
    // java: Encoder.java:1036 OP_pushnull()
    fn op_pushnull(&mut self) {
        crate::unported_panic!("Encoder.java:1036 OP_pushnull()")
    }
    // java: Encoder.java:1044 OP_pushundefined()
    fn op_pushundefined(&mut self) {
        crate::unported_panic!("Encoder.java:1044 OP_pushundefined()")
    }
    // java: Encoder.java:1052 OP_pushstring(int)
    fn op_pushstring(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:1052 OP_pushstring(int)")
    }
    // java: Encoder.java:1061 OP_pushnamespace(int)
    fn op_pushnamespace(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:1061 OP_pushnamespace(int)")
    }
    // java: Encoder.java:1070 OP_pushint(int)
    fn op_pushint(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:1070 OP_pushint(int)")
    }
    // java: Encoder.java:1079 OP_pushuint(int)
    fn op_pushuint(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:1079 OP_pushuint(int)")
    }
    // java: Encoder.java:1088 OP_pushdouble(int)
    fn op_pushdouble(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:1088 OP_pushdouble(int)")
    }
    // java: Encoder.java:1097 OP_pushdecimal(int)
    fn op_pushdecimal(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:1097 OP_pushdecimal(int)")
    }
    // java: Encoder.java:1106 OP_getlocal(int)
    fn op_getlocal(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:1106 OP_getlocal(int)")
    }
    // java: Encoder.java:1115 OP_pushtrue()
    fn op_pushtrue(&mut self) {
        crate::unported_panic!("Encoder.java:1115 OP_pushtrue()")
    }
    // java: Encoder.java:1123 OP_pushfalse()
    fn op_pushfalse(&mut self) {
        crate::unported_panic!("Encoder.java:1123 OP_pushfalse()")
    }
    // java: Encoder.java:1131 OP_pushnan()
    fn op_pushnan(&mut self) {
        crate::unported_panic!("Encoder.java:1131 OP_pushnan()")
    }
    // java: Encoder.java:1139 OP_pushdnan()
    fn op_pushdnan(&mut self) {
        crate::unported_panic!("Encoder.java:1139 OP_pushdnan()")
    }
    // java: Encoder.java:1147 OP_pop()
    fn op_pop(&mut self) {
        crate::unported_panic!("Encoder.java:1147 OP_pop()")
    }
    // java: Encoder.java:1165 OP_dup()
    fn op_dup(&mut self) {
        crate::unported_panic!("Encoder.java:1165 OP_dup()")
    }
    // java: Encoder.java:1173 OP_swap()
    fn op_swap(&mut self) {
        crate::unported_panic!("Encoder.java:1173 OP_swap()")
    }
    // java: Encoder.java:1181 OP_convert_s()
    fn op_convert_s(&mut self) {
        crate::unported_panic!("Encoder.java:1181 OP_convert_s()")
    }
    // java: Encoder.java:1208 OP_esc_xelem()
    fn op_esc_xelem(&mut self) {
        crate::unported_panic!("Encoder.java:1208 OP_esc_xelem()")
    }
    // java: Encoder.java:1216 OP_esc_xattr()
    fn op_esc_xattr(&mut self) {
        crate::unported_panic!("Encoder.java:1216 OP_esc_xattr()")
    }
    // java: Encoder.java:1224 OP_checkfilter()
    fn op_checkfilter(&mut self) {
        crate::unported_panic!("Encoder.java:1224 OP_checkfilter()")
    }
    // java: Encoder.java:1232 OP_convert_d()
    fn op_convert_d(&mut self) {
        crate::unported_panic!("Encoder.java:1232 OP_convert_d()")
    }
    // java: Encoder.java:1240 OP_convert_m()
    fn op_convert_m(&mut self) {
        crate::unported_panic!("Encoder.java:1240 OP_convert_m()")
    }
    // java: Encoder.java:1248 OP_convert_m_p(int)
    fn op_convert_m_p(&mut self, param: i32) {
        let _ = param;
        crate::unported_panic!("Encoder.java:1248 OP_convert_m_p(int)")
    }
    // java: Encoder.java:1258 OP_convert_b()
    fn op_convert_b(&mut self) {
        crate::unported_panic!("Encoder.java:1258 OP_convert_b()")
    }
    // java: Encoder.java:1287 OP_convert_o()
    fn op_convert_o(&mut self) {
        crate::unported_panic!("Encoder.java:1287 OP_convert_o()")
    }
    // java: Encoder.java:1295 OP_negate()
    fn op_negate(&mut self) {
        crate::unported_panic!("Encoder.java:1295 OP_negate()")
    }
    // java: Encoder.java:1303 OP_negate_p(int)
    fn op_negate_p(&mut self, param: i32) {
        let _ = param;
        crate::unported_panic!("Encoder.java:1303 OP_negate_p(int)")
    }
    // java: Encoder.java:1312 OP_negate_i()
    fn op_negate_i(&mut self) {
        crate::unported_panic!("Encoder.java:1312 OP_negate_i()")
    }
    // java: Encoder.java:1320 OP_increment()
    fn op_increment(&mut self) {
        crate::unported_panic!("Encoder.java:1320 OP_increment()")
    }
    // java: Encoder.java:1328 OP_increment_p(int)
    fn op_increment_p(&mut self, param: i32) {
        let _ = param;
        crate::unported_panic!("Encoder.java:1328 OP_increment_p(int)")
    }
    // java: Encoder.java:1337 OP_increment_i()
    fn op_increment_i(&mut self) {
        crate::unported_panic!("Encoder.java:1337 OP_increment_i()")
    }
    // java: Encoder.java:1345 OP_inclocal(int)
    fn op_inclocal(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:1345 OP_inclocal(int)")
    }
    // java: Encoder.java:1354 OP_inclocal_p(int, int)
    fn op_inclocal_p(&mut self, param: i32, index: i32) {
        let _ = (param, index);
        crate::unported_panic!("Encoder.java:1354 OP_inclocal_p(int, int)")
    }
    // java: Encoder.java:1364 OP_kill(int)
    fn op_kill(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:1364 OP_kill(int)")
    }
    // java: Encoder.java:1381 OP_inclocal_i(int)
    fn op_inclocal_i(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:1381 OP_inclocal_i(int)")
    }
    // java: Encoder.java:1390 OP_decrement()
    fn op_decrement(&mut self) {
        crate::unported_panic!("Encoder.java:1390 OP_decrement()")
    }
    // java: Encoder.java:1398 OP_decrement_p(int)
    fn op_decrement_p(&mut self, param: i32) {
        let _ = param;
        crate::unported_panic!("Encoder.java:1398 OP_decrement_p(int)")
    }
    // java: Encoder.java:1407 OP_decrement_i()
    fn op_decrement_i(&mut self) {
        crate::unported_panic!("Encoder.java:1407 OP_decrement_i()")
    }
    // java: Encoder.java:1415 OP_declocal(int)
    fn op_declocal(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:1415 OP_declocal(int)")
    }
    // java: Encoder.java:1424 OP_declocal_p(int, int)
    fn op_declocal_p(&mut self, param: i32, index: i32) {
        let _ = (param, index);
        crate::unported_panic!("Encoder.java:1424 OP_declocal_p(int, int)")
    }
    // java: Encoder.java:1434 OP_declocal_i(int)
    fn op_declocal_i(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:1434 OP_declocal_i(int)")
    }
    // java: Encoder.java:1443 OP_typeof()
    fn op_typeof(&mut self) {
        crate::unported_panic!("Encoder.java:1443 OP_typeof()")
    }
    // java: Encoder.java:1451 OP_not()
    fn op_not(&mut self) {
        crate::unported_panic!("Encoder.java:1451 OP_not()")
    }
    // java: Encoder.java:1459 OP_bitnot()
    fn op_bitnot(&mut self) {
        crate::unported_panic!("Encoder.java:1459 OP_bitnot()")
    }
    // java: Encoder.java:1467 OP_setlocal(int)
    fn op_setlocal(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:1467 OP_setlocal(int)")
    }
    // java: Encoder.java:1492 OP_add()
    fn op_add(&mut self) {
        crate::unported_panic!("Encoder.java:1492 OP_add()")
    }
    // java: Encoder.java:1502 OP_add_p(int)
    fn op_add_p(&mut self, param: i32) {
        let _ = param;
        crate::unported_panic!("Encoder.java:1502 OP_add_p(int)")
    }
    // java: Encoder.java:1513 OP_add_i()
    fn op_add_i(&mut self) {
        crate::unported_panic!("Encoder.java:1513 OP_add_i()")
    }
    // java: Encoder.java:1521 OP_subtract()
    fn op_subtract(&mut self) {
        crate::unported_panic!("Encoder.java:1521 OP_subtract()")
    }
    // java: Encoder.java:1535 OP_subtract_p(int)
    fn op_subtract_p(&mut self, param: i32) {
        let _ = param;
        crate::unported_panic!("Encoder.java:1535 OP_subtract_p(int)")
    }
    // java: Encoder.java:1550 OP_subtract_i()
    fn op_subtract_i(&mut self) {
        crate::unported_panic!("Encoder.java:1550 OP_subtract_i()")
    }
    // java: Encoder.java:1564 OP_multiply()
    fn op_multiply(&mut self) {
        crate::unported_panic!("Encoder.java:1564 OP_multiply()")
    }
    // java: Encoder.java:1572 OP_multiply_p(int)
    fn op_multiply_p(&mut self, param: i32) {
        let _ = param;
        crate::unported_panic!("Encoder.java:1572 OP_multiply_p(int)")
    }
    // java: Encoder.java:1581 OP_multiply_i()
    fn op_multiply_i(&mut self) {
        crate::unported_panic!("Encoder.java:1581 OP_multiply_i()")
    }
    // java: Encoder.java:1589 OP_divide()
    fn op_divide(&mut self) {
        crate::unported_panic!("Encoder.java:1589 OP_divide()")
    }
    // java: Encoder.java:1597 OP_divide_p(int)
    fn op_divide_p(&mut self, param: i32) {
        let _ = param;
        crate::unported_panic!("Encoder.java:1597 OP_divide_p(int)")
    }
    // java: Encoder.java:1606 OP_modulo()
    fn op_modulo(&mut self) {
        crate::unported_panic!("Encoder.java:1606 OP_modulo()")
    }
    // java: Encoder.java:1614 OP_modulo_p(int)
    fn op_modulo_p(&mut self, param: i32) {
        let _ = param;
        crate::unported_panic!("Encoder.java:1614 OP_modulo_p(int)")
    }
    // java: Encoder.java:1623 OP_lshift()
    fn op_lshift(&mut self) {
        crate::unported_panic!("Encoder.java:1623 OP_lshift()")
    }
    // java: Encoder.java:1631 OP_rshift()
    fn op_rshift(&mut self) {
        crate::unported_panic!("Encoder.java:1631 OP_rshift()")
    }
    // java: Encoder.java:1639 OP_urshift()
    fn op_urshift(&mut self) {
        crate::unported_panic!("Encoder.java:1639 OP_urshift()")
    }
    // java: Encoder.java:1647 OP_bitand()
    fn op_bitand(&mut self) {
        crate::unported_panic!("Encoder.java:1647 OP_bitand()")
    }
    // java: Encoder.java:1655 OP_bitor()
    fn op_bitor(&mut self) {
        crate::unported_panic!("Encoder.java:1655 OP_bitor()")
    }
    // java: Encoder.java:1663 OP_bitxor()
    fn op_bitxor(&mut self) {
        crate::unported_panic!("Encoder.java:1663 OP_bitxor()")
    }
    // java: Encoder.java:1671 OP_equals()
    fn op_equals(&mut self) {
        crate::unported_panic!("Encoder.java:1671 OP_equals()")
    }
    // java: Encoder.java:1679 OP_strictequals()
    fn op_strictequals(&mut self) {
        crate::unported_panic!("Encoder.java:1679 OP_strictequals()")
    }
    // java: Encoder.java:1687 OP_lookupswitch(int, int[], int, int)
    fn op_lookupswitch(
        &mut self,
        default_pos: i32,
        case_pos: &[i32],
        old_pos: i32,
        old_table_pos: i32,
    ) {
        let _ = (default_pos, case_pos, old_pos, old_table_pos);
        crate::unported_panic!("Encoder.java:1687 OP_lookupswitch(int, int[], int, int)")
    }
    // java: Encoder.java:1712 OP_iftrue(int, int)
    fn op_iftrue(&mut self, offset: i32, pos: i32) {
        let _ = (offset, pos);
        crate::unported_panic!("Encoder.java:1712 OP_iftrue(int, int)")
    }
    // java: Encoder.java:1736 OP_iffalse(int, int)
    fn op_iffalse(&mut self, offset: i32, pos: i32) {
        let _ = (offset, pos);
        crate::unported_panic!("Encoder.java:1736 OP_iffalse(int, int)")
    }
    // java: Encoder.java:1783 OP_ifeq(int, int)
    fn op_ifeq(&mut self, offset: i32, pos: i32) {
        let _ = (offset, pos);
        crate::unported_panic!("Encoder.java:1783 OP_ifeq(int, int)")
    }
    // java: Encoder.java:1797 OP_ifne(int, int)
    fn op_ifne(&mut self, offset: i32, pos: i32) {
        let _ = (offset, pos);
        crate::unported_panic!("Encoder.java:1797 OP_ifne(int, int)")
    }
    // java: Encoder.java:1811 OP_ifstricteq(int, int)
    fn op_ifstricteq(&mut self, offset: i32, pos: i32) {
        let _ = (offset, pos);
        crate::unported_panic!("Encoder.java:1811 OP_ifstricteq(int, int)")
    }
    // java: Encoder.java:1825 OP_ifstrictne(int, int)
    fn op_ifstrictne(&mut self, offset: i32, pos: i32) {
        let _ = (offset, pos);
        crate::unported_panic!("Encoder.java:1825 OP_ifstrictne(int, int)")
    }
    // java: Encoder.java:1839 OP_iflt(int, int)
    fn op_iflt(&mut self, offset: i32, pos: i32) {
        let _ = (offset, pos);
        crate::unported_panic!("Encoder.java:1839 OP_iflt(int, int)")
    }
    // java: Encoder.java:1853 OP_ifle(int, int)
    fn op_ifle(&mut self, offset: i32, pos: i32) {
        let _ = (offset, pos);
        crate::unported_panic!("Encoder.java:1853 OP_ifle(int, int)")
    }
    // java: Encoder.java:1867 OP_ifgt(int, int)
    fn op_ifgt(&mut self, offset: i32, pos: i32) {
        let _ = (offset, pos);
        crate::unported_panic!("Encoder.java:1867 OP_ifgt(int, int)")
    }
    // java: Encoder.java:1881 OP_ifge(int, int)
    fn op_ifge(&mut self, offset: i32, pos: i32) {
        let _ = (offset, pos);
        crate::unported_panic!("Encoder.java:1881 OP_ifge(int, int)")
    }
    // java: Encoder.java:1895 OP_lessthan()
    fn op_lessthan(&mut self) {
        crate::unported_panic!("Encoder.java:1895 OP_lessthan()")
    }
    // java: Encoder.java:1903 OP_lessequals()
    fn op_lessequals(&mut self) {
        crate::unported_panic!("Encoder.java:1903 OP_lessequals()")
    }
    // java: Encoder.java:1911 OP_greaterthan()
    fn op_greaterthan(&mut self) {
        crate::unported_panic!("Encoder.java:1911 OP_greaterthan()")
    }
    // java: Encoder.java:1919 OP_greaterequals()
    fn op_greaterequals(&mut self) {
        crate::unported_panic!("Encoder.java:1919 OP_greaterequals()")
    }
    // java: Encoder.java:1927 OP_newobject(int)
    fn op_newobject(&mut self, size: i32) {
        let _ = size;
        crate::unported_panic!("Encoder.java:1927 OP_newobject(int)")
    }
    // java: Encoder.java:1939 OP_newarray(int)
    fn op_newarray(&mut self, size: i32) {
        let _ = size;
        crate::unported_panic!("Encoder.java:1939 OP_newarray(int)")
    }
    // java: Encoder.java:1948 OP_getproperty(int)
    fn op_getproperty(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:1948 OP_getproperty(int)")
    }
    // java: Encoder.java:1964 OP_setproperty(int)
    fn op_setproperty(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:1964 OP_setproperty(int)")
    }
    // java: Encoder.java:1976 OP_initproperty(int)
    fn op_initproperty(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:1976 OP_initproperty(int)")
    }
    // java: Encoder.java:1988 OP_getdescendants(int)
    fn op_getdescendants(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:1988 OP_getdescendants(int)")
    }
    // java: Encoder.java:1997 OP_findpropstrict(int)
    fn op_findpropstrict(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:1997 OP_findpropstrict(int)")
    }
    // java: Encoder.java:2006 OP_findproperty(int)
    fn op_findproperty(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:2006 OP_findproperty(int)")
    }
    // java: Encoder.java:2015 OP_finddef(int)
    fn op_finddef(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:2015 OP_finddef(int)")
    }
    // java: Encoder.java:2024 OP_getlex(int)
    fn op_getlex(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:2024 OP_getlex(int)")
    }
    // java: Encoder.java:2033 OP_nextname()
    fn op_nextname(&mut self) {
        crate::unported_panic!("Encoder.java:2033 OP_nextname()")
    }
    // java: Encoder.java:2041 OP_nextvalue()
    fn op_nextvalue(&mut self) {
        crate::unported_panic!("Encoder.java:2041 OP_nextvalue()")
    }
    // java: Encoder.java:2049 OP_hasnext()
    fn op_hasnext(&mut self) {
        crate::unported_panic!("Encoder.java:2049 OP_hasnext()")
    }
    // java: Encoder.java:2057 OP_hasnext2(int, int)
    fn op_hasnext2(&mut self, object_register: i32, index_register: i32) {
        let _ = (object_register, index_register);
        crate::unported_panic!("Encoder.java:2057 OP_hasnext2(int, int)")
    }
    // java: Encoder.java:2067 OP_deleteproperty(int)
    fn op_deleteproperty(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:2067 OP_deleteproperty(int)")
    }
    // java: Encoder.java:2076 OP_setslot(int)
    fn op_setslot(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:2076 OP_setslot(int)")
    }
    // java: Encoder.java:2085 OP_getslot(int)
    fn op_getslot(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:2085 OP_getslot(int)")
    }
    // java: Encoder.java:2094 OP_setglobalslot(int)
    fn op_setglobalslot(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:2094 OP_setglobalslot(int)")
    }
    // java: Encoder.java:2106 OP_getglobalslot(int)
    fn op_getglobalslot(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:2106 OP_getglobalslot(int)")
    }
    // java: Encoder.java:2115 OP_call(int)
    fn op_call(&mut self, size: i32) {
        let _ = size;
        crate::unported_panic!("Encoder.java:2115 OP_call(int)")
    }
    // java: Encoder.java:2124 OP_construct(int)
    fn op_construct(&mut self, size: i32) {
        let _ = size;
        crate::unported_panic!("Encoder.java:2124 OP_construct(int)")
    }
    // java: Encoder.java:2133 OP_applytype(int)
    fn op_applytype(&mut self, size: i32) {
        let _ = size;
        crate::unported_panic!("Encoder.java:2133 OP_applytype(int)")
    }
    // java: Encoder.java:2142 OP_newfunction(int)
    fn op_newfunction(&mut self, id: i32) {
        let _ = id;
        crate::unported_panic!("Encoder.java:2142 OP_newfunction(int)")
    }
    // java: Encoder.java:2151 OP_newclass(int)
    fn op_newclass(&mut self, id: i32) {
        let _ = id;
        crate::unported_panic!("Encoder.java:2151 OP_newclass(int)")
    }
    // java: Encoder.java:2160 OP_callstatic(int, int)
    fn op_callstatic(&mut self, id: i32, argc: i32) {
        let _ = (id, argc);
        crate::unported_panic!("Encoder.java:2160 OP_callstatic(int, int)")
    }
    // java: Encoder.java:2170 OP_callmethod(int, int)
    fn op_callmethod(&mut self, id: i32, argc: i32) {
        let _ = (id, argc);
        crate::unported_panic!("Encoder.java:2170 OP_callmethod(int, int)")
    }
    // java: Encoder.java:2180 OP_callproperty(int, int)
    fn op_callproperty(&mut self, index: i32, argc: i32) {
        let _ = (index, argc);
        crate::unported_panic!("Encoder.java:2180 OP_callproperty(int, int)")
    }
    // java: Encoder.java:2193 OP_callproplex(int, int)
    fn op_callproplex(&mut self, index: i32, argc: i32) {
        let _ = (index, argc);
        crate::unported_panic!("Encoder.java:2193 OP_callproplex(int, int)")
    }
    // java: Encoder.java:2203 OP_constructprop(int, int)
    fn op_constructprop(&mut self, index: i32, argc: i32) {
        let _ = (index, argc);
        crate::unported_panic!("Encoder.java:2203 OP_constructprop(int, int)")
    }
    // java: Encoder.java:2213 OP_callsuper(int, int)
    fn op_callsuper(&mut self, index: i32, argc: i32) {
        let _ = (index, argc);
        crate::unported_panic!("Encoder.java:2213 OP_callsuper(int, int)")
    }
    // java: Encoder.java:2223 OP_getsuper(int)
    fn op_getsuper(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:2223 OP_getsuper(int)")
    }
    // java: Encoder.java:2232 OP_setsuper(int)
    fn op_setsuper(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:2232 OP_setsuper(int)")
    }
    // java: Encoder.java:2241 OP_constructsuper(int)
    fn op_constructsuper(&mut self, argc: i32) {
        let _ = argc;
        crate::unported_panic!("Encoder.java:2241 OP_constructsuper(int)")
    }
    // java: Encoder.java:2250 OP_pushshort(int)
    fn op_pushshort(&mut self, n: i32) {
        let _ = n;
        crate::unported_panic!("Encoder.java:2250 OP_pushshort(int)")
    }
    // java: Encoder.java:2264 OP_astype(int)
    fn op_astype(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:2264 OP_astype(int)")
    }
    // java: Encoder.java:2273 OP_astypelate()
    fn op_astypelate(&mut self) {
        crate::unported_panic!("Encoder.java:2273 OP_astypelate()")
    }
    // java: Encoder.java:2281 OP_coerce(int)
    fn op_coerce(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:2281 OP_coerce(int)")
    }
    // java: Encoder.java:2296 OP_coerce_b()
    fn op_coerce_b(&mut self) {
        crate::unported_panic!("Encoder.java:2296 OP_coerce_b()")
    }
    // java: Encoder.java:2304 OP_coerce_o()
    fn op_coerce_o(&mut self) {
        crate::unported_panic!("Encoder.java:2304 OP_coerce_o()")
    }
    // java: Encoder.java:2312 OP_coerce_a()
    fn op_coerce_a(&mut self) {
        crate::unported_panic!("Encoder.java:2312 OP_coerce_a()")
    }
    // java: Encoder.java:2322 OP_coerce_i()
    fn op_coerce_i(&mut self) {
        crate::unported_panic!("Encoder.java:2322 OP_coerce_i()")
    }
    // java: Encoder.java:2351 OP_coerce_u()
    fn op_coerce_u(&mut self) {
        crate::unported_panic!("Encoder.java:2351 OP_coerce_u()")
    }
    // java: Encoder.java:2367 OP_coerce_d()
    fn op_coerce_d(&mut self) {
        crate::unported_panic!("Encoder.java:2367 OP_coerce_d()")
    }
    // java: Encoder.java:2390 OP_coerce_s()
    fn op_coerce_s(&mut self) {
        crate::unported_panic!("Encoder.java:2390 OP_coerce_s()")
    }
    // java: Encoder.java:2414 OP_istype(int)
    fn op_istype(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:2414 OP_istype(int)")
    }
    // java: Encoder.java:2423 OP_istypelate()
    fn op_istypelate(&mut self) {
        crate::unported_panic!("Encoder.java:2423 OP_istypelate()")
    }
    // java: Encoder.java:2431 OP_pushbyte(int)
    fn op_pushbyte(&mut self, n: i32) {
        let _ = n;
        crate::unported_panic!("Encoder.java:2431 OP_pushbyte(int)")
    }
    // java: Encoder.java:2446 OP_getscopeobject(int)
    fn op_getscopeobject(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:2446 OP_getscopeobject(int)")
    }
    // java: Encoder.java:2455 OP_pushscope()
    fn op_pushscope(&mut self) {
        crate::unported_panic!("Encoder.java:2455 OP_pushscope()")
    }
    // java: Encoder.java:2463 OP_popscope()
    fn op_popscope(&mut self) {
        crate::unported_panic!("Encoder.java:2463 OP_popscope()")
    }
    // java: Encoder.java:2471 OP_convert_i()
    fn op_convert_i(&mut self) {
        crate::unported_panic!("Encoder.java:2471 OP_convert_i()")
    }
    // java: Encoder.java:2499 OP_convert_u()
    fn op_convert_u(&mut self) {
        crate::unported_panic!("Encoder.java:2499 OP_convert_u()")
    }
    // java: Encoder.java:2507 OP_throw()
    fn op_throw(&mut self) {
        crate::unported_panic!("Encoder.java:2507 OP_throw()")
    }
    // java: Encoder.java:2515 OP_instanceof()
    fn op_instanceof(&mut self) {
        crate::unported_panic!("Encoder.java:2515 OP_instanceof()")
    }
    // java: Encoder.java:2523 OP_in()
    fn op_in(&mut self) {
        crate::unported_panic!("Encoder.java:2523 OP_in()")
    }
    // java: Encoder.java:2531 OP_dxns(int)
    fn op_dxns(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:2531 OP_dxns(int)")
    }
    // java: Encoder.java:2540 OP_dxnslate()
    fn op_dxnslate(&mut self) {
        crate::unported_panic!("Encoder.java:2540 OP_dxnslate()")
    }
    // java: Encoder.java:2548 OP_ifnlt(int, int)
    fn op_ifnlt(&mut self, offset: i32, pos: i32) {
        let _ = (offset, pos);
        crate::unported_panic!("Encoder.java:2548 OP_ifnlt(int, int)")
    }
    // java: Encoder.java:2562 OP_ifnle(int, int)
    fn op_ifnle(&mut self, offset: i32, pos: i32) {
        let _ = (offset, pos);
        crate::unported_panic!("Encoder.java:2562 OP_ifnle(int, int)")
    }
    // java: Encoder.java:2576 OP_ifngt(int, int)
    fn op_ifngt(&mut self, offset: i32, pos: i32) {
        let _ = (offset, pos);
        crate::unported_panic!("Encoder.java:2576 OP_ifngt(int, int)")
    }
    // java: Encoder.java:2590 OP_ifnge(int, int)
    fn op_ifnge(&mut self, offset: i32, pos: i32) {
        let _ = (offset, pos);
        crate::unported_panic!("Encoder.java:2590 OP_ifnge(int, int)")
    }
    // java: Encoder.java:2604 OP_pushwith()
    fn op_pushwith(&mut self) {
        crate::unported_panic!("Encoder.java:2604 OP_pushwith()")
    }
    // java: Encoder.java:2612 OP_newactivation()
    fn op_newactivation(&mut self) {
        crate::unported_panic!("Encoder.java:2612 OP_newactivation()")
    }
    // java: Encoder.java:2620 OP_newcatch(int)
    fn op_newcatch(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:2620 OP_newcatch(int)")
    }
    // java: Encoder.java:2629 OP_deldescendants()
    fn op_deldescendants(&mut self) {
        crate::unported_panic!("Encoder.java:2629 OP_deldescendants()")
    }
    // java: Encoder.java:2637 OP_getglobalscope()
    fn op_getglobalscope(&mut self) {
        crate::unported_panic!("Encoder.java:2637 OP_getglobalscope()")
    }
    // java: Encoder.java:2645 OP_getlocal0()
    fn op_getlocal0(&mut self) {
        crate::unported_panic!("Encoder.java:2645 OP_getlocal0()")
    }
    // java: Encoder.java:2653 OP_getlocal1()
    fn op_getlocal1(&mut self) {
        crate::unported_panic!("Encoder.java:2653 OP_getlocal1()")
    }
    // java: Encoder.java:2661 OP_getlocal2()
    fn op_getlocal2(&mut self) {
        crate::unported_panic!("Encoder.java:2661 OP_getlocal2()")
    }
    // java: Encoder.java:2669 OP_getlocal3()
    fn op_getlocal3(&mut self) {
        crate::unported_panic!("Encoder.java:2669 OP_getlocal3()")
    }
    // java: Encoder.java:2677 OP_setlocal0()
    fn op_setlocal0(&mut self) {
        crate::unported_panic!("Encoder.java:2677 OP_setlocal0()")
    }
    // java: Encoder.java:2685 OP_setlocal1()
    fn op_setlocal1(&mut self) {
        crate::unported_panic!("Encoder.java:2685 OP_setlocal1()")
    }
    // java: Encoder.java:2705 OP_setlocal2()
    fn op_setlocal2(&mut self) {
        crate::unported_panic!("Encoder.java:2705 OP_setlocal2()")
    }
    // java: Encoder.java:2725 OP_setlocal3()
    fn op_setlocal3(&mut self) {
        crate::unported_panic!("Encoder.java:2725 OP_setlocal3()")
    }
    // java: Encoder.java:2745 OP_label()
    fn op_label(&mut self) {
        crate::unported_panic!("Encoder.java:2745 OP_label()")
    }
    // java: Encoder.java:2753 OP_pushconstant(int)
    fn op_pushconstant(&mut self, id: i32) {
        let _ = id;
        crate::unported_panic!("Encoder.java:2753 OP_pushconstant(int)")
    }
    // java: Encoder.java:2762 OP_callsupervoid(int, int)
    fn op_callsupervoid(&mut self, index: i32, argc: i32) {
        let _ = (index, argc);
        crate::unported_panic!("Encoder.java:2762 OP_callsupervoid(int, int)")
    }
    // java: Encoder.java:2772 OP_callpropvoid(int, int)
    fn op_callpropvoid(&mut self, index: i32, argc: i32) {
        let _ = (index, argc);
        crate::unported_panic!("Encoder.java:2772 OP_callpropvoid(int, int)")
    }
    // java: Encoder.java:2782 OP_li8()
    fn op_li8(&mut self) {
        crate::unported_panic!("Encoder.java:2782 OP_li8()")
    }
    // java: Encoder.java:2790 OP_li16()
    fn op_li16(&mut self) {
        crate::unported_panic!("Encoder.java:2790 OP_li16()")
    }
    // java: Encoder.java:2798 OP_li32()
    fn op_li32(&mut self) {
        crate::unported_panic!("Encoder.java:2798 OP_li32()")
    }
    // java: Encoder.java:2806 OP_lf32()
    fn op_lf32(&mut self) {
        crate::unported_panic!("Encoder.java:2806 OP_lf32()")
    }
    // java: Encoder.java:2814 OP_lf64()
    fn op_lf64(&mut self) {
        crate::unported_panic!("Encoder.java:2814 OP_lf64()")
    }
    // java: Encoder.java:2822 OP_si8()
    fn op_si8(&mut self) {
        crate::unported_panic!("Encoder.java:2822 OP_si8()")
    }
    // java: Encoder.java:2830 OP_si16()
    fn op_si16(&mut self) {
        crate::unported_panic!("Encoder.java:2830 OP_si16()")
    }
    // java: Encoder.java:2838 OP_si32()
    fn op_si32(&mut self) {
        crate::unported_panic!("Encoder.java:2838 OP_si32()")
    }
    // java: Encoder.java:2846 OP_sf32()
    fn op_sf32(&mut self) {
        crate::unported_panic!("Encoder.java:2846 OP_sf32()")
    }
    // java: Encoder.java:2854 OP_sf64()
    fn op_sf64(&mut self) {
        crate::unported_panic!("Encoder.java:2854 OP_sf64()")
    }
    // java: Encoder.java:2862 OP_sxi1()
    fn op_sxi1(&mut self) {
        crate::unported_panic!("Encoder.java:2862 OP_sxi1()")
    }
    // java: Encoder.java:2870 OP_sxi8()
    fn op_sxi8(&mut self) {
        crate::unported_panic!("Encoder.java:2870 OP_sxi8()")
    }
    // java: Encoder.java:2878 OP_sxi16()
    fn op_sxi16(&mut self) {
        crate::unported_panic!("Encoder.java:2878 OP_sxi16()")
    }
}
