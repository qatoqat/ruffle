// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ConstantEvaluator.java (preprocess)
//!
//! Owner: WP G1.
//!
//! Helpers that live here: `PreprocessDefinitionTypeInfo` (all overloads), `checkDefaultValue`, `matchSignatures`, `checkInterfaceMethods`/`checkClassInterfaceMethods`/`checkInterfaceInterfaceMethods`, `compareTypeInfos`.
//!
//! `PreprocessDefinitionTypeInfo` sets the `type`, `types` and
//! `decl_styles` of every definition's slot before the main pass, so that
//! calls and assignments that precede a definition already see its
//! signature. Overload names (NAMING.md R9, by the node type):
//! `preprocess_definition_type_info` is the `ProgramNode` one (the driver's
//! entry point), the others carry the node type as a suffix.
//!
//! **Aliasing.** Java's `slot.setTypes(list)` shares the list with the
//! `ParameterListNode` (and the class slot shares the constructor slot's).
//! The port copies. The lists are complete when they are shared (the
//! parameter list is filled first) and nothing in asc appends to a shared,
//! non-empty one; the one append to an empty list (`SuperStatementNode`, G3)
//! needs a constructor whose `ParameterListNode` has no items, which the
//! parser never builds (no parameters means no `ParameterListNode`).

use asc_syntax::ast::{
    CallExpression, CatchClause, ClassDefinition, DefCommon, DoStatement, ExpressionStatement,
    FinallyClause, ForStatement, FunctionCommon, FunctionDefinition, FunctionSignature,
    IfStatement, LabeledStatement, List, MemberExpression, NodeTag, Parameter, ParameterList,
    Program, SetExpression, StatementList, SwitchStatement, TryStatement, VariableBinding,
    VariableDefinition, query,
};
use asc_syntax::token::TokenKind;

use crate::Cx;
use crate::builder::{self, REMOVE_BUILDER_NAMES};
use crate::diag::ErrorCode;
use crate::idx::{Atom, NodeId, ObjId, RefId, SlotId, TypeInfoId};
use crate::names::NameKind;
use crate::numeric::{NumberConstantExt, NumberUsage};
use crate::runtime::{
    TYPE_ARRAY, TYPE_BOOLEAN, TYPE_DECIMAL, TYPE_DOUBLE, TYPE_FUNCTION, TYPE_INT, TYPE_NONE,
    TYPE_NULL, TYPE_OBJECT, TYPE_STRING, TYPE_TYPE, TYPE_UINT, TYPE_VOID, TYPE_XML,
};
use crate::session::Sema;
use crate::slot::param::{PARAM_OPTIONAL, PARAM_REQUIRED, PARAM_REST, PARAM_VOID};
use crate::types::{self, TypeId};
use crate::value::Value;
use crate::walkers::InterfaceWalker;
use crate::{object, reference};

use super::ConstantEvaluator;

/// Runs `k` with the node's own context current (Java: `Context cx =
/// node.cx;`, used by the definition arms "for error reporting"). The
/// context of a node is the file it was parsed in ([`asc_syntax::ast::Node::file`]);
/// a node of the current file needs no switch. Java uses the other
/// `Context` object as it is, without `switchToContext`, so only the
/// current file changes (no unresolved-namespace hand-over as in
/// [`Cx::enter_file`]).
// java: n/a — `Context cx = node.cx` (switch to the context the node was parsed in)
pub(super) fn with_node_cx<R>(cx: &mut Cx, id: NodeId, k: impl FnOnce(&mut Cx) -> R) -> R {
    let f = cx.ast[id].file;
    if f == cx.file {
        return k(cx);
    }
    let prev = std::mem::replace(&mut cx.file, f);
    let r = k(cx);
    cx.file = prev;
    r
}

/// The `TypeInfo` a resolved type annotation stands for:
/// `typeval != null ? (typeref.has_nullable_anno ? typeval.getTypeInfo(
/// typeref.is_nullable) : typeval.getDefaultTypeInfo()) : null`, where
/// `typeval` is the slot's value if it is a `TypeValue`.
// java: n/a — the type-annotation idiom of ConstantEvaluator.java:2998, :3194, :3260, :405
pub(super) fn typeref_type_info(
    cx: &mut Cx,
    typeref: RefId,
    typeslot: Option<SlotId>,
) -> Option<TypeInfoId> {
    let tv = typeslot
        .and_then(|s| cx.sema.slots[s].get_value())
        .and_then(Value::as_obj)
        .and_then(|o| cx.sema.try_type(o))?;
    let (has_anno, nullable) = {
        let r = &cx.sema.refs[typeref];
        (r.has_nullable_anno, r.is_nullable)
    };
    Some(if has_anno {
        types::get_type_info(cx.sema, tv, nullable)
    } else {
        types::get_default_type_info(cx.sema, tv)
    })
}

/// `cx.noType().getDefaultTypeInfo()`.
// java: n/a — `cx.noType().getDefaultTypeInfo()`
pub(super) fn no_type_info(cx: &mut Cx) -> TypeInfoId {
    let t = cx.no_type();
    types::get_default_type_info(cx.sema, t)
}

/// `cx.voidType().getDefaultTypeInfo()`.
// java: n/a — `cx.voidType().getDefaultTypeInfo()`
pub(super) fn void_type_info(cx: &mut Cx) -> TypeInfoId {
    let t = cx.void_type();
    types::get_default_type_info(cx.sema, t)
}

/// `type.prototype` of a `TypeValue`, as a `Value`.
// java: n/a — `xxxType().prototype`
pub(super) fn type_prototype(cx: &Cx, t: TypeId) -> Option<Value> {
    cx.sema.type_data(t).prototype.map(Value::Obj)
}

/// `typeInfo.getPrototype()`, as a `Value`.
// java: n/a — `TypeInfo.getPrototype()` (TypeInfo.java:122) as a `Value`
pub(super) fn ti_prototype(cx: &mut Cx, ti: TypeInfoId) -> Option<Value> {
    types::ti_get_prototype(cx.sema, ti).map(Value::Obj)
}

/// `node.attrs != null && node.attrs.hasStatic` parts of the static test.
// java: n/a — `dn.attrs` / `dn.attrs.hasStatic`
fn def_has_static(cx: &Cx, def: &DefCommon) -> Option<bool> {
    def.attrs
        .map(|a| cx.ast.get::<asc_syntax::ast::AttributeList>(a).has_static)
}

/// The items of a `StatementListNode`, copied out (index loops over a list
/// the callee may not change).
// java: n/a — `stmtlist.items`
fn stmt_items(cx: &Cx, id: NodeId) -> Vec<Option<NodeId>> {
    cx.ast.get::<StatementList>(id).items.clone()
}

/// `x instanceof StatementListNode ? (StatementListNode) x : null`.
// java: n/a — `instanceof StatementListNode`
fn as_stmt_list(cx: &Cx, id: Option<NodeId>) -> Option<NodeId> {
    id.filter(|&n| cx.ast.tag(n) == NodeTag::StatementList)
}

