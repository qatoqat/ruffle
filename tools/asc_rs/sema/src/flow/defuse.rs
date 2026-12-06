// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of the def/use methods of Node.java and its subclasses
//!
//! Owner: WP F1. `Node.getGenBits()`, `getKillBits()`, `getRef(Context)` and
//! `inTerminalBlock()` with every override (ExpressionStatementNode,
//! NamespaceDefinitionNode — and so ConfigNamespaceDefinitionNode —,
//! SetExpressionNode, ListNode — and so ListErrorNode —, StatementListNode,
//! MemberExpressionNode, WhileStatementNode). They need the flow `BitSet`,
//! `Slot.def_bits` and `ReferenceValue`, so they live in `asc_sema` rather
//! than in `asc_syntax::ast::query` (see that module's docs).
//!
//! A node's `gen_bits` field is the def number from
//! [`FlowGraph::new_def`](super::graph::FlowGraph::new_def); the Java mask is
//! rebuilt with [`bitset::def_mask`].
//!
//! The overrides are pure reads (except `ExpressionStatementNode.getRef`,
//! which creates its `_cv` reference on first use), so the order in which
//! Java evaluates their sub-calls does not matter.

use asc_syntax::ast::{
    Ast, ExpressionStatement, List, MemberExpression, NamespaceDefinition, SetExpression,
    StatementList, WhileStatement,
};
use asc_syntax::token::TokenKind;

use crate::Cx;
use crate::flow::bitset::{self, BitSet};
use crate::idx::{NodeId, RefId};
use crate::namespace::NsId;
use crate::reference;
use crate::session::Sema;

/// The `items` of a `ListNode`/`ListErrorNode` or `StatementListNode`.
// java: n/a — the receiver of the ListNode/StatementListNode overrides
fn list_items(ast: &Ast, id: NodeId) -> Option<&[Option<NodeId>]> {
    if let Some(l) = ast.try_get::<List>(id) {
        return Some(&l.items);
    }
    ast.try_get::<StatementList>(id).map(|l| &l.items[..])
}

/// `xxxNode.getKillBits()` of a single def (Expression statement's cv,
/// namespace definition, set expression): the other defs of the slot the
/// reference is bound to, or the node's own def if the slot has none yet;
/// `null` while the reference has no slot.
// java: SetExpressionNode.java:98 getKillBits() (same body as NamespaceDefinitionNode.java:81)
fn def_kill_bits(sema: &Sema, r: Option<RefId>, gen_bits: Option<u32>) -> Option<BitSet> {
    let slot = sema.refs[r?].slot?;
    match sema.slots[slot].def_bits.as_ref() {
        Some(defs) => bitset::xor(Some(defs), bitset::def_mask(gen_bits).as_ref()),
        None => bitset::def_mask(gen_bits),
    }
}

/// `node.getGenBits()`: the defs the node generates (`null` for nodes
/// without an override).
// java: Node.java:93 getGenBits() + every override
pub fn get_gen_bits(ast: &Ast, sema: &Sema, id: NodeId) -> Option<BitSet> {
    if let Some(n) = ast.try_get::<ExpressionStatement>(id) {
        // ExpressionStatementNode.java:56: union of expr and cv bits.
        return bitset::or(
            get_gen_bits(ast, sema, n.expr).as_ref(),
            bitset::def_mask(n.gen_bits).as_ref(),
        );
    }
    if let Some(n) = ast.try_get::<NamespaceDefinition>(id) {
        // NamespaceDefinitionNode.java:76
        return bitset::def_mask(n.gen_bits);
    }
    if let Some(n) = ast.try_get::<SetExpression>(id) {
        // SetExpressionNode.java:93
        return bitset::def_mask(n.gen_bits);
    }
    if let Some(n) = ast.try_get::<MemberExpression>(id) {
        // MemberExpressionNode.java:78
        return get_gen_bits(ast, sema, n.selector);
    }
    if let Some(n) = ast.try_get::<WhileStatement>(id) {
        // WhileStatementNode.java:62
        return n.statement.and_then(|s| get_gen_bits(ast, sema, s));
    }
    // ListNode.java:65 / StatementListNode.java:97
    let items = list_items(ast, id)?;
    let mut genbits = None;
    for &n in items {
        let n = n.expect("asc: NullPointerException: null list item in getGenBits");
        let kill = get_kill_bits(ast, sema, n);
        let gen_ = get_gen_bits(ast, sema, n);
        bitset::reset_set(&mut genbits, kill.as_ref(), gen_.as_ref());
    }
    genbits
}

