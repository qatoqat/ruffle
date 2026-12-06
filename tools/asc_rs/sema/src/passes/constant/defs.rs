// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ConstantEvaluator.java (defs)
//!
//! Owner: WP G1. The `evaluate` arms for `Node`, `VariableDefinitionNode`, `VariableBindingNode`, `BinaryFunctionDefinitionNode`, `FunctionDefinitionNode`, `FunctionCommonNode`, `FunctionNameNode`, `FunctionSignatureNode`, `ParameterNode`, `ParameterListNode`, `ProgramNode`, `PackageDefinitionNode`, `ClassDefinitionNode`, `BinaryInterfaceDefinitionNode`, `InterfaceDefinitionNode`, `ClassNameNode`, `InheritanceNode`, `AttributeListNode`, `IncludeDirectiveNode`, `ImportDirectiveNode`, `RestParameterNode`, `ConfigNamespaceDefinitionNode`, `NamespaceDefinitionNode`, `PragmaNode`, `UsePrecisionNode`, `UseNumericNode`, `UseRoundingNode`, `PragmaExpressionNode`, `TypedIdentifierNode`, `UntypedVariableBindingNode`, `UseDirectiveNode`, `PackageNameNode`, `PackageIdentifiersNode`, `MetaDataNode`, `DocCommentNode`, `ImportNode`, `BinaryProgramNode`, `BinaryClassDefNode`.
//! Helper methods called only from these arms live in `preprocess.rs`.
//!
//! Java's definition arms switch to `node.cx` (`Context cx = node.cx;`),
//! which is [`super::preprocess::with_node_cx`] here.

use asc_syntax::ast::{
    AttributeList, ClassDefinition, ClassName, FunctionCommon, FunctionDefinition, FunctionName,
    FunctionSignature, Import, ImportDirective, IncludeDirective, Inheritance, NamespaceDefinition,
    PackageDefinition, PackageIdentifiers, PackageName, Parameter, ParameterList, Pragma, Program,
    TypedIdentifier, VariableBinding, VariableDefinition, query,
};
use asc_syntax::token::TokenKind;

use crate::Cx;
use crate::diag::ErrorCode;
use crate::flow::defuse;
use crate::idx::{Atom, NodeId};
use crate::passes::super_ctx::{SUPER_ERROR, SUPER_STATEMENT};
use crate::passes::this_ctx::{ERROR_THIS, GLOBAL_THIS, INSTANCE_THIS};
use crate::slot::param::PARAM_REQUIRED;
use crate::value::Value;
use crate::{object, reference};

use super::ConstantEvaluator;
use super::preprocess::{
    check_default_value, compare_type_infos, match_signatures, no_type_info, set_init_only,
    ti_prototype, type_prototype, typeref_type_info, void_type_info, with_node_cx,
};

/// `cx.noType().prototype`.
// java: n/a — `cx.noType().prototype`
fn no_type_prototype(cx: &mut Cx) -> Option<Value> {
    let t = cx.no_type();
    type_prototype(cx, t)
}

/// `ObjectValue.undefinedValue`.
// java: n/a — `ObjectValue.undefinedValue`
fn undefined(cx: &Cx) -> Option<Value> {
    Some(Value::Obj(cx.sema.b.undefined))
}

/// `typeref.getDiagnosticTypeName()` as a message argument.
// java: n/a — `node.typeref.getDiagnosticTypeName()`
fn diagnostic_type_name(cx: &Cx, typeref: crate::idx::RefId) -> String {
    let name = reference::get_diagnostic_type_name(cx.sema, typeref);
    cx.atoms.str(name).to_owned()
}

/// `ti.getName(cx).toString()` as a message argument.
// java: n/a — `type.getName(cx).toString()`
fn type_info_name(cx: &mut Cx, ti: crate::idx::TypeInfoId) -> String {
    let q = crate::types::ti_get_name_cx(cx, ti);
    let s = q.to_java_string(cx.sema, cx.atoms);
    cx.atoms.str(s).to_owned()
}

impl ConstantEvaluator {
    // java: ConstantEvaluator.java:431 evaluate(Context, Node)
    pub fn node(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = id;
        no_type_prototype(cx)
    }