/// Java `ObjectValue.setInitOnly(boolean)` (not overridden by the wrapper:
/// a wrapper keeps its own flag).
// java: ObjectValue.java:893 setInitOnly(boolean)
pub(super) fn set_init_only(sema: &mut Sema, ob: ObjId, b: bool) {
    sema.objects[ob]
        .flags
        .set(crate::value::ObjFlags::INIT_ONLY_VIEW, b);
}

impl ConstantEvaluator {
    /// Preprocesses the program's definitions once (`typeInfoPreprocessing_
    /// complete`), then resolves the unresolved namespaces. ScriptCompiler
    /// calls this for every file before any ConstantEvaluator pass.
    // java: ConstantEvaluator.java:101 PreprocessDefinitionTypeInfo(Context, ProgramNode)
    pub fn preprocess_definition_type_info(&mut self, cx: &mut Cx, pn: NodeId) {
        // Mxmlc needs to call PreprocessTypeInfo on all source files prior to
        // the normal CE evaluation of each source file. This flag prevents us
        // from performing this step twice in that case.
        if !self.type_info_preprocessing_complete {
            let statements = cx
                .ast
                .get::<Program>(pn)
                .statements
                .expect("asc: NPE: ProgramNode.statements is null");
            let items = stmt_items(cx, statements);
            self.preprocess_definition_type_info_list(cx, &items, false);
            cx.process_unresolved_namespaces();
        }
        self.type_info_preprocessing_complete = true;
    }

    /// Every imported class, then the imported program's top-level
    /// definitions.
    // java: ConstantEvaluator.java:114 PreprocessDefinitionTypeInfo(Context, BinaryProgramNode)
    pub(super) fn preprocess_definition_type_info_binary_program(
        &mut self,
        cx: &mut Cx,
        node: NodeId,
    ) {
        let (clsdefs, statements) = {
            let p = cx.ast.get::<Program>(node);
            (p.clsdefs, p.statements)
        };
        let clsdefs = cx.ast.node_lists
            [clsdefs.expect("asc: NPE: BinaryProgramNode.clsdefs is null")]
        .clone();
        for cls_def in clsdefs {
            self.preprocess_definition_type_info_class_definition(cx, cls_def);
        }

        let statements = statements.expect("asc: NPE: BinaryProgramNode.statements is null");
        let items = stmt_items(cx, statements);
        self.preprocess_definition_type_info_list(cx, &items, false);
    }

    /// The definitions of `def_list` whose `static`-ness is `static_context`
    /// (non-static also takes unattributed ones), plus function expressions
    /// passed to calls and assignments, nested statement lists, and (outside
    /// static context) the bodies of `if`/`for`/`while`/`do`/`catch`/
    /// `finally`/`switch`/`try`. The one-argument overload passes
    /// `static_context = false` (R3).
    // java: ConstantEvaluator.java:129 PreprocessDefinitionTypeInfo(Context, ObjectList<Node>, boolean) + :124
    pub(super) fn preprocess_definition_type_info_list(
        &mut self,
        cx: &mut Cx,
        def_list: &[Option<NodeId>],
        static_context: bool,
    ) {
        for &it in def_list {
            let mut it = it;
            if let Some(n) = it
                && cx.ast.tag(n) == NodeTag::LabeledStatement
            {
                it = cx.ast.get::<LabeledStatement>(n).statement;
            }
            // A null item is an instance of nothing.
            let Some(it) = it else { continue };
            let dn = cx.ast.try_get::<DefCommon>(it).copied();

            let static_ok = dn.is_some_and(|dn| {
                let has_static = def_has_static(cx, &dn);
                has_static == Some(static_context)
                    || (!static_context && (has_static.is_none() || has_static == Some(false)))
            });
            if static_ok {
                if cx.ast.is::<ClassDefinition>(it) {
                    self.preprocess_definition_type_info_class_definition(cx, it);
                } else if cx.ast.is::<FunctionDefinition>(it) {
                    self.preprocess_definition_type_info_function_definition(cx, it);
                } else if cx.ast.is::<VariableDefinition>(it) {
                    self.preprocess_definition_type_info_variable_definition(cx, it);
                }
                // else we don't care
            } else if let Some(&MemberExpression { selector, .. }) =
                cx.ast.try_get::<MemberExpression>(it)
            {
                if let Some(se) = cx.ast.try_get::<SetExpression>(selector) {
                    let first_arg = se.args.and_then(|args| {
                        let items = &cx.ast.get::<asc_syntax::ast::ArgumentList>(args).items;
                        *items.first().expect(
                            "asc: IndexOutOfBoundsException: SetExpressionNode without arguments",
                        )
                    });
                    if let Some(first_arg) = first_arg {
                        if cx.ast.is::<FunctionDefinition>(first_arg) {
                            self.preprocess_definition_type_info_function_definition(cx, first_arg);
                        } else if cx.ast.tag(first_arg) == NodeTag::FunctionCommon {
                            self.preprocess_definition_type_info_function_common(cx, first_arg);
                        }
                    }
                } else if let Some(ce) = cx.ast.try_get::<CallExpression>(selector)
                    && let Some(args) = ce.args
                {
                    let items = cx
                        .ast
                        .get::<asc_syntax::ast::ArgumentList>(args)
                        .items
                        .clone();
                    for arg in items.into_iter().flatten() {
                        if cx.ast.is::<FunctionDefinition>(arg) {
                            self.preprocess_definition_type_info_function_definition(cx, arg);
                        } else if cx.ast.tag(arg) == NodeTag::FunctionCommon {
                            self.preprocess_definition_type_info_function_common(cx, arg);
                        }
                    }
                }
            } else if let Some(&ExpressionStatement { expr, .. }) =
                cx.ast.try_get::<ExpressionStatement>(it)
            {
                if let Some(l) = cx.ast.try_get::<List>(expr) {
                    let items = l.items.clone();
                    self.preprocess_definition_type_info_list(cx, &items, false);
                }
            } else if cx.ast.tag(it) == NodeTag::BinaryProgram {
                self.preprocess_definition_type_info_binary_program(cx, it);
            } else if cx.ast.tag(it) == NodeTag::StatementList {
                let items = stmt_items(cx, it);
                self.preprocess_definition_type_info_list(cx, &items, static_context);
            } else if !static_context {
                // Deal with blocks created for for, with, try, catch, and
                // finally clauses. Their statementLists are included as
                // elements within the host statementlist and can contain
                // their own definitions.
                self.preprocess_definition_type_info_block(cx, it);
            }
        }
    }

