// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of FlowAnalyzer.java (inherit)
//!
//! Owner: WP F5.
//!
//! Helpers that live here: inheritance helpers: `inheritClassSlots`, `inheritSlots`, `inheritContextSlots` (static, also called by ScriptCompiler), `processInterfacePublicMethods`, `scanInterfaceMethods`, `getFullNameForInheritedSlot`.
//!
//! The Java statics are free functions: [`inherit_class_slots_static`]
//! (also called by `TypeValue.instantiateParameterizedType`, see
//! `crate::types`) and [`inherit_slots`] (also called by the ScriptCompiler
//! driver, `asc_compiler::hooks::inherit_slots`).

use asc_syntax::ast::ClassDefinition;
use asc_syntax::token::TokenKind;

use crate::Cx;
use crate::builder;
use crate::idx::{Atom, BuilderId, NodeId, ObjId};
use crate::names::{NameKind, Names};
use crate::namespace::NsId;
use crate::object;
use crate::slot::SlotKind;
use crate::types::TypeId;
use crate::walkers::InterfaceWalker;

use super::FlowAnalyzer;

const GET: i32 = TokenKind::Get as i32;
const SET: i32 = TokenKind::Set as i32;
const VAR: i32 = TokenKind::Var as i32;
const EMPTY: i32 = TokenKind::Empty as i32;
const NEW: i32 = TokenKind::New as i32;

/// The builder of an object (Java NPE when it has none).
// java: n/a — field read `obj.builder`
fn builder_of(cx: &Cx, ob: ObjId) -> BuilderId {
    cx.sema.objects[ob]
        .builder
        .expect("asc: NPE: object without a builder")
}

/// Makes `cframe`/`iframe` a subclass of `base_type`: sets the base class,
/// chains the builders (early binding, var and method offsets) and the
/// protected namespaces, and adds the base prototype as a base object of
/// `iframe`, through which the inherited slots are found.
// java: FlowAnalyzer.java:5121 inheritClassSlotsStatic(TypeValue, ObjectValue, TypeValue, Context)
pub fn inherit_class_slots_static(cx: &mut Cx, cframe: TypeId, iframe: ObjId, base_type: TypeId) {
    let super_type = base_type;
    cx.sema.type_data_mut(cframe).baseclass = Some(super_type);

    let baseobj = cx
        .sema
        .type_data(base_type)
        .prototype
        .expect("asc: NPE: base type without a prototype");

    let super_proto = cx
        .sema
        .type_data(super_type)
        .prototype
        .expect("asc: NPE: base type without a prototype");
    let basebui = cx.sema.objects[super_proto]
        .builder
        .filter(|&b| cx.sema.builders[b].as_instance().is_some())
        .expect("asc: NPE: base prototype builder is not an InstanceBuilder");
    let bui = builder_of(cx, iframe);
    assert!(
        cx.sema.builders[bui].as_instance().is_some(),
        "asc: ClassCastException: iframe builder is not an InstanceBuilder"
    );

    let base = &cx.sema.builders[basebui];
    let can_early_bind = base
        .as_instance()
        .expect("asc: checked above")
        .can_early_bind;
    let var_offset = base.c.var_offset + cx.sema.objects[baseobj].var_count;
    // ISSUE (Java): this should be zero when the base class is outside the
    // current abc file
    let method_offset = base.c.method_offset + base.c.method_count;
    let b = &mut cx.sema.builders[bui];
    let ib = b.as_instance_mut().expect("asc: checked above");
    ib.can_early_bind = can_early_bind;
    ib.basebui = Some(basebui);
    b.c.var_offset = var_offset;
    b.c.method_offset = method_offset;

    let baseclass = cx.sema.type_data(cframe).baseclass;
    let classbui = cx.sema.objects[cframe.obj()].builder;
    let class_basebui = baseclass
        .and_then(|bc| cx.sema.objects[bc.obj()].builder)
        .filter(|&b| cx.sema.builders[b].as_class().is_some());
    let classbui = classbui
        .filter(|&b| cx.sema.builders[b].as_class().is_some())
        .expect("asc: NPE: cframe builder is not a ClassBuilder");
    cx.sema.builders[classbui]
        .as_class_mut()
        .expect("asc: checked above")
        .basebui = class_basebui;
    if let Some(cb) = class_basebui
        && let Some(cbb) = cx.sema.builders[cb]
            .as_class()
            .expect("asc: checked above")
            .basebui
    {
        cx.sema.builders[cb].c.is_intrinsic = cx.sema.builders[cbb].c.is_intrinsic;
    }

    object::add_base_obj(cx.sema, iframe, baseobj);

    if !object::is_interface(cx.sema, cframe.obj())
        && !object::is_interface(cx.sema, base_type.obj())
    {
        let protected = cx.sema.builders[classbui]
            .as_class()
            .expect("asc: checked above")
            .protected_namespace;
        let base_protected = cx.sema.objects[base_type.obj()]
            .builder
            .and_then(|b| cx.sema.builders[b].as_class())
            .expect("asc: ClassCastException: base type builder is not a ClassBuilder")
            .protected_namespace;
        object::set_protected_namespaces(cx.sema, iframe, protected, base_protected);
    }
}

