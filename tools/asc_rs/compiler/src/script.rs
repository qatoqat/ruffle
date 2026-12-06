// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ScriptCompiler.java (pass order and file order)
//!
//! Owner: WP K (signature: WP0d). Several files share one main emitter
//! (playerglobal: `Toplevel.as` + `globals.as`, `-builtin`). Between
//! FlowAnalyzer part 1 and 2 the inheritance is resolved and the files are
//! re-ordered by a topological sort seeded from a `HashSet<Pair>`
//! (`jvm::JavaHashSet` with `Pair.hashCode`, DESIGN.md §0.7, PORTING.md §1.2),
//! see [`crate::tsort`].

use asc_sema::diag::Diagnostic;

use crate::{Failure, Options, Output, Source, SourceLoader};

/// Compile `files` as `macromedia.asc.embedding.ScriptCompiler` does.
// java: ScriptCompiler.java:76 main(String[])
pub fn compile_scripts(
    opts: &Options,
    files: &[Source],
    loader: &dyn SourceLoader,
) -> Result<Output, Failure> {
    let _ = (opts, files, loader);
    Err(Diagnostic::unported(None, None, "ScriptCompiler.java:76 main(String[])").into())
}
