//! Shapes parsed and tessellated on worker threads (`inexact::BACKGROUND_TESSELLATION`): a
//! client showing many animated avatars meets hundreds of new shapes a second (each new frame
//! of an outfit's animation), and tessellating them held up the main thread. A shape is asked
//! for when placed, at the scale it is placed at. Drawn before its mesh is back, its job is
//! taken back if no worker has started it (and made on the main thread, so a shape is never
//! left out of a frame), or waited for if a worker is on it at a near scale.

use crate::display_object::ShapeData;
use ruffle_render::backend::RenderBackend;
use ruffle_render::bitmap::{BitmapHandle, BitmapSize, BitmapSource};
use ruffle_render::tessellator::{Mesh, ShapeTessellator};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Instant;

/// Workers: one less than the cores this process may run on, 2 to 4.
fn workers() -> usize {
    std::thread::available_parallelism()
        .map_or(2, |n| n.get().saturating_sub(1))
        .clamp(2, 4)
}

/// Most finished meshes waiting for the main thread. While a room loads the main thread is
/// busy for seconds and the workers got through the whole room meanwhile: every mesh (vertex
/// and index lists, ~15 MB for Town) sat in the queue at once, raising the heap's high-water
/// mark for good. A full queue makes the workers wait before their next job; the main thread
/// never waits on a full queue.
const DONE_QUEUE: usize = 32;

struct Job {
    id: u64,
    /// The `ShapeData` asked for (its address; `waiting` keeps it allocated).
    owner: usize,
    /// The DefineShape tag, sharing its movie's bytes (was a copy per job).
    tag: crate::tag_utils::SwfSlice,
    swf_version: u8,
    shape_version: u8,
    scale: f32,
}

enum Outcome {
    Mesh(Mesh),
    Empty,
    /// Needs the main thread (bitmap fills, or a tag that didn't parse).
    Fallback,
}

struct Done {
    id: u64,
    scale: f32,
    outcome: Outcome,
}

/// What the main thread and the workers share.
#[derive(Default)]
struct Queue {
    jobs: VecDeque<Job>,
    /// Jobs a worker has taken: (id, owner, scale).
    in_flight: Vec<(u64, usize, f32)>,
    done: VecDeque<Done>,
    /// The main thread is gone.
    closed: bool,
}

#[derive(Default)]
struct Shared {
    queue: Mutex<Queue>,
    /// Workers wait here for a job (or for room in `done`).
    work: Condvar,
    /// The main thread waits here for a job in flight.
    finished: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(|e| e.into_inner())
    }
}

struct State {
    shared: Arc<Shared>,
    waiting: fnv::FnvHashMap<u64, (Weak<ShapeData>, u16)>,
    next: u64,
}

impl Drop for State {
    fn drop(&mut self) {
        self.shared.lock().closed = true;
        self.shared.work.notify_all();
    }
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// Counters (devtools: `tess`): see `stats`.
static STATS: [AtomicU64; 13] = [const { AtomicU64::new(0) }; 13];
const REQUESTED: usize = 0;
const WORKER_DONE: usize = 1;
const MAIN: usize = 2;
const MAIN_NOT_ASKED: usize = 3;
const STOLEN: usize = 4;
const WAITED: usize = 5;
const IN_FLIGHT_OTHER_SCALE: usize = 6;
const DONE_OTHER_SCALE: usize = 7;
const MAIN_ONLY: usize = 8;
const MAIN_NS: usize = 9;
const WAIT_NS: usize = 10;
const FRAME_MAX_NS: usize = 11;
const FRAMES_OVER_8MS: usize = 12;

/// Since the start: meshes asked of the workers, made by them; main-thread tessellations of
/// drawn shapes, of which: never asked for, taken back from the queue, other (asked for at a
/// scale too far off: in flight, done), bitmap-filled; waits for a job in flight; main-thread
/// tessellation ns, wait ns; the most ns of both in one frame; frames with more than 8 ms.
/// (The per-frame most is since the last call.)
pub fn stats() -> [u64; 13] {
    let stats = STATS.each_ref().map(|s| s.load(Relaxed));
    STATS[FRAME_MAX_NS].store(0, Relaxed);
    stats
}

fn count(i: usize, n: u64) {
    STATS[i].fetch_add(n, Relaxed);
}

thread_local! {
    /// ns tessellating or waiting on the main thread this frame.
    static FRAME_NS: Cell<u64> = const { Cell::new(0) };
}

fn note_frame_ns(ns: u64) {
    FRAME_NS.with(|f| f.set(f.get() + ns));
}

/// A frame is about to be drawn: closes the last one's tally.
pub fn end_frame() {
    let ns = FRAME_NS.with(|f| f.replace(0));
    if ns > 0 {
        STATS[FRAME_MAX_NS].fetch_max(ns, Relaxed);
        if ns > 8_000_000 {
            count(FRAMES_OVER_8MS, 1);
        }
    }
}

/// Answers no bitmap sizes, noting that one was asked for.
struct NoBitmaps(Cell<bool>);

impl BitmapSource for NoBitmaps {
    fn bitmap_size(&self, _id: u16) -> Option<BitmapSize> {
        self.0.set(true);
        None
    }

