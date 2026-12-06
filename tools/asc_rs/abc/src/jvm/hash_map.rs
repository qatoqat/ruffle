// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! `JavaHashMap`/`JavaHashSet`: `java.util.HashMap`/`HashSet` with the exact
//! JDK 8–18 iteration order, for Java hash containers that are **iterated**
//! and keyed by value-hashed types (`String`, `Integer`, `Pair`; DESIGN.md
//! §2.7). Lookup-only maps use `idx::LookupMap`; identity-hashed iterated
//! ones use `IndexMap` + `// NONDET-IN-JAVA`.
//!
//! ORDERING: mirrors java.util.HashMap (JDK 8–18) `putVal`/`resize`/
//! `treeifyBin`/`removeNode`/`clear`; do not reorder.
//!
//! Emulated: the hash spread `h ^ (h >>> 16)`, power-of-two tables, the 0.75
//! load factor computed in `float`, the lazy first allocation, `tableSizeFor`,
//! the order-preserving lo/hi split on resize, appending to the bucket tail,
//! order-preserving removal, `clear()` keeping the table, and the resize that
//! `treeifyBin` does instead of treeifying while the table is shorter than 64.
//! Not emulated: tree bins (a bucket reaching 9 entries in a table of 64 or
//! more). That case panics instead of silently diverging.

use std::borrow::Borrow;
use std::fmt;

use super::{Utf16Units, Wtf8, Wtf8Buf, string_hash};

/// Java `hashCode()` for a key type.
pub trait JavaHash {
    fn java_hash(&self) -> i32;
}

impl JavaHash for str {
    fn java_hash(&self) -> i32 {
        string_hash(self)
    }
}

impl JavaHash for String {
    fn java_hash(&self) -> i32 {
        string_hash(self)
    }
}

impl JavaHash for Box<str> {
    fn java_hash(&self) -> i32 {
        string_hash(self)
    }
}

impl JavaHash for Wtf8 {
    fn java_hash(&self) -> i32 {
        string_hash(self)
    }
}

impl JavaHash for Wtf8Buf {
    fn java_hash(&self) -> i32 {
        string_hash(self)
    }
}

impl JavaHash for [u16] {
    fn java_hash(&self) -> i32 {
        self.utf16_units()
            .fold(0i32, |h, u| h.wrapping_mul(31).wrapping_add(u as i32))
    }
}

/// `Integer.hashCode()`.
impl JavaHash for i32 {
    fn java_hash(&self) -> i32 {
        *self
    }
}

/// `Long.hashCode()`: `(int)(value ^ (value >>> 32))`.
impl JavaHash for i64 {
    fn java_hash(&self) -> i32 {
        (*self ^ ((*self as u64) >> 32) as i64) as i32
    }
}

/// `Boolean.hashCode()`.
impl JavaHash for bool {
    fn java_hash(&self) -> i32 {
        if *self { 1231 } else { 1237 }
    }
}

impl<T: JavaHash + ?Sized> JavaHash for &T {
    fn java_hash(&self) -> i32 {
        (**self).java_hash()
    }
}

const DEFAULT_INITIAL_CAPACITY: usize = 16;
const MAXIMUM_CAPACITY: usize = 1 << 30;
const LOAD_FACTOR: f32 = 0.75;
const TREEIFY_THRESHOLD: usize = 8;
const MIN_TREEIFY_CAPACITY: usize = 64;
/// Java `Integer.MAX_VALUE` as a threshold.
const INT_MAX: usize = i32::MAX as usize;

/// `HashMap.hash(Object)`: spreads the high bits down.
fn spread(h: i32) -> i32 {
    h ^ ((h as u32) >> 16) as i32
}

/// `HashMap.tableSizeFor(int)`: the next power of two (minimum 1).
fn table_size_for(cap: usize) -> usize {
    cap.max(1).next_power_of_two().min(MAXIMUM_CAPACITY)
}

#[derive(Clone)]
struct Entry<K, V> {
    /// The spread hash, as Java's `Node.hash`.
    hash: i32,
    key: K,
    value: V,
}

