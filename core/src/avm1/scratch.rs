//! Reused buffers for the per-call work of AVM1: a call's arguments and a function's registers
//! were a fresh allocation on every call (about 15% of all allocations in a crowded room).
//!
//! The pools hold only empty buffers, stored with their `'gc` lifetime erased: a buffer is
//! cleared (every value dropped or reset) before it goes back, so no GC pointer outlives the
//! call that used it, and `Value` has the same layout whatever its lifetime.
//!
//! While in use, a buffer holds GC pointers that the collector does not trace. That is sound
//! only because gc-arena cannot collect inside `mutate`, and a buffer never outlives the
//! `mutate` call that took it (it is dropped with the activation that used it). Any change
//! that lets a collection run while AVM1 code is on the stack (such as incremental collection
//! inside a frame) must root these buffers first.

#![deny(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

use super::Value;
use std::cell::{Cell, RefCell};
use std::mem::ManuallyDrop;
use std::ops::Deref;
use std::thread::LocalKey;

/// Most buffers kept, and the largest kept (a one-off huge call's buffer is let go).
const KEEP: usize = 32;
const MAX_LEN: usize = 256;

type Pool<T> = RefCell<Vec<Vec<T>>>;

thread_local! {
    static ARGS: Pool<Value<'static>> = const { RefCell::new(Vec::new()) };
    static REGISTERS: Pool<Cell<Value<'static>>> = const { RefCell::new(Vec::new()) };
}

/// Empties `vec` and reuses its allocation for a `Vec<U>`.
///
/// This is how a buffer changes its `'gc` lifetime on its way in and out of a pool.
/// (`transmute::<Vec<T>, Vec<U>>` would be shorter, but `Vec`'s layout is not guaranteed.)
fn recycle<T, U>(vec: Vec<T>) -> Vec<U> {
    const {
        assert!(size_of::<T>() == size_of::<U>());
        assert!(align_of::<T>() == align_of::<U>());
    }
    let mut vec = ManuallyDrop::new(vec);
    vec.clear();
    let (ptr, capacity) = (vec.as_mut_ptr(), vec.capacity());
    // SAFETY: `ptr` comes from a `Vec<T>` of this capacity, so the global allocator gave it the
    // layout of `capacity` `T`s, which is that of `capacity` `U`s (same size and alignment,
    // asserted above). The length is 0, so no `U` is ever read from it. The old `Vec` is not
    // dropped (`ManuallyDrop`), so the allocation keeps exactly one owner.
    unsafe { Vec::from_raw_parts(ptr.cast::<U>(), 0, capacity) }
}

/// An empty buffer from `pool`, or a new one.
fn take<P: 'static, T>(pool: &'static LocalKey<Pool<P>>) -> Vec<T> {
    let vec = pool
        .with(|pool| pool.borrow_mut().pop())
        .unwrap_or_default();
    debug_assert!(vec.is_empty());
    recycle(vec)
}

/// Empties `vec` and gives it back to `pool`, unless it is too big or the pool is full.
fn give_back<P: 'static, T>(pool: &'static LocalKey<Pool<P>>, vec: Vec<T>) {
    if vec.capacity() == 0 || vec.capacity() > MAX_LEN {
        return;
    }
    let vec = recycle::<T, P>(vec);
    // The pool may already be gone if this runs while the thread exits.
    #[expect(
        clippy::let_underscore_must_use,
        reason = "once the pool is gone the buffer is simply freed"
    )]
    let _ = pool.try_with(|pool| {
        if let Ok(mut pool) = pool.try_borrow_mut()
            && pool.len() < KEEP
        {
            pool.push(vec);
        }
    });
}

/// A call's arguments, given back to the pool when dropped.
pub struct Args<'gc>(Vec<Value<'gc>>);

impl<'gc> Args<'gc> {
    pub fn take() -> Self {
        Self(take(&ARGS))
    }

    pub fn push(&mut self, value: Value<'gc>) {
        self.0.push(value);
    }
}

impl<'gc> Deref for Args<'gc> {
    type Target = [Value<'gc>];
    fn deref(&self) -> &[Value<'gc>] {
        &self.0
    }
}

impl Drop for Args<'_> {
    fn drop(&mut self) {
        give_back(&ARGS, std::mem::take(&mut self.0));
    }
}

/// A function's registers, all `undefined` to begin with, given back when dropped.
pub struct Registers<'gc>(Vec<Cell<Value<'gc>>>);

impl<'gc> Registers<'gc> {
    pub fn new(count: usize) -> Self {
        let mut vec: Vec<Cell<Value<'gc>>> = take(&REGISTERS);
        vec.resize_with(count, || Cell::new(Value::Undefined));
        Self(vec)
    }
}

impl<'gc> Deref for Registers<'gc> {
    type Target = [Cell<Value<'gc>>];
    fn deref(&self) -> &[Cell<Value<'gc>>] {
        &self.0
    }
}

impl Drop for Registers<'_> {
    fn drop(&mut self) {
        give_back(&REGISTERS, std::mem::take(&mut self.0));
    }
}

// Every test runs on a thread of its own.
#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;

    #[test]
    fn buffer_dropped_after_its_pool_is_gone() {
        thread_local! {
            static HOLDER: RefCell<Option<Args<'static>>> = const { RefCell::new(None) };
        }

        // Thread-local destructors run in reverse order of first use, so touching `HOLDER`
        // before `ARGS` makes the held buffer drop after the pool is destroyed.
        std::thread::spawn(|| {
            HOLDER.with(|_| {});
            let mut args = Args::take();
            args.push(Value::Undefined);
            HOLDER.with(|holder| *holder.borrow_mut() = Some(args));
        })
        .join()
        .expect("dropping a buffer during thread exit must not panic");
    }

    #[test]
    fn buffers_are_reused() {
        // On a fresh thread, so no other test shares the pools.
        std::thread::spawn(|| {
            let mut args = Args::take();
            args.push(Value::Undefined);
            let first = args.as_ptr();
            drop(args);
            let args = Args::take();
            assert!(args.is_empty());
            assert_eq!(args.as_ptr(), first);

            let registers = Registers::new(4);
            let first = registers.as_ptr();
            drop(registers);
            let registers = Registers::new(2);
            assert_eq!(registers.len(), 2);
            assert_eq!(registers.as_ptr(), first);
        })
        .join()
        .expect("test thread");
    }

    #[test]
    fn oversized_buffers_are_not_kept() {
        std::thread::spawn(|| {
            drop(Registers::new(MAX_LEN + 1));
            assert_eq!(REGISTERS.with(|pool| pool.borrow().len()), 0);
            drop(Registers::new(1));
            assert_eq!(REGISTERS.with(|pool| pool.borrow().len()), 1);
        })
        .join()
        .expect("test thread");
    }
}
