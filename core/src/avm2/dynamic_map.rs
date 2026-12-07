use crate::avm2::Value;
use crate::avm2::object::Object;
use crate::string::AvmString;
use fnv::FnvBuildHasher;
use gc_arena::collect::Trace;
use gc_arena::{Collect, Gc, GcWeak, Mutation};
use hashbrown::HashTable;
use hashbrown::hash_table::Entry;
use std::alloc::Layout;
use std::cell::Cell;
use std::fmt::Debug;
use std::hash::{BuildHasher, Hash};
use std::marker::PhantomData;
use std::ptr::NonNull;

#[derive(Debug, Collect, Copy, Clone)]
#[collect(no_drop)]
pub struct DynamicProperty<V> {
    pub value: V,
    pub enumerable: bool,
}

#[derive(Eq, PartialEq, Hash, Copy, Clone, Collect)]
#[collect(no_drop)]
pub enum DynamicKey<'gc> {
    String(AvmString<'gc>),
    // When the name parses as a non-negative integer, we use that integer as the key
    // See `ScriptObject::get_property_local` and `ScriptObject::set_property_local`.
    // This is observable when iterating over the object keys, as the key
    // can be `number`
    Uint(u32),
    Object(Object<'gc>),
}

/// A HashMap designed for dynamic properties on an object.
///
/// Uses `HashTable` directly to expose stable bucket indices, which are
/// needed for correct iteration when entries are added or removed mid-iteration.
///
/// The hash table holds only a u32 index per bucket; the (key, value) entries themselves are
/// packed in one array of exactly-sized capacity (`cap_for(len)`). Hashbrown places items by
/// hash, insertion/removal history and bucket count only, and picks the same bucket counts for
/// 4-byte items as for the 32-byte entries it held before, so buckets - and with them
/// enumeration order - are unchanged; empty buckets cost 5 bytes instead of 33.
///
/// The few keys made non-enumerable are kept in a side set, so an entry is just (key, value).
pub struct DynamicMap<K, V> {
    table: HashTable<u32>,
    /// `cap_for(table.len())` slots; the first `table.len()` are initialized. Dangling when
    /// that capacity is 0.
    entries: NonNull<(K, V)>,
    /// Keys present in `table` that are not enumerable.
    hidden: Option<Box<hashbrown::HashSet<K, FnvBuildHasher>>>,
    hasher: FnvBuildHasher,
    // The last index that was given back to flash
    public_index: Cell<u32>,
    // The actual bucket index that represents where an item is in the table
    real_index: Cell<u32>,
}

/// Entry-array capacity for `len` entries: exact up to 8, then rounded up to an eighth of the
/// next power of two (at most 12.5% slack, and amortized O(1) growth).
fn cap_for(len: usize) -> usize {
    if len <= 8 {
        len
    } else {
        let step = len.next_power_of_two() / 8;
        len.div_ceil(step) * step
    }
}

/// Moves the first `len` entries into a new array of `new_cap` slots and frees the old one
/// (`old_cap` slots).
fn realloc_entries<T>(entries: &mut NonNull<T>, len: usize, old_cap: usize, new_cap: usize) {
    debug_assert!(len <= old_cap && len <= new_cap);
    let new = alloc_entries::<T>(new_cap);
    // SAFETY: both arrays hold at least `len` slots and are distinct allocations.
    unsafe { std::ptr::copy_nonoverlapping(entries.as_ptr(), new.as_ptr(), len) };
    // SAFETY: `entries` was allocated by `alloc_entries(old_cap)`.
    unsafe { free_entries(*entries, old_cap) };
    *entries = new;
}

fn alloc_entries<T>(cap: usize) -> NonNull<T> {
    let layout = Layout::array::<T>(cap).expect("DynamicMap too large");
    if layout.size() == 0 {
        return NonNull::dangling();
    }
    // SAFETY: the layout has a non-zero size.
    let ptr = unsafe { std::alloc::alloc(layout) } as *mut T;
    NonNull::new(ptr).unwrap_or_else(|| std::alloc::handle_alloc_error(layout))
}

/// SAFETY: `ptr` must come from `alloc_entries::<T>(cap)` and not have been freed.
unsafe fn free_entries<T>(ptr: NonNull<T>, cap: usize) {
    let layout = Layout::array::<T>(cap).expect("DynamicMap too large");
    if layout.size() != 0 {
        // SAFETY: allocated with this layout (see the function's contract).
        unsafe { std::alloc::dealloc(ptr.as_ptr() as *mut u8, layout) };
    }
}

impl<K, V> Drop for DynamicMap<K, V> {
    fn drop(&mut self) {
        // Entries are only ever Copy types (every inserting method requires it), so there
        // is nothing to drop in them.
        // SAFETY: the entry array always has `cap_for(table.len())` slots.
        unsafe { free_entries(self.entries, cap_for(self.table.len())) };
    }
}

unsafe impl<'gc, K: Collect<'gc>, V: Collect<'gc>> Collect<'gc> for DynamicMap<K, V> {
    const NEEDS_TRACE: bool = K::NEEDS_TRACE || V::NEEDS_TRACE;

    fn trace<C: Trace<'gc>>(&self, cc: &mut C) {
        for (k, v) in self.entries() {
            cc.trace(k);
            cc.trace(v);
        }
        cc.trace(&self.hidden);
    }
}

impl<K: Copy, V: Copy> Clone for DynamicMap<K, V> {
    fn clone(&self) -> Self {
        let len = self.table.len();
        let entries = alloc_entries::<(K, V)>(cap_for(len));
        // SAFETY: the new array has `cap_for(len)` >= `len` slots.
        unsafe { std::ptr::copy_nonoverlapping(self.entries.as_ptr(), entries.as_ptr(), len) };
        Self {
            table: self.table.clone(),
            entries,
            hidden: self.hidden.clone(),
            hasher: self.hasher.clone(),
            public_index: self.public_index.clone(),
            real_index: self.real_index.clone(),
        }
    }
}

impl<K: Debug, V: Debug> Debug for DynamicMap<K, V> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_map()
            .entries(self.entries().iter().map(|(k, v)| (k, v)))
            .finish()
    }
}

