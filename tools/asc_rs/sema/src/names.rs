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

use crate::idx::{Atom, Idx, Interner, LookupMap, NsSetId};
use crate::jvm::{JavaStr, Wtf8Buf};
use crate::namespace::{NsId, NsKind};
use crate::session::Sema;
use asc_syntax::token::TokenKind;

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
///
/// Java chains are prepended (Names.java:117–120 and the rehash in `grow`),
/// so a chain walk visits the entries of one `(name, kind)` **newest
/// first**, and `find` returns the newest match. Every lookup below walks
/// the per-key list backwards to keep that (PORTING.md §1.5).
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

    /// The entries of one `(name, kind)` in Java chain order (newest first).
    // java: n/a — walk of one Java hash chain, filtered on name and type
    fn chain(&self, name: Atom, ty: NameKind) -> impl Iterator<Item = usize> + '_ {
        self.index
            .get(&(name, ty))
            .into_iter()
            .flat_map(|ids| ids.iter().rev().map(|&i| i as usize))
    }

    /// Index of the entry for `(name, ty)` with any namespace (`find(name, ty)`).
    // java: Names.java:87 find(String, int)
    pub fn find(&self, name: Atom, ty: NameKind) -> Option<usize> {
        self.chain(name, ty).next()
    }

    /// Appends a new entry with slot `-1` (Java `enter`, which also links the
    /// hash chain).
    // java: Names.java:106 enter(String, ObjectValue, int, int)
    fn enter(&mut self, name: Atom, ns: NsId, ty: NameKind) -> usize {
        let id = self.entries.len();
        self.entries.push(NameEntry {
            name,
            kind: ty,
            ns,
            slot: -1,
        });
        let idx = u32::try_from(id).expect("asc: Names overflow");
        self.index
            .get_or_insert_with((name, ty), SmallVec::new)
            .push(idx);
        id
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
        match self.lookup(sema, name, ns, ty) {
            Some(id) => Some(id),
            None if enter => Some(self.enter(name, ns, ty)),
            None => None,
        }
    }

    /// The read-only part of `find(name, ns, type, enter)`.
    // java: Names.java:127 find(String, ObjectValue, int, boolean) (enter == false)
    fn lookup(&self, sema: &Sema, name: Atom, ns: NsId, ty: NameKind) -> Option<usize> {
        let (ns_name, ns_kind) = ns_key(sema, ns);
        self.chain(name, ty)
            .find(|&id| ns_key(sema, self.entries[id].ns) == (ns_name, ns_kind))
    }

    /// The private `put(name, ns, type)`: find or enter (the Java table growth
    /// has no observable effect).
    // java: Names.java:185 put(String, ObjectValue, int)
    fn put_entry(&mut self, sema: &Sema, name: Atom, ns: NsId, ty: NameKind) -> usize {
        self.find_in_ns(sema, name, ns, ty, true)
            .expect("asc: Names.find with enter always returns an id")
    }

    // java: Names.java:195 putMask(String, ObjectValue, int)
    pub fn put_mask(&mut self, sema: &Sema, name: Atom, ns: NsId, ty: NameKind) {
        self.put_entry(sema, name, ns, ty);
    }

    // java: Names.java:202 put(String, ObjectValue, int, int)
    pub fn put(&mut self, sema: &Sema, name: Atom, ns: NsId, ty: NameKind, slot: i32) {
        let id = self.put_entry(sema, name, ns, ty);
        self.entries[id].slot = slot;
    }

    /// The **newest** entry for `(name, ty)` has a slot other than `-1` (an
    /// older live entry under another namespace does not count).
    // java: Names.java:208 containsKey(String, int)
    pub fn contains_key(&self, name: Atom, ty: NameKind) -> bool {
        self.find(name, ty)
            .is_some_and(|id| self.entries[id].slot != -1)
    }

    /// The slot for `(name, ns, ty)`, or `-1`.
    // java: Names.java:221 get(String, ObjectValue, int)
    pub fn get(&self, sema: &Sema, name: Atom, ns: NsId, ty: NameKind) -> i32 {
        self.lookup(sema, name, ns, ty)
            .map_or(-1, |id| self.entries[id].slot)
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
        let mut map: BTreeMap<JavaStr<Wtf8Buf>, (Atom, Qualifiers)> = BTreeMap::new();
        for e in self.entries.iter().filter(|e| e.kind == ty) {
            let key = JavaStr(atoms.wtf8(e.name).to_owned());
            map.entry(key)
                .or_insert_with(|| (e.name, Qualifiers::new()))
                .1
                .put(sema, atoms, e.ns, e.slot);
        }
        map
    }

    /// Some entry for `(name, ty)`, even a removed one (slot `-1`).
    // java: Names.java:260 exist(String, int)
    pub fn exist(&self, name: Atom, ty: NameKind) -> bool {
        // Java NPEs on a table that never had a `put`; no caller reaches that.
        self.find(name, ty).is_some()
    }

    /// All `(namespace, slot)` for `(name, ty)` as `Qualifiers`; `None` if
    /// there is none (Java returns `null`).
    ///
    /// The entries are put newest first (chain order), so when two entries
    /// compare equal under `ObjectValueCompare` the **oldest** one's slot
    /// wins and the newest one's namespace is the key (`TreeMap.put`).
    // java: Names.java:276 get(String, int)
    pub fn get_qualifiers(
        &self,
        sema: &Sema,
        atoms: &Interner,
        name: Atom,
        ty: NameKind,
    ) -> Option<Qualifiers> {
        let mut q: Option<Qualifiers> = None;
        for id in self.chain(name, ty) {
            let e = self.entries[id];
            q.get_or_insert_with(Qualifiers::new)
                .put(sema, atoms, e.ns, e.slot);
        }
        q
    }

    // java: Names.java:308 putAll(Names)
    pub fn put_all(&mut self, sema: &Sema, names: &Names) {
        for e in &names.entries {
            self.put(sema, e.name, e.ns, e.kind, e.slot);
        }
    }

    // java: Names.java:316 containsKey(String, ObjectValue, int)
    pub fn contains_key_in_ns(&self, sema: &Sema, name: Atom, ns: NsId, ty: NameKind) -> bool {
        self.lookup(sema, name, ns, ty)
            .is_some_and(|id| self.entries[id].slot != -1)
    }

    /// `GET_TOKEN → Get`, `SET_TOKEN → Set`, `VAR_TOKEN → Var`, anything else
    /// `Method` (`kind` is a Java token int, see `crate::reference`).
    // java: Names.java:395 getTypeFromKind(int)
    pub fn get_type_from_kind(kind: i32) -> NameKind {
        match kind {
            k if k == TokenKind::Get as i32 => NameKind::Get,
            k if k == TokenKind::Set as i32 => NameKind::Set,
            k if k == TokenKind::Var as i32 => NameKind::Var,
            _ => NameKind::Method,
        }
    }
}

