// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of FlowGraphEmitter.java and Block.java (asc.util)
//!
//! Owner: WP F1. The flow graph FlowAnalyzer builds while it walks a method:
//! basic blocks, def numbers (`NewDef`), the gen/kill and in/out sets, plus
//! the jump bookkeeping FlowAnalyzer's `If`/`LoopBegin`/… calls drive.
//! ConstantEvaluator later reads `node.block`'s `in_bits`.
//!
//! [`Block`]s are shared with the AST (`Node.block`) and outlive the pass, so
//! they live in the session arena `Sema::blocks` ([`BlockId`]);
//! [`FlowGraph::blocks`] is the Java `blocks` list of the current method
//! (indices are the Java block numbers used by `AddEdge`, `preds`, `succs`).
//!
//! Java's `cx` field (the Context the emitter was made with) is the
//! `cx: &mut Cx` parameter of the methods that use it; `Context.newBlock()`
//! reads nothing of the context, so the two are interchangeable.
//!
//! # Java collection semantics kept
//!
//! - `IntList.last()`/`removeLast()` return `0` on an empty list (no
//!   exception), so `PatchIf` with no pending `If`, `restoreStackDepth` with
//!   no saved depth, … use block/depth `0` (`unwrap_or(0)`). Marked QUIRK.
//! - `ObjectList.last()` returns `null`, so a `case_addrs.last().size()` on
//!   an empty stack is a `NullPointerException`; `IntList.pop_back()`,
//!   `IntList.at()` and `ObjectList.get()` throw out of range. These are
//!   internal errors in asc and panic here with an `asc:` message (an ICE
//!   for the driver).
//! - Java `assert` statements are off in the jar and are not ported.
//!
//! Not ported: `printBlocks` (FlowGraphEmitter.java:276) and `printFlowGraph`
//! (FlowGraphEmitter.java:359), debug output behind `show_blocks`; `emit`
//! (FlowGraphEmitter.java:1285), never called on a FlowGraphEmitter; the
//! `show_instructions`/`show_linenums`/`show_blocks`/`show_stacknames` debug
//! flags (always `false` in asc's drivers) and the output they guard;
//! `Block.stmts` (only `show_blocks` text).

use asc_syntax::token::TokenKind;

use crate::Cx;
use crate::flow::bitset::{self, BitSet};
use crate::flow::defuse;
use crate::idx::{Atom, BlockId, NodeId, ObjId, TypeInfoId};
use crate::passes::EmitState;
use crate::reference;
use crate::session::Sema;
use crate::types::TypeId;
use crate::value::QName;

/// `Node.MAX_DEF_BITS`: the number of def numbers a FlowGraphEmitter hands
/// out before it stops tracking definitions.
pub const MAX_DEF_BITS: i32 = 1000;

/// Java `macromedia.asc.util.Block`: one basic block.
///
/// `stmts` (debug text for `show_blocks`) is dropped.
#[derive(Clone, Debug, Default)]
pub struct Block {
    /// `def_bits` (`null` = `None`)
    pub def_bits: Option<BitSet>,
    /// `gen_bits`
    pub gen_bits: Option<BitSet>,
    /// `kill_bits`
    pub kill_bits: Option<BitSet>,
    /// `in_bits`
    pub in_bits: Option<BitSet>,
    /// `out_bits`
    pub out_bits: Option<BitSet>,
    /// `is_terminal`: the block cannot have a successor (the block jumped
    /// to by `return`).
    pub is_terminal: bool,
    /// `preds` (indices into the method's `blocks` list)
    pub preds: Vec<i32>,
    /// `succs`
    pub succs: Vec<i32>,
}

impl Block {
    // java: Block.java:24 Block()
    pub fn new() -> Self {
        Self::default()
    }
}

/// `FlowGraphEmitter.scopes_register`
pub const SCOPES_REGISTER: i32 = 0;
/// `FlowGraphEmitter.obj_register`
pub const OBJ_REGISTER: i32 = 1;
/// `FlowGraphEmitter.args_register`
pub const ARGS_REGISTER: i32 = 2;

