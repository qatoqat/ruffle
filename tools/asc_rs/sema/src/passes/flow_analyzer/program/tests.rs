// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! WP F5 tests: the two-state program driver, packages, imports,
//! namespaces and classes, on small parsed programs (no `-import`).

use std::path::PathBuf;

use asc_syntax::ast::{ClassDefinition, Program, ProgramState};
use asc_syntax::input::InputBuffer;
use asc_syntax::parser::{ParseOptions, Parser};

use crate::Cx;
use crate::builder::{self, BuilderTag};
use crate::cx::CxHost;
use crate::diag::{DiagCode, ErrorCode};
use crate::flow::graph::FlowGraph;
use crate::idx::{Atom, FileId, NodeId, ObjId};
use crate::names::NameKind;
use crate::namespace::NsKind;
use crate::object;
use crate::passes::flow_analyzer::FlowAnalyzer;
use crate::session::{Options, Session};
use crate::unit::EmitUnit;
use asc_syntax::token::TokenKind;

/// A session as `Compiler.compile` leaves it before parsing (emitter unit,
/// global object on the scope chain), with `src` parsed as `Test.as`.
fn parse(src: &str) -> (Session, FileId, NodeId, ObjId) {
    let mut sess = Session::new(Options::default());
    sess.sema
        .statics
        .set_abc_version(crate::features::TARGET_AVM2);
    sess.sema.statics.dialect = 10;
    let f = sess.add_file(PathBuf::from("Test.as"));
    let mut cx = sess.cx(f);
    let unit = cx.sema.units.push(EmitUnit::new());
    cx.set_emitter(unit);
    let bui = cx.sema.new_builder(builder::global::new());
    let global = object::new_built(&mut cx, bui, None);
    cx.ast.nf.set_context(f);
    cx.set_origin("Test.as");
    let env = cx.factory_env();
    let opts = ParseOptions {
        dialect: cx.sema.statics.dialect,
        es4_vectors: cx.sema.statics.es4_vectors,
        ..ParseOptions::default()
    };
    let input = InputBuffer::new(src, "Test.as");
    let mut host = CxHost {
        sema: &mut *cx.sema,
        diags: &mut *cx.diags,
        files: &mut *cx.files,
        file: f,
    };
    let mut parser = Parser::new(&mut *cx.ast, &mut *cx.atoms, &env, &mut host, input, opts);
    let program = parser.parse_program();
    let input = parser.into_input();
    cx.fs_mut().input = Some(input);
    let pkgdefs = cx.ast.nf.pkg_defs.clone();
    let pl = cx.ast.get::<Program>(program).pkgdefs;
    cx.ast.node_lists[pl] = pkgdefs;
    cx.push_scope(global);
    assert!(sess.diags.is_empty(), "parse errors: {:?}", sess.diags);
    (sess, f, program, global)
}

/// FlowAnalyzer twice on the program (`Compiler.compile`).
fn analyze(cx: &mut Cx, program: NodeId) -> FlowAnalyzer {
    let name = cx.atoms.intern("Test.as");
    let fg = FlowGraph::new(cx, name);
    let mut fa = FlowAnalyzer::new(fg);
    fa.eval(cx, program);
    assert_eq!(
        cx.ast.get::<Program>(program).state,
        ProgramState::Else,
        "{:?}",
        cx.diags
    );
    fa.eval(cx, program);
    fa
}

fn error_codes(cx: &Cx) -> Vec<DiagCode> {
    cx.diags.iter().map(|d| d.code).collect()
}

/// The class definitions of the program, in `clsdefs` order, by name.
fn class_names(cx: &Cx, program: NodeId) -> Vec<String> {
    let list = cx.ast.get::<Program>(program).clsdefs.expect("clsdefs");
    cx.ast.node_lists[list]
        .iter()
        .map(|&c| {
            let r = cx.ast.get::<ClassDefinition>(c).r#ref.expect("ref");
            cx.atoms.str(cx.sema.refs[r].name).to_owned()
        })
        .collect()
}

