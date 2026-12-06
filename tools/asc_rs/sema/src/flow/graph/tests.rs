// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Unit tests for the FlowGraphEmitter port. Each scenario replays the
//! emitter calls FlowAnalyzer makes for a small AS3 construct; the expected
//! graphs were traced by hand from FlowGraphEmitter.java.

use std::path::PathBuf;

use asc_syntax::ast::{NodeKind, Selector, SetExpression};
use asc_syntax::token::TokenKind;

use super::*;
use crate::flow::bitset;
use crate::idx::{FileId, RefId, SlotId};
use crate::namespace::NsId;
use crate::session::{Options, Session};
use crate::slot::Slot;

fn session() -> (Session, FileId) {
    let mut sess = Session::new(Options::default());
    let f = sess.add_file(PathBuf::from("a.as"));
    (sess, f)
}

/// A reference `x` bound to a fresh variable slot without defs.
fn var_ref(cx: &mut Cx) -> (RefId, SlotId) {
    let ns = NsId(cx.sema.b.internal_namespace);
    let name = cx.atoms.intern("x");
    let r = reference::new_single_ns(cx, None, name, ns, TokenKind::Get as i32);
    let slot = cx.sema.slots.push(Slot::new_variable(None, -1, -1));
    cx.sema.refs[r].slot = Some(slot);
    (r, slot)
}

/// `x = …` as FlowAnalyzer handles it: a SetExpression whose def number
/// comes from `NewDef`, added to the slot's def bits, then a statement
/// (`AddStmtToBlock`).
fn assign(fg: &mut FlowGraph, cx: &mut Cx, r: RefId, slot: SlotId) -> NodeId {
    let mut sel = Selector::new(None);
    sel.r#ref = Some(r);
    let file = cx.file;
    let node = cx.ast.alloc(
        file,
        1,
        NodeKind::SetExpression(SetExpression {
            sel,
            args: None,
            value_type: None,
            is_constinit: false,
            is_initializer: false,
            gen_bits: None,
            void_result: false,
        }),
    );
    let def = fg.new_def(cx, node);
    cx.ast.get_mut::<SetExpression>(node).gen_bits = def;
    cx.sema.slots[slot].add_def_bits(bitset::def_mask(def).as_ref());
    fg.add_stmt_to_block();
    node
}

fn blk<'a>(fg: &FlowGraph, cx: &'a Cx, b: usize) -> &'a Block {
    &cx.sema.blocks[fg.blocks[b]]
}

fn bits(b: &Option<BitSet>) -> Vec<i32> {
    bitset::iter_set_bits(b.as_ref()).collect()
}

fn start(fg: &mut FlowGraph, cx: &mut Cx) {
    fg.start_method(cx, Atom::EMPTY, 0, 0, 0, false, 0);
}

fn finish(fg: &mut FlowGraph, cx: &mut Cx) {
    fg.finish_method(
        cx,
        Atom::EMPTY,
        None,
        &[],
        None,
        0,
        1,
        Atom::EMPTY,
        false,
        false,
        &[],
    );
}

#[test]
fn start_method_links_the_entry_block() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut fg = FlowGraph::new(&mut cx, Atom::EMPTY);
    fg.allocate_temp();
    start(&mut fg, &mut cx);
    assert_eq!(
        (fg.blocks.len(), fg.cur_block, fg.has_leader),
        (2, 1, false)
    );
    assert_eq!(blk(&fg, &cx, 0).succs, vec![1]);
    assert_eq!(blk(&fg, &cx, 1).preds, vec![0]);
    assert_eq!((fg.cur_temp_count, fg.max_temp_count), (0, 0));
    // The constructor made two blocks, StartMethod two more.
    assert_eq!(cx.sema.blocks.len(), 4);
}

#[test]
fn if_else_joins_the_reaching_defs() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut fg = FlowGraph::new(&mut cx, Atom::EMPTY);
    let (r, slot) = var_ref(&mut cx);
    start(&mut fg, &mut cx);

    // x = 1; if (c) x = 2; else x = 3; x;
    assign(&mut fg, &mut cx, r, slot); // def 0, block 1
    fg.if_(&mut cx, 0);
    let then_ = assign(&mut fg, &mut cx, r, slot); // def 1, block 2
    fg.else_(&mut cx);
    let ip = fg.get_ip();
    fg.patch_if(&mut cx, ip);
    let else_ = assign(&mut fg, &mut cx, r, slot); // def 2, block 3
    fg.patch_else(&mut cx, ip);
    fg.add_stmt_to_block(); // block 4
    assert_eq!(fg.cur_block, 4);
    assert_eq!(fg.stack_depth_stack, Vec::<i32>::new());
    finish(&mut fg, &mut cx);

    assert_eq!(blk(&fg, &cx, 1).succs, vec![2, 3]);
    assert_eq!(blk(&fg, &cx, 2).succs, vec![4]);
    assert_eq!(blk(&fg, &cx, 3).succs, vec![4]);
    assert_eq!(blk(&fg, &cx, 4).preds, vec![2, 3]);

    assert_eq!(bits(&blk(&fg, &cx, 1).gen_bits), vec![0]);
    assert_eq!(bits(&blk(&fg, &cx, 1).kill_bits), vec![1, 2]);
    assert_eq!(bits(&blk(&fg, &cx, 2).kill_bits), vec![0, 2]);
    assert_eq!(bits(&blk(&fg, &cx, 2).in_bits), vec![0]);
    assert_eq!(bits(&blk(&fg, &cx, 3).out_bits), vec![2]);
    assert_eq!(bits(&blk(&fg, &cx, 4).in_bits), vec![1, 2]);
    assert_eq!(blk(&fg, &cx, 4).gen_bits, None);

    // Block 0 has no predecessors, so calcInAndOut makes it terminal.
    assert!(blk(&fg, &cx, 0).is_terminal);
    assert!(!blk(&fg, &cx, 4).is_terminal);

    let out = blk(&fg, &cx, 4).out_bits.clone();
    assert_eq!(fg.get_defs(out.as_ref()), vec![Some(then_), Some(else_)]);
}

