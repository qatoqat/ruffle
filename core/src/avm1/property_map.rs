//! The map of property names to values used by the ActionScript VM.
//! This allows for dynamically choosing case-sensitivity at runtime,
//! because SWFv6 and below is case-insensitive. This also maintains
//! the insertion order of properties, which is necessary for accurate
//! enumeration order.

#![deny(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

use crate::string::{AvmString, Units, WStr, utils as string_utils};
use foldhash::fast::FixedState;
use gc_arena::Collect;
use indexmap::{Equivalent, IndexMap};
use std::alloc::Layout;
use std::cell::Cell;
use std::hash::{Hash, Hasher};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU64, Ordering};

/// Bumped whenever a property that decides whether an AVM1 clip is in button mode (one of
/// its mouse handlers, or `__proto__`, which changes what it inherits) may have appeared, gone
/// or changed on any object, so clips can cache that answer instead of walking their
/// prototype chains for every mouse pick.
static BUTTON_GENERATION: AtomicU64 = AtomicU64::new(0);

const BUTTON_PROPERTIES: [&[u8]; 8] = [
    b"onDragOver",
    b"onDragOut",
    b"onPress",
    b"onRelease",
    b"onReleaseOutside",
    b"onRollOut",
    b"onRollOver",
    b"__proto__",
];

pub fn button_generation() -> u64 {
    BUTTON_GENERATION.load(Ordering::Relaxed)
}

/// The event methods run for every clip that may have them (`onEnterFrame` each frame, the mouse
/// ones on each mouse event), each with a generation like `BUTTON_GENERATION`: bumped when a
/// property of that name, `__proto__` or `__resolve` may have appeared, gone or changed.
pub const EVENT_METHODS: [&[u8]; 4] = [
    b"onEnterFrame",
    b"onMouseMove",
    b"onMouseDown",
    b"onMouseUp",
];
static EVENT_GENERATIONS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

pub fn event_generation(index: usize) -> u64 {
    EVENT_GENERATIONS[index].load(Ordering::Relaxed)
}

/// The index of `name` in `EVENT_METHODS`.
pub fn event_method_index(name: &WStr) -> Option<usize> {
    EVENT_METHODS
        .iter()
        .position(|method| name == WStr::from_units(*method))
}

/// `key` was set or removed; `existed` whether it was there before. An object getting its
/// first `__proto__` is a new object, which no clip inherits from yet: that doesn't count, or
/// every object created anywhere would throw away every clip's cached answer.
fn touched(key: &WStr, existed: impl FnOnce() -> bool) {
    if !(7..=16).contains(&key.len()) {
        return;
    }
    if key.eq_ignore_case(WStr::from_units(b"__resolve")) {
        bump_events();
    } else if key.eq_ignore_case(WStr::from_units(b"__proto__")) {
        if existed() {
            BUTTON_GENERATION.fetch_add(1, Ordering::Relaxed);
            bump_events();
        }
    } else if BUTTON_PROPERTIES
        .iter()
        .any(|name| key.eq_ignore_case(WStr::from_units(*name)))
    {
        BUTTON_GENERATION.fetch_add(1, Ordering::Relaxed);
    } else if let Some(index) = EVENT_METHODS
        .iter()
        .position(|name| key.eq_ignore_case(WStr::from_units(*name)))
    {
        EVENT_GENERATIONS[index].fetch_add(1, Ordering::Relaxed);
    }
}

/// `touched` for a key whose hash is already worked out: only names whose hash is one of the
/// watched names' are compared, and `existed` comes from the caller's own lookup.
#[inline]
fn touched_hashed(key: &WStr, hash: NameHash, existed: bool) {
    const WATCHED: [u64; 13] = {
        let mut hashes = [ascii_name_hash(b"__resolve").0; 13];
        let mut i = 0;
        while i < BUTTON_PROPERTIES.len() {
            hashes[1 + i] = ascii_name_hash(BUTTON_PROPERTIES[i]).0;
            i += 1;
        }
        let mut i = 0;
        while i < EVENT_METHODS.len() {
            hashes[1 + BUTTON_PROPERTIES.len() + i] = ascii_name_hash(EVENT_METHODS[i]).0;
            i += 1;
        }
        hashes
    };
    if (7..=16).contains(&key.len()) && WATCHED.contains(&hash.0) {
        touched(key, || existed);
    }
}

fn bump_events() {
    for generation in &EVENT_GENERATIONS {
        generation.fetch_add(1, Ordering::Relaxed);
    }
}

type FastIndexMap<K, V> = IndexMap<K, V, FixedState>;

/// Up to this many properties are kept in a thin map, found by scanning its packed 4-byte
/// hashes; more go to a hash map. A thin entry is 28 B, an `IndexMap` one ~45 B (bucket with a
/// full hash, index table at its load factor) plus a boxed 56 B map, so mid-sized objects
/// (prototypes, class instances, short arrays) stay thin.
const SMALL_MAX: usize = 32;

/// Thin maps up to this size grow one entry at a time; bigger ones by a quarter.
const SMALL_EXACT: usize = 8;

/// A map from property names to values.
#[derive(Clone, Debug, Collect)]
#[collect(no_drop)]
pub struct PropertyMap<'gc, V>(Repr<'gc, V>);

