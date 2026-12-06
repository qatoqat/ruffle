// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of FlowAnalyzer.java (expr)
//!
//! Owner: WP F2. The `evaluate` arms for `IdentifierNode`, `QualifiedIdentifierNode`, `QualifiedExpressionNode`, `ThisExpressionNode`, `LiteralBooleanNode`, `LiteralNullNode`, `LiteralNumberNode`, `LiteralStringNode`, `LiteralRegExpNode`, `LiteralObjectNode`, `LiteralFieldNode`, `LiteralArrayNode`, `LiteralVectorNode`, `MemberExpressionNode`, `ApplyTypeExprNode`, `CallExpressionNode`, `InvokeNode`, `SetExpressionNode`, `DeleteExpressionNode`, `GetExpressionNode`, `IncrementNode`, `UnaryExpressionNode`, `BinaryExpressionNode`, `ConditionalExpressionNode`, `ArgumentListNode`, `ListNode`, `ToObjectNode`, `LoadRegisterNode`, `StoreRegisterNode`, `RegisterNode`, `HasNextNode`, `BoxNode`, `CoerceNode`, `SuperExpressionNode`, `RestExpressionNode`, `ErrorNode`, `ParenListExpressionNode`, `ParenExpressionNode`, `LiteralXMLNode`, `EmptyElementNode`, `TypeExpressionNode`,
//! `adjustProtectedNamespace` (called only from `MemberExpressionNode`) is
//! with the other scope-chain helpers in `namespaces.rs`.
//!
//! Java's `getEmitter().AddStmtToBlock(node.toString())` is
//! `self.fg.add_stmt_to_block()` (the text only fed `show_blocks`).
//! Where Java would throw on a missing child or an empty stack (an NPE or an
//! index error), the port reports an ICE (DESIGN.md §2.10) and goes on.

use asc_syntax::ast::query;
use asc_syntax::ast::{
    self, ApplyTypeExpr, ArgumentList, AttributeList, BinaryExpression, CallExpression, Coerce,
    ConditionalExpression, DeleteExpression, GetExpression, Identifier, Increment, Invoke, List,
    LiteralField, LiteralNumber, LiteralObject, LiteralString, LiteralVector, LiteralXml,
    LoadRegister, MemberExpression, NodeFlags, ParseError, QualifiedExpression,
    QualifiedIdentifier, Selector, SetExpression, StoreRegister, SuperExpression, ToObject,
    TypeExpression, TypeIdentifier, UnaryExpression,
};
use asc_syntax::token::TokenKind;

use crate::Cx;
use crate::diag::ErrorCode;
use crate::flow::bitset;
use crate::idx::{NodeId, ObjId, RefId};
use crate::namespace::{NsId, NsKind};
use crate::passes::{super_ctx, this_ctx};
use crate::reference;
use crate::runtime::IF_FALSE;
use crate::value::{Value, dispatch};

use super::{FlowAnalyzer, INTERNAL, PRIVATE, PROTECTED, PUBLIC};

const GET: i32 = TokenKind::Get as i32;
const SET: i32 = TokenKind::Set as i32;
const EMPTY: i32 = TokenKind::Empty as i32;

/// A Java `Namespaces` entry. The lists FlowAnalyzer keeps on the AST hold
/// `ObjectValue`s; Java uses whatever object they hold as a qualifier
/// (a plain `ObjectValue` answers `NS_PUBLIC`, see `Sema::ns_kind`), so this
/// view is unchecked.
// java: n/a — a Namespaces element is an ObjectValue used as a namespace
fn ns(o: ObjId) -> NsId {
    NsId(o)
}

impl FlowAnalyzer {
    // ---- Rust-only plumbing for the Java idioms of these arms ----

    /// `x.evaluate(cx, this)` for a child Java never checks for `null`: a
    /// missing child is Java's NPE, reported as an ICE.
    // java: n/a — `node.x.evaluate(cx, this)` on a field Java assumes non-null
    fn eval_required(
        &mut self,
        cx: &mut Cx,
        child: Option<NodeId>,
        at: NodeId,
        what: &str,
    ) -> Option<Value> {
        match child {
            Some(c) => self.eval(cx, c),
            None => {
                let pos = query::pos(cx.ast, at);
                crate::ice!(cx, pos, "NullPointerException: {what} is null");
                None
            }
        }
    }

    // ---- Expression evaluators ----