/// The lookup key of a namespace in `Names`: its current name and
/// `getNamespaceKind()`.
// java: n/a — the `namespace.name` / `getNamespaceKind()` pair Names.java:141-151 compares
fn ns_key(sema: &Sema, ns: NsId) -> (Atom, NsKind) {
    (sema.ns_name(ns), sema.ns_kind(ns))
}

// Not ported (representation details of the Java hash table, or field
// reads): `hash`, `isFull`, `capacity`, `newHashTable`, `growNames`, `grow`,
// `dump`, `EMPTY_NAMES` (an absent `Option<Names>`),
// `getName/getNamespace/getSlot/getType(int)` (`entries[i].name/ns/slot/kind`),
// and the profiling counters.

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
    pub fn put(&mut self, sema: &Sema, atoms: &Interner, ns: NsId, slot: i32) {
        match self
            .0
            .binary_search_by(|&(k, _)| qual_cmp(sema, atoms, k, ns))
        {
            Ok(i) => self.0[i].1 = slot,
            Err(i) => self.0.insert(i, (ns, slot)),
        }
    }

    /// `TreeMap.get(ns)`: the value of the key that compares equal to `ns`
    /// (same name and kind, not necessarily the same object).
    // java: n/a — TreeMap.get with Qualifiers.java's comparator
    pub fn get(&self, sema: &Sema, atoms: &Interner, ns: NsId) -> Option<i32> {
        self.0
            .binary_search_by(|&(k, _)| qual_cmp(sema, atoms, k, ns))
            .ok()
            .map(|i| self.0[i].1)
    }

    // java: n/a — TreeMap.clear()
    pub fn clear(&mut self) {
        self.0.clear();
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
    let mut result =
        crate::jvm::compare_to(atoms.wtf8(sema.ns_name(b)), atoms.wtf8(sema.ns_name(a)));
    if result == 0 {
        result += sema.ns_kind(b) as i32 - sema.ns_kind(a) as i32;
    }
    result.cmp(&0)
}

