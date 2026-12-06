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
        let ret = self.cur_obj_val?;
        self.cur_obj_val = crate::object::proto(self.sema, ret);
        Some(ret)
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
    /// A start object that is not a `TypeValue` starts from its type.
    // java: InterfaceWalker.java:39 InterfaceWalker(ObjectValue, boolean) + :34
    pub fn new(sema: &'a Sema, start_obj: ObjId, super_interfaces: bool) -> Self {
        let start = sema.try_type(start_obj).unwrap_or_else(|| {
            let ti = sema.objects[start_obj]
                .ty
                .expect("asc: NPE: InterfaceWalker start object without a type");
            sema.type_infos[ti].get_type_value()
        });
        let mut w = InterfaceWalker {
            sema,
            queue: VecDeque::from([start]),
            set: IndexSet::new(),
            next_interface: None,
            super_interfaces,
        };
        // Don't return the starting object in the interface stream.
        w.process_queue();
        if w.next_interface == Some(start_obj) {
            w.next_interface = None;
        }
        w
    }

    // java: InterfaceWalker.java:73 processQueue()
    fn process_queue(&mut self) {
        let sema = self.sema;
        while self.next_interface.is_none() {
            let Some(ty) = self.queue.pop_front() else {
                break;
            };
            let td = sema.type_data(ty);
            // Skip unresolved types (base classes missing because of
            // versioning); errors are reported downstream.
            if !td.resolved {
                continue;
            }
            let is_interface = crate::object::is_interface(sema, ty.obj());
            // Queue base class
            if let Some(base) = td.baseclass
                && !is_interface
            {
                self.queue.push_back(base);
            }
            // Queue interfaces
            let proto = td
                .prototype
                .expect("asc: NPE: InterfaceWalker type without a prototype");
            let bui = sema.objects[proto]
                .builder
                .expect("asc: NPE: InterfaceWalker prototype without a builder");
            let ibui = sema.builders[bui]
                .as_instance()
                .expect("asc: ClassCastException: prototype builder is not an InstanceBuilder");
            if self.super_interfaces || !is_interface {
                for &r in &ibui.interface_refs {
                    let slot = sema.refs[r]
                        .slot
                        .expect("asc: NPE: interface reference without a slot");
                    let o = sema.slots[slot]
                        .get_object_value()
                        .expect("asc: NPE: interface slot without a value");
                    self.queue.push_back(sema.as_type(o));
                }
            }
            // Return this object, if it is an interface and hasn't been
            // returned already.
            if is_interface && !self.set.contains(&ty) {
                self.next_interface = td.prototype;
                self.set.insert(ty);
            }
        }
    }
}

