// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of FlowAnalyzer.java (namespaces)
//!
//! Owner: WP F5. The `evaluate` arms for `AttributeListNode`, `ConfigNamespaceDefinitionNode`, `NamespaceDefinitionNode`, `UseDirectiveNode`.
//!
//! Also the namespace and scope helpers that several FlowAnalyzer arms share
//! (`computeNamespaces` for variables, functions, classes and namespaces;
//! `classBuilderOnScopeChain`, `namespacesContains`,
//! `adjustProtectedNamespace`, `getVariableDefinitionScope`), so the other
//! owners (F2–F4) call them from here instead of porting them again.

use asc_syntax::ast::{
    AttributeList, ClassDefinition, LiteralString, MultinamesId, NamespaceDefinition, NodeTag,
    PackageDefinition, UseDirective, query,
};
use asc_syntax::token::TokenKind;

use crate::Cx;
use crate::builder::{self, BuilderTag, ClassB};
use crate::diag::ErrorCode;
use crate::flow::bitset;
use crate::idx::{Atom, NodeId, ObjId, RefId};
use crate::names::Multinames;
use crate::namespace::{NsId, NsKind};
use crate::object;
use crate::reference;
use crate::value::Value;

use super::{FlowAnalyzer, INTERNAL, PRIVATE, PROTECTED, PROTOTYPE, PUBLIC, STATIC};

/// The builder kind of `cx.scope().builder` (`instanceof` tests).
// java: n/a — `cx.scope().builder instanceof …`
pub(super) fn scope_builder_tag(cx: &Cx) -> Option<BuilderTag> {
    let scope = cx.scope();
    cx.sema.objects[scope]
        .builder
        .map(|b| cx.sema.builder_tag(b))
}

/// `cx.scope().builder instanceof ClassBuilder || … instanceof InstanceBuilder`.
// java: n/a — `instanceof ClassBuilder || instanceof InstanceBuilder`
fn scope_is_class_or_instance(cx: &Cx) -> bool {
    matches!(
        scope_builder_tag(cx),
        Some(BuilderTag::Class | BuilderTag::Instance)
    )
}

/// A node's `imported_names` (`Multinames`), allocated on first use (Java
/// allocates it with the node).
// java: n/a — the field initializer `imported_names = new Multinames()` of PackageDefinitionNode/ClassDefinitionNode
pub(super) fn node_imported_names(cx: &mut Cx, node: NodeId) -> MultinamesId {
    let existing = match cx.ast.tag(node) {
        NodeTag::PackageDefinition => cx.ast.get::<PackageDefinition>(node).imported_names,
        _ => cx.ast.get::<ClassDefinition>(node).imported_names,
    };
    if let Some(m) = existing {
        return m;
    }
    let m = cx.sema.multinames.push(Multinames::new());
    match cx.ast.tag(node) {
        NodeTag::PackageDefinition => {
            cx.ast.get_mut::<PackageDefinition>(node).imported_names = Some(m)
        }
        _ => cx.ast.get_mut::<ClassDefinition>(node).imported_names = Some(m),
    }
    m
}

/// `cx.getScopes().size() == 1` with a `pkgdef`: the definition is a
/// toplevel package definition whose access namespaces the arm sets up.
// java: n/a — `node.pkgdef != null && cx.getScopes().size() == 1`
pub(super) fn toplevel_pkgdef(cx: &Cx, pkgdef: Option<NodeId>) -> Option<NodeId> {
    pkgdef.filter(|_| cx.get_scopes().len() == 1)
}

/// The `cx.error(pos, code, name)` calls with an atom argument.
// java: n/a — `cx.error(pos, code, String)` with an interned argument
pub(super) fn error_atom(cx: &mut Cx, pos: u32, code: ErrorCode, arg: Atom) {
    let arg = cx.atoms.str(arg).to_owned();
    cx.error(pos, code, &[&arg]);
}

/// Which unresolved-set stack [`flush_unresolved`] adds to.
#[derive(Copy, Clone)]
pub(super) enum Sets {
    Rt,
    Ns,
    Fa,
}

