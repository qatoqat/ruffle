// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Flow analysis support: `BitSet` (def/use bits) and the flow graph
//! (FlowGraphEmitter, `Block`). Owner: WP F1 (`graph` signatures: WP0d).

pub mod bitset;
pub mod graph;
