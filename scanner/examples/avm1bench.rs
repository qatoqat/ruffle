//! Headless frame-time and memory benchmark: loads SWFs without rendering and runs frames as fast
//! as possible.
//!
//! Usage: avm1bench FRAMES WARMUP REPEATS file.swf [file.swf ...]
//! Each SWF is loaded into its own player; prints per file the median time per frame, then
//! memory from a counting allocator (everything Ruffle allocates, GC heap included):
//! live = held by the movie after a full collection (needs ruffle_core's `inspect` feature,
//! otherwise "-"), peak = most held during the timed frames, churn = bytes allocated per frame.

use ruffle_core::PlayerBuilder;
use ruffle_core::backend::log::LogBackend;
use ruffle_core::backend::navigator::{NullExecutor, NullNavigatorBackend};
use ruffle_core::limits::ExecutionLimit;
use ruffle_core::tag_utils::movie_from_path;
use std::alloc::{GlobalAlloc, Layout, System};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

struct Counting;
static CURRENT: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static TOTAL: AtomicUsize = AtomicUsize::new(0);
/// Counting is on only for memory runs (AVM1BENCH_MEM=1): it costs time on every allocation.
static COUNTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// AVM1BENCH_ALLOC_SAMPLE=N: during the timed frames, print a backtrace for every Nth allocation.
static SAMPLE_EVERY: AtomicUsize = AtomicUsize::new(0);
static SAMPLE_COUNT: AtomicUsize = AtomicUsize::new(0);
thread_local!(static IN_SAMPLE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

fn maybe_sample(size: usize) {
    let every = SAMPLE_EVERY.load(Relaxed);
    if every == 0 || SAMPLE_COUNT.fetch_add(1, Relaxed) % every != 0 {
        return;
    }
    if IN_SAMPLE.with(|f| f.replace(true)) {
        return;
    }
    let trace = std::backtrace::Backtrace::force_capture().to_string();
    let frames: Vec<&str> = trace
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with("at "))
        .map(|l| l.split_once(": ").map_or(l, |(_, f)| f))
        .collect();
    eprintln!("ALLOC {size} | {}", frames.join(" ## "));
    let _ = size;
    IN_SAMPLE.with(|f| f.set(false));
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() && COUNTING.load(Relaxed) {
            let now = CURRENT.fetch_add(layout.size(), Relaxed) + layout.size();
            PEAK.fetch_max(now, Relaxed);
            TOTAL.fetch_add(layout.size(), Relaxed);
            maybe_sample(layout.size());
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        unsafe { System.dealloc(p, layout) };
        if COUNTING.load(Relaxed) {
            CURRENT.fetch_sub(layout.size(), Relaxed);
        }
    }
    unsafe fn realloc(&self, p: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let q = unsafe { System.realloc(p, layout, new_size) };
        if !q.is_null() && COUNTING.load(Relaxed) {
            if new_size >= layout.size() {
                let grow = new_size - layout.size();
                let now = CURRENT.fetch_add(grow, Relaxed) + grow;
                PEAK.fetch_max(now, Relaxed);
                TOTAL.fetch_add(grow, Relaxed);
            } else {
                CURRENT.fetch_sub(layout.size() - new_size, Relaxed);
            }
        }
        q
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

struct Quiet;
impl LogBackend for Quiet {
    fn avm_trace(&self, message: &str) {
        if std::env::var_os("AVM1BENCH_TRACE").is_some() {
            println!("trace: {message}");
        }
    }
    fn avm_warning(&self, _message: &str) {}
}

struct Sample {
    us_per_frame: f64,
    live: Option<usize>,
    peak: usize,
    churn: usize,
}

fn run(file: &Path, frames: u32, warmup: u32) -> Sample {
    let before = CURRENT.load(Relaxed);
    let executor = NullExecutor::new();
    let movie = movie_from_path(file, None).unwrap();
    let player = PlayerBuilder::new()
        .with_log(Quiet)
        .with_navigator(
            NullNavigatorBackend::with_base_path(file.parent().unwrap(), &executor).unwrap(),
        )
        .with_max_execution_duration(Duration::from_secs(300))
        .with_movie(movie)
        .build();
    let mut player = player.lock().unwrap();
    // AVM1BENCH_GC=SLEEP,WORK: garbage collector pacing (see Player::set_gc_pacing).
    if let Ok(gc) = std::env::var("AVM1BENCH_GC") {
        let (sleep, work) = gc.split_once(',').unwrap();
        player.set_gc_pacing(sleep.parse().unwrap(), work.parse().unwrap());
    }
    player.preload(&mut ExecutionLimit::none());
    for _ in 0..warmup {
        player.run_frame();
    }
    PEAK.store(CURRENT.load(Relaxed), Relaxed);
    let total_before = TOTAL.load(Relaxed);
    let sample = std::env::var("AVM1BENCH_ALLOC_SAMPLE")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(0);
    SAMPLE_EVERY.store(sample, Relaxed);
    let start = Instant::now();
    for _ in 0..frames {
        player.run_frame();
    }
    SAMPLE_EVERY.store(0, Relaxed);
    let us_per_frame = start.elapsed().as_secs_f64() * 1e6 / frames as f64;
    let churn = (TOTAL.load(Relaxed) - total_before) / frames as usize;
    let peak = PEAK.load(Relaxed).saturating_sub(before);
    #[cfg(feature = "inspect")]
    let live = {
        player.collect_all();
        Some(CURRENT.load(Relaxed).saturating_sub(before))
    };
    #[cfg(not(feature = "inspect"))]
    let live = None;
    Sample {
        us_per_frame,
        live,
        peak,
        churn,
    }
}

fn kb(n: usize) -> String {
    format!("{:.0}", n as f64 / 1024.0)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let memory = std::env::var_os("AVM1BENCH_MEM").is_some();
    COUNTING.store(memory, Relaxed);
    let frames: u32 = args[1].parse().unwrap();
    let warmup: u32 = args[2].parse().unwrap();
    let repeats: usize = args[3].parse().unwrap();
    let mut total = 0.0;
    for file in &args[4..] {
        let mut samples: Vec<Sample> = (0..repeats)
            .map(|_| run(Path::new(file), frames, warmup))
            .collect();
        samples.sort_by(|a, b| a.us_per_frame.partial_cmp(&b.us_per_frame).unwrap());
        let m = &samples[repeats / 2];
        total += m.us_per_frame;
        let name = Path::new(file).file_name().unwrap().to_string_lossy();
        if memory {
            println!(
                "{name:50} {:10.1} us/frame  (min {:.1} max {:.1})  live {} KB  peak {} KB  churn {} KB/frame",
                m.us_per_frame,
                samples[0].us_per_frame,
                samples[repeats - 1].us_per_frame,
                m.live.map_or("-".to_string(), kb),
                kb(m.peak),
                kb(m.churn),
            );
        } else {
            println!(
                "{name:50} {:10.1} us/frame  (min {:.1} max {:.1})",
                m.us_per_frame,
                samples[0].us_per_frame,
                samples[repeats - 1].us_per_frame,
            );
        }
    }
    println!("{:50} {total:10.1} us/frame", "TOTAL");
}
