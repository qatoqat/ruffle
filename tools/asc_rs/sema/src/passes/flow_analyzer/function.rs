// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of FlowAnalyzer.java (function)
//!
//! Owner: WP F4. The `evaluate` arms for `FunctionCommonNode`, `FunctionDefinitionNode`, `BinaryFunctionDefinitionNode`, `FunctionNameNode`, `FunctionSignatureNode`, `RestParameterNode`, `ParameterNode`, `ParameterListNode`.
//! The shared helpers they call (`computeNamespaces`, `namespacesContains`,
//! `getVariableDefinitionScope`, the package-namespace prologue) live in
//! `namespaces.rs` and `mod.rs`.
//!
//! ORDERING: mirrors FlowAnalyzer.java (function slots, disp ids, method
//! names, var indices of parameters and `arguments`); do not reorder.
//!
//! Java's `Context cx = node.cx` ("switch to the original context") is a
//! plain change of the current file for the duration of the arm, see
//! [`FileGuard`]; no state moves between files (that is `switchToContext`,
//! which these arms do not call).

use asc_abc::consts::METHOD_ARGUMENTS;
use asc_syntax::ast::{
    AttributeList, ExpressionStatement, FunFlags, FunctionCommon, FunctionDefinition, FunctionName,
    FunctionSignature, NodeListId, Parameter, ParameterList, query,
};
use asc_syntax::token::TokenKind;

use crate::Cx;
use crate::builder::{self, BuilderKind, BuilderTag, Piece};
use crate::diag::ErrorCode;
use crate::idx::{Atom, BuilderId, FileId, NodeId, ObjId, RefId};
use crate::names::{Multinames, NameKind};
use crate::namespace::NsId;
use crate::object;
use crate::passes::{super_ctx, this_ctx};
use crate::reference::RefFlags;
use crate::slot::SlotFlags;
use crate::types;
use crate::value::{QName, Value};

use super::namespaces::{Sets, flush_unresolved};
use super::{FlowAnalyzer, PUBLIC};

const GET_TOKEN: i32 = TokenKind::Get as i32;
const SET_TOKEN: i32 = TokenKind::Set as i32;
const EMPTY_TOKEN: i32 = TokenKind::Empty as i32;

/// The current file saved by `Context cx = node.cx`; [`FileGuard::restore`]
/// switches back when the arm returns.
struct FileGuard(FileId);

impl FileGuard {
    // java: n/a — `Context cx = node.cx` (local variable rebinding)
    fn switch(cx: &mut Cx, id: NodeId) -> Self {
        let saved = cx.file;
        cx.file = cx.ast[id].file;
        FileGuard(saved)
    }

    // java: n/a — the arm returns to the caller's context
    fn restore(self, cx: &mut Cx) {
        cx.file = self.0;
    }
}

/// `obj.builder` (never `null` for a scope object).
// java: n/a — field read `obj.builder`
fn builder_of(cx: &Cx, ob: ObjId) -> BuilderId {
    cx.sema.objects[ob]
        .builder
        .expect("asc: NPE: scope object without a builder")
}

/// A Java `int` id where `-1` means "none".
// java: n/a — `-1` sentinel to `Option`
fn java_id(id: i32) -> Option<i32> {
    (id != -1).then_some(id)
}

/// `GlobalBuilder.is_in_package = value` on `cx.scope().builder`, if that is
/// a `GlobalBuilder` ("otherwise, internal error", silently ignored).
// java: n/a — `((GlobalBuilder) cx.scope().builder).is_in_package = value`
fn set_global_is_in_package(cx: &mut Cx, value: bool) {
    let bui = builder_of(cx, cx.scope());
    if let BuilderKind::Global(g) = &mut cx.sema.builders[bui].kind {
        g.is_in_package = value;
    }
}

