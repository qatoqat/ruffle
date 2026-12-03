//! Headless frame-time benchmark: loads SWFs without rendering and runs frames as fast as possible.
//!
//! Usage: avm1bench FRAMES WARMUP REPEATS file.swf [file.swf ...]
//! Each SWF is loaded into its own player; prints the median per-file time per frame and the sum.

use ruffle_core::PlayerBuilder;
use ruffle_core::backend::log::LogBackend;
use ruffle_core::backend::navigator::{NullExecutor, NullNavigatorBackend};
use ruffle_core::limits::ExecutionLimit;
use ruffle_core::tag_utils::movie_from_path;
use std::path::Path;
use std::time::{Duration, Instant};

struct Quiet;
impl LogBackend for Quiet {
    fn avm_trace(&self, message: &str) {
        if std::env::var_os("AVM1BENCH_TRACE").is_some() {
            println!("trace: {message}");
        }
    }
    fn avm_warning(&self, _message: &str) {}
}

fn run(file: &Path, frames: u32, warmup: u32) -> f64 {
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
    player.preload(&mut ExecutionLimit::none());
    for _ in 0..warmup {
        player.run_frame();
    }
    let start = Instant::now();
    for _ in 0..frames {
        player.run_frame();
    }
    start.elapsed().as_secs_f64() * 1e6 / frames as f64
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let frames: u32 = args[1].parse().unwrap();
    let warmup: u32 = args[2].parse().unwrap();
    let repeats: usize = args[3].parse().unwrap();
    let mut total = 0.0;
    for file in &args[4..] {
        let mut times: Vec<f64> = (0..repeats)
            .map(|_| run(Path::new(file), frames, warmup))
            .collect();
        times.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let median = times[repeats / 2];
        total += median;
        let name = Path::new(file).file_name().unwrap().to_string_lossy();
        println!("{name:50} {median:10.1} us/frame  (min {:.1} max {:.1})", times[0], times[repeats - 1]);
    }
    println!("{:50} {total:10.1} us/frame", "TOTAL");
}