    fn bitmap_handle(&self, _id: u16, _renderer: &mut dyn RenderBackend) -> Option<BitmapHandle> {
        None
    }
}

thread_local! {
    /// One per worker: its fill and stroke tessellators keep their working buffers while
    /// jobs keep coming, and are let go when the worker runs out of jobs (see `worker`).
    static TESSELLATOR: RefCell<Option<ShapeTessellator>> = const { RefCell::new(None) };
}

/// A worker's loop: takes jobs until the main thread is gone.
fn worker(shared: Arc<Shared>) {
    loop {
        let job = {
            let mut queue = shared.lock();
            loop {
                if queue.closed {
                    return;
                }
                if queue.done.len() < DONE_QUEUE
                    && let Some(job) = queue.jobs.pop_front()
                {
                    queue.in_flight.push((job.id, job.owner, job.scale));
                    break job;
                }
                if queue.jobs.is_empty() && TESSELLATOR.with(|t| t.borrow().is_some()) {
                    // Idle (the room has loaded): the tessellator's working buffers, sized by
                    // the biggest shape seen (~1 MB a worker), aren't needed until the next
                    // load.
                    drop(queue);
                    TESSELLATOR.with(|t| t.borrow_mut().take());
                    queue = shared.lock();
                    continue;
                }
                queue = shared.work.wait(queue).unwrap_or_else(|e| e.into_inner());
            }
        };
        let (id, scale) = (job.id, job.scale);
        // A panic (lyon on odd input, say) must still end the job: the main thread may be
        // waiting for it. The shape is then made on the main thread.
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(job)))
            .unwrap_or_else(|_| {
                TESSELLATOR.with(|t| t.borrow_mut().take());
                Outcome::Fallback
            });
        let mut queue = shared.lock();
        queue.in_flight.retain(|&(i, _, _)| i != id);
        queue.done.push_back(Done { id, scale, outcome });
        drop(queue);
        count(WORKER_DONE, 1);
        shared.finished.notify_all();
    }
}

fn work(job: Job) -> Outcome {
    let Ok(shape) = swf::read::Reader::new(job.tag.data(), job.swf_version)
        .read_define_shape(job.shape_version)
    else {
        return Outcome::Fallback;
    };
    if shape.shape.is_empty() {
        return Outcome::Empty;
    }
    let bitmaps = NoBitmaps(Cell::new(false));
    let mesh = TESSELLATOR.with(|t| {
        t.borrow_mut()
            .get_or_insert_with(ShapeTessellator::new)
            .tessellate_shape_with_scale((&shape).into(), &bitmaps, job.scale)
    });
    if bitmaps.0.get() {
        Outcome::Fallback
    } else {
        Outcome::Mesh(mesh)
    }
}

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let state = s.get_or_insert_with(|| {
            let shared = Arc::new(Shared::default());
            for i in 0..workers() {
                let shared = shared.clone();
                let _ = std::thread::Builder::new()
                    .name(format!("tessellate-{i}"))
                    .spawn(move || worker(shared));
            }
            State {
                shared,
                waiting: Default::default(),
                next: 0,
            }
        });
        f(state)
    })
}

