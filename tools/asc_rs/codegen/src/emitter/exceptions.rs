// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ActionBlockEmitter.java (exceptions)
//!
//! Owner: WP I4. Try/catch/finally.
//!
//! ORDERING: mirrors ActionBlockEmitter's `exceptionBlocks` stack: each
//! `Catch` appends one exception_table entry (from, to, target, type, name;
//! the type's and name's multinames are added to the pool in that order), and
//! a `finally` is "called" by pushing a return index, jumping to the finally
//! block, and returning through the `lookupswitch` that `FinallyClauseEnd`
//! writes; do not reorder.
//!
//! The `show_instructions`/`show_bytecode` listing output is not ported.

use asc_sema::Cx;
use asc_sema::types::TypeId;
use asc_sema::value::QName;

use super::{AbcEmitter, ExceptionBlock, InstrKind};
use crate::factory;

impl AbcEmitter {
    /// Opens an exception block at the current address, recording the
    /// scope depth and the innermost loop for `Break`/`Continue`.
    // java: ActionBlockEmitter.java:3947 Try(boolean)
    pub fn try_(&mut self, cx: &mut Cx, has_finally: bool) {
        self.show_line_number();

        let exception_block = ExceptionBlock {
            try_start: self.get_ip(),
            has_finally,
            scope_index: cx.get_scope_depth() as i32 - 1,
            loop_index: self.break_addrs.len() as i32 - 1,
            ..ExceptionBlock::default()
        };
        self.exception_blocks.push(exception_block);

        self.last_in = InstrKind::Other;

        self.flush_debug_info(cx);
    }

    /// Ends the protected range and records the locals in use.
    // java: ActionBlockEmitter.java:3974 CatchClausesBegin()
    pub fn catch_clauses_begin(&mut self, cx: &mut Cx) {
        self.show_line_number();

        let ip = self.get_ip();
        let cur_locals = self.cur_locals;
        let exception_block = self
            .exception_blocks
            .last_mut()
            .expect("asc: CatchClausesBegin without Try");
        exception_block.try_end = ip;
        exception_block.cur_locals = cur_locals;

        self.last_in = InstrKind::Other;

        self.flush_debug_info(cx);
    }

    /// Patches the pending jumps (the end of the try block, the end of each
    /// catch, and the finally calls so far) to the current address.
    // java: ActionBlockEmitter.java:3998 CatchClausesEnd()
    pub fn catch_clauses_end(&mut self, cx: &mut Cx) {
        self.show_line_number();

        let target = self.get_ip();

        // Patch end of try block to jump around catch clauses
        let n = self.exception_blocks.len();
        let block = n.checked_sub(1).expect("asc: CatchClausesEnd without Try");
        while let Some(jump_index) = self.exception_blocks[block].fixups.pop() {
            let offset = target - jump_index + 1 - 4;
            self.patch_s24(jump_index, offset);
        }

        self.last_in = InstrKind::Other;

        self.flush_debug_info(cx);
    }

    /// Calls the enclosing `finally` blocks, innermost first: all of them
    /// (`num_finallys == -1`, for `return`) or the first `num_finallys`
    /// (`throw` calls only the closest). Also raises each block's
    /// `cur_locals` to the current one.
    // java: ActionBlockEmitter.java:4039 CallFinally(int)
    pub fn call_finally(&mut self, cx: &mut Cx, num_finallys: i32) {
        self.show_line_number();
        self.flush_debug_info(cx);

        // Need to invoke every finally block between the return and the function
        let mut finallys_invoked = 0;
        let mut i = self.exception_blocks.len();
        while i > 0 {
            let b = i - 1;
            if self.cur_locals > self.exception_blocks[b].cur_locals {
                self.exception_blocks[b].cur_locals = self.cur_locals;
            }

            if self.exception_blocks[b].has_finally {
                // Push the "return address" index
                let finally_index = self.exception_blocks[b].finally_addrs.len() as i32;
                self.op_pushbyte(finally_index);

                // Add a fixup to jump to the finally block
                self.op_jump();
                let ip = self.get_ip();
                self.exception_blocks[b].fixups.push(ip - 3);

                // Will never run, but will satisfy the verifiers need for matching stack depths
                self.op_label();
                self.pop(cx);

                // Add a fixup to return here
                let ip = self.get_ip();
                self.exception_blocks[b].finally_addrs.push(ip);
                self.op_label();

                finallys_invoked += 1;
                if finallys_invoked == num_finallys {
                    break;
                }
            }
            i -= 1;
        }
        self.last_in = InstrKind::Other;
    }

