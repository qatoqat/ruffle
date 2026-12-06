// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Unit tests for the definition and directive grammar (C3: defs.rs,
//! directives.rs). Each test parses a whole program with `parse_program`
//! and checks the tree, positions and diagnostics against what Parser.java
//! and NodeFactory.java build, traced by hand.

use std::collections::BTreeMap;
use std::num::NonZeroU32;

use super::super::{IncludeHost, Mode, ParseOptions, Parser};
use crate::ast::factory::{FactoryEnv, FactoryHost};
use crate::ast::*;
use crate::diag::{DiagCode, Diagnostic, ErrorCode, Severity};
use crate::dump::dump;
use crate::idx::{Atom, FileId, Idx, Interner, NodeId, ObjId, RefId, TypeInfoId};
use crate::input::InputBuffer;

/// A `Context` stand-in: records diagnostics, hands out AS3 references and
/// serves includes from memory.
#[derive(Default)]
struct Host {
    diags: Vec<Diagnostic>,
    factory_errors: Vec<(i32, ErrorCode)>,
    as3_refs: u32,
    files: BTreeMap<String, String>,
    path: Option<String>,
    include_paths: Vec<String>,
    contexts: Vec<String>,
    inputs: Vec<(FileId, String)>,
}

impl FactoryHost for Host {
    fn error(&mut self, pos: i32, code: ErrorCode) {
        self.factory_errors.push((pos, code));
    }

    fn parser_error(&mut self, _code: ErrorCode) {
        unreachable!("the parser wraps the host and reports through `report`")
    }

    fn as3_reference(&mut self, _name: Atom) -> RefId {
        self.as3_refs += 1;
        RefId::from_index(self.as3_refs as usize - 1)
    }

    fn report_diagnostic(&mut self, d: Diagnostic) {
        self.diags.push(d);
    }

    fn error_count(&self) -> u32 {
        self.diags
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .count() as u32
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

    fn canonical_path(&mut self, path: &str) -> String {
        path.to_owned()
    }

    fn read_file(&mut self, path: &str) -> std::io::Result<Vec<u8>> {
        self.files
            .get(path)
            .map(|s| s.as_bytes().to_vec())
            .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))
    }

    fn new_context(&mut self, origin: &str) -> FileId {
        self.contexts.push(origin.to_owned());
        FileId::from_index(self.contexts.len())
    }

    fn set_input(&mut self, file: FileId, input: InputBuffer) {
        self.inputs.push((file, input.origin));
    }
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

impl Parsed {
    fn dump(&self) -> String {
        dump(&self.ast, &self.atoms, self.program)
    }

    /// The program's statement list.
    fn items(&self) -> Vec<NodeId> {
        let stmts = self.ast.get::<Program>(self.program).statements.unwrap();
        self.ast
            .get::<StatementList>(stmts)
            .items
            .iter()
            .map(|i| i.unwrap())
            .collect()
    }

    fn tags(&self, items: &[NodeId]) -> Vec<&'static str> {
        items
            .iter()
            .map(|&i| self.ast[i].tag().java_class())
            .collect()
    }

    fn name(&self, id: NodeId) -> &str {
        self.atoms.str(self.ast.get::<Identifier>(id).name)
    }

    fn codes(&self) -> Vec<ErrorCode> {
        self.host
            .diags
            .iter()
            .filter_map(|d| match d.code {
                DiagCode::Error(c) => Some(c),
                _ => None,
            })
            .collect()
    }
}

/// The options `asc -AS3` parses with: dialect 10, vectors on.
fn as3() -> ParseOptions {
    ParseOptions {
        dialect: 10,
        es4_vectors: true,
        ..ParseOptions::default()
    }
}

/// Plain options: no synthetic AS3/Vector directives.
fn plain() -> ParseOptions {
    ParseOptions::default()
}

fn parse_with_host(src: &str, opts: ParseOptions, host: Host) -> Parsed {
    parse_full(src, host, |_| opts)
}

