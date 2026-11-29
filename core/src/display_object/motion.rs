//! Smooth motion: an object that moves is drawn gliding from where it was to where it is over
//! one frame's time, starting when it moved (scripts move things at frame starts or from
//! timers part-way through a frame), so motion looks continuous at the display's rate. Only
//! drawing is affected; scripts, hit tests and bounds see real positions.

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
    /// While a frame is drawn smoothly: the epoch it shows and the time it's drawn at.
    static DRAW: Cell<Option<(u32, f64)>> = const { Cell::new(None) };
    /// A frame's length (seconds) for the movie drawn last: how long a glide takes.
    static FRAME: Cell<f64> = const { Cell::new(1.0 / 24.0) };
    /// The clock glides are timed with.
    static START: std::time::Instant = std::time::Instant::now();
    /// The longest step tweened (twips) for a settled object starting to move.
    static HOP_STEP: Cell<i32> = const { Cell::new(30 * Twips::TWIPS_PER_PIXEL) };
    /// Motion blur: 0 off, 1 fast objects, 2 everything moving (see `set_blur`).
    static BLUR: Cell<u8> = const { Cell::new(0) };
    /// Fast objects drawn stretched along their path (see `set_stretch`).
    static STRETCH: Cell<bool> = const { Cell::new(false) };
    /// Set while drawing a trail copy: what moves inside it gets no trail of its own.
    static IN_TRAIL: Cell<bool> = const { Cell::new(false) };
    /// Whether timeline moves glide too (see `set_smooth_frames`).
    static SMOOTH_FRAMES: Cell<bool> = const { Cell::new(false) };
    /// Frames new objects stay hidden while smoothing (see `set_hide_new`).
    static HIDE_NEW: Cell<u32> = const { Cell::new(0) };
}

/// Whether moves made by timeline frames glide, not only moves made by scripts. A character is
/// a stack of layers (a penguin's body and each clothing item) whose timelines step together;
/// gliding them one by one lets a layer that snaps (new, or resized) and one that glides drift
/// apart (clothing out of step with a waving penguin), so by default only script moves (a
/// walk, a throw) glide and animation frames step as in Flash.
pub fn set_smooth_frames(on: bool) {
    SMOOTH_FRAMES.with(|s| s.set(on));
}

