// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of WithBuilder.java
//!
//! `WithBuilder`: `with` scopes (no register offset).
//! Owner of the bodies: WP D2.

use super::{Builder, BuilderKind};
use crate::cx::Cx;
use crate::idx::{BuilderId, ObjId};

// java: WithBuilder.java:26 WithBuilder() (implicit)
pub fn new() -> Builder {
    Builder::new(BuilderKind::With)
}

// java: WithBuilder.java:28 build(Context,ObjectValue)
pub fn build(cx: &mut Cx, bui: BuilderId, ob: ObjId) {
    let file = cx.get_id();
    let c = &mut cx.sema.builders[bui].c;
    c.object_value = Some(ob);
    c.context_id = Some(file);
}
