// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of BitSet.java (asc.util)
//!
//! Owner: WP F1. The def/use bit sets of the flow analysis: block
//! `def_bits`/`gen_bits`/`kill_bits`/`in_bits`/`out_bits`, `Slot.def_bits`,
//! `ReferenceValue.ud_bits`, ConstantEvaluator's `rch_bits`.
//!
//! # Mapping
//!
//! - A Java `BitSet` reference is `Option<BitSet>`; `null` is `None`. The
//!   Java `static` operations, which all accept `null`, are the free
//!   functions of this module and take `Option<&BitSet>`.
//! - Java's `long[] bits` is [`BitSet::bits`]. A Java array is either `null`
//!   or has at least one word (every allocation is `(nbits+63)>>6` words with
//!   `nbits > 0`, or `size(s)>>6` / `i+1` words of a larger set), so an
//!   empty `Vec` is exactly the Java `null` array.
//! - The operations that **mutate their target in place** and return it
//!   (`set(BitSet,BitSet)`, `set(BitSet,int,boolean)`, `reset_set`) take
//!   `&mut Option<BitSet>`. Every asc call site assigns the result back to
//!   the variable it passed as the target (`x = reset_set(x, r, s)`), so
//!   `reset_set(&mut x, r, s)` is the same thing: the target object is
//!   changed in place, or a new one is stored when the target was `null`.
//! - `and`/`or`/`xor`/`copy` return a new value. Java's `or`/`xor` return one
//!   of their *arguments* (not a copy) when the other is empty; here that is
//!   a clone. Every asc caller only reads those results, so the aliasing is
//!   unobservable — except for one alias that is **not** created here:
//!   ConstantEvaluator's `rch_bits = node.block.in_bits` (see
//!   [`reset_set`]).
//! - Java `equals`/`hashCode` are the `PartialEq`/`Hash` impls (trailing
//!   zero words do not matter). `toString` (debug only) is `Display`.
//! - Java's `assert index >= 0` checks are off in the jar. A negative index
//!   would then throw `ArrayIndexOutOfBoundsException`; here it panics with
//!   an `asc:` message (an ICE).

use std::fmt;
use std::hash::{Hash, Hasher};

/// `macromedia.asc.util.BitSet`: `long[] bits` (an empty `Vec` is Java's
/// `null` array). A Java `null` `BitSet` reference is `Option<BitSet>::None`
/// at the use sites.
#[derive(Clone, Debug, Default)]
pub struct BitSet {
    /// `bits` (64 bits per word, bit `i` in word `i >> 6`).
    pub bits: Vec<u64>,
}

impl BitSet {
    /// `new BitSet(nbits)`: `(nbits+63)>>6` zero words, or the `null` array
    /// when `nbits <= 0`.
    // java: BitSet.java:30 BitSet(int)
    fn with_size(nbits: i32) -> BitSet {
        let words = if nbits > 0 {
            ((nbits as i64 + 63) >> 6) as usize
        } else {
            0
        };
        BitSet {
            bits: vec![0; words],
        }
    }

    /// `new BitSet(s)`: a copy of `s`'s words.
    // java: BitSet.java:37 BitSet(BitSet)
    fn copy_of(s: &BitSet) -> BitSet {
        let mut t = BitSet::with_size(size(Some(s)));
        if size(Some(s)) > 0 {
            t.bits.copy_from_slice(&s.bits);
        }
        t
    }

    /// `this = this & ~r` over the common length.
    // java: BitSet.java:57 reset(BitSet)
    fn reset(&mut self, r: Option<&BitSet>) {
        let minlen = (size(Some(self)).min(size(r)) >> 6) as usize;
        if let Some(r) = r {
            for i in 0..minlen {
                self.bits[i] &= !r.bits[i];
            }
        }
    }

