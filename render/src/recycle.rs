//! Emptied `Vec`s kept to be filled again: a frame's command lists, draw lists and vertex data
//! are built anew every frame, and growing fresh ones cost as much as the drawing around them.

use std::cell::RefCell;

/// Most `Vec`s kept, and the most bytes one may hold to be kept (a one-off huge frame's
/// buffers are let go).
const KEEP: usize = 64;
const MAX_BYTES: usize = 4 << 20;
/// Most bytes one pool keeps in all (a 40-penguin crowd uses ~7 MB of vertex data): a heavy frame (a room with many layers or big uploads)
/// filled the pools to their high-water mark for good, ~22 MB of vertex data after a room tour.
const MAX_TOTAL_BYTES: usize = 12 << 20;

/// A thread's emptied `Vec`s of one element type; declare one in a `thread_local!`.
pub struct VecPool<T>(RefCell<(Vec<Vec<T>>, usize)>);

impl<T> VecPool<T> {
    pub const fn new() -> Self {
        Self(RefCell::new((Vec::new(), 0)))
    }

    fn bytes(vec: &Vec<T>) -> usize {
        vec.capacity() * size_of::<T>().max(1)
    }

    /// An empty `Vec`, with the capacity of one given back earlier if there is one.
    pub fn take(&self) -> Vec<T> {
        let mut pool = self.0.borrow_mut();
        match pool.0.pop() {
            Some(vec) => {
                pool.1 -= Self::bytes(&vec);
                vec
            }
            None => Vec::new(),
        }
    }

    /// Empties `vec` and keeps it for `take`.
    pub fn give(&self, mut vec: Vec<T>) {
        let bytes = Self::bytes(&vec);
        if vec.capacity() == 0 || bytes > MAX_BYTES {
            return;
        }
        vec.clear();
        if let Ok(mut pool) = self.0.try_borrow_mut()
            && pool.0.len() < KEEP
            && pool.1 + bytes <= MAX_TOTAL_BYTES
        {
            pool.1 += bytes;
            pool.0.push(vec);
        }
    }
}

impl<T> Default for VecPool<T> {
    fn default() -> Self {
        Self::new()
    }
}