/// Java `FlowGraphEmitter`: every instance field except the debug flags.
#[derive(Clone, Debug)]
pub struct FlowGraph {
    /// The `Emitter` base fields (`FlowGraphEmitter extends Emitter`).
    pub es: EmitState,
    /// `hasLeader`
    pub has_leader: bool,
    /// `blocks`: this method's blocks; the Java block number is the index.
    pub blocks: Vec<BlockId>,
    /// `defs`: the node of each def number (`resize` pads with `null`).
    /// Def numbers are per emitter (per file), not per method: `def_count`
    /// is never reset.
    pub defs: Vec<Option<NodeId>>,
    /// `cur_block`
    pub cur_block: i32,
    /// `def_count`
    pub def_count: i32,
    /// `within_try_block`
    pub within_try_block: i32,
    /// `max_temp_count`
    pub max_temp_count: i32,
    /// `cur_temp_count`
    pub cur_temp_count: i32,
    /// `max_stack`
    pub max_stack: i32,
    /// `cur_stack`
    pub cur_stack: i32,
    /// `max_params` (a Java `char`; never written)
    pub max_params: u16,
    /// `scriptname`
    pub scriptname: Atom,
    /// `if_addrs`
    pub if_addrs: Vec<i32>,
    /// `else_addrs`
    pub else_addrs: Vec<i32>,
    /// `loopbegin_addrs`
    pub loopbegin_addrs: Vec<i32>,
    /// `break_addrs`
    pub break_addrs: Vec<Vec<i32>>,
    /// `continue_addrs`
    pub continue_addrs: Vec<Vec<i32>>,
    /// `switchbegin_addrs`
    pub switchbegin_addrs: Vec<i32>,
    /// `case_addrs`
    pub case_addrs: Vec<Vec<i32>>,
    /// `default_addrs`
    pub default_addrs: Vec<i32>,
    /// `seen_default_case`
    pub seen_default_case: Vec<i32>,
    /// `current_with_count` (never written)
    pub current_with_count: i32,
    /// `with_count`
    pub with_count: Vec<i32>,
    /// `try_addrs`
    pub try_addrs: Vec<i32>,
    /// `catch_addrs`
    pub catch_addrs: Vec<Vec<i32>>,
    /// `stackDepthStack`
    pub stack_depth_stack: Vec<i32>,
}

/// `blocks.get(b)`: the block of Java block number `b` of the current method.
// java: n/a — ObjectList<Block>.get(int) over the Sema block arena
fn block<'a>(blocks: &[BlockId], sema: &'a Sema, b: i32) -> &'a Block {
    let id = *usize::try_from(b)
        .ok()
        .and_then(|i| blocks.get(i))
        .unwrap_or_else(|| panic!("asc: FlowGraphEmitter block index {b} out of range"));
    &sema.blocks[id]
}

/// `blocks.get(b)` for writing.
// java: n/a — ObjectList<Block>.get(int) over the Sema block arena
fn block_mut<'a>(blocks: &[BlockId], sema: &'a mut Sema, b: i32) -> &'a mut Block {
    let id = *usize::try_from(b)
        .ok()
        .and_then(|i| blocks.get(i))
        .unwrap_or_else(|| panic!("asc: FlowGraphEmitter block index {b} out of range"));
    &mut sema.blocks[id]
}

impl FlowGraph {
    /// `show_blocks` is not ported (always `false` in asc's drivers).
    // java: FlowGraphEmitter.java:1270 FlowGraphEmitter(Context, String, boolean)
    pub fn new(cx: &mut Cx, scriptname: Atom) -> Self {
        let mut fg = FlowGraph {
            es: EmitState::default(),
            has_leader: true,
            blocks: Vec::new(),
            defs: Vec::new(),
            cur_block: 0,
            def_count: 0,
            within_try_block: 0,
            max_temp_count: 0,
            cur_temp_count: 0,
            max_stack: 0,
            cur_stack: 0,
            max_params: 0,
            scriptname,
            if_addrs: Vec::new(),
            else_addrs: Vec::new(),
            loopbegin_addrs: Vec::new(),
            break_addrs: Vec::new(),
            continue_addrs: Vec::new(),
            switchbegin_addrs: Vec::new(),
            case_addrs: Vec::new(),
            default_addrs: Vec::new(),
            seen_default_case: Vec::new(),
            current_with_count: 0,
            with_count: Vec::new(),
            try_addrs: Vec::new(),
            catch_addrs: Vec::new(),
            stack_depth_stack: Vec::new(),
        };
        fg.init_graph(cx);
        fg.enter_block(cx);
        fg
    }

