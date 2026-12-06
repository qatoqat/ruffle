// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! `asc_sema`: diagnostics, the semantic model (objects, slots, references,
//! builders), `Session`/`Cx`, and the analysis passes (DESIGN.md §2.4–§2.10, §3).
//! Owned by WP0c/WP0d/WP0e and the D/E/F/G/J work packages.

// Java-shaped signatures (Builder.ExplicitGet has ten parameters); NAMING.md
// R3 merges forwarding overloads into the longest one on purpose.
#![allow(clippy::too_many_arguments)]

pub use asc_abc::{idx, jvm};

/// Diagnostics (owned by WP0e). The module lives in `asc_syntax` so the scanner
/// and parser can use it; this is its canonical path for the passes.
pub use asc_syntax::diag;
/// `Features.java` lives in asc_syntax, where the parser reads it too.
pub use asc_syntax::features;
pub use asc_syntax::{ice, unported};

// WP0c: semantic model, builders, Session/Cx.
pub mod abc_import;
pub mod api_versions;
pub mod builder;
pub mod builtins;
pub mod cx;
pub mod dump_slots;
pub mod flow;
pub mod metadata;
pub mod names;
pub mod namespace;
pub mod numeric;
pub mod object;
pub mod reference;
pub mod runtime;
pub mod session;
pub mod slot;
pub mod tsort;
pub mod types;
pub mod unit;
pub mod value;
pub mod walkers;

// WP0d: pass skeletons (FlowAnalyzer, ConstantEvaluator, ConfigurationEvaluator,
// MetaDataEvaluator) and the shared `Emitter` base state.
pub mod passes;

pub use cx::Cx;
pub use session::{Sema, Session};
