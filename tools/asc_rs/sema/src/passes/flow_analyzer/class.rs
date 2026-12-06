// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of FlowAnalyzer.java (class)
//!
//! Owner: WP F5. The `evaluate` arms for `ClassDefinitionNode`, `BinaryClassDefNode`, `BinaryInterfaceDefinitionNode`, `InterfaceDefinitionNode`, `ClassNameNode`, `InheritanceNode`.
//!
//! A class definition is visited several times, driven by its `state` and
//! by the FlowAnalyzer flags: first (INIT) it defines the class and
//! instance objects and the class's slot in the enclosing scope; while
//! `resolveInheritance` (INHERIT) it resolves the base class and copies its
//! slots; then (MAIN) it analyses the class body. In between, the hoisted
//! statement list evaluates `node.init` (`needs_init`).

use asc_syntax::ast::{
    AttributeList, ClassDefinition, ClassName, ClassState, ExpressionStatement, FunctionDefinition,
    Identifier, Inheritance, List, NodeTag, StatementList, query,
};
use asc_syntax::token::TokenKind;
use indexmap::IndexSet;

use crate::Cx;
use crate::builder::{self, BuilderTag};
use crate::diag::ErrorCode;
use crate::idx::{Atom, NodeId, ObjId, RefId};
use crate::namespace::{NsId, NsKind};
use crate::object;
use crate::passes::this_ctx;
use crate::reference;
use crate::runtime::{TYPE_OBJECT, TYPE_VOID};
use crate::slot::{SlotFlags, call_seq};
use crate::types::{self, TypeId};
use crate::value::Value;

use super::namespaces::{Sets, error_atom, flush_unresolved, node_imported_names, toplevel_pkgdef};
use super::program::switch_to_node_cx;
use super::{FlowAnalyzer, PUBLIC};

const GET: i32 = TokenKind::Get as i32;
const EMPTY: i32 = TokenKind::Empty as i32;

/// `val instanceof TypeValue ? (TypeValue) val : null` for a reference's value.
// java: n/a — `ref.getValue(cx)` followed by `instanceof TypeValue`
fn ref_type_value(cx: &mut Cx, r: RefId) -> Option<TypeId> {
    reference::get_value(cx, r)
        .and_then(Value::as_obj)
        .and_then(|o| cx.sema.try_type(o))
}

/// `type.builder.is_final`.
// java: n/a — field read `type.builder.is_final`
fn builder_is_final(cx: &Cx, t: TypeId) -> bool {
    cx.sema.objects[t.obj()]
        .builder
        .is_some_and(|b| cx.sema.builders[b].c.is_final)
}

/// `type.builder instanceof ClassBuilder && ((ClassBuilder)type.builder).is_interface`.
// java: n/a — `instanceof ClassBuilder && is_interface`
fn builder_is_interface(cx: &Cx, t: TypeId) -> bool {
    cx.sema.objects[t.obj()]
        .builder
        .and_then(|b| cx.sema.builders[b].as_class())
        .is_some_and(|c| c.is_interface)
}

/// `node.cframe` as a type.
// java: n/a — field read `node.cframe`
fn cframe_of(cx: &Cx, id: NodeId) -> TypeId {
    cx.sema.as_type(
        cx.ast
            .get::<ClassDefinition>(id)
            .cframe
            .expect("asc: NPE: ClassDefinitionNode.cframe"),
    )
}

/// `node.iframe`.
// java: n/a — field read `node.iframe`
fn iframe_of(cx: &Cx, id: NodeId) -> ObjId {
    cx.ast
        .get::<ClassDefinition>(id)
        .iframe
        .expect("asc: NPE: ClassDefinitionNode.iframe")
}

/// The items of a node list handle (`None` is an empty Java list).
// java: n/a — iteration over a possibly-null `ObjectList`
fn list_len(cx: &Cx, list: Option<asc_syntax::ast::NodeListId>) -> usize {
    list.map_or(0, |l| cx.ast.node_lists[l].len())
}

/// `ns.name` of the last namespace, or `"error"` (the class debug name).
// java: n/a — `node.namespaces.size() != 0 ? node.namespaces.back().name : "error"`
fn last_namespace_id(cx: &mut Cx, id: NodeId) -> Atom {
    let nss = cx.ast.get::<ClassDefinition>(id).namespaces;
    match cx.ast.ns_lists[nss].last() {
        Some(&ns) => cx.sema.objects[ns].name,
        None => cx.atoms.intern("error"),
    }
}

