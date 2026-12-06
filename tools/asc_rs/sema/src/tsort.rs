// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of asc.util.graph (Algorithms, DependencyGraph, Graph, Vertex, Edge, Visitor)
//!
//! Owner: WP K (with F5). Empty until ported: the dependency graph and the
//! BFS topological sort that ScriptCompiler (file order) and FlowAnalyzer
//! (`sortClassDefinitions`, on both the main and the imported program) use.
//! It lives in asc_sema, not asc_compiler, because FlowAnalyzer needs it
//! (HELLO_PATH.md §6). `ScriptCompiler.Pair` (`hashCode = ((17 + i) * 17) +
//! where`, ScriptCompiler.java:1034), which seeds the graph through a
//! `JavaHashSet<Pair>`, stays with the driver in `asc_compiler::script`.
