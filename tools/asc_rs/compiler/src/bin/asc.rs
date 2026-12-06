// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! `asc`: a drop-in for `java -jar asc.jar` (`Main`) and, with
//! `--script-compiler`, for `macromedia.asc.embedding.ScriptCompiler`
//! (DESIGN.md §7). Owner of the bodies: WP K.

use std::process::ExitCode;

use asc_compiler::{FsLoader, Options, Source, compile, compile_scripts};

const USAGE: &str = "\
asc-rs: ActionScript 3.0 compiler for AVM+ (a Rust port of asc 1.0)

Usage:
  asc {-AS3|-ES|-d|-md|-optimize|-strict|-import <file.abc>|-in <file.as>|
       -config ns::name=value|-use <namespace>|-avmtarget <n>}* file.as
  asc --script-compiler [-builtin] [-apiversioning] [-version <n>] [-optimize]
       [-out <name>] [-outdir <dir>] [-import <file.abc>] file.as...

Options are those of `java -jar asc.jar` (Main) and of
macromedia.asc.embedding.ScriptCompiler.
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty()
        || args
            .iter()
            .any(|a| a == "-h" || a == "--help" || a == "-help")
    {
        print!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    // Every compile runs on a thread with a 256 MiB stack (DESIGN.md §2.10).
    let worker = std::thread::Builder::new()
        .name("asc".into())
        .stack_size(256 << 20)
        .spawn(move || run(args));
    match worker.map(|h| h.join()) {
        Ok(Ok(code)) => code,
        _ => {
            eprintln!("asc-rs: internal error (panic)");
            ExitCode::from(101)
        }
    }
}

fn run(args: Vec<String>) -> ExitCode {
    let result = if args.first().map(String::as_str) == Some("--script-compiler") {
        match Options::from_script_compiler_args(&args[1..]) {
            Ok((opts, files)) => compile_scripts(&opts, &files, &FsLoader).map(|o| (opts, None, o)),
            Err(e) => {
                eprintln!("{e}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        let opts = match Options::from_main_args(&args) {
            Ok(opts) => opts,
            Err(e) => {
                eprintln!("{e}");
                return ExitCode::FAILURE;
            }
        };
        let main = Source::new(args.last().cloned().unwrap_or_default());
        compile(&opts, main.clone(), &FsLoader).map(|o| (opts, Some(main), o))
    };
    match result {
        Ok((opts, main, out)) => {
            for w in &out.warnings {
                let mut s = String::new();
                w.render(&mut s);
                eprint!("{s}");
            }
            // Output naming (`<file>.abc`, `-outdir`, `-out`) is WP K's.
            let path = match (&opts.out_dir, &opts.out, main) {
                (dir, Some(name), _) => dir.clone().unwrap_or_default().join(format!("{name}.abc")),
                (dir, None, Some(main)) => {
                    let file = main.path.with_extension("abc");
                    match dir {
                        Some(dir) => dir.join(file.file_name().unwrap_or_default()),
                        None => file,
                    }
                }
                (dir, None, None) => dir.clone().unwrap_or_default().join("out.abc"),
            };
            if let Err(e) = std::fs::write(&path, &out.abc) {
                eprintln!("asc-rs: cannot write {}: {e}", path.display());
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
        Err(failure) => {
            eprint!("{failure}");
            ExitCode::FAILURE
        }
    }
}
