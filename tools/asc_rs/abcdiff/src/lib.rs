// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! `asc_abcdiff`: structural ABC diff and the `asc-corpus` scoreboard
//! (DESIGN.md §6.1, §6.2). Owned by the L work package.
//!
//! - [`extract`]: ABC bytes out of `.abc`/`.swf` files (and back into a SWF);
//! - [`layout`]: names byte offsets (`cpool.string[17]`, `body[3 m5].code+0x1c`);
//! - [`model`]: the resolved symbolic model, read with the `swf` crate;
//! - [`disasm`]: the disassembler (opcode bytes kept, branches as labels);
//! - [`diff`]: the structural diff, findings, categories and the verdict;
//! - [`corpus`]: the `asc-corpus` runner (levels, ratchet);
//! - [`triage`]: grouping failures by first divergence (DESIGN.md §6.5);
//! - [`slots`]: the slot oracle, `--dump-slots` against a reference ABC
//!   (DESIGN.md §6.4, WP S).

pub mod corpus;
pub mod diff;
pub mod disasm;
pub mod extract;
pub mod layout;
pub mod model;
pub mod slots;
pub mod triage;

pub use diff::{Category, Finding, Report, Verdict, diff, diff_models};
pub use model::Model;
