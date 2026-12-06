// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! `asc_syntax`: the ActionScript 3 lexer, parser and the arena AST
//! (DESIGN.md §2.3, §3). Owned by WP0b and the B/C work packages.
//!
//! - [`token`]: token classes (`Tokens.java`) and `Token`;
//! - [`ast`]: the arena AST: [`ast::Ast`], [`ast::Node`], the flat
//!   [`ast::NodeKind`] with one variant per concrete `*Node.java`, the payload
//!   structs, `ast::query` (Node virtual methods) and `ast::factory`
//!   (NodeFactory);
//! - [`diag`]: diagnostics and the error/warning code tables. They live here,
//!   below the parser, so the scanner and parser report `ErrorCode`s directly;
//!   `asc_sema::diag` re-exports this module.

pub use asc_abc::{idx, jvm};

pub mod ast;
pub mod diag;
pub mod input;
pub mod token;
