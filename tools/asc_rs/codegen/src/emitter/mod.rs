// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ActionBlockEmitter.java (state; the methods are in the submodules)
//!
//! [`AbcEmitter`] is Java's `ActionBlockEmitter` (DESIGN.md §2.9, §3): every
//! instance field, and every method as a signature in the submodule of its
//! owner (see each file's header). Owners: `pools`/`finish` WP I1,
//! `infos`/`traits`/`method` WP I2, `property`/`call`/`ops` WP I3,
//! `control`/`exceptions`/`regs`/`debug` WP I4.
//!
//! Conventions:
//! - Java's `cx` field is the `cx: &mut Cx` parameter of every method that
//!   reads it, or that takes a name (`String`, `QName`) or a semantic object
//!   (`ObjectValue`, `Slot`, `TypeValue`, `Namespaces`, …), transitively over
//!   the Java call graph. The disp-id and info name tables
//!   (`global_method_names`, `method_infos`, `metadata_infos` and their maps)
//!   live in the session's [`EmitUnit`](asc_sema::unit::EmitUnit) `self.unit`,
//!   because FlowAnalyzer reaches them through `Builder.Method` (DESIGN.md §0.6).
//! - Raw writers `Xxx(ByteList code, …)` are `op_xxx(…)` (NAMING.md R5) and
//!   write to `self.ab.code`.
//! - `Emitter` base fields (`doing_method`, position) are `self.es`.
//! - The listing/debug-printing state (`show_instructions`, `show_linenums`,
//!   `code_out`, `header_out`, `bytecodeFactory.show_bytecode`) is dropped,
//!   and so are the `ByteCodeFactory` caches (DESIGN.md §2.10) and the
//!   write-only `nsConstants` map (PORTING.md §1 #34).
//!
//! Not ported:
//! - `formatNSKind` (:540, IL listing only (`printNamespaceSet`))
//! - `getBinaryName` (:1322, IL listing only)
//! - `unHex` (:1416, moved to `asc_sema::numeric` (DESIGN.md §0.6))
//! - `getDecimalValueOrInt` (:1436, moved to `asc_sema::numeric`)
//! - `getDoubleValueOrInt` (:1547, moved to `asc_sema::numeric`)
//! - `getValueOfNumberLiteral` (:1687, moved to `asc_sema::numeric` (ConfigurationEvaluator/ConstantEvaluator call it there))
//! - `getUnaryName` (:1790, IL listing only)
//! - `stringToDouble` (:1855, never called (PORTING.md §3))
//! - `getTypeOfNumberLiteral` (:2077, never called)
//! - `printNamespaceSet` (:3079, IL listing only (`show_instructions`))
//! - `il_str` (:8537, IL listing)
//! - `cleanupString` (:8555, `.h`/`.cpp` native table output)
//! - `cleanupName` (:8567, `.h`/`.cpp` native table output)
//! - `dumpCpoolVars` (:8586, `.h`/`.cpp` native table output)
//! - `dumpPackageInfos` (:8611, `.h`/`.cpp` native table output)
//! - `header_str` (:8634, `.h`/`.cpp` native table output)
//!
//! Merged forwarding overloads (NAMING.md R3), called with the defaults:
//! - `addNamespace(ObjectValue)` (:527) R3: `add_namespace(cx, ns, -1)`
//! - `StartMethod()` (:931) R3: `start_method(cx, "", 0, 0, 0, false, 0)`
//! - `GetPackageInfo(String)` (:1249) R3: `get_package_info(cx, name, false)`
//! - `Iftrue(ByteList)` (:6684) R3: `op_iftrue(0)`
//! - `Iffalse(ByteList)` (:6701) R3: `op_iffalse(0)`
//! - `Ifeq(ByteList)` (:6718) R3: `op_ifeq(0)`
//! - `Ifne(ByteList)` (:6735) R3: `op_ifne(0)`
//! - `Iflt(ByteList)` (:6752) R3: `op_iflt(0)`
//! - `Ifle(ByteList)` (:6769) R3: `op_ifle(0)`
//! - `Ifgt(ByteList)` (:6786) R3: `op_ifgt(0)`
//! - `Ifge(ByteList)` (:6803) R3: `op_ifge(0)`
//! - `Ifstricteq(ByteList)` (:6820) R3: `op_ifstricteq(0)`
//! - `Ifstrictne(ByteList)` (:6837) R3: `op_ifstrictne(0)`
//! - `Ifnlt(ByteList)` (:6854) R3: `op_ifnlt(0)`
//! - `Ifnle(ByteList)` (:6871) R3: `op_ifnle(0)`
//! - `Ifngt(ByteList)` (:6888) R3: `op_ifngt(0)`
//! - `Ifnge(ByteList)` (:6905) R3: `op_ifnge(0)`