    /// Starts a new block if the current one has a leader.
    // java: FlowGraphEmitter.java:45 EnterBlock()
    pub fn enter_block(&mut self, cx: &mut Cx) {
        if self.has_leader {
            self.has_leader = false;
            // Java: `assert(false)` if cur_block != blocks.size() - 1
            // (assertions are off in the jar).
            let b = cx.new_block();
            self.blocks.push(b);
            self.cur_block += 1;
        }
    }

    /// Hands out the next def number for `node` and records it in the
    /// current block's `def_bits`.
    ///
    /// Java returns the mask `set(null, def_count, true)`; the AST stores the
    /// number (`SetExpression::gen_bits` and friends) and
    /// [`bitset::def_mask`] rebuilds the mask. `None` is Java's `null`: once
    /// [`MAX_DEF_BITS`] numbers are used, every call clears the `def_bits`
    /// of all blocks of the current method instead (and the count still
    /// goes up).
    // java: FlowGraphEmitter.java:59 NewDef(Node)
    pub fn new_def(&mut self, cx: &mut Cx, node: NodeId) -> Option<u32> {
        let mut def_mask = None;

        if self.def_count >= MAX_DEF_BITS {
            for &b in &self.blocks {
                cx.sema.blocks[b].def_bits = None;
            }
        } else {
            let n = self.def_count as usize;
            def_mask = Some(self.def_count as u32);
            if self.defs.len() <= n {
                self.defs.resize(n + 1, None);
            }
            self.defs[n] = Some(node);
            let blk = block_mut(&self.blocks, cx.sema, self.cur_block);
            bitset::set_index(&mut blk.def_bits, self.def_count, true);
        }
        self.def_count += 1;

        def_mask
    }

    /// The nodes of the set bits of `def_bits`, in bit order.
    // java: FlowGraphEmitter.java:91 GetDefs(BitSet)
    pub fn get_defs(&self, def_bits: Option<&BitSet>) -> Vec<Option<NodeId>> {
        bitset::iter_set_bits(def_bits)
            .map(|i| {
                *self
                    .defs
                    .get(i as usize)
                    .expect("asc: GetDefs: def number without a node")
            })
            .collect()
    }

    /// The current block number; marks the block as having a leader.
    // java: FlowGraphEmitter.java:103 GetBlock()
    pub fn get_block_index(&mut self) -> i32 {
        if !self.has_leader {
            self.has_leader = true;
        }
        self.cur_block
    }

    /// The current block (`blocks.get(cur_block)`).
    // java: FlowGraphEmitter.java:112 getBlock()
    pub fn get_block(&self) -> BlockId {
        *usize::try_from(self.cur_block)
            .ok()
            .and_then(|i| self.blocks.get(i))
            .expect("asc: FlowGraphEmitter cur_block out of range")
    }

    /// Gives the current block its leader. The Java `stmt` text is only kept
    /// for `show_blocks` output, so it is not a parameter.
    // java: FlowGraphEmitter.java:117 AddStmtToBlock(String)
    pub fn add_stmt_to_block(&mut self) {
        if !self.has_leader {
            self.has_leader = true;
        }
    }

    /// Ends the current block with a block that has no successors (the
    /// target of `return`/`throw`), then opens a fresh block.
    // java: FlowGraphEmitter.java:129 EnterTerminalBlock()
    pub fn enter_terminal_block(&mut self, cx: &mut Cx) {
        self.enter_block(cx);
        block_mut(&self.blocks, cx.sema, self.cur_block).is_terminal = true;
        self.add_stmt_to_block(); // make sure no other statements end up in this block
        self.enter_block(cx);
    }

    // java: FlowGraphEmitter.java:137 blockIsTerminal(int)
    pub fn block_is_terminal(&self, sema: &Sema, b: i32) -> bool {
        block(&self.blocks, sema, b).is_terminal
    }

    /// Adds the edge `b1 -> b2` (each list without duplicates, in insertion
    /// order), unless `b1` is terminal.
    // java: FlowGraphEmitter.java:142 AddEdge(int, int)
    pub fn add_edge(&mut self, cx: &mut Cx, b1: i32, b2: i32) {
        // don't draw edges from blocks which can't be reached
        if block(&self.blocks, cx.sema, b1).is_terminal {
            return;
        }

        let succs = &mut block_mut(&self.blocks, cx.sema, b1).succs;
        if !succs.contains(&b2) {
            succs.push(b2);
        }

        let preds = &mut block_mut(&self.blocks, cx.sema, b2).preds;
        if !preds.contains(&b1) {
            preds.push(b1);
        }
    }