#[derive(Clone, Debug, Collect)]
#[collect(no_drop)]
enum Repr<'gc, V> {
    Small(Thin<'gc, V>),
    /// Boxed: the rare big map would otherwise make every object's map 64 bytes.
    Large(Box<FastIndexMap<PropertyName<'gc>, V>>),
}

#[derive(Clone, Debug, Collect)]
#[collect(no_drop)]
struct SmallEntry<'gc, V> {
    key: PropertyName<'gc>,
    value: V,
}

/// The short hash kept for small maps, scanned on its own before any key is compared.
#[inline(always)]
fn short_hash(hash: u64) -> u32 {
    (hash >> 32) as u32
}

/// A small map in one allocation: `{len, cap}`, then `cap` entries, then their `cap` short
/// hashes. The map itself is one pointer (every AVM1 object holds one); empty maps allocate
/// nothing. A lookup scans the packed hashes and compares a key only on a hash match.
///
/// Invariant: `ptr` is `None`, or it points to a live allocation made with
/// `Thin::layout(cap)` for the `cap` in its header, with `1 <= cap <= SMALL_MAX` and
/// `len <= cap`; the first `len` entries (at `ENTRIES_OFFSET`) and the first `len` hashes
/// (at `hashes_offset(cap)`) are initialized, and the map owns those entries.
struct Thin<'gc, V> {
    ptr: Option<NonNull<ThinHeader>>,
    _marker: std::marker::PhantomData<SmallEntry<'gc, V>>,
}

#[repr(C)]
struct ThinHeader {
    len: u32,
    cap: u32,
}

