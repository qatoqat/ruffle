//! Smooth motion: between two movie frames, objects that moved in the latest one are drawn
//! part of the way from where they were to where they are, so motion looks continuous at the
//! display's rate. Only drawing is affected; scripts, hit tests and bounds see real positions.

use ruffle_render::matrix::Matrix;
use std::cell::Cell;
use swf::Twips;

/// Moves longer than this (in either axis) are teleports, not motion: they snap.
const MAX_STEP: i32 = 100 * Twips::TWIPS_PER_PIXEL;
/// Scale or rotation changes bigger than this (in any matrix entry) of an object that was
/// still snap too: one drawn at its art's size and scaled down later must not shrink into place.
const MAX_RESIZE: f32 = 0.2;

thread_local! {
    /// Counts movie frames run on this thread (by any player).
    static EPOCH: Cell<u32> = const { Cell::new(0) };
    /// The latest epoch in which something drawn before moved.
    static MOVED: Cell<u32> = const { Cell::new(0) };
    /// While a frame is drawn smoothly: the epoch it shows and how far into it (0..=1).
    static DRAW: Cell<Option<(u32, f32)>> = const { Cell::new(None) };
    /// The longest step tweened (twips) for a settled object starting to move.
    static HOP_STEP: Cell<i32> = const { Cell::new(30 * Twips::TWIPS_PER_PIXEL) };
    /// Motion blur: 0 off, 1 fast objects, 2 everything moving (see `set_blur`).
    static BLUR: Cell<u8> = const { Cell::new(0) };
    /// Fast objects drawn stretched along their path (see `set_stretch`).
    static STRETCH: Cell<bool> = const { Cell::new(false) };
    /// Set while drawing a trail copy: what moves inside it gets no trail of its own.
    static IN_TRAIL: Cell<bool> = const { Cell::new(false) };
}

/// Motion blur with smooth motion: 0 off, 1 only objects moving at least FAST_STEP a frame
/// (snowballs, things thrown), 2 anything moving at least SLOW_STEP.
pub fn set_blur(mode: u8) {
    BLUR.with(|b| b.set(mode.min(2)));
}

/// With smooth motion, objects moving at least FAST_STEP a frame (snowballs) are drawn
/// stretched along their path and squashed across it, more the faster they go.
pub fn set_stretch(on: bool) {
    STRETCH.with(|s| s.set(on));
}

/// Whether trails may be drawn now (blur on, not inside a trail copy).
pub fn blur_on() -> bool {
    BLUR.with(|b| b.get()) != 0 && !IN_TRAIL.with(|t| t.get())
}

/// Marks drawing a trail copy (true) or the end of one (false).
pub fn set_in_trail(on: bool) {
    IN_TRAIL.with(|t| t.set(on));
}

const FAST_STEP: f32 = 16.0 * Twips::TWIPS_PER_PIXEL as f32;
const SLOW_STEP: f32 = 2.0 * Twips::TWIPS_PER_PIXEL as f32;
/// How far back along the path (in frames) each trail copy is, nearest first.
pub const TRAIL: [f32; 3] = [0.2, 0.4, 0.6];
/// The opacity of each trail copy, nearest first.
pub const TRAIL_ALPHA: [f32; 3] = [0.45, 0.28, 0.15];

/// Sets the longest jump (in pixels) of a still object that is tweened rather than snapped:
/// a hop glides, an object put elsewhere doesn't.
pub fn set_hop_step(pixels: u32) {
    HOP_STEP.with(|h| h.set(pixels.min(1000) as i32 * Twips::TWIPS_PER_PIXEL));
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
    /// The longest step tweened (twips, in either axis): MAX_STEP for an object that also
    /// moved the frame before (a walk, an animation); HOP_STEP for one settled on screen
    /// (SETTLED frames) that was still (a bounce with pauses), as a longer jump is it being
    /// put somewhere; nothing for a new object being put into place.
    max_step: i32,
    /// The epoch its children last changed in (added, removed, replaced): its children don't
    /// glide in that frame, so layers of one drawing (a penguin's outline and its colour,
    /// one replaced and one moved) stay together.
    children_changed: u32,
    /// The epoch loaded content last replaced its own (see `hidden_after_load`).
    loaded: u32,
}

/// Frames after which an object counts as settled: a new one is only put into place in its
/// first frames; after that a hop glides (a puffle's walk sprite, new each time it starts or
/// stops walking, pauses between hops).
const SETTLED: u32 = 3;

impl Motion {
    pub fn note_children_changed(self) -> Self {
        Self {
            children_changed: EPOCH.with(|e| e.get()),
            ..self
        }
    }

    pub fn note_loaded(self) -> Self {
        Self {
            loaded: EPOCH.with(|e| e.get()),
            ..self
        }
    }

    /// Content loaded into a clip shows at its own size until the loader's `onLoadInit`
    /// handler (run with the next frames) scales and places it; smooth motion draws often
    /// enough to show that (an oversized penguin blinked), so while smoothing, the clip
    /// isn't drawn until two frames have run since.
    pub fn hidden_after_load(self) -> bool {
        self.loaded != 0
            && DRAW.with(|d| d.get()).is_some()
            && EPOCH.with(|e| e.get()).wrapping_sub(self.loaded) < 2
    }

    /// Whether this object's children changed in the frame being drawn smoothly.
    pub fn children_changed_now(self) -> bool {
        DRAW.with(|d| d.get()).is_some_and(|(epoch, _)| self.children_changed == epoch)
    }