/// `inheritSlots(baseobj, obj, bui, cx[, limitToContext])`: copies the
/// names and slots of `baseobj` (through its builder's names) into `obj`
/// with `bui`. Getters and setters are copied only in the public
/// namespace; with `limit_to_context` (`inheritContextSlots`), only slots
/// declared in `baseobj`'s own context.
///
/// ORDERING: mirrors `Names` insertion order of the base builder's names;
/// do not reorder.
// java: FlowAnalyzer.java:5592 inheritSlots(ObjectValue, ObjectValue, Builder, Context, boolean) + :5582 + :5587 inheritContextSlots
pub fn inherit_slots(
    cx: &mut Cx,
    baseobj: ObjId,
    obj: ObjId,
    bui: BuilderId,
    limit_to_context: bool,
) {
    let basebui = builder_of(cx, baseobj);
    let base_context = cx.sema.builders[basebui].c.context_id;

    if builder::get_names(cx.sema, basebui).is_none() {
        return;
    }
    let mut i = 0;
    // `names.hasNext(i)` reads the live size.
    while let Some(entry) =
        builder::get_names(cx.sema, basebui).and_then(|n| n.entries.get(i).copied())
    {
        i += 1;
        let (name, namespace) = (entry.name, entry.ns);
        match entry.kind {
            NameKind::Method => {
                // QUIRK: unreachable while `removeBuilderNames` (Java asserts,
                // with assertions off in the shipped jar).
                let inherited_get_id =
                    object::get_slot_index(cx, baseobj, GET, name, Some(namespace));
                let inherited_call_id =
                    object::get_implicit_index(cx, baseobj, inherited_get_id, EMPTY);
                let inherited_slot = object::get_slot(cx, baseobj, inherited_get_id)
                    .expect("asc: NPE: inherited method slot");
                let inherited_call_slot = object::get_slot(cx, baseobj, inherited_call_id)
                    .expect("asc: NPE: inherited call slot");
                builder::inherit_call(
                    cx,
                    bui,
                    obj,
                    name,
                    namespace,
                    inherited_slot,
                    inherited_call_slot,
                );
            }
            NameKind::Get => {
                let slot_id = object::get_slot_index(cx, baseobj, GET, name, Some(namespace));
                let Some(slot) = object::get_slot(cx, baseobj, slot_id) else {
                    continue;
                };
                if limit_to_context
                    && let Some(declared_by) = cx.sema.slots[slot].declared_by
                    && cx.sema.builders[builder_of(cx, declared_by)].c.context_id != base_context
                {
                    continue;
                }

                let implicit_id = object::get_implicit_index(cx, baseobj, slot_id, EMPTY);
                let is_method = matches!(cx.sema.slots[slot].kind, SlotKind::Method { .. });
                if builder::REMOVE_BUILDER_NAMES && slot_id != implicit_id && is_method {
                    let inherited_call_slot = object::get_slot(cx, baseobj, implicit_id)
                        .expect("asc: NPE: inherited call slot");
                    builder::inherit_call(cx, bui, obj, name, namespace, slot, inherited_call_slot);
                    continue;
                }

                if builder::REMOVE_BUILDER_NAMES && !is_method {
                    // hack propagated from VAR_NAMES case
                    inherit_var_with_implied(cx, baseobj, obj, bui, name, namespace, slot);
                }

                // skip non-public names, this isn't applied to methods so its down here
                if namespace != cx.public_namespace() {
                    continue;
                }

                builder::inherit_get(cx, bui, obj, name, namespace, slot);
            }
            NameKind::Set => {
                // skip non-public names
                if namespace != cx.public_namespace() {
                    continue;
                }

                let slot_id = object::get_slot_index(cx, baseobj, SET, name, Some(namespace));
                let slot = object::get_slot(cx, baseobj, slot_id)
                    .expect("asc: NPE: inherited setter slot");
                builder::inherit_set(cx, bui, obj, name, namespace, slot);
            }
            NameKind::Var => {
                // QUIRK: unreachable while `removeBuilderNames` (see above).
                let slot_id = object::get_slot_index(cx, baseobj, VAR, name, Some(namespace));
                let inherited_slot = object::get_slot(cx, baseobj, slot_id)
                    .expect("asc: NPE: inherited variable slot");
                inherit_var_with_implied(cx, baseobj, obj, bui, name, namespace, inherited_slot);
            }
            NameKind::LocalMethod => {}
        }
    }
}

