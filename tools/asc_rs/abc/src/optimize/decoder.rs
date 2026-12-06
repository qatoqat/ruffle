// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of Decoder.java, DecoderException.java
//!
//! Owner: WP A1 (signatures: WP0d; module-internal signatures may be
//! refined by A1/A2). Java's sections all hold the decoder's one
//! `BytecodeBuffer`; here [`Decoder`] owns it (`input`) and the section
//! methods take it as a parameter. `decode(index, visitor)` overloads that
//! forward with `pass = 2` are merged (NAMING.md §6, R3). The
//! `(BytecodeBuffer, int[])` section constructors (unused by the optimizer)
//! are not ported.

use super::DecodeError;
use super::buffer::BytecodeBuffer;
use super::pool::ConstantPool;
use super::visit::AbcVisitor;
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
    /// `opcodes`
    pub opcodes: Opcodes,
    /// `in`: the shared input buffer.
    pub input: BytecodeBuffer,
}

impl Decoder {
    /// Reads the header, the constant pool and the section offsets.
    // java: Decoder.java:189 Decoder(BytecodeBuffer)
    pub fn new(input: BytecodeBuffer) -> Result<Self, DecodeError> {
        let _ = input;
        crate::unported_panic!("Decoder.java:189 Decoder(BytecodeBuffer)")
    }

