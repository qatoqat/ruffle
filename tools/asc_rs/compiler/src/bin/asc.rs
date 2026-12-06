// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! `asc`: a drop-in for `java -jar asc.jar` (`Main`) and, with
//! `--script-compiler`, for `macromedia.asc.embedding.ScriptCompiler`
//! (DESIGN.md §7). Owner of the bodies: WP K.
//!
//! Output files, stderr text and exit status follow the Java drivers:
//! `Main` writes `<dir of the canonical file>/<name>.abc`, prints
//! `<name>.abc, N bytes written` or `N errors found`, and exits 0 even after
//! compile errors (only its help and "no file" paths exit 1).
//! `ScriptCompiler` writes `<outdir>/<out>.abc` and prints `<out>: N` and
//! `Files: N Time: Tms`. On top of that, asc-rs exits 1 when the port itself
//! failed (an `unported` or internal error) and 101 on a panic.
//!
//! `-swf` (`Compiler.makeSwf`): `Main` also writes `<name>.swf` next to the
//! ABC and reports it instead of the ABC; `ScriptCompiler` writes only the
//! SWF. A non-numeric `-swf` field is Java's uncaught
//! `NumberFormatException`: asc-rs prints its first line and stops with
//! exit status 1, as the JVM does.
//!
//! `--dump-slots` (anywhere on the line, asc-rs only) stops each compile
//! after FlowAnalyzer and prints the trait table to stdout instead of
//! writing an ABC (DESIGN.md §6.4; compare it with `abcdiff --slots-diff`).

use std::fs::File;
use std::io::{self, Write};
use std::process::ExitCode;

use asc_compiler::options::{main_usage, missing_filespec_message};
use asc_compiler::render::{RenderStyle, bytes_written, error_summary, render_all};
use asc_compiler::{
    Failure, FsLoader, MainEnd, Options, Output, SwfError, SwfFile, compile, compile_scripts,
    panic_message, parse_main_args, run_on_compiler_stack,
};
use asc_sema::diag::{DiagCode, Severity};

const USAGE: &str = "\
asc-rs: ActionScript 3.0 compiler for AVM+ (a Rust port of asc 1.0)

Usage:
  asc {-AS3|-ES|-d|-md|-o|-strict|-sanity|-import <file.abc>|-in <file.as>|
       -config ns::name=value|-use <namespace>|-avmtarget <n>|
       -swf classname,width,height[,fps]}* file.as
  asc --script-compiler [-builtin] [-apiversioning] [-optimize] [-d] [-AS3]
       [-out <name>] [-outdir <dir>] [-import <file.abc>] [-config ns::name=value]
       [-swf classname,width,height[,fps]] [@argfile] file.as...

Options are those of `java -jar asc.jar` (Main; note that Main ignores
`-optimize`, only `-o` optimizes) and of macromedia.asc.embedding.ScriptCompiler.
`asc -h` prints asc's own help.

  --dump-slots   (asc-rs only) stop after FlowAnalyzer and print the trait
                 table (object, name, ns, kind, slot_id, disp_id, var_index)
                 to stdout instead of writing the ABC
";

/// How the process ends, worst first wins.
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Status {
    Ok,
    /// An exception Java does not catch ends asc (`-swf` with a field that
    /// is not a number).
    Uncaught,
    /// An `unported`/internal error of asc-rs.
    PortFailure,
    Panic,
}

impl Status {
    fn code(self) -> ExitCode {
        match self {
            Status::Ok => ExitCode::SUCCESS,
            Status::Uncaught | Status::PortFailure => ExitCode::FAILURE,
            Status::Panic => ExitCode::from(101),
        }
    }
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help") {
        print!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let dump_slots = args.iter().any(|a| a == "--dump-slots");
    args.retain(|a| a != "--dump-slots");
    match args.split_first() {
        Some((first, rest)) if first == "--script-compiler" => script_compiler(rest, dump_slots),
        _ => main_compiler(&args, dump_slots),
    }
}

/// Prints `out`'s trait table (`--dump-slots`); `false` when there is none.
fn print_slots(out: &Output) -> bool {
    match &out.slots {
        Some(table) => {
            print!("{}", table.render());
            true
        }
        None => false,
    }
}

