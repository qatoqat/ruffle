// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of FlowGraphEmitter.java and Block.java (asc.util)
//!
//! Owner: WP F1 (signatures: WP0d). The flow graph FlowAnalyzer builds while
//! it walks a method: basic blocks, def bits (`NewDef`), the gen/kill and
//! in/out sets, plus the jump bookkeeping FlowAnalyzer's `If`/`LoopBegin`/…
//! calls drive. ConstantEvaluator later reads `node.block`'s `in_bits`.
//!
//! [`Block`]s are shared with the AST (`Node.block`) and outlive the pass, so
//! they live in the session arena `Sema::blocks` ([`BlockId`]);
//! [`FlowGraph::blocks`] is the Java `blocks` list of the current method
//! (indices are the Java block numbers used by `AddEdge`, `preds`, `succs`).
//!
//! Java's `cx` field is the `cx: &mut Cx` parameter of the methods that use
//! it (or the block arena). Not ported: `printBlocks` (FlowGraphEmitter.java:276): debug output (`show_blocks`), not ported; `printFlowGraph` (FlowGraphEmitter.java:359): debug output (`show_blocks`), not ported; `emit` (FlowGraphEmitter.java:1285): never called on a FlowGraphEmitter; the
//! `show_instructions`/`show_linenums`/`show_blocks`/`show_stacknames` debug
//! flags (always `false` in asc's drivers) and the output they guard.

