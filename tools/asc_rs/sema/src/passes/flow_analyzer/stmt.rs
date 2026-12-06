// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of FlowAnalyzer.java (stmt)
//!
//! Owner: WP F3. The `evaluate` arms for `StatementListNode`, `EmptyStatementNode`, `ExpressionStatementNode`, `LabeledStatementNode`, `IfStatementNode`, `SwitchStatementNode`, `CaseLabelNode`, `DoStatementNode`, `WhileStatementNode`, `ForStatementNode`, `WithStatementNode`, `ContinueStatementNode`, `BreakStatementNode`, `ReturnStatementNode`, `ThrowStatementNode`, `TryStatementNode`, `CatchClauseNode`, `FinallyClauseNode`, `SuperStatementNode`, `DefaultXMLNamespaceNode`.
//!
//! FlowAnalyzer's emitter calls go to its flow graph (`self.fg`). The
//! `Emitter` methods that `FlowGraphEmitter` does not override
//! (`PushScope`, `PopScope`, `PushCaseIndex`) do nothing in Java (the flow
//! graph's own `impl` is `null`) and are not ported; comments mark where
//! Java calls them.
//!
//! ORDERING: mirrors FlowAnalyzer.java:1115 `evaluate(Context,
//! StatementListNode)`; do not reorder. Definition hoisting decides the
//! order in which definitions are evaluated, hence slot ids, var indices and
//! the order of the initializers at the head of each block (DESIGN.md
//! §2.12).

use asc_syntax::ast::query;
use asc_syntax::ast::{
    AttributeList, BreakStatement, CallExpression, CaseLabel, CatchClause, ClassDefinition,
    ContinueStatement, DefCommon, DefaultXmlNamespace, DoStatement, ExpressionStatement,
    FinallyClause, ForStatement, IfStatement, LabeledStatement, List, MemberExpression,
    NamespaceDefinition, NodeTag, Parameter, ReturnStatement, StatementList, SuperStatement,
    SwitchStatement, ThrowStatement, TryStatement, WhileStatement, WithStatement,
};

use crate::Cx;
use crate::builder::{self, BuilderKind, BuilderTag};
use crate::cx::NO_POS;
use crate::diag::ErrorCode;
use crate::flow::bitset;
use crate::idx::{Atom, NodeId, ObjId};
use crate::object;
use crate::passes::super_ctx::{SUPER_ERROR_ES4, SUPER_ERROR2, SUPER_STATEMENT};
use crate::passes::this_ctx::{CINIT_THIS, GLOBAL_THIS, PACKAGE_THIS};
use crate::reference::{self, RefFlags};
use crate::runtime::{IF_FALSE, IF_TRUE, SLOT_GLOBAL_CV, TYPE_NONE};
use crate::value::{QName, Value, dispatch};
use asc_syntax::token::TokenKind;

use super::{CaseList, FlowAnalyzer, INTRINSIC};

const GET_TOKEN: i32 = TokenKind::Get as i32;

/// The builder kind of `obj.builder` (`None` for a builder-less object,
/// for which every Java `instanceof` test is false).
// java: n/a — `obj.builder instanceof XxxBuilder`
fn builder_tag_of(cx: &Cx, obj: ObjId) -> Option<BuilderTag> {
    cx.sema.objects[obj].builder.map(|b| cx.sema.builder_tag(b))
}

/// Replaces statement `i` of `list`, or the statement of `label` when the
/// definition sat in a labelled statement.
// java: n/a — `node.items.set(i, x)` / `label.statement = x` of evaluate(Context, StatementListNode)
fn replace_item(cx: &mut Cx, list: NodeId, i: usize, label: Option<NodeId>, with: NodeId) {
    match label {
        None => cx.ast.get_mut::<StatementList>(list).items[i] = Some(with),
        Some(label) => cx.ast.get_mut::<LabeledStatement>(label).statement = Some(with),
    }
}

impl FlowAnalyzer {
    /// `StartMethod(fun_name_stack.last(), max_params_stack.last(),
    /// max_locals_stack.last(), max_temps_stack.last(), false, 0)`: a `null`
    /// name reads as `""` (the flow graph ignores it) and `IntList.last()`
    /// of an empty list is 0.
    // java: n/a — the StartMethod call of evaluate(Context, StatementListNode), made twice
    fn start_method_for_statements(&mut self, cx: &mut Cx) {
        let name = self.fun_name_stack.last().copied().unwrap_or(Atom::EMPTY);
        let params = self.max_params_stack.last().copied().unwrap_or(0);
        let locals = self.max_locals_stack.last().copied().unwrap_or(0);
        let temps = self.max_temps_stack.last().copied().unwrap_or(0);
        self.start_method(cx, name, params, locals, temps, false, 0);
    }

