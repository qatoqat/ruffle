// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ActionBlockEmitter.java (regs)
//!
//! Owner: WP I4. Registers, temps, stack/scope depth, locals and globals, scope stack.
//!
//! ORDERING: mirrors ActionBlockEmitter's register and depth bookkeeping
//! (`allocateTemp`/`freeTemp` move `cur_locals`, `stack`/`scope` track
//! `max_stack`/`max_scope`, DESIGN.md §2.12); do not reorder.
//!
//! The `show_instructions` listing output is not ported.

use asc_sema::Cx;
use asc_sema::cx::NO_POS;
use asc_sema::idx::Atom;

use super::{AbcEmitter, InstrKind};

impl AbcEmitter {
    /// Temps are allocated from `max_locals` down to the fixed locals.
    /// Returns the temp's register less one (Java's "less this").
    // java: ActionBlockEmitter.java:1966 allocateTemp()
    pub fn allocate_temp(&mut self) -> i32 {
        let temp = self.cur_locals;
        self.cur_locals += 1;
        if self.cur_locals > self.max_locals {
            self.max_locals = self.cur_locals;
        }
        temp - 1 // less this
    }

    /// `kill` of temp `t` (adjusted for `this`).
    // java: ActionBlockEmitter.java:1982 Kill(int)
    pub fn kill(&mut self, t: i32) {
        let t = t + 1; // adjust for this
        self.op_kill(t);
    }

    /// `kill` of temp `t` (adjusted for `this`), then releases the top local.
    /// Java does not check that `t` is the last temp.
    // java: ActionBlockEmitter.java:1995 freeTemp(int)
    pub fn free_temp(&mut self, t: i32) {
        let t = t + 1; // adjust for this
        self.op_kill(t);
        self.cur_locals -= 1;
    }

    // java: ActionBlockEmitter.java:2010 getTempCount()
    pub fn get_temp_count(&mut self) -> i32 {
        self.cur_locals
    }

    /// Moves the operand stack depth by `size` and raises `max_stack`.
    // java: ActionBlockEmitter.java:2015 stack(int)
    pub fn stack(&mut self, size: i32) {
        self.cur_stack += size;
        if self.cur_stack > self.max_stack {
            self.max_stack = self.cur_stack;
        }
    }

    /// Moves the scope stack depth by `delta` and raises `max_scope`.
    // java: ActionBlockEmitter.java:2024 scope(int)
    pub fn scope(&mut self, delta: i32) {
        self.cur_scope += delta;
        if self.cur_scope > self.max_scope {
            self.max_scope = self.cur_scope;
        }
    }

    // java: ActionBlockEmitter.java:2036 saveStackDepth()
    pub fn save_stack_depth(&mut self) {
        self.stack_depth_stack.push(self.cur_stack);
        self.scope_depth_stack.push(self.cur_scope);
    }

    // java: ActionBlockEmitter.java:2042 restoreStackDepth()
    pub fn restore_stack_depth(&mut self) {
        self.cur_stack = self
            .stack_depth_stack
            .pop()
            .expect("asc: restoreStackDepth without saveStackDepth");
        self.cur_scope = self
            .scope_depth_stack
            .pop()
            .expect("asc: restoreStackDepth without saveStackDepth");
    }

    /// The current code offset. Java answers `-1` while `ab.code` is
    /// `null` (before the first `StartMethod`); no emitter method writes code
    /// then (it would throw), so the empty buffer's `0` is never observed.
    // java: ActionBlockEmitter.java:2055 getIP()
    pub fn get_ip(&mut self) -> i32 {
        self.ab.code.len() as i32
    }

    // java: ActionBlockEmitter.java:3845 GetGlobalScope()
    pub fn get_global_scope(&mut self, cx: &mut Cx) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_ip = self.get_ip();
        self.last_in = InstrKind::Push;

