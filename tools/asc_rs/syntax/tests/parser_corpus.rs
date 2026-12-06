// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Checkpoint C1 acceptance (WP C1–C3): the whole corpus parses with zero
//! diagnostics, and AST snapshots are committed.
//!
//! - Playerglobal is parsed from its two roots, `Toplevel.as` and
//!   `globals.as`, with their `include`s resolved from the file system, as
//!   `ScriptCompiler` does; every other playerglobal `.as` file is also
//!   parsed on its own.
//! - Every `.as` file of every Asc test, and the glacier launcher when it
//!   is checked out, is parsed as a program.
//!
//! All files are parsed with `-AS3` (dialect 10) and `es4_vectors`, the
//! settings both drivers use. Snapshots are re-blessed with
//! `ASC_BLESS=1 cargo test -p asc_syntax --test parser_corpus`.

use std::num::NonZeroU32;
use std::path::{Path, PathBuf};

use asc_syntax::ast::factory::{FactoryEnv, FactoryHost};
use asc_syntax::ast::{Ast, Program, StatementList};
use asc_syntax::diag::{Diagnostic, ErrorCode};
use asc_syntax::dump::dump;
use asc_syntax::idx::{Atom, FileId, Idx, Interner, NodeId, ObjId, RefId, TypeInfoId};
use asc_syntax::input::InputBuffer;
use asc_syntax::parser::{IncludeHost, ParseOptions, Parser, java_canonical_path};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn collect_as(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            collect_as(&p, out);
        } else if p.extension().is_some_and(|e| e == "as") {
            out.push(p);
        }
    }
}

fn find_asc_test_dirs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            find_asc_test_dirs(&p, out);
        } else if p.file_name().is_some_and(|n| n == "test.toml")
            && std::fs::read_to_string(&p).is_ok_and(|t| t.contains("type = \"Asc\""))
        {
            out.push(dir.to_owned());
        }
    }
}

/// A `Context` stand-in over the file system.
#[derive(Default)]
struct Host {
    diags: Vec<Diagnostic>,
    errors: u32,
    as3_refs: usize,
    path: Option<String>,
    include_paths: Vec<String>,
    files: Vec<String>,
}

impl FactoryHost for Host {
    fn error(&mut self, pos: i32, code: ErrorCode) {
        self.errors += 1;
        self.diags.push(Diagnostic::coded(
            None,
            u32::try_from(pos).ok(),
            code,
            &[],
            code.message().to_owned(),
        ));
    }

    fn parser_error(&mut self, code: ErrorCode) {
        unreachable!("parser_error({code:?}) goes through the parser's host wrapper")
    }

    fn as3_reference(&mut self, _name: Atom) -> RefId {
        self.as3_refs += 1;
        RefId::from_index(self.as3_refs - 1)
    }

    fn report_diagnostic(&mut self, d: Diagnostic) {
        self.errors += 1;
        self.diags.push(d);
    }

    fn error_count(&self) -> u32 {
        self.errors
    }

    fn includes(&mut self) -> Option<&mut dyn IncludeHost> {
        Some(self)
    }
}

impl IncludeHost for Host {
    fn path(&self) -> Option<String> {
        self.path.clone()
    }

    fn set_path(&mut self, path: Option<String>) {
        self.path = path;
    }

    fn include_paths(&mut self) -> &mut Vec<String> {
        &mut self.include_paths
    }

    fn read_file(&mut self, path: &str) -> std::io::Result<Vec<u8>> {
        std::fs::read(path)
    }

    fn new_context(&mut self, origin: &str) -> FileId {
        self.files.push(origin.to_owned());
        FileId::from_index(self.files.len() - 1)
    }

    fn set_input(&mut self, _file: FileId, _input: InputBuffer) {}
}

fn env() -> FactoryEnv {
    let one = NonZeroU32::MIN;
    FactoryEnv {
        no_type: ObjId::from_raw(one),
        no_type_ti: TypeInfoId::from_raw(one),
        int_type: ObjId::from_raw(one),
        script_assist_parsing: false,
        es4_numerics: false,
    }
}

struct Parsed {
    ast: Ast,
    atoms: Interner,
    program: NodeId,
    host: Host,
}

/// Parses `path` as the driver would (`cx.setPath(parent)`, `-AS3`).
fn parse_file(path: &Path) -> Parsed {
    let canonical = java_canonical_path(&path.to_string_lossy());
    let bytes = std::fs::read(&canonical).expect("read corpus file");
    let mut host = Host {
        path: Path::new(&canonical)
            .parent()
            .map(|p| p.to_string_lossy().into_owned()),
        ..Host::default()
    };
    let main = host.new_context(&canonical);
    let mut ast = Ast::new();
    let mut atoms = Interner::new();
    ast.nf.set_context(main);
    let env = env();
    let program;
    {
        let mut p = Parser::new(
            &mut ast,
            &mut atoms,
            &env,
            &mut host,
            InputBuffer::from_bytes(&bytes, None, &*canonical),
            ParseOptions {
                dialect: 10,
                es4_vectors: true,
                ..ParseOptions::default()
            },
        );
        program = p.parse_program();
    }
    Parsed {
        ast,
        atoms,
        program,
        host,
    }
}

