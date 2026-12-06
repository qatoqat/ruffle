// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Typed ids, `IndexVec`, the string interner, and lookup-only hash containers
//! (DESIGN.md §2.2). Frozen interface, owned by WP0a: changes go through the
//! integrator (DESIGN.md §4).
//!
//! Every arena in asc-rs is an append-only [`IndexVec`] addressed by a typed id.
//! Ids wrap a [`NonZeroU32`], so `Option<Id>` is four bytes and Java's `null`
//! costs nothing.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::num::NonZeroU32;
use std::ops::{Index, IndexMut};

use indexmap::{Equivalent, IndexSet};

use crate::jvm::Wtf8;

/// A typed index into an [`IndexVec`].
pub trait Idx: Copy + Eq + Ord + Hash + fmt::Debug {
    /// The id of the element at position `index` (0-based).
    fn from_index(index: usize) -> Self;
    /// The 0-based position this id addresses.
    fn index(self) -> usize;
}

/// Defines `NonZeroU32` id newtypes that implement [`Idx`].
///
/// The raw value is the 0-based index plus one, so the first element of an
/// arena gets raw value 1.
#[macro_export]
macro_rules! define_id {
    ($($(#[$attr:meta])* $vis:vis $name:ident;)*) => { $(
        $(#[$attr])*
        #[derive(Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
        $vis struct $name(::std::num::NonZeroU32);

        impl $name {
            /// Wraps a raw (1-based) value.
            #[inline]
            pub const fn from_raw(raw: ::std::num::NonZeroU32) -> Self {
                Self(raw)
            }

            /// The raw (1-based) value.
            #[inline]
            pub const fn raw(self) -> ::std::num::NonZeroU32 {
                self.0
            }
        }

        impl $crate::idx::Idx for $name {
            #[inline]
            fn from_index(index: usize) -> Self {
                u32::try_from(index)
                    .ok()
                    .and_then(|i| i.checked_add(1))
                    .and_then(::std::num::NonZeroU32::new)
                    .map(Self)
                    .expect(concat!("asc: ", stringify!($name), " overflow"))
            }

            #[inline]
            fn index(self) -> usize {
                (self.0.get() - 1) as usize
            }
        }

        impl ::std::fmt::Debug for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                write!(f, concat!(stringify!($name), "({})"), $crate::idx::Idx::index(*self))
            }
        }
    )* };
}

define_id! {
    /// An AST node (`asc_syntax::ast::Ast`).
    pub NodeId;
    /// A semantic object (`ObjectValue` and its subclasses).
    pub ObjId;
    /// A `Slot`.
    pub SlotId;
    /// A `ReferenceValue`.
    pub RefId;
    /// A `Builder`.
    pub BuilderId;
    /// A `TypeInfo`.
    pub TypeInfoId;
    /// An interned namespace set (`NamespacesTable`).
    pub NsSetId;
    /// A `MetaData`.
    pub MetaId;
    /// A flow-graph `Block`.
    pub BlockId;
    /// A source file of the session.
    pub FileId;
    /// An emitter unit (one per `ActionBlockEmitter`).
    pub UnitId;
    /// An interned string, see [`Interner`].
    pub Atom;
}

impl Atom {
    /// The empty string, interned first by [`Interner::new`].
    pub const EMPTY: Atom = Atom(NonZeroU32::MIN);
}

// ---------------------------------------------------------------------------
// IndexVec

/// A `Vec<T>` indexed by the typed id `I`.
pub struct IndexVec<I, T> {
    raw: Vec<T>,
    _marker: PhantomData<fn(I) -> I>,
}

impl<I: Idx, T> IndexVec<I, T> {
    #[inline]
    pub const fn new() -> Self {
        Self {
            raw: Vec::new(),
            _marker: PhantomData,
        }
    }

    #[inline]
    pub fn with_capacity(capacity: usize) -> Self {
        Self::from_vec(Vec::with_capacity(capacity))
    }

    #[inline]
    pub fn from_vec(raw: Vec<T>) -> Self {
        Self {
            raw,
            _marker: PhantomData,
        }
    }

    /// Appends `value` and returns its id.
    #[inline]
    pub fn push(&mut self, value: T) -> I {
        let id = self.next_id();
        self.raw.push(value);
        id
    }

    /// The id the next [`push`](Self::push) will return.
    #[inline]
    pub fn next_id(&self) -> I {
        I::from_index(self.raw.len())
    }

    /// The id of the last element, if any.
    #[inline]
    pub fn last_id(&self) -> Option<I> {
        self.raw.len().checked_sub(1).map(I::from_index)
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.raw.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.raw.is_empty()
    }