impl<K: Eq + Hash + Copy, V: Copy> Default for DynamicMap<K, V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K, V> DynamicMap<K, V> {
    /// The initialized entries, in insertion-slot order (not enumeration order).
    #[inline]
    fn entries(&self) -> &[(K, V)] {
        // SAFETY: the first `table.len()` slots are initialized.
        unsafe { std::slice::from_raw_parts(self.entries.as_ptr(), self.table.len()) }
    }
}

impl<K: Eq + Hash + Copy, V: Copy> DynamicMap<K, V> {
    fn hash_key(&self, key: &K) -> u64 {
        self.hasher.hash_one(key)
    }

    pub fn new() -> Self {
        Self {
            table: HashTable::new(),
            entries: NonNull::dangling(),
            hidden: None,
            hasher: FnvBuildHasher::default(),
            public_index: Cell::new(0),
            real_index: Cell::new(0),
        }
    }

    /// The entry in hash bucket `bucket`, if that bucket is full.
    #[inline]
    fn bucket(&self, bucket: usize) -> Option<&(K, V)> {
        let entries = self.entries();
        self.table.get_bucket(bucket).map(|&i| &entries[i as usize])
    }

    fn is_enumerable(&self, key: &K) -> bool {
        !self.hidden.as_ref().is_some_and(|h| h.contains(key))
    }

    fn property(&self, key: &K, value: V) -> DynamicProperty<V> {
        DynamicProperty {
            value,
            enumerable: self.is_enumerable(key),
        }
    }

    pub fn get(&self, key: &K) -> Option<DynamicProperty<V>> {
        let hash = self.hash_key(key);
        let entries = self.entries();

        self.table
            .find(hash, |&i| entries[i as usize].0 == *key)
            .map(|&i| {
                let (k, v) = &entries[i as usize];
                self.property(k, *v)
            })
    }

    /// The value of `key`, without looking up whether it is enumerable.
    pub fn get_value(&self, key: &K) -> Option<V> {
        let hash = self.hash_key(key);
        let entries = self.entries();

        self.table
            .find(hash, |&i| entries[i as usize].0 == *key)
            .map(|&i| entries[i as usize].1)
    }

    pub fn contains_key(&self, key: &K) -> bool {
        let hash = self.hash_key(key);
        let entries = self.entries();

        self.table
            .find(hash, |&i| entries[i as usize].0 == *key)
            .is_some()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&K, DynamicProperty<V>)> {
        let entries = self.entries();
        self.table.iter().map(move |&i| {
            let (k, v) = &entries[i as usize];
            (k, self.property(k, *v))
        })
    }

    #[allow(dead_code)]
    pub fn keys(&self) -> impl Iterator<Item = &K> {
        let entries = self.entries();
        self.table.iter().map(move |&i| &entries[i as usize].0)
    }

    pub fn len(&self) -> usize {
        self.table.len()
    }

    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.table.is_empty()
    }

    pub fn insert(&mut self, key: K, new_value: V) {
        let hash = self.hash_key(&key);
        let len = self.table.len();
        // SAFETY: the first `len` slots are initialized; the slice is only used by the
        // `entry` closures, before the array is touched below.
        let entries: &[(K, V)] = unsafe { std::slice::from_raw_parts(self.entries.as_ptr(), len) };
        let hasher = &self.hasher;

        match self.table.entry(
            hash,
            |&i| entries[i as usize].0 == key,
            |&i| hasher.hash_one(&entries[i as usize].0),
        ) {
            Entry::Occupied(occupied) => {
                // NOTE: When inserting a new value into an already-occupied entry,
                // the value of the `enumerable` field isn't reset to `true`
                let i = *occupied.get() as usize;
                // SAFETY: `i` < `len`, an initialized slot.
                unsafe { (*self.entries.as_ptr().add(i)).1 = new_value };
            }
            Entry::Vacant(vacant) => {
                // A new property is enumerable (`hidden` only holds keys in the table).
                let cap = cap_for(len);
                if len == cap {
                    realloc_entries(&mut self.entries, len, cap, cap_for(len + 1));
                }
                // SAFETY: the array now has `cap_for(len + 1)` > `len` slots.
                unsafe { self.entries.as_ptr().add(len).write((key, new_value)) };
                vacant.insert(len as u32);
            }
        }
    }

    pub fn remove(&mut self, key: &K) -> Option<DynamicProperty<V>> {
        let hash = self.hash_key(key);
        let len = self.table.len();
        // SAFETY: as in `insert`; used only by the `find_entry` closure.
        let entries: &[(K, V)] = unsafe { std::slice::from_raw_parts(self.entries.as_ptr(), len) };

        match self
            .table
            .find_entry(hash, |&i| entries[i as usize].0 == *key)
        {
            Ok(occupied) => {
                let (i, _) = occupied.remove();
                let i = i as usize;
                let last = len - 1;
                let base = self.entries.as_ptr();
                // SAFETY: `i` and `last` are initialized slots (< `len`).
                let (k, value) = unsafe { base.add(i).read() };
                if i != last {
                    // Keep the entries packed: the last one fills the hole, and its bucket
                    // (which stays where it is) is pointed at the new slot.
                    // SAFETY: as above.
                    let moved = unsafe { base.add(last).read() };
                    unsafe { base.add(i).write(moved) };
                    let moved_hash = self.hasher.hash_one(&moved.0);
                    *self
                        .table
                        .find_mut(moved_hash, |&j| j as usize == last)
                        .expect("DynamicMap entry missing from its table") = i as u32;
                }
                let (old_cap, new_cap) = (cap_for(len), cap_for(last));
                if new_cap != old_cap {
                    realloc_entries(&mut self.entries, last, old_cap, new_cap);
                }

                let enumerable = match &mut self.hidden {
                    Some(hidden) => !hidden.remove(&k),
                    None => true,
                };
                if self.hidden.as_ref().is_some_and(|h| h.is_empty()) {
                    self.hidden = None;
                }
                Some(DynamicProperty { value, enumerable })
            }
            Err(_) => None,
        }
    }

    pub fn next(&self, index: usize) -> Option<usize> {
        enum_next(self, index)
    }

    pub fn pair_at(&self, index: usize) -> Option<(&K, DynamicProperty<V>)> {
        enum_pair_at(self, index)
    }

    #[allow(dead_code)]
    pub fn key_at(&self, index: usize) -> Option<&K> {
        self.pair_at(index).map(|(k, _)| k)
    }

    #[allow(dead_code)]
    pub fn value_at(&self, index: usize) -> Option<V> {
        self.pair_at(index).map(|(_, p)| p.value)
    }

    pub fn set_enumerable(&mut self, key: &K, enumerable: bool) {
        let hash = self.hash_key(key);

        let entries = self.entries();
        if let Some(&i) = self.table.find(hash, |&i| entries[i as usize].0 == *key) {
            let k = entries[i as usize].0;
            if enumerable {
                if let Some(hidden) = &mut self.hidden {
                    hidden.remove(&k);
                    if hidden.is_empty() {
                        self.hidden = None;
                    }
                }
            } else {
                self.hidden.get_or_insert_default().insert(k);
            }
        }
    }
}