fn describe(d: &Diagnostic) -> String {
    match &d.loc {
        Some(loc) => format!("{}:{}:{}: {}", loc.origin, loc.line, loc.col, d.message),
        None => format!("{:?} pos {:?}: {}", d.file, d.pos, d.message),
    }
}

#[test]
fn corpus_parses_without_diagnostics() {
    let root = repo_root();
    let globals = root.join("core/src/avm2/globals");
    let mut failures = Vec::new();
    let mut parsed = 0;
    let mut included = std::collections::BTreeSet::new();

    // Playerglobal from its roots, with includes.
    for name in ["Toplevel.as", "globals.as"] {
        let p = parse_file(&globals.join(name));
        failures.extend(p.host.diags.iter().map(describe));
        included.extend(p.host.files.iter().cloned());
        parsed += p.host.files.len();
    }
    assert!(
        included.len() > 100,
        "playerglobal includes were followed ({} files)",
        included.len()
    );

    // Every other file on its own.
    let mut files = Vec::new();
    collect_as(&globals, &mut files);
    let mut dirs = Vec::new();
    find_asc_test_dirs(&root.join("tests/tests/swfs"), &mut dirs);
    assert!(dirs.len() > 150, "found the Asc tests ({})", dirs.len());
    for d in dirs {
        collect_as(&d, &mut files);
    }
    if let Some(home) = std::env::var_os("HOME") {
        let launcher = Path::new(&home).join("Code/rust/glacier/launcher");
        if let Ok(rd) = std::fs::read_dir(&launcher) {
            let mut l: Vec<PathBuf> = rd
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|e| e == "as"))
                .collect();
            l.sort();
            files.extend(l);
        }
    }
    for f in &files {
        let p = parse_file(f);
        failures.extend(p.host.diags.iter().map(describe));
        parsed += 1;
    }

    eprintln!(
        "parsed {parsed} files ({} through playerglobal includes)",
        included.len()
    );
    assert!(
        failures.is_empty(),
        "{} diagnostics while parsing {parsed} files:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

fn check_snapshot(name: &str, got: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/snapshots")
        .join(name);
    if std::env::var_os("ASC_BLESS").is_some() {
        std::fs::write(&path, got).expect("write snapshot");
        return;
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_else(|_| {
        panic!(
            "missing snapshot {}; bless with ASC_BLESS=1",
            path.display()
        )
    });
    assert!(
        expected == got,
        "AST snapshot {name} differs; re-bless with ASC_BLESS=1 after checking the change"
    );
}

/// Snapshot of a whole test program (dump of `parseProgram`).
fn snapshot_program(name: &str, rel: &str) {
    let p = parse_file(&repo_root().join(rel));
    assert!(p.host.diags.is_empty(), "{:#?}", p.host.diags);
    check_snapshot(name, &dump(&p.ast, &p.atoms, p.program));
}

#[test]
fn snapshot_hello() {
    snapshot_program(
        "hello.ast",
        "tests/tests/swfs/avm2/uncaught_error_basic/Test.as",
    );
}

#[test]
fn snapshot_class_and_interface_definitions() {
    // Interfaces, getters/setters, static and override members.
    snapshot_program(
        "es4_interfaces.ast",
        "tests/tests/swfs/avm2/es4_interfaces/Test.as",
    );
}

#[test]
fn snapshot_playerglobal_root() {
    // A playerglobal root: `include` splicing, packages, metadata,
    // `native` functions, `CONFIG::` blocks.
    let p = parse_file(&repo_root().join("core/src/avm2/globals/Toplevel.as"));
    assert!(p.host.diags.is_empty(), "{:#?}", p.host.diags);
    let mut out = String::new();
    for f in &p.host.files {
        let rel = f.rsplit_once("globals/").map_or(f.as_str(), |(_, r)| r);
        out.push_str(&format!("file {rel}\n"));
    }
    // The full dump is megabytes; the top-level item list shows the
    // include splicing and the synthetic directives.
    let stmts = p
        .ast
        .get::<Program>(p.program)
        .statements
        .expect("statements");
    for item in &p.ast.get::<StatementList>(stmts).items {
        let item = item.expect("non-null item");
        let n = &p.ast[item];
        out.push_str(&format!(
            "{}@{} {:?}\n",
            n.tag().java_class(),
            n.pos,
            n.file
        ));
    }
    check_snapshot("playerglobal_toplevel.ast", &out);
}

#[test]
fn snapshot_playerglobal_file() {
    // A whole playerglobal file: metadata, `native` and `CONFIG::` members.
    snapshot_program(
        "playerglobal_boolean.ast",
        "core/src/avm2/globals/Boolean.as",
    );
}
