// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of PrototypeWalker.java, InterfaceWalker.java, ObjectValueWalker.java
//!
//! The walkers as `Iterator`s over `&Sema`, in Java visit order.
//! `ObjectValueWalker` (the abstract base: `remove()` no-op, `iterator()`
//! returns itself, `clear()`) needs no Rust counterpart. Owner of the
//! bodies: WP D1.

use std::collections::VecDeque;

use indexmap::IndexSet;

use crate::idx::ObjId;
use crate::session::Sema;
use crate::types::TypeId;

/// Walks `o`, `o.proto()`, `o.proto().proto()`, ….
pub struct PrototypeWalker<'a> {
    pub sema: &'a Sema,
    /// `curObjVal`
    pub cur_obj_val: Option<ObjId>,
}

impl<'a> PrototypeWalker<'a> {
    // java: PrototypeWalker.java:26 PrototypeWalker(ObjectValue)
    pub fn new(sema: &'a Sema, start_obj: Option<ObjId>) -> Self {
        PrototypeWalker {
            sema,
            cur_obj_val: start_obj,
        }
    }
}

impl Iterator for PrototypeWalker<'_> {
    type Item = ObjId;

    // java: PrototypeWalker.java:34 next() + :30 hasNext()
    fn next(&mut self) -> Option<ObjId> {
        asc_abc::unported_panic!("PrototypeWalker.java:34 next()")
    }
}

/// Breadth-first walk over the interfaces of a type (and, with
/// `super_interfaces`, their super-interfaces), each interface's
/// `prototype` yielded once; the start object itself is skipped.
pub struct InterfaceWalker<'a> {
    pub sema: &'a Sema,
    /// `queue` (`LinkedList<TypeValue>`)
    pub queue: VecDeque<TypeId>,
    /// `set` (`HashSet<TypeValue>`, membership only).
    pub set: IndexSet<TypeId>,
    /// `nextInterface`
    pub next_interface: Option<ObjId>,
    /// `superInterfaces`
    pub super_interfaces: bool,
}

impl<'a> InterfaceWalker<'a> {
    /// `InterfaceWalker(startObj)` passes `superInterfaces = true` (R3).
    // java: InterfaceWalker.java:39 InterfaceWalker(ObjectValue, boolean) + :34
    pub fn new(sema: &'a Sema, start_obj: ObjId, super_interfaces: bool) -> Self {
        let _ = (sema, start_obj, super_interfaces);
        asc_abc::unported_panic!("InterfaceWalker.java:39 InterfaceWalker(ObjectValue, boolean)")
    }

    // java: InterfaceWalker.java:73 processQueue()
    #[allow(clippy::needless_pass_by_ref_mut)] // stub; the port mutates the queue
    fn process_queue(&mut self) {
        asc_abc::unported_panic!("InterfaceWalker.java:73 processQueue()")
    }
}

impl Iterator for InterfaceWalker<'_> {
    type Item = ObjId;

    // java: InterfaceWalker.java:59 next() + :53 hasNext()
    fn next(&mut self) -> Option<ObjId> {
        self.process_queue();
        asc_abc::unported_panic!("InterfaceWalker.java:59 next()")
    }
}