/// The keys of `quals` in order (`namespaces.clear(); push_back(each key)`).
// java: ObjectValue.java:65 NamespacesFromQualifiers(Qualifiers, Namespaces)
pub fn namespaces_from_qualifiers(quals: &Qualifiers) -> Vec<NsId> {
    quals.iter().map(|(ns, _)| ns).collect()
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

// java: n/a — the TreeMap key of a name
fn multiname_key(atoms: &Interner, name: Atom) -> JavaStr<Wtf8Buf> {
    JavaStr(atoms.wtf8(name).to_owned())
}

impl Multinames {
    // java: Multinames.java:36 Multinames()
    pub fn new() -> Self {
        Self::default()
    }

    /// `TreeMap.putAll`: every entry of `m`, replacing existing keys.
    // java: Multinames.java:43 putAll(Multinames)
    pub fn put_all(&mut self, m: &Multinames) {
        for (k, v) in &m.map {
            self.map.insert(k.clone(), v.clone());
        }
    }

    /// Returns the previous value (Java `TreeMap.put`).
    // java: Multinames.java:72 put(String, Namespaces)
    pub fn put(&mut self, atoms: &Interner, name: Atom, nss: Vec<NsId>) -> Option<Vec<NsId>> {
        self.map
            .insert(multiname_key(atoms, name), (name, nss))
            .map(|(_, old)| old)
    }

    // java: Multinames.java:100 get(Object)
    pub fn get(&self, atoms: &Interner, name: Atom) -> Option<&[NsId]> {
        self.map
            .get(&multiname_key(atoms, name))
            .map(|(_, nss)| nss.as_slice())
    }

    // java: Multinames.java:84 containsKey(Object)
    pub fn contains_key(&self, atoms: &Interner, name: Atom) -> bool {
        self.map.contains_key(&multiname_key(atoms, name))
    }

    // java: Multinames.java:77 remove(Object)
    pub fn remove(&mut self, atoms: &Interner, name: Atom) -> Option<Vec<NsId>> {
        self.map
            .remove(&multiname_key(atoms, name))
            .map(|(_, nss)| nss)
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
        self.intern(&[ns])
    }

    // java: NamespacesTable.java:55 intern(Namespaces)
    pub fn intern(&mut self, nss: &[NsId]) -> NsSetId {
        let i = match self.sets.get_index_of(nss) {
            Some(i) => i,
            None => self.sets.insert_full(nss.into()).0,
        };
        NsSetId::from_index(i)
    }

    /// The namespaces of an interned set (`getImmutableNamespaces()`).
    // java: n/a — dereference an interned Namespaces
    pub fn get(&self, id: NsSetId) -> &[NsId] {
        self.sets
            .get_index(id.index())
            .expect("asc: NsSetId from another NsSetTable")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A session-free fixture: an interner and a `Sema` to put namespaces in.
    fn fixture() -> (Interner, Sema) {
        let mut atoms = Interner::new();
        let sema = Sema::new(&mut atoms);
        (atoms, sema)
    }

    fn ns(sema: &mut Sema, atoms: &mut Interner, name: &str, kind: NsKind) -> NsId {
        let n = sema.new_namespace(kind);
        sema.objects[n.obj()].name = atoms.intern(name);
        n
    }

    #[test]
    fn qual_cmp_is_descending_utf16_then_descending_kind() {
        let (mut atoms, mut sema) = fixture();
        let a = ns(&mut sema, &mut atoms, "a", NsKind::Public);
        let b = ns(&mut sema, &mut atoms, "b", NsKind::Public);
        let a_priv = ns(&mut sema, &mut atoms, "a", NsKind::Private);
        let a2 = ns(&mut sema, &mut atoms, "a", NsKind::Public);
        // Descending by name: "b" sorts before "a".
        assert_eq!(qual_cmp(&sema, &atoms, b, a), Ordering::Less);
        assert_eq!(qual_cmp(&sema, &atoms, a, b), Ordering::Greater);
        // Same name: descending kind (Private = 2 before Public = 0).
        assert_eq!(qual_cmp(&sema, &atoms, a_priv, a), Ordering::Less);
        // Same name and kind: equal although distinct objects.
        assert_eq!(qual_cmp(&sema, &atoms, a, a2), Ordering::Equal);
    }

    #[test]
    fn qual_cmp_uses_utf16_order_not_code_points() {
        let (mut atoms, mut sema) = fixture();
        // U+1F600 is the surrogate pair D83D DE00; U+E000 (an API mark) is a
        // single unit E000. UTF-16 order: D83D < E000; code points: the reverse.
        let supp = ns(&mut sema, &mut atoms, "\u{1F600}", NsKind::Public);
        let mark = ns(&mut sema, &mut atoms, "\u{E000}", NsKind::Public);
        // Descending: the larger UTF-16 string (U+E000) comes first.
        assert_eq!(qual_cmp(&sema, &atoms, mark, supp), Ordering::Less);
        // Prefixes: "" < "x" ascending, so "x" first descending.
        let empty = ns(&mut sema, &mut atoms, "", NsKind::Public);
        let x = ns(&mut sema, &mut atoms, "x", NsKind::Public);
        assert_eq!(qual_cmp(&sema, &atoms, x, empty), Ordering::Less);
    }

    #[test]
    fn qualifiers_order_and_tree_map_put() {
        let (mut atoms, mut sema) = fixture();
        let a = ns(&mut sema, &mut atoms, "a", NsKind::Public);
        let c = ns(&mut sema, &mut atoms, "c", NsKind::Internal);
        let b = ns(&mut sema, &mut atoms, "b", NsKind::Public);
        let b_prot = ns(&mut sema, &mut atoms, "b", NsKind::Protected);
        let b2 = ns(&mut sema, &mut atoms, "b", NsKind::Public);
        let mut q = Qualifiers::new();
        for (n, s) in [(a, 1), (c, 2), (b, 3), (b_prot, 4)] {
            q.put(&sema, &atoms, n, s);
        }
        assert_eq!(q.0, vec![(c, 2), (b_prot, 4), (b, 3), (a, 1)]);
        // An equal key keeps the old key object and takes the new value.
        q.put(&sema, &atoms, b2, 9);
        assert_eq!(q.0, vec![(c, 2), (b_prot, 4), (b, 9), (a, 1)]);
        assert_eq!(q.get(&sema, &atoms, b2), Some(9));
        assert_eq!(namespaces_from_qualifiers(&q), vec![c, b_prot, b, a]);
    }

    #[test]
    fn names_iterate_in_insertion_order_and_dedupe_by_ns_name_and_kind() {
        let (mut atoms, mut sema) = fixture();
        let p1 = ns(&mut sema, &mut atoms, "", NsKind::Public);
        let p2 = ns(&mut sema, &mut atoms, "", NsKind::Public);
        let i = ns(&mut sema, &mut atoms, "", NsKind::Internal);
        let x = atoms.intern("x");
        let y = atoms.intern("y");
        let mut n = Names::new();
        n.put(&sema, y, p1, NameKind::Var, 5);
        n.put(&sema, x, p1, NameKind::Var, 1);
        n.put(&sema, x, i, NameKind::Var, 2);
        // Same name+kind and a *different* namespace object with the same
        // name and kind: updates the existing entry (not identity).
        n.put(&sema, x, p2, NameKind::Var, 3);
        n.put(&sema, x, p1, NameKind::Get, 4);
        let order: Vec<_> = n.iter().map(|e| (e.name, e.ns, e.kind, e.slot)).collect();
        assert_eq!(
            order,
            vec![
                (y, p1, NameKind::Var, 5),
                (x, p1, NameKind::Var, 3),
                (x, i, NameKind::Var, 2),
                (x, p1, NameKind::Get, 4),
            ]
        );
        assert_eq!(n.size(), 4);
        assert_eq!(n.get(&sema, x, p2, NameKind::Var), 3);
        assert_eq!(n.get(&sema, x, i, NameKind::Get), -1);
        assert!(n.contains_key_in_ns(&sema, x, i, NameKind::Var));
        assert!(!n.contains_key_in_ns(&sema, y, i, NameKind::Var));
    }

    #[test]
    fn names_lookup_reads_namespace_name_live() {
        let (mut atoms, mut sema) = fixture();
        let u = ns(&mut sema, &mut atoms, "__unresolved__ns__0", NsKind::Public);
        let real = ns(&mut sema, &mut atoms, "flash.events", NsKind::Public);
        let x = atoms.intern("x");
        let mut n = Names::new();
        n.put(&sema, x, u, NameKind::Var, 7);
        assert_eq!(n.get(&sema, x, real, NameKind::Var), -1);
        // Resolving the namespace renames the object in place.
        sema.objects[u.obj()].name = atoms.intern("flash.events");
        assert_eq!(n.get(&sema, x, real, NameKind::Var), 7);
    }

    #[test]
    fn remove_name_is_a_put_of_minus_one() {
        let (mut atoms, mut sema) = fixture();
        let p = ns(&mut sema, &mut atoms, "", NsKind::Public);
        let i = ns(&mut sema, &mut atoms, "", NsKind::Internal);
        let x = atoms.intern("x");
        let mut n = Names::new();
        n.put(&sema, x, p, NameKind::Method, 2);
        assert!(n.contains_key(x, NameKind::Method));
        // removeName: the entry stays (iteration still sees it) with slot -1.
        n.put(&sema, x, p, NameKind::Method, -1);
        assert_eq!(n.size(), 1);
        assert!(!n.contains_key(x, NameKind::Method));
        assert!(!n.contains_key_in_ns(&sema, x, p, NameKind::Method));
        assert!(n.exist(x, NameKind::Method));
        assert_eq!(n.get(&sema, x, p, NameKind::Method), -1);
        // Removing a name that was never there enters a dead entry.
        n.put(&sema, x, i, NameKind::Method, -1);
        assert_eq!(n.size(), 2);
        assert_eq!(n.entries[1].slot, -1);
        // put_mask enters with -1 and leaves existing slots alone.
        n.put(&sema, x, p, NameKind::Var, 8);
        n.put_mask(&sema, x, p, NameKind::Var);
        assert_eq!(n.get(&sema, x, p, NameKind::Var), 8);
        n.put_mask(&sema, x, i, NameKind::Var);
        assert_eq!(n.get(&sema, x, i, NameKind::Var), -1);
    }

    #[test]
    fn contains_key_looks_only_at_the_newest_entry() {
        let (mut atoms, mut sema) = fixture();
        let p = ns(&mut sema, &mut atoms, "", NsKind::Public);
        let i = ns(&mut sema, &mut atoms, "", NsKind::Internal);
        let x = atoms.intern("x");
        let mut n = Names::new();
        n.put(&sema, x, p, NameKind::Var, 1);
        n.put(&sema, x, i, NameKind::Var, -1);
        // Java `find(name, type)` returns the head of the chain: the newest.
        assert_eq!(n.find(x, NameKind::Var), Some(1));
        assert!(!n.contains_key(x, NameKind::Var));
        assert!(n.contains_key_in_ns(&sema, x, p, NameKind::Var));
    }

    #[test]
    fn get_qualifiers_collects_all_namespaces_in_comparator_order() {
        let (mut atoms, mut sema) = fixture();
        let p = ns(&mut sema, &mut atoms, "", NsKind::Public);
        let i = ns(&mut sema, &mut atoms, "Test.as$1", NsKind::Internal);
        let a3 = ns(
            &mut sema,
            &mut atoms,
            "http://adobe.com/AS3/2006/builtin",
            NsKind::Public,
        );
        let x = atoms.intern("x");
        let mut n = Names::new();
        assert_eq!(n.get_qualifiers(&sema, &atoms, x, NameKind::Method), None);
        n.put(&sema, x, p, NameKind::Method, 1);
        n.put(&sema, x, i, NameKind::Method, 2);
        n.put(&sema, x, a3, NameKind::Method, 3);
        n.put(&sema, x, p, NameKind::Get, 4);
        let q = n
            .get_qualifiers(&sema, &atoms, x, NameKind::Method)
            .expect("x is defined");
        assert_eq!(q.0, vec![(a3, 3), (i, 2), (p, 1)]);
        let es = n.entry_set(&sema, &atoms, NameKind::Method);
        assert_eq!(es.len(), 1);
        let (name, q2) = es.values().next().expect("one entry");
        assert_eq!((*name, q2), (x, &q));
    }

    #[test]
    fn get_qualifiers_with_equal_keys_keeps_the_oldest_slot() {
        // Two entries whose namespaces became equal under ObjectValueCompare
        // (possible after an UnresolvedNamespace is resolved).
        let (mut atoms, mut sema) = fixture();
        let p = ns(&mut sema, &mut atoms, "", NsKind::Public);
        let u = ns(&mut sema, &mut atoms, "u", NsKind::Public);
        let x = atoms.intern("x");
        let mut n = Names::new();
        n.put(&sema, x, p, NameKind::Var, 1);
        n.put(&sema, x, u, NameKind::Var, 2);
        sema.objects[u.obj()].name = Atom::EMPTY;
        let q = n
            .get_qualifiers(&sema, &atoms, x, NameKind::Var)
            .expect("x is defined");
        // Chain order is newest first: u is put first (key), then p's slot
        // replaces the value.
        assert_eq!(q.0, vec![(u, 1)]);
        // And lookups find the newest entry.
        assert_eq!(n.get(&sema, x, p, NameKind::Var), 2);
    }

    #[test]
    fn put_all_appends_in_source_order() {
        let (mut atoms, mut sema) = fixture();
        let p = ns(&mut sema, &mut atoms, "", NsKind::Public);
        let (x, y, z) = (atoms.intern("x"), atoms.intern("y"), atoms.intern("z"));
        let mut a = Names::new();
        a.put(&sema, z, p, NameKind::Var, 1);
        a.put(&sema, x, p, NameKind::Var, 2);
        let mut b = Names::new();
        b.put(&sema, y, p, NameKind::Var, 3);
        b.put(&sema, x, p, NameKind::Var, 4);
        a.put_all(&sema, &b);
        let order: Vec<_> = a.iter().map(|e| (e.name, e.slot)).collect();
        assert_eq!(order, vec![(z, 1), (x, 4), (y, 3)]);
    }

    #[test]
    fn type_from_kind() {
        assert_eq!(
            Names::get_type_from_kind(TokenKind::Get as i32),
            NameKind::Get
        );
        assert_eq!(
            Names::get_type_from_kind(TokenKind::Set as i32),
            NameKind::Set
        );
        assert_eq!(
            Names::get_type_from_kind(TokenKind::Var as i32),
            NameKind::Var
        );
        assert_eq!(
            Names::get_type_from_kind(TokenKind::Empty as i32),
            NameKind::Method
        );
        assert_eq!(Names::get_type_from_kind(0), NameKind::Method);
    }

    #[test]
    fn multinames_are_in_utf16_key_order() {
        let (mut atoms, mut sema) = fixture();
        let p = ns(&mut sema, &mut atoms, "", NsKind::Public);
        let i = ns(&mut sema, &mut atoms, "i", NsKind::Internal);
        let names = ["b", "a", "\u{1F600}", "\u{E000}", "B"].map(|s| atoms.intern(s));
        let mut m = Multinames::new();
        for &n in &names {
            assert_eq!(m.put(&atoms, n, vec![p]), None);
        }
        assert_eq!(m.put(&atoms, names[0], vec![i]), Some(vec![p]));
        let keys: Vec<&str> = m.iter().map(|(a, _)| atoms.str(a)).collect();
        assert_eq!(keys, vec!["B", "a", "b", "\u{1F600}", "\u{E000}"]);
        assert_eq!(m.get(&atoms, names[0]), Some(&[i][..]));
        assert!(m.contains_key(&atoms, names[1]));
        assert_eq!(m.remove(&atoms, names[1]), Some(vec![p]));
        assert!(!m.contains_key(&atoms, names[1]));
        let mut m2 = Multinames::new();
        m2.put(&atoms, names[0], vec![p]);
        m2.put_all(&m);
        assert_eq!(m2.len(), 4);
        assert_eq!(m2.get(&atoms, names[0]), Some(&[i][..]));
    }

    #[test]
    fn ns_set_table_interns_by_identity() {
        let (mut atoms, mut sema) = fixture();
        let p1 = ns(&mut sema, &mut atoms, "", NsKind::Public);
        let p2 = ns(&mut sema, &mut atoms, "", NsKind::Public);
        let mut t = NsSetTable::new();
        let s1 = t.intern(&[p1, p2]);
        let s2 = t.intern_single(p1);
        assert_ne!(s1, s2);
        assert_eq!(t.intern(&[p1, p2]), s1);
        assert_eq!(t.intern(&[p1]), s2);
        // Element order and identity matter (Namespaces.equals is == per element).
        assert_ne!(t.intern(&[p2, p1]), s1);
        assert_ne!(t.intern_single(p2), s2);
        assert_eq!(t.get(s1), &[p1, p2]);
        assert_eq!(t.get(s2), &[p1]);
    }
}
