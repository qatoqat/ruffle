// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Command-line options of `asc.jar` (`Main`) and of
//! `macromedia.asc.embedding.ScriptCompiler` (Zone I; owner of the parsing
//! bodies: WP K).
//!
//! Both parsers follow their Java originals flag by flag, including the
//! oddities that decide what gets compiled:
//! - `Main` dispatches on the second character of a flag, so `-optimize`
//!   sets nothing (only `-o`, case `'o'` with `"-O".equalsIgnoreCase`, sets
//!   `optimize`; `-O` itself is not a lower-case `'o'` and asks for help),
//!   `-i<anything>` but `-in`/`-import` asks for an IL listing, and every
//!   `-d…` but `-doc` is `-d`. HELLO_PATH.md §2.1.
//! - `Main` compiles each file as soon as it meets it, with the options seen
//!   so far ([`parse_main_args`]).
//! - `ScriptCompiler` compares whole flags and treats anything else as a file.
//!
//! Flags whose effect is out of scope (DESIGN.md §1: IL listings, parse-tree
//! dumps, `-exe`, the lint mode, asdoc, the `-O2` global optimizer,
//! non-English messages) are recorded in [`Options::unsupported`]; the
//! drivers refuse to compile with them instead of silently ignoring them.

use std::fmt;
use std::path::{Path, PathBuf};

use asc_sema::diag::{ErrorCode, replace_string_arg};
use asc_sema::session::ConfigVar;

pub use asc_sema::features::{DIALECT_AS3, DIALECT_ES3, TARGET_AVM1, TARGET_AVM2};

/// `Main.earliest_dialect`
const EARLIEST_DIALECT: i32 = 7;
/// `Main.latest_dialect`
const LATEST_DIALECT: i32 = 11;

/// A source file (`.as`, or an `.abc` for `-import`), as a path the
/// [`SourceLoader`](crate::SourceLoader) understands.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Source {
    pub path: PathBuf,
}

impl Source {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Source { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// The options asc's drivers understand (the ones in scope, DESIGN.md §1).
/// `Options::default()` is asc with no flags.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// `-AS3`: the AS3 class-based object model.
    pub as3: bool,
    /// `-ES`: the ES3 prototype-based object model.
    pub es: bool,
    /// `-md`: emit metadata (MetaDataEvaluator).
    pub metadata: bool,
    /// Run `asc_abc::optimize` on the output: `Main`'s `-o`/`-O…` flag (not
    /// `-optimize`, see the module docs), `ScriptCompiler`'s `-optimize`.
    pub optimize: bool,
    /// `-d`: emit debug info.
    pub debug: bool,
    /// `-builtin`: compiling the builtins (playerglobal).
    pub builtin: bool,
    /// `-apiversioning`
    pub api_versioning: bool,
    /// `-version N` (ScriptCompiler)
    pub version: Option<u32>,
    /// `-strict`
    pub strict: bool,
    /// `-sanity`: system-independent message format.
    pub sanity: bool,
    /// `-config ns::name=value` (in order)
    pub config_vars: Vec<ConfigVar>,
    /// `-use <namespace>`
    pub use_namespaces: Vec<String>,
    /// `-avmtarget N`: the accepted value, `1` (AVM1) or `2` (AVM2).
    pub avm_target: Option<i32>,
    /// `-abcfuture` (`Features.FUTURE_ABC`; nothing in asc reads it)
    pub abc_future: bool,
    /// `-import <file.abc>` (in order)
    pub imports: Vec<Source>,
    /// `-in <file.as>` (in order)
    pub includes: Vec<Source>,
    /// `-outdir <dir>`
    pub out_dir: Option<PathBuf>,
    /// `-out <name>` (ScriptCompiler: the output base name)
    pub out: Option<String>,
    /// `-swf classname,width,height[,fps]`: also wrap the ABC in a SWF
    /// (`Main`; [`crate::swf`]), or write only the SWF (`ScriptCompiler`).
    /// The text as given; it is parsed when the SWF is made.
    pub swf: Option<String>,
    /// The dialect number when a flag set it explicitly (`Main`: `-AS3`,
    /// `-ES`, `-ES4` or `-<n>`). `None` = from [`Options::as3`]; see
    /// [`Options::effective_dialect`].
    pub dialect: Option<i32>,
    /// `-m` (ScriptCompiler): `es4_numerics` (decimal, which asc-rs does not
    /// support).
    pub decimal: bool,
    /// `-versioncheck` (ScriptCompiler): `ContextStatics.check_version` while
    /// MetaDataEvaluator and ConstantEvaluator run.
    pub check_version: bool,
    /// `-movieclip` (Main): `-in` files are named `frame<n>`.
    pub movieclip: bool,
    /// `-log` (Main): diagnostics go to `<file>.log` (the CLI does this).
    pub log: bool,
    /// Flags given whose effect asc-rs does not implement (module docs), as
    /// written on the command line.
    pub unsupported: Vec<String>,
    /// asc-rs only (`asc --dump-slots`, not an asc flag): stop after
    /// FlowAnalyzer and return the trait table in [`crate::Output::slots`]
    /// instead of an ABC (DESIGN.md §6.4).
    pub dump_slots: bool,
}

impl Options {
    /// `ContextStatics.dialect` for these options: the explicit
    /// [`Options::dialect`], else 10 with `-AS3` and 9 (the default) otherwise.
    pub fn effective_dialect(&self) -> i32 {
        self.dialect
            .unwrap_or(if self.as3 { DIALECT_AS3 } else { DIALECT_ES3 })
    }