    /// `this = this | s`, growing `this` to `s`'s length first.
    // java: BitSet.java:84 set(BitSet)
    fn set_from(&mut self, s: Option<&BitSet>) {
        if size(s) > size(Some(self)) {
            // `new long[size(s)>>6]` plus the old words.
            self.bits.resize((size(s) >> 6) as usize, 0);
        }
        if let Some(s) = s {
            for i in (0..s.bits.len()).rev() {
                self.bits[i] |= s.bits[i];
            }
        }
    }

    /// The instance `isEmpty()`: no bit is set.
    // java: BitSet.java:146 isEmpty()
    pub fn is_empty(&self) -> bool {
        self.bits.iter().rev().all(|&w| w == 0)
    }

    /// The instance `get(index)`.
    // java: BitSet.java:160 get(int)
    fn get_bit(&self, index: i32) -> bool {
        let i = (index >> 6) as usize;
        i < self.bits.len() && self.bits[i] & (1u64 << (index & 63)) != 0
    }
}

/// `BitSet.size(s)`: the capacity in bits (`0` for `null`).
// java: BitSet.java:155 size(BitSet)
fn size(s: Option<&BitSet>) -> i32 {
    s.map_or(0, |s| (s.bits.len() as i32) << 6)
}

/// `BitSet.and(a, b)`: `null` if either is empty, else the word-wise `and`
/// over the shorter length.
// java: BitSet.java:44 and(BitSet, BitSet)
pub fn and(a: Option<&BitSet>, b: Option<&BitSet>) -> Option<BitSet> {
    let (Some(a), Some(b)) = (a, b) else {
        return None;
    };
    if a.is_empty() || b.is_empty() {
        return None;
    }
    let minsize = size(Some(a)).min(size(Some(b)));
    let minlen = (minsize >> 6) as usize;
    let mut t = BitSet::with_size(minsize);
    for i in 0..minlen {
        t.bits[i] = a.bits[i] & b.bits[i];
    }
    Some(t)
}

/// `BitSet.or(a, b)`. If one side is empty the result is the other side
/// as it is (even `null`, or a non-`null` set without bits).
// java: BitSet.java:64 or(BitSet, BitSet)
pub fn or(a: Option<&BitSet>, b: Option<&BitSet>) -> Option<BitSet> {
    combine(a, b, |x, y| x | y)
}

/// `BitSet.xor(a, b)`. If one side is empty the result is the other side
/// as it is.
// java: BitSet.java:122 xor(BitSet, BitSet)
pub fn xor(a: Option<&BitSet>, b: Option<&BitSet>) -> Option<BitSet> {
    combine(a, b, |x, y| x ^ y)
}

/// The shared body of `or` and `xor` (the Java methods are identical
/// except for the operator).
// java: n/a — common body of BitSet.java:64 or and :122 xor
fn combine(a: Option<&BitSet>, b: Option<&BitSet>, op: fn(u64, u64) -> u64) -> Option<BitSet> {
    if is_empty(a) {
        return b.cloned();
    }
    if is_empty(b) {
        return a.cloned();
    }
    let (a, b) = (a?, b?);
    let minlen = (size(Some(a)).min(size(Some(b))) >> 6) as usize;
    let maxlen = size(Some(a)).max(size(Some(b))) >> 6;
    let mut t = BitSet::with_size(maxlen << 6);
    for i in 0..minlen {
        t.bits[i] = op(a.bits[i], b.bits[i]);
    }
    // Java copies the tail of `a` if `a` is longer, else the tail of `b`.
    if a.bits.len() > minlen {
        t.bits[minlen..a.bits.len()].copy_from_slice(&a.bits[minlen..]);
    } else if b.bits.len() > minlen {
        t.bits[minlen..b.bits.len()].copy_from_slice(&b.bits[minlen..]);
    }
    Some(t)
}

/// `target = BitSet.set(target, s)`: `target |= s`, creating `target` when
/// it is `null` and `s` has any capacity. With an `s` of capacity 0 the
/// target is left as it is (even `null`).
// java: BitSet.java:98 set(BitSet, BitSet)
pub fn set(target: &mut Option<BitSet>, s: Option<&BitSet>) {
    if size(s) > 0 {
        target
            .get_or_insert_with(|| BitSet::with_size(size(s)))
            .set_from(s);
    }
}

