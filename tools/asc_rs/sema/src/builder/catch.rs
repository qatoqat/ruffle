// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of CatchBuilder.java
//!
//! `CatchBuilder extends ActivationBuilder`: catch scopes. It overrides only `hasRegisterOffset` (in `super::has_register_offset`); every other virtual uses the activation arms.
//! Owner of the bodies: WP D2.

use super::{Builder, BuilderKind, CatchB};

/// `new CatchBuilder()` (`hasParameter = false`).
// java: CatchBuilder.java:24 CatchBuilder() (field initialiser)
pub fn new() -> Builder {
    Builder::new(BuilderKind::Catch(CatchB {
        has_parameter: false,
    }))
}
