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
//! on a thread with a 256 MiB stack (DESIGN.md §2.10): callers use
//! [`crate::run_on_compiler_stack`].
//!
//! ORDERING: mirrors Compiler.compile; do not reorder. The order in which
//! Contexts are created (the main file, then each `-import`, then each
//! `-in`) is the `FileId` order, and the passes run in Java's order with
//! Java's error-count gates.
//!
//! Not ported as functions: `Compiler.init()`/`fini()` (the `TypeValue` and
//! `ObjectValue` statics are created by `Session::new` and dropped with the
//! session), `status(cx)` (`cx.error_count()`), `CompilerPlug` (the
//! [`Options`] are the plug), `IncludeInfo` (a name and the bytes). Out of
//! scope (refused through `Options::unsupported`): parse-tree dumps, IL
//! listings, asdoc, the lint mode, `-exe`, `-O2`, native tables. `-swf`
//! (`Compiler.makeSwf`) is [`crate::swf`]; the CLI writes the file.

use std::path::{Path, PathBuf};

use asc_codegen::{AbcEmitter, CodeGenerator};
use asc_sema::Cx;
use asc_sema::builder;
use asc_sema::cx::NO_POS;
use asc_sema::diag::{Diagnostic, ErrorCode};
use asc_sema::dump_slots;
use asc_sema::flow::graph::FlowGraph;
use asc_sema::idx::{FileId, NodeId, ObjId};
use asc_sema::object;
use asc_sema::passes::config::ConfigurationEvaluator;
use asc_sema::passes::constant::ConstantEvaluator;
use asc_sema::passes::flow_analyzer::FlowAnalyzer;
use asc_sema::passes::metadata::MetaDataEvaluator;
use asc_sema::session::{self, Session};
use asc_syntax::ast::{Program, StatementList};

use crate::options::unable_to_open_message;
use crate::swf::{self, SwfFile};
use crate::{Emitted, Failure, Options, Output, Source, SourceLoader, finish, guarded, hooks};

/// Compile `main` as `java -jar asc.jar` does (`Main.handleFile` →
/// `Compiler.doCompile`). On success the [`Output`] holds the ABC and where
/// asc would write it; on failure the diagnostics in report order.
// java: Compiler.java:321 doCompile(InputStream, String, String, String, String, String, String, ObjectList, ObjectList, ObjectList, String, ObjectList, ObjectList, CompilerHandler, boolean, boolean, boolean, boolean, boolean, boolean, boolean, boolean, boolean, boolean, boolean, boolean, int, int, boolean, ObjectList, int) + Main.java:382 handleFile(String, String)
pub fn compile(opts: &Options, main: Source, loader: &dyn SourceLoader) -> Result<Output, Failure> {
    if let Some(flag) = opts.unsupported.first() {
        return Err(unsupported(flag).into());
    }
    let mut sess = new_session(opts);
    let emitted = guarded(&mut sess, |sess| do_compile(sess, opts, &main, loader));
    finish(sess, emitted, Vec::new())
}

/// Parses `main` without compiling it: the statics `Compiler.doCompile`
/// sets before parsing, then the Parser alone (with `include`s read
/// through `loader`), no `-import` and no passes. `Ok` holds the warnings,
/// `Err` every diagnostic. For tooling: the corpus runner's L0 and
/// parse-only checks; asc itself has no such mode.
// java: n/a — tooling entry (Compiler.doCompile's set-up + Parser.parseProgram)
pub fn parse_only(
    opts: &Options,
    main: &Source,
    loader: &dyn SourceLoader,
) -> Result<Output, Failure> {
    let mut sess = new_session(opts);
    let parsed = guarded(&mut sess, |sess| {
        let filename = path_string(&main.path);
        let Ok(source) = loader.load(&main.path) else {
            return Err(Diagnostic::internal(
                None,
                None,
                unable_to_open_message(&filename),
            ));
        };
        let canonical = loader
            .canonicalize(&main.path)
            .unwrap_or_else(|_| absolute(&main.path));
        {
            let statics = &mut sess.sema.statics;
            statics.use_static_semantics = opts.strict;
            statics.dialect = opts.effective_dialect();
            statics.set_abc_version(opts.target_avm());
        }
        for ns in &opts.use_namespaces {
            let a = sess.atoms.intern(ns);
            sess.sema.statics.use_namespaces.push(a);
        }
        let file = sess.add_file(main.path.clone());
        sess.files[file].config_vars = opts.config_vars.clone();
        let mut cx = sess.cx(file);
        match parent_of(&canonical) {
            Some(p) => cx.set_path(p),
            None => cx.sema.statics.pathspec = None,
        }
        hooks::parse_program(&mut cx, &source, &filename, false, false, loader)?;
        Ok(Emitted {
            abc: Vec::new(),
            out_path: None,
            slots: None,
            swf: None,
        })
    });
    finish(sess, parsed, Vec::new())
}