mod call;
mod control;
pub mod debug;
mod exceptions;
mod finish;
mod infos;
mod method;
mod ops;
mod pools;
mod property;
mod regs;
mod traits;

use asc_sema::Cx;
use asc_sema::idx::{Atom, UnitId};
use asc_sema::passes::EmitState;
use asc_sema::value::QName;

use crate::block::ActionBlock;
use debug::DebugInfo;

/// `ActionBlockEmitter.MAJOR` (ABC major version)
pub const MAJOR: i32 = 46;
/// `ActionBlockEmitter.MINOR`
pub const MINOR: i32 = 16;
/// `ActionBlockConstants.MINORwithDECIMAL`
pub const MINOR_WITH_DECIMAL: i32 = 17;
/// `ActionBlockEmitter.MAXUINT` (`Integer.MAX_VALUE * 2 + 1`)
pub const MAXUINT: i64 = 4_294_967_295;
/// `ActionBlockEmitter.DI_BAD`
pub const DI_BAD: i32 = 0;
/// `ActionBlockEmitter.DI_LOCAL`
pub const DI_LOCAL: i32 = 1;

/// `ActionBlockEmitter.IKIND_*`: the kind of the last instruction emitted
/// (`last_in`), used by `CheckType` to fold coerces.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
#[repr(i32)]
pub enum InstrKind {
    /// Java's initial `last_in` value (`0`, no `IKIND` constant).
    #[default]
    None = 0,
    /// `IKIND_push`
    Push = 1,
    /// `IKIND_other`
    Other = 2,
    /// `IKIND_coerce`
    Coerce = 3,
}

/// `ActionBlockEmitter.ExceptionBlock`
#[derive(Clone, Debug)]
pub struct ExceptionBlock {
    /// `try_start`
    pub try_start: i32,
    /// `try_end`
    pub try_end: i32,
    /// `fixups`
    pub fixups: Vec<i32>,
    /// `finallyAddrs`
    pub finally_addrs: Vec<i32>,
    /// `scopeIndex` (`-1`)
    pub scope_index: i32,
    /// `hasFinally`
    pub has_finally: bool,
    /// `cur_locals`
    pub cur_locals: i32,
    /// `loop_index` (`-1`)
    pub loop_index: i32,
}

impl Default for ExceptionBlock {
    // java: ActionBlockEmitter.java:457 ExceptionBlock() (field initialisers)
    fn default() -> Self {
        ExceptionBlock {
            try_start: 0,
            try_end: 0,
            fixups: Vec::new(),
            finally_addrs: Vec::new(),
            scope_index: -1,
            has_finally: false,
            cur_locals: 0,
            loop_index: -1,
        }
    }
}

