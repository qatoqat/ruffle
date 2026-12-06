// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of Optimizer.java (the jar's behaviour)
//!
//! The `-optimize` pass every reference output went through (DESIGN.md
//! §0.5): decode the ABC, re-encode it with the pools rebuilt in
//! first-reference order, debug opcodes stripped and the peephole applied.
//! Owners: WP A1 ([`decoder`], [`pool`], [`buffer`], [`visit`]) and WP A2
//! ([`encoder`], [`peephole`], [`optimize`]). The frozen API is
//! [`optimize`] and [`DecodeError`]; the module-internal signatures may be
//! refined by A1/A2.
//!
//! Not ported: `Optimizer.main` (CLI), `Printer`/`Scanner`/`DefaultVisitor`/
//! `OpcodeVisitor` (listing), and `macromedia.abc.MultiName`/`QName` (only
//! `ConstantPool.getQName`/`getMultiName`, used by the Printer, build them).

pub mod buffer;
pub mod decoder;
pub mod encoder;
pub mod peephole;
pub mod pool;
pub mod visit;

use std::fmt;

use buffer::BytecodeBuffer;

/// Java `DecoderException`, and every other `Throwable` that
/// `Optimizer.optimize` catches before returning `null`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodeError {
    /// The Java message (`DecoderException(String)`), or a description.
    pub message: String,
}

impl DecodeError {
    // java: DecoderException.java:24 DecoderException(String)
    pub fn new(message: impl Into<String>) -> Self {
        DecodeError {
            message: message.into(),
        }
    }
}

impl fmt::Display for DecodeError {
    // java: n/a — Display
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid ABC: {}", self.message)
    }
}

impl std::error::Error for DecodeError {}

/// `Optimizer.optimize(ByteList)`: the optimized ABC, or an error where Java
/// returns `null`.
// java: Optimizer.java:84 optimize(ByteList)
pub fn optimize(abc: &[u8]) -> Result<Vec<u8>, DecodeError> {
    optimize_buffers(vec![BytecodeBuffer::from_bytes(abc.to_vec())])
}

/// `Optimizer.optimize(BytecodeBuffer[])`: merge and optimize several ABCs.
///
/// JAR: the shipped jar does **not** call `encoder.removeMetadata()`
/// (Optimizer.java:136 is blank in the class file, PORTING.md §5), so all
/// metadata survives.
// JAR: Optimizer.java:136
// java: Optimizer.java:94 optimize(BytecodeBuffer[])
pub fn optimize_buffers(byte_codes: Vec<BytecodeBuffer>) -> Result<Vec<u8>, DecodeError> {
    let _ = byte_codes;
    crate::unported_panic!("Optimizer.java:94 optimize(BytecodeBuffer[])")
}