/// `java.util.HashMap` with Java's iteration order. See the module docs.
#[derive(Clone)]
pub struct JavaHashMap<K, V> {
    /// Java's `table`; empty means `null` (not yet allocated). Each bucket keeps
    /// its linked-list order.
    table: Vec<Vec<Entry<K, V>>>,
    /// Java's `threshold`. Before the first allocation it holds the initial
    /// capacity (0 = default), as in Java.
    threshold: usize,
    len: usize,
}

impl<K: JavaHash + Eq, V> JavaHashMap<K, V> {
    /// `new HashMap<>()`.
    pub fn new() -> Self {
        Self {
            table: Vec::new(),
            threshold: 0,
            len: 0,
        }
    }

    /// `new HashMap<>(initialCapacity)`.
    pub fn with_capacity(initial_capacity: usize) -> Self {
        Self {
            table: Vec::new(),
            threshold: table_size_for(initial_capacity.min(MAXIMUM_CAPACITY)),
            len: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The current table length (0 before the first insertion).
    pub fn capacity(&self) -> usize {
        self.table.len()
    }

    fn bucket_of(&self, hash: i32) -> usize {
        (self.table.len() - 1) & (hash as u32 as usize)
    }

    fn find<Q>(&self, key: &Q) -> Option<(usize, usize)>
    where
        K: Borrow<Q>,
        Q: JavaHash + Eq + ?Sized,
    {
        if self.table.is_empty() {
            return None;
        }
        let hash = spread(key.java_hash());
        let b = self.bucket_of(hash);
        self.table[b]
            .iter()
            .position(|e| e.hash == hash && e.key.borrow() == key)
            .map(|i| (b, i))
    }

    // java: HashMap.java putVal(int, K, V, boolean onlyIfAbsent = false, boolean)
    /// `put(key, value)`: returns the previous value. An existing key keeps its
    /// position.
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        let hash = spread(key.java_hash());
        if self.table.is_empty() {
            self.resize();
        }
        let b = self.bucket_of(hash);
        let bucket = &mut self.table[b];
        if let Some(e) = bucket.iter_mut().find(|e| e.hash == hash && e.key == key) {
            return Some(std::mem::replace(&mut e.value, value));
        }
        let existing = bucket.len();
        bucket.push(Entry { hash, key, value });
        // Java: `binCount >= TREEIFY_THRESHOLD - 1` with binCount = existing - 1.
        if existing >= TREEIFY_THRESHOLD {
            self.treeify_bin();
        }
        self.len += 1;
        if self.len > self.threshold {
            self.resize();
        }
        None
    }

    // java: HashMap.java treeifyBin(Node[], int)
    fn treeify_bin(&mut self) {
        if self.table.len() < MIN_TREEIFY_CAPACITY {
            self.resize();
        } else {
            panic!(
                "asc: JavaHashMap bucket treeified (table {}); tree-bin order is not emulated",
                self.table.len()
            );
        }
    }

    // java: HashMap.java resize()
    fn resize(&mut self) {
        let old_cap = self.table.len();
        let old_thr = self.threshold;
        let mut new_cap;
        // 0 = "not computed yet", as Java's `newThr`.
        let mut new_thr = 0;
        if old_cap > 0 {
            if old_cap >= MAXIMUM_CAPACITY {
                self.threshold = INT_MAX;
                return;
            }
            new_cap = old_cap << 1;
            if new_cap < MAXIMUM_CAPACITY && old_cap >= DEFAULT_INITIAL_CAPACITY {
                new_thr = old_thr << 1;
            }
        } else if old_thr > 0 {
            new_cap = old_thr;
        } else {
            new_cap = DEFAULT_INITIAL_CAPACITY;
            new_thr = (LOAD_FACTOR * DEFAULT_INITIAL_CAPACITY as f32) as usize;
        }
        if new_thr == 0 {
            let ft = new_cap as f32 * LOAD_FACTOR;
            new_thr = if new_cap < MAXIMUM_CAPACITY && ft < MAXIMUM_CAPACITY as f32 {
                ft as usize
            } else {
                INT_MAX
            };
        }
        new_cap = new_cap.max(1);
        self.threshold = new_thr;

        let old = std::mem::take(&mut self.table);
        self.table = (0..new_cap).map(|_| Vec::new()).collect();
        for (j, bucket) in old.into_iter().enumerate() {
            // Split preserving relative order: `lo` stays at j, `hi` moves to j + old_cap.
            for e in bucket {
                let target = if (e.hash as u32 as usize) & old_cap == 0 {
                    j
                } else {
                    j + old_cap
                };
                self.table[target].push(e);
            }
        }
    }

    pub fn get<Q>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
        Q: JavaHash + Eq + ?Sized,
    {
        self.find(key).map(|(b, i)| &self.table[b][i].value)
    }

    pub fn get_mut<Q>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
        Q: JavaHash + Eq + ?Sized,
    {
        self.find(key).map(|(b, i)| &mut self.table[b][i].value)
    }

    pub fn contains_key<Q>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
        Q: JavaHash + Eq + ?Sized,
    {
        self.find(key).is_some()
    }

    // java: HashMap.java removeNode(int, Object, Object, boolean, boolean)
    /// `remove(key)`: unlinks the entry; the order of the others is unchanged
    /// and the table never shrinks.
    pub fn remove<Q>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
        Q: JavaHash + Eq + ?Sized,
    {
        let (b, i) = self.find(key)?;
        self.len -= 1;
        Some(self.table[b].remove(i).value)
    }

    /// Keeps the entries for which `keep` returns `true`, visiting in iteration
    /// order (like removing through Java's `Iterator.remove`).
    pub fn retain(&mut self, mut keep: impl FnMut(&K, &mut V) -> bool) {
        let mut removed = 0;
        for bucket in &mut self.table {
            bucket.retain_mut(|e| {
                let k = keep(&e.key, &mut e.value);
                if !k {
                    removed += 1;
                }
                k
            });
        }
        self.len -= removed;
    }

    // java: HashMap.java clear()
    /// `clear()`: empties every bucket but keeps the table length, as Java.
    pub fn clear(&mut self) {
        for bucket in &mut self.table {
            bucket.clear();
        }
        self.len = 0;
    }

    /// Entries in Java iteration order (`entrySet().iterator()`).
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> + Clone + '_ {
        self.table
            .iter()
            .flat_map(|b| b.iter().map(|e| (&e.key, &e.value)))
    }

