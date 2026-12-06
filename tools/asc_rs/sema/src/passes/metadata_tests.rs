// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Tests for the MetaDataEvaluator port (WP E). FlowAnalyzer does not run
//! here, so the tests bind the definitions' references to slots by hand
//! where they need slots.

use std::path::PathBuf;

use asc_syntax::ast::{
    DocComment, Identifier, IncludeDirective, MetaData as MetaDataNode, NodeKind, NodeTag,
    TypedIdentifier, VariableBinding,
};
use asc_syntax::input::InputBuffer;
use asc_syntax::parser::{ParseOptions, Parser};

use super::MetaDataEvaluator;
use crate::cx::CxHost;
use crate::diag::{DiagCode, ErrorCode};
use crate::idx::{FileId, MetaId, NodeId, SlotId};
use crate::metadata::MetaValue;
use crate::reference;
use crate::session::{Options, Session};
use crate::slot::Slot;
use asc_syntax::token::TokenKind;

fn parse(src: &str) -> (Session, FileId, NodeId) {
    let mut sess = Session::new(Options::default());
    let f = sess.add_file(PathBuf::from("t.as"));
    let program = {
        let mut cx = sess.cx(f);
        cx.ast.nf.set_context(f);
        let env = cx.factory_env();
        let opts = ParseOptions {
            dialect: cx.sema.statics.dialect,
            ..ParseOptions::default()
        };
        let mut host = CxHost {
            sema: &mut *cx.sema,
            diags: &mut *cx.diags,
            files: &mut *cx.files,
            file: f,
        };
        let input = InputBuffer::new(src, "t.as");
        Parser::new(&mut *cx.ast, &mut *cx.atoms, &env, &mut host, input, opts).parse_program()
    };
    assert!(sess.diags.is_empty(), "parse diagnostics");
    (sess, f, program)
}

fn errors(sess: &Session) -> Vec<ErrorCode> {
    sess.diags
        .iter()
        .map(|d| match d.code {
            DiagCode::Error(c) => c,
            ref other => panic!("not an error code: {other:?}: {}", d.message),
        })
        .collect()
}

/// The metadata records of the source's `MetaDataNode`s, in source order.
fn records(sess: &Session) -> Vec<(String, Vec<String>)> {
    let mut out = Vec::new();
    for (_, node) in sess.ast.iter_enumerated() {
        if let NodeKind::MetaData(m) = &node.kind {
            let Some(md) = m.md else { continue };
            out.push(record(sess, md));
        }
    }
    out
}

fn record(sess: &Session, md: MetaId) -> (String, Vec<String>) {
    let md = &sess.sema.metadata[md];
    let id = md
        .id
        .map_or("<null>".to_owned(), |i| sess.atoms.str(i).to_owned());
    let values = md
        .values
        .iter()
        .flatten()
        .map(|v| match *v {
            MetaValue::Keyless(a) => sess.atoms.str(a).to_owned(),
            MetaValue::KeyValue { key, obj } => {
                format!("{}={}", sess.atoms.str(key), sess.atoms.str(obj))
            }
            MetaValue::Null => "<null>".to_owned(),
        })
        .collect();
    (id, values)
}

/// Binds the variable `name`'s binding to a fresh variable slot, as
/// FlowAnalyzer would.
fn bind_var(sess: &mut Session, f: FileId, name: &str) -> SlotId {
    let binding = sess
        .ast
        .iter_enumerated()
        .find_map(|(id, node)| match &node.kind {
            NodeKind::VariableBinding(b) => {
                let ident = sess.ast.get::<TypedIdentifier>(b.variable).identifier;
                (sess.atoms.str(sess.ast.get::<Identifier>(ident).name) == name).then_some(id)
            }
            _ => None,
        })
        .expect("binding");
    let slot = sess.sema.slots.push(Slot::new_variable(None, 1, 0));
    let mut cx = sess.cx(f);
    let atom = cx.atoms.intern(name);
    let public = cx.public_namespace();
    let r = reference::new_single_ns(&mut cx, None, atom, public, TokenKind::Get as i32);
    cx.sema.refs[r].slot = Some(slot);
    cx.ast.get_mut::<VariableBinding>(binding).r#ref = Some(r);
    slot
}

fn slot_metadata(sess: &Session, slot: SlotId) -> Vec<(String, Vec<String>)> {
    sess.sema.slots[slot]
        .aux()
        .and_then(|a| a.metadata.as_ref())
        .into_iter()
        .flatten()
        .map(|&md| record(sess, md))
        .collect()
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| (*x).to_owned()).collect()
}

#[test]
fn metadata_ids_and_values() {
    let (mut sess, f, program) = parse(
        r#"
        [Event(name="change", type="flash.events.Event")]
        [Foo]
        [Bar(1, true, null, "s", x, /re/)]
        var a = 1;
    "#,
    );
    let mut cx = sess.cx(f);
    MetaDataEvaluator::new(false, false).eval(&mut cx, program);
    assert_eq!(errors(&sess), []);
    assert_eq!(
        records(&sess),
        [
            (
                "Event".to_owned(),
                s(&["name=change", "type=flash.events.Event"])
            ),
            // `[Foo]` has no values array at all.
            ("Foo".to_owned(), vec![]),
            (
                "Bar".to_owned(),
                s(&["1", "true", "null", "s", "x", "/re/"])
            ),
        ]
    );
    // Evaluated metadata drops its literal array.
    for (_, node) in sess.ast.iter_enumerated() {
        if let NodeKind::MetaData(m) = &node.kind {
            assert!(m.data.is_none());
        }
    }
}

