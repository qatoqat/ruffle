// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Unit tests for the statement grammar (stmt.rs). Each test parses one
//! statement with `parse_statement(Mode::Abbrev)` (what `parseDirectives`
//! passes) and checks the tree, the positions and the diagnostics against
//! what Parser.java + NodeFactory.java build, traced by hand.
//!
//! The tree dump is `Tag(child …)` over [`Ast::children`]; absent optional
//! children are simply missing, so tests that care about which slot is
//! empty look at the payload.

use super::super::{Mode, ParseOptions, Parser};
use crate::ast::factory::{FactoryEnv, FactoryHost};
use crate::ast::*;
use crate::diag::{DiagCode, Diagnostic, ErrorCode};
use crate::idx::{Atom, FileId, Idx, Interner, NodeId, ObjId, RefId, TypeInfoId};
use crate::input::InputBuffer;

#[derive(Default)]
struct Host {
    diags: Vec<Diagnostic>,
    factory_errors: Vec<(i32, ErrorCode)>,
}

impl FactoryHost for Host {
    fn error(&mut self, pos: i32, code: ErrorCode) {
        self.factory_errors.push((pos, code));
    }

    fn parser_error(&mut self, _code: ErrorCode) {
        unreachable!("the parser wraps the host and reports through `report`")
    }

    fn as3_reference(&mut self, _name: Atom) -> RefId {
        RefId::from_index(0)
    }

    fn report_diagnostic(&mut self, d: Diagnostic) {
        self.diags.push(d);
    }

    fn error_count(&self) -> u32 {
        self.diags.len() as u32
    }
}

struct Parsed {
    ast: Ast,
    atoms: Interner,
    result: Option<NodeId>,
    diags: Vec<Diagnostic>,
    factory_errors: Vec<(i32, ErrorCode)>,
}

/// Parses one statement of `src`.
fn parse(src: &str) -> Parsed {
    let mut ast = Ast::new();
    ast.nf.set_context(FileId::from_index(0));
    let mut atoms = Interner::new();
    let env = FactoryEnv {
        no_type: ObjId::from_index(1),
        no_type_ti: TypeInfoId::from_index(2),
        int_type: ObjId::from_index(3),
        script_assist_parsing: false,
        es4_numerics: false,
    };
    let mut host = Host::default();
    let result = {
        let mut p = Parser::new(
            &mut ast,
            &mut atoms,
            &env,
            &mut host,
            InputBuffer::new(src, "test.as"),
            ParseOptions::default(),
        );
        p.parse_statement(Mode::Abbrev)
    };
    Parsed {
        ast,
        atoms,
        result,
        diags: host.diags,
        factory_errors: host.factory_errors,
    }
}

impl Parsed {
    fn dump(&self, id: NodeId) -> String {
        let tag = format!("{:?}", self.ast.tag(id));
        let extra = match &self.ast[id].kind {
            NodeKind::Identifier(i) => format!(" {}", self.atoms.str(i.name)),
            NodeKind::LiteralNumber(n) => format!(" {}", self.atoms.str(n.value)),
            NodeKind::Invoke(i) => format!(" {}", self.atoms.str(i.name)),
            _ => String::new(),
        };
        let kids: Vec<String> = self
            .ast
            .children(id)
            .into_iter()
            .map(|c| self.dump(c))
            .collect();
        if kids.is_empty() {
            format!("{tag}{extra}")
        } else {
            format!("{tag}{extra}({})", kids.join(" "))
        }
    }

    fn root(&self) -> NodeId {
        self.result.expect("a statement")
    }

    fn tree(&self) -> String {
        self.dump(self.root())
    }

    fn codes(&self) -> Vec<ErrorCode> {
        self.diags
            .iter()
            .map(|d| match d.code {
                DiagCode::Error(c) => c,
                ref other => panic!("unexpected diagnostic {other:?}"),
            })
            .collect()
    }

    fn pos(&self, id: NodeId) -> u32 {
        query::pos(&self.ast, id)
    }

