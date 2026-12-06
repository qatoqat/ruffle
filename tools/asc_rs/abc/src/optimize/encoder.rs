// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of Encoder.java (state, configuration and the section callbacks)
//!
//! Owner: WP A2. The opcode callbacks and the peephole window are in
//! [`super::peephole`].
//!
//! ORDERING: every output pool index is assigned by the first
//! `IndexHistory.getIndex` call made from these callbacks (and from the opcode
//! callbacks), in Decoder visit order; do not reorder the calls.
//!
//! JAR: the shipped `Optimizer` never calls `removeMetadata()` or
//! `addMetadataToKeep()` (PORTING.md §5.2 #1), so both, and the
//! `removeMetadata`/`keep_metadata` state, are not ported: every metadata
//! entry survives. `test()` (a debug self-check whose body is commented out)
//! is not ported.
//!
//! Java exceptions thrown inside a visitor callback (which returns `void`)
//! unwind through the Decoder to `Optimizer.optimize`, which returns `null`.
//! The callbacks here return `()`, so such a failure is recorded in
//! [`Encoder::error`] (first one wins) and `optimize` checks it after every
//! section loop.

// Java-shaped callbacks (`startInstance` has eight parameters).
#![allow(clippy::too_many_arguments)]

use super::DecodeError;
use super::buffer::{ByteArrayPool2, BytecodeBuffer, BytecodeBuffer2, BytecodeBuffer3};
use super::decoder::Decoder;
use super::pool::{ConstantPool, cp};
use super::visit::AbcVisitor;
use crate::consts::*;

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
    /// `opcodePass` (1 = encode, 2 = patch the jumps)
    pub opcode_pass: i32,
    /// `exPass` (1 = skip, 2 = encode the exception table)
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
    /// `currentBuffer`: which buffer the trait callbacks write to.
    pub current_buffer: CurrentBuffer,
    /// `pools`: the input pools (`addConstantPools`).
    pub pools: Vec<ConstantPool>,
    /// `window`: the start offsets of the last `W` opcodes (a ring).
    pub window: [i32; W],
    /// `window_size`
    pub window_size: i32,
    /// `head`
    pub head: i32,
    /// `reachable` (declared in Java, never read or written after init)
    pub reachable: bool,
    /// The first exception a callback "threw" (see the module docs).
    pub error: Option<DecodeError>,
}