/// While smoothing, objects new on screen (a penguin joining, clothing as it loads, a chat
/// bubble) aren't drawn for their first `frames` frames, so whatever the game does to them on
/// arrival (placing, shrinking art to size) happens out of sight.
pub fn set_hide_new(frames: u32) {
    HIDE_NEW.with(|h| h.set(frames.min(24)));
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

/// Whether something that had been drawn moved during the given frame or the one before (a
/// glide started late in a frame runs on into the next).
pub fn moved_in(epoch: u32) -> bool {
    let moved = MOVED.with(|m| m.get());
    moved == epoch || moved == epoch.wrapping_sub(1)
}

/// Seconds on the glide clock.
fn now() -> f64 {
    START.with(|s| s.elapsed().as_secs_f64())
}

/// Starts a smooth draw of frame `epoch` of a movie whose frames last `frame` seconds (with
/// None, ends it).
pub fn set_draw(draw: Option<(u32, f64)>) {
    DRAW.with(|d| d.set(draw.map(|(epoch, _)| (epoch, now()))));
    if let Some((_, frame)) = draw {
        FRAME.with(|f| f.set(frame.max(0.001)));
    }
}

/// How far through a glide that started at `start` the draw under way is (0..), if smoothing.
fn progress(start: f64) -> Option<f32> {
    let (_, at) = DRAW.with(|d| d.get())?;
    Some(((at - start) / FRAME.with(|f| f.get())).max(0.0) as f32)
}

/// The longest step of an object moving on after a step that snapped (a new object's first):
/// as MAX_STEP, but big size changes still snap, as for a still object (a penguin part drawn
/// at its art's size and scaled down the next frame must not shrink into place).
const FRESH_STEP: i32 = MAX_STEP - 1;

/// Moves this close together are one move (a script setting x, then y).
const SAME_MOVE: f64 = 0.004;

/// An object's motion within the current frame.
#[derive(Clone, Copy, Default)]
pub struct Motion {
    /// Where the object was before it first moved in `epoch`.
    from: Matrix,
    /// Where the glide before this one started, if it had just ended (moving on): with it, the
    /// in-between positions follow the parabola through all three, as a hop or a throw
    /// curves, rather than a straight line bending at every move.
    before: Option<(i32, i32)>,
    /// When the glide from `from` started (the glide clock's seconds).
    start: f64,
    /// Stage pixels per parent pixel, as last drawn (see `draw`).
    scale: f32,
    /// Moving steadily: this step about as long as the last and in about its direction, a
    /// frame apart (a throw, a walk); only such motion is stretched.
    steady: bool,
    /// The move was made by a script, not a timeline frame (see `set_smooth_frames`).
    scripted: bool,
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
const SETTLED: u32 = 24;
/// The longest step a young object (not yet SETTLED) glides without moving steadily: a bob
/// or a hop does; a jump into place (a penguin dropped onto its spot) snaps.
const YOUNG_STEP: f32 = 12.0 * Twips::TWIPS_PER_PIXEL as f32;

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

    /// With `set_hide_new`: whether to skip drawing this object as too new, and the updated
    /// motion if this is its first draw (which starts its age).
    /// `parent_born`: when the parent was first drawn, if it was; a child first seen with a
    /// parent that only just showed was new with it (not hidden again for every level).
    /// `timeline`: placed by its parent's timeline, an animation frame of something already
    /// on screen unless the parent is new itself: not hidden (a walking penguin's parts are
    /// replaced every few frames and would blink).
    pub fn hidden_as_new(self, parent_born: Option<u32>, timeline: bool) -> (bool, Option<Self>) {
        let frames = HIDE_NEW.with(|h| h.get());
        let Some((epoch, _)) = DRAW.with(|d| d.get()) else {
            return (false, None);
        };
        if frames == 0 {
            return (false, None);
        }
        if !self.drawn {
            let with_new_parent =
                parent_born.filter(|&parent| epoch.wrapping_sub(parent) <= frames);
            let born = match with_new_parent {
                Some(parent) => parent,
                None if timeline => epoch.wrapping_sub(frames),
                None => epoch,
            };
            let updated = Self {
                drawn: true,
                born,
                ..self
            };
            return (epoch.wrapping_sub(born) < frames, Some(updated));
        }
        (epoch.wrapping_sub(self.born) < frames, None)
    }

    /// Whether its latest move is one that glides (see `set_smooth_frames`).
    fn glides(self) -> bool {
        self.scripted || SMOOTH_FRAMES.with(|s| s.get())
    }

    /// The epoch it was first drawn in, if it has been.
    pub fn born(self) -> Option<u32> {
        self.drawn.then_some(self.born)
    }

    /// Whether this object's children changed in the frame being drawn smoothly.
    pub fn children_changed_now(self) -> bool {
        DRAW.with(|d| d.get())
            .is_some_and(|(epoch, _)| self.children_changed == epoch)
    }

    /// Notes a move away from `old`; returns the updated motion, if it changed. The new glide
    /// starts where the object is drawn now (part-way through its last glide, if any).
    pub fn moved(self, old: Matrix, new: Matrix, scripted: bool) -> Option<Self> {
        if !self.drawn {
            return None;
        }
        let (epoch, now) = (EPOCH.with(|e| e.get()), now());
        let since = now - self.start;
        if since < SAME_MOVE {
            return None;
        }
        let frame = FRAME.with(|f| f.get());
        let gliding = self.max_step >= 0 && since < frame;
        // Moved a frame ago too (even a new object's first step, which snapped): it's moving.
        let moving_on = since < 1.6 * frame;
        let step = (
            (new.tx.get() - old.tx.get()) as f32,
            (new.ty.get() - old.ty.get()) as f32,
        );
        let last = (
            (old.tx.get() - self.from.tx.get()) as f32,
            (old.ty.get() - self.from.ty.get()) as f32,
        );
        let steady = moving_on && steady(last, step);
        let young = epoch.wrapping_sub(self.born) < SETTLED;
        let small = step.0.abs().max(step.1.abs()) * self.scale.max(0.01) <= YOUNG_STEP;
        // A young object never squashes and stretches freely: a big size change snaps (penguin
        // parts are placed at their art's size and shrunk, sometimes over a few frames).
        let max_step = if moving_on && self.max_step >= 0 && !young {
            MAX_STEP
        } else if steady || (moving_on && self.max_step >= 0 && small) {
            FRESH_STEP
        } else if !young || small {
            HOP_STEP.with(|h| h.get())
        } else {
            -1
        };
        if max_step >= 0 {
            MOVED.with(|m| m.set(epoch));
        }
        let from = if gliding {
            let at = (since / frame) as f32;
            blend(self.from, self.before, old, at, self.max_step, self.scale)
        } else {
            old
        };
        let before =
            (moving_on && self.max_step >= 0).then(|| (self.from.tx.get(), self.from.ty.get()));
        Some(Self {
            from,
            before,
            start: now,
            max_step,
            steady,
            scripted,
            ..self
        })
    }

    /// The matrix to draw for an object now at `to`, and the updated motion, if it changed.
    /// `scale` is how many stage pixels one of its parent's pixels covers: steps are judged
    /// as seen (a puffle's hop inside its scaled-down clip is shorter than it reads).
    /// `parent_changed`: its parent's children changed this frame (see `children_changed`).
    /// `center`: the middle of its own bounds, in its own space (stretching keeps it still).
    pub fn draw(
        self,
        to: Matrix,
        scale: impl FnOnce() -> f32,
        parent_changed: bool,
        center: impl FnOnce() -> (f32, f32),
    ) -> (Matrix, Option<Self>) {
        let Some((epoch, _)) = DRAW.with(|d| d.get()) else {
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
        let Some(at) = progress(self.start) else {
            return (to, None);
        };
        if at >= 1.0 || self.max_step < 0 || parent_changed || !self.glides() {
            return (to, None);
        }
        let scale = scale();
        let updated = (self.scale != scale).then_some(Self { scale, ..self });
        let matrix = blend(self.from, self.before, to, at, self.max_step, scale);
        if STRETCH.with(|s| s.get()) && self.steady && !snaps(self.from, to, self.max_step, scale) {
            let dx = (to.tx.get() - self.from.tx.get()) as f32;
            let dy = (to.ty.get() - self.from.ty.get()) as f32;
            return (stretch(matrix, dx, dy, scale, center()), updated);
        }
        (matrix, updated)
    }

    /// With motion blur, the matrices of the trail copies (see TRAIL) of an object now at
    /// `to` that is being tweened fast enough; `scale` as for `draw`.
    pub fn trail(self, to: Matrix, scale: f32) -> Option<[Matrix; 3]> {
        let at = progress(self.start)?;
        if at >= 1.0
            || self.max_step < 0
            || !self.glides()
            || snaps(self.from, to, self.max_step, scale)
        {
            return None;
        }
        let dx = (to.tx.get() - self.from.tx.get()) as f32 * scale;
        let dy = (to.ty.get() - self.from.ty.get()) as f32 * scale;
        let min = if BLUR.with(|b| b.get()) == 1 {
            FAST_STEP
        } else {
            SLOW_STEP
        };
        if dx.abs().max(dy.abs()) < min {
            return None;
        }
        Some(TRAIL.map(|back| {
            blend(
                self.from,
                self.before,
                to,
                (at - back).max(0.0),
                self.max_step,
                scale,
            )
        }))
    }
}

/// Whether `step` follows `last` steadily: similar length (within 2x) and direction (within
/// about 35 degrees).
fn steady(last: (f32, f32), step: (f32, f32)) -> bool {
    let (l, s) = (
        (last.0.powi(2) + last.1.powi(2)).sqrt(),
        (step.0.powi(2) + step.1.powi(2)).sqrt(),
    );
    if l < 1.0 || s < 1.0 {
        return false;
    }
    let ratio = s / l;
    (0.5..=2.0).contains(&ratio) && (last.0 * step.0 + last.1 * step.1) > 0.8 * l * s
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
        && [
            (from.a, to.a),
            (from.b, to.b),
            (from.c, to.c),
            (from.d, to.d),
        ]
        .iter()
        .any(|(f, t)| (t - f).abs() > MAX_RESIZE);
    let seen = |d: i32| (d as f32 * scale).abs();
    // Position and shape go together (a puffle squashing on landing moves to keep its base
    // on the floor), so a turn or a jump in size snaps the whole matrix.
    seen(dx) > max_step as f32 || seen(dy) > max_step as f32 || flipped || resized
}

fn blend(
    from: Matrix,
    before: Option<(i32, i32)>,
    to: Matrix,
    alpha: f32,
    max_step: i32,
    scale: f32,
) -> Matrix {
    if snaps(from, to, max_step, scale) {
        return to;
    }
    let (p0, p1) = ((from.tx.get(), from.ty.get()), (to.tx.get(), to.ty.get()));
    // The parabola through the positions a frame apart (before, from, to at t = -1, 0, 1),
    // from t = 0 to 1: p0 + v t + a t^2 / 2 with v = (p1 - before) / 2, a = p1 - 2 p0 + before.
    // Without an earlier position, or after a jump to `from`, a straight line.
    let earlier = before.filter(|b| {
        let seen = |d: i32| (d as f32 * scale).abs();
        seen(p0.0 - b.0) <= max_step as f32 && seen(p0.1 - b.1) <= max_step as f32
    });
    let along = |p0: i32, p1: i32, b: Option<i32>| -> Twips {
        let (p0, p1) = (p0 as f32, p1 as f32);
        let p = match b {
            Some(b) => {
                let b = b as f32;
                let v = (p1 - b) / 2.0;
                let a = p1 - 2.0 * p0 + b;
                p0 + v * alpha + a * alpha * alpha / 2.0
            }
            None => p0 + (p1 - p0) * alpha,
        };
        Twips::new(p.round() as i32)
    };
    let tx = along(p0.0, p1.0, earlier.map(|b| b.0));
    let ty = along(p0.1, p1.1, earlier.map(|b| b.1));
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
/// It stretches about `center` (own space), the middle of what it draws, not its origin: a
/// snowball's clip may draw its ball far from its registration point.
fn stretch(matrix: Matrix, dx: f32, dy: f32, scale: f32, center: (f32, f32)) -> Matrix {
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
    // The pivot in parent space; t' = P t + (I - P) pivot keeps it in place.
    let (cx, cy) = center;
    let (tx, ty) = (matrix.tx.get() as f32, matrix.ty.get() as f32);
    let px = matrix.a * cx + matrix.c * cy + tx;
    let py = matrix.b * cx + matrix.d * cy + ty;
    let nx = p00 * tx + p01 * ty + (px - (p00 * px + p01 * py));
    let ny = p01 * tx + p11 * ty + (py - (p01 * px + p11 * py));
    Matrix {
        a: p00 * matrix.a + p01 * matrix.b,
        b: p01 * matrix.a + p11 * matrix.b,
        c: p00 * matrix.c + p01 * matrix.d,
        d: p01 * matrix.c + p11 * matrix.d,
        tx: Twips::new(nx.round() as i32),
        ty: Twips::new(ny.round() as i32),
    }
}
