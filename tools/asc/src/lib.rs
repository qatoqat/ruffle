//! Runs asc, the ActionScript 3 compiler, with `asc.jar`'s command line.
//!
//! The compiler is asc-rs (`tools/asc_rs`), a Rust port of asc 1.0 whose output is byte-identical
//! to `asc.jar`'s. It runs in-process: no Java, no subprocess. [`AscConfig`] takes the arguments
//! `java -cp asc.jar <main class> <args>` would get, and [`run_asc`] writes the ABC file where
//! asc.jar would.

use anyhow::{Context, anyhow, bail};
use asc_compiler::render::{RenderStyle, render_all};
use asc_compiler::{
    Failure, MainEnd, Options, Output, SourceLoader, compile, compile_scripts, panic_message,
    parse_main_args, run_on_compiler_stack,
};
use std::io;
use std::path::{Path, PathBuf};

/// asc.jar's command-line compiler (`java -jar asc.jar`), the default.
const MAIN_CLASS: &str = "macromedia.asc.embedding.Main";
/// asc.jar's compiler for several scripts at once (used for playerglobal).
const SCRIPT_COMPILER_CLASS: &str = "macromedia.asc.embedding.ScriptCompiler";

pub struct AscConfig {
    args: Vec<String>,
    custom_main_class: Option<String>,
    working_directory: Option<PathBuf>,
}

impl AscConfig {
    pub fn new<I, A>(args: I) -> Self
    where
        I: IntoIterator<Item = A>,
        A: Into<String>,
    {
        Self {
            args: args.into_iter().map(|a| a.into()).collect(),
            custom_main_class: None,
            working_directory: None,
        }
    }

    /// The asc.jar class to run: `macromedia.asc.embedding.Main` (the default) or
    /// `macromedia.asc.embedding.ScriptCompiler`.
    pub fn custom_main_class<S: Into<String>>(&mut self, custom_main_class: S) -> &mut Self {
        self.custom_main_class = Some(custom_main_class.into());
        self
    }

    /// The directory relative paths (arguments, output) are resolved against, instead of the
    /// process's working directory.
    pub fn working_directory<P: Into<PathBuf>>(&mut self, working_directory: P) -> &mut Self {
        self.working_directory = Some(working_directory.into());
        self
    }
}

/// Compiles as `java -cp asc.jar <main class> <args>` would, writing the same `.abc` file.
///
/// Unlike asc.jar, which exits successfully after reporting compile errors, this fails with the
/// diagnostics. Warnings are printed to stderr, as asc.jar does.
pub fn run_asc(config: AscConfig) -> anyhow::Result<()> {
    let base = config.working_directory.unwrap_or_default();
    let loader = DirLoader(&base);
    let (outputs, style) = match config.custom_main_class.as_deref() {
        None | Some(MAIN_CLASS) => {
            let invocation = parse_main_args(&config.args).map_err(|e| anyhow!("asc: {e}"))?;
            match invocation.end {
                MainEnd::Done => {}
                MainEnd::Help => bail!("asc: invalid arguments {:?}", config.args),
                MainEnd::MissingFilespec => bail!("asc: no file to compile"),
            }
            let outputs = invocation
                .jobs
                .into_iter()
                .map(|job| compile_in_process(|| compile(&job.opts, job.main, &loader)))
                .collect::<anyhow::Result<Vec<_>>>()?;
            (outputs, RenderStyle::Main)
        }
        Some(SCRIPT_COMPILER_CLASS) => {
            let (opts, files) = Options::from_script_compiler_args(&config.args)
                .map_err(|e| anyhow!("asc: {e}"))?;
            let output = compile_in_process(|| compile_scripts(&opts, &files, &loader))?;
            (vec![output], RenderStyle::ScriptCompiler)
        }
        Some(other) => bail!("asc: unsupported main class {other}"),
    };
    for output in outputs {
        eprint!("{}", render_all(&output.warnings, style));
        if let Some(path) = &output.out_path {
            let path = base.join(path);
            std::fs::write(&path, &output.abc)
                .with_context(|| format!("asc: cannot write {}", path.display()))?;
        }
    }
    Ok(())
}

/// Runs a compile on a thread with the stack asc-rs needs, turning its failure into an error.
fn compile_in_process(
    f: impl FnOnce() -> Result<Output, Failure> + Send,
) -> anyhow::Result<Output> {
    match run_on_compiler_stack(f) {
        Ok(Ok(output)) => Ok(output),
        Ok(Err(failure)) => Err(anyhow!("Compiling failed:\n{failure}")),
        Err(panic) => Err(anyhow!("asc: internal error: {}", panic_message(&*panic))),
    }
}

/// The file system, with relative paths resolved against a directory.
struct DirLoader<'a>(&'a Path);

impl SourceLoader for DirLoader<'_> {
    fn load(&self, path: &Path) -> io::Result<Vec<u8>> {
        std::fs::read(self.0.join(path))
    }

    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        std::fs::canonicalize(self.0.join(path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiles_into_the_working_directory() {
        let dir = std::env::temp_dir().join(format!("asc-tool-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Test.as"), "package {}").unwrap();
        let mut config = AscConfig::new(["Test.as"]);
        config.working_directory(&dir);
        run_asc(config).unwrap();
        let abc = std::fs::read(dir.join("Test.abc")).unwrap();
        assert_eq!(&abc[..4], &[16, 0, 46, 0], "ABC version 46.16");

        std::fs::write(dir.join("Bad.as"), "package {").unwrap();
        let mut config = AscConfig::new(["Bad.as"]);
        config.working_directory(&dir);
        let error = run_asc(config).unwrap_err().to_string();
        assert!(error.contains("Bad.as"), "{error}");
        assert!(!dir.join("Bad.abc").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