    /// `Features.TARGET_AVM*` for `-avmtarget` (default AVM2, as both drivers).
    pub fn target_avm(&self) -> i32 {
        match self.avm_target {
            Some(1) => TARGET_AVM1,
            _ => TARGET_AVM2,
        }
    }
}

/// A command line asc would reject. `Display` is asc's message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArgError {
    pub message: String,
}

impl fmt::Display for ArgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ArgError {}

impl ArgError {
    /// The error of a parser that is not ported yet (reported, never
    /// silently wrong).
    pub fn unported(java: &str) -> Self {
        ArgError {
            message: format!("asc-rs: unported: {java}"),
        }
    }

    fn new(message: impl Into<String>) -> Self {
        ArgError {
            message: message.into(),
        }
    }

    /// Where Java would throw `ArrayIndexOutOfBoundsException` reading the
    /// value of `flag`.
    fn missing_value(flag: &str) -> Self {
        ArgError::new(format!("asc-rs: {flag} needs an argument"))
    }
}

/// One compilation `Main` starts: a file and the options in effect when the
/// command line reached it.
#[derive(Clone, Debug)]
pub struct MainJob {
    pub opts: Options,
    pub main: Source,
}

/// What `Main` does after its compilations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MainEnd {
    /// Exit normally.
    Done,
    /// Print [`main_usage`] and exit with status 1 (`-h`, a bad flag, or no
    /// arguments).
    Help,
    /// Print [`missing_filespec_message`] and exit with status 1.
    MissingFilespec,
}

/// `Main.main`'s plan for a command line: the compilations, in order, then
/// how it ends.
#[derive(Clone, Debug)]
pub struct MainInvocation {
    pub jobs: Vec<MainJob>,
    pub end: MainEnd,
}

/// The value of a flag at `args[*i + 1]` (Java's `args[++i]`).
fn next_arg<'a>(args: &'a [String], i: &mut usize, flag: &str) -> Result<&'a str, ArgError> {
    *i += 1;
    args.get(*i)
        .map(String::as_str)
        .ok_or_else(|| ArgError::missing_value(flag))
}

