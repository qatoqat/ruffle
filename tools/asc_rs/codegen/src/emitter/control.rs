// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ActionBlockEmitter.java (control)
//!
//! Owner: WP I4. Jumps, loops, switch and their patch stacks.
//!
//! ORDERING: mirrors ActionBlockEmitter's jump layout (DESIGN.md §2.12): the
//! `if_addrs`/`else_addrs`/`loopbegin_addrs`/`break_addrs`/`continue_addrs`/
//! `case_addrs` stacks hold the offset of each placeholder `s24` operand
//! (`getIP() - 3` right after the jump), and every patch writes
//! `target - at + 1 - 4` there; do not reorder.
//!
//! The `show_instructions`/`show_bytecode` listing output is not ported.

use asc_sema::Cx;
use asc_sema::runtime::{
    IF_EQ, IF_FALSE, IF_GE, IF_GT, IF_LE, IF_LT, IF_NE, IF_NGE, IF_NGT, IF_NLE, IF_NLT,
    IF_STRICTEQ, IF_STRICTNE, IF_TRUE, TYPE_VOID,
};

use super::{AbcEmitter, InstrKind};
use crate::factory;

impl AbcEmitter {
    /// `ab.code.set(at, (byte) offset)` and the next two bytes: patches the
    /// little-endian `s24` operand at `at`.
    // java: n/a — the three `ab.code.set(index + k, (byte) (offset >> 8k))` lines of every Patch* (e.g. ActionBlockEmitter.java:5394)
    pub(super) fn patch_s24(&mut self, at: i32, offset: i32) {
        let at = usize::try_from(at).expect("asc: patch of a negative code offset");
        self.ab.code[at] = offset as u8;
        self.ab.code[at + 1] = (offset >> 8) as u8;
        self.ab.code[at + 2] = (offset >> 16) as u8;
    }

    /// The conditional branch of `kind` with `offset`; an unknown kind
    /// (e.g. `IF_lti`/`IF_gei`) writes nothing, as Java's `default: break;`.
    // java: n/a — the `switch (kind)` shared by If(int) (ActionBlockEmitter.java:4262) and LoopEnd(int) (:5145)
    fn op_if_kind(&mut self, kind: i32, offset: i32) {
        match kind {
            IF_FALSE => self.op_iffalse(offset),
            IF_TRUE => self.op_iftrue(offset),
            IF_LT => self.op_iflt(offset),
            IF_LE => self.op_ifle(offset),
            IF_GT => self.op_ifgt(offset),
            IF_GE => self.op_ifge(offset),
            IF_EQ => self.op_ifeq(offset),
            IF_NE => self.op_ifne(offset),
            IF_STRICTEQ => self.op_ifstricteq(offset),
            IF_STRICTNE => self.op_ifstrictne(offset),
            IF_NLT => self.op_ifnlt(offset),
            IF_NLE => self.op_ifnle(offset),
            IF_NGT => self.op_ifngt(offset),
            IF_NGE => self.op_ifnge(offset),
            _ => {} // throw "invalid if kind";
        }
    }

    /// Pops the scopes above `exception_blocks[i]`'s (killing their temp
    /// registers), then, if that block has a `finally`, emits the call of
    /// the finally block (the "return address" index, a jump to patch and
    /// the return label). Returns the new `cur_scope_index`.
    // java: n/a — the loop body shared by Break(int) (ActionBlockEmitter.java:2132–2168) and Continue(int) (:2337–:2373)
    fn unwind_to_exception_block(
        &mut self,
        cx: &mut Cx,
        i: usize,
        mut cur_scope_index: i32,
        reg_offset: i32,
    ) -> i32 {
        let scope_index = self.exception_blocks[i].scope_index;
        while cur_scope_index > scope_index {
            // Pop off any scopes before calling the finally so we don't get
            // scope stack depth mismatches
            self.op_popscope();
            self.kill_scope_temp(cx, cur_scope_index, reg_offset);
            cur_scope_index -= 1;
        }

        if self.exception_blocks[i].has_finally {
            // Label as a kludge to keep the VM from discarding
            // these opcodes
            self.op_label();

            // Push the "return address" index
            let finally_index = self.exception_blocks[i].finally_addrs.len() as i32;
            self.op_pushbyte(finally_index);

            // Add a fixup to jump to the finally block
            self.op_jump();
            let ip = self.get_ip();
            self.exception_blocks[i].fixups.push(ip - 3);

            // dummy instruction to pop the "return address" index
            self.op_label();
            self.pop(cx);

            // Add a fixup to return here
            let ip = self.get_ip();
            self.exception_blocks[i].finally_addrs.push(ip);
            self.op_label();
        }
        cur_scope_index
    }

