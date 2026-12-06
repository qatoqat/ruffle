//! Running the tests without Java.
//!
//! The AS3 compiler (asc.jar) needs Java; the other compilers (rascal for AS2, swfasm without
//! ActionScript tags) are native. Every test's compiled SWF is committed next to its sources, so
//! when Java is missing, a compiler that needs it can use the committed output instead, as long
//! as the sources it was built from are unchanged. That is checked against `source_sha256`, a
//! hash of the compiler's options and source files recorded in the test's `test.toml`:
//! - it matches: the committed SWF is used;
//! - it differs: the test fails, saying the sources changed and need asc;
//! - it is missing: the test fails, unless `RUFFLE_RECORD_PRECOMPILED=1` asks to record it
//!   (for tests whose committed SWF is known to match its sources, e.g. a clean checkout).
//!
//! Whenever a Java compile does run and succeeds, a recorded hash is refreshed, so it stays in
//! step with the sources.

use crate::compiler::SwfCompilerOptions;
use crate::util::read_bytes;
use anyhow::{Result, bail};
use sha2::{Digest, Sha256};
use vfs::VfsPath;

/// Whether `error` is a compiler failing only because Java isn't installed.
pub fn is_java_missing(error: &anyhow::Error) -> bool {
    let text = format!("{error:#}");
    text.contains("Java could not be found") || text.contains("failed to run Java")
}

/// The output file a compiler writes.
fn target(options: &SwfCompilerOptions) -> &str {
    match options {
        SwfCompilerOptions::Rascal(o) => &o.target,
        SwfCompilerOptions::Asc(o) => &o.target,
        SwfCompilerOptions::Swfasm(o) => &o.target,
    }
}

fn recorded(options: &SwfCompilerOptions) -> Option<&str> {
    match options {
        SwfCompilerOptions::Rascal(_) => None,
        SwfCompilerOptions::Asc(o) => o.source_sha256.as_deref(),
        SwfCompilerOptions::Swfasm(o) => o.source_sha256.as_deref(),
    }
}

