use gc_arena::collect::Trace;
use gc_arena::{Collect, Gc, Mutation};
use ruffle_wstr::{WStr, WString, panic_on_invalid_length, ptr as wptr, wstr_impl_traits};
use std::cell::{Cell, UnsafeCell};
use std::mem::ManuallyDrop;
use std::ops::Deref;

/// Internal representation of `AvmAtom`s and (owned) `AvmString`s.
///
/// Using this type directly is dangerous, as it can be used to violate
/// the interning invariants.
// repr(C): `ptr` and `extra` are the first `INLINE_CAP` bytes, reused as inline Latin-1 storage.
#[repr(C)]
pub struct AvmStringRepr<'gc> {
    ptr: *mut (),

    // In an `UnsafeCell`: an owner hands its buffer over to an in-place append result and
    // becomes dependent on it (see `try_append_inline`).
    extra: UnsafeCell<Extra<'gc>>,

    // Length and is_wide bit.
    meta: wptr::WStrMetadata,

    interned: Cell<bool>,

    // If true, `extra.owner` is active, otherwise `extra.owned`.
    dependent: Cell<bool>,

    // If true, the chars live in the bytes of `ptr` and `extra`; neither is valid.
    inline: bool,
}

/// The bytes of `ptr` and `extra`: 16 on 64-bit targets, 12 on 32-bit ones.
pub(super) const INLINE_CAP: usize = size_of::<*mut ()>() + size_of::<Extra<'static>>();