impl<K: Eq + Hash + Copy, V: Copy> DynamicMap<K, V> {
    /// A map whose hash table is `table` (holding indices `0..entries.len()`), with
    /// `entries` as its packed entries, all enumerable.
    fn from_parts(
        table: HashTable<u32>,
        entries: impl ExactSizeIterator<Item = (K, V)>,
        public_index: u32,
        real_index: u32,
    ) -> Self {
        let len = table.len();
        debug_assert_eq!(entries.len(), len);
        let ptr = alloc_entries::<(K, V)>(cap_for(len));
        for (i, entry) in entries.take(len).enumerate() {
            // SAFETY: the array has `cap_for(len)` >= `len` slots.
            unsafe { ptr.as_ptr().add(i).write(entry) };
        }
        Self {
            table,
            entries: ptr,
            hidden: None,
            hasher: FnvBuildHasher::default(),
            public_index: Cell::new(public_index),
            real_index: Cell::new(real_index),
        }
    }
}

/// What the Flash-style enumeration (`next`/`pair_at`) needs of a map: its hash buckets, in
/// bucket order, and the per-object cursor cells.
trait BucketView<K, V> {
    fn num_buckets(&self) -> usize;
    fn has_entries(&self) -> bool;
    /// The entry in bucket `bucket` with its enumerability, if that bucket is full.
    fn bucket_prop(&self, bucket: usize) -> Option<(&K, DynamicProperty<V>)>;
    fn public_index(&self) -> &Cell<u32>;
    fn real_index(&self) -> &Cell<u32>;
}

impl<K: Eq + Hash + Copy, V: Copy> BucketView<K, V> for DynamicMap<K, V> {
    #[inline]
    fn num_buckets(&self) -> usize {
        self.table.num_buckets()
    }
    #[inline]
    fn has_entries(&self) -> bool {
        !self.table.is_empty()
    }
    #[inline]
    fn bucket_prop(&self, bucket: usize) -> Option<(&K, DynamicProperty<V>)> {
        self.bucket(bucket).map(|(k, v)| (k, self.property(k, *v)))
    }
    fn public_index(&self) -> &Cell<u32> {
        &self.public_index
    }
    fn real_index(&self) -> &Cell<u32> {
        &self.real_index
    }
}

/// Gets the bucket index from the current public index.
/// Returns `None` if the index is out of bounds.
fn enum_public_to_real_index<K, V, B: BucketView<K, V> + ?Sized>(
    map: &B,
    index: usize,
) -> Option<usize> {
    let mut count = 0;
    let num_buckets = map.num_buckets();

    for i in 0..num_buckets {
        if let Some((_, prop)) = map.bucket_prop(i)
            && prop.enumerable
        {
            count += 1;

            if count >= index {
                return Some(i);
            }
        }
    }

    None
}

// NOTE: Per the docs on `HashTable::find_bucket_index`, bucket indices are
// "only meaningful as long as the table is not resized and no entries are
// added or removed". The current implementation uses tombstones and never
// moves elements, so indices of other entries are preserved on removal in
// practice, but this is not a guaranteed API contract and should not be
// relied on long-term.
// https://docs.rs/hashbrown/0.16.1/hashbrown/struct.HashTable.html#method.find_bucket_index
fn enum_next<K, V, B: BucketView<K, V> + ?Sized>(map: &B, index: usize) -> Option<usize> {
    let public_index = map.public_index();
    let real_index = map.real_index();
    // Start iteration from the beginning
    if index == 0 {
        if let Some(real) = enum_public_to_real_index(map, 1) {
            real_index.set(real as u32);
            public_index.set(1);
            return Some(1);
        } else {
            public_index.set(0);
            real_index.set(0);
            return None;
        }
    }
    // If the public index is zero than this is the first time this is being enumerated,
    // if index != public_index, then we are enumerating twice OR we mutated while enumerating.
    //
    // Regardless of the reason, we just need to sync the supplied index to the real index.
    if public_index.get() == 0 || index != public_index.get() as usize {
        if let Some(real) = enum_public_to_real_index(map, index) {
            // Pick up where we left off in the iteration
            // See https://github.com/adobe/avmplus/blob/858d034a3bd3a54d9b70909386435cf4aec81d21/core/avmplusHashtable.cpp#L395
            real_index.set(real as u32);
            public_index.set(index as u32);
        } else {
            public_index.set(0);
            real_index.set(0);
            return None;
        }
    }

    let real = real_index.get() as usize + 1;
    let num_buckets = map.num_buckets();

    if map.has_entries() && real < num_buckets {
        for i in real..num_buckets {
            if let Some((_, prop)) = map.bucket_prop(i)
                && prop.enumerable
            {
                real_index.set(i as u32);
                public_index.set(public_index.get() + 1);
                return Some(public_index.get() as usize);
            }
        }
    }

    None
}

fn enum_pair_at<K, V, B: BucketView<K, V> + ?Sized>(
    map: &B,
    index: usize,
) -> Option<(&K, DynamicProperty<V>)> {
    let public_index = map.public_index().get() as usize;
    let real_index = if public_index == 0 || public_index != index {
        enum_public_to_real_index(map, index)?
    } else {
        map.real_index().get() as usize
    };

    map.bucket_prop(real_index)
}

// ---------------------------------------------------------------------------------------------
// Shared key layouts
// ---------------------------------------------------------------------------------------------

/// Objects with at most this many dynamic properties can share a key layout.
const MAX_SHARED_KEYS: usize = 16;