/// `xxx_unresolved_sets.last().addAll(unresolved); unresolved.clear();`
// java: n/a — the repeated `…_unresolved_sets.last().addAll(unresolved); unresolved.clear();`
pub(super) fn flush_unresolved(fa: &mut FlowAnalyzer, cx: &mut Cx, which: Sets) {
    let set = match which {
        Sets::Rt => fa.rt_unresolved_sets.last(),
        Sets::Ns => fa.ns_unresolved_sets.last(),
        Sets::Fa => fa.fa_unresolved_sets.last(),
    }
    .copied();
    fa.add_all_unresolved(cx, set);
    fa.unresolved.clear();
}

impl FlowAnalyzer {
    /// Appends the namespaces (and their ids, for debug names) that the
    /// attributes put a definition in; without attributes, the default
    /// namespace. Fills `attrs.namespaces` as a side effect when the
    /// attribute list was not evaluated in an access-control context.
    // java: FlowAnalyzer.java:3080 computeNamespaces(Context, AttributeListNode, Namespaces, ObjectList<String>)
    pub(super) fn compute_namespaces(
        &self,
        cx: &mut Cx,
        attrs: Option<NodeId>,
        namespaces: &mut Vec<NsId>,
        namespace_ids: &mut Vec<Atom>,
    ) {
        let Some(attrs) = attrs else {
            let d = *self
                .default_namespaces
                .last()
                .expect("asc: NPE: no default namespace");
            namespace_ids.push(cx.sema.objects[d.obj()].name);
            namespaces.push(d);
            return;
        };
        let a = cx.ast.get::<AttributeList>(attrs);
        let (has_private, has_protected, has_public, has_internal) =
            (a.has_private, a.has_protected, a.has_public, a.has_internal);
        let attrs_pos = query::pos(cx.ast, attrs);
        let push = |cx: &mut Cx, ns: NsId, id: Atom| {
            let a = cx.ast.get_mut::<AttributeList>(attrs);
            a.namespaces.push(ns.obj());
            a.namespace_ids.push(id);
        };
        if has_private {
            let private = cx.atoms.intern(PRIVATE);
            match self.private_namespaces.last().copied() {
                None => {
                    cx.error(attrs_pos, ErrorCode::InvalidPrivate, &[]);
                    let p = cx.public_namespace(); // for graceful failure
                    push(cx, p, private);
                }
                Some(ns) => push(cx, ns, private),
            }
        } else if has_protected {
            let protected = cx.atoms.intern(PROTECTED);
            let stack = if scope_builder_tag(cx) == Some(BuilderTag::Instance) {
                &self.protected_namespaces
            } else {
                &self.static_protected_namespaces
            };
            match stack.last().copied() {
                None => {
                    cx.error(attrs_pos, ErrorCode::InvalidProtected, &[]);
                    let p = cx.public_namespace();
                    push(cx, p, protected);
                }
                Some(ns) => push(cx, ns, protected),
            }
        } else if has_public {
            let ns = match self.public_namespaces.last().copied() {
                None => cx.public_namespace(),
                Some(ns) => ns,
            };
            let id = cx.sema.objects[ns.obj()].name;
            push(cx, ns, id);
        } else if has_internal {
            // use public namespaces to determine if we are in a valid context for internal
            let ns = if self.public_namespaces.is_empty() {
                cx.public_namespace()
            } else {
                *self
                    .default_namespaces
                    .last()
                    .expect("asc: NPE: no default namespace")
            };
            let id = cx.sema.objects[ns.obj()].name;
            push(cx, ns, id);
        } else if cx.ast.get::<AttributeList>(attrs).namespaces.is_empty() {
            // We do this here, because ALN is not always evaluated in a context
            // where the access control namespaces are known. If ALN has not
            // been evaluated, then attrs->namespaces will be wrongly empty.
            let d = *self
                .default_namespaces
                .last()
                .expect("asc: NPE: no default namespace");
            let id = cx.sema.objects[d.obj()].name;
            push(cx, d, id);
        }

        let a = cx.ast.get::<AttributeList>(attrs);
        // A non-namespace attribute value stays in the list (reported by the
        // AttributeListNode arm); it answers NS_PUBLIC as a qualifier.
        namespaces.extend(a.namespaces.iter().map(|&o| NsId(o)));
        namespace_ids.extend(a.namespace_ids.iter().copied());
    }