/// `Main.main`: parses the command line and, as Java does, starts a
/// compilation for each file argument with the options seen so far. A file
/// met after a flag that asks for help is not compiled (`handleFile` prints
/// the help and exits instead), and `-t` turns every later file into a no-op.
// java: Main.java:79 main(String[]) + :382 handleFile(String, String) (control flow)
pub fn parse_main_args(args: &[String]) -> Result<MainInvocation, ArgError> {
    let mut opts = Options::default();
    let mut jobs = Vec::new();
    let mut do_help = args.is_empty();
    let mut do_test = false;
    let mut filespec_found = false;
    // `Main.dialect` (default 9) and `Main.target` (default AVM2) are only
    // copied into `opts` when a flag changes them.
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        let mut chars = flag.chars();
        let Some(first) = chars.next() else {
            // `flag.charAt(0)` on "": StringIndexOutOfBoundsException.
            return Err(ArgError::new("asc-rs: empty argument"));
        };
        if first == '-' {
            let Some(second) = chars.next() else {
                do_help = true;
                i += 1;
                continue;
            };
            match second {
                '!' => opts.strict = true,
                'b' | 'f' | 'p' => opts.unsupported.push(flag.to_owned()),
                'i' => {
                    if flag == "-in" {
                        let v = next_arg(args, &mut i, flag)?;
                        opts.includes.push(Source::new(v));
                    } else if flag == "-import" {
                        let v = next_arg(args, &mut i, flag)?;
                        opts.imports.push(Source::new(v.trim()));
                    } else {
                        // show_instructions (IL listing)
                        opts.unsupported.push(flag.to_owned());
                    }
                }
                'm' => {
                    if flag == "-movieclip" {
                        opts.movieclip = true;
                    } else if flag == "-md" {
                        opts.metadata = true;
                    } else {
                        // show_instructions + show_machinecode
                        opts.unsupported.push(flag.to_owned());
                    }
                }
                'a' => {
                    if flag == "-abcfuture" {
                        opts.abc_future = true;
                    } else if flag == "-avmtarget" {
                        let v = next_arg(args, &mut i, flag)?;
                        match parse_java_int(v.trim()) {
                            Some(v @ (1 | 2)) => opts.avm_target = Some(v),
                            _ => do_help = true,
                        }
                    }
                }
                'c' => {
                    if flag == "-coach" {
                        opts.unsupported.push(flag.to_owned());
                    } else if flag == "-config" {
                        let v = next_arg(args, &mut i, flag)?;
                        match parse_config_var(v) {
                            Some(cv) => opts.config_vars.push(cv),
                            None => do_help = true,
                        }
                    }
                }
                'w' => {
                    if flag == "-warnings" {
                        opts.unsupported.push(flag.to_owned());
                    }
                }
                's' => {
                    if flag.len() == 7 {
                        if flag == "-strict" {
                            opts.strict = true;
                        } else if flag == "-sanity" {
                            opts.sanity = true;
                        }
                    } else if flag == "-swf" {
                        let v = next_arg(args, &mut i, flag)?;
                        // `-g` means make it a debuggable SWF.
                        if v.contains("-g") {
                            opts.debug = true;
                        }
                        opts.swf = Some(v.to_owned());
                    }
                }
                'e' => {
                    if flag == "-exe" {
                        let v = next_arg(args, &mut i, flag)?;
                        opts.unsupported.push(format!("{flag} {v}"));
                    }
                }
                'd' => {
                    if flag == "-doc" {
                        opts.unsupported.push(flag.to_owned());
                    } else {
                        opts.debug = true;
                    }
                }
                'l' => {
                    if flag == "-log" {
                        opts.log = true;
                    } else if flag == "-language" {
                        let v = next_arg(args, &mut i, flag)?;
                        // Only the English tables are ported.
                        if v != "EN" {
                            opts.unsupported.push(format!("{flag} {v}"));
                        }
                    } else {
                        // show_linenums (IL listing only)
                        opts.unsupported.push(flag.to_owned());
                    }
                }
                't' => do_test = true,
                'h' => do_help = true,
                'o' => {
                    if flag.eq_ignore_ascii_case("-O") {
                        opts.optimize = true;
                    } else if flag.get(..3).is_some_and(|p| p.eq_ignore_ascii_case("-O2")) {
                        // The adobe.abc GlobalOptimizer (`-O2[name[=value]]`).
                        opts.unsupported.push(flag.to_owned());
                    }
                }
                'A' => {
                    if flag.eq_ignore_ascii_case("-AS3") {
                        opts.dialect = Some(DIALECT_AS3);
                        opts.as3 = true;
                        opts.es = false;
                    }
                }
                'E' => {
                    if flag.eq_ignore_ascii_case("-ES") {
                        opts.dialect = Some(DIALECT_ES3);
                        opts.as3 = false;
                        opts.es = true;
                    } else if flag.eq_ignore_ascii_case("-ES4") {
                        opts.dialect = Some(11);
                        opts.as3 = false;
                        opts.es = false;
                    }
                }
                'u' => {
                    if flag == "-use" {
                        let v = next_arg(args, &mut i, flag)?;
                        opts.use_namespaces.push(v.trim().to_owned());
                    }
                }
                _ => {
                    // `dialect = -1 * Integer.parseInt(flag)`: the assignment
                    // happens even when the number is then rejected.
                    match parse_java_int(flag) {
                        Some(n) => {
                            let dialect = n.wrapping_neg();
                            if dialect != 0 {
                                opts.dialect = Some(dialect);
                                opts.as3 = dialect == DIALECT_AS3;
                                opts.es = dialect == DIALECT_ES3;
                                if !(EARLIEST_DIALECT..=LATEST_DIALECT).contains(&dialect) {
                                    do_help = true;
                                }
                            } else {
                                // QUIRK: `-0` sets dialect 0 without asking for help.
                                opts.dialect = Some(0);
                                opts.as3 = false;
                                opts.es = false;
                            }
                        }
                        None => do_help = true,
                    }
                }
            }
        } else {
            // A file: `handleFile(filename.trim(), ext)`.
            filespec_found = true;
            if do_help {
                return Ok(MainInvocation {
                    jobs,
                    end: MainEnd::Help,
                });
            }
            if !do_test {
                jobs.push(MainJob {
                    opts: opts.clone(),
                    main: Source::new(flag.trim()),
                });
            }
        }
        i += 1;
    }
    let end = if !(do_help || filespec_found) {
        MainEnd::MissingFilespec
    } else if do_help {
        MainEnd::Help
    } else {
        MainEnd::Done
    };
    Ok(MainInvocation { jobs, end })
}