impl FlowAnalyzer {
    /// The first visit creates the function object and registers the node
    /// in the current `fexprs` set; a later visit outside a method (with no
    /// `ref` yet) analyses the body with a new activation object.
    // java: FlowAnalyzer.java:2182 evaluate(Context, FunctionCommonNode)
    pub fn function_common(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let guard = FileGuard::switch(cx, id); // switch to original context

        let def = cx.ast.get::<FunctionCommon>(id).def;
        let pkgdef = def.and_then(|d| cx.ast.get::<FunctionDefinition>(d).def.pkgdef);
        let at_top = pkgdef.is_some() && cx.get_scopes().len() == 1;
        if at_top {
            self.push_pkgdef_namespaces(cx, pkgdef.expect("checked above"), true);
        }

        let saved_with_depth = cx.sema.statics.with_depth;
        let with_depth = cx.ast.get::<FunctionCommon>(id).sem.with_depth;
        if with_depth != -1 {
            // FCN was hoisted by an earlier pass
            cx.sema.statics.with_depth = with_depth;
        }

        let saved_scopes = cx
            .ast
            .get::<FunctionCommon>(id)
            .sem
            .scope_chain
            .clone()
            .map(|chain| cx.swap_scope_chain(chain));

        // First time through, initialize the compile-time constant function value.
        let (has_fun, has_ref) = {
            let sem = &cx.ast.get::<FunctionCommon>(id).sem;
            (sem.fun.is_some(), sem.r#ref.is_some())
        };
        if !has_fun {
            self.function_common_init(cx, id);
        } else if self.es.doing_method {
        } else if !has_ref {
            self.function_common_body(cx, id);
        }

        // Restore the scope chain if it was changed
        if let Some(saved) = saved_scopes {
            cx.swap_scope_chain(saved);
        }
        // Reset the withDepth to whatever it was
        cx.sema.statics.with_depth = saved_with_depth;

        if pkgdef.is_some() && cx.get_scopes().len() == 1 {
            self.pop_pkgdef_namespaces(true);
        }

        let fun = cx.ast.get::<FunctionCommon>(id).sem.fun;
        guard.restore(cx);
        fun.map(Value::Obj)
    }

    /// The `node.fun == null` branch: the function object, the named
    /// function expression's self slot, the saved with depth and scope
    /// chain, and the entry in `staticfexprs_sets`/`fexprs_sets`.
    // java: FlowAnalyzer.java:2217 evaluate(Context, FunctionCommonNode) (first visit)
    fn function_common_init(&self, cx: &mut Cx, id: NodeId) {
        let used_top = *self
            .usednamespaces_sets
            .last()
            .expect("asc: usednamespaces_sets is empty");
        let used = match cx.ast.get::<FunctionCommon>(id).sem.used_namespaces {
            Some(u) => u,
            None => {
                let u = cx.ast.new_ns_list();
                cx.ast.get_mut::<FunctionCommon>(id).sem.used_namespaces = Some(u);
                u
            }
        };
        let copy = cx.ast.ns_lists[used_top].clone();
        cx.ast.ns_lists[used].extend(copy); // makes a copy

        let imported = match cx.ast.get::<FunctionCommon>(id).sem.imported_names {
            Some(m) => m,
            None => {
                let m = cx.sema.multinames.push(Multinames::new());
                cx.ast.get_mut::<FunctionCommon>(id).sem.imported_names = Some(m);
                m
            }
        };
        let imported_top = *self
            .importednames_sets
            .last()
            .expect("asc: importednames_sets is empty");
        let copy = cx.sema.multinames[imported_top].clone();
        cx.sema.multinames[imported].put_all(&copy); // makes a copy

        let private_namespace = self.private_namespaces.last().map(|n| n.obj());
        let default_namespace = self
            .default_namespaces
            .last()
            .expect("asc: default_namespaces is empty")
            .obj();
        let public_namespace = cx.public_namespace().obj(); //public_namespaces.back();
        {
            let sem = &mut cx.ast.get_mut::<FunctionCommon>(id).sem;
            sem.private_namespace = private_namespace;
            sem.default_namespace = Some(default_namespace);
            sem.public_namespace = Some(public_namespace);
        }

        let fun_bui = cx
            .sema
            .new_builder(builder::Builder::new(BuilderKind::Function));
        let function_type = cx.function_type();
        let fun = object::new_built(cx, fun_bui, Some(function_type));
        cx.ast.get_mut::<FunctionCommon>(id).sem.fun = Some(fun);

        let fc = cx.ast.get::<FunctionCommon>(id);
        let (identifier, fn_flags) = (fc.identifier, fc.fn_flags);
        let anonymous = cx.atoms.intern("anonymous");
        let ident_name = cx
            .ast
            .try_get::<asc_syntax::ast::Identifier>(identifier)
            .map(|i| i.name);
        let mut is_named_anon = false;
        if !fn_flags.contains(FunFlags::IS_FUNDEF)
            && let Some(name) = ident_name
            && name != anonymous
            && fn_flags.contains(FunFlags::USER_DEFINED_BODY)
        {
            is_named_anon = true;
            cx.ast.get_mut::<FunctionCommon>(id).fn_flags |= FunFlags::NAMED_INNER;

            // Create a slot in the FunctionBuilder to represent this function so that it can recursively
            // call itself.
            let temp_ns = [cx.public_namespace()];
            let method_id = builder::method(cx, fun_bui, fun, name, &temp_ns, false);
            let no_type = cx.no_type();
            builder::explicit_call(
                cx,
                fun_bui,
                fun,
                name,
                &temp_ns,
                Some(no_type),
                false,
                false,
                None,
                method_id,
                None,
            );

            cx.push_scope(fun);
        }

        // Save the with depth, if there is one, since the FunctionCommonNode is going to get hoisted
        // and there won't be a WithStatementNode above it anymore after hoisting.
        if cx.sema.statics.with_depth != -1 {
            let with_depth = cx.sema.statics.with_depth;
            cx.ast.get_mut::<FunctionCommon>(id).sem.with_depth = with_depth;
        }

        let scope_chain = cx.get_scopes().to_vec();
        for &scope in scope_chain.iter().rev() {
            let tag = cx.sema.builder_tag(builder_of(cx, scope));
            if matches!(
                tag,
                BuilderTag::Catch | BuilderTag::With | BuilderTag::Activation
            ) {
                // copy the scope chain, since the func will be hoisted
                cx.ast.get_mut::<FunctionCommon>(id).sem.scope_chain = Some(scope_chain);
                break;
            }
        }

        if is_named_anon {
            // We can pop the scope now since it's been saved by the function.
            cx.pop_scope();
        }

        // fexpr_sets is a stack of sets of function expressions.
        // Each set contains the functions at a particular scope level.
        let scope = cx.scope();
        let set: NodeListId = if cx.sema.builder_tag(builder_of(cx, scope)) == BuilderTag::Class {
            *self
                .staticfexprs_sets
                .last()
                .expect("asc: staticfexprs_sets is empty")
        } else {
            *self.fexprs_sets.last().expect("asc: fexprs_sets is empty")
        };
        // If it is not in the set for the current scope, then add it.
        let list = &mut cx.ast.node_lists[set];
        if !list.contains(&id) {
            list.push(id);
        }
    }

    /// The `node.ref == null` branch outside a method: parameters, the
    /// `arguments` variable, the body's flow analysis between `StartMethod`
    /// and `FinishMethod`, then the nested function expressions.
    // java: FlowAnalyzer.java:2310 evaluate(Context, FunctionCommonNode) (body visit)
    fn function_common_body(&mut self, cx: &mut Cx, id: NodeId) {
        let (used_namespaces, imported_names) = {
            let sem = &cx.ast.get::<FunctionCommon>(id).sem;
            (sem.used_namespaces, sem.imported_names)
        };
        // QUIRK: the pushes are conditional, the pops at the end are not.
        if let Some(u) = used_namespaces {
            self.usednamespaces_sets.push(u);
        }
        if let Some(m) = imported_names {
            self.importednames_sets.push(m);
        }

        // Start processing a new function. Add an empty function set to the
        // function sets.
        let l = cx.ast.new_node_list();
        self.fexprs_sets.push(l);
        let l = cx.ast.new_node_list();
        self.staticfexprs_sets.push(l);
        let l = cx.ast.new_node_list();
        self.instanceinits_sets.push(l);

        // Create a reference to the name.
        let identifier = cx.ast.get::<FunctionCommon>(id).identifier;
        let val = self.eval(cx, identifier);
        let r: Option<RefId> = val.and_then(Value::as_ref);
        cx.ast.get_mut::<FunctionCommon>(id).sem.r#ref = r;
        let r = r.expect("asc: NPE: FunctionCommonNode.ref is null");
        let fc = cx.ast.get::<FunctionCommon>(id);
        let (internal_name, signature, body, use_stmts, kind) = (
            fc.internal_name,
            fc.signature
                .expect("asc: NPE: FunctionCommonNode.signature"),
            fc.body,
            fc.use_stmts,
            fc.kind,
        );
        let fun = fc.sem.fun.expect("asc: fun set on the first visit");
        cx.sema.objects[fun].name = internal_name; // ISSUE: don't know if this is necessary.

        let ref_name = cx.sema.refs[r].name;
        let namespace_ids = cx.ast.get::<FunctionCommon>(id).sem.namespace_ids.clone();
        let region = self.region_debug_name(cx, ref_name, namespace_ids.as_deref(), kind as i32);
        self.region_name_stack.push(region);

        // The activation object is the compile-time model of the
        // function activation. It is different than the function
        // object, which represents the function constructor.
        let act_bui = cx
            .sema
            .new_builder(builder::Builder::new(BuilderKind::Activation));
        let no_type = cx.no_type();
        let activation = object::new_built(cx, act_bui, Some(no_type));
        cx.sema.objects[fun].activation = Some(activation);

        {
            let n = i32::try_from(cx.get_scopes().len()).expect("asc: scope depth") - 1;
            let obj = cx.scope_at(n);
            let classname: Option<QName> =
                cx.sema.builders[builder_of(cx, obj)].c.classname.clone();
            cx.sema.builders[act_bui].c.classname = classname;
            cx.sema.objects[activation].name = internal_name;
        }

        cx.push_scope(activation);

        // The following stacks are not actually used. They are
        // left here for their side effects.
        // QUIRK: max_params/locals/temps are pushed here and never popped.
        let param_count = query::size(cx.ast, signature);
        let (var_count, temp_count) = {
            let sem = &cx.ast.get::<FunctionCommon>(id).sem;
            (sem.var_count, sem.temp_count)
        };
        self.fun_name_stack.push(internal_name);
        self.max_params_stack.push(param_count);
        self.max_locals_stack
            .push(if body.is_some() { var_count } else { 0 });
        self.max_temps_stack
            .push(if body.is_some() { temp_count } else { 0 });
        self.with_used_stack.push(0);
        self.exceptions_used_stack.push(0);

        if let Some(u) = use_stmts {
            self.eval(cx, u);
        }

        flush_unresolved(self, cx, Sets::Rt);

        self.eval(cx, signature);

        let ce_top = self.ce_unresolved_sets.last().copied();
        self.add_all_unresolved(cx, ce_top);
        self.unresolved.clear();

        let scope_index = i32::try_from(cx.get_scopes().len()).expect("asc: scope depth") - 1;
        let obj = cx.scope_at(scope_index);
        if cx.ast.get::<FunctionCommon>(id).sem.needs_arguments & METHOD_ARGUMENTS != 0 {
            let namespace = NsId(
                cx.ast
                    .get::<FunctionCommon>(id)
                    .sem
                    .default_namespace
                    .expect("asc: default_namespace set on the first visit"),
            );
            let arguments = cx.atoms.intern("arguments");
            if !object::has_name(cx, obj, GET_TOKEN, arguments, namespace) {
                let bui = builder_of(cx, obj);
                let var_id = builder::variable(cx, bui, obj);
                let array_type = cx.array_type();
                builder::explicit_var_single_ns(
                    cx,
                    bui,
                    obj,
                    arguments,
                    namespace,
                    Some(array_type),
                    None,
                    None,
                    var_id,
                );
            } else {
                // don't actually need 'arguments' since there is a parameter or var with the same name
                cx.ast.get_mut::<FunctionCommon>(id).sem.needs_arguments ^= METHOD_ARGUMENTS;
            }
        }

        let is_constructor = cx.atoms.str(cx.sema.refs[r].name) == "$construct";

        if is_constructor && cx.ast.get::<FunctionSignature>(signature).result.is_some() {
            let pos = query::pos(cx.ast, id);
            cx.error(pos, ErrorCode::CtorWithReturnType, &[]);
        }

        let is_fundef = cx
            .ast
            .get::<FunctionCommon>(id)
            .fn_flags
            .contains(FunFlags::IS_FUNDEF);
        match body {
            Some(body) => {
                if !is_fundef {
                    self.this_contexts.push(this_ctx::GLOBAL_THIS);
                }

                let state = if is_constructor {
                    super_ctx::SUPER_STATEMENT
                } else {
                    super_ctx::SUPER_ERROR
                };
                self.super_context.push(state);

                if let Some(inits) = cx.ast.get::<FunctionSignature>(signature).inits {
                    let scope_depth =
                        i32::try_from(cx.get_scope_depth()).expect("asc: scope depth");
                    let iframe = cx.scope_at(scope_depth - 2);
                    let is_instance =
                        cx.sema.builder_tag(builder_of(cx, iframe)) == BuilderTag::Instance;

                    // Make get & method slots invisible, only set slots will be visible.
                    if is_instance {
                        cx.sema.objects[iframe]
                            .flags
                            .insert(crate::value::ObjFlags::INIT_ONLY_VIEW);
                    }

                    self.this_contexts.push(this_ctx::INIT_THIS);
                    self.eval(cx, inits);
                    self.this_contexts.pop();

                    if is_instance {
                        cx.sema.objects[iframe]
                            .flags
                            .remove(crate::value::ObjFlags::INIT_ONLY_VIEW);
                    }
                }

                if is_constructor && cx.dialect(11) {
                    *self
                        .super_context
                        .last_mut()
                        .expect("asc: super_context pushed above") = super_ctx::SUPER_ERROR_ES4;
                }

                self.eval(cx, body);

                let temp_count = self.fg.get_temp_count();
                let act_var_count = cx.sema.objects[activation].var_count;
                let sem = &mut cx.ast.get_mut::<FunctionCommon>(id).sem;
                sem.temp_count = temp_count;
                sem.var_count = act_var_count - param_count;

                self.super_context.pop();
                if !is_fundef {
                    self.this_contexts.pop();
                }
            }
            None => {
                let name = *self.fun_name_stack.last().expect("pushed above");
                let params = *self.max_params_stack.last().expect("pushed above");
                self.start_method(cx, name, params, 0 /* no locals */, 0, false, 0);
            }
        }

        let (needs_arguments, debug_name, is_native) = {
            let fc = cx.ast.get::<FunctionCommon>(id);
            (
                fc.sem.needs_arguments,
                fc.sem.debug_name,
                fc.fn_flags.contains(FunFlags::IS_NATIVE),
            )
        };
        let name = *self.fun_name_stack.last().expect("pushed above");
        let depth = i32::try_from(cx.get_scopes().len()).expect("asc: scope depth");
        self.finish_method(
            cx,
            name,
            None,
            &[],
            Some(activation),
            needs_arguments,
            depth,
            debug_name,
            is_native,
            false,
            &[],
        );

        if self.with_used_stack.pop().expect("pushed above") != 0 {
            cx.ast.get_mut::<FunctionCommon>(id).fn_flags |= FunFlags::WITH_USED;
        }
        if self.exceptions_used_stack.pop().expect("pushed above") != 0 {
            cx.ast.get_mut::<FunctionCommon>(id).fn_flags |= FunFlags::EXCEPTIONS_USED;
        }

        self.fun_name_stack.pop();

        // Store the accumulated fexprs in this node for CodeGeneration
        let fexprs = *self.fexprs_sets.last().expect("pushed above");
        cx.ast.get_mut::<FunctionCommon>(id).sem.fexprs = Some(fexprs);

        // Now evaluate each function expression
        self.this_contexts.push(this_ctx::GLOBAL_THIS);
        let mut i = 0;
        while i < cx.ast.node_lists[fexprs].len() {
            let fexpr = cx.ast.node_lists[fexprs][i];
            self.eval(cx, fexpr);
            i += 1;
        }
        self.this_contexts.pop();

        self.instanceinits_sets.pop();
        self.staticfexprs_sets.pop();
        self.fexprs_sets.pop();
        cx.pop_scope(); // activation

        self.region_name_stack.pop();
        self.usednamespaces_sets.pop();
        self.importednames_sets.pop();
    }

    /// `cx.debugName(region_name_stack.back(), name, namespace_ids, kind)`,
    /// interned.
    // java: Context.java:1610 debugName(String, String, ObjectList<String>, int) (FA call sites)
    fn region_debug_name(
        &self,
        cx: &mut Cx,
        name: Atom,
        namespace_ids: Option<&[Atom]>,
        kind: i32,
    ) -> Atom {
        let region = *self
            .region_name_stack
            .last()
            .expect("asc: region_name_stack is empty");
        let s = cx.debug_name(
            cx.atoms.str(region),
            cx.atoms.str(name),
            namespace_ids,
            kind,
        );
        cx.atoms.intern(&s)
    }
}

impl FlowAnalyzer {
    /// Defines the function's slots in the variable definition scope
    /// (override checks, disp ids via `Builder.Method`), then evaluates the
    /// `FunctionCommonNode` and records its internal name in the slots.
    /// With `needs_init` (a closure, PORTING.md A2) it also evaluates the
    /// `name = fexpr` init statement.
    // java: FlowAnalyzer.java:3497 evaluate(Context, FunctionDefinitionNode)
    pub fn function_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        // switch context to the one used to parse this node, for error reporting
        let guard = FileGuard::switch(cx, id);
        self.function_definition_in(cx, id);
        guard.restore(cx);
        None
    }

