//! A placement hint for the global allocator.
//!
//! Some objects of one type and size have very different lifetimes: a JSON decoder written in
//! ActionScript makes a token object per token, all garbage, between the record objects it keeps.
//! When both kinds share memory pages, the survivors keep every page alive long after the tokens
//! are freed. An allocator that keeps separate pages per hint (glacier's size-class pages) reads
//! [`get`] at each allocation; others ignore it. The hint only chooses where memory comes from,
//! never what a program can observe.

use std::cell::Cell;

thread_local! {
    static HINT: Cell<u8> = const { Cell::new(0) };
}

/// Number of distinct hints (0 = none).
pub const BUCKETS: u8 = 10;

/// Hints 1..OBJECT_BUCKETS: AS3 sealed-class instances by slot count (`scriptobject_allocator`).
pub const OBJECT_BUCKETS: u8 = 8;

/// String headers that are nearly always garbage within the frame: the first step of an AS3
/// `a + b + c` chain (its fresh buffer is handed over to the next step's header, so the header
/// dies; <1% of them live at Town after a GC, against ~22% of the handed-over headers, which
/// therefore stay unhinted) and AVM1 array index keys made only for a lookup. Kept apart, they
/// don't leave the pages of the strings and objects made meanwhile sparse.
pub const TRANSIENT: u8 = 8;

/// Strings deserialized from AMF messages (AVM1 LocalConnection / SharedObject values).
pub const AMF_STRING: u8 = 9;

/// The hint for allocations made now on this thread (0 = none).
#[inline]
pub fn get() -> u8 {
    HINT.try_with(|h| h.get()).unwrap_or(0)
}

/// Runs `f` with allocations hinted as `hint` (taken modulo [`BUCKETS`]).
#[inline]
pub fn with<R>(hint: u8, f: impl FnOnce() -> R) -> R {
    let old = HINT.replace(hint % BUCKETS);
    let r = f();
    HINT.set(old);
    r
}
