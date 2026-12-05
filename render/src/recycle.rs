//! Emptied `Vec`s kept to be filled again: a frame's command lists, draw lists and vertex data
//! are built anew every frame, and growing fresh ones cost as much as the drawing around them.

use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// Most `Vec`s kept, and the most bytes one may hold to be kept (a one-off huge frame's
/// buffers are let go).
const KEEP: usize = 64;
const MAX_BYTES: usize = 4 << 20;
/// Most bytes one pool keeps in all (a 40-penguin crowd uses ~7 MB of vertex data): a heavy
/// frame (a room with many layers or big uploads) filled the pools to their high-water mark
/// for good, ~22 MB of vertex data after a room tour.
const MAX_TOTAL_BYTES: usize = 12 << 20;
/// Every this many frames a pool lets go of what it holds beyond what the busiest frame of the
/// last two windows filled in the lists it gave back (plus a quarter): what a heavy load frame left behind is freed
/// once the room settles, steady frames still find everything they need.
const TRIM_FRAMES: u64 = 120;
/// A list given back is let go if it holds more than twice what the busiest recent frame
/// filled in all (but never one under this): the lists a frame takes come back to the pool
/// before the next trim and are taken again, so a list grown once by a big load (a 4 MB shape
/// upload) otherwise kept circulating through steady frames that fill a few KB of it, out of
/// reach of the trim. A list holds at most about twice what it was filled with, so steady
/// frames' own lists stay.
const MIN_LIMIT: usize = 64 << 10;

static FRAME: AtomicU64 = AtomicU64::new(0);

/// Called once per rendered frame (by the render backend).
pub fn end_frame() {
    FRAME.fetch_add(1, Relaxed);
}

struct Pool<T> {
    vecs: Vec<Vec<T>>,
    bytes: usize,
    /// The frame `given` counts for, and bytes given back in it.
    frame: u64,
    given: usize,
    /// Busiest frame's bytes in this window and the last one, and when this window began.
    busiest: [usize; 2],
    window: u64,
    /// Most bytes one kept list may hold (see `MIN_LIMIT`); none before the first trim.
    limit: usize,
}

/// A thread's emptied `Vec`s of one element type; declare one in a `thread_local!`.
pub struct VecPool<T>(RefCell<Pool<T>>);

impl<T> VecPool<T> {
    pub const fn new() -> Self {
        Self(RefCell::new(Pool {
            vecs: Vec::new(),
            bytes: 0,
            frame: 0,
            given: 0,
            busiest: [0; 2],
            window: 0,
            limit: usize::MAX,
        }))
    }

    fn bytes(vec: &Vec<T>) -> usize {
        vec.capacity() * size_of::<T>().max(1)
    }

    /// An empty `Vec`, with the capacity of one given back earlier if there is one.
    pub fn take(&self) -> Vec<T> {
        let mut pool = self.0.borrow_mut();
        match pool.vecs.pop() {
            Some(vec) => {
                pool.bytes -= Self::bytes(&vec);
                vec
            }
            None => Vec::new(),
        }
    }

    /// Empties `vec` and keeps it for `take`.
    pub fn give(&self, vec: Vec<T>) {
        let len = vec.len();
        self.give_used(vec, len);
    }

    /// As `give`, for a list already emptied that held `len` elements at most.
    pub fn give_used(&self, mut vec: Vec<T>, len: usize) {
        let bytes = Self::bytes(&vec);
        // What this frame actually used: a recycled list keeps its capacity whatever it held.
        let used = len * size_of::<T>().max(1);
        if vec.capacity() == 0 || bytes > MAX_BYTES {
            return;
        }
        vec.clear();
        let Ok(mut pool) = self.0.try_borrow_mut() else {
            return;
        };
        let now = FRAME.load(Relaxed);
        if pool.frame != now {
            pool.busiest[0] = pool.busiest[0].max(pool.given);
            pool.given = 0;
            pool.frame = now;
            if now >= pool.window + TRIM_FRAMES {
                let keep = pool.busiest[0].max(pool.busiest[1]);
                let keep = keep + keep / 4;
                if pool.bytes > keep {
                    // Keep the biggest lists, which the busiest frames need first.
                    pool.vecs.sort_unstable_by_key(|v| std::cmp::Reverse(v.capacity()));
                    let mut total = 0;
                    let size = size_of::<T>().max(1);
                    let n = pool
                        .vecs
                        .iter()
                        .take_while(|v| {
                            total += v.capacity() * size;
                            total <= keep
                        })
                        .count();
                    pool.vecs.truncate(n);
                    pool.bytes = pool.vecs.iter().map(|v| v.capacity() * size).sum();
                }
                pool.limit = keep.saturating_mul(2).max(MIN_LIMIT);
                pool.busiest = [0, pool.busiest[0]];
                pool.window = now;
            }
        }
        pool.given += used;
        if bytes <= pool.limit && pool.vecs.len() < KEEP && pool.bytes + bytes <= MAX_TOTAL_BYTES {
            pool.bytes += bytes;
            pool.vecs.push(vec);
        }
    }
}

impl<T> Default for VecPool<T> {
    fn default() -> Self {
        Self::new()
    }
}
