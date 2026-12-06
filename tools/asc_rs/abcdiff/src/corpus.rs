// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! The `asc-corpus` scoreboard (DESIGN.md §6.2).
//!
//! Finds every Asc compilation of the SWF test suite plus playerglobal,
//! compiles each in-process through [`asc_compiler`] on its own 256 MiB
//! thread (panics are caught and count as failures), compares the result
//! with the committed reference and assigns a [`Level`]:
//!
//! - [`Level::L4`]: byte-identical ([`crate::diff`] says `IDENTICAL`);
//! - [`Level::L3`]: only pool order differs (`POOL_ORDER_ONLY`);
//! - [`Level::L2`]: the reference SWF with our ABC swapped in passes the test
//!   in Ruffle, as judged by the [`RunConfig::l2_cmd`] command (without one,
//!   L2 is not assessed);
//! - [`Level::L1`]: compiled without errors;
//! - [`Level::L0`]: the compile failed, but every source parses, as judged
//!   by [`RunConfig::parse`] (without a parse hook, L0 is not assessed);
//! - [`Level::Fail`]: anything else.
//!
//! Every outcome below L4 carries a triage [`Bucket`]: the first divergence's
//! category and key, or the first diagnostic (DESIGN.md §6.5).

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use asc_compiler::{FsLoader, Options, Source, compile, compile_scripts};
use asc_syntax::diag::{DiagCode, Severity};
use sha2::{Digest, Sha256};

use crate::diff::{self, Verdict};
use crate::extract;

/// How far an item gets (DESIGN.md §6.2). Ordered: a higher level is better.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    /// The compile failed (diagnostics, or a panic).
    Fail,
    /// Parses.
    L0,
    /// Compiles without diagnostics.
    L1,
    /// Our SWF passes the test in Ruffle.
    L2,
    /// Structurally equal to the reference, ignoring pool order.
    L3,
    /// Byte-identical to the reference.
    L4,
}

impl Level {
    pub const ALL: [Level; 6] = [
        Level::Fail,
        Level::L0,
        Level::L1,
        Level::L2,
        Level::L3,
        Level::L4,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Level::Fail => "fail",
            Level::L0 => "L0",
            Level::L1 => "L1",
            Level::L2 => "L2",
            Level::L3 => "L3",
            Level::L4 => "L4",
        }
    }

    pub fn parse(s: &str) -> Option<Level> {
        Level::ALL.into_iter().find(|l| l.as_str() == s)
    }
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Which asc entry point an item goes through.
#[derive(Clone, Debug)]
pub enum Driver {
    /// `java -jar asc.jar` (`Main`): one main file plus `-in` includes.
    Main { main: Source },
    /// `ScriptCompiler`: several files compiled together.
    Scripts { files: Vec<Source> },
}

/// One compilation of the corpus.
#[derive(Clone, Debug)]
pub struct Item {
    /// Stable name in the scoreboard: the test directory relative to
    /// `tests/tests/swfs` (with `#n` for its n-th Asc compiler after the
    /// first), or `playerglobal`.
    pub name: String,
    pub opts: Options,
    pub driver: Driver,
    /// The reference ABC, or why there is none (sources changed since the
    /// committed output was built, or it could not be read).
    pub reference: Result<Vec<u8>, String>,
    /// The test directory and the committed SWF (relative to it), for L2.
    /// `None` for playerglobal.
    pub test: Option<(PathBuf, String)>,
}

impl Item {
    /// Every source file the compile reads (main or scripts, then includes).
    pub fn sources(&self) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = match &self.driver {
            Driver::Main { main } => vec![main.path().to_owned()],
            Driver::Scripts { files } => files.iter().map(|f| f.path().to_owned()).collect(),
        };
        v.extend(self.opts.includes.iter().map(|s| s.path().to_owned()));
        v
    }
}

/// Parses one source file without compiling it: `Ok` when the parser
/// reports no diagnostic. Assesses L0.
pub type ParseHook = fn(&Path) -> Result<(), String>;