    /// Swaps `cur_locals` with the block's saved count, so the finally block
    /// does not reuse a catch block's locals; `FinallyClauseEnd` restores it.
    // java: ActionBlockEmitter.java:4090 FinallyClauseBegin()
    pub fn finally_clause_begin(&mut self) {
        let exblock = self
            .exception_blocks
            .last_mut()
            .expect("asc: FinallyClauseBegin without Try");
        std::mem::swap(&mut exblock.cur_locals, &mut self.cur_locals);
    }

    /// The finally block's return: a `lookupswitch` over the return index
    /// to every call site (the default falls through to the next
    /// instruction); then restores `cur_locals` and closes the block.
    // java: ActionBlockEmitter.java:4102 FinallyClauseEnd()
    pub fn finally_clause_end(&mut self, cx: &mut Cx) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_in = InstrKind::Other;

        let fixups = self
            .exception_blocks
            .last()
            .expect("asc: FinallyClauseEnd without Try")
            .finally_addrs
            .clone();
        if !fixups.is_empty() {
            let start = self.get_ip();
            self.op_lookupswitch(); // rework to fit avm+ semantics

            // This will be fixed up with end of switch
            factory::int24(&mut self.ab.code, 0);

            factory::int(&mut self.ab.code, fixups.len() as i64 - 1);

            for &fixup in &fixups {
                factory::int24(&mut self.ab.code, fixup - start);
            }

            // Fixup default to jump to here
            let offset = self.get_ip() - start;
            self.patch_s24(start + 1, offset);
        }

        // restore the cur_locals, and remove the exception block
        let block = self
            .exception_blocks
            .pop()
            .expect("asc: FinallyClauseEnd without Try");
        self.cur_locals = block.cur_locals;
    }

    /// A catch clause: the jump from the previous clause to the end of the
    /// catch clauses, and the exception_table entry `(try_start, try_end,
    /// here, type, name)`. `name` is `None` for a catch without a parameter
    /// (Java's `null`, name index 0). The exception arrives on the stack.
    // java: ActionBlockEmitter.java:4150 Catch(TypeValue, QName)
    pub fn catch(&mut self, cx: &mut Cx, ty: Option<TypeId>, name: Option<&QName>) {
        self.show_line_number();
        self.flush_debug_info(cx);

        // Add a jump to the end of catch clauses
        let block = self
            .exception_blocks
            .len()
            .checked_sub(1)
            .expect("asc: Catch without Try");
        self.op_jump();
        let ip = self.get_ip();
        self.exception_blocks[block].fixups.push(ip - 3);

        // Add to exception_table
        let (try_start, try_end) = {
            let b = &self.exception_blocks[block];
            (b.try_start, b.try_end)
        };
        factory::int(&mut self.ab.exception_table, i64::from(try_start));
        factory::int(&mut self.ab.exception_table, i64::from(try_end));
        let ip = self.get_ip();
        factory::int(&mut self.ab.exception_table, i64::from(ip));

        let ty = ty.expect("asc: NPE: Catch without a type");
        let bui = cx.sema.objects[ty.obj()]
            .builder
            .expect("asc: NPE: catch type without a builder");
        // `addClassName(null)` is 0.
        let class_index = match cx.sema.builders[bui].c.classname.clone() {
            Some(classname) => self.add_class_name(cx, &classname),
            None => 0,
        };
        factory::int(&mut self.ab.exception_table, i64::from(class_index));

        // what to use instead of addClassName
        let name_index = match name {
            Some(name) => self.add_class_name(cx, name),
            None => 0,
        };
        factory::int(&mut self.ab.exception_table, i64::from(name_index));

        self.stack(1); // ex received on stack:

        self.ab.exception_count += 1;

        self.last_in = InstrKind::Other;
    }

    // java: ActionBlockEmitter.java:4190 Throw()
    pub fn throw(&mut self, cx: &mut Cx) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.op_throw();

        self.last_in = InstrKind::Other;
    }

    // java: ActionBlockEmitter.java:5323 NewCatch(int)
    pub fn new_catch(&mut self, cx: &mut Cx, index: i32) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_in = InstrKind::Other;

        self.op_newcatch(index);
    }
}

