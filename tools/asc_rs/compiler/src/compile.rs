// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of Compiler.java, Main.java (handleFile) (pass order)
//!
//! Owner: WP K (signature: WP0d). One file plus `-in` includes and
//! `-import` ABCs: parse → ConfigurationEvaluator → FlowAnalyzer (twice,
//! `ProgramNode.state`) → MetaDataEvaluator (`-md`) → ConstantEvaluator →
//! CodeGenerator → `emit` → `optimize` (DESIGN.md §0.7). Every compile runs
//! on a thread with a 256 MiB stack (DESIGN.md §2.10).

use asc_sema::diag::Diagnostic;

use crate::{Failure, Options, Output, Source, SourceLoader};

/// Compile `main` as `java -jar asc.jar` does.
// java: Compiler.java:321 doCompile(InputStream, String, String, String, String, String, String, ObjectList, ObjectList, ObjectList, String, ObjectList, ObjectList, CompilerHandler, boolean, boolean, boolean, boolean, boolean, boolean, boolean, boolean, boolean, boolean, boolean, boolean, int, int, boolean, ObjectList, int) + Main.java:382 handleFile(String, String)
pub fn compile(opts: &Options, main: Source, loader: &dyn SourceLoader) -> Result<Output, Failure> {
    let _ = (opts, main, loader);
    Err(Diagnostic::unported(None, None, "Compiler.java:321 doCompile(…)").into())
}