/// `Integer.parseInt(s)` for the ASCII forms asc's arguments use: an
/// optional sign, then decimal digits, within `i32`.
fn parse_java_int(s: &str) -> Option<i32> {
    let digits = s.strip_prefix(['-', '+']).unwrap_or(s);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse::<i32>().ok()
}

/// `Main.parseConfigVar`: `ns::name=value` (the value may contain `=`).
// java: Main.java:565 parseConfigVar(String)
pub fn parse_config_var(s: &str) -> Option<ConfigVar> {
    let ns_end = s.find("::")?;
    let eq_pos = ns_end + s[ns_end..].find('=')?;
    Some(ConfigVar {
        ns: s[..ns_end].to_owned(),
        name: s[ns_end + 2..eq_pos].to_owned(),
        value: s[eq_pos + 1..].to_owned(),
    })
}

/// `Main.handleFile`'s help text (printed to stdout, then exit status 1).
// java: Main.java:386 handleFile(String, String) (do_help branch)
pub fn main_usage() -> String {
    let lines = [
        "ActionScript 3.0 for AVM+",
        "version 1.0 build 20220715",
        "Copyright 2017 The Apache Software Foundation",
        "All rights reserved\n",
        "Usage:",
        "  asc {-AS3|-ES|-d|-f|-h|-i|-import <filename>|-in <filename>|-m|-p}* filespec",
        "  -AS3 = use the AS3 class based object model for greater performance and better error reporting",
        "  -ES = use the ECMAScript edition 3 prototype based object model to allow dynamic overriding of prototype properties",
        "  -d = emit debug info into the bytecode",
        "  -f = print the flow graph to standard out",
        "  -h = print this message",
        "  -i = write intermediate code to the .il file",
        "  -import <filename> = make the packages in the",
        "       specified file available for import",
        "  -in <filename> = include the specified filename",
        "       (multiple -in arguments allowed)",
        "  -m = write the avm+ assembly code to the .il file",
        "  -p = write parse tree to the .p file",
        "  -md = emit metadata information into the bytecode",
        "  -warnings = warn on common actionscript mistakes",
        "  -strict = treat undeclared variable and method access as errors",
        "  -sanity = system-independent error/warning output -- appropriate for sanity testing",
        "  -log = redirect all error output to a logfile",
        "  -exe <avmplus path> = emit an EXE file (projector)",
        "  -swf classname,width,height[,fps] = emit a SWF file",
        "  -language = set the language for output strings {EN|FR|DE|IT|ES|JP|KR|CN|TW}",
        "  -optimize = produced an optimized abc file",
        "  -config ns::name=value = define a configuration value in the namespace ns",
        "  -use <namespace> = automatically use a namespace when compiling this code",
        "  -avmtarget <vm version number> = emit bytecode for a specific VM version, 1 is AVM1, 2 is AVM2, etc",
        "",
    ];
    let mut s = String::new();
    for l in lines {
        s.push_str(l);
        s.push('\n');
    }
    s
}