    // java: Decoder.java:232 pos()
    pub fn pos(&self) -> i32 {
        self.input.pos
    }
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
        let _ = r#in;
        crate::unported_panic!("Decoder.java:239 MethodInfo.MethodInfo(BytecodeBuffer)")
    }
    // java: Decoder.java:254 MethodInfo.size()
    pub fn size(&self) -> i32 {
        crate::unported_panic!("Decoder.java:254 MethodInfo.size()")
    }
    // java: Decoder.java:259 MethodInfo.decode(int, Visitor)
    pub fn decode(
        &mut self,
        input: &mut BytecodeBuffer,
        index: i32,
        v: &mut impl AbcVisitor,
    ) -> Result<(), DecodeError> {
        let _ = (input, index, v);
        crate::unported_panic!("Decoder.java:259 MethodInfo.decode(int, Visitor)")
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
        let _ = r#in;
        crate::unported_panic!("Decoder.java:314 MetaDataInfo.MetaDataInfo(BytecodeBuffer)")
    }
    // java: Decoder.java:329 MetaDataInfo.size()
    pub fn size(&self) -> i32 {
        crate::unported_panic!("Decoder.java:329 MetaDataInfo.size()")
    }
    // java: Decoder.java:334 MetaDataInfo.decode(int, Visitor)
    pub fn decode(
        &mut self,
        input: &mut BytecodeBuffer,
        index: i32,
        v: &mut impl AbcVisitor,
    ) -> Result<(), DecodeError> {
        let _ = (input, index, v);
        crate::unported_panic!("Decoder.java:334 MetaDataInfo.decode(int, Visitor)")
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
        let _ = r#in;
        crate::unported_panic!("Decoder.java:367 ClassInfo.ClassInfo(BytecodeBuffer)")
    }
    // java: Decoder.java:384 ClassInfo.size()
    pub fn size(&self) -> i32 {
        crate::unported_panic!("Decoder.java:384 ClassInfo.size()")
    }
    // java: Decoder.java:389 ClassInfo.decode(int, Visitor)
    pub fn decode(
        &mut self,
        input: &mut BytecodeBuffer,
        index: i32,
        v: &mut impl AbcVisitor,
    ) -> Result<(), DecodeError> {
        let _ = (input, index, v);
        crate::unported_panic!("Decoder.java:389 ClassInfo.decode(int, Visitor)")
    }
    // java: Decoder.java:395 ClassInfo.decodeInstance(int, Visitor)
    pub fn decode_instance(
        &mut self,
        input: &mut BytecodeBuffer,
        index: i32,
        v: &mut impl AbcVisitor,
    ) -> Result<i32, DecodeError> {
        let _ = (input, index, v);
        crate::unported_panic!("Decoder.java:395 ClassInfo.decodeInstance(int, Visitor)")
    }
    // java: Decoder.java:432 ClassInfo.decodeClass(int, int, Visitor)
    pub fn decode_class(
        &mut self,
        input: &mut BytecodeBuffer,
        index: i32,
        name: i32,
        v: &mut impl AbcVisitor,
    ) -> Result<(), DecodeError> {
        let _ = (input, index, name, v);
        crate::unported_panic!("Decoder.java:432 ClassInfo.decodeClass(int, int, Visitor)")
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
        let _ = r#in;
        crate::unported_panic!("Decoder.java:449 ScriptInfo.ScriptInfo(BytecodeBuffer)")
    }
    // java: Decoder.java:466 ScriptInfo.size()
    pub fn size(&self) -> i32 {
        crate::unported_panic!("Decoder.java:466 ScriptInfo.size()")
    }
    // java: Decoder.java:471 ScriptInfo.decode(int, Visitor)
    pub fn decode(
        &mut self,
        input: &mut BytecodeBuffer,
        index: i32,
        v: &mut impl AbcVisitor,
    ) -> Result<(), DecodeError> {
        let _ = (input, index, v);
        crate::unported_panic!("Decoder.java:471 ScriptInfo.decode(int, Visitor)")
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
        let _ = r#in;
        crate::unported_panic!("Decoder.java:488 MethodBodies.MethodBodies(BytecodeBuffer)")
    }
    // java: Decoder.java:505 MethodBodies.size()
    pub fn size(&self) -> i32 {
        crate::unported_panic!("Decoder.java:505 MethodBodies.size()")
    }
    // java: Decoder.java:515 MethodBodies.decode(int, int, Visitor)
    pub fn decode(
        &mut self,
        input: &mut BytecodeBuffer,
        index: i32,
        opcode_pass: i32,
        v: &mut impl AbcVisitor,
    ) -> Result<(), DecodeError> {
        let _ = (input, index, opcode_pass, v);
        crate::unported_panic!("Decoder.java:515 MethodBodies.decode(int, int, Visitor)")
    }
    // java: Decoder.java:555 MethodBodies.decodeExceptions(BytecodeBuffer, int, Visitor, int)
    pub fn decode_exceptions(
        &self,
        r#in: &mut BytecodeBuffer,
        code_start: i32,
        v: &mut impl AbcVisitor,
        ex_count: i32,
    ) -> Result<(), DecodeError> {
        let _ = (r#in, code_start, v, ex_count);
        crate::unported_panic!(
            "Decoder.java:555 MethodBodies.decodeExceptions(BytecodeBuffer, int, Visitor, int)"
        )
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
        crate::unported_panic!("Decoder.java:580 Traits.Traits(BytecodeBuffer)")
    }
    // java: Decoder.java:587 Traits.decode(Visitor)
    pub fn decode(
        &mut self,
        input: &mut BytecodeBuffer,
        v: &mut impl AbcVisitor,
    ) -> Result<(), DecodeError> {
        let _ = (input, v);
        crate::unported_panic!("Decoder.java:587 Traits.decode(Visitor)")
    }
    // java: Decoder.java:634 Traits.decodeMetaData(int)
    pub fn decode_meta_data(
        &mut self,
        input: &mut BytecodeBuffer,
        kind: i32,
    ) -> Result<Vec<i32>, DecodeError> {
        let _ = (input, kind);
        crate::unported_panic!("Decoder.java:634 Traits.decodeMetaData(int)")
    }
}
/// `Decoder.Opcodes`: the opcode decoder; `targetSet` collects jump targets in pass 1.
#[derive(Clone, Debug, Default)]
pub struct Opcodes {
    /// `targetSet` (lookup only, PORTING.md §1 #69)
    pub target_set: LookupSet<i32>,
}

impl Opcodes {
    // java: Decoder.java:657 Opcodes.Opcodes(BytecodeBuffer)
    pub fn new(r#in: &mut BytecodeBuffer) -> Result<Self, DecodeError> {
        let _ = r#in;
        crate::unported_panic!("Decoder.java:657 Opcodes.Opcodes(BytecodeBuffer)")
    }
    // java: Decoder.java:665 Opcodes.addTarget(int)
    pub fn add_target(&mut self, pos: i32) {
        let _ = pos;
        crate::unported_panic!("Decoder.java:665 Opcodes.addTarget(int)")
    }
    // java: Decoder.java:671 Opcodes.reset()
    pub fn reset(&mut self) {
        crate::unported_panic!("Decoder.java:671 Opcodes.reset()")
    }
    // java: Decoder.java:676 Opcodes.decode(int, long, int, Visitor)
    pub fn decode(
        &mut self,
        input: &mut BytecodeBuffer,
        start: i32,
        length: i64,
        passes: i32,
        v: &mut impl AbcVisitor,
    ) -> Result<(), DecodeError> {
        let _ = (input, start, length, passes, v);
        crate::unported_panic!("Decoder.java:676 Opcodes.decode(int, long, int, Visitor)")
    }
}
