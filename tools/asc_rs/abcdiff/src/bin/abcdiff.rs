// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! `abcdiff`: structural diff of two ABC files (DESIGN.md §6.1).

use std::path::PathBuf;
use std::process::ExitCode;

use asc_abcdiff::{Model, diff, extract, slots};

const USAGE: &str = "\
abcdiff: structural diff of two ABC files (.abc, or the DoAbc tags of a .swf)

Usage: abcdiff [options] LEFT RIGHT     compare (left: ours, right: the reference)
       abcdiff --dump FILE              print the resolved model and disassembly
       abcdiff --slots FILE             print the trait slot table (DESIGN.md §6.4),
                                        as `asc --dump-slots` prints it
       abcdiff --slots-diff OURS REF    compare trait tables (OURS: the text of
                                        `asc --dump-slots`, or an ABC/SWF)

  --max N       show at most N findings (default 50)
  --only X      only findings of category X, or whose path contains X
  --json        print the report as JSON
  --tag N       use the N-th DoAbc tag of a SWF (default 0)

Exit status: 0 identical, 1 different, 2 error.
";

struct Args {
    files: Vec<PathBuf>,
    max: usize,
    only: Option<String>,
    json: bool,
    tag: usize,
    dump: bool,
    slots: bool,
    slots_diff: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        files: Vec::new(),
        max: 50,
        only: None,
        json: false,
        tag: 0,
        dump: false,
        slots: false,
        slots_diff: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{a} needs a value"));
        match a.as_str() {
            "--max" => args.max = value()?.parse().map_err(|e| format!("--max: {e}"))?,
            "--only" => args.only = Some(value()?),
            "--json" => args.json = true,
            "--tag" => args.tag = value()?.parse().map_err(|e| format!("--tag: {e}"))?,
            "--dump" => args.dump = true,
            "--slots" => args.slots = true,
            "--slots-diff" => args.slots_diff = true,
            "-h" | "--help" => return Err(String::new()),
            s if s.starts_with("--") => return Err(format!("unknown option {s}")),
            _ => args.files.push(a.into()),
        }
    }
    let want = if args.dump || args.slots { 1 } else { 2 };
    if args.files.len() != want {
        return Err(format!("expected {want} file(s)"));
    }
    Ok(args)
}

fn run(args: &Args) -> Result<bool, String> {
    let read = |p: &PathBuf| extract::abc_from_file(p, args.tag);
    let table = |p: &PathBuf| match std::fs::read_to_string(p) {
        Ok(text) if text.starts_with(slots::HEADER) => slots::SlotTable::parse(&text),
        _ => slots::reference_table(&read(p)?),
    };
    if args.slots {
        print!("{}", table(&args.files[0])?.render());
        return Ok(true);
    }
    if args.dump {
        print!("{}", Model::parse(&read(&args.files[0])?)?.dump());
        return Ok(true);
    }
    if args.slots_diff {
        let report = slots::compare(&table(&args.files[0])?, &table(&args.files[1])?);
        print!("{}", report.to_text(args.max));
        return Ok(report.is_match());
    }
    let (a, b) = (read(&args.files[0])?, read(&args.files[1])?);
    let report = diff(&a, &b);
    if args.json {
        println!("{}", report.to_json(args.max, args.only.as_deref()));
    } else {
        print!("{}", report.to_text(args.max, args.only.as_deref()));
    }
    Ok(report.verdict == asc_abcdiff::Verdict::Identical)
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            if !e.is_empty() {
                eprintln!("abcdiff: {e}");
            }
            eprint!("{USAGE}");
            return ExitCode::from(if e.is_empty() { 0 } else { 2 });
        }
    };
    match run(&args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("abcdiff: {e}");
            ExitCode::from(2)
        }
    }
}