    // java: FlowAnalyzer.java:3497 evaluate(Context, FunctionDefinitionNode) (body, after the context switch)
    #[allow(clippy::if_same_then_else)] // F2: Java's redefinition checks are kept arm by arm
    fn function_definition_in(&mut self, cx: &mut Cx, id: NodeId) {
        let fd = *cx.ast.get::<FunctionDefinition>(id);
        let pkgdef = fd.def.pkgdef;
        let attrs_id = fd.def.attrs;
        let pos = query::pos(cx.ast, id);

        // If this is a toplevel definition (pkgdef!=null), then set up access namespaces
        if let Some(p) = pkgdef
            && cx.get_scopes().len() == 1
        {
            self.push_pkgdef_namespaces(cx, p, true);
            set_global_is_in_package(cx, true);
        }

        // Attributes
        let mut is_static = false;
        let mut is_intrinsic = false;
        let mut is_native = false;
        let mut is_ctor = false;
        let mut is_final = false;
        let mut is_override = false;
        let is_prototype = fd.is_prototype;
        let mut is_dynamic = false;
        let mut namespaces: Vec<NsId> = Vec::new();
        let mut namespace_ids: Vec<Atom> = Vec::with_capacity(1);

        if let Some(attrs) = attrs_id {
            let a = cx.ast.get::<AttributeList>(attrs);
            let (has_virtual, has_final, has_static, has_override, has_dynamic) = (
                a.has_virtual,
                a.has_final,
                a.has_static,
                a.has_override,
                a.has_dynamic,
            );
            let (has_intrinsic, has_native) = (a.has_intrinsic, a.has_native);
            let apos = query::pos(cx.ast, attrs);
            if has_virtual && has_final {
                cx.error(apos, ErrorCode::FuncIsVirtualAndFinal, &[]);
            }
            if has_static && has_virtual {
                cx.error(apos, ErrorCode::FuncIsStaticAndVirtual, &[]);
            }
            if has_static && has_override {
                cx.error(apos, ErrorCode::FuncIsStaticAndOverride, &[]);
            }
            if has_static && has_dynamic {
                cx.error(apos, ErrorCode::InvalidDynamic, &[]);
            }

            is_static = has_static;
            is_intrinsic = has_intrinsic;
            is_native = has_native;
            is_dynamic = has_dynamic;

            is_final = if is_static {
                true // statics are always final
            } else {
                has_final
            };
            is_override = has_override;
        }

        self.compute_namespaces(cx, attrs_id, &mut namespaces, &mut namespace_ids);
        if pkgdef.is_none()
            && cx.get_scopes().len() == 1
            && let Some(attrs) = attrs_id
        {
            let public = cx.atoms.intern(PUBLIC);
            if query::has_attribute(cx.ast, attrs, public) {
                let apos = query::pos(cx.ast, attrs);
                cx.error(apos, ErrorCode::InvalidPublic, &[]);
            }
        }

        let name_node = cx.ast.get::<FunctionName>(fd.name);
        let name_kind_tok = name_node.kind;
        let name_kind = name_kind_tok as i32;
        let name_ident = name_node
            .identifier
            .expect("asc: NPE: FunctionNameNode.identifier");
        let ident_name = cx.ast.get::<asc_syntax::ast::Identifier>(name_ident).name;
        let ident_pos = query::pos(cx.ast, name_ident) as i32;
        let fexpr = fd.fexpr;
        let init = cx.nf(|nf| {
            let qualified_identifier = nf.qualified_identifier(attrs_id, ident_name, ident_pos);
            let assign =
                nf.assignment_expression(qualified_identifier, TokenKind::Const, fexpr, -1);
            nf.expression_statement(assign, -1)
        });
        // var statements always have a empty result
        cx.ast.get_mut::<ExpressionStatement>(init).is_var_stmt = true;
        cx.ast.get_mut::<FunctionDefinition>(id).init = Some(init);

        // Compute reference
        let is_first_time = fd.r#ref.is_none();
        let val = self.eval(cx, name_ident);
        let r = val.and_then(Value::as_ref);
        cx.ast.get_mut::<FunctionDefinition>(id).r#ref = r;
        let r = r.expect("asc: NPE: FunctionDefinitionNode.ref is null");

        cx.ast.get_mut::<FunctionCommon>(fexpr).sem.namespace_ids = Some(namespace_ids.clone());

        // Get the current object and its builder
        let obj = Self::get_variable_definition_scope(cx)
            .expect("asc: NPE: no variable definition scope");
        let bui = builder_of(cx, obj);
        let bui_tag = cx.sema.builder_tag(bui);

        let ref_name = cx.sema.refs[r].name;
        let region = self.region_debug_name(cx, ref_name, Some(&namespace_ids), name_kind);
        self.region_name_stack.push(region);

        // Constructor? Tweak the name
        let cname = *self
            .fun_name_stack
            .last()
            .expect("asc: fun_name_stack is empty");
        if cname == cx.sema.refs[r].name {
            if bui_tag == BuilderTag::Instance {
                is_ctor = true;
                cx.sema.refs[r].name = cx.atoms.intern("$construct");
                is_final = true; // not strictly speaking, but can't be hidden, can't be overriden
                namespaces.push(cx.public_namespace());
            } else {
                cx.error(pos, ErrorCode::ConstructorsMustBeInstanceMethods, &[]);
            }
            if name_kind == SET_TOKEN || name_kind == GET_TOKEN {
                cx.error(pos, ErrorCode::ConstructorCannnotBeGetterSetter, &[]);
            }
            if let Some(attrs) = attrs_id {
                let public = cx.public_namespace().obj();
                if cx
                    .ast
                    .get::<AttributeList>(attrs)
                    .namespaces
                    .iter()
                    .any(|&ns| ns != public)
                {
                    cx.error(pos, ErrorCode::ConstructorMustBePublic, &[]);
                }
            }
        }

        if matches!(bui_tag, BuilderTag::Activation | BuilderTag::Catch)
            && (name_kind == SET_TOKEN || name_kind == GET_TOKEN)
        {
            cx.error(pos, ErrorCode::InvalidNestedAccessor, &[]);
        }

        let mut is_interface_method = false;
        let mut is_instance_method = false;
        if bui_tag == BuilderTag::Instance {
            is_instance_method = true;
            is_interface_method = cx.sema.objects[obj]
                .ty
                .is_some_and(|t| types::ti_is_interface(cx.sema, t));
        } else if let Some(c) = cx.sema.builders[bui].as_class()
            && c.is_interface
        {
            is_interface_method = true;
        }
        let user_body = cx
            .ast
            .get::<FunctionCommon>(fexpr)
            .fn_flags
            .contains(FunFlags::USER_DEFINED_BODY);
        if is_interface_method || is_native {
            if is_interface_method && is_native {
                cx.error(pos, ErrorCode::InvalidInterfaceNative, &[]);
            }
            if user_body {
                let code = if is_interface_method {
                    ErrorCode::InterfaceMethodWithBody
                } else {
                    ErrorCode::NativeMethodWithBody
                };
                cx.error(pos, code, &[]);
            }
        } else if !user_body && !is_ctor && !is_native && !is_dynamic {
            //ctors and native and dynamic methods don't need bodies
            cx.error(pos, ErrorCode::FunctionWithoutBody, &[]);
        }

        if let Some(attrs) = attrs_id {
            let a = cx.ast.get::<AttributeList>(attrs);
            let (has_final, has_access) = (
                a.has_final,
                a.has_private || a.has_protected || a.has_internal || a.has_public,
            );
            if has_final && (!is_instance_method || is_interface_method) {
                cx.error(pos, ErrorCode::InvalidFinalUsage, &[]);
            }
            if is_interface_method
                && has_access
                && cx.atoms.str(cx.sema.refs[r].name) != "$construct"
            {
                // todo fix error msg
                cx.error(pos, ErrorCode::BadAccessInterfaceMember, &[]);
            }
        }

        if is_static && is_interface_method {
            cx.error(pos, ErrorCode::InvalidStatic, &[]);
        }

        if is_interface_method {
            // Namespace attributes are not allowed on interface methods
            if attrs_id.is_some_and(|a| cx.ast.get::<AttributeList>(a).user_namespace.is_some()) {
                cx.error(pos, ErrorCode::InterfaceNamespaceAttribute, &[]);
            }
        }
        // If the method is public and matches an interface method name, add
        // the interface namespaces.
        else if self
            .interface_methods
            .as_ref()
            .is_some_and(|m| m.size() > 0)
            && namespaces.contains(&cx.public_namespace())
        {
            // Builder.removeBuilderNames is always true (PORTING.md §5).
            let ty = if name_kind == SET_TOKEN {
                NameKind::Set
            } else {
                NameKind::Get
            };
            let name = cx.sema.refs[r].name;
            let q = self
                .interface_methods
                .as_ref()
                .expect("checked above")
                .get_qualifiers(cx.sema, cx.atoms, name, ty);
            if let Some(q) = q {
                for (ns, _) in q.iter() {
                    namespaces.push(ns);
                    let ns_id = cx.sema.ns_name(ns);
                    namespace_ids.push(ns_id);
                    // Java shares this list with `node.fexpr.namespace_ids`.
                    if let Some(ids) =
                        &mut cx.ast.get_mut::<FunctionCommon>(fexpr).sem.namespace_ids
                    {
                        ids.push(ns_id);
                    }
                }
            }
        }

        // Define a Call slot on the current frame. There are three possible
        // interpretations for this node:
        // 1/ it overrides an inherited method - reuse the inherited explicit
        //    binding, give it a new implicit binding
        // 2/ it overrides an non-inherited method - if it is in a strict
        //    context, then report an error, otherwise give it a new implicit
        //    binding
        // 3/ it introduces a new method - give it a new explicit binding

        let mut slot_id: i32 = -1;
        let kind = if name_kind == SET_TOKEN {
            SET_TOKEN
        } else {
            GET_TOKEN
        };
        let mut open_definition_namespaces: Vec<NsId> =
            if attrs_id.is_some_and(|a| cx.ast.get::<AttributeList>(a).user_namespace.is_some()) {
                namespaces.clone()
            } else {
                let top = *self
                    .used_def_namespaces_sets
                    .last()
                    .expect("asc: used_def_namespaces_sets is empty");
                cx.ast.ns_lists[top].iter().map(|&o| NsId(o)).collect()
            };

        let name = cx.sema.refs[r].name;
        let has_namespaces =
            object::has_names(cx, obj, kind, name, &mut open_definition_namespaces, true);

        if let Some(has_namespaces) = has_namespaces {
            // Can only override instance methods
            if bui_tag == BuilderTag::Instance {
                let last = *has_namespaces.last().expect("asc: hasNames is never empty");
                slot_id = object::get_slot_index(cx, obj, kind, name, Some(last));

                // ISSUE: need to check that all names are to the same slot

                // Get the implicit method slot to get the default method_id
                let implied_id = object::get_implicit_index(cx, obj, slot_id, EMPTY_TOKEN);

                // If slot id is less than zero, then this is a getter or setter. Getter
                // and setter method ids are encoded in their explicit slot, so nothing
                // do do here
                if implied_id >= 0 {
                    // check that the override is at least as accessible as the overriden
                    if !is_ctor && !self.namespaces_contains(&namespaces, &has_namespaces) {
                        let both_protected = namespaces.len() == 1
                            && has_namespaces.len() == 1
                            && object::is_protected(cx.sema, namespaces[0].obj())
                            && object::is_protected(cx.sema, has_namespaces[0].obj());
                        if !both_protected {
                            cx.error(pos, ErrorCode::IncompatibleOverride, &[]);
                        }
                    }

                    let overridden_kind = if slot_id == implied_id {
                        kind
                    } else {
                        EMPTY_TOKEN
                    };
                    if overridden_kind != name_kind && !is_ctor {
                        cx.error(pos, ErrorCode::IncompatibleOverride, &[]);
                    }

                    // check signature and final (Java: `if( true )`)
                    let slot =
                        object::get_slot(cx, obj, implied_id).expect("asc: NPE: no implicit slot");
                    let (slot_intrinsic, method_id, slot_final, declared_by) = {
                        let s = &cx.sema.slots[slot];
                        (
                            s.flags.contains(SlotFlags::INTRINSIC),
                            s.get_method_id(),
                            s.flags.contains(SlotFlags::FINAL),
                            s.declared_by,
                        )
                    };
                    is_dynamic = slot_intrinsic;
                    if slot_final && !is_ctor {
                        let code = if name_kind == SET_TOKEN || name_kind == GET_TOKEN {
                            ErrorCode::OverrideFinalAccessor
                        } else {
                            ErrorCode::FinalMethodRedefinition
                        };
                        cx.error(pos, code, &[]);
                    }

                    if declared_by == Some(obj) {
                        // This was already defined at this level, it was not inherited from a base class
                        cx.error(pos, ErrorCode::DuplicateFunction, &[]);
                    } else if is_prototype || is_dynamic {
                        is_override = true;
                    } else if !is_override && !is_ctor {
                        cx.error(pos, ErrorCode::OverrideOfFuncNotMarkedForOverride, &[]);
                    }

                    let no_type = Some(cx.no_type());
                    let method_id = java_id(method_id);
                    slot_id = if name_kind == GET_TOKEN {
                        builder::explicit_get(
                            cx,
                            bui,
                            obj,
                            name,
                            &namespaces,
                            no_type,
                            is_final,
                            is_override,
                            None,
                            method_id,
                            None,
                        )
                    } else if name_kind == SET_TOKEN {
                        builder::explicit_set(
                            cx,
                            bui,
                            obj,
                            name,
                            &namespaces,
                            no_type,
                            is_final,
                            is_override,
                            None,
                            method_id,
                            None,
                        )
                    } else {
                        builder::explicit_call(
                            cx,
                            bui,
                            obj,
                            name,
                            &namespaces,
                            no_type,
                            is_final,
                            is_override,
                            None,
                            method_id,
                            None,
                        )
                    };

                    if !is_ctor {
                        // Constructors don't actually override the base class constructor
                        // Can have different signatures, so don't mark it as having an overriden slot
                        // so we won't do signature matching later.
                        let overridden_slot = slot;
                        let implicit = object::get_implicit_index(cx, obj, slot_id, EMPTY_TOKEN);
                        let override_slot = object::get_slot(cx, obj, implicit)
                            .expect("asc: NPE: no override slot");
                        cx.sema.slots[override_slot].aux_mut().overridden = Some(overridden_slot);
                    }
                } else {
                    // cn: I think accessors now always end up in the block above, making this else block obsolete.
                    let slot =
                        object::get_slot(cx, obj, slot_id).expect("asc: NPE: no explicit slot");
                    if cx.sema.slots[slot].get_method_id() <= 0 {
                        cx.error(pos, ErrorCode::OverrideFinalAccessor, &[]);
                    }

                    // ISSUE: implement accessor overriding
                }
            } else if bui_tag == BuilderTag::Class {
                cx.error(pos, ErrorCode::DuplicateFunction, &[]);
            } else if bui_tag == BuilderTag::Global
                && (pkgdef.is_some() || namespaces[0] != has_namespaces[0])
                && is_first_time
            {
                cx.error(pos, ErrorCode::DuplicateFunction, &[]);
            } else if cx.use_static_semantics() && is_first_time {
                // ISSUE: remove use of this flag by not evaluating this code twice
                cx.error(pos, ErrorCode::DuplicateFunction, &[]);
            } else {
                slot_id = object::get_slot_index(cx, obj, GET_TOKEN, name, Some(has_namespaces[0]));
            }
        } else {
            if is_override && !is_ctor {
                if is_interface_method {
                    cx.error(pos, ErrorCode::InvalidOverrideUsage, &[]);
                } else {
                    let n = namespaces[0];
                    let un = cx.sema.objects[n.obj()]
                        .ns_data()
                        .and_then(|d| d.unresolved.as_ref())
                        .map(|u| (u.resolved, u.node));
                    match un {
                        Some((false, node)) => {
                            let node = node.expect("asc: NPE: UnresolvedNamespace.node");
                            let upos = query::pos(cx.ast, node);
                            cx.error(upos, ErrorCode::UnknownNamespace, &[]);
                        }
                        _ => cx.error(pos, ErrorCode::OverrideNotFound, &[]),
                    }
                }
            }

            let no_type = Some(cx.no_type());
            slot_id = if name_kind == GET_TOKEN {
                // Add getter to local dispatch table
                let get_name = builder::concat(cx.atoms, &[Piece::Atom(name), Piece::Str("$get")]);
                let method_id = builder::method(cx, bui, obj, get_name, &namespaces, is_intrinsic);
                builder::explicit_get(
                    cx,
                    bui,
                    obj,
                    name,
                    &namespaces,
                    no_type,
                    is_final,
                    is_override,
                    None,
                    method_id,
                    None,
                )
            } else if name_kind == SET_TOKEN {
                let set_name = builder::concat(cx.atoms, &[Piece::Atom(name), Piece::Str("$set")]);
                let method_id = builder::method(cx, bui, obj, set_name, &namespaces, is_intrinsic);
                builder::explicit_set(
                    cx,
                    bui,
                    obj,
                    name,
                    &namespaces,
                    no_type,
                    is_final,
                    is_override,
                    None,
                    method_id,
                    None,
                )
            } else {
                let method_id = builder::method(cx, bui, obj, name, &namespaces, is_intrinsic);
                builder::explicit_call(
                    cx,
                    bui,
                    obj,
                    name,
                    &namespaces,
                    no_type,
                    is_final,
                    is_override,
                    None,
                    method_id,
                    None,
                )
            };
        }

        // At this point we have either reported a redefinition error, or have
        // the explicit slot for the function being defined, and an implicit
        // slot for the implementation (i.e. method name, call seq).
        // Now we specify the implementation.

        if is_intrinsic {
        } else if slot_id >= 0 {
            // (`node.fexpr != null` always holds: the parser never builds a
            // FunctionDefinitionNode without one.)
            {
                let fc = cx.ast.get_mut::<FunctionCommon>(fexpr);
                fc.fn_flags.set(FunFlags::IS_NATIVE, is_native);
                fc.kind = name_kind_tok; // inherited attribute
            }

            let slot = object::get_slot(cx, obj, slot_id).expect("asc: NPE: no slot");

            // FunctionCommonNode gets evaluated twice. The first time is for initializing
            // the function object and adding it to the list of nodes to be evaluated later.
            // The second time (this time) is for evaluating the function body.
            let val = self.eval(cx, fexpr);
            let val = match val {
                Some(v) => crate::value::dispatch::get_value(cx, v),
                None => None,
            };
            cx.sema.slots[slot].set_object_value(val.and_then(Value::as_obj));

            if let Some(slot_obj) = cx.sema.slots[slot].get_object_value() {
                // Resolve this function to its local dispatch id, if it is virtual, or a global
                // method id (method info) if it is not (see the Java comment).
                let internal_name = cx.ast.get::<FunctionCommon>(fexpr).internal_name;
                if is_ctor {
                    match cx.sema.builders[bui].as_instance_mut() {
                        Some(ib) => {
                            ib.has_ctor = true;
                            ib.ctor_name = Some(internal_name);
                        }
                        None => cx.error(pos, ErrorCode::ConstructorsMustBeInstanceMethods, &[]),
                    }
                }

                // Copy the implementation details into the implicit call slot
                slot_id = object::get_implicit_index(cx, obj, slot_id, EMPTY_TOKEN);
                let implicit = object::get_slot(cx, obj, slot_id).expect("asc: NPE: no slot");
                cx.sema.slots[implicit].set_method_name(internal_name);
                let implicit = object::get_slot(cx, obj, slot_id).expect("asc: NPE: no slot");
                cx.sema.slots[implicit]
                    .flags
                    .set(SlotFlags::INTRINSIC, is_dynamic);
                cx.sema.objects[slot_obj].name = internal_name;
            }

            let region = *self.region_name_stack.last().expect("pushed above");
            cx.ast.get_mut::<FunctionCommon>(fexpr).sem.debug_name = region;
        }
        self.region_name_stack.pop();

        let at_top = |cx: &Cx| pkgdef.is_some() && cx.get_scopes().len() == 1;
        if at_top(cx) {
            self.pop_pkgdef_namespaces(true);
            set_global_is_in_package(cx, false);
        }

        if cx.ast.get::<FunctionDefinition>(id).needs_init {
            if at_top(cx) {
                self.push_pkgdef_namespaces(cx, pkgdef.expect("checked above"), true);
                set_global_is_in_package(cx, true);
            }

            self.eval(cx, init);

            if at_top(cx) {
                self.pop_pkgdef_namespaces(true);
                set_global_is_in_package(cx, false);
            }
        }
    }