    fn assert_clean(&self) {
        assert!(
            self.diags.is_empty() && self.factory_errors.is_empty(),
            "{:?} {:?}",
            self.diags,
            self.factory_errors
        );
    }
}

/// `memberExpression(null, getExpression(identifier(x)))`.
fn name(x: &str) -> String {
    format!("MemberExpression(GetExpression(Identifier {x}))")
}

// ---------------------------------------------------------------------------
// Simple statements

#[test]
fn return_break_continue_take_the_mark_after_their_operand() {
    // `return` with an operand: pos is read after parseExpressionList, at
    // the `;` lookahead's mark.
    let p = parse("return x;");
    p.assert_clean();
    assert_eq!(p.tree(), format!("ReturnStatement(List({}))", name("x")));
    assert_eq!(p.pos(p.root()), 8);

    // No operand: the semicolon test already scanned `;`.
    let p = parse("return;");
    p.assert_clean();
    assert_eq!(p.tree(), "ReturnStatement");
    assert_eq!(p.pos(p.root()), 6);

    let p = parse("break;");
    p.assert_clean();
    assert_eq!(p.tree(), "BreakStatement");
    assert_eq!(p.pos(p.root()), 5);

    // parseIdentifier consumes the label without scanning on, so the mark
    // is still on `outer`.
    let p = parse("continue outer;");
    p.assert_clean();
    assert_eq!(p.tree(), "ContinueStatement(Identifier outer)");
    assert_eq!(p.pos(p.root()), 9);

    // A line break ends `break` (no label).
    let p = parse("break\nfoo");
    p.assert_clean();
    assert!(p.ast.get::<BreakStatement>(p.root()).id.is_none());
}

#[test]
fn throw_takes_its_own_position() {
    let p = parse("  throw e;");
    p.assert_clean();
    assert_eq!(p.tree(), format!("ThrowStatement(List({}))", name("e")));
    assert_eq!(p.pos(p.root()), 2);
}

#[test]
fn throw_followed_by_a_line_break_is_an_error_and_a_dummy_node() {
    let p = parse("throw\ne;");
    assert_eq!(p.codes(), vec![ErrorCode::ParserThrowWithoutExpression]);
    assert_eq!(p.diags[0].pos, Some(0));
    assert_eq!(p.tree(), "ThrowStatement");
}

#[test]
fn expression_statement_and_its_semicolon() {
    let p = parse("a = 1, b;");
    p.assert_clean();
    assert_eq!(p.ast.tag(p.root()), NodeTag::ExpressionStatement);
    let list = p.ast.get::<ExpressionStatement>(p.root()).expr;
    assert_eq!(p.ast.get::<List>(list).items.len(), 2);

    // Missing semicolon on the same line.
    let p = parse("a b");
    assert_eq!(p.codes(), vec![ErrorCode::ParserExpectedSemicolon]);
}

#[test]
fn empty_substatement_is_the_shared_empty_statement() {
    let p = parse("while (a) ;");
    p.assert_clean();
    // NodeFactory.whileStatement wraps a non-list body in a statement list.
    assert_eq!(
        p.tree(),
        format!(
            "WhileStatement(List({}) StatementList(EmptyStatement))",
            name("a")
        )
    );
    let w = *p.ast.get::<WhileStatement>(p.root());
    let body = &p.ast.get::<StatementList>(w.statement.unwrap()).items;
    assert_eq!(body[0], p.ast.nf.empty_statement);
}

// ---------------------------------------------------------------------------
// Compound statements (bodies are `;` so only stmt.rs grammar runs)

#[test]
fn if_else() {
    let p = parse("if (a) ; else ;");
    p.assert_clean();
    let s = *p.ast.get::<IfStatement>(p.root());
    assert!(s.then_actions.is_some() && s.else_actions.is_some());
    assert_eq!(p.dump(s.condition), format!("List({})", name("a")));

    let p = parse("if (a) ;");
    p.assert_clean();
    let s = *p.ast.get::<IfStatement>(p.root());
    assert!(s.else_actions.is_none());
}