/// Asks for `data` tessellated at `scale`; false if it can't be done off the main thread.
pub fn request(data: &Rc<ShapeData>, shape_id: u16, scale: f32) -> bool {
    let Some((slice, shape_version)) = data.tag() else {
        return false;
    };
    let job = Job {
        id: 0,
        owner: Rc::as_ptr(data) as usize,
        swf_version: slice.swf_version(),
        tag: slice,
        shape_version,
        scale,
    };
    with_state(|state| {
        let id = state.next;
        state.next += 1;
        state.waiting.insert(id, (Rc::downgrade(data), shape_id));
        state.shared.lock().jobs.push_back(Job { id, ..job });
        state.shared.work.notify_one();
        count(REQUESTED, 1);
        true
    })
}

/// Whether two scales are close enough to share a mesh (as `TessellationCache` decides).
fn near(a: f32, b: f32) -> bool {
    let ratio = (a / b).abs();
    (0.5..=2.0).contains(&ratio)
}

/// A drawn shape has no mesh near `scale` yet, after `drain`. If a worker is on it at a
/// near scale, waits for it and returns true (call `drain` then). If its job hasn't been
/// started, takes it back (the caller tessellates it now, so it isn't done twice).
pub fn claim(data: &Rc<ShapeData>, scale: f32) -> bool {
    if !data.is_pending() {
        count(
            if data.is_main_thread_only() {
                MAIN_ONLY
            } else if data.has_tessellation() {
                DONE_OTHER_SCALE
            } else {
                MAIN_NOT_ASKED
            },
            1,
        );
        return false;
    }
    let owner = Rc::as_ptr(data) as usize;
    with_state(|state| {
        let mut queue = state.shared.lock();
        if let Some(i) = queue.jobs.iter().position(|j| j.owner == owner) {
            let job = queue.jobs.remove(i).expect("job at index");
            drop(queue);
            state.waiting.remove(&job.id);
            data.set_pending(false);
            count(STOLEN, 1);
            return false;
        }
        let Some(&(id, _, job_scale)) = queue.in_flight.iter().find(|j| j.1 == owner) else {
            // Done, waiting in the queue for `drain`.
            return true;
        };
        if !near(job_scale, scale) {
            count(IN_FLIGHT_OTHER_SCALE, 1);
            return false;
        }
        let start = Instant::now();
        while queue.in_flight.iter().any(|j| j.0 == id) {
            queue = state
                .shared
                .finished
                .wait(queue)
                .unwrap_or_else(|e| e.into_inner());
        }
        let ns = start.elapsed().as_nanos() as u64;
        count(WAITED, 1);
        count(WAIT_NS, ns);
        note_frame_ns(ns);
        true
    })
}

/// A drawn shape was tessellated on the main thread, taking `ns`.
pub fn note_main(ns: u64) {
    count(MAIN, 1);
    count(MAIN_NS, ns);
    note_frame_ns(ns);
}

/// Takes in the meshes done so far.
pub fn drain(renderer: &mut dyn RenderBackend, library: &mut crate::library::Library<'_>) {
    let done: Vec<_> = STATE.with(|s| match s.borrow().as_ref() {
        Some(state) => {
            let mut queue = state.shared.lock();
            if queue.done.is_empty() {
                return Vec::new();
            }
            let full = queue.done.len() >= DONE_QUEUE;
            let done = queue.done.drain(..).collect();
            drop(queue);
            if full {
                state.shared.work.notify_all();
            }
            done
        }
        None => Vec::new(),
    });
    for Done { id, scale, outcome } in done {
        let Some((data, shape_id)) = with_state(|s| s.waiting.remove(&id)) else {
            continue;
        };
        let Some(data) = data.upgrade() else {
            continue;
        };
        data.set_pending(false);
        match outcome {
            Outcome::Empty => data.set_empty(),
            Outcome::Fallback => data.set_main_thread_only(),
            Outcome::Mesh(mesh) => {
                match renderer.register_tessellated_shape(mesh, shape_id, &NoBitmaps(Cell::new(false))) {
                    Some(handle) => {
                        if data.insert_tessellation(scale, handle) {
                            library.note_tessellated(&data);
                        }
                    }
                    None => data.set_main_thread_only(),
                }
            }
        }
    }
}
