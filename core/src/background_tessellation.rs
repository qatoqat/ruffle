//! Shapes parsed and tessellated on worker threads (`inexact::BACKGROUND_TESSELLATION`): a
//! client showing many animated avatars meets hundreds of new shapes a second (each new frame
//! of an outfit's animation), and tessellating them held up the main thread. A shape asked for
//! is drawn once its mesh comes back, a frame or two later; meanwhile a mesh of it at another
//! scale is drawn if there is one, else nothing.

use crate::display_object::ShapeData;
use ruffle_render::backend::RenderBackend;
use ruffle_render::bitmap::{BitmapHandle, BitmapSize, BitmapSource};
use ruffle_render::tessellator::{Mesh, ShapeTessellator};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::mpsc::{Receiver, Sender, SyncSender, TryRecvError, channel, sync_channel};
use std::sync::{Arc, Mutex};

const WORKERS: usize = 2;
/// Most finished meshes waiting for the main thread. While a room loads the main thread is
/// busy for seconds and the workers got through the whole room meanwhile: every mesh (vertex
/// and index lists, ~15 MB for Town) sat in the queue at once, raising the heap's high-water
/// mark for good. A full queue makes the workers wait; the main thread never waits on them.
const DONE_QUEUE: usize = 32;

struct Job {
    id: u64,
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

struct State {
    jobs: Sender<Job>,
    done: Receiver<Done>,
    waiting: fnv::FnvHashMap<u64, (Weak<ShapeData>, u16)>,
    next: u64,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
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
fn worker(jobs: Arc<Mutex<Receiver<Job>>>, done: SyncSender<Done>) {
    loop {
        let job = {
            let Ok(rx) = jobs.lock() else {
                return;
            };
            match rx.try_recv() {
                Ok(job) => Ok(job),
                Err(TryRecvError::Disconnected) => return,
                Err(TryRecvError::Empty) => {
                    // Idle (the room has loaded): the tessellator's working buffers, sized by
                    // the biggest shape seen (~1 MB a worker), aren't needed until the next
                    // load.
                    TESSELLATOR.with(|t| t.borrow_mut().take());
                    rx.recv()
                }
            }
        };
        let Ok(job) = job else {
            return;
        };
        let (id, scale) = (job.id, job.scale);
        if done.send(Done { id, scale, outcome: work(job) }).is_err() {
            return;
        }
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
            let (jobs, job_rx) = channel::<Job>();
            let (done_tx, done) = sync_channel(DONE_QUEUE);
            let job_rx = Arc::new(Mutex::new(job_rx));
            for i in 0..WORKERS {
                let (job_rx, done_tx) = (job_rx.clone(), done_tx.clone());
                let _ = std::thread::Builder::new()
                    .name(format!("tessellate-{i}"))
                    .spawn(move || worker(job_rx, done_tx));
            }
            State {
                jobs,
                done,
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
        tag: slice.clone(),
        swf_version: slice.swf_version(),
        shape_version: *shape_version,
        scale,
    };
    with_state(|state| {
        let id = state.next;
        state.next += 1;
        state.waiting.insert(id, (Rc::downgrade(data), shape_id));
        state.jobs.send(Job { id, ..job }).is_ok()
    })
}

/// Takes in the meshes done so far.
pub fn drain(renderer: &mut dyn RenderBackend, library: &mut crate::library::Library<'_>) {
    let done: Vec<_> = STATE.with(|s| match s.borrow().as_ref() {
        Some(state) => state.done.try_iter().collect(),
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
