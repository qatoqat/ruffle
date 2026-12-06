// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Unit tests for the NodeFactory port: one test (or more) per desugaring,
//! built the way the parser calls the factory, checked against the tree
//! NodeFactory.java builds.

use super::*;
use crate::idx::Idx;

#[derive(Default)]
struct Host {
    errors: Vec<(i32, ErrorCode)>,
    parser_errors: Vec<ErrorCode>,
}

impl FactoryHost for Host {
    fn error(&mut self, pos: i32, code: ErrorCode) {
        self.errors.push((pos, code));
    }

    fn parser_error(&mut self, code: ErrorCode) {
        self.parser_errors.push(code);
    }

    fn as3_reference(&mut self, _name: Atom) -> RefId {
        RefId::from_index(0)
    }
}

struct Fx {
    ast: Ast,
    atoms: Interner,
    env: FactoryEnv,
    host: Host,
}

const NO_TYPE: usize = 1;
const NO_TYPE_TI: usize = 2;
const INT_TYPE: usize = 3;

impl Fx {
    fn new() -> Self {
        let mut ast = Ast::new();
        ast.nf.set_context(FileId::from_index(0));
        Fx {
            ast,
            atoms: Interner::new(),
            env: FactoryEnv {
                no_type: ObjId::from_index(NO_TYPE),
                no_type_ti: TypeInfoId::from_index(NO_TYPE_TI),
                int_type: ObjId::from_index(INT_TYPE),
                script_assist_parsing: false,
                es4_numerics: false,
            },
            host: Host::default(),
        }
    }

    fn nf(&mut self) -> Nf<'_> {
        Nf {
            ast: &mut self.ast,
            atoms: &mut self.atoms,
            env: &self.env,
            host: &mut self.host,
        }
    }

    fn atom(&mut self, s: &str) -> Atom {
        self.atoms.intern(s)
    }

    fn str(&self, a: Atom) -> &str {
        self.atoms.str(a)
    }

    fn ident(&mut self, name: &str, pos: i32) -> NodeId {
        let a = self.atom(name);
        self.nf().identifier(a, pos)
    }

    /// A bare name as the parser builds it: `memberExpression(null, getExpression(identifier))`.
    fn name_ref(&mut self, name: &str, pos: i32) -> NodeId {
        let id = self.ident(name, pos);
        let mut nf = self.nf();
        let get = nf.get_expression_from_ident(id, -1);
        nf.member_expression(None, get, -1)
    }

    /// `base.name`.
    fn dot(&mut self, base: NodeId, name: &str, pos: i32) -> NodeId {
        let id = self.ident(name, pos);
        let mut nf = self.nf();
        let get = nf.get_expression_from_ident(id, -1);
        nf.member_expression(Some(base), get, -1)
    }

    /// `base[index]`.
    fn index(&mut self, base: NodeId, index: NodeId) -> NodeId {
        let mut nf = self.nf();
        let get = nf.get_expression(index, -1);
        nf.indexed_member_expression(Some(base), get, -1)
    }

    fn number(&mut self, text: &str, pos: i32) -> NodeId {
        let a = self.atom(text);
        self.nf().literal_number(a, pos)
    }

    fn member(&self, id: NodeId) -> MemberExpression {
        *self.ast.get::<MemberExpression>(id)
    }

    fn sel(&self, id: NodeId) -> Selector {
        *self.ast.get::<Selector>(id)
    }

    fn items(&self, id: NodeId) -> Vec<NodeId> {
        let items = match &self.ast[id].kind {
            NodeKind::StatementList(l) => &l.items,
            NodeKind::List(l) => &l.items,
            NodeKind::ArgumentList(l) => &l.items,
            k => panic!("not a list: {:?}", k.tag()),
        };
        items.iter().map(|i| i.expect("null item")).collect()
    }

    fn tags(&self, ids: &[NodeId]) -> Vec<NodeTag> {
        ids.iter().map(|&i| self.ast.tag(i)).collect()
    }

    fn ident_name(&self, id: NodeId) -> &str {
        self.str(self.ast.get::<Identifier>(id).name)
    }

    /// The `var name;` definition as the parser builds it.
    fn var_def(&mut self, name: &str) -> NodeId {
        let id = self.ident(name, 5);
        let mut nf = self.nf();
        let typed = nf.typed_identifier(id, None, -1);
        let binding = nf.variable_binding(None, TokenKind::Var, typed, None, -1);
        let list = nf.list(None, Some(binding), -1);
        nf.variable_definition(None, TokenKind::Var, list, -1)
    }
}

// ---------------------------------------------------------------------------
// Identifiers, member expressions, compound names

#[test]
fn identifier_flags_and_arguments() {
    let mut fx = Fx::new();
    let star = fx.ident("*", 3);
    assert!(fx.ast[star].flags.contains(NodeFlags::IS_ANY));
    assert_eq!(fx.ast[star].pos, 3);
    let x = fx.ident("x", -1);
    assert!(!fx.ast[x].flags.contains(NodeFlags::IS_ANY));
    assert_eq!(fx.ast[x].pos, 0);

    assert!(!fx.ast.nf.has_arguments);
    fx.ident("arguments", 1);
    assert!(fx.ast.nf.has_arguments);

    // identifier(IdentifierNode, pos) keeps the qualifier and the attr flag.
    let ns = fx.ident("ns", 1);
    let n = fx.atom("n");
    let q = fx.nf().qualified_identifier(Some(ns), n, 7);
    fx.ast[q].flags.insert(NodeFlags::IS_ATTR);
    let copy = fx.nf().identifier_from_ident(q, 9);
    assert_eq!(fx.ast.tag(copy), NodeTag::QualifiedIdentifier);
    assert_eq!(fx.ast.get::<QualifiedIdentifier>(copy).qualifier, Some(ns));
    assert!(fx.ast[copy].flags.contains(NodeFlags::IS_ATTR));
    assert_eq!(fx.ast[copy].pos, 9);
}

#[test]
fn bare_name_member_expression() {
    let mut fx = Fx::new();
    let m = fx.name_ref("a", 4);
    let MemberExpression { base, selector, .. } = fx.member(m);
    assert_eq!(base, None);
    assert_eq!(fx.ast.tag(selector), NodeTag::GetExpression);
    assert_eq!(fx.sel(selector).mode, SelMode::Empty);
    assert!(!fx.sel(selector).is_package);
    assert_eq!(fx.ast[m].pos, 4, "member takes the selector's position");

    // An identifier base is wrapped into a member expression.
    let b = fx.ident("b", 2);
    let c = fx.ident("c", 6);
    let mut nf = fx.nf();
    let get = nf.get_expression_from_ident(c, -1);
    let bc = nf.member_expression(Some(b), get, -1);
    let base = fx.member(bc).base.unwrap();
    assert_eq!(fx.ast.tag(base), NodeTag::MemberExpression);
    assert_eq!(fx.sel(fx.member(base).selector).mode, SelMode::Empty);
    assert_eq!(
        fx.sel(get).mode,
        SelMode::Dot,
        "a selector with a base keeps DOT"
    );
}

