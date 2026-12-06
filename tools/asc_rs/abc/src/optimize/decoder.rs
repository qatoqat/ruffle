// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of Decoder.java, DecoderException.java and the section scans of Scanner.java
//!
//! Owner: WP A1. Java's sections all hold the decoder's one
//! `BytecodeBuffer`; here [`Decoder`] owns it (`input`) and the section
//! methods take it as a parameter (with the shared [`Opcodes`] where Java
//! reaches the outer `opcodes`). The `Decoder::decode_*` helpers do the
//! split borrows. `decode(index, visitor)` overloads that forward with
//! `pass = 1` are merged (NAMING.md §6, R3). The `(BytecodeBuffer, int[])`
//! section constructors (unused by the optimizer) are not ported.
//!
//! Java passes `null` for an empty array to the visitor (no parameter
//! types, no metadata, …); the Rust visitor gets an empty slice. No
//! visitor tells the two apart (they only take `.length` after a null
//! check).
//!
//! Every read that Java would let throw (`ArrayIndexOutOfBounds`,
//! `NegativeArraySize`, `DecoderException`) returns a [`DecodeError`]; Java's
//! callers (`Optimizer.optimize`) turn any of them into "no output". Counts
//! read from the ABC never size an allocation up front.

use super::DecodeError;
use super::buffer::BytecodeBuffer;
use super::pool::ConstantPool;
use super::visit::AbcVisitor;
use crate::consts::{
    CLASS_FLAG_FINAL, CLASS_FLAG_INTERFACE, CLASS_FLAG_PROTECTED, CLASS_FLAG_SEALED,
    METHOD_HASOPTIONAL, METHOD_HASPARAMNAMES, MINOR_WITH_DECIMAL, TRAIT_CLASS, TRAIT_CONST,
    TRAIT_FLAG_METADATA, TRAIT_FUNCTION, TRAIT_GETTER, TRAIT_METHOD, TRAIT_SETTER, TRAIT_VAR, op,
};
use crate::idx::LookupSet;

/// Java `Decoder`: one input ABC, split into its sections.
#[derive(Clone, Debug)]
pub struct Decoder {
    /// `minorVersion`
    pub minor_version: i32,
    /// `majorVersion`
    pub major_version: i32,
    /// `constantPool`
    pub constant_pool: ConstantPool,
    /// `methodInfo`
    pub method_info: MethodInfo,
    /// `metadataInfo`
    pub metadata_info: MetaDataInfo,
    /// `classInfo`
    pub class_info: ClassInfo,
    /// `scriptInfo`
    pub script_info: ScriptInfo,
    /// `methodBodies`
    pub method_bodies: MethodBodies,
    /// `opcodes` (unused: [`MethodBodies::decode`] keeps its own, see there)
    pub opcodes: Opcodes,
    /// `in`: the shared input buffer.
    pub input: BytecodeBuffer,
}

