// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Expression parser tests (C1). The expected trees were derived by hand
//! from Parser.java and NodeFactory.java (positions are UTF-16 offsets of
//! the token the Java code reads `positionOfMark()` at).

use std::num::NonZeroU32;

use super::{Mode, ParseOptions, Parser};
use crate::ast::Ast;
use crate::ast::factory::{FactoryEnv, FactoryHost};
use crate::diag::{DiagCode, Diagnostic, ErrorCode, Severity};
use crate::dump::dump;
use crate::idx::{Atom, FileId, Interner, LookupSet, NodeId, ObjId, RefId, TypeInfoId};
use crate::input::InputBuffer;
use crate::token::TokenKind;

/// A `Context` stand-in: records diagnostics.
#[derive(Default)]
pub(crate) struct TestHost {
    pub diags: Vec<Diagnostic>,
    pub errors: u32,
}

impl FactoryHost for TestHost {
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
        panic!("parser_error({code:?}) must go through the parser's host wrapper")
    }

    fn as3_reference(&mut self, _name: Atom) -> RefId {
        unimplemented!("no semantics in parser tests")
    }

    fn report_diagnostic(&mut self, d: Diagnostic) {
        if d.severity == Severity::Error {
            self.errors += 1;
        }
        self.diags.push(d);
    }

    fn error_count(&self) -> u32 {
        self.errors
    }
}

pub(crate) fn env() -> FactoryEnv {
    let one = NonZeroU32::MIN;
    FactoryEnv {
        no_type: ObjId::from_raw(one),
        no_type_ti: TypeInfoId::from_raw(one),
        int_type: ObjId::from_raw(one),
        script_assist_parsing: false,
        es4_numerics: false,
    }
}