    /// The `static_context == false` tail of the list overload: the
    /// statement lists nested in compound statements.
    // java: ConstantEvaluator.java:191 PreprocessDefinitionTypeInfo(Context, ObjectList<Node>, boolean) (block statements)
    fn preprocess_definition_type_info_block(&mut self, cx: &mut Cx, it: NodeId) {
        match cx.ast.tag(it) {
            // `stln` (unreachable: handled by the caller's StatementList branch)
            NodeTag::StatementList => {
                let items = stmt_items(cx, it);
                self.preprocess_definition_type_info_list(cx, &items, false);
            }
            NodeTag::IfStatement => {
                let IfStatement {
                    then_actions,
                    else_actions,
                    ..
                } = *cx.ast.get::<IfStatement>(it);
                if let Some(sln) = as_stmt_list(cx, then_actions) {
                    let items = stmt_items(cx, sln);
                    self.preprocess_definition_type_info_list(cx, &items, false);
                }
                if let Some(sln) = as_stmt_list(cx, else_actions) {
                    let items = stmt_items(cx, sln);
                    self.preprocess_definition_type_info_list(cx, &items, false);
                }
            }
            NodeTag::ForStatement => {
                let statement = cx.ast.get::<ForStatement>(it).statement;
                if let Some(sln) = as_stmt_list(cx, statement) {
                    let items = stmt_items(cx, sln);
                    self.preprocess_definition_type_info_list(cx, &items, false);
                }
            }
            NodeTag::WhileStatement => {
                let statement = cx.ast.get::<asc_syntax::ast::WhileStatement>(it).statement;
                if let Some(sln) = as_stmt_list(cx, statement) {
                    let items = stmt_items(cx, sln);
                    self.preprocess_definition_type_info_list(cx, &items, false);
                }
            }
            NodeTag::DoStatement => {
                let statements = cx.ast.get::<DoStatement>(it).statements;
                if let Some(sln) = as_stmt_list(cx, statements) {
                    let items = stmt_items(cx, sln);
                    self.preprocess_definition_type_info_list(cx, &items, false);
                }
            }
            NodeTag::CatchClause => {
                let CatchClause {
                    statements,
                    activation,
                    ..
                } = *cx.ast.get::<CatchClause>(it);
                if let Some(statements) = statements {
                    cx.push_scope(
                        activation.expect("asc: NPE: CatchClauseNode.activation is null"),
                    );
                    let items = stmt_items(cx, statements);
                    self.preprocess_definition_type_info_list(cx, &items, false);
                    cx.pop_scope();
                }
            }
            NodeTag::FinallyClause => {
                if let Some(statements) = cx.ast.get::<FinallyClause>(it).statements {
                    let items = stmt_items(cx, statements);
                    self.preprocess_definition_type_info_list(cx, &items, false);
                }
            }
            NodeTag::SwitchStatement => {
                if let Some(statements) = cx.ast.get::<SwitchStatement>(it).statements {
                    let items = stmt_items(cx, statements);
                    self.preprocess_definition_type_info_list(cx, &items, false);
                }
            }
            NodeTag::TryStatement => {
                let TryStatement {
                    tryblock,
                    catchlist,
                    finallyblock,
                    ..
                } = *cx.ast.get::<TryStatement>(it);
                if let Some(tryblock) = tryblock {
                    let items = stmt_items(cx, tryblock);
                    self.preprocess_definition_type_info_list(cx, &items, false);
                }
                if let Some(catchlist) = catchlist {
                    let items = stmt_items(cx, catchlist);
                    self.preprocess_definition_type_info_list(cx, &items, false);
                }
                if let Some(finallyblock) = finallyblock
                    && let Some(statements) = cx.ast.get::<FinallyClause>(finallyblock).statements
                {
                    let items = stmt_items(cx, statements);
                    self.preprocess_definition_type_info_list(cx, &items, false);
                }
            }
            _ => {}
        }
    }

    /// The signature and local definitions of a function (in its
    /// activation), then the function slot's `type`, `types` and
    /// `decl_styles` from the signature.
    // java: ConstantEvaluator.java:273 PreprocessDefinitionTypeInfo(Context, FunctionCommonNode)
    pub(super) fn preprocess_definition_type_info_function_common(
        &mut self,
        cx: &mut Cx,
        fcn: NodeId,
    ) {
        let (fun, def, signature, body, r, kind) = {
            let f = cx.ast.get::<FunctionCommon>(fcn);
            (f.sem.fun, f.def, f.signature, f.body, f.sem.r#ref, f.kind)
        };

        // FIXME (Java): this could be a function expression that was hoisted
        // out of a block that is conditionally compiled out. If so it is dead
        // code that is not properly initialized at this point (e.g. fun ==
        // null), so we need to check and bail out if so.
        let Some(fun) = fun else { return };

        let activation = cx.sema.objects[fun]
            .activation
            .expect("asc: NPE: function without an activation");
        cx.push_scope(activation);

        let version = def.map_or(-1, |d| cx.ast.get::<FunctionDefinition>(d).version);
        if version > -1 {
            cx.push_version(version);
        }

        let signature = signature.expect("asc: NPE: FunctionCommonNode.signature is null");
        self.preprocess_definition_type_info_function_signature(cx, signature);
        // process local definitions of the function
        if let Some(body) = body {
            let items = stmt_items(cx, body);
            self.preprocess_definition_type_info_list(cx, &items, false);
        }
        cx.pop_scope();
        let r = r.expect("asc: NPE: FunctionCommonNode.ref is null");
        let slot = reference::get_slot(cx, r, kind as i32);
        if let Some(slot) = slot {
            let FunctionSignature {
                r#type, parameter, ..
            } = *cx.ast.get::<FunctionSignature>(signature);
            let ty = match r#type {
                Some(t) => t,
                None => no_type_info(cx),
            };
            cx.sema.slots[slot].set_type(Some(ty));
            if let Some(parameter) = parameter {
                let pl = cx.ast.get::<ParameterList>(parameter);
                let types = pl
                    .types
                    .iter()
                    .map(|t| t.expect("asc: null parameter TypeInfo"))
                    .collect();
                let decl_styles = pl.decl_styles.clone();
                cx.sema.slots[slot].types = types;
                cx.sema.slots[slot].set_decl_styles(Some(decl_styles));
            } else {
                // mark as requiring no arguments for proper # of arg checking:
                // void denotes that no parameters are declared.
                let void = void_type_info(cx);
                cx.sema.slots[slot].add_type(void);
                cx.sema.slots[slot].add_decl_style(PARAM_VOID);
            }
        }

        if version > -1 {
            cx.pop_version();
        }
    }

