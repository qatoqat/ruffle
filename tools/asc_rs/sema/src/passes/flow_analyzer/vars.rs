// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of FlowAnalyzer.java (vars)
//!
//! Owner: WP F3. The `evaluate` arms for `VariableDefinitionNode`, `VariableBindingNode`, `TypedIdentifierNode`, `UntypedVariableBindingNode`.
//! `computeNamespaces` is in `namespaces.rs`, `getFullNameForInheritedSlot` in `inherit.rs`.
//!
//! ORDERING: mirrors FlowAnalyzer.java:3180 `evaluate(Context,
//! VariableBindingNode)`; do not reorder. `Builder.Variable` then
//! `ExplicitVar` allocate the var index and the slot id of each variable.

use asc_syntax::ast::query;
use asc_syntax::ast::{
    AttributeList, Identifier, MultinamesId, PackageDefinition, QualifiedIdentifier,
    TypedIdentifier, VariableBinding, VariableDefinition,
};
use asc_syntax::token::TokenKind;

use crate::Cx;
use crate::builder::{self, BuilderTag};
use crate::diag::ErrorCode;
use crate::idx::{Atom, NodeId, ObjId};
use crate::names::Multinames;
use crate::namespace::{NsId, NsKind};
use crate::object;
use crate::passes::this_ctx::INIT_THIS;
use crate::reference::RefFlags;
use crate::slot::SlotFlags;
use crate::value::{ObjFlags, Value};

use super::{FlowAnalyzer, INTERNAL, PRIVATE, PROTECTED, PUBLIC};

const GET_TOKEN: i32 = TokenKind::Get as i32;
const SET_TOKEN: i32 = TokenKind::Set as i32;
const VAR_TOKEN: i32 = TokenKind::Var as i32;

/// `pkgdef.imported_names`: Java allocates it with the node, the Rust
/// model on first use.
// java: n/a — PackageDefinitionNode.imported_names field initialiser (allocated lazily)
pub(super) fn pkgdef_imported_names(cx: &mut Cx, pkgdef: NodeId) -> MultinamesId {
    if let Some(m) = cx.ast.get::<PackageDefinition>(pkgdef).imported_names {
        return m;
    }
    let m = cx.sema.multinames.push(Multinames::new());
    cx.ast.get_mut::<PackageDefinition>(pkgdef).imported_names = Some(m);
    m
}

/// `node.variable.identifier` becomes qualified by `aln`: an existing
/// `QualifiedIdentifierNode` gets the new qualifier, a plain identifier is
/// replaced by a new qualified one.
// java: n/a — the qualifier rewrite made twice by evaluate(Context, VariableBindingNode)
fn qualify_variable_identifier(cx: &mut Cx, variable: NodeId, aln: NodeId) {
    let ident = cx.ast.get::<TypedIdentifier>(variable).identifier;
    if let Some(q) = cx.ast.try_get_mut::<QualifiedIdentifier>(ident) {
        q.qualifier = Some(aln);
    } else {
        let name = cx.ast.get::<Identifier>(ident).name;
        let pos = query::pos(cx.ast, ident) as i32;
        let q = cx.nf(|nf| nf.qualified_identifier(Some(aln), name, pos));
        cx.ast.get_mut::<TypedIdentifier>(variable).identifier = q;
    }
}

impl FlowAnalyzer {
    /// Checks the attributes (no `dynamic`, `final`, `override`; `static`
    /// only in a class; no variables in interfaces) and evaluates the
    /// bindings, with the package's namespaces for a package-level
    /// definition.
    // java: FlowAnalyzer.java:2995 evaluate(Context, VariableDefinitionNode)
    pub fn variable_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        // `node.cx` is always null in asc (see VariableDefinition).
        let VariableDefinition { def, list, .. } = *cx.ast.get::<VariableDefinition>(id);
        let pos = query::pos(cx.ast, id);

        let mut val = None;