    /// The current method's blocks (Java returns the list itself).
    // java: FlowGraphEmitter.java:179 GetBlocks()
    pub fn get_blocks(&self) -> &[BlockId] {
        &self.blocks
    }

    // java: FlowGraphEmitter.java:184 InitGraph()
    pub fn init_graph(&mut self, cx: &mut Cx) {
        self.blocks.clear();
        self.cur_block = 0;
        self.has_leader = true;
        let b = cx.new_block();
        self.blocks.push(b);
    }

    /// Computes each block's `gen_bits`/`kill_bits` from its `def_bits`: a
    /// def generates its own bit and kills the other defs of the slot it
    /// writes (`Slot.def_bits`).
    // java: FlowGraphEmitter.java:192 calcGenAndKill(Context)
    pub fn calc_gen_and_kill(&mut self, cx: &mut Cx) {
        // QUIRK: these live across all defs of all blocks, so a def whose
        // node or slot is null reapplies the previous def's sets.
        let mut gen_bits: Option<BitSet> = None;
        let mut kill_bits: Option<BitSet> = None;

        for i in 0..self.blocks.len() {
            let b = self.blocks[i];
            let defbits = cx.sema.blocks[b].def_bits.clone();

            for n in bitset::iter_set_bits(defbits.as_ref()) {
                let node = *self
                    .defs
                    .get(n as usize)
                    .expect("asc: calcGenAndKill: def number without a node");
                if let Some(node) = node {
                    let r = defuse::get_ref(cx, node)
                        .expect("asc: NullPointerException: def node without a reference");
                    let slot = reference::get_slot(cx, r, TokenKind::Get as i32);
                    if let Some(slot) = slot {
                        gen_bits = None;
                        bitset::set_index(&mut gen_bits, n, true);
                        let slot_defs = cx.sema.slots[slot].def_bits.as_ref();
                        if slot_defs.is_some() {
                            kill_bits = bitset::xor(slot_defs, gen_bits.as_ref());
                        } else {
                            kill_bits = gen_bits.clone();
                        }
                    }
                }
                let blk = &mut cx.sema.blocks[b];
                bitset::reset_set(&mut blk.gen_bits, kill_bits.as_ref(), gen_bits.as_ref());
                bitset::reset_set(&mut blk.kill_bits, gen_bits.as_ref(), kill_bits.as_ref());
            }
        }
    }

    /// The reaching-definitions fixpoint: `in = ∪ out(pred)`,
    /// `out = (in - kill) ∪ gen`. Also marks blocks whose every predecessor
    /// (other than block 0) is unreachable as terminal and drops their
    /// predecessors.
    // java: FlowGraphEmitter.java:229 calcInAndOut(Context)
    pub fn calc_in_and_out(&mut self, cx: &mut Cx) {
        for &b in &self.blocks {
            let blk = &mut cx.sema.blocks[b];
            blk.in_bits = None;
            blk.out_bits = bitset::copy(blk.gen_bits.as_ref());
        }

        loop {
            let mut change = false;

            for i in 0..self.blocks.len() {
                let b = self.blocks[i];

                // For each pred
                let mut terminal_preds = 0;
                let mut n = 0;
                while n < cx.sema.blocks[b].preds.len() {
                    let p = cx.sema.blocks[b].preds[n];
                    let pred = block(&self.blocks, cx.sema, p);
                    let pred_out = pred.out_bits.clone();
                    let pred_has_no_preds = pred.preds.is_empty();
                    bitset::set(&mut cx.sema.blocks[b].in_bits, pred_out.as_ref());
                    if p != 0 && pred_has_no_preds {
                        terminal_preds += 1;
                    }
                    n += 1;
                }
                let blk = &mut cx.sema.blocks[b];
                if terminal_preds == blk.preds.len() && !blk.is_terminal {
                    blk.is_terminal = true;
                    blk.preds.clear();
                    change = true;
                }

                let mut out_bits = bitset::copy(blk.in_bits.as_ref());
                bitset::reset_set(&mut out_bits, blk.kill_bits.as_ref(), blk.gen_bits.as_ref());
                if !bitset::equals(blk.out_bits.as_ref(), out_bits.as_ref()) {
                    change = true;
                    blk.out_bits = out_bits;
                }
            }

            if !change {
                break;
            }
        }
    }