    // java: FlowAnalyzer.java:5315 evaluate(Context, AttributeListNode)
    pub fn attribute_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        {
            let a = cx.ast.get::<AttributeList>(id);
            if !a.namespace_ids.is_empty() || !a.namespaces.is_empty() {
                return None;
            }
        }

        let node_pos = query::pos(cx.ast, id);
        let [private, protected, public, internal, prototype] =
            [PRIVATE, PROTECTED, PUBLIC, INTERNAL, PROTOTYPE].map(|s| cx.atoms.intern(s));

        // Use these for keeping track of if we have already seen a given
        // attribute (attributes should not appear more than once).
        let mut set_private = false;
        let mut set_protected = false;
        let mut set_public = false;
        let mut set_internal = false;
        let mut set_dynamic = false;
        let mut set_virtual = false;
        let mut set_final = false;
        let mut set_override = false;
        let mut set_static = false;
        let mut set_native = false;
        let mut set_prototype = false;

        let size = cx.ast.get::<AttributeList>(id).items.len();
        for i in 0..size {
            let n = cx.ast.get::<AttributeList>(id).items[i];
            let n_pos = query::pos(cx.ast, n);
            let dup =
                |cx: &mut Cx, name: &str| cx.error(n_pos, ErrorCode::DuplicateAttribute, &[name]);
            if query::has_attribute(cx.ast, n, private) {
                if set_private {
                    dup(cx, PRIVATE);
                }
                set_private = true;
                cx.ast.get_mut::<AttributeList>(id).has_private = true;
            } else if query::has_attribute(cx.ast, n, protected) {
                if set_protected {
                    dup(cx, PROTECTED);
                }
                set_protected = true;
                cx.ast.get_mut::<AttributeList>(id).has_protected = true;
            } else if query::has_attribute(cx.ast, n, public) {
                if set_public {
                    dup(cx, PUBLIC);
                }
                set_public = true;
                cx.ast.get_mut::<AttributeList>(id).has_public = true;
            } else if query::has_attribute(cx.ast, n, internal) {
                if set_internal {
                    dup(cx, INTERNAL);
                }
                set_internal = true;
                cx.ast.get_mut::<AttributeList>(id).has_internal = true;
            } else {
                if query::has_attribute(cx.ast, n, prototype) {
                    if set_prototype {
                        dup(cx, PROTOTYPE);
                    }
                    set_prototype = true;
                    cx.ast.get_mut::<AttributeList>(id).has_prototype = true;
                }

                flush_unresolved(self, cx, Sets::Rt);
                let val1 = self.eval(cx, n);
                flush_unresolved(self, cx, Sets::Ns);

                let Some(r) = val1.and_then(Value::as_ref) else {
                    cx.error(node_pos, ErrorCode::InvalidAttribute, &[]);
                    continue;
                };
                let obj = reference::get_value(cx, r).and_then(Value::as_obj);
                let Some(obj) = obj else {
                    if !scope_is_class_or_instance(cx) {
                        cx.error(node_pos, ErrorCode::InvalidNamespace, &[]);
                    } else {
                        let file = cx.file;
                        let ns = cx.get_unresolved_namespace(file, id, r);
                        let name = cx.sema.refs[r].name;
                        let a = cx.ast.get_mut::<AttributeList>(id);
                        a.namespaces.push(ns.obj());
                        a.namespace_ids.push(name);
                    }
                    continue;
                };
                let b = &cx.sema.b;
                let (intrinsic, static_, dynamic, virtual_, final_, override_, native) = (
                    b.intrinsic_attribute,
                    b.static_attribute,
                    b.dynamic_attribute,
                    b.virtual_attribute,
                    b.final_attribute,
                    b.override_attribute,
                    b.native_attribute,
                );
                if obj == intrinsic {
                    cx.ast.get_mut::<AttributeList>(id).has_intrinsic = true;
                    cx.error(n_pos, ErrorCode::UnsupportedIntrinsic, &[]);
                } else if obj == static_ {
                    if set_static {
                        dup(cx, STATIC);
                    }
                    set_static = true;
                    cx.ast.get_mut::<AttributeList>(id).has_static = true;
                    if !matches!(
                        scope_builder_tag(cx),
                        Some(BuilderTag::Instance | BuilderTag::Class)
                    ) {
                        cx.error(n_pos, ErrorCode::InvalidStatic, &[]);
                    }
                } else if obj == dynamic {
                    if set_dynamic {
                        dup(cx, "dynamic");
                    }
                    set_dynamic = true;
                    cx.ast.get_mut::<AttributeList>(id).has_dynamic = true;
                } else if obj == virtual_ {
                    if set_virtual {
                        dup(cx, "virtual");
                    }
                    set_virtual = true; // error if has final too
                    cx.ast.get_mut::<AttributeList>(id).has_virtual = true;
                    if !matches!(
                        scope_builder_tag(cx),
                        Some(BuilderTag::Instance | BuilderTag::Class)
                    ) {
                        cx.error(n_pos, ErrorCode::InvalidVirtual, &[]);
                    }
                } else if obj == final_ {
                    if set_final {
                        dup(cx, "final");
                    }
                    set_final = true; // error if has virtual too
                    cx.ast.get_mut::<AttributeList>(id).has_final = true;
                } else if obj == override_ {
                    if set_override {
                        dup(cx, "override");
                    }
                    set_override = true;
                    cx.ast.get_mut::<AttributeList>(id).has_override = true;
                    if !matches!(
                        scope_builder_tag(cx),
                        Some(BuilderTag::Instance | BuilderTag::Class)
                    ) {
                        cx.error(n_pos, ErrorCode::InvalidOverride, &[]);
                    }
                } else if obj == native {
                    if set_native {
                        dup(cx, "native");
                    }
                    set_native = true;
                    cx.ast.get_mut::<AttributeList>(id).has_native = true;
                } else {
                    if cx.atoms.str(cx.sema.objects[obj].name) == "false" {
                        cx.ast.get_mut::<AttributeList>(id).has_false = true;
                    }
                    if !scope_is_class_or_instance(cx) {
                        cx.error(node_pos, ErrorCode::InvalidNamespace, &[]);
                    } else {
                        let name = cx.sema.refs[r].name;
                        let a = cx.ast.get_mut::<AttributeList>(id);
                        a.namespaces.push(obj);
                        a.namespace_ids.push(name);
                    }
                }
            }
        }