/// The `VAR_NAMES` body: inherit a variable slot (marked as not a local
/// variable, `var_index = -1`) together with its implied call and
/// construct slots.
// java: FlowAnalyzer.java:5690 inheritSlots(ObjectValue, ObjectValue, Builder, Context, boolean) (the VAR_NAMES "Hack")
fn inherit_var_with_implied(
    cx: &mut Cx,
    baseobj: ObjId,
    obj: ObjId,
    bui: BuilderId,
    name: Atom,
    namespace: NsId,
    slot: crate::idx::SlotId,
) {
    // Hack
    cx.sema.slots[slot].set_var_index(-1);

    let index = cx.sema.slots[slot].implies(EMPTY);
    let inherited_call_slot = object::get_slot(cx, baseobj, index);

    let index = cx.sema.slots[slot].implies(NEW);
    let inherited_constructor_slot = object::get_slot(cx, baseobj, index);

    builder::inherit_var(cx, bui, obj, name, namespace, slot);

    if let Some(s) = inherited_call_slot {
        object::add_slot(cx.sema, obj, s);
    }

    if let Some(s) = inherited_constructor_slot {
        object::add_slot(cx.sema, obj, s);
    }
}

impl FlowAnalyzer {
    // java: FlowAnalyzer.java:5117 inheritClassSlots(TypeValue, ObjectValue, TypeValue, Context)
    pub(super) fn inherit_class_slots(
        &self,
        cx: &mut Cx,
        cframe: TypeId,
        iframe: ObjId,
        base_type: TypeId,
    ) {
        inherit_class_slots_static(cx, cframe, iframe, base_type);
    }

    /// For each public method an interface declares (`interface_methods`)
    /// that the class implements publicly, also binds the name in the
    /// interface's namespace to the class's slot.
    // java: FlowAnalyzer.java:6251 processInterfacePublicMethods(Context, ObjectValue)
    pub(super) fn process_interface_public_methods(&self, cx: &mut Cx, iframe: ObjId) {
        let ibui = builder_of(cx, iframe);
        assert!(
            cx.sema.builders[ibui].as_instance().is_some(),
            "asc: ClassCastException: iframe builder is not an InstanceBuilder"
        );

        let Some(interface_methods) = &self.interface_methods else {
            return;
        };
        let entries: Vec<_> = interface_methods.iter().copied().collect();

        for e in entries {
            let (name, ty, interface_namespace) = (e.name, e.kind, e.ns);

            let kind = match ty {
                NameKind::Get => GET,
                NameKind::Set => SET,
                _ => EMPTY,
            };

            let public = cx.public_namespace();
            let slot_id = object::get_slot_index(
                cx,
                iframe,
                if kind == EMPTY { GET } else { kind },
                name,
                Some(public),
            );

            if slot_id <= 0 {
                continue;
            }

            let implied_id = object::get_implicit_index(cx, iframe, slot_id, EMPTY);

            let ov = cx.sema.builders[ibui]
                .c
                .object_value
                .expect("asc: NPE: InstanceBuilder.objectValue");
            if object::has_name(cx, ov, kind, name, interface_namespace) {
                continue;
            }

            match ty {
                NameKind::Get => {
                    object::define_name(cx, iframe, GET, name, interface_namespace, slot_id);
                    builder::name(cx, ibui, GET, name, interface_namespace);
                }
                NameKind::Set => {
                    object::define_name(cx, iframe, SET, name, interface_namespace, slot_id);
                    builder::name(cx, ibui, SET, name, interface_namespace);
                }
                NameKind::Method => {
                    object::define_name(cx, iframe, GET, name, interface_namespace, slot_id);
                    builder::name(cx, ibui, GET, name, interface_namespace);

                    object::define_name(cx, iframe, EMPTY, name, interface_namespace, implied_id);
                    builder::name(cx, ibui, EMPTY, name, interface_namespace);
                }
                _ => {}
            }
        }
    }