// The inline bytes end where `meta` starts, with no padding (which a move may not copy) among them.
const _: () = {
    assert!(std::mem::offset_of!(AvmStringRepr<'static>, ptr) == 0);
    assert!(std::mem::offset_of!(AvmStringRepr<'static>, extra) == size_of::<*mut ()>());
    assert!(std::mem::offset_of!(AvmStringRepr<'static>, meta) == INLINE_CAP);
    assert!(size_of::<Extra<'static>>() == size_of::<Owned>());
};

union Extra<'gc> {
    owned: ManuallyDrop<Owned>,
    // The owner is assumed to be non-dynamic.
    owner: Gc<'gc, AvmStringRepr<'gc>>,
}

struct Owned {
    // If a string is Static, the capacity should always be 0.
    capacity: u32,

    // If a string is Static, this should always be 0.
    // If a string is Owned, this indicates used chars, including dependents.
    // Example: assume a string a="abc" has 10 bytes of capacity (chars_used=3).
    // Then, with a+"d", we produce a dependent string and owner's chars_used becomes 4.
    // len <= chars_used <= capacity.
    chars_used: Cell<u32>,
}

// SAFETY: the only Gc pointer is `extra.owner`, traced exactly when it is the active variant.
unsafe impl<'gc> Collect<'gc> for AvmStringRepr<'gc> {
    fn trace<C: Trace<'gc>>(&self, cc: &mut C) {
        if let Some(owner) = self.owner() {
            cc.trace_gc(Gc::erase(owner));
        }
    }
}

impl<'gc> AvmStringRepr<'gc> {
    pub fn from_raw(s: WString, interned: bool) -> Self {
        if let ruffle_wstr::Units::Bytes(bytes) = s.units()
            && bytes.len() <= INLINE_CAP
        {
            return Self::new_inline(bytes, interned);
        }
        let (ptr, meta, cap) = s.into_raw_parts();
        Self {
            ptr,
            inline: false,
            meta,
            interned: Cell::new(interned),
            dependent: Cell::new(false),
            extra: UnsafeCell::new(Extra {
                owned: ManuallyDrop::new(Owned {
                    capacity: cap,
                    chars_used: Cell::new(meta.len32()),
                }),
            }),
        }
    }

    /// A Latin-1 string of at most `INLINE_CAP` units, stored in the repr itself.
    pub fn new_inline(bytes: &[u8], interned: bool) -> Self {
        assert!(bytes.len() <= INLINE_CAP, "an inline string holds at most INLINE_CAP units");
        {
            let mut this = Self {
                ptr: std::ptr::null_mut(),
                // SAFETY: len <= INLINE_CAP is a valid length.
                meta: unsafe { wptr::WStrMetadata::new(bytes.len(), false) },
                interned: Cell::new(interned),
                dependent: Cell::new(false),
                inline: true,
                extra: UnsafeCell::new(Extra { owned: ManuallyDrop::new(Owned { capacity: 0, chars_used: Cell::new(0) }) }),
            };
            // SAFETY: repr(C) puts the `INLINE_CAP` bytes of `ptr` + `extra` at offset 0.
            unsafe {
                let dst = &mut this as *mut Self as *mut u8;
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), dst, bytes.len());
            }
            this
        }
    }

    /// Like `from_raw`, but first drops any spare capacity of `s` (unless it ends up inline):
    /// for strings that are done being built.
    pub fn from_raw_exact(mut s: WString, interned: bool) -> Self {
        if s.capacity() > s.len() && (s.is_wide() || s.len() > INLINE_CAP) {
            s.shrink_to_fit();
        }
        Self::from_raw(s, interned)
    }

    pub fn from_raw_static(s: &'static WStr, interned: bool) -> Self {
        // SAFETY: 'wstr' is a static WStr and doesn't require an owner to stay valid
        unsafe { Self::new_dependent_raw(None, s, interned) }
    }

    pub fn new_dependent(s: Gc<'gc, Self>, start: usize, end: usize) -> Self {
        let wstr = &s.as_ref()[start..end];
        let owner = Some(s.owner().unwrap_or(s));
        // Dependent strings are never interned
        let interned = false;
        // SAFETY: 'wstr' is a WStr pointing into 'owner'
        unsafe { Self::new_dependent_raw(owner, wstr, interned) }
    }

    unsafe fn new_dependent_raw(
        owner: Option<Gc<'gc, Self>>,
        wstr: &'gc WStr,
        interned: bool,
    ) -> Self {
        let extra = match owner {
            Some(owner) => Extra { owner },
            None => Extra {
                owned: ManuallyDrop::new(Owned {
                    capacity: 0,
                    chars_used: Cell::new(0),
                }),
            },
        };
        Self {
            ptr: wstr as *const WStr as *mut (),
            // SAFETY: `&WStr` references always have valid metadata
            meta: unsafe { wptr::WStrMetadata::of(wstr) },
            interned: Cell::new(interned),
            dependent: Cell::new(owner.is_some()),
            inline: false,
            extra: UnsafeCell::new(extra),
        }
    }

    pub fn try_append_inline(mc: &Mutation<'gc>, left: Gc<'gc, Self>, right: &WStr) -> Option<Gc<'gc, Self>> {
        // note: we could also in-place append a byte string to a wide string
        // But it was skipped for now.
        if left.is_wide() != right.is_wide() {
            return None;
        }

        let left_origin = left.owner().unwrap_or(left);
        // Inline owners have no spare capacity.
        let origin = left_origin.owned()?;
        let char_size = if left.is_wide() { 2 } else { 1 };
        /*
            assumptions:
            - left.len <= left.chars_used <= left.capacity
            - left_ptr is inside left_origin_ptr .. left_origin_ptr + left.chars_used

            note: it's possible that left == left_origin.
        */
        unsafe {
            let left_origin_ptr = left_origin.ptr as *const u8;
            let left_ptr = left.ptr as *const u8;

            /*
            Assume a="abc", b=a+"d", c=a.substr(1), we're running d=c+"e"

            a          ->  abc
            b          ->  abcd
            c          ->   bc        v left_capacity_end
            a's memory ->  abcd_______
                                ^ first_requested
                                ^ first_available

            We can only append in-place if first_requested and first_available match
            And we have enough spare capacity.
            */

            let first_available =
                left_origin_ptr.add(char_size * origin.chars_used.get() as usize);
            let first_requested = left_ptr.add(char_size * left.len());

            let mut chars_available = 0;
            if std::ptr::eq(first_available, first_requested) {
                let left_capacity_end =
                    left_origin_ptr.add(char_size * origin.capacity as usize);
                chars_available =
                    ((left_capacity_end as usize) - (first_available as usize)) / char_size;
            }
            if chars_available >= right.len() {
                let first_available = first_available as *mut u8;
                let right_ptr = right as *const WStr as *const () as *const u8;
                std::ptr::copy_nonoverlapping(right_ptr, first_available, char_size * right.len());

                let new_chars_used: usize = origin.chars_used.get() as usize + right.len();
                if new_chars_used >= u32::MAX as usize {
                    // This isn't really about the string length,
                    // but it's close enough?
                    panic_on_invalid_length(new_chars_used);
                }
                origin.chars_used.set(new_chars_used as u32);

                let new_len = left.len() + right.len();
                if new_len > WStr::MAX_LEN {
                    panic_on_invalid_length(new_len);
                }

                let new_wstr = wptr::from_raw_parts(
                    left_ptr as *const (),
                    wptr::WStrMetadata::new(new_len, left.is_wide()),
                );
                if Gc::ptr_eq(left, left_origin) && !left.is_interned() {
                    // `left` owns the buffer: hand it over to the result, and make `left`
                    // depend on it instead. `left` is usually a dead intermediate (the `a + b`
                    // of `a + b + c`), which can then be freed instead of staying as the owner.
                    // `left`'s chars stay where they are, so `&WStr`s borrowed from it, and
                    // strings dependent on it, stay valid (it keeps the new owner alive).
                    let capacity = origin.capacity;
                    let new_meta = wptr::WStrMetadata::new(new_len, left.is_wide());
                    let owner = Gc::new(
                        mc,
                        Self {
                            ptr: left.ptr,
                            meta: new_meta,
                            interned: Cell::new(false),
                            dependent: Cell::new(false),
                            inline: false,
                            extra: UnsafeCell::new(Extra {
                                owned: ManuallyDrop::new(Owned {
                                    capacity,
                                    chars_used: Cell::new(new_chars_used as u32),
                                }),
                            }),
                        },
                    );
                    // Backward barrier: `left` may already be traced, and now points to `owner`.
                    let _ = Gc::write(mc, left);
                    // SAFETY: `extra` is only read through short-lived borrows (none is alive
                    // here: `origin` is not used below), and `dependent` switches the active
                    // variant together with it. `Owned` needs no drop (the buffer is now
                    // `owner`'s).
                    *left.extra.get() = Extra { owner };
                    left.dependent.set(true);
                    return Some(owner);
                }

                // Dependent strings are never interned.
                let ret = Self::new_dependent_raw(Some(left_origin), &*new_wstr, false);
                return Some(Gc::new(mc, ret));
            }
        }

        None
    }

    #[inline]
    pub fn is_dependent(&self) -> bool {
        self.dependent.get()
    }

    #[inline]
    pub fn owner(&self) -> Option<Gc<'gc, Self>> {
        // SAFETY: `dependent` tells which variant is active.
        self.dependent.get().then(|| unsafe { (*self.extra.get()).owner })
    }

    #[inline]
    fn owned(&self) -> Option<&Owned> {
        // SAFETY: `dependent` tells which variant is active.
        (!self.dependent.get() && !self.inline).then(|| unsafe { &*(*self.extra.get()).owned })
    }

    #[inline]
    pub fn as_wstr(&self) -> &WStr {
        let ptr = if self.inline { self as *const Self as *mut () } else { self.ptr };
        // SAFETY: we own a `WString`, or the inline bytes at offset 0.
        unsafe { &*wptr::from_raw_parts(ptr, self.meta) }
    }

    pub fn is_interned(&self) -> bool {
        self.interned.get()
    }

    pub(crate) fn mark_interned(&self) {
        if self.is_dependent() {
            panic!("bug: we interned a dependent string");
        }
        self.interned.set(true);
    }
}