        let namespaces = cx.ast.get::<AttributeList>(id).namespaces.clone();
        if !namespaces.is_empty() {
            let mut found_user_namespace = false;
            for ns in namespaces {
                if cx.sema.try_ns(ns).is_none() {
                    // Error: Not a namespace attribute
                    cx.error(node_pos, ErrorCode::InvalidAttribute, &[]);
                } else if !found_user_namespace {
                    found_user_namespace = true;
                    cx.ast.get_mut::<AttributeList>(id).user_namespace = Some(ns);
                } else {
                    cx.error(node_pos, ErrorCode::MultipleNamespaceAttributes, &[]);
                    break;
                }
            }
        }

        let a = cx.ast.get::<AttributeList>(id);
        let access = [a.has_private, a.has_public, a.has_protected, a.has_internal];
        let has_user_namespace = a.user_namespace.is_some();
        // Only one of public, private, protected, internal may be used.
        if access.iter().filter(|&&b| b).count() > 1 {
            cx.error(node_pos, ErrorCode::ConflictingAccessSpecifiers, &[]);
        }
        if has_user_namespace && access.iter().any(|&b| b) {
            cx.error(node_pos, ErrorCode::NamespaceAccessSpecifiers, &[]);
        }
        None
    }

    // java: FlowAnalyzer.java:5857 evaluate(Context, ConfigNamespaceDefinitionNode)
    pub fn config_namespace_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        // TODO (Java): something to ensure that other definitions don't
        // shadow the config namespace.
        let _ = (cx, id);
        None
    }

    // java: FlowAnalyzer.java:5863 evaluate(Context, NamespaceDefinitionNode)
    pub fn namespace_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let NamespaceDefinition {
            def,
            name,
            value,
            r#ref,
            needs_init,
            ..
        } = *cx.ast.get::<NamespaceDefinition>(id);

        // First time we are evaluated, we create a var for the namespace and
        // possibly mark it as const; then needs_init = true.
        if needs_init {
            // Second time we are evaluated, from the statement list, to add
            // this def to the block's def_bits.
            self.fg.add_stmt_to_block();
            let gen_bits = self.fg.new_def(cx, id);
            cx.ast.get_mut::<NamespaceDefinition>(id).gen_bits = gen_bits;
            let r = r#ref.expect("asc: NPE: NamespaceDefinitionNode.ref");
            if let Some(slot) = reference::get_slot(cx, r, TokenKind::Get as i32) {
                let mask = bitset::def_mask(gen_bits);
                cx.sema.slots[slot].add_def_bits(mask.as_ref());
            }
            cx.ast.get_mut::<NamespaceDefinition>(id).needs_init = false;
            return None;
        }

        if r#ref.is_some() {
            return None;
        }

        // If this is a toplevel definition (pkgdef!=null), then set up access namespaces

        let static_ = cx.atoms.intern(STATIC);
        if let Some(attrs) = def.attrs
            && query::has_attribute(cx.ast, attrs, static_)
        {
            let pos = query::pos(cx.ast, attrs);
            cx.error(pos, ErrorCode::StaticModifiedNamespace, &[]);
        }

        let pkgdef = toplevel_pkgdef(cx, def.pkgdef);
        if let Some(p) = pkgdef {
            self.push_pkgdef_namespaces(cx, p, false);
        }

        if let Some(cb) = Self::class_builder_on_scope_chain(cx)
            && cx.sema.builders[cb]
                .as_class()
                .is_some_and(|c: &ClassB| c.is_interface)
        {
            let pos = query::pos(cx.ast, id);
            cx.error(pos, ErrorCode::NamespaceInInterface, &[]);
        }
        let mut namespaces: Vec<NsId> = Vec::new();
        let mut namespace_ids: Vec<Atom> = Vec::new();
        self.compute_namespaces(cx, def.attrs, &mut namespaces, &mut namespace_ids);

        let v = self.eval(cx, name);
        let r = v
            .and_then(Value::as_ref)
            .expect("asc: NPE: NamespaceDefinitionNode name is not a reference");
        cx.ast.get_mut::<NamespaceDefinition>(id).r#ref = Some(r);
        let ref_name = cx.sema.refs[r].name;

        // Get the current object and its builder

        let obj = cx.scope();
        let bui = cx.sema.objects[obj]
            .builder
            .expect("asc: NPE: scope without a builder");

        let is_intrinsic = false;

        let mut slot_id = -1;

        let has_namespaces = object::has_names(
            cx,
            obj,
            TokenKind::Get as i32,
            ref_name,
            &mut namespaces,
            true,
        );
        if has_namespaces.is_some() {
            let pos = query::pos(cx.ast, id);
            cx.error(pos, ErrorCode::DuplicateNamespaceDefinition, &[]);
        } else {
            let no_type = cx.no_type();
            if cx.sema.builders[bui].c.is_intrinsic || is_intrinsic {
                slot_id = builder::explicit_var(
                    cx,
                    bui,
                    obj,
                    ref_name,
                    &namespaces,
                    Some(no_type),
                    None,
                    None,
                    None,
                );
            } else {
                let var_id = builder::variable(cx, bui, obj);
                slot_id = builder::explicit_var(
                    cx,
                    bui,
                    obj,
                    ref_name,
                    &namespaces,
                    Some(no_type),
                    None,
                    None,
                    var_id,
                );
            }
        }

        let debug_name = *self
            .region_name_stack
            .last()
            .expect("asc: NPE: empty region_name_stack");
        cx.ast.get_mut::<NamespaceDefinition>(id).debug_name = Some(debug_name);
        // store debug name on the slot as well. asDoc needs fully qualified
        // debug_names for all type references.
        if let Some(s) = object::get_slot(cx, obj, slot_id) {
            cx.sema.slots[s].aux_mut().debug_name = Some(debug_name);
        }

        let last_ns = *namespaces
            .last()
            .expect("asc: computeNamespaces gives at least one namespace");
        let qname = {
            let region = cx.atoms.str(debug_name).to_owned();
            cx.compute_qualified_name(&region, ref_name, last_ns.obj(), TokenKind::Empty as i32)
        };
        cx.ast.get_mut::<NamespaceDefinition>(id).qualifiedname = Some((
            qname
                .ns
                .expect("asc: computeQualifiedName has a namespace")
                .obj(),
            qname.name,
        ));

        if !is_intrinsic && slot_id >= 0 {
            let slot = object::get_slot(cx, obj, slot_id).expect("asc: NPE: namespace slot");
            match value {
                Some(value) => {
                    if let Some(lit) = cx.ast.try_get::<LiteralString>(value) {
                        // NOTE we distinguish between package public (NS_PUBLIC) and
                        // explicit namespaces (NS_EXPLICIT) so that we know which
                        // builtin namespaces to mark with a version marker
                        let v = lit.value;
                        let ns = cx.get_namespace(v, NsKind::Explicit);
                        cx.sema.slots[slot].set_object_value(Some(ns.obj()));
                    } else {
                        let val = self.eval(cx, value);
                        if let Some(vr) = val.and_then(Value::as_ref)
                            && let Some(ns_slot) =
                                reference::get_slot(cx, vr, TokenKind::Get as i32)
                        {
                            let o = cx.sema.slots[ns_slot].get_object_value();
                            if cx.is_namespace_obj(o) {
                                cx.sema.slots[slot].set_object_value(o);
                            }
                        }
                    }
                }
                None => {
                    let region = *self
                        .region_name_stack
                        .last()
                        .expect("asc: NPE: empty region_name_stack");
                    let name = cx.debug_name(
                        cx.atoms.str(region),
                        cx.atoms.str(ref_name),
                        Some(&namespace_ids),
                        TokenKind::Empty as i32,
                    );
                    let name = cx.atoms.intern(&name);
                    let ns = cx.get_namespace(name, NsKind::Internal);
                    cx.sema.slots[slot].set_object_value(Some(ns.obj()));
                }
            }
            // must set slot to const before we can get its ObjectValue.
            // VariableSlots only return ObjectValues when they are const.
            cx.sema.slots[slot]
                .flags
                .insert(crate::slot::SlotFlags::CONST);
            if cx.sema.slots[slot].get_object_value().is_none() {
                let pos = query::pos(
                    cx.ast,
                    value.expect("asc: NPE: NamespaceDefinitionNode.value"),
                );
                cx.error(pos, ErrorCode::InvalidNamespaceInitializer, &[]);
            }

            // need to re-evaluate to get this definition into the def_bits for the block
            cx.ast.get_mut::<NamespaceDefinition>(id).needs_init = true;
        }

        if pkgdef.is_some() {
            self.pop_pkgdef_namespaces(false);
        }

        None
    }

    /// The prologue of the definition arms for a toplevel package
    /// definition: the package's access namespaces become current
    /// (`used_def` only for classes).
    // java: n/a — the repeated `public_namespaces.push_back(node.pkgdef.publicNamespace); …` prologue
    pub(super) fn push_pkgdef_namespaces(&mut self, cx: &mut Cx, pkgdef: NodeId, used_def: bool) {
        let p = cx.ast.get::<PackageDefinition>(pkgdef);
        let (public, internal, used, used_def_nss) = (
            p.public_namespace,
            p.internal_namespace,
            p.used_namespaces,
            p.used_def_namespaces,
        );
        let public = cx
            .sema
            .as_ns(public.expect("asc: NPE: PackageDefinitionNode.publicNamespace"));
        let internal = cx
            .sema
            .as_ns(internal.expect("asc: NPE: PackageDefinitionNode.internalNamespace"));
        self.public_namespaces.push(public);
        self.default_namespaces.push(internal);
        self.usednamespaces_sets.push(used);
        if used_def {
            self.used_def_namespaces_sets.push(used_def_nss);
        }
        let imported = node_imported_names(cx, pkgdef);
        self.importednames_sets.push(imported);
    }

    /// The epilogue matching [`FlowAnalyzer::push_pkgdef_namespaces`].
    // java: n/a — the repeated `public_namespaces.pop_back(); …` epilogue
    pub(super) fn pop_pkgdef_namespaces(&mut self, used_def: bool) {
        self.public_namespaces.pop();
        self.default_namespaces.pop();
        self.usednamespaces_sets.pop();
        if used_def {
            self.used_def_namespaces_sets.pop();
        }
        self.importednames_sets.pop();
    }

    // java: FlowAnalyzer.java:6003 evaluate(Context, UseDirectiveNode)
    pub fn use_directive(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let UseDirective { def, expr, r#ref } = *cx.ast.get::<UseDirective>(id);
        if r#ref.is_some() {
            return None;
        }

        let pkgdef = toplevel_pkgdef(cx, def.pkgdef);
        if let Some(p) = pkgdef {
            self.push_pkgdef_namespaces(cx, p, false);
        }

        let mut obj: Option<ObjId> = None;
        let mut node_ref: Option<RefId> = None;

        if let Some(expr) = expr {
            flush_unresolved(self, cx, Sets::Rt);

            let r = self
                .eval(cx, expr)
                .map(|v| {
                    v.as_ref()
                        .expect("asc: ClassCastException: use namespace value is not a reference")
                })
                .expect("asc: NPE: use namespace expression has no value");
            cx.ast.get_mut::<UseDirective>(id).r#ref = Some(r);
            node_ref = Some(r);
            obj = reference::get_value(cx, r).and_then(Value::as_obj);

            flush_unresolved(self, cx, Sets::Ns);
        }

        let ns = match obj {
            Some(obj) => obj,
            None => {
                let r = node_ref.expect("asc: NPE: use directive without a reference");
                let file = cx.file;
                cx.get_unresolved_namespace(file, id, r).obj()
            }
        };
        match pkgdef {
            Some(p) => {
                let used = cx.ast.get::<PackageDefinition>(p).used_namespaces;
                cx.ast.ns_lists[used].push(ns);
            }
            None => {
                let used = *self
                    .usednamespaces_sets
                    .last()
                    .expect("asc: NPE: no used namespaces");
                cx.ast.ns_lists[used].push(ns);
            }
        }

        if pkgdef.is_some() {
            self.pop_pkgdef_namespaces(false);
        }

        None
    }

    /// Every namespace of `inner` is in `outer` (by identity).
    // java: FlowAnalyzer.java:6433 namespacesContains(Context, Namespaces, Namespaces)
    pub(super) fn namespaces_contains(&self, outer: &[NsId], inner: &[NsId]) -> bool {
        inner.iter().all(|ns| outer.contains(ns))
    }

    /// Inside a derived class, a reference qualified by the class's
    /// protected namespace also looks in the base class's.
    // java: FlowAnalyzer.java:6451 adjustProtectedNamespace(Context, ReferenceValue)
    pub(super) fn adjust_protected_namespace(&self, cx: &mut Cx, r: Option<RefId>) {
        let Some(r) = r else { return };
        let Some(cb) = Self::class_builder_on_scope_chain(cx) else {
            return;
        };
        let Some(class) = cx.sema.builders[cb].as_class() else {
            return;
        };
        let Some(basebui) = class.basebui else { return };
        let protected = class.protected_namespace;
        let namespaces = cx.sema.ns_sets.get(cx.sema.refs[r].namespaces);
        if let Some(p) = protected
            && namespaces.contains(&p)
        {
            let base_protected = cx.sema.builders[basebui]
                .as_class()
                .expect("asc: ClassCastException: basebui is not a ClassBuilder")
                .protected_namespace
                .expect("asc: NPE: base class without a protected namespace");
            let mut namespaces = namespaces.to_vec();
            // `ArrayList.remove(Object)` removes the first occurrence.
            if let Some(i) = namespaces.iter().position(|&n| n == p) {
                namespaces.remove(i);
            }
            namespaces.push(base_protected);
            let nss = cx.sema.ns_sets.intern(&namespaces);
            cx.sema.refs[r].namespaces = nss;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use asc_syntax::ast::{AttributeList, Identifier, NodeKind};

    use crate::flow::graph::FlowGraph;
    use crate::idx::Atom;
    use crate::namespace::NsKind;
    use crate::passes::flow_analyzer::FlowAnalyzer;
    use crate::session::{Options, Session};

    #[test]
    fn compute_namespaces_without_attributes_uses_the_default_namespace() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        let mut cx = sess.cx(f);
        let mut fa = FlowAnalyzer::new(FlowGraph::new(&mut cx, Atom::EMPTY));
        let name = cx.atoms.intern("a.as$1");
        let d = cx.get_namespace(name, NsKind::Private);
        fa.default_namespaces.push(d);
        let (mut nss, mut ids) = (Vec::new(), Vec::new());
        fa.compute_namespaces(&mut cx, None, &mut nss, &mut ids);
        assert_eq!(nss, vec![d]);
        assert_eq!(ids, vec![name]);
    }

    #[test]
    fn compute_namespaces_public_falls_back_to_the_public_namespace() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        let item = sess.ast.alloc(
            f,
            3,
            NodeKind::Identifier(Identifier {
                name: Atom::EMPTY,
                r#ref: None,
                auth_orig_type_token: None,
            }),
        );
        let mut attrs = AttributeList::new(item);
        attrs.has_public = true;
        let attrs = sess
            .ast
            .alloc(f, 3, NodeKind::AttributeList(Box::new(attrs)));
        let mut cx = sess.cx(f);
        let fa = FlowAnalyzer::new(FlowGraph::new(&mut cx, Atom::EMPTY));
        let (mut nss, mut ids) = (Vec::new(), Vec::new());
        fa.compute_namespaces(&mut cx, Some(attrs), &mut nss, &mut ids);
        let public = cx.public_namespace();
        assert_eq!(nss, vec![public]);
        assert_eq!(
            cx.ast.get::<AttributeList>(attrs).namespaces,
            vec![public.obj()]
        );
        // A second computation reuses the attribute's namespaces.
        let (mut nss2, mut ids2) = (Vec::new(), Vec::new());
        fa.compute_namespaces(&mut cx, Some(attrs), &mut nss2, &mut ids2);
        assert_eq!(nss2, vec![public, public]);
        assert_eq!(ids2.len(), 2);
        let _ = ids;
    }

    #[test]
    fn namespaces_contains_is_a_subset_test() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        let mut cx = sess.cx(f);
        let fa = FlowAnalyzer::new(FlowGraph::new(&mut cx, Atom::EMPTY));
        let a = cx.public_namespace();
        let n = cx.atoms.intern("x");
        let b = cx.get_namespace(n, NsKind::Internal);
        assert!(fa.namespaces_contains(&[a, b], &[b]));
        assert!(fa.namespaces_contains(&[a], &[]));
        assert!(!fa.namespaces_contains(&[a], &[b]));
    }
}