    /// Collects into `interface_methods` the names each interface of the
    /// class declares in its own namespace, and opens the interface
    /// namespaces for definitions in the class.
    // java: FlowAnalyzer.java:6321 scanInterfaceMethods(Context, ClassDefinitionNode)
    pub(super) fn scan_interface_methods(&mut self, cx: &mut Cx, node: NodeId) {
        let cd = cx.ast.get::<ClassDefinition>(node);
        let iframe = cd.iframe.expect("asc: NPE: ClassDefinitionNode.iframe");
        let used_def_namespaces = cd.used_def_namespaces;

        let interfaces: Vec<ObjId> = InterfaceWalker::new(cx.sema, iframe, true).collect();

        if !interfaces.is_empty() {
            self.interface_methods = Some(Names::new());
        }

        for interface_iframe in interfaces {
            let ti = cx.sema.objects[interface_iframe]
                .ty
                .expect("asc: NPE: interface prototype without a type");
            let interface_cframe = cx.sema.type_infos[ti].get_type_value();

            // Add interface to used definition namespaces for this class.
            // (Otherwise, hasNamespaces will not find interface qualifiers.)
            cx.ast.ns_lists[used_def_namespaces].push(interface_cframe.obj());

            let interface_builder = builder_of(cx, interface_iframe);
            assert!(
                cx.sema.builders[interface_builder].as_instance().is_some(),
                "asc: ClassCastException: interface builder is not an InstanceBuilder"
            );

            // Copy any public names into iframe's interfaceMethodNames table
            let Some(names) = builder::get_names(cx.sema, interface_builder) else {
                continue;
            };
            let entries: Vec<_> = names.iter().copied().collect();
            // The interface type is the namespace of its methods.
            let interface_ns = NsId(interface_cframe.obj());
            for e in entries {
                if object::compare_to(cx.sema, cx.atoms, e.ns.obj(), interface_cframe.obj()) != 0 {
                    // public auto-magic only happens on methods in the interface namespace
                    continue;
                }

                // removeBuilderNames: `names.getType(i) != METHOD_NAMES`
                // (a Java assert).
                let methods = self
                    .interface_methods
                    .as_mut()
                    .expect("asc: interface_methods was just created");
                methods.put(cx.sema, e.name, interface_ns, e.kind, 0);
            }
        }
    }

    /// `declaredBy`'s type name, a dot and `name` (for an error message).
    // java: FlowAnalyzer.java:6390 getFullNameForInheritedSlot(Context, ObjectValue, String)
    pub(super) fn get_full_name_for_inherited_slot(
        &self,
        cx: &mut Cx,
        declared_by: ObjId,
        name: Atom,
    ) -> String {
        let ti = cx.sema.objects[declared_by]
            .ty
            .expect("asc: NPE: declaredBy without a type");
        let t = cx.sema.type_infos[ti].get_type_value();
        let q = cx.sema.type_data(t).qname.clone();
        let full = q.to_java_string(cx.sema, cx.atoms);
        format!("{}.{}", cx.atoms.str(full), cx.atoms.str(name))
    }
}
