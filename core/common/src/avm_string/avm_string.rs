use super::context::StringContext;
use super::interner::AvmAtom;
use super::repr::AvmStringRepr;

use gc_arena::{Collect, Gc, Mutation};
use ruffle_wstr::{Pattern, WStr, WString, wstr_impl_traits};
use std::borrow::Cow;
use std::ops::Deref;

#[derive(Clone, Copy, Collect)]
#[collect(no_drop)]
pub struct AvmString<'gc>(Gc<'gc, AvmStringRepr<'gc>>);

impl<'gc> AvmString<'gc> {
    /// Turns a string to a fully owned (non-dependent) managed string.
    pub(super) fn to_fully_owned(self, mc: &Mutation<'gc>) -> Gc<'gc, AvmStringRepr<'gc>> {
        if self.0.is_dependent() {
            let repr = AvmStringRepr::from_raw(WString::from(self.as_wstr()), false);
            Gc::new(mc, repr)
        } else {
            self.0
        }
    }

    pub fn new_ascii_static(gc_context: &Mutation<'gc>, bytes: &'static [u8]) -> Self {
        let repr = AvmStringRepr::from_raw_static(WStr::from_units(bytes), false);
        Self(Gc::new(gc_context, repr))
    }

    pub fn new_utf8<'s, S: Into<Cow<'s, str>>>(gc_context: &Mutation<'gc>, string: S) -> Self {
        let buf = match string.into() {
            Cow::Owned(utf8) => WString::from_utf8_owned(utf8),
            Cow::Borrowed(utf8) => WString::from_utf8(utf8),
        };
        let repr = AvmStringRepr::from_raw_exact(buf, false);
        Self(Gc::new(gc_context, repr))
    }

    pub fn new_utf8_bytes(gc_context: &Mutation<'gc>, bytes: &[u8]) -> Self {
        let buf = WString::from_utf8_bytes(bytes.to_vec());
        Self::new(gc_context, buf)
    }

    pub fn new<S: Into<WString>>(gc_context: &Mutation<'gc>, string: S) -> Self {
        let repr = AvmStringRepr::from_raw_exact(string.into(), false);
        Self(Gc::new(gc_context, repr))
    }

    pub fn substring(mc: &Mutation<'gc>, string: AvmString<'gc>, start: usize, end: usize) -> Self {
        let repr = AvmStringRepr::new_dependent(string.0, start, end);
        Self(Gc::new(mc, repr))
    }

    /// The length of the string whose buffer this one's chars live in (its own if not dependent).
    pub fn owner_len(&self) -> usize {
        self.0.owner().map_or(self.0.len(), |o| o.len())
    }

    pub fn is_dependent(&self) -> bool {
        self.0.is_dependent()
    }

