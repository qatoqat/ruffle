//! Compiles ActionScript 3 into ABC files with asc.
//!
//! RUFFLE PATCH (see `RUFFLE_PATCH.md`): asc is asc-rs, Ruffle's Rust port of
//! asc 1.0 (`tools/asc_rs`), which runs in-process instead of `asc.jar` on
//! Java. Its output is byte-identical to asc.jar's.
//!
//! The playerglobal that scripts are compiled against is not part of swfasm,
//! it is given to [`Compiler::with_asc`](crate::Compiler::with_asc) in an
//! [`AscConfig`]. The `asc-vendored` feature includes a copy, see
//! [`AscConfig::vendored`].
//!
//! Requires the `asc` feature.

#![cfg(feature = "asc")]

use crate::files::FileProvider;
use crate::source::{Asc, ScriptSource};
use anyhow::{Context, Result, anyhow, bail};
use asc_compiler::{MemLoader, Options, Source, compile as asc_compile, run_on_compiler_stack};
use std::borrow::Cow;
use std::path::{Component, Path, PathBuf};

/// The path of an inline script, which appears in errors of asc.
const INLINE_PATH: &str = "inline";

/// The path the playerglobal is given to asc at. Scripts have relative paths,
/// so they never collide with it.
const PLAYERGLOBAL_PATH: &str = "/playerglobal.abc";

/// The files that asc needs to compile scripts.
///
/// ```no_run
/// use swfasm::asc::{AscConfig, AscFile};
/// use swfasm::Compiler;
///
/// let config = AscConfig {
///     playerglobal: AscFile::Path("playerglobal.abc".into()),
/// };
/// let swf = Compiler::new().with_asc(config).compile_str(
///     r#"Swf(version: 10, tags: [DoAbc(Asc("trace(1);"))])"#,
/// )?;
/// # Ok::<(), anyhow::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct AscConfig {
    /// An ABC file with the definitions that scripts are compiled against,
    /// given to asc with `-import`.
    pub playerglobal: AscFile,
}

impl AscConfig {
    /// The copy of Ruffle's playerglobal included in swfasm.
    ///
    /// Requires the `asc-vendored` feature.
    #[cfg(feature = "asc-vendored")]
    pub fn vendored() -> Self {
        Self {
            playerglobal: AscFile::Bytes(Cow::Borrowed(include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/vendor/asc/playerglobal.abc"
            )))),
        }
    }
}

/// A file that asc needs, see [`AscConfig`].
#[derive(Debug, Clone, PartialEq)]
pub enum AscFile {
    /// The contents of the file.
    Bytes(Cow<'static, [u8]>),

    /// The path of the file on the file system.
    ///
    /// A relative path is relative to the working directory of the process.
    Path(PathBuf),
}

impl AscFile {
    /// Returns the contents of the file.
    fn read(&self) -> Result<Vec<u8>> {
        match self {
            AscFile::Bytes(bytes) => Ok(bytes.to_vec()),
            AscFile::Path(path) => Ok(std::fs::read(path)?),
        }
    }
}

/// Compiles a script, with the other scripts it lists, into an ABC file.
///
/// The files are read from `files` and given to asc in memory, with the
/// command line `-AS3 -md -import <playerglobal> [-optimize] [-d]
/// [-in <script>]... <main>` of asc.jar's `Main`.
pub(crate) fn compile(
    script: &Asc,
    config: &AscConfig,
    files: &dyn FileProvider,
) -> Result<Vec<u8>> {
    let mut loader = MemLoader::new();
    loader.insert(
        PLAYERGLOBAL_PATH,
        config
            .playerglobal
            .read()
            .context("failed to prepare the playerglobal")?,
    );
    // Returns the path of the file, relative to the scripts' root.
    let mut add = |path: &str, contents: Vec<u8>| -> Result<PathBuf> {
        let relative = relative_path(path)?;
        loader.insert(relative.clone(), contents);
        Ok(relative)
    };

    let main = match &script.source {
        ScriptSource::Inline(source) => add(INLINE_PATH, source.as_bytes().to_vec())?,
        ScriptSource::File(path) => {
            let contents = files
                .read(path)
                .with_context(|| format!("failed to read file \"{path}\""))?;
            add(path, contents)?
        }
    };

    let mut args: Vec<String> = ["-AS3", "-md", "-import", PLAYERGLOBAL_PATH]
        .map(String::from)
        .into();
    if script.optimize {
        args.push("-optimize".into());
    }
    if script.debug {
        args.push("-d".into());
    }
    for path in &script.scripts {
        // Paths are compared as they are given to asc, so that e.g. `a.as`
        // and `./a.as` are the same file.
        if relative_path(path)? == main {
            if let ScriptSource::Inline(_) = script.source {
                bail!("\"{path}\" is the path of the inline script");
            }
            // The main script is compiled once, even if it is listed too.
            continue;
        }
        let contents = files
            .read(path)
            .with_context(|| format!("failed to read file \"{path}\""))?;
        let relative = add(path, contents)?;
        args.push("-in".into());
        args.push(path_arg(&relative)?);
    }
    args.push(path_arg(&main)?);

    let opts = Options::from_main_args(&args).map_err(|e| anyhow!("asc: {e}"))?;
    match run_on_compiler_stack(|| asc_compile(&opts, Source::new(&main), &loader)) {
        Ok(Ok(output)) => Ok(output.abc),
        Ok(Err(failure)) => bail!("asc failed: {}", failure.to_string().trim()),
        Err(panic) => bail!(
            "asc failed: internal error: {}",
            asc_compiler::panic_message(&*panic)
        ),
    }
}

/// A path as a command-line argument of asc.
fn path_arg(path: &Path) -> Result<String> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| anyhow!("the path {path:?} is not valid UTF-8"))
}

/// Returns a path that stays inside the directory it is joined to, so that
/// files can be written to it.
fn relative_path(path: &str) -> Result<PathBuf> {
    let mut relative = PathBuf::new();
    for component in Path::new(path).components() {
        match component {
            Component::Normal(name) => relative.push(name),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                bail!("the path \"{path}\" must be relative and must not contain `..`")
            }
        }
    }
    if relative.as_os_str().is_empty() {
        bail!("the path \"{path}\" does not name a file");
    }
    Ok(relative)
}