/// The keys of an object's dynamic properties, in insertion order, with the hash table (bucket
/// placement) that a `DynamicMap` given exactly these insertions would have.
///
/// AS3 objects that receive the same keys in the same order (records decoded from JSON, AMF
/// or built by the same code) share one layout and keep only their values. A layout is never
/// mutated after creation; an object that adds a key moves to the layout for its key sequence
/// plus that key (found again in the class's `LayoutRegistry`, or made). An object that removes
/// a key, hides one, uses object keys or grows past `MAX_SHARED_KEYS` gets its own
/// `DynamicMap`, built from the layout's table, so enumeration order is the same as if it had
/// had a map from the start.
#[derive(Collect)]
#[collect(no_drop)]
pub struct KeyLayout<'gc> {
    /// Hash of the key sequence (see `seq_hash`).
    #[collect(require_static)]
    seq_hash: u64,
    keys: Box<[DynamicKey<'gc>]>,
    /// Bucket -> index into `keys` (and into the object's values).
    #[collect(require_static)]
    table: HashTable<u32>,
    /// Whether `table` was grown ahead of the next insertion: `HashTable::entry` reserves room
    /// for one more item even when the key is already present, so overwriting a value in a
    /// full map grows its table (and changes its enumeration order) just as adding the next
    /// key would. Such a map has this layout's keys with the bigger table.
    grown: bool,
}

#[inline]
fn hash_key(key: &DynamicKey<'_>) -> u64 {
    FnvBuildHasher::default().hash_one(key)
}

fn seq_hash(parent: Option<&KeyLayout<'_>>, key_hash: u64) -> u64 {
    FnvBuildHasher::default().hash_one((
        parent.map_or(0x9e37_79b9_7f4a_7c15, |p| p.seq_hash),
        key_hash,
    ))
}

impl<'gc> KeyLayout<'gc> {
    fn index_of(&self, key: &DynamicKey<'gc>) -> Option<usize> {
        let keys = &self.keys;
        self.table
            .find(hash_key(key), |&i| keys[i as usize] == *key)
            .map(|&i| i as usize)
    }

    fn len(&self) -> usize {
        self.keys.len()
    }

    /// Whether this layout's keys are `parent`'s followed by `key`.
    fn extends(&self, parent: Option<&KeyLayout<'gc>>, key: &DynamicKey<'gc>) -> bool {
        let prefix: &[DynamicKey<'gc>] = parent.map_or(&[], |p| &p.keys);
        self.keys.len() == prefix.len() + 1
            && self.keys[prefix.len()] == *key
            && self.keys[..prefix.len()] == *prefix
            && !self.grown
    }

    /// Whether overwriting a value in a map with this layout would grow its table.
    fn full(&self) -> bool {
        !self.grown && self.table.len() == self.table.capacity()
    }
}

/// Weak set of the key layouts in use by one class's instances, by key-sequence hash.
pub struct LayoutRegistry<'gc> {
    table: HashTable<(u64, GcWeak<'gc, KeyLayout<'gc>>)>,
    /// Dropped entries are pruned when the table reaches this length.
    prune_at: usize,
}

impl Default for LayoutRegistry<'_> {
    fn default() -> Self {
        Self {
            table: HashTable::new(),
            prune_at: 64,
        }
    }
}

unsafe impl<'gc> Collect<'gc> for LayoutRegistry<'gc> {
    fn trace<C: Trace<'gc>>(&self, cc: &mut C) {
        // Weakly: the layouts live as long as some object uses them.
        for (_, weak) in self.table.iter() {
            cc.trace(weak);
        }
    }
}

impl<'gc> LayoutRegistry<'gc> {
    /// The layout for `parent`'s keys followed by `key` (which `parent` must not hold).
    pub fn child(
        &mut self,
        mc: &Mutation<'gc>,
        parent: Option<Gc<'gc, KeyLayout<'gc>>>,
        key: DynamicKey<'gc>,
    ) -> Gc<'gc, KeyLayout<'gc>> {
        let parent_ref = parent.map(Gc::as_ref);
        let key_hash = hash_key(&key);
        let hash = seq_hash(parent_ref, key_hash);

        if let Some(found) = self
            .table
            .find(hash, |(h, weak)| {
                *h == hash
                    && weak
                        .upgrade(mc)
                        .is_some_and(|l| l.extends(parent_ref, &key))
            })
            .and_then(|(_, weak)| weak.upgrade(mc))
        {
            return found;
        }

        // Build it exactly as `DynamicMap::insert` would grow a map with these insertions.
        let (mut table, mut keys) = match parent_ref {
            Some(p) => (p.table.clone(), Vec::with_capacity(p.keys.len() + 1)),
            None => (HashTable::new(), Vec::with_capacity(1)),
        };
        if let Some(p) = parent_ref {
            keys.extend_from_slice(&p.keys);
        }
        let index = keys.len() as u32;
        {
            let keys = &keys;
            match table.entry(
                key_hash,
                |&i| keys[i as usize] == key,
                |&i| hash_key(&keys[i as usize]),
            ) {
                Entry::Occupied(_) => unreachable!("key already in the parent layout"),
                Entry::Vacant(vacant) => {
                    vacant.insert(index);
                }
            }
        }
        keys.push(key);
        let layout = Gc::new(
            mc,
            KeyLayout {
                seq_hash: hash,
                keys: keys.into_boxed_slice(),
                table,
                grown: false,
            },
        );
        self.register(hash, layout);
        layout
    }

    /// `layout`'s keys with its table grown as an overwrite in a full map grows it (see
    /// `KeyLayout::grown`).
    pub fn grown(
        &mut self,
        mc: &Mutation<'gc>,
        layout: Gc<'gc, KeyLayout<'gc>>,
    ) -> Gc<'gc, KeyLayout<'gc>> {
        debug_assert!(layout.full());
        let hash = layout.seq_hash ^ 0x5bd1_e995_c2b2_ae35;
        if let Some(found) = self
            .table
            .find(hash, |(h, weak)| {
                *h == hash
                    && weak
                        .upgrade(mc)
                        .is_some_and(|l| l.grown && l.keys == layout.keys)
            })
            .and_then(|(_, weak)| weak.upgrade(mc))
        {
            return found;
        }
        let keys = layout.keys.clone();
        let mut table = layout.table.clone();
        table.reserve(1, |&i| hash_key(&keys[i as usize]));
        let grown = Gc::new(
            mc,
            KeyLayout {
                seq_hash: layout.seq_hash,
                keys,
                table,
                grown: true,
            },
        );
        self.register(hash, grown);
        grown
    }