    /// Imported functions are defined by the `ImportBuilder` path.
    // java: FlowAnalyzer.java:4057 evaluate(Context, BinaryFunctionDefinitionNode)
    pub fn binary_function_definition(&mut self, _cx: &mut Cx, _id: NodeId) -> Option<Value> {
        None
    }

    // java: FlowAnalyzer.java:4062 evaluate(Context, FunctionNameNode)
    pub fn function_name(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let identifier = cx
            .ast
            .get::<FunctionName>(id)
            .identifier
            .expect("asc: NPE: FunctionNameNode.identifier");
        let val = self.eval(cx, identifier);
        val.and_then(Value::as_ref).map(Value::Ref)
    }

    // java: FlowAnalyzer.java:4069 evaluate(Context, FunctionSignatureNode)
    pub fn function_signature(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let FunctionSignature {
            parameter, result, ..
        } = *cx.ast.get::<FunctionSignature>(id);
        if let Some(parameter) = parameter {
            self.eval(cx, parameter);
        }
        if let Some(result) = result {
            let val = self.eval(cx, result);
            let typeref = val.and_then(Value::as_ref);
            cx.ast.get_mut::<FunctionSignature>(id).typeref = typeref;
            match typeref {
                None => {
                    let rpos = query::pos(cx.ast, result);
                    cx.error(rpos, ErrorCode::UnknownType, &[]);
                }
                Some(t) => cx.sema.refs[t].flags.insert(RefFlags::TYPE_ANNOTATION),
            }
        }
        None
    }