    /// Hoists the block's definitions (evaluated first, last to first in
    /// the source, then re-reversed), leaves their initializers in place
    /// (or moves them to the head of the block for constants, functions
    /// and class members), finds the program's end point dominator, and
    /// then analyses every statement, starting the method at the first
    /// non-definition.
    // java: FlowAnalyzer.java:1115 evaluate(Context, StatementListNode)
    pub fn statement_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let has_pragma = cx.ast.get::<StatementList>(id).has_pragma;
        if has_pragma {
            let back = *self
                .number_usage_stack
                .last()
                .expect("asc: NPE: new NumberUsage(null)");
            let usage = cx.sema.number_usages[back];
            let block_usage = cx.sema.number_usages.push(usage);
            self.number_usage_stack.push(block_usage);
        }
        let obj = cx.scope();
        let inside_class = matches!(
            builder_tag_of(cx, obj),
            Some(BuilderTag::Instance | BuilderTag::Class)
        );

        // QUIRK: IntList.last() is 0 (global_this) on an empty list.
        let inside_cinit = self.this_contexts.last().copied().unwrap_or(GLOBAL_THIS) == CINIT_THIS;

        // `null` entries are the (never produced) non-DefinitionNode
        // definitions, e.g. a `for` with a `var` initializer; Java throws
        // an NPE on them in the second loop.
        let mut hoisted_defs: Vec<Option<NodeId>> = Vec::new();
        let instance_inits = self.instanceinits_sets.last().copied();

        {
            // iterate through the statements backwards to find the end point dominator
            let intrinsic = cx.atoms.intern(INTRINSIC);
            let len = cx.ast.get::<StatementList>(id).items.len();
            for i in (0..len).rev() {
                let Some(mut n) = cx.ast.get::<StatementList>(id).items[i] else {
                    continue;
                };
                // While iterating backwards, set aside the definitions, to be
                // processed before the other statements.

                // cn: a definition might live in a labelled node
                let mut label = None;
                if cx.ast.is::<LabeledStatement>(n) {
                    label = Some(n);
                    n = cx
                        .ast
                        .get::<LabeledStatement>(n)
                        .statement
                        .expect("asc: NPE: labelled statement without a statement");
                }
                if query::is_definition(cx.ast, n) {
                    let def = cx.ast.is::<DefCommon>(n).then_some(n);
                    let tag = cx.ast.tag(n);

                    // Every branch below hoists the definition (Java pushes
                    // it first thing in each branch). C B A
                    hoisted_defs.push(def);
                    if def.is_some()
                        && matches!(tag, NodeTag::IncludeDirective | NodeTag::ImportDirective)
                    {
                        // SPECIAL CASE (for bug 124494): hoist the directive
                        // and also leave it where it is (the same node, not
                        // a copy: PORTING.md A8).
                    } else if query::is_const(cx.ast, n) || inside_class {
                        // A const definition and its initializer go to the
                        // beginning of the block; an empty statement takes
                        // its place.
                        let empty = cx.nf(|nf| nf.empty_statement());
                        replace_item(cx, id, i, label, empty);
                    } else {
                        // Otherwise the initializer stays where the
                        // definition was, and the variable is initialized to
                        // its default value at the beginning of the block.
                        let attrs = cx
                            .ast
                            .get::<DefCommon>(
                                def.expect("asc: NPE: def.attrs of a null definition"),
                            )
                            .attrs;
                        if attrs.is_some_and(|a| query::has_attribute(cx.ast, a, intrinsic)) {
                            let empty = cx.nf(|nf| nf.empty_statement());
                            replace_item(cx, id, i, label, empty);
                        } else {
                            // Put the initializer (an empty statement if
                            // there is none) at the position of the
                            // original definition.
                            let init = Self::initializer_statement(cx, n);
                            replace_item(cx, id, i, label, init);
                        }
                    }
                } else if !self.endpoint_dominator_is_set
                    && self.loop_index == 0
                    && query::is_expression_statement(cx.ast, n)
                    && cx.get_scopes().len() == 1
                {
                    // The end point dominator is the statement that leaves
                    // the continuation value on the stack.
                    self.endpoint_dominator = Some(n);
                    self.endpoint_dominator_is_set = true;
                }
            }
        }

        let mut inits: Vec<NodeId> = Vec::new();

        {
            // Insert initializers for constants and functions at the
            // beginning of the block.
            for i in (0..hoisted_defs.len()).rev() {
                // A B C
                let def = hoisted_defs[i].expect("asc: NPE: null hoisted definition");

                // pre-process namespace definitions and attributes
                let mut is_static = false;
                let mut is_intrinsic = false;

                let tag = cx.ast.tag(def);
                let is_include = tag == NodeTag::IncludeDirective;
                let is_namespace = cx.ast.is::<NamespaceDefinition>(def);
                let is_use = matches!(tag, NodeTag::UseDirective | NodeTag::ImportDirective);
                let is_const = false; // tbd

                let attrs = cx.ast.get::<DefCommon>(def).attrs;
                if is_namespace || is_const || is_use || is_include {
                    if let Some(a) = attrs {
                        self.eval(cx, a);
                        let al = cx.ast.get::<AttributeList>(a);
                        is_static = al.has_static;
                        is_intrinsic = al.has_intrinsic;
                    }
                    self.eval(cx, def);
                } else if let Some(a) = attrs {
                    self.eval(cx, a);
                    let al = cx.ast.get::<AttributeList>(a);
                    is_static = al.has_static;
                    is_intrinsic = al.has_intrinsic;
                }

                let needs_init =
                    (!is_use && !is_namespace && !is_intrinsic && query::is_const(cx.ast, def))
                        || inside_class;

                if inside_cinit && !is_static {
                    let ii = instance_inits.expect("asc: NPE: instanceinits_sets is empty");
                    cx.ast.node_lists[ii].push(def);
                    if needs_init {
                        let init = Self::initializer_statement(cx, def);
                        cx.ast.node_lists[ii].push(init);
                    }
                } else {
                    // ISSUE: remove this special case check
                    if !is_use && !(cx.ast.is::<ClassDefinition>(def) && needs_init) {
                        inits.push(def);
                    }

                    if needs_init {
                        let init = Self::initializer_statement(cx, def);
                        inits.push(init); // A B C
                    } // otherwise, there is already a initializer at the orginal point of definition
                }
            }
        }