/// How the levels the compiler alone cannot decide are assessed.
#[derive(Clone, Debug, Default)]
pub struct RunConfig {
    /// L0: parses every source of a failed item.
    pub parse: Option<ParseHook>,
    /// L2: a command (program and arguments) run for an item that compiles
    /// but is below L3. Its environment has `ASC_CORPUS_ITEM` (the item
    /// name), `ASC_CORPUS_TEST_DIR` (the original test directory),
    /// `ASC_CORPUS_DIR` (a copy of it whose committed SWF holds our ABC) and
    /// `ASC_CORPUS_SWF` (that SWF). Exit status 0 means the test passes.
    pub l2_cmd: Option<Vec<String>>,
    /// Where the L2 copies go.
    pub work_dir: PathBuf,
}

/// Where a failing item goes in `--triage` (DESIGN.md §6.5).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Bucket {
    /// A diff category (`code`, `slot_id`, ...), or for a failed compile
    /// `unported`, `ice`, `error`, `internal` or `panic`.
    pub group: String,
    /// The finding's key (an opcode pair, a field), the unported Java
    /// method, the error code, or the panic message.
    pub key: String,
}

/// The outcome of one item.
#[derive(Clone, Debug)]
pub struct Outcome {
    pub name: String,
    pub level: Level,
    /// One line: the first diagnostic, the panic message, or why the output
    /// is not L4.
    pub note: String,
    /// Why the item has no usable reference (`None`: it has one).
    pub no_reference: Option<String>,
    /// Where `--triage` puts it (`None` at L4).
    pub bucket: Option<Bucket>,
    /// The diff report (at most 20 findings), when there is one.
    pub report: Option<String>,
}

/// Finds every item under the Ruffle repository root `repo`.
pub fn discover(repo: &Path) -> Vec<Item> {
    let mut items = Vec::new();
    let swfs = repo.join("tests/tests/swfs");
    let import = repo.join("tools/asc_rs/reference/playerglobal_avm2.abc");
    let mut tomls: Vec<PathBuf> = walkdir::WalkDir::new(&swfs)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file() && e.file_name() == "test.toml")
        .map(walkdir::DirEntry::into_path)
        .collect();
    tomls.sort();
    for toml_path in tomls {
        let Ok(text) = std::fs::read_to_string(&toml_path) else {
            continue;
        };
        let Ok(table) = text.parse::<toml::Table>() else {
            continue;
        };
        let Some(compilers) = table.get("compilers").and_then(toml::Value::as_array) else {
            continue;
        };
        let dir = toml_path.parent().unwrap_or(Path::new("."));
        let rel = dir
            .strip_prefix(&swfs)
            .unwrap_or(dir)
            .to_string_lossy()
            .replace('\\', "/");
        let ascs = compilers
            .iter()
            .filter_map(toml::Value::as_table)
            .filter(|c| c.get("type").and_then(toml::Value::as_str) == Some("Asc"));
        for (n, c) in ascs.enumerate() {
            let name = if n == 0 {
                rel.clone()
            } else {
                format!("{rel}#{n}")
            };
            items.push(asc_test_item(name, dir, c, &import));
        }
    }
    items.push(playerglobal_item(repo, &import));
    items
}