/// Java's `currentBuffer` reference, as a selector of the Encoder's own
/// buffers (`null` = [`CurrentBuffer::None`]).
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum CurrentBuffer {
    #[default]
    None,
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
            metadata_info: ByteArrayPool2::new(Vec::new()),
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
            error: None,
        }
    }

    // java: Encoder.java:67 enablePeepHole()
    pub fn enable_peep_hole(&mut self) {
        self.peep_hole = true;
    }

    // java: Encoder.java:72 disableDebugging()
    pub fn disable_debugging(&mut self) {
        self.disable_debugging = true;
        self.history().disable_debugging();
    }

    /// `addConstantPools(ConstantPool[])`. Java shares the pools (and their
    /// input buffers) with the decoders; here the Encoder keeps copies, which
    /// is equivalent: the Encoder only reads them through position-restoring
    /// seeks.
    // java: Encoder.java:88 addConstantPools(ConstantPool[])
    pub fn add_constant_pools(&mut self, pools: &[ConstantPool]) {
        self.pools = pools.to_vec();
        self.pool = ConstantPool::merge(pools);
        if self.disable_debugging {
            self.history().disable_debugging();
        }
    }

    // java: Encoder.java:197 configure(Decoder[])
    pub fn configure(&mut self, decoders: &[Decoder]) -> Result<(), DecodeError> {
        let (estimated_size, sizes, total) = section_sizes(decoders, |d| {
            (d.method_info.estimated_size, d.method_info.size())
        });
        self.method_info = BytecodeBuffer2::new(estimated_size, sizes);
        self.method_info.buf.write_u32(i64::from(total));

        let (_, sizes, _) = section_sizes(decoders, |d| {
            (d.metadata_info.estimated_size, d.metadata_info.size())
        });
        self.metadata_info = ByteArrayPool2::new(sizes);

        let (estimated_size, sizes, total) = section_sizes(decoders, |d| {
            (d.class_info.estimated_size, d.class_info.size())
        });
        self.class_info = BytecodeBuffer2::new(estimated_size, sizes);
        self.class_info.buf.write_u32(i64::from(total));

        let (estimated_size, sizes, total) = section_sizes(decoders, |d| {
            (d.script_info.estimated_size, d.script_info.size())
        });
        self.script_info = BytecodeBuffer2::new(estimated_size, sizes);
        self.script_info.buf.write_u32(i64::from(total));

        let (estimated_size, sizes, total) = section_sizes(decoders, |d| {
            (d.method_bodies.estimated_size, d.method_bodies.size())
        });
        self.method_bodies = BytecodeBuffer2::new(estimated_size, sizes);
        self.method_bodies.buf.write_u32(i64::from(total));

        self.opcodes = BytecodeBuffer3::new(4096);
        self.exceptions = BytecodeBuffer::with_capacity(4096);
        Ok(())
    }

    // java: Encoder.java:261 useConstantPool(int)
    pub fn use_constant_pool(&mut self, index: i32) {
        self.pool_index = index;
    }

    /// The optimized ABC. (Java returns `null` on an `IOException` from a
    /// `ByteArrayOutputStream`, which cannot happen.)
    // java: Encoder.java:266 toABC()
    pub fn to_abc(&mut self) -> Result<Vec<u8>, DecodeError> {
        let mut out = vec![
            self.minor_version as u8,
            (self.minor_version >> 8) as u8,
            self.major_version as u8,
            (self.major_version >> 8) as u8,
        ];

        // ConstantPool.writeTo(OutputStream) (ConstantPool.java:614):
        // `history.writeTo(in); in.writeTo(out)` on the merged pool's fresh buffer.
        let mut cpool = BytecodeBuffer::with_capacity(0);
        self.history().write_to(&mut cpool);
        out.extend_from_slice(cpool.as_bytes());

        out.extend_from_slice(self.method_info.buf.as_bytes());
        let mut metadata = BytecodeBuffer::with_capacity(self.metadata_info.size());
        self.metadata_info.write_to(&mut metadata);
        out.extend_from_slice(metadata.as_bytes());
        out.extend_from_slice(self.class_info.buf.as_bytes());
        out.extend_from_slice(self.script_info.buf.as_bytes());
        out.extend_from_slice(self.method_bodies.buf.as_bytes());
        Ok(out)
    }

    /// `pool.history`: the merged pool's `IndexHistory`.
    // java: Encoder.java:74 pool.history
    pub(crate) fn history(&mut self) -> &mut super::pool::IndexHistory {
        self.pool
            .history
            .as_deref_mut()
            .expect("asc: Encoder used before addConstantPools (NPE on pool.history)")
    }

    /// `pool.history.getIndex(poolIndex, kind, index)`: the output index of an
    /// input pool entry, numbered on first use.
    // java: ConstantPool.java:690 IndexHistory.getIndex(int, int, int) (called as pool.history.getIndex(poolIndex, kind, index))
    pub(crate) fn history_index(&mut self, kind: i32, index: i32) -> i32 {
        let pool_index = self.pool_index;
        self.history().get_index(pool_index, kind, index)
    }

    /// The buffer `currentBuffer` refers to.
    // java: Encoder.java:63 currentBuffer
    fn current(&mut self) -> &mut BytecodeBuffer {
        match self.current_buffer {
            CurrentBuffer::ClassInfo => &mut self.class_info.buf,
            CurrentBuffer::ScriptInfo => &mut self.script_info.buf,
            CurrentBuffer::MethodBodies => &mut self.method_bodies.buf,
            CurrentBuffer::None => {
                panic!("asc: trait callback outside a class/script/body (NPE on currentBuffer)")
            }
        }
    }

    /// The exception a callback "threw" since the last check, if any (where
    /// Java's would have unwound into `Optimizer.optimize`'s `catch`).
    // java: Optimizer.java:161 catch (Throwable ex) { ex.printStackTrace(); skipFrame = true; break; }
    pub fn check(&mut self) -> Result<(), DecodeError> {
        let history_error = self.pool.history.as_mut().and_then(|h| h.error.take());
        match self.error.take().or(history_error) {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    /// Records the first exception a callback "throws".
    // java: Optimizer.java:161 catch (Throwable ex) (the exception unwinding out of a callback)
    fn fail(&mut self, e: DecodeError) {
        if self.error.is_none() {
            self.error = Some(e);
        }
    }

    // java: Encoder.java:631 encodeMetaData(int, IntList)
    pub fn encode_meta_data(&mut self, kind: i32, metadata: &[i32]) {
        if ((kind >> 4) & TRAIT_FLAG_METADATA) != 0 {
            let buf = self.current();
            // Java's `metadata == null` branch is unreachable: trimMetadata
            // always returns a list.
            buf.write_u32(metadata.len() as i64);
            for &m in metadata {
                buf.write_u32(i64::from(m));
            }
        }
    }

    // java: Encoder.java:651 trimMetadata(int[])
    pub fn trim_metadata(&mut self, metadata: &[i32]) -> Vec<i32> {
        metadata
            .iter()
            .map(|&m| self.metadata_info.get_index(self.pool_index, m))
            .filter(|&new_index| new_index != -1)
            .collect()
    }

    /// The `value_kind` → `IndexHistory.cp_*` switch shared by `methodInfo`
    /// and `slotTrait`; `-1` for a kind no pool holds.
    // java: Encoder.java:356 methodInfo(...) switch (value_kinds[i]) (same switch at :681 slotTrait)
    fn value_pool(value_kind: i32) -> i32 {
        let Ok(value_kind) = u8::try_from(value_kind) else {
            return -1;
        };
        match value_kind {
            CONSTANT_UTF8 => cp::STRING,
            CONSTANT_INTEGER => cp::INT,
            CONSTANT_UINTEGER => cp::UINT,
            CONSTANT_DOUBLE => cp::DOUBLE,
            CONSTANT_DECIMAL => cp::DECIMAL,
            CONSTANT_NAMESPACE
            | CONSTANT_PRIVATENAMESPACE
            | CONSTANT_PACKAGENAMESPACE
            | CONSTANT_PACKAGEINTERNALNS
            | CONSTANT_PROTECTEDNAMESPACE
            | CONSTANT_EXPLICITNAMESPACE
            | CONSTANT_STATICPROTECTEDNS => cp::NS,
            CONSTANT_QNAME | CONSTANT_QNAMEA | CONSTANT_MULTINAME | CONSTANT_MULTINAMEA
            | CONSTANT_TYPENAME => cp::MN,
            CONSTANT_NAMESPACE_SET => cp::NSSET,
            _ => -1,
        }
    }

    /// The output index of a default/slot value: booleans, `null` and kind 0
    /// keep their index (no pool holds them); everything else goes through
    /// the `IndexHistory`.
    // java: Encoder.java:396 methodInfo(...) switch(value_kinds[i]) (same switch at :720 slotTrait)
    fn value_index(&mut self, value_kind: i32, value: i32) -> i32 {
        match value_kind {
            0 => value,
            k if k == i32::from(CONSTANT_FALSE)
                || k == i32::from(CONSTANT_TRUE)
                || k == i32::from(CONSTANT_NULL) =>
            {
                value
            }
            _ => match Self::value_pool(value_kind) {
                -1 => self.unknown_kind_index(value),
                kind => self.history_index(kind, value),
            },
        }
    }

    /// QUIRK: `getIndex(poolIndex, -1, value)` for a value kind no pool holds
    /// (Java first prints "don't know what constant type it is"). With kind
    /// -1, `calculateIndex` skips every section and lands in the int range;
    /// if that slot is already numbered its output index is returned,
    /// otherwise `decodeOnDemand` dereferences a `null` positions array and
    /// the NPE unwinds out of the optimizer. Unreachable for asc's own output.
    // java: ConstantPool.java:690 IndexHistory.getIndex(int, int, int) (with kind == -1)
    fn unknown_kind_index(&mut self, value: i32) -> i32 {
        if value == 0 {
            return 0;
        }
        let pool_index = self.pool_index;
        let history = self.history();
        let i = history.calculate_index(pool_index, -1, value);
        match usize::try_from(i)
            .ok()
            .and_then(|i| history.map.get(i).copied())
        {
            Some(mapped) if mapped != 0 => mapped,
            _ => {
                self.fail(DecodeError::new(format!(
                    "constant of unknown kind (index {value}) in a default value"
                )));
                0
            }
        }
    }
}

/// `estimatedSize` sum, per-input `size()`s and their total, for one section
/// (the five loops at the top of `configure`).
// java: Encoder.java:199 configure(Decoder[]) (one of its five section loops)
fn section_sizes(
    decoders: &[Decoder],
    section: impl Fn(&Decoder) -> (i32, i32),
) -> (i32, Vec<i32>, i32) {
    let mut estimated_size = 0i32;
    let mut total = 0i32;
    let sizes = decoders
        .iter()
        .map(|d| {
            let (estimated, size) = section(d);
            estimated_size = estimated_size.wrapping_add(estimated);
            total = total.wrapping_add(size);
            size
        })
        .collect();
    (estimated_size, sizes, total)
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
        // Java's `null` arrays arrive here as empty slices; every use below
        // treats `null` and empty alike.
        self.method_info.buf.write_u32(param_types.len() as i64);

        let ret = self.history_index(cp::MN, return_type);
        self.method_info.buf.write_u32(i64::from(ret));

        for &param_type in param_types {
            let p = self.history_index(cp::MN, param_type);
            self.method_info.buf.write_u32(i64::from(p));
        }

        let native = if self.disable_debugging {
            0
        } else {
            self.history_index(cp::STRING, native_name)
        };
        self.method_info.buf.write_u32(i64::from(native));

        let mut flags = flags;
        if self.disable_debugging {
            // Nuke the param names if we're getting rid of debugging info.
            flags &= !METHOD_HASPARAMNAMES;
        }

        self.method_info.buf.write_u8(flags);

        if (flags & METHOD_HASOPTIONAL) != 0 {
            self.method_info.buf.write_u32(values.len() as i64);
        }

        for (&value, &value_kind) in values.iter().zip(value_kinds) {
            let new_index = self.value_index(value_kind, value);
            self.method_info.buf.write_u32(i64::from(new_index));
            self.method_info.buf.write_u8(value_kind);
        }

        if (flags & METHOD_HASPARAMNAMES) != 0 {
            for _ in param_names {
                // QUIRK: writes the *return type* index as a string once per
                // parameter name (Encoder.java:420). Unreachable from the
                // optimizer, which always disables debugging.
                let n = self.history_index(cp::STRING, return_type);
                self.method_info.buf.write_u32(i64::from(n));
            }
        }
    }

    // java: Encoder.java:429 metadataInfo(int, int, int[], int[])
    fn metadata_info(&mut self, index: i32, name: i32, keys: &[i32], values: &[i32]) {
        // `String s = pools[poolIndex].getString(name)` only feeds the
        // removeMetadata test, which the jar never enables (JAR:
        // Optimizer.java:136). The read is kept for its failure behaviour:
        // a bad string index throws out of the optimizer.
        {
            let pool = &self.pools[self.pool_index as usize];
            if let Err(e) = pool.get_string(&pool.input, name) {
                // Java catches DecoderException here and drops the entry; an
                // out-of-range read (AIOOBE) unwinds instead. The Rust reader
                // reports both as DecodeError; neither happens on an ABC the
                // Decoder accepted.
                self.fail(e);
                return;
            }
        }

        let mut b = BytecodeBuffer::with_capacity(6);
        let n = self.history_index(cp::STRING, name);
        b.write_u32(i64::from(n));
        b.write_u32(keys.len() as i64);

        for &key in keys {
            let k = self.history_index(cp::STRING, key);
            b.write_u32(i64::from(k));
        }

        for &value in values {
            let v = self.history_index(cp::STRING, value);
            b.write_u32(i64::from(v));
        }

        self.metadata_info
            .add_byte_array(self.pool_index, index, &b);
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
        let n = self.history_index(cp::MN, name);
        self.class_info.buf.write_u32(i64::from(n));
        let s = self.history_index(cp::MN, super_name);
        self.class_info.buf.write_u32(i64::from(s));

        let mut flags = 0;
        if is_final {
            flags |= CLASS_FLAG_FINAL;
        }
        if !is_dynamic {
            flags |= CLASS_FLAG_SEALED;
        }
        if is_interface {
            flags |= CLASS_FLAG_INTERFACE;
        }
        if protected_namespace != 0 {
            flags |= CLASS_FLAG_PROTECTED;
        }
        self.class_info.buf.write_u8(flags);

        if protected_namespace != 0 {
            let ns = self.history_index(cp::NS, protected_namespace);
            self.class_info.buf.write_u32(i64::from(ns));
        }

        self.class_info.buf.write_u32(interfaces.len() as i64);

        for &interface in interfaces {
            let i = self.history_index(cp::MN, interface);
            self.class_info.buf.write_u32(i64::from(i));
        }

        let init = self.method_info.get_index(self.pool_index, iinit);
        self.class_info.buf.write_u32(i64::from(init));

        self.current_buffer = CurrentBuffer::ClassInfo;
    }

    // java: Encoder.java:505 endInstance()
    fn end_instance(&mut self) {
        self.current_buffer = CurrentBuffer::None;
    }

    // java: Encoder.java:510 startClass(int, int)
    fn start_class(&mut self, _name: i32, cinit: i32) {
        let init = self.method_info.get_index(self.pool_index, cinit);
        self.class_info.buf.write_u32(i64::from(init));

        self.current_buffer = CurrentBuffer::ClassInfo;
    }

    // java: Encoder.java:517 endClass()
    fn end_class(&mut self) {
        self.current_buffer = CurrentBuffer::None;
    }

    // java: Encoder.java:522 startScript(int)
    fn start_script(&mut self, init_id: i32) {
        let init = self.method_info.get_index(self.pool_index, init_id);
        self.script_info.buf.write_u32(i64::from(init));

        self.current_buffer = CurrentBuffer::ScriptInfo;
    }

    // java: Encoder.java:529 endScript()
    fn end_script(&mut self) {
        self.current_buffer = CurrentBuffer::None;
    }

    // java: Encoder.java:534 startMethodBody(int, int, int, int, int, int, long)
    fn start_method_body(
        &mut self,
        method_info: i32,
        max_stack: i32,
        max_regs: i32,
        scope_depth: i32,
        max_scope: i32,
        _code_start: i32,
        _code_length: i64,
    ) {
        let mi = self.method_info.get_index(self.pool_index, method_info);
        let body = &mut self.method_bodies.buf;
        body.write_u32(i64::from(mi));
        body.write_u32(i64::from(max_stack));
        body.write_u32(i64::from(max_regs));
        body.write_u32(i64::from(scope_depth));
        body.write_u32(i64::from(max_scope));

        self.current_buffer = CurrentBuffer::MethodBodies;
        self.opcode_pass = 1;
        self.ex_pass = 1;
    }

    // java: Encoder.java:547 endMethodBody()
    fn end_method_body(&mut self) {
        self.current_buffer = CurrentBuffer::None;
        self.opcodes.clear();
        self.exceptions.clear();
    }

    // java: Encoder.java:554 startOpcodes(int)
    fn start_opcodes(&mut self, _method_info: i32) {}

    // java: Encoder.java:558 endOpcodes()
    fn end_opcodes(&mut self) {
        if self.opcode_pass == 1 {
            self.opcode_pass = 2;
        } else if self.opcode_pass == 2 {
            let size = self.opcodes.buf.size();
            self.method_bodies.buf.write_u32(i64::from(size));
            self.method_bodies
                .buf
                .write_bytes(&self.opcodes.buf, 0, size);
        }
    }

    // java: Encoder.java:571 exception(long, long, long, int, int)
    fn exception(&mut self, start: i64, end: i64, target: i64, ty: i32, name: i32) {
        if self.ex_pass == 2 {
            let start = self.opcodes.get_offset(start);
            self.exceptions.write_u32(start);
            let end = self.opcodes.get_offset(end);
            self.exceptions.write_u32(end);
            let target = self.opcodes.get_offset(target);
            self.exceptions.write_u32(target);
            let t = self.history_index(cp::MN, ty);
            self.exceptions.write_u32(i64::from(t));
            if self.minor_version != 15 {
                let n = self.history_index(cp::MN, name);
                self.exceptions.write_u32(i64::from(n));
            }
        }
    }

    // java: Encoder.java:586 startExceptions(int)
    fn start_exceptions(&mut self, exception_count: i32) {
        if self.ex_pass == 2 {
            self.exceptions.write_u32(i64::from(exception_count));
        }
    }

    // java: Encoder.java:594 endExceptions()
    fn end_exceptions(&mut self) {
        if self.ex_pass == 1 {
            self.ex_pass += 1;
        } else if self.ex_pass == 2 {
            let size = self.exceptions.size();
            self.method_bodies
                .buf
                .write_bytes(&self.exceptions, 0, size);
        }
    }

    // java: Encoder.java:606 traitCount(int)
    fn trait_count(&mut self, trait_count: i32) {
        self.current().write_u32(i64::from(trait_count));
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
        let n = self.history_index(cp::MN, name);
        self.current().write_u32(i64::from(n));
        let new_metadata = self.trim_metadata(metadata);
        let trait_kind = strip_metadata_flag(trait_kind, &new_metadata);
        self.current().write_u8(trait_kind);

        self.current().write_u32(i64::from(slot_id));
        let t = self.history_index(cp::MN, ty);
        self.current().write_u32(i64::from(t));

        let new_index = self.value_index(value_kind, value);

        self.current().write_u32(i64::from(new_index));
        if value != 0 {
            self.current().write_u8(value_kind);
        }

        self.encode_meta_data(trait_kind, &new_metadata);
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
        let n = self.history_index(cp::MN, name);
        self.current().write_u32(i64::from(n));
        let new_metadata = self.trim_metadata(metadata);
        let trait_kind = strip_metadata_flag(trait_kind, &new_metadata);
        self.current().write_u8(trait_kind);

        self.current().write_u32(i64::from(disp_id));
        let mi = self.method_info.get_index(self.pool_index, method_info);
        self.current().write_u32(i64::from(mi));

        self.encode_meta_data(trait_kind, &new_metadata);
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
        let n = self.history_index(cp::MN, name);
        self.current().write_u32(i64::from(n));
        let new_metadata = self.trim_metadata(metadata);
        let kind = strip_metadata_flag(kind, &new_metadata);
        self.current().write_u8(kind);

        self.current().write_u32(i64::from(slot_id));
        let ci = self.class_info.get_index(self.pool_index, class_index);
        self.current().write_u32(i64::from(ci));

        self.encode_meta_data(kind, &new_metadata);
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
        let n = self.history_index(cp::MN, name);
        self.current().write_u32(i64::from(n));
        let new_metadata = self.trim_metadata(metadata);
        let kind = strip_metadata_flag(kind, &new_metadata);
        self.current().write_u8(kind);

        self.current().write_u32(i64::from(slot_id));
        let mi = self.method_info.get_index(self.pool_index, method_info);
        self.current().write_u32(i64::from(mi));

        self.encode_meta_data(kind, &new_metadata);
    }
}

/// Clears `ATTR_Metadata` from a trait kind when no metadata entry survived
/// (the `if` at the top of every trait callback).
// java: Encoder.java:670 slotTrait(...) if (((trait_kind >> 4) & TRAIT_FLAG_metadata) != 0 && new_metadata.size()==0)
fn strip_metadata_flag(kind: i32, new_metadata: &[i32]) -> i32 {
    if ((kind >> 4) & TRAIT_FLAG_METADATA) != 0 && new_metadata.is_empty() {
        kind & !(TRAIT_FLAG_METADATA << 4)
    } else {
        kind
    }
}
