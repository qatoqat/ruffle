// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Source loading (Zone I): the file system for the CLI, a VFS or memory
//! for the Ruffle test framework and `build_playerglobal` (DESIGN.md §7).

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

/// Where a driver gets file contents from (sources, `include`s, `-import`
/// ABCs). Paths are as asc would compute them (relative to the including
/// file's directory, etc.).
pub trait SourceLoader {
    fn load(&self, path: &Path) -> io::Result<Vec<u8>>;

    /// Java `File.getCanonicalPath()`: the absolute path with `.`/`..` and
    /// links resolved. asc derives output directories and `ScriptCompiler`'s
    /// file identities from it. The default (for in-memory loaders) is the
    /// path itself.
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        Ok(path.to_path_buf())
    }
}

/// Reads from the file system.
#[derive(Copy, Clone, Debug, Default)]
pub struct FsLoader;

impl SourceLoader for FsLoader {
    fn load(&self, path: &Path) -> io::Result<Vec<u8>> {
        std::fs::read(path)
    }

    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        std::fs::canonicalize(path)
    }
}

/// An in-memory file set (tests, VFS adaptors).
#[derive(Clone, Debug, Default)]
pub struct MemLoader {
    pub files: HashMap<PathBuf, Vec<u8>>,
}

impl MemLoader {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, path: impl Into<PathBuf>, contents: impl Into<Vec<u8>>) {
        self.files.insert(path.into(), contents.into());
    }
}

impl SourceLoader for MemLoader {
    fn load(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.files
            .get(path)
            .cloned()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, path.display().to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mem_loader_finds_inserted_files_only() {
        let mut l = MemLoader::new();
        l.insert("a.as", "class A {}");
        assert_eq!(l.load(Path::new("a.as")).unwrap(), b"class A {}");
        assert_eq!(
            l.load(Path::new("b.as")).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
    }
}