/// `target = BitSet.reset_set(target, r, s)`: `target = (target & ~r) | s`,
/// in place. A `null` target stays `null` when `s` is `null`; otherwise a
/// new set is created for it.
///
/// In-place matters for one caller: ConstantEvaluator's `checkFeature` sets
/// `rch_bits = node.block.in_bits` (the same object), so its later
/// `rch_bits = reset_set(rch_bits, …)` also changes that block's `in_bits`
/// while `in_bits` was not `null`. The Rust port of that pass must apply the
/// call to the block's `in_bits` in that state (G1–G3).
// java: BitSet.java:109 reset_set(BitSet, BitSet, BitSet)
pub fn reset_set(target: &mut Option<BitSet>, r: Option<&BitSet>, s: Option<&BitSet>) {
    if let Some(t) = target.as_mut() {
        t.reset(r);
    }
    if s.is_some() {
        target
            .get_or_insert_with(|| BitSet::with_size(size(s)))
            .set_from(s);
    }
}

/// `BitSet.isEmpty(b)`: `null` or no bit set.
// java: BitSet.java:141 isEmpty(BitSet)
pub fn is_empty(b: Option<&BitSet>) -> bool {
    b.is_none_or(BitSet::is_empty)
}

/// `BitSet.get(b, index)`: `false` for `null` or past the end.
// java: BitSet.java:167 get(BitSet, int)
pub fn get(b: Option<&BitSet>, index: i32) -> bool {
    assert!(index >= 0, "asc: BitSet.get with a negative index");
    b.is_some_and(|b| b.get_bit(index))
}

/// `target = BitSet.set(target, index, value)`: sets or clears one bit,
/// growing the array to exactly `(index>>6)+1` words when `index` is past
/// the capacity (creating `target` when it is `null`, even to clear a bit).
// java: BitSet.java:172 set(BitSet, int, boolean)
pub fn set_index(target: &mut Option<BitSet>, index: i32, value: bool) {
    assert!(index >= 0, "asc: BitSet.set with a negative index");
    let i = (index >> 6) as usize;
    if index >= size(target.as_ref()) {
        let t = target.get_or_insert_with(|| BitSet::with_size(index + 1));
        t.bits.resize(i + 1, 0);
    }
    let t = target.as_mut().expect("asc: BitSet.set target was grown");
    if value {
        t.bits[i] |= 1u64 << (index & 63);
    } else {
        t.bits[i] &= !(1u64 << (index & 63));
    }
}

/// `BitSet.copy(s)`: a new set with `s`'s words, or `null` when `s` is
/// empty.
// java: BitSet.java:192 copy(BitSet)
pub fn copy(s: Option<&BitSet>) -> Option<BitSet> {
    s.filter(|s| !s.is_empty()).map(BitSet::copy_of)
}

/// `BitSet.equals(a, b)`: the same bits, ignoring trailing zero words; a
/// `null` set equals an empty one.
// java: BitSet.java:204 equals(BitSet, BitSet)
pub fn equals(a: Option<&BitSet>, b: Option<&BitSet>) -> bool {
    let minlen = (size(a).min(size(b)) >> 6) as usize;
    let wa = a.map_or(&[][..], |a| &a.bits[..]);
    let wb = b.map_or(&[][..], |b| &b.bits[..]);
    wa[..minlen] == wb[..minlen]
        && wa[minlen..].iter().all(|&w| w == 0)
        && wb[minlen..].iter().all(|&w| w == 0)
}

impl PartialEq for BitSet {
    // java: BitSet.java:197 equals(Object)
    fn eq(&self, other: &BitSet) -> bool {
        equals(Some(self), Some(other))
    }
}

impl Eq for BitSet {}

impl BitSet {
    /// `hashCode()`: the words xor-ed into a Java `int` (`h ^= bits[i]`
    /// keeps the low 32 bits).
    // java: BitSet.java:221 hashCode()
    pub fn hash_code(&self) -> i32 {
        self.bits
            .iter()
            .rev()
            .fold(0i32, |h, &w| (h as i64 ^ w as i64) as i32)
    }
}