    #[inline]
    pub fn get(&self, id: I) -> Option<&T> {
        self.raw.get(id.index())
    }

    #[inline]
    pub fn get_mut(&mut self, id: I) -> Option<&mut T> {
        self.raw.get_mut(id.index())
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, T> {
        self.raw.iter()
    }

    #[inline]
    pub fn iter_mut(&mut self) -> std::slice::IterMut<'_, T> {
        self.raw.iter_mut()
    }

    /// Iterates `(id, &element)` pairs in id order.
    pub fn iter_enumerated(&self) -> impl DoubleEndedIterator<Item = (I, &T)> + ExactSizeIterator {
        self.raw
            .iter()
            .enumerate()
            .map(|(i, t)| (I::from_index(i), t))
    }

    /// Iterates `(id, &mut element)` pairs in id order.
    pub fn iter_enumerated_mut(
        &mut self,
    ) -> impl DoubleEndedIterator<Item = (I, &mut T)> + ExactSizeIterator {
        self.raw
            .iter_mut()
            .enumerate()
            .map(|(i, t)| (I::from_index(i), t))
    }

    /// Iterates every id in order.
    pub fn indices(&self) -> impl DoubleEndedIterator<Item = I> + ExactSizeIterator + use<I, T> {
        (0..self.raw.len()).map(I::from_index)
    }

    #[inline]
    pub fn as_slice(&self) -> &[T] {
        &self.raw
    }

    #[inline]
    pub fn into_vec(self) -> Vec<T> {
        self.raw
    }
}

impl<I: Idx, T> Index<I> for IndexVec<I, T> {
    type Output = T;

    #[inline]
    fn index(&self, id: I) -> &T {
        &self.raw[id.index()]
    }
}

impl<I: Idx, T> IndexMut<I> for IndexVec<I, T> {
    #[inline]
    fn index_mut(&mut self, id: I) -> &mut T {
        &mut self.raw[id.index()]
    }
}

impl<I: Idx, T> Default for IndexVec<I, T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<I, T: Clone> Clone for IndexVec<I, T> {
    fn clone(&self) -> Self {
        Self {
            raw: self.raw.clone(),
            _marker: PhantomData,
        }
    }
}

impl<I, T: PartialEq> PartialEq for IndexVec<I, T> {
    fn eq(&self, other: &Self) -> bool {
        self.raw == other.raw
    }
}

impl<I, T: Eq> Eq for IndexVec<I, T> {}

impl<I, T: fmt::Debug> fmt::Debug for IndexVec<I, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.raw.fmt(f)
    }
}

impl<I: Idx, T> FromIterator<T> for IndexVec<I, T> {
    fn from_iter<It: IntoIterator<Item = T>>(iter: It) -> Self {
        Self::from_vec(iter.into_iter().collect())
    }
}

impl<I: Idx, T> Extend<T> for IndexVec<I, T> {
    fn extend<It: IntoIterator<Item = T>>(&mut self, iter: It) {
        self.raw.extend(iter);
    }
}

impl<'a, I: Idx, T> IntoIterator for &'a IndexVec<I, T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.raw.iter()
    }
}

impl<'a, I: Idx, T> IntoIterator for &'a mut IndexVec<I, T> {
    type Item = &'a mut T;
    type IntoIter = std::slice::IterMut<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.raw.iter_mut()
    }
}

// ---------------------------------------------------------------------------
// Interner

/// An interned string. Valid UTF-8 is always stored as `Utf8`; only strings
/// holding a lone surrogate (from `\uD800`-style escapes) are stored as `Wtf8`,
/// together with a lossy UTF-8 rendering for [`Interner::str`]. That makes the
/// representation canonical, so equality and hashing of the raw bytes agree.
enum AtomStr {
    Utf8(Box<str>),
    Wtf8 { bytes: Box<[u8]>, lossy: Box<str> },
}

impl AtomStr {
    fn bytes(&self) -> &[u8] {
        match self {
            AtomStr::Utf8(s) => s.as_bytes(),
            AtomStr::Wtf8 { bytes, .. } => bytes,
        }
    }
}

impl PartialEq for AtomStr {
    fn eq(&self, other: &Self) -> bool {
        self.bytes() == other.bytes()
    }
}

impl Eq for AtomStr {}

impl Hash for AtomStr {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.bytes().hash(state);
    }
}

/// Borrowed lookup key; hashes exactly like [`AtomStr`].
#[derive(Hash)]
struct BytesKey<'a>(&'a [u8]);

