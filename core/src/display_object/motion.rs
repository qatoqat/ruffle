//! Smooth motion: an object that moves is drawn gliding from where it was to where it is over
//! one frame's time, starting when it moved (scripts move things at frame starts or from
//! timers part-way through a frame), so motion looks continuous at the display's rate. Only
//! drawing is affected; scripts, hit tests and bounds see real positions.

use ruffle_render::matrix::Matrix;
use std::cell::{Cell, RefCell};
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
    /// Whether timeline moves glide too (see `set_smooth_frames`).
    static SMOOTH_FRAMES: Cell<bool> = const { Cell::new(false) };
    /// How things just made (thrown snowballs) glide (see `set_young_glides`).
    static YOUNG: Cell<u8> = const { Cell::new(1) };
    /// Names (prefixes) of objects eased toward where they are, and over how many seconds
    /// (see `set_eased`).
    static EASED: RefCell<(Vec<String>, f32, Ease)> = const { RefCell::new((Vec::new(), 0.0, Ease::InOut)) };
    /// Bumped by `set_eased`, so objects look at their names again.
    static EASED_GENERATION: Cell<u8> = const { Cell::new(1) };
    /// Nesting of timeline gotos and loops under way (see `in_goto`).
    static GOTO: Cell<u32> = const { Cell::new(0) };
    /// Frames new objects stay hidden while smoothing (see `set_hide_new`).
    static HIDE_NEW: Cell<u32> = const { Cell::new(0) };
    /// Path texts of objects never hidden as new (see `set_hide_new_except`).
    static HIDE_EXCEPT: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// Whether dancing characters are drawn where they are (see `set_still_dancers`).
    static STILL_DANCERS: Cell<bool> = const { Cell::new(true) };
    /// The name of a character's art clip and its dance frame (see `set_dance_frame`).
    static DANCE_FRAME: RefCell<(String, u16)> = const { RefCell::new((String::new(), 0)) };
    /// Bumped by `set_dance_frame`, so objects look at their names again.
    static DANCE_GENERATION: Cell<u8> = const { Cell::new(1) };
    /// Nesting of dancing characters being drawn now (see `DanceScope`).
    static IN_DANCE: Cell<u32> = const { Cell::new(0) };
}

/// With smooth motion, the parts of a dancing character (a penguin's body, clothing layers and
/// shadow) are drawn where they are, not gliding: some of a dance's layers glide toward
/// places they never reach and trail behind the rest.
pub fn set_still_dancers(on: bool) {
    STILL_DANCERS.with(|s| s.set(on));
}

/// A character dances while its child clip named `name` (a CP penguin's `art_mc`) shows
/// frame `frame` (26); 0 for none.
pub fn set_dance_frame(name: String, frame: u16) {
    DANCE_FRAME.with(|d| *d.borrow_mut() = (name, frame));
    DANCE_GENERATION.with(|g| g.set(g.get().wrapping_add(1).max(1)));
}

/// Whether dancing characters are drawn still now: smoothing, with `set_still_dancers` on.
pub fn still_dancers() -> bool {
    STILL_DANCERS.with(|s| s.get()) && DRAW.with(|d| d.get()).is_some()
}

/// The dance frame (see `set_dance_frame`), if an object named `name` is a dance's art clip.
fn dance_frame_of(name: &str) -> Option<u16> {
    DANCE_FRAME.with(|d| {
        let d = d.borrow();
        (d.1 > 0 && d.0 == name).then_some(d.1)
    })
}

/// Whether what is drawn now is inside a dancing character drawn still.
pub fn in_dance() -> bool {
    IN_DANCE.with(|d| d.get()) > 0
}

/// While alive, what is drawn is inside a dancing character (see `in_dance`).
pub struct DanceScope(());

impl DanceScope {
    pub fn enter() -> Self {
        IN_DANCE.with(|d| d.set(d.get() + 1));
        Self(())
    }
}

