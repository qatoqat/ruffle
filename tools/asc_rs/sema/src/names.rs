// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of Names.java, Qualifiers.java, Multinames.java, Namespaces.java, NamespacesTable.java
//!
//! ORDERING: mirrors Names.java (insertion order of the parallel arrays) and
//! Qualifiers.java (`TreeMap` with `ObjectValue.ObjectValueCompare`); do not
//! reorder. These decide trait order and qualifier order (DESIGN.md §0.4,
//! §2.12).
//!
//! `Namespaces` (an `ObjectList<ObjectValue>`) is a plain `Vec<NsId>` /
//! `&[NsId]`; interned sets (`NamespacesTable`) are [`NsSetId`]s in
//! [`NsSetTable`]. Owner of the bodies: WP D1.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use indexmap::IndexSet;
use smallvec::SmallVec;

use crate::idx::{Atom, Interner, LookupMap, NsSetId};
use crate::jvm::{JavaStr, Wtf8Buf};
use crate::namespace::NsId;
use crate::session::Sema;

/// The DESIGN.md name for a reference to an interned namespace set.
pub type NsSetRef = NsSetId;

/// `Names.GET_NAMES` … `LOCAL_METHOD_NAMES` (Java `byte type[]` values).
#[derive(Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
#[repr(u8)]
pub enum NameKind {
    Get = 0x0,
    Set = 0x1,
    Var = 0x2,
    Method = 0x3,
    LocalMethod = 0x4,
}

/// One row of the Java parallel arrays `name[]`, `namespace[]`, `type[]`,
/// `slot[]`.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct NameEntry {
    pub name: Atom,
    pub kind: NameKind,
    /// `namespace[i]`. Lookup compares this namespace's *current* name and
    /// kind (not its identity), read live from the arena: an
    /// `UnresolvedNamespace` changes both when it is resolved.
    pub ns: NsId,
    /// `slot[i]`; `-1` marks a removed name (`ObjectValue.removeName`).
    pub slot: i32,
}

/// Java `Names`: insertion-ordered names, looked up by
/// `(name, type, namespace name, namespace kind)` (Names.java:145–151).
///
/// The Java hash chains only speed up lookup, so `index` (by `(name, kind)`)
/// replaces them; iteration is over `entries` in insertion order.
#[derive(Clone, Debug, Default)]
pub struct Names {
    pub entries: Vec<NameEntry>,
    /// Indices into `entries` per `(name, kind)`, in insertion order.
    pub index: LookupMap<(Atom, NameKind), SmallVec<[u32; 2]>>,
}

impl Names {
    // java: Names.java:64 Names()
    pub fn new() -> Self {
        Self::default()
    }

    // java: Names.java:167 size()
    pub fn size(&self) -> usize {
        self.entries.len()
    }

