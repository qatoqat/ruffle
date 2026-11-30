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

/// A map from property names to values.
#[derive(Default, Clone, Debug, Collect)]
#[collect(no_drop)]
pub struct PropertyMap<'gc, V>(FastIndexMap<PropertyName<'gc>, V>);

impl<'gc, V> PropertyMap<'gc, V> {
    pub fn new() -> Self {
        Self(FastIndexMap::default())
    }

    /// Returns the number of stored properties.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn contains_key<T: AsRef<WStr>>(&self, key: T, case_sensitive: bool) -> bool {
        if case_sensitive {
            self.0.contains_key(&CaseSensitive(key.as_ref()))
        } else {
            self.0.contains_key(&CaseInsensitive(key.as_ref()))
        }
    }

    pub fn entry<'a>(&'a mut self, key: AvmString<'gc>, case_sensitive: bool) -> Entry<'gc, 'a, V> {
        touched(&key, || self.contains_key(key, case_sensitive));
        if case_sensitive {
            match self.0.get_index_of(&CaseSensitive(key.as_ref())) {
                Some(index) => Entry::Occupied(OccupiedEntry {
                    map: &mut self.0,
                    index,
                }),
                None => Entry::Vacant(VacantEntry {
                    map: &mut self.0,
                    key,
                }),
            }
        } else {
            match self.0.get_index_of(&CaseInsensitive(key.as_ref())) {
                Some(index) => Entry::Occupied(OccupiedEntry {
                    map: &mut self.0,
                    index,
                }),
                None => Entry::Vacant(VacantEntry {
                    map: &mut self.0,
                    key,
                }),
            }
        }
    }

    /// Gets the value for the specified property.
    pub fn get<T: AsRef<WStr>>(&self, key: T, case_sensitive: bool) -> Option<&V> {
        if case_sensitive {
            self.0.get(&CaseSensitive(key.as_ref()))
        } else {
            self.0.get(&CaseInsensitive(key.as_ref()))
        }
    }

    /// Gets a mutable reference to the value for the specified property.
    pub fn get_mut<T: AsRef<WStr>>(&mut self, key: T, case_sensitive: bool) -> Option<&mut V> {
        touched(key.as_ref(), || true);
        if case_sensitive {
            self.0.get_mut(&CaseSensitive(key.as_ref()))
        } else {
            self.0.get_mut(&CaseInsensitive(key.as_ref()))
        }
    }

    /// Gets a value by index, based on insertion order.
    pub fn get_index(&self, index: usize) -> Option<&V> {
        self.0.get_index(index).map(|(_, v)| v)
    }

    /// Makes room for `additional` more properties at once.
    pub fn reserve(&mut self, additional: usize) {
        self.0.reserve_exact(additional);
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
        self.0.iter().rev().map(|(k, v)| (k.0, v))
    }

    /// Returns the key-value tuples in Flash's iteration order (most recently added first).
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (AvmString<'gc>, &mut V)> {
        self.0.iter_mut().rev().map(|(k, v)| (k.0, v))
    }

    pub fn remove<T: AsRef<WStr>>(&mut self, key: T, case_sensitive: bool) -> Option<V> {
        touched(key.as_ref(), || true);
        // Note that we must use shift_remove to maintain order in case this object is enumerated.
        if case_sensitive {
            self.0.shift_remove(&CaseSensitive(key.as_ref()))
        } else {
            self.0.shift_remove(&CaseInsensitive(key.as_ref()))
        }
    }
}

pub enum Entry<'gc, 'a, V> {
    Occupied(OccupiedEntry<'gc, 'a, V>),
    Vacant(VacantEntry<'gc, 'a, V>),
}

pub struct OccupiedEntry<'gc, 'a, V> {
    map: &'a mut FastIndexMap<PropertyName<'gc>, V>,
    index: usize,
}

impl<'gc, V> OccupiedEntry<'gc, '_, V> {
    pub fn remove_entry(&mut self) -> (AvmString<'gc>, V) {
        let (k, v) = self.map.shift_remove_index(self.index).unwrap();
        (k.0, v)
    }

    pub fn get(&self) -> &V {
        self.map.get_index(self.index).unwrap().1
    }

    pub fn get_mut(&mut self) -> &mut V {
        self.map.get_index_mut(self.index).unwrap().1
    }

    pub fn insert(self, value: V) -> V {
        std::mem::replace(self.map.get_index_mut(self.index).unwrap().1, value)
    }
}

pub struct VacantEntry<'gc, 'a, V> {
    map: &'a mut FastIndexMap<PropertyName<'gc>, V>,
    key: AvmString<'gc>,
}

impl<V> VacantEntry<'_, '_, V> {
    pub fn insert(self, value: V) {
        self.map.insert(PropertyName(self.key), value);
    }
}

/// Wraps a str-like type, causing the hash map to use a case insensitive hash and equality.
struct CaseInsensitive<T>(T);

impl Hash for CaseInsensitive<&WStr> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        swf_hash_string_ignore_case(self.0, state);
    }
}

impl<'gc> Equivalent<PropertyName<'gc>> for CaseInsensitive<&WStr> {
    fn equivalent(&self, key: &PropertyName<'gc>) -> bool {
        key.0.eq_ignore_case(self.0)
    }
}

/// Wraps an str-like type, causing the property map to use a case insensitive hash lookup,
/// but case sensitive equality.
struct CaseSensitive<T>(T);

impl Hash for CaseSensitive<&WStr> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        swf_hash_string_ignore_case(self.0, state);
    }
}

impl<'gc> Equivalent<PropertyName<'gc>> for CaseSensitive<&WStr> {
    fn equivalent(&self, key: &PropertyName<'gc>) -> bool {
        key.0 == self.0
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
        self.0.get(&Prehashed {
            name: key,
            hash,
            case_sensitive,
        })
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