impl FlowAnalyzer {
    // java: FlowAnalyzer.java:4261 evaluate(Context, ClassDefinitionNode)
    pub fn class_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        // switch contexts so that the original one is used
        let saved = switch_to_node_cx(cx, id);
        let r = self.class_definition_in_cx(cx, id);
        cx.file = saved;
        r.map(Value::Ref)
    }

    /// The body of [`FlowAnalyzer::class_definition`], in the node's context.
    // java: FlowAnalyzer.java:4261 evaluate(Context, ClassDefinitionNode) (after `Context cx = node.cx`)
    fn class_definition_in_cx(&mut self, cx: &mut Cx, id: NodeId) -> Option<RefId> {
        let pkgdef = cx.ast.get::<ClassDefinition>(id).def.pkgdef;
        if let Some(p) = toplevel_pkgdef(cx, pkgdef) {
            self.push_pkgdef_namespaces(cx, p, true);
        }

        // First, initialize the node

        let cd = cx.ast.get::<ClassDefinition>(id);
        if cd.cframe.is_none() {
            self.class_init(cx, id);
        } else if self.es.doing_class || self.es.doing_method {
            // Wait
        } else if self.resolve_inheritance {
            self.class_resolve_inheritance(cx, id);
        } else if cd.needs_init {
            let init = cd.init.expect("asc: NPE: ClassDefinitionNode.init");
            cx.ast.get_mut::<ClassDefinition>(id).needs_init = false;
            self.eval(cx, init);
            cx.ast.get_mut::<ClassDefinition>(id).needs_init = true;
        } else {
            self.class_body(cx, id);
        }

        if toplevel_pkgdef(cx, pkgdef).is_some() {
            self.pop_pkgdef_namespaces(true);
        }

        cx.ast.get_mut::<ClassDefinition>(id).needs_init = true;

        cx.ast.get::<ClassDefinition>(id).r#ref
    }

    /// The first visit: the class's namespaces, class and instance objects,
    /// its slot in the enclosing scope and its initializer statement; then
    /// the nested class definitions get the same.
    // java: FlowAnalyzer.java:4297 evaluate(Context, ClassDefinitionNode) (node.cframe == null)
    fn class_init(&mut self, cx: &mut Cx, id: NodeId) {
        // If this is a toplevel definition (pkgdef!=null), then set up access namespaces

        let used_namespaces = cx.ast.get::<ClassDefinition>(id).used_namespaces;
        let top_used = *self
            .usednamespaces_sets
            .last()
            .expect("asc: NPE: no used namespaces");
        let copy = cx.ast.ns_lists[top_used].clone(); // makes a copy
        cx.ast.ns_lists[used_namespaces].extend(copy);

        let imported = node_imported_names(cx, id);
        let top_imported = *self
            .importednames_sets
            .last()
            .expect("asc: NPE: no imported names");
        let copy = cx.sema.multinames[top_imported].clone(); // makes a copy
        cx.sema.multinames[imported].put_all(&copy);
        let public = cx.public_namespace(); // public_namespaces.back();
        let default = *self
            .default_namespaces
            .last()
            .expect("asc: NPE: no default namespace");
        let cd = cx.ast.get_mut::<ClassDefinition>(id);
        cd.public_namespace = Some(public.obj());
        cd.default_namespace = Some(default.obj());

        // clsdefs_sets is a stack of sets of class definitions. Each set
        // contains the classes at a particular scope level.

        if self.clsdefs_sets.len() == 1 {
            // otherwise, we've already captured the clsdefs for nested classes
            let top = *self.clsdefs_sets.last().expect("asc: len is 1");

            // Look for the current node in the set for the current scope.
            // If it is not in the set, then add it.
            if !cx.ast.node_lists[top].contains(&id) {
                if self.package_name != Atom::EMPTY {
                    cx.ast.get_mut::<ClassDefinition>(id).package_name = self.package_name;
                }
                cx.ast.node_lists[top].push(id);
            }
            // else: this actually does happen, but the code from this point
            // on is only executed once.
        }

        let node_pos = query::pos(cx.ast, id);
        let attrs = cx.ast.get::<ClassDefinition>(id).def.attrs;
        let mut is_intrinsic = false;

        if let Some(attrs) = attrs {
            let a = cx.ast.get::<AttributeList>(attrs);
            is_intrinsic = a.has_intrinsic;
            if a.has_native {
                cx.error(node_pos, ErrorCode::InvalidNative, &[]);
            }
            // Note: node.attrs.hasOverride will have already been checked by
            // the hoisted_defs test in StatementListNode
        }

        if cx.get_scopes().len() > 1 {
            if query::is_interface(cx.ast, id) {
                cx.error(node_pos, ErrorCode::InvalidInterfaceNesting, &[]);
            } else {
                cx.error(node_pos, ErrorCode::InvalidClassNesting, &[]);
            }
        }

        // Only do the following once

        if cx.ast.get::<ClassDefinition>(id).r#ref.is_none() {
            self.class_define(cx, id, is_intrinsic);
        }

        let cd = cx.ast.get::<ClassDefinition>(id);
        let (private, protected, static_protected, public, default) = (
            cd.private_namespace.expect("asc: NPE: private_namespace"),
            cd.protected_namespace
                .expect("asc: NPE: protected_namespace"),
            cd.static_protected_namespace
                .expect("asc: NPE: static_protected_namespace"),
            cd.public_namespace.expect("asc: set above"),
            cd.default_namespace.expect("asc: set above"),
        );
        let used_def_namespaces = cd.used_def_namespaces;
        cx.ast.ns_lists[used_namespaces].extend([private, protected, static_protected]);
        cx.ast.ns_lists[used_def_namespaces].extend([
            private,
            public,
            default,
            protected,
            static_protected,
        ]);

        cx.ast.get_mut::<ClassDefinition>(id).state = ClassState::Inherit;

        let file = cx.file;
        cx.ast.nf.set_context(file);
        let name = cx.ast.get::<ClassDefinition>(id).name;
        let name_name = cx.ast.get::<Identifier>(name).name;
        let name_pos = query::pos(cx.ast, name) as i32;
        let init = cx.nf(|nf| {
            let qualified_identifier = nf.qualified_identifier(attrs, name_name, name_pos);
            let assign = nf.assignment_expression(qualified_identifier, TokenKind::Const, id, -1);
            nf.expression_statement(assign, -1)
        });
        cx.ast.get_mut::<ExpressionStatement>(init).is_var_stmt = true;
        cx.ast.get_mut::<ClassDefinition>(id).init = Some(init);

        let dummy = cx.ast.new_node_list(); // make dummy
        self.clsdefs_sets.push(dummy);
        cx.push_static_class_scopes(id);
        let namespace_ids = [last_namespace_id(cx, id)];

        let r = cx
            .ast
            .get::<ClassDefinition>(id)
            .r#ref
            .expect("asc: NPE: ClassDefinitionNode.ref");
        let ref_name = cx.sema.refs[r].name;
        let region = *self
            .region_name_stack
            .last()
            .expect("asc: NPE: empty region_name_stack");
        let debug_name = cx.debug_name(
            cx.atoms.str(region),
            cx.atoms.str(ref_name),
            Some(&namespace_ids),
            EMPTY,
        );
        let debug_name = cx.atoms.intern(&debug_name);
        self.region_name_stack.push(debug_name);

        let cd = cx.ast.get::<ClassDefinition>(id);
        self.usednamespaces_sets.push(cd.used_namespaces);
        self.used_def_namespaces_sets.push(cd.used_def_namespaces);

        let clsdefs = cd.clsdefs;
        let mut i = 0;
        while i < list_len(cx, clsdefs) {
            let n = cx.ast.node_lists[clsdefs.expect("asc: non-empty")][i];
            // Haven't done the outer class' statement list yet, so the attrs
            // haven't been done yet
            if let Some(attrs) = cx.ast.get::<ClassDefinition>(n).def.attrs {
                self.eval(cx, attrs);
            }
            self.eval(cx, n);
            i += 1;
        }
        cx.pop_static_class_scopes(id);
        self.region_name_stack.pop();
        self.usednamespaces_sets.pop();
        self.used_def_namespaces_sets.pop();
        self.clsdefs_sets.pop();
    }

    /// `if (node.ref == null)` in the first visit: the class's reference,
    /// namespaces, class and instance objects and its slot.
    // java: FlowAnalyzer.java:4365 evaluate(Context, ClassDefinitionNode) (node.ref == null)
    fn class_define(&mut self, cx: &mut Cx, id: NodeId, is_intrinsic: bool) {
        let ownerobj = cx.scope();
        let ownerbui = cx.sema.objects[ownerobj]
            .builder
            .expect("asc: NPE: scope without a builder");

        let region = *self
            .region_name_stack
            .last()
            .expect("asc: NPE: empty region_name_stack");
        let mut region_name = cx.atoms.str(region).to_owned();
        if !region_name.is_empty() {
            region_name.push('/');
        }

        let cd = cx.ast.get::<ClassDefinition>(id);
        let (attrs, namespaces_list, name, pkgdef, is_default_nullable) = (
            cd.def.attrs,
            cd.namespaces,
            cd.name,
            cd.def.pkgdef,
            cd.is_default_nullable,
        );

        let mut namespaces: Vec<NsId> = Vec::new();
        let mut namespace_ids: Vec<Atom> = Vec::new();
        self.compute_namespaces(cx, attrs, &mut namespaces, &mut namespace_ids);
        cx.ast.ns_lists[namespaces_list].extend(namespaces.iter().map(|ns| ns.obj()));
        if pkgdef.is_none()
            && cx.get_scopes().len() == 1
            && let Some(attrs) = attrs
        {
            let public = cx.atoms.intern(PUBLIC);
            if query::has_attribute(cx.ast, attrs, public) {
                let pos = query::pos(cx.ast, attrs);
                cx.error(pos, ErrorCode::InvalidPublic, &[]);
            }
        }

        let val = self.eval(cx, name);
        let r = val.and_then(Value::as_ref);
        cx.ast.get_mut::<ClassDefinition>(id).r#ref = r;
        let r = r.expect("asc: NPE: ClassDefinitionNode.ref");
        let ref_name = cx.sema.refs[r].name;

        let last_ns = *cx
            .sema
            .ns_sets
            .get(cx.sema.refs[r].namespaces)
            .last()
            .expect("asc: NoSuchElementException: reference without namespaces");
        let fullname = cx.compute_qualified_name(&region_name, ref_name, last_ns.obj(), EMPTY);
        let fullname_str = fullname.to_java_string(cx.sema, cx.atoms);
        let private = cx.get_namespace(fullname_str, NsKind::Private);
        let protected = cx.get_namespace(fullname_str, NsKind::Protected);
        let static_protected = cx.get_namespace(fullname_str, NsKind::StaticProtected);
        let cd = cx.ast.get_mut::<ClassDefinition>(id);
        cd.private_namespace = Some(private.obj());
        cd.protected_namespace = Some(protected.obj());
        cd.static_protected_namespace = Some(static_protected.obj());

        let (cframe, iframe) = if cx.is_builtin(fullname_str) {
            let cframe = cx
                .builtin(fullname_str)
                .expect("asc: isBuiltin implies builtin");
            let iframe = cx
                .sema
                .type_data(cframe)
                .prototype
                .expect("asc: NPE: builtin class without a prototype");
            (cframe, iframe)
        } else {
            let cbui = cx.sema.new_builder(builder::class::new(
                fullname.clone(),
                Some(protected),
                Some(static_protected),
            ));
            // ISSUE (Java): what should the type tag be?
            let cframe = types::define_type_value(cx, cbui, fullname.clone(), TYPE_OBJECT);
            if !is_default_nullable {
                cx.sema.type_data_mut(cframe).is_nullable = false;
            }
            let tt = cx.type_type();
            let tt_ti = types::get_default_type_info(cx.sema, tt);
            cx.sema.objects[cframe.obj()].ty = Some(tt_ti);
            let iframe = match cx.sema.type_data(cframe).prototype {
                Some(proto) => {
                    let ibui = cx.sema.new_builder(builder::instance::new(fullname));
                    object::clear_instance(cx, proto, ibui, Some(cframe), Atom::EMPTY, true);
                    proto
                }
                None => {
                    let ibui = cx.sema.new_builder(builder::instance::new(fullname));
                    let iframe = object::new_built(cx, ibui, Some(cframe));
                    // ISSUE (Java): this is not really the prototype, but works for now
                    cx.sema.type_data_mut(cframe).prototype = Some(iframe);
                    cx.ast.get_mut::<ClassDefinition>(id).owns_cframe = true; // so it deletes it
                    iframe
                }
            };
            (cframe, iframe)
        };
        let cd = cx.ast.get_mut::<ClassDefinition>(id);
        cd.cframe = Some(cframe.obj());
        cd.iframe = Some(iframe);

        if cx.ast.tag(id) == NodeTag::InterfaceDefinition {
            // class object and namespace all in one
            cx.ast.get_mut::<ClassDefinition>(id).default_namespace = Some(cframe.obj());
        }

        if let Some(attrs) = attrs {
            let a = cx.ast.get::<AttributeList>(attrs);
            let (dynamic, final_) = (a.has_dynamic, a.has_final);
            let cb = cx.sema.objects[cframe.obj()]
                .builder
                .expect("asc: NPE: class without a builder");
            let ib = cx.sema.objects[iframe]
                .builder
                .expect("asc: NPE: instance without a builder");
            for b in [cb, ib] {
                let c = &mut cx.sema.builders[b].c;
                c.is_dynamic = dynamic;
                c.is_final = final_;
                c.is_intrinsic = is_intrinsic;
            }
        }

        let has_user_namespace =
            attrs.is_some_and(|a| cx.ast.get::<AttributeList>(a).user_namespace.is_some());
        let mut open_definition_namespaces: Vec<NsId> = if has_user_namespace {
            cx.ast.ns_lists[namespaces_list]
                .iter()
                .map(|&o| NsId(o))
                .collect()
        } else {
            let top = *self
                .used_def_namespaces_sets
                .last()
                .expect("asc: NPE: no used definition namespaces");
            cx.ast.ns_lists[top].iter().map(|&o| NsId(o)).collect()
        };
        let has_namespaces = object::has_names(
            cx,
            ownerobj,
            GET,
            ref_name,
            &mut open_definition_namespaces,
            true,
        );
        if has_namespaces.is_none() {
            // If this class is intrinsic, then don't implement it

            let mut var_id = None;
            let intrinsic_attr =
                attrs.is_some_and(|a| cx.ast.get::<AttributeList>(a).has_intrinsic);
            if !intrinsic_attr {
                var_id = builder::variable(cx, ownerbui, ownerobj);
            }

            let node_namespaces: Vec<NsId> = cx.ast.ns_lists[namespaces_list]
                .iter()
                .map(|&o| NsId(o))
                .collect();
            let tt = cx.type_type();
            let slot_id = builder::explicit_var(
                cx,
                ownerbui,
                ownerobj,
                ref_name,
                &node_namespaces,
                Some(tt),
                None,
                None,
                var_id,
            );
            let slot = object::get_slot(cx, ownerobj, slot_id).expect("asc: NPE: class slot");
            cx.sema.slots[slot].value = Some(Value::Obj(cframe.obj()));
            cx.sema.slots[slot].flags.insert(SlotFlags::CONST); // class defs are const.

            // Implicit method to represent call & construct
            builder::implicit_call(
                cx,
                ownerbui,
                ownerobj,
                slot_id,
                Some(cframe),
                call_seq::CALL_METHOD,
                None,
                None,
            );
            builder::implicit_construct(
                cx,
                ownerbui,
                ownerobj,
                slot_id,
                Some(cframe),
                call_seq::CALL_METHOD,
                None,
                None,
            );
        } else {
            let pos = query::pos(cx.ast, name);
            if query::is_interface(cx.ast, id) {
                error_atom(cx, pos, ErrorCode::DuplicateInterfaceDefinition, ref_name);
            } else {
                error_atom(cx, pos, ErrorCode::DuplicateClassDefinition, ref_name);
                self.found_circular_or_duplicate_class_definition = true;
            }
        }
    }

    /// `resolveInheritance`: resolve the base class (`Object` by default)
    /// and the interfaces, and copy the base class's slots.
    // java: FlowAnalyzer.java:4529 evaluate(Context, ClassDefinitionNode) (resolveInheritance)
    fn class_resolve_inheritance(&mut self, cx: &mut Cx, id: NodeId) {
        let cframe = cframe_of(cx, id);
        let object_type = cx.object_type();
        if cx.ast.get::<ClassDefinition>(id).baseclass.is_none() && cframe != object_type {
            let file = cx.file;
            cx.ast.nf.set_context(file);
            let baseclass = cx.nf(|nf| {
                let object = nf.atoms.intern("Object");
                let ident = nf.identifier(object, -1);
                let get = nf.get_expression_from_ident(ident, -1);
                nf.member_expression(None, get, -1)
            });
            cx.ast.get_mut::<ClassDefinition>(id).baseclass = Some(baseclass);
        }

        let cd = cx.ast.get::<ClassDefinition>(id);
        if cd.baseref.is_none()
            && let Some(baseclass) = cd.baseclass
        {
            flush_unresolved(self, cx, Sets::Rt);

            let val2 = self.eval(cx, baseclass);

            flush_unresolved(self, cx, Sets::Fa);

            let baseref = val2.and_then(Value::as_ref);
            cx.ast.get_mut::<ClassDefinition>(id).baseref = baseref;
            if baseref.is_none() {
                // uh oh, didn't resolve to anything, but we have a baseclass expression
                let pos = query::pos(cx.ast, baseclass);
                cx.error(pos, ErrorCode::InvalidBaseTypeExpression, &[]);
            }
        }

        if let Some(baseref) = cx.ast.get::<ClassDefinition>(id).baseref
            && let Some(ty) = ref_type_value(cx, baseref)
            && !builder_is_final(cx, ty)
            && !builder_is_interface(cx, ty)
        {
            // (a missing, final or interface base class stays silent: it is
            // reported in the main pass)
            let iframe = iframe_of(cx, id);
            self.inherit_class_slots(cx, cframe, iframe, ty);
        }

        if let Some(interfaces) = cx.ast.get::<ClassDefinition>(id).interfaces {
            flush_unresolved(self, cx, Sets::Rt);

            self.eval(cx, interfaces);

            flush_unresolved(self, cx, Sets::Fa);
        }

        cx.ast.get_mut::<ClassDefinition>(id).state = ClassState::Main;
        let clsdefs = cx.ast.get::<ClassDefinition>(id).clsdefs;
        let mut i = 0;
        while i < list_len(cx, clsdefs) {
            let n = cx.ast.node_lists[clsdefs.expect("asc: non-empty")][i];
            self.eval(cx, n);
            i += 1;
        }
    }

    /// The main visit: check the base class and interfaces, then analyse
    /// the class body (static part, instance initializers, a default
    /// constructor if there is none, static function expressions, function
    /// expressions) and the nested classes.
    // java: FlowAnalyzer.java:4635 evaluate(Context, ClassDefinitionNode) (else: compile the class)
    fn class_body(&mut self, cx: &mut Cx, id: NodeId) {
        // Start compiling the class. Statics get put in cframe, everything
        // else gets put in iframe.

        self.this_contexts.push(this_ctx::ERROR_THIS);
        self.strict_context.push(true);

        let cd = cx.ast.get::<ClassDefinition>(id);
        let (used_namespaces, used_def_namespaces) = (cd.used_namespaces, cd.used_def_namespaces);
        self.usednamespaces_sets.push(used_namespaces);
        self.used_def_namespaces_sets.push(used_def_namespaces);
        let imported = node_imported_names(cx, id);
        self.importednames_sets.push(imported);

        let cframe = cframe_of(cx, id);
        let iframe = iframe_of(cx, id);

        // Put super instance properties in the instance prototype before
        // compiling the current class body.

        let cd = cx.ast.get::<ClassDefinition>(id);
        if let Some(baseref) = cd.baseref {
            let baseclass_pos = query::pos(
                cx.ast,
                cd.baseclass
                    .expect("asc: NPE: ClassDefinitionNode.baseclass"),
            );
            match ref_type_value(cx, baseref) {
                None => {
                    let name = cx.sema.refs[baseref].name;
                    error_atom(cx, baseclass_pos, ErrorCode::UnknownBaseClass, name);
                }
                Some(t) if builder_is_final(cx, t) => {
                    cx.error(baseclass_pos, ErrorCode::BaseClassIsFinal, &[]);
                }
                Some(t) if builder_is_interface(cx, t) => {
                    cx.error(baseclass_pos, ErrorCode::CannotExtendInterface, &[]);
                }
                Some(ty) => {
                    self.inherit_class_slots(cx, cframe, iframe, ty);

                    // No matter what, if the base slot was from an import, we
                    // can't early bind.
                    let kind = cx.sema.refs[baseref].get_kind();
                    let base_slot = reference::get_slot(cx, baseref, kind)
                        .expect("asc: NPE: base class reference without a slot");
                    let no_type = cx.no_type();
                    // Ok if it's object, doesn't have any methods...
                    if cx.sema.slots[base_slot].flags.contains(SlotFlags::IMPORTED) && ty != no_type
                    {
                        let ib = cx.sema.objects[iframe]
                            .builder
                            .expect("asc: NPE: instance without a builder");
                        cx.sema.builders[ib]
                            .as_instance_mut()
                            .expect(
                                "asc: ClassCastException: iframe builder is not an InstanceBuilder",
                            )
                            .can_early_bind = false;
                    }

                    // inherit protected namespaces
                    let mut ty = Some(ty);
                    while let Some(t) = ty
                        && t != cframe
                        && cx.sema.type_data(t).resolved
                    {
                        let class_builder = cx.sema.objects[t.obj()]
                            .builder
                            .and_then(|b| cx.sema.builders[b].as_class())
                            .expect(
                                "asc: ClassCastException: base type builder is not a ClassBuilder",
                            );
                        if let Some(sp) = class_builder.static_protected_namespace {
                            cx.ast.ns_lists[used_namespaces].push(sp.obj());
                            cx.ast.ns_lists[used_def_namespaces].push(sp.obj());
                        }

                        ty = cx.sema.type_data(t).baseclass;
                    }
                }
            }
        }

        if let Some(interfaces) = cx.ast.get::<ClassDefinition>(id).interfaces {
            self.class_check_interfaces(cx, id, interfaces, cframe, iframe);
        }

        let last_interface_methods = self.interface_methods.take();

        self.scan_interface_methods(cx, id);
        self.process_interface_public_methods(cx, iframe);

        let r = cx
            .ast
            .get::<ClassDefinition>(id)
            .r#ref
            .expect("asc: NPE: ClassDefinitionNode.ref");
        let ref_name = cx.sema.refs[r].name;
        self.start_class(ref_name);

        let namespace_ids = [last_namespace_id(cx, id)];
        let region = *self
            .region_name_stack
            .last()
            .expect("asc: NPE: empty region_name_stack");
        let debug_name = cx.debug_name(
            cx.atoms.str(region),
            cx.atoms.str(ref_name),
            Some(&namespace_ids),
            EMPTY,
        );
        let debug_name = cx.atoms.intern(&debug_name);
        self.region_name_stack.push(debug_name);

        let cd = cx.ast.get::<ClassDefinition>(id);
        let ns =
            |o: Option<ObjId>, what: &str| NsId(o.unwrap_or_else(|| panic!("asc: NPE: {what}")));
        self.private_namespaces
            .push(ns(cd.private_namespace, "private_namespace"));
        self.default_namespaces
            .push(ns(cd.default_namespace, "default_namespace"));
        self.public_namespaces
            .push(ns(cd.public_namespace, "public_namespace"));
        self.protected_namespaces
            .push(ns(cd.protected_namespace, "protected_namespace"));
        self.static_protected_namespaces.push(ns(
            cd.static_protected_namespace,
            "static_protected_namespace",
        ));

        cx.push_static_class_scopes(id);

        self.this_contexts.pop();
        self.this_contexts.push(this_ctx::CINIT_THIS);

        // Function expressions that occur in the current block will be
        // compiled as though they had occured at the end of the block. The
        // variable that references them is initialized at the beginning of
        // the block.

        let fexprs = cx.ast.new_node_list();
        self.fexprs_sets.push(fexprs);
        let staticfexprs = cx.ast.new_node_list();
        self.staticfexprs_sets.push(staticfexprs);
        let instanceinits = cx.ast.new_node_list();
        self.instanceinits_sets.push(instanceinits);

        // Copy the set of nested functions into the node for use by later
        // phases.

        let cd = cx.ast.get_mut::<ClassDefinition>(id);
        cd.fexprs = Some(fexprs);
        cd.instanceinits = Some(instanceinits); // Holds the static initializers for this class
        cd.staticfexprs = Some(staticfexprs); // Holds the static initializers for this class

        // During flow analysis we use the class name
        self.fun_name_stack.push(ref_name);
        self.max_params_stack.push(0);
        let (var_count, temp_count) = (cd.var_count, cd.temp_count);
        self.max_locals_stack.push(var_count);
        self.max_temps_stack.push(temp_count);

        self.start_method(cx, ref_name, 0, var_count, 0, false, 0);

        if let Some(statements) = cx.ast.get::<ClassDefinition>(id).statements {
            // Evaluate the statements. When we are done, the static names are
            // in the class object builder. The static initializers are in the
            // inner staticdefs_sets sets. The instance names are in the
            // instance object builder, and the instance initializers are in
            // the instanceinits.

            self.eval(cx, statements);
            let cframe_var_count = cx.sema.objects[cframe.obj()].var_count;
            let cd = cx.ast.get_mut::<ClassDefinition>(id);
            cd.temp_count = self.fg.get_temp_count();
            cd.var_count = cframe_var_count;
        } else {
            let (name, params, locals) = (
                *self.fun_name_stack.last().expect("asc: pushed above"),
                *self.max_params_stack.last().expect("asc: pushed above"),
                *self.max_locals_stack.last().expect("asc: pushed above"),
            );
            self.start_method(cx, name, params, locals, 0, false, 0);
        }

        // Remember the temp count
        cx.ast.get_mut::<ClassDefinition>(id).temp_count = self.fg.get_temp_count();

        self.fg.return_(cx, TYPE_VOID);
        let fun_name = *self.fun_name_stack.last().expect("asc: pushed above");
        let depth = cx.get_scopes().len() as i32;
        self.finish_method(
            cx,
            fun_name,
            None,
            &[],
            None,
            0,
            depth,
            Atom::EMPTY,
            false,
            false,
            &[],
        );

        cx.push_scope(iframe);

        self.this_contexts.pop();
        self.this_contexts.push(this_ctx::INSTANCE_THIS);

        // Evaluate the instance initializers (This must be done before we
        // add the default constructor if needed, because this is where
        // has_ctor gets set)
        let mut i = 0;
        while i < cx.ast.node_lists[instanceinits].len() {
            let n = cx.ast.node_lists[instanceinits][i];
            let init_only = cx.sema.statics.es4_nullability && !query::is_definition(cx.ast, n);
            if init_only {
                cx.sema.objects[iframe].flags |= crate::value::ObjFlags::INIT_ONLY_VIEW;
            }

            self.eval(cx, n);

            if init_only {
                cx.sema.objects[iframe].flags -= crate::value::ObjFlags::INIT_ONLY_VIEW;
            }
            i += 1;
        }

        let bui = cx.sema.objects[iframe]
            .builder
            .expect("asc: NPE: instance without a builder");
        let b = &cx.sema.builders[bui];
        let has_ctor = b
            .as_instance()
            .expect("asc: NPE: iframe builder is not an InstanceBuilder")
            .has_ctor;
        if !b.c.is_intrinsic && !has_ctor {
            self.class_default_constructor(cx, id, ref_name);
        }

        // Now turn the static names into definitions

        // Generate code for the static property definitions

        self.this_contexts.push(this_ctx::ERROR_THIS);
        cx.pop_scope(); // temporarily
        let mut i = 0;
        while i < cx.ast.node_lists[staticfexprs].len() {
            let n = cx.ast.node_lists[staticfexprs][i];
            self.eval(cx, n);
            i += 1;
        }
        cx.push_scope(iframe);
        self.this_contexts.pop();

        self.fun_name_stack.pop();
        self.max_params_stack.pop();
        self.max_locals_stack.pop();
        self.max_temps_stack.pop();

        // Now evaluate each function expression
        let mut i = 0;
        while i < cx.ast.node_lists[fexprs].len() {
            let n = cx.ast.node_lists[fexprs][i];
            self.eval(cx, n);
            i += 1;
        }

        // Remove the top set of nested functions from the stack of sets

        self.fexprs_sets.pop();

        self.private_namespaces.pop();
        self.default_namespaces.pop();
        self.public_namespaces.pop();
        self.protected_namespaces.pop();
        self.static_protected_namespaces.pop();
        self.usednamespaces_sets.pop();
        self.used_def_namespaces_sets.pop();
        self.importednames_sets.pop();

        let cbui = cx.sema.objects[cframe.obj()]
            .builder
            .expect("asc: NPE: class without a builder");
        let classname = cx.sema.builders[cbui]
            .c
            .classname
            .clone()
            .expect("asc: NPE: ClassBuilder.classname");
        let is_nullable = cx.sema.type_data(cframe).is_nullable;
        self.finish_class(&classname, None, false, false, false, is_nullable);

        self.this_contexts.pop();

        // pop the iframe now so we process class defs in static scope
        cx.pop_scope(); // iframe

        // Now evaluate each class definition

        // node.clsdefs have the baseclass.cframe resolved, i.e. we've got
        // fully-qualified class names. Sort the class names based on
        // "extends" and "implements"...
        let clsdefs = cx.ast.get::<ClassDefinition>(id).clsdefs;
        let node_file = cx.ast[id].file;
        let saved = std::mem::replace(&mut cx.file, node_file);
        let sorted = self.sort_class_definitions(cx, clsdefs);
        cx.file = saved;
        cx.ast.get_mut::<ClassDefinition>(id).clsdefs = sorted;

        if !self.found_circular_or_duplicate_class_definition {
            let mut i = 0;
            while i < list_len(cx, sorted) {
                let clsdef = cx.ast.node_lists[sorted.expect("asc: non-empty")][i];
                self.eval(cx, clsdef);
                i += 1;
            }
        }

        // Remove the top set of nested classes from the stack of sets

        self.instanceinits_sets.pop();
        self.staticfexprs_sets.pop();

        cx.pop_static_class_scopes(id);

        let debug_name = *self
            .region_name_stack
            .last()
            .expect("asc: NPE: empty region_name_stack");
        cx.ast.get_mut::<ClassDefinition>(id).debug_name = Some(debug_name);
        // store debug name on the slot as well. asDoc needs fully qualified
        // debug_names for all type references.
        if let Some(s) = reference::get_slot(cx, r, GET) {
            let slot = &mut cx.sema.slots[s];
            slot.aux_mut().debug_name = Some(debug_name);
            slot.flags.insert(SlotFlags::CONST); // class slots are const
        }

        self.region_name_stack.pop();
        self.strict_context.pop();

        self.interface_methods = last_interface_methods;
    }

    /// The interface checks of the main visit: each must resolve to an
    /// interface type, at most once; an interface also inherits its
    /// super-interfaces' slots.
    // java: FlowAnalyzer.java:4696 evaluate(Context, ClassDefinitionNode) (node.interfaces.values)
    fn class_check_interfaces(
        &self,
        cx: &mut Cx,
        id: NodeId,
        interfaces: NodeId,
        cframe: TypeId,
        iframe: ObjId,
    ) {
        let ibui = cx.sema.objects[iframe]
            .builder
            .expect("asc: NPE: instance without a builder");
        let class_ref = cx.ast.get::<ClassDefinition>(id).r#ref;

        // NONDET-IN-JAVA: identity-hashed `HashSet<TypeValue>`, only tested
        // for membership.
        let mut seen_interfs: IndexSet<TypeId> = IndexSet::new();
        let mut i = 0;
        while i < cx.ast.get::<List>(interfaces).values.len() {
            let v = cx.ast.get::<List>(interfaces).values[i];
            let item_pos =
                || cx.ast.get::<List>(interfaces).items[i].map(|n| query::pos(cx.ast, n));
            let item_pos = item_pos().expect("asc: NPE: null interface item");
            match v {
                Some(Value::Ref(r)) => {
                    let ref_name = cx.sema.refs[r].name;
                    match ref_type_value(cx, r) {
                        None => error_atom(cx, item_pos, ErrorCode::UnknownInterface, ref_name),
                        Some(t) => {
                            let tb = cx.sema.objects[t.obj()].builder;
                            if tb.is_some_and(|b| cx.sema.builder_tag(b) == BuilderTag::Class) {
                                if !builder_is_interface(cx, t) {
                                    error_atom(
                                        cx,
                                        item_pos,
                                        ErrorCode::CannotExtendClass,
                                        ref_name,
                                    );
                                } else {
                                    if seen_interfs.contains(&t) {
                                        let class_name = cx.sema.refs
                                            [class_ref.expect("asc: NPE: ClassDefinitionNode.ref")]
                                        .name;
                                        let a = cx.atoms.str(class_name).to_owned();
                                        let b = cx.atoms.str(ref_name).to_owned();
                                        cx.error(
                                            item_pos,
                                            ErrorCode::DuplicateImplements,
                                            &[&a, &b],
                                        );
                                    } else {
                                        seen_interfs.insert(t);
                                    }
                                    cx.sema.builders[ibui]
                                        .as_instance_mut()
                                        .expect("asc: ClassCastException: iframe builder is not an InstanceBuilder")
                                        .interface_refs
                                        .push(r);

                                    if cx.ast.tag(id) == NodeTag::InterfaceDefinition {
                                        // If this is an interface, inherit the super-interface slots.
                                        self.inherit_class_slots(cx, cframe, iframe, t);
                                    }
                                }
                            } else {
                                error_atom(cx, item_pos, ErrorCode::UnknownInterface, ref_name);
                            }
                        }
                    }
                }
                _ => {
                    // uh oh, didn't resolve to anything, but we have a baseclass expression
                    cx.error(item_pos, ErrorCode::InvalidInterfaceTypeExpression, &[]);
                }
            }
            i += 1;
        }
    }

    /// No constructor in the class body: add `public function Name() {}`
    /// to the class (evaluated like a user-written one).
    // java: FlowAnalyzer.java:4868 evaluate(Context, ClassDefinitionNode) (!bui.is_intrinsic && !bui.has_ctor)
    fn class_default_constructor(&mut self, cx: &mut Cx, id: NodeId, ref_name: Atom) {
        let file = cx.file;
        cx.ast.nf.set_context(file);
        let input_mark = cx.fs().input.as_ref().map(|i| i.position_of_mark());

        let (fname, fexpr, attrs) = cx.nf(|nf| {
            let ident = nf.identifier(ref_name, 0);
            let fname = nf.function_name(TokenKind::Empty, Some(ident), -1);

            nf.ast.nf.has_rest = false;
            nf.ast.nf.has_arguments = false;

            let fname_ident = nf
                .ast
                .get::<asc_syntax::ast::FunctionName>(fname)
                .identifier;
            let sig = nf.function_signature(None, None, 0);
            let fexpr = nf.function_common(file, fname_ident, Some(sig), None, 0, input_mark);
            let public = nf.atoms.intern(PUBLIC);
            let public = nf.identifier_interned(public, false, 0);
            let attrs = nf.attribute_list(public, None, -1);
            (fname, fexpr, attrs)
        });
        self.eval(cx, attrs);
        let fdef = cx.nf(|nf| nf.function_definition(file, Some(attrs), fname, fexpr, -1));
        let pkgdef = cx.ast.get::<ClassDefinition>(id).def.pkgdef;
        cx.ast.get_mut::<FunctionDefinition>(fdef).def.pkgdef = pkgdef;
        self.eval(cx, fdef);
        let init = Self::initializer_statement(cx, fdef);
        self.eval(cx, init);
        match cx.ast.get::<ClassDefinition>(id).statements {
            None => {
                let file = cx.file;
                cx.ast.nf.set_context(file);
                let list = cx.nf(|nf| nf.statement_list(None, Some(init), -1));
                cx.ast.get_mut::<ClassDefinition>(id).statements = Some(list);
            }
            Some(statements) => {
                cx.ast
                    .get_mut::<StatementList>(statements)
                    .items
                    .insert(0, Some(init));
            }
        }
    }

    // java: FlowAnalyzer.java:5008 evaluate(Context, BinaryClassDefNode)
    pub fn binary_class_def(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let cd = cx.ast.get::<ClassDefinition>(id);
        let baseref = cd.baseref;
        if self.resolve_inheritance {
            if let Some(baseref) = baseref {
                match reference::get_value(cx, baseref) {
                    None => {
                        let set = *self
                            .fa_unresolved_sets
                            .last()
                            .expect("asc: NPE: no fa_unresolved set");
                        cx.ast.ref_sets[set].insert(baseref);
                    }
                    Some(val) => {
                        let ty = val.as_obj().and_then(|o| cx.sema.try_type(o));
                        // (a missing, final or interface base class stays
                        // silent: it is reported in the else part)
                        if let Some(ty) = ty
                            && !builder_is_final(cx, ty)
                            && !builder_is_interface(cx, ty)
                        {
                            let (cframe, iframe) = (cframe_of(cx, id), iframe_of(cx, id));
                            self.inherit_class_slots(cx, cframe, iframe, ty);
                        }
                    }
                }
            }
        } else {
            let outer_file = cx.file;
            let node_file = cx.ast[id].file;
            cx.file = node_file;
            let cframe = cframe_of(cx, id);
            if let Some(baseref) = baseref {
                let base_type = reference::get_value(cx, baseref).map(|v| {
                    cx.sema.as_type(
                        v.as_obj()
                            .expect("asc: ClassCastException: base class is not a TypeValue"),
                    )
                });
                if let Some(base_type) = base_type {
                    // Copy the methods/vars/properties from the base class
                    // into the derived class
                    let proto = cx
                        .sema
                        .type_data(cframe)
                        .prototype
                        .expect("asc: NPE: class without a prototype");
                    self.inherit_class_slots(cx, cframe, proto, base_type);
                }
            }
            if let Some(interfaces) = cx.ast.get::<ClassDefinition>(id).interfaces {
                let iframe = iframe_of(cx, id);
                let ibui = cx.sema.objects[iframe]
                    .builder
                    .expect("asc: NPE: instance without a builder");
                let size = cx.ast.get::<List>(interfaces).items.len();
                for i in 0..size {
                    let v = cx
                        .ast
                        .get::<List>(interfaces)
                        .values
                        .get(i)
                        .copied()
                        .flatten();
                    let Some(Value::Ref(r)) = v else { continue };
                    if cx.sema.refs[r].slot.is_none() {
                        // if the slot is null, it's probably because we can't
                        // find the library with the parent class (e.g.,
                        // playerglobal.swc) ... it's a fatal error, because
                        // we'd just throw a NullPointerException in the
                        // scanInterfaceMethods call below. (srj)
                        let multiname = reference::to_multi_name(cx.sema, cx.atoms, r);
                        cx.file = outer_file;
                        let pos = query::pos(cx.ast, id);
                        cx.error(pos, ErrorCode::UnknownType, &[&multiname]);
                        cx.file = node_file;
                        continue;
                    }
                    cx.sema.builders[ibui]
                        .as_instance_mut()
                        .expect("asc: ClassCastException: iframe builder is not an InstanceBuilder")
                        .interface_refs
                        .push(r);
                    let t = ref_type_value(cx, r);
                    if let Some(t) = t
                        && object::is_interface(cx.sema, t.obj())
                        && cx.ast.tag(id) == NodeTag::BinaryInterfaceDefinition
                    {
                        // If this is an interface, inherit the super-interface slots.
                        self.inherit_class_slots(cx, cframe, iframe, t);
                    }
                }
            }
            let r = cx
                .ast
                .get::<ClassDefinition>(id)
                .r#ref
                .expect("asc: NPE: BinaryClassDefNode.ref");
            if let Some(s) = reference::get_slot(cx, r, GET) {
                let debug_name = cx.ast.get::<ClassDefinition>(id).debug_name;
                let slot = &mut cx.sema.slots[s];
                slot.aux_mut().debug_name = debug_name;
                slot.flags.insert(SlotFlags::CONST); // class slots are const
            }

            let last_interface_methods = self.interface_methods.take();

            self.scan_interface_methods(cx, id);
            let iframe = iframe_of(cx, id);
            self.process_interface_public_methods(cx, iframe);

            self.interface_methods = last_interface_methods;

            let tt = cx.type_type();
            let tt_ti = types::get_default_type_info(cx.sema, tt);
            cx.sema.objects[cframe.obj()].ty = Some(tt_ti);
            cx.file = outer_file;
        }
        None
    }

    // java: FlowAnalyzer.java:5110 evaluate(Context, BinaryInterfaceDefinitionNode)
    pub fn binary_interface_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        self.binary_class_def(cx, id)
    }

    // java: FlowAnalyzer.java:5247 evaluate(Context, InterfaceDefinitionNode)
    pub fn interface_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let val = self.class_definition(cx, id);
        let r = val.and_then(Value::as_ref);
        let slot = r.and_then(|r| reference::get_slot(cx, r, GET));
        let Some(slot) = slot else {
            let pos = query::pos(cx.ast, id);
            cx.internal_error(
                pos,
                "internal error in FA::InterfaceDefinitionNode has no slot",
            );
            return None;
        };
        cx.sema.slots[slot].aux_mut().impl_node = Some(id); // use this to validate class definitions during CE
        let cframe = cframe_of(cx, id);
        let cb = cx.sema.objects[cframe.obj()]
            .builder
            .expect("asc: NPE: interface without a builder");
        cx.sema.builders[cb]
            .as_class_mut()
            .expect("asc: ClassCastException: interface builder is not a ClassBuilder")
            .is_interface = true;

        // check state == Inheritance before checking. Don't want to log errors twice
        // QUIRK: compares the class state with `ProgramNode.Inheritance` (1),
        // which is `ClassDefinitionNode.INHERIT`.
        let cd = cx.ast.get::<ClassDefinition>(id);
        if let Some(attrs) = cd.def.attrs
            && cd.state == ClassState::Inherit
        {
            let a = cx.ast.get::<AttributeList>(attrs);
            let checks = [
                (a.has_final, "final"),
                (a.has_dynamic, "dynamic"),
                (a.has_native, "native"),
                (a.has_private, super::PRIVATE),
                (a.has_protected, super::PROTECTED),
            ];
            let pos = query::pos(cx.ast, id);
            for (has, name) in checks {
                if has {
                    cx.error(pos, ErrorCode::InvalidInterfaceAttribute, &[name]);
                }
            }
        }

        None
    }

    // java: FlowAnalyzer.java:5288 evaluate(Context, ClassNameNode)
    pub fn class_name(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let ClassName { pkgname, ident, .. } = *cx.ast.get::<ClassName>(id);
        let mut val = None;
        if let Some(pkgname) = pkgname {
            self.eval(cx, pkgname);
        }
        if let Some(ident) = ident {
            val = self.eval(cx, ident);
        }
        val
    }

    // java: FlowAnalyzer.java:5302 evaluate(Context, InheritanceNode)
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
        None
    }
}