        self.op_getglobalscope();
    }

    // java: ActionBlockEmitter.java:3875 GetBaseObject(int)
    pub fn get_base_object(&mut self, cx: &mut Cx, scope_index: i32) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_ip = self.get_ip();
        self.last_in = InstrKind::Push;

        self.op_getscopeobject(scope_index);
    }

    /// Emits nothing.
    // java: ActionBlockEmitter.java:3901 GetScopeChain()
    pub fn get_scope_chain(&mut self, cx: &mut Cx) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_in = InstrKind::Other;
    }

    /// Emits nothing.
    // java: ActionBlockEmitter.java:3924 GetScopeOnTop()
    pub fn get_scope_on_top(&mut self, cx: &mut Cx) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_in = InstrKind::Other;
    }

    // java: ActionBlockEmitter.java:4862 LoadGlobal(int, int)
    pub fn load_global(&mut self, cx: &mut Cx, var_index: i32, type_id: i32) {
        let _ = type_id; // listing only
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_ip = self.get_ip();
        self.last_in = InstrKind::Push;

        self.op_getglobalscope();
        self.op_getslot(var_index + 1 /*1-rel*/);
    }

    /// Deprecated in asc: reports an internal error and emits nothing.
    // java: ActionBlockEmitter.java:4890 LoadGlobal(String)
    pub fn load_global_named(&mut self, cx: &mut Cx, name: Atom) {
        let _ = name; // listing only
        self.show_line_number();
        self.flush_debug_info(cx);

        cx.internal_error(NO_POS, "LoadGlobal(name) is deprecated");
    }

    // java: ActionBlockEmitter.java:4914 LoadRegister(int, int)
    pub fn load_register(&mut self, cx: &mut Cx, reg: i32, type_id: i32) {
        let _ = type_id; // listing only
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_ip = self.get_ip();
        self.last_in = InstrKind::Push;
        self.op_getlocal(reg);
    }

    // java: ActionBlockEmitter.java:4940 LoadThis()
    pub fn load_this(&mut self, cx: &mut Cx) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_ip = self.get_ip();
        self.last_in = InstrKind::Push;
        self.op_getlocal(0);
    }

    /// Not implemented in asc: reports an internal error and emits nothing.
    // java: ActionBlockEmitter.java:4966 LoadSuper()
    pub fn load_super(&mut self, cx: &mut Cx) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_ip = self.get_ip();
        cx.internal_error(NO_POS, "super expressions are not implemented");
        self.last_in = InstrKind::Push;
    }

    // java: ActionBlockEmitter.java:4992 LoadVar(int)
    pub fn load_var(&mut self, cx: &mut Cx, var_index: i32) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_ip = self.get_ip();

        self.op_getslot(var_index + 1 /*1 rel*/);

        // QUIRK: asc's own "ISSUE: this is broken. IKIND_push;"
        self.last_in = InstrKind::Other;
    }

    // java: ActionBlockEmitter.java:5298 NewActivation()
    pub fn new_activation(&mut self, cx: &mut Cx) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_in = InstrKind::Other;

        self.op_newactivation();
    }

    // java: ActionBlockEmitter.java:6020 StoreGlobal(int, int)
    pub fn store_global(&mut self, cx: &mut Cx, var_index: i32, type_id: i32) {
        let _ = type_id; // listing only
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_in = InstrKind::Other;

        self.op_getglobalscope();
        self.op_swap();
        self.op_setslot(var_index + 1);
    }

    /// Deprecated in asc: reports an internal error and emits nothing.
    // java: ActionBlockEmitter.java:6047 StoreGlobal(String)
    pub fn store_global_named(&mut self, cx: &mut Cx, name: Atom) {
        let _ = name; // listing only
        self.show_line_number();
        self.flush_debug_info(cx);

        cx.internal_error(NO_POS, "StoreGlobal(name) is deprecated");
    }

    // java: ActionBlockEmitter.java:6080 StoreRegister(int, int, String)
    pub fn store_register(&mut self, cx: &mut Cx, reg: i32, ty: i32, var_name: Atom) {
        let _ = (ty, var_name); // listing only
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_in = InstrKind::Other;

        self.op_setlocal(reg);
    }

    // java: ActionBlockEmitter.java:6106 HasNext(int, int)
    pub fn has_next(&mut self, cx: &mut Cx, object_register: i32, index_register: i32) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_in = InstrKind::Other;

        self.op_hasnext2(object_register, index_register);
    }

    // java: ActionBlockEmitter.java:6132 StoreVar(int)
    pub fn store_var(&mut self, cx: &mut Cx, var_index: i32) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_in = InstrKind::Other;

        self.op_setslot(var_index + 1);
    }

    /// Moves the object on top of the stack onto the scope stack. Java does
    /// not touch `last_in` here.
    // java: ActionBlockEmitter.java:6405 PushScope()
    pub fn push_scope(&mut self, cx: &mut Cx) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.op_pushscope();

        self.last_ip = self.get_ip();
    }

    // java: ActionBlockEmitter.java:6432 PushWith()
    pub fn push_with(&mut self, cx: &mut Cx) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.op_pushwith();

        self.last_ip = self.get_ip();
    }

    // java: ActionBlockEmitter.java:6459 PopScope()
    pub fn pop_scope(&mut self, cx: &mut Cx) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.op_popscope();

        self.last_ip = self.get_ip();
    }

    /// Same code as `PopScope` (a `with` scope is popped with `popscope`).
    // java: ActionBlockEmitter.java:6482 PopWith()
    pub fn pop_with(&mut self, cx: &mut Cx) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.op_popscope();

        self.last_ip = self.get_ip();
    }
}