/// One `[[compilers]] type = "Asc"` entry, with the arguments
/// `tests/framework/src/compiler/asc.rs` passes to asc.
fn asc_test_item(name: String, dir: &Path, c: &toml::Table, import: &Path) -> Item {
    let str_of = |k: &str| c.get(k).and_then(toml::Value::as_str);
    let bool_of = |k: &str| c.get(k).and_then(toml::Value::as_bool);
    let class = str_of("class").unwrap_or("Test");
    let target = str_of("target").unwrap_or("test.swf");
    let scripts: Vec<String> = c
        .get("scripts")
        .and_then(toml::Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(toml::Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let class_script = format!("{class}.as");
    let opts = Options {
        as3: true,
        metadata: true,
        // The framework passes `-optimize` (unless `optimize = false`), but
        // `Main` ignores it: only `-O` sets the flag (Main.java:266,
        // HELLO_PATH.md §2.1). The Asc references are unoptimized.
        optimize: false,
        debug: bool_of("debug").unwrap_or(false),
        imports: vec![Source::new(import)],
        includes: scripts
            .iter()
            .filter(|s| **s != class_script)
            .map(|s| Source::new(dir.join(s)))
            .collect(),
        ..Options::default()
    };
    let reference = match asc_source_sha256(dir, c, &scripts) {
        Err(e) => Err(e),
        Ok(actual) => match str_of("source_sha256") {
            None => Err("no source_sha256: the committed SWF is not a known reference".into()),
            Some(recorded) if recorded != actual => {
                Err("sources changed since the committed SWF was built".into())
            }
            Some(_) => abc_from_swf(&dir.join(target)),
        },
    };
    Item {
        name,
        opts,
        driver: Driver::Main {
            main: Source::new(dir.join(class_script)),
        },
        reference,
        test: Some((dir.to_owned(), target.to_owned())),
    }
}

/// `source_sha256` as the test runner recorded it for asc.jar builds (until
/// asc-rs replaced asc.jar; see `tests/README.md`): SHA-256 over the `{:?}`
/// renderings of an Asc compiler's options, then each script.
fn asc_source_sha256(dir: &Path, c: &toml::Table, scripts: &[String]) -> Result<String, String> {
    let opt_str = |k: &str| c.get(k).and_then(toml::Value::as_str).map(str::to_owned);
    let opt_bool = |k: &str| c.get(k).and_then(toml::Value::as_bool);
    let swf_version = c
        .get("swf_version")
        .and_then(toml::Value::as_integer)
        .map(|v| v as u8);
    let stage = c.get("stage_transform").and_then(toml::Value::as_table);
    let coord = |k: &str| {
        stage
            .and_then(|s| s.get(k))
            .and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)))
            .unwrap_or(0.0)
    };
    let key = format!(
        "asc class={:?} scripts={:?} swf_version={:?} stage=({},{}) use_network={:?} optimize={:?} debug={:?}",
        opt_str("class"),
        scripts,
        swf_version,
        coord("x"),
        coord("y"),
        opt_bool("use_network"),
        opt_bool("optimize"),
        opt_bool("debug"),
    );
    let mut hash = Sha256::new();
    let mut add = |label: &str, bytes: &[u8]| {
        hash.update((label.len() as u64).to_le_bytes());
        hash.update(label.as_bytes());
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    };
    add("options", key.as_bytes());
    for script in scripts {
        let bytes = std::fs::read(dir.join(script)).map_err(|e| format!("{script}: {e}"))?;
        add(script, &bytes);
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// The ABC of the (first) DoAbc/DoAbc2 tag of a SWF.
fn abc_from_swf(path: &Path) -> Result<Vec<u8>, String> {
    extract::abc_from_file(path, 0)
}

/// Playerglobal as `core/build_playerglobal` compiles it, against asc.jar's
/// raw ABC in `tools/asc_rs/reference/` (valid only while its key matches the
/// sources).
fn playerglobal_item(repo: &Path, cache_abc: &Path) -> Item {
    let classes = repo.join("core/src/avm2/globals");
    let opts = Options {
        optimize: true,
        builtin: true,
        api_versioning: true,
        version: Some(9),
        out: Some("playerglobal_avm2".into()),
        ..Options::default()
    };
    let key_file = repo.join("tools/asc_rs/reference/playerglobal_avm2.key");
    let reference = match (
        playerglobal_key(&classes),
        std::fs::read_to_string(&key_file),
    ) {
        (Ok(key), Ok(recorded)) if recorded == format!("{key:016x}\n") => {
            std::fs::read(cache_abc).map_err(|e| format!("{}: {e}", cache_abc.display()))
        }
        (Ok(_), Ok(_)) => Err("playerglobal_avm2.key does not match the AS3 sources".into()),
        (Err(e), _) => Err(e),
        (_, Err(e)) => Err(format!("{}: {e}", key_file.display())),
    };
    Item {
        name: "playerglobal".into(),
        opts,
        driver: Driver::Scripts {
            files: vec![
                Source::new(classes.join("Toplevel.as")),
                Source::new(classes.join("globals.as")),
            ],
        },
        reference,
        test: None,
    }
}

/// The key of `tools/asc_rs/reference/playerglobal_avm2.key`: FNV-1a 64 of every
/// file under `dir` (relative path, NUL, length, contents), in sorted order.
fn playerglobal_key(dir: &Path) -> Result<u64, String> {
    let mut files: Vec<PathBuf> = walkdir::WalkDir::new(dir)
        .into_iter()
        .map(|e| e.map_err(|e| e.to_string()))
        .filter(|e| e.as_ref().map_or(true, |e| e.file_type().is_file()))
        .map(|e| e.map(walkdir::DirEntry::into_path))
        .collect::<Result<_, _>>()?;
    files.sort();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |bytes: &[u8]| {
        for &b in bytes {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    for path in files {
        let rel = path
            .strip_prefix(dir)
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .replace('\\', "/");
        let data = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        feed(rel.as_bytes());
        feed(&[0]);
        feed(&(data.len() as u64).to_le_bytes());
        feed(&data);
    }
    Ok(hash)
}

/// Runs `f` on its own 256 MiB thread (asc recurses deeply), catching
/// panics.
fn on_big_stack<T: Send>(name: &str, f: impl FnOnce() -> T + Send) -> Result<T, String> {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .name(name.to_owned())
            .stack_size(256 << 20)
            .spawn_scoped(s, f)
            .map_err(|e| format!("cannot spawn a thread: {e}"))?
            .join()
            .map_err(|panic| format!("panic: {}", panic_message(&*panic)))
    })
}

/// The triage bucket of a failed compile, from its first error (or panic).
fn failure_bucket(message: &str, code: Option<String>) -> Bucket {
    let message = first_line(message);
    let (group, key) = if let Some(what) = message
        .strip_prefix("panic: asc: unported: ")
        .or_else(|| message.strip_prefix("asc-rs: unported: "))
    {
        ("unported", what.to_owned())
    } else if let Some(what) = message.strip_prefix("asc-rs: internal error: ") {
        ("ice", what.to_owned())
    } else if let Some(what) = message.strip_prefix("panic: ") {
        ("panic", what.to_owned())
    } else if let Some(code) = code {
        ("error", code)
    } else {
        ("error", message.to_owned())
    };
    Bucket {
        group: group.to_owned(),
        key,
    }
}

/// Compiles one item on its own 256 MiB thread and scores it.
pub fn run_item(item: &Item, cfg: &RunConfig) -> Outcome {
    let result = on_big_stack(&item.name, || match &item.driver {
        Driver::Main { main } => compile(&item.opts, main.clone(), &FsLoader),
        Driver::Scripts { files } => compile_scripts(&item.opts, files, &FsLoader),
    });
    let mut outcome = Outcome {
        name: item.name.clone(),
        level: Level::Fail,
        note: String::new(),
        no_reference: item.reference.as_ref().err().cloned(),
        bucket: None,
        report: None,
    };
    let out = match result {
        Err(panic) => {
            outcome.bucket = Some(failure_bucket(&panic, None));
            outcome.note = panic;
            outcome.level = parse_level(item, cfg);
            return outcome;
        }
        Ok(Err(failure)) => {
            let first = failure
                .diagnostics
                .iter()
                .find(|d| d.severity == Severity::Error)
                .or(failure.diagnostics.first());
            let (msg, code) = first.map_or(("failed without a diagnostic".to_owned(), None), |d| {
                let code = match d.code {
                    DiagCode::Error(c) => Some(c.java_name().to_owned()),
                    _ => None,
                };
                (d.message.clone(), code)
            });
            outcome.note = first_line(&msg).to_owned();
            outcome.bucket = Some(failure_bucket(&msg, code));
            outcome.level = parse_level(item, cfg);
            return outcome;
        }
        Ok(Ok(out)) => out,
    };
    outcome.level = Level::L1;
    match &item.reference {
        Ok(r) => {
            let report = diff::diff(&out.abc, r);
            match report.verdict {
                Verdict::Identical => {
                    outcome.level = Level::L4;
                    return outcome;
                }
                Verdict::PoolOrderOnly => outcome.level = Level::L3,
                Verdict::Structural(_) => {}
            }
            if let Some(f) = report.first() {
                outcome.note = format!(
                    "{} ({} findings)",
                    first_line(&f.to_string()),
                    report.findings.len()
                );
                outcome.bucket = Some(Bucket {
                    group: f.category.as_str().to_owned(),
                    key: f.key.clone(),
                });
            }
            outcome.report = Some(report.to_text(20, None));
        }
        Err(why) => {
            outcome.note = format!("no reference: {why}");
            outcome.bucket = Some(Bucket {
                group: "no_reference".into(),
                key: why.clone(),
            });
        }
    }
    if outcome.level < Level::L2 && cfg.l2_cmd.is_some() {
        match l2_check(item, &out.abc, cfg) {
            Ok(()) => outcome.level = Level::L2,
            Err(e) => outcome.note = format!("{}; L2: {e}", outcome.note),
        }
    }
    outcome
}

/// L0 for a failed compile: every source parses (needs a parse hook).
fn parse_level(item: &Item, cfg: &RunConfig) -> Level {
    let Some(parse) = cfg.parse else {
        return Level::Fail;
    };
    let all_parse = item
        .sources()
        .iter()
        .all(|path| on_big_stack(&item.name, || parse(path)).is_ok_and(|r| r.is_ok()));
    if all_parse { Level::L0 } else { Level::Fail }
}

/// File-name-safe form of an item name.
fn sanitize(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// L2: copies the test directory, swaps our ABC into its committed SWF and
/// runs the configured command on it.
fn l2_check(item: &Item, abc: &[u8], cfg: &RunConfig) -> Result<(), String> {
    let Some(cmd) = &cfg.l2_cmd else {
        return Err("no L2 command".into());
    };
    let Some((test_dir, target)) = &item.test else {
        return Err("not a test (no SWF to run)".into());
    };
    let (program, args) = cmd.split_first().ok_or("empty L2 command")?;
    let work =
        std::path::absolute(cfg.work_dir.join(sanitize(&item.name))).map_err(|e| e.to_string())?;
    if work.exists() {
        std::fs::remove_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    }
    for entry in walkdir::WalkDir::new(test_dir) {
        let entry = entry.map_err(|e| e.to_string())?;
        let rel = entry
            .path()
            .strip_prefix(test_dir)
            .map_err(|e| e.to_string())?;
        let dest = work.join(rel);
        if entry.file_type().is_dir() {
            std::fs::create_dir_all(&dest)
        } else {
            std::fs::copy(entry.path(), &dest).map(drop)
        }
        .map_err(|e| format!("{}: {e}", dest.display()))?;
    }
    let reference_swf = std::fs::read(test_dir.join(target))
        .map_err(|e| format!("{}: {e}", test_dir.join(target).display()))?;
    let swf = extract::replace_first_abc(&reference_swf, abc)?;
    let swf_path = work.join(target);
    std::fs::write(&swf_path, swf).map_err(|e| format!("{}: {e}", swf_path.display()))?;
    let status = std::process::Command::new(program)
        .args(args)
        .env("ASC_CORPUS_ITEM", &item.name)
        .env(
            "ASC_CORPUS_TEST_DIR",
            std::path::absolute(test_dir).map_err(|e| e.to_string())?,
        )
        .env("ASC_CORPUS_DIR", &work)
        .env("ASC_CORPUS_SWF", &swf_path)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|e| format!("{program}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("the test fails ({status})"))
    }
}

fn panic_message(p: &(dyn std::any::Any + Send)) -> String {
    let msg = p
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| p.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("(non-string payload)");
    first_line(msg).to_owned()
}

fn first_line(s: &str) -> &str {
    s.lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim()
}

/// Runs every item with `jobs` workers; outcomes come back in item order.
pub fn run_all(items: &[Item], jobs: usize, cfg: &RunConfig) -> Vec<Outcome> {
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<Option<Outcome>>> = Mutex::new(vec![None; items.len()]);
    std::thread::scope(|s| {
        for _ in 0..jobs.max(1) {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = items.get(i) else { break };
                    let outcome = run_item(item, cfg);
                    results.lock().expect("asc-corpus: results lock")[i] = Some(outcome);
                }
            });
        }
    });
    results
        .into_inner()
        .expect("asc-corpus: results lock")
        .into_iter()
        .map(|o| o.expect("asc-corpus: every item ran"))
        .collect()
}

