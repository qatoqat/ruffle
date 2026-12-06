// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! `InputBuffer` (InputBuffer.java): the UTF-16 source text of one file with
//! its line table (`getLnNum`, `getColPos`, `getLineText`).
//!
//! Placeholder added by WP0c so that `asc_sema::session::FileState` can hold
//! the input; WP B (lexer) owns this file and replaces the body.

/// Java `InputBuffer`. Fields and methods: WP B.
#[derive(Debug, Default)]
pub struct InputBuffer {}