fn parse_full(
    src: &str,
    mut host: Host,
    opts: impl FnOnce(&mut Interner) -> ParseOptions,
) -> Parsed {
    let mut ast = Ast::new();
    let mut atoms = Interner::new();
    let opts = opts(&mut atoms);
    ast.nf.set_context(FileId::from_index(0));
    let env = env();
    let program;
    {
        let mut p = Parser::new(
            &mut ast,
            &mut atoms,
            &env,
            &mut host,
            InputBuffer::new(src, "t.as"),
            opts,
        );
        program = p.parse_program();
        assert!(
            p.config_namespaces.is_empty(),
            "config namespace stack balanced"
        );
        if p.host.error_count() == 0 {
            assert_eq!(p.block_kind_stack, vec![crate::token::TokenKind::Empty]);
        }
    }
    Parsed {
        ast,
        atoms,
        program,
        host,
    }
}

fn parse(src: &str, opts: ParseOptions) -> Parsed {
    parse_with_host(src, opts, Host::default())
}

fn clean(src: &str, opts: ParseOptions) -> Parsed {
    let p = parse(src, opts);
    assert!(
        p.host.diags.is_empty() && p.host.factory_errors.is_empty(),
        "{src}: unexpected diagnostics {:#?} {:?}",
        p.host.diags,
        p.host.factory_errors
    );
    p
}

#[track_caller]
fn check_dump(got: &str, expected: &str) {
    let expected = expected
        .trim_start_matches('\n')
        .lines()
        .map(|l| l.strip_prefix("        ").unwrap_or(l))
        .collect::<Vec<_>>()
        .join("\n")
        .trim_end()
        .to_owned()
        + "\n";
    assert_eq!(got, expected, "\n--- got:\n{got}");
}

/// HELLO_PATH.md §3.1: the item order of the hello program after parsing.
#[test]
fn hello_program_matches_hello_path() {
    let src = "package {\nimport flash.display.*;\npublic class Test extends Sprite {\npublic function Test() {\nthrow new Error(\"hello\");\n}\n}\n}\n";
    let p = clean(src, as3());
    let items = p.items();
    assert_eq!(
        p.tags(&items),
        [
            "ConfigNamespaceDefinitionNode",
            "ImportDirectiveNode",
            "UseDirectiveNode",
            "PackageDefinitionNode",
            "ImportDirectiveNode",
            "UseDirectiveNode",
            "ImportDirectiveNode",
            "ClassDefinitionNode",
            "PackageDefinitionNode",
        ]
    );
    // The package markers are the same node; it is the only package.
    assert_eq!(items[3], items[8]);
    assert_eq!(p.ast.nf.pkg_defs, vec![items[3]]);
    // Two `use namespace AS3`: the program's and the package's.
    assert_eq!(p.host.as3_refs, 2);
    let use_ident = |u: NodeId| {
        let expr = p.ast.get::<UseDirective>(u).expr.unwrap();
        let get = p.ast.get::<MemberExpression>(expr).selector;
        p.ast.get::<GetExpression>(get).sel.expr.unwrap()
    };
    assert_eq!(p.name(use_ident(items[2])), "AS3");
    assert_eq!(
        p.ast.get::<Identifier>(use_ident(items[2])).r#ref,
        Some(RefId::from_index(1))
    );
    assert_eq!(
        p.ast.get::<Identifier>(use_ident(items[5])).r#ref,
        Some(RefId::from_index(0))
    );

    // The class: name qualified by its attributes, base class, constructor.
    let class = p.ast.get::<ClassDefinition>(items[7]);
    assert!(class.baseclass.is_some());
    assert!(class.interfaces.is_none());
    assert_eq!(p.name(class.name), "Test");
    let body = p.ast.get::<StatementList>(class.statements.unwrap());
    let ctor = body.items[0].unwrap();
    let f = p.ast.get::<FunctionDefinition>(ctor);
    let fname = p.ast.get::<FunctionName>(f.name);
    assert_eq!(fname.kind, crate::token::TokenKind::Empty);
    let common = p.ast.get::<FunctionCommon>(f.fexpr);
    // USE_DEFINED_NAME_AS_INTERNAL_NAME is false: always `name$N`.
    assert_eq!(p.atoms.str(common.internal_name), "Test$0");
}

