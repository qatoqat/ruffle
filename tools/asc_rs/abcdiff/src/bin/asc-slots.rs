// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! `asc-slots`: the slot oracle over the corpus (DESIGN.md §6.4, checkpoint
//! C3). Compiles items with `--dump-slots` (FlowAnalyzer, no codegen) and
//! compares their trait tables with the reference ABCs. Owner: WP S.

use std::path::PathBuf;
use std::process::ExitCode;

use asc_abcdiff::corpus::discover;
use asc_abcdiff::slots::{SlotOutcome, check_item};

const USAGE: &str = "\
asc-slots: compare asc-rs's trait slot/disp ids (after FlowAnalyzer) with the references

Usage: asc-slots [--repo DIR] [--filter SUBSTR | --all] [--max N]

  --repo DIR       the Ruffle checkout (default: found from the current directory)
  --filter SUBSTR  only items whose name contains SUBSTR (default: playerglobal)
  --all            every corpus item
  --max N          findings shown per item (default 30)

Exit status: 0 when every compared item matches, 1 otherwise, 2 on bad usage.
";

struct Args {
    repo: Option<PathBuf>,
    filter: Option<String>,
    max: usize,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        repo: None,
        filter: Some("playerglobal".into()),
        max: 30,
    };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{a} needs a value"));
        match a.as_str() {
            "--repo" => args.repo = Some(value()?.into()),
            "--filter" => args.filter = Some(value()?),
            "--all" => args.filter = None,
            "--max" => args.max = value()?.parse().map_err(|e| format!("--max: {e}"))?,
            "-h" | "--help" => return Err(String::new()),
            _ => return Err(format!("unknown argument {a}")),
        }
    }
    Ok(args)
}

/// The nearest ancestor of the current directory holding the corpus.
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
                eprintln!("asc-slots: {e}");
            }
            eprint!("{USAGE}");
            return ExitCode::from(if e.is_empty() { 0 } else { 2 });
        }
    };
    let Some(repo) = args.repo.or_else(find_repo) else {
        eprintln!("asc-slots: cannot find the Ruffle checkout; pass --repo");
        return ExitCode::from(2);
    };
    if let Err(e) = std::env::set_current_dir(&repo) {
        eprintln!("asc-slots: {}: {e}", repo.display());
        return ExitCode::from(2);
    }
    let mut items = discover(&PathBuf::new());
    if let Some(f) = &args.filter {
        items.retain(|i| i.name.contains(f.as_str()));
    }
    let (mut matched, mut differ, mut failed, mut unreferenced) = (0, 0, 0, 0);
    for item in &items {
        match check_item(item) {
            SlotOutcome::Failed(why) => {
                failed += 1;
                println!("{}: FAILED: {why}", item.name);
            }
            SlotOutcome::NoReference(why) => {
                unreferenced += 1;
                println!("{}: no reference: {why}", item.name);
            }
            SlotOutcome::Compared(report) if report.is_match() => {
                matched += 1;
                println!("{}: MATCH ({} traits)", item.name, report.reference_rows);
            }
            SlotOutcome::Compared(report) => {
                differ += 1;
                print!("{}: {}", item.name, report.to_text(args.max));
            }
        }
    }
    println!(
        "asc-slots: {} item(s): {matched} match, {differ} differ, {failed} failed, {unreferenced} without reference",
        items.len()
    );
    if differ == 0 && failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