#[test]
fn compound_package_names_are_translated() {
    let mut fx = Fx::new();
    // `package flash.display` (or an import) registers the compound name.
    let flash = fx.ident("flash", 0);
    let display = fx.ident("display", 6);
    let mut nf = fx.nf();
    let ids = nf.package_identifiers(None, flash, false, -1);
    let ids = nf.package_identifiers(Some(ids), display, false, -1);
    nf.package_name_from_ids(ids, -1);
    let compound = fx.atom("flash.display");
    assert!(fx.ast.nf.compound_names.contains(&compound));

    // `flash.display` becomes one package identifier "flash.display".
    let flash = fx.name_ref("flash", 10);
    let fd = fx.dot(flash, "display", 16);
    let MemberExpression { base, selector, .. } = fx.member(fd);
    assert_eq!(base, None);
    let sel = fx.sel(selector);
    assert_eq!(sel.mode, SelMode::Empty);
    assert!(sel.is_package);
    assert_eq!(fx.ident_name(sel.expr.unwrap()), "flash.display");
    assert_eq!(fx.ast[sel.expr.unwrap()].pos, 16);

    // `flash.display.Sprite` becomes `"flash.display"::Sprite`.
    let fds = fx.dot(fd, "Sprite", 24);
    let MemberExpression { base, selector, .. } = fx.member(fds);
    assert_eq!(base, None);
    let q = fx.sel(selector).expr.unwrap();
    assert_eq!(fx.ident_name(q), "Sprite");
    let qualifier = fx.ast.get::<QualifiedIdentifier>(q).qualifier.unwrap();
    let lit = *fx.ast.get::<LiteralString>(qualifier);
    assert_eq!(fx.str(lit.value), "flash.display");
    assert_eq!(lit.delimiter, Delimiter::Other);
    assert!(!fx.sel(selector).is_package);

    // A non-package dotted name is left alone.
    let a = fx.name_ref("a", 0);
    let ab = fx.dot(a, "b", 2);
    assert_eq!(fx.member(ab).base, Some(a));
}

// ---------------------------------------------------------------------------
// Assignments

#[test]
fn compound_assignment_shares_the_target() {
    let mut fx = Fx::new();
    let a = fx.name_ref("a", 0);
    let ab = fx.dot(a, "b", 2);
    let get_b = fx.member(ab).selector;
    let b_ident = fx.sel(get_b).expr.unwrap();
    let c = fx.name_ref("c", 7);

    let node = fx
        .nf()
        .assignment_expression(ab, TokenKind::PlusAssign, c, -1);
    // a.b = a.b + c, with `a` and `b` aliased (PORTING.md A9).
    let MemberExpression { base, selector, .. } = fx.member(node);
    assert_eq!(base, Some(a));
    let set = fx.ast.get::<SetExpression>(selector).clone();
    assert_eq!(set.sel.expr, Some(b_ident));
    assert!(!set.is_constinit);
    let args = fx.items(set.args.unwrap());
    let bin = *fx.ast.get::<BinaryExpression>(args[0]);
    assert_eq!(bin.op, TokenKind::Plus);
    assert_eq!(bin.lhs, ab);
    assert_eq!(bin.rhs, c);
    assert_eq!(fx.ast[node].pos, 2, "position of the lhs");
    // The set expression takes the rhs position, and the rhs (the binary
    // expression) has the lhs position.
    assert_eq!(fx.ast[selector].pos, 2);

    // A plain `a.b = c`: the set expression is at `c`.
    let a = fx.name_ref("a", 0);
    let ab = fx.dot(a, "b", 2);
    let c = fx.name_ref("c", 7);
    let node = fx.nf().assignment_expression(ab, TokenKind::Assign, c, -1);
    let selector = fx.member(node).selector;
    assert_eq!(
        fx.items(fx.ast.get::<SetExpression>(selector).args.unwrap()),
        vec![c]
    );
    assert_eq!(fx.ast[selector].pos, 7);
}

#[test]
fn compound_assignment_operators() {
    let pairs = [
        (TokenKind::MultAssign, TokenKind::Mult),
        (TokenKind::DivAssign, TokenKind::Div),
        (TokenKind::ModulusAssign, TokenKind::Modulus),
        (TokenKind::MinusAssign, TokenKind::Minus),
        (TokenKind::LeftShiftAssign, TokenKind::LeftShift),
        (TokenKind::RightShiftAssign, TokenKind::RightShift),
        (
            TokenKind::UnsignedRightShiftAssign,
            TokenKind::UnsignedRightShift,
        ),
        (TokenKind::BitwiseAndAssign, TokenKind::BitwiseAnd),
        (TokenKind::BitwiseXorAssign, TokenKind::BitwiseXor),
        (TokenKind::BitwiseOrAssign, TokenKind::BitwiseOr),
        (TokenKind::LogicalAndAssign, TokenKind::LogicalAnd),
        (TokenKind::LogicalXorAssign, TokenKind::LogicalXor),
        (TokenKind::LogicalOrAssign, TokenKind::LogicalOr),
    ];
    for (assign, op) in pairs {
        let mut fx = Fx::new();
        let x = fx.name_ref("x", 0);
        // Parentheses `(x) op= 1` are stripped first.
        let paren = fx.nf().list(None, Some(x), -1);
        let one = fx.number("1", 5);
        let node = fx.nf().assignment_expression(paren, assign, one, -1);
        let set = fx.member(node).selector;
        let args = fx.items(fx.ast.get::<SetExpression>(set).args.unwrap());
        let bin = *fx.ast.get::<BinaryExpression>(args[0]);
        assert_eq!(bin.op, op, "{assign:?}");
        assert_eq!(bin.lhs, x, "{assign:?}: parentheses stripped");
    }
}

#[test]
fn const_assignment_to_plain_identifier() {
    let mut fx = Fx::new();
    let n = fx.atom("k");
    let q = fx.nf().qualified_identifier(None, n, 3);
    let one = fx.number("1", 8);
    let node = fx.nf().assignment_expression(q, TokenKind::Const, one, -1);
    let MemberExpression { base, selector, .. } = fx.member(node);
    assert_eq!(base, None);
    let set = fx.ast.get::<SetExpression>(selector).clone();
    assert!(set.is_constinit);
    assert_eq!(set.sel.expr, Some(q));
    assert_eq!(set.sel.mode, SelMode::Empty);
    assert_eq!(fx.items(set.args.unwrap()), vec![one]);
}

