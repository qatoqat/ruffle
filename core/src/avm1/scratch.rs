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

use super::Value;
use std::cell::{Cell, RefCell};
use std::ops::Deref;

/// Most buffers kept, and the largest kept (a one-off huge call's buffer is let go).
const KEEP: usize = 32;
const MAX_LEN: usize = 256;

thread_local! {
    static ARGS: RefCell<Vec<Vec<Value<'static>>>> = const { RefCell::new(Vec::new()) };
    static REGISTERS: RefCell<Vec<Vec<Cell<Value<'static>>>>> = const { RefCell::new(Vec::new()) };
}

/// A call's arguments, given back to the pool when dropped.
pub struct Args<'gc>(Vec<Value<'gc>>);

impl<'gc> Args<'gc> {
    pub fn take() -> Self {
        let vec = ARGS.with(|pool| pool.borrow_mut().pop()).unwrap_or_default();
        debug_assert!(vec.is_empty());
        // SAFETY: the pooled vector is empty, and `Value<'static>` and `Value<'gc>` have the
        // same layout.
        Self(unsafe { std::mem::transmute::<Vec<Value<'static>>, Vec<Value<'gc>>>(vec) })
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
        let mut vec = std::mem::take(&mut self.0);
        if vec.capacity() == 0 || vec.capacity() > MAX_LEN {
            return;
        }
        vec.clear();
        // SAFETY: empty, see `take`.
        let vec = unsafe { std::mem::transmute::<Vec<Value<'_>>, Vec<Value<'static>>>(vec) };
        // The pool may already be gone if this runs while the thread exits.
        #[expect(
            clippy::let_underscore_must_use,
            reason = "once the pool is gone the buffer is simply freed"
        )]
        let _ = ARGS.try_with(|pool| {
            if let Ok(mut pool) = pool.try_borrow_mut()
                && pool.len() < KEEP
            {
                pool.push(vec);
            }
        });
    }
}

/// A function's registers, all `undefined` to begin with, given back when dropped.
pub struct Registers<'gc>(Vec<Cell<Value<'gc>>>);

impl<'gc> Registers<'gc> {
    pub fn new(count: usize) -> Self {
        let vec = REGISTERS
            .with(|pool| pool.borrow_mut().pop())
            .unwrap_or_default();
        debug_assert!(vec.is_empty());
        // SAFETY: empty, see `Args::take`; `Cell` doesn't change the layout.
        let mut vec = unsafe {
            std::mem::transmute::<Vec<Cell<Value<'static>>>, Vec<Cell<Value<'gc>>>>(vec)
        };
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
        let mut vec = std::mem::take(&mut self.0);
        if vec.capacity() == 0 || vec.capacity() > MAX_LEN {
            return;
        }
        vec.clear();
        // SAFETY: empty, see `Args::take`.
        let vec = unsafe {
            std::mem::transmute::<Vec<Cell<Value<'_>>>, Vec<Cell<Value<'static>>>>(vec)
        };
        // The pool may already be gone if this runs while the thread exits.
        #[expect(
            clippy::let_underscore_must_use,
            reason = "once the pool is gone the buffer is simply freed"
        )]
        let _ = REGISTERS.try_with(|pool| {
            if let Ok(mut pool) = pool.try_borrow_mut()
                && pool.len() < KEEP
            {
                pool.push(vec);
            }
        });
    }
}

#[cfg(test)]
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
}
