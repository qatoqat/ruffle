// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Unit tests for the AST skeleton: layout, accessors, children, queries.

use super::*;
use crate::idx::{Idx, Interner};

fn file() -> FileId {
    FileId::from_index(0)
}

fn ident(ast: &mut Ast, name: Atom, pos: i32) -> NodeId {
    ast.alloc(
        file(),
        pos,
        NodeKind::Identifier(Identifier {
            name,
            r#ref: None,
            auth_orig_type_token: None,
        }),
    )
}

fn get_expr(ast: &mut Ast, expr: NodeId) -> NodeId {
    ast.alloc(
        file(),
        -1,
        NodeKind::GetExpression(GetExpression {
            sel: Selector::new(Some(expr)),
        }),
    )
}

#[test]
fn node_kind_stays_small() {
    // Large payloads are boxed; keep the arena dense.
    assert!(
        std::mem::size_of::<NodeKind>() <= 48,
        "NodeKind is {} bytes",
        std::mem::size_of::<NodeKind>()
    );
    assert!(
        std::mem::size_of::<Node>() <= 64,
        "Node is {} bytes",
        std::mem::size_of::<Node>()
    );
}

#[test]
fn one_tag_per_concrete_java_node_class() {
    // 107 *Node.java files: Node, DefinitionNode and SelectorNode are abstract.
    assert_eq!(NodeTag::ALL.len(), 104);
    let mut names: Vec<_> = NodeTag::ALL.iter().map(|t| t.java_class()).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), 104);
    assert!(names.iter().all(|n| n.ends_with("Node")));
}

#[test]
fn eval_overloads() {
    assert_eq!(NodeTag::IfStatement.eval_overload(), EvalOverload::Own);
    assert_eq!(
        NodeTag::IdentifierError.eval_overload(),
        EvalOverload::As(NodeTag::Identifier)
    );
    assert_eq!(
        NodeTag::TypeIdentifier.eval_overload(),
        EvalOverload::As(NodeTag::Identifier)
    );
    assert_eq!(
        NodeTag::ListError.eval_overload(),
        EvalOverload::As(NodeTag::List)
    );
    assert_eq!(NodeTag::Block.eval_overload(), EvalOverload::Generic);
    assert_eq!(NodeTag::EmptyStatement.eval_overload(), EvalOverload::Skip);
}

#[test]
fn superclass_casts() {
    let mut ast = Ast::new();
    let mut atoms = Interner::new();
    let x = atoms.intern("x");
    let q = ast.alloc(
        file(),
        7,
        NodeKind::QualifiedExpression(Box::new(QualifiedExpression {
            qual: QualifiedIdentifier {
                ident: Identifier {
                    name: x,
                    r#ref: None,
                    auth_orig_type_token: None,
                },
                qualifier: None,
                is_config_name: true,
            },
            expr: None,
            nss: None,
        })),
    );
    assert_eq!(ast.get::<Identifier>(q).name, x);
    assert!(ast.get::<QualifiedIdentifier>(q).is_config_name);
    assert!(ast.is::<QualifiedExpression>(q));
    assert!(ast.try_get::<Selector>(q).is_none());
    ast.get_mut::<Identifier>(q).name = Atom::EMPTY;
    assert_eq!(
        ast.get::<QualifiedExpression>(q).qual.ident.name,
        Atom::EMPTY
    );
    assert!(query::is_identifier(&ast, q));
    assert!(query::is_configuration_name(&ast, q));

    let g = get_expr(&mut ast, q);
    ast.get_mut::<Selector>(g).flags.insert(SelFlags::ATTR);
    assert!(
        ast.get::<GetExpression>(g)
            .sel
            .flags
            .contains(SelFlags::ATTR)
    );
    assert_eq!(ast.get::<Selector>(g).mode, SelMode::Dot);
}

#[test]
#[should_panic(expected = "ClassCastException")]
fn bad_cast_is_an_ice() {
    let mut ast = Ast::new();
    let i = ident(&mut ast, Atom::EMPTY, 0);
    let _ = ast.get::<Selector>(i);
}

#[test]
fn children_in_field_order() {
    let mut ast = Ast::new();
    let a = ident(&mut ast, Atom::EMPTY, 1);
    let b = ident(&mut ast, Atom::EMPTY, 2);
    let c = ident(&mut ast, Atom::EMPTY, 3);
    let iff = ast.alloc(
        file(),
        0,
        NodeKind::IfStatement(IfStatement {
            condition: a,
            then_actions: None,
            else_actions: Some(b),
            is_true: false,
            is_false: false,
        }),
    );
    assert_eq!(ast.children(iff).as_slice(), &[a, b]);
    let list = ast.alloc(
        file(),
        0,
        NodeKind::StatementList(Box::new(StatementList {
            items: vec![Some(c), None, Some(iff)],
            ..StatementList::default()
        })),
    );
    assert_eq!(ast.children(list).as_slice(), &[c, iff]);
    let g = get_expr(&mut ast, a);
    assert_eq!(ast.children(g).as_slice(), &[a]);
}