/// `java -jar asc.jar <args>`.
fn main_compiler(args: &[String], dump_slots: bool) -> ExitCode {
    let inv = match parse_main_args(args) {
        Ok(inv) => inv,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let mut status = Status::Ok;
    // `-log` redirects stderr for the rest of the run.
    let mut err: Box<dyn Write> = Box::new(io::stderr());
    let mut logging = false;
    for job in inv.jobs {
        if job.opts.log && !logging {
            logging = true;
            let filename = job.main.path.to_string_lossy();
            let stem = ["as", "es", "js"]
                .iter()
                .find_map(|e| filename.strip_suffix(&format!(".{e}")))
                .unwrap_or(&filename);
            let logfile = format!("{stem}.log");
            eprintln!("Logging to {logfile}");
            match File::create(&logfile) {
                Ok(f) => err = Box::new(f),
                Err(e) => eprintln!("asc-rs: cannot write {logfile}: {e}"),
            }
        }
        let mut opts = job.opts.clone();
        opts.dump_slots = dump_slots;
        let main = job.main.clone();
        let result = run_on_compiler_stack(move || compile(&opts, main, &FsLoader));
        let s = match result {
            Err(p) => {
                let _ = writeln!(
                    err,
                    "asc-rs: internal error (panic): {}",
                    panic_message(&*p)
                );
                Status::Panic
            }
            Ok(Ok(out)) if print_slots(&out) => {
                let _ = err.write_all(render_all(&out.warnings, RenderStyle::Main).as_bytes());
                Status::Ok
            }
            Ok(Ok(out)) => main_success(&mut *err, &job.opts, &out),
            Ok(Err(f)) => main_failure(&mut *err, &f),
        };
        status = status.max(s);
        if s == Status::Uncaught {
            return status.code();
        }
    }
    match inv.end {
        MainEnd::Done => status.code(),
        MainEnd::Help => {
            print!("{}", main_usage());
            ExitCode::FAILURE
        }
        MainEnd::MissingFilespec => {
            let _ = writeln!(err, "{}", missing_filespec_message());
            ExitCode::FAILURE
        }
    }
}

/// Warnings, the ABC file and `Compiler.doCompile`'s "bytes written" line.
fn main_success(err: &mut dyn Write, opts: &Options, out: &Output) -> Status {
    let _ = err.write_all(render_all(&out.warnings, RenderStyle::Main).as_bytes());
    let Some(path) = &out.out_path else {
        return Status::Ok;
    };
    if let Err(e) = std::fs::write(path, &out.abc) {
        // Java prints the stack trace and goes on.
        let _ = writeln!(err, "asc-rs: cannot write {}: {e}", path.display());
    }
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let quiet = opts.sanity || out.swf.is_some();
    let _ = err.write_all(bytes_written(&name, out.abc.len(), quiet).as_bytes());
    match &out.swf {
        Some(swf) => write_swf(err, swf),
        None => Status::Ok,
    }
}

/// The rest of `Compiler.makeSwf`: write the SWF and report it, or print
/// why there is none.
fn write_swf(err: &mut dyn Write, swf: &Result<SwfFile, SwfError>) -> Status {
    match swf {
        Ok(file) => {
            if let Err(e) = std::fs::write(&file.path, &file.bytes) {
                // Java prints the stack trace and goes on.
                let _ = writeln!(err, "asc-rs: cannot write {}: {e}", file.path.display());
            }
            let _ = writeln!(err, "{}", file.bytes_written());
            Status::Ok
        }
        Err(e @ SwfError::Invalid) => {
            let _ = writeln!(err, "{e}");
            Status::Ok
        }
        Err(e @ SwfError::NotANumber(_)) => {
            let _ = writeln!(err, "Exception in thread \"main\" {e}");
            Status::Uncaught
        }
    }
}

/// The diagnostics and `N errors found`. `Main.handleFile`'s own refusals
/// (a missing file, a missing `-in` file) are internal diagnostics without
/// a file: Java prints just the message and compiles nothing.
fn main_failure(err: &mut dyn Write, f: &Failure) -> Status {
    if let [d] = f.diagnostics.as_slice()
        && d.code == DiagCode::Internal
        && d.file.is_none()
    {
        let _ = writeln!(err, "{}", d.message);
        return Status::Ok;
    }
    let _ = err.write_all(render_all(&f.diagnostics, RenderStyle::Main).as_bytes());
    let errors = f
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count();
    let _ = err.write_all(error_summary(errors as u32).as_bytes());
    port_status(f)
}

fn port_status(f: &Failure) -> Status {
    if f.diagnostics.iter().any(|d| d.is_port_failure()) {
        Status::PortFailure
    } else {
        Status::Ok
    }
}

/// `java -cp asc.jar macromedia.asc.embedding.ScriptCompiler <args>`.
fn script_compiler(args: &[String], dump_slots: bool) -> ExitCode {
    let (mut opts, files) = match Options::from_script_compiler_args(args) {
        Ok(x) => x,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    opts.dump_slots = dump_slots;
    let result = run_on_compiler_stack(|| compile_scripts(&opts, &files, &FsLoader));
    let mut err = io::stderr();
    let status = match result {
        Err(p) => {
            let _ = writeln!(
                err,
                "asc-rs: internal error (panic): {}",
                panic_message(&*p)
            );
            Status::Panic
        }
        Ok(Ok(out)) => {
            let _ =
                err.write_all(render_all(&out.warnings, RenderStyle::ScriptCompiler).as_bytes());
            if print_slots(&out) {
                return Status::Ok.code();
            }
            if let Some(path) = &out.out_path
                && let Err(e) = std::fs::write(path, &out.abc)
            {
                let _ = writeln!(err, "asc-rs: cannot write {}: {e}", path.display());
            }
            // `makeSwf`'s report is in the log already.
            if let Some(Ok(file)) = &out.swf
                && let Err(e) = std::fs::write(&file.path, &file.bytes)
            {
                let _ = writeln!(err, "asc-rs: cannot write {}: {e}", file.path.display());
            }
            for l in &out.log {
                let _ = writeln!(err, "{l}");
            }
            if let Some(Err(e @ SwfError::NotANumber(_))) = &out.swf {
                let _ = writeln!(err, "Exception in thread \"main\" {e}");
                return Status::Uncaught.code();
            }
            Status::Ok
        }
        Ok(Err(f)) => {
            let _ =
                err.write_all(render_all(&f.diagnostics, RenderStyle::ScriptCompiler).as_bytes());
            for l in &f.log {
                let _ = writeln!(err, "{l}");
            }
            port_status(&f)
        }
    };
    status.code()
}