    // java: FlowGraphEmitter.java:452 StartClass(String)
    pub fn start_class(&mut self, scriptname: Atom) {
        let _ = scriptname;
    }

    /// A no-op overload that nothing calls: FlowAnalyzer's `FinishClass`
    /// (7 arguments) reaches `Emitter.FinishClass`, see
    /// `FlowAnalyzer::finish_class`.
    // java: FlowGraphEmitter.java:456 FinishClass(Context, QName, QName, boolean)
    pub fn finish_class(&mut self, name: &QName, basename: &QName, is_dynamic: bool) {
        let _ = (name, basename, is_dynamic);
    }

    // java: FlowGraphEmitter.java:460 StartProgram(String)
    pub fn start_program(&mut self, scriptname: Atom) {
        let _ = scriptname;
    }

    // java: FlowGraphEmitter.java:464 FinishProgram(Context, String, int)
    pub fn finish_program(&mut self, name: Atom, unused: i32) {
        let _ = (name, unused);
    }

    /// Starts a fresh graph for a method: entry block 0, block 1 and the
    /// edge between them; resets the temp counters.
    // java: FlowGraphEmitter.java:469 StartMethod(String, int, int, int, boolean, int)
    pub fn start_method(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        param_count: i32,
        local_count: i32,
        temp_count: i32,
        needs_activation: bool,
        needs_arguments: i32,
    ) {
        let _ = (
            name,
            param_count,
            local_count,
            temp_count,
            needs_activation,
            needs_arguments,
        );
        self.init_graph(cx);
        self.enter_block(cx);
        self.add_edge(cx, self.cur_block - 1, self.cur_block);
        self.max_temp_count = 0;
        self.cur_temp_count = 0; // to start
    }

    /// Drops a trailing block without a leader, then computes gen/kill and
    /// in/out for the method. Returns 0.
    // java: FlowGraphEmitter.java:481 FinishMethod(Context, String, TypeInfo, ObjectList, ObjectValue, int, int, String, boolean, boolean, String[])
    pub fn finish_method(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        ty: Option<TypeInfoId>,
        types: &[Option<TypeInfoId>],
        activation: Option<ObjId>,
        needs_arguments: i32,
        scope_depth: i32,
        debug_name: Atom,
        is_native: bool,
        is_interface: bool,
        arg_names: &[Atom],
    ) -> i32 {
        let _ = (
            name,
            ty,
            types,
            activation,
            needs_arguments,
            scope_depth,
            debug_name,
            is_native,
            is_interface,
            arg_names,
        );

        // If the current (last) block does not have a leader, undo it.
        if !self.has_leader {
            self.blocks.pop();
            self.cur_block -= 1;
        }

        self.calc_gen_and_kill(cx);
        self.calc_in_and_out(cx);
        0
    }

    // java: FlowGraphEmitter.java:513 MakeDispatchMethod(Context)
    pub fn make_dispatch_method(&mut self) {}

    /// Returns the temp number *before* the increment, minus one (so the
    /// first temp of a method is `-1`).
    // java: FlowGraphEmitter.java:521 allocateTemp()
    pub fn allocate_temp(&mut self) -> i32 {
        let temp = self.cur_temp_count;
        self.cur_temp_count += 1;
        if self.cur_temp_count > self.max_temp_count {
            self.max_temp_count = self.cur_temp_count;
        }
        temp - 1
    }

    // java: FlowGraphEmitter.java:531 freeTemp(int)
    pub fn free_temp(&mut self, t: i32) {
        let _ = t;
        self.cur_temp_count -= 1;
    }

    // java: FlowGraphEmitter.java:536 getTempCount()
    pub fn get_temp_count(&self) -> i32 {
        self.max_temp_count
    }

    // java: FlowGraphEmitter.java:541 stack(int)
    pub fn stack(&mut self, size: i32) {
        self.cur_stack += size;
        if self.cur_stack > self.max_stack {
            self.max_stack = self.cur_stack;
        }
    }