        // add the non-static inits to the beginning of the statements list
        // (Java inserts them one by one at index 0, last to first)
        cx.ast
            .get_mut::<StatementList>(id)
            .items
            .splice(0..0, inits.iter().map(|&n| Some(n)));

        {
            // Now rip through the statements. Java uses the list's iterator
            // (a concurrent modification would throw), so the length is
            // re-read each time.
            let mut i = 0;
            while i < cx.ast.get::<StatementList>(id).items.len() {
                let n = cx.ast.get::<StatementList>(id).items[i];
                i += 1;
                // Identity test; a `null` item equals a `null` dominator.
                if n == self.endpoint_dominator {
                    // This statement is the end point dominator: it is an
                    // implicit assignment to _cv and creates a new
                    // definition for it.
                    self.define_cv = true;
                } else if !self.endpoint_dominator_is_set {
                    // No statement leaves a continuation value; an empty
                    // value is pushed at the start of the program.
                    self.define_cv = true;
                    self.endpoint_dominator_is_set = true;
                }

                if let Some(n) = n {
                    if !self.es.doing_method && !query::is_definition(cx.ast, n) {
                        // Done with definitions: these are program statements.
                        self.start_method_for_statements(cx);
                    }
                    self.eval(cx, n);
                }
            }

            if !self.es.doing_method {
                // A block with only definitions: start the method now.
                self.start_method_for_statements(cx);
            }
        }

