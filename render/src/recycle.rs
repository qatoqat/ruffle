//! Emptied `Vec`s kept to be filled again: a frame's command lists, draw lists and vertex data
//! are built anew every frame, and growing fresh ones cost as much as the drawing around them.

use std::cell::RefCell;

/// Most `Vec`s kept, and the most bytes one may hold to be kept (a one-off huge frame's
/// buffers are let go).
const KEEP: usize = 64;
const MAX_BYTES: usize = 4 << 20;

/// A thread's emptied `Vec`s of one element type; declare one in a `thread_local!`.
pub struct VecPool<T>(RefCell<Vec<Vec<T>>>);

impl<T> VecPool<T> {
    pub const fn new() -> Self {
        Self(RefCell::new(Vec::new()))
    }

    /// An empty `Vec`, with the capacity of one given back earlier if there is one.
    pub fn take(&self) -> Vec<T> {
        self.0.borrow_mut().pop().unwrap_or_default()
    }

    /// Empties `vec` and keeps it for `take`.
    pub fn give(&self, mut vec: Vec<T>) {
        let bytes = vec.capacity() * size_of::<T>().max(1);
        if vec.capacity() == 0 || bytes > MAX_BYTES {
            return;
        }
        vec.clear();
        if let Ok(mut pool) = self.0.try_borrow_mut()
            && pool.len() < KEEP
        {
            pool.push(vec);
        }
    }
}

impl<T> Default for VecPool<T> {
    fn default() -> Self {
        Self::new()
    }
}
