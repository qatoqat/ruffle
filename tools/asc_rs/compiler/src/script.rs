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
//!
//! ORDERING: mirrors ScriptCompiler.main; do not reorder. The Java static
//! lists `file`, `cx`, `emitter`, `node` and `fa` are kept as separate lists
//! because Java indexes them independently: `node` and `fa` only grow in
//! `parse` and `fa_part1`, so after an error (or a file found on the class
//! path) the same index can name different files in different lists, and
//! `sortInheritance` re-orders all of them by the sorted indices. An index
//! Java would read out of bounds is an ICE here.
//!
//! The three `HashSet<Pair>`s are `JavaHashSet`s: their iteration order
//! decides the `inheritSlots` call order and the file graph's vertex ids,
//! and the in-place remap after the sort keeps the stale hashes Java keeps
//! (QUIRK, PORTING.md §1.2 item 5).

use std::path::{Path, PathBuf};

use asc_codegen::{AbcEmitter, CodeGenerator};
use asc_sema::builder;
use asc_sema::diag::Diagnostic;
use asc_sema::dump_slots;
use asc_sema::flow::graph::FlowGraph;
use asc_sema::idx::{FileId, NodeId, ObjId, RefId};
use asc_sema::jvm::{JavaHash, JavaHashSet};
use asc_sema::names::NameKind;
use asc_sema::namespace::NsId;
use asc_sema::object;
use asc_sema::passes::config::ConfigurationEvaluator;
use asc_sema::passes::constant::ConstantEvaluator;
use asc_sema::passes::flow_analyzer::FlowAnalyzer;
use asc_sema::passes::metadata::MetaDataEvaluator;
use asc_sema::reference::{self, RefFlags};
use asc_sema::session::Session;
use asc_sema::tsort::{DependencyGraph, topological_sort};
use asc_syntax::ast::{ClassDefinition, NodeTag, Program, ProgramState, RefSetId, StatementList};

use crate::compile::{file_name, new_session, parent_of, path_string, unsupported};
use crate::swf::{self, SwfError, SwfFile};
use crate::{Emitted, Failure, Options, Output, Source, SourceLoader, finish, guarded, hooks};

/// Compile `files` as `macromedia.asc.embedding.ScriptCompiler` does.
///
/// `files` are in command-line order; those that are also in
/// [`Options::imports`] are `-import`ed (each gets its own emitter and is
/// not code-generated). Imports missing from `files` are compiled first, as
/// if their `-import` flags came first.
// java: ScriptCompiler.java:76 main(String[])
pub fn compile_scripts(
    opts: &Options,
    files: &[Source],
    loader: &dyn SourceLoader,
) -> Result<Output, Failure> {
    if let Some(flag) = opts.unsupported.first() {
        return Err(unsupported(flag).into());
    }
    let mut specs: Vec<(Source, bool)> = opts
        .imports
        .iter()
        .filter(|i| !files.contains(i))
        .map(|i| (i.clone(), true))
        .collect();
    specs.extend(files.iter().map(|f| (f.clone(), opts.imports.contains(f))));

    let started = std::time::Instant::now();
    let mut sess = new_session(opts);
    let mut log = Vec::new();
    let mut file_count = 0;
    let emitted = guarded(&mut sess, |sess| {
        let mut sc = ScriptCompiler {
            sess,
            opts,
            loader,
            file: Vec::new(),
            cx: Vec::new(),
            emitter: Vec::new(),
            emitters: Vec::new(),
            node: Vec::new(),
            fa: Vec::new(),
            inheritance: JavaHashSet::new(),
            r#type: JavaHashSet::new(),
            expr: JavaHashSet::new(),
            main_emitter: None,
            main_file: None,
            log: &mut log,
        };
        let r = sc.main(&specs);
        file_count = sc.file.len();
        r
    });
    // A NumberFormatException from `-swf` escapes `main` before this line.
    let escaped = matches!(
        emitted,
        Some(Some(Emitted {
            swf: Some(Err(SwfError::NotANumber(_))),
            ..
        }))
    );
    if !escaped {
        log.push(format!(
            "Files: {file_count} Time: {}ms",
            started.elapsed().as_millis()
        ));
    }
    // No files, or nothing generated without an error: Java writes nothing.
    let emitted = match emitted {
        Some(Some(e)) => Some(e),
        _ if !sess.diags.has_errors() => Some(Emitted {
            abc: Vec::new(),
            out_path: None,
            slots: None,
            swf: None,
        }),
        _ => None,
    };
    finish(sess, emitted, log)
}

/// `ScriptCompiler.Pair`: file `i` needs the definitions of file `where`.
/// `processed` is not part of the identity.
#[derive(Clone, Copy, Debug)]
struct Pair {
    i: i32,
    r#where: i32,
    processed: bool,
}

impl Pair {
    // java: ScriptCompiler.java:1010 Pair.<init>(int, int)
    fn new(i: usize, r#where: usize) -> Self {
        Pair {
            i: i as i32,
            r#where: r#where as i32,
            processed: false,
        }
    }
}