    /// A function definition's function (not binary ones: AbcParser set
    /// them up), in the definition's own context.
    // java: ConstantEvaluator.java:315 PreprocessDefinitionTypeInfo(Context, FunctionDefinitionNode)
    pub(super) fn preprocess_definition_type_info_function_definition(
        &mut self,
        cx: &mut Cx,
        node: NodeId,
    ) {
        // BinaryFunctionDefinitionNodes don't need any additional processing.
        if cx.ast.tag(node) == NodeTag::BinaryFunctionDefinition {
            return;
        }

        with_node_cx(cx, node, |cx| {
            let fcn = cx.ast.get::<FunctionDefinition>(node).fexpr;
            if cx.ast.get::<FunctionCommon>(fcn).sem.r#ref.is_some() {
                self.preprocess_definition_type_info_function_common(cx, fcn);
            }
        });
    }

    /// A class: its static definitions in the class scopes, its instance
    /// definitions in the instance frame, and the constructor's signature
    /// copied to the class slot (for type checks of `new C(…)`). Binary
    /// classes and interfaces need nothing (AbcParser set them up).
    // java: ConstantEvaluator.java:330 PreprocessDefinitionTypeInfo(Context, ClassDefinitionNode)
    pub(super) fn preprocess_definition_type_info_class_definition(
        &mut self,
        cx: &mut Cx,
        node: NodeId,
    ) {
        // BinaryClassDefNode (and BinaryInterfaceDefinitionNode) don't need
        // any additional processing.
        if matches!(
            cx.ast.tag(node),
            NodeTag::BinaryClassDef | NodeTag::BinaryInterfaceDefinition
        ) {
            return;
        }

        with_node_cx(cx, node, |cx| {
            let (statements, iframe, version, instanceinits, r) = {
                let c = cx.ast.get::<ClassDefinition>(node);
                (c.statements, c.iframe, c.version, c.instanceinits, c.r#ref)
            };
            cx.push_static_class_scopes(node);
            let statements = statements.expect("asc: NPE: ClassDefinitionNode.statements is null");
            let items = stmt_items(cx, statements);
            self.preprocess_definition_type_info_list(cx, &items, true);

            cx.push_scope(iframe.expect("asc: NPE: ClassDefinitionNode.iframe is null"));

            if version > -1 {
                cx.push_version(version);
            }

            let inits: Option<Vec<NodeId>> = instanceinits.map(|l| cx.ast.node_lists[l].clone());
            if let Some(inits) = &inits {
                let items: Vec<Option<NodeId>> = inits.iter().copied().map(Some).collect();
                self.preprocess_definition_type_info_list(cx, &items, false);
            }

            // Look for the constructor and record its signature. It needs to
            // be recorded in the class slot, not the function slot.
            let class_slot = r.and_then(|r| reference::get_slot(cx, r, TokenKind::New as i32));
            if let Some(class_slot) = class_slot {
                let construct = cx.atoms.intern("$construct");
                let inits = inits.expect("asc: NPE: ClassDefinitionNode.instanceinits is null");
                for init in inits {
                    if !cx.ast.is::<FunctionDefinition>(init) {
                        continue;
                    }
                    let fexpr = cx.ast.get::<FunctionDefinition>(init).fexpr;
                    let (fr, fkind) = {
                        let f = cx.ast.get::<FunctionCommon>(fexpr);
                        (
                            f.sem
                                .r#ref
                                .expect("asc: NPE: FunctionCommonNode.ref is null"),
                            f.kind,
                        )
                    };
                    if cx.sema.refs[fr].name == construct {
                        // Copy the type info from the constructor slot into
                        // the global slot that is the reference to the class,
                        // so that type checking on constructor calls can
                        // happen correctly.
                        if let Some(ctor_slot) = reference::get_slot(cx, fr, fkind as i32) {
                            let types = cx.sema.slots[ctor_slot].types.clone();
                            let decls = cx.sema.slots[ctor_slot]
                                .get_decl_styles()
                                .map(<[u8]>::to_vec);
                            cx.sema.slots[class_slot].types = types;
                            cx.sema.slots[class_slot].set_decl_styles(decls);
                        }
                    }
                }
            }

            cx.pop_scope();
            cx.pop_static_class_scopes(node);

            if version > -1 {
                cx.pop_version();
            }
        });
    }

    // java: ConstantEvaluator.java:387 PreprocessDefinitionTypeInfo(Context, VariableDefinitionNode)
    pub(super) fn preprocess_definition_type_info_variable_definition(
        &mut self,
        cx: &mut Cx,
        node: NodeId,
    ) {
        let list = cx.ast.get::<VariableDefinition>(node).list;
        let items = cx.ast.get::<List>(list).items.clone();
        for it in items.into_iter().flatten() {
            if cx.ast.tag(it) == NodeTag::VariableBinding {
                self.preprocess_definition_type_info_variable_binding(cx, it);
            }
        }
    }

    /// The variable slot's type from its annotation; a function expression
    /// initializer is preprocessed too.
    // java: ConstantEvaluator.java:398 PreprocessDefinitionTypeInfo(Context, VariableBindingNode)
    pub(super) fn preprocess_definition_type_info_variable_binding(
        &mut self,
        cx: &mut Cx,
        node: NodeId,
    ) {
        let VariableBinding {
            typeref,
            r#ref,
            initializer,
            ..
        } = *cx.ast.get::<VariableBinding>(node);
        if let Some(typeref) = typeref {
            let typeslot = reference::get_slot(cx, typeref, TokenKind::Get as i32);
            if let Some(ty) = typeref_type_info(cx, typeref, typeslot) {
                let r = r#ref.expect("asc: NPE: VariableBindingNode.ref is null");
                if let Some(slot) = reference::get_slot(cx, r, TokenKind::Get as i32) {
                    let s = &mut cx.sema.slots[slot];
                    s.set_type(Some(ty));
                    // cn (Java): this isn't used by SetExpressionNode, just
                    // type. For imported .abc definitions it already contains
                    // Object anyway.
                    s.types.clear();
                    s.types.push(ty);
                }
            }
        }

        if let Some(init) = initializer
            && cx.ast.tag(init) == NodeTag::FunctionCommon
        {
            self.preprocess_definition_type_info_function_common(cx, init);
        }
    }

    /// Same as [`ConstantEvaluator::function_signature`], but preprocesses
    /// the parameters.
    // java: ConstantEvaluator.java:3000 PreprocessDefinitionTypeInfo(Context, FunctionSignatureNode)
    pub(super) fn preprocess_definition_type_info_function_signature(
        &self,
        cx: &mut Cx,
        node: NodeId,
    ) -> Option<Value> {
        let FunctionSignature {
            parameter,
            typeref,
            result,
            void_anno,
            ..
        } = *cx.ast.get::<FunctionSignature>(node);
        if let Some(parameter) = parameter {
            self.preprocess_definition_type_info_parameter_list(cx, parameter);
        }

        let no_type = cx.no_type();
        let mut result_value = type_prototype(cx, no_type);

        if let Some(typeref) = typeref {
            let typeslot = reference::get_slot(cx, typeref, TokenKind::Get as i32);
            if typeslot.is_some() {
                let ty = typeref_type_info(cx, typeref, typeslot);
                cx.ast.get_mut::<FunctionSignature>(node).r#type = ty;
            }

            if let Some(ty) = cx.ast.get::<FunctionSignature>(node).r#type {
                result_value = ti_prototype(cx, ty);
            } else {
                let pos = query::pos(
                    cx.ast,
                    result.expect("asc: NPE: FunctionSignatureNode.result is null"),
                );
                let name = reference::get_diagnostic_type_name(cx.sema, typeref);
                let name = cx.atoms.str(name).to_owned();
                cx.error(pos, ErrorCode::UnknownType, &[&name]);
            }
        } else if void_anno {
            let void = void_type_info(cx);
            cx.ast.get_mut::<FunctionSignature>(node).r#type = Some(void);
            let void_type = cx.void_type();
            result_value = type_prototype(cx, void_type);
        } else {
            let ty = no_type_info(cx);
            cx.ast.get_mut::<FunctionSignature>(node).r#type = Some(ty);
        }

        result_value
    }

    /// The parameter check plus `kError_InvalidRestDecl` for a rest parameter
    /// typed other than `Array`.
    // java: ConstantEvaluator.java:3236 PreprocessDefinitionTypeInfo(Context, RestParameterNode)
    pub(super) fn preprocess_definition_type_info_rest_parameter(
        &self,
        cx: &mut Cx,
        node: NodeId,
    ) -> Option<Value> {
        // `ParameterNode pnode = node`: the ParameterNode overload.
        let result = self.preprocess_definition_type_info_parameter(cx, node);
        let Parameter { r#ref, typeref, .. } = *cx.ast.get::<Parameter>(node);
        let r = r#ref.expect("asc: NPE: ParameterNode.ref is null");
        let s = reference::get_slot(cx, r, TokenKind::Get as i32)
            .expect("asc: NPE: rest parameter without a slot");
        // Only error if there was an explicit typeref other than Array.
        if typeref.is_some()
            && let Some(ty) = cx.sema.slots[s].ty
        {
            let tv = cx.sema.type_infos[ty].get_type_value();
            if tv != cx.array_type() {
                let pos = query::pos(cx.ast, node);
                cx.error(pos, ErrorCode::InvalidRestDecl, &[]);
            }
        }

        result
    }

    /// The parameter slot's type from its annotation (`*` without one).
    // java: ConstantEvaluator.java:3248 PreprocessDefinitionTypeInfo(Context, ParameterNode)
    pub(super) fn preprocess_definition_type_info_parameter(
        &self,
        cx: &mut Cx,
        node: NodeId,
    ) -> Option<Value> {
        let Parameter {
            r#ref,
            typeref,
            r#type,
            ..
        } = *cx.ast.get::<Parameter>(node);
        let r = r#ref.expect("asc: NPE: ParameterNode.ref is null");
        let slot = reference::get_slot(cx, r, TokenKind::Get as i32);

        let ty = if let Some(typeref) = typeref {
            let typeslot = reference::get_slot(cx, typeref, TokenKind::Get as i32);
            let ty = if typeslot.is_some() {
                typeref_type_info(cx, typeref, typeslot)
            } else {
                None
            };
            let slot = slot.expect("asc: NPE: parameter without a slot");
            match ty {
                Some(ty) => {
                    cx.sema.slots[slot].set_type(Some(ty));
                    ty
                }
                None => {
                    let pos = query::pos(
                        cx.ast,
                        r#type.expect("asc: NPE: ParameterNode.type is null"),
                    );
                    let name = reference::get_diagnostic_type_name(cx.sema, typeref);
                    let name = cx.atoms.str(name).to_owned();
                    cx.error(pos, ErrorCode::UnknownType, &[&name]);
                    let ty = no_type_info(cx);
                    cx.sema.slots[slot].set_type(Some(ty));
                    ty
                }
            }
        } else {
            no_type_info(cx)
        };

        ti_prototype(cx, ty)
    }

    /// Fills the list's `types` and `decl_styles` once, reporting a required
    /// parameter after an optional one.
    // java: ConstantEvaluator.java:3294 PreprocessDefinitionTypeInfo(Context, ParameterListNode)
    pub(super) fn preprocess_definition_type_info_parameter_list(
        &self,
        cx: &mut Cx,
        node: NodeId,
    ) -> Option<Value> {
        if !cx.ast.get::<ParameterList>(node).types.is_empty() {
            return None; // do only once
        }
        let mut last_decl_style = PARAM_REQUIRED;

        let items = cx.ast.get::<ParameterList>(node).items.clone();
        for item in items {
            let decl_style = if cx.ast.tag(item) != NodeTag::RestParameter {
                let val = self.preprocess_definition_type_info_parameter(cx, item);
                let obj = val
                    .and_then(|v| crate::value::dispatch::get_value(cx, v))
                    .and_then(Value::as_obj)
                    .expect("asc: NPE: parameter type without a prototype");

                let ty = match cx.sema.objects[obj].ty {
                    Some(t) => t,
                    None => no_type_info(cx),
                };
                cx.ast.get_mut::<ParameterList>(node).types.push(Some(ty));
                if cx.ast.get::<Parameter>(item).init.is_none() {
                    PARAM_REQUIRED
                } else {
                    PARAM_OPTIONAL
                }
            } else {
                let val = self.preprocess_definition_type_info_rest_parameter(cx, item);
                // `obj` is unused; `getValue` of an object has no effect.
                let _ = val;

                // This is only used for arg coercion. Perhaps noType() instead?
                let array = cx.array_type();
                let ty = types::get_default_type_info(cx.sema, array);
                cx.ast.get_mut::<ParameterList>(node).types.push(Some(ty));
                PARAM_REST
            };

            cx.ast
                .get_mut::<ParameterList>(node)
                .decl_styles
                .push(decl_style);

            if decl_style == PARAM_REQUIRED && last_decl_style != decl_style {
                let pos = query::pos(cx.ast, item);
                cx.error(pos, ErrorCode::BadRequiredParameter, &[]);
            }
            // The parser enforces that no argument decl can follow a "..."
            // rest param, so no need to check again here.
            last_decl_style = decl_style;
        }

        None
    }
}

