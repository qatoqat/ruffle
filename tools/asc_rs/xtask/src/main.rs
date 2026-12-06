// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! `cargo xtask <task>` for asc-rs (alias in `.cargo/config.toml`).
//!
//! Tasks:
//! - `lint-asc [ROOT]`: the asc-rs source rules (see [`asc_xtask::lint`]).
//!   `ROOT` defaults to `tools/asc_rs`.

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("lint-asc") => {
            let root = args.get(1).map(PathBuf::from).unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .parent()
                    .expect("xtask lives inside tools/asc_rs")
                    .to_path_buf()
            });
            match asc_xtask::lint::lint_tree(&root) {
                Ok(report) => {
                    for finding in &report.findings {
                        println!("{finding}");
                    }
                    println!(
                        "lint-asc: {} file(s) checked ({} Zone F), {} finding(s)",
                        report.files,
                        report.zone_f_files,
                        report.findings.len()
                    );
                    if report.findings.is_empty() {
                        ExitCode::SUCCESS
                    } else {
                        ExitCode::FAILURE
                    }
                }
                Err(e) => {
                    eprintln!("lint-asc: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => {
            eprintln!("usage: cargo xtask lint-asc [ROOT]");
            ExitCode::FAILURE
        }
    }
}