impl Hash for BitSet {
    // java: BitSet.java:221 hashCode()
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.hash_code().hash(state);
    }
}

/// `BitSet.and_count(a, b)`: the number of bits set in both, over the
/// shorter length.
// java: BitSet.java:230 and_count(BitSet, BitSet)
pub fn and_count(a: Option<&BitSet>, b: Option<&BitSet>) -> i32 {
    let minlen = (size(a).min(size(b)) >> 6) as usize;
    match (a, b) {
        (Some(a), Some(b)) => (0..minlen).map(|i| bit_count(a.bits[i] & b.bits[i])).sum(),
        _ => 0,
    }
}

/// `BitSet.count(s)`: the number of bits set.
// java: BitSet.java:239 count(BitSet)
pub fn count(s: Option<&BitSet>) -> i32 {
    s.map_or(0, |s| s.bits.iter().map(|&w| bit_count(w)).sum())
}

/// `BitSet.bitCount(val)`: Java's table-free population count, which is
/// exactly `count_ones` (at most 64, so the `& 0xff` never truncates).
// java: BitSet.java:255 bitCount(long)
fn bit_count(val: u64) -> i32 {
    val.count_ones() as i32
}

/// `BitSet.nextSetBit(s, i)`: the lowest set bit at or above `i`, or `-1`.
/// Java's byte-table search finds the lowest set bit of the first non-zero
/// (masked) word, which is `trailing_zeros`.
// java: BitSet.java:327 nextSetBit(BitSet, int)
pub fn next_set_bit(s: Option<&BitSet>, i: i32) -> i32 {
    assert!(i >= 0, "asc: BitSet.nextSetBit with a negative index");
    let Some(s) = s else {
        return -1;
    };
    let j = (i >> 6) as usize;
    if j >= s.bits.len() {
        return -1;
    }
    // Clear the bits below `i` in the first word.
    let first = s.bits[j] & !((1u64 << (i & 63)) - 1);
    std::iter::once(first)
        .chain(s.bits[j + 1..].iter().copied())
        .enumerate()
        .find(|&(_, w)| w != 0)
        .map_or(-1, |(k, w)| {
            (((j + k) as i32) << 6) + w.trailing_zeros() as i32
        })
}

/// The set bits in ascending order (Java's
/// `for (i = nextSetBit(s,0); i >= 0; i = nextSetBit(s,i+1))` loop).
// java: n/a — iterator form of the nextSetBit loops (FlowGraphEmitter.java:96, :204)
pub fn iter_set_bits(s: Option<&BitSet>) -> impl Iterator<Item = i32> + '_ {
    let mut n = next_set_bit(s, 0);
    std::iter::from_fn(move || {
        let cur = n;
        if cur < 0 {
            return None;
        }
        n = next_set_bit(s, cur + 1);
        Some(cur)
    })
}

/// The Java `gen_bits` mask of a def number: `set(null, n, true)` (what
/// `FlowGraphEmitter.NewDef` returns). The AST stores the number
/// (`SetExpression::gen_bits` and friends); `None` is Java's `null` mask.
// java: n/a — rebuilds the BitSet that FlowGraphEmitter.java:77 NewDef returned
pub fn def_mask(def: Option<u32>) -> Option<BitSet> {
    let mut m = None;
    if let Some(n) = def {
        set_index(&mut m, n as i32, true);
    }
    m
}

impl fmt::Display for BitSet {
    /// `{1, 5, 64}`.
    // java: BitSet.java:265 toString()
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("{")?;
        for (k, i) in iter_set_bits(Some(self)).enumerate() {
            if k > 0 {
                f.write_str(", ")?;
            }
            write!(f, "{i}")?;
        }
        f.write_str("}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bs(words: &[u64]) -> Option<BitSet> {
        Some(BitSet {
            bits: words.to_vec(),
        })
    }

