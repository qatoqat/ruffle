// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! `asc-corpus`: compiles the whole corpus with asc-rs, writes the
//! scoreboard (`tools/asc_rs/corpus.toml`, `tools/asc_rs/CORPUS.md`) and
//! fails when an item's level drops (DESIGN.md §6.2).

use std::path::PathBuf;
use std::process::ExitCode;

use asc_abcdiff::corpus::{
    Level, ParseHook, RunConfig, discover, read_scoreboard, regressions, render_report,
    render_scoreboard, run_all,
};
use asc_abcdiff::triage;

/// The L0 parse check: the file parses (with its `include`s) under `-AS3`
/// with no diagnostic, through the driver's parse-only entry.
const PARSE_HOOK: Option<ParseHook> = Some(parse_check);

fn parse_check(path: &std::path::Path) -> Result<(), String> {
    let opts = asc_compiler::Options {
        as3: true,
        ..asc_compiler::Options::default()
    };
    let main = asc_compiler::Source::new(path);
    match asc_compiler::parse_only(&opts, &main, &asc_compiler::FsLoader) {
        Ok(_) => Ok(()),
        Err(f) => Err(f.to_string()),
    }
}

const USAGE: &str = "\
asc-corpus: score asc-rs against the committed asc.jar outputs

Usage: asc-corpus [--repo DIR] [--filter SUBSTR] [--jobs N] [--no-write] [--force]
                  [--triage] [--details] [--l2-cmd CMD] [--work-dir DIR]

  --repo DIR       the Ruffle checkout (default: found from the current directory)
  --filter SUBSTR  only items whose name contains SUBSTR (implies --no-write)
  --jobs N         parallel compiles (default 4)
  --no-write       do not update corpus.toml / CORPUS.md
  --force          write the scoreboard even if some item's level dropped
  --triage         print the failing items grouped by first divergence
  --details        print the diff report of every item below L4
  --l2-cmd CMD     assess L2: run CMD (split on whitespace) per compiled item
                   below L3, with ASC_CORPUS_ITEM, ASC_CORPUS_TEST_DIR,
                   ASC_CORPUS_DIR (the test copy holding our SWF) and
                   ASC_CORPUS_SWF set; exit status 0 = the test passes
  --work-dir DIR   where the L2 test copies go (default target/asc-corpus)
";

struct Args {
    repo: Option<PathBuf>,
    filter: Option<String>,
    jobs: usize,
    write: bool,
    force: bool,
    triage: bool,
    details: bool,
    l2_cmd: Option<Vec<String>>,
    work_dir: PathBuf,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        repo: None,
        filter: None,
        jobs: 4,
        write: true,
        force: false,
        triage: false,
        details: false,
        l2_cmd: None,
        work_dir: PathBuf::from("target/asc-corpus"),
    };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{a} needs a value"));
        match a.as_str() {
            "--repo" => args.repo = Some(value()?.into()),
            "--filter" => {
                args.filter = Some(value()?);
                args.write = false;
            }
            "--jobs" => args.jobs = value()?.parse().map_err(|e| format!("--jobs: {e}"))?,
            "--no-write" => args.write = false,
            "--force" => args.force = true,
            "--triage" => args.triage = true,
            "--details" => args.details = true,
            "--l2-cmd" => {
                args.l2_cmd = Some(value()?.split_whitespace().map(str::to_owned).collect());
            }
            "--work-dir" => args.work_dir = value()?.into(),
            "-h" | "--help" => return Err(String::new()),
            _ => return Err(format!("unknown argument {a}")),
        }
    }
    Ok(args)
}

/// The nearest ancestor of the current directory holding `tests/tests/swfs`.
fn find_repo() -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok()?;
    cwd.ancestors()
        .find(|d| d.join("tests/tests/swfs").is_dir() && d.join("tools/asc_rs").is_dir())
        .map(PathBuf::from)
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            if !e.is_empty() {
                eprintln!("asc-corpus: {e}");
            }
            eprint!("{USAGE}");
            return if e.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            };
        }
    };
    let Some(repo) = args.repo.or_else(find_repo) else {
        eprintln!("asc-corpus: cannot find the Ruffle checkout; pass --repo");
        return ExitCode::FAILURE;
    };
    // Work from the checkout so every path (and every message written to the
    // scoreboard) is repository-relative.
    if let Err(e) = std::env::set_current_dir(&repo) {
        eprintln!("asc-corpus: {}: {e}", repo.display());
        return ExitCode::FAILURE;
    }
    let repo = PathBuf::new();
    let mut items = discover(&repo);
    if let Some(f) = &args.filter {
        items.retain(|i| i.name.contains(f.as_str()));
    }
    let with_ref = items.iter().filter(|i| i.reference.is_ok()).count();
    eprintln!(
        "asc-corpus: {} items ({with_ref} with a valid reference), {} jobs",
        items.len(),
        args.jobs
    );
    let cfg = RunConfig {
        parse: PARSE_HOOK,
        l2_cmd: args.l2_cmd.clone(),
        work_dir: args.work_dir.clone(),
    };
    let outcomes = run_all(&items, args.jobs, &cfg);
    if args.details {
        for o in outcomes.iter().filter(|o| o.level < Level::L4) {
            println!("--- {} [{}] {}", o.name, o.level, o.note);
            if let Some(r) = &o.report {
                print!("{r}");
            }
        }
    }
    if args.triage {
        print!("{}", triage::render_text(&triage::buckets(&outcomes), 10));
    }
    for level in Level::ALL.into_iter().rev() {
        let n = outcomes.iter().filter(|o| o.level == level).count();
        println!("{level:>4}: {n}");
    }

    let dir = repo.join("tools/asc_rs");
    let board_path = dir.join("corpus.toml");
    let old = match read_scoreboard(&board_path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("asc-corpus: {e}");
            return ExitCode::FAILURE;
        }
    };
    let drops = regressions(&old, &outcomes);
    for (name, was, now) in &drops {
        eprintln!("asc-corpus: REGRESSION {name}: {was} -> {now}");
    }
    if args.write && (drops.is_empty() || args.force) {
        let written = std::fs::write(&board_path, render_scoreboard(&outcomes))
            .and_then(|()| std::fs::write(dir.join("CORPUS.md"), render_report(&outcomes)));
        if let Err(e) = written {
            eprintln!("asc-corpus: cannot write the scoreboard: {e}");
            return ExitCode::FAILURE;
        }
        eprintln!("asc-corpus: wrote {}", board_path.display());
    }
    if drops.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