impl Drop for DanceScope {
    fn drop(&mut self) {
        IN_DANCE.with(|d| d.set(d.get().saturating_sub(1)));
    }
}

/// Whether moves made by timeline frames glide, not only moves made by scripts. A character is
/// a stack of layers (a penguin's body and each clothing item) whose timelines step together;
/// gliding them one by one lets a layer that snaps (new, or resized) and one that glides drift
/// apart (clothing out of step with a waving penguin), so by default only script moves (a
/// walk, a throw) glide and animation frames step as in Flash.
pub fn set_smooth_frames(on: bool) {
    SMOOTH_FRAMES.with(|s| s.set(on));
}

/// With smooth motion, objects whose names start with one of `prefixes` (a walked puffle,
/// which the game moves at a constant speed, starting and stopping dead) are drawn following
/// where they are like a critically damped spring, settling in about `seconds`: they speed up
/// and slow down smoothly, trailing a little. An empty list or 0 seconds turns it off.
pub fn set_eased(prefixes: Vec<String>, seconds: f32, curve: Ease) {
    EASED.with(|e| *e.borrow_mut() = (prefixes, seconds.max(0.0), curve));
    EASED_GENERATION.with(|g| g.set(g.get().wrapping_add(1).max(1)));
}

/// How an eased object (see `set_eased`) speeds up and slows down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ease {
    /// Both: a critically damped spring.
    InOut,
    /// Speeds up gently when it sets off, stops close behind where it is.
    In,
    /// Sets off at once, brakes smoothly when it stops.
    Out,
}

/// Whether an object named `name` is eased (see `set_eased`).
pub fn eased_name(name: &str) -> bool {
    EASED.with(|e| {
        let e = e.borrow();
        e.1 > 0.0 && e.0.iter().any(|p| name.starts_with(p.as_str()))
    })
}

/// Runs `f` as a timeline goto or loop: the moves it makes jump to another point of an
/// animation (a wave starting over), so they snap rather than glide, even with smooth frames.
pub fn in_goto<R>(f: impl FnOnce() -> R) -> R {
    GOTO.with(|g| g.set(g.get() + 1));
    let result = f();
    GOTO.with(|g| g.set(g.get() - 1));
    result
}

/// How objects in their first SETTLED frames (a thrown snowball and its arc) are drawn moving:
/// 0 stepping as in Flash, 1 gliding a frame behind like everything else, 2 on time (ahead
/// along their last step, as moving at that speed would put them).
pub fn set_young_glides(mode: u8) {
    YOUNG.with(|y| y.set(mode.min(2)));
}

/// While smoothing, objects new on screen (a penguin joining, clothing as it loads, a chat
/// bubble) aren't drawn for their first `frames` frames, so whatever the game does to them on
/// arrival (placing, shrinking art to size) happens out of sight.
pub fn set_hide_new(frames: u32) {
    HIDE_NEW.with(|h| h.set(frames.min(24)));
}

/// Whether new objects are being hidden now (a smooth draw with `set_hide_new` on).
pub fn hiding_new() -> bool {
    HIDE_NEW.with(|h| h.get()) > 0 && DRAW.with(|d| d.get()).is_some()
}

/// Objects whose path contains one of `texts` are never hidden as new (see `set_hide_new`):
/// things the game throws (a snowball, shown at the hand) must show from their first frame.
pub fn set_hide_new_except(texts: Vec<String>) {
    HIDE_EXCEPT.with(|h| *h.borrow_mut() = texts);
}

/// Whether an object with this path is never hidden as new.
pub fn shown_when_new(path: &str) -> bool {
    HIDE_EXCEPT.with(|h| h.borrow().iter().any(|t| path.contains(t.as_str())))
}

/// Sets the longest jump (in pixels) of a still object that is tweened rather than snapped:
/// a hop glides, an object put elsewhere doesn't.
pub fn set_hop_step(pixels: u32) {
    HOP_STEP.with(|h| h.set(pixels.min(1000) as i32 * Twips::TWIPS_PER_PIXEL));
}