/// What `Main` prints (stderr, exit status 1) when no file was given.
// java: Main.java:369 main(String[]) (kError_MissingFilespec)
pub fn missing_filespec_message() -> String {
    ErrorCode::MissingFilespec.message().to_owned()
}

/// What `Main.handleFile` prints (stderr) for a file that does not exist; it
/// then skips that file. Only the first `%s` is replaced and the rest of the
/// template is dropped, as Java does (`Unable to open file: x.as`).
// java: Main.java:445 handleFile(String, String) (missing file)
pub fn unable_to_open_message(filename: &str) -> String {
    let mut s = String::new();
    replace_string_arg(
        &mut s,
        ErrorCode::UnableToOpenFile.message(),
        Some(0),
        filename,
    );
    s
}

impl Options {
    /// `java -jar asc.jar <args>` (`Main.main`): the options in effect for
    /// the last file argument (the usual command line has exactly one file,
    /// last). [`parse_main_args`] gives every compilation of a command line
    /// with several files. A command line that ends in `Main`'s help or
    /// "missing filespec" message is an error carrying that message.
    // java: Main.java:79 main(String[]) (argument parsing)
    pub fn from_main_args(args: &[String]) -> Result<Self, ArgError> {
        let inv = parse_main_args(args)?;
        match inv.end {
            MainEnd::Help => return Err(ArgError::new(main_usage())),
            MainEnd::MissingFilespec => return Err(ArgError::new(missing_filespec_message())),
            MainEnd::Done => {}
        }
        inv.jobs
            .into_iter()
            .last()
            .map(|j| j.opts)
            .ok_or_else(|| ArgError::new("asc-rs: no file to compile (-t)"))
    }