/// Same result type, same parameter types and declaration styles.
// java: ConstantEvaluator.java:2928 matchSignatures(Slot, Slot)
pub(super) fn match_signatures(sema: &Sema, implementing: SlotId, interface: SlotId) -> bool {
    let (a, b) = (&sema.slots[implementing], &sema.slots[interface]);
    if a.ty != b.ty {
        return false;
    }
    let count = a.types.len();
    if count != b.types.len() {
        return false;
    }
    for i in 0..count {
        if a.types[i] != b.types[i] {
            return false;
        }
        let da = a
            .get_decl_styles()
            .expect("asc: NPE: slot without decl_styles")[i];
        let db = b
            .get_decl_styles()
            .expect("asc: NPE: slot without decl_styles")[i];
        if da != db {
            return false;
        }
    }
    true
}

/// The default value `from` as a value of `ty`: `from` itself when it is
/// acceptable, a converted `int`/`uint` constant when a number is not
/// integral in that type, else `None` (an incompatible default).
// java: ConstantEvaluator.java:3041 checkDefaultValue(Context, TypeInfo, ObjectValue)
pub(super) fn check_default_value(cx: &mut Cx, ty: TypeInfoId, from: ObjId) -> Option<ObjId> {
    let from_id = || {
        let ti = cx.sema.objects[from]
            .ty
            .expect("asc: NPE: default value without a type");
        types::ti_get_type_id(cx.sema, ti)
    };
    match types::ti_get_type_id(cx.sema, ty) {
        TYPE_OBJECT | TYPE_NONE => {
            // any value is okay, vm converts undefined to null for Object
            return Some(from);
        }
        TYPE_ARRAY | TYPE_XML => {
            if matches!(from_id(), TYPE_VOID | TYPE_NULL) {
                return Some(from);
            }
        }
        TYPE_STRING => {
            if matches!(from_id(), TYPE_VOID | TYPE_NULL | TYPE_STRING) {
                return Some(from);
            }
        }
        TYPE_FUNCTION => {
            if matches!(from_id(), TYPE_VOID | TYPE_NULL | TYPE_FUNCTION) {
                return Some(from);
            }
        }
        TYPE_TYPE => {
            if matches!(from_id(), TYPE_VOID | TYPE_NULL | TYPE_TYPE) {
                return Some(from);
            }
        }
        TYPE_BOOLEAN => {
            if matches!(from_id(), TYPE_VOID | TYPE_BOOLEAN) {
                return Some(from);
            }
        }
        TYPE_DOUBLE => {
            if matches!(
                from_id(),
                TYPE_VOID | TYPE_DOUBLE | TYPE_INT | TYPE_UINT | TYPE_DECIMAL
            ) {
                return Some(from);
            }
        }
        TYPE_DECIMAL => {
            if matches!(from_id(), TYPE_VOID | TYPE_DOUBLE | TYPE_DECIMAL | TYPE_INT) {
                return Some(from);
            }
        }
        TYPE_UINT => match from_id() {
            TYPE_VOID | TYPE_UINT => return Some(from),
            TYPE_INT | TYPE_DECIMAL | TYPE_DOUBLE => {
                let dval = default_value_double(cx, from);
                let uval = asc_abc::jvm::to_uint32(dval);
                if dval == uval as f64 {
                    return Some(from);
                }
                // Return the converted value.
                let s = cx.atoms.intern(&uval.to_string());
                let uint = cx.uint_type();
                return Some(object::new_value(cx.sema, s, Some(uint)));
            }
            _ => {}
        },
        TYPE_INT => match from_id() {
            TYPE_VOID | TYPE_INT => return Some(from),
            // decimal: launder this through double to see if integral
            TYPE_UINT | TYPE_DECIMAL | TYPE_DOUBLE => {
                let dval = default_value_double(cx, from);
                let ival = asc_abc::jvm::to_int32(dval);
                if dval == f64::from(ival) {
                    return Some(from);
                }
                // Return the converted value (`Long.toString(ival)`).
                let s = cx.atoms.intern(&i64::from(ival).to_string());
                let int = cx.int_type();
                return Some(object::new_value(cx.sema, s, Some(int)));
            }
            _ => {} // error
        },
        _ => {}
    }
    None
}

