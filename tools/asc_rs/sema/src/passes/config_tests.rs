// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Tests for the ConfigurationEvaluator port (WP E): real programs through
//! the parser, then the pass, checked against what ConfigurationEvaluator.java
//! does to them.

use std::path::PathBuf;

use asc_syntax::ast::{
    Identifier, LiteralBoolean, LiteralNumber, LiteralString, NodeKind, NodeTag, Program,
    StatementList, TypedIdentifier, VariableBinding,
};
use asc_syntax::input::InputBuffer;
use asc_syntax::parser::{ParseOptions, Parser};

use super::ConfigurationEvaluator;
use crate::cx::CxHost;
use crate::diag::{DiagCode, ErrorCode};
use crate::idx::{FileId, NodeId};
use crate::session::{Options, Session};

/// Parses `src` as the main file and runs ConfigurationEvaluator on it with
/// an empty global object below the config scope (as Compiler.compile).
fn run(src: &str) -> (Session, FileId, NodeId) {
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
    assert!(
        sess.diags.is_empty(),
        "parse diagnostics: {:#?}",
        sess.diags.iter().collect::<Vec<_>>()
    );
    let mut cx = sess.cx(f);
    let mut ce = ConfigurationEvaluator::new();
    ce.eval(&mut cx, program);
    assert!(!ce.top_level && !ce.fold_expressions);
    (sess, f, program)
}

/// The error codes reported, in order.
fn errors(sess: &Session) -> Vec<ErrorCode> {
    sess.diags
        .iter()
        .map(|d| {
            assert!(!d.is_port_failure(), "port failure: {}", d.message);
            match d.code {
                DiagCode::Error(c) => c,
                ref other => panic!("not an error code: {other:?}: {}", d.message),
            }
        })
        .collect()
}

/// The initializer of the variable binding named `name`.
fn init_of(sess: &Session, name: &str) -> NodeId {
    for (id, node) in sess.ast.iter_enumerated() {
        if let NodeKind::VariableBinding(b) = &node.kind {
            let ident = sess.ast.get::<TypedIdentifier>(b.variable).identifier;
            if sess.atoms.str(sess.ast.get::<Identifier>(ident).name) == name {
                return sess
                    .ast
                    .get::<VariableBinding>(id)
                    .initializer
                    .expect("an initializer");
            }
        }
    }
    panic!("no binding {name}");
}

fn number(sess: &Session, id: NodeId) -> &str {
    sess.atoms.str(sess.ast.get::<LiteralNumber>(id).value)
}

fn string(sess: &Session, id: NodeId) -> &str {
    sess.atoms.str(sess.ast.get::<LiteralString>(id).value)
}

fn boolean(sess: &Session, id: NodeId) -> bool {
    sess.ast.get::<LiteralBoolean>(id).value
}

/// The tags of the program's top-level statements.
fn top_level_tags(sess: &Session, program: NodeId) -> Vec<NodeTag> {
    let stmts = sess.ast.get::<Program>(program).statements.unwrap();
    sess.ast
        .get::<StatementList>(stmts)
        .items
        .iter()
        .map(|n| sess.ast.tag(n.unwrap()))
        .collect()
}