impl<'gc, V> Thin<'gc, V> {
    /// The entries directly follow the 8-byte header (no padding: see the assert).
    const ENTRIES_OFFSET: usize = {
        assert!(align_of::<SmallEntry<'static, V>>() <= size_of::<ThinHeader>());
        size_of::<ThinHeader>()
    };

    const fn new() -> Self {
        Self {
            ptr: None,
            _marker: std::marker::PhantomData,
        }
    }

    /// Where the hashes of an allocation for `cap` entries start: right after the entries,
    /// so growing in place with `realloc` only has to move the few hashes up.
    #[inline(always)]
    const fn hashes_offset(cap: usize) -> usize {
        (Self::ENTRIES_OFFSET + cap * size_of::<SmallEntry<'gc, V>>())
            .next_multiple_of(align_of::<u32>())
    }

    /// The allocation for `cap` entries: header, entries, hashes.
    fn layout(cap: usize) -> Layout {
        const SMALL: &str = "a thin map has at most SMALL_MAX entries";
        let entries = Layout::array::<SmallEntry<'gc, V>>(cap).expect(SMALL);
        let hashes = Layout::array::<u32>(cap).expect(SMALL);
        let (layout, entries_at) = Layout::new::<ThinHeader>().extend(entries).expect(SMALL);
        let (layout, hashes_at) = layout.extend(hashes).expect(SMALL);
        debug_assert_eq!(entries_at, Self::ENTRIES_OFFSET);
        debug_assert_eq!(hashes_at, Self::hashes_offset(cap));
        layout.pad_to_align()
    }

    #[inline(always)]
    fn header(&self) -> Option<&ThinHeader> {
        // SAFETY: by the invariant, a `ptr` points to a live allocation that starts with an
        // initialized header, and nothing writes to it while `&self` is borrowed.
        self.ptr.map(|p| unsafe { p.as_ref() })
    }

    #[inline(always)]
    fn len(&self) -> usize {
        self.header().map_or(0, |h| h.len as usize)
    }

    #[inline(always)]
    fn cap(&self) -> usize {
        self.header().map_or(0, |h| h.cap as usize)
    }

    /// # Safety
    /// `p` is a thin map allocation with room for at least `cap` entries.
    #[inline(always)]
    unsafe fn hashes_ptr(p: NonNull<ThinHeader>, cap: usize) -> NonNull<u32> {
        // SAFETY: `hashes_offset(cap)` is within that allocation, or one past its end when
        // it has room for no hashes at all.
        unsafe { p.byte_add(Self::hashes_offset(cap)).cast() }
    }

    /// # Safety
    /// `p` is a thin map allocation.
    #[inline(always)]
    unsafe fn entries_ptr(p: NonNull<ThinHeader>) -> NonNull<SmallEntry<'gc, V>> {
        // SAFETY: the allocation holds at least the header, so `ENTRIES_OFFSET` (its size) is
        // within it or one past its end.
        unsafe { p.byte_add(Self::ENTRIES_OFFSET).cast() }
    }

    #[inline(always)]
    fn hashes(&self) -> &[u32] {
        match self.ptr {
            None => &[],
            // SAFETY: by the invariant, the first `len` hashes of an allocation for `cap`
            // entries are initialized; `&self` keeps them from being changed.
            Some(p) => unsafe {
                std::slice::from_raw_parts(Self::hashes_ptr(p, self.cap()).as_ptr(), self.len())
            },
        }
    }

    #[inline(always)]
    fn entries(&self) -> &[SmallEntry<'gc, V>] {
        match self.ptr {
            None => &[],
            // SAFETY: by the invariant, the first `len` entries are initialized; `&self` keeps
            // them from being changed.
            Some(p) => unsafe {
                std::slice::from_raw_parts(Self::entries_ptr(p).as_ptr(), self.len())
            },
        }
    }

    #[inline(always)]
    fn entries_mut(&mut self) -> &mut [SmallEntry<'gc, V>] {
        match self.ptr {
            None => &mut [],
            // SAFETY: as in `entries`, and `&mut self` makes the borrow unique.
            Some(p) => unsafe {
                std::slice::from_raw_parts_mut(Self::entries_ptr(p).as_ptr(), self.len())
            },
        }
    }

    /// Grows to `cap` slots, in place when the allocator can.
    fn reallocate(&mut self, cap: usize) {
        let (len, old_cap) = (self.len(), self.cap());
        // Shrinking would have to move the hashes down first; nothing needs it.
        assert!(cap > old_cap && cap <= SMALL_MAX);
        let layout = Self::layout(cap);
        let new = match self.ptr {
            None => {
                // SAFETY: `layout` has a non-zero size (it holds at least the header).
                let raw = unsafe { std::alloc::alloc(layout) };
                let Some(new) = NonNull::new(raw.cast::<ThinHeader>()) else {
                    std::alloc::handle_alloc_error(layout)
                };
                // SAFETY: `new` is a fresh allocation, big and aligned enough for a header.
                unsafe { new.write(ThinHeader { len: 0, cap: 0 }) };
                new
            }
            Some(old) => {
                // SAFETY: by the invariant, `old` was allocated with `layout(old_cap)`, which
                // has the same alignment as `layout`; the new size is non-zero and, being at
                // most that of SMALL_MAX entries, cannot overflow `isize`.
                let raw = unsafe {
                    std::alloc::realloc(old.as_ptr().cast(), Self::layout(old_cap), layout.size())
                };
                let Some(new) = NonNull::new(raw.cast::<ThinHeader>()) else {
                    std::alloc::handle_alloc_error(layout)
                };
                // SAFETY: `realloc` kept the old contents, so the `len` hashes are still at
                // the old offset; both ranges are within the new allocation, which has room
                // for `cap > old_cap` entries. They may overlap, hence `copy`.
                unsafe {
                    std::ptr::copy(
                        Self::hashes_ptr(new, old_cap).as_ptr(),
                        Self::hashes_ptr(new, cap).as_ptr(),
                        len,
                    );
                }
                new
            }
        };
        // SAFETY: `new` starts with an initialized header, and `cap <= SMALL_MAX` fits in u32.
        // With `cap` written, the invariant holds again.
        unsafe { (*new.as_ptr()).cap = cap as u32 };
        self.ptr = Some(new);
    }

    fn reserve_exact(&mut self, additional: usize) {
        let need = self.len() + additional;
        if need > self.cap() {
            self.reallocate(need);
        }
    }

    fn push(&mut self, hash: u32, entry: SmallEntry<'gc, V>) {
        self.reserve_exact(1);
        let p = self.ptr.expect("reserve_exact(1) allocated");
        let (len, cap) = (self.len(), self.cap());
        // SAFETY: `len < cap` after `reserve_exact(1)`, so slot `len` of both arrays is in the
        // allocation and uninitialized; bumping `len` afterwards keeps the invariant.
        unsafe {
            Self::hashes_ptr(p, cap).add(len).write(hash);
            Self::entries_ptr(p).add(len).write(entry);
            (*p.as_ptr()).len += 1;
        }
    }

    fn remove(&mut self, index: usize) -> SmallEntry<'gc, V> {
        let len = self.len();
        assert!(index < len);
        let p = self.ptr.expect("a non-empty map is allocated");
        let cap = self.cap();
        // SAFETY: `index < len`, so the entry read is initialized; it is moved out and the
        // initialized tails `index + 1..len` of both arrays move down over it (overlapping,
        // hence `copy`). Then `len - 1` entries and hashes are initialized, as the header says.
        unsafe {
            let h = Self::hashes_ptr(p, cap);
            let e = Self::entries_ptr(p);
            let out = e.add(index).read();
            std::ptr::copy(
                h.add(index + 1).as_ptr(),
                h.add(index).as_ptr(),
                len - index - 1,
            );
            std::ptr::copy(
                e.add(index + 1).as_ptr(),
                e.add(index).as_ptr(),
                len - index - 1,
            );
            (*p.as_ptr()).len -= 1;
            out
        }
    }

    /// Takes every entry out, in order, leaving this empty.
    fn take_all(&mut self) -> Vec<SmallEntry<'gc, V>> {
        let len = self.len();
        let cap = self.cap();
        let mut out = Vec::with_capacity(len);
        if let Some(p) = self.ptr.take() {
            // SAFETY: the `len` initialized entries are moved (bitwise) into `out`'s spare
            // capacity, which cannot overlap the map's allocation; `self.ptr` is already
            // `None`, so the map no longer owns them, and its allocation, made with
            // `layout(cap)`, is freed without dropping them.
            unsafe {
                std::ptr::copy_nonoverlapping(Self::entries_ptr(p).as_ptr(), out.as_mut_ptr(), len);
                out.set_len(len);
                std::alloc::dealloc(p.as_ptr().cast(), Self::layout(cap));
            }
        }
        out
    }
}

impl<V> Drop for Thin<'_, V> {
    fn drop(&mut self) {
        let (len, cap) = (self.len(), self.cap());
        if let Some(p) = self.ptr.take() {
            // SAFETY: the map owns its `len` initialized entries, which are dropped once here;
            // then its allocation, made with `layout(cap)`, is freed.
            unsafe {
                std::ptr::drop_in_place(std::ptr::slice_from_raw_parts_mut(
                    Self::entries_ptr(p).as_ptr(),
                    len,
                ));
                std::alloc::dealloc(p.as_ptr().cast(), Self::layout(cap));
            }
        }
    }
}