impl Equivalent<AtomStr> for BytesKey<'_> {
    fn equivalent(&self, key: &AtomStr) -> bool {
        self.0 == key.bytes()
    }
}

/// The session-wide string interner. Java compares names with `==` after
/// `intern()`; in asc-rs [`Atom`] equality replaces both `==` and `equals`.
///
/// Strings are stored as WTF-8 so that lone surrogates survive until
/// [`crate::jvm::utf8_java`] encodes them (as `?`, like Java).
pub struct Interner {
    set: IndexSet<AtomStr>,
}

impl Interner {
    /// A new interner. The empty string is interned first, as [`Atom::EMPTY`].
    pub fn new() -> Self {
        let mut interner = Self {
            set: IndexSet::new(),
        };
        let empty = interner.intern("");
        debug_assert_eq!(empty, Atom::EMPTY);
        interner
    }

    /// Interns a UTF-8 string.
    pub fn intern(&mut self, s: &str) -> Atom {
        if let Some(i) = self.set.get_index_of(&BytesKey(s.as_bytes())) {
            return Atom::from_index(i);
        }
        let (i, _) = self.set.insert_full(AtomStr::Utf8(s.into()));
        Atom::from_index(i)
    }

    /// Interns a WTF-8 string (which may hold lone surrogates).
    pub fn intern_wtf8(&mut self, s: &Wtf8) -> Atom {
        match s.as_str() {
            Some(utf8) => self.intern(utf8),
            None => {
                if let Some(i) = self.set.get_index_of(&BytesKey(s.as_bytes())) {
                    return Atom::from_index(i);
                }
                let (i, _) = self.set.insert_full(AtomStr::Wtf8 {
                    bytes: s.as_bytes().into(),
                    lossy: s.to_string_lossy().into(),
                });
                Atom::from_index(i)
            }
        }
    }

    /// The atom for `s`, if it was interned.
    pub fn get(&self, s: &str) -> Option<Atom> {
        self.set
            .get_index_of(&BytesKey(s.as_bytes()))
            .map(Atom::from_index)
    }

    /// The string of `atom`. A lone surrogate reads as U+FFFD here; use
    /// [`Interner::wtf8`] wherever the exact Java string matters (comparison,
    /// hashing, encoding).
    pub fn str(&self, atom: Atom) -> &str {
        match &self.set[atom.index()] {
            AtomStr::Utf8(s) => s,
            AtomStr::Wtf8 { lossy, .. } => lossy,
        }
    }

    /// The exact (WTF-8) string of `atom`.
    pub fn wtf8(&self, atom: Atom) -> &Wtf8 {
        Wtf8::from_wtf8_bytes(self.set[atom.index()].bytes())
    }

    /// Number of distinct interned strings.
    pub fn len(&self) -> usize {
        self.set.len()
    }

    /// Never true: the empty string is always interned.
    pub fn is_empty(&self) -> bool {
        self.set.is_empty()
    }
}

impl Default for Interner {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for Interner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Interner")
            .field("len", &self.set.len())
            .finish()
    }
}

// ---------------------------------------------------------------------------
// Lookup-only hash containers

/// A `std` `HashMap` that can be queried but **not iterated**.
///
/// Zone F code (DESIGN.md §2.1) must never let `std` hash order reach the
/// output. Java `HashMap`s that are only used for lookups become this type;
/// iterated ones become [`crate::jvm::JavaHashMap`] (value-hashed keys) or
/// `IndexMap` (identity-hashed keys, `// NONDET-IN-JAVA`). See DESIGN.md §2.7.
/// `cargo xtask lint-asc` rejects bare `HashMap`/`HashSet` in Zone F files.
#[derive(Clone)]
pub struct LookupMap<K, V>(HashMap<K, V>);

impl<K: Hash + Eq, V> LookupMap<K, V> {
    pub fn new() -> Self {
        Self(HashMap::new())
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self(HashMap::with_capacity(capacity))
    }

    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        self.0.insert(key, value)
    }

    pub fn get<Q: Hash + Eq + ?Sized>(&self, key: &Q) -> Option<&V>
    where
        K: std::borrow::Borrow<Q>,
    {
        self.0.get(key)
    }

    pub fn get_mut<Q: Hash + Eq + ?Sized>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: std::borrow::Borrow<Q>,
    {
        self.0.get_mut(key)
    }

    pub fn contains_key<Q: Hash + Eq + ?Sized>(&self, key: &Q) -> bool
    where
        K: std::borrow::Borrow<Q>,
    {
        self.0.contains_key(key)
    }

    pub fn remove<Q: Hash + Eq + ?Sized>(&mut self, key: &Q) -> Option<V>
    where
        K: std::borrow::Borrow<Q>,
    {
        self.0.remove(key)
    }

    /// The value for `key`, inserting `default()` first if absent.
    pub fn get_or_insert_with(&mut self, key: K, default: impl FnOnce() -> V) -> &mut V {
        self.0.entry(key).or_insert_with(default)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

impl<K: Hash + Eq, V> Default for LookupMap<K, V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: fmt::Debug, V: fmt::Debug> fmt::Debug for LookupMap<K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Debug output is not compiler output; std order is fine here.
        self.0.fmt(f)
    }
}