    /// Java's `bitCount` algorithm, literally.
    fn java_bit_count(mut val: u64) -> i32 {
        val = val.wrapping_sub((val & 0xaaaa_aaaa_aaaa_aaaa) >> 1);
        val = (val & 0x3333_3333_3333_3333) + ((val >> 2) & 0x3333_3333_3333_3333);
        val = (val.wrapping_add(val >> 4)) & 0x0f0f_0f0f_0f0f_0f0f;
        val = val.wrapping_add(val >> 8);
        val = val.wrapping_add(val >> 16);
        ((val as i32).wrapping_add((val >> 32) as i32)) & 0xff
    }

    #[test]
    fn bit_count_matches_java() {
        for v in [
            0u64,
            1,
            u64::MAX,
            0x8000_0000_0000_0001,
            0xdead_beef_cafe_babe,
            0x0f0f,
        ] {
            assert_eq!(bit_count(v), java_bit_count(v), "{v:#x}");
        }
    }

    #[test]
    fn set_index_grows_to_exactly_the_word() {
        let mut t = None;
        set_index(&mut t, 3, true);
        assert_eq!(t.as_ref().unwrap().bits, vec![8]);
        set_index(&mut t, 130, true);
        assert_eq!(t.as_ref().unwrap().bits, vec![8, 0, 4]);
        set_index(&mut t, 3, false);
        assert_eq!(t.as_ref().unwrap().bits, vec![0, 0, 4]);
        // Clearing a bit of a null set creates a set without bits.
        let mut u = None;
        set_index(&mut u, 70, false);
        assert_eq!(u.as_ref().unwrap().bits, vec![0, 0]);
        assert!(get(t.as_ref(), 130) && !get(t.as_ref(), 3) && !get(t.as_ref(), 999));
        assert!(!get(None, 0));
    }

    #[test]
    fn set_creates_or_grows_the_target() {
        let mut t = None;
        set(&mut t, None);
        assert!(t.is_none());
        // A set of capacity 0 leaves a null target null.
        set(&mut t, Some(&BitSet::default()));
        assert!(t.is_none());
        set(&mut t, bs(&[1]).as_ref());
        assert_eq!(t.as_ref().unwrap().bits, vec![1]);
        set(&mut t, bs(&[2, 0, 4]).as_ref());
        assert_eq!(t.as_ref().unwrap().bits, vec![3, 0, 4]);
        // A shorter `s` does not shrink the target.
        set(&mut t, bs(&[8]).as_ref());
        assert_eq!(t.as_ref().unwrap().bits, vec![11, 0, 4]);
    }

    #[test]
    fn reset_set_is_and_not_then_or() {
        let mut t = bs(&[0b1111, 1]);
        reset_set(&mut t, bs(&[0b0101]).as_ref(), bs(&[0b1_0000]).as_ref());
        assert_eq!(t.as_ref().unwrap().bits, vec![0b1_1010, 1]);
        // null target and null s stay null.
        let mut n = None;
        reset_set(&mut n, bs(&[1]).as_ref(), None);
        assert!(n.is_none());
        // A non-null s without bits gives a target without bits.
        reset_set(&mut n, None, Some(&BitSet::default()));
        assert_eq!(n, Some(BitSet::default()));
        assert!(n.as_ref().unwrap().bits.is_empty());
        // r longer than the target only clears the common words.
        let mut t = bs(&[3]);
        reset_set(&mut t, bs(&[1, 1]).as_ref(), None);
        assert_eq!(t.as_ref().unwrap().bits, vec![2]);
    }

