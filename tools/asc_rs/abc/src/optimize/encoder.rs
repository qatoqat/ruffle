// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of Encoder.java (state, configuration and the section callbacks)
//!
//! Owner: WP A2 (signatures: WP0d; module-internal signatures may be
//! refined). The opcode callbacks and the peephole window are in
//! [`super::peephole`].
//!
//! JAR: the shipped `Optimizer` never calls `removeMetadata()` or
//! `addMetadataToKeep()` (PORTING.md §5), so both, and the
//! `removeMetadata`/`keep_metadata` state, are not ported: every metadata
//! entry survives. `test()` (a debug self-check) is not ported.

use super::DecodeError;
use super::buffer::{ByteArrayPool2, BytecodeBuffer, BytecodeBuffer2, BytecodeBuffer3};
use super::decoder::Decoder;
use super::pool::ConstantPool;
use super::visit::AbcVisitor;

/// `Encoder.W`: the peephole window size.
pub const W: usize = 8;

/// Java `Encoder`.
#[derive(Clone, Debug)]
pub struct Encoder {
    /// `pool`: the merged constant pool (with its `IndexHistory`).
    pub pool: ConstantPool,
    /// `majorVersion`
    pub major_version: i32,
    /// `minorVersion`
    pub minor_version: i32,
    /// `poolIndex`: the input ABC being encoded.
    pub pool_index: i32,
    /// `opcodePass` (1 = collect targets, 2 = encode)
    pub opcode_pass: i32,
    /// `exPass`
    pub ex_pass: i32,
    /// `disableDebugging`
    pub disable_debugging: bool,
    /// `peepHole`
    pub peep_hole: bool,
    /// `methodInfo`
    pub method_info: BytecodeBuffer2,
    /// `metadataInfo`
    pub metadata_info: ByteArrayPool2,
    /// `classInfo`
    pub class_info: BytecodeBuffer2,
    /// `scriptInfo`
    pub script_info: BytecodeBuffer2,
    /// `methodBodies`
    pub method_bodies: BytecodeBuffer2,
    /// `opcodes`
    pub opcodes: BytecodeBuffer3,
    /// `exceptions`
    pub exceptions: BytecodeBuffer,
    /// `currentBuffer`: which buffer the section callbacks write to.
    pub current_buffer: CurrentBuffer,
    /// `pools`: the input pools (`addConstantPools`).
    pub pools: Vec<ConstantPool>,
    /// `window`: the last `W` opcode start offsets.
    pub window: [i32; W],
    /// `window_size`
    pub window_size: i32,
    /// `head`
    pub head: i32,
    /// `reachable`
    pub reachable: bool,
}

/// Java's `currentBuffer` reference, as a selector of the Encoder's own
/// buffers.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum CurrentBuffer {
    #[default]
    None,
    MethodInfo,
    ClassInfo,
    ScriptInfo,
    MethodBodies,
}

impl Encoder {
    // java: Encoder.java:36 Encoder(int, int)
    pub fn new(major_version: i32, minor_version: i32) -> Self {
        Encoder {
            pool: ConstantPool::default(),
            major_version,
            minor_version,
            pool_index: 0,
            opcode_pass: 0,
            ex_pass: 0,
            disable_debugging: false,
            peep_hole: false,
            method_info: BytecodeBuffer2::default(),
            metadata_info: ByteArrayPool2 {
                pool: Default::default(),
                size: 0,
                sizes: Vec::new(),
                indexes: Default::default(),
            },
            class_info: BytecodeBuffer2::default(),
            script_info: BytecodeBuffer2::default(),
            method_bodies: BytecodeBuffer2::default(),
            opcodes: BytecodeBuffer3::default(),
            exceptions: BytecodeBuffer::default(),
            current_buffer: CurrentBuffer::None,
            pools: Vec::new(),
            window: [0; W],
            window_size: 0,
            head: 0,
            reachable: true,
        }
    }