/// A `std` `HashSet` that can be queried but **not iterated**. See [`LookupMap`].
#[derive(Clone)]
pub struct LookupSet<K>(HashSet<K>);

impl<K: Hash + Eq> LookupSet<K> {
    pub fn new() -> Self {
        Self(HashSet::new())
    }

    /// Adds `key`; returns `true` if it was not present (Java `Set.add`).
    pub fn insert(&mut self, key: K) -> bool {
        self.0.insert(key)
    }

    pub fn contains<Q: Hash + Eq + ?Sized>(&self, key: &Q) -> bool
    where
        K: std::borrow::Borrow<Q>,
    {
        self.0.contains(key)
    }

    pub fn remove<Q: Hash + Eq + ?Sized>(&mut self, key: &Q) -> bool
    where
        K: std::borrow::Borrow<Q>,
    {
        self.0.remove(key)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

impl<K: Hash + Eq> Default for LookupSet<K> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: fmt::Debug> fmt::Debug for LookupSet<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jvm::Wtf8Buf;

    #[test]
    fn ids_are_one_based_and_niche_optimised() {
        assert_eq!(std::mem::size_of::<Option<NodeId>>(), 4);
        let id = NodeId::from_index(0);
        assert_eq!(id.raw().get(), 1);
        assert_eq!(id.index(), 0);
        assert_eq!(format!("{id:?}"), "NodeId(0)");
    }

    #[test]
    fn index_vec_push_and_index() {
        let mut v: IndexVec<SlotId, &str> = IndexVec::new();
        assert_eq!(v.last_id(), None);
        let a = v.push("a");
        let b = v.push("b");
        assert_eq!((a.index(), b.index()), (0, 1));
        assert_eq!(v[b], "b");
        v[a] = "A";
        assert_eq!(v.get(a), Some(&"A"));
        assert_eq!(v.get(SlotId::from_index(2)), None);
        assert_eq!(v.last_id(), Some(b));
        let pairs: Vec<_> = v.iter_enumerated().map(|(i, s)| (i.index(), *s)).collect();
        assert_eq!(pairs, [(0, "A"), (1, "b")]);
        assert_eq!(v.indices().collect::<Vec<_>>(), [a, b]);
    }

    #[test]
    fn interner_dedups_and_keeps_empty_first() {
        let mut i = Interner::new();
        assert_eq!(i.str(Atom::EMPTY), "");
        let a = i.intern("foo");
        let b = i.intern("bar");
        assert_ne!(a, b);
        assert_eq!(i.intern("foo"), a);
        assert_eq!(i.get("bar"), Some(b));
        assert_eq!(i.get("baz"), None);
        assert_eq!(i.str(a), "foo");
        assert_eq!(i.intern(""), Atom::EMPTY);
    }

    #[test]
    fn interner_keeps_lone_surrogates() {
        let mut i = Interner::new();
        let mut s = Wtf8Buf::new();
        s.push_str("a");
        s.push_code_unit(0xD800);
        let a = i.intern_wtf8(&s);
        assert_eq!(i.wtf8(a), &*s);
        assert_eq!(i.str(a), "a\u{FFFD}");
        // The lossy rendering is a different string.
        assert_ne!(i.intern("a\u{FFFD}"), a);
        assert_eq!(i.intern_wtf8(&s), a);
        // Valid UTF-8 through the WTF-8 path is the same atom.
        let foo = i.intern("foo");
        assert_eq!(i.intern_wtf8(Wtf8::new("foo")), foo);
    }

    #[test]
    fn lookup_map_basics() {
        let mut m = LookupMap::new();
        assert_eq!(m.insert("k".to_string(), 1), None);
        assert_eq!(m.get("k"), Some(&1));
        *m.get_or_insert_with("j".to_string(), || 5) += 1;
        assert_eq!(m.get("j"), Some(&6));
        assert_eq!(m.len(), 2);
        let mut s = LookupSet::new();
        assert!(s.insert(3));
        assert!(!s.insert(3));
        assert!(s.contains(&3));
    }
}