/// SHA-256 (hex) of what the compiler's output depends on: its options (the hash field itself
/// excluded) and the contents of its source files. `None` for compilers that never need Java.
pub fn source_sha256(options: &SwfCompilerOptions, root: &VfsPath) -> Result<Option<String>> {
    let mut hash = Sha256::new();
    let mut add = |label: &str, bytes: &[u8]| {
        hash.update((label.len() as u64).to_le_bytes());
        hash.update(label.as_bytes());
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    };
    match options {
        SwfCompilerOptions::Rascal(_) => return Ok(None),
        SwfCompilerOptions::Asc(o) => {
            let key = format!(
                "asc class={:?} scripts={:?} swf_version={:?} stage=({},{}) use_network={:?} optimize={:?} debug={:?}",
                o.class,
                o.scripts,
                o.swf_version,
                o.stage_transform.x,
                o.stage_transform.y,
                o.use_network,
                o.optimize,
                o.debug
            );
            add("options", key.as_bytes());
            for script in &o.scripts {
                add(script, &read_bytes(&root.join(script)?)?);
            }
        }
        SwfCompilerOptions::Swfasm(o) => {
            add(
                "options",
                format!("swfasm source={:?}", o.source).as_bytes(),
            );
            let source_path = root.join(&o.source)?;
            let source = read_bytes(&source_path)?;
            add(&o.source, &source);
            // Files the source refers to (ActionScript, embedded media), resolved relative to
            // the source's directory, found by their path appearing in the source text.
            let text = String::from_utf8_lossy(&source);
            let base = source_path.parent();
            let prefix = format!("{}/", base.as_str());
            let mut files: Vec<(String, VfsPath)> = Vec::new();
            for path in base.walk_dir()? {
                let path = path?;
                if !path.is_file()? {
                    continue;
                }
                let rel = path
                    .as_str()
                    .strip_prefix(&prefix)
                    .unwrap_or(path.as_str())
                    .to_owned();
                if rel == o.source || rel == o.target || !text.contains(rel.as_str()) {
                    continue;
                }
                files.push((rel, path));
            }
            files.sort_by(|a, b| a.0.cmp(&b.0));
            for (rel, path) in files {
                add(&rel, &read_bytes(&path)?);
            }
        }
    }
    Ok(Some(hex(&hash.finalize())))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn recording() -> bool {
    std::env::var_os("RUFFLE_RECORD_PRECOMPILED").is_some_and(|v| !v.is_empty() && v != "0")
}

/// Java is missing: use the committed output if it was built from these exact sources.
pub fn use_precompiled(
    options: &SwfCompilerOptions,
    root: &VfsPath,
    java_error: anyhow::Error,
) -> Result<()> {
    let target_name = target(options);
    if !root.join(target_name)?.is_file()? {
        return Err(java_error.context(format!("no committed '{target_name}' to fall back on")));
    }
    let Some(actual) = source_sha256(options, root)? else {
        return Err(java_error);
    };
    match recorded(options) {
        Some(want) if want == actual => Ok(()),
        Some(want) => bail!(
            "The sources of '{target_name}' changed since it was built (source_sha256 {actual}, \
             recorded {want}). Rebuilding it needs asc.jar, which runs on Java: run the test once \
             with Java installed (that also records the new hash)."
        ),
        None if recording() => record(options, root, &actual),
        None => Err(java_error.context(format!(
            "'{target_name}' has no recorded source_sha256 to use it without Java (record with \
             RUFFLE_RECORD_PRECOMPILED=1 if the committed file matches its sources)"
        ))),
    }
}

/// After a successful Java compile: keep a recorded hash in step with the sources.
pub fn refresh(options: &SwfCompilerOptions, root: &VfsPath) -> Result<()> {
    let Some(want) = recorded(options) else {
        return Ok(());
    };
    match source_sha256(options, root)? {
        Some(actual) if actual != want => record(options, root, &actual),
        _ => Ok(()),
    }
}

/// Writes `source_sha256 = "…"` into the `[[compilers]]` entry of `test.toml` with this target.
fn record(options: &SwfCompilerOptions, root: &VfsPath, hash: &str) -> Result<()> {
    let toml_path = root.join("test.toml")?;
    let text = String::from_utf8(read_bytes(&toml_path)?)?;
    let target_name = target(options);
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let is_target = |l: &str| {
        let l = l.trim();
        l.strip_prefix("target")
            .map(str::trim_start)
            .and_then(|r| r.strip_prefix('='))
            .map(|r| r.trim().trim_matches(|c| c == '"' || c == '\'') == target_name)
            .unwrap_or(false)
    };
    // `[[compilers]]` entries: from their header line to the next table header.
    let headers: Vec<usize> = (0..lines.len())
        .filter(|&i| lines[i].trim_start().starts_with('['))
        .collect();
    let entries: Vec<(usize, usize)> = headers
        .iter()
        .enumerate()
        .filter(|&(_, &h)| lines[h].trim() == "[[compilers]]")
        .map(|(n, &h)| (h, headers.get(n + 1).copied().unwrap_or(lines.len())))
        .collect();
    // The entry naming this target, else (the default target) the only one naming none.
    let (start, end) = match entries
        .iter()
        .find(|&&(h, e)| (h + 1..e).any(|i| is_target(&lines[i])))
    {
        Some(&entry) => entry,
        None => {
            let untargeted: Vec<_> = entries
                .iter()
                .filter(|&&(h, e)| !(h + 1..e).any(|i| lines[i].trim_start().starts_with("target")))
                .collect();
            match untargeted.as_slice() {
                [entry] if target_name == "test.swf" => **entry,
                _ => bail!("test.toml: no single compiler entry for target \"{target_name}\""),
            }
        }
    };
    let line = format!("source_sha256 = \"{hash}\"");
    match (start + 1..end).find(|&i| lines[i].trim_start().starts_with("source_sha256")) {
        Some(i) => lines[i] = line,
        None => {
            // After the entry's last key (before trailing blank lines and comments).
            let last = (start..end)
                .rev()
                .find(|&i| {
                    let l = lines[i].trim();
                    !l.is_empty() && !l.starts_with('#')
                })
                .unwrap_or(start);
            lines.insert(last + 1, line);
        }
    }
    let mut out = lines.join("\n");
    if text.ends_with('\n') {
        out.push('\n');
    }
    toml_path.create_file()?.write_all(out.as_bytes())?;
    Ok(())
}

use std::io::Write as _;