/// `getValueOfNumberLiteral(from.toString(), new TypeValue[1], new
/// NumberUsage()).doubleValue()`: no active number usage is needed for this
/// check (Java comment).
// java: ConstantEvaluator.java:3138 checkDefaultValue(Context, TypeInfo, ObjectValue) (number laundering)
fn default_value_double(cx: &mut Cx, from: ObjId) -> f64 {
    let nstr = object::get_value(cx.sema, from);
    let mut ntype: Option<TypeId> = None;
    crate::numeric::get_value_of_number_literal(cx, nstr, &mut ntype, Some(NumberUsage::new()))
        .double_value()
}

impl ConstantEvaluator {
    /// Checks the class (or interface) against every interface it
    /// implements (or extends).
    // java: ConstantEvaluator.java:3681 checkInterfaceMethods(Context, ClassDefinitionNode)
    pub(super) fn check_interface_methods(&mut self, cx: &mut Cx, class_node: NodeId) {
        let iframe = cx
            .ast
            .get::<ClassDefinition>(class_node)
            .iframe
            .expect("asc: NPE: ClassDefinitionNode.iframe is null");
        // The walker only reads the type graph, which the checks below do not
        // change, so it is drained first.
        let interfaces: Vec<ObjId> = InterfaceWalker::new(cx.sema, iframe, false).collect();

        for interface_iframe in interfaces {
            let ti = cx.sema.objects[interface_iframe]
                .ty
                .expect("asc: NPE: interface without a type");
            let interface_cframe = cx.sema.type_infos[ti].get_type_value();

            if query::is_interface(cx.ast, class_node) {
                self.check_interface_interface_methods_cframe(cx, class_node, interface_cframe);
            } else {
                self.check_class_interface_methods_cframe(cx, class_node, interface_cframe);
            }
        }
    }

    // java: ConstantEvaluator.java:3702 checkClassInterfaceMethods(Context, ClassDefinitionNode, TypeValue)
    fn check_class_interface_methods_cframe(
        &mut self,
        cx: &mut Cx,
        class_node: NodeId,
        interface_cframe: TypeId,
    ) {
        let interface_iframe = cx
            .sema
            .type_data(interface_cframe)
            .prototype
            .expect("asc: NPE: interface without a prototype");
        self.check_class_interface_methods(cx, class_node, interface_iframe);
    }

    /// Every name of the interface must be implemented by the class with a
    /// matching signature (`kError_UnknownInterfaceMethod`,
    /// `kError_IncompatibleInterfaceMethod`); then the interface's bases.
    // java: ConstantEvaluator.java:3710 checkClassInterfaceMethods(Context, ClassDefinitionNode, ObjectValue)
    fn check_class_interface_methods(
        &mut self,
        cx: &mut Cx,
        class_node: NodeId,
        interface_iframe: ObjId,
    ) {
        let class_iframe = cx
            .ast
            .get::<ClassDefinition>(class_node)
            .iframe
            .expect("asc: NPE: ClassDefinitionNode.iframe is null");
        let bui = interface_bui(cx.sema, interface_iframe);
        let construct = cx.atoms.intern("$construct");

        let mut i = 0;
        while let Some(entry) = builder::get_names(cx.sema, bui).and_then(|n| n.entries.get(i)) {
            let entry = *entry;
            i += 1;
            let (name, namespace) = (entry.name, entry.ns);
            // `Builder.removeBuilderNames` is true: the LOCAL_METHOD/GET name
            // skips (ConstantEvaluator.java:3724) are dead.
            const { assert!(REMOVE_BUILDER_NAMES) };

            if name == construct {
                continue;
            }

            let lookup_kind = lookup_kind(entry.kind);

            let mut error = None;

            let slot_id =
                object::get_slot_index(cx, interface_iframe, lookup_kind, name, Some(namespace));
            let implied_id =
                object::get_implicit_index(cx, interface_iframe, slot_id, TokenKind::Empty as i32);
            let orig_getter = slot_id == implied_id;

            if !object::has_name(cx, class_iframe, lookup_kind, name, namespace) {
                error = Some(ErrorCode::UnknownInterfaceMethod);
            } else {
                let orig = object::get_slot(cx, interface_iframe, implied_id)
                    .expect("asc: NPE: interface method without a slot");

                let slot_id =
                    object::get_slot_index(cx, class_iframe, lookup_kind, name, Some(namespace));
                let implied_id =
                    object::get_implicit_index(cx, class_iframe, slot_id, TokenKind::Empty as i32);
                let slot_getter = slot_id == implied_id;
                let slot = object::get_slot(cx, class_iframe, implied_id)
                    .expect("asc: NPE: implementing method without a slot");

                if !match_signatures(cx.sema, slot, orig) || orig_getter != slot_getter {
                    error = Some(ErrorCode::IncompatibleInterfaceMethod);
                }
            }

            if let Some(code) = error {
                let namespace_string = if namespace == cx.public_namespace() {
                    "public".to_owned()
                } else {
                    cx.atoms
                        .str(cx.sema.objects[namespace.obj()].name)
                        .to_owned()
                };
                let prop_type = if entry.kind == NameKind::Set {
                    "set "
                } else if orig_getter {
                    "get "
                } else {
                    ""
                };
                let class_name = class_type_name(cx, class_iframe);
                let prop = format!("{prop_type}{}", cx.atoms.str(name));
                let pos = query::pos(cx.ast, class_node);
                cx.error(pos, code, &[&prop, &namespace_string, &class_name]);
            }
        }
        let base_objs = cx.sema.objects[interface_iframe].base_objs.clone();
        for base in base_objs {
            self.check_class_interface_methods(cx, class_node, base);
        }
    }