    /// `ScriptCompiler <args>` (`ScriptCompiler.init`, after
    /// `expandArguments`): the options and the files to compile, in command
    /// line order. `-import` files are in the list too (at their position,
    /// as Java keeps them) and also in [`Options::imports`], which is how
    /// [`compile_scripts`](crate::compile_scripts) tells them apart.
    // java: ScriptCompiler.java:130 init(String[]) + :334 expandArguments(String[])
    pub fn from_script_compiler_args(args: &[String]) -> Result<(Self, Vec<Source>), ArgError> {
        let args = expand_arguments(args)?;
        let mut opts = Options::default();
        let mut files = Vec::new();
        let mut i = 0;
        while i < args.len() {
            let a = args[i].as_str();
            match a {
                "-builtin" => opts.builtin = true,
                "-apiversioning" => opts.api_versioning = true,
                "-abcfuture" => opts.abc_future = true,
                "-optimize" => opts.optimize = true,
                "-strict" => opts.strict = true,
                "-d" => opts.debug = true,
                "-m" => opts.decimal = true,
                "-out" => opts.out = Some(next_arg(&args, &mut i, a)?.to_owned()),
                "-outdir" => opts.out_dir = Some(PathBuf::from(next_arg(&args, &mut i, a)?)),
                "-import" => {
                    let f = Source::new(next_arg(&args, &mut i, a)?);
                    opts.imports.push(f.clone());
                    files.push(f);
                }
                "-config" => {
                    let v = next_arg(&args, &mut i, a)?;
                    match parse_config_var(v) {
                        Some(cv) => opts.config_vars.push(cv),
                        // Java prints this and goes on.
                        None => eprintln!("ERROR: couldn't parse config var {v}"),
                    }
                }
                "-AS3" => opts.as3 = true,
                "-use" => {
                    let v = next_arg(&args, &mut i, a)?;
                    opts.use_namespaces.push(v.to_owned());
                }
                "-avmtarget" => {
                    let v = next_arg(&args, &mut i, a)?;
                    // Anything but 1 or 2 is ignored.
                    if let Some(v @ (1 | 2)) = parse_java_int(v.trim()) {
                        opts.avm_target = Some(v);
                    }
                }
                "-versioncheck" => opts.check_version = true,
                "-swf" => {
                    let v = next_arg(&args, &mut i, a)?;
                    opts.swf = Some(v.to_owned());
                }
                _ => files.push(Source::new(a)),
            }
            i += 1;
        }
        if opts.api_versioning && !opts.builtin {
            return Err(ArgError::new("API Versioning only available on builtins"));
        }
        Ok((opts, files))
    }
}

/// `ScriptCompiler.expandArguments`: every `@file` argument is replaced by
/// the whitespace-separated words of that file's lines that do not start
/// with `#`.
// java: ScriptCompiler.java:334 expandArguments(String[])
pub fn expand_arguments(args: &[String]) -> Result<Vec<String>, ArgError> {
    let mut out = Vec::with_capacity(args.len());
    for a in args {
        match a.strip_prefix('@') {
            Some(filename) => {
                let text = std::fs::read_to_string(filename)
                    .map_err(|e| ArgError::new(format!("{filename}: {e}")))?;
                let expanded: String = text
                    .lines()
                    .filter(|l| !l.starts_with('#'))
                    .map(|l| format!("{l} "))
                    .collect();
                out.extend(
                    expanded
                        .split(is_java_whitespace)
                        .filter(|w| !w.trim().is_empty())
                        .map(str::to_owned),
                );
            }
            None => out.push(a.clone()),
        }
    }
    Ok(out)
}