#[test]
fn program_runs_both_states_and_resets_the_stacks() {
    let (mut sess, f, program, _) = parse("var x:int = 1;\n");
    let mut cx = sess.cx(f);
    let fa = analyze(&mut cx, program);
    assert_eq!(cx.ast.get::<Program>(program).state, ProgramState::Done);
    assert!(fa.public_namespaces.is_empty());
    assert!(fa.default_namespaces.is_empty());
    assert!(fa.usednamespaces_sets.is_empty());
    assert!(fa.rt_unresolved_sets.is_empty());
    assert!(fa.region_name_stack.is_empty());
    assert!(fa.this_contexts.is_empty());
    // The file namespace is the private `Test.as$N` namespace.
    let d = cx
        .ast
        .get::<Program>(program)
        .default_namespace
        .expect("ns");
    let ns = cx.sema.as_ns(d);
    assert_eq!(cx.sema.ns_kind(ns), NsKind::Private);
    assert!(
        cx.atoms
            .str(cx.sema.objects[d].name)
            .starts_with("Test.as$")
    );
    assert_eq!(error_codes(&cx), Vec::<DiagCode>::new());
}

#[test]
fn package_definition_creates_and_opens_its_namespaces() {
    let (mut sess, f, program, global) =
        parse("package a.b {\n  public class C {}\n  public namespace N;\n}\n");
    let mut cx = sess.cx(f);
    analyze(&mut cx, program);
    let pkg = cx.atoms.intern("a.b");
    assert!(cx.is_namespace(pkg));
    let public = cx.get_namespace(pkg, NsKind::Public);
    assert!(object::is_package(cx.sema, public.obj()));
    // The class and the namespace are defined in the package's public
    // namespace of the global object.
    let c = cx.atoms.intern("C");
    let n = cx.atoms.intern("N");
    let get = TokenKind::Get as i32;
    assert!(object::has_name(&mut cx, global, get, c, public));
    assert!(object::has_name(&mut cx, global, get, n, public));
    let names = object::get_names(cx.sema, global).expect("names");
    assert!(names.iter().any(|e| e.name == c && e.kind == NameKind::Get));
}

#[test]
fn classes_are_sorted_by_inheritance() {
    let (mut sess, f, program, _) =
        parse("class A extends B {}\nclass B extends C {}\nclass C {}\n");
    let mut cx = sess.cx(f);
    analyze(&mut cx, program);
    assert_eq!(class_names(&cx, program), ["C", "B", "A"]);
    // B's slots are inherited by A: A's class builder has B's as base.
    let list = cx.ast.get::<Program>(program).clsdefs.expect("clsdefs");
    let a = cx.ast.node_lists[list][2];
    let b = cx.ast.node_lists[list][1];
    let a_cframe = cx.ast.get::<ClassDefinition>(a).cframe.expect("cframe");
    let b_cframe = cx.ast.get::<ClassDefinition>(b).cframe.expect("cframe");
    let a_t = cx.sema.as_type(a_cframe);
    assert_eq!(
        cx.sema.type_data(a_t).baseclass.map(|t| t.obj()),
        Some(b_cframe)
    );
    let a_iframe = cx.ast.get::<ClassDefinition>(a).iframe.expect("iframe");
    let b_iframe = cx.ast.get::<ClassDefinition>(b).iframe.expect("iframe");
    assert!(cx.sema.objects[a_iframe].base_objs.contains(&b_iframe));
    let a_bui = cx.sema.objects[a_cframe].builder.expect("builder");
    let b_bui = cx.sema.objects[b_cframe].builder.expect("builder");
    assert_eq!(cx.sema.builder_tag(a_bui), BuilderTag::Class);
    assert_eq!(
        cx.sema.builders[a_bui].as_class().and_then(|c| c.basebui),
        Some(b_bui)
    );
}

#[test]
fn circular_inheritance_is_reported() {
    let (mut sess, f, program, _) = parse("class A extends B {}\nclass B extends A {}\n");
    let mut cx = sess.cx(f);
    let fa = analyze(&mut cx, program);
    assert!(fa.found_circular_or_duplicate_class_definition);
    let circular = error_codes(&cx)
        .into_iter()
        .filter(|&c| c == DiagCode::Error(ErrorCode::CircularReference))
        .count();
    assert_eq!(circular, 2);
}

#[test]
fn duplicate_class_definition_is_reported() {
    let (mut sess, f, program, _) = parse("class A {}\nclass A {}\n");
    let mut cx = sess.cx(f);
    let fa = analyze(&mut cx, program);
    assert!(fa.found_circular_or_duplicate_class_definition);
    assert!(
        error_codes(&cx).contains(&DiagCode::Error(ErrorCode::DuplicateClassDefinition)),
        "{:?}",
        cx.diags
    );
}