impl Decoder {
    /// Reads the header, the constant pool and the section offsets.
    // java: Decoder.java:189 Decoder(BytecodeBuffer)
    pub fn new(mut input: BytecodeBuffer) -> Result<Self, DecodeError> {
        let r#in = &mut input;
        let minor_version = r#in.read_u16()?;
        let major_version = r#in.read_u16()?;
        let constant_pool = ConstantPool::new(r#in, minor_version >= MINOR_WITH_DECIMAL)?;

        let pos = r#in.pos;
        let mut method_info = MethodInfo::new(r#in)?;
        method_info.estimated_size = r#in.pos - pos;

        let pos = r#in.pos;
        let mut metadata_info = MetaDataInfo::new(r#in)?;
        metadata_info.estimated_size = r#in.pos - pos;

        let pos = r#in.pos;
        let mut class_info = ClassInfo::new(r#in)?;
        class_info.estimated_size = r#in.pos - pos;

        let pos = r#in.pos;
        let mut script_info = ScriptInfo::new(r#in)?;
        script_info.estimated_size = r#in.pos - pos;

        let pos = r#in.pos;
        let mut method_bodies = MethodBodies::new(r#in)?;
        method_bodies.estimated_size = r#in.pos - pos;

        let opcodes = Opcodes::new(r#in)?;

        Ok(Decoder {
            minor_version,
            major_version,
            constant_pool,
            method_info,
            metadata_info,
            class_info,
            script_info,
            method_bodies,
            opcodes,
            input,
        })
    }

    /// Decodes a whole ABC (`new Decoder(new BytecodeBuffer(bytes))`).
    // java: Decoder.java:189 Decoder(BytecodeBuffer) (with BytecodeBuffer.java:29 BytecodeBuffer(byte[]))
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, DecodeError> {
        Decoder::new(BytecodeBuffer::from_bytes(bytes.to_vec()))
    }

    // java: Decoder.java:232 pos()
    pub fn pos(&self) -> i32 {
        self.input.pos
    }

    /// `methodInfo.decode(index, visitor)`
    // java: Decoder.java:259 MethodInfo.decode(int, Visitor)
    pub fn decode_method_info(
        &mut self,
        index: i32,
        v: &mut impl AbcVisitor,
    ) -> Result<(), DecodeError> {
        self.method_info.decode(&mut self.input, index, v)
    }

    /// `metadataInfo.decode(index, visitor)`
    // java: Decoder.java:334 MetaDataInfo.decode(int, Visitor)
    pub fn decode_metadata_info(
        &mut self,
        index: i32,
        v: &mut impl AbcVisitor,
    ) -> Result<(), DecodeError> {
        self.metadata_info.decode(&mut self.input, index, v)
    }

    /// `classInfo.decode(index, visitor)`: instance, then class.
    // java: Decoder.java:389 ClassInfo.decode(int, Visitor)
    pub fn decode_class_info(
        &mut self,
        index: i32,
        v: &mut impl AbcVisitor,
    ) -> Result<(), DecodeError> {
        self.class_info.decode(&mut self.input, index, v)
    }

    /// `scriptInfo.decode(index, visitor)`
    // java: Decoder.java:471 ScriptInfo.decode(int, Visitor)
    pub fn decode_script_info(
        &mut self,
        index: i32,
        v: &mut impl AbcVisitor,
    ) -> Result<(), DecodeError> {
        self.script_info.decode(&mut self.input, index, v)
    }

    /// `methodBodies.decode(index, opcodePass, visitor)`
    // java: Decoder.java:515 MethodBodies.decode(int, int, Visitor)
    pub fn decode_method_body(
        &mut self,
        index: i32,
        opcode_pass: i32,
        v: &mut impl AbcVisitor,
    ) -> Result<(), DecodeError> {
        self.method_bodies
            .decode(&mut self.input, index, opcode_pass, v)
    }

    /// Visits every section in file order: method infos, metadata, classes,
    /// scripts, then method bodies with `opcode_pass` opcode passes. (Not a
    /// Java method: `Optimizer.optimize` drives the sections itself; this is
    /// the order it uses for one ABC.)
    // java: n/a — whole-file walk for tests and tools
    pub fn decode_all(
        &mut self,
        opcode_pass: i32,
        v: &mut impl AbcVisitor,
    ) -> Result<(), DecodeError> {
        for k in 0..self.method_info.size() {
            self.decode_method_info(k, v)?;
        }
        for k in 0..self.metadata_info.size() {
            self.decode_metadata_info(k, v)?;
        }
        for k in 0..self.class_info.size() {
            self.decode_class_info(k, v)?;
        }
        for k in 0..self.script_info.size() {
            self.decode_script_info(k, v)?;
        }
        for k in 0..self.method_bodies.size() {
            self.decode_method_body(k, opcode_pass, v)?;
        }
        Ok(())
    }
}

/// `positions[index]`, or the error where Java throws
/// `ArrayIndexOutOfBoundsException`.
// java: n/a — bounds-checked array access
fn position(positions: &[i32], index: i32) -> Result<i32, DecodeError> {
    usize::try_from(index)
        .ok()
        .and_then(|i| positions.get(i).copied())
        .ok_or_else(|| DecodeError::new(format!("section index {index} out of range")))
}

/// A count read from the ABC that Java uses as an array size.
// java: n/a — Java's NegativeArraySizeException
fn array_size(size: i32) -> Result<usize, DecodeError> {
    usize::try_from(size).map_err(|_| DecodeError::new(format!("negative entry count {size}")))
}

/// `n` `readU32`s.
// java: n/a — the `for (j < n) a[j] = in.readU32()` loops of the section decoders
fn read_u32s(r#in: &mut BytecodeBuffer, n: i32) -> Result<Vec<i32>, DecodeError> {
    let mut out = Vec::new();
    for _ in 0..n {
        out.push(r#in.read_u32()?);
    }
    Ok(out)
}

/// `Decoder.MethodInfo`
#[derive(Clone, Debug, Default)]
pub struct MethodInfo {
    /// `positions`: the start offset of each entry
    pub positions: Vec<i32>,
    /// `estimatedSize`
    pub estimated_size: i32,
}

impl MethodInfo {
    // java: Decoder.java:239 MethodInfo.MethodInfo(BytecodeBuffer)
    pub fn new(r#in: &mut BytecodeBuffer) -> Result<Self, DecodeError> {
        Ok(MethodInfo {
            positions: scan_methods(r#in)?,
            estimated_size: 0,
        })
    }
    // java: Decoder.java:254 MethodInfo.size()
    pub fn size(&self) -> i32 {
        self.positions.len() as i32
    }
    // java: Decoder.java:259 MethodInfo.decode(int, Visitor)
    pub fn decode(
        &self,
        r#in: &mut BytecodeBuffer,
        index: i32,
        v: &mut impl AbcVisitor,
    ) -> Result<(), DecodeError> {
        let pos = position(&self.positions, index)?;
        let original_pos = r#in.pos;
        r#in.seek(pos);

        let param_count = r#in.read_u32()?;
        let return_type = r#in.read_u32()?;
        let param_types = read_u32s(r#in, param_count)?;

        let native_name = r#in.read_u32()?;
        let flags = r#in.read_u8()?;

        let optional_count = if flags & METHOD_HASOPTIONAL != 0 {
            r#in.read_u32()?
        } else {
            0
        };
        let mut values = Vec::new();
        let mut value_kinds = Vec::new();
        for _ in 0..optional_count {
            values.push(r#in.read_u32()?);
            value_kinds.push(r#in.read_u8()?);
        }

        let param_name_count = if flags & METHOD_HASPARAMNAMES != 0 {
            param_count
        } else {
            0
        };
        let param_names = read_u32s(r#in, param_name_count)?;
        r#in.seek(original_pos);

        v.method_info(
            return_type,
            &param_types,
            native_name,
            flags,
            &values,
            &value_kinds,
            &param_names,
        );
        Ok(())
    }
}
/// `Decoder.MetaDataInfo`
#[derive(Clone, Debug, Default)]
pub struct MetaDataInfo {
    /// `positions`: the start offset of each entry
    pub positions: Vec<i32>,
    /// `estimatedSize`
    pub estimated_size: i32,
}

impl MetaDataInfo {
    // java: Decoder.java:314 MetaDataInfo.MetaDataInfo(BytecodeBuffer)
    pub fn new(r#in: &mut BytecodeBuffer) -> Result<Self, DecodeError> {
        Ok(MetaDataInfo {
            positions: scan_metadata(r#in)?,
            estimated_size: 0,
        })
    }
    // java: Decoder.java:329 MetaDataInfo.size()
    pub fn size(&self) -> i32 {
        self.positions.len() as i32
    }
    // java: Decoder.java:334 MetaDataInfo.decode(int, Visitor)
    pub fn decode(
        &self,
        r#in: &mut BytecodeBuffer,
        index: i32,
        v: &mut impl AbcVisitor,
    ) -> Result<(), DecodeError> {
        let pos = position(&self.positions, index)?;
        let original_pos = r#in.pos;
        r#in.seek(pos);

        let name_index = r#in.read_u32()?;
        let value_count = r#in.read_u32()?;
        let keys = read_u32s(r#in, value_count)?;
        let values = read_u32s(r#in, value_count)?;

        r#in.seek(original_pos);

        v.metadata_info(index, name_index, &keys, &values);
        Ok(())
    }
}
/// `Decoder.ClassInfo`
#[derive(Clone, Debug, Default)]
pub struct ClassInfo {
    /// `cPositions`
    pub c_positions: Vec<i32>,
    /// `iPositions`
    pub i_positions: Vec<i32>,
    /// `estimatedSize`
    pub estimated_size: i32,
    /// `cTraits`
    pub c_traits: Traits,
    /// `iTraits`
    pub i_traits: Traits,
}

impl ClassInfo {
    // java: Decoder.java:367 ClassInfo.ClassInfo(BytecodeBuffer)
    pub fn new(r#in: &mut BytecodeBuffer) -> Result<Self, DecodeError> {
        let size = r#in.read_u32()?;
        let i_positions = scan_instances(r#in, size)?;
        let i_traits = Traits::new(r#in)?;
        let c_positions = scan_classes(r#in, size)?;
        let c_traits = Traits::new(r#in)?;
        Ok(ClassInfo {
            c_positions,
            i_positions,
            estimated_size: 0,
            c_traits,
            i_traits,
        })
    }
    // java: Decoder.java:384 ClassInfo.size()
    pub fn size(&self) -> i32 {
        self.c_positions.len() as i32
    }
    // java: Decoder.java:389 ClassInfo.decode(int, Visitor)
    pub fn decode(
        &self,
        r#in: &mut BytecodeBuffer,
        index: i32,
        v: &mut impl AbcVisitor,
    ) -> Result<(), DecodeError> {
        let name = self.decode_instance(r#in, index, v)?;
        self.decode_class(r#in, index, name, v)
    }
    // java: Decoder.java:395 ClassInfo.decodeInstance(int, Visitor)
    pub fn decode_instance(
        &self,
        r#in: &mut BytecodeBuffer,
        index: i32,
        v: &mut impl AbcVisitor,
    ) -> Result<i32, DecodeError> {
        let pos = position(&self.i_positions, index)?;
        let original_pos = r#in.pos;
        r#in.seek(pos);

        let name = r#in.read_u32()?;
        let super_name = r#in.read_u32()?;

        let flags = r#in.read_u8()?;
        let is_final = flags & CLASS_FLAG_FINAL != 0;
        let is_dynamic = flags & CLASS_FLAG_SEALED == 0;
        let is_interface = flags & CLASS_FLAG_INTERFACE != 0;
        let has_protected = flags & CLASS_FLAG_PROTECTED != 0;

        let protected_namespace = if has_protected { r#in.read_u32()? } else { 0 };

        let interface_count = r#in.read_u32()?;
        array_size(interface_count)?;
        let interfaces = read_u32s(r#in, interface_count)?;

        let iinit = r#in.read_u32()?;
        v.start_instance(
            name,
            super_name,
            is_dynamic,
            is_final,
            is_interface,
            &interfaces,
            iinit,
            protected_namespace,
        );
        self.i_traits.decode(r#in, v)?;
        v.end_instance();

        r#in.seek(original_pos);

        Ok(name)
    }
    // java: Decoder.java:432 ClassInfo.decodeClass(int, int, Visitor)
    pub fn decode_class(
        &self,
        r#in: &mut BytecodeBuffer,
        index: i32,
        name: i32,
        v: &mut impl AbcVisitor,
    ) -> Result<(), DecodeError> {
        let pos = position(&self.c_positions, index)?;
        let original_pos = r#in.pos;
        r#in.seek(pos);

        let cinit = r#in.read_u32()?;
        v.start_class(name, cinit);
        self.c_traits.decode(r#in, v)?;
        v.end_class();

        r#in.seek(original_pos);
        Ok(())
    }
}
/// `Decoder.ScriptInfo`
#[derive(Clone, Debug, Default)]
pub struct ScriptInfo {
    /// `positions`: the start offset of each entry
    pub positions: Vec<i32>,
    /// `estimatedSize`
    pub estimated_size: i32,
    /// `traits`
    pub traits: Traits,
}

impl ScriptInfo {
    // java: Decoder.java:449 ScriptInfo.ScriptInfo(BytecodeBuffer)
    pub fn new(r#in: &mut BytecodeBuffer) -> Result<Self, DecodeError> {
        let positions = scan_scripts(r#in)?;
        Ok(ScriptInfo {
            positions,
            estimated_size: 0,
            traits: Traits::new(r#in)?,
        })
    }
    // java: Decoder.java:466 ScriptInfo.size()
    pub fn size(&self) -> i32 {
        self.positions.len() as i32
    }
    // java: Decoder.java:471 ScriptInfo.decode(int, Visitor)
    pub fn decode(
        &self,
        r#in: &mut BytecodeBuffer,
        index: i32,
        v: &mut impl AbcVisitor,
    ) -> Result<(), DecodeError> {
        let pos = position(&self.positions, index)?;
        let original_pos = r#in.pos;
        r#in.seek(pos);

        let init_id = r#in.read_u32()?;
        v.start_script(init_id);
        self.traits.decode(r#in, v)?;
        v.end_script();

        r#in.seek(original_pos);
        Ok(())
    }
}
/// `Decoder.MethodBodies`
#[derive(Clone, Debug, Default)]
pub struct MethodBodies {
    /// `positions`: the start offset of each entry
    pub positions: Vec<i32>,
    /// `estimatedSize`
    pub estimated_size: i32,
    /// `traits`
    pub traits: Traits,
}

impl MethodBodies {
    // java: Decoder.java:488 MethodBodies.MethodBodies(BytecodeBuffer)
    pub fn new(r#in: &mut BytecodeBuffer) -> Result<Self, DecodeError> {
        let positions = scan_method_bodies(r#in)?;
        Ok(MethodBodies {
            positions,
            estimated_size: 0,
            traits: Traits::new(r#in)?,
        })
    }
    // java: Decoder.java:505 MethodBodies.size()
    pub fn size(&self) -> i32 {
        self.positions.len() as i32
    }
    /// One method body: the header, then `opcode_pass` times the exceptions
    /// and the opcodes (the Encoder passes 2: collect targets, then encode),
    /// then the activation traits. `decode(int, Visitor)` is this with
    /// `opcode_pass == 1`.
    ///
    /// Java uses the decoder's one `opcodes`; its only state, the target
    /// set, is reset at the start of every pass, so a fresh [`Opcodes`] per
    /// body is equivalent.
    // java: Decoder.java:515 MethodBodies.decode(int, int, Visitor) + :510
    pub fn decode(
        &self,
        r#in: &mut BytecodeBuffer,
        index: i32,
        opcode_pass: i32,
        v: &mut impl AbcVisitor,
    ) -> Result<(), DecodeError> {
        let pos = position(&self.positions, index)?;
        let original_pos = r#in.pos;
        r#in.seek(pos);

        let method_info = r#in.read_u32()?;
        let max_stack = r#in.read_u32()?;
        let max_regs = r#in.read_u32()?;
        let scope_depth = r#in.read_u32()?;
        let max_scope = r#in.read_u32()?;

        let code_length = i64::from(r#in.read_u32()?);
        let code_start = r#in.pos;
        r#in.skip(i64::from(code_length as i32));

        v.start_method_body(
            method_info,
            max_stack,
            max_regs,
            scope_depth,
            max_scope,
            code_start,
            code_length,
        );

        let ex_pos = r#in.pos;
        let opcodes = &mut Opcodes::default();
        for _ in 0..opcode_pass {
            opcodes.reset();
            r#in.seek(ex_pos);
            let ex_count = r#in.read_u32()?;

            v.start_opcodes(method_info);
            v.start_exceptions(ex_count);

            self.decode_exceptions(r#in, opcodes, code_start, v, ex_count)?;
            opcodes.decode(r#in, code_start, code_length, 1, v)?;

            v.end_opcodes();
            v.end_exceptions();
        }
        self.traits.decode(r#in, v)?;
        v.end_method_body();

        r#in.seek(original_pos);
        Ok(())
    }
    /// The exception table; each range bound and target is a jump target.
    /// A minor version of 15 has no exception names.
    // java: Decoder.java:555 MethodBodies.decodeExceptions(BytecodeBuffer, int, Visitor, int)
    pub fn decode_exceptions(
        &self,
        r#in: &mut BytecodeBuffer,
        opcodes: &mut Opcodes,
        code_start: i32,
        v: &mut impl AbcVisitor,
        ex_count: i32,
    ) -> Result<(), DecodeError> {
        let has_names = r#in.minor_version()? != 15;

        for _ in 0..ex_count {
            // `long start = codeStart + in.readU32()` adds in `int`.
            let start = i64::from(code_start.wrapping_add(r#in.read_u32()?));
            let end = i64::from(code_start.wrapping_add(r#in.read_u32()?));
            let target = i64::from(code_start.wrapping_add(r#in.read_u32()?));

            let ty = r#in.read_u32()?; // multiname

            let name_index = if has_names { r#in.read_u32()? } else { 0 };

            opcodes.add_target(start as i32);
            opcodes.add_target(end as i32);
            opcodes.add_target(target as i32);

            v.exception(start, end, target, ty, name_index);
        }
        Ok(())
    }
}
/// `Decoder.Traits`: the trait-list decoder shared by the sections (it reads at the buffer position).
#[derive(Clone, Debug, Default)]
pub struct Traits {
    /// (Java holds only the shared buffer.)
    _private: (),
}

impl Traits {
    // java: Decoder.java:580 Traits.Traits(BytecodeBuffer)
    pub fn new(r#in: &mut BytecodeBuffer) -> Result<Self, DecodeError> {
        let _ = r#in;
        Ok(Traits { _private: () })
    }
    /// Decodes a trait list at the buffer position (and leaves the position
    /// after it). An unknown trait kind is skipped without its body, as in
    /// Java ("bad abc code will not reach here").
    // java: Decoder.java:587 Traits.decode(Visitor)
    pub fn decode(
        &self,
        r#in: &mut BytecodeBuffer,
        v: &mut impl AbcVisitor,
    ) -> Result<(), DecodeError> {
        let count = r#in.read_u32()?;
        v.trait_count(count);

        for _ in 0..count {
            let name = r#in.read_u32()?;
            let kind = r#in.read_u8()?;

            match kind & 0x0f {
                TRAIT_VAR | TRAIT_CONST => {
                    let slot_id = r#in.read_u32()?;
                    let type_id = r#in.read_u32()?;
                    let value_id = r#in.read_u32()?;
                    let value_kind = if value_id != 0 { r#in.read_u8()? } else { 0 };
                    let md = self.decode_meta_data(r#in, kind)?;
                    v.slot_trait(kind, name, slot_id, type_id, value_id, value_kind, &md);
                }
                TRAIT_METHOD | TRAIT_GETTER | TRAIT_SETTER => {
                    let disp_id = r#in.read_u32()?;
                    let meth_info = r#in.read_u32()?;
                    let md = self.decode_meta_data(r#in, kind)?;
                    v.method_trait(kind, name, disp_id, meth_info, &md);
                }
                TRAIT_CLASS => {
                    let slot_id = r#in.read_u32()?;
                    let class_id = r#in.read_u32()?;
                    let md = self.decode_meta_data(r#in, kind)?;
                    v.class_trait(kind, name, slot_id, class_id, &md);
                }
                TRAIT_FUNCTION => {
                    let slot_id = r#in.read_u32()?;
                    let meth_info = r#in.read_u32()?;
                    let md = self.decode_meta_data(r#in, kind)?;
                    v.function_trait(kind, name, slot_id, meth_info, &md);
                }
                _ => {
                    // do nothing. macromedia.abc.Scanner would throw an
                    // exception. bad abc code will not reach here.
                }
            }
        }
        Ok(())
    }
    /// The metadata indices of a trait whose kind has the metadata flag
    /// (empty otherwise; Java's `null`).
    // java: Decoder.java:634 Traits.decodeMetaData(int)
    pub fn decode_meta_data(
        &self,
        r#in: &mut BytecodeBuffer,
        kind: i32,
    ) -> Result<Vec<i32>, DecodeError> {
        if (kind >> 4) & TRAIT_FLAG_METADATA != 0 {
            let length = r#in.read_u32()?;
            return read_u32s(r#in, length);
        }
        Ok(Vec::new())
    }
}
/// `Decoder.Opcodes`: the opcode decoder; `targetSet` collects jump targets
/// (exception ranges, branch targets, labels) so `target(pos)` is reported
/// before an opcode that one of them points at.
#[derive(Clone, Debug, Default)]
pub struct Opcodes {
    /// `targetSet` (lookup only, PORTING.md §1 #69; Java's `null` is empty)
    pub target_set: LookupSet<i32>,
}

impl Opcodes {
    // java: Decoder.java:657 Opcodes.Opcodes(BytecodeBuffer)
    pub fn new(r#in: &mut BytecodeBuffer) -> Result<Self, DecodeError> {
        let _ = r#in;
        Ok(Opcodes::default())
    }
    // java: Decoder.java:665 Opcodes.addTarget(int)
    pub fn add_target(&mut self, pos: i32) {
        self.target_set.insert(pos);
    }
    // java: Decoder.java:671 Opcodes.reset()
    pub fn reset(&mut self) {
        self.target_set.clear();
    }
    /// Decodes the code at `start..start + length`, `passes` times
    /// (`decode(start, length, visitor)` is `passes == 1`).
    // java: Decoder.java:676 Opcodes.decode(int, long, int, Visitor) + :684
    pub fn decode(
        &mut self,
        r#in: &mut BytecodeBuffer,
        start: i32,
        length: i64,
        passes: i32,
        v: &mut impl AbcVisitor,
    ) -> Result<(), DecodeError> {
        for _ in 0..passes {
            self.decode_once(r#in, start, length, v)?;
        }
        Ok(())
    }
    /// One pass over the code: report pending targets, then one visitor
    /// call per opcode. Branch operands are reported with the position after
    /// the operand.
    // java: Decoder.java:684 Opcodes.decode(int, long, Visitor)
    fn decode_once(
        &mut self,
        input: &mut BytecodeBuffer,
        start: i32,
        length: i64,
        v: &mut impl AbcVisitor,
    ) -> Result<(), DecodeError> {
        let original_pos = input.pos;
        input.seek(start);

        let end = i64::from(start) + length;
        while i64::from(input.pos) < end {
            let pos = input.pos;
            let opcode = input.read_u8()?;

            if opcode == i32::from(op::LABEL) {
                self.add_target(pos);
            }

            if self.target_set.contains(&pos) {
                v.target(pos);
            }

            match opcode as u8 {
                op::IFNLT => {
                    let offset = input.read_s24()?;
                    self.add_target(offset.wrapping_add(input.pos));
                    v.op_ifnlt(offset, input.pos);
                }
                op::IFNLE => {
                    let offset = input.read_s24()?;
                    self.add_target(offset.wrapping_add(input.pos));
                    v.op_ifnle(offset, input.pos);
                }
                op::IFNGT => {
                    let offset = input.read_s24()?;
                    self.add_target(offset.wrapping_add(input.pos));
                    v.op_ifngt(offset, input.pos);
                }
                op::IFNGE => {
                    let offset = input.read_s24()?;
                    self.add_target(offset.wrapping_add(input.pos));
                    v.op_ifnge(offset, input.pos);
                }
                op::PUSHSCOPE => v.op_pushscope(),
                op::NEWACTIVATION => v.op_newactivation(),
                op::NEWCATCH => {
                    let index = input.read_u32()?;
                    v.op_newcatch(index);
                }
                op::DELDESCENDANTS => v.op_deldescendants(),
                op::GETGLOBALSCOPE => v.op_getglobalscope(),
                op::GETLOCAL0 => v.op_getlocal0(),
                op::GETLOCAL1 => v.op_getlocal1(),
                op::GETLOCAL2 => v.op_getlocal2(),
                op::GETLOCAL3 => v.op_getlocal3(),
                op::SETLOCAL0 => v.op_setlocal0(),
                op::SETLOCAL1 => v.op_setlocal1(),
                op::SETLOCAL2 => v.op_setlocal2(),
                op::SETLOCAL3 => v.op_setlocal3(),
                op::RETURNVOID => v.op_returnvoid(),
                op::RETURNVALUE => v.op_returnvalue(),
                op::NOP => v.op_nop(),
                op::BKPT => v.op_bkpt(),
                op::TIMESTAMP => v.op_timestamp(),
                op::DEBUGLINE => {
                    let linenum = input.read_u32()?;
                    v.op_debugline(linenum);
                }
                op::BKPTLINE => {
                    input.read_u32()?;
                    v.op_bkptline();
                }
                op::DEBUG => {
                    let di_local = input.read_u8()?;
                    let index = input.read_u32()?;
                    let slot = input.read_u8()?;
                    let linenum = input.read_u32()?;
                    v.op_debug(di_local, index, slot, linenum);
                }
                op::DEBUGFILE => {
                    let index = input.read_u32()?;
                    v.op_debugfile(index);
                }
                op::JUMP => {
                    let jump = input.read_s24()?;
                    self.add_target(jump.wrapping_add(input.pos));
                    v.op_jump(jump, input.pos);
                }
                op::PUSHNULL => v.op_pushnull(),
                op::PUSHUNDEFINED => v.op_pushundefined(),
                op::PUSHSTRING => {
                    let index = input.read_u32()?;
                    v.op_pushstring(index);
                }
                op::PUSHNAMESPACE => {
                    let index = input.read_u32()?;
                    v.op_pushnamespace(index);
                }
                op::PUSHINT => {
                    let index = input.read_u32()?;
                    v.op_pushint(index);
                }
                op::PUSHUINT => {
                    let index = input.read_u32()?;
                    v.op_pushuint(index);
                }
                op::PUSHDOUBLE => {
                    let index = input.read_u32()?;
                    v.op_pushdouble(index);
                }
                op::PUSHDECIMAL => {
                    let index = input.read_u32()?;
                    v.op_pushdecimal(index);
                }
                op::GETLOCAL => {
                    let index = input.read_u32()?;
                    v.op_getlocal(index);
                }
                op::PUSHTRUE => v.op_pushtrue(),
                op::PUSHFALSE => v.op_pushfalse(),
                op::PUSHNAN => v.op_pushnan(),
                op::PUSHDNAN => v.op_pushdnan(),
                op::POP => v.op_pop(),
                op::DUP => v.op_dup(),
                op::SWAP => v.op_swap(),
                op::CONVERT_S => v.op_convert_s(),
                op::ESC_XELEM => v.op_esc_xelem(),
                op::ESC_XATTR => v.op_esc_xattr(),
                op::CHECKFILTER => v.op_checkfilter(),
                op::CONVERT_D => v.op_convert_d(),
                op::CONVERT_B => v.op_convert_b(),
                op::CONVERT_O => v.op_convert_o(),
                op::CONVERT_M => v.op_convert_m(),
                op::CONVERT_M_P => {
                    let param = input.read_u32()?;
                    v.op_convert_m_p(param);
                }
                op::NEGATE => v.op_negate(),
                op::NEGATE_P => {
                    let param = input.read_u32()?;
                    v.op_negate_p(param);
                }
                op::NEGATE_I => v.op_negate_i(),
                op::INCREMENT => v.op_increment(),
                op::INCREMENT_P => {
                    let param = input.read_u32()?;
                    v.op_increment_p(param);
                }
                op::INCREMENT_I => v.op_increment_i(),
                op::INCLOCAL => {
                    let index = input.read_u32()?;
                    v.op_inclocal(index);
                }
                op::INCLOCAL_P => {
                    let param = input.read_u32()?;
                    let index = input.read_u32()?;
                    v.op_inclocal_p(param, index);
                }
                op::KILL => {
                    let index = input.read_u32()?;
                    v.op_kill(index);
                }
                op::LABEL => v.op_label(),
                op::INCLOCAL_I => {
                    let index = input.read_u32()?;
                    v.op_inclocal_i(index);
                }
                op::DECREMENT => v.op_decrement(),
                op::DECREMENT_P => {
                    let param = input.read_u32()?;
                    v.op_decrement_p(param);
                }
                op::DECREMENT_I => v.op_decrement_i(),
                op::DECLOCAL => {
                    let index = input.read_u32()?;
                    v.op_declocal(index);
                }
                op::DECLOCAL_P => {
                    let param = input.read_u32()?;
                    let index = input.read_u32()?;
                    v.op_declocal_p(param, index);
                }
                op::DECLOCAL_I => {
                    let index = input.read_u32()?;
                    v.op_declocal_i(index);
                }
                op::TYPEOF => v.op_typeof(),
                op::NOT => v.op_not(),
                op::BITNOT => v.op_bitnot(),
                op::SETLOCAL => {
                    let index = input.read_u32()?;
                    v.op_setlocal(index);
                }
                op::ADD => v.op_add(),
                op::ADD_P => {
                    let param = input.read_u32()?;
                    v.op_add_p(param);
                }
                op::ADD_I => v.op_add_i(),
                op::SUBTRACT => v.op_subtract(),
                op::SUBTRACT_P => {
                    let param = input.read_u32()?;
                    v.op_subtract_p(param);
                }
                op::SUBTRACT_I => v.op_subtract_i(),
                op::MULTIPLY => v.op_multiply(),
                op::MULTIPLY_P => {
                    let param = input.read_u32()?;
                    v.op_multiply_p(param);
                }
                op::MULTIPLY_I => v.op_multiply_i(),
                op::DIVIDE => v.op_divide(),
                op::DIVIDE_P => {
                    let param = input.read_u32()?;
                    v.op_divide_p(param);
                }
                op::MODULO => v.op_modulo(),
                op::MODULO_P => {
                    let param = input.read_u32()?;
                    v.op_modulo_p(param);
                }
                op::LSHIFT => v.op_lshift(),
                op::RSHIFT => v.op_rshift(),
                op::URSHIFT => v.op_urshift(),
                op::BITAND => v.op_bitand(),
                op::BITOR => v.op_bitor(),
                op::BITXOR => v.op_bitxor(),
                op::EQUALS => v.op_equals(),
                op::STRICTEQUALS => v.op_strictequals(),
                op::LOOKUPSWITCH => self.lookupswitch(input, v)?,
                op::IFTRUE => {
                    let offset = input.read_s24()?;
                    self.add_target(offset.wrapping_add(input.pos));
                    v.op_iftrue(offset, input.pos);
                }
                op::IFFALSE => {
                    let offset = input.read_s24()?;
                    self.add_target(offset.wrapping_add(input.pos));
                    v.op_iffalse(offset, input.pos);
                }
                op::IFEQ => {
                    let offset = input.read_s24()?;
                    self.add_target(offset.wrapping_add(input.pos));
                    v.op_ifeq(offset, input.pos);
                }
                op::IFNE => {
                    let offset = input.read_s24()?;
                    self.add_target(offset.wrapping_add(input.pos));
                    v.op_ifne(offset, input.pos);
                }
                op::IFSTRICTEQ => {
                    let offset = input.read_s24()?;
                    self.add_target(offset.wrapping_add(input.pos));
                    v.op_ifstricteq(offset, input.pos);
                }
                op::IFSTRICTNE => {
                    let offset = input.read_s24()?;
                    self.add_target(offset.wrapping_add(input.pos));
                    v.op_ifstrictne(offset, input.pos);
                }
                op::IFLT => {
                    let offset = input.read_s24()?;
                    self.add_target(offset.wrapping_add(input.pos));
                    v.op_iflt(offset, input.pos);
                }
                op::IFLE => {
                    let offset = input.read_s24()?;
                    self.add_target(offset.wrapping_add(input.pos));
                    v.op_ifle(offset, input.pos);
                }
                op::IFGT => {
                    let offset = input.read_s24()?;
                    self.add_target(offset.wrapping_add(input.pos));
                    v.op_ifgt(offset, input.pos);
                }
                op::IFGE => {
                    let offset = input.read_s24()?;
                    self.add_target(offset.wrapping_add(input.pos));
                    v.op_ifge(offset, input.pos);
                }
                op::LESSTHAN => v.op_lessthan(),
                op::LESSEQUALS => v.op_lessequals(),
                op::GREATERTHAN => v.op_greaterthan(),
                op::GREATEREQUALS => v.op_greaterequals(),
                op::NEWOBJECT => {
                    let size = input.read_u32()?;
                    v.op_newobject(size);
                }
                op::NEWARRAY => {
                    let size = input.read_u32()?;
                    v.op_newarray(size);
                }
                op::GETPROPERTY => {
                    let index = input.read_u32()?;
                    v.op_getproperty(index);
                }
                op::SETPROPERTY => {
                    let index = input.read_u32()?;
                    v.op_setproperty(index);
                }
                op::INITPROPERTY => {
                    let index = input.read_u32()?;
                    v.op_initproperty(index);
                }
                op::GETDESCENDANTS => {
                    let index = input.read_u32()?;
                    v.op_getdescendants(index);
                }
                op::FINDPROPSTRICT => {
                    let index = input.read_u32()?;
                    v.op_findpropstrict(index);
                }
                op::GETLEX => {
                    let index = input.read_u32()?;
                    v.op_getlex(index);
                }
                op::FINDPROPERTY => {
                    let index = input.read_u32()?;
                    v.op_findproperty(index);
                }
                op::FINDDEF => {
                    let index = input.read_u32()?;
                    v.op_finddef(index);
                }
                op::NEXTNAME => v.op_nextname(),
                op::NEXTVALUE => v.op_nextvalue(),
                op::HASNEXT => v.op_hasnext(),
                op::HASNEXT2 => {
                    let object_register = input.read_u32()?;
                    let index_register = input.read_u32()?;
                    v.op_hasnext2(object_register, index_register);
                }
                op::DELETEPROPERTY => {
                    let index = input.read_u32()?;
                    v.op_deleteproperty(index);
                }
                op::SETSLOT => {
                    let index = input.read_u32()?;
                    v.op_setslot(index);
                }
                op::GETSLOT => {
                    let index = input.read_u32()?;
                    v.op_getslot(index);
                }
                op::SETGLOBALSLOT => {
                    let index = input.read_u32()?;
                    v.op_setglobalslot(index);
                }
                op::GETGLOBALSLOT => {
                    let index = input.read_u32()?;
                    v.op_getglobalslot(index);
                }
                op::CALL => {
                    let size = input.read_u32()?;
                    v.op_call(size);
                }
                op::CONSTRUCT => {
                    let size = input.read_u32()?;
                    v.op_construct(size);
                }
                op::APPLYTYPE => {
                    let size = input.read_u32()?;
                    v.op_applytype(size);
                }
                op::NEWFUNCTION => {
                    let id = input.read_u32()?;
                    v.op_newfunction(id);
                }
                op::NEWCLASS => {
                    let id = input.read_u32()?;
                    v.op_newclass(id);
                }
                op::CALLSTATIC => {
                    let id = input.read_u32()?;
                    let argc = input.read_u32()?;
                    v.op_callstatic(id, argc);
                }
                op::CALLMETHOD => {
                    let id = input.read_u32()?;
                    let argc = input.read_u32()?;
                    v.op_callmethod(id, argc);
                }
                op::CALLPROPERTY => {
                    let index = input.read_u32()?;
                    let argc = input.read_u32()?;
                    v.op_callproperty(index, argc);
                }
                op::CALLPROPLEX => {
                    let index = input.read_u32()?;
                    let argc = input.read_u32()?;
                    v.op_callproplex(index, argc);
                }
                op::CONSTRUCTPROP => {
                    let index = input.read_u32()?;
                    let argc = input.read_u32()?;
                    v.op_constructprop(index, argc);
                }
                op::CALLSUPER => {
                    let index = input.read_u32()?;
                    let argc = input.read_u32()?;
                    v.op_callsuper(index, argc);
                }
                op::GETSUPER => {
                    let index = input.read_u32()?;
                    v.op_getsuper(index);
                }
                op::SETSUPER => {
                    let index = input.read_u32()?;
                    v.op_setsuper(index);
                }
                op::CONSTRUCTSUPER => {
                    let argc = input.read_u32()?;
                    v.op_constructsuper(argc);
                }
                op::PUSHSHORT => {
                    let n = input.read_u32()?;
                    v.op_pushshort(n);
                }
                op::ASTYPE => {
                    let index = input.read_u32()?;
                    v.op_astype(index);
                }
                op::ASTYPELATE => v.op_astypelate(),
                op::COERCE => {
                    let index = input.read_u32()?;
                    v.op_coerce(index);
                }
                op::COERCE_B => v.op_coerce_b(),
                op::COERCE_O => v.op_coerce_o(),
                op::COERCE_A => v.op_coerce_a(),
                op::COERCE_I => v.op_coerce_i(),
                op::COERCE_U => v.op_coerce_u(),
                op::COERCE_D => v.op_coerce_d(),
                op::COERCE_S => v.op_coerce_s(),
                op::ISTYPE => {
                    let index = input.read_u32()?;
                    v.op_istype(index);
                }
                op::ISTYPELATE => v.op_istypelate(),
                op::PUSHBYTE => {
                    let n = input.read_u8()?;
                    v.op_pushbyte(n);
                }
                op::GETSCOPEOBJECT => {
                    let index = input.read_u8()?;
                    v.op_getscopeobject(index);
                }
                op::PUSHWITH => v.op_pushwith(),
                op::POPSCOPE => v.op_popscope(),
                op::CONVERT_I => v.op_convert_i(),
                op::CONVERT_U => v.op_convert_u(),
                op::THROW => v.op_throw(),
                op::INSTANCEOF => v.op_instanceof(),
                op::IN => v.op_in(),
                op::DXNS => {
                    let index = input.read_u32()?;
                    v.op_dxns(index);
                }
                op::DXNSLATE => v.op_dxnslate(),
                op::PUSHUNINITIALIZED => {
                    let id = input.read_u32()?;
                    v.op_pushconstant(id);
                }
                op::CALLSUPERVOID => {
                    let index = input.read_u32()?;
                    let argc = input.read_u32()?;
                    v.op_callsupervoid(index, argc);
                }
                op::CALLPROPVOID => {
                    let index = input.read_u32()?;
                    let argc = input.read_u32()?;
                    v.op_callpropvoid(index, argc);
                }
                op::LI8 => v.op_li8(),
                op::LI16 => v.op_li16(),
                op::LI32 => v.op_li32(),
                op::LF32 => v.op_lf32(),
                op::LF64 => v.op_lf64(),
                op::SI8 => v.op_si8(),
                op::SI16 => v.op_si16(),
                op::SI32 => v.op_si32(),
                op::SF32 => v.op_sf32(),
                op::SF64 => v.op_sf64(),
                op::SXI1 => v.op_sxi1(),
                op::SXI8 => v.op_sxi8(),
                op::SXI16 => v.op_sxi16(),
                _ => {
                    return Err(DecodeError::new(format!("unknown opcode?? {opcode}")));
                }
            }
        }

        input.seek(original_pos);
        Ok(())
    }
    /// `OP_lookupswitch`: the default and case offsets are relative to the
    /// opcode's own position.
    // java: Decoder.java:1217 Opcodes.decode(int, long, Visitor) (case OP_lookupswitch)
    fn lookupswitch(
        &mut self,
        input: &mut BytecodeBuffer,
        v: &mut impl AbcVisitor,
    ) -> Result<(), DecodeError> {
        let op_pos = input.pos - 1; // OP_lookupswitch position
        let default_pos = input.read_s24()?;
        self.add_target(default_pos.wrapping_add(op_pos));
        let size_1 = input.read_u32()?; // size - 1
        let count = array_size(size_1.wrapping_add(1))?;
        let case_table_pos = input.pos; // case position
        let mut case_pos = Vec::new();
        for _ in 0..count {
            let p = input.read_s24()?;
            case_pos.push(p);
            self.add_target(p.wrapping_add(op_pos));
        }
        v.op_lookupswitch(default_pos, &case_pos, op_pos, case_table_pos);
        Ok(())
    }
}

/// `new int[size]` for a section count (Java throws
/// `NegativeArraySizeException`).
// java: n/a — the array allocation the Scanner.scan* section scans share
fn scan_entries(
    r#in: &mut BytecodeBuffer,
    size: i32,
    mut skip_entry: impl FnMut(&mut BytecodeBuffer) -> Result<(), DecodeError>,
) -> Result<Vec<i32>, DecodeError> {
    array_size(size)?;
    let mut positions = Vec::new();
    for _ in 0..size {
        positions.push(r#in.pos);
        skip_entry(r#in)?;
    }
    Ok(positions)
}

// java: Scanner.java:170 scanMethods(BytecodeBuffer)
fn scan_methods(r#in: &mut BytecodeBuffer) -> Result<Vec<i32>, DecodeError> {
    let size = r#in.read_u32()?;
    scan_entries(r#in, size, |r#in| {
        let param_count = i64::from(r#in.read_u32()?);
        r#in.read_u32()?; // ret type
        r#in.skip_entries(param_count)?;
        r#in.read_u32()?; // name_index
        let flags = r#in.read_u8()?;

        let optional_count = if flags & METHOD_HASOPTIONAL != 0 {
            i64::from(r#in.read_u32()?)
        } else {
            0
        };
        for _ in 0..optional_count {
            r#in.read_u32()?;
            r#in.read_u8()?;
        }
        let param_name_count = if flags & METHOD_HASPARAMNAMES != 0 {
            param_count
        } else {
            0
        };
        for _ in 0..param_name_count {
            r#in.read_u32()?;
        }
        Ok(())
    })
}

// java: Scanner.java:201 scanMetadata(BytecodeBuffer)
fn scan_metadata(r#in: &mut BytecodeBuffer) -> Result<Vec<i32>, DecodeError> {
    let size = r#in.read_u32()?;
    scan_entries(r#in, size, |r#in| {
        r#in.read_u32()?;
        let value_count = i64::from(r#in.read_u32()?);
        r#in.skip_entries(value_count * 2)
    })
}

// java: Scanner.java:219 scanInstances(BytecodeBuffer, int)
fn scan_instances(r#in: &mut BytecodeBuffer, size: i32) -> Result<Vec<i32>, DecodeError> {
    scan_entries(r#in, size, |r#in| {
        r#in.skip_entries(2)?; // name & super index
        let flags = r#in.read_u8()?;
        if flags & CLASS_FLAG_PROTECTED != 0 {
            r#in.read_u32()?; // protected namespace
        }
        let interface_count = i64::from(r#in.read_u32()?);
        r#in.skip_entries(interface_count)?;
        r#in.read_u32()?; // init index
        scan_traits(r#in)
    })
}

// java: Scanner.java:243 scanClasses(BytecodeBuffer, int)
fn scan_classes(r#in: &mut BytecodeBuffer, size: i32) -> Result<Vec<i32>, DecodeError> {
    scan_entries(r#in, size, |r#in| {
        r#in.read_u32()?;
        scan_traits(r#in)
    })
}

// java: Scanner.java:257 scanScripts(BytecodeBuffer)
fn scan_scripts(r#in: &mut BytecodeBuffer) -> Result<Vec<i32>, DecodeError> {
    let size = r#in.read_u32()?;
    scan_entries(r#in, size, |r#in| {
        r#in.read_u32()?;
        scan_traits(r#in)
    })
}

// java: Scanner.java:272 scanMethodBodies(BytecodeBuffer)
fn scan_method_bodies(r#in: &mut BytecodeBuffer) -> Result<Vec<i32>, DecodeError> {
    let size = r#in.read_u32()?;
    scan_entries(r#in, size, |r#in| {
        r#in.skip_entries(5)?;
        let code_length = i64::from(r#in.read_u32()?);
        r#in.skip(i64::from(code_length as i32));
        scan_exceptions(r#in)?;
        scan_traits(r#in)
    })
}

// java: Scanner.java:293 scanExceptions(BytecodeBuffer)
fn scan_exceptions(r#in: &mut BytecodeBuffer) -> Result<(), DecodeError> {
    let count = i64::from(r#in.read_u32()?);
    if r#in.minor_version()? == 15 {
        r#in.skip_entries(count * 4)
    } else {
        r#in.skip_entries(count * 5)
    }
}

/// QUIRK: an unknown trait kind is skipped without its body (Java prints
/// "invalid trait type" to stderr and goes on; not reproduced), and a slot
/// value kind is read only for `valueId > 0` (the Decoder tests `!= 0`).
// java: Scanner.java:306 scanTraits(BytecodeBuffer)
fn scan_traits(r#in: &mut BytecodeBuffer) -> Result<(), DecodeError> {
    let count = i64::from(r#in.read_u32()?);

    for _ in 0..count {
        r#in.read_u32()?;
        let kind = r#in.read_u8()?;
        let tag = kind & 0x0f;

        match tag {
            TRAIT_VAR | TRAIT_CONST => {
                r#in.skip_entries(2)?;
                let value_id = r#in.read_u32()?;
                if value_id > 0 {
                    r#in.read_u8()?;
                }
            }
            TRAIT_METHOD | TRAIT_GETTER | TRAIT_SETTER => r#in.skip_entries(2)?,
            TRAIT_CLASS | TRAIT_FUNCTION => r#in.skip_entries(2)?,
            _ => {}
        }

        if (kind >> 4) & TRAIT_FLAG_METADATA != 0 {
            let metadata = i64::from(r#in.read_u32()?);
            r#in.skip_entries(metadata)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bytes::WriteExt;
    use crate::optimize::visit::OpcodeVisitor;

    /// Records the callbacks this test looks at, in order.
    #[derive(Default)]
    struct Recorder(Vec<String>);

    impl OpcodeVisitor for Recorder {
        fn target(&mut self, pos: i32) {
            self.0.push(format!("target {pos}"));
        }
        fn op_jump(&mut self, jump: i32, pos: i32) {
            self.0.push(format!("jump {jump} {pos}"));
        }
        fn op_nop(&mut self) {
            self.0.push("nop".into());
        }
        fn op_label(&mut self) {
            self.0.push("label".into());
        }
        fn op_iftrue(&mut self, offset: i32, next_pos: i32) {
            self.0.push(format!("iftrue {offset} {next_pos}"));
        }
        fn op_returnvoid(&mut self) {
            self.0.push("returnvoid".into());
        }
        fn op_lookupswitch(&mut self, d: i32, cases: &[i32], this_pos: i32, table: i32) {
            self.0
                .push(format!("lookupswitch {d} {cases:?} {this_pos} {table}"));
        }
        fn op_pushbyte(&mut self, n: i32) {
            self.0.push(format!("pushbyte {n}"));
        }
        fn op_pushconstant(&mut self, id: i32) {
            self.0.push(format!("pushconstant {id}"));
        }
    }

    impl AbcVisitor for Recorder {
        fn method_info(
            &mut self,
            ret: i32,
            params: &[i32],
            name: i32,
            flags: i32,
            values: &[i32],
            kinds: &[i32],
            names: &[i32],
        ) {
            self.0.push(format!(
                "method_info {ret} {params:?} {name} {flags} {values:?} {kinds:?} {names:?}"
            ));
        }
        fn start_script(&mut self, init: i32) {
            self.0.push(format!("start_script {init}"));
        }
        fn start_method_body(
            &mut self,
            mi: i32,
            stack: i32,
            regs: i32,
            sd: i32,
            ms: i32,
            start: i32,
            len: i64,
        ) {
            self.0.push(format!(
                "start_method_body {mi} {stack} {regs} {sd} {ms} {start} {len}"
            ));
        }
        fn start_opcodes(&mut self, _: i32) {
            self.0.push("start_opcodes".into());
        }
        fn exception(&mut self, start: i64, end: i64, target: i64, ty: i32, name: i32) {
            self.0
                .push(format!("exception {start} {end} {target} {ty} {name}"));
        }
        fn trait_count(&mut self, n: i32) {
            self.0.push(format!("trait_count {n}"));
        }
        fn slot_trait(
            &mut self,
            kind: i32,
            name: i32,
            slot: i32,
            ty: i32,
            value: i32,
            vk: i32,
            md: &[i32],
        ) {
            self.0.push(format!(
                "slot_trait {kind} {name} {slot} {ty} {value} {vk} {md:?}"
            ));
        }
        fn end_method_body(&mut self) {
            self.0.push("end_method_body".into());
        }
    }

    /// A minimal ABC (minor 16, empty pools) with one method (`method`
    /// encoded by the caller), one script with `script_traits`, and one body
    /// with `code` and `exceptions` (start, end, target).
    fn abc(
        method: &[u8],
        script_traits: &[u8],
        code: &[u8],
        exceptions: &[(i64, i64, i64)],
    ) -> Vec<u8> {
        let mut b = Vec::new();
        b.write_u16(16);
        b.write_u16(46);
        for _ in 0..7 {
            b.write_u32(0); // int, uint, double, string, ns, nsset, mn
        }
        b.write_u32(1);
        b.extend_from_slice(method);
        b.write_u32(0); // metadata
        b.write_u32(0); // classes
        b.write_u32(1); // scripts
        b.write_u32(0);
        b.extend_from_slice(script_traits);
        b.write_u32(1); // bodies
        for v in [0, 2, 1, 0, 1] {
            b.write_u32(v);
        }
        b.write_u32(code.len() as i64);
        b.extend_from_slice(code);
        b.write_u32(exceptions.len() as i64);
        for &(s, e, t) in exceptions {
            for v in [s, e, t, 0, 0] {
                b.write_u32(v);
            }
        }
        b.write_u32(0); // body traits
        b
    }

    const PLAIN_METHOD: &[u8] = &[0, 0, 0, 0]; // no params, ret *, no name, no flags
    const NO_TRAITS: &[u8] = &[0];

    #[test]
    fn targets_are_reported_before_their_opcode() {
        let code = [
            op::JUMP,
            1,
            0,
            0,         // 0: jump +1 → 5
            op::NOP,   // 4
            op::LABEL, // 5
            op::IFTRUE,
            0xf6,
            0xff,
            0xff,           // 6: iftrue -10 → 0
            op::RETURNVOID, // 10
        ];
        let bytes = abc(PLAIN_METHOD, NO_TRAITS, &code, &[(0, 4, 5)]);
        let mut d = Decoder::from_bytes(&bytes).unwrap();
        let mut r = Recorder::default();
        d.decode_method_body(0, 2, &mut r).unwrap();
        let start = bytes.len() as i32 - 1 - 1 - 5 - 11;
        let pass = [
            "start_opcodes".to_string(),
            format!("exception {} {} {} 0 0", start, start + 4, start + 5),
            format!("target {start}"),
            format!("jump 1 {}", start + 4),
            format!("target {}", start + 4),
            "nop".to_string(),
            format!("target {}", start + 5),
            "label".to_string(),
            format!("iftrue -10 {}", start + 10),
            "returnvoid".to_string(),
        ];
        let mut expected = vec![format!("start_method_body 0 2 1 0 1 {start} 11")];
        expected.extend(pass.iter().cloned());
        expected.extend(pass.iter().cloned());
        expected.push("trait_count 0".into());
        expected.push("end_method_body".into());
        assert_eq!(r.0, expected);
        // The decoder's own position is restored.
        assert_eq!(d.pos() as usize, bytes.len());
    }

    #[test]
    fn backward_jumps_without_label_are_not_targets() {
        let code = [op::NOP, op::IFTRUE, 0xfb, 0xff, 0xff, op::RETURNVOID];
        let bytes = abc(PLAIN_METHOD, NO_TRAITS, &code, &[]);
        let mut d = Decoder::from_bytes(&bytes).unwrap();
        let mut r = Recorder::default();
        d.decode_method_body(0, 1, &mut r).unwrap();
        assert!(!r.0.iter().any(|e| e.starts_with("target")));
    }

    #[test]
    fn lookupswitch_and_operand_kinds() {
        let code = [
            op::LOOKUPSWITCH,
            11,
            0,
            0,
            1,
            11,
            0,
            0,
            13,
            0,
            0, // 0: default 11, cases [11, 13]
            op::PUSHBYTE,
            0xff, // 11: pushbyte reads an unsigned byte
            op::PUSHUNINITIALIZED,
            3,              // 13: reported as pushconstant
            op::RETURNVOID, // 15
        ];
        let bytes = abc(PLAIN_METHOD, NO_TRAITS, &code, &[]);
        let mut d = Decoder::from_bytes(&bytes).unwrap();
        let mut r = Recorder::default();
        d.decode_method_body(0, 1, &mut r).unwrap();
        let start = bytes.len() as i32 - 1 - 1 - code.len() as i32;
        let ops: Vec<&str> = r
            .0
            .iter()
            .map(String::as_str)
            .filter(|e| !e.starts_with("start") && !e.starts_with("trait") && !e.starts_with("end"))
            .collect();
        assert_eq!(
            ops,
            [
                format!("lookupswitch 11 [11, 13] {start} {}", start + 5).as_str(),
                &format!("target {}", start + 11),
                "pushbyte 255",
                &format!("target {}", start + 13),
                "pushconstant 3",
                "returnvoid",
            ]
        );
    }

    #[test]
    fn unknown_opcode_is_an_error() {
        let bytes = abc(PLAIN_METHOD, NO_TRAITS, &[0x0a], &[]);
        let mut d = Decoder::from_bytes(&bytes).unwrap();
        let err = d
            .decode_method_body(0, 1, &mut Recorder::default())
            .unwrap_err();
        assert_eq!(err.message, "unknown opcode?? 10");
    }

    #[test]
    fn method_info_and_slot_traits() {
        // 2 params (types 1, 2), ret 3, name 4, flags HasOptional|HasParamNames,
        // one optional (value 5, kind 6), names 7, 8.
        let method = [2, 3, 1, 2, 4, 0x88, 1, 5, 6, 7, 8];
        // one const trait with a value and metadata [1]; one var without a value
        let traits = [2, 9, 0x46, 0, 0, 3, 3, 1, 1, 10, 0x00, 1, 0, 0];
        let bytes = abc(&method, &traits, &[op::RETURNVOID], &[]);
        let mut d = Decoder::from_bytes(&bytes).unwrap();
        let mut r = Recorder::default();
        d.decode_method_info(0, &mut r).unwrap();
        d.decode_script_info(0, &mut r).unwrap();
        assert_eq!(
            r.0,
            [
                "method_info 3 [1, 2] 4 136 [5] [6] [7, 8]",
                "start_script 0",
                "trait_count 2",
                "slot_trait 70 9 0 0 3 3 [1]",
                "slot_trait 0 10 1 0 0 0 []",
            ]
        );
        assert!(d.decode_method_info(1, &mut r).is_err());
    }

    #[test]
    fn truncated_input_is_an_error() {
        let bytes = abc(PLAIN_METHOD, NO_TRAITS, &[op::RETURNVOID], &[]);
        for len in 0..bytes.len() - 1 {
            assert!(
                Decoder::from_bytes(&bytes[..len]).is_err(),
                "prefix of {len} bytes"
            );
        }
    }
}