#[test]
fn package_header_directives_follow_java_insertion_order() {
    // With a package name the import goes in front of the use directives;
    // without one it goes after them (Parser.java:6299–6318).
    let opts = |atoms: &mut Interner| ParseOptions {
        use_namespaces: vec![atoms.intern("ns1"), atoms.intern("ns2")],
        ..as3()
    };
    let p = parse_full("package a.b { }", Host::default(), opts);
    assert!(p.host.diags.is_empty());
    let pkg = p.items()[5];
    let stmts = p.ast.get::<PackageDefinition>(pkg).statements.unwrap();
    let items: Vec<NodeId> = p
        .ast
        .get::<StatementList>(stmts)
        .items
        .iter()
        .map(|i| i.unwrap())
        .collect();
    assert_eq!(
        p.tags(&items),
        [
            "PackageDefinitionNode",
            "ImportDirectiveNode",
            "UseDirectiveNode",
            "UseDirectiveNode",
            "UseDirectiveNode",
            "PackageDefinitionNode",
        ]
    );
    let use_name = |u: NodeId| {
        let expr = p.ast.get::<UseDirective>(u).expr.unwrap();
        let get = p.ast.get::<MemberExpression>(expr).selector;
        let id = p.ast.get::<GetExpression>(get).sel.expr.unwrap();
        p.name(id).to_owned()
    };
    // Each later insert at 1 lands before the earlier ones.
    assert_eq!(use_name(items[2]), "ns2");
    assert_eq!(use_name(items[3]), "ns1");
    assert_eq!(use_name(items[4]), "AS3");
    // Program level: import, then use ns2, ns1 (inserted at 0 in order),
    // then AS3, then the package; CONFIG first of all.
    let top = p.items();
    assert_eq!(
        p.tags(&top),
        [
            "ConfigNamespaceDefinitionNode",
            "ImportDirectiveNode",
            "UseDirectiveNode",
            "UseDirectiveNode",
            "UseDirectiveNode",
            "PackageDefinitionNode",
            "ImportDirectiveNode",
            "UseDirectiveNode",
            "UseDirectiveNode",
            "UseDirectiveNode",
            "PackageDefinitionNode",
        ]
    );
    assert_eq!(use_name(top[2]), "ns2");
    assert_eq!(use_name(top[3]), "ns1");
    assert_eq!(use_name(top[4]), "AS3");
    // The package's statements are merged into the program's.
    assert_eq!(&top[5..], &items[..]);

    let p = parse_full("package { }", Host::default(), opts);
    let pkg = p.items()[5];
    let stmts = p.ast.get::<PackageDefinition>(pkg).statements.unwrap();
    let items: Vec<NodeId> = p
        .ast
        .get::<StatementList>(stmts)
        .items
        .iter()
        .map(|i| i.unwrap())
        .collect();
    assert_eq!(
        p.tags(&items),
        [
            "PackageDefinitionNode",
            "UseDirectiveNode",
            "UseDirectiveNode",
            "ImportDirectiveNode",
            "UseDirectiveNode",
            "PackageDefinitionNode",
        ]
    );
}

#[test]
fn plain_program_has_only_config_namespace_prepended() {
    let p = clean("var x;", plain());
    let items = p.items();
    assert_eq!(
        p.tags(&items),
        ["ConfigNamespaceDefinitionNode", "VariableDefinitionNode"]
    );
    let config = p.ast.get::<NamespaceDefinition>(items[0]);
    assert_eq!(p.name(config.name), "CONFIG");
    assert_eq!(p.host.as3_refs, 0);
}