/// `node.getKillBits()`: the defs the node kills (`null` for nodes without
/// an override).
// java: Node.java:98 getKillBits() + every override
pub fn get_kill_bits(ast: &Ast, sema: &Sema, id: NodeId) -> Option<BitSet> {
    if let Some(n) = ast.try_get::<ExpressionStatement>(id) {
        // ExpressionStatementNode.java:61: union of the kill bits of the
        // embedded expression and those of the completion value def.
        let kb = get_kill_bits(ast, sema, n.expr);
        let Some(slot) = n.r#ref.and_then(|r| sema.refs[r].slot) else {
            return kb;
        };
        let gen_bits = bitset::def_mask(n.gen_bits);
        return match sema.slots[slot].def_bits.as_ref() {
            Some(defs) => bitset::or(
                kb.as_ref(),
                bitset::xor(Some(defs), gen_bits.as_ref()).as_ref(),
            ),
            None => bitset::or(kb.as_ref(), gen_bits.as_ref()),
        };
    }
    if let Some(n) = ast.try_get::<NamespaceDefinition>(id) {
        // NamespaceDefinitionNode.java:81
        return def_kill_bits(sema, n.r#ref, n.gen_bits);
    }
    if let Some(n) = ast.try_get::<SetExpression>(id) {
        // SetExpressionNode.java:98
        return def_kill_bits(sema, n.sel.r#ref, n.gen_bits);
    }
    if let Some(n) = ast.try_get::<MemberExpression>(id) {
        // MemberExpressionNode.java:83
        return get_kill_bits(ast, sema, n.selector);
    }
    if let Some(n) = ast.try_get::<WhileStatement>(id) {
        // WhileStatementNode.java:67
        return n.statement.and_then(|s| get_kill_bits(ast, sema, s));
    }
    // ListNode.java:75 / StatementListNode.java:109
    let items = list_items(ast, id)?;
    let mut killbits = None;
    for &n in items {
        let n = n.expect("asc: NullPointerException: null list item in getKillBits");
        let gen_ = get_gen_bits(ast, sema, n);
        let kill = get_kill_bits(ast, sema, n);
        bitset::reset_set(&mut killbits, gen_.as_ref(), kill.as_ref());
    }
    killbits
}

/// `node.getRef(cx)`: the reference a def node writes. An expression
/// statement creates its `_cv` reference (qualified by
/// `ObjectValue.internalNamespace`) on first use.
// java: Node.java:103 getRef(Context) + ExpressionStatementNode.java:93, NamespaceDefinitionNode.java:65, SetExpressionNode.java:34
pub fn get_ref(cx: &mut Cx, id: NodeId) -> Option<RefId> {
    if let Some(n) = cx.ast.try_get::<ExpressionStatement>(id) {
        if let Some(r) = n.r#ref {
            return Some(r);
        }
        let cv = cx.atoms.intern("_cv");
        // QUIRK (as in D2's GlobalBuilder): `internalNamespace` is a plain
        // ObjectValue used as a namespace.
        let internal = NsId(cx.sema.b.internal_namespace);
        let r = reference::new_single_ns(cx, None, cv, internal, TokenKind::Get as i32);
        cx.ast.get_mut::<ExpressionStatement>(id).r#ref = Some(r);
        return Some(r);
    }
    if let Some(n) = cx.ast.try_get::<NamespaceDefinition>(id) {
        return n.r#ref;
    }
    if let Some(n) = cx.ast.try_get::<SetExpression>(id) {
        return n.sel.r#ref;
    }
    None
}