    /// Entries in Java iteration order, with mutable values.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&K, &mut V)> + '_ {
        self.table
            .iter_mut()
            .flat_map(|b| b.iter_mut().map(|e| (&e.key, &mut e.value)))
    }

    /// Mutates every key in place, in iteration order, **keeping** its cached
    /// hash and its bucket.
    ///
    /// QUIRK: this is what Java does when code mutates the fields of a key
    /// that is already in a `HashMap`/`HashSet` (ScriptCompiler rewrites
    /// `Pair.i`/`Pair.where` after the topological sort, PORTING.md §1.2):
    /// `HashMap.Node.hash` is not recomputed, so later lookups of the new
    /// value hash to another bucket and miss, unless the key is unchanged.
    pub fn for_each_key_mut_keep_hash(&mut self, mut f: impl FnMut(&mut K)) {
        for bucket in &mut self.table {
            for e in bucket {
                f(&mut e.key);
            }
        }
    }

    /// Keys in Java iteration order (`keySet().iterator()`).
    pub fn keys(&self) -> impl Iterator<Item = &K> + Clone + '_ {
        self.iter().map(|(k, _)| k)
    }

    /// Values in Java iteration order (`values().iterator()`).
    pub fn values(&self) -> impl Iterator<Item = &V> + Clone + '_ {
        self.iter().map(|(_, v)| v)
    }
}

impl<K: JavaHash + Eq, V> Default for JavaHashMap<K, V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: JavaHash + Eq + fmt::Debug, V: fmt::Debug> fmt::Debug for JavaHashMap<K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

/// `java.util.HashSet` (a `HashMap<K, PRESENT>`) with Java's iteration order.
#[derive(Clone)]
pub struct JavaHashSet<K> {
    map: JavaHashMap<K, ()>,
}