#[cfg(test)]
mod tests {
    use asc_abc::consts::op::*;

    use super::*;
    use crate::emitter::control::tests::session;

    #[test]
    fn temps_are_allocated_above_the_fixed_locals() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        em.cur_locals = 2;
        em.max_locals = 2;
        let t = em.allocate_temp();
        assert_eq!((t, em.cur_locals, em.max_locals), (1, 3, 3));
        em.kill(t);
        em.free_temp(t);
        assert_eq!((em.get_temp_count(), em.max_locals), (2, 3));
        assert_eq!(em.ab.code, [KILL, 2, KILL, 2]);
    }

    #[test]
    fn stack_and_scope_depths() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        em.load_this(&mut cx);
        assert_eq!(em.last_in, InstrKind::Push);
        em.push_scope(&mut cx);
        em.save_stack_depth();
        em.get_global_scope(&mut cx);
        em.push_with(&mut cx);
        em.load_register(&mut cx, 5, 0);
        assert_eq!((em.cur_stack, em.cur_scope), (1, 2));
        em.restore_stack_depth();
        assert_eq!((em.cur_stack, em.cur_scope), (0, 1));
        em.pop_with(&mut cx);
        em.pop_scope(&mut cx);
        assert_eq!((em.max_stack, em.max_scope, em.cur_scope), (1, 2, -1));
        #[rustfmt::skip]
        assert_eq!(em.ab.code, [
            GETLOCAL0, PUSHSCOPE, GETGLOBALSCOPE, PUSHWITH, GETLOCAL, 5, POPSCOPE, POPSCOPE,
        ]);
        assert_eq!(em.last_ip, 8);
    }

    #[test]
    fn globals_vars_and_registers() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        em.load_global(&mut cx, 0, 0);
        em.store_global(&mut cx, 1, 0);
        em.get_base_object(&mut cx, 2);
        em.load_var(&mut cx, 3);
        assert_eq!(em.last_in, InstrKind::Other);
        em.store_var(&mut cx, 4);
        em.store_register(&mut cx, 1, 0, Atom::EMPTY);
        em.new_activation(&mut cx);
        em.has_next(&mut cx, 1, 2);
        em.get_scope_chain(&mut cx);
        em.get_scope_on_top(&mut cx);
        #[rustfmt::skip]
        assert_eq!(em.ab.code, [
            GETGLOBALSCOPE, GETSLOT, 1,
            GETGLOBALSCOPE, SWAP, SETSLOT, 2,
            GETSCOPEOBJECT, 2, GETSLOT, 4, SETSLOT, 5, SETLOCAL1,
            NEWACTIVATION, HASNEXT2, 1, 2,
        ]);
    }

    #[test]
    fn deprecated_and_unimplemented_report_internal_errors() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        em.load_global_named(&mut cx, Atom::EMPTY);
        em.store_global_named(&mut cx, Atom::EMPTY);
        em.load_super(&mut cx);
        assert_eq!(cx.error_count(), 3);
        assert!(em.ab.code.is_empty());
        assert_eq!(em.last_in, InstrKind::Push);
    }
}