/// `node.inTerminalBlock()`: the node's flow block has no successors (it
/// follows a `return` or `throw`).
// java: Node.java:326 inTerminalBlock()
pub fn in_terminal_block(ast: &Ast, sema: &Sema, id: NodeId) -> bool {
    ast[id]
        .block
        .is_some_and(|b| sema.blocks[b].succs.is_empty())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use asc_syntax::ast::{EmptyStatement, NodeKind, Selector};

    use super::*;
    use crate::idx::{Atom, FileId, SlotId};
    use crate::session::{Options, Session};

    fn set_expr(sess: &mut Session, f: FileId, gen_bits: Option<u32>, r: Option<RefId>) -> NodeId {
        let mut sel = Selector::new(None);
        sel.r#ref = r;
        sess.ast.alloc(
            f,
            1,
            NodeKind::SetExpression(SetExpression {
                sel,
                args: None,
                value_type: None,
                is_constinit: false,
                is_initializer: false,
                gen_bits,
                void_result: false,
            }),
        )
    }

    fn bits(b: &Option<BitSet>) -> Vec<i32> {
        bitset::iter_set_bits(b.as_ref()).collect()
    }

    /// A reference bound to a fresh slot whose defs are `defs`.
    fn bound_ref(sess: &mut Session, f: FileId, defs: &[i32]) -> (RefId, SlotId) {
        let mut cx = sess.cx(f);
        let ns = NsId(cx.sema.b.internal_namespace);
        let name = cx.atoms.intern("x");
        let r = reference::new_single_ns(&mut cx, None, name, ns, TokenKind::Get as i32);
        let slot = cx
            .sema
            .slots
            .push(crate::slot::Slot::new_variable(None, -1, -1));
        let mut d = None;
        for &i in defs {
            bitset::set_index(&mut d, i, true);
        }
        cx.sema.slots[slot].def_bits = d;
        cx.sema.refs[r].slot = Some(slot);
        (r, slot)
    }

    #[test]
    fn set_expression_gen_and_kill() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        // No reference: gen is the def, kill is null.
        let s = set_expr(&mut sess, f, Some(3), None);
        assert_eq!(bits(&get_gen_bits(&sess.ast, &sess.sema, s)), vec![3]);
        assert_eq!(get_kill_bits(&sess.ast, &sess.sema, s), None);
        // Bound to a slot with defs {1, 3, 5}: kill = defs ^ gen = {1, 5}.
        let (r, slot) = bound_ref(&mut sess, f, &[1, 3, 5]);
        let s = set_expr(&mut sess, f, Some(3), Some(r));
        assert_eq!(bits(&get_kill_bits(&sess.ast, &sess.sema, s)), vec![1, 5]);
        // A slot without defs: kill is the node's own def.
        sess.sema.slots[slot].def_bits = None;
        assert_eq!(bits(&get_kill_bits(&sess.ast, &sess.sema, s)), vec![3]);
    }

    #[test]
    fn lists_fold_gen_and_kill_in_order() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        let (r, _) = bound_ref(&mut sess, f, &[0, 1]);
        // x = …(def 0); x = …(def 1): the second kills the first.
        let a = set_expr(&mut sess, f, Some(0), Some(r));
        let b = set_expr(&mut sess, f, Some(1), Some(r));
        let list = sess.ast.alloc(
            f,
            1,
            NodeKind::List(Box::new(List {
                items: vec![Some(a), Some(b)],
                values: Vec::new(),
            })),
        );
        assert_eq!(bits(&get_gen_bits(&sess.ast, &sess.sema, list)), vec![1]);
        // kill: after a, {1}; b's gen {1} is reset, then b's kill {0} added.
        assert_eq!(bits(&get_kill_bits(&sess.ast, &sess.sema, list)), vec![0]);
        let empty = sess
            .ast
            .alloc(f, 1, NodeKind::EmptyStatement(EmptyStatement));
        assert_eq!(get_gen_bits(&sess.ast, &sess.sema, empty), None);
        assert_eq!(get_kill_bits(&sess.ast, &sess.sema, empty), None);
    }

    #[test]
    fn expression_statement_creates_its_cv_reference_once() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        let e = set_expr(&mut sess, f, Some(2), None);
        let st = sess.ast.alloc(
            f,
            1,
            NodeKind::ExpressionStatement(ExpressionStatement {
                expr: e,
                gen_bits: Some(4),
                r#ref: None,
                expected_type: None,
                is_var_stmt: false,
            }),
        );
        assert_eq!(bits(&get_gen_bits(&sess.ast, &sess.sema, st)), vec![2, 4]);
        // No cv reference yet: only the expression's kill bits (null).
        assert_eq!(get_kill_bits(&sess.ast, &sess.sema, st), None);
        let mut cx = sess.cx(f);
        let r = get_ref(&mut cx, st).unwrap();
        assert_eq!(get_ref(&mut cx, st), Some(r));
        assert_eq!(cx.atoms.str(cx.sema.refs[r].name), "_cv");
        assert_eq!(get_ref(&mut cx, e), None);
        assert!(!in_terminal_block(cx.ast, cx.sema, st));
        let _ = Atom::EMPTY;
    }
}