impl<'gc, V: Clone> Clone for Thin<'gc, V> {
    fn clone(&self) -> Self {
        let mut new = Self::new();
        if self.len() > 0 {
            new.reallocate(self.len());
        }
        for (h, e) in self.hashes().iter().zip(self.entries()) {
            new.push(*h, e.clone());
        }
        new
    }
}

impl<V: std::fmt::Debug> std::fmt::Debug for Thin<'_, V> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.entries()).finish()
    }
}

// SAFETY: traces every key and value held.
unsafe impl<'gc, V: Collect<'gc>> Collect<'gc> for Thin<'gc, V> {
    const NEEDS_TRACE: bool = true;

    fn trace<T: gc_arena::collect::Trace<'gc>>(&self, cc: &mut T) {
        for e in self.entries() {
            cc.trace(e);
        }
    }
}

impl<'gc, V> Default for PropertyMap<'gc, V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'gc, V> PropertyMap<'gc, V> {
    pub fn new() -> Self {
        Self(Repr::Small(Thin::new()))
    }

    /// Returns the number of stored properties.
    pub fn len(&self) -> usize {
        match &self.0 {
            Repr::Small(v) => v.len(),
            Repr::Large(m) => m.len(),
        }
    }

    fn index_of(&self, key: &WStr, hash: u64, case_sensitive: bool) -> Option<usize> {
        let q = Prehashed {
            name: key,
            hash: NameHash(hash),
            case_sensitive,
        };
        match &self.0 {
            Repr::Small(v) => {
                let short = short_hash(hash);
                let entries = v.entries();
                v.hashes()
                    .iter()
                    .enumerate()
                    .filter(|&(_, &h)| h == short)
                    .find(|&(i, _)| q.equivalent(&entries[i].key))
                    .map(|(i, _)| i)
            }
            Repr::Large(m) => m.get_index_of(&q),
        }
    }

    fn find(&self, key: &WStr, case_sensitive: bool) -> Option<usize> {
        self.index_of(key, swf_name_word(key), case_sensitive)
    }

    fn value_at(&self, index: usize) -> Option<&V> {
        match &self.0 {
            Repr::Small(v) => v.entries().get(index).map(|e| &e.value),
            Repr::Large(m) => m.get_index(index).map(|(_, v)| v),
        }
    }

    fn value_at_mut(&mut self, index: usize) -> Option<&mut V> {
        match &mut self.0 {
            Repr::Small(v) => v.entries_mut().get_mut(index).map(|e| &mut e.value),
            Repr::Large(m) => m.get_index_mut(index).map(|(_, v)| v),
        }
    }

    fn make_large(&mut self, extra: usize) {
        if let Repr::Small(v) = &mut self.0 {
            let mut m = FastIndexMap::with_capacity_and_hasher(v.len() + extra, Default::default());
            m.extend(v.take_all().into_iter().map(|e| (e.key, e.value)));
            self.0 = Repr::Large(Box::new(m));
        }
    }

    pub fn contains_key<T: AsRef<WStr>>(&self, key: T, case_sensitive: bool) -> bool {
        self.find(key.as_ref(), case_sensitive).is_some()
    }