impl PartialEq for Pair {
    // java: ScriptCompiler.java:1020 Pair.equals(Object)
    fn eq(&self, o: &Self) -> bool {
        self.i == o.i && self.r#where == o.r#where
    }
}

impl Eq for Pair {}

impl JavaHash for Pair {
    // java: ScriptCompiler.java:1032 Pair.hashCode()
    fn java_hash(&self) -> i32 {
        // `result = 1; result = 17 * result + i; result = 17 * result + where`
        17i32
            .wrapping_add(self.i)
            .wrapping_mul(17)
            .wrapping_add(self.r#where)
    }
}

/// The `ScriptCompiler` statics (one compilation).
struct ScriptCompiler<'a> {
    sess: &'a mut Session,
    opts: &'a Options,
    loader: &'a dyn SourceLoader,
    /// `file`: canonical paths and their contents.
    file: Vec<(PathBuf, Vec<u8>)>,
    /// `cx`
    cx: Vec<FileId>,
    /// `emitter`: an index into `emitters` (the main one is shared).
    emitter: Vec<usize>,
    /// The `ActionBlockEmitter` objects.
    emitters: Vec<AbcEmitter>,
    /// `node`
    node: Vec<Option<NodeId>>,
    /// `fa`
    fa: Vec<FlowAnalyzer>,
    /// `inheritance`
    inheritance: JavaHashSet<Pair>,
    /// `type`
    r#type: JavaHashSet<Pair>,
    /// `expr`
    expr: JavaHashSet<Pair>,
    /// `mainEmitter`
    main_emitter: Option<usize>,
    /// `mainFile`, `mainContext`
    main_file: Option<(PathBuf, FileId)>,
    /// Lines Java prints besides diagnostics.
    log: &'a mut Vec<String>,
}

/// Java would index a list out of bounds (or dereference `null`) here.
// java: n/a — IndexOutOfBoundsException / NullPointerException as an ICE
fn oob(what: &str, i: usize) -> Diagnostic {
    Diagnostic::ice(
        None,
        None,
        format!("ScriptCompiler: {what}.get({i}) out of bounds"),
    )
}