impl<K: JavaHash + Eq> JavaHashSet<K> {
    /// `new HashSet<>()`.
    pub fn new() -> Self {
        Self {
            map: JavaHashMap::new(),
        }
    }

    /// `new HashSet<>(initialCapacity)`.
    pub fn with_capacity(initial_capacity: usize) -> Self {
        Self {
            map: JavaHashMap::with_capacity(initial_capacity),
        }
    }

    /// `new HashSet<>(collection)`: capacity `max((int)(size / .75f) + 1, 16)`,
    /// then `addAll` in the collection's order.
    pub fn from_collection<I>(items: I) -> Self
    where
        I: IntoIterator<Item = K>,
        I::IntoIter: ExactSizeIterator,
    {
        let items = items.into_iter();
        let cap = ((items.len() as f32 / 0.75f32) as usize + 1).max(16);
        let mut set = Self::with_capacity(cap);
        for k in items {
            set.insert(k);
        }
        set
    }

    /// `add(key)`: `true` if the key was not present.
    pub fn insert(&mut self, key: K) -> bool {
        self.map.insert(key, ()).is_none()
    }

    pub fn contains<Q>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
        Q: JavaHash + Eq + ?Sized,
    {
        self.map.contains_key(key)
    }

    pub fn remove<Q>(&mut self, key: &Q) -> bool
    where
        K: Borrow<Q>,
        Q: JavaHash + Eq + ?Sized,
    {
        self.map.remove(key).is_some()
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&K) -> bool) {
        self.map.retain(|k, _| keep(k));
    }

    pub fn clear(&mut self) {
        self.map.clear();
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn capacity(&self) -> usize {
        self.map.capacity()
    }

    /// Elements in Java iteration order.
    pub fn iter(&self) -> impl Iterator<Item = &K> + Clone + '_ {
        self.map.keys()
    }

    /// Mutates every element in place, keeping its cached hash and bucket
    /// (QUIRK, see [`JavaHashMap::for_each_key_mut_keep_hash`]).
    pub fn for_each_key_mut_keep_hash(&mut self, f: impl FnMut(&mut K)) {
        self.map.for_each_key_mut_keep_hash(f);
    }
}