        // Set up access namespaces
        let pkg_scope = def.pkgdef.filter(|_| cx.get_scopes().len() == 1);
        if let Some(pkgdef) = pkg_scope {
            self.push_package_namespaces(cx, pkgdef);
        }

        let mut is_static = false;
        let mut is_final = false;
        let mut is_dynamic = false;
        let mut is_override = false;

        if let Some(attrs) = def.attrs {
            let al = cx.ast.get::<AttributeList>(attrs);
            is_static = al.has_static;
            is_final = al.has_final;
            is_dynamic = al.has_dynamic;
            is_override = al.has_override;
        }

        let class_builder = Self::class_builder_on_scope_chain(cx);
        if class_builder.is_some_and(|b| {
            cx.sema.builders[b]
                .as_class()
                .is_some_and(|c| c.is_interface)
        }) {
            cx.error(pos, ErrorCode::VarInInterface, &[]);
        }

        if is_dynamic {
            cx.error(pos, ErrorCode::InvalidDynamic, &[]);
        }

        if is_final {
            cx.error(pos, ErrorCode::InvalidFinalUsage, &[]);
        }

        if is_override {
            cx.error(pos, ErrorCode::InvalidOverrideUsage, &[]);
        }

        if is_static {
            if class_builder.is_some() {
                val = self.eval(cx, list);
            } else {
                let attrs = def.attrs.expect("asc: is_static implies attrs");
                let apos = query::pos(cx.ast, attrs);
                cx.error(apos, ErrorCode::InvalidStatic, &[]);
            }
        } else {
            val = self.eval(cx, list);
        }