impl ScriptCompiler<'_> {
    // java: ScriptCompiler.java:76 main(String[])
    fn main(&mut self, specs: &[(Source, bool)]) -> Result<Option<Emitted>, Diagnostic> {
        self.init(specs);
        let mut emitted = None;
        let (mut start, mut end) = (0, self.file.len());
        while start < end {
            self.parse(start, end)?;
            self.fa_part1(start, end)?;
            self.resolve_inheritance(start, end)?;

            start = end;
            end = self.file.len();
            if start < end {
                continue;
            }

            self.sort_inheritance()?;
            self.fa_part2()?;
            self.resolve_type()?;

            start = end;
            end = self.file.len();
            if start < end {
                continue;
            }

            self.import_type()?;
            // In theory, this should be in a second compile loop in order to
            // reduce memory usage.
            self.resolve_expression()?;
            self.import_expr()?;

            if self.opts.dump_slots {
                // asc-rs only: the trait table instead of md/ce/cg.
                emitted = self.dump_slots()?;
                start = end;
                end = self.file.len();
                continue;
            }

            // Check version only used by MetadataEval & ConstantEval
            self.sess.sema.statics.check_version = self.opts.check_version;
            self.md()?;
            self.ce()?;
            self.sess.sema.statics.check_version = false;
            if let Some(e) = self.cg()? {
                emitted = Some(e);
            }

            start = end;
            end = self.file.len();
        }
        Ok(emitted)
    }

    // java: ScriptCompiler.java:130 init(String[])
    fn init(&mut self, specs: &[(Source, bool)]) {
        let opts = self.opts;
        {
            let s = &mut self.sess.sema.statics;
            s.set_abc_version(opts.target_avm());
            s.use_static_semantics = opts.strict;
            // `-AS3` sets DIALECT_AS3; otherwise the default (9) stays.
            s.dialect = opts.effective_dialect();
            // to make decimal things work
            s.es4_numerics = opts.decimal;
        }
        for ns in &opts.use_namespaces {
            let a = self.sess.atoms.intern(ns);
            self.sess.sema.statics.use_namespaces.push(a);
        }
        for (spec, import_flag) in specs {
            let Ok(contents) = self.loader.load(&spec.path) else {
                self.log.push(format!(
                    "Warning, unable to open file {}",
                    path_string(&spec.path)
                ));
                continue;
            };
            let f = self
                .loader
                .canonicalize(&spec.path)
                .unwrap_or_else(|_| spec.path.clone());
            let cx_file = self.sess.add_file(f.clone());
            self.sess.files[cx_file]
                .config_vars
                .extend(opts.config_vars.iter().cloned());
            if !import_flag {
                // last non-imported file will be "main file"
                self.main_file = Some((f.clone(), cx_file));
            }
            let e = if *import_flag {
                self.new_emitter(cx_file, &f)
            } else {
                match self.main_emitter {
                    Some(m) => m,
                    None => {
                        let m = self.new_emitter(cx_file, &f);
                        self.main_emitter = Some(m);
                        m
                    }
                }
            };
            self.file.push((f, contents));
            self.cx.push(cx_file);
            self.emitter.push(e);
        }
    }

    /// `new ActionBlockEmitter(cx, f.getPath(), …, debugFlag)`.
    // java: ScriptCompiler.java:304 init(String[]) (new ActionBlockEmitter)
    fn new_emitter(&mut self, file: FileId, path: &Path) -> usize {
        let mut cx = self.sess.cx(file);
        let name = cx.atoms.intern(&path_string(path));
        let em = AbcEmitter::new(&mut cx, name, self.opts.debug, false);
        self.emitters.push(em);
        self.emitters.len() - 1
    }

    /// The `ProgramNode` of file `i`.
    // java: n/a — node.get(i) (ICE where Java throws)
    fn node_at(&self, i: usize) -> Result<NodeId, Diagnostic> {
        self.node
            .get(i)
            .copied()
            .ok_or_else(|| oob("node", i))?
            .ok_or_else(|| Diagnostic::ice(None, None, "ScriptCompiler: null ProgramNode"))
    }

    /// `node.get(i).frame`.
    // java: n/a — node.get(i).frame
    fn frame_at(&self, i: usize) -> Result<ObjId, Diagnostic> {
        let n = self.node_at(i)?;
        self.sess
            .ast
            .get::<Program>(n)
            .frame
            .ok_or_else(|| Diagnostic::ice(None, None, "ScriptCompiler: null ProgramNode.frame"))
    }

    // java: ScriptCompiler.java:375 parse(int, int)
    fn parse(&mut self, start: usize, end: usize) -> Result<(), Diagnostic> {
        for i in start..end {
            let file = self.cx[i];
            let unit = self.emitters[self.emitter[i]].unit;
            let (path, contents) = &self.file[i];
            let name = file_name(path);
            let path_str = path_string(path);
            let mut cx = self.sess.cx(file);
            cx.set_emitter(unit);
            cx.set_script_name(name.clone());
            match parent_of(path) {
                Some(p) => cx.set_path(p),
                None => cx.sema.statics.pathspec = None,
            }
            let program = if name.ends_with(".as") {
                Some(hooks::parse_program(
                    &mut cx,
                    contents,
                    &path_str,
                    false,
                    false,
                    self.loader,
                )?)
            } else {
                hooks::parse_abc(&mut cx, contents, &path_str)?
            };
            self.node.push(program);

            cx.ast.nf.pkg_defs.clear();
            cx.ast.nf.compound_names.clear();

            let program = program.ok_or_else(|| {
                Diagnostic::ice(Some(file), None, "ScriptCompiler: AbcParser returned null")
            })?;
            let mut ce = ConfigurationEvaluator::new();
            ce.eval(&mut cx, program);
        }
        Ok(())
    }

    // java: ScriptCompiler.java:403 fa_part1(int, int)
    fn fa_part1(&mut self, start: usize, end: usize) -> Result<(), Diagnostic> {
        for i in start..end {
            let file = self.cx[i];
            let n = self.node_at(i)?;
            if self.sess.diags.error_count() == 0
                && self.sess.ast.get::<Program>(n).state == ProgramState::Inheritance
            {
                let path = path_string(&self.file[i].0);
                let mut cx = self.sess.cx(file);
                let bui = cx.sema.new_builder(builder::global::new());
                let global = object::new_built(&mut cx, bui, None);
                cx.push_scope(global);
                let name = cx.atoms.intern(&path);
                let fg = FlowGraph::new(&mut cx, name);
                self.fa.push(FlowAnalyzer::new(fg));
                let fa = self.fa.get_mut(i).ok_or_else(|| oob("fa", i))?;
                fa.eval(&mut cx, n);
                cx.pop_scope();
            }
        }
        Ok(())
    }

    /// The namespaces of a reference (`getImmutableNamespaces()`).
    // java: n/a — ref.getImmutableNamespaces()
    fn ref_namespaces(&self, r: RefId) -> Vec<NsId> {
        let set = self.sess.sema.refs[r].namespaces;
        self.sess.sema.ns_sets.get(set).to_vec()
    }

    /// The "… not resolved" line Java prints for a reference of file `i`.
    // java: ScriptCompiler.java:448 resolveInheritance(int, int) (System.err.println)
    fn not_resolved(&mut self, i: usize, r: RefId) {
        // Java passes the position as is (`-1` included).
        let pos = self.sess.sema.refs[r].src_position as u32;
        let multiname = reference::to_multi_name(&self.sess.sema, &self.sess.atoms, r);
        let line = self.sess.cx(self.cx[i]).get_input_line(pos);
        let file = path_string(&self.file[i].0);
        self.log.push(format!(
            "{multiname} on line {line} of file {file} not resolved"
        ));
    }

    /// One `*_unresolved` loop of `resolveInheritance`/`resolveType`: every
    /// reference of file `i` is looked up by its qualified names with
    /// `find`; a hit in another file adds a pair to `set` (`set_is_type`
    /// picks `type` over `inheritance`), a miss is printed. Then the set of
    /// references is cleared.
    // java: ScriptCompiler.java:424 resolveInheritance(int, int) (fa_unresolved loop) + :625, :662, :699 resolveType()
    fn resolve_refs(
        &mut self,
        i: usize,
        refs: RefSetId,
        skip_attributes: bool,
        find_definitions: bool,
        into_type: bool,
    ) -> Result<(), Diagnostic> {
        let list: Vec<RefId> = self.sess.ast.ref_sets[refs].iter().copied().collect();
        for r in list {
            if skip_attributes && self.sess.sema.refs[r].flags.contains(RefFlags::IS_ATTRID) {
                continue;
            }
            let name = self.sess.sema.refs[r].name;
            let mut found = false;
            for ns in self.ref_namespaces(r) {
                let w = if find_definitions {
                    self.find_definition(ns, name)
                } else {
                    self.find_class(ns, name)
                }?;
                if let Some(w) = w {
                    if i != w {
                        let p = Pair::new(i, w);
                        let set = if into_type {
                            &mut self.r#type
                        } else {
                            &mut self.inheritance
                        };
                        if !set.contains(&p) {
                            set.insert(p);
                        }
                    }
                    found = true;
                    break;
                }
            }
            if !found {
                self.not_resolved(i, r);
            }
        }
        self.sess.ast.ref_sets[refs].clear();
        Ok(())
    }

    // java: ScriptCompiler.java:418 resolveInheritance(int, int)
    fn resolve_inheritance(&mut self, start: usize, end: usize) -> Result<(), Diagnostic> {
        let mut prev_imports: Vec<usize> = Vec::new();
        for i in start..end {
            let cur_node = self.node_at(i)?;
            let fa_unresolved = self.sess.ast.get::<Program>(cur_node).fa_unresolved;
            self.resolve_refs(i, fa_unresolved, false, false, false)?;

            let first = self
                .sess
                .ast
                .get::<Program>(cur_node)
                .statements
                .and_then(|s| self.sess.ast.get::<StatementList>(s).items.first().copied())
                .flatten();
            if first.is_some_and(|f| self.sess.ast.tag(f) == NodeTag::BinaryProgram) {
                // It's an import - all the previous imports should be visible
                // to this one: imports don't go through the rt/ce unresolved
                // logic in FA, so "inherit" all the previous import nodes.
                for &r in &prev_imports {
                    let p = Pair::new(i, r);
                    if !self.inheritance.contains(&p) {
                        self.inheritance.insert(p);
                    }
                }
                prev_imports.push(i);
            }
        }
        Ok(())
    }

    /// `fa.get(p.i).inheritSlots(node.get(p.where).frame, node.get(p.i).frame,
    /// node.get(p.i).frame.builder, cx.get(p.i))`.
    // java: ScriptCompiler.java:482 sortInheritance() (inheritSlots call)
    fn inherit_slots(&mut self, p: Pair) -> Result<(), Diagnostic> {
        let (pi, pw) = (p.i as usize, p.r#where as usize);
        let from = self.frame_at(pw)?;
        let to = self.frame_at(pi)?;
        let builder = self.sess.sema.objects[to].builder.ok_or_else(|| {
            Diagnostic::ice(None, None, "ScriptCompiler: frame without a builder")
        })?;
        let file = *self.cx.get(pi).ok_or_else(|| oob("cx", pi))?;
        let fa = self.fa.get_mut(pi).ok_or_else(|| oob("fa", pi))?;
        hooks::inherit_slots(fa, &mut self.sess.cx(file), from, to, builder)
    }

    /// The pairs of `set` not processed yet, in iteration order; marks them
    /// processed (Java sets `p.processed` right after each pair's work, and
    /// that work never touches the set).
    // java: n/a — the `!p.processed` iteration of sortInheritance/importType/importExpr
    fn take_unprocessed(set: &mut JavaHashSet<Pair>) -> Vec<Pair> {
        let todo: Vec<Pair> = set.iter().filter(|p| !p.processed).copied().collect();
        set.for_each_key_mut_keep_hash(|p| p.processed = true);
        todo
    }

    // java: ScriptCompiler.java:475 sortInheritance()
    fn sort_inheritance(&mut self) -> Result<(), Diagnostic> {
        for p in Self::take_unprocessed(&mut self.inheritance) {
            self.inherit_slots(p)?;
        }

        let mut g = DependencyGraph::<usize>::new();
        for i in 0..self.node.len() {
            let path = path_string(&self.file.get(i).ok_or_else(|| oob("file", i))?.0);
            g.put(&path, i);
            if !g.contains_vertex(&path) {
                g.add_vertex(&path);
            }
            for p in self.inheritance.iter() {
                if p.i as usize == i {
                    let w = p.r#where as usize;
                    let dep = path_string(&self.file.get(w).ok_or_else(|| oob("file", w))?.0);
                    g.add_dependency(&path, &dep);
                }
            }
        }

        let mut tsort: Vec<Option<usize>> = Vec::with_capacity(self.node.len());
        topological_sort(g.graph(), |v| tsort.push(g.get(&v.weight).copied()));

        if self.node.len() > tsort.len() {
            for i in 0..self.node.len() {
                if !tsort.contains(&Some(i)) {
                    let path = path_string(&self.file[i].0);
                    // System.out
                    self.log.push(format!("{path} in circular reference"));
                }
            }
            return Ok(());
        }

        // Java unboxes each `Integer`: a vertex that is not a file of the
        // `node` list (`g.get` gives `null`) is an NPE.
        let tsort: Vec<usize> = tsort
            .into_iter()
            .map(|t| t.ok_or_else(|| Diagnostic::ice(None, None, "ScriptCompiler: NPE in tsort")))
            .collect::<Result<_, _>>()?;
        let pick = |what: &str, len: usize| -> Result<(), Diagnostic> {
            match tsort.iter().find(|&&loc| loc >= len) {
                Some(&loc) => Err(oob(what, loc)),
                None => Ok(()),
            }
        };
        pick("file", self.file.len())?;
        pick("cx", self.cx.len())?;
        pick("emitter", self.emitter.len())?;
        pick("node", self.node.len())?;
        pick("fa", self.fa.len())?;
        let mut old_file: Vec<Option<(PathBuf, Vec<u8>)>> = std::mem::take(&mut self.file)
            .into_iter()
            .map(Some)
            .collect();
        let mut old_fa: Vec<Option<FlowAnalyzer>> =
            std::mem::take(&mut self.fa).into_iter().map(Some).collect();
        let old_cx = std::mem::take(&mut self.cx);
        let old_emitter = std::mem::take(&mut self.emitter);
        let old_node = std::mem::take(&mut self.node);
        for &loc in &tsort {
            self.file.push(
                old_file[loc]
                    .take()
                    .expect("asc: tsort visits each file once"),
            );
            self.cx.push(old_cx[loc]);
            self.emitter.push(old_emitter[loc]);
            self.node.push(old_node[loc]);
            self.fa.push(
                old_fa[loc]
                    .take()
                    .expect("asc: tsort visits each file once"),
            );
        }

        // QUIRK: the pairs are rewritten in place and keep their old hash
        // (PORTING.md §1.2 item 5).
        let remap = |p: &mut Pair| {
            if let Some(j) = tsort.iter().position(|&t| t as i32 == p.i) {
                p.i = j as i32;
            }
            if let Some(j) = tsort.iter().position(|&t| t as i32 == p.r#where) {
                p.r#where = j as i32;
            }
        };
        self.r#type.for_each_key_mut_keep_hash(remap);
        self.inheritance.for_each_key_mut_keep_hash(remap);
        Ok(())
    }

    // java: ScriptCompiler.java:608 fa_part2()
    fn fa_part2(&mut self) -> Result<(), Diagnostic> {
        for i in 0..self.file.len() {
            let n = self.node_at(i)?;
            if self.sess.diags.error_count() == 0
                && self.sess.ast.get::<Program>(n).state == ProgramState::Else
            {
                let frame = self.frame_at(i)?;
                let mut cx = self.sess.cx(self.cx[i]);
                cx.push_scope(frame);
                let fa = self.fa.get_mut(i).ok_or_else(|| oob("fa", i))?;
                fa.eval(&mut cx, n);
                cx.pop_scope();
            }
        }
        Ok(())
    }

    // java: ScriptCompiler.java:621 resolveType()
    fn resolve_type(&mut self) -> Result<(), Diagnostic> {
        for i in 0..self.node.len() {
            let set = self.sess.ast.get::<Program>(self.node_at(i)?).ce_unresolved;
            self.resolve_refs(i, set, true, false, true)?;
        }
        for i in 0..self.node.len() {
            let set = self
                .sess
                .ast
                .get::<Program>(self.node_at(i)?)
                .body_unresolved;
            self.resolve_refs(i, set, true, false, true)?;
        }
        for i in 0..self.node.len() {
            let set = self.sess.ast.get::<Program>(self.node_at(i)?).ns_unresolved;
            self.resolve_refs(i, set, true, true, true)?;
        }
        Ok(())
    }

    /// `importType`/`importExpr`: `inheritSlots` for every unprocessed pair
    /// of `set` that `inheritance.contains` does not report (stale hashes
    /// included, QUIRK).
    // java: ScriptCompiler.java:735 importType() + :751 importExpr()
    fn import_pairs(&mut self, use_type: bool) -> Result<(), Diagnostic> {
        let set = if use_type {
            &mut self.r#type
        } else {
            &mut self.expr
        };
        for p in Self::take_unprocessed(set) {
            if !self.inheritance.contains(&p) {
                self.inherit_slots(p)?;
            }
        }
        Ok(())
    }

    // java: ScriptCompiler.java:735 importType()
    fn import_type(&mut self) -> Result<(), Diagnostic> {
        self.import_pairs(true)
    }

    // java: ScriptCompiler.java:751 importExpr()
    fn import_expr(&mut self) -> Result<(), Diagnostic> {
        self.import_pairs(false)
    }

    /// Whether file `i` is code-generated: no errors so far, an `.as` file
    /// and an emitter.
    // java: ScriptCompiler.java:771 md() (condition) + :813 cg()
    fn emits(&self, i: usize) -> bool {
        self.sess.diags.error_count() == 0
            && file_name(&self.file[i].0).ends_with(".as")
            && self.emitter.get(i).is_some()
    }

    // java: ScriptCompiler.java:767 md()
    fn md(&mut self) -> Result<(), Diagnostic> {
        for i in 0..self.file.len() {
            if self.emits(i) {
                let (n, frame) = (self.node_at(i)?, self.frame_at(i)?);
                let mut cx = self.sess.cx(self.cx[i]);
                cx.push_scope(frame);
                let mut analyzer = MetaDataEvaluator::new(false, false);
                analyzer.eval(&mut cx, n);
                cx.pop_scope();
            }
        }
        Ok(())
    }

    // java: ScriptCompiler.java:782 ce()
    fn ce(&mut self) -> Result<(), Diagnostic> {
        let mut ces: Vec<ConstantEvaluator> = Vec::new();
        for i in 0..self.file.len() {
            if self.sess.diags.error_count() == 0 {
                let (n, frame) = (self.node_at(i)?, self.frame_at(i)?);
                let mut cx = self.sess.cx(self.cx[i]);
                cx.push_scope(frame);
                ces.push(ConstantEvaluator::new(&mut cx));
                let ce = ces.get_mut(i).ok_or_else(|| oob("ces", i))?;
                hooks::preprocess_definition_type_info(ce, &mut cx, n)?;
                cx.pop_scope();
            }
        }
        for i in 0..self.file.len() {
            if self.sess.diags.error_count() == 0 {
                let (n, frame) = (self.node_at(i)?, self.frame_at(i)?);
                let mut cx = self.sess.cx(self.cx[i]);
                cx.push_scope(frame);
                let analyzer = ces.get_mut(i).ok_or_else(|| oob("ces", i))?;
                analyzer.eval(&mut cx, n);
                cx.pop_scope();
            }
        }
        Ok(())
    }

    /// Code generation for every file, then the main emitter's ABC (`None`
    /// when a file had errors: Java writes nothing).
    // java: ScriptCompiler.java:808 cg()
    fn cg(&mut self) -> Result<Option<Emitted>, Diagnostic> {
        let mut errors_found = false;
        for i in 0..self.file.len() {
            if self.emits(i) {
                let e = self.emitter[i];
                if self.opts.api_versioning {
                    self.emitters[e].api_versioning();
                }
                let (n, frame) = (self.node_at(i)?, self.frame_at(i)?);
                let mut cx = self.sess.cx(self.cx[i]);
                cx.set_emitter(self.emitters[e].unit);
                cx.push_scope(frame);
                let mut generator = CodeGenerator::new(&mut self.emitters[e]);
                generator.emit_script_names = true;
                generator.eval(&mut cx, n);
                cx.pop_scope();
            }
            if self.sess.diags.error_count() > 0 {
                errors_found = true;
            }
        }
        if errors_found {
            return Ok(None);
        }

        let main = self
            .main_emitter
            .ok_or_else(|| Diagnostic::ice(None, None, "ScriptCompiler: no main file (NPE)"))?;
        if self.opts.builtin {
            // If compiling builtin, change the order of scripts so the first
            // script is the last script.
            self.emitters[main].reorder_main_script();
        }
        let mut abc = self.emitters[main].emit();
        let (main_path, _) = self
            .main_file
            .clone()
            .ok_or_else(|| Diagnostic::ice(None, None, "ScriptCompiler: no main file (NPE)"))?;
        let output_file = self.opts.out.clone().unwrap_or_else(|| {
            // QUIRK: `.as` is cut off by length, whatever the extension.
            let name = file_name(&main_path);
            let cut = name.len().saturating_sub(".as".len());
            name.get(..cut).unwrap_or_default().to_owned()
        });
        let out_dir = match &self.opts.out_dir {
            Some(d) => d.clone(),
            None => main_path
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default(),
        };
        if self.opts.optimize {
            abc = asc_abc::optimize::optimize(&abc)
                .map_err(|e| Diagnostic::ice(None, None, format!("Optimizer.optimize: {e:?}")))?;
        }
        if let Some(options) = &self.opts.swf {
            // `Compiler.makeSwf(mainContext, bytes, swfOptions,
            // out_dir.getCanonicalPath(), outputFile)` instead of the ABC.
            let abc_version = self.sess.sema.statics.abc_version;
            let swf = swf::make_swf(&abc, options, abc_version).map(|bytes| SwfFile {
                path: out_dir.join(format!("{output_file}.swf")),
                bytes,
            });
            match &swf {
                Ok(file) => self.log.push(file.bytes_written()),
                Err(e @ SwfError::Invalid) => self.log.push(e.to_string()),
                Err(SwfError::NotANumber(_)) => {}
            }
            return Ok(Some(Emitted {
                abc,
                out_path: None,
                slots: None,
                swf: Some(swf),
            }));
        }
        self.log.push(format!("{output_file}: {}", abc.len()));
        Ok(Some(Emitted {
            abc,
            out_path: Some(out_dir.join(format!("{output_file}.abc"))),
            slots: None,
            swf: None,
        }))
    }

    /// `--dump-slots` (asc-rs only): the traits of every file `cg()` would
    /// generate, read after FlowAnalyzer (`None` after an error).
    // java: n/a — tooling (DESIGN.md §6.4); the files of ScriptCompiler.java:808 cg()
    fn dump_slots(&mut self) -> Result<Option<Emitted>, Diagnostic> {
        let mut table = dump_slots::SlotTable::default();
        for i in 0..self.file.len() {
            if self.emits(i) {
                let (n, frame) = (self.node_at(i)?, self.frame_at(i)?);
                let label = file_name(&self.file[i].0);
                let mut cx = self.sess.cx(self.cx[i]);
                cx.push_scope(frame);
                dump_slots::add_program(&mut cx, &mut table, n, frame, &label);
                cx.pop_scope();
            }
        }
        Ok((self.sess.diags.error_count() == 0).then_some(Emitted {
            abc: Vec::new(),
            out_path: None,
            slots: Some(table),
            swf: None,
        }))
    }

    // java: ScriptCompiler.java:898 resolveExpression()
    fn resolve_expression(&mut self) -> Result<(), Diagnostic> {
        for i in 0..self.node.len() {
            let set = self.sess.ast.get::<Program>(self.node_at(i)?).rt_unresolved;
            let list: Vec<RefId> = self.sess.ast.ref_sets[set].iter().copied().collect();
            for r in list {
                if self.sess.sema.refs[r].flags.contains(RefFlags::IS_ATTRID) {
                    continue;
                }
                let name = self.sess.sema.refs[r].name;
                // Unresolved expressions are not reported: strict mode
                // catches the real errors.
                for ns in self.ref_namespaces(r) {
                    let resolved = self
                        .sess
                        .sema
                        .ns_data(ns)
                        .unresolved
                        .as_ref()
                        .is_some_and(|u| u.resolved);
                    if resolved {
                        break;
                    }
                    if let Some(w) = self.find_definition(ns, name)? {
                        let p = Pair::new(i, w);
                        if !self.expr.contains(&p) {
                            self.expr.insert(p);
                        }
                        break;
                    }
                }
            }
            self.sess.ast.ref_sets[set].clear();
        }
        Ok(())
    }

    /// The first file whose global object defines `ns::name` (any of the
    /// four name kinds), else the class path.
    // java: ScriptCompiler.java:950 findDefinition(QName)
    fn find_definition(
        &mut self,
        ns: NsId,
        name: asc_sema::idx::Atom,
    ) -> Result<Option<usize>, Diagnostic> {
        for i in 0..self.node.len() {
            let frame = self.frame_at(i)?;
            let ov = self.sess.sema.objects[frame]
                .builder
                .and_then(|b| self.sess.sema.builders[b].c.object_value);
            // `builder.getNames()` is the builder's object's names
            // (`removeBuilderNames` is `true`).
            let Some(names) = ov.and_then(|o| object::get_names(&self.sess.sema, o)) else {
                continue;
            };
            for kind in [
                NameKind::Get,
                NameKind::Set,
                NameKind::Var,
                NameKind::Method,
            ] {
                if names.contains_key_in_ns(&self.sess.sema, name, ns, kind) {
                    return Ok(Some(i));
                }
            }
        }
        Ok(self.search_classpath(ns, name))
    }

    /// The first file with a class named `ns::name`, else the class path.
    // java: ScriptCompiler.java:968 findClass(QName)
    fn find_class(
        &mut self,
        ns: NsId,
        name: asc_sema::idx::Atom,
    ) -> Result<Option<usize>, Diagnostic> {
        for i in 0..self.node.len() {
            let n = self.node_at(i)?;
            let Some(clsdefs) = self.sess.ast.get::<Program>(n).clsdefs else {
                continue;
            };
            for &clsdef in &self.sess.ast.node_lists[clsdefs] {
                let cframe = self.sess.ast.get::<ClassDefinition>(clsdef).cframe;
                let classname = cframe
                    .and_then(|c| self.sess.sema.objects[c].builder)
                    .and_then(|b| self.sess.sema.builders[b].c.classname.as_ref())
                    .ok_or_else(|| {
                        Diagnostic::ice(None, None, "ScriptCompiler: NPE in findClass")
                    })?;
                // QName.equals: the same namespace object and name.
                if classname.ns == Some(ns) && classname.name == name {
                    return Ok(Some(i));
                }
            }
        }
        Ok(self.search_classpath(ns, name))
    }

    /// `<ns with '.' → '/'>/<name>.as`, relative to the working directory:
    /// a file found there joins the compilation (with its own emitter).
    // java: ScriptCompiler.java:985 searchClasspath(QName)
    fn search_classpath(&mut self, ns: NsId, name: asc_sema::idx::Atom) -> Option<usize> {
        let sep = std::path::MAIN_SEPARATOR;
        let ns_name = self
            .sess
            .atoms
            .str(self.sess.sema.objects[ns.obj()].name)
            .replace('.', &sep.to_string());
        let path = PathBuf::from(format!("{ns_name}{sep}{}.as", self.sess.atoms.str(name)));
        let contents = self.loader.load(&path).ok()?;
        let f = self.loader.canonicalize(&path).unwrap_or(path);
        // `new Context(s)` is created even when the file is known already.
        let context = self.sess.add_file(f.clone());
        if let Some(w) = self.file.iter().position(|(p, _)| *p == f) {
            return Some(w);
        }
        let e = self.new_emitter(context, &f);
        self.file.push((f, contents));
        self.cx.push(context);
        self.emitter.push(e);
        Some(self.file.len() - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MemLoader;

    fn pairs(set: &JavaHashSet<Pair>) -> Vec<(i32, i32)> {
        set.iter().map(|p| (p.i, p.r#where)).collect()
    }

    #[test]
    fn pair_hash_is_java_s() {
        // ((1*17)+i)*17 + where
        assert_eq!(Pair::new(0, 0).java_hash(), 289);
        assert_eq!(Pair::new(2, 1).java_hash(), (17 + 2) * 17 + 1);
        assert_eq!(
            Pair::new(1, 2),
            Pair {
                processed: true,
                ..Pair::new(1, 2)
            }
        );
    }

    #[test]
    fn pair_sets_iterate_in_java_order() {
        // Java: new HashSet<Pair>() + add (3,0), (0,1), (1,0), (0,2)
        // hashes 340, 290, 306, 291 → buckets 4, 2, 2, 3 (table 16, spread
        // is a no-op below 65536) → [(0,1), (1,0), (0,2), (3,0)].
        let mut s = JavaHashSet::new();
        for (i, w) in [(3, 0), (0, 1), (1, 0), (0, 2)] {
            s.insert(Pair::new(i, w));
        }
        assert_eq!(pairs(&s), [(0, 1), (1, 0), (0, 2), (3, 0)]);
    }

    #[test]
    fn remapped_pairs_keep_their_stale_hash() {
        // sortInheritance with tsort = [1, 0]: (0,1) becomes (1,0) in place.
        let mut s = JavaHashSet::new();
        s.insert(Pair::new(0, 1));
        let tsort = [1usize, 0];
        s.for_each_key_mut_keep_hash(|p| {
            p.i = tsort.iter().position(|&t| t as i32 == p.i).unwrap() as i32;
            p.r#where = tsort.iter().position(|&t| t as i32 == p.r#where).unwrap() as i32;
        });
        assert_eq!(pairs(&s), [(1, 0)]);
        // `contains(new Pair(1, 0))` looks in bucket 306 & 15 = 2, where the
        // element is (290 & 15 = 2), but compares the cached hash first:
        // 290 ≠ 306, so Java misses it, and so do we.
        assert!(!s.contains(&Pair::new(1, 0)));
    }

    #[test]
    fn imports_missing_from_the_file_list_come_first() {
        let l = MemLoader::new();
        let opts = Options {
            imports: vec![Source::new("a.abc")],
            ..Options::default()
        };
        // Nothing loads: both files are reported, imports first, and
        // nothing is written (Java prints "Files: 0" and exits normally).
        let out = compile_scripts(&opts, &[Source::new("b.as")], &l).unwrap();
        assert_eq!((out.abc.len(), out.out_path), (0, None));
        assert!(out.log[2].starts_with("Files: 0 Time: "));
        assert_eq!(
            out.log[..2],
            [
                "Warning, unable to open file a.abc".to_owned(),
                "Warning, unable to open file b.as".to_owned()
            ]
        );
    }

    #[test]
    fn a_builtin_empty_package_compiles() {
        let mut l = MemLoader::new();
        l.insert("Toplevel.as", "package { }");
        let opts = Options {
            builtin: true,
            ..Options::default()
        };
        let r = compile_scripts(&opts, &[Source::new("Toplevel.as")], &l);
        if let Err(f) = &r {
            assert!(!f.diagnostics.iter().any(|d| d.is_port_failure()), "{f}");
        }
    }

    #[test]
    fn swf_replaces_the_abc() {
        let mut l = MemLoader::new();
        l.insert("src/a.as", "package { }");
        let opts = Options {
            swf: Some("A,10,10".into()),
            out_dir: Some("out".into()),
            ..Options::default()
        };
        let out = compile_scripts(&opts, &[Source::new("src/a.as")], &l).unwrap();
        assert_eq!(out.out_path, None);
        let file = out.swf.clone().unwrap().unwrap();
        assert_eq!(file.path, Path::new("out/a.swf"));
        let spec = swf::SwfSpec::parse("A,10,10").unwrap();
        assert_eq!(file.bytes, spec.encode(&out.abc, 10));
        assert_eq!(out.log[0], file.bytes_written());
        assert!(out.log[1].starts_with("Files: 1 "));

        // Invalid options print asc's message; a bad number escapes `main`
        // before the `Files:` line.
        let bad = Options {
            swf: Some("A".into()),
            ..opts.clone()
        };
        let out = compile_scripts(&bad, &[Source::new("src/a.as")], &l).unwrap();
        assert_eq!(out.swf, Some(Err(SwfError::Invalid)));
        assert_eq!(out.log[0], SwfError::Invalid.to_string());
        let nan = Options {
            swf: Some("A,x,1".into()),
            ..opts
        };
        let out = compile_scripts(&nan, &[Source::new("src/a.as")], &l).unwrap();
        assert_eq!(out.swf, Some(Err(SwfError::NotANumber("x".into()))));
        assert!(out.log.is_empty());
    }
}
