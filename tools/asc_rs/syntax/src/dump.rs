// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! A deterministic S-expression dump of the AST, for parser tests and AST
//! snapshots (DESIGN.md §3 `dump.rs`, in the role of `NodePrinter.java`; the
//! format is ours). Zone I.
//!
//! One node per line, indented by depth: `Tag@pos` followed by the
//! node's scalar syntax fields (names, literal values, operators, selector
//! modes, flags), then its children ([`Ast::children`], which skips Java
//! `null`s). Shared nodes (the AST is a DAG after FlowAnalyzer) are printed
//! at every occurrence.

use std::fmt::Write;

use crate::ast::{
    Ast, Delimiter, Identifier, NodeFlags, NodeKind, QualifiedIdentifier, SelFlags, SelMode,
    Selector,
};
use crate::idx::{Atom, Interner, NodeId};

/// Dumps the tree under `root`.
pub fn dump(ast: &Ast, atoms: &Interner, root: NodeId) -> String {
    let mut out = String::new();
    dump_into(&mut out, ast, atoms, root, 0);
    out
}

/// Appends the dump of `id` at `depth` to `out`.
pub fn dump_into(out: &mut String, ast: &Ast, atoms: &Interner, id: NodeId, depth: usize) {
    for _ in 0..depth {
        out.push_str("  ");
    }
    let node = &ast[id];
    let _ = write!(out, "{}@{}", node.tag().java_class(), node.pos);
    details(out, ast, atoms, id);
    out.push('\n');
    for child in ast.children(id) {
        dump_into(out, ast, atoms, child, depth + 1);
    }
}

fn quoted(atoms: &Interner, a: Atom) -> String {
    format!("{:?}", atoms.wtf8(a).to_string_lossy())
}

fn details(out: &mut String, ast: &Ast, atoms: &Interner, id: NodeId) {
    let node = &ast[id];
    if node.flags.contains(NodeFlags::IS_ATTR) {
        out.push_str(" attr");
    }
    if node.flags.contains(NodeFlags::IS_ANY) {
        out.push_str(" any");
    }
    if let Some(ident) = ast.try_get::<Identifier>(id) {
        let _ = write!(out, " {}", quoted(atoms, ident.name));
    }
    if let Some(q) = ast.try_get::<QualifiedIdentifier>(id)
        && q.is_config_name
    {
        out.push_str(" config");
    }
    if let Some(sel) = ast.try_get::<Selector>(id) {
        if sel.mode != SelMode::Dot {
            let _ = write!(out, " mode={:?}", sel.mode);
        }
        if sel.flags.contains(SelFlags::ATTR) {
            out.push_str(" sel_attr");
        }
        if sel.is_package {
            out.push_str(" package");
        }
    }
    match &node.kind {
        NodeKind::LiteralString(s) => {
            let _ = write!(out, " {}", quoted(atoms, s.value));
            match s.delimiter {
                Delimiter::Other => {}
                Delimiter::DoubleQuote => out.push_str(" dq"),
                Delimiter::SingleQuote => out.push_str(" sq"),
            }
        }
        NodeKind::LiteralNumber(n) => {
            let _ = write!(out, " {}", atoms.str(n.value));
        }
        NodeKind::LiteralBoolean(b) => {
            let _ = write!(out, " {}", b.value);
        }
        NodeKind::LiteralRegExp(r) => {
            let _ = write!(out, " {}", quoted(atoms, r.value));
        }
        NodeKind::LiteralXml(x) if x.is_xmllist => out.push_str(" xmllist"),
        NodeKind::BinaryExpression(b) => {
            let _ = write!(out, " {:?}", b.op);
        }
        NodeKind::UnaryExpression(u) => {
            let _ = write!(out, " {:?}", u.op);
        }
        NodeKind::Increment(i) => {
            let _ = write!(
                out,
                " {:?}{}",
                i.op,
                if i.is_postfix { " postfix" } else { "" }
            );
        }
        NodeKind::DeleteExpression(d) => {
            let _ = write!(out, " {:?}", d.op);
        }
        NodeKind::SetExpression(s) if s.is_constinit => out.push_str(" constinit"),
        NodeKind::CallExpression(c) if c.is_new => out.push_str(" new"),
        NodeKind::Invoke(i) => {
            let _ = write!(out, " {}", quoted(atoms, i.name));
        }
        NodeKind::ArgumentList(a) if a.is_bracket_selector => out.push_str(" brackets"),
        NodeKind::TypeExpression(t) => {
            let _ = write!(
                out,
                " nullable={} explicit={}",
                t.is_nullable, t.nullable_annotation
            );
        }
        NodeKind::FunctionCommon(f) => {
            let _ = write!(out, " {}", quoted(atoms, f.internal_name));
        }
        NodeKind::Error(e) => {
            let _ = write!(out, " code={}", e.error_code);
        }
        NodeKind::Comment(c) => {
            let _ = write!(out, " {:?} {}", c.r#type, quoted(atoms, c.comment));
        }
        _ => {}
    }
}