    // java: FlowGraphEmitter.java:552 saveStackDepth()
    pub fn save_stack_depth(&mut self) {
        self.stack_depth_stack.push(self.cur_stack);
    }

    // java: FlowGraphEmitter.java:557 restoreStackDepth()
    pub fn restore_stack_depth(&mut self) {
        // QUIRK: IntList.removeLast() returns 0 on an empty list.
        self.cur_stack = self.stack_depth_stack.pop().unwrap_or(0);
    }

    /// Always 0: the flow graph has no code.
    // java: FlowGraphEmitter.java:562 getIP()
    pub fn get_ip(&self) -> i32 {
        0
    }

    /// Ends the block with a jump to the end of loop `loop_index` (patched
    /// by `PatchBreak`); a label without a loop only ends the block.
    // java: FlowGraphEmitter.java:594 Break(int)
    pub fn break_(&mut self, cx: &mut Cx, loop_index: i32) {
        if loop_index >= 0 && (loop_index as usize) < self.break_addrs.len() {
            self.add_stmt_to_block();
            self.break_addrs[loop_index as usize].push(self.cur_block);
        } // otherwise, it is a label without a loop

        self.enter_block(cx);
    }

    // java: FlowGraphEmitter.java:622 Continue(int)
    pub fn continue_(&mut self, cx: &mut Cx, loop_index: i32) {
        if loop_index >= 0 && (loop_index as usize) < self.continue_addrs.len() {
            self.add_stmt_to_block();
            self.continue_addrs[loop_index as usize].push(self.cur_block);
        } // a label without a loop

        self.enter_block(cx);
    }

    // java: FlowGraphEmitter.java:646 CaseLabel(boolean)
    pub fn case_label(&mut self, cx: &mut Cx, is_default: bool) {
        self.enter_block(cx);

        // Add an edge from the previous case to this one (a conservative
        // approximation: the previous case usually ends with a break).
        let cases = self
            .case_addrs
            .last()
            .expect("asc: NullPointerException: CaseLabel outside a switch");
        if !cases.is_empty() {
            self.add_edge(cx, self.cur_block - 1, self.cur_block);
        }

        let cur = self.cur_block;
        if is_default {
            // QUIRK: IntList.last() is 0 on an empty list.
            if self.seen_default_case.last().copied().unwrap_or(0) == 0 {
                self.default_addrs.push(cur);
                self.case_addrs
                    .last_mut()
                    .expect("asc: CaseLabel outside a switch")
                    .push(cur);
                *self
                    .seen_default_case
                    .last_mut()
                    .expect("asc: ArrayIndexOutOfBoundsException: seen_default_case is empty") = 1;
            }
        } else {
            self.case_addrs
                .last_mut()
                .expect("asc: CaseLabel outside a switch")
                .push(cur);
        }
    }

    /// Enters a `try` block: a new block with an edge from the current one,
    /// and a fresh catch list.
    // java: FlowGraphEmitter.java:703 Try(boolean)
    pub fn try_(&mut self, cx: &mut Cx, has_finally: bool) {
        let _ = has_finally;
        self.within_try_block += 1;

        self.enter_block(cx);
        self.add_edge(cx, self.cur_block - 1, self.cur_block);

        self.try_addrs.push(self.cur_block);
        self.catch_addrs.push(Vec::new());
    }

    /// Only debug output in Java.
    // java: FlowGraphEmitter.java:730 CatchClausesBegin()
    pub fn catch_clauses_begin(&mut self) {}

    /// Starts the block of one catch clause.
    // java: FlowGraphEmitter.java:748 Catch(TypeValue, QName)
    pub fn catch(&mut self, cx: &mut Cx, ty: Option<TypeId>, name: &QName) {
        let _ = (ty, name);
        // Start a new block for this catch clause
        self.enter_block(cx);

        // Add the catch clause to the list
        self.catch_addrs
            .last_mut()
            .expect("asc: NullPointerException: Catch outside a try")
            .push(self.cur_block);
    }

