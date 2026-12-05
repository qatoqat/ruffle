use crate::avm2::object::Object;
use crate::string::AvmString;
use fnv::FnvBuildHasher;
use gc_arena::Collect;
use gc_arena::collect::Trace;
use hashbrown::HashTable;
use hashbrown::hash_table::Entry;
use std::alloc::Layout;
use std::cell::Cell;
use std::fmt::Debug;
use std::hash::{BuildHasher, Hash};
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

    pub fn keys(&self) -> impl Iterator<Item = &K> {
        let entries = self.entries();
        self.table.iter().map(move |&i| &entries[i as usize].0)
    }

    pub fn len(&self) -> usize {
        self.table.len()
    }

    pub fn is_empty(&self) -> bool {
        self.table.is_empty()
    }

    /// Gets the bucket index from the current public index.
    /// Returns `None` if the index is out of bounds.
    fn public_to_real_index(&self, index: usize) -> Option<usize> {
        let mut count = 0;
        let num_buckets = self.table.num_buckets();

        for i in 0..num_buckets {
            if let Some((k, _)) = self.bucket(i)
                && self.is_enumerable(k)
            {
                count += 1;

                if count >= index {
                    return Some(i);
                }
            }
        }

        None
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

    // NOTE: Per the docs on `HashTable::find_bucket_index`, bucket indices are
    // "only meaningful as long as the table is not resized and no entries are
    // added or removed". The current implementation uses tombstones and never
    // moves elements, so indices of other entries are preserved on removal in
    // practice, but this is not a guaranteed API contract and should not be
    // relied on long-term.
    // https://docs.rs/hashbrown/0.16.1/hashbrown/struct.HashTable.html#method.find_bucket_index
    pub fn next(&self, index: usize) -> Option<usize> {
        // Start iteration from the beginning
        if index == 0 {
            if let Some(real) = self.public_to_real_index(1) {
                self.real_index.set(real as u32);
                self.public_index.set(1);
                return Some(1);
            } else {
                self.public_index.set(0);
                self.real_index.set(0);
                return None;
            }
        }
        // If the public index is zero than this is the first time this is being enumerated,
        // if index != self.public_index, then we are enumerating twice OR we mutated while enumerating.
        //
        // Regardless of the reason, we just need to sync the supplied index to the real index.
        if self.public_index.get() == 0 || index != self.public_index.get() as usize {
            if let Some(real) = self.public_to_real_index(index) {
                // Pick up where we left off in the iteration
                // See https://github.com/adobe/avmplus/blob/858d034a3bd3a54d9b70909386435cf4aec81d21/core/avmplusHashtable.cpp#L395
                self.real_index.set(real as u32);
                self.public_index.set(index as u32);
            } else {
                self.public_index.set(0);
                self.real_index.set(0);
                return None;
            }
        }

        let real = self.real_index.get() as usize + 1;
        let num_buckets = self.table.num_buckets();

        if !self.table.is_empty() && real < num_buckets {
            for i in real..num_buckets {
                if let Some((k, _)) = self.bucket(i)
                    && self.is_enumerable(k)
                {
                    self.real_index.set(i as u32);
                    self.public_index.set(self.public_index.get() + 1);
                    return Some(self.public_index.get() as usize);
                }
            }
        }

        None
    }

    pub fn pair_at(&self, index: usize) -> Option<(&K, DynamicProperty<V>)> {
        let public_index = self.public_index.get() as usize;
        let real_index = if public_index == 0 || public_index != index {
            self.public_to_real_index(index)?
        } else {
            self.real_index.get() as usize
        };

        self.bucket(real_index)
            .map(|(k, v)| (k, self.property(k, *v)))
    }

    pub fn key_at(&self, index: usize) -> Option<&K> {
        self.pair_at(index).map(|(k, _)| k)
    }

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
}