/// The ratchet file (`corpus.toml`): item name → level.
pub type Scoreboard = BTreeMap<String, Level>;

/// Reads a `corpus.toml`; a missing file is an empty scoreboard.
pub fn read_scoreboard(path: &Path) -> Result<Scoreboard, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Scoreboard::new()),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let table: toml::Table = text
        .parse()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let items = table
        .get("items")
        .and_then(toml::Value::as_table)
        .cloned()
        .unwrap_or_default();
    items
        .into_iter()
        .map(|(k, v)| {
            let level = v
                .as_str()
                .and_then(Level::parse)
                .ok_or_else(|| format!("{}: bad level for {k}", path.display()))?;
            Ok((k, level))
        })
        .collect()
}

/// Items whose level dropped below the recorded one: (name, was, now).
pub fn regressions(old: &Scoreboard, outcomes: &[Outcome]) -> Vec<(String, Level, Level)> {
    outcomes
        .iter()
        .filter_map(|o| {
            let was = *old.get(&o.name)?;
            (o.level < was).then(|| (o.name.clone(), was, o.level))
        })
        .collect()
}

/// `corpus.toml`: the ratchet, one line per item.
pub fn render_scoreboard(outcomes: &[Outcome]) -> String {
    let mut s = String::from(
        "# asc-corpus scoreboard (DESIGN.md §6.2): item -> level. Written by `asc-corpus`;\n\
         # CI fails when an item's level drops. Levels: fail < L0 < L1 < L2 < L3 < L4.\n\n[items]\n",
    );
    let sorted: BTreeMap<&str, Level> = outcomes
        .iter()
        .map(|o| (o.name.as_str(), o.level))
        .collect();
    for (name, level) in sorted {
        s.push_str(&format!("{name:?} = \"{level}\"\n"));
    }
    s
}