/// The regex class `\s` (`[ \t\n\x0B\f\r]`).
fn is_java_whitespace(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn the_test_framework_command_line() {
        let o = Options::from_main_args(&args(
            "-AS3 -md -import playerglobal_import.abc -optimize Test.as",
        ))
        .unwrap();
        assert!(o.as3 && o.metadata);
        assert_eq!(o.effective_dialect(), DIALECT_AS3);
        assert_eq!(o.target_avm(), TARGET_AVM2);
        // `-optimize` is a no-op in Main (HELLO_PATH.md §2.1).
        assert!(!o.optimize);
        assert!(o.unsupported.is_empty());
        assert_eq!(o.imports, [Source::new("playerglobal_import.abc")]);
    }

    #[test]
    fn main_flags_dispatch_on_the_second_character() {
        let o = Options::from_main_args(&args("-o -dfoo -in a.as -in b.as -strict x.as")).unwrap();
        assert!(o.optimize && o.debug && o.strict);
        assert_eq!(o.includes, [Source::new("a.as"), Source::new("b.as")]);
        // `-O` is not case 'o': parseInt fails, so help.
        let inv = parse_main_args(&args("-O x.as")).unwrap();
        assert_eq!((inv.jobs.len(), inv.end), (0, MainEnd::Help));
        // `-include` is an IL listing request.
        let o = Options::from_main_args(&args("-include x.as")).unwrap();
        assert_eq!(o.unsupported, ["-include"]);
        let o = Options::from_main_args(&args("-ES4 x.as")).unwrap();
        assert_eq!(o.effective_dialect(), 11);
        let o = Options::from_main_args(&args("-10 x.as")).unwrap();
        assert_eq!(o.effective_dialect(), DIALECT_AS3);
        assert_eq!(
            parse_main_args(&args("-12 x.as")).unwrap().end,
            MainEnd::Help
        );
    }

    #[test]
    fn main_compiles_files_as_it_meets_them() {
        let inv = parse_main_args(&args("a.as -AS3 b.as")).unwrap();
        assert_eq!(inv.end, MainEnd::Done);
        assert_eq!(inv.jobs.len(), 2);
        assert!(!inv.jobs[0].opts.as3 && inv.jobs[1].opts.as3);
        // Help before a file stops there; help after the last file still prints.
        let inv = parse_main_args(&args("a.as -h b.as")).unwrap();
        assert_eq!((inv.jobs.len(), inv.end), (1, MainEnd::Help));
        let inv = parse_main_args(&args("a.as -h")).unwrap();
        assert_eq!((inv.jobs.len(), inv.end), (1, MainEnd::Help));
        assert_eq!(parse_main_args(&[]).unwrap().end, MainEnd::Help);
        assert_eq!(
            parse_main_args(&args("-AS3")).unwrap().end,
            MainEnd::MissingFilespec
        );
        assert_eq!(
            Options::from_main_args(&args("-AS3")).unwrap_err().message,
            "An AS source file was not specified."
        );
        assert!(parse_main_args(&args("-in")).is_err());
    }

    #[test]
    fn config_vars_and_messages() {
        assert_eq!(
            parse_config_var("CONFIG::debug=a=b"),
            Some(ConfigVar {
                ns: "CONFIG".into(),
                name: "debug".into(),
                value: "a=b".into()
            })
        );
        assert_eq!(parse_config_var("CONFIG:debug=1"), None);
        assert_eq!(parse_config_var("CONFIG::debug"), None);
        assert_eq!(unable_to_open_message("x.as"), "Unable to open file: x.as");
        assert!(
            main_usage().starts_with("ActionScript 3.0 for AVM+\nversion 1.0 build 20220715\n")
        );
    }

    #[test]
    fn script_compiler_flags() {
        let (o, files) = Options::from_script_compiler_args(&args(
            "-optimize -builtin -apiversioning -out playerglobal_avm2 -import a.abc Toplevel.as globals.as",
        ))
        .unwrap();
        assert!(o.optimize && o.builtin && o.api_versioning);
        assert_eq!(o.out.as_deref(), Some("playerglobal_avm2"));
        assert_eq!(
            files,
            [
                Source::new("a.abc"),
                Source::new("Toplevel.as"),
                Source::new("globals.as")
            ]
        );
        assert_eq!(o.imports, [Source::new("a.abc")]);
        assert!(Options::from_script_compiler_args(&args("-apiversioning a.as")).is_err());
        // ScriptCompiler matches whole flags: `-md` is a file name there.
        let (_, files) = Options::from_script_compiler_args(&args("-md")).unwrap();
        assert_eq!(files, [Source::new("-md")]);
    }

    #[test]
    fn swf_options_are_kept_as_given() {
        // glacier's launcher/build.sh
        let o = Options::from_main_args(&args(
            "-AS3 -strict -import g.abc -in A.as -swf Launcher,950,600,30 Launcher.as",
        ))
        .unwrap();
        assert_eq!(o.swf.as_deref(), Some("Launcher,950,600,30"));
        assert!(!o.debug && o.unsupported.is_empty());
        // `-g` anywhere in the value also turns on debug info.
        let o = Options::from_main_args(&args("-swf A,1,1,-g x.as")).unwrap();
        assert!(o.debug);
        let (o, _) = Options::from_script_compiler_args(&args("-swf A,1,1,-g x.as")).unwrap();
        assert_eq!(o.swf.as_deref(), Some("A,1,1,-g"));
        // ScriptCompiler does not read `-g` there.
        assert!(!o.debug);
    }
}