    /// Starts the finally block: edges from every block of the `try` section
    /// to every catch block, then from every block since the `try` to the
    /// new block.
    // java: FlowGraphEmitter.java:761 CatchClausesEnd()
    pub fn catch_clauses_end(&mut self, cx: &mut Cx) {
        if self.within_try_block > 0 {
            self.within_try_block -= 1;
        }

        // Start a new block for the finally clause
        self.enter_block(cx);

        let catch_list = self
            .catch_addrs
            .last()
            .expect("asc: NullPointerException: CatchClausesEnd outside a try")
            .clone();
        // QUIRK: IntList.last() is 0 on an empty list.
        let try_start = self.try_addrs.last().copied().unwrap_or(0);
        let try_end = *catch_list
            .first()
            .expect("asc: ArrayIndexOutOfBoundsException: try without catch clauses");
        for i in try_start..try_end {
            for &c in &catch_list {
                self.add_edge(cx, i, c);
            }
        }

        // Every block in the try and in every catch flows to the finally.
        for i in try_start..self.cur_block {
            self.add_edge(cx, i, self.cur_block);
        }
    }

    // java: FlowGraphEmitter.java:813 FinallyClauseEnd()
    pub fn finally_clause_end(&mut self) {
        // IntList.pop_back() throws on an empty list; ObjectList.pop_back()
        // does nothing.
        self.try_addrs
            .pop()
            .expect("asc: ArrayIndexOutOfBoundsException: FinallyClauseEnd without Try");
        self.catch_addrs.pop();
    }

    /// Outside a `try`, a `throw` ends the block like a `return`.
    // java: FlowGraphEmitter.java:837 Throw()
    pub fn throw(&mut self, cx: &mut Cx) {
        if self.within_try_block == 0 {
            self.add_stmt_to_block();
            self.enter_terminal_block(cx);
        }
    }

    /// Edges from the switch block to the default block and to every case.
    // java: FlowGraphEmitter.java:864 SwitchTable()
    pub fn switch_table(&mut self, cx: &mut Cx) {
        self.add_stmt_to_block();

        // QUIRK: IntList.last()/removeLast() are 0 on an empty list.
        let default_addr = self.default_addrs.pop().unwrap_or(0);
        self.add_edge(cx, self.cur_block, default_addr); // default_addr is default_block

        let case_addr = self
            .case_addrs
            .pop()
            .expect("asc: NullPointerException: SwitchTable outside a switch");
        for c in case_addr {
            self.add_edge(cx, self.cur_block, c); // addr is block
        }

        self.enter_block(cx);
    }

    /// Ends the block with a conditional jump: the next block follows it,
    /// and `PatchIf` adds the jump's edge.
    // java: FlowGraphEmitter.java:899 If(int)
    pub fn if_(&mut self, cx: &mut Cx, kind: i32) {
        let _ = kind;
        self.add_stmt_to_block();

        let b = self.get_block_index();
        self.if_addrs.push(b);

        self.save_stack_depth();

        self.enter_block(cx);
        self.add_edge(cx, self.cur_block - 1, self.cur_block);
    }

    // java: FlowGraphEmitter.java:931 PatchIf(int)
    pub fn patch_if(&mut self, cx: &mut Cx, target: i32) {
        let _ = target;
        self.restore_stack_depth();

        // QUIRK: IntList.last()/removeLast() are 0 on an empty list.
        let if_index = self.if_addrs.pop().unwrap_or(0);

        self.enter_block(cx);
        self.add_edge(cx, if_index, self.cur_block); // from jump to else
    }

    // java: FlowGraphEmitter.java:960 Else()
    pub fn else_(&mut self, cx: &mut Cx) {
        let b = self.get_block_index();
        self.else_addrs.push(b);

        self.enter_block(cx);
    }

    // java: FlowGraphEmitter.java:984 PatchBreak(int)
    pub fn patch_break(&mut self, cx: &mut Cx, loop_index: i32) {
        let _ = loop_index;
        let break_addr = self
            .break_addrs
            .pop()
            .expect("asc: NullPointerException: PatchBreak without a loop");
        // Java walks the list from its end.
        for &break_index in break_addr.iter().rev() {
            self.add_edge(cx, break_index, self.cur_block);
        }
    }

    // java: FlowGraphEmitter.java:1015 PatchContinue(int)
    pub fn patch_continue(&mut self, cx: &mut Cx, loop_index: i32) {
        let _ = loop_index;
        let continue_addr = self
            .continue_addrs
            .pop()
            .expect("asc: NullPointerException: PatchContinue without a loop");
        for &continue_index in continue_addr.iter().rev() {
            self.add_edge(cx, continue_index, self.cur_block);
        }
    }

