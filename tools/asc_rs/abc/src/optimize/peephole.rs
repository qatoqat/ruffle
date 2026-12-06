// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of Encoder.java (the opcode callbacks and the peephole window)
//!
//! Owner: WP A2. The Decoder visits every method body's code twice
//! (Decoder.java:533): in `opcodePass` 1 each `OP_*` callback re-encodes its
//! opcode with output pool indices and, with `peepHole`, rewrites the last few
//! opcodes through the window (`opat`, `setOpcodeAt`, `rewind`); jump
//! sources and targets are recorded in the offset map. Pass 2 only patches
//! the jump offsets.
//!
//! ORDERING: the pool indices are assigned by the first reference in these
//! callbacks (`IndexHistory.getIndex`); do not reorder the calls.
//!
//! QUIRK: the window is **not** cleared between method bodies (only at jump
//! targets), so the first opcodes of a body can see stale window entries
//! that point into the new body's bytes (`opat` only checks `ip < size`).
//! This is ported as is.

use super::encoder::{Encoder, W};
use super::pool::cp;
use super::visit::OpcodeVisitor;
use crate::consts::op;

/// `W - 1`, the ring mask.
const MASK: i32 = W as i32 - 1;

impl Encoder {
    // java: Encoder.java:802 clearWindow()
    pub fn clear_window(&mut self) {
        self.window = [0; W];
        self.window_size = 0;
    }

    // java: Encoder.java:809 beginop(int)
    pub fn beginop(&mut self, opcode: u8) {
        self.window[self.head as usize] = self.opcodes.buf.size();
        self.head = (self.head + 1) & MASK;
        if self.window_size < 8 {
            self.window_size += 1;
        }
        self.opcodes.buf.write_u8(i32::from(opcode));
    }

    /// The start offset of the `i`-th last opcode (`window[(head-i) & (W-1)]`).
    // java: Encoder.java:821 opat(int) int ip = window[(head-i) & (W-1)]
    fn window_ip(&self, i: i32) -> i32 {
        self.window[((self.head - i) & MASK) as usize]
    }

    /// The `i`-th last opcode, or 0 (no opcode is 0) when there is none or
    /// the peephole is off.
    // java: Encoder.java:818 opat(int)
    pub fn opat(&mut self, i: i32) -> u8 {
        if self.peep_hole && i <= self.window_size {
            let ip = self.window_ip(i);
            if ip < self.opcodes.buf.size() {
                return self.opcode_byte(ip);
            }
        }
        0
    }

    // java: Encoder.java:832 setOpcodeAt(int, int)
    pub fn set_opcode_at(&mut self, i: i32, opcode: u8) {
        debug_assert!(self.peep_hole);

        if i <= self.window_size {
            let ip = self.window_ip(i);
            if ip < self.opcodes.buf.size() {
                self.opcodes.buf.write_u8_at(ip, i32::from(opcode));
            }
        }
    }

    /// The signed byte operand of the `i`-th last opcode.
    // java: Encoder.java:844 readByteAt(int)
    pub fn read_byte_at(&mut self, i: i32) -> i32 {
        if i <= self.window_size {
            let ip = 1 + self.window_ip(i);
            return i32::from(self.opcode_byte(ip) as i8);
        }
        0
    }

    /// The U30 operand of the `i`-th last opcode (`(int) readU32(ip)`).
    // java: Encoder.java:854 readIntAt(int)
    pub fn read_int_at(&mut self, i: i32) -> i32 {
        if i > self.window_size {
            return 0;
        }
        let mut ip = 1 + self.window_ip(i);
        // BytecodeBuffer.readU32(int) (BytecodeBuffer.java:248), in `int`
        let mut next = || {
            let b = i32::from(self.opcode_byte(ip));
            ip += 1;
            b
        };
        let mut result = next();
        if result & 0x0000_0080 == 0 {
            return result;
        }
        result = (result & 0x0000_007f) | (next() << 7);
        if result & 0x0000_4000 == 0 {
            return result;
        }
        result = (result & 0x0000_3fff) | (next() << 14);
        if result & 0x0020_0000 == 0 {
            return result;
        }
        result = (result & 0x001f_ffff) | (next() << 21);
        if result & 0x1000_0000 == 0 {
            return result;
        }
        (result & 0x0fff_ffff) | (next() << 28)
    }

    /// `opcodes.readU8(ip)`: Java reads the backing array, so a read past
    /// `size` sees bytes a `rewind` left behind. Bytes the Rust buffer does
    /// not hold read as 0, as in a fresh Java array (only reachable through
    /// `readIntAt` on a `pushbyte` operand >= 0x80 at the end of the code).
    // java: BytecodeBuffer.java:221 readU8(int)
    fn opcode_byte(&self, ip: i32) -> u8 {
        usize::try_from(ip)
            .ok()
            .and_then(|ip| self.opcodes.buf.bytecodes.get(ip).copied())
            .unwrap_or(0)
    }

    // java: Encoder.java:864 rewind(int)
    pub fn rewind(&mut self, i: i32) {
        let to = (self.head - i) & MASK;
        let ip = self.window[to as usize];
        let end = self.opcodes.buf.size();
        self.opcodes.buf.delete(end - ip);
        self.head = to;
        self.window_size -= i;
    }

    /// The body every jump callback shares once its own peephole rules are
    /// done: pass 1 writes the opcode and its placeholder offset and maps the
    /// old position after it; pass 2 patches the offset.
    ///
    /// Java's pass-2 `updateOffset(long)` (Encoder.java:3026) reads the
    /// source position from `decoders[poolIndex].pos()`; the Decoder calls
    /// every jump callback with `pos == in.pos()` (Decoder.java:850), so
    /// `pos` is passed instead.
    // java: Encoder.java:1783 OP_ifeq(int, int) (the body of every jump opcode)
    fn branch(&mut self, opcode: u8, offset: i32, pos: i32) {
        if self.opcode_pass == 1 {
            self.beginop(opcode);
            self.opcodes.buf.write_s24(offset);
            self.opcodes.map_offsets(i64::from(pos));
        } else if self.opcode_pass == 2 {
            self.opcodes
                .update_offset(i64::from(pos) + i64::from(offset), i64::from(pos));
        }
    }

    /// The "result is already a string" test shared by `OP_convert_s` and
    /// `OP_coerce_s`.
    // java: Encoder.java:2390 OP_coerce_s() (the switch and the pushstring+add test; same in OP_convert_s :1181)
    fn result_is_string(&mut self) -> bool {
        if let op::COERCE_S | op::CONVERT_S | op::PUSHSTRING | op::TYPEOF = self.opat(1) {
            // result is already string
            return true;
        }

        // result must be string, so dont coerce after
        self.opat(2) == op::PUSHSTRING && self.opat(1) == op::ADD
    }