/// Parses `src` with `f` (after Java's `parseProgram` set-up of the config
/// namespaces: `CONFIG`), then checks the input is consumed. Returns the
/// dump of the result and the diagnostics.
fn parse_with(src: &str, f: impl FnOnce(&mut Parser<'_>) -> NodeId) -> (String, Vec<Diagnostic>) {
    let mut ast = Ast::new();
    let mut atoms = Interner::new();
    ast.nf.set_context(FileId::from_raw(NonZeroU32::MIN));
    let env = env();
    let mut host = TestHost::default();
    let root;
    {
        let mut p = Parser::new(
            &mut ast,
            &mut atoms,
            &env,
            &mut host,
            InputBuffer::new(src, "t.as"),
            ParseOptions::default(),
        );
        let mut config = LookupSet::new();
        config.insert(p.intern("CONFIG"));
        p.config_namespaces.push(config);
        root = f(&mut p);
        p.match_token(TokenKind::Eos);
    }
    (dump(&ast, &atoms, root), host.diags)
}

fn expr(src: &str) -> String {
    let (d, diags) = parse_with(src, |p| p.parse_expression_list(Mode::AllowIn));
    assert!(diags.is_empty(), "{src}: unexpected diagnostics {diags:#?}");
    d
}

#[track_caller]
fn check(src: &str, expected: &str) {
    let got = expr(src);
    let expected = expected
        .trim_start_matches('\n')
        .lines()
        .map(|l| l.strip_prefix("        ").unwrap_or(l))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    assert_eq!(got, expected, "\n{src}\n--- got:\n{got}");
}

#[test]
fn member_call_and_index_chain() {
    check(
        "a.b[c](d)",
        r#"
        ListNode@4
          MemberExpressionNode@4
            MemberExpressionNode@2
              MemberExpressionNode@0
                GetExpressionNode@0 mode=Empty
                  IdentifierNode@0 "a"
              GetExpressionNode@2
                IdentifierNode@2 "b"
            CallExpressionNode@4 mode=LeftBracket
              ArgumentListNode@4 brackets
                MemberExpressionNode@4
                  GetExpressionNode@4 mode=Empty
                    IdentifierNode@4 "c"
              ArgumentListNode@7
                MemberExpressionNode@7
                  GetExpressionNode@7 mode=Empty
                    IdentifierNode@7 "d"
"#,
    );
}

#[test]
fn binary_precedence_and_associativity() {
    // (a + (b * c)) - d
    check(
        "a + b * c - d",
        r#"
        ListNode@0
          BinaryExpressionNode@0 Minus
            BinaryExpressionNode@0 Plus
              MemberExpressionNode@0
                GetExpressionNode@0 mode=Empty
                  IdentifierNode@0 "a"
              BinaryExpressionNode@4 Mult
                MemberExpressionNode@4
                  GetExpressionNode@4 mode=Empty
                    IdentifierNode@4 "b"
                MemberExpressionNode@8
                  GetExpressionNode@8 mode=Empty
                    IdentifierNode@8 "c"
            MemberExpressionNode@12
              GetExpressionNode@12 mode=Empty
                IdentifierNode@12 "d"
"#,
    );
}

#[test]
fn conditional_and_logical() {
    check(
        "a || b ? 1 : c && d",
        r#"
        ListNode@0
          ConditionalExpressionNode@0
            BinaryExpressionNode@0 LogicalOr
              MemberExpressionNode@0
                GetExpressionNode@0 mode=Empty
                  IdentifierNode@0 "a"
              MemberExpressionNode@5
                GetExpressionNode@5 mode=Empty
                  IdentifierNode@5 "b"
            LiteralNumberNode@9 1
            BinaryExpressionNode@13 LogicalAnd
              MemberExpressionNode@13
                GetExpressionNode@13 mode=Empty
                  IdentifierNode@13 "c"
              MemberExpressionNode@18
                GetExpressionNode@18 mode=Empty
                  IdentifierNode@18 "d"
"#,
    );
}

#[test]
fn in_is_not_an_operator_in_no_in_mode() {
    let (d, diags) = parse_with("a in b", |p| {
        let e = p.parse_assignment_expression(Mode::NoIn);
        assert_eq!(p.lookahead(), TokenKind::In);
        p.shift();
        p.parse_assignment_expression(Mode::NoIn);
        e
    });
    assert!(diags.is_empty());
    assert_eq!(
        d,
        "MemberExpressionNode@0\n  GetExpressionNode@0 mode=Empty\n    IdentifierNode@0 \"a\"\n"
    );
}

#[test]
fn literals() {
    check(
        r#"null, true, 'x', "y", 0x10, /a\/b/gi, this"#,
        r#"
        ListNode@0
          LiteralNullNode@0
          LiteralBooleanNode@6 true
          LiteralStringNode@12 "x" sq
          LiteralStringNode@17 "y" dq
          LiteralNumberNode@22 0x10
          LiteralRegExpNode@28 "/a\\/b/gi"
          ThisExpressionNode@38
"#,
    );
}

#[test]
fn unary_operators_read_the_mark_after_the_operand() {
    // Java: unaryExpression(op, parseUnaryExpression(), positionOfMark()),
    // read after the operand, when the lookahead (the token after the
    // operand) has been scanned: `typeof a.b` is at the `,`.
    check(
        "typeof a.b, -1, !x, void 0, void, delete o.p",
        r#"
        ListNode@10
          UnaryExpressionNode@10 Typeof
            MemberExpressionNode@9
              MemberExpressionNode@7
                GetExpressionNode@7 mode=Empty
                  IdentifierNode@7 "a"
              GetExpressionNode@9
                IdentifierNode@9 "b"
          LiteralNumberNode@13 -1
          UnaryExpressionNode@18 Not
            MemberExpressionNode@17
              GetExpressionNode@17 mode=Empty
                IdentifierNode@17 "x"
          UnaryExpressionNode@25 Void
            LiteralNumberNode@25 0
          UnaryExpressionNode@32 Void
            LiteralNumberNode@32 0
          MemberExpressionNode@44
            MemberExpressionNode@41
              GetExpressionNode@41 mode=Empty
                IdentifierNode@41 "o"
            DeleteExpressionNode@44 Delete
              IdentifierNode@43 "p"
"#,
    );
}

#[test]
fn increments() {
    check(
        "++i, j--",
        r#"
        ListNode@3
          MemberExpressionNode@3
            IncrementNode@3 mode=Empty PlusPlus
              IdentifierNode@2 "i"
          MemberExpressionNode@6
            IncrementNode@6 mode=Empty MinusMinus postfix
              IdentifierNode@5 "j"
"#,
    );
}

#[test]
fn postfix_increment_needs_the_same_line() {
    // `a\n++b`: no postfix increment across a line break.
    let (d, diags) = parse_with("a\n++b", |p| {
        let e = p.parse_assignment_expression(Mode::AllowIn);
        assert!(p.lookahead_semicolon(Mode::Full));
        p.parse_assignment_expression(Mode::AllowIn);
        e
    });
    assert!(diags.is_empty());
    assert_eq!(
        d,
        "MemberExpressionNode@0\n  GetExpressionNode@0 mode=Empty\n    IdentifierNode@0 \"a\"\n"
    );
}

#[test]
fn assignments_are_right_associative() {
    check(
        "a = b += 1",
        r#"
        ListNode@0
          MemberExpressionNode@0
            SetExpressionNode@4 mode=Empty
              IdentifierNode@0 "a"
              ArgumentListNode@4
                MemberExpressionNode@4
                  SetExpressionNode@4 mode=Empty
                    IdentifierNode@4 "b"
                    ArgumentListNode@4
                      BinaryExpressionNode@4 Plus
                        MemberExpressionNode@4
                          GetExpressionNode@4 mode=Empty
                            IdentifierNode@4 "b"
                        LiteralNumberNode@9 1
"#,
    );
}

#[test]
fn new_expressions() {
    check(
        "new A, new B(1).c, new <int>[1, 2]",
        r#"
        ListNode@4
          MemberExpressionNode@4
            CallExpressionNode@4 mode=Empty new
              IdentifierNode@4 "A"
          MemberExpressionNode@16
            MemberExpressionNode@11
              CallExpressionNode@11 mode=Empty new
                IdentifierNode@11 "B"
                ArgumentListNode@13
                  LiteralNumberNode@13 1
            GetExpressionNode@16
              IdentifierNode@16 "c"
          LiteralVectorNode@23
            ApplyTypeExprNode@23
              IdentifierNode@23 "Vector"
              ListNode@24
                TypeExpressionNode@24 nullable=true explicit=false
                  MemberExpressionNode@24
                    GetExpressionNode@24 mode=Empty
                      IdentifierNode@24 "int"
            ArgumentListNode@29
              LiteralNumberNode@29 1
              LiteralNumberNode@32 2
"#,
    );
}

#[test]
fn templatized_types_split_shift_tokens() {
    // `>>` closes two type argument lists.
    check(
        "new Vector.<Vector.<int>>()",
        r#"
        ListNode@4
          CallExpressionNode@4 new
            MemberExpressionNode@4
              ApplyTypeExprNode@23 mode=Empty
                IdentifierNode@4 "Vector"
                ListNode@12
                  TypeExpressionNode@12 nullable=true explicit=false
                    MemberExpressionNode@12
                      ApplyTypeExprNode@23 mode=Empty
                        IdentifierNode@12 "Vector"
                        ListNode@20
                          TypeExpressionNode@20 nullable=true explicit=false
                            MemberExpressionNode@20
                              GetExpressionNode@20 mode=Empty
                                IdentifierNode@20 "int"
"#,
    );
}

#[test]
fn object_and_array_literals() {
    check(
        "{a: 1, 'b': 2, 3: c}, [1,,2], {}, []",
        r#"
        ListNode@0
          LiteralObjectNode@0
            ArgumentListNode@1
              LiteralFieldNode@1
                IdentifierNode@1 "a"
                LiteralNumberNode@4 1
              LiteralFieldNode@7
                LiteralStringNode@7 "b" sq
                LiteralNumberNode@12 2
              LiteralFieldNode@15
                LiteralNumberNode@15 3
                MemberExpressionNode@18
                  GetExpressionNode@18 mode=Empty
                    IdentifierNode@18 "c"
          LiteralArrayNode@22
            ArgumentListNode@23
              LiteralNumberNode@23 1
              EmptyElementNode@25
              LiteralNumberNode@26 2
          LiteralObjectNode@30
          LiteralArrayNode@34
"#,
    );
}

#[test]
fn config_names_in_literals() {
    check(
        "{CONFIG::debug x: 1}, [CONFIG::debug 4]",
        r#"
        ListNode@0
          LiteralObjectNode@0
            ArgumentListNode@15
              ListNode@9
                MemberExpressionNode@9
                  GetExpressionNode@9 mode=Empty
                    QualifiedIdentifierNode@9 "debug" config
                      IdentifierNode@1 "CONFIG"
                LiteralFieldNode@15
                  IdentifierNode@15 "x"
                  LiteralNumberNode@18 1
          LiteralArrayNode@22
            ArgumentListNode@37
              ListNode@31
                MemberExpressionNode@31
                  GetExpressionNode@31 mode=Empty
                    QualifiedIdentifierNode@31 "debug" config
                      MemberExpressionNode@23
                        GetExpressionNode@23 mode=Empty
                          IdentifierNode@23 "CONFIG"
                LiteralNumberNode@37 4
"#,
    );
}

#[test]
fn e4x_operators() {
    check(
        "x.(@id == 1), x..y, x.@z, ns::n, @[k], x.*",
        r#"
        ListNode@0
          StatementListNode@0
            RegisterNode@0
            ForStatementNode@0
              ListNode@0
                StoreRegisterNode@0
                  RegisterNode@0
                  LiteralNumberNode@0 0
                StoreRegisterNode@0
                  RegisterNode@0
                  CoerceNode@0
                    InvokeNode@0 "[[CheckFilterOperand]]"
                      ArgumentListNode@0
                        MemberExpressionNode@0
                          GetExpressionNode@0 mode=Empty
                            IdentifierNode@0 "x"
                StoreRegisterNode@0
                  RegisterNode@0
                  LiteralXMLNode@0 xmllist
                    ListNode@0
                      LiteralStringNode@0 ""
              HasNextNode@0
                RegisterNode@0
                RegisterNode@0
              StatementListNode@0
                ExpressionStatementNode@0
                  StoreRegisterNode@0
                    RegisterNode@0
                    MemberExpressionNode@0
                      LoadRegisterNode@0
                        RegisterNode@0
                      InvokeNode@0 "[[NextValue]]"
                        ArgumentListNode@0
                          LoadRegisterNode@0
                            RegisterNode@0
                WithStatementNode@0
                  LoadRegisterNode@0
                    RegisterNode@0
                  StatementListNode@4
                    IfStatementNode@4
                      ListNode@4
                        ListNode@4
                          BinaryExpressionNode@4 Equals
                            MemberExpressionNode@4
                              GetExpressionNode@4 mode=Empty
                                IdentifierNode@4 attr "id"
                            LiteralNumberNode@10 1
                      StatementListNode@0
                        ExpressionStatementNode@0
                          MemberExpressionNode@0
                            LoadRegisterNode@0
                              RegisterNode@0
                            SetExpressionNode@0 mode=Empty
                              LoadRegisterNode@0
                                RegisterNode@0
                              ArgumentListNode@0
                                LoadRegisterNode@0
                                  RegisterNode@0
            LoadRegisterNode@0
              RegisterNode@0
          MemberExpressionNode@17
            MemberExpressionNode@14
              GetExpressionNode@14 mode=Empty
                IdentifierNode@14 "x"
            GetExpressionNode@17 mode=DoubleDot
              IdentifierNode@17 "y"
          MemberExpressionNode@23
            MemberExpressionNode@20
              GetExpressionNode@20 mode=Empty
                IdentifierNode@20 "x"
            GetExpressionNode@23
              IdentifierNode@23 attr "z"
          MemberExpressionNode@30
            GetExpressionNode@30 mode=Empty
              QualifiedIdentifierNode@30 "n"
                MemberExpressionNode@26
                  GetExpressionNode@26 mode=Empty
                    IdentifierNode@26 "ns"
          MemberExpressionNode@35
            GetExpressionNode@35 mode=Empty
              QualifiedExpressionNode@35 attr ""
                ArgumentListNode@35 brackets
                  MemberExpressionNode@35
                    GetExpressionNode@35 mode=Empty
                      IdentifierNode@35 "k"
          MemberExpressionNode@41
            MemberExpressionNode@39
              GetExpressionNode@39 mode=Empty
                IdentifierNode@39 "x"
            GetExpressionNode@41
              IdentifierNode@41 any "*"
"#,
    );
}

#[test]
fn xml_literals() {
    check(
        r#"<a b="1">{x}t</a>"#,
        r#"
        ListNode@16
          LiteralXMLNode@16
            ListNode@0
              BinaryExpressionNode@0 Plus
                BinaryExpressionNode@0 Plus
                  LiteralStringNode@0 "<a b=\"1\">"
                  InvokeNode@0 "[[ToXMLString]]"
                    ArgumentListNode@10
                      ListNode@10
                        MemberExpressionNode@10
                          GetExpressionNode@10 mode=Empty
                            IdentifierNode@10 "x"
                LiteralStringNode@0 "t</a>"
"#,
    );
}

#[test]
fn empty_brackets_report_a_syntax_error() {
    let (_, diags) = parse_with("a[]", |p| p.parse_expression_list(Mode::AllowIn));
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert_eq!(
        diags[0].code,
        DiagCode::Error(ErrorCode::LexicalSyntaxError)
    );
    let loc = diags[0]
        .loc
        .as_ref()
        .expect("parser errors carry a location");
    assert_eq!((loc.line, loc.col), (1, 3));
    assert_eq!(loc.source, "a[]");
}

#[test]
fn expected_token_error_names_both_tokens() {
    let (_, diags) = parse_with("(a", |p| p.parse_expression_list(Mode::AllowIn));
    assert_eq!(
        diags[0].code,
        DiagCode::Error(ErrorCode::ParserExpectedToken),
        "{diags:#?}"
    );
    assert!(
        diags[0].message.contains("rightparen") && diags[0].message.contains("end of program"),
        "{}",
        diags[0].message
    );
}

#[test]
fn function_expressions() {
    check(
        "function (a) { return a }, function f() {}",
        r#"
        ListNode@13
          FunctionCommonNode@13 "anonymous$0"
            IdentifierNode@13 "anonymous"
            FunctionSignatureNode@13
              ParameterListNode@10
                ParameterNode@10
                  IdentifierNode@10 "a"
            StatementListNode@24
              ReturnStatementNode@24
                ListNode@22
                  MemberExpressionNode@22
                    GetExpressionNode@22 mode=Empty
                      IdentifierNode@22 "a"
              ReturnStatementNode@24
          FunctionCommonNode@36 "f$0"
            IdentifierNode@36 "f"
            FunctionSignatureNode@40
            StatementListNode@0
              ReturnStatementNode@41
"#,
    );
}

#[test]
fn xml_lists_markup_and_nested_elements() {
    check(
        "<>t</>, <!-- c -->, <a><b c={v}/><![CDATA[x]]></a>, <{n} x:y='1'/>",
        r#"
        ListNode@5
          LiteralXMLNode@5 xmllist
            ListNode@0
              LiteralStringNode@0 "t"
          LiteralXMLNode@8
            ListNode@8
              ListNode@8
                LiteralStringNode@8 " <!-- c -->"
          LiteralXMLNode@49
            ListNode@20
              BinaryExpressionNode@0 Plus
                BinaryExpressionNode@0 Plus
                  LiteralStringNode@0 "<a>"
                  BinaryExpressionNode@0 Plus
                    BinaryExpressionNode@0 Plus
                      LiteralStringNode@0 "<b c=\""
                      InvokeNode@0 "[[ToXMLAttrString]]"
                        ArgumentListNode@29
                          ListNode@29
                            MemberExpressionNode@29
                              GetExpressionNode@29 mode=Empty
                                IdentifierNode@29 "v"
                    LiteralStringNode@0 "\"/>"
                LiteralStringNode@0 "<![CDATA[x]]></a>"
          LiteralXMLNode@64
            ListNode@52
              BinaryExpressionNode@0 Plus
                BinaryExpressionNode@0 Plus
                  ListNode@0
                    LiteralStringNode@0 "<"
                  ListNode@54
                    MemberExpressionNode@54
                      GetExpressionNode@54 mode=Empty
                        IdentifierNode@54 "n"
                LiteralStringNode@0 " x:y='1'/>"
"#,
    );
}

#[test]
fn qualified_names() {
    check(
        "(ns)::x, a.b::c, @ns::[k], super.m(), q::*",
        r#"
        ListNode@6
          MemberExpressionNode@6
            GetExpressionNode@6 mode=Empty
              QualifiedIdentifierNode@6 "x"
                MemberExpressionNode@1
                  GetExpressionNode@1 mode=Empty
                    IdentifierNode@1 "ns"
          MemberExpressionNode@14
            MemberExpressionNode@9
              GetExpressionNode@9 mode=Empty
                IdentifierNode@9 "a"
            GetExpressionNode@14
              QualifiedIdentifierNode@14 "c"
                MemberExpressionNode@11
                  GetExpressionNode@11 mode=Empty
                    IdentifierNode@11 "b"
          MemberExpressionNode@23
            GetExpressionNode@23 mode=Empty
              QualifiedExpressionNode@23 attr ""
                MemberExpressionNode@18
                  GetExpressionNode@18 mode=Empty
                    IdentifierNode@18 "ns"
                ArgumentListNode@23 brackets
                  MemberExpressionNode@23
                    GetExpressionNode@23 mode=Empty
                      IdentifierNode@23 "k"
          MemberExpressionNode@33
            SuperExpressionNode@27
            CallExpressionNode@33
              IdentifierNode@33 "m"
          MemberExpressionNode@41
            GetExpressionNode@41 mode=Empty
              QualifiedIdentifierNode@41 any "*"
                MemberExpressionNode@38
                  GetExpressionNode@38 mode=Empty
                    IdentifierNode@38 "q"
"#,
    );
}

#[test]
fn new_variants() {
    check(
        "new a.b.c(1), new (f())(), new new X()(), new x[0]",
        r#"
        ListNode@8
          MemberExpressionNode@8
            MemberExpressionNode@6
              MemberExpressionNode@4
                GetExpressionNode@4 mode=Empty
                  IdentifierNode@4 "a"
              GetExpressionNode@6
                IdentifierNode@6 "b"
            CallExpressionNode@8 new
              IdentifierNode@8 "c"
              ArgumentListNode@10
                LiteralNumberNode@10 1
          CallExpressionNode@19 new
            ListNode@19
              MemberExpressionNode@19
                CallExpressionNode@19 mode=Empty
                  IdentifierNode@19 "f"
          CallExpressionNode@35 new
            MemberExpressionNode@35
              CallExpressionNode@35 mode=Empty new
                IdentifierNode@35 "X"
          MemberExpressionNode@48
            MemberExpressionNode@46
              GetExpressionNode@46 mode=Empty
                IdentifierNode@46 "x"
            CallExpressionNode@48 mode=LeftBracket new
              ArgumentListNode@48 brackets
                LiteralNumberNode@48 0
"#,
    );
}

#[test]
fn wildcard_assignment_splits_mult_assign() {
    // `x.*=1`: `*=` is read as `*` `=`.
    check(
        "x.*=1",
        r#"
        ListNode@2
          MemberExpressionNode@2
            MemberExpressionNode@0
              GetExpressionNode@0 mode=Empty
                IdentifierNode@0 "x"
            SetExpressionNode@4
              IdentifierNode@2 any "*"
              ArgumentListNode@4
                LiteralNumberNode@4 1
"#,
    );
}

#[test]
fn qualified_paren_list_needs_one_expression() {
    let (_, diags) = parse_with("(a, b)::c", |p| p.parse_expression_list(Mode::AllowIn));
    assert_eq!(
        diags[0].code,
        DiagCode::Error(ErrorCode::ParserExpectingASingleExpressionWithinParenthesis),
        "{diags:#?}"
    );
}