    pub fn entry<'a>(&'a mut self, key: AvmString<'gc>, case_sensitive: bool) -> Entry<'gc, 'a, V> {
        let hash = name_hash(&key);
        self.entry_hashed(key, hash, case_sensitive)
    }

    /// Like `entry`, with the key's hash already worked out (`name_hash`).
    pub fn entry_hashed<'a>(
        &'a mut self,
        key: AvmString<'gc>,
        hash: NameHash,
        case_sensitive: bool,
    ) -> Entry<'gc, 'a, V> {
        let index = self.index_of(&key, hash.0, case_sensitive);
        touched_hashed(&key, hash, index.is_some());
        match index {
            Some(index) => Entry::Occupied(OccupiedEntry { map: self, index }),
            None => Entry::Vacant(VacantEntry {
                map: self,
                key,
                hash: hash.0,
            }),
        }
    }

    /// Gets the value for the specified property.
    pub fn get<T: AsRef<WStr>>(&self, key: T, case_sensitive: bool) -> Option<&V> {
        self.find(key.as_ref(), case_sensitive)
            .and_then(|i| self.value_at(i))
    }

    /// Like `get_hashed`, for one name looked up again and again: `at` remembers where it was.
    #[inline(always)]
    pub fn get_remembered(
        &self,
        key: AvmString<'gc>,
        hash: NameHash,
        case_sensitive: bool,
        at: &Cell<usize>,
    ) -> Option<&V> {
        let found = match &self.0 {
            Repr::Small(v) => v.entries().get(at.get()).map(|e| (&e.key, &e.value)),
            Repr::Large(m) => m.get_index(at.get()),
        };
        if let Some((name, value)) = found
            && name.0 == key
        {
            return Some(value);
        }
        self.remember(key, hash, case_sensitive, at)
    }

    #[cold]
    fn remember(
        &self,
        key: AvmString<'gc>,
        hash: NameHash,
        case_sensitive: bool,
        at: &Cell<usize>,
    ) -> Option<&V> {
        let index = self.index_of(&key, hash.0, case_sensitive)?;
        at.set(index);
        self.value_at(index)
    }

    /// Gets a mutable reference to the value for the specified property.
    pub fn get_mut<T: AsRef<WStr>>(&mut self, key: T, case_sensitive: bool) -> Option<&mut V> {
        touched(key.as_ref(), || true);
        let index = self.find(key.as_ref(), case_sensitive)?;
        self.value_at_mut(index)
    }

    /// Gets a value by index, based on insertion order.
    pub fn get_index(&self, index: usize) -> Option<&V> {
        self.value_at(index)
    }

    /// Makes room for `additional` more properties at once.
    pub fn reserve(&mut self, additional: usize) {
        match &mut self.0 {
            Repr::Small(v) if v.len() + additional <= SMALL_MAX => v.reserve_exact(additional),
            Repr::Small(_) => self.make_large(additional),
            Repr::Large(m) => m.reserve_exact(additional),
        }
    }

    pub fn insert(&mut self, key: AvmString<'gc>, value: V, case_sensitive: bool) -> Option<V> {
        match self.entry(key, case_sensitive) {
            Entry::Occupied(entry) => Some(entry.insert(value)),
            Entry::Vacant(entry) => {
                entry.insert(value);
                None
            }
        }
    }

    /// Returns the value tuples in Flash's iteration order (most recently added first).
    pub fn iter(&self) -> impl Iterator<Item = (AvmString<'gc>, &V)> {
        let (small, large) = match &self.0 {
            Repr::Small(v) => (
                Some(v.entries().iter().rev().map(|e| (e.key.0, &e.value))),
                None,
            ),
            Repr::Large(m) => (None, Some(m.iter().rev().map(|(k, v)| (k.0, v)))),
        };
        small.into_iter().flatten().chain(large.into_iter().flatten())
    }

    /// Returns the key-value tuples in Flash's iteration order (most recently added first).
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (AvmString<'gc>, &mut V)> {
        let (small, large) = match &mut self.0 {
            Repr::Small(v) => (
                Some(v.entries_mut().iter_mut().rev().map(|e| (e.key.0, &mut e.value))),
                None,
            ),
            Repr::Large(m) => (None, Some(m.iter_mut().rev().map(|(k, v)| (k.0, v)))),
        };
        small.into_iter().flatten().chain(large.into_iter().flatten())
    }

    pub fn remove<T: AsRef<WStr>>(&mut self, key: T, case_sensitive: bool) -> Option<V> {
        touched(key.as_ref(), || true);
        let index = self.find(key.as_ref(), case_sensitive)?;
        Some(self.remove_index(index).1)
    }

    /// Removes keeping order, in case this object is enumerated.
    fn remove_index(&mut self, index: usize) -> (AvmString<'gc>, V) {
        match &mut self.0 {
            Repr::Small(v) => {
                let e = v.remove(index);
                (e.key.0, e.value)
            }
            Repr::Large(m) => {
                let (k, v) = m
                    .shift_remove_index(index)
                    .expect("the index comes from a lookup in this map");
                (k.0, v)
            }
        }
    }
}

pub enum Entry<'gc, 'a, V> {
    Occupied(OccupiedEntry<'gc, 'a, V>),
    Vacant(VacantEntry<'gc, 'a, V>),
}

const OCCUPIED: &str = "an occupied entry's index is in its map";

pub struct OccupiedEntry<'gc, 'a, V> {
    map: &'a mut PropertyMap<'gc, V>,
    index: usize,
}

impl<'gc, V> OccupiedEntry<'gc, '_, V> {
    pub fn remove_entry(&mut self) -> (AvmString<'gc>, V) {
        self.map.remove_index(self.index)
    }

    pub fn get(&self) -> &V {
        self.map.value_at(self.index).expect(OCCUPIED)
    }

    pub fn get_mut(&mut self) -> &mut V {
        self.map.value_at_mut(self.index).expect(OCCUPIED)
    }

    pub fn insert(self, value: V) -> V {
        std::mem::replace(self.map.value_at_mut(self.index).expect(OCCUPIED), value)
    }
}

pub struct VacantEntry<'gc, 'a, V> {
    map: &'a mut PropertyMap<'gc, V>,
    key: AvmString<'gc>,
    hash: u64,
}

impl<'gc, V> VacantEntry<'gc, '_, V> {
    /// Inserts under `key` instead of the key looked up, which it must equal as this map
    /// compares names (such as an interned copy of it).
    pub fn insert_as(mut self, key: AvmString<'gc>, value: V) {
        debug_assert!(key.eq_ignore_case(&self.key));
        self.key = key;
        self.insert(value);
    }

    pub fn insert(self, value: V) {
        if let Repr::Small(v) = &self.map.0
            && v.len() >= SMALL_MAX
        {
            self.map.make_large(1);
        }
        match &mut self.map.0 {
            // Most objects keep a few properties for good: grow one at a time, with no slack.
            Repr::Small(v) if v.len() < SMALL_EXACT => v.reserve_exact(1),
            Repr::Small(v) if v.len() == v.cap() => {
                v.reserve_exact((v.len() / 4).min(SMALL_MAX - v.len()).max(1))
            }
            Repr::Small(_) => {}
            // Bigger ones (and arrays) still grow geometrically, by a quarter instead of doubling.
            Repr::Large(m) if m.len() == m.capacity() => m.reserve_exact(m.len() / 4 + 1),
            Repr::Large(_) => {}
        }
        match &mut self.map.0 {
            Repr::Small(v) => v.push(short_hash(self.hash), SmallEntry {
                key: PropertyName(self.key),
                value,
            }),
            Repr::Large(m) => {
                m.insert(PropertyName(self.key), value);
            }
        }
    }
}

