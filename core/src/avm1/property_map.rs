//! The map of property names to values used by the ActionScript VM.
//! This allows for dynamically choosing case-sensitivity at runtime,
//! because SWFv6 and below is case-insensitive. This also maintains
//! the insertion order of properties, which is necessary for accurate
//! enumeration order.

use crate::string::{AvmString, Units, WStr, utils as string_utils};
use foldhash::fast::FixedState;
use gc_arena::Collect;
use indexmap::{Equivalent, IndexMap};
use std::hash::{Hash, Hasher};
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
struct Thin<'gc, V> {
    ptr: Option<std::ptr::NonNull<ThinHeader>>,
    _marker: std::marker::PhantomData<SmallEntry<'gc, V>>,
}

#[repr(C)]
struct ThinHeader {
    len: u32,
    cap: u32,
}

impl<'gc, V> Thin<'gc, V> {
    const fn new() -> Self {
        Self {
            ptr: None,
            _marker: std::marker::PhantomData,
        }
    }

    #[inline(always)]
    #[expect(
        clippy::unwrap_used,
        reason = "cap is at most SMALL_MAX, so the layout cannot overflow"
    )]
    fn layout(cap: usize) -> (std::alloc::Layout, usize) {
        use std::alloc::Layout;
        // Header, then the entries (at a fixed offset), then their hashes: growing in place
        // with `realloc` only has to move the few hashes up.
        let (l, _entries) = Layout::new::<ThinHeader>()
            .extend(Layout::array::<SmallEntry<'gc, V>>(cap).unwrap())
            .unwrap();
        let (l, hashes) = l.extend(Layout::array::<u32>(cap).unwrap()).unwrap();
        (l.pad_to_align(), hashes)
    }

    #[inline(always)]
    fn len(&self) -> usize {
        match self.ptr {
            None => 0,
            Some(p) => unsafe { (*p.as_ptr()).len as usize },
        }
    }

    #[inline(always)]
    fn cap(&self) -> usize {
        match self.ptr {
            None => 0,
            Some(p) => unsafe { (*p.as_ptr()).cap as usize },
        }
    }

    #[inline(always)]
    fn hashes_ptr(p: std::ptr::NonNull<ThinHeader>, cap: usize) -> *mut u32 {
        let offset = Self::layout(cap).1;
        unsafe { p.as_ptr().cast::<u8>().add(offset).cast() }
    }

    #[inline(always)]
    fn entries_ptr(p: std::ptr::NonNull<ThinHeader>) -> *mut SmallEntry<'gc, V> {
        const { assert!(std::mem::align_of::<SmallEntry<'static, ()>>() <= 8) };
        // The entries directly follow the 8-byte header.
        unsafe { p.as_ptr().cast::<u8>().add(std::mem::size_of::<ThinHeader>()).cast() }
    }

    #[inline(always)]
    fn hashes(&self) -> &[u32] {
        match self.ptr {
            None => &[],
            Some(p) => unsafe { std::slice::from_raw_parts(Self::hashes_ptr(p, self.cap()), self.len()) },
        }
    }

    #[inline(always)]
    fn entries(&self) -> &[SmallEntry<'gc, V>] {
        match self.ptr {
            None => &[],
            Some(p) => unsafe {
                std::slice::from_raw_parts(Self::entries_ptr(p), self.len())
            },
        }
    }

    #[inline(always)]
    fn entries_mut(&mut self) -> &mut [SmallEntry<'gc, V>] {
        match self.ptr {
            None => &mut [],
            Some(p) => unsafe {
                std::slice::from_raw_parts_mut(Self::entries_ptr(p), self.len())
            },
        }
    }

    /// Resizes to `cap` slots (`cap >= len`), in place when the allocator can.
    fn reallocate(&mut self, cap: usize) {
        let len = self.len();
        assert!(cap >= len && cap > 0 && cap <= u32::MAX as usize);
        let layout = Self::layout(cap).0;
        let new = unsafe {
            match self.ptr {
                None => {
                    let raw = std::alloc::alloc(layout);
                    let Some(new) = std::ptr::NonNull::new(raw.cast::<ThinHeader>()) else {
                        std::alloc::handle_alloc_error(layout)
                    };
                    new.as_ptr().write(ThinHeader { len: 0, cap: 0 });
                    new
                }
                Some(old) => {
                    let old_cap = self.cap();
                    let old_layout = Self::layout(old_cap).0;
                    if cap < old_cap {
                        // Shrinking: move the hashes down before the tail goes away.
                        std::ptr::copy(Self::hashes_ptr(old, old_cap), Self::hashes_ptr(old, cap), len);
                    }
                    let raw = std::alloc::realloc(old.as_ptr().cast(), old_layout, layout.size());
                    let Some(new) = std::ptr::NonNull::new(raw.cast::<ThinHeader>()) else {
                        std::alloc::handle_alloc_error(layout)
                    };
                    if cap > old_cap {
                        // Growing: the hashes are still at the old offset; move them up.
                        std::ptr::copy(Self::hashes_ptr(new, old_cap), Self::hashes_ptr(new, cap), len);
                    }
                    new
                }
            }
        };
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
        unsafe {
            let h = Self::hashes_ptr(p, cap);
            let e = Self::entries_ptr(p);
            let out = e.add(index).read();
            std::ptr::copy(h.add(index + 1), h.add(index), len - index - 1);
            std::ptr::copy(e.add(index + 1), e.add(index), len - index - 1);
            (*p.as_ptr()).len -= 1;
            out
        }
    }

    /// Takes every entry out, in order, leaving this empty.
    fn take_all(&mut self) -> Vec<SmallEntry<'gc, V>> {
        let len = self.len();
        let mut out = Vec::with_capacity(len);
        if let Some(p) = self.ptr.take() {
            let cap = unsafe { (*p.as_ptr()).cap as usize };
            unsafe {
                let e = Self::entries_ptr(p);
                for i in 0..len {
                    out.push(e.add(i).read());
                }
                std::alloc::dealloc(p.as_ptr().cast(), Self::layout(cap).0);
            }
        }
        out
    }
}

