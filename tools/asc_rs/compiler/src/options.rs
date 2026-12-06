// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Command-line options of `asc.jar` (`Main`) and of
//! `macromedia.asc.embedding.ScriptCompiler` (Zone I; owner of the parsing
//! bodies: WP K).

use std::fmt;
use std::path::{Path, PathBuf};

use asc_sema::session::ConfigVar;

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
    /// `-optimize`: run `asc_abc::optimize` on the output.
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
    /// `-avmtarget N`
    pub avm_target: Option<i32>,
    /// `-abcfuture`
    pub abc_future: bool,
    /// `-import <file.abc>` (in order)
    pub imports: Vec<Source>,
    /// `-in <file.as>` (in order)
    pub includes: Vec<Source>,
    /// `-outdir <dir>`
    pub out_dir: Option<PathBuf>,
    /// `-out <name>` (ScriptCompiler: the output base name)
    pub out: Option<String>,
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
}

impl Options {
    /// `java -jar asc.jar <args>` (`Main.main`): the options and, last, the
    /// file to compile (`Main` takes exactly one).
    // java: Main.java:79 main(String[]) (argument parsing)
    pub fn from_main_args(args: &[String]) -> Result<Self, ArgError> {
        let _ = args;
        Err(ArgError::unported(
            "Main.java:79 main(String[]) (argument parsing)",
        ))
    }

    /// `ScriptCompiler <args>` (`ScriptCompiler.init`, after
    /// `expandArguments`): the options and the files to compile, in order.
    // java: ScriptCompiler.java:130 init(String[]) + :334 expandArguments(String[])
    pub fn from_script_compiler_args(args: &[String]) -> Result<(Self, Vec<Source>), ArgError> {
        let _ = args;
        Err(ArgError::unported("ScriptCompiler.java:130 init(String[])"))
    }
}