    /// `...rest`: a public `Array` variable in the activation.
    // java: FlowAnalyzer.java:4092 evaluate(Context, RestParameterNode)
    pub fn rest_parameter(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let obj = cx.scope();
        let bui = builder_of(cx, obj);

        let p = *cx.ast.get::<Parameter>(id);
        let identifier = p
            .identifier
            .expect("asc: NPE: RestParameterNode.identifier");
        let v = self.eval(cx, identifier);
        let r = v.and_then(Value::as_ref);
        cx.ast.get_mut::<Parameter>(id).r#ref = r;
        if let Some(ty) = p.r#type {
            let v = self.eval(cx, ty);
            let typeref = v.and_then(Value::as_ref);
            cx.ast.get_mut::<Parameter>(id).typeref = typeref;
            if let Some(t) = typeref {
                cx.sema.refs[t].flags.insert(RefFlags::TYPE_ANNOTATION);
            }
        }

        let namespaces = [cx.public_namespace()];

        // Allocate space for the variable and create the property
        // slots. A property is represented at compile-time as a
        // name and a pair of accessors (getter and setter).
        let var_id = builder::variable(cx, bui, obj);
        let r = r.expect("asc: NPE: RestParameterNode.ref is null");
        let name = cx.sema.refs[r].name;
        let array_type = cx.array_type();
        builder::explicit_var(
            cx,
            bui,
            obj,
            name,
            &namespaces,
            Some(array_type),
            None,
            None,
            var_id,
        );