/// The current movie frame's epoch (see `next_epoch`).
pub fn epoch() -> u32 {
    EPOCH.with(|e| e.get())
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
#[derive(Clone, Default)]
pub struct Motion {
    /// Where the object was before it first moved in `epoch`.
    from: Matrix,
    /// When the glide from `from` started (the glide clock's seconds).
    start: f64,
    /// Stage pixels per parent pixel, as last drawn (see `draw`).
    scale: f32,
    /// The move was made by a script, not a timeline frame (see `set_smooth_frames`).
    scripted: bool,
    /// Made less than SETTLED frames before its latest move (see `set_young_glides`).
    young: bool,
    /// Its latest move came a frame after the one before (it is moving, not just placed).
    moving_on: bool,
    /// Something just thrown waits where it was for its first step (see `moved`).
    held: bool,
    /// Its glide covers two of its steps (the one after it was held).
    doubled: bool,
    /// Whether it is eased (see `set_eased`), and the EASED_GENERATION that was found in (0:
    /// not looked at yet).
    eased: (u8, bool),
    /// The dance frame if it is a character's art clip (see `set_dance_frame`; 0 if not), and
    /// the DANCE_GENERATION that was found in (0: not looked at yet).
    dance_art: (u8, u16),
    /// The epoch a child art clip was last seen dancing in (see `set_dance_frame`).
    danced: u32,
    /// Its easing state (see `set_eased`).
    spring: Option<Box<Spring>>,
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
    /// Called as a clip showing `frame` is drawn smoothly: whether it is a character's art clip
    /// at its dance frame (`name` is looked at once per change of `set_dance_frame`), and its
    /// updated state if that was looked at.
    pub fn dancing(&self, frame: u16, name: impl FnOnce() -> Option<String>) -> (bool, Option<Self>) {
        let generation = DANCE_GENERATION.with(|g| g.get());
        if self.dance_art.0 == generation {
            return (self.dance_art.1 != 0 && self.dance_art.1 == frame, None);
        }
        let art = name().and_then(|n| dance_frame_of(&n)).unwrap_or(0);
        let known = Self {
            dance_art: (generation, art),
            ..self.clone()
        };
        (art != 0 && art == frame, Some(known))
    }

    /// A child art clip is dancing in this frame (see `dancing`).
    pub fn note_danced(&mut self) {
        self.danced = epoch();
    }

    /// Whether a child art clip was seen dancing this frame or the one before.
    pub fn danced_lately(&self) -> bool {
        let now = epoch();
        self.danced != 0 && (self.danced == now || self.danced == now.wrapping_sub(1))
    }

    /// Its state for tools (the `inspect` feature).
    #[cfg(feature = "inspect")]
    pub fn describe(&self) -> String {
        let (epoch, drawing) = (EPOCH.with(|e| e.get()), DRAW.with(|d| d.get()).is_some());
        format!(
            "motion[epoch={epoch} drawing={drawing} loaded={} after_load={} drawn={} born={} max_step={} start_ago={:.3}]",
            self.loaded,
            self.hidden_after_load(),
            self.drawn,
            self.born,
            self.max_step,
            now() - self.start
        )
    }

    pub fn note_children_changed(&self) -> Self {
        Self {
            children_changed: EPOCH.with(|e| e.get()),
            ..self.clone()
        }
    }

    pub fn note_loaded(&self) -> Self {
        Self {
            loaded: EPOCH.with(|e| e.get()),
            ..self.clone()
        }
    }

    /// Content loaded into a clip shows at its own size until the loader's `onLoadInit`
    /// handler (run with the next frames) scales and places it; smooth motion draws often
    /// enough to show that (an oversized penguin blinked), so while smoothing, the clip
    /// isn't drawn until two frames have run since.
    pub fn hidden_after_load(&self) -> bool {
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
    pub fn hidden_as_new(&self, parent_born: Option<u32>, timeline: bool) -> (bool, Option<Self>) {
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
                ..self.clone()
            };
            return (epoch.wrapping_sub(born) < frames, Some(updated));
        }
        (epoch.wrapping_sub(self.born) < frames, None)
    }

    /// Whether its latest move is one that glides (see `set_smooth_frames`).
    fn glides(&self) -> bool {
        self.scripted || SMOOTH_FRAMES.with(|s| s.get())
    }

    /// The epoch it was first drawn in, if it has been.
    pub fn born(&self) -> Option<u32> {
        self.drawn.then_some(self.born)
    }

    /// Whether this object's children changed in the frame being drawn smoothly.
    pub fn children_changed_now(&self) -> bool {
        DRAW.with(|d| d.get())
            .is_some_and(|(epoch, _)| self.children_changed == epoch)
    }

    /// Whether a timeline move from `old` to `new`, just noted, is drawn as a jump: its siblings
    /// (other layers of the same drawing, such as a penguin's belly shading) must jump with it.
    pub fn timeline_jump(&self, old: Matrix, new: Matrix) -> bool {
        SMOOTH_FRAMES.with(|s| s.get())
            && self.drawn
            && (self.max_step < 0 || snaps(old, new, self.max_step, self.scale))
    }

    /// Notes a move away from `old`; returns the updated motion, if it changed. The new glide
    /// starts where the object is drawn now (part-way through its last glide, if any).
    pub fn moved(&self, old: Matrix, new: Matrix, scripted: bool) -> Option<Self> {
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
        // Scripts move a thrown snowball and its arc (a child) in steps of up to ~20 px: both
        // must glide from the first step, or the visible ball jumps out of its path.
        let young_step = if scripted {
            2.0 * YOUNG_STEP
        } else {
            YOUNG_STEP
        };
        let small = step.0.abs().max(step.1.abs()) * self.scale.max(0.01) <= young_step;
        // A young object never squashes and stretches freely: a big size change snaps (penguin
        // parts are placed at their art's size and shrunk, sometimes over a few frames).
        // An animation's one-off jump (two parts of a waving arm trading places, ~70 px) snaps;
        // a first step that small (a snowball's animated arc setting off) or continuing timeline
        // motion (swinging lights) glides.
        // In the parent's own units: the arm's parts sit in a scaled-down clip, where a 70 unit
        // swap shows as ~23 px, about a snowball arc's first step.
        let jump = !moving_on && step.0.abs().max(step.1.abs()) > 2.0 * YOUNG_STEP;
        let max_step = if !scripted && (GOTO.with(|g| g.get()) > 0 || jump) {
            -1
        } else if young && YOUNG.with(|y| y.get()) == 0 {
            -1
        } else if moving_on && self.max_step >= 0 && !young {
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
        // Something just thrown (a CPZero snowball's ball, whose arc only rises from its second
        // step) waits where it was for its first step and then glides straight to the second,
        // so the first, flat, step isn't drawn as a line of its own.
        let hold = young && scripted && !moving_on && max_step >= 0 && YOUNG.with(|y| y.get()) != 0;
        let after_hold = self.held && moving_on;
        let from = if after_hold {
            self.from
        } else if gliding {
            let at = (since / frame) as f32;
            blend(self.from, old, at, self.max_step, self.scale)
        } else {
            old
        };
        Some(Self {
            from,
            start: now,
            max_step,
            scripted,
            young,
            moving_on,
            held: hold,
            doubled: after_hold,
            ..self.clone()
        })
    }

    /// The matrix to draw for an object now at `to`, and the updated motion, if it changed.
    /// `scale` is how many stage pixels one of its parent's pixels covers: steps are judged
    /// as seen (a puffle's hop inside its scaled-down clip is shorter than it reads).
    /// `parent_changed`: its parent's children changed this frame (see `children_changed`).
    /// `eased`: whether its name is one eased (see `set_eased`), asked once.
    pub fn draw(
        &self,
        to: Matrix,
        scale: impl FnOnce() -> f32,
        parent_changed: impl FnOnce() -> bool,
        eased: impl FnOnce() -> bool,
    ) -> (Matrix, Option<Self>) {
        let Some((epoch, at)) = DRAW.with(|d| d.get()) else {
            return (to, None);
        };
        let generation = EASED_GENERATION.with(|g| g.get());
        if self.eased.0 != generation {
            // Its name is looked at again (once per change of what is eased).
            let known = Self {
                eased: (generation, eased()),
                ..self.clone()
            };
            let (matrix, updated) = if known.eased.1 {
                known.spring(to, epoch, at)
            } else {
                known.glide(to, epoch, scale, parent_changed)
            };
            return (matrix, updated.or(Some(known)));
        }
        if self.eased.1 {
            return self.spring(to, epoch, at);
        }
        self.glide(to, epoch, scale, parent_changed)
    }

    /// The matrix to draw for an object gliding (or not) toward `to` in frame `epoch`.
    fn glide(
        &self,
        to: Matrix,
        epoch: u32,
        scale: impl FnOnce() -> f32,
        parent_changed: impl FnOnce() -> bool,
    ) -> (Matrix, Option<Self>) {
        if !self.drawn {
            let drawn = Self {
                drawn: true,
                born: epoch,
                ..self.clone()
            };
            return (to, Some(drawn));
        }
        let Some(at) = progress(self.start) else {
            return (to, None);
        };
        if at < 1.0 && self.max_step >= 0 && parent_changed() {
            // Snapped with its drawing: the glide ends here rather than resuming next frame.
            return (to, Some(Self { max_step: -1, ..self.clone() }));
        }
        if at >= 1.0 || self.max_step < 0 || !self.glides() {
            return (to, None);
        }
        if self.held {
            // Waiting for its second step (see `moved`).
            return (self.from, None);
        }
        let scale = scale();
        let updated = (self.scale != scale).then_some(Self { scale, ..self.clone() });
        // Only something new that keeps moving frame after frame (a thrown ball and its animated
        // arc, both from their second step), not an animation part placed once.
        if self.young && self.moving_on && YOUNG.with(|y| y.get()) == 2 {
            // On time: from where it is towards where its last step would take it next.
            let steps = if self.doubled { 2 } else { 1 };
            let ahead = Matrix {
                tx: to.tx + (to.tx - self.from.tx) / steps,
                ty: to.ty + (to.ty - self.from.ty) / steps,
                ..to
            };
            return (blend(to, ahead, at, self.max_step, scale), updated);
        }
        (blend(self.from, to, at, self.max_step, scale), updated)
    }
}

impl Motion {
    /// Drawn at `at` (glide clock) in frame `epoch`: the eased position following `to`.
    fn spring(&self, to: Matrix, epoch: u32, at: f64) -> (Matrix, Option<Self>) {
        let (tx, ty) = (to.tx.get() as f32, to.ty.get() as f32);
        let (seconds, curve) = EASED.with(|e| (e.borrow().1.max(0.01), e.borrow().2));
        let omega = 2.0 / seconds;
        let near = |s: &Spring| (s.x - tx).abs().max((s.y - ty).abs()) <= MAX_STEP as f32;
        // Far off (a teleport, a room change) or new: put it there.
        let s = match self.spring.as_deref().copied().filter(near) {
            Some(s) => {
                let dt = ((at - s.at) as f32).clamp(0.0, 0.1);
                // The game's pace: how fast where it has it changes, smoothed over ~0.1 s (it
                // moves in 4 px steps, one a frame).
                let k = 1.0 - (-dt / 0.1).exp();
                let (ux, uy) = if dt > 0.0 {
                    (
                        s.ux + ((tx - s.tx) / dt - s.ux) * k,
                        s.uy + ((ty - s.ty) / dt - s.uy) * k,
                    )
                } else {
                    (s.ux, s.uy)
                };
                // A critically damped spring throughout (smooth however the game steps it). In
                // stops close behind (stiff once the game stops it); Out sets off at once (given
                // the game's pace the moment it starts).
                let frame = FRAME.with(|f| f.get());
                let stepped = tx != s.tx || ty != s.ty;
                let was_moving = at - s.moved_at < 1.6 * frame;
                let moved_at = if stepped { at } else { s.moved_at };
                let moving = at - moved_at < 1.6 * frame;
                let (mut vx0, mut vy0) = (s.vx, s.vy);
                if curve == Ease::Out && stepped && !was_moving {
                    (vx0, vy0) = ((tx - s.tx) / frame as f32, (ty - s.ty) / frame as f32);
                }
                let omega = if curve == Ease::In && !moving {
                    2.0 / 0.02
                } else {
                    omega
                };
                let e = (-omega * dt).exp();
                let step = |p: f32, v: f32, target: f32| {
                    let off = p - target;
                    let a = v + omega * off;
                    (target + (off + a * dt) * e, (v - omega * a * dt) * e)
                };
                let ((x, vx), (y, vy)) = (step(s.x, vx0, tx), step(s.y, vy0, ty));
                Spring {
                    x,
                    y,
                    vx,
                    vy,
                    tx,
                    ty,
                    ux,
                    uy,
                    at,
                    moved_at,
                }
            }
            None => Spring {
                x: tx,
                y: ty,
                tx,
                ty,
                at,
                moved_at: at - 1.0,
                ..Default::default()
            },
        };
        let settled = (s.x - tx).abs().max((s.y - ty).abs()) < 1.0
            && s.vx.abs().max(s.vy.abs()) < 20.0
            && s.ux.abs().max(s.uy.abs()) < 20.0;
        let s = if settled {
            Spring {
                x: tx,
                y: ty,
                vx: 0.0,
                vy: 0.0,
                ux: 0.0,
                uy: 0.0,
                ..s
            }
        } else {
            s
        };
        if !settled {
            // Keep drawing smoothly while it is still catching up.
            MOVED.with(|m| m.set(epoch));
        }
        let matrix = Matrix {
            tx: Twips::new(s.x.round() as i32),
            ty: Twips::new(s.y.round() as i32),
            ..to
        };
        let updated = Self {
            drawn: true,
            spring: Some(Box::new(s)),
            ..self.clone()
        };
        (matrix, Some(updated))
    }
}

/// An eased object's drawn position and velocity, where the game had it and how fast that was
/// moving (smoothed), in twips and twips a second, and when it was last drawn.
#[derive(Clone, Copy, Debug, Default)]
struct Spring {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    tx: f32,
    ty: f32,
    ux: f32,
    uy: f32,
    at: f64,
    /// When where the game has it last changed.
    moved_at: f64,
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

/// The in-between of `from` and `to` a fraction `alpha` of the way, along a straight line (one
/// drawn at the display's rate: many in-betweens a frame at high refresh rates); `to` if the move
/// snaps.
fn blend(from: Matrix, to: Matrix, alpha: f32, max_step: i32, scale: f32) -> Matrix {
    if snaps(from, to, max_step, scale) {
        return to;
    }
    let mix = |f: f32, t: f32| f + (t - f) * alpha;
    let twips = |f: Twips, t: Twips| Twips::new(mix(f.get() as f32, t.get() as f32).round() as i32);
    Matrix {
        a: mix(from.a, to.a),
        b: mix(from.b, to.b),
        c: mix(from.c, to.c),
        d: mix(from.d, to.d),
        tx: twips(from.tx, to.tx),
        ty: twips(from.ty, to.ty),
    }
}