    // java: ConstantEvaluator.java:2580 evaluate(Context, VariableDefinitionNode)
    pub fn variable_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        // `node.cx` is always null in asc (the node's file is the context).
        let list = cx.ast.get::<VariableDefinition>(id).list;
        self.eval(cx, list)
    }

    /// The binding's type from its annotation; the initializer of a const
    /// or a class member is evaluated, and a constant value checked against
    /// the type and stored in the slot.
    // java: ConstantEvaluator.java:2589 evaluate(Context, VariableBindingNode)
    pub fn variable_binding(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let VariableBinding {
            variable,
            initializer,
            r#ref,
            typeref,
            kind,
            ..
        } = *cx.ast.get::<VariableBinding>(id);
        let r = r#ref.expect("asc: NPE: VariableBindingNode.ref is null");
        let slot = reference::get_slot(cx, r, TokenKind::Get as i32);

        let ty = if let Some(typeref) = typeref {
            let type_slot = reference::get_slot(cx, typeref, TokenKind::Get as i32);
            let value = type_slot.and_then(|s| cx.sema.slots[s].get_value());
            match value {
                None => {
                    self.unknown_type(cx, variable, typeref);
                    let ty = no_type_info(cx);
                    cx.sema.slots[slot.expect("asc: NPE: binding without a slot")]
                        .set_type(Some(ty));
                    ty
                }
                Some(v) if v.as_obj().and_then(|o| cx.sema.try_type(o)).is_some() => {
                    typeref_type_info(cx, typeref, type_slot)
                        .expect("asc: a TypeValue slot value has a TypeInfo")
                }
                Some(_) => {
                    // The value of the slot is not a type, so it's an
                    // unknown type.
                    self.unknown_type(cx, variable, typeref);
                    let ty = no_type_info(cx);
                    cx.sema.slots[slot.expect("asc: NPE: binding without a slot")]
                        .set_type(Some(ty));
                    ty
                }
            }
        } else {
            no_type_info(cx)
        };

        // Only class members (and consts) get their initializer evaluated.
        if let (Some(init), Some(slot)) = (initializer, slot)
            && (kind == TokenKind::Const || {
                let declared_by = cx.sema.slots[slot]
                    .declared_by
                    .expect("asc: NPE: slot without declaredBy");
                cx.sema.objects[declared_by].builder.is_some_and(|b| {
                    let b = &cx.sema.builders[b];
                    b.as_instance().is_some() || b.as_class().is_some()
                })
            })
        {
            let es4_instance = |cx: &Cx| {
                cx.sema.statics.es4_nullability && {
                    let scope = cx.scope();
                    cx.sema.objects[scope]
                        .builder
                        .is_some_and(|b| cx.sema.builders[b].as_instance().is_some())
                }
            };
            if es4_instance(cx) {
                // Initializers for instance variables should not have access
                // to this.
                let scope = cx.scope();
                set_init_only(cx.sema, scope, true);
            }
            let val = self.eval(cx, init);
            if es4_instance(cx) {
                let scope = cx.scope();
                set_init_only(cx.sema, scope, false);
            }
            let val = val.and_then(|v| crate::value::dispatch::get_value(cx, v));
            if let Some(ov) = val.and_then(Value::as_obj)
                && object::has_value(cx.sema, ov)
            {
                let checked = check_default_value(cx, ty, ov);
                if checked.is_none() {
                    let ov_ty = cx.sema.objects[ov]
                        .ty
                        .expect("asc: NPE: default value without a type");
                    let from = type_info_name(cx, ov_ty);
                    let to = type_info_name(cx, ty);
                    let pos = query::pos(cx.ast, init);
                    cx.error(pos, ErrorCode::IncompatibleDefaultValue, &[&from, &to]);
                }
                cx.sema.slots[slot].set_object_value(checked);
            }
        }

        ti_prototype(cx, ty)
    }

    /// `cx.error(node.variable.type.pos(), kError_UnknownType, typeref name)`.
    // java: n/a — the kError_UnknownType report of ConstantEvaluator.java:2598, :2617
    fn unknown_type(&self, cx: &mut Cx, variable: NodeId, typeref: crate::idx::RefId) {
        let ty_node = cx
            .ast
            .get::<TypedIdentifier>(variable)
            .r#type
            .expect("asc: NPE: TypedIdentifierNode.type is null");
        let pos = query::pos(cx.ast, ty_node);
        let name = diagnostic_type_name(cx, typeref);
        cx.error(pos, ErrorCode::UnknownType, &[&name]);
    }

    // java: ConstantEvaluator.java:2657 evaluate(Context, BinaryFunctionDefinitionNode)
    pub fn binary_function_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        // Nothing to do: all type info was set up by AbcParser.
        let _ = (cx, id);
        None
    }

    /// The function, then the getter/setter checks (matching types, setter
    /// arity and return type, getter parameters and return type).
    // java: ConstantEvaluator.java:2663 evaluate(Context, FunctionDefinitionNode)
    pub fn function_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        // Switch to the context used to parse this node, for error reporting.
        with_node_cx(cx, id, |cx| self.function_definition_in(cx, id))
    }

    // java: ConstantEvaluator.java:2665 evaluate(Context, FunctionDefinitionNode) (body, in node.cx)
    fn function_definition_in(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let FunctionDefinition {
            def,
            name,
            fexpr,
            r#ref,
            init,
            needs_init,
            version,
            ..
        } = *cx.ast.get::<FunctionDefinition>(id);

        if let Some(attrs) = def.attrs
            && !self.doing_class
        {
            self.eval(cx, attrs);
        }
        // `node.name` is not evaluated (commented out in Java).

        // `node.fexpr != null` always holds.
        if version > -1 {
            cx.push_version(version);
        }

        let r = r#ref.expect("asc: NPE: FunctionDefinitionNode.ref is null");
        let construct = cx.atoms.intern("$construct");
        let state = if cx.sema.refs[r].name == construct {
            SUPER_STATEMENT
        } else {
            SUPER_ERROR
        };
        self.super_context.push(state);
        self.eval(cx, fexpr);
        self.super_context.pop();

        // Check for get/set type compatibility. Turn off version checking to
        // avoid erroneous errors when getter/setters weren't introduced in the
        // same version.
        let old_check_ver = cx.check_version();
        cx.sema.statics.check_version = false;

        let name_kind = cx.ast.get::<FunctionName>(name).kind;
        let signature = cx
            .ast
            .get::<FunctionCommon>(fexpr)
            .signature
            .expect("asc: NPE: FunctionCommonNode.signature is null");
        let sig = *cx.ast.get::<FunctionSignature>(signature);
        let get = TokenKind::Get as i32;
        let set = TokenKind::Set as i32;

        if name_kind == TokenKind::Get || name_kind == TokenKind::Set {
            reference::get_type(cx, r, get); // lazily inherit type info
            reference::get_type(cx, r, set);
            let s1 = reference::get_slot(cx, r, get);
            let s2 = reference::get_slot(cx, r, set);
            if let (Some(s1), Some(s2)) = (s1, s2) {
                let t1 = cx.sema.slots[s1].ty;
                let t2 = match cx.sema.slots[s2].types.first() {
                    Some(&t) => t,
                    None => no_type_info(cx),
                };
                if !compare_type_infos(cx.sema, t1, Some(t2)) {
                    let tv1 = cx.sema.type_infos[t1.expect("asc: NPE: getter without a type")]
                        .get_type_value();
                    let tv2 = cx.sema.type_infos[t2].get_type_value();
                    let no_type = cx.no_type();
                    if tv1 != no_type && tv2 != no_type {
                        let pos = if name_kind == TokenKind::Get {
                            match sig.result {
                                Some(res) => query::pos(cx.ast, res),
                                None => query::pos(cx.ast, signature),
                            }
                        } else {
                            match sig.parameter {
                                Some(p) => {
                                    let first = cx.ast.get::<ParameterList>(p).items[0];
                                    let ty = cx
                                        .ast
                                        .get::<Parameter>(first)
                                        .r#type
                                        .expect("asc: NPE: ParameterNode.type is null");
                                    query::pos(cx.ast, ty)
                                }
                                None => query::pos(cx.ast, signature),
                            }
                        };
                        reference::get_slot(cx, r, set);
                        cx.error(pos, ErrorCode::AccessorTypesMustMatch, &[]);
                    }
                }
            }
        }
        if name_kind == TokenKind::Set {
            if let Some(s2) = reference::get_slot(cx, r, set) {
                let rt2 = cx.sema.slots[s2]
                    .ty
                    .expect("asc: NPE: setter without a type");
                if let Some(res) = sig.result
                    && cx.sema.type_infos[rt2].get_type_value() != cx.void_type()
                {
                    let pos = query::pos(cx.ast, res);
                    cx.error(pos, ErrorCode::BadSetterReturnType, &[]);
                }
            }
            match sig.parameter {
                Some(p) if cx.ast.get::<ParameterList>(p).items.len() == 1 => {
                    let first = cx.ast.get::<ParameterList>(p).items[0];
                    if cx.ast.get::<Parameter>(first).init.is_some() {
                        let pos = query::pos(cx.ast, p);
                        cx.error(pos, ErrorCode::SetterCannotHaveOptional, &[]);
                    }
                }
                parameter => {
                    let pos = query::pos(cx.ast, parameter.unwrap_or(signature));
                    cx.error(pos, ErrorCode::SetterMustHaveOneParameter, &[]);
                }
            }
        } else if name_kind == TokenKind::Get {
            if sig.void_anno {
                let pos = query::pos(cx.ast, signature);
                cx.error(pos, ErrorCode::BadGetterReturnType, &[]);
            }
            if let Some(p) = sig.parameter
                && !cx.ast.get::<ParameterList>(p).items.is_empty()
            {
                let pos = query::pos(cx.ast, p);
                cx.error(pos, ErrorCode::GetterCannotHaveParameters, &[]);
            }
        }

        cx.sema.statics.check_version = old_check_ver;

        if version > -1 {
            cx.pop_version();
        }

        if needs_init {
            self.eval(
                cx,
                init.expect("asc: NPE: FunctionDefinitionNode.init is null"),
            );
        }

        no_type_prototype(cx)
    }

    /// A method's override check and signature (while `doing_method`), or a
    /// whole function: return type, the base-constructor check, the
    /// initializer list, the body and the nested function expressions.
    // java: ConstantEvaluator.java:2774 evaluate(Context, FunctionCommonNode)
    pub fn function_common(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        // Switch to the original context.
        with_node_cx(cx, id, |cx| self.function_common_in(cx, id))
    }

    // java: ConstantEvaluator.java:2776 evaluate(Context, FunctionCommonNode) (body, in node.cx)
    fn function_common_in(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let (def, signature, body, kind, fn_flags, sem_ref, fun, with_depth, scope_chain, fexprs) = {
            let f = cx.ast.get::<FunctionCommon>(id);
            (
                f.def,
                f.signature
                    .expect("asc: NPE: FunctionCommonNode.signature is null"),
                f.body,
                f.kind,
                f.fn_flags,
                f.sem.r#ref,
                f.sem.fun,
                f.sem.with_depth,
                f.sem.scope_chain.clone(),
                f.sem.fexprs,
            )
        };
        let def_version = def.map_or(-1, |d| cx.ast.get::<FunctionDefinition>(d).version);

        if self.doing_method {
            if let Some(r) = sem_ref {
                let slot = reference::get_slot(cx, r, kind as i32);
                if let Some(slot) = slot
                    && let Some(overridden) = cx.sema.slots[slot].aux().and_then(|a| a.overridden)
                    && !match_signatures(cx.sema, slot, overridden)
                {
                    let pos = query::pos(cx.ast, id);
                    cx.error(pos, ErrorCode::IncompatibleOverride, &[]);
                }

                let fun = fun.expect("asc: NPE: FunctionCommonNode.fun is null");
                let activation = cx.sema.objects[fun]
                    .activation
                    .expect("asc: NPE: function without an activation");
                cx.push_scope(activation);

                if def_version > -1 {
                    cx.push_version(def_version);
                }

                self.eval(cx, signature);

                if def_version > -1 {
                    cx.pop_version();
                }
                cx.pop_scope();
            }

            return fun.map(Value::Obj);
        }

        let saved_with_depth = cx.sema.statics.with_depth;
        if with_depth != -1 {
            cx.sema.statics.with_depth = with_depth;
        }

        let saved_scopes = scope_chain.map(|chain| cx.swap_scope_chain(chain));

        if def_version > -1 {
            cx.push_version(def_version);
        }

        let fun = fun.expect("asc: NPE: FunctionCommonNode.fun is null");
        let activation = cx.sema.objects[fun]
            .activation
            .expect("asc: NPE: function without an activation");
        cx.push_scope(activation);

        let r = sem_ref.expect("asc: NPE: FunctionCommonNode.ref is null");
        let construct = cx.atoms.intern("$construct");
        let is_constructor = cx.sema.refs[r].name == construct;
        if is_constructor || fn_flags.contains(asc_syntax::ast::FunFlags::IS_NATIVE) {
            self.return_type = Some(void_type_info(cx));
        } else {
            let ty = cx.ast.get::<FunctionSignature>(signature).r#type;
            self.return_type = Some(match ty {
                Some(t) => t,
                None => no_type_info(cx),
            });
        }

        if is_constructor && cx.use_static_semantics() {
            self.check_default_base_constructor(cx, id);
        }
        let old_in_anonymous_function = self.in_anonymous_function;
        // set flag if we are processing an anonymous function
        self.in_anonymous_function = !fn_flags.contains(asc_syntax::ast::FunFlags::IS_FUNDEF);
        if self.in_anonymous_function {
            self.this_contexts.push(GLOBAL_THIS);
        }

        if let Some(inits) = cx.ast.get::<FunctionSignature>(signature).inits {
            let scope_depth = cx.get_scope_depth() as i32;
            let iframe = cx.scope_at(scope_depth - 2);

            // Make get & method slots invisible, only set slots will be
            // visible.
            set_init_only(cx.sema, iframe, true);

            // Evaluate the constructor initializer list if present.
            self.eval(cx, inits);

            // Make everything visible again.
            set_init_only(cx.sema, iframe, false);
        }

        if let Some(body) = body {
            // Don't evaluate the bodies of interface methods. It would
            // generate a bogus missing return statement error in -strict.
            // -1 is the function activation, -2 could be the class iframe,
            // -3 could be the class cframe.
            let scope_depth = cx.get_scopes().len() as i32 - 3;
            if scope_depth > 0 {
                let scope = cx.scope_at(scope_depth);
                let is_interface_method = cx.sema.objects[scope]
                    .builder
                    .and_then(|b| cx.sema.builders[b].as_class())
                    .is_some_and(|c| c.is_interface);
                if !is_interface_method {
                    self.eval(cx, body);
                }
            } else {
                self.eval(cx, body);
            }
        }
        if self.in_anonymous_function {
            self.this_contexts.pop();
        }
        self.in_anonymous_function = old_in_anonymous_function;

        self.doing_method = false;
        self.return_type = Some(no_type_info(cx)); // restore to default

        let fexprs =
            cx.ast.node_lists[fexprs.expect("asc: NPE: FunctionCommonNode.fexprs is null")].clone();
        for fexpr in fexprs {
            self.eval(cx, fexpr);
        }

        cx.pop_scope(); // activation
        if def_version > -1 {
            cx.pop_version();
        }

        if let Some(saved) = saved_scopes {
            cx.swap_scope_chain(saved);
        }
        cx.sema.statics.with_depth = saved_with_depth;

        Some(Value::Obj(fun))
    }

    /// A constructor that does not call `super()` needs a base class
    /// constructor without required parameters
    /// (`kError_NoDefaultBaseclassCtor`).
    // java: ConstantEvaluator.java:2821 evaluate(Context, FunctionCommonNode) (default base constructor check)
    fn check_default_base_constructor(&self, cx: &mut Cx, id: NodeId) {
        let scope_depth = cx.get_scope_depth() as i32;
        let iframe = cx.scope_at(scope_depth - 2);
        let Some(bui) = cx.sema.objects[iframe].builder else {
            return;
        };
        let Some(ib) = cx.sema.builders[bui].as_instance() else {
            return;
        };
        // Doesn't call the base class constructor: check for a default
        // no-args constructor.
        if ib.calls_super_ctor {
            return;
        }
        let Some(basebui) = ib.basebui else { return };
        let baseobj = cx.sema.builders[basebui]
            .c
            .object_value
            .expect("asc: NPE: base builder without an object");

        let public = cx.public_namespace();
        let construct = cx.atoms.intern("$construct");
        let r =
            reference::new_single_ns(cx, Some(baseobj), construct, public, TokenKind::Get as i32);
        let empty = TokenKind::Empty as i32;
        let slot = reference::get_slot(cx, r, empty);
        reference::get_type(cx, r, empty);

        if let Some(slot) = slot
            && cx.sema.slots[slot]
                .get_decl_styles()
                .and_then(|d| d.first())
                .is_some_and(|&d| d == PARAM_REQUIRED)
        {
            // found a slot, and it has required params
            let classname = cx.sema.builders[basebui]
                .c
                .classname
                .clone()
                .expect("asc: NPE: base builder without a classname");
            let s = classname.to_java_string(cx.sema, cx.atoms);
            let s = cx.atoms.str(s).to_owned();
            let pos = query::pos(cx.ast, id);
            cx.error(pos, ErrorCode::NoDefaultBaseclassCtor, &[&s]);
        }
    }

    // java: ConstantEvaluator.java:2953 evaluate(Context, FunctionNameNode)
    pub fn function_name(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        // Java: `assert(false)` ("Should never get here"); assertions are
        // off in the shipped compiler.
        let _ = (cx, id);
        None
    }

    /// The parameters, then the result type from the annotation (`void`, or
    /// `*` without one).
    // java: ConstantEvaluator.java:2959 evaluate(Context, FunctionSignatureNode)
    pub fn function_signature(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let FunctionSignature { parameter, .. } = *cx.ast.get::<FunctionSignature>(id);
        if let Some(parameter) = parameter {
            self.eval(cx, parameter);
        }

        let no_type = cx.no_type();
        let mut result = type_prototype(cx, no_type);

        let FunctionSignature {
            typeref,
            result: result_node,
            void_anno,
            ..
        } = *cx.ast.get::<FunctionSignature>(id);
        if let Some(typeref) = typeref {
            let typeslot = reference::get_slot(cx, typeref, TokenKind::Get as i32);
            if typeslot.is_some() {
                let ty = typeref_type_info(cx, typeref, typeslot);
                cx.ast.get_mut::<FunctionSignature>(id).r#type = ty;
            }

            if let Some(ty) = cx.ast.get::<FunctionSignature>(id).r#type {
                result = ti_prototype(cx, ty);
            } else {
                let pos = query::pos(
                    cx.ast,
                    result_node.expect("asc: NPE: FunctionSignatureNode.result is null"),
                );
                let name = diagnostic_type_name(cx, typeref);
                cx.error(pos, ErrorCode::UnknownType, &[&name]);
            }
        } else if void_anno {
            let void = void_type_info(cx);
            cx.ast.get_mut::<FunctionSignature>(id).r#type = Some(void);
            let void_type = cx.void_type();
            result = type_prototype(cx, void_type);
        } else {
            let ty = no_type_info(cx);
            cx.ast.get_mut::<FunctionSignature>(id).r#type = Some(ty);
        }

        result
    }

    /// The parameter slot's type, and a default value checked against it
    /// (it must be a compile-time constant).
    // java: ConstantEvaluator.java:3182 evaluate(Context, ParameterNode)
    pub fn parameter(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let Parameter {
            r#ref,
            typeref,
            r#type,
            init,
            ..
        } = *cx.ast.get::<Parameter>(id);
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
                    let name = diagnostic_type_name(cx, typeref);
                    cx.error(pos, ErrorCode::UnknownType, &[&name]);
                    let ty = no_type_info(cx);
                    cx.sema.slots[slot].set_type(Some(ty));
                    ty
                }
            }
        } else {
            no_type_info(cx)
        };

        if let Some(init) = init {
            let mut v = self.eval(cx, init);

            if let Some(Value::Ref(r)) = v {
                v = reference::get_value(cx, r);
            }

            match v.and_then(Value::as_obj) {
                Some(ov) if object::has_value(cx.sema, ov) => {
                    let checked = check_default_value(cx, ty, ov);
                    if checked.is_none() {
                        let ov_ty = cx.sema.objects[ov]
                            .ty
                            .expect("asc: NPE: default value without a type");
                        let from = type_info_name(cx, ov_ty);
                        let to = type_info_name(cx, ty);
                        let pos = query::pos(cx.ast, init);
                        cx.error(pos, ErrorCode::IncompatibleDefaultValue, &[&from, &to]);
                    }
                    let slot = slot.expect("asc: NPE: parameter without a slot");
                    cx.sema.slots[slot].value = checked.map(Value::Obj);
                }
                _ => {
                    let pos = query::pos(cx.ast, init);
                    cx.error(pos, ErrorCode::NonConstantParamInitializer, &[]);
                }
            }
        }
        ti_prototype(cx, ty)
    }

    // java: ConstantEvaluator.java:3279 evaluate(Context, ParameterListNode)
    pub fn parameter_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let items = cx.ast.get::<ParameterList>(id).items.clone();
        for item in items {
            let val = self.eval(cx, item);
            // `obj` is unused; `val.getValue(cx)` would NPE on a null value.
            let v = val.expect("asc: NPE: parameter without a value");
            crate::value::dispatch::get_value(cx, v);
        }

        None
    }

    /// The imported program, the preprocessing of the definitions, the
    /// function expressions and classes, then the statements.
    // java: ConstantEvaluator.java:3341 evaluate(Context, ProgramNode)
    pub fn program(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        self.super_context.push(SUPER_ERROR);

        let (imports, statements, fexprs, clsdefs) = {
            let p = cx.ast.get::<Program>(id);
            (p.imports, p.statements, p.fexprs, p.clsdefs)
        };
        if let Some(&first) = cx.ast.node_lists[imports].first() {
            // This is ok because the FA will have consolidated all of the
            // various imports into one program node that lives in the first
            // ImportNode.
            let program = cx
                .ast
                .get::<Import>(first)
                .program
                .expect("asc: NPE: ImportNode.program is null");
            self.eval(cx, program);
        }

        // `currentDecimalContext` (decimal constant folding) is unsupported.

        // Preprocess all definitions to set their slot.type, types, and
        // decl_styles correctly. Only done here for plain asc usage (Flex
        // calls the preprocessing first).
        if !self.type_info_preprocessing_complete {
            // `node.cx.processUnresolvedNamespaces()`
            with_node_cx(cx, id, |cx| cx.process_unresolved_namespaces());
            let statements = statements.expect("asc: NPE: ProgramNode.statements is null");
            let items = cx
                .ast
                .get::<asc_syntax::ast::StatementList>(statements)
                .items
                .clone();
            self.preprocess_definition_type_info_list(cx, &items, false);
        }

        // Evaluate each function expression to do semantic checking.
        self.doing_method = false;
        self.doing_class = false;

        let fexprs =
            cx.ast.node_lists[fexprs.expect("asc: NPE: ProgramNode.fexprs is null")].clone();
        for n in fexprs {
            self.eval(cx, n);
        }

        let clsdefs =
            cx.ast.node_lists[clsdefs.expect("asc: NPE: ProgramNode.clsdefs is null")].clone();
        for n in clsdefs {
            self.eval(cx, n);
        }

        self.this_contexts.push(GLOBAL_THIS);

        // Now evaluate each package definition. (`StartProgram("")` and
        // `FinishProgram(cx, "", 0)` are no-ops: this pass has no emitter.)

        // Function expressions that occur in the current block will be
        // compiled as though they had occured at the end of the block. The
        // variable that references them is initialized at the beginning of
        // the block.
        if let Some(statements) = statements {
            self.eval(cx, statements);
        }
        self.doing_method = false;

        self.super_context.pop();
        self.this_contexts.pop();

        None
    }

    // java: ConstantEvaluator.java:3408 evaluate(Context, PackageDefinitionNode)
    pub fn package_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let p = cx.ast.get_mut::<PackageDefinition>(id);
        if !p.in_this_pkg {
            p.in_this_pkg = true;
        }

        None
    }

    /// The class: its static parts (static functions, nested classes,
    /// statements), its instance parts (interfaces, instance initializers,
    /// methods), then the interface checks. A class reached while
    /// `doing_method` (or nested while `doing_class`) only yields its
    /// class object.
    // java: ConstantEvaluator.java:3522 evaluate(Context, ClassDefinitionNode)
    pub fn class_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        // Switch to the original context.
        with_node_cx(cx, id, |cx| self.class_definition_in(cx, id))
    }

    // java: ConstantEvaluator.java:3524 evaluate(Context, ClassDefinitionNode) (body, in node.cx)
    fn class_definition_in(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let c = cx.ast.get::<ClassDefinition>(id);
        let cframe = c.cframe.map(Value::Obj);

        if self.doing_method {
            return cframe;
        }

        let (needs_init, init, r, version, attrs, name, baseclass) = (
            c.needs_init,
            c.init,
            c.r#ref,
            c.version,
            c.def.attrs,
            c.name,
            c.baseclass,
        );
        if needs_init {
            cx.ast.get_mut::<ClassDefinition>(id).needs_init = false;
            self.doing_method = true;
            self.eval(
                cx,
                init.expect("asc: NPE: ClassDefinitionNode.init is null"),
            );
            self.doing_method = false;
        }
        let class_slot = r.and_then(|r| reference::get_slot(cx, r, TokenKind::New as i32));

        if version > -1 {
            cx.push_version(version);
        }

        if let Some(attrs) = attrs {
            self.eval(cx, attrs);
        }
        self.eval(cx, name);
        if let Some(baseclass) = baseclass {
            self.eval(cx, baseclass);
        }

        if self.doing_class {
            // QUIRK: returns without popping the version pushed above.
            return cframe;
        }

        cx.push_static_class_scopes(id);
        self.this_contexts.push(ERROR_THIS);

        // Generate code for the static property definitions.
        self.doing_class = true;

        let (staticfexprs, clsdefs, statements, iframe, interfaces, instanceinits, fexprs) = {
            let c = cx.ast.get::<ClassDefinition>(id);
            (
                c.staticfexprs,
                c.clsdefs,
                c.statements,
                c.iframe
                    .expect("asc: NPE: ClassDefinitionNode.iframe is null"),
                c.interfaces,
                c.instanceinits,
                c.fexprs,
            )
        };
        let list = |cx: &Cx, l: Option<asc_syntax::ast::NodeListId>, what: &str| -> Vec<NodeId> {
            let l = l.unwrap_or_else(|| panic!("asc: NPE: ClassDefinitionNode.{what} is null"));
            cx.ast.node_lists[l].clone()
        };

        for staticfexpr in list(cx, staticfexprs, "staticfexprs") {
            self.eval(cx, staticfexpr);
        }

        self.doing_class = false;
        for clsdef in list(cx, clsdefs, "clsdefs") {
            self.eval(cx, clsdef);
        }
        self.doing_class = true;

        if let Some(statements) = statements {
            self.eval(cx, statements);
        }

        // This flag determines if the function is compiled now or later. The
        // outer code block is finished so we can do a another one.
        self.doing_method = false;

        cx.push_scope(iframe);

        self.this_contexts.pop();
        self.this_contexts.push(INSTANCE_THIS);

        // Determine which interfaces are implemented by the class.
        if let Some(interfaces) = interfaces {
            self.eval(cx, interfaces);
        }

        // Generate code for the instance initializers.
        let construct = cx.atoms.intern("$construct");
        for init in list(cx, instanceinits, "instanceinits") {
            self.doing_method = true;
            // FunctionCommonNode initial evaluation requires this flag,
            // normally set within StatementListNode evaluation. Static
            // functions (incl getter/setters) are evaluated here, however,
            // rather than from within a StatementListNode.
            if cx.ast.is::<FunctionDefinition>(init) {
                self.eval(cx, init);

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
                    // Copy the type info from the constructor slot into the
                    // global slot that is the reference to the class, so that
                    // type checking on constructor calls can happen correctly.
                    let ctor_slot = reference::get_slot(cx, fr, fkind as i32);
                    if let (Some(class_slot), Some(ctor_slot)) = (class_slot, ctor_slot) {
                        let types = cx.sema.slots[ctor_slot].types.clone();
                        let decls = cx.sema.slots[ctor_slot]
                            .get_decl_styles()
                            .map(<[u8]>::to_vec);
                        cx.sema.slots[class_slot].types = types;
                        cx.sema.slots[class_slot].set_decl_styles(decls);
                    }
                }
            } else {
                let init_only =
                    cx.sema.statics.es4_nullability && !query::is_definition(cx.ast, init);
                if init_only {
                    set_init_only(cx.sema, iframe, true);
                }

                self.eval(cx, init);

                if cx.sema.statics.es4_nullability && !query::is_definition(cx.ast, init) {
                    set_init_only(cx.sema, iframe, false);
                }
            }
        }
        // All done with the instance initializers, can now do the actual
        // methods in fexpr.
        self.doing_method = false;

        // Evaluate each function expression to do semantic checking.
        for fexpr in list(cx, fexprs, "fexprs") {
            self.eval(cx, fexpr);
        }

        self.doing_class = false;

        // Verify that the class correctly implements all interface methods.
        self.check_interface_methods(cx, id);

        self.this_contexts.pop();

        cx.pop_scope(); // iframe
        cx.pop_static_class_scopes(id);

        if version > -1 {
            cx.pop_version();
        }

        cx.ast.get_mut::<ClassDefinition>(id).needs_init = true;

        cframe
    }

    // java: ConstantEvaluator.java:3671 evaluate(Context, BinaryInterfaceDefinitionNode)
    pub fn binary_interface_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        self.binary_class_def(cx, id)
    }

    // java: ConstantEvaluator.java:3676 evaluate(Context, InterfaceDefinitionNode)
    pub fn interface_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        self.class_definition(cx, id)
    }

    // java: ConstantEvaluator.java:3850 evaluate(Context, ClassNameNode)
    pub fn class_name(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let ClassName { pkgname, ident, .. } = *cx.ast.get::<ClassName>(id);
        if let Some(pkgname) = pkgname {
            self.eval(cx, pkgname);
        }
        if let Some(ident) = ident {
            self.eval(cx, ident);
        }
        undefined(cx)
    }

    // java: ConstantEvaluator.java:3863 evaluate(Context, InheritanceNode)
    pub fn inheritance(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let Inheritance {
            baseclass,
            interfaces,
        } = *cx.ast.get::<Inheritance>(id);
        if let Some(baseclass) = baseclass {
            self.eval(cx, baseclass);
        }
        if let Some(interfaces) = interfaces {
            self.eval(cx, interfaces);
        }
        undefined(cx)
    }

    // java: ConstantEvaluator.java:3876 evaluate(Context, AttributeListNode)
    pub fn attribute_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let mut i = 0;
        while i < cx.ast.get::<AttributeList>(id).items.len() {
            let n = cx.ast.get::<AttributeList>(id).items[i];
            i += 1;
            self.eval(cx, n);
        }

        undefined(cx)
    }

    /// The first visit switches to the included file's context, the second
    /// (the directive is in the statement list twice, around the included
    /// statements) switches back.
    // java: ConstantEvaluator.java:3889 evaluate(Context, IncludeDirectiveNode)
    pub fn include_directive(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let IncludeDirective {
            cx: inc_cx,
            in_this_include,
            ..
        } = *cx.ast.get::<IncludeDirective>(id);
        if !in_this_include {
            cx.ast.get_mut::<IncludeDirective>(id).in_this_include = true;
            // `prev_cx = new Context(cx.statics); prev_cx.switchToContext(cx)`
            // then `cx.switchToContext(node.cx)`. DANGER (Java): it may not
            // be obvious that we are setting the context of the outer
            // statement list here.
            let saved = cx.enter_file(inc_cx);
            self.include_switches.push(saved);
        } else {
            cx.ast.get_mut::<IncludeDirective>(id).in_this_include = false;
            // restore prevailing context
            let saved = self
                .include_switches
                .pop()
                .expect("asc: NPE: IncludeDirectiveNode.prev_cx is null");
            cx.leave_file(saved);
        }

        None
    }

    /// Under static semantics, an imported definition (or package) must
    /// exist (`kError_DefinitionNotFound`).
    // java: ConstantEvaluator.java:3911 evaluate(Context, ImportDirectiveNode)
    pub fn import_directive(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        with_node_cx(cx, id, |cx| self.import_directive_in(cx, id))
    }

    // java: ConstantEvaluator.java:3913 evaluate(Context, ImportDirectiveNode) (body, in node.cx)
    fn import_directive_in(&self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if cx.use_static_semantics() {
            let name = cx
                .ast
                .get::<ImportDirective>(id)
                .name
                .expect("asc: NPE: ImportDirectiveNode.name is null");
            let ids = cx
                .ast
                .get::<PackageName>(name)
                .id
                .expect("asc: NPE: PackageNameNode.id is null");
            let PackageIdentifiers {
                pkg_part, def_part, ..
            } = *cx.ast.get::<PackageIdentifiers>(ids);

            match def_part.filter(|&d| d != Atom::EMPTY) {
                Some(definition_name) => {
                    let mut b = String::new();
                    if let Some(p) = pkg_part.filter(|&p| p != Atom::EMPTY) {
                        b.push_str(cx.atoms.str(p));
                        b.push(':');
                    }
                    b.push_str(cx.atoms.str(definition_name));
                    let import_name = cx.atoms.intern(&b);
                    if !cx.is_valid_import(import_name) {
                        let package_name =
                            pkg_part.expect("asc: NPE: PackageIdentifiersNode.pkg_part is null");
                        let ns = cx.get_namespace(package_name, crate::namespace::NsKind::Public);
                        let r =
                            reference::new(cx, None, definition_name, &[ns], TokenKind::Get as i32);
                        let slot = reference::get_slot(cx, r, TokenKind::Get as i32);
                        if slot.is_none() {
                            let pos = query::pos(cx.ast, name);
                            cx.error(pos, ErrorCode::DefinitionNotFound, &[&b]);
                        } else {
                            cx.add_valid_import(import_name);
                        }
                    }
                }
                None => {
                    // Does the namespace exist?
                    let package_name =
                        pkg_part.expect("asc: NPE: PackageIdentifiersNode.pkg_part is null");
                    let ns = cx.get_namespace(package_name, crate::namespace::NsKind::Public);
                    if !object::is_package(cx.sema, ns.obj()) {
                        let pos = query::pos(cx.ast, name);
                        let s = cx.atoms.str(package_name).to_owned();
                        cx.error(pos, ErrorCode::DefinitionNotFound, &[&s]);
                    }
                }
            }
        }

        undefined(cx)
    }

    // java: ConstantEvaluator.java:4040 evaluate(Context, RestParameterNode)
    pub fn rest_parameter(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        // `ParameterNode pnode = node; evaluate(cx, pnode)`. Error checking
        // is done in PreprocessDefinitionTypeInfo(RestParameterNode).
        self.parameter(cx, id)
    }

    // java: ConstantEvaluator.java:4049 evaluate(Context, ConfigNamespaceDefinitionNode)
    pub fn config_namespace_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConstantEvaluator.java:4053 evaluate(Context, NamespaceDefinitionNode)
    pub fn namespace_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let kill = defuse::get_kill_bits(cx.ast, cx.sema, id);
        let gen_bits = defuse::get_gen_bits(cx.ast, cx.sema, id);
        self.reset_rch_bits(cx, kill.as_ref(), gen_bits.as_ref());

        if let Some(r) = cx.ast.get::<NamespaceDefinition>(id).r#ref {
            self.calc_use_definitions(cx, r);
        }
        None
    }

    // java: ConstantEvaluator.java:4064 evaluate(Context, PragmaNode)
    pub fn pragma(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if let Some(list) = cx.ast.get::<Pragma>(id).list {
            self.eval(cx, list);
        }
        None
    }

    // java: ConstantEvaluator.java:4073 evaluate(Context, UsePrecisionNode)
    pub fn use_precision(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        // Nothing to do in this pass: FlowAnalyzer already set params in
        // BinaryExpression and UnaryExpression nodes.
        let _ = (cx, id);
        None
    }

    // java: ConstantEvaluator.java:4080 evaluate(Context, UseNumericNode)
    pub fn use_numeric(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        // Nothing to do in this pass: FlowAnalyzer already set params in
        // StatementList nodes.
        let _ = (cx, id);
        None
    }

    // java: ConstantEvaluator.java:4087 evaluate(Context, UseRoundingNode)
    pub fn use_rounding(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        // Nothing to do in this pass: FlowAnalyzer already set params in
        // BinaryExpression and UnaryExpression nodes.
        let _ = (cx, id);
        None
    }

    // java: ConstantEvaluator.java:4094 evaluate(Context, PragmaExpressionNode)
    pub fn pragma_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let pos = query::pos(cx.ast, id);
        cx.internal_error(pos, "PragmaExpressionNode not yet implemented");
        None
    }

    // java: ConstantEvaluator.java:4100 evaluate(Context, TypedIdentifierNode)
    pub fn typed_identifier(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let pos = query::pos(cx.ast, id);
        cx.internal_error(pos, "TypedIdentifierNode not yet implemented");
        None
    }

    // java: ConstantEvaluator.java:4106 evaluate(Context, UntypedVariableBindingNode)
    pub fn untyped_variable_binding(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let pos = query::pos(cx.ast, id);
        cx.internal_error(pos, "UntypedVariableBindingNode not yet implemented");
        None
    }

    // java: ConstantEvaluator.java:4112 evaluate(Context, UseDirectiveNode)
    pub fn use_directive(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConstantEvaluator.java:4126 evaluate(Context, PackageNameNode)
    pub fn package_name(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let pos = query::pos(cx.ast, id);
        cx.internal_error(pos, "PackageNameNode not yet implemented");
        None
    }

    // java: ConstantEvaluator.java:4132 evaluate(Context, PackageIdentifiersNode)
    pub fn package_identifiers(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let pos = query::pos(cx.ast, id);
        cx.internal_error(pos, "PackageIdentifiersNode not yet implemented");
        None
    }

    // java: ConstantEvaluator.java:4138 evaluate(Context, MetaDataNode)
    pub fn meta_data(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConstantEvaluator.java:4143 evaluate(Context, DocCommentNode)
    pub fn doc_comment(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConstantEvaluator.java:4148 evaluate(Context, ImportNode)
    pub fn import(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    /// The imported program's statements, in its frame.
    // java: ConstantEvaluator.java:4153 evaluate(Context, BinaryProgramNode)
    pub fn binary_program(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let (frame, statements) = {
            let p = cx.ast.get::<Program>(id);
            (p.frame, p.statements)
        };
        cx.push_scope(frame.expect("asc: NPE: BinaryProgramNode.frame is null"));
        self.eval(
            cx,
            statements.expect("asc: NPE: BinaryProgramNode.statements is null"),
        );
        cx.pop_scope();

        None
    }

    // java: ConstantEvaluator.java:4162 evaluate(Context, BinaryClassDefNode)
    pub fn binary_class_def(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        // Nothing to do: all type info was set up by AbcParser.
        let _ = (cx, id);
        None
    }
}