#[test]
fn config_constants_fold_into_literals() {
    let (sess, _, _) = run("
        CONFIG const n = 1 + 2;
        CONFIG const s = 'a' + CONFIG::n;
        CONFIG const t = !false;
        CONFIG const i = 7 & 12 | 1;
        CONFIG const sh = 1 << 33;
        CONFIG const u = 8 >>> 1;
        CONFIG const d = 7 / 2;
        CONFIG const m = 7 % 4;
        var a = CONFIG::n;
        var b = CONFIG::s;
        var c = CONFIG::t;
        var e = CONFIG::i;
        var g = CONFIG::sh;
        var h = CONFIG::u;
        var j = CONFIG::d;
        var k = CONFIG::m;
    ");
    assert_eq!(errors(&sess), []);
    // `Double.toString(3.0)`
    assert_eq!(number(&sess, init_of(&sess, "a")), "3.0");
    assert_eq!(string(&sess, init_of(&sess, "b")), "a3.0");
    assert!(boolean(&sess, init_of(&sess, "c")));
    assert_eq!(number(&sess, init_of(&sess, "e")), "5");
    // The shift count is masked to 5 bits.
    assert_eq!(number(&sess, init_of(&sess, "g")), "2");
    assert_eq!(number(&sess, init_of(&sess, "h")), "4");
    assert_eq!(number(&sess, init_of(&sess, "j")), "3.5");
    assert_eq!(number(&sess, init_of(&sess, "k")), "3.0");
}

#[test]
fn comparisons_and_logic_fold() {
    let (sess, _, _) = run("
        CONFIG const lt = 1 < 2;
        CONFIG const ge = 1 >= 2;
        CONFIG const le = 2 <= 2;
        CONFIG const gt = 'b' > 1;
        CONFIG const eq = '1' == 1;
        CONFIG const ne = true != 1;
        CONFIG const and = 1 && '';
        CONFIG const or = 0 || 'x';
        CONFIG const q = 'a' - 'b';
        var a = CONFIG::lt; var b = CONFIG::ge; var c = CONFIG::le; var d = CONFIG::gt;
        var e = CONFIG::eq; var f = CONFIG::ne; var g = CONFIG::and; var h = CONFIG::or;
        var i = CONFIG::q;
    ");
    assert_eq!(errors(&sess), []);
    assert!(boolean(&sess, init_of(&sess, "a")));
    assert!(!boolean(&sess, init_of(&sess, "b")));
    assert!(boolean(&sess, init_of(&sess, "c")));
    // QUIRK: 'b' is not a number, so `lessthan` returns null, which counts
    // as "not undefined, not false" for `>`.
    assert!(boolean(&sess, init_of(&sess, "d")));
    assert!(boolean(&sess, init_of(&sess, "e")));
    assert!(!boolean(&sess, init_of(&sess, "f")));
    assert!(!boolean(&sess, init_of(&sess, "g")));
    assert!(boolean(&sess, init_of(&sess, "h")));
    // QUIRK: non-numeric `-` falls through to `||`.
    assert!(boolean(&sess, init_of(&sess, "i")));
}

#[test]
fn false_config_attribute_removes_definitions() {
    let (sess, _, program) = run("
        CONFIG const debug = false;
        CONFIG const release = true;
        CONFIG::debug function f() {}
        CONFIG::release function g() {}
        CONFIG::debug { var x = 1; }
    ");
    assert_eq!(errors(&sess), []);
    let tags = top_level_tags(&sess, program);
    // [config namespace CONFIG, the two constants (emptied), f, g, the block]
    let tail: Vec<_> = tags[tags.len() - 5..].to_vec();
    assert_eq!(
        tail,
        [
            NodeTag::EmptyStatement,
            NodeTag::EmptyStatement,
            NodeTag::EmptyStatement,
            NodeTag::FunctionDefinition,
            NodeTag::EmptyStatement,
        ]
    );
    assert_eq!(tags[0], NodeTag::ConfigNamespaceDefinition);
}

#[test]
fn config_array_elements_are_kept_or_dropped() {
    let (sess, _, _) = run("
        CONFIG const yes = true;
        CONFIG const no = false;
        var a = [0, CONFIG::yes 1, CONFIG::no 2, 3];
    ");
    assert_eq!(errors(&sess), []);
    let arr = init_of(&sess, "a");
    let list = sess
        .ast
        .get::<asc_syntax::ast::LiteralArray>(arr)
        .elementlist
        .unwrap();
    let items = &sess.ast.get::<asc_syntax::ast::ArgumentList>(list).items;
    let values: Vec<_> = items.iter().map(|n| number(&sess, n.unwrap())).collect();
    assert_eq!(values, ["0", "1", "3"]);
}

#[test]
fn config_errors() {
    let (sess, _, _) = run("
        CONFIG var v = 1;
        CONFIG const nope;
        CONFIG const dup = 1;
        CONFIG const dup = 2;
        CONFIG const bad = 1 + x;
        var u = CONFIG::missing;
        function f() { CONFIG const inner = 1; }
        namespace CONFIG;
    ");
    assert_eq!(
        errors(&sess),
        [
            ErrorCode::NonConstConfigVar,
            ErrorCode::NonConstantConfigInit,
            ErrorCode::ConflictingNameInNamespace,
            ErrorCode::NonConstantConfigInit,
            ErrorCode::UnfoundProperty,
            ErrorCode::InvalidConfigLocation,
            ErrorCode::ShadowedConfigNamespace,
        ]
    );
}

#[test]
fn hello_needs_no_config_work() {
    let (sess, _, program) = run("
        package {
            import flash.display.Sprite;
            public class Test extends Sprite {
                public function Test() { throw new Error('hello'); }
            }
        }
    ");
    assert_eq!(errors(&sess), []);
    assert_eq!(
        top_level_tags(&sess, program)[0],
        NodeTag::ConfigNamespaceDefinition
    );
}