    // java: Encoder.java:67 enablePeepHole()
    pub fn enable_peep_hole(&mut self) {
        crate::unported_panic!("Encoder.java:67 enablePeepHole()")
    }
    // java: Encoder.java:72 disableDebugging()
    pub fn disable_debugging(&mut self) {
        crate::unported_panic!("Encoder.java:72 disableDebugging()")
    }
    // java: Encoder.java:88 addConstantPools(ConstantPool[])
    pub fn add_constant_pools(&mut self, pools: &[ConstantPool]) {
        let _ = pools;
        crate::unported_panic!("Encoder.java:88 addConstantPools(ConstantPool[])")
    }
    // java: Encoder.java:197 configure(Decoder[])
    pub fn configure(&mut self, decoders: &[Decoder]) -> Result<(), DecodeError> {
        let _ = decoders;
        crate::unported_panic!("Encoder.java:197 configure(Decoder[])")
    }
    // java: Encoder.java:261 useConstantPool(int)
    pub fn use_constant_pool(&mut self, index: i32) {
        let _ = index;
        crate::unported_panic!("Encoder.java:261 useConstantPool(int)")
    }
    // java: Encoder.java:266 toABC()
    pub fn to_abc(&mut self) -> Result<Vec<u8>, DecodeError> {
        crate::unported_panic!("Encoder.java:266 toABC()")
    }
    // java: Encoder.java:631 encodeMetaData(int, IntList)
    pub fn encode_meta_data(&mut self, kind: i32, metadata: &[i32]) {
        let _ = (kind, metadata);
        crate::unported_panic!("Encoder.java:631 encodeMetaData(int, IntList)")
    }
    // java: Encoder.java:651 trimMetadata(int[])
    pub fn trim_metadata(&mut self, metadata: &[i32]) -> Vec<i32> {
        let _ = metadata;
        crate::unported_panic!("Encoder.java:651 trimMetadata(int[])")
    }
}