#[test]
fn invalid_metadata() {
    let (mut sess, f, program) = parse(
        r#"
        [A, B] var x;
        ["s"] var y;
        [Foo(1 + 2, k="v")] var z;
    "#,
    );
    let mut cx = sess.cx(f);
    MetaDataEvaluator::new(false, false).eval(&mut cx, program);
    assert_eq!(
        errors(&sess),
        [
            ErrorCode::MetaDataAttributesHasMoreThanOneElement,
            ErrorCode::InvalidMetaData,
            ErrorCode::InvalidMetaData,
        ]
    );
    // The invalid argument is kept as a `null` element.
    assert_eq!(records(&sess), [("Foo".to_owned(), s(&["<null>", "k=v"]))]);
}

#[test]
fn metadata_goes_to_the_slots_of_the_bindings() {
    let (mut sess, f, program) = parse(
        r#"
        [Embed(source="a.png")]
        [Other]
        var a, b;
        var c;
    "#,
    );
    let sa = bind_var(&mut sess, f, "a");
    let sb = bind_var(&mut sess, f, "b");
    let sc = bind_var(&mut sess, f, "c");
    let mut cx = sess.cx(f);
    MetaDataEvaluator::new(false, false).eval(&mut cx, program);
    assert_eq!(errors(&sess), []);
    // NodeFactory.statementList attaches the metadata walking backwards
    // from the definition (NodeFactory.java:1960), so the nearest comes first.
    let expected = [
        ("Other".to_owned(), vec![]),
        ("Embed".to_owned(), s(&["source=a.png"])),
    ];
    assert_eq!(slot_metadata(&sess, sa), expected);
    // The same records are shared by every binding of the definition.
    assert_eq!(slot_metadata(&sess, sb), expected);
    assert_eq!(
        sess.sema.slots[sa].aux().unwrap().metadata,
        sess.sema.slots[sb].aux().unwrap().metadata
    );
    assert!(slot_metadata(&sess, sc).is_empty());
}

#[test]
fn debug_adds_position_metadata() {
    let (mut sess, f, program) = parse("var a;");
    let sa = bind_var(&mut sess, f, "a");
    let mut cx = sess.cx(f);
    MetaDataEvaluator::new(true, false).eval(&mut cx, program);
    assert_eq!(errors(&sess), []);
    let md = slot_metadata(&sess, sa);
    assert_eq!(md.len(), 1);
    assert_eq!(md[0].0, "__go_to_definition_help");
    assert_eq!(md[0].1.len(), 1);
    assert!(md[0].1[0].starts_with("pos="), "{:?}", md[0].1);
}

#[test]
fn doc_comments_keep_the_last_for_a_definition() {
    let mut sess = Session::new(Options::default());
    let f = sess.add_file(PathBuf::from("t.as"));
    let def = sess.ast.alloc(
        f,
        1,
        NodeKind::Identifier(Identifier {
            name: crate::idx::Atom::EMPTY,
            r#ref: None,
            auth_orig_type_token: None,
        }),
    );
    let doc = |sess: &mut Session, is_default: bool| {
        sess.ast.alloc(
            f,
            1,
            NodeKind::DocComment(DocComment {
                meta: MetaDataNode {
                    data: None,
                    md: None,
                    def: Some(def),
                },
                meta_data: None,
                is_default,
            }),
        )
    };
    let d1 = doc(&mut sess, false);
    let d2 = doc(&mut sess, true);
    let d3 = doc(&mut sess, false);
    let mut md = MetaDataEvaluator::new(false, false);
    let mut cx = sess.cx(f);
    for d in [d1, d2, d3] {
        assert_eq!(cx.ast.tag(d), NodeTag::DocComment);
        md.eval(&mut cx, d);
    }
    // d2 (a default comment) does not replace d1; d3 does.
    assert_eq!(md.doccomments, [d3]);
}

#[test]
fn include_markers_switch_the_context_and_back() {
    let mut sess = Session::new(Options::default());
    let f = sess.add_file(PathBuf::from("t.as"));
    let g = sess.add_file(PathBuf::from("inc.as"));
    let inc = sess.ast.alloc(
        f,
        1,
        NodeKind::IncludeDirective(IncludeDirective {
            def: Default::default(),
            filespec: None,
            program: None,
            cx: g,
            in_this_include: false,
        }),
    );
    let mut md = MetaDataEvaluator::new(false, false);
    let mut cx = sess.cx(f);
    md.eval(&mut cx, inc);
    assert_eq!(cx.file, g);
    assert!(cx.ast.get::<IncludeDirective>(inc).in_this_include);
    md.eval(&mut cx, inc);
    assert_eq!(cx.file, f);
    assert!(!cx.ast.get::<IncludeDirective>(inc).in_this_include);
}