    // java: FlowGraphEmitter.java:1047 PatchElse(int)
    pub fn patch_else(&mut self, cx: &mut Cx, target: i32) {
        let _ = target;
        // QUIRK: IntList.last()/removeLast() are 0 on an empty list.
        let else_index = self.else_addrs.pop().unwrap_or(0);

        self.enter_block(cx);
        self.add_edge(cx, else_index, self.cur_block); // from then to end
        self.add_edge(cx, self.cur_block - 1, self.cur_block); // from else to end
    }

    /// Ends the block; outside a `try` the next block is terminal.
    // java: FlowGraphEmitter.java:1075 Return(int)
    pub fn return_(&mut self, cx: &mut Cx, type_id: i32) {
        let _ = type_id;
        self.add_stmt_to_block();
        // A return inside a try block may still reach the catch or finally
        // blocks (its expression can throw).
        if self.within_try_block == 0 {
            self.enter_terminal_block(cx);
        }
    }

    // java: FlowGraphEmitter.java:1102 LabelStatementBegin()
    pub fn label_statement_begin(&mut self) {
        self.break_addrs.push(Vec::new());
    }

    // java: FlowGraphEmitter.java:1107 LabelStatementEnd(int)
    pub fn label_statement_end(&mut self, cx: &mut Cx, loop_index: i32) {
        self.patch_break(cx, loop_index);
    }

    /// Opens the loop: the loop body block is `cur_block + 1`.
    // java: FlowGraphEmitter.java:1117 LoopBegin()
    pub fn loop_begin(&mut self, cx: &mut Cx) {
        self.add_stmt_to_block();

        self.break_addrs.push(Vec::new());
        self.continue_addrs.push(Vec::new());
        self.loopbegin_addrs.push(self.cur_block + 1);
        self.with_count.push(self.current_with_count);

        self.enter_block(cx);
    }

    // java: FlowGraphEmitter.java:1147 LoopEnd(int)
    pub fn loop_end(&mut self, cx: &mut Cx, kind: i32) {
        let _ = kind;
        // QUIRK: IntList.last() is 0 on an empty list.
        let begin = self.loopbegin_addrs.last().copied().unwrap_or(0);
        self.add_edge(cx, self.cur_block, begin); // Jump to start of loop
        self.enter_block(cx);
        self.add_edge(cx, self.cur_block - 1, self.cur_block);
        self.loopbegin_addrs.pop();
        self.with_count
            .pop()
            .expect("asc: ArrayIndexOutOfBoundsException: LoopEnd without LoopBegin");
    }

    // java: FlowGraphEmitter.java:1173 PatchLoopBegin(int)
    pub fn patch_loop_begin(&mut self, cx: &mut Cx, target: i32) {
        let _ = target;
        self.enter_block(cx);
        self.add_edge(cx, self.cur_block - 1, self.cur_block); // incr . test block
        // QUIRK: IntList.last() is 0 on an empty list.
        let begin = self.loopbegin_addrs.last().copied().unwrap_or(0);
        self.add_edge(cx, begin - 1, self.cur_block); // First time through
    }

    // java: FlowGraphEmitter.java:1205 PatchSwitchBegin(int)
    pub fn patch_switch_begin(&mut self, cx: &mut Cx, addr: i32) {
        let _ = addr;
        // QUIRK: IntList.last()/removeLast() are 0 on an empty list.
        let switchbegin_index = self.switchbegin_addrs.last().copied().unwrap_or(0);
        self.seen_default_case.pop();
        self.switchbegin_addrs.pop();

        self.enter_block(cx);
        self.add_edge(cx, switchbegin_index, self.cur_block); // Jump past statements
    }

    // java: FlowGraphEmitter.java:1233 SwitchBegin()
    pub fn switch_begin(&mut self, cx: &mut Cx) {
        self.add_stmt_to_block();

        self.seen_default_case.push(0);
        self.case_addrs.push(Vec::new());
        self.break_addrs.push(Vec::new());
        // Switches have no continues; this keeps the loop index of nested
        // loops in step with `break_addrs`.
        self.continue_addrs.push(Vec::new());

        let b = self.get_block_index();
        self.switchbegin_addrs.push(b);
        self.enter_block(cx);
    }
}

#[cfg(test)]
mod tests;