impl<K: JavaHash + Eq> Default for JavaHashSet<K> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: JavaHash + Eq + fmt::Debug> fmt::Debug for JavaHashSet<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.iter()).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set_of(keys: &[i32]) -> JavaHashSet<i32> {
        let mut s = JavaHashSet::new();
        for &k in keys {
            s.insert(k);
        }
        s
    }

    fn order(s: &JavaHashSet<i32>) -> Vec<i32> {
        s.iter().copied().collect()
    }

    #[test]
    fn keys_mutated_in_place_keep_their_stale_hash() {
        // Java: a HashSet<Pair> whose element is mutated after insertion.
        let mut s = set_of(&[1, 2]);
        s.for_each_key_mut_keep_hash(|k| {
            if *k == 1 {
                *k = 18; // hashes to bucket 2 (18 & 15), where 2 is
            }
        });
        // The element stays in bucket 1 with hash 1: `contains(18)` looks in
        // bucket 2 and misses; iteration still yields it first.
        assert!(!s.contains(&18));
        assert!(!s.contains(&1));
        assert_eq!(order(&s), [18, 2]);
        // A new 18 goes to bucket 2 (after 2), and both stay.
        assert!(s.insert(18));
        assert_eq!(order(&s), [18, 2, 18]);
        // An unchanged key is still found.
        assert!(s.contains(&2));
    }

    #[test]
    fn hash_codes() {
        assert_eq!(true.java_hash(), 1231);
        assert_eq!(false.java_hash(), 1237);
        assert_eq!((-1i64).java_hash(), 0);
        assert_eq!((1i64 << 32).java_hash(), 1);
        assert_eq!("Aa".java_hash(), 2112);
    }

    #[test]
    fn bucket_order_then_insertion_order() {
        // Java: new HashSet<>() + add(100), add(1), add(17), add(33) prints [1, 17, 33, 100].
        assert_eq!(order(&set_of(&[100, 1, 17, 33])), [1, 17, 33, 100]);
        // Colliding strings stay in insertion order within their bucket.
        let mut s = JavaHashSet::new();
        for k in ["BB", "a", "Aa"] {
            s.insert(k.to_string());
        }
        assert_eq!(
            s.iter().map(String::as_str).collect::<Vec<_>>(),
            ["BB", "Aa", "a"]
        );
    }

    #[test]
    fn hash_is_spread() {
        // 65536 spreads to 0x10001, bucket 1 (after 1, inserted earlier).
        assert_eq!(order(&set_of(&[2, 1, 65536])), [1, 65536, 2]);
    }

    #[test]
    fn resize_splits_preserving_order() {
        // 13 entries > threshold 12: the table doubles to 32. Bucket 1 held
        // [33, 17, 1]; 17 moves to bucket 17, 33 and 1 stay in order.
        let mut keys = vec![33, 17, 1];
        keys.extend(2..=11);
        let s = set_of(&keys);
        assert_eq!(s.capacity(), 32);
        let mut expected = vec![33, 1];
        expected.extend(2..=11);
        expected.push(17);
        assert_eq!(order(&s), expected);
    }

    #[test]
    fn long_bucket_resizes_instead_of_treeifying() {
        // Nine keys in bucket 0 of a 16 table: treeifyBin resizes to 32 even
        // though the size (9) is below the threshold (12).
        let keys: Vec<i32> = (0..9).map(|i| i * 16).collect();
        let s = set_of(&keys);
        assert_eq!(s.capacity(), 32);
        assert_eq!(order(&s), [0, 32, 64, 96, 128, 16, 48, 80, 112]);
        // With eight keys nothing happens yet.
        let s = set_of(&keys[..8]);
        assert_eq!(s.capacity(), 16);
        assert_eq!(order(&s), [0, 16, 32, 48, 64, 80, 96, 112]);
    }

    #[test]
    #[should_panic(expected = "treeified")]
    fn tree_bins_are_refused() {
        let mut s = JavaHashSet::with_capacity(64);
        for i in 0..9 {
            s.insert(i * 64);
        }
    }

    #[test]
    fn remove_and_clear_keep_table() {
        let mut keys = vec![33, 17, 1];
        keys.extend(2..=11);
        let mut s = set_of(&keys);
        assert!(s.remove(&33));
        assert!(!s.remove(&33));
        assert_eq!(s.len(), 12);
        s.clear();
        assert!(s.is_empty());
        assert_eq!(s.capacity(), 32);
        // In a 32 table 17 and 1 land in different buckets; a fresh 16 table
        // would give [17, 1].
        s.insert(17);
        s.insert(1);
        assert_eq!(order(&s), [1, 17]);
    }

    #[test]
    fn put_existing_key_keeps_position() {
        let mut m = JavaHashMap::new();
        assert_eq!(m.insert(17, "a"), None);
        assert_eq!(m.insert(1, "b"), None);
        assert_eq!(m.insert(17, "c"), Some("a"));
        assert_eq!(m.iter().collect::<Vec<_>>(), [(&17, &"c"), (&1, &"b")]);
        assert_eq!(m.get(&1), Some(&"b"));
        assert_eq!(m.len(), 2);
    }

    #[test]
    fn small_initial_capacity() {
        // new HashMap<>(1): table 1, threshold 0 -> grows to 2 on the first put.
        let mut m = JavaHashMap::with_capacity(1);
        m.insert(3, ());
        assert_eq!(m.capacity(), 2);
        m.insert(2, ());
        assert_eq!(m.capacity(), 4);
        assert_eq!(m.keys().copied().collect::<Vec<_>>(), [2, 3]);
        let m: JavaHashMap<i32, ()> = JavaHashMap::with_capacity(0);
        assert_eq!(m.capacity(), 0);
    }

    #[test]
    fn from_collection_sizes_like_java() {
        // 13 elements: max((int)(13/.75f)+1, 16) = 18 -> table 32, so 17 and 1 split.
        let mut keys = vec![17, 1];
        keys.extend(100..111);
        let s = JavaHashSet::from_collection(keys);
        assert_eq!(s.capacity(), 32);
        assert_eq!(s.iter().take(2).copied().collect::<Vec<_>>(), [1, 100]);
    }
}