    #[test]
    fn and_or_xor() {
        assert_eq!(
            and(bs(&[0b110]).as_ref(), bs(&[0b011, 7]).as_ref()),
            bs(&[0b010])
        );
        assert_eq!(
            and(bs(&[0b110]).as_ref(), bs(&[0b011, 7]).as_ref())
                .unwrap()
                .bits
                .len(),
            1
        );
        assert_eq!(and(None, bs(&[1]).as_ref()), None);
        // and of disjoint non-empty sets is a set of zeros, not null.
        assert_eq!(
            and(bs(&[1]).as_ref(), bs(&[2]).as_ref()).unwrap().bits,
            vec![0]
        );
        assert_eq!(and(bs(&[0]).as_ref(), bs(&[2]).as_ref()), None);

        let o = or(bs(&[1]).as_ref(), bs(&[2, 0, 5]).as_ref()).unwrap();
        assert_eq!(o.bits, vec![3, 0, 5]);
        let o = or(bs(&[1, 9]).as_ref(), bs(&[2]).as_ref()).unwrap();
        assert_eq!(o.bits, vec![3, 9]);
        // Empty side: the other side as it is.
        assert_eq!(or(bs(&[0, 0]).as_ref(), None), None);
        assert_eq!(or(None, bs(&[0, 0]).as_ref()).unwrap().bits, vec![0, 0]);
        let x = xor(bs(&[0b110, 1]).as_ref(), bs(&[0b011]).as_ref()).unwrap();
        assert_eq!(x.bits, vec![0b101, 1]);
        assert_eq!(xor(None, bs(&[4]).as_ref()), bs(&[4]));
        assert_eq!(xor(bs(&[4]).as_ref(), bs(&[0]).as_ref()), bs(&[4]));
    }

    #[test]
    fn copy_equals_and_hash() {
        assert_eq!(copy(bs(&[0, 0]).as_ref()), None);
        assert_eq!(copy(None), None);
        assert_eq!(copy(bs(&[0, 2]).as_ref()).unwrap().bits, vec![0, 2]);
        assert!(equals(bs(&[1]).as_ref(), bs(&[1, 0, 0]).as_ref()));
        assert!(equals(None, bs(&[0]).as_ref()));
        assert!(!equals(None, bs(&[0, 1]).as_ref()));
        assert!(!equals(bs(&[1]).as_ref(), bs(&[2]).as_ref()));
        assert_eq!(BitSet { bits: vec![5] }, BitSet { bits: vec![5, 0] });
        // hashCode: low 32 bits of the xor of the words.
        let h = BitSet {
            bits: vec![0x1_0000_0003, 0xffff_ffff_0000_0001],
        };
        assert_eq!(h.hash_code(), 2);
        assert_eq!(
            BitSet {
                bits: vec![0x8000_0000]
            }
            .hash_code(),
            i32::MIN
        );
    }

    #[test]
    fn counts() {
        assert_eq!(
            and_count(bs(&[0b111, 1]).as_ref(), bs(&[0b101]).as_ref()),
            2
        );
        assert_eq!(and_count(None, bs(&[1]).as_ref()), 0);
        assert_eq!(count(bs(&[u64::MAX, 1]).as_ref()), 65);
        assert_eq!(count(None), 0);
    }

    #[test]
    fn next_set_bit_walks_every_bit() {
        let s = bs(&[0x8000_0000_0000_0001, 0, 1 << 40 | 1 << 9]);
        let got: Vec<i32> = iter_set_bits(s.as_ref()).collect();
        assert_eq!(got, vec![0, 63, 128 + 9, 128 + 40]);
        assert_eq!(next_set_bit(s.as_ref(), 64), 137);
        assert_eq!(next_set_bit(s.as_ref(), 169), -1);
        assert_eq!(next_set_bit(s.as_ref(), 10_000), -1);
        assert_eq!(next_set_bit(None, 0), -1);
        // Exhaustive check of every single-bit word position.
        for b in 0..64 {
            assert_eq!(next_set_bit(bs(&[0, 1 << b]).as_ref(), 3), 64 + b);
        }
        assert_eq!(
            BitSet {
                bits: vec![0b1001, 1]
            }
            .to_string(),
            "{0, 3, 64}"
        );
        assert_eq!(BitSet::default().to_string(), "{}");
    }

    #[test]
    fn def_mask_is_one_bit() {
        assert_eq!(def_mask(None), None);
        assert_eq!(def_mask(Some(65)).unwrap().bits, vec![0, 2]);
    }
}