    /// `kill` of the temp register of scope `scope_index`'s builder, if any.
    // java: n/a — `int temp_reg = cx.scope(i).builder.temp_reg; if (temp_reg != -1) Kill(ab.code, temp_reg + reg_offset);` (ActionBlockEmitter.java:2140, :2173, :2345, :2378)
    fn kill_scope_temp(&mut self, cx: &mut Cx, scope_index: i32, reg_offset: i32) {
        let scope = cx.scope_at(scope_index);
        let bui = cx.sema.objects[scope]
            .builder
            .expect("asc: NPE: scope without a builder in Break/Continue");
        if let Some(temp_reg) = cx.sema.builders[bui].c.temp_reg {
            self.op_kill(temp_reg + reg_offset);
        }
    }

    /// Kills the loop's temps, unwinds the scopes and `finally` blocks
    /// between here and loop `loop_index`, then jumps to its end (patched by
    /// `PatchBreak`). A `break` to a label without a loop jumps nowhere.
    // java: ActionBlockEmitter.java:2107 Break(int)
    pub fn break_(&mut self, cx: &mut Cx, loop_index: i32) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_in = InstrKind::Other;

        let li = usize::try_from(loop_index).expect("asc: Break with a negative loop index");
        let break_temp_count = self.break_temp_count[li];
        let mut i = self.cur_locals - 1;
        while i >= break_temp_count {
            self.op_kill(i);
            i -= 1;
        }

        let break_scope_index = self.break_scope_depth[li] - 1;
        let reg_offset = self.get_register_offset(cx);

        let mut cur_scope_index = cx.get_scope_depth() as i32 - 1;
        let mut i = self.exception_blocks.len();
        while i > 0 && self.exception_blocks[i - 1].loop_index >= loop_index {
            cur_scope_index =
                self.unwind_to_exception_block(cx, i - 1, cur_scope_index, reg_offset);
            i -= 1;
        }

        while cur_scope_index > break_scope_index {
            self.op_popscope();
            self.kill_scope_temp(cx, cur_scope_index, reg_offset);
            cur_scope_index -= 1;
        }