    // java: FlowAnalyzer.java:193 evaluate(Context, IdentifierNode)
    pub fn identifier(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if cx.ast.get::<Identifier>(id).r#ref.is_none() {
            let (Some(&used), Some(&imported)) = (
                self.usednamespaces_sets.last(),
                self.importednames_sets.last(),
            ) else {
                let pos = query::pos(cx.ast, id);
                crate::ice!(cx, pos, "IdentifierNode outside a namespace scope");
                return None;
            };
            let name = cx.ast.get::<Identifier>(id).name;

            // Add the namespaces associated with the open namespaces, and then
            // those associated with node.name, if any (a copy, so the set of
            // open namespaces is not affected).
            let mut namespaces: Vec<NsId> = cx.ast.ns_lists[used].iter().map(|&o| ns(o)).collect();
            if let Some(nss) = cx.sema.multinames[imported].get(cx.atoms, name) {
                namespaces.extend_from_slice(nss);
            }

            let r = reference::new(cx, None, name, &namespaces, GET);
            let is_attr = cx.ast[id].flags.contains(NodeFlags::IS_ATTR);
            let pos = query::pos(cx.ast, id);
            let rv = &mut cx.sema.refs[r];
            rv.flags.set(reference::RefFlags::IS_ATTRID, is_attr);
            rv.src_position = pos as i32;
            cx.ast.get_mut::<Identifier>(id).r#ref = Some(r);
        }