#[cfg(test)]
mod tests {
    use asc_abc::consts::op::*;
    use asc_sema::builder::{Builder, BuilderKind};
    use asc_sema::idx::Atom;

    use super::*;
    use crate::emitter::control::tests::session;

    #[test]
    fn try_catch_layout_and_exception_table() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);

        // A catch type whose builder names it `Error`.
        let ty = cx.object_type();
        let public = cx.public_namespace();
        let error = cx.atoms.intern("Error");
        let mut b = Builder::new(BuilderKind::Ordinary);
        b.c.classname = Some(QName::new(Some(public), error));
        let bui = cx.sema.new_builder(b);
        cx.sema.objects[ty.obj()].builder = Some(bui);
        let e = QName::new(Some(public), cx.atoms.intern("e"));

        em.try_(&mut cx, false);
        em.op_pushnull();
        em.op_pop();
        em.catch_clauses_begin(&mut cx);
        em.catch(&mut cx, Some(ty), Some(&e));
        assert_eq!(em.cur_stack, 1);
        em.op_pop();
        em.catch(&mut cx, Some(ty), None);
        em.op_pop();
        em.catch_clauses_end(&mut cx);
        em.finally_clause_begin();
        em.finally_clause_end(&mut cx);

        #[rustfmt::skip]
        assert_eq!(em.ab.code, [
            PUSHNULL, POP,
            JUMP, 6, 0, 0, POP,
            JUMP, 1, 0, 0, POP,
        ]);
        let error_mn = em.add_class_name(&mut cx, &QName::new(Some(public), error)) as u8;
        let e_mn = em.add_class_name(&mut cx, &e) as u8;
        assert_ne!(error_mn, e_mn);
        assert_eq!(
            em.ab.exception_table,
            [0, 2, 6, error_mn, e_mn, 0, 2, 11, error_mn, 0]
        );
        assert_eq!(em.ab.exception_count, 2);
        assert!(em.exception_blocks.is_empty());
    }

    #[test]
    fn call_finally_and_the_return_switch() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        em.cur_locals = 1;
        em.try_(&mut cx, true);
        em.cur_locals = 2;
        em.call_finally(&mut cx, -1);
        assert_eq!(em.exception_blocks[0].cur_locals, 2);
        em.catch_clauses_begin(&mut cx);
        em.catch_clauses_end(&mut cx);
        // A catch block used more locals; the finally block starts below them.
        em.cur_locals = 3;
        em.finally_clause_begin();
        assert_eq!(em.cur_locals, 2);
        em.finally_clause_end(&mut cx);
        assert_eq!(em.cur_locals, 3);
        #[rustfmt::skip]
        assert_eq!(em.ab.code, [
            PUSHBYTE, 0, JUMP, 3, 0, 0, LABEL, POP, LABEL,
            LOOKUPSWITCH, 8, 0, 0, 0, 0xFF, 0xFF, 0xFF,
        ]);
        assert!(em.exception_blocks.is_empty());
    }

    #[test]
    fn call_finally_stops_after_num_finallys() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        em.try_(&mut cx, true);
        em.try_(&mut cx, false);
        em.try_(&mut cx, true);
        em.call_finally(&mut cx, 1);
        assert_eq!(em.exception_blocks[2].finally_addrs.len(), 1);
        assert!(em.exception_blocks[0].finally_addrs.is_empty());
        em.call_finally(&mut cx, -1);
        assert_eq!(em.exception_blocks[2].finally_addrs.len(), 2);
        assert_eq!(em.exception_blocks[0].finally_addrs.len(), 1);
        // The second call pushes return index 1 for the inner block.
        assert_eq!(em.ab.code[9..11], [PUSHBYTE, 1]);
    }

    #[test]
    fn throw_and_new_catch() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        em.new_catch(&mut cx, 0);
        em.throw(&mut cx);
        assert_eq!(em.ab.code, [NEWCATCH, 0, THROW]);
        assert_eq!((em.cur_stack, em.max_stack), (0, 1));
    }
}