    /// Entries in Java order (`for (int i = 0; (i = names.hasNext(i)) != -1; i++)`).
    // java: Names.java:430 hasNext(int)
    pub fn iter(&self) -> impl Iterator<Item = &NameEntry> + '_ {
        self.entries.iter()
    }

    /// Index of the entry for `(name, ty)` with any namespace (`find(name, ty)`).
    // java: Names.java:87 find(String, int)
    pub fn find(&self, name: Atom, ty: NameKind) -> Option<usize> {
        let _ = (name, ty);
        asc_abc::unported_panic!("Names.java:87 find(String, int)")
    }

    /// Index of the entry for `(name, ns name, ns kind, ty)`, appending a new
    /// entry with slot `-1` if `enter` and there is none.
    // java: Names.java:127 find(String, ObjectValue, int, boolean)
    pub fn find_in_ns(
        &mut self,
        sema: &Sema,
        name: Atom,
        ns: NsId,
        ty: NameKind,
        enter: bool,
    ) -> Option<usize> {
        let _ = (sema, name, ns, ty, enter);
        asc_abc::unported_panic!("Names.java:127 find(String, ObjectValue, int, boolean)")
    }

    // java: Names.java:195 putMask(String, ObjectValue, int)
    pub fn put_mask(&mut self, sema: &Sema, name: Atom, ns: NsId, ty: NameKind) {
        let _ = (sema, name, ns, ty);
        asc_abc::unported_panic!("Names.java:195 putMask(String, ObjectValue, int)")
    }

    // java: Names.java:202 put(String, ObjectValue, int, int)
    pub fn put(&mut self, sema: &Sema, name: Atom, ns: NsId, ty: NameKind, slot: i32) {
        let _ = (sema, name, ns, ty, slot);
        asc_abc::unported_panic!("Names.java:202 put(String, ObjectValue, int, int)")
    }

    /// Some entry for `(name, ty)` with a slot other than `-1`.
    // java: Names.java:208 containsKey(String, int)
    pub fn contains_key(&self, name: Atom, ty: NameKind) -> bool {
        let _ = (name, ty);
        asc_abc::unported_panic!("Names.java:208 containsKey(String, int)")
    }

    /// The slot for `(name, ns, ty)`, or `-1`.
    // java: Names.java:221 get(String, ObjectValue, int)
    pub fn get(&self, sema: &Sema, name: Atom, ns: NsId, ty: NameKind) -> i32 {
        let _ = (sema, name, ns, ty);
        asc_abc::unported_panic!("Names.java:221 get(String, ObjectValue, int)")
    }

    /// `TreeMap<String, Qualifiers>` of all entries of type `ty` (Java
    /// `String.compareTo` key order).
    // java: Names.java:233 entrySet(int)
    pub fn entry_set(
        &self,
        sema: &Sema,
        atoms: &Interner,
        ty: NameKind,
    ) -> BTreeMap<JavaStr<Wtf8Buf>, (Atom, Qualifiers)> {
        let _ = (sema, atoms, ty);
        asc_abc::unported_panic!("Names.java:233 entrySet(int)")
    }

    /// Some entry for `(name, ty)`, even a removed one (slot `-1`).
    // java: Names.java:260 exist(String, int)
    pub fn exist(&self, name: Atom, ty: NameKind) -> bool {
        let _ = (name, ty);
        asc_abc::unported_panic!("Names.java:260 exist(String, int)")
    }

    /// All `(namespace, slot)` for `(name, ty)` as `Qualifiers`; `None` if
    /// there is none (Java returns `null`).
    // java: Names.java:276 get(String, int)
    pub fn get_qualifiers(&self, sema: &Sema, name: Atom, ty: NameKind) -> Option<Qualifiers> {
        let _ = (sema, name, ty);
        asc_abc::unported_panic!("Names.java:276 get(String, int)")
    }

    // java: Names.java:308 putAll(Names)
    pub fn put_all(&mut self, sema: &Sema, names: &Names) {
        let _ = (sema, names);
        asc_abc::unported_panic!("Names.java:308 putAll(Names)")
    }

    // java: Names.java:316 containsKey(String, ObjectValue, int)
    pub fn contains_key_in_ns(&self, sema: &Sema, name: Atom, ns: NsId, ty: NameKind) -> bool {
        let _ = (sema, name, ns, ty);
        asc_abc::unported_panic!("Names.java:316 containsKey(String, ObjectValue, int)")
    }

    /// `GET_TOKEN → Get`, `SET_TOKEN → Set`, `VAR_TOKEN → Var`, anything else
    /// `Method` (`kind` is a Java token int, see `crate::reference`).
    // java: Names.java:395 getTypeFromKind(int)
    pub fn get_type_from_kind(kind: i32) -> NameKind {
        let _ = kind;
        asc_abc::unported_panic!("Names.java:395 getTypeFromKind(int)")
    }
}

// Not ported (representation details of the Java hash table, or field
// reads): `hash`, `enter`, `isFull`, `capacity`, the private `put(name, ns,
// type)`, `newHashTable`, `growNames`, `grow`, `dump`, `EMPTY_NAMES` (an
// absent `Option<Names>`), `getName/getNamespace/getSlot/getType(int)`
// (`entries[i].name/ns/slot/kind`), and the profiling counters.

/// Java `Qualifiers`: `TreeMap<ObjectValue, Integer>` ordered by
/// [`qual_cmp`]. Kept as a sorted `Vec`; a `put` whose namespace compares
/// equal to an existing key replaces the value and keeps the old key (Java
/// `TreeMap.put`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Qualifiers(pub Vec<(NsId, i32)>);

impl Qualifiers {
    // java: Qualifiers.java:31 Qualifiers()
    pub fn new() -> Self {
        Self::default()
    }

    /// `TreeMap.put(ns, slot)` under `ObjectValueCompare`.
    // java: n/a — TreeMap.put with Qualifiers.java's comparator
    pub fn put(&mut self, sema: &Sema, ns: NsId, slot: i32) {
        let _ = (sema, ns, slot);
        asc_abc::unported_panic!("Qualifiers.java TreeMap.put(ObjectValue, Integer)")
    }

    /// Keys and values in comparator order.
    // java: n/a — TreeMap.entrySet() iteration
    pub fn iter(&self) -> impl Iterator<Item = (NsId, i32)> + '_ {
        self.0.iter().copied()
    }

    // java: n/a — TreeMap.size()
    pub fn len(&self) -> usize {
        self.0.len()
    }

    // java: n/a — TreeMap.isEmpty()
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// `ObjectValue.ObjectValueCompare`: **descending** `String.compareTo` on the
/// namespace name, ties broken by **descending** namespace kind
/// (`o2.kind - o1.kind`). Same name, different kind: not equal.
// java: ObjectValue.java:956 ObjectValueCompare.compare(ObjectValue, ObjectValue)
pub fn qual_cmp(sema: &Sema, atoms: &Interner, a: NsId, b: NsId) -> Ordering {
    let _ = (sema, atoms, a, b);
    asc_abc::unported_panic!(
        "ObjectValue.java:956 ObjectValueCompare.compare(ObjectValue, ObjectValue)"
    )
}

