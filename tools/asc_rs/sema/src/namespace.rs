// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of NamespaceValue.java, UnresolvedNamespace.java
//!
//! A namespace is an [`ObjectValue`] of kind
//! [`ObjKind::Namespace`]; [`NsId`] is the
//! checked handle. Owner of the bodies: WP D1.

use crate::idx::{FileId, NodeId, ObjId, RefId};
use crate::session::Sema;
use crate::value::{ObjKind, ObjectValue};

/// A checked handle to a `NamespaceValue`. Created only by [`Sema::as_ns`] /
/// [`Sema::new_namespace`].
#[derive(Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct NsId(pub(crate) ObjId);

impl NsId {
    // java: n/a — a NamespaceValue is an ObjectValue
    pub fn obj(self) -> ObjId {
        self.0
    }
}

/// `Context.NS_*` (Java `byte`). The discriminants are the Java values; the
/// `Qualifiers` order subtracts them (`o2.kind - o1.kind`).
#[derive(Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default)]
#[repr(u8)]
pub enum NsKind {
    #[default]
    Public = 0x00,
    Internal = 0x01,
    Private = 0x02,
    Protected = 0x03,
    Explicit = 0x04,
    StaticProtected = 0x05,
}

/// The `NamespaceValue` fields.
#[derive(Clone, Debug, Default)]
pub struct NamespaceData {
    /// `NamespaceValue.ns_kind`
    pub ns_kind: NsKind,
    /// `NamespaceValue.config_ns`
    pub config_ns: bool,
    /// `Some` for an `UnresolvedNamespace`.
    pub unresolved: Option<UnresolvedNs>,
}

/// The `UnresolvedNamespace` fields. Java nulls `cx`, `node` and `ref` once
/// the namespace is processed, hence the `Option`s.
#[derive(Clone, Debug)]
pub struct UnresolvedNs {
    /// `UnresolvedNamespace.node`
    pub node: Option<NodeId>,
    /// `UnresolvedNamespace.ref`
    pub r#ref: Option<RefId>,
    /// `UnresolvedNamespace.resolved`
    pub resolved: bool,
    /// `UnresolvedNamespace.cx` (`cx.makeCopyOf()`: errors are reported
    /// against the file that was current when the namespace was queued).
    pub cx: Option<FileId>,
}

/// `NamespaceValue(byte ns_kind)` / `NamespaceValue()` (public): a fresh
/// namespace object, not yet in the arena.
// java: NamespaceValue.java:36 NamespaceValue(byte) + :26
pub fn new_namespace_value(ns_kind: NsKind) -> ObjectValue {
    ObjectValue::new(ObjKind::Namespace(NamespaceData {
        ns_kind,
        config_ns: false,
        unresolved: None,
    }))
}

// Not ported as fns (NAMING.md A2, field reads on `NamespaceData`):
// `isInternal`/`isProtected`/`isPrivate` (`ns_kind ==`), `isConfigNS`
// (`config_ns`), `getNamespaceKind` (`ns_kind`). The `ObjectValue` defaults
// of those virtuals (public, not config) are in `crate::object`.

impl Sema {
    /// Checked view: `o` must be a `NamespaceValue` (else an ICE, like Java's
    /// `ClassCastException`).
    // java: n/a — checked cast `(NamespaceValue) o`
    pub fn as_ns(&self, o: ObjId) -> NsId {
        match self.objects[o].ns_data() {
            Some(_) => NsId(o),
            None => panic!("asc: {o:?} is not a NamespaceValue"),
        }
    }

    /// `o instanceof NamespaceValue ? (NamespaceValue) o : null`.
    // java: n/a — `instanceof NamespaceValue`
    pub fn try_ns(&self, o: ObjId) -> Option<NsId> {
        self.objects[o].ns_data().map(|_| NsId(o))
    }

    /// Allocate a namespace object in the arena.
    // java: n/a — `new NamespaceValue(kind)` placed in the arena
    pub fn new_namespace(&mut self, ns_kind: NsKind) -> NsId {
        NsId(self.objects.push(new_namespace_value(ns_kind)))
    }

    // java: n/a — field access `((NamespaceValue) ns).…`
    pub fn ns_data(&self, ns: NsId) -> &NamespaceData {
        self.objects[ns.0]
            .ns_data()
            .expect("asc: NsId always names a NamespaceValue")
    }

    // java: n/a — field access `((NamespaceValue) ns).…`
    pub fn ns_data_mut(&mut self, ns: NsId) -> &mut NamespaceData {
        self.objects[ns.0]
            .ns_data_mut()
            .expect("asc: NsId always names a NamespaceValue")
    }

    /// `ns.getNamespaceKind()` for a namespace handle.
    // java: NamespaceValue.java:61 getNamespaceKind()
    pub fn ns_kind(&self, ns: NsId) -> NsKind {
        self.ns_data(ns).ns_kind
    }

    /// `ns.name` (the namespace URI) for a namespace handle.
    // java: n/a — field read `ObjectValue.name`
    pub fn ns_name(&self, ns: NsId) -> crate::idx::Atom {
        self.objects[ns.0].name
    }
}