/// The property keys stored in the property map.
/// This uses a case insensitive hash to ensure that properties can be found in
/// SWFv6, which is case insensitive. The equality check is handled by the `Equivalent`
/// impls above, which allow it to be either case-sensitive or insensitive.
/// Note that the property of if key1 == key2 -> hash(key1) == hash(key2) still holds.
#[derive(Debug, Clone, PartialEq, Eq, Collect)]
#[collect(no_drop)]
struct PropertyName<'gc>(AvmString<'gc>);

impl Hash for PropertyName<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        swf_hash_string_ignore_case(self.0.as_ref(), state);
    }
}

/// Hashes `s` as Flash compares names when ignoring case: each code unit lowercased (the same
/// whether the string is stored as Latin-1 or UTF-16), mixed into one word that goes to the
/// map's hasher at once. Every property lookup hashes its name, prototype chains once per
/// level, so this is kept cheap: ASCII is lowercased inline, only other units use the table.
fn swf_name_word(s: &WStr) -> u64 {
    let mut h = s.len() as u64;
    match s.units() {
        Units::Bytes(bytes) => bytes
            .iter()
            .for_each(|&b| h = mix(h, fold_unit(u16::from(b)))),
        Units::Wide(wide) => wide.iter().for_each(|&c| h = mix(h, fold_unit(c))),
    }
    h
}

/// Mixes one (lowercased) code unit into a name's hash word.
#[inline(always)]
const fn mix(h: u64, c: u16) -> u64 {
    const K: u64 = 0x517c_c1b7_2722_0a95;
    (h.rotate_left(5) ^ c as u64).wrapping_mul(K)
}

/// `string_utils::swf_to_lowercase`, which `WStr::eq_ignore_case` compares with, with ASCII
/// lowercased inline. The two must agree on every unit, or names equal ignoring case could
/// hash differently (checked for all 65,536 units by `fold_unit_is_swf_to_lowercase`).
#[inline(always)]
fn fold_unit(c: u16) -> u16 {
    if c < 0x80 {
        fold_ascii(c)
    } else {
        string_utils::swf_to_lowercase(c)
    }
}

/// ASCII lowercasing of a unit below 0x80, branch-free.
#[inline(always)]
const fn fold_ascii(c: u16) -> u16 {
    c | (((c.wrapping_sub(b'A' as u16) < 26) as u16) << 5)
}

fn swf_hash_string_ignore_case<H: Hasher>(s: &WStr, state: &mut H) {
    state.write_u64(swf_name_word(s));
}

/// A name's hash, worked out once to look the name up in several maps (a prototype chain).
#[derive(Clone, Copy, Debug)]
pub struct NameHash(u64);

/// The hash `name` has in every property map.
/// The case-insensitive hash of an SWF name (as `name_hash`), for sets of names.
pub fn name_word(name: &WStr) -> u64 {
    swf_name_word(name)
}

pub fn name_hash(name: &WStr) -> NameHash {
    NameHash(swf_name_word(name))
}

/// `name_hash` of an ASCII name, worked out at compile time: for names the player itself
/// looks up (such as `__proto__`). A non-ASCII name fails to compile.
pub const fn ascii_name_hash(name: &[u8]) -> NameHash {
    let mut h = name.len() as u64;
    let mut i = 0;
    while i < name.len() {
        assert!(name[i] < 0x80, "ascii_name_hash takes ASCII names");
        h = mix(h, fold_ascii(name[i] as u16));
        i += 1;
    }
    NameHash(h)
}

struct Prehashed<'a> {
    name: &'a WStr,
    hash: NameHash,
    case_sensitive: bool,
}

impl Hash for Prehashed<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u64(self.hash.0);
    }
}

impl<'gc> Equivalent<PropertyName<'gc>> for Prehashed<'_> {
    fn equivalent(&self, key: &PropertyName<'gc>) -> bool {
        // Interned names are often the very same string: no need to compare them.
        if std::ptr::eq(key.0.as_wstr(), self.name) {
            return true;
        }
        if self.case_sensitive {
            key.0.as_wstr() == self.name
        } else {
            key.0.eq_ignore_case(self.name)
        }
    }
}

impl<'gc, V> PropertyMap<'gc, V> {
    /// Like `get`, with the name's hash already worked out (`name_hash`).
    pub fn get_hashed(&self, key: &WStr, hash: NameHash, case_sensitive: bool) -> Option<&V> {
        self.index_of(key, hash.0, case_sensitive)
            .and_then(|i| self.value_at(i))
    }
}

#[cfg(test)]
mod hash_tests {
    use super::*;
    use std::hash::BuildHasher;

    fn hash(s: &WStr) -> u64 {
        let mut h = FixedState::default().build_hasher();
        swf_hash_string_ignore_case(s, &mut h);
        h.finish()
    }