impl Drop for AvmStringRepr<'_> {
    fn drop(&mut self) {
        let cap = self.owned().map_or(0, |o| o.capacity);
        if cap > 0 {
            // SAFETY: we drop the `WString` we logically own.
            let _ = unsafe { WString::from_raw_parts(self.ptr, self.meta, cap) };
        } else {
            // Nothing to do, this is a Static or a Dependant string.
            // It could also have been an empty owned WString, but
            // these don't need to be dropped either.
        }
    }
}

impl Deref for AvmStringRepr<'_> {
    type Target = WStr;
    #[inline]
    fn deref(&self) -> &WStr {
        self.as_wstr()
    }
}

impl Default for AvmStringRepr<'_> {
    #[inline]
    fn default() -> Self {
        Self::from_raw(WString::new(), false)
    }
}

wstr_impl_traits!(impl['gc] for AvmStringRepr<'gc>);

const _: () = assert!(size_of::<AvmStringRepr<'static>>() == INLINE_CAP + 8);

#[cfg(test)]
mod tests {
    use super::*;
    use gc_arena::arena::rootless_mutate;

    /// Strings around `INLINE_CAP` (which differs between 32 and 64-bit targets) keep their
    /// chars when moved, cut and appended to, next to others of the same size.
    #[test]
    fn inline_and_owned_strings_keep_their_chars() {
        let text: Vec<u8> = (0..4 * INLINE_CAP as u8).map(|i| b'!' + i).collect();
        rootless_mutate(|mc| {
            let make = |len: usize| {
                let repr = AvmStringRepr::from_raw(WString::from_buf(text[..len].to_vec()), false);
                assert_eq!(repr.inline, len <= INLINE_CAP);
                Gc::new(mc, repr)
            };
            let expect = |s: &WStr, bytes: &[u8]| assert_eq!(s, WStr::from_units(bytes));
            let all: Vec<_> = (0..=2 * INLINE_CAP).map(|len| (len, make(len))).collect();
            for &(len, s) in &all {
                for start in 0..=len {
                    let cut = Gc::new(mc, AvmStringRepr::new_dependent(s, start, len));
                    expect(cut.as_wstr(), &text[start..len]);
                }
                let mut buf = WString::with_capacity(3 * INLINE_CAP, false);
                buf.push_str(s.as_wstr());
                let owner = Gc::new(mc, AvmStringRepr::from_raw(buf, false));
                let more = AvmStringRepr::try_append_inline(mc, owner, WStr::from_units(&text[len..len + 1]));
                assert_eq!(more.is_some(), len > INLINE_CAP);
                if let Some(more) = more {
                    expect(more.as_wstr(), &text[..len + 1]);
                }
                expect(owner.as_wstr(), &text[..len]);
            }
            for &(len, s) in &all {
                expect(s.as_wstr(), &text[..len]);
            }
        });
    }
}