    /// `getlocalN; increment[_i]; setlocalN` → `inclocal[_i] N`, shared by
    /// `OP_setlocal1..3`. Returns whether it rewrote.
    // java: Encoder.java:2689 OP_setlocal1() (the two increment folds; same in OP_setlocal2/3)
    fn fold_increment(&mut self, getlocal: u8, index: i32) -> bool {
        if self.opat(2) == getlocal && self.opat(1) == op::INCREMENT_I {
            self.rewind(2);
            self.op_inclocal_i(index);
            return true;
        }
        if self.opat(2) == getlocal && self.opat(1) == op::INCREMENT {
            self.rewind(2);
            self.op_inclocal(index);
            return true;
        }
        false
    }
}

impl OpcodeVisitor for Encoder {
    // java: Encoder.java:874 target(int)
    fn target(&mut self, old_pos: i32) {
        if self.opcode_pass == 1 {
            self.opcodes.map_offsets(i64::from(old_pos));
            self.clear_window();
        }
    }

    // java: Encoder.java:883 OP_returnvoid()
    fn op_returnvoid(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::RETURNVOID);
        }
    }

    // java: Encoder.java:898 OP_returnvalue()
    fn op_returnvalue(&mut self) {
        if self.opcode_pass == 1 {
            if self.opat(1) == op::COERCE_A {
                self.rewind(1);
            }

            if self.opat(1) == op::PUSHUNDEFINED {
                self.rewind(1);
                self.op_returnvoid();
                return;
            }

            self.beginop(op::RETURNVALUE);
        }
    }

    // java: Encoder.java:941 OP_nop()
    fn op_nop(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::NOP);
        }
    }

    // java: Encoder.java:949 OP_bkpt()
    fn op_bkpt(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::BKPT);
        }
    }

    // java: Encoder.java:957 OP_timestamp()
    fn op_timestamp(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::TIMESTAMP);
        }
    }

    // java: Encoder.java:965 OP_debugline(int)
    fn op_debugline(&mut self, linenum: i32) {
        if self.opcode_pass == 1 && !self.disable_debugging {
            self.beginop(op::DEBUGLINE);
            self.opcodes.buf.write_u32(i64::from(linenum));
        }
    }

    // java: Encoder.java:977 OP_bkptline()
    fn op_bkptline(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::BKPTLINE);
        }
    }

    // java: Encoder.java:985 OP_debug(int, int, int, int)
    fn op_debug(&mut self, di_local: i32, index: i32, slot: i32, linenum: i32) {
        if self.opcode_pass == 1 && !self.disable_debugging {
            self.beginop(op::DEBUG);
            self.opcodes.buf.write_u8(di_local);
            let name = self.history_index(cp::STRING, index);
            self.opcodes.buf.write_u32(i64::from(name));
            self.opcodes.buf.write_u8(slot);
            self.opcodes.buf.write_u32(i64::from(linenum));
        }
    }

    // java: Encoder.java:1002 OP_debugfile(int)
    fn op_debugfile(&mut self, index: i32) {
        if self.opcode_pass == 1 && !self.disable_debugging {
            self.beginop(op::DEBUGFILE);
            let file = self.history_index(cp::STRING, index);
            self.opcodes.buf.write_u32(i64::from(file));
        }
    }

    // java: Encoder.java:1014 OP_jump(int, int)
    fn op_jump(&mut self, offset: i32, pos: i32) {
        self.branch(op::JUMP, offset, pos);
    }

    // java: Encoder.java:1036 OP_pushnull()
    fn op_pushnull(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::PUSHNULL);
        }
    }

    // java: Encoder.java:1044 OP_pushundefined()
    fn op_pushundefined(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::PUSHUNDEFINED);
        }
    }

    // java: Encoder.java:1052 OP_pushstring(int)
    fn op_pushstring(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::PUSHSTRING);
            let new_index = self.history_index(cp::STRING, index);
            self.opcodes.buf.write_u32(i64::from(new_index));
        }
    }

    // java: Encoder.java:1061 OP_pushnamespace(int)
    fn op_pushnamespace(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::PUSHNAMESPACE);
            let new_index = self.history_index(cp::NS, index);
            self.opcodes.buf.write_u32(i64::from(new_index));
        }
    }

    // java: Encoder.java:1070 OP_pushint(int)
    fn op_pushint(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::PUSHINT);
            let new_index = self.history_index(cp::INT, index);
            self.opcodes.buf.write_u32(i64::from(new_index));
        }
    }

    // java: Encoder.java:1079 OP_pushuint(int)
    fn op_pushuint(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::PUSHUINT);
            let new_index = self.history_index(cp::UINT, index);
            self.opcodes.buf.write_u32(i64::from(new_index));
        }
    }

    // java: Encoder.java:1088 OP_pushdouble(int)
    fn op_pushdouble(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::PUSHDOUBLE);
            let new_index = self.history_index(cp::DOUBLE, index);
            self.opcodes.buf.write_u32(i64::from(new_index));
        }
    }

    // java: Encoder.java:1097 OP_pushdecimal(int)
    fn op_pushdecimal(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::PUSHDECIMAL);
            let new_index = self.history_index(cp::DECIMAL, index);
            self.opcodes.buf.write_u32(i64::from(new_index));
        }
    }

    // java: Encoder.java:1106 OP_getlocal(int)
    fn op_getlocal(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::GETLOCAL);
            self.opcodes.buf.write_u32(i64::from(index));
        }
    }

    // java: Encoder.java:1115 OP_pushtrue()
    fn op_pushtrue(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::PUSHTRUE);
        }
    }

    // java: Encoder.java:1123 OP_pushfalse()
    fn op_pushfalse(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::PUSHFALSE);
        }
    }

    // java: Encoder.java:1131 OP_pushnan()
    fn op_pushnan(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::PUSHNAN);
        }
    }

    // java: Encoder.java:1139 OP_pushdnan()
    fn op_pushdnan(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::PUSHDNAN);
        }
    }

    // java: Encoder.java:1147 OP_pop()
    fn op_pop(&mut self) {
        if self.opcode_pass == 1 {
            match self.opat(1) {
                op::CALLPROPERTY => {
                    self.set_opcode_at(1, op::CALLPROPVOID);
                    return;
                }
                op::CALLSUPER => {
                    self.set_opcode_at(1, op::CALLSUPERVOID);
                    return;
                }
                _ => {}
            }

            self.beginop(op::POP);
        }
    }

    // java: Encoder.java:1165 OP_dup()
    fn op_dup(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::DUP);
        }
    }

    // java: Encoder.java:1173 OP_swap()
    fn op_swap(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::SWAP);
        }
    }

    // java: Encoder.java:1181 OP_convert_s()
    fn op_convert_s(&mut self) {
        if self.opcode_pass == 1 {
            if self.opat(1) == op::COERCE_A {
                self.rewind(1);
            }

            if self.result_is_string() {
                return;
            }

            self.beginop(op::CONVERT_S);
        }
    }

    // java: Encoder.java:1208 OP_esc_xelem()
    fn op_esc_xelem(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::ESC_XELEM);
        }
    }

    // java: Encoder.java:1216 OP_esc_xattr()
    fn op_esc_xattr(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::ESC_XATTR);
        }
    }

    // java: Encoder.java:1224 OP_checkfilter()
    fn op_checkfilter(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::CHECKFILTER);
        }
    }

    // java: Encoder.java:1232 OP_convert_d()
    fn op_convert_d(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::CONVERT_D);
        }
    }

    // java: Encoder.java:1240 OP_convert_m()
    fn op_convert_m(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::CONVERT_M);
        }
    }

    // java: Encoder.java:1248 OP_convert_m_p(int)
    fn op_convert_m_p(&mut self, param: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::CONVERT_M);
            self.opcodes.buf.write_u32(i64::from(param));
        }
    }

    // java: Encoder.java:1258 OP_convert_b()
    fn op_convert_b(&mut self) {
        if self.opcode_pass == 1 {
            match self.opat(1) {
                op::EQUALS
                | op::STRICTEQUALS
                | op::NOT
                | op::GREATERTHAN
                | op::LESSTHAN
                | op::GREATEREQUALS
                | op::LESSEQUALS
                | op::ISTYPE
                | op::ISTYPELATE
                | op::INSTANCEOF
                | op::DELETEPROPERTY
                | op::IN
                | op::CONVERT_B
                | op::PUSHTRUE
                | op::PUSHFALSE => {
                    // dont need convert
                    return;
                }
                _ => {}
            }

            self.beginop(op::CONVERT_B);
        }
    }

    // java: Encoder.java:1287 OP_convert_o()
    fn op_convert_o(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::CONVERT_O);
        }
    }

    // java: Encoder.java:1295 OP_negate()
    fn op_negate(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::NEGATE);
        }
    }

    // java: Encoder.java:1303 OP_negate_p(int)
    fn op_negate_p(&mut self, param: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::NEGATE_P);
            self.opcodes.buf.write_u32(i64::from(param));
        }
    }

    // java: Encoder.java:1312 OP_negate_i()
    fn op_negate_i(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::NEGATE_I);
        }
    }

    // java: Encoder.java:1320 OP_increment()
    fn op_increment(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::INCREMENT);
        }
    }

    // java: Encoder.java:1328 OP_increment_p(int)
    fn op_increment_p(&mut self, param: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::INCREMENT_P);
            self.opcodes.buf.write_u32(i64::from(param));
        }
    }

    // java: Encoder.java:1337 OP_increment_i()
    fn op_increment_i(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::INCREMENT_I);
        }
    }

    // java: Encoder.java:1345 OP_inclocal(int)
    fn op_inclocal(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::INCLOCAL);
            self.opcodes.buf.write_u32(i64::from(index));
        }
    }

    // java: Encoder.java:1354 OP_inclocal_p(int, int)
    fn op_inclocal_p(&mut self, param: i32, index: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::INCLOCAL_P);
            self.opcodes.buf.write_u32(i64::from(param));
            self.opcodes.buf.write_u32(i64::from(index));
        }
    }

    // java: Encoder.java:1364 OP_kill(int)
    fn op_kill(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            if let op::RETURNVALUE | op::RETURNVOID = self.opat(1) {
                // unreachable
                return;
            }

            self.beginop(op::KILL);
            self.opcodes.buf.write_u32(i64::from(index));
        }
    }

    // java: Encoder.java:1381 OP_inclocal_i(int)
    fn op_inclocal_i(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::INCLOCAL_I);
            self.opcodes.buf.write_u32(i64::from(index));
        }
    }

    // java: Encoder.java:1390 OP_decrement()
    fn op_decrement(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::DECREMENT);
        }
    }

    // java: Encoder.java:1398 OP_decrement_p(int)
    fn op_decrement_p(&mut self, param: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::DECREMENT_P);
            self.opcodes.buf.write_u32(i64::from(param));
        }
    }

    // java: Encoder.java:1407 OP_decrement_i()
    fn op_decrement_i(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::DECREMENT_I);
        }
    }

    // java: Encoder.java:1415 OP_declocal(int)
    fn op_declocal(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::DECLOCAL);
            self.opcodes.buf.write_u32(i64::from(index));
        }
    }

    // java: Encoder.java:1424 OP_declocal_p(int, int)
    fn op_declocal_p(&mut self, param: i32, index: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::DECLOCAL_P);
            self.opcodes.buf.write_u32(i64::from(param));
            self.opcodes.buf.write_u32(i64::from(index));
        }
    }

    // java: Encoder.java:1434 OP_declocal_i(int)
    fn op_declocal_i(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::DECLOCAL_I);
            self.opcodes.buf.write_u32(i64::from(index));
        }
    }

    // java: Encoder.java:1443 OP_typeof()
    fn op_typeof(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::TYPEOF);
        }
    }

    // java: Encoder.java:1451 OP_not()
    fn op_not(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::NOT);
        }
    }

    // java: Encoder.java:1459 OP_bitnot()
    fn op_bitnot(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::BITNOT);
        }
    }

    // java: Encoder.java:1467 OP_setlocal(int)
    fn op_setlocal(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            if self.opat(2) == op::GETLOCAL
                && self.read_int_at(2) == index
                && self.opat(1) == op::INCREMENT_I
            {
                self.rewind(2);
                self.op_inclocal_i(index);
                return;
            }

            if self.opat(2) == op::GETLOCAL
                && self.read_int_at(2) == index
                && self.opat(1) == op::INCREMENT
            {
                self.rewind(2);
                self.op_inclocal(index);
                return;
            }

            self.beginop(op::SETLOCAL);
            self.opcodes.buf.write_u32(i64::from(index));
        }
    }

    // java: Encoder.java:1492 OP_add()
    fn op_add(&mut self) {
        if self.opcode_pass == 1 {
            if self.opat(1) == op::COERCE_A {
                self.rewind(1);
            }
            self.beginop(op::ADD);
        }
    }

    // java: Encoder.java:1502 OP_add_p(int)
    fn op_add_p(&mut self, param: i32) {
        if self.opcode_pass == 1 {
            if self.opat(1) == op::COERCE_A {
                self.rewind(1);
            }
            self.beginop(op::ADD_P);
            self.opcodes.buf.write_u32(i64::from(param));
        }
    }

    // java: Encoder.java:1513 OP_add_i()
    fn op_add_i(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::ADD_I);
        }
    }

    // java: Encoder.java:1521 OP_subtract()
    fn op_subtract(&mut self) {
        if self.opcode_pass == 1 {
            if self.opat(1) == op::PUSHBYTE && self.read_byte_at(1) == 1 {
                self.rewind(1);
                self.op_decrement();
                return;
            }
            self.beginop(op::SUBTRACT);
        }
    }

    // java: Encoder.java:1535 OP_subtract_p(int)
    fn op_subtract_p(&mut self, param: i32) {
        if self.opcode_pass == 1 {
            if self.opat(1) == op::PUSHBYTE && self.read_byte_at(1) == 1 {
                self.rewind(1);
                self.op_decrement_p(param);
                return;
            }
            self.beginop(op::SUBTRACT_P);
            self.opcodes.buf.write_u32(i64::from(param));
        }
    }

    // java: Encoder.java:1550 OP_subtract_i()
    fn op_subtract_i(&mut self) {
        if self.opcode_pass == 1 {
            // QUIRK: reads the pushbyte operand as a U30 (readIntAt), not as a
            // signed byte like OP_subtract does.
            if self.opat(1) == op::PUSHBYTE && self.read_int_at(1) == 1 {
                self.rewind(1);
                self.op_decrement_i();
                return;
            }
            self.beginop(op::SUBTRACT_I);
        }
    }

    // java: Encoder.java:1564 OP_multiply()
    fn op_multiply(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::MULTIPLY);
        }
    }

    // java: Encoder.java:1572 OP_multiply_p(int)
    fn op_multiply_p(&mut self, param: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::MULTIPLY_P);
            self.opcodes.buf.write_u32(i64::from(param));
        }
    }

    // java: Encoder.java:1581 OP_multiply_i()
    fn op_multiply_i(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::MULTIPLY_I);
        }
    }

    // java: Encoder.java:1589 OP_divide()
    fn op_divide(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::DIVIDE);
        }
    }

    // java: Encoder.java:1597 OP_divide_p(int)
    fn op_divide_p(&mut self, param: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::DIVIDE_P);
            self.opcodes.buf.write_u32(i64::from(param));
        }
    }

    // java: Encoder.java:1606 OP_modulo()
    fn op_modulo(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::MODULO);
        }
    }

    // java: Encoder.java:1614 OP_modulo_p(int)
    fn op_modulo_p(&mut self, param: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::MODULO_P);
            self.opcodes.buf.write_u32(i64::from(param));
        }
    }

    // java: Encoder.java:1623 OP_lshift()
    fn op_lshift(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::LSHIFT);
        }
    }

    // java: Encoder.java:1631 OP_rshift()
    fn op_rshift(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::RSHIFT);
        }
    }

    // java: Encoder.java:1639 OP_urshift()
    fn op_urshift(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::URSHIFT);
        }
    }

    // java: Encoder.java:1647 OP_bitand()
    fn op_bitand(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::BITAND);
        }
    }

    // java: Encoder.java:1655 OP_bitor()
    fn op_bitor(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::BITOR);
        }
    }

    // java: Encoder.java:1663 OP_bitxor()
    fn op_bitxor(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::BITXOR);
        }
    }

    // java: Encoder.java:1671 OP_equals()
    fn op_equals(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::EQUALS);
        }
    }

    // java: Encoder.java:1679 OP_strictequals()
    fn op_strictequals(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::STRICTEQUALS);
        }
    }

    // java: Encoder.java:1687 OP_lookupswitch(int, int[], int, int)
    fn op_lookupswitch(
        &mut self,
        default_pos: i32,
        case_pos: &[i32],
        old_pos: i32,
        old_table_pos: i32,
    ) {
        if self.opcode_pass == 1 {
            self.opcodes.map_offsets(i64::from(old_pos));
            self.beginop(op::LOOKUPSWITCH);
            self.opcodes.map_offsets(i64::from(old_pos) + 1);
            self.opcodes.buf.write_s24(default_pos);
            let case_count = if case_pos.is_empty() {
                0
            } else {
                case_pos.len() as i64 - 1
            };
            self.opcodes.buf.write_u32(case_count);
            for (i, &case) in case_pos.iter().enumerate() {
                self.opcodes
                    .map_offsets(i64::from(old_table_pos) + 3 * i as i64);
                self.opcodes.buf.write_s24(case);
            }
        } else if self.opcode_pass == 2 {
            let old_pos = i64::from(old_pos);
            self.opcodes.update_offset_range(
                old_pos + 1,
                old_pos,
                old_pos + i64::from(default_pos),
            );
            for (i, &case) in case_pos.iter().enumerate() {
                self.opcodes.update_offset_range(
                    i64::from(old_table_pos) + 3 * i as i64,
                    old_pos,
                    old_pos + i64::from(case),
                );
            }
        }
    }

    // java: Encoder.java:1712 OP_iftrue(int, int)
    fn op_iftrue(&mut self, offset: i32, pos: i32) {
        if self.opcode_pass == 1 {
            if self.opat(1) == op::CONVERT_B {
                self.rewind(1);
            }

            if self.opat(1) == op::PUSHTRUE {
                self.rewind(1);
                self.op_jump(offset, pos);
                return;
            }
        }
        self.branch(op::IFTRUE, offset, pos);
    }

    // java: Encoder.java:1736 OP_iffalse(int, int)
    fn op_iffalse(&mut self, offset: i32, pos: i32) {
        if self.opcode_pass == 1 {
            if self.opat(1) == op::CONVERT_B {
                self.rewind(1);
            }

            if self.opat(2) == op::STRICTEQUALS && self.opat(1) == op::NOT {
                self.rewind(2);
                self.op_ifstricteq(offset, pos);
                return;
            }

            if self.opat(2) == op::EQUALS && self.opat(1) == op::NOT {
                self.rewind(2);
                self.op_ifeq(offset, pos);
                return;
            }

            if self.opat(1) == op::NOT {
                self.rewind(1);
                self.op_iftrue(offset, pos);
                return;
            }

            if self.opat(1) == op::PUSHFALSE {
                self.rewind(1);
                self.op_jump(offset, pos);
                return;
            }
        }
        self.branch(op::IFFALSE, offset, pos);
    }

    // java: Encoder.java:1783 OP_ifeq(int, int)
    fn op_ifeq(&mut self, offset: i32, pos: i32) {
        self.branch(op::IFEQ, offset, pos);
    }

    // java: Encoder.java:1797 OP_ifne(int, int)
    fn op_ifne(&mut self, offset: i32, pos: i32) {
        self.branch(op::IFNE, offset, pos);
    }

    // java: Encoder.java:1811 OP_ifstricteq(int, int)
    fn op_ifstricteq(&mut self, offset: i32, pos: i32) {
        self.branch(op::IFSTRICTEQ, offset, pos);
    }

    // java: Encoder.java:1825 OP_ifstrictne(int, int)
    fn op_ifstrictne(&mut self, offset: i32, pos: i32) {
        self.branch(op::IFSTRICTNE, offset, pos);
    }

    // java: Encoder.java:1839 OP_iflt(int, int)
    fn op_iflt(&mut self, offset: i32, pos: i32) {
        self.branch(op::IFLT, offset, pos);
    }

    // java: Encoder.java:1853 OP_ifle(int, int)
    fn op_ifle(&mut self, offset: i32, pos: i32) {
        self.branch(op::IFLE, offset, pos);
    }

    // java: Encoder.java:1867 OP_ifgt(int, int)
    fn op_ifgt(&mut self, offset: i32, pos: i32) {
        self.branch(op::IFGT, offset, pos);
    }

    // java: Encoder.java:1881 OP_ifge(int, int)
    fn op_ifge(&mut self, offset: i32, pos: i32) {
        self.branch(op::IFGE, offset, pos);
    }

    // java: Encoder.java:1895 OP_lessthan()
    fn op_lessthan(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::LESSTHAN);
        }
    }

    // java: Encoder.java:1903 OP_lessequals()
    fn op_lessequals(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::LESSEQUALS);
        }
    }

    // java: Encoder.java:1911 OP_greaterthan()
    fn op_greaterthan(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::GREATERTHAN);
        }
    }

    // java: Encoder.java:1919 OP_greaterequals()
    fn op_greaterequals(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::GREATEREQUALS);
        }
    }

    // java: Encoder.java:1927 OP_newobject(int)
    fn op_newobject(&mut self, size: i32) {
        if self.opcode_pass == 1 {
            if self.opat(1) == op::COERCE_A && size >= 1 {
                self.rewind(1);
            }

            self.beginop(op::NEWOBJECT);
            self.opcodes.buf.write_u32(i64::from(size));
        }
    }

    // java: Encoder.java:1939 OP_newarray(int)
    fn op_newarray(&mut self, size: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::NEWARRAY);
            self.opcodes.buf.write_u32(i64::from(size));
        }
    }

    // java: Encoder.java:1948 OP_getproperty(int)
    fn op_getproperty(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            // ORDERING: getIndex is evaluated only when opat(1) matches (&&).
            if self.opat(1) == op::FINDPROPSTRICT
                && self.read_int_at(1) == self.history_index(cp::MN, index)
            {
                self.rewind(1);
                self.op_getlex(index);
                return;
            }

            self.beginop(op::GETPROPERTY);
            let name = self.history_index(cp::MN, index);
            self.opcodes.buf.write_u32(i64::from(name));
        }
    }

    // java: Encoder.java:1964 OP_setproperty(int)
    fn op_setproperty(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            if self.opat(1) == op::COERCE_A {
                self.rewind(1);
            }

            self.beginop(op::SETPROPERTY);
            let name = self.history_index(cp::MN, index);
            self.opcodes.buf.write_u32(i64::from(name));
        }
    }

    // java: Encoder.java:1976 OP_initproperty(int)
    fn op_initproperty(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            if self.opat(1) == op::COERCE_A {
                self.rewind(1);
            }

            self.beginop(op::INITPROPERTY);
            let name = self.history_index(cp::MN, index);
            self.opcodes.buf.write_u32(i64::from(name));
        }
    }

    // java: Encoder.java:1988 OP_getdescendants(int)
    fn op_getdescendants(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::GETDESCENDANTS);
            let new_index = self.history_index(cp::MN, index);
            self.opcodes.buf.write_u32(i64::from(new_index));
        }
    }

    // java: Encoder.java:1997 OP_findpropstrict(int)
    fn op_findpropstrict(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::FINDPROPSTRICT);
            let new_index = self.history_index(cp::MN, index);
            self.opcodes.buf.write_u32(i64::from(new_index));
        }
    }

    // java: Encoder.java:2006 OP_findproperty(int)
    fn op_findproperty(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::FINDPROPERTY);
            let new_index = self.history_index(cp::MN, index);
            self.opcodes.buf.write_u32(i64::from(new_index));
        }
    }

    // java: Encoder.java:2015 OP_finddef(int)
    fn op_finddef(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::FINDDEF);
            let new_index = self.history_index(cp::MN, index);
            self.opcodes.buf.write_u32(i64::from(new_index));
        }
    }

    // java: Encoder.java:2024 OP_getlex(int)
    fn op_getlex(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::GETLEX);
            let new_index = self.history_index(cp::MN, index);
            self.opcodes.buf.write_u32(i64::from(new_index));
        }
    }

    // java: Encoder.java:2033 OP_nextname()
    fn op_nextname(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::NEXTNAME);
        }
    }

    // java: Encoder.java:2041 OP_nextvalue()
    fn op_nextvalue(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::NEXTVALUE);
        }
    }

    // java: Encoder.java:2049 OP_hasnext()
    fn op_hasnext(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::HASNEXT);
        }
    }

    // java: Encoder.java:2057 OP_hasnext2(int, int)
    fn op_hasnext2(&mut self, object_register: i32, index_register: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::HASNEXT2);
            self.opcodes.buf.write_u32(i64::from(object_register));
            self.opcodes.buf.write_u32(i64::from(index_register));
        }
    }

    // java: Encoder.java:2067 OP_deleteproperty(int)
    fn op_deleteproperty(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::DELETEPROPERTY);
            let new_index = self.history_index(cp::MN, index);
            self.opcodes.buf.write_u32(i64::from(new_index));
        }
    }

    // java: Encoder.java:2076 OP_setslot(int)
    fn op_setslot(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::SETSLOT);
            self.opcodes.buf.write_u32(i64::from(index));
        }
    }

    // java: Encoder.java:2085 OP_getslot(int)
    fn op_getslot(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::GETSLOT);
            self.opcodes.buf.write_u32(i64::from(index));
        }
    }

    // java: Encoder.java:2094 OP_setglobalslot(int)
    fn op_setglobalslot(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            if self.opat(1) == op::COERCE_A {
                self.rewind(1);
            }

            self.beginop(op::SETGLOBALSLOT);
            self.opcodes.buf.write_u32(i64::from(index));
        }
    }

    // java: Encoder.java:2106 OP_getglobalslot(int)
    fn op_getglobalslot(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::GETGLOBALSLOT);
            self.opcodes.buf.write_u32(i64::from(index));
        }
    }

    // java: Encoder.java:2115 OP_call(int)
    fn op_call(&mut self, size: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::CALL);
            self.opcodes.buf.write_u32(i64::from(size));
        }
    }

    // java: Encoder.java:2124 OP_construct(int)
    fn op_construct(&mut self, size: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::CONSTRUCT);
            self.opcodes.buf.write_u32(i64::from(size));
        }
    }

    // java: Encoder.java:2133 OP_applytype(int)
    fn op_applytype(&mut self, size: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::APPLYTYPE);
            self.opcodes.buf.write_u32(i64::from(size));
        }
    }

    // java: Encoder.java:2142 OP_newfunction(int)
    fn op_newfunction(&mut self, id: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::NEWFUNCTION);
            self.opcodes
                .buf
                .write_u32(i64::from(self.method_info.get_index(self.pool_index, id)));
        }
    }

    // java: Encoder.java:2151 OP_newclass(int)
    fn op_newclass(&mut self, id: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::NEWCLASS);
            self.opcodes
                .buf
                .write_u32(i64::from(self.class_info.get_index(self.pool_index, id)));
        }
    }

    // java: Encoder.java:2160 OP_callstatic(int, int)
    fn op_callstatic(&mut self, id: i32, argc: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::CALLSTATIC);
            self.opcodes
                .buf
                .write_u32(i64::from(self.method_info.get_index(self.pool_index, id)));
            self.opcodes.buf.write_u32(i64::from(argc));
        }
    }

    // java: Encoder.java:2170 OP_callmethod(int, int)
    fn op_callmethod(&mut self, id: i32, argc: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::CALLMETHOD);
            self.opcodes
                .buf
                .write_u32(i64::from(self.method_info.get_index(self.pool_index, id)));
            self.opcodes.buf.write_u32(i64::from(argc));
        }
    }

    // java: Encoder.java:2180 OP_callproperty(int, int)
    fn op_callproperty(&mut self, index: i32, argc: i32) {
        if self.opcode_pass == 1 {
            if self.opat(1) == op::COERCE_A {
                self.rewind(1);
            }

            self.beginop(op::CALLPROPERTY);
            let name = self.history_index(cp::MN, index);
            self.opcodes.buf.write_u32(i64::from(name));
            self.opcodes.buf.write_u32(i64::from(argc));
        }
    }

    // java: Encoder.java:2193 OP_callproplex(int, int)
    fn op_callproplex(&mut self, index: i32, argc: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::CALLPROPLEX);
            let new_index = self.history_index(cp::MN, index);
            self.opcodes.buf.write_u32(i64::from(new_index));
            self.opcodes.buf.write_u32(i64::from(argc));
        }
    }

    // java: Encoder.java:2203 OP_constructprop(int, int)
    fn op_constructprop(&mut self, index: i32, argc: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::CONSTRUCTPROP);
            let new_index = self.history_index(cp::MN, index);
            self.opcodes.buf.write_u32(i64::from(new_index));
            self.opcodes.buf.write_u32(i64::from(argc));
        }
    }

    // java: Encoder.java:2213 OP_callsuper(int, int)
    fn op_callsuper(&mut self, index: i32, argc: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::CALLSUPER);
            let new_index = self.history_index(cp::MN, index);
            self.opcodes.buf.write_u32(i64::from(new_index));
            self.opcodes.buf.write_u32(i64::from(argc));
        }
    }

    // java: Encoder.java:2223 OP_getsuper(int)
    fn op_getsuper(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::GETSUPER);
            let new_index = self.history_index(cp::MN, index);
            self.opcodes.buf.write_u32(i64::from(new_index));
        }
    }

    // java: Encoder.java:2232 OP_setsuper(int)
    fn op_setsuper(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::SETSUPER);
            let new_index = self.history_index(cp::MN, index);
            self.opcodes.buf.write_u32(i64::from(new_index));
        }
    }

    // java: Encoder.java:2241 OP_constructsuper(int)
    fn op_constructsuper(&mut self, argc: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::CONSTRUCTSUPER);
            self.opcodes.buf.write_u32(i64::from(argc));
        }
    }

    // java: Encoder.java:2250 OP_pushshort(int)
    fn op_pushshort(&mut self, n: i32) {
        if self.opcode_pass == 1 {
            if self.peep_hole && (-128..=127).contains(&n) {
                self.op_pushbyte(n);
                return;
            }
            self.beginop(op::PUSHSHORT);
            self.opcodes.buf.write_u32(i64::from(n));
        }
    }

    // java: Encoder.java:2264 OP_astype(int)
    fn op_astype(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::ASTYPE);
            let new_index = self.history_index(cp::MN, index);
            self.opcodes.buf.write_u32(i64::from(new_index));
        }
    }

    // java: Encoder.java:2273 OP_astypelate()
    fn op_astypelate(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::ASTYPELATE);
        }
    }

    // java: Encoder.java:2281 OP_coerce(int)
    fn op_coerce(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            if self.opat(1) == op::COERCE
                && self.read_int_at(1) == self.history_index(cp::MN, index)
            {
                // second coerce to same type is redundant
                return;
            }

            self.beginop(op::COERCE);
            let name = self.history_index(cp::MN, index);
            self.opcodes.buf.write_u32(i64::from(name));
        }
    }

    // java: Encoder.java:2296 OP_coerce_b()
    fn op_coerce_b(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::COERCE_B);
        }
    }

    // java: Encoder.java:2304 OP_coerce_o()
    fn op_coerce_o(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::COERCE_O);
        }
    }

    // java: Encoder.java:2312 OP_coerce_a()
    fn op_coerce_a(&mut self) {
        if self.opcode_pass == 1 {
            if self.opat(1) == op::COERCE_A {
                return;
            }
            self.beginop(op::COERCE_A);
        }
    }

    // java: Encoder.java:2322 OP_coerce_i()
    fn op_coerce_i(&mut self) {
        if self.opcode_pass == 1 {
            match self.opat(1) {
                op::COERCE_I
                | op::CONVERT_I
                | op::INCREMENT_I
                | op::DECREMENT_I
                | op::PUSHBYTE
                | op::PUSHSHORT
                | op::PUSHINT
                | op::BITAND
                | op::BITOR
                | op::BITXOR
                | op::LSHIFT
                | op::RSHIFT
                | op::ADD_I
                | op::SUBTRACT_I
                | op::MULTIPLY_I
                | op::BITNOT => {
                    // coerce is redundant
                    return;
                }
                _ => {}
            }
            self.beginop(op::COERCE_I);
        }
    }

    // java: Encoder.java:2351 OP_coerce_u()
    fn op_coerce_u(&mut self) {
        if self.opcode_pass == 1 {
            if let op::COERCE_U | op::CONVERT_U | op::URSHIFT = self.opat(1) {
                // redundant coerce
                return;
            }
            self.beginop(op::COERCE_U);
        }
    }

    // java: Encoder.java:2367 OP_coerce_d()
    fn op_coerce_d(&mut self) {
        if self.opcode_pass == 1 {
            match self.opat(1) {
                op::SUBTRACT
                | op::MULTIPLY
                | op::DIVIDE
                | op::MODULO
                | op::INCREMENT
                | op::DECREMENT
                | op::INCLOCAL
                | op::DECLOCAL
                | op::COERCE_D
                | op::CONVERT_D => {
                    // coerce is redundant
                    return;
                }
                _ => {}
            }
            self.beginop(op::COERCE_D);
        }
    }

    // java: Encoder.java:2390 OP_coerce_s()
    fn op_coerce_s(&mut self) {
        if self.opcode_pass == 1 {
            if self.result_is_string() {
                return;
            }

            self.beginop(op::COERCE_S);
        }
    }

    // java: Encoder.java:2414 OP_istype(int)
    fn op_istype(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::ISTYPE);
            let new_index = self.history_index(cp::MN, index);
            self.opcodes.buf.write_u32(i64::from(new_index));
        }
    }

    // java: Encoder.java:2423 OP_istypelate()
    fn op_istypelate(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::ISTYPELATE);
        }
    }

    // java: Encoder.java:2431 OP_pushbyte(int)
    fn op_pushbyte(&mut self, n: i32) {
        if self.opcode_pass == 1 {
            // QUIRK: readByteAt sign-extends but the decoder passes the
            // operand unsigned (readU8), so values >= 128 never match.
            if self.opat(1) == op::PUSHBYTE && self.read_byte_at(1) == n
                || self.opat(1) == op::DUP
                    && self.opat(2) == op::PUSHBYTE
                    && self.read_byte_at(2) == n
            {
                self.op_dup();
                return;
            }
            self.beginop(op::PUSHBYTE);
            self.opcodes.buf.write_u8(n);
        }
    }

    // java: Encoder.java:2446 OP_getscopeobject(int)
    fn op_getscopeobject(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::GETSCOPEOBJECT);
            self.opcodes.buf.write_u8(index);
        }
    }

    // java: Encoder.java:2455 OP_pushscope()
    fn op_pushscope(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::PUSHSCOPE);
        }
    }

    // java: Encoder.java:2463 OP_popscope()
    fn op_popscope(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::POPSCOPE);
        }
    }

    // java: Encoder.java:2471 OP_convert_i()
    fn op_convert_i(&mut self) {
        if self.opcode_pass == 1 {
            match self.opat(1) {
                op::CONVERT_I
                | op::COERCE_I
                | op::BITAND
                | op::BITOR
                | op::BITXOR
                | op::LSHIFT
                | op::RSHIFT
                | op::ADD_I
                | op::SUBTRACT_I
                | op::INCREMENT_I
                | op::DECREMENT_I
                | op::MULTIPLY_I
                | op::PUSHBYTE
                | op::PUSHSHORT
                | op::PUSHINT => return,
                _ => {}
            }

            self.beginop(op::CONVERT_I);
        }
    }

    // java: Encoder.java:2499 OP_convert_u()
    fn op_convert_u(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::CONVERT_U);
        }
    }

    // java: Encoder.java:2507 OP_throw()
    fn op_throw(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::THROW);
        }
    }

    // java: Encoder.java:2515 OP_instanceof()
    fn op_instanceof(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::INSTANCEOF);
        }
    }

    // java: Encoder.java:2523 OP_in()
    fn op_in(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::IN);
        }
    }

    // java: Encoder.java:2531 OP_dxns(int)
    fn op_dxns(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::DXNS);
            let new_index = self.history_index(cp::STRING, index);
            self.opcodes.buf.write_u32(i64::from(new_index));
        }
    }

    // java: Encoder.java:2540 OP_dxnslate()
    fn op_dxnslate(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::DXNSLATE);
        }
    }

    // java: Encoder.java:2548 OP_ifnlt(int, int)
    fn op_ifnlt(&mut self, offset: i32, pos: i32) {
        self.branch(op::IFNLT, offset, pos);
    }

    // java: Encoder.java:2562 OP_ifnle(int, int)
    fn op_ifnle(&mut self, offset: i32, pos: i32) {
        self.branch(op::IFNLE, offset, pos);
    }

    // java: Encoder.java:2576 OP_ifngt(int, int)
    fn op_ifngt(&mut self, offset: i32, pos: i32) {
        self.branch(op::IFNGT, offset, pos);
    }

    // java: Encoder.java:2590 OP_ifnge(int, int)
    fn op_ifnge(&mut self, offset: i32, pos: i32) {
        self.branch(op::IFNGE, offset, pos);
    }

    // java: Encoder.java:2604 OP_pushwith()
    fn op_pushwith(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::PUSHWITH);
        }
    }

    // java: Encoder.java:2612 OP_newactivation()
    fn op_newactivation(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::NEWACTIVATION);
        }
    }

    // java: Encoder.java:2620 OP_newcatch(int)
    fn op_newcatch(&mut self, index: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::NEWCATCH);
            self.opcodes.buf.write_u32(i64::from(index));
        }
    }

    // java: Encoder.java:2629 OP_deldescendants()
    fn op_deldescendants(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::DELDESCENDANTS);
        }
    }

    // java: Encoder.java:2637 OP_getglobalscope()
    fn op_getglobalscope(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::GETGLOBALSCOPE);
        }
    }

    // java: Encoder.java:2645 OP_getlocal0()
    fn op_getlocal0(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::GETLOCAL0);
        }
    }

    // java: Encoder.java:2653 OP_getlocal1()
    fn op_getlocal1(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::GETLOCAL1);
        }
    }

    // java: Encoder.java:2661 OP_getlocal2()
    fn op_getlocal2(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::GETLOCAL2);
        }
    }

    // java: Encoder.java:2669 OP_getlocal3()
    fn op_getlocal3(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::GETLOCAL3);
        }
    }

    // java: Encoder.java:2677 OP_setlocal0()
    fn op_setlocal0(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::SETLOCAL0);
        }
    }

    // java: Encoder.java:2685 OP_setlocal1()
    fn op_setlocal1(&mut self) {
        if self.opcode_pass == 1 {
            if self.fold_increment(op::GETLOCAL1, 1) {
                return;
            }
            self.beginop(op::SETLOCAL1);
        }
    }

    // java: Encoder.java:2705 OP_setlocal2()
    fn op_setlocal2(&mut self) {
        if self.opcode_pass == 1 {
            if self.fold_increment(op::GETLOCAL2, 2) {
                return;
            }
            self.beginop(op::SETLOCAL2);
        }
    }

    // java: Encoder.java:2725 OP_setlocal3()
    fn op_setlocal3(&mut self) {
        if self.opcode_pass == 1 {
            if self.fold_increment(op::GETLOCAL3, 3) {
                return;
            }
            self.beginop(op::SETLOCAL3);
        }
    }

    // java: Encoder.java:2745 OP_label()
    fn op_label(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::LABEL);
        }
    }

    // java: Encoder.java:2753 OP_pushconstant(int)
    fn op_pushconstant(&mut self, id: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::PUSHUNINITIALIZED);
            self.opcodes.buf.write_u32(i64::from(id));
        }
    }

    // java: Encoder.java:2762 OP_callsupervoid(int, int)
    fn op_callsupervoid(&mut self, index: i32, argc: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::CALLSUPERVOID);
            let new_index = self.history_index(cp::MN, index);
            self.opcodes.buf.write_u32(i64::from(new_index));
            self.opcodes.buf.write_u32(i64::from(argc));
        }
    }

    // java: Encoder.java:2772 OP_callpropvoid(int, int)
    fn op_callpropvoid(&mut self, index: i32, argc: i32) {
        if self.opcode_pass == 1 {
            self.beginop(op::CALLPROPVOID);
            let new_index = self.history_index(cp::MN, index);
            self.opcodes.buf.write_u32(i64::from(new_index));
            self.opcodes.buf.write_u32(i64::from(argc));
        }
    }

    // java: Encoder.java:2782 OP_li8()
    fn op_li8(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::LI8);
        }
    }

    // java: Encoder.java:2790 OP_li16()
    fn op_li16(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::LI16);
        }
    }

    // java: Encoder.java:2798 OP_li32()
    fn op_li32(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::LI32);
        }
    }

    // java: Encoder.java:2806 OP_lf32()
    fn op_lf32(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::LF32);
        }
    }

    // java: Encoder.java:2814 OP_lf64()
    fn op_lf64(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::LF64);
        }
    }

    // java: Encoder.java:2822 OP_si8()
    fn op_si8(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::SI8);
        }
    }

    // java: Encoder.java:2830 OP_si16()
    fn op_si16(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::SI16);
        }
    }

    // java: Encoder.java:2838 OP_si32()
    fn op_si32(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::SI32);
        }
    }

    // java: Encoder.java:2846 OP_sf32()
    fn op_sf32(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::SF32);
        }
    }

    // java: Encoder.java:2854 OP_sf64()
    fn op_sf64(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::SF64);
        }
    }

    // java: Encoder.java:2862 OP_sxi1()
    fn op_sxi1(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::SXI1);
        }
    }

    // java: Encoder.java:2870 OP_sxi8()
    fn op_sxi8(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::SXI8);
        }
    }

    // java: Encoder.java:2878 OP_sxi16()
    fn op_sxi16(&mut self) {
        if self.opcode_pass == 1 {
            self.beginop(op::SXI16);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::buffer::BytecodeBuffer3;
    use super::super::visit::{AbcVisitor, OpcodeVisitor};
    use super::*;

    /// An Encoder in opcode pass 1 with the peephole on (no constant pool:
    /// only callbacks that never call `getIndex`).
    fn enc() -> Encoder {
        let mut e = Encoder::new(46, 16);
        e.enable_peep_hole();
        e.opcodes = BytecodeBuffer3::new(64);
        e.opcode_pass = 1;
        e
    }

    fn code(e: &Encoder) -> Vec<u8> {
        e.opcodes.buf.as_bytes().to_vec()
    }

    #[test]
    fn increment_folds_into_inclocal() {
        let mut e = enc();
        e.op_getlocal1();
        e.op_increment_i();
        e.op_setlocal1();
        assert_eq!(code(&e), [op::INCLOCAL_I, 1]);

        let mut e = enc();
        e.op_getlocal(5);
        e.op_increment();
        e.op_setlocal(5);
        assert_eq!(code(&e), [op::INCLOCAL, 5]);

        // a different register does not fold
        let mut e = enc();
        e.op_getlocal(5);
        e.op_increment();
        e.op_setlocal(6);
        assert_eq!(code(&e), [op::GETLOCAL, 5, op::INCREMENT, op::SETLOCAL, 6]);
    }

    #[test]
    fn subtract_one_becomes_decrement() {
        let mut e = enc();
        e.op_pushbyte(1);
        e.op_subtract();
        assert_eq!(code(&e), [op::DECREMENT]);

        let mut e = enc();
        e.op_pushbyte(1);
        e.op_subtract_i();
        assert_eq!(code(&e), [op::DECREMENT_I]);

        let mut e = enc();
        e.op_pushbyte(2);
        e.op_subtract();
        assert_eq!(code(&e), [op::PUSHBYTE, 2, op::SUBTRACT]);
    }

    #[test]
    fn repeated_pushbyte_becomes_dup() {
        let mut e = enc();
        e.op_pushbyte(3);
        e.op_pushbyte(3);
        e.op_pushbyte(3);
        assert_eq!(code(&e), [op::PUSHBYTE, 3, op::DUP, op::DUP]);

        // QUIRK: the decoder passes the operand unsigned, readByteAt sign-extends
        let mut e = enc();
        e.op_pushbyte(200);
        e.op_pushbyte(200);
        assert_eq!(code(&e), [op::PUSHBYTE, 200, op::PUSHBYTE, 200]);
    }

    #[test]
    fn pushshort_narrows() {
        let mut e = enc();
        e.op_pushshort(100);
        e.op_pushshort(300);
        assert_eq!(code(&e), [op::PUSHBYTE, 100, op::PUSHSHORT, 0xac, 0x02]);
    }

    #[test]
    fn redundant_conversions_vanish() {
        let mut e = enc();
        e.op_pushtrue();
        e.op_convert_b();
        e.op_coerce_a();
        e.op_coerce_a();
        e.op_returnvalue();
        assert_eq!(code(&e), [op::PUSHTRUE, op::RETURNVALUE]);

        let mut e = enc();
        e.op_pushundefined();
        e.op_returnvalue();
        e.op_kill(2);
        assert_eq!(code(&e), [op::RETURNVOID]);

        let mut e = enc();
        e.op_bitand();
        e.op_coerce_i();
        e.op_convert_i();
        e.op_urshift();
        e.op_coerce_u();
        e.op_typeof();
        e.op_coerce_s();
        e.op_convert_s();
        assert_eq!(code(&e), [op::BITAND, op::URSHIFT, op::TYPEOF]);
    }

    #[test]
    fn conditional_rewrites() {
        // not + iffalse → iftrue; equals + not + iffalse → ifeq
        let mut e = enc();
        e.op_not();
        e.op_iffalse(5, 10);
        assert_eq!(code(&e), [op::IFTRUE, 5, 0, 0]);

        let mut e = enc();
        e.op_equals();
        e.op_not();
        e.op_convert_b();
        e.op_iffalse(-4, 10);
        assert_eq!(code(&e), [op::IFEQ, 0xfc, 0xff, 0xff]);

        let mut e = enc();
        e.op_pushfalse();
        e.op_iffalse(1, 10);
        assert_eq!(code(&e), [op::JUMP, 1, 0, 0]);
    }

    #[test]
    fn targets_clear_the_window() {
        let mut e = enc();
        e.op_pushbyte(1);
        e.target(2);
        e.op_subtract();
        assert_eq!(code(&e), [op::PUSHBYTE, 1, op::SUBTRACT]);
    }

    #[test]
    fn debug_opcodes_are_dropped_without_breaking_the_window() {
        let mut e = enc();
        e.disable_debugging = true;
        e.op_getlocal2();
        e.op_debugline(7);
        e.op_increment_i();
        e.op_setlocal2();
        assert_eq!(code(&e), [op::INCLOCAL_I, 2]);
    }

    #[test]
    fn no_peephole_without_peep_hole() {
        let mut e = enc();
        e.peep_hole = false;
        e.op_pushbyte(1);
        e.op_subtract();
        assert_eq!(code(&e), [op::PUSHBYTE, 1, op::SUBTRACT]);
    }

    #[test]
    fn jumps_are_patched_in_pass_two() {
        // old code:  0 jump +4 (ends at 4) | 4 pushbyte 1 | 6 pushbyte 1 | 8 returnvoid (target)
        // new code:  0 jump +3 (ends at 4) | 4 pushbyte 1 | 6 dup         | 7 returnvoid
        let mut e = enc();
        e.start_method_body(0, 1, 1, 0, 1, 0, 9);
        e.method_bodies = Default::default();
        let run = |e: &mut Encoder| {
            e.start_exceptions(0);
            e.op_jump(4, 4);
            e.op_pushbyte(1);
            e.op_pushbyte(1);
            e.target(8);
            e.op_returnvoid();
            e.end_opcodes();
            e.end_exceptions();
        };
        run(&mut e);
        run(&mut e);
        assert_eq!(
            e.method_bodies.buf.as_bytes(),
            [
                8,
                op::JUMP,
                3,
                0,
                0,
                op::PUSHBYTE,
                1,
                op::DUP,
                op::RETURNVOID,
                0
            ]
        );
    }

    #[test]
    fn lookupswitch_offsets_are_patched() {
        // old code: 0 lookupswitch default=+9 count-1=0 case0=+9 | 8 nop | 9 returnvoid
        // (the switch table starts at old 5)
        let mut e = enc();
        e.start_method_body(0, 1, 1, 0, 1, 0, 10);
        e.method_bodies = Default::default();
        let run = |e: &mut Encoder| {
            e.start_exceptions(0);
            e.op_lookupswitch(9, &[9], 0, 5);
            e.op_nop();
            e.target(9);
            e.op_returnvoid();
            e.end_opcodes();
            e.end_exceptions();
        };
        run(&mut e);
        run(&mut e);
        assert_eq!(
            e.method_bodies.buf.as_bytes(),
            [
                10,
                op::LOOKUPSWITCH,
                9,
                0,
                0,
                0,
                9,
                0,
                0,
                op::NOP,
                op::RETURNVOID,
                0
            ]
        );
    }
}