#[test]
fn do_while_matches_its_semicolon() {
    let p = parse("do ; while (a) x");
    // `x` after the do statement on the same line: kError_Parser_ExpectedSemicolon.
    assert_eq!(p.codes(), vec![ErrorCode::ParserExpectedSemicolon]);
    assert_eq!(p.ast.tag(p.root()), NodeTag::DoStatement);

    let p = parse("do ; while (a);");
    p.assert_clean();
    let d = *p.ast.get::<DoStatement>(p.root());
    assert!(d.statements.is_some() && d.expr.is_some());
}

#[test]
fn for_statement_positions_and_parts() {
    let src = "for (i = 0; i < n; i++) ;";
    let p = parse(src);
    p.assert_clean();
    // NodeFactory.forStatement wraps the loop in a block-less list:
    // the statement itself is still a ForStatement.
    let root = p.root();
    let f = match p.ast.tag(root) {
        NodeTag::ForStatement => *p.ast.get::<ForStatement>(root),
        other => panic!("{other:?}: {}", p.tree()),
    };
    assert!(f.initialize.is_some() && f.test.is_some() && f.increment.is_some());
    assert!(!f.is_forin);
    // `pos` was read after the `)`, before the body.
    assert_eq!(p.ast[root].pos, src.find(')').unwrap() as u32);

    let p = parse("for (;;) ;");
    p.assert_clean();
    let f = *p.ast.get::<ForStatement>(p.root());
    assert!(f.initialize.is_none() && f.test.is_none() && f.increment.is_none());
}

#[test]
fn for_in_and_for_each_are_desugared_by_the_factory() {
    let p = parse("for (x in o) ;");
    p.assert_clean();
    let in_tree = p.tree();
    let p = parse("for each (x in o) ;");
    p.assert_clean();
    let each_tree = p.tree();
    assert_ne!(in_tree, each_tree);
    assert!(in_tree.contains("HasNext"), "{in_tree}");
    assert!(in_tree.contains("Invoke [[NextName]]"), "{in_tree}");
    assert!(each_tree.contains("Invoke [[NextValue]]"), "{each_tree}");
}

#[test]
fn for_errors() {
    // Two items before `in`.
    let p = parse("for (a, b in o) ;");
    assert_eq!(p.codes(), vec![ErrorCode::ParserInvalidForInInitializer]);

    // `for each` without `in`.
    let p = parse("for each (;;) ;");
    assert_eq!(p.codes(), vec![ErrorCode::ParserEachWithoutIn]);

    // An identifier other than `each`.
    let p = parse("for every (x in o) ;");
    assert_eq!(p.codes(), vec![ErrorCode::ParserExpectedLeftParen]);

    // `for (x : y)`: `in` expected, skip to `{`... here the body is `;`
    // after the skip stops at the `;`.
    let p = parse("for (x : o) ;");
    assert_eq!(p.codes()[0], ErrorCode::ParserExpectedToken);
}

#[test]
fn with_reads_its_position_before_the_keyword_is_shifted() {
    let p = parse(" with (o) ;");
    p.assert_clean();
    assert_eq!(p.ast.tag(p.root()), NodeTag::WithStatement);
    assert_eq!(p.pos(p.root()), 1);
}

#[test]
fn labeled_statement_needs_no_semicolon() {
    let p = parse("outer: ;");
    p.assert_clean();
    assert_eq!(p.ast.tag(p.root()), NodeTag::LabeledStatement);

    let p = parse("1: ;");
    assert_eq!(p.codes(), vec![ErrorCode::ParserLabelIsNotIdentifier]);
}

