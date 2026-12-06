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
use decoder::Decoder;
use encoder::Encoder;
use pool::ConstantPool;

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
/// Decodes every input, then drives one [`Encoder`] through the sections in
/// Java's order: all method infos, all metadata, all instances, all classes,
/// all scripts, all method bodies (each body's code visited twice). The
/// output pools are numbered in that first-reference order.
///
/// Every Java `catch (Throwable)` that makes the optimizer return `null`
/// becomes `Err`: a decode failure, or a failure inside an Encoder callback
/// (recorded in [`Encoder::error`]).
// java: Optimizer.java:94 optimize(BytecodeBuffer[])
pub fn optimize_buffers(byte_codes: Vec<BytecodeBuffer>) -> Result<Vec<u8>, DecodeError> {
    // Java breaks out of this loop on the first failure and then hits an NPE
    // in addConstantPools on the missing pool: the result is `null` either way.
    let mut decoders = byte_codes
        .into_iter()
        .map(Decoder::new)
        .collect::<Result<Vec<_>, _>>()?;
    let major_version = decoders.iter().map(|d| d.major_version).fold(0, i32::max);
    let minor_version = decoders.iter().map(|d| d.minor_version).fold(0, i32::max);

    let mut encoder = Encoder::new(major_version, minor_version);
    encoder.enable_peep_hole();
    // all the constant pools are merged here...
    let pools: Vec<ConstantPool> = decoders.iter().map(|d| d.constant_pool.clone()).collect();
    encoder.add_constant_pools(&pools);
    encoder.disable_debugging();
    // JAR: Optimizer.java:136 removeMetadata() not called
    encoder.configure(&decoders)?;

    // decode methodInfo...
    for (j, d) in decoders.iter_mut().enumerate() {
        encoder.use_constant_pool(j as i32);
        for k in 0..d.method_info.size() {
            d.decode_method_info(k, &mut encoder)?;
            encoder.check()?;
        }
    }

    // decode metadataInfo...
    for (j, d) in decoders.iter_mut().enumerate() {
        encoder.use_constant_pool(j as i32);
        for k in 0..d.metadata_info.size() {
            d.decode_metadata_info(k, &mut encoder)?;
            encoder.check()?;
        }
    }

    // decode classInfo...
    for (j, d) in decoders.iter_mut().enumerate() {
        encoder.use_constant_pool(j as i32);
        for k in 0..d.class_info.size() {
            d.class_info
                .decode_instance(&mut d.input, k, &mut encoder)?;
            encoder.check()?;
        }
    }

    for (j, d) in decoders.iter_mut().enumerate() {
        encoder.use_constant_pool(j as i32);
        for k in 0..d.class_info.size() {
            d.class_info
                .decode_class(&mut d.input, k, 0, &mut encoder)?;
            encoder.check()?;
        }
    }

    // decode scripts...
    for (j, d) in decoders.iter_mut().enumerate() {
        encoder.use_constant_pool(j as i32);
        for k in 0..d.script_info.size() {
            d.decode_script_info(k, &mut encoder)?;
            encoder.check()?;
        }
    }

    // decode method bodies...
    for (j, d) in decoders.iter_mut().enumerate() {
        encoder.use_constant_pool(j as i32);
        for k in 0..d.method_bodies.size() {
            d.decode_method_body(k, 2, &mut encoder)?;
            encoder.check()?;
        }
    }

    encoder.to_abc()
}