    /// Notes a move away from `old`; returns the updated motion, if it changed.
    pub fn moved(self, old: Matrix) -> Option<Self> {
        if !self.drawn {
            return None;
        }
        let epoch = EPOCH.with(|e| e.get());
        if self.epoch == epoch {
            return None;
        }
        let max_step = if self.epoch == epoch.wrapping_sub(1) {
            MAX_STEP
        } else if epoch.wrapping_sub(self.born) >= SETTLED {
            HOP_STEP.with(|h| h.get())
        } else {
            -1
        };
        if max_step >= 0 {
            MOVED.with(|m| m.set(epoch));
        }
        Some(Self {
            from: old,
            epoch,
            max_step,
            ..self
        })
    }

    /// The matrix to draw for an object now at `to`, and the updated motion, if it changed.
    /// `scale` is how many stage pixels one of its parent's pixels covers: steps are judged
    /// as seen (a puffle's hop inside its scaled-down clip is shorter than it reads).
    /// `parent_changed`: its parent's children changed this frame (see `children_changed`).
    pub fn draw(
        self,
        to: Matrix,
        scale: impl FnOnce() -> f32,
        parent_changed: bool,
    ) -> (Matrix, Option<Self>) {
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
        if self.epoch != epoch || self.max_step < 0 || parent_changed {
            return (to, None);
        }
        let scale = scale();
        let matrix = blend(self.from, to, alpha, self.max_step, scale);
        if STRETCH.with(|s| s.get()) && !snaps(self.from, to, self.max_step, scale) {
            let dx = (to.tx.get() - self.from.tx.get()) as f32;
            let dy = (to.ty.get() - self.from.ty.get()) as f32;
            return (stretch(matrix, dx, dy, scale), None);
        }
        (matrix, None)
    }

    /// With motion blur, the matrices of the trail copies (see TRAIL) of an object now at
    /// `to` that is being tweened fast enough; `scale` as for `draw`.
    pub fn trail(self, to: Matrix, scale: f32) -> Option<[Matrix; 3]> {
        let (epoch, alpha) = DRAW.with(|d| d.get())?;
        if self.epoch != epoch || self.max_step < 0 || snaps(self.from, to, self.max_step, scale) {
            return None;
        }
        let dx = (to.tx.get() - self.from.tx.get()) as f32 * scale;
        let dy = (to.ty.get() - self.from.ty.get()) as f32 * scale;
        let min = if BLUR.with(|b| b.get()) == 1 { FAST_STEP } else { SLOW_STEP };
        if dx.abs().max(dy.abs()) < min {
            return None;
        }
        Some(TRAIL.map(|back| blend(self.from, to, (alpha - back).max(0.0), self.max_step, scale)))
    }
}

/// Whether moving `from` to `to` snaps rather than tweens (see `blend`).
fn snaps(from: Matrix, to: Matrix, max_step: i32, scale: f32) -> bool {
    let dx = to.tx.get() - from.tx.get();
    let dy = to.ty.get() - from.ty.get();
    let flipped = (from.a * from.d - from.b * from.c).signum()
        != (to.a * to.d - to.b * to.c).signum()
        || from.a.signum() != to.a.signum()
        || from.d.signum() != to.d.signum();
    // Animations squash and stretch fast; only an object that was still is being resized.
    let resized = max_step < MAX_STEP
        && [(from.a, to.a), (from.b, to.b), (from.c, to.c), (from.d, to.d)]
            .iter()
            .any(|(f, t)| (t - f).abs() > MAX_RESIZE);
    let seen = |d: i32| (d as f32 * scale).abs();
    // Position and shape go together (a puffle squashing on landing moves to keep its base
    // on the floor), so a turn or a jump in size snaps the whole matrix.
    seen(dx) > max_step as f32 || seen(dy) > max_step as f32 || flipped || resized
}

fn blend(from: Matrix, to: Matrix, alpha: f32, max_step: i32, scale: f32) -> Matrix {
    if snaps(from, to, max_step, scale) {
        return to;
    }
    let dx = to.tx.get() - from.tx.get();
    let dy = to.ty.get() - from.ty.get();
    let step = |f: Twips, d: i32| Twips::new(f.get() + (d as f32 * alpha).round() as i32);
    let (tx, ty) = (step(from.tx, dx), step(from.ty, dy));
    let mix = |f: f32, t: f32| f + (t - f) * alpha;
    Matrix {
        a: mix(from.a, to.a),
        b: mix(from.b, to.b),
        c: mix(from.c, to.c),
        d: mix(from.d, to.d),
        tx,
        ty,
    }
}

/// `matrix` stretched along the step (dx, dy) (parent twips) and squashed across it, keeping
/// its area, when the step is at least FAST_STEP as seen: by up to 60% at 3 FAST_STEPs.
fn stretch(matrix: Matrix, dx: f32, dy: f32, scale: f32) -> Matrix {
    let length = (dx * dx + dy * dy).sqrt();
    let seen = length * scale;
    if seen < FAST_STEP {
        return matrix;
    }
    let along = 1.0 + ((seen - FAST_STEP) / (2.0 * FAST_STEP)).min(1.0) * 0.6;
    let across = 1.0 / along.sqrt();
    let (ux, uy) = (dx / length, dy / length);
    // along * u uT + across * (I - u uT), applied to the matrix's linear part.
    let k = along - across;
    let (p00, p01, p11) = (across + k * ux * ux, k * ux * uy, across + k * uy * uy);
    Matrix {
        a: p00 * matrix.a + p01 * matrix.b,
        b: p01 * matrix.a + p11 * matrix.b,
        c: p00 * matrix.c + p01 * matrix.d,
        d: p01 * matrix.c + p11 * matrix.d,
        ..matrix
    }
}