        if def.pkgdef.is_some() && cx.get_scopes().len() == 1 {
            self.public_namespaces.pop();
            self.default_namespaces.pop();
            self.usednamespaces_sets.pop();
            self.used_def_namespaces_sets.pop();
            self.importednames_sets.pop();
        }
        val
    }

    /// Pushes a package's public/internal namespaces and its used-namespace
    /// and imported-name sets (popped by the caller).
    // java: n/a — the push_back block of evaluate(Context, VariableDefinitionNode) for a package-level definition
    fn push_package_namespaces(&mut self, cx: &mut Cx, pkgdef: NodeId) {
        let pkg = cx.ast.get::<PackageDefinition>(pkgdef);
        let public_ns = pkg
            .public_namespace
            .expect("asc: NPE: package without publicNamespace");
        let internal_ns = pkg
            .internal_namespace
            .expect("asc: NPE: package without internalNamespace");
        let used_namespaces = pkg.used_namespaces;
        let used_def_namespaces = pkg.used_def_namespaces;
        self.public_namespaces.push(NsId(public_ns));
        self.default_namespaces.push(NsId(internal_ns));

        self.usednamespaces_sets.push(used_namespaces);
        self.used_def_namespaces_sets.push(used_def_namespaces);
        let imported_names = pkgdef_imported_names(cx, pkgdef);
        self.importednames_sets.push(imported_names);
    }

    /// Qualifies the variable name, evaluates the initializer and the type
    /// annotation, and defines the variable (`Builder.Variable` +
    /// `ExplicitVar`) unless the name already exists, in which case the
    /// redefinition is checked.
    // java: FlowAnalyzer.java:3180 evaluate(Context, VariableBindingNode)
    pub fn variable_binding(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let VariableBinding {
            variable,
            initializer,
            attrs,
            kind,
            in_package,
            ..
        } = *cx.ast.get::<VariableBinding>(id);
        let pos = query::pos(cx.ast, id);

        let mut is_intrinsic = false;
        let is_const = kind == TokenKind::Const;

        let mut namespaces: Vec<NsId> = Vec::new();
        let mut namespace_ids: Vec<Atom> = Vec::new();

        if let Some(a) = attrs {
            // already been evaluated by VariableDefinitionNode
            let al = cx.ast.get::<AttributeList>(a);
            let (has_virtual, has_final, has_native, has_intrinsic) = (
                al.has_virtual,
                al.has_final,
                al.has_native,
                al.has_intrinsic,
            );
            if has_virtual && has_final {
                cx.error(pos, ErrorCode::VarIsFinalAndVirtual, &[]);
            }
            if has_native {
                cx.error(pos, ErrorCode::NativeVars, &[]);
            }
            if has_virtual {
                cx.error(pos, ErrorCode::VirtualVars, &[]);
            }

            is_intrinsic = has_intrinsic;
        }

        let var_type = cx.ast.get::<TypedIdentifier>(variable).r#type;
        if attrs.is_none() && var_type.is_none() {
            let ns = *self
                .default_namespaces
                .last()
                .expect("asc: NPE: default_namespaces is empty");
            namespaces.push(ns);
            namespace_ids.push(cx.sema.ns_name(ns));
            let is_public = ns == cx.public_namespace();
            let access = cx.atoms.intern(if is_public { PUBLIC } else { INTERNAL });
            let var_pos = query::pos(cx.ast, variable) as i32;
            let aln = cx.nf(|nf| {
                let ident = nf.identifier_interned(access, false, var_pos);
                nf.attribute_list(ident, None, -1)
            });
            let al = cx.ast.get_mut::<AttributeList>(aln);
            if is_public {
                al.has_public = true;
            } else {
                al.has_internal = true;
            }
            al.namespaces.push(ns.obj());
            qualify_variable_identifier(cx, variable, aln);
            let ident = cx.ast.get::<TypedIdentifier>(variable).identifier;
            let val = self.eval(cx, ident);
            cx.ast.get_mut::<VariableBinding>(id).r#ref = val.and_then(Value::as_ref);
        } else {
            self.compute_namespaces(cx, attrs, &mut namespaces, &mut namespace_ids);
            let ident = cx.ast.get::<TypedIdentifier>(variable).identifier;
            let val = self.eval(cx, ident);
            cx.ast.get_mut::<VariableBinding>(id).r#ref = val.and_then(Value::as_ref);

            if !in_package
                && cx.get_scopes().len() == 1
                && let Some(a) = attrs
            {
                let public = cx.atoms.intern(PUBLIC);
                if query::has_attribute(cx.ast, a, public) {
                    let apos = query::pos(cx.ast, a);
                    cx.error(apos, ErrorCode::InvalidPublic, &[]);
                }
            }
        }

        let ident = cx.ast.get::<TypedIdentifier>(variable).identifier;
        let mut val = self.eval(cx, ident);
        cx.ast.get_mut::<VariableBinding>(id).r#ref = val.and_then(Value::as_ref);

        if let Some(initializer) = initializer {
            if self.init_only_scope(cx) {
                // Initializers for instance variables should not have access to this.
                let scope = cx.scope();
                cx.sema.objects[scope]
                    .flags
                    .insert(ObjFlags::INIT_ONLY_VIEW);
                self.this_contexts.push(INIT_THIS);
            }

            self.eval(cx, initializer);

            if self.init_only_scope(cx) {
                let scope = cx.scope();
                cx.sema.objects[scope]
                    .flags
                    .remove(ObjFlags::INIT_ONLY_VIEW);
                self.this_contexts.pop();
            }
        }

        let mut obj = Self::get_variable_definition_scope(cx)
            .expect("asc: NPE: no variable definition scope");

        let bui = cx.sema.objects[obj]
            .builder
            .expect("asc: NPE: variable definition scope without a builder");
        let bui_tag = cx.sema.builder_tag(bui);

        if bui_tag == BuilderTag::Instance
            && Some(self.ref_name(cx, id)) == self.fun_name_stack.last().copied()
        {
            cx.error(pos, ErrorCode::ConstructorsMustBeInstanceMethods, &[]);
        }

        let mut open_definition_namespaces: Vec<NsId> =
            if attrs.is_some_and(|a| cx.ast.get::<AttributeList>(a).user_namespace.is_some()) {
                // Java aliases `namespaces`; `hasNames` restores what it swaps.
                namespaces.clone()
            } else {
                let set = *self
                    .used_def_namespaces_sets
                    .last()
                    .expect("asc: NPE: used_def_namespaces_sets is empty");
                cx.ast.ns_lists[set].iter().map(|&o| NsId(o)).collect()
            };

        if let Some(var_type) = var_type {
            self.add_all_unresolved(cx, self.rt_unresolved_sets.last().copied());
            self.unresolved.clear();

            // The typeref is the reference value of the type expression
            // (member expressions return the prototype, so use the result).
            val = self.eval(cx, var_type);

            obj = Self::get_variable_definition_scope(cx)
                .expect("asc: NPE: no variable definition scope");
            let is_activation = cx.sema.objects[obj]
                .builder
                .expect("asc: NPE: variable definition scope without a builder");
            if cx.sema.builders[is_activation].is_activation() {
                self.add_all_unresolved(cx, self.body_unresolved_sets.last().copied());
            } else {
                self.add_all_unresolved(cx, self.ce_unresolved_sets.last().copied());
            }
            self.unresolved.clear();

            let typeref = val.and_then(Value::as_ref);
            cx.ast.get_mut::<VariableBinding>(id).typeref = typeref;
            match typeref {
                Some(t) => cx.sema.refs[t].flags.insert(RefFlags::TYPE_ANNOTATION),
                None => {
                    // If the type didn't resolve to a reference value then it's clearly going to be unknown
                    let tpos = query::pos(cx.ast, var_type);
                    cx.error(tpos, ErrorCode::UnknownType, &[""]);
                }
            }
        }

        let name = self.ref_name(cx, id);
        let mut kind = GET_TOKEN;
        let mut matching_namespaces = object::has_names(
            cx,
            obj,
            GET_TOKEN,
            name,
            &mut open_definition_namespaces,
            true,
        );
        if matching_namespaces.is_none() {
            matching_namespaces = object::has_names(
                cx,
                obj,
                SET_TOKEN,
                name,
                &mut open_definition_namespaces,
                true,
            );
            kind = SET_TOKEN;
        }
        let needs_init = cx.ast[id].block.is_some() || initializer.is_none();
        match matching_namespaces {
            None => {
                // Allocate space for the variable and create the property
                // slots (a name and a pair of accessors).

                // ISSUE: the actual slot type is computed at constanteval time.
                let ty = cx.no_type();

                if cx.sema.builders[bui].c.is_intrinsic || is_intrinsic {
                    builder::explicit_var(
                        cx,
                        bui,
                        obj,
                        name,
                        &namespaces,
                        Some(ty),
                        None,
                        None,
                        None,
                    );
                } else {
                    let var_id = builder::variable(cx, bui, obj);
                    let slot_id = builder::explicit_var(
                        cx,
                        bui,
                        obj,
                        name,
                        &namespaces,
                        Some(ty),
                        None,
                        None,
                        var_id,
                    );
                    let slot = object::get_slot(cx, obj, slot_id)
                        .expect("asc: NPE: ExplicitVar slot id has no slot");
                    let typeref = cx.ast.get::<VariableBinding>(id).typeref;
                    let slot = &mut cx.sema.slots[slot];
                    slot.flags.set(SlotFlags::CONST, is_const);
                    slot.set_type_ref(typeref);

                    // node.block is null for definitions at the top level of
                    // the method. Otherwise init the local at the beginning
                    // of the method so that the types at the backwards
                    // branch match at verify time.
                    if needs_init {
                        slot.flags.insert(SlotFlags::NEEDS_INIT);
                    }
                }
            }
            Some(matching_namespaces) => {
                self.redefine_variable(
                    cx,
                    id,
                    RedefineCtx {
                        obj,
                        bui_tag,
                        is_activation: cx.sema.builders[bui].is_activation(),
                        kind,
                        name,
                        val,
                        needs_init,
                    },
                    &matching_namespaces,
                );
            }
        }

        let name = self.ref_name(cx, id);
        let region = *self
            .region_name_stack
            .last()
            .expect("asc: NPE: region_name_stack is empty");
        let debug_name = cx.debug_name(
            cx.atoms.str(region),
            cx.atoms.str(name),
            Some(&namespace_ids),
            VAR_TOKEN,
        );
        let debug_name = cx.atoms.intern(&debug_name);
        cx.ast.get_mut::<VariableBinding>(id).debug_name = Some(debug_name);
        None
    }

    /// `cx.statics.es4_nullability && cx.scope().builder instanceof
    /// InstanceBuilder` (es4 nullability is always off in asc).
    // java: n/a — the condition tested before and after the initializer in evaluate(Context, VariableBindingNode)
    fn init_only_scope(&self, cx: &Cx) -> bool {
        cx.sema.statics.es4_nullability
            && cx.sema.objects[cx.scope()]
                .builder
                .is_some_and(|b| cx.sema.builder_tag(b) == BuilderTag::Instance)
    }

    /// `node.ref.name` (an NPE when the binding has no reference).
    // java: n/a — `node.ref.name` of evaluate(Context, VariableBindingNode)
    fn ref_name(&self, cx: &Cx, id: NodeId) -> Atom {
        let r = cx
            .ast
            .get::<VariableBinding>(id)
            .r#ref
            .expect("asc: NPE: VariableBindingNode.ref is null");
        cx.sema.refs[r].name
    }

    /// The `matchingNamespaces != null` branch of the binding: the name is
    /// already defined in one of the open namespaces.
    // java: n/a — the else branch of `if( matchingNamespaces == null )` in evaluate(Context, VariableBindingNode)
    fn redefine_variable(
        &mut self,
        cx: &mut Cx,
        id: NodeId,
        rc: RedefineCtx,
        matching_namespaces: &[NsId],
    ) {
        let VariableBinding {
            variable,
            attrs,
            in_package,
            ..
        } = *cx.ast.get::<VariableBinding>(id);
        let RedefineCtx {
            obj,
            bui_tag,
            is_activation,
            kind,
            name,
            val,
            needs_init,
        } = rc;

        let mut nsstr = String::new();
        for &ns in matching_namespaces {
            if !nsstr.is_empty() {
                nsstr.push(' ');
            }

            let ns_name = cx.sema.ns_name(ns);
            if ns_name == Atom::EMPTY {
                nsstr.push_str(PUBLIC);
            } else {
                match cx.sema.ns_kind(ns) {
                    NsKind::Private => nsstr.push_str(PRIVATE),
                    NsKind::Internal => nsstr.push_str(INTERNAL),
                    NsKind::Protected => nsstr.push_str(PROTECTED),
                    _ => nsstr.push_str(cx.atoms.str(ns_name)),
                }
            }
        }

        let back = *matching_namespaces
            .last()
            .expect("asc: matching namespaces are never empty");
        let slot_index = object::get_slot_index(cx, obj, kind, name, Some(back));
        let orig = object::get_slot(cx, obj, slot_index).expect("asc: NPE: getSlot is null");

        let is_global_definition = bui_tag == BuilderTag::Global && !in_package;
        let is_local_definition = is_activation;
        let is_global_or_local_definition = is_global_definition || is_local_definition;

        let var_type = cx.ast.get::<TypedIdentifier>(variable).r#type;
        let ident_pos = |cx: &Cx| {
            let ident = cx.ast.get::<TypedIdentifier>(variable).identifier;
            query::pos(cx.ast, ident)
        };
        if is_global_or_local_definition && attrs.is_none() && var_type.is_none() {
            let orig_ti = cx.sema.slots[orig]
                .ty
                .expect("asc: NPE: slot without a type");
            let orig_type = cx.sema.type_infos[orig_ti].get_type_value();
            if orig_type == cx.type_type() || cx.sema.slots[orig].flags.contains(SlotFlags::CONST) {
                // attempting to declare a var with the same name as a class, don't allow that
                let p = ident_pos(cx);
                let n = cx.atoms.str(name).to_owned();
                cx.error(p, ErrorCode::ConflictingNameInNamespace, &[&n, "internal"]);
            } else {
                // ed.3 decl, so let it go. The qualified identifier made for
                // the init statement must refer to the matching namespace.
                let back_name = cx.sema.ns_name(back);
                let var_pos = query::pos(cx.ast, variable) as i32;
                let aln = cx.nf(|nf| {
                    let ident = nf.identifier(back_name, var_pos);
                    nf.attribute_list(ident, None, -1)
                });
                let al = cx.ast.get_mut::<AttributeList>(aln);
                al.items.clear();
                al.namespaces
                    .extend(matching_namespaces.iter().map(|ns| ns.obj()));
                qualify_variable_identifier(cx, variable, aln);
                let ident = cx.ast.get::<TypedIdentifier>(variable).identifier;
                // force this to be regenerated since the namespace has probably changed
                cx.ast.get_mut::<Identifier>(ident).r#ref = None;
                let val2 = self.eval(cx, ident);
                // QUIRK: Java tests `val` (the last value of the outer
                // `val`), not `val2`, then casts `val2`.
                let r = match val {
                    Some(Value::Ref(_)) => match val2 {
                        None => None,
                        Some(Value::Ref(r)) => Some(r),
                        Some(Value::Obj(_)) => {
                            panic!(
                                "asc: ClassCastException: ObjectValue cannot be cast to ReferenceValue"
                            )
                        }
                    },
                    _ => None,
                };
                cx.ast.get_mut::<VariableBinding>(id).r#ref = r;
            }
        } else if cx.sema.slots[orig].declared_by != Some(obj) {
            let declared_by = cx.sema.slots[orig]
                .declared_by
                .expect("asc: NPE: slot without declaredBy");
            let fullname = self.get_full_name_for_inherited_slot(cx, declared_by, name);
            let p = ident_pos(cx);
            cx.error(
                p,
                ErrorCode::ConflictingInheritedNameInNamespace,
                &[&fullname, &nsstr],
            );
        } else {
            let orig_slot = &cx.sema.slots[orig];
            let orig_const = orig_slot.flags.contains(SlotFlags::CONST);
            let orig_typeref = orig_slot.get_type_ref();
            let typeref = cx.ast.get::<VariableBinding>(id).typeref;
            let compatible = is_global_or_local_definition
                && !orig_const
                && match (orig_typeref, typeref) {
                    (Some(a), Some(b)) => cx.sema.refs[a].name == cx.sema.refs[b].name,
                    _ => true,
                };
            if !compatible {
                let p = ident_pos(cx);
                let n = cx.atoms.str(name).to_owned();
                cx.error(p, ErrorCode::ConflictingNameInNamespace, &[&n, "internal"]);
            }
            // otherwise: compatible definitions so allow
        }
        // node.block is null for definitions at the top level of the method
        if needs_init {
            cx.sema.slots[orig].flags.insert(SlotFlags::NEEDS_INIT);
        }
    }

    // java: FlowAnalyzer.java:6154 evaluate(Context, TypedIdentifierNode)
    pub fn typed_identifier(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let pos = query::pos(cx.ast, id);
        cx.internal_error(pos, "TypedIdentifierNode not yet implemented");
        None
    }

    // java: FlowAnalyzer.java:6160 evaluate(Context, UntypedVariableBindingNode)
    pub fn untyped_variable_binding(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let pos = query::pos(cx.ast, id);
        cx.internal_error(pos, "UntypedVariableBindingNode not yet implemented");
        None
    }
}

/// The state of [`FlowAnalyzer::variable_binding`] that its redefinition
/// branch reads.
struct RedefineCtx {
    obj: ObjId,
    bui_tag: BuilderTag,
    is_activation: bool,
    kind: i32,
    name: Atom,
    val: Option<Value>,
    needs_init: bool,
}