        if has_pragma {
            let back = self.number_usage_stack.last().copied();
            cx.ast.get_mut::<StatementList>(id).number_usage = back;
            self.number_usage_stack.pop();
        }
        None
    }

    /// Never reached through [`FlowAnalyzer::eval`] (`EmptyStatementNode`
    /// does not call its evaluator); a direct call does nothing.
    // java: FlowAnalyzer.java:1396 evaluate(Context, EmptyStatementNode)
    pub fn empty_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    /// The end point dominator (and every statement after it) defines the
    /// completion value `_cv`; other expression statements discard their
    /// value.
    // java: FlowAnalyzer.java:1410 evaluate(Context, ExpressionStatementNode)
    pub fn expression_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let expr = cx.ast.get::<ExpressionStatement>(id).expr;
        self.eval(cx, expr);

        // Var statements have empty cv's
        if self.define_cv && !cx.ast.get::<ExpressionStatement>(id).is_var_stmt {
            let gen_bits = self.fg.new_def(cx, id);
            cx.ast.get_mut::<ExpressionStatement>(id).gen_bits = gen_bits;
            let global = cx.global_scope().expect("asc: NPE: globalScope() is null");
            let cv = object::get_slot(cx, global, SLOT_GLOBAL_CV)
                .expect("asc: NPE: the global object has no _cv slot");
            let mask = bitset::def_mask(gen_bits);
            cx.sema.slots[cv].add_def_bits(mask.as_ref());
        } else {
            // node.expr is never null here
            query::void_result(cx.ast, id);
            let void = cx.void_type();
            cx.ast.get_mut::<ExpressionStatement>(id).expected_type = Some(void.obj());
        }
        None
    }

    /// Defines the label name in the label namespace (and, for a loop
    /// label, in the loop label namespace) for the duration of the
    /// statement, with the current loop index as its slot index.
    // java: FlowAnalyzer.java:1441 evaluate(Context, LabeledStatementNode)
    pub fn labeled_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let LabeledStatement {
            label,
            statement,
            is_loop_label,
            ..
        } = *cx.ast.get::<LabeledStatement>(id);
        let pos = query::pos(cx.ast, id);

        let label = label.expect("asc: NPE: labelled statement without a label");
        self.eval(cx, label);
        let mnode = cx
            .ast
            .get::<List>(label)
            .items
            .last()
            .copied()
            .flatten()
            .expect("asc: NPE: empty label list");
        // grabbing the ref as opposed to evaluating memberexpressionnode to get it (workaround)
        let r = cx.ast.get::<MemberExpression>(mnode).r#ref;
        let obj = cx.get_scopes().last().copied();

        // The label lives in the current scope, in the label namespace, with
        // the loop index as its slot index.
        let mut label_name = None;

        match r {
            None => cx.error(pos, ErrorCode::InvalidLabel, &[]),
            Some(r) => label_name = Some(cx.sema.refs[r].name),
        }

        if let Some(name) = label_name {
            let obj = obj.expect("asc: NPE: empty scope chain");
            let label_ns = cx.sema.b.label_namespace;
            if object::define_name(cx, obj, GET_TOKEN, name, label_ns, self.loop_index) == 0 {
                cx.error(pos, ErrorCode::DuplicateLabel, &[]);
            }
            // and if it is a loop label, add a name for the loop label namespace too
            let loop_label_ns = cx.sema.b.loop_label_namespace;
            if is_loop_label
                && object::define_name(cx, obj, GET_TOKEN, name, loop_label_ns, self.loop_index)
                    == 0
            {
                cx.error(pos, ErrorCode::DuplicateLabel, &[]);
            }
        }

        // Evaluate the nested statements. A break or continue naming the
        // label is resolved to the label's loop index.
        if let Some(statement) = statement {
            cx.ast.get_mut::<LabeledStatement>(id).loop_index = self.loop_index;
            // A loop label shares the loop index of its loop statement;
            // another label gets its own index so that breaks inside blocks
            // end up at the end of the block.
            if !is_loop_label {
                self.loop_index += 1;
                self.fg.label_statement_begin();
            }
            self.eval(cx, statement);

            // A loop label leaves the patching of breaks/continues to the loop.
            if !is_loop_label {
                let loop_index = cx.ast.get::<LabeledStatement>(id).loop_index;
                self.fg.label_statement_end(cx, loop_index); // patch breaks within labelled statement
                self.loop_index -= 1;
            }
        }

        // Remove the label name now that we are done with it.
        if let Some(name) = label_name {
            let obj = obj.expect("asc: NPE: empty scope chain");
            let label_ns = cx.sema.b.label_namespace;
            object::remove_name(cx, obj, GET_TOKEN, name, label_ns);
        }
        None
    }

    /// A condition with a compile-time boolean value compiles out the dead
    /// branch; otherwise both branches get flow-graph blocks.
    // java: FlowAnalyzer.java:1522 evaluate(Context, IfStatementNode)
    pub fn if_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let IfStatement {
            condition,
            then_actions,
            else_actions,
            ..
        } = *cx.ast.get::<IfStatement>(id);

        let val = self.eval(cx, condition);
        let val = val.and_then(|v| dispatch::get_value(cx, v));

        let boolean = match val {
            Some(v) => {
                let ti = dispatch::get_type(cx, v).expect("asc: NPE: getType() is null");
                let ty = cx.sema.type_infos[ti].get_type_value();
                (ty == cx.boolean_type()).then_some(v)
            }
            None => None,
        };

        if let Some(v) = boolean {
            // If there is a boolean value, use it to compile out code
            let b = match v {
                Value::Obj(o) => object::boolean_value(cx.sema, cx.atoms, o),
                // Value.booleanValue()
                Value::Ref(_) => false,
            };
            let n = cx.ast.get_mut::<IfStatement>(id);
            n.is_true = b;
            n.is_false = !b;

            if b {
                if let Some(t) = then_actions {
                    self.eval(cx, t);
                }
            } else if let Some(e) = else_actions {
                // is_false is always the case here
                self.eval(cx, e);
            }
        } else {
            self.fg.if_(cx, IF_FALSE); // if false, jump past then actions
            if let Some(t) = then_actions {
                self.eval(cx, t);
            }
            self.fg.else_(cx); // jump past else actions
            let ip = self.fg.get_ip();
            self.fg.patch_if(cx, ip); // patch target of if jump
            if let Some(e) = else_actions {
                self.eval(cx, e);
            }
            let ip = self.fg.get_ip();
            self.fg.patch_else(cx, ip); // patch target of else jump
        }
        None
    }

    /// The case expressions are evaluated after the body, as a chain of
    /// conditional blocks; a missing `default:` gets one.
    // java: FlowAnalyzer.java:1579 evaluate(Context, SwitchStatementNode)
    pub fn switch_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let SwitchStatement {
            expr, statements, ..
        } = *cx.ast.get::<SwitchStatement>(id);

        let t = self.fg.allocate_temp(); // approximation of actual temp usage.

        self.case_exprs.push(CaseList::default());
        self.fg.switch_begin(cx); // jump past statements
        if let Some(statements) = statements {
            self.inside_switch += 1;
            cx.ast.get_mut::<SwitchStatement>(id).loop_index = self.loop_index;
            self.loop_index += 1;
            self.eval(cx, statements);
            self.loop_index -= 1;
            self.inside_switch -= 1;
        }
        let loop_index = cx.ast.get::<SwitchStatement>(id).loop_index;

        // See if there is a default case. If not, then add one.
        {
            let case_expr = self
                .case_exprs
                .last_mut()
                .expect("asc: NPE: case_exprs is empty");
            if !case_expr.has_default {
                // no default label, lets add one.
                case_expr.exprs.push(None);
                self.fg.case_label(cx, true); // default, just in case there wasn't one yet.
                self.fg.break_(cx, loop_index); // default loop_index
            }
        }

        self.fg.break_(cx, loop_index); // Last chance break, in case there isn't one
        let ip = self.fg.get_ip();
        self.fg.patch_switch_begin(cx, ip); // patches initial jump past statements
        let expr = expr.expect("asc: NPE: switch without an expression");
        self.eval(cx, expr); // leaves value of governing expr on stack

        {
            let case_expr = self
                .case_exprs
                .pop()
                .expect("asc: NPE: case_exprs is empty");
            let mut case_index = 0;
            for &e in &case_expr.exprs {
                match e {
                    // skip default (expr == 0); Java records its index for
                    // PushCaseIndex only
                    None => {}
                    // do operands
                    Some(e) => {
                        self.eval(cx, e);
                    }
                }

                self.fg.if_(cx, IF_FALSE); // if false, jump past then actions
                // PushCaseIndex(case_index): not overridden by the flow graph
                self.fg.else_(cx); // jump past else actions
                let ip = self.fg.get_ip();
                self.fg.patch_if(cx, ip); // patch target of if jump
                case_index += 1;
            }
            // PushCaseIndex(default_index): not overridden by the flow graph
            while case_index != 0 {
                case_index -= 1;
                let ip = self.fg.get_ip();
                self.fg.patch_else(cx, ip); // patch target of else jumps
            }
        }
        self.fg.switch_table(cx); // jumps to addr for case index
        // Switches have no continues; this pops the empty continue list.
        self.fg.patch_continue(cx, loop_index);
        self.fg.patch_break(cx, loop_index); // patches jump past switch table

        self.fg.free_temp(t);
        None
    }

    /// Records the label (`None` for `default:`) and starts its block; the
    /// node is moved into the block of its statements so that dead-code
    /// removal keeps it.
    // java: FlowAnalyzer.java:1673 evaluate(Context, CaseLabelNode)
    pub fn case_label(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let label = cx.ast.get::<CaseLabel>(id).label;
        let case_list = self
            .case_exprs
            .last_mut()
            .expect("asc: NPE: case label outside a switch");
        case_list.exprs.push(label);
        let mut duplicate_default = false;
        if label.is_none() {
            // this is a default label
            if case_list.has_default {
                duplicate_default = true;
            } else {
                case_list.has_default = true;
            }
        }
        if duplicate_default {
            let pos = query::pos(cx.ast, id);
            cx.error(pos, ErrorCode::MultipleSwitchDefaults, &[]);
        }
        self.fg.case_label(cx, label.is_none()); // indicate if is default
        // reset the block of this node so that it is in the same block as
        // the statements which it corresponds to.
        cx.ast[id].block = None;
        self.check_feature(cx, id);
        None
    }

    // java: FlowAnalyzer.java:1711 evaluate(Context, DoStatementNode)
    pub fn do_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let DoStatement {
            statements, expr, ..
        } = *cx.ast.get::<DoStatement>(id);

        self.fg.loop_begin(cx);
        let ip = self.fg.get_ip();
        self.fg.patch_loop_begin(cx, ip);
        if let Some(statements) = statements {
            self.inside_loop += 1;
            cx.ast.get_mut::<DoStatement>(id).loop_index = self.loop_index;
            self.loop_index += 1;
            self.eval(cx, statements);
            self.loop_index -= 1;
            self.inside_loop -= 1; // because loop_index inlcudes labeled statements
        }
        let loop_index = cx.ast.get::<DoStatement>(id).loop_index;
        self.fg.patch_continue(cx, loop_index);
        if let Some(expr) = expr {
            self.eval(cx, expr);
        }
        self.fg.loop_end(cx, IF_TRUE);
        self.fg.patch_break(cx, loop_index);
        None
    }

    // java: FlowAnalyzer.java:1747 evaluate(Context, WhileStatementNode)
    pub fn while_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let WhileStatement {
            expr, statement, ..
        } = *cx.ast.get::<WhileStatement>(id);

        self.fg.loop_begin(cx);
        if let Some(statement) = statement {
            self.inside_loop += 1;
            cx.ast.get_mut::<WhileStatement>(id).loop_index = self.loop_index;
            self.loop_index += 1;
            self.eval(cx, statement);
            self.loop_index -= 1;
            self.inside_loop -= 1;
        }
        let loop_index = cx.ast.get::<WhileStatement>(id).loop_index;
        let ip = self.fg.get_ip();
        self.fg.patch_loop_begin(cx, ip);
        self.fg.patch_continue(cx, loop_index);

        if let Some(expr) = expr {
            self.eval(cx, expr);
        }
        self.fg.loop_end(cx, IF_TRUE);
        self.fg.patch_break(cx, loop_index);
        None
    }

    /// A definition as initializer is replaced by the expression of its
    /// initializer statement (an ICE, like Java's `ClassCastException`, if
    /// that is not an expression statement).
    // java: FlowAnalyzer.java:1784 evaluate(Context, ForStatementNode)
    pub fn for_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let ForStatement {
            initialize,
            test,
            increment,
            statement,
            ..
        } = *cx.ast.get::<ForStatement>(id);

        if let Some(mut initialize) = initialize {
            if query::is_definition(cx.ast, initialize) {
                let es = Self::initializer_statement(cx, initialize);
                initialize = cx.ast.get::<ExpressionStatement>(es).expr;
                cx.ast.get_mut::<ForStatement>(id).initialize = Some(initialize);
            }
            self.eval(cx, initialize);
        }
        self.fg.loop_begin(cx);
        if let Some(statement) = statement {
            self.inside_loop += 1;
            cx.ast.get_mut::<ForStatement>(id).loop_index = self.loop_index;
            self.loop_index += 1;
            self.eval(cx, statement);
            self.loop_index -= 1;
            self.inside_loop -= 1;
        }
        let loop_index = cx.ast.get::<ForStatement>(id).loop_index;
        self.fg.patch_continue(cx, loop_index);

        if let Some(increment) = increment {
            self.eval(cx, increment);
        }
        let ip = self.fg.get_ip();
        self.fg.patch_loop_begin(cx, ip);

        if let Some(test) = test {
            self.eval(cx, test);
        }

        self.fg.loop_end(cx, IF_TRUE);
        self.fg.patch_break(cx, loop_index);
        None
    }

    /// The body runs in a fresh `with` scope object; `statics.withDepth` is
    /// its depth on the scope chain.
    // java: FlowAnalyzer.java:1835 evaluate(Context, WithStatementNode)
    pub fn with_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let WithStatement {
            expr, statement, ..
        } = *cx.ast.get::<WithStatement>(id);
        if let Some(expr) = expr {
            self.eval(cx, expr);
        }

        // PushScope(): not overridden by the flow graph

        let bui = cx.sema.new_builder(builder::with::new());
        let activation = object::new_built(cx, bui, None);
        cx.ast.get_mut::<WithStatement>(id).activation = Some(activation);

        cx.push_scope(activation);

        if !self.with_used_stack.is_empty() {
            self.with_used_stack.pop();
            self.with_used_stack.push(1);
        }

        let save_with_depth = cx.sema.statics.with_depth;
        cx.sema.statics.with_depth = cx.get_scopes().len() as i32 - 1;

        if let Some(statement) = statement {
            self.eval(cx, statement);
        }

        cx.sema.statics.with_depth = save_with_depth;

        // PopScope(): not overridden by the flow graph

        cx.pop_scope();
        None
    }

    /// `continue label` resolves the label in the loop label namespace; its
    /// slot index is the target loop index.
    // java: FlowAnalyzer.java:1879 evaluate(Context, ContinueStatementNode)
    pub fn continue_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let label = cx.ast.get::<ContinueStatement>(id).id;
        if let Some(label) = label {
            let val = self.eval(cx, label);
            if let Some(r) = val.and_then(Value::as_ref) {
                let ns = cx.sema.b.loop_label_namespace;
                let loop_index = Self::resolve_label(cx, r, ns);
                cx.ast.get_mut::<ContinueStatement>(id).loop_index = loop_index;
            }

            if self.inside_loop < 0 {
                // it is an error
                cx.ast.get_mut::<ContinueStatement>(id).loop_index = -1;
            }
        } else if self.inside_loop > 0 {
            // target is outside of current loop
            cx.ast.get_mut::<ContinueStatement>(id).loop_index = self.loop_index - 1;
        } else {
            // otherwise, it is an error
            cx.ast.get_mut::<ContinueStatement>(id).loop_index = -1;
        }

        let loop_index = cx.ast.get::<ContinueStatement>(id).loop_index;
        if loop_index < 0 {
            let pos = query::pos(cx.ast, id);
            cx.error(pos, ErrorCode::ContinueHasNoTarget, &[]);
        }

        self.fg.continue_(cx, loop_index);
        None
    }

    /// The label lookup of `break label` / `continue label`: qualify the
    /// reference with the label namespace, bind it in the innermost scope,
    /// and read its get slot index (the label's loop index).
    // java: n/a — the shared ref.setQualifier/setBase/setKind/getSlot sequence of the Break/Continue arms
    fn resolve_label(cx: &mut Cx, r: crate::idx::RefId, ns: crate::namespace::NsId) -> i32 {
        reference::set_qualifier(cx, r, ns);
        cx.sema.refs[r].base = cx.get_scopes().last().copied();
        cx.sema.refs[r].set_kind(GET_TOKEN);
        reference::get_slot(cx, r, GET_TOKEN); // does the lookup
        cx.sema.refs[r].get_slot_index(GET_TOKEN)
    }

    /// `break label` resolves the label in the label namespace; a plain
    /// `break` targets the innermost loop or switch.
    // java: FlowAnalyzer.java:1933 evaluate(Context, BreakStatementNode)
    pub fn break_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let label = cx.ast.get::<BreakStatement>(id).id;
        if let Some(label) = label {
            let val = self.eval(cx, label);
            if let Some(r) = val.and_then(Value::as_ref) {
                let ns = cx.sema.b.label_namespace;
                let loop_index = Self::resolve_label(cx, r, ns);
                cx.ast.get_mut::<BreakStatement>(id).loop_index = loop_index;
            }
        } else if self.inside_loop > 0 || self.inside_switch > 0 {
            // subtract 1 since we are now inside the loop.
            cx.ast.get_mut::<BreakStatement>(id).loop_index = self.loop_index - 1;
        } else {
            // break without expression must have loop target
            cx.ast.get_mut::<BreakStatement>(id).loop_index = -1;
        }

        //TODO improve this error to suggest {} blocks
        let loop_index = cx.ast.get::<BreakStatement>(id).loop_index;
        if loop_index < 0 {
            let pos = query::pos(cx.ast, id);
            cx.error(pos, ErrorCode::BreakHasNoTarget, &[]);
        }

        self.fg.break_(cx, loop_index);
        None
    }

    /// Ends the block (returns are not allowed in static, package or global
    /// initializers); a `return` ends the "super() allowed" region.
    // java: FlowAnalyzer.java:1980 evaluate(Context, ReturnStatementNode)
    pub fn return_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let pos = query::pos(cx.ast, id);
        // QUIRK: IntList.last() is 0 (global_this) on an empty list.
        let this_context = self.this_contexts.last().copied().unwrap_or(GLOBAL_THIS);
        if this_context == CINIT_THIS {
            cx.error(pos, ErrorCode::CannotReturnFromStaticInit, &[]);
        } else if this_context == PACKAGE_THIS {
            cx.error(pos, ErrorCode::CannotReturnFromPackageInit, &[]);
        } else if this_context == GLOBAL_THIS
            && builder_tag_of(cx, cx.scope()) == Some(BuilderTag::Global)
        {
            cx.error(pos, ErrorCode::CannotReturnFromGlobalInit, &[]);
        }

        if let Some(expr) = cx.ast.get::<ReturnStatement>(id).expr {
            self.eval(cx, expr);
        }
        self.fg.return_(cx, TYPE_NONE);

        self.end_super_statement_region();
        None
    }

    /// `if (super_context.last() == super_statement) super_context.set(
    /// super_context.size()-1, super_error2)`: after a return or throw,
    /// `super()` is no longer allowed.
    // java: n/a — the super_context update shared by the Return and Throw arms
    fn end_super_statement_region(&mut self) {
        // QUIRK: IntList.last() is 0 (super_statement) on an empty list, and
        // the `set(-1, …)` that follows throws.
        if self
            .super_context
            .last()
            .copied()
            .unwrap_or(SUPER_STATEMENT)
            == SUPER_STATEMENT
        {
            *self
                .super_context
                .last_mut()
                .expect("asc: ArrayIndexOutOfBoundsException: super_context is empty") =
                SUPER_ERROR2;
        }
    }

    /// A synthetic `throw` (inserted by NodeFactory into catch blocks for
    /// `finally`) does not end the block.
    // java: FlowAnalyzer.java:2022 evaluate(Context, ThrowStatementNode)
    pub fn throw_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if let Some(expr) = cx.ast.get::<ThrowStatement>(id).expr {
            self.eval(cx, expr);
        }
        // cn: don't call FlowGraphEmitter's Throw() for the synthetic throw,
        // because we aren't really exiting the block.
        if !query::is_synthetic(cx.ast, id) {
            self.fg.throw(cx);
        }

        self.end_super_statement_region();
        None
    }

    // java: FlowAnalyzer.java:2053 evaluate(Context, TryStatementNode)
    pub fn try_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let TryStatement {
            tryblock,
            catchlist,
            finallyblock,
            ..
        } = *cx.ast.get::<TryStatement>(id);

        // Evaluate the try {} block
        self.fg.try_(cx, finallyblock.is_some());
        if let Some(tryblock) = tryblock {
            self.eval(cx, tryblock);
        }

        // Generate the catch blocks
        self.fg.catch_clauses_begin();
        if let Some(catchlist) = catchlist {
            self.eval(cx, catchlist);
        }
        self.fg.catch_clauses_end(cx);
        if let Some(finallyblock) = finallyblock {
            self.eval(cx, finallyblock);
        }
        self.fg.finally_clause_end();
        None
    }

    /// The clause runs in a fresh catch scope; the parameter's type
    /// reference is resolved like a variable's type annotation.
    // java: FlowAnalyzer.java:2088 evaluate(Context, CatchClauseNode)
    pub fn catch_clause(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let CatchClause {
            parameter,
            statements,
            ..
        } = *cx.ast.get::<CatchClause>(id);

        let catch_builder = cx.sema.new_builder(builder::catch::new());
        let no_type = cx.no_type();
        let activation = object::new_built(cx, catch_builder, Some(no_type));
        cx.ast.get_mut::<CatchClause>(id).activation = Some(activation);
        cx.push_scope(activation);

        if let Some(parameter) = parameter {
            if let BuilderKind::Catch(c) = &mut cx.sema.builders[catch_builder].kind {
                c.has_parameter = true;
            }

            self.eval(cx, parameter);

            let Parameter {
                typeref, r#type, ..
            } = *cx.ast.get::<Parameter>(parameter);

            // parameter->type was evaluated when we called parameter->evaluate()
            if typeref.is_some() {
                cx.ast.get_mut::<CatchClause>(id).typeref = typeref;
            }

            if let Some(ty) = r#type {
                self.add_all_unresolved(cx, self.rt_unresolved_sets.last().copied());
                self.unresolved.clear();

                let val = self.eval(cx, ty);
                let typeref = val.and_then(Value::as_ref);
                cx.ast.get_mut::<CatchClause>(id).typeref = typeref;

                if let Some(typeref) = typeref {
                    cx.sema.refs[typeref]
                        .flags
                        .insert(RefFlags::TYPE_ANNOTATION);
                }

                let obj = cx.scope();
                let is_activation = cx.sema.objects[obj]
                    .builder
                    .is_some_and(|b| cx.sema.builders[b].is_activation());
                if is_activation {
                    self.add_all_unresolved(cx, self.body_unresolved_sets.last().copied());
                } else {
                    self.add_all_unresolved(cx, self.ce_unresolved_sets.last().copied());
                }
                self.unresolved.clear();
            }
        }

        // Catch(null, null)
        self.fg.catch(cx, None, &QName::new(None, Atom::EMPTY));

        // Reset the block of the Catch node
        cx.ast[id].block = None;
        self.check_feature(cx, id);

        if let Some(statements) = statements {
            self.eval(cx, statements);
            // IntList.removeLast() on an empty list removes nothing.
            self.exceptions_used_stack.pop();
            self.exceptions_used_stack.push(1);
        }

        cx.pop_scope();
        None
    }

    // java: FlowAnalyzer.java:2161 evaluate(Context, FinallyClauseNode)
    pub fn finally_clause(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let FinallyClause {
            statements,
            default_catch,
        } = *cx.ast.get::<FinallyClause>(id);
        let default_catch = default_catch.expect("asc: NPE: finally clause without default_catch");
        self.eval(cx, default_catch);
        if let Some(statements) = statements {
            self.eval(cx, statements);
        }
        None
    }

    /// `super(args)` is allowed once, before any this/super/return/throw,
    /// in an instance constructor; it records the base class prototype.
    // java: FlowAnalyzer.java:5815 evaluate(Context, SuperStatementNode)
    pub fn super_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let pos = query::pos(cx.ast, id);
        // QUIRK: IntList.last() is 0 (super_statement) on an empty list.
        match self
            .super_context
            .last()
            .copied()
            .unwrap_or(SUPER_STATEMENT)
        {
            SUPER_STATEMENT => {
                let index = cx.get_scopes().len() as i32 - 2;
                let obj = cx.scope_at(index);
                let bui = cx.sema.objects[obj]
                    .builder
                    .filter(|&b| cx.sema.builder_tag(b) == BuilderTag::Instance);
                match bui {
                    None => cx.internal_error(
                        NO_POS,
                        "internal error: super statement outside of instance constructor",
                    ),
                    Some(b) => {
                        if let Some(i) = cx.sema.builders[b].as_instance_mut() {
                            i.calls_super_ctor = true;
                        }
                    }
                }

                let call = cx
                    .ast
                    .get::<SuperStatement>(id)
                    .call
                    .expect("asc: NPE: super statement without a call");
                if let Some(args) = cx.ast.get::<CallExpression>(call).args {
                    self.eval(cx, args);
                }
                let ti = cx.sema.objects[obj]
                    .ty
                    .expect("asc: NPE: super statement scope without a type");
                let ty = cx.sema.type_infos[ti].get_type_value();
                let baseobj = match cx.sema.type_data(ty).baseclass {
                    Some(basecls) => cx.sema.type_data(basecls).prototype,
                    None => {
                        let no_type = cx.no_type();
                        cx.sema.type_data(no_type).prototype
                    }
                };
                cx.ast.get_mut::<SuperStatement>(id).baseobj = baseobj;
                *self
                    .super_context
                    .last_mut()
                    .expect("asc: ArrayIndexOutOfBoundsException: super_context is empty") =
                    SUPER_ERROR2;
            }
            SUPER_ERROR2 => cx.error(pos, ErrorCode::IllegalSuperStatement, &[]),
            SUPER_ERROR_ES4 => cx.error(pos, ErrorCode::InvalidES4SuperStatement, &[]),
            // super_error, default
            _ => cx.error(pos, ErrorCode::InvalidSuperStatement, &[]),
        }
        None
    }

    // java: FlowAnalyzer.java:6208 evaluate(Context, DefaultXMLNamespaceNode)
    pub fn default_xml_namespace(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if let Some(expr) = cx.ast.get::<DefaultXmlNamespace>(id).expr {
            self.eval(cx, expr);
        }
        None
    }
}

#[cfg(test)]
mod tests;