/// The keys of `quals` in order (`namespaces.clear(); push_back(each key)`).
// java: ObjectValue.java:65 NamespacesFromQualifiers(Qualifiers, Namespaces)
pub fn namespaces_from_qualifiers(quals: &Qualifiers) -> Vec<NsId> {
    let _ = quals;
    asc_abc::unported_panic!("ObjectValue.java:65 NamespacesFromQualifiers(Qualifiers, Namespaces)")
}

/// Java `Multinames`: `TreeMap<String, Namespaces>` in `String.compareTo`
/// order. The Java copy-on-write `delegate` is an allocation optimisation
/// with no observable effect and is not ported; `putAll` copies.
#[derive(Clone, Debug, Default)]
pub struct Multinames {
    /// Key: the name (UTF-16 order); value: the interned name and its
    /// namespaces.
    pub map: BTreeMap<JavaStr<Wtf8Buf>, (Atom, Vec<NsId>)>,
}

impl Multinames {
    // java: Multinames.java:36 Multinames()
    pub fn new() -> Self {
        Self::default()
    }

    // java: Multinames.java:43 putAll(Multinames)
    pub fn put_all(&mut self, m: &Multinames) {
        let _ = m;
        asc_abc::unported_panic!("Multinames.java:43 putAll(Multinames)")
    }

    /// Returns the previous value (Java `TreeMap.put`).
    // java: Multinames.java:72 put(String, Namespaces)
    pub fn put(&mut self, atoms: &Interner, name: Atom, nss: Vec<NsId>) -> Option<Vec<NsId>> {
        let _ = (atoms, name, nss);
        asc_abc::unported_panic!("Multinames.java:72 put(String, Namespaces)")
    }

    // java: Multinames.java:100 get(Object)
    pub fn get(&self, atoms: &Interner, name: Atom) -> Option<&[NsId]> {
        let _ = (atoms, name);
        asc_abc::unported_panic!("Multinames.java:100 get(Object)")
    }

    // java: Multinames.java:84 containsKey(Object)
    pub fn contains_key(&self, atoms: &Interner, name: Atom) -> bool {
        let _ = (atoms, name);
        asc_abc::unported_panic!("Multinames.java:84 containsKey(Object)")
    }

    // java: Multinames.java:77 remove(Object)
    pub fn remove(&mut self, atoms: &Interner, name: Atom) -> Option<Vec<NsId>> {
        let _ = (atoms, name);
        asc_abc::unported_panic!("Multinames.java:77 remove(Object)")
    }

    /// Entries in key order (`entrySet()`).
    // java: Multinames.java:92 entrySet()
    pub fn iter(&self) -> impl Iterator<Item = (Atom, &[NsId])> + '_ {
        self.map.values().map(|(a, n)| (*a, n.as_slice()))
    }

    // java: Multinames.java:116 size()
    pub fn len(&self) -> usize {
        self.map.len()
    }

    // java: n/a — size() == 0
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    // java: Multinames.java:67 clear()
    pub fn clear(&mut self) {
        self.map.clear();
    }
}

/// Java `NamespacesTable` (`ContextStatics.internNamespaces`): interns
/// namespace lists by element-wise identity (`Namespaces.equals` compares
/// `ObjectValue.equals`, i.e. `==`).
#[derive(Clone, Debug, Default)]
pub struct NsSetTable {
    /// Interned sets; `NsSetId` is the 1-based position.
    pub sets: IndexSet<Box<[NsId]>>,
}

impl NsSetTable {
    // java: NamespacesTable.java:29 NamespacesTable()
    pub fn new() -> Self {
        Self::default()
    }

    /// `intern(ObjectValue ns)`: the set `[ns]`.
    // java: NamespacesTable.java:39 intern(ObjectValue)
    pub fn intern_single(&mut self, ns: NsId) -> NsSetId {
        let _ = ns;
        asc_abc::unported_panic!("NamespacesTable.java:39 intern(ObjectValue)")
    }

    // java: NamespacesTable.java:55 intern(Namespaces)
    pub fn intern(&mut self, nss: &[NsId]) -> NsSetId {
        let _ = nss;
        asc_abc::unported_panic!("NamespacesTable.java:55 intern(Namespaces)")
    }

    /// The namespaces of an interned set (`getImmutableNamespaces()`).
    // java: n/a — dereference an interned Namespaces
    pub fn get(&self, id: NsSetId) -> &[NsId] {
        let _ = id;
        asc_abc::unported_panic!("NamespacesTable: get interned set")
    }
}