#[test]
fn a_trailing_block_without_a_leader_is_dropped() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut fg = FlowGraph::new(&mut cx, Atom::EMPTY);
    start(&mut fg, &mut cx);
    fg.add_stmt_to_block();
    fg.if_(&mut cx, 0);
    let ip = fg.get_ip();
    fg.patch_if(&mut cx, ip);
    assert_eq!((fg.blocks.len(), fg.cur_block), (3, 2));
    finish(&mut fg, &mut cx);
    assert_eq!((fg.blocks.len(), fg.cur_block), (2, 1));
    // The edges into the dropped block stay in the lists.
    assert_eq!(blk(&fg, &cx, 1).succs, vec![2]);
}

#[test]
fn do_while_loops_back_to_its_body() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut fg = FlowGraph::new(&mut cx, Atom::EMPTY);
    let (r, slot) = var_ref(&mut cx);
    start(&mut fg, &mut cx);

    // do { x = 1; } while (c); x = 2;
    fg.loop_begin(&mut cx);
    let ip = fg.get_ip();
    fg.patch_loop_begin(&mut cx, ip);
    assign(&mut fg, &mut cx, r, slot); // def 0, block 2
    fg.patch_continue(&mut cx, 0);
    fg.loop_end(&mut cx, 0);
    fg.patch_break(&mut cx, 0);
    assign(&mut fg, &mut cx, r, slot); // def 1, block 3
    finish(&mut fg, &mut cx);

    assert_eq!(blk(&fg, &cx, 1).succs, vec![2]);
    assert_eq!(blk(&fg, &cx, 2).succs, vec![2, 3]);
    assert_eq!(blk(&fg, &cx, 2).preds, vec![1, 2]);
    assert!(fg.loopbegin_addrs.is_empty() && fg.with_count.is_empty());
    assert_eq!(bits(&blk(&fg, &cx, 2).in_bits), vec![0]);
    assert_eq!(bits(&blk(&fg, &cx, 3).in_bits), vec![0]);
    assert_eq!(bits(&blk(&fg, &cx, 3).out_bits), vec![1]);
}

#[test]
fn switch_edges() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut fg = FlowGraph::new(&mut cx, Atom::EMPTY);
    start(&mut fg, &mut cx);

    // switch (e) { case 1: s; break; default: s; break; }
    fg.switch_begin(&mut cx);
    fg.case_label(&mut cx, false);
    fg.add_stmt_to_block();
    fg.break_(&mut cx, 0);
    fg.case_label(&mut cx, true);
    fg.add_stmt_to_block();
    fg.break_(&mut cx, 0);
    let ip = fg.get_ip();
    fg.patch_switch_begin(&mut cx, ip);
    fg.switch_table(&mut cx);
    fg.patch_continue(&mut cx, 0);
    fg.patch_break(&mut cx, 0);

    assert_eq!(fg.cur_block, 5);
    assert_eq!(blk(&fg, &cx, 1).succs, vec![4]);
    assert_eq!(blk(&fg, &cx, 2).succs, vec![3, 5]);
    assert_eq!(blk(&fg, &cx, 3).succs, vec![5]);
    assert_eq!(blk(&fg, &cx, 4).succs, vec![3, 2]);
    assert_eq!(blk(&fg, &cx, 3).preds, vec![2, 4]);
    // PatchBreak walks the break list from its end.
    assert_eq!(blk(&fg, &cx, 5).preds, vec![3, 2]);
    assert!(fg.case_addrs.is_empty() && fg.default_addrs.is_empty());
    assert!(fg.seen_default_case.is_empty() && fg.switchbegin_addrs.is_empty());
}