#[test]
fn indexed_compound_assignment_with_side_effect_uses_a_register() {
    let mut fx = Fx::new();
    let a = fx.name_ref("a", 0);
    let i = fx.name_ref("i", 2);
    let i_inc = fx.nf().postfix_expression(TokenKind::PlusPlus, i, 3);
    let target = fx.index(a, i_inc);
    let get = fx.member(target).selector;
    assert_eq!(fx.sel(get).mode, SelMode::LeftBracket);

    let one = fx.number("1", 10);
    let node = fx
        .nf()
        .assignment_expression(target, TokenKind::PlusAssign, one, -1);

    let MemberExpression { base, selector, .. } = fx.member(node);
    assert_eq!(base, Some(a));
    let set = fx.ast.get::<SetExpression>(selector).clone();
    assert_eq!(set.sel.mode, SelMode::LeftBracket);
    // set target: (store reg <- i++, load reg)
    let pair = fx.items(set.sel.expr.unwrap());
    assert_eq!(
        fx.tags(&pair),
        vec![NodeTag::StoreRegister, NodeTag::LoadRegister]
    );
    let store = *fx.ast.get::<StoreRegister>(pair[0]);
    let load = *fx.ast.get::<LoadRegister>(pair[1]);
    assert_eq!(store.expr, i_inc);
    assert_eq!(store.reg, load.reg);
    assert_eq!(store.r#type, Some(ObjId::from_index(NO_TYPE)));
    assert_eq!(fx.ast.get::<Register>(store.reg).index, -1);
    // The get used by the binary expression now loads the same register.
    let get_expr = fx.sel(get).expr.unwrap();
    assert_eq!(fx.ast.get::<LoadRegister>(get_expr).reg, store.reg);
    let args = fx.items(set.args.unwrap());
    assert_eq!(fx.ast.get::<BinaryExpression>(args[0]).lhs, target);
}

#[test]
fn indexed_assignment_without_side_effect() {
    let mut fx = Fx::new();
    let a = fx.name_ref("a", 0);
    let i = fx.name_ref("i", 2);
    let target = fx.index(a, i);
    let v = fx.number("2", 7);
    let node = fx
        .nf()
        .assignment_expression(target, TokenKind::Assign, v, -1);
    let set = fx
        .ast
        .get::<SetExpression>(fx.member(node).selector)
        .clone();
    assert_eq!(set.sel.expr, Some(i));
    assert_eq!(set.sel.mode, SelMode::LeftBracket);
}

#[test]
fn assignment_to_a_call_is_an_error_node() {
    let mut fx = Fx::new();
    let f = fx.name_ref("f", 0);
    let call = fx.nf().call_expression(f, None, -1);
    let one = fx.number("1", 6);
    let node = fx
        .nf()
        .assignment_expression(call, TokenKind::Assign, one, 4);
    let err = *fx.ast.get::<ParseError>(node);
    assert_eq!(err.error_code, ErrorCode::AssignmentTargetNotRefVal as i32);
    assert_eq!(fx.ast[node].pos, 4);
}

// ---------------------------------------------------------------------------
// Calls, new, apply

#[test]
fn call_and_new_rewrite_the_selector_in_place() {
    let mut fx = Fx::new();
    let f = fx.name_ref("f", 3);
    let get = fx.member(f).selector;
    let f_ident = fx.sel(get).expr;
    let x = fx.name_ref("x", 5);
    let args = fx.nf().argument_list(None, Some(x), -1);
    let call = fx.nf().call_expression(f, Some(args), -1);
    assert_eq!(call, f, "the member expression is reused");
    let sel = fx.member(f).selector;
    let c = *fx.ast.get::<CallExpression>(sel);
    assert_eq!(c.sel.expr, f_ident);
    assert_eq!(c.sel.mode, SelMode::Empty);
    assert!(!c.sel.flags.contains(SelFlags::RVALUE));
    assert!(!c.is_new);

    let new = fx.nf().new_expression(call, -1);
    assert_eq!(new, f);
    assert!(fx.ast.get::<CallExpression>(sel).is_new);

    // A call of a non-member is an rvalue call node.
    let lit = fx.number("1", 0);
    let c2 = fx.nf().call_expression(lit, None, -1);
    let c2p = *fx.ast.get::<CallExpression>(c2);
    assert!(c2p.sel.flags.contains(SelFlags::RVALUE));
    assert_eq!(c2p.sel.expr, Some(lit));
}

#[test]
fn argument_and_list_wrap_identifiers() {
    let mut fx = Fx::new();
    let x = fx.ident("x", 4);
    let args = fx.nf().argument_list(None, Some(x), -1);
    let items = fx.items(args);
    assert_eq!(fx.ast.tag(items[0]), NodeTag::MemberExpression);
    assert_eq!(fx.ast[args].pos, 4);
    let y = fx.ident("y", 6);
    let list = fx.nf().list(None, Some(y), -1);
    let item = fx.items(list)[0];
    assert_eq!(fx.ast.tag(item), NodeTag::MemberExpression);
    assert_eq!(
        fx.ast[list].pos, 6,
        "a list reports its last item's position"
    );
}

#[test]
fn apply_type_expr_forms() {
    let mut fx = Fx::new();
    let vector = fx.name_ref("Vector", 0);
    let int = fx.name_ref("int", 8);
    let targs = fx.nf().list(None, Some(int), -1);
    let applied = fx.nf().apply_type_expr(vector, Some(targs), -1);
    assert_eq!(applied, vector);
    let sel = fx.member(vector).selector;
    assert_eq!(fx.ast.get::<ApplyTypeExpr>(sel).type_args, Some(targs));
    assert_eq!(fx.sel(sel).mode, SelMode::Empty);

    // On something that is neither a member nor an identifier: an error
    // node whose argument is Java's `toString()`.
    let lit = fx.number("3", 0);
    let err = fx.nf().apply_type_expr(lit, Some(targs), 12);
    let e = *fx.ast.get::<ParseError>(err);
    assert_eq!(
        e.error_code,
        ErrorCode::ParserKeywordInsteadOfTypeExpr as i32
    );
    assert_eq!(fx.str(e.error_arg), "LiteralNumber");
    assert_eq!(fx.ast[err].pos, 12);
    let this = fx.nf().this_expression(0);
    let err = fx.nf().apply_type_expr(this, None, 0);
    assert_eq!(
        fx.str(fx.ast.get::<ParseError>(err).error_arg),
        "ThisExpression"
    );
}

// ---------------------------------------------------------------------------
// Unary, postfix, delete

#[test]
fn postfix_increment_keeps_the_bracket_mode() {
    let mut fx = Fx::new();
    let a = fx.name_ref("a", 0);
    let i = fx.name_ref("i", 2);
    let target = fx.index(a, i);
    let node = fx.nf().postfix_expression(TokenKind::PlusPlus, target, 9);
    let MemberExpression { base, selector, .. } = fx.member(node);
    assert_ne!(node, target, "a new member expression");
    assert_eq!(base, Some(a));
    let inc = *fx.ast.get::<Increment>(selector);
    assert!(inc.is_postfix);
    assert_eq!(inc.op, TokenKind::PlusPlus);
    assert_eq!(inc.sel.mode, SelMode::LeftBracket);
    assert_eq!(inc.sel.expr, Some(i));
    assert_eq!(fx.ast[selector].pos, 9);
    // The old member's selector was replaced in place (PORTING.md A12).
    assert_eq!(fx.member(target).selector, selector);

    // In a parenthesized list, the last item is the target.
    let b = fx.name_ref("b", 20);
    let paren = fx.nf().list(None, Some(b), -1);
    let node = fx.nf().postfix_expression(TokenKind::MinusMinus, paren, 21);
    assert_eq!(fx.ast.tag(fx.member(node).selector), NodeTag::Increment);

    // Not a reference: an error node at the operand's position.
    let lit = fx.number("1", 30);
    let node = fx.nf().postfix_expression(TokenKind::PlusPlus, lit, 31);
    assert_eq!(
        fx.ast.get::<ParseError>(node).error_code,
        ErrorCode::IncrementOperatorNotAReference as i32
    );
    assert_eq!(fx.ast[node].pos, 30);
}

#[test]
fn prefix_increment_quirks() {
    let mut fx = Fx::new();
    let a = fx.name_ref("a", 0);
    let i = fx.name_ref("i", 2);
    let target = fx.index(a, i);
    let node = fx.nf().unary_expression(TokenKind::PlusPlus, target, 1);
    let selector = fx.member(node).selector;
    let inc = *fx.ast.get::<Increment>(selector);
    assert!(!inc.is_postfix);
    // QUIRK: the bracket mode is not copied for prefix increments.
    assert_eq!(inc.sel.mode, SelMode::Dot);

    // `++(a, b)`: Java passes (code, pos) to error(pos, code).
    let b = fx.name_ref("b", 0);
    let c = fx.name_ref("c", 0);
    let mut nf = fx.nf();
    let list = nf.list(None, Some(b), -1);
    let list = nf.list(Some(list), Some(c), -1);
    let node = nf.unary_expression(TokenKind::PlusPlus, list, 42);
    let e = *fx.ast.get::<ParseError>(node);
    assert_eq!(e.error_code, 42);
    assert_eq!(fx.ast[node].pos, ErrorCode::InvalidIncrementOperand as u32);
    let node = fx.nf().unary_expression(TokenKind::MinusMinus, list, 43);
    assert_eq!(fx.ast[node].pos, ErrorCode::InvalidDecrementOperand as u32);

    // `++((x))` unwraps single-item lists.
    let x = fx.name_ref("x", 0);
    let mut nf = fx.nf();
    let inner = nf.list(None, Some(x), -1);
    let outer = nf.list(None, Some(inner), -1);
    let node = nf.unary_expression(TokenKind::MinusMinus, outer, 1);
    assert_eq!(fx.ast.tag(fx.member(node).selector), NodeTag::Increment);
}

#[test]
fn unary_literals_and_delete() {
    let mut fx = Fx::new();
    let five = fx.number("5", 1);
    let node = fx.nf().unary_expression(TokenKind::Minus, five, 0);
    assert_eq!(node, five);
    assert_eq!(fx.str(fx.ast.get::<LiteralNumber>(five).value), "-5");
    let node = fx.nf().unary_expression(TokenKind::Plus, five, 0);
    assert_eq!(node, five);
    assert_eq!(fx.str(fx.ast.get::<LiteralNumber>(five).value), "-5");

    let x = fx.name_ref("x", 3);
    let node = fx.nf().unary_expression(TokenKind::Not, x, 2);
    let u = *fx.ast.get::<UnaryExpression>(node);
    assert_eq!((u.op, u.expr), (TokenKind::Not, x));

    let a = fx.name_ref("a", 0);
    let ab = fx.dot(a, "b", 2);
    let node = fx.nf().unary_expression(TokenKind::Delete, ab, -1);
    let del = *fx.ast.get::<DeleteExpression>(fx.member(node).selector);
    assert_eq!(del.op, TokenKind::Delete);
    assert_eq!(del.sel.mode, SelMode::Dot);
    assert_eq!(fx.member(node).base, Some(a));

    let lit = fx.number("1", 7);
    let node = fx.nf().unary_expression(TokenKind::Delete, lit, -1);
    assert_eq!(fx.ast.get::<DeleteExpression>(node).sel.expr, Some(lit));
    assert_eq!(fx.ast[node].pos, 7);
}

// ---------------------------------------------------------------------------
// Loops

#[test]
fn for_in_with_var_desugaring() {
    let mut fx = Fx::new();
    let vard = fx.var_def("x");
    let binding = fx.items(fx.ast.get::<VariableDefinition>(vard).list)[0];
    let typed = fx.ast.get::<VariableBinding>(binding).variable;
    let x = fx.ast.get::<TypedIdentifier>(typed).identifier;
    let o = fx.name_ref("o", 14);
    let y = fx.name_ref("y", 20);
    let body = fx.nf().expression_statement(y, -1);

    let node = fx.nf().for_in_statement(false, vard, o, Some(body), 10);

    // { var x; for (…) {…} } marked as a loop
    let outer = fx.items(node);
    assert!(fx.ast.get::<StatementList>(node).is_loop);
    assert_eq!(outer[0], vard);
    let f = *fx.ast.get::<ForStatement>(outer[1]);
    assert!(f.is_forin);
    assert_eq!(fx.ast[outer[1]].pos, 10);
    assert_eq!(f.increment, None);

    // init: (ndx = 0, obj = o coerced to *)
    let init = fx.items(f.initialize.unwrap());
    let ndx = *fx.ast.get::<StoreRegister>(init[0]);
    let obj = *fx.ast.get::<StoreRegister>(init[1]);
    assert_eq!(fx.str(fx.ast.get::<LiteralNumber>(ndx.expr).value), "0");
    assert_eq!(ndx.r#type, Some(ObjId::from_index(INT_TYPE)));
    assert_eq!(obj.r#type, Some(ObjId::from_index(NO_TYPE)));
    let co = *fx.ast.get::<Coerce>(obj.expr);
    assert_eq!(co.expr, o);
    assert_eq!(co.actual, None);
    assert_eq!(co.expected, Some(TypeInfoId::from_index(NO_TYPE_TI)));
    assert!(co.is_explicit);

    // test: hasnext(obj, ndx), registers shared (PORTING.md A11)
    let hn = *fx.ast.get::<HasNext>(f.test.unwrap());
    assert_eq!(hn.object_register, obj.reg);
    assert_eq!(hn.index_register, ndx.reg);

    // body: { x = obj.[[NextName]](ndx); { y; } }
    let stmt = f.statement.unwrap();
    assert!(fx.ast.get::<StatementList>(stmt).is_loop);
    let stmts = fx.items(stmt);
    assert_eq!(stmts.len(), 2);
    assert_eq!(fx.items(stmts[1]), vec![body]);
    let assign = fx.ast.get::<ExpressionStatement>(stmts[0]).expr;
    let set = fx
        .ast
        .get::<SetExpression>(fx.member(assign).selector)
        .clone();
    assert_eq!(
        set.sel.expr,
        Some(x),
        "the binding's identifier is the target (A10)"
    );
    let next = fx.items(set.args.unwrap())[0];
    let MemberExpression { base, selector, .. } = fx.member(next);
    assert_eq!(fx.ast.get::<LoadRegister>(base.unwrap()).reg, obj.reg);
    let inv = *fx.ast.get::<Invoke>(selector);
    assert_eq!(fx.str(inv.name), "[[NextName]]");
    assert_eq!(fx.ast[selector].pos, 5, "[[NextName]] is at the variable");
    let arg = fx.items(inv.args.unwrap())[0];
    assert_eq!(fx.ast.get::<LoadRegister>(arg).reg, ndx.reg);
    assert_eq!(
        fx.ast.get::<LoadRegister>(arg).r#type,
        Some(ObjId::from_index(INT_TYPE))
    );
}

#[test]
fn for_each_in_list_target() {
    let mut fx = Fx::new();
    let x = fx.name_ref("x", 4);
    let target = fx.nf().list(None, Some(x), -1);
    let o = fx.name_ref("o", 9);
    let body = fx.nf().empty_statement();
    let node = fx.nf().for_in_statement(true, target, o, Some(body), -1);

    let f = *fx.ast.get::<ForStatement>(node);
    assert_eq!(
        fx.ast[node].pos, 4,
        "pos -1 takes the loop variable's position"
    );
    let stmts = fx.items(f.statement.unwrap());
    let assign = fx.ast.get::<ExpressionStatement>(stmts[0]).expr;
    let MemberExpression { base, selector, .. } = fx.member(assign);
    assert_eq!(base, None);
    let set = fx.ast.get::<SetExpression>(selector).clone();
    let x_ident = fx.sel(fx.member(x).selector).expr;
    assert_eq!(set.sel.expr, x_ident);
    let next = fx.items(set.args.unwrap())[0];
    let inv = fx.member(next).selector;
    assert_eq!(fx.str(fx.ast.get::<Invoke>(inv).name), "[[NextValue]]");
}

#[test]
fn for_statement_hoists_its_var_definition() {
    let mut fx = Fx::new();
    let vard = fx.var_def("i");
    let y = fx.name_ref("y", 3);
    let body = fx.nf().expression_statement(y, -1);
    let node = fx
        .nf()
        .for_statement(Some(vard), None, None, Some(body), false, 1);
    assert!(fx.ast.get::<StatementList>(node).is_loop);
    let items = fx.items(node);
    assert_eq!(items[0], vard);
    let f = *fx.ast.get::<ForStatement>(items[1]);
    assert_eq!(f.initialize, None);
    let body_list = f.statement.unwrap();
    assert_eq!(fx.items(body_list), vec![body]);
    // With a hoisted definition only the outer list is marked.
    assert!(!fx.ast.get::<StatementList>(body_list).is_loop);

    // Without a definition the body list is the loop.
    let node = fx
        .nf()
        .for_statement(None, None, None, Some(body), false, 1);
    let body_list = fx.ast.get::<ForStatement>(node).statement.unwrap();
    assert!(fx.ast.get::<StatementList>(body_list).is_loop);
}

#[test]
fn loop_bodies_are_statement_lists() {
    let mut fx = Fx::new();
    let c = fx.name_ref("c", 0);
    let s = fx.nf().break_statement(None, 4);
    let w = fx.nf().while_statement(Some(c), Some(s), -1);
    let st = fx.ast.get::<WhileStatement>(w).statement.unwrap();
    assert_eq!(fx.items(st), vec![s]);
    let d = fx.nf().do_statement(Some(s), Some(c), -1);
    let st = fx.ast.get::<DoStatement>(d).statements.unwrap();
    assert_eq!(fx.items(st), vec![s]);
    assert_eq!(fx.ast[d].pos, 4, "do takes the body's position");
    let wi = fx.nf().with_statement(Some(c), Some(s), -1);
    assert_eq!(
        fx.ast
            .tag(fx.ast.get::<WithStatement>(wi).statement.unwrap()),
        NodeTag::StatementList
    );
    let test = fx.nf().list(None, Some(c), -1);
    let i = fx.nf().if_statement(test, Some(s), Some(s), -1);
    let IfStatement {
        then_actions,
        else_actions,
        ..
    } = *fx.ast.get::<IfStatement>(i);
    assert_ne!(then_actions, else_actions, "each branch gets its own list");
    assert_eq!(fx.items(then_actions.unwrap()), vec![s]);
}

#[test]
fn labeled_block_becomes_if_true() {
    let mut fx = Fx::new();
    let label = fx.ident("out", 0);
    let s = fx.nf().break_statement(None, 4);
    let block = fx.nf().statement_list(None, Some(s), -1);
    let node = fx.nf().labeled_statement(label, Some(block), -1);
    let l = *fx.ast.get::<LabeledStatement>(node);
    assert!(!l.is_loop_label);
    let i = *fx.ast.get::<IfStatement>(l.statement.unwrap());
    assert_eq!(i.then_actions, Some(block));
    let cond = fx.items(i.condition);
    assert!(fx.ast.get::<LiteralBoolean>(cond[0]).value);

    let c = fx.name_ref("c", 0);
    let w = fx.nf().while_statement(Some(c), None, -1);
    let node = fx.nf().labeled_statement(label, Some(w), -1);
    let l = *fx.ast.get::<LabeledStatement>(node);
    assert!(l.is_loop_label);
    assert_eq!(l.statement, Some(w));

    let node = fx.nf().labeled_statement(label, None, -1);
    let empty = fx.nf().empty_statement();
    assert_eq!(fx.ast.get::<LabeledStatement>(node).statement, Some(empty));
}

#[test]
fn filter_operator_desugaring() {
    let mut fx = Fx::new();
    let xml = fx.name_ref("xml", 0);
    let cond = fx.name_ref("ok", 6);
    let node = fx.nf().filter_operator(xml, cond, 3);

    // { tmp_reg; for (…) {…}; load tmp_reg }
    let items = fx.items(node);
    assert_eq!(
        fx.tags(&items),
        vec![
            NodeTag::Register,
            NodeTag::ForStatement,
            NodeTag::LoadRegister
        ]
    );
    let tmp_reg = items[0];
    assert_eq!(fx.ast.get::<LoadRegister>(items[2]).reg, tmp_reg);
    let f = *fx.ast.get::<ForStatement>(items[1]);
    assert!(!f.is_forin);

    // init: ndx = 0, obj = [[CheckFilterOperand]](xml) as *, tmp = <>…</>
    let init = fx.items(f.initialize.unwrap());
    assert_eq!(init.len(), 3);
    let obj = *fx.ast.get::<StoreRegister>(init[1]);
    let check = fx.ast.get::<Coerce>(obj.expr).expr;
    let check = *fx.ast.get::<Invoke>(check);
    assert_eq!(fx.str(check.name), "[[CheckFilterOperand]]");
    assert_eq!(fx.items(check.args.unwrap()), vec![xml]);
    let tmp = *fx.ast.get::<StoreRegister>(init[2]);
    assert_eq!(tmp.reg, tmp_reg);
    assert!(fx.ast.get::<LiteralXml>(tmp.expr).is_xmllist);

    // body: { var = obj.[[NextValue]](ndx); with (var) if (ok) tmp[ndx] = var; }
    let body = fx.items(f.statement.unwrap());
    let incr = *fx.ast.get::<ExpressionStatement>(body[0]);
    assert!(incr.is_var_stmt);
    let var_reg = fx.ast.get::<StoreRegister>(incr.expr).reg;
    let with = *fx.ast.get::<WithStatement>(body[1]);
    assert_eq!(fx.ast.get::<LoadRegister>(with.expr.unwrap()).reg, var_reg);
    let if_node = fx.items(with.statement.unwrap())[0];
    let i = *fx.ast.get::<IfStatement>(if_node);
    assert_eq!(fx.items(i.condition), vec![cond]);
    let append = fx.items(i.then_actions.unwrap())[0];
    let append = fx.ast.get::<ExpressionStatement>(append).expr;
    let MemberExpression { base, selector, .. } = fx.member(append);
    assert_eq!(fx.ast.get::<LoadRegister>(base.unwrap()).reg, tmp_reg);
    let set = fx.ast.get::<SetExpression>(selector).clone();
    assert_eq!(set.sel.mode, SelMode::Empty);
    let arg = fx.items(set.args.unwrap())[0];
    assert_eq!(fx.ast.get::<LoadRegister>(arg).reg, var_reg);
}

// ---------------------------------------------------------------------------
// Functions

#[test]
fn function_common_internal_names_and_default_return() {
    let mut fx = Fx::new();
    let file = FileId::from_index(0);
    let mut nf = fx.nf();
    let a0 = nf.function_common(file, None, None, None, 5, Some(40));
    let a1 = nf.function_common(file, None, None, None, 6, Some(41));
    let names: Vec<_> = [a0, a1]
        .iter()
        .map(|&f| {
            fx.str(fx.ast.get::<FunctionCommon>(f).internal_name)
                .to_owned()
        })
        .collect();
    assert_eq!(names, ["anonymous$0", "anonymous$1"]);

    // An anonymous function without a body gets `{ return; }` at the mark.
    let fc = fx.ast.get::<FunctionCommon>(a0).clone();
    assert!(!fc.fn_flags.contains(FunFlags::USER_DEFINED_BODY));
    assert_eq!(fc.kind, TokenKind::Empty);
    let ret = fx.items(fc.body.unwrap())[0];
    assert_eq!(fx.ast.get::<ReturnStatement>(ret).expr, None);
    assert_eq!(fx.ast[ret].pos, 40);
    assert_eq!(fx.ast[a0].pos, 5);

    // A user body gets the return appended.
    let f = fx.ident("f", 1);
    let s = fx.nf().break_statement(None, 4);
    let body = fx.nf().statement_list(None, Some(s), -1);
    let named = fx
        .nf()
        .function_common(file, Some(f), None, Some(body), -1, Some(50));
    let fc = fx.ast.get::<FunctionCommon>(named).clone();
    assert_eq!(fx.str(fc.internal_name), "f$0");
    assert!(fc.fn_flags.contains(FunFlags::USER_DEFINED_BODY));
    assert_eq!(fc.body, Some(body));
    assert_eq!(fx.items(body).len(), 2);
    assert_eq!(fc.sem.needs_arguments, 0);

    // From an ABC import (no input): no synthetic return.
    let g = fx.ident("f", 1);
    let imported = fx.nf().function_common(file, Some(g), None, None, -1, None);
    let fc = fx.ast.get::<FunctionCommon>(imported).clone();
    assert_eq!(fx.str(fc.internal_name), "f$1");
    assert_eq!(fc.body, None);
}

#[test]
fn function_common_needs_arguments() {
    let mut fx = Fx::new();
    let file = FileId::from_index(0);
    fx.ident("arguments", 0);
    let f = fx.nf().function_common(file, None, None, None, -1, None);
    assert_eq!(
        fx.ast.get::<FunctionCommon>(f).sem.needs_arguments,
        asc_abc::consts::METHOD_ARGUMENTS
    );
    // rest overrides arguments
    let r = fx.ident("rest", 0);
    let mut nf = fx.nf();
    let p = nf.parameter(TokenKind::Var, Some(r), None, None, -1);
    let rest = nf.rest_parameter(p, 3);
    let f = nf.function_common(file, None, None, None, -1, None);
    assert_eq!(
        fx.ast.get::<FunctionCommon>(f).sem.needs_arguments,
        asc_abc::consts::METHOD_NEEDREST
    );
    let rp = *fx.ast.get::<RestParameter>(rest);
    assert_eq!(rp.parameter, p);
    assert_eq!(rp.param.identifier, Some(r));
}

#[test]
fn unnamed_rest_parameter_reports_an_error() {
    let mut fx = Fx::new();
    let r = fx.nf().rest_parameter_opt(None, 10);
    assert_eq!(r, None);
    assert!(fx.ast.nf.has_rest);
    assert_eq!(fx.host.errors, vec![(9, ErrorCode::RestParameterNotNamed)]);
}

#[test]
fn function_definition_qualifies_and_links() {
    let mut fx = Fx::new();
    let file = FileId::from_index(0);
    let public = fx.name_ref("public", 0);
    let attrs = fx.nf().attribute_list(public, None, -1);
    let f = fx.ident("f", 16);
    let mut nf = fx.nf();
    let name = nf.function_name(TokenKind::Empty, Some(f), -1);
    let fexpr = nf.function_common(file, Some(f), None, None, -1, Some(30));
    let def = nf.function_definition(file, Some(attrs), name, fexpr, -1);

    let q = fx.ast.get::<FunctionName>(name).identifier.unwrap();
    assert_ne!(q, f);
    assert_eq!(
        fx.ast.get::<QualifiedIdentifier>(q).qualifier,
        Some(attrs),
        "A7"
    );
    assert_eq!(fx.ast[q].pos, 16);
    let fc = fx.ast.get::<FunctionCommon>(fexpr).clone();
    assert_eq!(fc.identifier, q);
    assert!(fc.fn_flags.contains(FunFlags::IS_FUNDEF));
    assert_eq!(fc.def, Some(def));
    let d = *fx.ast.get::<FunctionDefinition>(def);
    assert_eq!(d.def.attrs, Some(attrs));
    assert_eq!(d.version, -1);
    assert_eq!(fx.ast[def].pos, 16);
}

// ---------------------------------------------------------------------------
// Classes, packages, programs

#[test]
fn class_definitions_collect_nested_classes() {
    let mut fx = Fx::new();
    let file = FileId::from_index(0);
    let outer_name = fx.ident("Outer", 6);
    let inner_name = fx.ident("Inner", 30);
    let base = fx.name_ref("Base", 20);
    let mut nf = fx.nf();
    nf.start_class_defs();
    nf.start_class_defs();
    let inherit = nf.inheritance(Some(base), None, -1);
    let inner = nf.class_definition(file, None, inner_name, Some(inherit), None, true, -1);
    let iface_name = nf.identifier(Atom::EMPTY, 40);
    let iface = nf.interface_definition(file, None, iface_name, None, None, -1);
    let outer = nf.class_definition(file, None, outer_name, None, None, false, -1);
    assert!(fx.ast.nf.clsdefs_sets.is_empty());

    let o = fx.ast.get::<ClassDefinition>(outer).clone();
    assert_eq!(fx.ast.node_lists[o.clsdefs.unwrap()], vec![inner, iface]);
    assert!(o.is_default_nullable);
    assert_eq!(fx.ident_name(o.name), "Outer");
    assert_eq!(fx.ast.tag(o.name), NodeTag::QualifiedIdentifier);
    let i = fx.ast.get::<ClassDefinition>(inner).clone();
    assert!(i.fexprs.is_none());
    assert!(fx.ast.node_lists[i.clsdefs.unwrap()].is_empty());
    assert!(!i.is_default_nullable);
    assert_eq!(i.baseclass, Some(base));
    assert!(i.needs_prototype_ns);
    assert_eq!(fx.ast[inner].pos, 30);
    assert_eq!(fx.ast.tag(iface), NodeTag::InterfaceDefinition);
    assert!(fx.ast.get::<ClassDefinition>(iface).clsdefs.is_some());
}

#[test]
fn packages_programs_and_imports() {
    let mut fx = Fx::new();
    let file = FileId::from_index(0);
    let a = fx.ident("a", 8);
    let b = fx.ident("b", 10);
    let mut nf = fx.nf();
    let ids = nf.package_identifiers(None, a, false, -1);
    let ids = nf.package_identifiers(Some(ids), b, false, -1);
    let name = nf.package_name_from_ids(ids, -1);
    let pkg = nf.start_package(file, None, Some(name), -1);
    assert_eq!(nf.ast.nf.current_package, Some(pkg));
    // Definitions inside the package point at it.
    let v = nf.ast.alloc(file, 0, NodeKind::EmptyElement(EmptyElement));
    let list = nf.list(None, Some(v), -1);
    let vard = nf.variable_definition(None, TokenKind::Var, list, -1);
    assert_eq!(nf.ast.get::<DefCommon>(vard).pkgdef, Some(pkg));

    let finished = nf.finish_package(file, None, -1);
    assert_eq!(finished, Some(pkg));
    assert_eq!(nf.ast.nf.current_package, None);
    let stmts = nf.ast.get::<PackageDefinition>(pkg).statements.unwrap();
    assert_eq!(fx.items(stmts), vec![pkg, pkg], "start and end markers");
    assert_eq!(fx.ast[pkg].pos, 10);
    assert_eq!(fx.nf().finish_package(file, None, -1), None);

    // An import of `a.b` finds the package node.
    let a2 = fx.ident("a", 50);
    let b2 = fx.ident("b", 52);
    let mut nf = fx.nf();
    let ids = nf.package_identifiers(None, a2, false, -1);
    let ids = nf.package_identifiers(Some(ids), b2, false, -1);
    let iname = nf.package_name_from_ids(ids, -1);
    let imp = nf.import_directive(None, Some(iname), None, -1, file);
    assert_eq!(nf.ast.get::<ImportDirective>(imp).pkg_node, Some(pkg));

    // Nested packages: reported through the parser.
    let p1 = nf.start_package(file, None, None, -1);
    nf.start_package(file, None, None, -1);
    assert_eq!(fx.host.parser_errors, vec![ErrorCode::NestedPackage]);
    let p1_ids = fx
        .ast
        .get::<PackageName>(fx.ast.get::<PackageDefinition>(p1).name.unwrap())
        .id;
    assert_eq!(
        fx.ast.get::<PackageIdentifiers>(p1_ids.unwrap()).pkg_part,
        Some(Atom::EMPTY)
    );

    // The program takes every package seen so far.
    fx.ast.nf.has_unnamed_package = true;
    let prog = fx.nf().program(file, None, -1);
    let p = fx.ast.get::<Program>(prog).clone();
    assert_eq!(fx.ast.node_lists[p.pkgdefs].len(), 3);
    assert_eq!(fx.ast.node_lists[p.pkgdefs][0], pkg);
    assert!(p.has_unnamed_package);
    assert!(fx.ast.get::<StatementList>(p.statements.unwrap()).was_empty);
    assert_eq!(p.state, ProgramState::Inheritance);
    let bp = fx.nf().binary_program(file, None, -1);
    assert_eq!(fx.ast.tag(bp), NodeTag::BinaryProgram);
    assert_eq!(
        fx.ast.node_lists[fx.ast.get::<Program>(bp).pkgdefs].len(),
        3
    );
}

#[test]
fn use_directives_accumulate() {
    let mut fx = Fx::new();
    let ns = fx.name_ref("AS3", 4);
    let ns2 = fx.name_ref("ns", 9);
    let mut nf = fx.nf();
    let u1 = nf.use_directive(None, Some(ns), -1);
    let u2 = nf.use_directive(None, Some(ns2), -1);
    let stmts = fx.ast.nf.use_stmts.unwrap();
    assert_eq!(fx.items(stmts), vec![u1, u2]);
    let file = FileId::from_index(0);
    fx.nf().program(file, None, -1);
    assert_eq!(fx.ast.nf.use_stmts, None, "program() resets use_stmts");
}

#[test]
fn variable_binding_qualifies_and_tracks_package() {
    let mut fx = Fx::new();
    let x = fx.ident("x", 7);
    let mut nf = fx.nf();
    let typed = nf.typed_identifier(x, None, -1);
    let b = nf.variable_binding(None, TokenKind::Const, typed, None, -1);
    let vb = *fx.ast.get::<VariableBinding>(b);
    assert!(!vb.in_package);
    assert_eq!(vb.kind, TokenKind::Const);
    let q = fx.ast.get::<TypedIdentifier>(typed).identifier;
    assert_eq!(fx.ast.tag(q), NodeTag::QualifiedIdentifier);
    assert_eq!(fx.ast.get::<QualifiedIdentifier>(q).qualifier, None);
    assert_eq!(fx.ast[b].pos, 7);
}

// ---------------------------------------------------------------------------
// Statement lists: metadata, doc comments, includes

#[test]
fn statement_list_attaches_metadata_to_the_next_definition() {
    let mut fx = Fx::new();
    let meta = fx.nf().meta_data(None, 1);
    let list = fx.nf().statement_list(None, Some(meta), -1);
    let def = fx.var_def("x");
    fx.nf().statement_list(Some(list), Some(def), -1);
    assert_eq!(fx.items(list), vec![meta, def]);
    assert_eq!(fx.ast.get::<MetaData>(meta).def, Some(def));
    let md = fx.ast.get::<DefCommon>(def).meta_data.unwrap();
    assert_eq!(fx.items(md), vec![meta]);

    // A doc comment followed by metadata documents that metadata.
    let doc = fx.nf().doc_comment(None, 2);
    let list = fx.nf().statement_list(None, Some(doc), -1);
    let meta = fx.nf().meta_data(None, 3);
    fx.nf().statement_list(Some(list), Some(meta), -1);
    assert_eq!(fx.ast.get::<DocComment>(doc).meta_data, Some(meta));
}

#[test]
fn statement_list_default_doc_comments() {
    let mut fx = Fx::new();
    fx.ast.nf.create_default_doc_comments(true);
    let def = fx.var_def("x");
    let list = fx.nf().statement_list(None, Some(def), 4);
    let items = fx.items(list);
    assert_eq!(items.len(), 2);
    let dcn = *fx.ast.get::<DocComment>(items[0]);
    assert!(dcn.is_default);
    assert_eq!(dcn.meta.def, Some(def));
    assert_eq!(fx.ast[items[0]].pos, 4);
    assert_eq!(items[1], def);

    // With metadata in front, the default doc comment goes first in the
    // definition's metadata and last in the list.
    let meta = fx.nf().meta_data(None, 1);
    let list = fx.nf().statement_list(None, Some(meta), -1);
    let def2 = fx.var_def("y");
    fx.nf().statement_list(Some(list), Some(def2), -1);
    let items = fx.items(list);
    assert_eq!(
        fx.tags(&items),
        vec![
            NodeTag::MetaData,
            NodeTag::DocComment,
            NodeTag::VariableDefinition
        ]
    );
    let md = fx.items(fx.ast.get::<DefCommon>(def2).meta_data.unwrap());
    assert_eq!(md, vec![items[1], meta]);

    // A real doc comment in front: no default one.
    let doc = fx.nf().doc_comment(None, 1);
    let list = fx.nf().statement_list(None, Some(doc), -1);
    let def3 = fx.var_def("z");
    fx.nf().statement_list(Some(list), Some(def3), -1);
    assert_eq!(fx.items(list), vec![doc, def3]);
}

#[test]
fn statement_list_splices_includes() {
    let mut fx = Fx::new();
    let file = FileId::from_index(0);
    let included_file = FileId::from_index(1);
    let s1 = fx.nf().break_statement(None, 1);
    let s2 = fx.nf().continue_statement(None, 2);
    let mut nf = fx.nf();
    let body = nf.statement_list(None, Some(s1), -1);
    nf.statement_list(Some(body), Some(s2), -1);
    let program = nf.program(included_file, Some(body), -1);
    let spec = nf.literal_string(Atom::EMPTY, 9);
    let inc = nf.include_directive(included_file, Some(spec), Some(program), -1);
    assert_eq!(
        fx.ast[inc].file, file,
        "the directive belongs to the including file"
    );
    assert_eq!(fx.ast.get::<IncludeDirective>(inc).cx, included_file);
    assert_eq!(fx.ast[program].file, included_file);

    let first = fx.nf().statement_list(None, Some(inc), -1);
    assert_eq!(fx.items(first), vec![inc, s1, s2, inc]);
    let s0 = fx.nf().this_expression(0);
    let list = fx.nf().statement_list(None, Some(s0), -1);
    fx.nf().statement_list(Some(list), Some(inc), -1);
    assert_eq!(fx.items(list), vec![s0, inc, s1, s2, inc]);
}

#[test]
fn statement_list_concat() {
    let mut fx = Fx::new();
    let s1 = fx.nf().break_statement(None, 3);
    let second = fx.nf().statement_list(None, Some(s1), -1);
    let first = fx.nf().statement_list_concat(None, Some(second));
    assert_ne!(first, second);
    assert_eq!(fx.items(first), vec![s1]);
    assert_eq!(fx.ast[first].pos, 3);
    let empty = fx.nf().statement_list_concat(None, None);
    assert!(fx.items(empty).is_empty());
}

// ---------------------------------------------------------------------------
// Try/finally, coercions, pragmas, misc

#[test]
fn finally_gets_a_default_catch_clause() {
    let mut fx = Fx::new();
    let fin = fx.nf().finally_clause(None, -1);
    let f = *fx.ast.get::<FinallyClause>(fin);
    let empty = fx.nf().empty_statement();
    assert_eq!(fx.items(f.statements.unwrap()), vec![empty]);
    let c = *fx.ast.get::<CatchClause>(f.default_catch.unwrap());
    assert_eq!(c.parameter, None);
    let rethrow = fx.items(c.statements.unwrap())[0];
    assert_eq!(fx.ast.get::<ThrowStatement>(rethrow).expr, None);

    let t = fx.nf().try_statement(None, None, Some(fin), -1);
    let ts = *fx.ast.get::<TryStatement>(t);
    assert_eq!(fx.items(ts.tryblock.unwrap()), vec![empty]);
    assert_eq!(ts.finallyblock, Some(fin));
}

#[test]
fn empty_statement_is_a_singleton() {
    let mut fx = Fx::new();
    let a = fx.nf().empty_statement();
    let b = fx.nf().empty_statement();
    assert_eq!(a, b);
}

#[test]
fn coerce_does_not_double_wrap() {
    let mut fx = Fx::new();
    let x = fx.name_ref("x", 2);
    let (t1, t2) = (
        Some(TypeInfoId::from_index(10)),
        Some(TypeInfoId::from_index(11)),
    );
    let mut nf = fx.nf();
    let c = nf.coerce(x, t1, t2, true, -1);
    assert_eq!(nf.coerce(c, t1, t2, true, -1), c);
    assert_eq!(
        nf.coerce(c, t1, t2, false, -1),
        c,
        "explicit covers implicit"
    );
    let c2 = nf.coerce(x, t1, t2, false, -1);
    assert_ne!(
        nf.coerce(c2, t1, t2, true, -1),
        c2,
        "implicit does not cover explicit"
    );
    assert_ne!(nf.coerce(c, t2, t2, true, -1), c);
    assert_eq!(fx.ast[c].pos, 2);
}

#[test]
fn use_pragmas() {
    let mut fx = Fx::new();
    let id = fx.ident("rounding", 0);
    let floor = fx.ident("FLOOR", 0);
    let p = fx.nf().use_pragma(Some(id), Some(floor), 3);
    assert_eq!(fx.ast.tag(p), NodeTag::UsePragma, "without es4 numerics");

    fx.env.es4_numerics = true;
    let p = fx.nf().use_pragma(Some(id), Some(floor), 3);
    assert_eq!(fx.ast.get::<UseRounding>(p).mode, 6);
    let prec = fx.ident("precision", 0);
    let twenty = fx.number("20", 0);
    let p = fx.nf().use_pragma(Some(prec), Some(twenty), 3);
    assert_eq!(fx.ast.get::<UsePrecision>(p).precision, 20);
    let p = fx.nf().use_pragma(Some(prec), None, 3);
    assert_eq!(fx.ast.get::<UsePrecision>(p).precision, 34);
    for (name, mode) in [
        ("Number", 0),
        ("decimal", 1),
        ("double", 2),
        ("int", 3),
        ("uint", 4),
    ] {
        let id = fx.ident(name, 0);
        let p = fx.nf().use_pragma(Some(id), None, 3);
        assert_eq!(fx.ast.get::<UseNumeric>(p).numeric_mode, mode, "{name}");
        assert_eq!(fx.ast[p].pos, 3);
    }
    let strict = fx.ident("strict", 0);
    let p = fx.nf().use_pragma(Some(strict), None, 3);
    assert_eq!(fx.ast.tag(p), NodeTag::UsePragma);
}

#[test]
fn default_xml_namespace_is_recorded() {
    let mut fx = Fx::new();
    let s = fx.nf().literal_string(Atom::EMPTY, 0);
    let d = fx.nf().default_xml_namespace(Some(s), 5);
    assert_eq!(fx.ast.nf.dxns, Some(d));
    assert!(fx.ast.nf.has_dxns);
}

#[test]
fn literal_string_delimiters() {
    let mut fx = Fx::new();
    let v = fx.atom("s");
    let mut nf = fx.nf();
    let plain = nf.literal_string(v, 4);
    let interned = nf.literal_string_interned(v, true);
    let single = nf.literal_string_quoted(v, 4, true);
    let double = nf.literal_string_quoted(v, 4, false);
    let d = |id| fx.ast.get::<LiteralString>(id).delimiter;
    assert_eq!(d(plain), Delimiter::Other);
    assert_eq!(d(interned), Delimiter::DoubleQuote);
    assert_eq!(d(single), Delimiter::SingleQuote);
    assert_eq!(d(double), Delimiter::DoubleQuote);
    assert_eq!(fx.ast[interned].pos, 0);
    let n = fx.nf().literal_number_int(-12, 0);
    assert_eq!(fx.str(fx.ast.get::<LiteralNumber>(n).value), "-12");
}

#[test]
fn qualified_expression_and_new_of_non_member() {
    let mut fx = Fx::new();
    let ns = fx.name_ref("ns", 0);
    let e = fx.name_ref("e", 8);
    let q = fx.nf().qualified_expression(Some(ns), e, -1);
    let qe = fx.ast.get::<QualifiedExpression>(q).clone();
    assert_eq!(qe.qual.qualifier, Some(ns));
    assert_eq!(qe.qual.ident.name, Atom::EMPTY);
    assert_eq!(qe.expr, Some(e));
    assert_eq!(fx.ast[q].pos, 8);

    let lit = fx.number("1", 3);
    let n = fx.nf().new_expression(lit, -1);
    let c = *fx.ast.get::<CallExpression>(n);
    assert!(c.is_new);
    assert_eq!(c.sel.mode, SelMode::Empty);
}

#[test]
fn node_to_string_matches_java() {
    let mut fx = Fx::new();
    let x = fx.name_ref("x", 0);
    let mut nf = fx.nf();
    let ty = nf.type_expression(Some(x), true, false, -1);
    let fname = nf.function_name(TokenKind::Get, None, -1);
    let list = nf.list(None, Some(x), -1);
    let reg = nf.register(0);
    let sl = nf.statement_list(None, Some(reg), -1);
    let s = |id| node_to_string(&fx.ast, &fx.atoms, id);
    assert_eq!(s(x), "MemberExpression");
    assert_eq!(s(ty), "TypeEpression");
    assert_eq!(s(fname), "functionname");
    assert_eq!(s(list), "List");
    assert_eq!(s(sl), "Register");
}