    // java: ConstantEvaluator.java:3789 checkInterfaceInterfaceMethods(Context, InterfaceDefinitionNode, TypeValue)
    fn check_interface_interface_methods_cframe(
        &mut self,
        cx: &mut Cx,
        class_node: NodeId,
        interface_cframe: TypeId,
    ) {
        let interface_iframe = cx
            .sema
            .type_data(interface_cframe)
            .prototype
            .expect("asc: NPE: interface without a prototype");
        self.check_interface_interface_methods(cx, class_node, interface_iframe);
    }

    /// An interface may not redeclare a name it inherits from an extended
    /// interface (`kError_ConflictingInheritedNameInInterface`); then the
    /// extended interface's bases.
    // java: ConstantEvaluator.java:3796 checkInterfaceInterfaceMethods(Context, InterfaceDefinitionNode, ObjectValue)
    fn check_interface_interface_methods(
        &mut self,
        cx: &mut Cx,
        class_node: NodeId,
        interface_iframe: ObjId,
    ) {
        let class_iframe = cx
            .ast
            .get::<ClassDefinition>(class_node)
            .iframe
            .expect("asc: NPE: ClassDefinitionNode.iframe is null");
        let bui = interface_bui(cx.sema, interface_iframe);
        let construct = cx.atoms.intern("$construct");

        let mut i = 0;
        while let Some(entry) = builder::get_names(cx.sema, bui).and_then(|n| n.entries.get(i)) {
            let entry = *entry;
            i += 1;
            let (name, namespace) = (entry.name, entry.ns);
            // `Builder.removeBuilderNames` is true: the skips at
            // ConstantEvaluator.java:3810 are dead.

            if name == construct {
                continue;
            }

            let lookup_kind = lookup_kind(entry.kind);

            if object::has_name(cx, class_iframe, lookup_kind, name, namespace) {
                let prop_type = match entry.kind {
                    NameKind::Set => "set ",
                    NameKind::Get => "get ",
                    _ => "",
                };
                let prop = format!("{prop_type}{}", cx.atoms.str(name));
                let iface_name = class_type_name(cx, interface_iframe);
                let pos = query::pos(cx.ast, class_node);
                cx.error(
                    pos,
                    ErrorCode::ConflictingInheritedNameInInterface,
                    &[&prop, &iface_name],
                );
            }
        }
        let base_objs = cx.sema.objects[interface_iframe].base_objs.clone();
        for base in base_objs {
            self.check_interface_interface_methods(cx, class_node, base);
        }
    }
}

/// `(InstanceBuilder) iframe.builder` (a `ClassCastException` otherwise).
// java: n/a — `(InstanceBuilder) interfaceIFrame.builder`
fn interface_bui(sema: &Sema, iframe: ObjId) -> crate::idx::BuilderId {
    let bui = sema.objects[iframe]
        .builder
        .expect("asc: NPE: interface frame without a builder");
    assert!(
        sema.builders[bui].as_instance().is_some(),
        "asc: ClassCastException: interface frame builder is not an InstanceBuilder"
    );
    bui
}

/// `names.getType(i) == Names.SET_NAMES ? SET_TOKEN : GET_TOKEN`.
// java: n/a — the lookup kind of a names entry
fn lookup_kind(kind: NameKind) -> i32 {
    if kind == NameKind::Set {
        TokenKind::Set as i32
    } else {
        TokenKind::Get as i32
    }
}

/// `frame.type.getTypeValue().name.toString()`.
// java: n/a — `iframe.type.getTypeValue().name.toString()`
fn class_type_name(cx: &mut Cx, frame: ObjId) -> String {
    let ti = cx.sema.objects[frame]
        .ty
        .expect("asc: NPE: frame without a type");
    let tv = cx.sema.type_infos[ti].get_type_value();
    let qname = cx.sema.type_data(tv).qname.clone();
    let s: Atom = qname.to_java_string(cx.sema, cx.atoms);
    cx.atoms.str(s).to_owned()
}

