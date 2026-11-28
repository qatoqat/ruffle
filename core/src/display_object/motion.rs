//! Smooth motion: between two movie frames, objects that moved in the latest one are drawn
//! part of the way from where they were to where they are, so motion looks continuous at the
//! display's rate. Only drawing is affected; scripts, hit tests and bounds see real positions.

use ruffle_render::matrix::Matrix;
use std::cell::Cell;
use swf::Twips;

/// Moves longer than this (in either axis) are teleports, not motion: they snap.
const MAX_STEP: i32 = 100 * Twips::TWIPS_PER_PIXEL;
/// Scale or rotation changes bigger than this (in any matrix entry) snap too: an object
/// drawn once at its art's size and scaled down the next frame must not shrink into place.
const MAX_RESIZE: f32 = 0.2;

thread_local! {
    /// Counts movie frames run on this thread (by any player).
    static EPOCH: Cell<u32> = const { Cell::new(0) };
    /// The latest epoch in which something drawn before moved.
    static MOVED: Cell<u32> = const { Cell::new(0) };
    /// While a frame is drawn smoothly: the epoch it shows and how far into it (0..=1).
    static DRAW: Cell<Option<(u32, f32)>> = const { Cell::new(None) };
}

/// Starts a movie frame; returns its epoch.
pub fn next_epoch() -> u32 {
    EPOCH.with(|e| {
        e.set(e.get().wrapping_add(1).max(1));
        e.get()
    })
}

/// Whether something that had been drawn moved during the given frame.
pub fn moved_in(epoch: u32) -> bool {
    MOVED.with(|m| m.get()) == epoch
}

/// Sets (or, with None, ends) a smooth draw showing `epoch` at `alpha` of the way through.
pub fn set_draw(draw: Option<(u32, f32)>) {
    DRAW.with(|d| d.set(draw));
}

/// An object's motion within the current frame.
#[derive(Clone, Copy, Default)]
pub struct Motion {
    /// Where the object was before it first moved in `epoch`.
    from: Matrix,
    epoch: u32,
    /// Drawn at least once while smoothing: only then is a move worth tweening.
    drawn: bool,
    /// The epoch it was first drawn in.
    born: u32,
    /// Tweened: an object settled on screen for a while (SETTLED frames), or one that also
    /// moved the frame before (a walk, an animation); not a new object put into place.
    moving: bool,
}

/// Frames after which an object counts as settled (a second at most movies' rate): moves of
/// newer objects are tweened only while they keep moving.
const SETTLED: u32 = 24;

impl Motion {
    /// Notes a move away from `old`; returns the updated motion, if it changed.
    pub fn moved(self, old: Matrix) -> Option<Self> {
        if !self.drawn {
            return None;
        }
        let epoch = EPOCH.with(|e| e.get());
        if self.epoch == epoch {
            return None;
        }
        let moving =
            self.epoch == epoch.wrapping_sub(1) || epoch.wrapping_sub(self.born) >= SETTLED;
        if moving {
            MOVED.with(|m| m.set(epoch));
        }
        Some(Self {
            from: old,
            epoch,
            moving,
            ..self
        })
    }

    /// The matrix to draw for an object now at `to`, and the updated motion, if it changed.
    pub fn draw(self, to: Matrix) -> (Matrix, Option<Self>) {
        let Some((epoch, alpha)) = DRAW.with(|d| d.get()) else {
            return (to, None);
        };
        if !self.drawn {
            let drawn = Self {
                drawn: true,
                born: epoch,
                ..self
            };
            return (to, Some(drawn));
        }
        if self.epoch != epoch || !self.moving {
            return (to, None);
        }
        (blend(self.from, to, alpha), None)
    }
}

fn blend(from: Matrix, to: Matrix, alpha: f32) -> Matrix {
    let dx = to.tx.get() - from.tx.get();
    let dy = to.ty.get() - from.ty.get();
    let flipped = (from.a * from.d - from.b * from.c).signum()
        != (to.a * to.d - to.b * to.c).signum()
        || from.a.signum() != to.a.signum()
        || from.d.signum() != to.d.signum();
    let resized = [(from.a, to.a), (from.b, to.b), (from.c, to.c), (from.d, to.d)]
        .iter()
        .any(|(f, t)| (t - f).abs() > MAX_RESIZE);
    if dx.abs() > MAX_STEP || dy.abs() > MAX_STEP || flipped || resized {
        return to;
    }
    let mix = |f: f32, t: f32| f + (t - f) * alpha;
    let step = |f: Twips, d: i32| Twips::new(f.get() + (d as f32 * alpha).round() as i32);
    Matrix {
        a: mix(from.a, to.a),
        b: mix(from.b, to.b),
        c: mix(from.c, to.c),
        d: mix(from.d, to.d),
        tx: step(from.tx, dx),
        ty: step(from.ty, dy),
    }
}