/// Java `ActionBlockEmitter`: the ABC writer for one emit unit (one per
/// `Compiler` run; `ScriptCompiler` shares one main emitter).
#[derive(Debug)]
pub struct AbcEmitter {
    /// The `Emitter` base fields.
    pub es: EmitState,
    /// The name tables shared with sema (`global_method_names`,
    /// `method_infos(_map)`, `metadata_infos(_map)`): `cx.sema.units[unit]`.
    pub unit: UnitId,
    /// `ab`: the pools, tables and the current method's code.
    pub ab: ActionBlock,
    /// `max_locals`
    pub max_locals: i32,
    /// `cur_locals`
    pub cur_locals: i32,
    /// `max_stack`
    pub max_stack: i32,
    /// `cur_stack`
    pub cur_stack: i32,
    /// `max_scope`
    pub max_scope: i32,
    /// `cur_scope`
    pub cur_scope: i32,
    /// `max_params`
    pub max_params: i32,
    /// `scriptname`
    pub scriptname: Atom,
    /// `modulename` (never assigned in asc; `null`)
    pub modulename: Option<Atom>,
    /// `exceptionBlocks`
    pub exception_blocks: Vec<ExceptionBlock>,
    /// `if_addrs`
    pub if_addrs: Vec<i32>,
    /// `try_addrs`
    pub try_addrs: Vec<i32>,
    /// `else_addrs`
    pub else_addrs: Vec<i32>,
    /// `loopbegin_addrs`
    pub loopbegin_addrs: Vec<i32>,
    /// `break_addrs`
    pub break_addrs: Vec<Vec<i32>>,
    /// `break_scope_depth`
    pub break_scope_depth: Vec<i32>,
    /// `break_temp_count`
    pub break_temp_count: Vec<i32>,
    /// `continue_addrs`
    pub continue_addrs: Vec<Vec<i32>>,
    /// `continue_scope_depth`
    pub continue_scope_depth: Vec<i32>,
    /// `switchbegin_addrs`
    pub switchbegin_addrs: Vec<i32>,
    /// `case_addrs`
    pub case_addrs: Vec<Vec<i32>>,
    /// `default_addrs`
    pub default_addrs: Vec<i32>,
    /// `seen_default_case`
    pub seen_default_case: Vec<i32>,
    /// `sets_dxns`
    pub sets_dxns: bool,
    /// `class_infos`: `GetClassInfo` order (ORDERING: first call; do not reorder).
    pub class_infos: Vec<QName>,
    /// `package_infos`: `GetPackageInfo` order.
    pub package_infos: Vec<Atom>,
    /// `stackDepthStack`
    pub stack_depth_stack: Vec<i32>,
    /// `scopeDepthStack`
    pub scope_depth_stack: Vec<i32>,
    /// `last_in`
    pub last_in: InstrKind,
    /// `last_ip`
    pub last_ip: i32,
    /// `doingAPIVersioning` (set by `apiVersioning()`)
    pub doing_api_versioning: bool,
    /// `emit_debug_info` (`-d`)
    pub emit_debug_info: bool,
    /// `emit_code_hints` (`emit_debug_info || emit_code_hints`)
    pub emit_code_hints: bool,
    /// `debug_info`
    pub debug_info: DebugInfo,
    /// `native_method_count`
    pub native_method_count: i32,
    /// `native_class_count`
    pub native_class_count: i32,
    /// `native_package_count` (starts at 1)
    pub native_package_count: i32,
}

impl AbcEmitter {
    /// `ActionBlockEmitter(cx, scriptname, code_out, header_out,
    /// show_instructions, show_bytecode, show_linenums, emit_debug_info,
    /// emit_code_hints)`; the shorter constructors forward with
    /// `emit_debug_info = emit_code_hints = false` (R3). Allocates this
    /// emitter's [`EmitUnit`](asc_sema::unit::EmitUnit); the caller makes it
    /// current with `cx.sema.statics.emitter = Some(em.unit)` (Java
    /// `cx.setEmitter`).
    // java: ActionBlockEmitter.java:8674 ActionBlockEmitter(Context, String, PrintWriter, PrintWriter, boolean, boolean, boolean, boolean, boolean) + :8656, :8662
    pub fn new(
        cx: &mut Cx,
        scriptname: Atom,
        emit_debug_info: bool,
        emit_code_hints: bool,
    ) -> Self {
        let unit = cx.sema.units.push(asc_sema::unit::EmitUnit::new());
        let ab = ActionBlock::new(cx);
        AbcEmitter {
            es: EmitState::default(),
            unit,
            ab,
            max_locals: 0,
            cur_locals: 0,
            max_stack: 0,
            cur_stack: 0,
            max_scope: 0,
            cur_scope: 0,
            max_params: 0,
            scriptname,
            modulename: None,
            exception_blocks: Vec::new(),
            if_addrs: Vec::new(),
            try_addrs: Vec::new(),
            else_addrs: Vec::new(),
            loopbegin_addrs: Vec::new(),
            break_addrs: Vec::new(),
            break_scope_depth: Vec::new(),
            break_temp_count: Vec::new(),
            continue_addrs: Vec::new(),
            continue_scope_depth: Vec::new(),
            switchbegin_addrs: Vec::new(),
            case_addrs: Vec::new(),
            default_addrs: Vec::new(),
            seen_default_case: Vec::new(),
            sets_dxns: false,
            class_infos: Vec::new(),
            package_infos: Vec::new(),
            stack_depth_stack: Vec::new(),
            scope_depth_stack: Vec::new(),
            last_in: InstrKind::None,
            last_ip: 0,
            doing_api_versioning: false,
            emit_debug_info,
            // debug implies code hints.
            emit_code_hints: emit_debug_info || emit_code_hints,
            debug_info: DebugInfo::default(),
            native_method_count: 0,
            native_class_count: 0,
            native_package_count: 1,
        }
    }
}