/// Identical `TypeInfo`s, or both present with the same nullability and
/// type.
// java: ConstantEvaluator.java:4182 compareTypeInfos(TypeInfo, TypeInfo)
pub(super) fn compare_type_infos(
    sema: &Sema,
    t1: Option<TypeInfoId>,
    t2: Option<TypeInfoId>,
) -> bool {
    if t1 == t2 {
        return true;
    }
    match (t1, t2) {
        (Some(a), Some(b)) => {
            let (a, b) = (&sema.type_infos[a], &sema.type_infos[b]);
            a.is_nullable == b.is_nullable && a.get_type_value() == b.get_type_value()
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use asc_syntax::ast::{DefCommon, IncludeDirective, NodeKind, Parameter, ParameterList};

    use super::*;
    use crate::idx::FileId;
    use crate::session::{Options, Session};
    use crate::slot::Slot;

    fn session() -> (Session, FileId) {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        (sess, f)
    }

    /// A constant of type `t` with the text `value`.
    fn constant(cx: &mut Cx, value: &str, t: TypeId) -> ObjId {
        let v = cx.atoms.intern(value);
        object::new_value(cx.sema, v, Some(t))
    }

    fn value_text(cx: &Cx, o: ObjId) -> String {
        cx.atoms.str(object::get_value(cx.sema, o)).to_owned()
    }

    #[test]
    fn check_default_value_accepts_and_launders() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let (int, uint, number, string, null) = (
            cx.int_type(),
            cx.uint_type(),
            cx.number_type(),
            cx.string_type(),
            cx.null_type(),
        );
        let int_ti = types::get_default_type_info(cx.sema, int);
        let uint_ti = types::get_default_type_info(cx.sema, uint);
        let string_ti = types::get_default_type_info(cx.sema, string);
        let no_ti = no_type_info(&mut cx);

        // `*` takes anything.
        let s = constant(&mut cx, "x", string);
        assert_eq!(check_default_value(&mut cx, no_ti, s), Some(s));
        // String takes null and strings, not numbers.
        let n = constant(&mut cx, "null", null);
        assert_eq!(check_default_value(&mut cx, string_ti, n), Some(n));
        let d = constant(&mut cx, "1.5", number);
        assert_eq!(check_default_value(&mut cx, string_ti, d), None);

        // An integral double is an int as it is; a fraction is truncated
        // into a new int constant.
        let two = constant(&mut cx, "2", number);
        assert_eq!(check_default_value(&mut cx, int_ti, two), Some(two));
        let c = check_default_value(&mut cx, int_ti, d).expect("converted");
        assert_ne!(c, d);
        assert_eq!(value_text(&cx, c), "1");
        assert_eq!(cx.sema.objects[c].ty, Some(int_ti));

        // QUIRK: asc's toUint32 takes |d|, so -3 becomes the uint 3.
        let m3 = constant(&mut cx, "-3", int);
        let c = check_default_value(&mut cx, uint_ti, m3).expect("converted");
        assert_eq!(value_text(&cx, c), "3");
        assert_eq!(cx.sema.objects[c].ty, Some(uint_ti));

        // Strings are no ints.
        assert_eq!(check_default_value(&mut cx, int_ti, s), None);
    }

    #[test]
    fn compare_type_infos_by_type_and_nullability() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let (int, string) = (cx.int_type(), cx.string_type());
        let a = types::get_default_type_info(cx.sema, string);
        let b = types::get_type_info(cx.sema, string, false);
        let c = types::get_default_type_info(cx.sema, int);
        assert!(compare_type_infos(cx.sema, None, None));
        assert!(compare_type_infos(cx.sema, Some(a), Some(a)));
        assert!(!compare_type_infos(cx.sema, Some(a), None));
        assert!(!compare_type_infos(cx.sema, Some(a), Some(c)));
        let (na, nb) = (
            cx.sema.type_infos[a].is_nullable,
            cx.sema.type_infos[b].is_nullable,
        );
        assert_eq!(compare_type_infos(cx.sema, Some(a), Some(b)), na == nb);
    }

    #[test]
    fn match_signatures_compares_types_and_decl_styles() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let (int, string) = (cx.int_type(), cx.string_type());
        let int_ti = types::get_default_type_info(cx.sema, int);
        let string_ti = types::get_default_type_info(cx.sema, string);
        let mut method = |ret, params: &[TypeInfoId], styles: &[u8]| {
            let mut s = Slot::new_method(Some(ret), 1);
            s.types = params.to_vec();
            s.set_decl_styles(Some(styles.to_vec()));
            cx.sema.slots.push(s)
        };
        let a = method(int_ti, &[string_ti], &[PARAM_REQUIRED]);
        let b = method(int_ti, &[string_ti], &[PARAM_REQUIRED]);
        let c = method(int_ti, &[string_ti], &[PARAM_OPTIONAL]);
        let d = method(string_ti, &[string_ti], &[PARAM_REQUIRED]);
        let e = method(int_ti, &[], &[]);
        assert!(match_signatures(cx.sema, a, b));
        assert!(!match_signatures(cx.sema, a, c));
        assert!(!match_signatures(cx.sema, a, d));
        assert!(!match_signatures(cx.sema, a, e));
    }

    /// `function f(a, b = 1, c)`: types `*`, decl styles required/optional/
    /// required, and kError_BadRequiredParameter at `c`; done only once.
    #[test]
    fn parameter_list_preprocessing_fills_types_once() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let frame = object::new_plain(cx.sema);
        cx.push_scope(frame);
        let public = cx.public_namespace();
        let init = cx
            .ast
            .alloc(f, 3, NodeKind::EmptyElement(asc_syntax::ast::EmptyElement));
        let mut params = Vec::new();
        for (i, name) in ["a", "b", "c"].into_iter().enumerate() {
            let name = cx.atoms.intern(name);
            let id = object::add_variable_slot(&mut cx, frame, None, i as i32);
            object::define_name(&mut cx, frame, TokenKind::Get as i32, name, public, id);
            let r = reference::new(&mut cx, None, name, &[public], TokenKind::Get as i32);
            params.push(cx.ast.alloc(
                f,
                10 * (i as i32 + 1),
                NodeKind::Parameter(Parameter {
                    kind: TokenKind::Var,
                    identifier: None,
                    r#type: None,
                    init: (i == 1).then_some(init),
                    r#ref: Some(r),
                    typeref: None,
                    attrs: None,
                    no_anno: true,
                }),
            ));
        }
        let pl = cx.ast.alloc(
            f,
            1,
            NodeKind::ParameterList(Box::new(ParameterList {
                items: params.clone(),
                types: Vec::new(),
                decl_styles: Vec::new(),
                count: -1,
            })),
        );
        let ce = ConstantEvaluator::new(&mut cx);
        ce.preprocess_definition_type_info_parameter_list(&mut cx, pl);
        ce.preprocess_definition_type_info_parameter_list(&mut cx, pl);

        let no_ti = no_type_info(&mut cx);
        let p = cx.ast.get::<ParameterList>(pl);
        assert_eq!(
            p.decl_styles,
            vec![PARAM_REQUIRED, PARAM_OPTIONAL, PARAM_REQUIRED]
        );
        assert_eq!(p.types.len(), 3);
        // The type is the `*` prototype's type.
        let proto = cx
            .sema
            .type_data(cx.sema.type_infos[no_ti].get_type_value())
            .prototype;
        let proto_ty = proto.and_then(|p| cx.sema.objects[p].ty);
        assert!(p.types.iter().all(|&t| t == proto_ty.or(Some(no_ti))));
        let errors: Vec<_> = cx.diags.iter().map(|d| (d.code, d.pos)).collect();
        assert_eq!(
            errors,
            vec![(
                crate::diag::DiagCode::Error(ErrorCode::BadRequiredParameter),
                Some(30)
            )]
        );
    }

    #[test]
    fn with_node_cx_switches_only_the_current_file() {
        let (mut sess, f) = session();
        let g = sess.add_file(PathBuf::from("b.as"));
        let mut cx = sess.cx(f);
        let in_f = cx
            .ast
            .alloc(f, 0, NodeKind::EmptyElement(asc_syntax::ast::EmptyElement));
        let in_g = cx
            .ast
            .alloc(g, 0, NodeKind::EmptyElement(asc_syntax::ast::EmptyElement));
        assert_eq!(with_node_cx(&mut cx, in_f, |cx| cx.file), f);
        assert_eq!(with_node_cx(&mut cx, in_g, |cx| cx.file), g);
        assert_eq!(cx.file, f);
    }

    /// The directive is visited twice: the first visit enters the included
    /// file, the second returns.
    #[test]
    fn include_directive_toggles_the_context() {
        let (mut sess, f) = session();
        let g = sess.add_file(PathBuf::from("inc.as"));
        let mut cx = sess.cx(f);
        let inc = cx.ast.alloc(
            f,
            0,
            NodeKind::IncludeDirective(IncludeDirective {
                def: DefCommon::default(),
                filespec: None,
                program: None,
                cx: g,
                in_this_include: false,
            }),
        );
        let mut ce = ConstantEvaluator::new(&mut cx);
        assert!(ce.include_directive(&mut cx, inc).is_none());
        assert_eq!(cx.file, g);
        assert!(cx.ast.get::<IncludeDirective>(inc).in_this_include);
        ce.include_directive(&mut cx, inc);
        assert_eq!(cx.file, f);
        assert!(!cx.ast.get::<IncludeDirective>(inc).in_this_include);
        assert!(ce.include_switches.is_empty());
    }
}