use crate::Cx;
use crate::flow::bitset::BitSet;
use crate::idx::{Atom, BlockId, NodeId, ObjId, TypeInfoId};
use crate::passes::EmitState;
use crate::types::TypeId;
use crate::value::QName;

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
    /// `defs`: the node of each def bit (`resize` pads with `null`).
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
    /// `max_params` (a Java `char`)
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
    /// `current_with_count`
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

    // java: FlowGraphEmitter.java:184 InitGraph()
    pub fn init_graph(&mut self, cx: &mut Cx) {
        self.blocks.clear();
        self.cur_block = 0;
        self.has_leader = true;
        let b = cx.new_block();
        self.blocks.push(b);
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
        self.blocks[self.cur_block as usize]
    }

    /// Gives the current block its leader. The Java `stmt` text is only kept
    /// for `show_blocks` output, so it is not a parameter.
    // java: FlowGraphEmitter.java:117 AddStmtToBlock(String)
    pub fn add_stmt_to_block(&mut self) {
        if !self.has_leader {
            self.has_leader = true;
        }
    }

    // java: FlowGraphEmitter.java:452 StartClass(String)
    pub fn start_class(&mut self, scriptname: Atom) {
        let _ = scriptname;
    }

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

    // java: FlowGraphEmitter.java:513 MakeDispatchMethod(Context)
    pub fn make_dispatch_method(&mut self) {}

    // java: FlowGraphEmitter.java:59 NewDef(Node)
    pub fn new_def(&mut self, cx: &mut Cx, node: NodeId) -> Option<BitSet> {
        let _ = (cx, node);
        asc_abc::unported_panic!("FlowGraphEmitter.java:59 NewDef(Node)")
    }
    // java: FlowGraphEmitter.java:91 GetDefs(BitSet)
    pub fn get_defs(&mut self, def_bits: Option<&BitSet>) -> Vec<Option<NodeId>> {
        let _ = def_bits;
        asc_abc::unported_panic!("FlowGraphEmitter.java:91 GetDefs(BitSet)")
    }
    // java: FlowGraphEmitter.java:129 EnterTerminalBlock()
    pub fn enter_terminal_block(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("FlowGraphEmitter.java:129 EnterTerminalBlock()")
    }
    // java: FlowGraphEmitter.java:137 blockIsTerminal(int)
    pub fn block_is_terminal(&mut self, cx: &mut Cx, b: i32) -> bool {
        let _ = (cx, b);
        asc_abc::unported_panic!("FlowGraphEmitter.java:137 blockIsTerminal(int)")
    }
    // java: FlowGraphEmitter.java:142 AddEdge(int, int)
    pub fn add_edge(&mut self, cx: &mut Cx, b1: i32, b2: i32) {
        let _ = (cx, b1, b2);
        asc_abc::unported_panic!("FlowGraphEmitter.java:142 AddEdge(int, int)")
    }
    // java: FlowGraphEmitter.java:179 GetBlocks()
    pub fn get_blocks(&mut self, cx: &mut Cx) -> Vec<BlockId> {
        let _ = cx;
        asc_abc::unported_panic!("FlowGraphEmitter.java:179 GetBlocks()")
    }
    // java: FlowGraphEmitter.java:192 calcGenAndKill(Context)
    pub fn calc_gen_and_kill(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("FlowGraphEmitter.java:192 calcGenAndKill(Context)")
    }
    // java: FlowGraphEmitter.java:229 calcInAndOut(Context)
    pub fn calc_in_and_out(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("FlowGraphEmitter.java:229 calcInAndOut(Context)")
    }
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
            cx,
            name,
            param_count,
            local_count,
            temp_count,
            needs_activation,
            needs_arguments,
        );
        asc_abc::unported_panic!(
            "FlowGraphEmitter.java:469 StartMethod(String, int, int, int, boolean, int)"
        )
    }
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
            cx,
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
        asc_abc::unported_panic!(
            "FlowGraphEmitter.java:481 FinishMethod(Context, String, TypeInfo, ObjectList, ObjectValue, int, int, String, boolean, boolean, String[])"
        )
    }
    // java: FlowGraphEmitter.java:521 allocateTemp()
    pub fn allocate_temp(&mut self) -> i32 {
        asc_abc::unported_panic!("FlowGraphEmitter.java:521 allocateTemp()")
    }
    // java: FlowGraphEmitter.java:531 freeTemp(int)
    pub fn free_temp(&mut self, t: i32) {
        let _ = t;
        asc_abc::unported_panic!("FlowGraphEmitter.java:531 freeTemp(int)")
    }
    // java: FlowGraphEmitter.java:536 getTempCount()
    pub fn get_temp_count(&mut self) -> i32 {
        asc_abc::unported_panic!("FlowGraphEmitter.java:536 getTempCount()")
    }
    // java: FlowGraphEmitter.java:541 stack(int)
    pub fn stack(&mut self, size: i32) {
        let _ = size;
        asc_abc::unported_panic!("FlowGraphEmitter.java:541 stack(int)")
    }
    // java: FlowGraphEmitter.java:552 saveStackDepth()
    pub fn save_stack_depth(&mut self) {
        asc_abc::unported_panic!("FlowGraphEmitter.java:552 saveStackDepth()")
    }
    // java: FlowGraphEmitter.java:557 restoreStackDepth()
    pub fn restore_stack_depth(&mut self) {
        asc_abc::unported_panic!("FlowGraphEmitter.java:557 restoreStackDepth()")
    }
    // java: FlowGraphEmitter.java:562 getIP()
    pub fn get_ip(&mut self) -> i32 {
        asc_abc::unported_panic!("FlowGraphEmitter.java:562 getIP()")
    }
    // java: FlowGraphEmitter.java:594 Break(int)
    pub fn break_(&mut self, cx: &mut Cx, loop_index: i32) {
        let _ = (cx, loop_index);
        asc_abc::unported_panic!("FlowGraphEmitter.java:594 Break(int)")
    }
    // java: FlowGraphEmitter.java:622 Continue(int)
    pub fn continue_(&mut self, cx: &mut Cx, loop_index: i32) {
        let _ = (cx, loop_index);
        asc_abc::unported_panic!("FlowGraphEmitter.java:622 Continue(int)")
    }
    // java: FlowGraphEmitter.java:646 CaseLabel(boolean)
    pub fn case_label(&mut self, cx: &mut Cx, is_default: bool) {
        let _ = (cx, is_default);
        asc_abc::unported_panic!("FlowGraphEmitter.java:646 CaseLabel(boolean)")
    }
    // java: FlowGraphEmitter.java:703 Try(boolean)
    pub fn try_(&mut self, cx: &mut Cx, has_finally: bool) {
        let _ = (cx, has_finally);
        asc_abc::unported_panic!("FlowGraphEmitter.java:703 Try(boolean)")
    }
    // java: FlowGraphEmitter.java:730 CatchClausesBegin()
    pub fn catch_clauses_begin(&mut self) {
        asc_abc::unported_panic!("FlowGraphEmitter.java:730 CatchClausesBegin()")
    }
    // java: FlowGraphEmitter.java:748 Catch(TypeValue, QName)
    pub fn catch(&mut self, cx: &mut Cx, ty: Option<TypeId>, name: &QName) {
        let _ = (cx, ty, name);
        asc_abc::unported_panic!("FlowGraphEmitter.java:748 Catch(TypeValue, QName)")
    }
    // java: FlowGraphEmitter.java:761 CatchClausesEnd()
    pub fn catch_clauses_end(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("FlowGraphEmitter.java:761 CatchClausesEnd()")
    }
    // java: FlowGraphEmitter.java:813 FinallyClauseEnd()
    pub fn finally_clause_end(&mut self) {
        asc_abc::unported_panic!("FlowGraphEmitter.java:813 FinallyClauseEnd()")
    }
    // java: FlowGraphEmitter.java:837 Throw()
    pub fn throw(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("FlowGraphEmitter.java:837 Throw()")
    }
    // java: FlowGraphEmitter.java:864 SwitchTable()
    pub fn switch_table(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("FlowGraphEmitter.java:864 SwitchTable()")
    }
    // java: FlowGraphEmitter.java:899 If(int)
    pub fn if_(&mut self, cx: &mut Cx, kind: i32) {
        let _ = (cx, kind);
        asc_abc::unported_panic!("FlowGraphEmitter.java:899 If(int)")
    }
    // java: FlowGraphEmitter.java:931 PatchIf(int)
    pub fn patch_if(&mut self, cx: &mut Cx, target: i32) {
        let _ = (cx, target);
        asc_abc::unported_panic!("FlowGraphEmitter.java:931 PatchIf(int)")
    }
    // java: FlowGraphEmitter.java:960 Else()
    pub fn else_(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("FlowGraphEmitter.java:960 Else()")
    }
    // java: FlowGraphEmitter.java:984 PatchBreak(int)
    pub fn patch_break(&mut self, cx: &mut Cx, loop_index: i32) {
        let _ = (cx, loop_index);
        asc_abc::unported_panic!("FlowGraphEmitter.java:984 PatchBreak(int)")
    }
    // java: FlowGraphEmitter.java:1015 PatchContinue(int)
    pub fn patch_continue(&mut self, cx: &mut Cx, loop_index: i32) {
        let _ = (cx, loop_index);
        asc_abc::unported_panic!("FlowGraphEmitter.java:1015 PatchContinue(int)")
    }
    // java: FlowGraphEmitter.java:1047 PatchElse(int)
    pub fn patch_else(&mut self, cx: &mut Cx, target: i32) {
        let _ = (cx, target);
        asc_abc::unported_panic!("FlowGraphEmitter.java:1047 PatchElse(int)")
    }
    // java: FlowGraphEmitter.java:1075 Return(int)
    pub fn return_(&mut self, cx: &mut Cx, type_id: i32) {
        let _ = (cx, type_id);
        asc_abc::unported_panic!("FlowGraphEmitter.java:1075 Return(int)")
    }
    // java: FlowGraphEmitter.java:1102 LabelStatementBegin()
    pub fn label_statement_begin(&mut self) {
        asc_abc::unported_panic!("FlowGraphEmitter.java:1102 LabelStatementBegin()")
    }
    // java: FlowGraphEmitter.java:1107 LabelStatementEnd(int)
    pub fn label_statement_end(&mut self, cx: &mut Cx, loop_index: i32) {
        let _ = (cx, loop_index);
        asc_abc::unported_panic!("FlowGraphEmitter.java:1107 LabelStatementEnd(int)")
    }
    // java: FlowGraphEmitter.java:1117 LoopBegin()
    pub fn loop_begin(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("FlowGraphEmitter.java:1117 LoopBegin()")
    }
    // java: FlowGraphEmitter.java:1147 LoopEnd(int)
    pub fn loop_end(&mut self, cx: &mut Cx, kind: i32) {
        let _ = (cx, kind);
        asc_abc::unported_panic!("FlowGraphEmitter.java:1147 LoopEnd(int)")
    }
    // java: FlowGraphEmitter.java:1173 PatchLoopBegin(int)
    pub fn patch_loop_begin(&mut self, cx: &mut Cx, target: i32) {
        let _ = (cx, target);
        asc_abc::unported_panic!("FlowGraphEmitter.java:1173 PatchLoopBegin(int)")
    }
    // java: FlowGraphEmitter.java:1205 PatchSwitchBegin(int)
    pub fn patch_switch_begin(&mut self, cx: &mut Cx, addr: i32) {
        let _ = (cx, addr);
        asc_abc::unported_panic!("FlowGraphEmitter.java:1205 PatchSwitchBegin(int)")
    }
    // java: FlowGraphEmitter.java:1233 SwitchBegin()
    pub fn switch_begin(&mut self, cx: &mut Cx) {
        let _ = cx;
        asc_abc::unported_panic!("FlowGraphEmitter.java:1233 SwitchBegin()")
    }
}