#[test]
fn try_catch_edges_and_throw_inside_try() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut fg = FlowGraph::new(&mut cx, Atom::EMPTY);
    start(&mut fg, &mut cx);
    fg.add_stmt_to_block();

    // try { throw e; } catch (e) { s; }
    fg.try_(&mut cx, false);
    fg.add_stmt_to_block();
    fg.throw(&mut cx); // inside a try: does not end the block
    assert_eq!(fg.cur_block, 2);
    fg.catch_clauses_begin();
    let name = QName {
        ns: None,
        name: Atom::EMPTY,
        type_params: None,
    };
    fg.catch(&mut cx, None, &name);
    fg.add_stmt_to_block();
    fg.catch_clauses_end(&mut cx);
    fg.finally_clause_end();

    assert_eq!(fg.cur_block, 4);
    assert_eq!(fg.within_try_block, 0);
    assert_eq!(blk(&fg, &cx, 1).succs, vec![2]);
    assert_eq!(blk(&fg, &cx, 2).succs, vec![3, 4]);
    assert_eq!(blk(&fg, &cx, 3).succs, vec![4]);
    assert!(fg.try_addrs.is_empty() && fg.catch_addrs.is_empty());
}

#[test]
fn return_and_throw_enter_a_terminal_block() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut fg = FlowGraph::new(&mut cx, Atom::EMPTY);
    start(&mut fg, &mut cx);
    fg.add_stmt_to_block();
    fg.return_(&mut cx, 0);
    // Block 2 is the terminal block, block 3 the open one.
    assert_eq!((fg.cur_block, fg.has_leader), (3, false));
    assert!(fg.block_is_terminal(cx.sema, 2));
    // No edges out of a terminal block.
    fg.add_edge(&mut cx, 2, 3);
    assert!(blk(&fg, &cx, 2).succs.is_empty());
    assert!(blk(&fg, &cx, 3).preds.is_empty());
    fg.add_stmt_to_block();
    fg.throw(&mut cx);
    assert!(fg.block_is_terminal(cx.sema, 4));
    assert_eq!(fg.cur_block, 5);
}

#[test]
fn def_numbers_stop_at_max_def_bits() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut fg = FlowGraph::new(&mut cx, Atom::EMPTY);
    let (r, slot) = var_ref(&mut cx);
    start(&mut fg, &mut cx);
    let n = assign(&mut fg, &mut cx, r, slot);
    assert_eq!(cx.ast.get::<SetExpression>(n).gen_bits, Some(0));
    assert_eq!(bits(&blk(&fg, &cx, 1).def_bits), vec![0]);
    fg.def_count = MAX_DEF_BITS;
    assert_eq!(fg.new_def(&mut cx, n), None);
    assert_eq!(fg.def_count, MAX_DEF_BITS + 1);
    assert_eq!(blk(&fg, &cx, 1).def_bits, None);
    // A null mask leaves the slot's def bits alone.
    cx.sema.slots[slot].add_def_bits(None);
    assert_eq!(bits(&cx.sema.slots[slot].def_bits), vec![0]);
}

#[test]
fn def_numbers_are_not_reset_per_method() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut fg = FlowGraph::new(&mut cx, Atom::EMPTY);
    let (r, slot) = var_ref(&mut cx);
    start(&mut fg, &mut cx);
    assign(&mut fg, &mut cx, r, slot);
    finish(&mut fg, &mut cx);
    start(&mut fg, &mut cx);
    let n = assign(&mut fg, &mut cx, r, slot);
    assert_eq!(cx.ast.get::<SetExpression>(n).gen_bits, Some(1));
    finish(&mut fg, &mut cx);
    // The first method's def still kills: kill = slot defs {0,1} ^ {1}.
    assert_eq!(bits(&blk(&fg, &cx, 1).kill_bits), vec![0]);
}

#[test]
fn temps_and_stack_depth() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut fg = FlowGraph::new(&mut cx, Atom::EMPTY);
    assert_eq!(fg.allocate_temp(), -1);
    assert_eq!(fg.allocate_temp(), 0);
    fg.free_temp(0);
    assert_eq!(fg.allocate_temp(), 0);
    assert_eq!(fg.get_temp_count(), 2);
    fg.stack(3);
    fg.stack(-2);
    assert_eq!((fg.cur_stack, fg.max_stack), (1, 3));
    fg.save_stack_depth();
    fg.stack(4);
    fg.restore_stack_depth();
    assert_eq!(fg.cur_stack, 1);
    // QUIRK: IntList.removeLast() on an empty list gives 0.
    fg.restore_stack_depth();
    assert_eq!(fg.cur_stack, 0);
}

#[test]
fn labeled_breaks_and_labels_without_loops() {
    let (mut sess, f) = session();
    let mut cx = sess.cx(f);
    let mut fg = FlowGraph::new(&mut cx, Atom::EMPTY);
    start(&mut fg, &mut cx);
    // A break with no loop only ends the block.
    fg.add_stmt_to_block();
    fg.break_(&mut cx, 0);
    assert_eq!(fg.cur_block, 2);
    // L: { s; break L; } s;
    fg.label_statement_begin();
    fg.add_stmt_to_block();
    fg.break_(&mut cx, 0);
    fg.add_stmt_to_block();
    fg.label_statement_end(&mut cx, 0);
    assert_eq!(blk(&fg, &cx, 2).succs, vec![3]);
    assert!(fg.break_addrs.is_empty());
}