        cx.ast.get::<Identifier>(id).r#ref.map(Value::Ref)
    }

    // java: FlowAnalyzer.java:225 evaluate(Context, QualifiedIdentifierNode)
    pub fn qualified_identifier(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if cx.ast.get::<Identifier>(id).r#ref.is_some() {
            return cx.ast.get::<Identifier>(id).r#ref.map(Value::Ref);
        }

        let mut ns: Option<NsId> = None;
        let mut nss: Option<Vec<NsId>> = None; // for protected

        match cx.ast.get::<QualifiedIdentifier>(id).qualifier {
            Some(qualifier) => {
                if let Some(attrs) = cx.ast.try_get::<AttributeList>(qualifier) {
                    match attrs.namespaces.first() {
                        Some(&first) => ns = Some(self::ns(first)), // pick any one
                        None => {
                            let pos = query::pos(cx.ast, id);
                            cx.internal_error(
                                pos,
                                "internal error: invalid qualifier in QualifiedIdentifierNode",
                            );
                            ns = Some(cx.public_namespace()); // to fail gracefully
                        }
                    }
                } else {
                    let mut r: Option<Value> = None;

                    if cx.ast.is::<MemberExpression>(qualifier) {
                        if query::is_any(cx.ast, qualifier) {
                            r = Some(Value::Obj(cx.any_namespace().obj()));
                        } else {
                            let selector = cx.ast.get::<MemberExpression>(qualifier).selector;
                            let ident = query::get_identifier(cx.ast, selector)
                                .map(|i| cx.ast.get::<Identifier>(i).name);
                            // Java compares the interned name by identity.
                            let ident = ident.map(|a| match cx.atoms.str(a) {
                                INTERNAL => Some(INTERNAL),
                                PRIVATE => Some(PRIVATE),
                                PROTECTED => Some(PROTECTED),
                                PUBLIC => Some(PUBLIC),
                                _ => None,
                            });
                            let ident = ident.flatten();
                            let qpos = query::pos(cx.ast, qualifier);
                            if ident == Some(INTERNAL) {
                                ns = self.default_namespaces.last().copied();
                            } else if ident == Some(PRIVATE) {
                                match self.private_namespaces.last() {
                                    None => cx.error(qpos, ErrorCode::InvalidPrivate, &[]),
                                    Some(&p) => ns = Some(p),
                                }
                            } else if ident == Some(PROTECTED) {
                                match self.static_protected_namespaces.last() {
                                    None => cx.error(qpos, ErrorCode::InvalidProtected, &[]),
                                    Some(&sp) => {
                                        let mut list = vec![sp];
                                        if !self.protected_namespaces.is_empty() {
                                            // kind of a hack, but can't think of a better way
                                            // to get the set of open protected namespaces
                                            if let Some(&used) = self.usednamespaces_sets.last() {
                                                for &n in &cx.ast.ns_lists[used] {
                                                    if cx.sema.ns_kind(self::ns(n))
                                                        == NsKind::Protected
                                                    {
                                                        list.push(self::ns(n));
                                                    }
                                                }
                                            }
                                        }
                                        nss = Some(list);
                                    }
                                }
                            } else if ident == Some(PUBLIC) {
                                ns = self.public_namespaces.last().copied();
                            } else {
                                let rt = self.rt_unresolved_sets.last().copied();
                                self.add_all_unresolved(cx, rt);
                                self.unresolved.clear();

                                self.eval(cx, qualifier);
                                r = cx
                                    .ast
                                    .get::<MemberExpression>(qualifier)
                                    .r#ref
                                    .map(Value::Ref);

                                let nsu = self.ns_unresolved_sets.last().copied();
                                self.add_all_unresolved(cx, nsu);
                                self.unresolved.clear();
                            }
                        }
                    }

                    // this case for package qualified references only?
                    if let Some(lsn) = cx.ast.try_get::<LiteralString>(qualifier) {
                        let value = lsn.value;
                        ns = Some(cx.get_namespace(value, NsKind::Public));
                    } else if let Some(r) = r {
                        // Not a namespace object: no reference (Java's
                        // `return null`, without kError_UndefinedNamespace).
                        let o = dispatch::get_value(cx, r).and_then(Value::as_obj)?;
                        ns = Some(self::ns(o));
                    } else if ns.is_none() && nss.is_none() {
                        let qpos = query::pos(cx.ast, qualifier);
                        cx.error(qpos, ErrorCode::UndefinedNamespace, &[]);
                    }
                }
            }
            None => {
                // if there is no qualifier, then it an internal definition
                // (e.g. no attributes)
                ns = self.default_namespaces.last().copied();
            }
        }

        let name = cx.ast.get::<Identifier>(id).name;
        if name != crate::idx::Atom::EMPTY {
            // otherwise it is a QualifiedExpression with no name and no
            // corresponding reference value
            let r = match (&nss, ns) {
                // protected = multiname
                (Some(list), _) => reference::new(cx, None, name, list, GET),
                (None, Some(ns)) => reference::new_single_ns(cx, None, name, ns, GET),
                // Java interns the set `[null]` and sets no qualifier flag.
                // Only reachable after an error was reported (invalid
                // private/protected qualifier, undefined namespace).
                (None, None) => reference::new(cx, None, name, &[], GET),
            };
            let is_attr = cx.ast[id].flags.contains(NodeFlags::IS_ATTR);
            let pos = query::pos(cx.ast, id);
            let rv = &mut cx.sema.refs[r];
            rv.flags.set(reference::RefFlags::IS_ATTRID, is_attr);
            rv.src_position = pos as i32;
            cx.ast.get_mut::<Identifier>(id).r#ref = Some(r);
        } else if let Some(qen) = cx.ast.try_get_mut::<QualifiedExpression>(id) {
            // Save the reserved namespace as a namespace set to be used
            // later to create a constant multiname
            qen.nss = match ns {
                Some(ns) => Some(vec![ns.obj()]),
                None => nss.map(|l| l.into_iter().map(NsId::obj).collect()),
            };
        }

        cx.ast.get::<Identifier>(id).r#ref.map(Value::Ref)
    }

    // java: FlowAnalyzer.java:385 evaluate(Context, QualifiedExpressionNode)
    pub fn qualified_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if cx.ast.get::<Identifier>(id).r#ref.is_none() {
            self.qualified_identifier(cx, id);
            let expr = cx.ast.get::<QualifiedExpression>(id).expr;
            self.eval_required(cx, expr, id, "QualifiedExpressionNode.expr");
        }

        cx.ast.get::<Identifier>(id).r#ref.map(Value::Ref)
    }

    /// 'this' is only allowed in global and instance functions (including
    /// methods and accessors), not in class static and package methods.
    // java: FlowAnalyzer.java:399 evaluate(Context, ThisExpressionNode)
    pub fn this_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        self.fg.add_stmt_to_block();

        let pos = query::pos(cx.ast, id);
        match self.this_contexts.last().copied() {
            Some(this_ctx::ERROR_THIS | this_ctx::CINIT_THIS | this_ctx::PACKAGE_THIS) => {
                cx.error(pos, ErrorCode::ThisUsedInStaticFunction, &[]);
            }
            Some(this_ctx::INIT_THIS) => {
                cx.error(pos, ErrorCode::ThisUsedInInitializer, &[]);
            }
            // valid use of this
            Some(_) => {}
            None => crate::ice!(cx, pos, "this_contexts is empty"),
        }
        None
    }

    // java: FlowAnalyzer.java:431 evaluate(Context, LiteralBooleanNode)
    pub fn literal_boolean(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        self.fg.add_stmt_to_block();
        let val = if cx.ast.get::<ast::LiteralBoolean>(id).value {
            cx.boolean_true()
        } else {
            cx.boolean_false()
        };
        Some(Value::Obj(val))
    }

    // java: FlowAnalyzer.java:449 evaluate(Context, LiteralNullNode)
    pub fn literal_null(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        self.fg.add_stmt_to_block();
        None
    }

    // java: FlowAnalyzer.java:465 evaluate(Context, LiteralNumberNode)
    pub fn literal_number(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        cx.ast.get_mut::<LiteralNumber>(id).number_usage = self.number_usage_stack.last().copied();
        self.fg.add_stmt_to_block();
        None
    }

    // java: FlowAnalyzer.java:482 evaluate(Context, LiteralStringNode)
    pub fn literal_string(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        self.fg.add_stmt_to_block();
        None
    }

    // java: FlowAnalyzer.java:498 evaluate(Context, LiteralRegExpNode)
    pub fn literal_reg_exp(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        self.fg.add_stmt_to_block();
        None
    }

    // java: FlowAnalyzer.java:514 evaluate(Context, LiteralObjectNode)
    pub fn literal_object(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        self.fg.add_stmt_to_block();
        if let Some(fieldlist) = cx.ast.get::<LiteralObject>(id).fieldlist {
            self.eval(cx, fieldlist);
        }
        None
    }

    // java: FlowAnalyzer.java:535 evaluate(Context, LiteralFieldNode)
    pub fn literal_field(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let t = self.fg.allocate_temp();

        self.fg.add_stmt_to_block();

        let LiteralField { name, value, .. } = *cx.ast.get::<LiteralField>(id);
        if let Some(name) = name {
            if let Some(identifier) = cx.ast.try_get::<Identifier>(name) {
                // For LiteralFieldNodes with a name of type IdentifierNode,
                // ReferenceValue.findUnqualified() always returns false, so
                // speed up the process by creating a ReferenceValue with no
                // namespaces.
                let ident_name = identifier.name;
                let r = reference::new(cx, None, ident_name, &[], GET);
                let pos = query::pos(cx.ast, id);
                let rv = &mut cx.sema.refs[r];
                rv.flags.remove(reference::RefFlags::IS_ATTRID);
                rv.src_position = pos as i32;
                cx.ast.get_mut::<LiteralField>(id).r#ref = Some(r);
            } else {
                let v = self.eval(cx, name);
                cx.ast.get_mut::<LiteralField>(id).r#ref = v.and_then(Value::as_ref);
            }
        }
        self.eval_required(cx, value, id, "LiteralFieldNode.value");

        self.fg.free_temp(t);
        cx.ast.get::<LiteralField>(id).r#ref.map(Value::Ref)
    }

    // java: FlowAnalyzer.java:578 evaluate(Context, LiteralArrayNode)
    pub fn literal_array(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        self.fg.add_stmt_to_block();
        if let Some(elementlist) = cx.ast.get::<ast::LiteralArray>(id).elementlist {
            self.eval(cx, elementlist);
        }
        None
    }

    // java: FlowAnalyzer.java:599 evaluate(Context, LiteralVectorNode)
    pub fn literal_vector(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        self.fg.add_stmt_to_block();
        let LiteralVector {
            r#type,
            elementlist,
            ..
        } = *cx.ast.get::<LiteralVector>(id);
        self.eval_required(cx, r#type, id, "LiteralVectorNode.type");
        if let Some(elementlist) = elementlist {
            self.eval(cx, elementlist);
        }
        None
    }

    /// If the member expression has a base, evaluate it and try to bind it to
    /// its slot. If it binds, then get the slot type and then the prototype
    /// of that type. The prototype will be the compile-time stand-in for the
    /// instance.
    // java: FlowAnalyzer.java:621 evaluate(Context, MemberExpressionNode)
    pub fn member_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let selector = cx.ast.get::<MemberExpression>(id).selector;

        // Simple reference
        if cx.ast.get::<MemberExpression>(id).base.is_none() {
            let value = self.eval(cx, selector);
            let r = value.and_then(Value::as_ref);
            // This is an alias to node.<selector>.ref, so the evaluator for
            // node.<selector> has access to the same info.
            cx.ast.get_mut::<MemberExpression>(id).r#ref = r;

            // Simple references always have a node.ref, unless they are a
            // function literal.
            if let Some(r) = r {
                let kind = if cx.sema.refs[r].get_kind() == SET {
                    SET
                } else {
                    GET
                };
                let slot = reference::get_slot(cx, r, kind);
                // Don't bind to this slot, since it could be hidden by
                // another slot later
                cx.sema.refs[r].slot = None;
                if slot.is_none() {
                    self.unresolved.insert(r);
                }
            }
        }

        // check again, in case the base got added above
        if let Some(base_node) = cx.ast.get::<MemberExpression>(id).base {
            let val = self.eval(cx, base_node);
            let val = match val {
                Some(v) => dispatch::get_value(cx, v),
                None => None,
            };
            let base = val.and_then(Value::as_obj);

            // It's a literal reference
            let undefined = cx.sema.b.undefined;
            cx.ast.get_mut::<Selector>(selector).base = Some(base.unwrap_or(undefined));
            let val = self.eval(cx, selector);
            let r = val.and_then(Value::as_ref);
            cx.ast.get_mut::<MemberExpression>(id).r#ref = r;

            if let Some(r) = r
                && base.is_some()
                && base == cx.global_scope()
            {
                // Issue: for this to work, we need to be able to evaluate
                // 'this' among other values.
                cx.sema.refs[r].set_scope_index(0);
                cx.ast.get_mut::<MemberExpression>(id).base = None;
                // Don't need to set the base of ref since we know it's the
                // global
            }
            // else: it's a dynamic reference (bracket only), nothing to do
            // right now
        }

        let node_ref = cx.ast.get::<MemberExpression>(id).r#ref;

        // special case: if selector is not a get expr, then the result is
        // not an lvalue
        let val = if cx.ast.is::<GetExpression>(selector) || cx.ast.is::<ApplyTypeExpr>(selector) {
            node_ref.map(Value::Ref)
        } else {
            None
        };

        if let Some(base_node) = cx.ast.get::<MemberExpression>(id).base
            && cx.ast.is::<SuperExpression>(base_node)
        {
            self.adjust_protected_namespace(cx, node_ref);
        }

        val
    }

    // java: FlowAnalyzer.java:718 evaluate(Context, ApplyTypeExprNode)
    pub fn apply_type_expr(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if let Some(r) = cx.ast.get::<Selector>(id).r#ref {
            // Already evaluated this node
            return Some(Value::Ref(r));
        }

        self.fg.add_stmt_to_block();

        let type_args = cx.ast.get::<ApplyTypeExpr>(id).type_args;
        if let Some(type_args) = type_args {
            self.eval(cx, type_args);
        }

        let expr = cx.ast.get::<Selector>(id).expr;
        let value = self.eval_required(cx, expr, id, "ApplyTypeExprNode.expr");

        let mut r = None;
        if expr.is_some_and(|e| cx.ast.is::<Identifier>(e)) {
            r = value.and_then(Value::as_ref);
            if let Some(type_args) = type_args {
                let values = &cx.ast.get::<List>(type_args).values;
                let typerefs: Vec<RefId> = values
                    .iter()
                    .filter_map(|v| v.and_then(Value::as_ref))
                    .collect();
                if typerefs.len() != values.len() {
                    r = None; // Something didn't resolve to a reference
                }
                if let Some(r) = r {
                    match typerefs.first() {
                        Some(&first) => cx.sema.refs[r].add_type_param(first),
                        None => {
                            let pos = query::pos(cx.ast, id);
                            crate::ice!(cx, pos, "IndexOutOfBounds: no type arguments");
                        }
                    }
                }
            }
        }
        cx.ast.get_mut::<Selector>(id).r#ref = r;

        r.map(Value::Ref)
    }

    // java: FlowAnalyzer.java:768 evaluate(Context, CallExpressionNode)
    pub fn call_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if let Some(r) = cx.ast.get::<Selector>(id).r#ref {
            // Already evaluated this node
            return Some(Value::Ref(r));
        }

        let t = self.fg.allocate_temp();

        self.fg.add_stmt_to_block();

        if let Some(args) = cx.ast.get::<CallExpression>(id).args {
            self.eval(cx, args);
        }

        let expr = cx.ast.get::<Selector>(id).expr;
        let value = self.eval_required(cx, expr, id, "CallExpressionNode.expr");

        let r = if expr.is_some_and(|e| cx.ast.is::<Identifier>(e)) {
            value.and_then(Value::as_ref)
        } else {
            None
        };
        cx.ast.get_mut::<Selector>(id).r#ref = r;

        if let Some(r) = r {
            let public = cx.public_namespace();
            let rv = &cx.sema.refs[r];
            if cx.atoms.str(rv.name) == "Vector$object"
                && cx.sema.ns_sets.get(rv.namespaces).contains(&public)
                && let Some(tin) = expr.and_then(|e| cx.ast.try_get::<TypeIdentifier>(e))
            {
                let first_type_arg = tin
                    .type_args
                    .and_then(|ta| cx.ast.get::<List>(ta).items.first().copied());
                match first_type_arg {
                    Some(first) => {
                        let old_args = cx.ast.get::<CallExpression>(id).args;
                        let mut new_args = vec![first];
                        if let Some(old) = old_args {
                            new_args.extend_from_slice(&cx.ast.get::<ArgumentList>(old).items);
                        }
                        let args = cx.nf(|nf| nf.argument_list(None, None, -1));
                        cx.ast.get_mut::<ArgumentList>(args).items = new_args;
                        cx.ast.get_mut::<CallExpression>(id).args = Some(args);
                    }
                    None => {
                        let pos = query::pos(cx.ast, id);
                        crate::ice!(cx, pos, "TypeIdentifierNode without type arguments");
                    }
                }
            }
        }

        if query::is_attribute_identifier(cx.ast, id) {
            // Java passes `pos() - 2`; Context clamps a negative position to 0.
            let pos = query::pos(cx.ast, id).saturating_sub(2);
            cx.error(pos, ErrorCode::AttributesAreNotCallable, &[]);
        }
        if let Some(r) = r {
            // inherited attribute
            cx.sema.refs[r].base = cx.ast.get::<Selector>(id).base;
        }

        self.fg.free_temp(t);

        r.map(Value::Ref)
    }

    // java: FlowAnalyzer.java:832 evaluate(Context, InvokeNode)
    pub fn invoke(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        self.fg.add_stmt_to_block();

        let name = cx.ast.get::<Invoke>(id).name;
        let public = cx.public_namespace(); // used_namespaces
        let r = reference::new_single_ns(cx, None, name, public, GET);
        let base = cx.ast.get::<Selector>(id).base;
        let pos = query::pos(cx.ast, id);
        let rv = &mut cx.sema.refs[r];
        rv.set_kind(EMPTY);
        rv.base = base; // inherited attribute
        rv.src_position = pos as i32;
        cx.ast.get_mut::<Selector>(id).r#ref = Some(r);

        if let Some(args) = cx.ast.get::<Invoke>(id).args {
            self.eval(cx, args);
        }

        None
    }

    // java: FlowAnalyzer.java:860 evaluate(Context, SetExpressionNode)
    pub fn set_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        self.fg.add_stmt_to_block();
        let t = self.fg.allocate_temp();

        let expr = cx.ast.get::<Selector>(id).expr;
        let value = self.eval_required(cx, expr, id, "SetExpressionNode.expr");
        let r = value.and_then(Value::as_ref);
        cx.ast.get_mut::<Selector>(id).r#ref = r;

        if let Some(r) = r {
            let base = cx.ast.get::<Selector>(id).base;
            if base.is_some() {
                cx.sema.refs[r].base = base; // inherited from member expression
            }

            // if in a with block, we can't trust the resolution of the slot
            if cx.sema.statics.with_depth == -1 {
                reference::get_slot(cx, r, SET);
                let gen_bits = self.fg.new_def(cx, id);
                cx.ast.get_mut::<SetExpression>(id).gen_bits = gen_bits;
            }
        }

        let args = cx.ast.get::<SetExpression>(id).args;
        self.eval_required(cx, args, id, "SetExpressionNode.args");

        if let Some(r) = r
            && cx.sema.statics.with_depth == -1
        {
            let base = cx.ast.get::<Selector>(id).base;
            cx.sema.refs[r].base = base; // inherited attribute
            let slot = reference::get_slot(cx, r, GET);
            cx.sema.refs[r].set_kind(SET);
            if let Some(slot) = slot {
                let gen_bits = cx.ast.get::<SetExpression>(id).gen_bits;
                cx.sema.slots[slot].add_def_bits(bitset::def_mask(gen_bits).as_ref());
            }
        }

        self.fg.free_temp(t);
        r.map(Value::Ref)
    }

    // java: FlowAnalyzer.java:908 evaluate(Context, DeleteExpressionNode)
    pub fn delete_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        self.fg.add_stmt_to_block();

        let expr = cx.ast.get::<Selector>(id).expr;
        let val = self.eval_required(cx, expr, id, "DeleteExpressionNode.expr");
        let r = val.and_then(Value::as_ref);
        cx.ast.get_mut::<Selector>(id).r#ref = r;

        if let Some(r) = r {
            let base = cx.ast.get::<DeleteExpression>(id).sel.base;
            let rv = &mut cx.sema.refs[r];
            rv.base = base; // inherited attribute
            rv.set_kind(GET);
        }

        r.map(Value::Ref)
    }

    // java: FlowAnalyzer.java:929 evaluate(Context, GetExpressionNode)
    pub fn get_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        self.fg.add_stmt_to_block();

        let expr = cx.ast.get::<Selector>(id).expr;
        let val = self.eval_required(cx, expr, id, "GetExpressionNode.expr");
        let r = val.and_then(Value::as_ref);
        cx.ast.get_mut::<Selector>(id).r#ref = r;

        if let Some(r) = r
            && let Some(base) = cx.ast.get::<Selector>(id).base
        {
            let rv = &mut cx.sema.refs[r];
            rv.base = Some(base); // inherited attribute
            rv.set_kind(GET);
        }

        r.map(Value::Ref)
    }

    // java: FlowAnalyzer.java:954 evaluate(Context, IncrementNode)
    pub fn increment(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let t1 = self.fg.allocate_temp(); // approximation of actual temp usage.
        let t2 = self.fg.allocate_temp();
        let t3 = self.fg.allocate_temp();

        cx.ast.get_mut::<Increment>(id).number_usage = self.number_usage_stack.last().copied();

        self.fg.add_stmt_to_block();

        let expr = cx.ast.get::<Selector>(id).expr;
        let val = self.eval_required(cx, expr, id, "IncrementNode.expr");
        let r = val.and_then(Value::as_ref);
        cx.ast.get_mut::<Selector>(id).r#ref = r;

        if let Some(r) = r {
            let base = cx.ast.get::<Selector>(id).base;
            cx.sema.refs[r].base = base; // inherited attribute
            reference::get_slot(cx, r, GET);
        }

        self.fg.free_temp(t3);
        self.fg.free_temp(t2);
        self.fg.free_temp(t1);

        r.map(Value::Ref)
    }

    /// There are two kinds of unary operators: those that operate on
    /// references, and those that operate on values. The reference operators
    /// (Get, Put, Delete, Call, Construct) are implemented as methods in the
    /// ObjectValue. The value operators are implemented as methods of the
    /// global object.
    // java: FlowAnalyzer.java:996 evaluate(Context, UnaryExpressionNode)
    pub fn unary_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        self.fg.add_stmt_to_block();

        let expr = cx.ast.get::<UnaryExpression>(id).expr;
        self.eval(cx, expr);
        cx.ast.get_mut::<UnaryExpression>(id).number_usage =
            self.number_usage_stack.last().copied();

        None
    }

    // java: FlowAnalyzer.java:1017 evaluate(Context, BinaryExpressionNode)
    pub fn binary_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        self.fg.add_stmt_to_block();

        let BinaryExpression { lhs, rhs, .. } = *cx.ast.get::<BinaryExpression>(id);
        self.eval(cx, lhs);
        self.eval(cx, rhs);
        cx.ast.get_mut::<BinaryExpression>(id).number_usage =
            self.number_usage_stack.last().copied();

        None
    }

    // java: FlowAnalyzer.java:1039 evaluate(Context, ConditionalExpressionNode)
    pub fn conditional_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let ConditionalExpression {
            condition,
            thenexpr,
            elseexpr,
            ..
        } = *cx.ast.get::<ConditionalExpression>(id);

        self.eval(cx, condition); // leaves value of governing expr on stack
        self.fg.if_(cx, IF_FALSE); // if false, jump past then actions
        self.eval(cx, thenexpr);
        self.fg.else_(cx); // jump past else actions
        let ip = self.fg.get_ip();
        self.fg.patch_if(cx, ip); // patch target of if jump
        self.eval(cx, elseexpr);
        let ip = self.fg.get_ip();
        self.fg.patch_else(cx, ip); // patch target of else jumps

        None
    }

    // java: FlowAnalyzer.java:1061 evaluate(Context, ArgumentListNode)
    pub fn argument_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        // ISSUE: guarantee that each instance is visited only once.
        let size = cx.ast.get::<ArgumentList>(id).items.len();
        for i in 0..size {
            if let Some(n) = cx.ast.get::<ArgumentList>(id).items[i] {
                self.eval(cx, n);
            }
        }
        None
    }

    // java: FlowAnalyzer.java:1087 evaluate(Context, ListNode)
    pub fn list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let mut val = None;

        let size = cx.ast.get::<List>(id).items.len();
        for i in 0..size {
            let n = cx.ast.get::<List>(id).items[i];
            val = self.eval_required(cx, n, id, "ListNode item");
            cx.ast.get_mut::<List>(id).values.push(val);
        }

        val
    }

    // java: FlowAnalyzer.java:4202 evaluate(Context, ToObjectNode)
    pub fn to_object(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let expr = cx.ast.get::<ToObject>(id).expr;
        self.eval(cx, expr);
        None
    }

    // java: FlowAnalyzer.java:4208 evaluate(Context, LoadRegisterNode)
    pub fn load_register(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let reg = cx.ast.get::<LoadRegister>(id).reg;
        self.eval(cx, reg);
        None
    }

    // java: FlowAnalyzer.java:4217 evaluate(Context, StoreRegisterNode)
    pub fn store_register(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let StoreRegister { reg, expr, .. } = *cx.ast.get::<StoreRegister>(id);
        self.eval(cx, reg);
        self.eval(cx, expr);
        None
    }

    // java: FlowAnalyzer.java:4227 evaluate(Context, RegisterNode)
    pub fn register(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: FlowAnalyzer.java:4232 evaluate(Context, HasNextNode)
    pub fn has_next(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: FlowAnalyzer.java:4237 evaluate(Context, BoxNode)
    pub fn box_(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: FlowAnalyzer.java:4242 evaluate(Context, CoerceNode)
    pub fn coerce(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let expr = cx.ast.get::<Coerce>(id).expr;
        self.eval(cx, expr);
        None
    }

    // java: FlowAnalyzer.java:5791 evaluate(Context, SuperExpressionNode)
    pub fn super_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let pos = query::pos(cx.ast, id);
        match self.this_contexts.last().copied() {
            Some(this_ctx::GLOBAL_THIS | this_ctx::ERROR_THIS) => {
                cx.error(pos, ErrorCode::InvalidSuperExpression, &[]);
            }
            // valid use of this
            Some(_) => {}
            None => crate::ice!(cx, pos, "this_contexts is empty"),
        }
        if let Some(expr) = cx.ast.get::<SuperExpression>(id).expr {
            self.eval(cx, expr);
        }

        if let Some(last) = self.super_context.last_mut() {
            if *last == super_ctx::SUPER_STATEMENT {
                *last = super_ctx::SUPER_ERROR2;
            }
        } else {
            crate::ice!(cx, pos, "super_context is empty");
        }
        None
    }

    // java: FlowAnalyzer.java:6065 evaluate(Context, RestExpressionNode)
    pub fn rest_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let pos = query::pos(cx.ast, id);
        cx.internal_error(pos, "RestExpressionNode not yet implemented");
        None
    }

    // java: FlowAnalyzer.java:6071 evaluate(Context, ErrorNode)
    pub fn error(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if !self.error_node_seen {
            self.error_node_seen = true;
            let ParseError {
                error_arg,
                error_code,
            } = *cx.ast.get::<ParseError>(id);
            let pos = query::pos(cx.ast, id);
            match u32::try_from(error_code)
                .ok()
                .and_then(ErrorCode::from_code)
            {
                Some(code) => {
                    let arg = cx.atoms.str(error_arg).to_owned();
                    cx.error(pos, code, &[&arg]);
                }
                None => crate::ice!(cx, pos, "ErrorNode with unknown error code {error_code}"),
            }
        }
        None
    }

    // java: FlowAnalyzer.java:6166 evaluate(Context, ParenListExpressionNode)
    pub fn paren_list_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let pos = query::pos(cx.ast, id);
        cx.internal_error(pos, "ParenListExpressionNode not yet implemented");
        None
    }

    // java: FlowAnalyzer.java:6172 evaluate(Context, ParenExpressionNode)
    pub fn paren_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let pos = query::pos(cx.ast, id);
        cx.internal_error(pos, "ParenExpressionNode not yet implemented");
        None
    }

    // java: FlowAnalyzer.java:6178 evaluate(Context, LiteralXMLNode)
    pub fn literal_xml(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if let Some(list) = cx.ast.get::<LiteralXml>(id).list {
            self.eval(cx, list);
        }
        self.fg.add_stmt_to_block();
        None
    }

    // java: FlowAnalyzer.java:6203 evaluate(Context, EmptyElementNode)
    pub fn empty_element(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: FlowAnalyzer.java:6483 evaluate(Context, TypeExpressionNode)
    pub fn type_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let TypeExpression {
            nullable_annotation,
            is_nullable,
            expr,
        } = *cx.ast.get::<TypeExpression>(id);
        let v = self.eval_required(cx, expr, id, "TypeExpressionNode.expr");
        if let Some(r) = v.and_then(Value::as_ref) {
            cx.sema.refs[r].set_nullable_annotation(nullable_annotation, is_nullable);
        }
        v
    }
}

#[cfg(test)]
mod tests;