#[test]
fn positions_follow_java() {
    let mut ast = Ast::new();
    let a = ident(&mut ast, Atom::EMPTY, -1);
    assert_eq!(ast[a].pos, 0);
    assert!(query::is_synthetic(&ast, a));
    query::set_position(&mut ast, a, 0x4000_0005);
    assert_eq!(ast[a].pos, 5, "Java keeps 26 bits");
    let b = ident(&mut ast, Atom::EMPTY, 40);
    let list = ast.alloc(
        file(),
        3,
        NodeKind::List(Box::new(List {
            items: vec![Some(a), Some(b)],
            values: Vec::new(),
        })),
    );
    assert_eq!(
        query::pos(&ast, list),
        40,
        "ListNode.pos() is the last item's"
    );
    query::set_position_nonterminal(&mut ast, a, Some(list), -1);
    assert_eq!(ast[a].pos, 40);
    let e = ast.alloc(file(), 9, NodeKind::EmptyStatement(EmptyStatement));
    query::set_position_terminal(&mut ast, e, 12);
    assert_eq!(query::pos(&ast, e), 0);
}

#[test]
fn void_result_reaches_selector_and_load_register() {
    let mut ast = Ast::new();
    let x = ident(&mut ast, Atom::EMPTY, 1);
    let g = get_expr(&mut ast, x);
    let reg = ast.alloc(file(), 0, NodeKind::Register(Register::default()));
    let load = ast.alloc(
        file(),
        0,
        NodeKind::LoadRegister(LoadRegister {
            reg,
            r#type: None,
            void_result: false,
        }),
    );
    let list = ast.alloc(
        file(),
        0,
        NodeKind::StatementList(Box::new(StatementList {
            items: vec![Some(g), Some(load)],
            ..StatementList::default()
        })),
    );
    query::void_result(&mut ast, list);
    assert!(ast.get::<Selector>(g).flags.contains(SelFlags::VOID_RESULT));
    assert!(ast.get::<LoadRegister>(load).void_result);
    assert!(!ast.get::<Register>(reg).void_result);
}

#[test]
fn package_identifier_string() {
    let mut ast = Ast::new();
    let mut atoms = Interner::new();
    let names = ["flash", "display", "*"].map(|s| atoms.intern(s));
    let list: Vec<NodeId> = names.iter().map(|&n| ident(&mut ast, n, 0)).collect();
    let p = ast.alloc(
        file(),
        0,
        NodeKind::PackageIdentifiers(Box::new(PackageIdentifiers {
            list,
            pkg_part: None,
            def_part: None,
            is_definition: true,
        })),
    );
    let s = query::to_identifier_string(&mut ast, &mut atoms, p);
    assert_eq!(atoms.str(s), "flash.display");
    assert_eq!(ast.get::<PackageIdentifiers>(p).def_part, Some(Atom::EMPTY));
    assert!(query::is_definition(&ast, p));
}

#[test]
fn literal_number_int_value_and_negate() {
    let mut ast = Ast::new();
    let mut atoms = Interner::new();
    let v = atoms.intern("34");
    let n = ast.alloc(
        file(),
        0,
        NodeKind::LiteralNumber(LiteralNumber {
            r#type: None,
            value: v,
            numeric_value: None,
            number_usage: None,
            void_result: false,
        }),
    );
    assert_eq!(query::int_value(&ast, &atoms, n), Some(34));
    query::negate(&mut ast, &mut atoms, n);
    assert_eq!(atoms.str(ast.get::<LiteralNumber>(n).value), "-34");
    assert_eq!(query::int_value(&ast, &atoms, n), Some(-34));
    query::negate(&mut ast, &mut atoms, n);
    assert_eq!(atoms.str(ast.get::<LiteralNumber>(n).value), "34");
    let f = atoms.intern("1.5");
    ast.get_mut::<LiteralNumber>(n).value = f;
    assert_eq!(query::int_value(&ast, &atoms, n), None);
}

#[test]
fn token_tables() {
    use crate::token::{Token, token_class_name};
    assert_eq!(TokenKind::Eos as i32, -1);
    assert_eq!(TokenKind::FIRST, TokenKind::Eos);
    assert_eq!(TokenKind::LAST, TokenKind::Error);
    assert_eq!(TokenKind::Empty.class_name(), "<empty>");
    assert_eq!(TokenKind::Is.to_source_string(), " is ");
    assert_eq!(TokenKind::from_i32(-18), Some(TokenKind::Dot));
    assert_eq!(TokenKind::from_i32(0), None);
    assert_eq!(token_class_name(-135), "abbrev_mode");
    for &t in TokenKind::ALL {
        assert_eq!(TokenKind::from_i32(t.value()), Some(t));
    }
    let t = Token::new(TokenKind::StringLiteral, Some("'abc'".into()));
    assert_eq!(t.token_text().unwrap().as_str(), Some("abc"));
}