impl<V> Drop for Thin<'_, V> {
    fn drop(&mut self) {
        if let Some(p) = self.ptr.take() {
            unsafe {
                let len = (*p.as_ptr()).len as usize;
                let cap = (*p.as_ptr()).cap as usize;
                std::ptr::drop_in_place(std::ptr::slice_from_raw_parts_mut(
                    Self::entries_ptr(p),
                    len,
                ));
                std::alloc::dealloc(p.as_ptr().cast(), Self::layout(cap).0);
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

    fn to_large(&mut self, extra: usize) {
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
        touched(&key, || self.contains_key(key, case_sensitive));
        let hash = swf_name_word(&key);
        match self.index_of(&key, hash, case_sensitive) {
            Some(index) => Entry::Occupied(OccupiedEntry { map: self, index }),
            None => Entry::Vacant(VacantEntry {
                map: self,
                key,
                hash,
            }),
        }
    }

    /// Gets the value for the specified property.
    pub fn get<T: AsRef<WStr>>(&self, key: T, case_sensitive: bool) -> Option<&V> {
        self.find(key.as_ref(), case_sensitive)
            .and_then(|i| self.value_at(i))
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
            Repr::Small(_) => self.to_large(additional),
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

impl<V> VacantEntry<'_, '_, V> {
    pub fn insert(self, value: V) {
        if let Repr::Small(v) = &self.map.0
            && v.len() >= SMALL_MAX
        {
            self.map.to_large(1);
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
    const K: u64 = 0x517c_c1b7_2722_0a95;
    #[inline(always)]
    fn mix(h: u64, c: u16) -> u64 {
        (h.rotate_left(5) ^ u64::from(c)).wrapping_mul(K)
    }
    #[inline(always)]
    fn lower(c: u16) -> u16 {
        if c < 0x80 {
            c | (u16::from(c.wrapping_sub(u16::from(b'A')) < 26) << 5)
        } else {
            string_utils::swf_to_lowercase(c)
        }
    }
    let mut h = s.len() as u64;
    match s.units() {
        Units::Bytes(bytes) => bytes.iter().for_each(|&b| h = mix(h, lower(u16::from(b)))),
        Units::Wide(wide) => wide.iter().for_each(|&c| h = mix(h, lower(c))),
    }
    h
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
}