#[test]
fn switch_with_case_labels() {
    let src = "switch (x) { case 1: case 2, 3: default: }";
    let p = parse(src);
    p.assert_clean();
    let s = *p.ast.get::<SwitchStatement>(p.root());
    let items = p
        .ast
        .get::<StatementList>(s.statements.unwrap())
        .items
        .clone();
    assert_eq!(items.len(), 3);
    let labels: Vec<CaseLabel> = items
        .iter()
        .map(|i| *p.ast.get::<CaseLabel>(i.unwrap()))
        .collect();
    assert!(labels[0].label.is_some() && labels[2].label.is_none());
    // `case` reads the mark after its expression, which scanned the `:`;
    // `default` reads it right after `shift()`, which scans nothing, so
    // the mark is still on `default`.
    assert_eq!(
        p.ast[items[0].unwrap()].pos,
        src.find(": case").unwrap() as u32
    );
    assert_eq!(
        p.ast[items[2].unwrap()].pos,
        src.find("default").unwrap() as u32
    );

    let p = parse("switch (x) { }");
    p.assert_clean();
    assert!(p.ast.get::<SwitchStatement>(p.root()).statements.is_none());
}

#[test]
fn switch_must_start_with_a_case_label() {
    let p = parse("switch (x) { y; }");
    assert_eq!(p.codes()[0], ErrorCode::ParserExpectedCaseLabel);
}

// ---------------------------------------------------------------------------
// super

#[test]
fn super_statement() {
    let p = parse("super(a, b);");
    p.assert_clean();
    assert_eq!(p.ast.tag(p.root()), NodeTag::SuperStatement);
}

#[test]
fn super_call_with_one_argument_used_as_an_expression() {
    let p = parse("super(a).f();");
    p.assert_clean();
    assert_eq!(p.ast.tag(p.root()), NodeTag::ExpressionStatement);
    let t = p.tree();
    assert!(
        t.contains(&format!("SuperExpression({})", name("a"))),
        "{t}"
    );
}

#[test]
fn super_expression_statements() {
    let p = parse("super.f(1);");
    p.assert_clean();
    assert_eq!(p.ast.tag(p.root()), NodeTag::ExpressionStatement);

    let p = parse("super.x = 1, y;");
    p.assert_clean();
    let list = p.ast.get::<ExpressionStatement>(p.root()).expr;
    assert_eq!(p.ast.get::<List>(list).items.len(), 2);
}

#[test]
fn super_errors() {
    let p = parse("super(a, b).f();");
    assert_eq!(p.codes(), vec![ErrorCode::ParserWrongNumberOfSuperArgs]);

    let p = parse("super;");
    assert_eq!(p.codes(), vec![ErrorCode::ParserExpectedToken]);
    assert_eq!(p.ast.tag(p.root()), NodeTag::Error);
}

// ---------------------------------------------------------------------------
// Blocks and try (these run C3's parseDirectives)

#[test]
fn try_catch_finally() {
    let p = parse("try { } catch (e) { } catch (f:Error) { } finally { }");
    p.assert_clean();
    let t = *p.ast.get::<TryStatement>(p.root());
    let catches = p.ast.get::<StatementList>(t.catchlist.unwrap()).items.len();
    assert_eq!(catches, 2);
    assert!(t.finallyblock.is_some());
    // An empty try block becomes `{ ; }` (NodeFactory.tryStatement).
    assert!(t.tryblock.is_some());
}

#[test]
fn try_finally_gets_a_default_catch_clause() {
    let p = parse("try { } finally { }");
    p.assert_clean();
    let t = *p.ast.get::<TryStatement>(p.root());
    let catches = &p.ast.get::<StatementList>(t.catchlist.unwrap()).items;
    assert_eq!(catches.len(), 1);
    let c = *p.ast.get::<CatchClause>(catches[0].unwrap());
    assert!(c.parameter.is_none());
    let body = &p.ast.get::<StatementList>(c.statements.unwrap()).items;
    assert_eq!(p.ast.tag(body[0].unwrap()), NodeTag::ThrowStatement);
}

#[test]
fn try_without_catch_or_finally() {
    let p = parse("try { } x;");
    assert_eq!(p.codes(), vec![ErrorCode::ParserExpectingCatchOrFinally]);
    assert!(p.result.is_none());
}

#[test]
fn block_statement() {
    let p = parse("{ a; b; }");
    p.assert_clean();
    let items = &p.ast.get::<StatementList>(p.root()).items;
    assert_eq!(items.len(), 2);

    // An empty block is `null`.
    let p = parse("{ }");
    p.assert_clean();
    assert!(p.result.is_none());
}