    fn register(&mut self, hash: u64, layout: Gc<'gc, KeyLayout<'gc>>) {
        if self.table.len() >= self.prune_at {
            self.table.retain(|(_, weak)| !weak.is_dropped());
            self.prune_at = (self.table.len() * 2).max(64);
        }
        self.table
            .insert_unique(hash, (hash, Gc::downgrade(layout)), |(h, _)| *h);
    }
}

/// Header of a shared-layout value block; `len` (= `layout.len()`) values follow it.
#[repr(C)]
struct SharedHead<'gc> {
    layout: Gc<'gc, KeyLayout<'gc>>,
    public_index: Cell<u32>,
    real_index: Cell<u32>,
    /// The block's value count, kept here so freeing it (also from `Drop`, when gc-arena may
    /// already have freed `layout`) never follows the `Gc`.
    len: u32,
}

const VALUES_OFFSET: usize = std::mem::size_of::<SharedHead<'static>>();
/// Of the block: on 32-bit targets the values (8, for their `f64`s) need more than the header (4).
const SHARED_ALIGN: usize = {
    let (head, value) = (std::mem::align_of::<SharedHead<'static>>(), std::mem::align_of::<Value<'static>>());
    if head > value { head } else { value }
};
const _: () = assert!(VALUES_OFFSET.is_multiple_of(std::mem::align_of::<Value<'static>>()));
const _: () = assert!(std::mem::align_of::<SharedHead<'static>>() >= 2);
const _: () = assert!(std::mem::align_of::<DynamicMap<DynamicKey<'static>, Value<'static>>>() >= 2);

fn shared_layout(len: usize) -> Layout {
    let size = VALUES_OFFSET + len * std::mem::size_of::<Value<'static>>();
    Layout::from_size_align(size, SHARED_ALIGN)
        .expect("dynamic values too large")
}

type OwnedMap<'gc> = DynamicMap<DynamicKey<'gc>, Value<'gc>>;

/// The dynamic properties of an AS3 object, in one pointer: none, a block holding a shared
/// `KeyLayout` and the values in layout order, or an own `DynamicMap`.
///
/// Representation: 0 when empty; otherwise a pointer, with bit 0 set for a shared-layout block
/// (`SharedHead` + values, allocated with `shared_layout(len)`) and clear for a
/// `Box<DynamicMap>`.
pub struct DynamicValues<'gc> {
    raw: usize,
    _marker: PhantomData<(Box<OwnedMap<'gc>>, Gc<'gc, KeyLayout<'gc>>)>,
}

enum Repr<'a, 'gc> {
    Empty,
    Shared(SharedView<'a, 'gc>),
    Owned(&'a OwnedMap<'gc>),
}

/// A shared-layout block, viewed.
struct SharedView<'a, 'gc> {
    head: &'a SharedHead<'gc>,
    layout: &'gc KeyLayout<'gc>,
    values: &'a [Value<'gc>],
}

impl<'a, 'gc> BucketView<DynamicKey<'gc>, Value<'gc>> for SharedView<'a, 'gc> {
    #[inline]
    fn num_buckets(&self) -> usize {
        self.layout.table.num_buckets()
    }
    #[inline]
    fn has_entries(&self) -> bool {
        !self.layout.table.is_empty()
    }
    #[inline]
    fn bucket_prop(
        &self,
        bucket: usize,
    ) -> Option<(&DynamicKey<'gc>, DynamicProperty<Value<'gc>>)> {
        let layout: &'gc KeyLayout<'gc> = self.layout;
        layout.table.get_bucket(bucket).map(|&i| {
            (
                &layout.keys[i as usize],
                DynamicProperty {
                    value: self.values[i as usize],
                    enumerable: true,
                },
            )
        })
    }
    fn public_index(&self) -> &Cell<u32> {
        &self.head.public_index
    }
    fn real_index(&self) -> &Cell<u32> {
        &self.head.real_index
    }
}

impl<'gc> Default for DynamicValues<'gc> {
    fn default() -> Self {
        Self::EMPTY
    }
}

impl<'gc> DynamicValues<'gc> {
    pub const EMPTY: Self = Self {
        raw: 0,
        _marker: PhantomData,
    };

    #[inline]
    pub fn is_unallocated(&self) -> bool {
        self.raw == 0
    }

    #[inline]
    fn repr(&self) -> Repr<'_, 'gc> {
        if self.raw == 0 {
            Repr::Empty
        } else if self.raw & 1 != 0 {
            let base = (self.raw & !1) as *const u8;
            // SAFETY: a shared block: a live `SharedHead` followed by `layout.len()` values.
            unsafe {
                let head = &*(base as *const SharedHead<'gc>);
                let layout = Gc::as_ref(head.layout);
                let values = std::slice::from_raw_parts(
                    base.add(VALUES_OFFSET) as *const Value<'gc>,
                    layout.len(),
                );
                Repr::Shared(SharedView {
                    head,
                    layout,
                    values,
                })
            }
        } else {
            // SAFETY: a `Box<OwnedMap>` we own.
            Repr::Owned(unsafe { &*(self.raw as *const OwnedMap<'gc>) })
        }
    }

    #[inline]
    fn owned_mut(&mut self) -> Option<&mut OwnedMap<'gc>> {
        if self.raw != 0 && self.raw & 1 == 0 {
            // SAFETY: a `Box<OwnedMap>` we own, borrowed through `&mut self`.
            Some(unsafe { &mut *(self.raw as *mut OwnedMap<'gc>) })
        } else {
            None
        }
    }

    #[inline]
    fn shared_base(&self) -> Option<*mut u8> {
        (self.raw & 1 != 0).then_some((self.raw & !1) as *mut u8)
    }

    fn set_owned(&mut self, map: Box<OwnedMap<'gc>>) {
        debug_assert!(self.raw == 0);
        self.raw = Box::into_raw(map) as usize;
    }

    /// Allocates a shared block for `layout` with `values` (exactly `layout.len()` of them).
    fn alloc_shared(
        layout: Gc<'gc, KeyLayout<'gc>>,
        public_index: u32,
        real_index: u32,
        values: &[Value<'gc>],
    ) -> usize {
        let len = layout.len();
        debug_assert_eq!(values.len(), len);
        let mem = shared_layout(len);
        // SAFETY: non-zero size (the header).
        let base = unsafe { std::alloc::alloc(mem) };
        if base.is_null() {
            std::alloc::handle_alloc_error(mem);
        }
        // SAFETY: the block holds the header and `len` values.
        unsafe {
            (base as *mut SharedHead<'gc>).write(SharedHead {
                layout,
                public_index: Cell::new(public_index),
                real_index: Cell::new(real_index),
                len: len as u32,
            });
            std::ptr::copy_nonoverlapping(
                values.as_ptr(),
                base.add(VALUES_OFFSET) as *mut Value<'gc>,
                len,
            );
        }
        base as usize | 1
    }

    /// Frees whatever is held and becomes empty.
    fn release(&mut self) {
        if let Some(base) = self.shared_base() {
            // SAFETY: a shared block allocated with `shared_layout(len)`; values and header
            // are `Copy`/plain pointers, nothing to drop. `len` is read from the block itself:
            // during a sweep `layout` may already be freed, so it must not be followed here.
            unsafe {
                let len = (*(base as *const SharedHead<'gc>)).len as usize;
                std::alloc::dealloc(base, shared_layout(len));
            }
        } else if self.raw != 0 {
            // SAFETY: a `Box<OwnedMap>` we own.
            drop(unsafe { Box::from_raw(self.raw as *mut OwnedMap<'gc>) });
        }
        self.raw = 0;
    }

    /// Replaces a shared block by an own map with the same buckets, entries and cursor.
    fn make_owned(&mut self) -> &mut OwnedMap<'gc> {
        if let Repr::Shared(view) = self.repr() {
            let map = OwnedMap::from_parts(
                view.layout.table.clone(),
                view.layout
                    .keys
                    .iter()
                    .copied()
                    .zip(view.values.iter().copied()),
                view.head.public_index.get(),
                view.head.real_index.get(),
            );
            self.release();
            self.set_owned(Box::new(map));
        } else if self.raw == 0 {
            self.set_owned(Box::default());
        }
        self.owned_mut().expect("just made owned")
    }

    pub fn get(&self, key: &DynamicKey<'gc>) -> Option<DynamicProperty<Value<'gc>>> {
        match self.repr() {
            Repr::Empty => None,
            Repr::Owned(map) => map.get(key),
            Repr::Shared(view) => view.layout.index_of(key).map(|i| DynamicProperty {
                value: view.values[i],
                enumerable: true,
            }),
        }
    }

    /// The value of `key`, without looking up whether it is enumerable.
    pub fn get_value(&self, key: &DynamicKey<'gc>) -> Option<Value<'gc>> {
        match self.repr() {
            Repr::Empty => None,
            Repr::Owned(map) => map.get_value(key),
            Repr::Shared(view) => view.layout.index_of(key).map(|i| view.values[i]),
        }
    }

    pub fn contains_key(&self, key: &DynamicKey<'gc>) -> bool {
        match self.repr() {
            Repr::Empty => false,
            Repr::Owned(map) => map.contains_key(key),
            Repr::Shared(view) => view.layout.index_of(key).is_some(),
        }
    }

    pub fn len(&self) -> usize {
        match self.repr() {
            Repr::Empty => 0,
            Repr::Owned(map) => map.len(),
            Repr::Shared(view) => view.layout.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// All properties in enumeration (bucket) order.
    pub fn iter(&self) -> impl Iterator<Item = (&DynamicKey<'gc>, DynamicProperty<Value<'gc>>)> {
        let (owned, shared) = match self.repr() {
            Repr::Empty => (None, None),
            Repr::Owned(map) => (Some(map), None),
            Repr::Shared(view) => (None, Some(view)),
        };
        let shared = shared.into_iter().flat_map(|view| {
            let layout: &'gc KeyLayout<'gc> = view.layout;
            let values = view.values;
            layout.table.iter().map(move |&i| {
                (
                    &layout.keys[i as usize],
                    DynamicProperty {
                        value: values[i as usize],
                        enumerable: true,
                    },
                )
            })
        });
        owned.into_iter().flat_map(|m| m.iter()).chain(shared)
    }

    pub fn next(&self, index: usize) -> Option<usize> {
        match self.repr() {
            Repr::Empty => None,
            Repr::Owned(map) => map.next(index),
            Repr::Shared(view) => enum_next(&view, index),
        }
    }

    pub fn pair_at(&self, index: usize) -> Option<(&DynamicKey<'gc>, DynamicProperty<Value<'gc>>)> {
        match self.repr() {
            Repr::Empty => None,
            Repr::Owned(map) => map.pair_at(index),
            Repr::Shared(view) => {
                // The key lives in the layout (`'gc`), the value is copied out.
                enum_pair_at(&view, index).map(|(k, p)| {
                    let k: *const DynamicKey<'gc> = k;
                    // SAFETY: `k` points into the layout, which outlives `&self`.
                    (unsafe { &*k }, p)
                })
            }
        }
    }

    pub fn key_at(&self, index: usize) -> Option<&DynamicKey<'gc>> {
        self.pair_at(index).map(|(k, _)| k)
    }

    pub fn value_at(&self, index: usize) -> Option<Value<'gc>> {
        self.pair_at(index).map(|(_, p)| p.value)
    }

    /// Sets `key` to `value`. `layouts` gives the class's layout registry, for objects that
    /// share key layouts.
    pub fn insert(
        &mut self,
        mc: &Mutation<'gc>,
        key: DynamicKey<'gc>,
        value: Value<'gc>,
        layouts: impl FnOnce(&mut dyn FnMut(&mut LayoutRegistry<'gc>)),
    ) {
        let shareable = !matches!(key, DynamicKey::Object(_));
        match self.repr() {
            Repr::Owned(_) => {}
            Repr::Empty if shareable => {
                let mut child = None;
                layouts(&mut |reg| child = Some(reg.child(mc, None, key)));
                let child = child.expect("layout registry not called");
                self.raw = Self::alloc_shared(child, 0, 0, &[value]);
                return;
            }
            Repr::Empty => {}
            Repr::Shared(view) => {
                if let Some(i) = view.layout.index_of(&key) {
                    let grown = view.layout.full().then(|| {
                        let layout = view.head.layout;
                        let mut grown = None;
                        layouts(&mut |reg| grown = Some(reg.grown(mc, layout)));
                        grown.expect("layout registry not called")
                    });
                    let base = self.shared_base().expect("shared block");
                    if let Some(grown) = grown {
                        // SAFETY: same keys, so the block's size is unchanged.
                        unsafe { (*(base as *mut SharedHead<'gc>)).layout = grown };
                    }
                    // SAFETY: `i` < `len`; we hold `&mut self`.
                    unsafe {
                        (base.add(VALUES_OFFSET) as *mut Value<'gc>)
                            .add(i)
                            .write(value);
                    }
                    return;
                }
                let len = view.layout.len();
                if shareable && len < MAX_SHARED_KEYS {
                    let parent = view.head.layout;
                    let mut child = None;
                    layouts(&mut |reg| child = Some(reg.child(mc, Some(parent), key)));
                    let child = child.expect("layout registry not called");
                    let base = self.shared_base().expect("shared block");
                    // SAFETY: the block was allocated with `shared_layout(len)`; realloc keeps
                    // its contents, and the new size holds `len + 1` values.
                    let new = unsafe {
                        std::alloc::realloc(base, shared_layout(len), shared_layout(len + 1).size())
                    };
                    if new.is_null() {
                        std::alloc::handle_alloc_error(shared_layout(len + 1));
                    }
                    // SAFETY: as above; the header's layout now describes `len + 1` values.
                    unsafe {
                        (*(new as *mut SharedHead<'gc>)).layout = child;
                        (*(new as *mut SharedHead<'gc>)).len = (len + 1) as u32;
                        (new.add(VALUES_OFFSET) as *mut Value<'gc>)
                            .add(len)
                            .write(value);
                    }
                    self.raw = new as usize | 1;
                    return;
                }
            }
        }
        self.make_owned().insert(key, value);
    }

    pub fn remove(&mut self, key: &DynamicKey<'gc>) -> Option<DynamicProperty<Value<'gc>>> {
        match self.repr() {
            Repr::Empty => None,
            Repr::Shared(view) if view.layout.index_of(key).is_none() => None,
            _ => self.make_owned().remove(key),
        }
    }

    pub fn set_enumerable(&mut self, key: &DynamicKey<'gc>, enumerable: bool) {
        match self.repr() {
            Repr::Empty => {}
            // Everything in a shared layout is enumerable.
            Repr::Shared(view) if enumerable || view.layout.index_of(key).is_none() => {}
            _ => self.make_owned().set_enumerable(key, enumerable),
        }
    }
}

impl Drop for DynamicValues<'_> {
    fn drop(&mut self) {
        self.release();
    }
}

impl<'gc> Clone for DynamicValues<'gc> {
    fn clone(&self) -> Self {
        let raw = match self.repr() {
            Repr::Empty => 0,
            Repr::Owned(map) => Box::into_raw(Box::new(map.clone())) as usize,
            Repr::Shared(view) => Self::alloc_shared(
                view.head.layout,
                view.head.public_index.get(),
                view.head.real_index.get(),
                view.values,
            ),
        };
        Self {
            raw,
            _marker: PhantomData,
        }
    }
}

unsafe impl<'gc> Collect<'gc> for DynamicValues<'gc> {
    fn trace<C: Trace<'gc>>(&self, cc: &mut C) {
        match self.repr() {
            Repr::Empty => {}
            Repr::Owned(map) => cc.trace(map),
            Repr::Shared(view) => {
                cc.trace(&view.head.layout);
                for v in view.values {
                    cc.trace(v);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {

    use super::DynamicMap;

    #[test]
    fn test_dynamic_map() {
        let mut map: DynamicMap<&'static str, i32> = DynamicMap::new();
        map.insert("a", 0);
        map.insert("b", 0);
        map.insert("c", 0);
        map.insert("d", 0);
        let mut current = 0;
        while let Some(next) = map.next(current) {
            if current == 2 {
                map.insert("e", 0);
                map.insert("f", 0);
            }
            println!("{}", map.key_at(current).unwrap());
            current = next;
        }
        println!("next");
        current = 0;
        while let Some(next) = map.next(current) {
            println!("{}", map.key_at(current).unwrap());
            current = next;
        }
    }

    /// The old layout: (key, value) stored in the hash table itself.
    struct Reference {
        table: hashbrown::HashTable<(u32, u32)>,
        hasher: fnv::FnvBuildHasher,
    }

    impl Reference {
        fn insert(&mut self, key: u32, value: u32) {
            use std::hash::BuildHasher;
            let hash = self.hasher.hash_one(key);
            let hasher = &self.hasher;
            match self
                .table
                .entry(hash, |(k, _)| *k == key, |(k, _)| hasher.hash_one(*k))
            {
                hashbrown::hash_table::Entry::Occupied(mut o) => o.get_mut().1 = value,
                hashbrown::hash_table::Entry::Vacant(v) => {
                    v.insert((key, value));
                }
            }
        }

        fn remove(&mut self, key: u32) -> Option<u32> {
            use std::hash::BuildHasher;
            let hash = self.hasher.hash_one(key);
            match self.table.find_entry(hash, |(k, _)| *k == key) {
                Ok(o) => Some(o.remove().0.1),
                Err(_) => None,
            }
        }
    }

    /// Same buckets (so same enumeration order) as the old layout, through growth,
    /// removals, tombstones and in-place rehashes.
    #[test]
    fn test_same_order_as_inline_table() {
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut rand = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for round in 0..200 {
            let mut map: DynamicMap<u32, u32> = DynamicMap::new();
            let mut reference = Reference {
                table: hashbrown::HashTable::new(),
                hasher: Default::default(),
            };
            let key_range = [4, 12, 40, 300][round % 4];
            for step in 0..600 {
                let key = (rand() % key_range) as u32;
                if rand() % 3 == 0 {
                    assert_eq!(map.remove(&key).map(|p| p.value), reference.remove(key));
                } else {
                    map.insert(key, step);
                    reference.insert(key, step);
                }
                let ours: Vec<(u32, u32)> = map.iter().map(|(k, p)| (*k, p.value)).collect();
                let theirs: Vec<(u32, u32)> = reference.table.iter().copied().collect();
                assert_eq!(ours, theirs);
                assert_eq!(map.len(), reference.table.len());
                for &(k, v) in &theirs {
                    assert_eq!(map.get(&k).map(|p| p.value), Some(v));
                }
            }
            let clone = map.clone();
            assert!(clone.iter().map(|(k, _)| *k).eq(map.keys().copied()));
        }
    }

    #[test]
    #[cfg(target_pointer_width = "64")]
    fn test_size() {
        use crate::avm2::Value;
        assert_eq!(
            std::mem::size_of::<DynamicMap<super::DynamicKey<'static>, Value<'static>>>(),
            56
        );
    }

    #[test]
    fn test_enumeration_and_hidden() {
        let mut map: DynamicMap<u32, u32> = DynamicMap::new();
        for i in 0..20 {
            map.insert(i, i * 10);
        }
        map.set_enumerable(&5, false);
        let mut seen = vec![];
        let mut current = 0;
        while let Some(next) = map.next(current) {
            seen.push(*map.key_at(next).unwrap());
            assert_eq!(map.value_at(next), Some(seen.last().unwrap() * 10));
            current = next;
        }
        seen.sort();
        let expected: Vec<u32> = (0..20).filter(|&i| i != 5).collect();
        assert_eq!(seen, expected);
        assert!(!map.get(&5).unwrap().enumerable);
        assert!(!map.remove(&5).unwrap().enumerable);
        assert!(map.get(&5).is_none());
        map.insert(5, 1);
        assert!(map.get(&5).unwrap().enumerable);
    }

    /// Objects with shared key layouts behave exactly like own maps: same enumeration order
    /// (bucket order and the next/key_at protocol), lookups, removals and hidden keys; equal
    /// key sequences share one layout.
    #[test]
    fn test_shared_layouts_match_maps() {
        use super::{DynamicKey, DynamicValues, LayoutRegistry};
        use crate::avm2::Value;
        use gc_arena::{Arena, Collect, Gc, Rootable, lock::RefLock};

        #[derive(Collect)]
        #[collect(no_drop)]
        struct Root<'gc> {
            reg: Gc<'gc, RefLock<LayoutRegistry<'gc>>>,
        }

        let arena = Arena::<Rootable![Root<'_>]>::new(|mc| Root {
            reg: Gc::new(mc, RefLock::new(LayoutRegistry::default())),
        });
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        let mut rand = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        arena.mutate(|mc, root| {
            let reg = root.reg;
            for round in 0..300 {
                let mut ours = DynamicValues::EMPTY;
                let mut twin = DynamicValues::EMPTY;
                let mut reference: super::DynamicMap<DynamicKey<'_>, Value<'_>> =
                    super::DynamicMap::new();
                let key_range = [6, 20, 64][round % 3];
                let steps = [8, 30, 120][round % 3];
                for step in 0..steps {
                    let key = DynamicKey::Uint((rand() % key_range) as u32);
                    let value = Value::Number(step as f64);
                    let op = rand() % 20;
                    if op == 0 && round % 2 == 1 {
                        assert_eq!(
                            ours.remove(&key).map(|p| p.value.as_f64()),
                            reference.remove(&key).map(|p| p.value.as_f64())
                        );
                        twin.remove(&key);
                    } else if op == 1 && round % 2 == 1 {
                        ours.set_enumerable(&key, false);
                        twin.set_enumerable(&key, false);
                        reference.set_enumerable(&key, false);
                    } else {
                        ours.insert(mc, key, value, |f| {
                            f(&mut Gc::write(mc, reg).unlock()
                                .borrow_mut())
                        });
                        twin.insert(mc, key, value, |f| {
                            f(&mut Gc::write(mc, reg).unlock()
                                .borrow_mut())
                        });
                        reference.insert(key, value);
                    }
                    let a: Vec<_> = ours.iter().map(|(k, p)| (*k, p.value.as_f64(), p.enumerable)).collect();
                    let b: Vec<_> = reference.iter().map(|(k, p)| (*k, p.value.as_f64(), p.enumerable)).collect();
                    if !(a.len() == b.len() && a.iter().zip(&b).all(|(x, y)| x.0 == y.0 && x.1 == y.1 && x.2 == y.2)) {
                        let f = |v: &Vec<(DynamicKey<'_>, f64, bool)>| v.iter().map(|(k, x, e)| format!("{:?}={x}{}", match k { DynamicKey::Uint(u) => *u, _ => 999 }, if *e {""} else {"h"})).collect::<Vec<_>>().join(" ");
                        let rep = match ours.repr() { super::Repr::Shared(v) => format!("shared nb={} len={}", v.layout.table.num_buckets(), v.layout.keys.len()), super::Repr::Owned(m) => format!("owned nb={}", m.table.num_buckets()), _ => "empty".into() };
                        panic!("round {round} step {step} op {op} key {:?} {rep} refnb={}\nours {}\nref  {}", match key { DynamicKey::Uint(u) => u, _ => 999 }, reference.table.num_buckets(), f(&a), f(&b));
                    }
                    assert!(a.len() == b.len() && a.iter().zip(&b).all(|(x, y)| x.0 == y.0 && x.1 == y.1 && x.2 == y.2));
                    assert_eq!(ours.len(), reference.len());
                    for k in 0..key_range {
                        let k = DynamicKey::Uint(k as u32);
                        assert_eq!(ours.get(&k).map(|p| (p.value.as_f64(), p.enumerable)),
                                   reference.get(&k).map(|p| (p.value.as_f64(), p.enumerable)));
                    }
                    // The enumeration protocol, including a mutation mid-way.
                    let (mut i, mut j) = (0, 0);
                    loop {
                        let (ni, nj) = (ours.next(i), reference.next(j));
                        assert_eq!(ni, nj);
                        let Some(n) = ni else { break };
                        assert!(ours.key_at(n) == reference.key_at(n));
                        assert_eq!(ours.value_at(n).map(|v| v.as_f64()), reference.value_at(n).map(|v| v.as_f64()));
                        i = n;
                        j = n;
                    }
                }
                let cloned = ours.clone();
                assert!(cloned.iter().map(|(k, _)| *k).eq(ours.iter().map(|(k, _)| *k)));
                // Same history, same layout block.
                match (ours.repr(), twin.repr()) {
                    (super::Repr::Shared(a), super::Repr::Shared(b)) => {
                        assert!(std::ptr::eq(a.layout, b.layout))
                    }
                    (super::Repr::Owned(_), super::Repr::Owned(_)) => {}
                    (super::Repr::Empty, super::Repr::Empty) => {}
                    _ => panic!("twins differ in representation"),
                }
            }
        });
    }
}