    /// Names equal ignoring case hash alike, however they are stored.
    #[test]
    fn hash_ignores_case_and_storage() {
        let wide = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
        for (a, b) in [
            ("onRelease", "ONRELEASE"),
            ("_x", "_X"),
            ("caf\u{e9}", "CAF\u{c9}"),
            ("", ""),
        ] {
            let (wa, wb) = (wide(a), wide(b));
            let (wa, wb) = (WStr::from_units(&*wa), WStr::from_units(&*wb));
            assert!(wa.eq_ignore_case(wb));
            assert_eq!(hash(wa), hash(wb), "{a} {b}");
            let latin: Vec<u8> = a.chars().map(|c| c as u8).collect();
            assert_eq!(hash(WStr::from_units(&*latin)), hash(wa), "{a} latin-1");
        }
        assert_ne!(
            hash(WStr::from_units(b"onPress")),
            hash(WStr::from_units(b"onRelease"))
        );
    }

    /// The compile-time hash of an ASCII name is the run-time one, whatever its case.
    #[test]
    fn ascii_name_hash_is_name_hash() {
        for name in ["__proto__", "prototype", "onEnterFrame", "_X", "", "a1_$Z"] {
            let wide: Vec<u16> = name.encode_utf16().collect();
            let want = name_hash(WStr::from_units(name.as_bytes())).0;
            assert_eq!(ascii_name_hash(name.as_bytes()).0, want, "{name}");
            assert_eq!(name_hash(WStr::from_units(&wide[..])).0, want, "{name}");
            assert_eq!(ascii_name_hash(name.to_lowercase().as_bytes()).0, want, "{name}");
        }
    }

    /// Exhaustive: for every code unit, the hash's folding is the one `eq_ignore_case` uses,
    /// so any two names equal ignoring case have the same hash, however they are stored.
    #[test]
    fn fold_unit_is_swf_to_lowercase() {
        for c in 0..=u16::MAX {
            let lower = string_utils::swf_to_lowercase(c);
            assert_eq!(fold_unit(c), lower, "unit {c:#06x}");
            let (unit, folded) = ([c], [lower]);
            let (unit, folded) = (WStr::from_units(&unit), WStr::from_units(&folded));
            assert!(unit.eq_ignore_case(folded), "unit {c:#06x}");
            assert_eq!(swf_name_word(unit), swf_name_word(folded), "unit {c:#06x}");
            if let Ok(byte) = u8::try_from(c) {
                let latin1 = [byte];
                assert_eq!(
                    swf_name_word(WStr::from_units(&latin1)),
                    swf_name_word(unit)
                );
            }
        }
    }
}

/// Exercises the thin map's unsafe code (allocation, growth, removal, `take_all`, clone, drop)
/// with values that count themselves, so a leak, a double drop or a lost entry shows up as a
/// wrong count. Written to also run under `cargo +nightly miri test -p ruffle_core property_map`.
#[cfg(test)]
mod map_tests {
    use super::*;
    use gc_arena::{Arena, Rootable};
    use std::cell::Cell;
    use std::rc::Rc;

    /// A value that keeps `live` equal to the number of its copies alive.
    #[derive(Debug)]
    struct Counted {
        id: usize,
        live: Rc<Cell<isize>>,
    }

    impl Counted {
        fn new(id: usize, live: &Rc<Cell<isize>>) -> Self {
            live.set(live.get() + 1);
            Self {
                id,
                live: live.clone(),
            }
        }
    }

    impl Clone for Counted {
        fn clone(&self) -> Self {
            Self::new(self.id, &self.live)
        }
    }

    impl Drop for Counted {
        fn drop(&mut self) {
            self.live.set(self.live.get() - 1);
        }
    }

    // SAFETY: holds no GC pointers.
    unsafe impl<'gc> Collect<'gc> for Counted {
        const NEEDS_TRACE: bool = false;
    }

    fn is_thin<V>(map: &PropertyMap<'_, V>) -> bool {
        matches!(map.0, Repr::Small(_))
    }

