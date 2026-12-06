// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Placeholders for the C2/C3 grammar functions that C1's expressions call,
//! so the expression parser builds before those files land. Each one is
//! `unported_panic!`; the owner deletes a placeholder when it ports the
//! method (a duplicate method is a compile error, so nothing is silent).

use super::Parser;

impl Parser<'_> {}