        Some(Value::Ref(r))
    }

    /// A parameter: a variable in the activation, in the default namespace
    /// (public for interface methods), with the annotated type's reference.
    // java: FlowAnalyzer.java:4127 evaluate(Context, ParameterNode)
    pub fn parameter(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let obj = cx.scope();
        let bui = builder_of(cx, obj);

        let p = *cx.ast.get::<Parameter>(id);
        let identifier = p.identifier.expect("asc: NPE: ParameterNode.identifier");
        let v = self.eval(cx, identifier);
        let r = v.and_then(Value::as_ref);
        cx.ast.get_mut::<Parameter>(id).r#ref = r;

        if let Some(init) = p.init {
            self.eval(cx, init);
        }

        let mut typeref = None;
        if let Some(ty) = p.r#type {
            let v = self.eval(cx, ty);
            typeref = v.and_then(Value::as_ref);
            cx.ast.get_mut::<Parameter>(id).typeref = typeref;
            match typeref {
                Some(t) => cx.sema.refs[t].flags.insert(RefFlags::TYPE_ANNOTATION),
                None => {
                    let tpos = query::pos(cx.ast, ty);
                    cx.error(tpos, ErrorCode::UnknownType, &[]);
                }
            }
        }

        let mut default_ns = *self
            .default_namespaces
            .last()
            .expect("asc: default_namespaces is empty");
        if object::is_interface(cx.sema, default_ns.obj()) {
            // parameters of interface methods should be public
            default_ns = cx.public_namespace();
        }
        let namespaces = [default_ns];

        // Allocate space for the variable and create the property
        // slots. A property is represented at compile-time as a
        // name and a pair of accessors (getter and setter).
        let var_id = builder::variable(cx, bui, obj);
        let r = r.expect("asc: NPE: ParameterNode.ref is null");
        let name = cx.sema.refs[r].name;
        let no_type = cx.no_type();
        let slot_id = builder::explicit_var(
            cx,
            bui,
            obj,
            name,
            &namespaces,
            Some(no_type),
            None,
            None,
            var_id,
        );
        let slot = object::get_slot(cx, obj, slot_id).expect("asc: NPE: no parameter slot");
        cx.sema.slots[slot].set_type_ref(typeref);

        Some(Value::Ref(r))
    }

    // java: FlowAnalyzer.java:4182 evaluate(Context, ParameterListNode)
    pub fn parameter_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let mut i = 0;
        while i < cx.ast.get::<ParameterList>(id).items.len() {
            let it = cx.ast.get::<ParameterList>(id).items[i];
            self.eval(cx, it);
            i += 1;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use asc_syntax::ast::{FunFlags, FunctionCommon, FunctionDefinition, query};
    use asc_syntax::token::TokenKind;

    use super::super::FlowAnalyzer;
    use crate::Cx;
    use crate::builder;
    use crate::flow::graph::FlowGraph;
    use crate::idx::{Atom, FileId, NodeId, ObjId};
    use crate::names::{Multinames, NameKind};
    use crate::namespace::NsId;
    use crate::object;
    use crate::session::{Options, Session};
    use crate::value::Value;

    fn session() -> (Session, FileId) {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        (sess, f)
    }

    /// The global object on the scope chain and the FA stacks in the state
    /// `evaluate(ProgramNode)` sets up before the program's statements.
    fn setup(cx: &mut Cx) -> (FlowAnalyzer, ObjId) {
        cx.ast.nf.cx = Some(cx.file);
        cx.sema
            .statics
            .set_abc_version(crate::features::TARGET_AVM2);
        let unit = cx.sema.units.push(crate::unit::EmitUnit::new());
        cx.set_emitter(unit);
        let gb = cx.sema.new_builder(builder::global::new());
        let global = object::new_built(cx, gb, None);
        cx.push_scope(global);
        let fg = FlowGraph::new(cx, Atom::EMPTY);
        let mut fa = FlowAnalyzer::new(fg);
        let used = cx.ast.new_ns_list();
        let public = cx.public_namespace();
        cx.ast.ns_lists[used].push(public.obj());
        fa.usednamespaces_sets.push(used);
        let used_def = cx.ast.new_ns_list();
        cx.ast.ns_lists[used_def].push(public.obj());
        fa.used_def_namespaces_sets.push(used_def);
        let imported = cx.sema.multinames.push(Multinames::new());
        fa.importednames_sets.push(imported);
        fa.default_namespaces
            .push(NsId(cx.sema.b.internal_namespace));
        for _ in 0..3 {
            let l = cx.ast.new_node_list();
            fa.fexprs_sets.push(l);
        }
        let l = cx.ast.new_node_list();
        fa.staticfexprs_sets = vec![l];
        let l = cx.ast.new_node_list();
        fa.instanceinits_sets = vec![l];
        fa.fexprs_sets.truncate(1);
        let s = cx.ast.new_ref_set();
        fa.rt_unresolved_sets.push(s);
        let s = cx.ast.new_ref_set();
        fa.ce_unresolved_sets.push(s);
        fa.region_name_stack.push(Atom::EMPTY);
        let init = cx.atoms.intern("$init");
        fa.fun_name_stack.push(init);
        (fa, global)
    }

    /// `function name(p0, p1, …) {}` as a function expression without a
    /// body (`body == null`), or with `user_body` set as the parser does for
    /// a written body.
    fn fexpr(
        cx: &mut Cx,
        f: FileId,
        name: Option<&str>,
        params: &[&str],
        user_body: bool,
    ) -> NodeId {
        let name = name.map(|n| cx.atoms.intern(n));
        let params: Vec<Atom> = params.iter().map(|p| cx.atoms.intern(p)).collect();
        let id = cx.nf(|nf| {
            let ident = name.map(|n| nf.identifier(n, 1));
            let mut list = None;
            for &p in &params {
                let pi = nf.identifier(p, 2);
                let param = nf.parameter(TokenKind::Var, Some(pi), None, None, 2);
                list = Some(nf.parameter_list(list, param, 2));
            }
            let sig = nf.function_signature(list, None, 3);
            nf.function_common(f, ident, Some(sig), None, 1, None)
        });
        cx.ast
            .get_mut::<FunctionCommon>(id)
            .fn_flags
            .set(FunFlags::USER_DEFINED_BODY, user_body);
        id
    }

    fn has_get_name(cx: &Cx, ob: ObjId, name: &str) -> bool {
        let name = cx.atoms.get(name).expect("interned");
        object::get_names(cx.sema, ob).is_some_and(|n| n.find(name, NameKind::Get).is_some())
    }

    #[test]
    fn first_visit_creates_the_function_and_registers_it_once() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let (mut fa, global) = setup(&mut cx);
        let id = fexpr(&mut cx, f, None, &[], false);

        let v = fa.function_common(&mut cx, id);
        let fun = cx.ast.get::<FunctionCommon>(id).sem.fun.expect("fun");
        assert_eq!(v, Some(Value::Obj(fun)));
        let fc = cx.ast.get::<FunctionCommon>(id);
        assert!(!fc.fn_flags.contains(FunFlags::NAMED_INNER));
        assert!(fc.sem.scope_chain.is_none(), "only the global scope");
        assert_eq!(fc.sem.default_namespace, Some(cx.sema.b.internal_namespace));
        assert!(fc.sem.private_namespace.is_none());
        // used_namespaces is a copy, not the shared list
        let used = fc.sem.used_namespaces.expect("copied");
        assert_ne!(Some(&used), fa.usednamespaces_sets.last());
        assert_eq!(cx.ast.ns_lists[used].len(), 1);
        assert_eq!(cx.get_scopes(), &[global]);
        assert_eq!(cx.sema.statics.with_depth, -1);

        // Java registers a node only once per set (the `i >= size` search).
        fa.function_common_init(&mut cx, id);
        let set = fa.fexprs_sets[0];
        assert_eq!(cx.ast.node_lists[set], vec![id]);
    }

    #[test]
    fn named_function_expression_gets_a_self_slot() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let (mut fa, global) = setup(&mut cx);
        let id = fexpr(&mut cx, f, Some("fact"), &[], true);

        fa.function_common(&mut cx, id);
        let fc = cx.ast.get::<FunctionCommon>(id);
        assert!(fc.fn_flags.contains(FunFlags::NAMED_INNER));
        let fun = fc.sem.fun.expect("fun");
        assert!(has_get_name(&cx, fun, "fact"));
        // the function's own scope was pushed and popped again
        assert_eq!(cx.get_scopes(), &[global]);
    }

    #[test]
    fn body_visit_defines_parameters_and_arguments_in_the_activation() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let (mut fa, global) = setup(&mut cx);
        let id = fexpr(&mut cx, f, None, &["a", "b"], false);
        cx.ast.get_mut::<FunctionCommon>(id).sem.needs_arguments =
            asc_abc::consts::METHOD_ARGUMENTS;

        fa.function_common(&mut cx, id);
        let v = fa.function_common(&mut cx, id);

        let fc = cx.ast.get::<FunctionCommon>(id).clone();
        let fun = fc.sem.fun.expect("fun");
        assert_eq!(v, Some(Value::Obj(fun)));
        assert!(fc.sem.r#ref.is_some());
        assert_eq!(cx.sema.objects[fun].name, fc.internal_name);
        let act = cx.sema.objects[fun].activation.expect("activation");
        assert_eq!(cx.sema.objects[act].name, fc.internal_name);
        assert!(has_get_name(&cx, act, "a"));
        assert!(has_get_name(&cx, act, "b"));
        assert!(has_get_name(&cx, act, "arguments"));
        assert_eq!(
            fc.sem.needs_arguments & asc_abc::consts::METHOD_ARGUMENTS,
            asc_abc::consts::METHOD_ARGUMENTS
        );
        assert!(fc.sem.fexprs.is_some());

        // stacks are balanced, except the Java ones that are never popped
        assert_eq!(cx.get_scopes(), &[global]);
        assert_eq!(fa.fun_name_stack.len(), 1);
        assert_eq!(fa.fexprs_sets.len(), 1);
        assert_eq!(fa.staticfexprs_sets.len(), 1);
        assert_eq!(fa.instanceinits_sets.len(), 1);
        assert_eq!(fa.region_name_stack.len(), 1);
        assert_eq!(fa.usednamespaces_sets.len(), 1);
        assert_eq!(fa.importednames_sets.len(), 1);
        assert_eq!(fa.max_params_stack, vec![2]);
        assert!(fa.this_contexts.is_empty());
        assert!(fa.super_context.is_empty());
        assert!(!fa.es.doing_method);
        assert_eq!(cx.diags.error_count(), 0);
    }

    #[test]
    fn arguments_is_dropped_when_a_parameter_has_that_name() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let (mut fa, _) = setup(&mut cx);
        let id = fexpr(&mut cx, f, None, &["arguments"], false);
        cx.ast.get_mut::<FunctionCommon>(id).sem.needs_arguments =
            asc_abc::consts::METHOD_ARGUMENTS;
        fa.function_common(&mut cx, id);
        fa.function_common(&mut cx, id);
        assert_eq!(cx.ast.get::<FunctionCommon>(id).sem.needs_arguments, 0);
    }

    #[test]
    fn global_function_definition_defines_a_method_slot() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let (mut fa, global) = setup(&mut cx);
        let fexpr = fexpr(&mut cx, f, Some("foo"), &[], true);
        let foo = cx.atoms.intern("foo");
        let def = cx.nf(|nf| {
            let ident = nf.identifier(foo, 10);
            let qi = nf.qualified_identifier(None, foo, 10);
            let _ = ident;
            let name = nf.function_name(TokenKind::Empty, Some(qi), 10);
            nf.function_definition(f, None, name, fexpr, 10)
        });

        assert!(fa.function_definition(&mut cx, def).is_none());
        assert_eq!(cx.diags.error_count(), 0, "{:?}", cx.diags);

        let fd = *cx.ast.get::<FunctionDefinition>(def);
        assert!(fd.r#ref.is_some());
        let init = fd.init.expect("init statement");
        assert!(
            cx.ast
                .get::<asc_syntax::ast::ExpressionStatement>(init)
                .is_var_stmt
        );
        assert!(has_get_name(&cx, global, "foo"));

        let fc = cx.ast.get::<FunctionCommon>(fexpr).clone();
        let fun = fc.sem.fun.expect("the definition evaluates the fexpr");
        // Outside a package and without -strict, GlobalBuilder.ExplicitCall
        // makes a non-const variable slot, whose getObjectValue() is null:
        // the internal name is not copied (Java behaviour).
        assert_eq!(cx.sema.objects[fun].name, Atom::EMPTY);
        assert_eq!(cx.atoms.str(fc.sem.debug_name), "foo");
        assert_eq!(fc.kind, TokenKind::Empty);
        // registered for the later body visit
        assert_eq!(cx.ast.node_lists[fa.fexprs_sets[0]], vec![fexpr]);
        assert_eq!(fa.region_name_stack.len(), 1);
        let _ = query::pos(cx.ast, def);
    }

    #[test]
    fn function_definition_without_body_is_an_error() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let (mut fa, _) = setup(&mut cx);
        let fexpr = fexpr(&mut cx, f, Some("bar"), &[], false);
        let bar = cx.atoms.intern("bar");
        let def = cx.nf(|nf| {
            let qi = nf.qualified_identifier(None, bar, 4);
            let name = nf.function_name(TokenKind::Empty, Some(qi), 4);
            nf.function_definition(f, None, name, fexpr, 4)
        });
        fa.function_definition(&mut cx, def);
        let codes: Vec<_> = cx.diags.iter().map(|d| d.code).collect();
        assert_eq!(
            codes,
            vec![crate::diag::DiagCode::Error(
                crate::diag::ErrorCode::FunctionWithoutBody
            )],
            "{:?}",
            cx.diags
        );
    }

    /// `fun_name_stack` holds the class name inside a class: a method of
    /// that name in the instance frame is the constructor.
    #[test]
    fn instance_method_named_like_the_class_is_the_constructor() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let (mut fa, _) = setup(&mut cx);
        let test = cx.atoms.intern("Test");
        let public = cx.public_namespace();
        let ib = cx
            .sema
            .new_builder(builder::instance::new(crate::value::QName::new(
                Some(public),
                test,
            )));
        let iframe = object::new_built(&mut cx, ib, None);
        cx.push_scope(iframe);
        fa.fun_name_stack.push(test);

        let fexpr = fexpr(&mut cx, f, Some("Test"), &[], true);
        let def = cx.nf(|nf| {
            let qi = nf.qualified_identifier(None, test, 5);
            let name = nf.function_name(TokenKind::Empty, Some(qi), 5);
            nf.function_definition(f, None, name, fexpr, 5)
        });
        fa.function_definition(&mut cx, def);
        assert_eq!(cx.diags.error_count(), 0, "{:?}", cx.diags);

        let r = cx.ast.get::<FunctionDefinition>(def).r#ref.expect("ref");
        assert_eq!(cx.atoms.str(cx.sema.refs[r].name), "$construct");
        assert!(has_get_name(&cx, iframe, "$construct"));
        let internal = cx.ast.get::<FunctionCommon>(fexpr).internal_name;
        let inst = cx.sema.builders[ib]
            .as_instance()
            .expect("instance builder");
        assert!(inst.has_ctor);
        assert_eq!(inst.ctor_name, Some(internal));
        let fun = cx.ast.get::<FunctionCommon>(fexpr).sem.fun.expect("fun");
        assert_eq!(cx.sema.objects[fun].name, internal);
        // the debug name is computed before the rename
        assert_eq!(
            cx.atoms
                .str(cx.ast.get::<FunctionCommon>(fexpr).sem.debug_name),
            "Test"
        );
    }
}