impl AbcVisitor for Encoder {
    // java: Encoder.java:311 methodInfo(int, int[], int, int, int[], int[], int[])
    fn method_info(
        &mut self,
        return_type: i32,
        param_types: &[i32],
        native_name: i32,
        flags: i32,
        values: &[i32],
        value_kinds: &[i32],
        param_names: &[i32],
    ) {
        let _ = (
            return_type,
            param_types,
            native_name,
            flags,
            values,
            value_kinds,
            param_names,
        );
        crate::unported_panic!(
            "Encoder.java:311 methodInfo(int, int[], int, int, int[], int[], int[])"
        )
    }
    // java: Encoder.java:429 metadataInfo(int, int, int[], int[])
    fn metadata_info(&mut self, index: i32, name: i32, keys: &[i32], values: &[i32]) {
        let _ = (index, name, keys, values);
        crate::unported_panic!("Encoder.java:429 metadataInfo(int, int, int[], int[])")
    }
    // java: Encoder.java:469 startInstance(int, int, boolean, boolean, boolean, int[], int, int)
    fn start_instance(
        &mut self,
        name: i32,
        super_name: i32,
        is_dynamic: bool,
        is_final: bool,
        is_interface: bool,
        interfaces: &[i32],
        iinit: i32,
        protected_namespace: i32,
    ) {
        let _ = (
            name,
            super_name,
            is_dynamic,
            is_final,
            is_interface,
            interfaces,
            iinit,
            protected_namespace,
        );
        crate::unported_panic!(
            "Encoder.java:469 startInstance(int, int, boolean, boolean, boolean, int[], int, int)"
        )
    }
    // java: Encoder.java:505 endInstance()
    fn end_instance(&mut self) {
        crate::unported_panic!("Encoder.java:505 endInstance()")
    }
    // java: Encoder.java:510 startClass(int, int)
    fn start_class(&mut self, name: i32, cinit: i32) {
        let _ = (name, cinit);
        crate::unported_panic!("Encoder.java:510 startClass(int, int)")
    }
    // java: Encoder.java:517 endClass()
    fn end_class(&mut self) {
        crate::unported_panic!("Encoder.java:517 endClass()")
    }
    // java: Encoder.java:522 startScript(int)
    fn start_script(&mut self, init_id: i32) {
        let _ = init_id;
        crate::unported_panic!("Encoder.java:522 startScript(int)")
    }
    // java: Encoder.java:529 endScript()
    fn end_script(&mut self) {
        crate::unported_panic!("Encoder.java:529 endScript()")
    }
    // java: Encoder.java:534 startMethodBody(int, int, int, int, int, int, long)
    fn start_method_body(
        &mut self,
        method_info: i32,
        max_stack: i32,
        max_regs: i32,
        scope_depth: i32,
        max_scope: i32,
        code_start: i32,
        code_length: i64,
    ) {
        let _ = (
            method_info,
            max_stack,
            max_regs,
            scope_depth,
            max_scope,
            code_start,
            code_length,
        );
        crate::unported_panic!(
            "Encoder.java:534 startMethodBody(int, int, int, int, int, int, long)"
        )
    }
    // java: Encoder.java:547 endMethodBody()
    fn end_method_body(&mut self) {
        crate::unported_panic!("Encoder.java:547 endMethodBody()")
    }
    // java: Encoder.java:554 startOpcodes(int)
    fn start_opcodes(&mut self, method_info: i32) {
        let _ = method_info;
        crate::unported_panic!("Encoder.java:554 startOpcodes(int)")
    }
    // java: Encoder.java:558 endOpcodes()
    fn end_opcodes(&mut self) {
        crate::unported_panic!("Encoder.java:558 endOpcodes()")
    }
    // java: Encoder.java:571 exception(long, long, long, int, int)
    fn exception(&mut self, start: i64, end: i64, target: i64, ty: i32, name: i32) {
        let _ = (start, end, target, ty, name);
        crate::unported_panic!("Encoder.java:571 exception(long, long, long, int, int)")
    }
    // java: Encoder.java:586 startExceptions(int)
    fn start_exceptions(&mut self, exception_count: i32) {
        let _ = exception_count;
        crate::unported_panic!("Encoder.java:586 startExceptions(int)")
    }
    // java: Encoder.java:594 endExceptions()
    fn end_exceptions(&mut self) {
        crate::unported_panic!("Encoder.java:594 endExceptions()")
    }
    // java: Encoder.java:606 traitCount(int)
    fn trait_count(&mut self, trait_count: i32) {
        let _ = trait_count;
        crate::unported_panic!("Encoder.java:606 traitCount(int)")
    }
    // java: Encoder.java:666 slotTrait(int, int, int, int, int, int, int[])
    fn slot_trait(
        &mut self,
        trait_kind: i32,
        name: i32,
        slot_id: i32,
        ty: i32,
        value: i32,
        value_kind: i32,
        metadata: &[i32],
    ) {
        let _ = (trait_kind, name, slot_id, ty, value, value_kind, metadata);
        crate::unported_panic!("Encoder.java:666 slotTrait(int, int, int, int, int, int, int[])")
    }
    // java: Encoder.java:747 methodTrait(int, int, int, int, int[])
    fn method_trait(
        &mut self,
        trait_kind: i32,
        name: i32,
        disp_id: i32,
        method_info: i32,
        metadata: &[i32],
    ) {
        let _ = (trait_kind, name, disp_id, method_info, metadata);
        crate::unported_panic!("Encoder.java:747 methodTrait(int, int, int, int, int[])")
    }
    // java: Encoder.java:764 classTrait(int, int, int, int, int[])
    fn class_trait(
        &mut self,
        kind: i32,
        name: i32,
        slot_id: i32,
        class_index: i32,
        metadata: &[i32],
    ) {
        let _ = (kind, name, slot_id, class_index, metadata);
        crate::unported_panic!("Encoder.java:764 classTrait(int, int, int, int, int[])")
    }
    // java: Encoder.java:780 functionTrait(int, int, int, int, int[])
    fn function_trait(
        &mut self,
        kind: i32,
        name: i32,
        slot_id: i32,
        method_info: i32,
        metadata: &[i32],
    ) {
        let _ = (kind, name, slot_id, method_info, metadata);
        crate::unported_panic!("Encoder.java:780 functionTrait(int, int, int, int, int[])")
    }
}
