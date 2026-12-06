// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! `asc_codegen`: the ABC emitter (`ActionBlockEmitter`, `ByteCodeFactory`)
//! and the code generator (DESIGN.md §3). Owned by WP0d and the H/I work packages.
//!
//! - [`block`] — `ActionBlock`, the constant pools and their typed keys (WP I1)
//! - [`factory`] — `ByteCodeFactory` encoders (WP I1)
//! - [`emitter`] — `ActionBlockEmitter` as [`emitter::AbcEmitter`] (WP I1–I4)
//! - [`generator`] — `CodeGenerator` (WP H1–H3)

// Java-shaped signatures (ByteCodeFactory.ActionBlock has 30 parameters);
// NAMING.md R3 merges forwarding overloads into the longest one on purpose.
#![allow(clippy::too_many_arguments)]

pub use asc_abc::{idx, jvm};
/// `RuntimeConstants.java` lives in asc_sema (the builders need it).
pub use asc_sema::runtime;

pub mod block;
pub mod emitter;
pub mod factory;
pub mod generator;

pub use emitter::AbcEmitter;
pub use generator::CodeGenerator;