/// The refusal of a flag whose effect asc-rs does not implement.
// java: n/a — out-of-scope options (DESIGN.md §1 non-goals)
pub(crate) fn unsupported(flag: &str) -> Diagnostic {
    Diagnostic::unported(
        None,
        None,
        &format!("option `{flag}` (out of scope for asc-rs, DESIGN.md §1)"),
    )
}

/// `Compiler.init()` + `new ContextStatics()` and the message style.
// java: Compiler.java:54 init() + ContextStatics.java:32 ContextStatics()
pub(crate) fn new_session(opts: &Options) -> Session {
    let mut sess = Session::new(session::Options::default());
    // `ContextStatics.useSanityStyleErrors` (Main.java:503).
    sess.diags.style.sanity = opts.sanity;
    sess
}

/// `File.getName()` of `path`.
// java: n/a — java.io.File.getName()
pub(crate) fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// `File.getParent()` of `path` (`None` = Java `null`).
// java: n/a — java.io.File.getParent()
pub(crate) fn parent_of(path: &Path) -> Option<String> {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.to_string_lossy().into_owned())
}

/// `File.getPath()` of `path`.
// java: n/a — java.io.File.getPath()
pub(crate) fn path_string(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// `new File(f).getAbsoluteFile()`.
// java: n/a — java.io.File.getAbsoluteFile()
fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// `Main.handleFile` (from the existence check on) and
/// `Compiler.doCompile(InputStream, …)` up to the write of the ABC.
// java: Main.java:382 handleFile(String, String) + Compiler.java:321 doCompile(…)
fn do_compile(
    sess: &mut Session,
    opts: &Options,
    main: &Source,
    loader: &dyn SourceLoader,
) -> Result<Emitted, Diagnostic> {
    // ---- Main.handleFile ----
    let filename = path_string(&main.path);
    let ext = [".as", ".es", ".js"]
        .into_iter()
        .find(|e| filename.ends_with(e))
        .unwrap_or("");
    let Ok(source) = loader.load(&main.path) else {
        // Java prints this (no "[Compiler] Error") and compiles nothing.
        return Err(Diagnostic::internal(
            None,
            None,
            unable_to_open_message(&filename),
        ));
    };
    // `new File(f.getCanonicalPath()).getParent()`, else the absolute path's.
    let canonical = loader
        .canonicalize(&main.path)
        .unwrap_or_else(|_| absolute(&main.path));
    let pathspec = parent_of(&canonical);
    let name = file_name(&main.path);
    let scriptname = name[..name.len() - ext.len()].to_owned();

    // `-in`: every include must exist, else "File not found" and no compile.
    let mut includes = Vec::with_capacity(opts.includes.len());
    for (n, inc) in opts.includes.iter().enumerate() {
        let Ok(bytes) = loader.load(&inc.path) else {
            return Err(Diagnostic::internal(None, None, "File not found"));
        };
        let name = if opts.movieclip {
            format!("frame{n}")
        } else {
            path_string(&inc.path)
        };
        includes.push((name, bytes));
    }

    // ---- Compiler.doCompile ----
    {
        let statics = &mut sess.sema.statics;
        statics.use_static_semantics = opts.strict;
        statics.dialect = opts.effective_dialect();
        statics.set_abc_version(opts.target_avm());
    }
    // `statics.use_namespaces.addAll(use_namespaces)`, before parsing.
    for ns in &opts.use_namespaces {
        let a = sess.atoms.intern(ns);
        sess.sema.statics.use_namespaces.push(a);
    }

    let main_file = sess.add_file(main.path.clone());
    let mut emitter = {
        let mut cx = sess.cx(main_file);
        if let Some(p) = &pathspec {
            cx.set_path(p.clone());
        }
        cx.set_script_name(scriptname.clone());
        let sn = cx.atoms.intern(&scriptname);
        let em = AbcEmitter::new(&mut cx, sn, opts.debug, false);
        cx.set_emitter(em.unit);
        em
    };
    sess.files[main_file].config_vars = opts.config_vars.clone();

    // Build the global object.
    let global = {
        let bui = sess.sema.new_builder(builder::global::new());
        object::new_built(&mut sess.cx(main_file), bui, None)
    };

    let slots = compile_program(
        sess,
        opts,
        main_file,
        &mut emitter,
        global,
        &filename,
        &source,
        &includes,
        loader,
    )?;

    if sess.diags.error_count() != 0 || opts.dump_slots {
        return Ok(Emitted {
            abc: Vec::new(),
            out_path: None,
            slots,
            swf: None,
        });
    }
    let mut abc = emitter.emit();
    if abc.is_empty() {
        return Ok(Emitted {
            abc,
            out_path: None,
            slots: None,
            swf: None,
        });
    }
    if opts.optimize {
        abc = asc_abc::optimize::optimize(&abc)
            .map_err(|e| Diagnostic::ice(None, None, format!("Optimizer.optimize: {e:?}")))?;
    }
    // `new File(pathspec, name)`
    let out_file = |name: String| match &pathspec {
        Some(p) => Path::new(p).join(name),
        None => PathBuf::from(name),
    };
    // `if (swf_options.length() != 0) makeSwf(…)`, after the ABC is written.
    let swf = opts.swf.as_deref().filter(|o| !o.is_empty()).map(|o| {
        swf::make_swf(&abc, o, sess.sema.statics.abc_version).map(|bytes| SwfFile {
            path: out_file(format!("{scriptname}.swf")),
            bytes,
        })
    });
    Ok(Emitted {
        abc,
        out_path: Some(out_file(format!("{scriptname}.abc"))),
        slots: None,
        swf,
    })
}

/// `Compiler.compile`: imports, parse, includes, then the passes. With
/// `--dump-slots`, the trait table (the passes stop after FlowAnalyzer).
// Mirrors Java's long parameter list (Zone F).
#[allow(clippy::too_many_arguments)]
// java: Compiler.java:80 compile(Context, ObjectValue, InputStream, String, String, ObjectList, String, String, ObjectList, boolean, boolean, boolean, boolean, boolean, boolean, boolean, boolean, ObjectList)
fn compile_program(
    sess: &mut Session,
    opts: &Options,
    main_file: FileId,
    emitter: &mut AbcEmitter,
    global: ObjId,
    filename: &str,
    source: &[u8],
    includes: &[(String, Vec<u8>)],
    loader: &dyn SourceLoader,
) -> Result<Option<dump_slots::SlotTable>, Diagnostic> {
    // `-import`: each in its own Context.
    let mut imports = Vec::with_capacity(opts.imports.len());
    for import in &opts.imports {
        let filespec = path_string(&import.path);
        let cx2 = sess.add_file(import.path.clone());
        let second = match loader.load(&import.path) {
            Err(_) => {
                sess.cx(main_file)
                    .error(NO_POS, ErrorCode::UnableToOpenFile, &[&filespec]);
                None
            }
            Ok(bytes) if filespec.ends_with(".abc") => {
                let p = hooks::parse_abc(&mut sess.cx(cx2), &bytes, &filespec)?;
                if p.is_none() {
                    sess.cx(main_file)
                        .error(NO_POS, ErrorCode::InvalidAbcFile, &[&filespec]);
                }
                p
            }
            Ok(bytes) => {
                let mut cx = sess.cx(cx2);
                match parent_of(&absolute(&import.path)) {
                    Some(p) => cx.set_path(p),
                    None => cx.sema.statics.pathspec = None,
                }
                Some(hooks::parse_program(
                    &mut cx, &bytes, &filespec, false, false, loader,
                )?)
            }
        };
        imports.push(hooks::import_node(&mut sess.cx(cx2), &filespec, second)?);
        sess.ast.nf.pkg_defs.clear();
    }

    // Parse.
    let node = {
        let mut cx = sess.cx(main_file);
        match parent_of(&absolute(Path::new(filename))) {
            Some(p) => cx.set_path(p),
            None => cx.sema.statics.pathspec = None,
        }
        hooks::parse_program(&mut cx, source, filename, false, false, loader)?
    };
    let list = sess.ast.new_node_list();
    sess.ast.node_lists[list] = imports;
    sess.ast.get_mut::<Program>(node).imports = list;

    // Assemble the program from its parts: parse each `-in` file in its own
    // Context.
    let mut nodes: Vec<(FileId, NodeId)> = Vec::with_capacity(includes.len());
    for (name, bytes) in includes {
        let cx2 = sess.add_file(PathBuf::from(name));
        let node2 = hooks::parse_program(&mut sess.cx(cx2), bytes, name, false, false, loader)?;
        nodes.push((cx2, node2));
    }

    // The first scope is always the global scope.
    sess.cx(main_file).push_scope(global);

    if !includes.is_empty() {
        let stmts = sess
            .ast
            .get::<Program>(node)
            .statements
            .expect("asc: NPE: ProgramNode.statements");
        for (i, &(cx2, node2)) in nodes.iter().enumerate().rev() {
            let items = hooks::include_statements(&mut sess.cx(cx2), &includes[i].0, node2)?;
            sess.ast
                .get_mut::<StatementList>(stmts)
                .items
                .splice(0..0, items);
        }
    }

    let pkgdefs = sess.ast.get::<Program>(node).pkgdefs;
    sess.ast.node_lists[pkgdefs] = sess.ast.nf.pkg_defs.clone();

    let mut cx = sess.cx(main_file);
    let slots = run_passes(&mut cx, opts, emitter, node, filename);
    // Clean up.
    cx.pop_scope();
    Ok(slots)
}

/// The analysis and generation passes of `Compiler.compile`, each gated on
/// the session-wide error count. With `--dump-slots` they stop after
/// FlowAnalyzer and return the trait table (asc-rs only).
// java: Compiler.java:212 compile(…) (Analyze … Generate)
fn run_passes(
    cx: &mut Cx,
    opts: &Options,
    emitter: &mut AbcEmitter,
    node: NodeId,
    filename: &str,
) -> Option<dump_slots::SlotTable> {
    if cx.error_count() == 0 {
        let mut ce = ConfigurationEvaluator::new();
        ce.eval(cx, node);
    }
    if cx.error_count() == 0 {
        let name = cx.atoms.intern(filename);
        let fg = FlowGraph::new(cx, name);
        let mut flower = FlowAnalyzer::new(fg);
        // 1. ProgramNode.state == Inheritance
        flower.eval(cx, node);
        // 2. ProgramNode.state == Else
        flower.eval(cx, node);
    }
    if opts.dump_slots {
        return (cx.error_count() == 0).then(|| {
            let mut table = dump_slots::SlotTable::default();
            let global = cx.scope();
            dump_slots::add_program(
                cx,
                &mut table,
                node,
                global,
                &file_name(Path::new(filename)),
            );
            table
        });
    }
    if cx.error_count() == 0 && opts.metadata {
        // `new MetaDataEvaluator(emit_debug_info)`
        let mut printer = MetaDataEvaluator::new(opts.debug, opts.debug);
        printer.eval(cx, node);
    }
    if cx.error_count() == 0 {
        let mut analyzer = ConstantEvaluator::new(cx);
        analyzer.eval(cx, node);
    }
    // (emit_doc_info and lint_mode are refused up front.)
    if cx.error_count() == 0 {
        let mut generator = CodeGenerator::new(emitter);
        generator.eval(cx, node);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MemLoader, SwfError};

    #[test]
    fn a_missing_main_file_is_reported_as_main_does() {
        let f = compile(
            &Options::default(),
            Source::new("nope.as"),
            &MemLoader::new(),
        )
        .unwrap_err();
        assert_eq!(f.diagnostics.len(), 1);
        assert_eq!(f.diagnostics[0].message, "Unable to open file: nope.as");
    }

    #[test]
    fn a_missing_include_stops_before_compiling() {
        let mut l = MemLoader::new();
        l.insert("a.as", "trace(1)");
        let opts = Options {
            includes: vec![Source::new("b.as")],
            ..Options::default()
        };
        let f = compile(&opts, Source::new("a.as"), &l).unwrap_err();
        assert_eq!(f.diagnostics[0].message, "File not found");
    }

    #[test]
    fn out_of_scope_flags_are_refused() {
        let opts = Options {
            unsupported: vec!["-exe avmplus".into()],
            ..Options::default()
        };
        let f = compile(&opts, Source::new("a.as"), &MemLoader::new()).unwrap_err();
        assert!(f.diagnostics[0].is_port_failure());
        assert!(f.diagnostics[0].message.contains("-exe"));
    }

    #[test]
    fn swf_wraps_the_abc_next_to_it() {
        let mut l = MemLoader::new();
        l.insert("dir/Test.as", "package { }");
        let opts = Options {
            swf: Some("Test,100,50,24".into()),
            ..Options::default()
        };
        let out = compile(&opts, Source::new("dir/Test.as"), &l).unwrap();
        // The ABC is still written.
        assert_eq!(out.out_path.as_deref(), Some(Path::new("dir/Test.abc")));
        let file = out.swf.unwrap().unwrap();
        assert_eq!(file.path, Path::new("dir/Test.swf"));
        let spec = swf::SwfSpec::parse("Test,100,50,24").unwrap();
        assert_eq!(file.bytes, spec.encode(&out.abc, 10));
        assert_eq!(
            file.bytes_written(),
            format!("Test.swf, {} bytes written", file.bytes.len())
        );

        // AVM1 makes a version 9 SWF.
        let avm1 = Options {
            avm_target: Some(1),
            ..opts.clone()
        };
        let out = compile(&avm1, Source::new("dir/Test.as"), &l).unwrap();
        assert_eq!(out.swf.unwrap().unwrap().bytes[3], 9);

        // Bad options: no SWF, the compile still succeeds.
        let bad = Options {
            swf: Some("Test".into()),
            ..opts.clone()
        };
        let out = compile(&bad, Source::new("dir/Test.as"), &l).unwrap();
        assert_eq!(out.swf, Some(Err(SwfError::Invalid)));
        assert!(out.out_path.is_some());

        // `-swf ""` is no `-swf` for Main (`swf_options.length() == 0`).
        let empty = Options {
            swf: Some(String::new()),
            ..opts
        };
        assert_eq!(
            compile(&empty, Source::new("dir/Test.as"), &l).unwrap().swf,
            None
        );
    }

    #[test]
    fn an_empty_package_compiles_to_an_abc() {
        let mut l = MemLoader::new();
        l.insert("Test.as", "package { }");
        let out = compile(&Options::default(), Source::new("Test.as"), &l).unwrap();
        assert!(!out.abc.is_empty());
    }

    #[test]
    fn file_helpers_match_java_io_file() {
        assert_eq!(file_name(Path::new("a/b/Test.as")), "Test.as");
        assert_eq!(parent_of(Path::new("a/b/Test.as")).as_deref(), Some("a/b"));
        assert_eq!(parent_of(Path::new("Test.as")), None);
    }
}