    /// The map holds exactly `model` (oldest first), every key is found where it is, and
    /// a thin map's short hashes are those of its keys.
    fn check<'gc>(map: &PropertyMap<'gc, Counted>, model: &[(AvmString<'gc>, usize)]) {
        assert_eq!(map.len(), model.len());
        let iterated: Vec<_> = map.iter().map(|(k, v)| (k, v.id)).collect();
        let expected: Vec<_> = model.iter().rev().copied().collect();
        assert_eq!(iterated, expected);
        for (i, (key, id)) in model.iter().enumerate() {
            assert_eq!(map.find(key, true), Some(i));
            assert_eq!(map.get(*key, true).map(|v| v.id), Some(*id));
        }
        if let Repr::Small(thin) = &map.0 {
            assert!(thin.len() <= thin.cap() && thin.cap() <= SMALL_MAX);
            assert_eq!(thin.hashes().len(), thin.entries().len());
            for (hash, entry) in thin.hashes().iter().zip(thin.entries()) {
                assert_eq!(*hash, short_hash(swf_name_word(&entry.key.0)));
            }
        }
    }

    fn with_keys(f: impl for<'gc> FnOnce(&[AvmString<'gc>])) {
        let arena = Arena::<Rootable![()]>::new(|_| ());
        arena.mutate(|mc, _| {
            let keys: Vec<_> = (0..SMALL_MAX * 2)
                .map(|i| AvmString::new_utf8(mc, format!("key{i}")))
                .collect();
            f(&keys);
        });
    }

    #[test]
    fn insert_and_remove_front_middle_back() {
        with_keys(|keys| {
            let live = Rc::new(Cell::new(0));
            let mut map = PropertyMap::new();
            let mut model = Vec::new();
            for (id, &key) in keys.iter().take(SMALL_EXACT + 4).enumerate() {
                assert!(map.insert(key, Counted::new(id, &live), true).is_none());
                model.push((key, id));
                check(&map, &model);
            }
            assert!(is_thin(&map));
            for index in [model.len() - 1, model.len() / 2, 0] {
                let (key, id) = model.remove(index);
                assert_eq!(map.remove(key, true).map(|v| v.id), Some(id));
                check(&map, &model);
            }
            assert!(map.remove(model[0].0, false).is_some());
            model.remove(0);
            check(&map, &model);
            assert_eq!(live.get(), model.len() as isize);
            drop(map);
            assert_eq!(live.get(), 0);
        });
    }

    #[test]
    fn grows_through_every_size_into_a_large_map() {
        with_keys(|keys| {
            let live = Rc::new(Cell::new(0));
            let mut map = PropertyMap::new();
            let mut model = Vec::new();
            for (id, &key) in keys.iter().enumerate() {
                assert_eq!(is_thin(&map), model.len() <= SMALL_MAX);
                map.insert(key, Counted::new(id, &live), true);
                model.push((key, id));
                check(&map, &model);
                assert_eq!(live.get(), model.len() as isize);
            }
            assert!(!is_thin(&map));
            drop(map);
            assert_eq!(live.get(), 0);
        });
    }

    #[test]
    fn replacing_drops_the_old_value() {
        with_keys(|keys| {
            let live = Rc::new(Cell::new(0));
            let mut map = PropertyMap::new();
            map.insert(keys[0], Counted::new(0, &live), true);
            map.insert(keys[1], Counted::new(1, &live), true);
            let old = map.insert(keys[0], Counted::new(2, &live), true);
            assert_eq!(old.map(|v| v.id), Some(0));
            assert_eq!(live.get(), 2);
            check(&map, &[(keys[0], 2), (keys[1], 1)]);
        });
    }

    #[test]
    fn clone_then_drop_both() {
        with_keys(|keys| {
            for len in [0, 1, SMALL_EXACT, SMALL_EXACT + 1, SMALL_MAX, SMALL_MAX + 1] {
                let live = Rc::new(Cell::new(0));
                let mut map = PropertyMap::new();
                let mut model = Vec::new();
                for (id, &key) in keys.iter().take(len).enumerate() {
                    map.insert(key, Counted::new(id, &live), true);
                    model.push((key, id));
                }
                let copy = map.clone();
                assert_eq!(live.get(), 2 * len as isize);
                check(&copy, &model);
                drop(map);
                check(&copy, &model);
                assert_eq!(live.get(), len as isize);
                drop(copy);
                assert_eq!(live.get(), 0);
            }
        });
    }

    #[test]
    fn reserve_then_insert() {
        with_keys(|keys| {
            let live = Rc::new(Cell::new(0));
            for additional in [1, SMALL_EXACT, SMALL_MAX, SMALL_MAX + 1] {
                let mut map = PropertyMap::new();
                map.insert(keys[0], Counted::new(0, &live), true);
                map.reserve(additional);
                assert_eq!(is_thin(&map), additional < SMALL_MAX);
                let mut model = vec![(keys[0], 0)];
                for (id, &key) in keys.iter().enumerate().skip(1).take(additional) {
                    map.insert(key, Counted::new(id, &live), true);
                    model.push((key, id));
                }
                check(&map, &model);
            }
            assert_eq!(live.get(), 0);
        });
    }

    #[test]
    fn take_all_moves_every_entry_out() {
        with_keys(|keys| {
            let live = Rc::new(Cell::new(0));
            let mut thin = Thin::new();
            for (id, &key) in keys.iter().take(SMALL_EXACT + 3).enumerate() {
                thin.push(
                    short_hash(swf_name_word(&key)),
                    SmallEntry {
                        key: PropertyName(key),
                        value: Counted::new(id, &live),
                    },
                );
            }
            let entries = thin.take_all();
            assert_eq!(thin.len(), 0);
            assert!(thin.ptr.is_none());
            let ids: Vec<_> = entries.iter().map(|e| e.value.id).collect();
            assert_eq!(ids, (0..SMALL_EXACT + 3).collect::<Vec<_>>());
            assert_eq!(live.get(), ids.len() as isize);
            drop(entries);
            drop(thin);
            assert_eq!(live.get(), 0);
        });
    }

    #[test]
    fn offsets_match_the_layout() {
        fn check_offsets<V>() {
            for cap in 1..=SMALL_MAX {
                let entries = Layout::array::<SmallEntry<'static, V>>(cap).unwrap();
                let hashes = Layout::array::<u32>(cap).unwrap();
                let (layout, entries_at) = Layout::new::<ThinHeader>().extend(entries).unwrap();
                let (layout, hashes_at) = layout.extend(hashes).unwrap();
                assert_eq!(entries_at, Thin::<'static, V>::ENTRIES_OFFSET);
                assert_eq!(hashes_at, Thin::<'static, V>::hashes_offset(cap));
                assert_eq!(layout.pad_to_align(), Thin::<'static, V>::layout(cap));
            }
        }
        check_offsets::<()>();
        check_offsets::<u8>();
        check_offsets::<Counted>();
        check_offsets::<crate::avm1::property::Property<'static>>();
    }
}
