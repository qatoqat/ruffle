// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of BitSet.java (asc.util)
//!
//! Data type only (placeholder from WP0c so that slots and references can
//! hold def/use bits). The Java operations are static functions that return
//! new sets and treat `null` as empty; WP F1 ports them here with exact
//! semantics (DESIGN.md §2.7).

/// `macromedia.asc.util.BitSet`: `long[] bits` (Java `null` when created with
/// no bits). A Java `null` `BitSet` reference is `Option<BitSet>::None` at
/// the use sites.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct BitSet {
    /// `bits` (64 bits per word, bit `i` in word `i >> 6`).
    pub bits: Vec<u64>,
}