/// `CORPUS.md`: totals per level and the note of every item.
pub fn render_report(outcomes: &[Outcome]) -> String {
    let mut s = String::from(
        "<!-- This file is part of asc-rs, a Rust port of the Apache Flex ActionScript compiler\n\
         (asc 1.0). The original is licensed to the ASF under the Apache License, Version 2.0. -->\n\n\
         # asc-corpus scoreboard\n\nGenerated by `cargo run -p asc_abcdiff --bin asc-corpus`; do not edit.\n\n\
         | Level | Items |\n|---|---|\n",
    );
    for level in Level::ALL.into_iter().rev() {
        let n = outcomes.iter().filter(|o| o.level == level).count();
        s.push_str(&format!("| {level} | {n} |\n"));
    }
    s.push_str(&format!("| total | {} |\n\n", outcomes.len()));
    let missing = outcomes.iter().filter(|o| o.no_reference.is_some()).count();
    s.push_str(&format!(
        "{missing} item(s) have no usable reference, so they cannot reach L3 or L4.\n\n"
    ));
    s.push_str("## Triage (by first divergence)\n\n");
    s.push_str(&crate::triage::render_markdown(&crate::triage::buckets(
        outcomes,
    )));
    s.push_str("\n## Items\n\n");
    s.push_str("| Item | Level | Note | Reference |\n|---|---|---|---|\n");
    let mut sorted: Vec<&Outcome> = outcomes.iter().collect();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    for o in sorted {
        let note = o.note.replace('|', "\\|");
        let reference = o
            .no_reference
            .as_deref()
            .unwrap_or("yes")
            .replace('|', "\\|");
        s.push_str(&format!(
            "| {} | {} | {note} | {reference} |\n",
            o.name, o.level
        ));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcome(name: &str, level: Level) -> Outcome {
        Outcome {
            name: name.into(),
            level,
            note: String::new(),
            no_reference: None,
            bucket: None,
            report: None,
        }
    }

    #[test]
    fn scoreboard_round_trips_and_detects_drops() {
        let outcomes = [
            outcome("a/b", Level::L4),
            outcome("playerglobal", Level::Fail),
        ];
        let dir = std::env::temp_dir().join(format!("asc-corpus-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("corpus.toml");
        std::fs::write(&path, render_scoreboard(&outcomes)).unwrap();
        let board = read_scoreboard(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(board["a/b"], Level::L4);
        assert_eq!(board["playerglobal"], Level::Fail);
        let now = [outcome("a/b", Level::L1), outcome("new", Level::Fail)];
        assert_eq!(
            regressions(&board, &now),
            vec![("a/b".to_owned(), Level::L4, Level::L1)]
        );
    }

    #[test]
    fn levels_are_ordered() {
        assert!(Level::Fail < Level::L0 && Level::L3 < Level::L4);
        assert_eq!(Level::parse("L2"), Some(Level::L2));
        assert_eq!(Level::parse("x"), None);
    }
}