#[test]
fn class_gets_a_default_constructor_and_an_initializer() {
    let (mut sess, f, program, _) = parse("class A { var x:int; }\n");
    let mut cx = sess.cx(f);
    analyze(&mut cx, program);
    let list = cx.ast.get::<Program>(program).clsdefs.expect("clsdefs");
    let a = cx.ast.node_lists[list][0];
    let cd = cx.ast.get::<ClassDefinition>(a);
    assert!(cd.init.is_some());
    let iframe = cd.iframe.expect("iframe");
    let ibui = cx.sema.objects[iframe].builder.expect("builder");
    assert!(
        cx.sema.builders[ibui]
            .as_instance()
            .expect("instance")
            .has_ctor
    );
    // The class namespaces are named after the class.
    let private = cd.private_namespace.expect("private");
    assert_eq!(cx.atoms.str(cx.sema.objects[private].name), "Test.as$0:A");
}

#[test]
fn import_directives_record_imported_names_and_open_packages() {
    let (mut sess, f, program, _) =
        parse("package p { import q.R; import s.*; public class C {} }\n");
    let mut cx = sess.cx(f);
    analyze(&mut cx, program);
    // q.R: an imported definition; s.*: an open (unresolved) package.
    let pkgdefs = cx.ast.get::<Program>(program).pkgdefs;
    let pkg = cx.ast.node_lists[pkgdefs][0];
    let pd = cx.ast.get::<asc_syntax::ast::PackageDefinition>(pkg);
    let imported = pd.imported_names.expect("imported names");
    let used = pd.used_namespaces;
    let r = cx.atoms.intern("R");
    let q = cx.atoms.intern("q");
    let s = cx.atoms.intern("s");
    let q_ns = cx.get_namespace(q, NsKind::Public);
    let s_ns = cx.get_namespace(s, NsKind::Public);
    assert_eq!(
        cx.sema.multinames[imported].get(cx.atoms, r),
        Some(&[q_ns][..])
    );
    assert!(cx.ast.ns_lists[used].contains(&s_ns.obj()));
    // Neither package exists: both references wait in package_unresolved.
    let unresolved = cx.ast.get::<Program>(program).package_unresolved;
    let names: Vec<Atom> = cx.ast.ref_sets[unresolved]
        .iter()
        .map(|&r| cx.sema.refs[r].name)
        .collect();
    assert!(names.contains(&q) && names.contains(&s), "{names:?}");
    // The definition import also waits in import_def_unresolved.
    let defs = cx.ast.get::<Program>(program).import_def_unresolved;
    assert!(
        cx.ast.ref_sets[defs]
            .iter()
            .any(|&x| cx.sema.refs[x].name == r)
    );
}

#[test]
fn inherit_slots_copies_variables_and_public_names() {
    let (mut sess, f, program, global) = parse(
        "package { public var x:int; var y:int; public function get g():int { return 1; } }\n",
    );
    let mut cx = sess.cx(f);
    analyze(&mut cx, program);
    assert_eq!(error_codes(&cx), Vec::<DiagCode>::new());

    let bui = cx.sema.new_builder(builder::global::new());
    let to = object::new_built(&mut cx, bui, None);
    crate::passes::flow_analyzer::inherit_slots(&mut cx, global, to, bui, false);

    let get = TokenKind::Get as i32;
    let set = TokenKind::Set as i32;
    let public = cx.public_namespace();
    let [x, y, g] = ["x", "y", "g"].map(|s| cx.atoms.intern(s));
    // Variables come with their getter and setter names, whatever their
    // namespace (the VAR_NAMES "hack"), and lose their var index.
    assert!(object::has_name(&mut cx, to, get, x, public));
    assert!(object::has_name(&mut cx, to, set, x, public));
    let names = object::get_names(cx.sema, to).expect("names");
    assert!(names.iter().any(|e| e.name == y && e.kind == NameKind::Set));
    let xs = object::get_slot_index(&mut cx, to, get, x, Some(public));
    let xs = object::get_slot(&mut cx, to, xs).expect("x slot");
    assert_eq!(cx.sema.slots[xs].get_var_index(), -1);
    // A public getter is inherited as a getter only.
    assert!(object::has_name(&mut cx, to, get, g, public));
    assert!(!object::has_name(&mut cx, to, set, g, public));
}

#[test]
fn attribute_list_errors() {
    let (mut sess, f, program, _) =
        parse("package { public public class A {} public internal class B {} }\n");
    let mut cx = sess.cx(f);
    analyze(&mut cx, program);
    let codes = error_codes(&cx);
    assert!(
        codes.contains(&DiagCode::Error(ErrorCode::DuplicateAttribute)),
        "{codes:?}"
    );
    assert!(
        codes.contains(&DiagCode::Error(ErrorCode::ConflictingAccessSpecifiers)),
        "{codes:?}"
    );
}