    pub fn as_wstr(&self) -> &'gc WStr {
        Gc::as_ref(self.0).as_wstr()
    }

    pub fn as_interned(&self) -> Option<AvmAtom<'gc>> {
        if self.0.is_interned() {
            Some(AvmAtom(self.0))
        } else {
            None
        }
    }

    pub fn concat(
        mc: &Mutation<'gc>,
        left: AvmString<'gc>,
        right: AvmString<'gc>,
    ) -> AvmString<'gc> {
        if left.is_empty() {
            right
        } else if right.is_empty() {
            left
        } else {
            Self::concat_wstr(mc, left, &right, false, 0)
        }
    }

    /// [`Self::concat`] for AS3's `+`: a result that needs a new buffer is usually the first step
    /// of a longer chain, and dies when the next step takes its buffer over (placement hint only).
    pub fn concat_chain(mc: &Mutation<'gc>, left: AvmString<'gc>, right: AvmString<'gc>) -> AvmString<'gc> {
        if left.is_empty() {
            right
        } else if right.is_empty() {
            left
        } else {
            Self::concat_wstr(mc, left, &right, false, crate::alloc_hint::TRANSIENT)
        }
    }

    /// Concatenates `s` and the decimal digits of `n` (before `s` if `int_first`),
    /// without a temporary string for the digits.
    pub fn concat_int(mc: &Mutation<'gc>, s: AvmString<'gc>, n: i32, int_first: bool) -> Self {
        use std::io::Write;
        let mut buf = [0u8; 11];
        let mut cur = std::io::Cursor::new(&mut buf[..]);
        let _ = write!(cur, "{n}");
        let len = cur.position() as usize;
        Self::concat_wstr(mc, s, WStr::from_units(&buf[..len]), int_first, 0)
    }

    fn concat_wstr(mc: &Mutation<'gc>, s: AvmString<'gc>, other: &WStr, other_first: bool, fresh_hint: u8) -> Self {
        let (left, right): (&WStr, &WStr) = if other_first { (other, &s) } else { (&s, other) };
        let inline = if other_first { None } else { AvmStringRepr::try_append_inline(mc, s.0, other) };
        if let Some(repr) = inline {
            Self(repr)
        } else {
            // When doing a non-in-place append,
            // Overallocate a bit so that further appends can be in-place.
            // (Note that this means that all first-time appends will happen here and
            // overallocate, even if done only once)
            // This growth logic should be equivalent to AVM's, except I capped the growth at 1MB instead of 4MB.
            let new_size = left.len() + right.len();
            let new_capacity = if new_size < 32 {
                32
            } else if new_size > 1024 * 1024 {
                new_size + 1024 * 1024
            } else {
                new_size * 2
            };

            let mut out = WString::with_capacity(new_capacity, left.is_wide() || right.is_wide());
            out.push_str(left);
            out.push_str(right);
            // Keeps the spare capacity, for in-place appends.
            let repr = AvmStringRepr::from_raw(out, false);
            Self(crate::alloc_hint::with(fresh_hint, || Gc::new(mc, repr)))
        }
    }

    #[inline]
    pub fn ptr_eq(this: &Self, other: &Self) -> bool {
        std::ptr::eq(this.as_ptr(), other.as_ptr())
    }

    #[inline]
    pub fn as_ptr(self) -> *const () {
        Gc::as_ptr(self.0) as *const ()
    }

    /// Like [`WStr::split`], but yields dependent `AvmString`s
    pub fn split_dependent<'a, P>(
        self,
        context: &'a StringContext<'gc>,
        pattern: P,
    ) -> impl Iterator<Item = AvmString<'gc>> + 'a
    where
        P: Pattern<'gc> + 'a,
    {
        self.as_wstr()
            .split_indices(pattern)
            .map(move |range| context.substring(self, range))
    }
}

impl<'gc> From<AvmAtom<'gc>> for AvmString<'gc> {
    #[inline]
    fn from(atom: AvmAtom<'gc>) -> Self {
        Self(atom.0)
    }
}

impl<'gc> From<Gc<'gc, AvmStringRepr<'gc>>> for AvmString<'gc> {
    #[inline]
    fn from(repr: Gc<'gc, AvmStringRepr<'gc>>) -> Self {
        Self(repr)
    }
}

impl Deref for AvmString<'_> {
    type Target = WStr;
    #[inline]
    fn deref(&self) -> &Self::Target {
        self.as_wstr()
    }
}

// Manual equality implementation with fast paths for owned strings.
impl PartialEq for AvmString<'_> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        if Gc::ptr_eq(self.0, other.0) {
            // Fast accept for identical strings.
            true
        } else if self.0.is_interned() && other.0.is_interned() {
            // Fast reject for distinct interned strings.
            false
        } else {
            // Fallback case.
            self.as_wstr() == other.as_wstr()
        }
    }
}

impl<'gc> PartialEq<AvmString<'gc>> for AvmAtom<'gc> {
    fn eq(&self, other: &AvmString<'gc>) -> bool {
        if let Some(atom) = other.as_interned() {
            *self == atom
        } else {
            self.as_wstr() == other.as_wstr()
        }
    }
}

impl<'gc> PartialEq<AvmAtom<'gc>> for AvmString<'gc> {
    #[inline(always)]
    fn eq(&self, other: &AvmAtom<'gc>) -> bool {
        PartialEq::eq(other, self)
    }
}

impl Eq for AvmString<'_> {}

wstr_impl_traits!(impl['gc] manual_eq for AvmString<'gc>);