        if li < self.break_addrs.len() {
            self.op_jump(); // this needs to get patched
            let ip = self.get_ip();
            self.break_addrs[li].push(ip - 3);
        } // Otherwise, it is a break and label without a loop. Do nothing
    }

    /// A `case` (or the first `default`) of the current switch: its address
    /// goes to `case_addrs` (and `default_addrs`). Consecutive case labels
    /// share one `label` opcode.
    // java: ActionBlockEmitter.java:2194 CaseLabel(boolean)
    pub fn case_label(&mut self, is_default: bool) {
        self.show_line_number();

        self.restore_stack_depth();
        self.save_stack_depth();

        let mut need_label = true;
        let ip = self.get_ip();
        let cases = self
            .case_addrs
            .last_mut()
            .expect("asc: CaseLabel outside a switch");
        if is_default {
            let seen = self
                .seen_default_case
                .last_mut()
                .expect("asc: CaseLabel outside a switch");
            if *seen == 0 {
                self.default_addrs.push(ip);
                cases.push(ip);
                *seen = 1;
            }
        } else {
            if cases.last() == Some(&(ip - 1)) {
                need_label = false;
            }
            cases.push(if need_label { ip } else { ip - 1 });
        }

        if need_label {
            self.op_label();
        }

        self.last_in = InstrKind::Other;
    }

    /// Like [`break_`](Self::break_) without killing temps; jumps to the
    /// loop's continue point (patched by `PatchContinue`).
    // java: ActionBlockEmitter.java:2312 Continue(int)
    pub fn continue_(&mut self, cx: &mut Cx, loop_index: i32) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_in = InstrKind::Other;

        // Java's `continue_scope_depth.get(loop_index)` throws for a negative
        // index, before the `loop_index >= 0` test below.
        let li = usize::try_from(loop_index).expect("asc: Continue with a negative loop index");
        let continue_scope_index = self.continue_scope_depth[li] - 1;
        let reg_offset = self.get_register_offset(cx);

        let mut cur_scope_index = cx.get_scope_depth() as i32 - 1;
        let mut i = self.exception_blocks.len();
        while i > 0 && self.exception_blocks[i - 1].loop_index >= loop_index {
            cur_scope_index =
                self.unwind_to_exception_block(cx, i - 1, cur_scope_index, reg_offset);
            i -= 1;
        }

        while cur_scope_index > continue_scope_index {
            self.op_popscope();
            self.kill_scope_temp(cx, cur_scope_index, reg_offset);
            cur_scope_index -= 1;
        }

        if li < self.continue_addrs.len() {
            self.op_jump(); // patch with PatchContinue()
            let ip = self.get_ip();
            self.continue_addrs[li].push(ip - 3);
        } // Otherwise, it is a continue and label without a loop. Do nothing
    }

    /// The jump over the else branch (patched by `PatchElse`).
    // java: ActionBlockEmitter.java:2973 Else()
    pub fn else_(&mut self, cx: &mut Cx) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.op_jump();
        let ip = self.get_ip();
        self.else_addrs.push(ip - 3);

        self.last_in = InstrKind::Other;
    }

    /// The conditional branch of `kind` (an `IF_*` constant) to patch with
    /// `PatchIf`; saves the stack depth for it.
    // java: ActionBlockEmitter.java:4216 If(int)
    pub fn if_(&mut self, cx: &mut Cx, kind: i32) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.op_if_kind(kind, 0);

        let ip = self.get_ip();
        self.if_addrs.push(ip - 3);

        self.save_stack_depth();

        self.last_in = InstrKind::Other;
    }

    /// Opens a labeled statement as a loop with break and (unused) continue
    /// stacks, so the loop indices stay in step.
    // java: ActionBlockEmitter.java:5021 LabelStatementBegin()
    pub fn label_statement_begin(&mut self, cx: &mut Cx) {
        let depth = cx.get_scope_depth() as i32;
        self.break_addrs.push(Vec::new());
        self.break_scope_depth.push(depth);
        self.break_temp_count.push(self.cur_locals);

        // These will never be used, but add because the loop_index for continues
        // as well as breaks were calculated with the LabelStatement incrementing the loop_index
        // so if we don't add these, we get badness later.
        self.continue_addrs.push(Vec::new());
        self.continue_scope_depth.push(depth);
    }

    // java: ActionBlockEmitter.java:5034 LabelStatementEnd(int)
    pub fn label_statement_end(&mut self, cx: &mut Cx, loop_index: i32) {
        self.patch_break(cx, loop_index);
        self.patch_continue(cx, loop_index);
    }

    /// Opens a loop: break/continue stacks, the jump to the condition
    /// (patched by `PatchLoopBegin`) and the loop body's `label`. Does not
    /// flush the debug info: the first statement of the body does, so the
    /// debugger stops on each iteration.
    // java: ActionBlockEmitter.java:5047 LoopBegin()
    pub fn loop_begin(&mut self, cx: &mut Cx) {
        self.show_line_number();

        let depth = cx.get_scope_depth() as i32;
        self.break_addrs.push(Vec::new());
        self.break_scope_depth.push(depth);
        self.break_temp_count.push(self.cur_locals);

        self.continue_addrs.push(Vec::new());
        self.continue_scope_depth.push(depth);

        self.op_jump();
        let ip = self.get_ip();
        self.loopbegin_addrs.push(ip - 3);

        self.op_label();

        self.last_in = InstrKind::Other;
    }

    /// The backward conditional branch of `kind` to the loop body's label.
    // java: ActionBlockEmitter.java:5082 LoopEnd(int)
    pub fn loop_end(&mut self, cx: &mut Cx, kind: i32) {
        self.show_line_number();
        self.flush_debug_info(cx);

        let addr = self.get_ip();
        let begin = *self
            .loopbegin_addrs
            .last()
            .expect("asc: LoopEnd without LoopBegin");
        let offset = begin - addr + 2 - 3;

        self.op_if_kind(kind, offset);

        self.loopbegin_addrs.pop();
        self.last_in = InstrKind::Other;
    }

    /// Points every `break` of the innermost loop at the current address.
    /// `loop_index` is only listed (Java asserts it is the innermost).
    // java: ActionBlockEmitter.java:5373 PatchBreak(int)
    pub fn patch_break(&mut self, cx: &mut Cx, loop_index: i32) {
        let _ = loop_index;
        self.show_line_number();
        self.flush_debug_info(cx);

        // ASSERT(loop_index==break_addrs.size()-1);

        let target = self.get_ip();
        let mut break_addr = self
            .break_addrs
            .pop()
            .expect("asc: PatchBreak without a loop");
        while let Some(break_index) = break_addr.pop() {
            let offset = target - break_index + 1 - 4;
            self.patch_s24(break_index, offset);
        }
        self.break_scope_depth.pop();
        self.break_temp_count.pop();
        self.last_in = InstrKind::Other;
    }

    /// Points every `continue` of the innermost loop at the current address.
    // java: ActionBlockEmitter.java:5416 PatchContinue(int)
    pub fn patch_continue(&mut self, cx: &mut Cx, loop_index: i32) {
        let _ = loop_index;
        self.show_line_number();
        self.flush_debug_info(cx);

        // ASSERT(loop_index==continue_addrs.size()-1);

        let target = self.get_ip();
        let mut continue_addr = self
            .continue_addrs
            .pop()
            .expect("asc: PatchContinue without a loop");
        while let Some(continue_index) = continue_addr.pop() {
            let offset = target - continue_index + 1 - 4;
            self.patch_s24(continue_index, offset);
        }
        self.continue_scope_depth.pop();
        self.last_in = InstrKind::Other;
    }

    // java: ActionBlockEmitter.java:5458 PatchElse(int)
    pub fn patch_else(&mut self, cx: &mut Cx, target: i32) {
        self.show_line_number();
        self.flush_debug_info(cx);

        let else_index = self.else_addrs.pop().expect("asc: PatchElse without Else");
        let offset = target - else_index + 1 - 4;

        self.patch_s24(else_index, offset);
        self.last_in = InstrKind::Other;
    }

    /// Restores the stack depth saved by `If` and patches its branch.
    // java: ActionBlockEmitter.java:5488 PatchIf(int)
    pub fn patch_if(&mut self, cx: &mut Cx, target: i32) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.restore_stack_depth();

        let if_index = self.if_addrs.pop().expect("asc: PatchIf without If");

        let offset = target - if_index + 1 - 4;
        self.patch_s24(if_index, offset);

        self.last_in = InstrKind::Other;
    }

    /// Points the loop's initial jump at the condition. The address stays on
    /// `loopbegin_addrs` for `LoopEnd`.
    // java: ActionBlockEmitter.java:5525 PatchLoopBegin(int)
    pub fn patch_loop_begin(&mut self, cx: &mut Cx, target: i32) {
        self.show_line_number();
        self.flush_debug_info(cx);

        let loopbegin_index = *self
            .loopbegin_addrs
            .last()
            .expect("asc: PatchLoopBegin without LoopBegin");
        let offset = target - loopbegin_index + 1 - 4;

        self.patch_s24(loopbegin_index, offset);
        self.last_in = InstrKind::Other;
    }

    /// Points the switch's initial jump at `addr` (the case-index code).
    // java: ActionBlockEmitter.java:5559 PatchSwitchBegin(int)
    pub fn patch_switch_begin(&mut self, cx: &mut Cx, addr: i32) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.restore_stack_depth();

        let switchbegin_index = self
            .switchbegin_addrs
            .pop()
            .expect("asc: PatchSwitchBegin without SwitchBegin");
        let offset = addr - switchbegin_index + 1 - 4;
        self.patch_s24(switchbegin_index, offset);
        self.last_in = InstrKind::Other;
        self.seen_default_case.pop();
    }

    /// `pushshort index`. Java leaves `last_in` alone.
    // java: ActionBlockEmitter.java:5706 PushCaseIndex(int)
    pub fn push_case_index(&mut self, cx: &mut Cx, index: i32) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.op_pushshort(index);
    }

    /// `returnvoid` for `TYPE_void`, else `returnvalue`.
    // java: ActionBlockEmitter.java:5990 Return(int)
    pub fn return_(&mut self, cx: &mut Cx, type_id: i32) {
        self.show_line_number();
        self.flush_debug_info(cx);

        if type_id == TYPE_VOID {
            self.op_returnvoid();
        } else {
            self.op_returnvalue();
        }
        self.last_in = InstrKind::Other;
    }

    /// Opens a switch: case/default/break/continue stacks (continue only to
    /// keep nested loop indices in step), and the jump to the case-index code
    /// (patched by `PatchSwitchBegin`). Does not flush the debug info.
    // java: ActionBlockEmitter.java:6158 SwitchBegin()
    pub fn switch_begin(&mut self, cx: &mut Cx) {
        self.show_line_number();

        let depth = cx.get_scope_depth() as i32;
        self.seen_default_case.push(0);
        self.case_addrs.push(Vec::new());
        self.break_addrs.push(Vec::new());
        self.break_scope_depth.push(depth);
        self.break_temp_count.push(self.cur_locals);
        self.continue_addrs.push(Vec::new());
        self.continue_scope_depth.push(depth);
        // Even though switches do not have continues, this is
        // to keep the loop index of nested loops synchronized
        // with this vector.

        self.op_jump();
        let ip = self.get_ip();
        self.switchbegin_addrs.push(ip - 3);

        self.save_stack_depth();

        self.last_in = InstrKind::Other;
    }

    /// The `lookupswitch` over the case index on the stack: the default,
    /// then every case (the default is also a case). Continues inside the
    /// switch move to the enclosing loop.
    // java: ActionBlockEmitter.java:6197 SwitchTable()
    pub fn switch_table(&mut self, cx: &mut Cx) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_in = InstrKind::Other;

        let start = self.get_ip();
        self.op_lookupswitch(); // rework to fit avm+ semantics

        let default_addr = self
            .default_addrs
            .pop()
            .expect("asc: SwitchTable without a default case");
        factory::int24(&mut self.ab.code, default_addr - start);

        let case_addr = self
            .case_addrs
            .pop()
            .expect("asc: SwitchTable without SwitchBegin");
        factory::int(&mut self.ab.code, case_addr.len() as i64 - 1);

        for &addr in &case_addr {
            factory::int24(&mut self.ab.code, addr - start);
        }

        // We push a continue_addrs to keep the loop index stacks synchronized.
        // But switch doesn't support continue, so copy any continues up to the
        // surrounding loop.
        let switch_continues = self
            .continue_addrs
            .pop()
            .expect("asc: SwitchTable without SwitchBegin");
        if let Some(outer_continues) = self.continue_addrs.last_mut() {
            outer_continues.extend(switch_continues);
        }
        self.continue_scope_depth.pop();
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::PathBuf;

    use asc_abc::consts::op::*;
    use asc_sema::builder::{Builder, BuilderKind, GlobalB};
    use asc_sema::idx::{Atom, FileId};
    use asc_sema::object;
    use asc_sema::runtime::{IF_FALSE, IF_LTI, IF_TRUE, TYPE_INT, TYPE_VOID};
    use asc_sema::session::{Options, Session};

    use super::*;

    pub(crate) fn session() -> (Session, FileId) {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("t.as"));
        (sess, f)
    }

    /// Pushes a scope object whose builder is `kind`, with `temp_reg`.
    pub(crate) fn push_scope(cx: &mut Cx, kind: BuilderKind, temp_reg: Option<i32>) {
        let ob = object::new_plain(cx.sema);
        let mut b = Builder::new(kind);
        b.c.temp_reg = temp_reg;
        let bui = cx.sema.new_builder(b);
        cx.sema.objects[ob].builder = Some(bui);
        cx.push_scope(ob);
    }

    #[test]
    fn if_else_patches_both_jumps() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        em.op_pushtrue();
        em.if_(&mut cx, IF_FALSE);
        assert_eq!((em.if_addrs.clone(), em.cur_stack), (vec![2], 0));
        em.op_pushnull();
        em.op_pop();
        em.else_(&mut cx);
        let ip = em.get_ip();
        em.patch_if(&mut cx, ip);
        em.op_pushnull();
        em.op_pop();
        let ip = em.get_ip();
        em.patch_else(&mut cx, ip);
        #[rustfmt::skip]
        assert_eq!(em.ab.code, [
            PUSHTRUE, IFFALSE, 6, 0, 0, PUSHNULL, POP, JUMP, 2, 0, 0, PUSHNULL, POP,
        ]);
        assert!(em.if_addrs.is_empty() && em.else_addrs.is_empty());
        assert_eq!((em.cur_stack, em.max_stack), (0, 1));
        assert_eq!(em.last_in, InstrKind::Other);
    }

    #[test]
    fn unknown_if_kind_writes_nothing_but_records_an_address() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        em.op_pushtrue();
        em.op_pushtrue();
        em.op_pushtrue();
        em.op_pushtrue();
        em.if_(&mut cx, IF_LTI);
        assert_eq!(em.ab.code.len(), 4);
        assert_eq!(em.if_addrs, [1]);
    }

    #[test]
    fn while_loop_layout() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        em.loop_begin(&mut cx);
        em.break_(&mut cx, 0);
        em.patch_continue(&mut cx, 0);
        let ip = em.get_ip();
        em.patch_loop_begin(&mut cx, ip);
        em.op_pushtrue();
        em.loop_end(&mut cx, IF_TRUE);
        em.patch_break(&mut cx, 0);
        #[rustfmt::skip]
        assert_eq!(em.ab.code, [
            JUMP, 5, 0, 0, LABEL,
            JUMP, 5, 0, 0,
            PUSHTRUE, IFTRUE, 0xF6, 0xFF, 0xFF,
        ]);
        assert!(em.loopbegin_addrs.is_empty() && em.break_addrs.is_empty());
        assert!(em.continue_addrs.is_empty() && em.break_temp_count.is_empty());
        assert!(em.break_scope_depth.is_empty() && em.continue_scope_depth.is_empty());
    }

    #[test]
    fn break_kills_temps_pops_scopes_and_calls_finally() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        push_scope(&mut cx, BuilderKind::Global(GlobalB::default()), None);
        em.cur_locals = 1;
        em.loop_begin(&mut cx);
        em.cur_locals = 3;
        // A `with` scope (temp 4, no register offset of its own).
        push_scope(&mut cx, BuilderKind::With, Some(4));
        em.try_(&mut cx, true);
        assert_eq!(em.exception_blocks[0].loop_index, 0);
        assert_eq!(em.exception_blocks[0].scope_index, 1);
        em.break_(&mut cx, 0);
        #[rustfmt::skip]
        assert_eq!(em.ab.code, [
            JUMP, 0, 0, 0, LABEL,
            KILL, 2, KILL, 1,
            LABEL, PUSHBYTE, 0, JUMP, 0, 0, 0, LABEL, POP, LABEL,
            POPSCOPE, KILL, 4,
            JUMP, 0, 0, 0,
        ]);
        assert_eq!(em.exception_blocks[0].fixups, [13]);
        assert_eq!(em.exception_blocks[0].finally_addrs, [18]);
        assert_eq!(em.break_addrs, [vec![23]]);
        assert_eq!(em.cur_scope, -1);
    }

    #[test]
    fn continue_without_loop_and_label_statements() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        em.label_statement_begin(&mut cx);
        em.continue_(&mut cx, 0);
        em.break_(&mut cx, 0);
        em.label_statement_end(&mut cx, 0);
        // continue: JUMP → 8 (offset 4); break: JUMP → 8 (offset 0).
        assert_eq!(em.ab.code, [JUMP, 4, 0, 0, JUMP, 0, 0, 0]);
        assert!(em.break_addrs.is_empty() && em.continue_addrs.is_empty());
    }

    #[test]
    fn switch_layout() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        em.loop_begin(&mut cx); // 0..5
        em.switch_begin(&mut cx); // 5..9
        em.case_label(false); // label @9
        em.case_label(false); // shares @9
        em.continue_(&mut cx, 1); // a `continue` at the switch's index: JUMP @10
        em.case_label(true); // label @14
        em.case_label(true); // a second default is ignored
        let ip = em.get_ip();
        em.patch_switch_begin(&mut cx, ip);
        em.push_case_index(&mut cx, 1);
        em.switch_table(&mut cx);
        em.patch_break(&mut cx, 1);
        #[rustfmt::skip]
        assert_eq!(em.ab.code, [
            JUMP, 0, 0, 0, LABEL, // (the loop's condition is never patched here)
            JUMP, 7, 0, 0,
            LABEL, JUMP, 0, 0, 0, LABEL, LABEL,
            PUSHSHORT, 1,
            LOOKUPSWITCH, 0xFC, 0xFF, 0xFF, 2, 0xF7, 0xFF, 0xFF, 0xF7, 0xFF, 0xFF, 0xFC, 0xFF, 0xFF,
        ]);
        // The switch's continue moved to the loop.
        assert_eq!(em.continue_addrs, [vec![11]]);
        assert!(em.case_addrs.is_empty() && em.default_addrs.is_empty());
        assert!(em.seen_default_case.is_empty() && em.switchbegin_addrs.is_empty());
        assert_eq!(em.stack_depth_stack.len(), 0);
    }

    #[test]
    fn return_kinds() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        em.return_(&mut cx, TYPE_VOID);
        em.op_pushnull();
        em.return_(&mut cx, TYPE_INT);
        assert_eq!(em.ab.code, [RETURNVOID, PUSHNULL, RETURNVALUE]);
        assert_eq!(em.cur_stack, 0);
    }
}