#[test]
fn variable_definitions() {
    let p = clean("const a:int = 1, b, c:* = 2;\nvar d:Vector.<int>;", plain());
    check_dump(
        &p.dump(),
        r#"
        ProgramNode@48
          StatementListNode@20
            ConfigNamespaceDefinitionNode@0
              IdentifierNode@0 "CONFIG"
            VariableDefinitionNode@20
              ListNode@6
                VariableBindingNode@6
                  TypedIdentifierNode@6
                    QualifiedIdentifierNode@6 "a"
                    TypeExpressionNode@8 nullable=true explicit=false
                      MemberExpressionNode@8
                        GetExpressionNode@8 mode=Empty
                          IdentifierNode@8 "int"
                  LiteralNumberNode@14 1
                VariableBindingNode@17
                  TypedIdentifierNode@17
                    QualifiedIdentifierNode@17 "b"
                VariableBindingNode@20
                  TypedIdentifierNode@20
                    QualifiedIdentifierNode@20 "c"
                  LiteralNumberNode@26 2
            VariableDefinitionNode@33
              ListNode@33
                VariableBindingNode@33
                  TypedIdentifierNode@33
                    QualifiedIdentifierNode@33 "d"
                    TypeExpressionNode@35 nullable=true explicit=false
                      MemberExpressionNode@35
                        ApplyTypeExprNode@46 mode=Empty
                          IdentifierNode@35 "Vector"
                          ListNode@43
                            TypeExpressionNode@43 nullable=true explicit=false
                              MemberExpressionNode@43
                                GetExpressionNode@43 mode=Empty
                                  IdentifierNode@43 "int"
        "#,
    );
    let items = p.items();
    let def = p.ast.get::<VariableDefinition>(items[1]);
    assert_eq!(def.kind, crate::token::TokenKind::Const);
    let list = p.ast.get::<List>(def.list);
    let typed = |b: Option<NodeId>| {
        let v = p.ast.get::<VariableBinding>(b.unwrap()).variable;
        *p.ast.get::<TypedIdentifier>(v)
    };
    assert!(!typed(list.items[0]).no_anno);
    assert!(typed(list.items[1]).no_anno);
    // `c:*`: annotated, but no type node.
    assert!(!typed(list.items[2]).no_anno);
    assert!(typed(list.items[2]).r#type.is_none());
    assert_eq!(
        p.ast.get::<VariableDefinition>(items[2]).kind,
        crate::token::TokenKind::Var
    );
}

#[test]
fn star_assign_in_type_annotation_is_star_then_assign() {
    // `x:*=5` lexes `*=`; Java changes the lookahead to `=`.
    let p = clean("var x:*=5;", plain());
    let def = p.ast.get::<VariableDefinition>(p.items()[1]);
    let b = p.ast.get::<List>(def.list).items[0].unwrap();
    let binding = p.ast.get::<VariableBinding>(b);
    assert!(binding.initializer.is_some());
    assert!(!p.ast.get::<TypedIdentifier>(binding.variable).no_anno);
}

#[test]
fn initializer_not_followed_by_a_terminator_is_dropped() {
    // VariableInitialization is kept only before ',' ';' or a line end.
    let p = parse("var x = 1 2", plain());
    let def = p.ast.get::<VariableDefinition>(p.items()[1]);
    let b = p.ast.get::<List>(def.list).items[0].unwrap();
    assert!(p.ast.get::<VariableBinding>(b).initializer.is_none());
    assert_eq!(p.codes(), [ErrorCode::ParserExpectedSemicolon]);
}

#[test]
fn functions_names_signatures_and_parameters() {
    let src = "function get x():int { return 1 }\nfunction set(a, b:* = 1, ...rest):void {}\nfunction f(o:Object=null, n:*=2) {}";
    let p = clean(src, plain());
    let items = p.items();
    let fdef = |i: usize| *p.ast.get::<FunctionDefinition>(items[i]);
    let fname = |i: usize| *p.ast.get::<FunctionName>(fdef(i).name);
    let sig = |i: usize| {
        let s = p
            .ast
            .get::<FunctionCommon>(fdef(i).fexpr)
            .signature
            .unwrap();
        *p.ast.get::<FunctionSignature>(s)
    };

    // `function get x()`: a getter named x.
    assert_eq!(fname(1).kind, crate::token::TokenKind::Get);
    assert_eq!(p.name(fname(1).identifier.unwrap()), "x");
    assert!(!sig(1).no_anno && !sig(1).void_anno);
    assert!(sig(1).result.is_some());

    // `function set(…)`: a plain function named "set" at the '(' position.
    assert_eq!(fname(2).kind, crate::token::TokenKind::Empty);
    let set_ident = fname(2).identifier.unwrap();
    assert_eq!(p.name(set_ident), "set");
    assert_eq!(p.ast[set_ident].pos, 46);
    assert!(!sig(2).no_anno && sig(2).void_anno);
    assert!(sig(2).result.is_none());
    let params = p.ast.get::<ParameterList>(sig(2).parameter.unwrap());
    assert_eq!(params.items.len(), 3);
    let a = p.ast.get::<Parameter>(params.items[0]);
    assert!(a.no_anno && a.init.is_none());
    let b = p.ast.get::<Parameter>(params.items[1]);
    assert!(!b.no_anno && b.r#type.is_none() && b.init.is_some());
    assert_eq!(
        p.ast
            .get::<Identifier>(b.identifier.unwrap())
            .auth_orig_type_token,
        Some(crate::token::TokenKind::Mult)
    );
    assert!(p.ast.is::<RestParameter>(params.items[2]));

    // `n:*=2`: the `*=` token becomes '*' then '='.
    let params = p.ast.get::<ParameterList>(sig(3).parameter.unwrap());
    let n = p.ast.get::<Parameter>(params.items[1]);
    assert!(n.init.is_some() && n.r#type.is_none());
    assert_eq!(
        p.ast
            .get::<Identifier>(n.identifier.unwrap())
            .auth_orig_type_token,
        Some(crate::token::TokenKind::MultAssign)
    );
    assert!(sig(3).no_anno);
}

#[test]
fn unnamed_rest_parameter_is_reported_by_the_factory() {
    let p = parse("function f(a, ...) {}", plain());
    // NodeFactory.restParameter: cx.error(pos - 1, RestParameterNotNamed),
    // pos being the mark after `...` (the ')').
    assert_eq!(
        p.host.factory_errors,
        [(16, ErrorCode::RestParameterNotNamed)]
    );
}

#[test]
fn keyword_instead_of_type_expression() {
    let p = parse("var a:class;\nfunction f(b:void) {}", plain());
    let msgs: Vec<&str> = p.host.diags.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        p.codes(),
        [
            ErrorCode::ParserKeywordInsteadOfTypeExpr,
            ErrorCode::ParserKeywordInsteadOfTypeExpr
        ]
    );
    assert!(msgs[0].contains("class"), "{msgs:?}");
    assert!(msgs[1].contains("void"), "{msgs:?}");
}

#[test]
fn class_with_members_and_compound_name() {
    let src = "dynamic class a.b.C extends D implements E, F {\n  private static var v:int;\n  public function C(x) { super(x) }\n  override protected function get g():Number { return 0 }\n}";
    let p = clean(src, plain());
    let items = p.items();
    // `class a.b.C` opens and closes package `a.b` around the class; the
    // package's own marker list (finishPackage(ctx, null)) is not part of
    // the program.
    assert_eq!(
        p.tags(&items),
        ["ConfigNamespaceDefinitionNode", "ClassDefinitionNode"]
    );
    let items = [items[0], p.ast.nf.pkg_defs[0], items[1]];
    let class = p.ast.get::<ClassDefinition>(items[2]);
    assert_eq!(p.name(class.name), "C");
    assert_eq!(p.ast.get::<List>(class.interfaces.unwrap()).items.len(), 2);
    let attrs = p.ast.get::<AttributeList>(class.def.attrs.unwrap());
    // `has_dynamic` & co. are filled in by the evaluators, not the parser.
    assert_eq!(attrs.items.len(), 1);
    let pkg = p.ast.get::<PackageDefinition>(items[1]);
    let pkgname = p.ast.get::<PackageName>(pkg.name.unwrap());
    let ids = pkgname.id.unwrap();
    let mut ast = p.ast;
    let mut atoms = p.atoms;
    let s = query::to_identifier_string(&mut ast, &mut atoms, ids);
    // QUIRK: parseClassName builds the identifiers with isDefinition =
    // true, so the last one (`b`) is taken as the definition part and the
    // package is `a`.
    assert_eq!(atoms.str(s), "a");
    let class = ast.get::<ClassDefinition>(items[2]);
    let body = ast.get::<StatementList>(class.statements.unwrap());
    let tags: Vec<_> = body
        .items
        .iter()
        .map(|i| ast[i.unwrap()].tag().java_class())
        .collect();
    assert_eq!(
        tags,
        [
            "VariableDefinitionNode",
            "FunctionDefinitionNode",
            "FunctionDefinitionNode"
        ]
    );
}

#[test]
fn empty_class_body_gets_an_empty_list() {
    let p = clean("class A {}", plain());
    let class = p.ast.get::<ClassDefinition>(p.items()[1]);
    let body = p.ast.get::<StatementList>(class.statements.unwrap());
    assert!(body.items.is_empty());
}

#[test]
fn nested_class_is_an_error() {
    let p = parse("class A { class B {} }", plain());
    assert_eq!(p.codes(), [ErrorCode::InvalidClassNesting]);
}

#[test]
fn interface_definition() {
    let p = clean("interface I extends J, K { function f():void; }", plain());
    let i = p.items()[1];
    assert_eq!(p.ast[i].tag().java_class(), "InterfaceDefinitionNode");
    let def = p.ast.get::<ClassDefinition>(i);
    assert_eq!(p.name(def.name), "I");
    assert_eq!(p.ast.get::<List>(def.interfaces.unwrap()).items.len(), 2);
}

#[test]
fn namespace_and_config_namespace_definitions() {
    let src = "namespace ns1;\nnamespace ns2 = \"http://x\";\nconfig namespace FOO;\nFOO::bar var y;\nFOO::bar { var z; }\nCONFIG::debug function g() {}";
    let p = clean(src, plain());
    let items = p.items();
    assert_eq!(
        p.tags(&items),
        [
            "ConfigNamespaceDefinitionNode",
            "NamespaceDefinitionNode",
            "NamespaceDefinitionNode",
            "ConfigNamespaceDefinitionNode",
            "VariableDefinitionNode",
            "StatementListNode",
            "FunctionDefinitionNode",
        ]
    );
    assert!(p.ast.get::<NamespaceDefinition>(items[1]).value.is_none());
    assert!(p.ast.get::<NamespaceDefinition>(items[2]).value.is_some());
    // The config namespace definition drops its attribute list.
    assert!(
        p.ast
            .get::<NamespaceDefinition>(items[3])
            .def
            .attrs
            .is_none()
    );
    // `FOO::bar` is a configuration name: its block keeps the attributes
    // (it may be compiled out) and is not flattened.
    let block = p.ast.get::<StatementList>(items[5]);
    assert!(block.config_attrs.is_some());
    assert_eq!(block.items.len(), 1);
    // `FOO::bar var y`: the attribute list holds the config name.
    let attrs = p.ast.get::<VariableDefinition>(items[4]).def.attrs.unwrap();
    let attr = p.ast.get::<AttributeList>(attrs).items[0];
    assert!(query::is_configuration_name(&p.ast, attr));
}

#[test]
fn nested_blocks_are_flattened_into_the_directive_list() {
    // `{ var a; } var b;`: parseDirectives splices the block's items.
    let p = clean("{ var a; var c; } var b;", plain());
    assert_eq!(
        p.tags(&p.items()),
        [
            "ConfigNamespaceDefinitionNode",
            "VariableDefinitionNode",
            "VariableDefinitionNode",
            "VariableDefinitionNode",
        ]
    );
}

#[test]
fn attribute_errors_outside_classes() {
    let p = parse(
        "private var a;\nstatic function f() {}\nprotected var c;",
        plain(),
    );
    // `ctx.error(node.pos(), …)`, at the attribute's position.
    assert_eq!(
        p.host.factory_errors,
        [
            (0, ErrorCode::InvalidPrivate),
            (15, ErrorCode::InvalidStatic),
            (38, ErrorCode::InvalidProtected)
        ]
    );
}

#[test]
fn public_and_internal_depend_on_the_block_kind() {
    // Package level: both allowed; class level: no checks at all.
    clean(
        "package { public class A { internal var x; public var y; } internal class B {} }",
        plain(),
    );
    // Top level (EMPTY): `public` is an error, `internal` is not.
    let p = parse("public var x;\ninternal var y;", plain());
    assert_eq!(p.host.factory_errors, [(0, ErrorCode::InvalidPublic)]);
    // Function bodies push FUNCTION (Parser.java:1680).
    let p = parse(
        "package { function f() { internal var x; public var y; } }",
        plain(),
    );
    assert_eq!(
        p.host.factory_errors,
        [
            (25, ErrorCode::InvalidInternal),
            (41, ErrorCode::InvalidPublic)
        ]
    );
    // An attribute keyword with nothing to annotate.
    // The error recovery stops at the ';', the directive is null, so
    // parseDirectives ends and parseBlock finds ';' instead of '}'.
    let p = parse("package { public public; }", plain());
    assert_eq!(
        p.codes(),
        [
            ErrorCode::ParserExpectingAnnotatableDirectiveAfterAttributes,
            ErrorCode::ParserExpectedToken
        ]
    );
}

#[test]
fn attributes_on_package_are_an_error() {
    let p = parse("public package {}", plain());
    assert_eq!(p.codes(), [ErrorCode::AttributesOnPackage]);
}

#[test]
fn nested_package_is_reported() {
    let p = parse("package a { package b {} }", plain());
    let codes = p.codes();
    assert!(codes.contains(&ErrorCode::NestedPackage), "{codes:?}");
}

#[test]
fn metadata_before_definitions() {
    let src = "package p {\n[Event(name=\"x\")]\npublic class A {}\n}";
    let p = clean(src, plain());
    let items = p.items();
    assert_eq!(
        p.tags(&items),
        [
            "ConfigNamespaceDefinitionNode",
            "PackageDefinitionNode",
            "MetaDataNode",
            "ClassDefinitionNode",
            "PackageDefinitionNode",
        ]
    );
    // Attached by NodeFactory.statementList.
    assert_eq!(p.ast.get::<MetaData>(items[2]).def, Some(items[3]));
    check_dump(
        &dump(&p.ast, &p.atoms, items[2]),
        r#"
        MetaDataNode@12
          LiteralArrayNode@12
            ArgumentListNode@13
              MemberExpressionNode@13
                CallExpressionNode@13 mode=Empty
                  IdentifierNode@13 "Event"
                  ArgumentListNode@19
                    MemberExpressionNode@19
                      SetExpressionNode@24 mode=Empty
                        IdentifierNode@19 "name"
                        ArgumentListNode@24
                          LiteralStringNode@24 "x" dq
        "#,
    );
}

#[test]
fn metadata_before_a_package_is_an_error() {
    // QUIRK: parseProgram's loop only starts on `package` or a doc comment,
    // so `[M] package` reaches the statement grammar (Parser.java:6427).
    let p = parse("[M]\npackage p {}", plain());
    assert!(!p.codes().is_empty());
}

#[test]
fn import_directives() {
    let p = clean("import a.b.C;\nimport a.*;", plain());
    let items = p.items();
    assert_eq!(
        p.tags(&items),
        [
            "ConfigNamespaceDefinitionNode",
            "ImportDirectiveNode",
            "ImportDirectiveNode",
        ]
    );
    // The import starts at the `import` keyword.
    assert_eq!(p.ast[items[1]].pos, 0);
    assert_eq!(p.ast[items[2]].pos, 14);
}

#[test]
fn use_namespace_and_default_xml_namespace() {
    let p = clean("use namespace ns;\ndefault xml namespace = \"x\";", plain());
    let items = p.items();
    assert_eq!(
        p.tags(&items),
        [
            "ConfigNamespaceDefinitionNode",
            "UseDirectiveNode",
            "DefaultXMLNamespaceNode",
            // The `default xml namespace` branch leaves the ';' to the
            // next directive.
            "EmptyStatementNode",
        ]
    );
    let p = parse("default foo namespace = \"x\";", plain());
    assert_eq!(p.codes(), [ErrorCode::ParserExpectedXMLBeforeNameSpace]);
    // `use` pragmas need es4 numerics.
    let p = parse("use precision 5;", plain());
    assert_eq!(p.codes()[0], ErrorCode::UndefinedNamespace);
}

#[test]
fn config_values_are_parsed_without_positions_and_prepended() {
    let opts = ParseOptions {
        config_var_code: Some("CONFIG const debug = true;".to_owned()),
        ..plain()
    };
    let p = clean("var x;", opts);
    let items = p.items();
    assert_eq!(
        p.tags(&items),
        [
            "ConfigNamespaceDefinitionNode",
            "VariableDefinitionNode",
            "VariableDefinitionNode",
        ]
    );
    // The config definition has no source position.
    assert_eq!(p.ast[items[1]].pos, 0);
    // The program's own definition is still positioned against the file.
    assert_eq!(p.ast[items[2]].pos, 4);
}

fn host_with(files: &[(&str, &str)]) -> Host {
    Host {
        path: Some("/src".to_owned()),
        files: files
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
        ..Host::default()
    }
}

#[test]
fn include_parses_the_file_in_a_new_context() {
    let host = host_with(&[
        (
            "/src/a.as",
            "var a; include \"sub/b.as\"; config namespace X;",
        ),
        ("/src/sub/b.as", "var b;"),
    ]);
    let p = parse_with_host("include \"a.as\"\nX::y var after;", plain(), host);
    assert!(p.host.diags.is_empty(), "{:#?}", p.host.diags);
    assert_eq!(p.host.contexts, ["/src/a.as", "/src/sub/b.as"]);
    assert!(p.host.include_paths.is_empty());
    assert_eq!(p.host.path.as_deref(), Some("/src"));
    // Inputs are handed over innermost first.
    let inputs: Vec<_> = p.host.inputs.iter().map(|(_, o)| o.as_str()).collect();
    assert_eq!(inputs, ["/src/sub/b.as", "/src/a.as"]);

    // NodeFactory.statementList splices included programs between two
    // occurrences of the directive.
    let items = p.items();
    assert_eq!(
        p.tags(&items),
        [
            "ConfigNamespaceDefinitionNode",
            "IncludeDirectiveNode",
            "VariableDefinitionNode",
            "IncludeDirectiveNode",
            "VariableDefinitionNode",
            "IncludeDirectiveNode",
            "ConfigNamespaceDefinitionNode",
            "IncludeDirectiveNode",
            "VariableDefinitionNode",
        ]
    );
    let inc = p.ast.get::<IncludeDirective>(items[1]);
    assert_eq!(inc.cx, FileId::from_index(1));
    assert_eq!(p.ast[items[2]].file, FileId::from_index(1));
    // The included file's config namespace is visible to the includer
    // (shared config_namespaces stack): `X::y` is a configuration name.
    let attrs = p.ast.get::<VariableDefinition>(items[8]).def.attrs.unwrap();
    let attr = p.ast.get::<AttributeList>(attrs).items[0];
    assert!(query::is_configuration_name(&p.ast, attr));
    // After the include the factory's context is the including file again.
    assert_eq!(p.ast[items[8]].file, FileId::from_index(0));
}

#[test]
fn include_errors() {
    // A failed include returns `null`, which ends parseDirectives (Java
    // too): the rest of the file is not parsed, and with an error already
    // reported `match(EOS)` stays silent.
    let p = parse_with_host("include \"missing.as\";\nvar x;", plain(), host_with(&[]));
    assert_eq!(p.codes(), [ErrorCode::ParserUnableToOpenFile]);
    assert!(p.host.diags[0].message.contains("/src/missing.as"));
    assert_eq!(p.tags(&p.items()), ["ConfigNamespaceDefinitionNode"]);

    let host = host_with(&[("/src/self.as", "include \"self.as\";")]);
    let p = parse_with_host("include \"self.as\";", plain(), host);
    assert_eq!(p.codes(), [ErrorCode::ParserFileIncludesItself]);
    // The self-include error belongs to the included file.
    assert_eq!(p.host.diags[0].file, Some(FileId::from_index(1)));
    assert!(p.host.include_paths.is_empty());
    assert_eq!(p.host.path.as_deref(), Some("/src"));
}

#[test]
fn include_without_host_is_unported() {
    #[derive(Default)]
    struct NoIncludes(Host);
    impl FactoryHost for NoIncludes {
        fn error(&mut self, pos: i32, code: ErrorCode) {
            self.0.error(pos, code);
        }
        fn parser_error(&mut self, code: ErrorCode) {
            self.0.parser_error(code);
        }
        fn as3_reference(&mut self, name: Atom) -> RefId {
            self.0.as3_reference(name)
        }
        fn report_diagnostic(&mut self, d: Diagnostic) {
            self.0.report_diagnostic(d);
        }
        fn error_count(&self) -> u32 {
            self.0.error_count()
        }
    }
    let mut ast = Ast::new();
    let mut atoms = Interner::new();
    ast.nf.set_context(FileId::from_index(0));
    let env = env();
    let mut host = NoIncludes::default();
    {
        let mut p = Parser::new(
            &mut ast,
            &mut atoms,
            &env,
            &mut host,
            InputBuffer::new("include \"x.as\";", "t.as"),
            plain(),
        );
        p.parse_program();
    }
    assert_eq!(host.0.diags.len(), 1);
    assert_eq!(host.0.diags[0].code, DiagCode::Unported);
}

#[test]
fn directive_entry_points_from_statements() {
    // parse_directive with Mode::Full (case statements) on a definition.
    let p = clean("switch (x) { case 1: var a; function f() {} }", plain());
    assert_eq!(p.tags(&p.items())[1], "SwitchStatementNode");
    let _ = Mode::Full;
}