impl Iterator for InterfaceWalker<'_> {
    type Item = ObjId;

    // java: InterfaceWalker.java:59 next() + :53 hasNext()
    fn next(&mut self) -> Option<ObjId> {
        self.process_queue();
        self.next_interface.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::{Builder, BuilderKind, ClassB};
    use crate::idx::Interner;
    use crate::slot::Slot;
    use crate::value::{ObjKind, ObjectValue, QName};

    struct Fx {
        atoms: Interner,
        sema: Sema,
    }

    impl Fx {
        fn new() -> Self {
            let mut atoms = Interner::new();
            let sema = Sema::new(&mut atoms);
            Fx { atoms, sema }
        }

        /// A resolved type with a class builder and an instance prototype.
        fn ty(&mut self, name: &str, interface: bool, base: Option<TypeId>) -> TypeId {
            let qn = QName::new(None, self.atoms.intern(name));
            let mut td = crate::types::TypeData::new(qn.clone(), 0);
            td.resolved = true;
            td.baseclass = base;
            let t = self
                .sema
                .objects
                .push(ObjectValue::new(ObjKind::Type(Box::new(td))));
            let cb = self
                .sema
                .new_builder(Builder::new(BuilderKind::Class(ClassB {
                    is_interface: interface,
                    ..ClassB::default()
                })));
            self.sema.objects[t].builder = Some(cb);
            let ib = self.sema.new_builder(crate::builder::instance::new(qn));
            let p = crate::object::new_plain(&mut self.sema);
            self.sema.objects[p].builder = Some(ib);
            let t = self.sema.as_type(t);
            self.sema.type_data_mut(t).prototype = Some(p);
            let ti = crate::types::get_default_type_info(&mut self.sema, t);
            self.sema.objects[p].ty = Some(ti);
            t
        }

        fn implement(&mut self, t: TypeId, iface: TypeId) {
            let mut slot = Slot::new_method(None, 0);
            slot.set_object_value(Some(iface.obj()));
            let s = self.sema.slots.push(slot);
            let name = self.atoms.intern("i");
            let nss = self.sema.ns_sets.intern(&[]);
            let mut r = crate::reference::ReferenceValue::new_raw(None, name, nss, 0);
            r.slot = Some(s);
            let r = self.sema.refs.push(r);
            let p = self.sema.type_data(t).prototype.expect("prototype");
            let b = self.sema.objects[p].builder.expect("builder");
            self.sema.builders[b]
                .as_instance_mut()
                .expect("instance builder")
                .interface_refs
                .push(r);
        }

        fn proto(&self, t: TypeId) -> ObjId {
            self.sema.type_data(t).prototype.expect("prototype")
        }
    }

    #[test]
    fn prototype_walker_follows_proto_and_stops_at_types() {
        let mut fx = Fx::new();
        let a = crate::object::new_plain(&mut fx.sema);
        let b = crate::object::new_plain(&mut fx.sema);
        let t = fx.ty("T", false, None);
        fx.sema.objects[a].proto = Some(b);
        fx.sema.objects[b].proto = Some(t.obj());
        let seen: Vec<_> = PrototypeWalker::new(&fx.sema, Some(a)).collect();
        // TypeValue.proto() is null, so the walk ends at the type.
        assert_eq!(seen, vec![a, b, t.obj()]);
        assert_eq!(PrototypeWalker::new(&fx.sema, None).next(), None);
    }

    #[test]
    fn interface_walker_is_breadth_first_and_deduplicated() {
        let mut fx = Fx::new();
        let i_base = fx.ty("IBase", true, None);
        let i_a = fx.ty("IA", true, None);
        let i_b = fx.ty("IB", true, None);
        let base = fx.ty("Base", false, None);
        let derived = fx.ty("Derived", false, Some(base));
        fx.implement(i_a, i_base);
        fx.implement(i_b, i_base);
        fx.implement(derived, i_a);
        fx.implement(derived, i_b);
        let i_c = fx.ty("IC", true, None);
        fx.implement(base, i_c);
        let seen: Vec<_> = InterfaceWalker::new(&fx.sema, derived.obj(), true).collect();
        // Queue: Derived → [Base, IA, IB]; Base → IC; IA → IBase; IB → IBase.
        assert_eq!(
            seen,
            vec![
                fx.proto(i_a),
                fx.proto(i_b),
                fx.proto(i_c),
                fx.proto(i_base)
            ]
        );
        // Without super-interfaces, the interfaces' own bases are not queued.
        let seen: Vec<_> = InterfaceWalker::new(&fx.sema, derived.obj(), false).collect();
        assert_eq!(seen, vec![fx.proto(i_a), fx.proto(i_b), fx.proto(i_c)]);
    }

    #[test]
    fn interface_walker_skips_the_start_and_unresolved_types() {
        let mut fx = Fx::new();
        let i_base = fx.ty("IBase", true, None);
        let i_a = fx.ty("IA", true, None);
        fx.implement(i_a, i_base);
        // Starting at an interface's prototype object: the walk starts from
        // its type, and the interface itself is yielded (only the start
        // *object* is skipped, and the type's yield is its prototype).
        let from_proto: Vec<_> = InterfaceWalker::new(&fx.sema, fx.proto(i_a), true).collect();
        assert_eq!(from_proto, vec![fx.proto(i_base)]);
        fx.sema.type_data_mut(i_base).resolved = false;
        let seen: Vec<_> = InterfaceWalker::new(&fx.sema, i_a.obj(), true).collect();
        assert_eq!(seen, vec![fx.proto(i_a)]);
    }
}
