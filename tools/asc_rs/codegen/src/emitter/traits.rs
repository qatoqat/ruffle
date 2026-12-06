// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ActionBlockEmitter.java (traits)
//!
//! Owner: WP I2. Traits (`addSlotTrait`, `addMethodTrait`, `FinishTraits`) and API versioning.
//!
//! ORDERING: mirrors ActionBlockEmitter.FinishTraits (the object's `Names`
//! in insertion order, `Builder.removeBuilderNames == true`) and the
//! `Qualifiers` order inside `addSlotTrait`/`addMethodTrait`; do not reorder.
//! Every trait is encoded into a fresh element pushed on `traits`
//! (`traits.push_back(allocBytes()); addBytesToTable(traits, TraitInfo(traits.back(), …))`,
//! where `addBytesToTable` never appends because the element is already in
//! the table).

use std::collections::BTreeSet;

use asc_abc::consts::{TRAIT_CLASS, TRAIT_CONST, TRAIT_FLAG_FINAL, TRAIT_FLAG_OVERRIDE};
use asc_abc::consts::{TRAIT_GETTER, TRAIT_METHOD, TRAIT_SETTER, TRAIT_VAR};
use asc_sema::Cx;
use asc_sema::api_versions;
use asc_sema::builder::{self, REMOVE_BUILDER_NAMES};
use asc_sema::cx::NO_POS;
use asc_sema::idx::{Atom, ObjId, SlotId};
use asc_sema::names::{NameKind, Qualifiers};
use asc_sema::namespace::NsId;
use asc_sema::object;
use asc_sema::slot::{SlotFlags, SlotKind};
use asc_sema::types;
use asc_syntax::token::TokenKind;

use super::AbcEmitter;
use crate::block::MnKey;
use crate::factory;

/// `GET_TOKEN`, `SET_TOKEN`, `EMPTY_TOKEN` as the Java `int` kinds.
const GET_TOKEN: i32 = TokenKind::Get as i32;
const SET_TOKEN: i32 = TokenKind::Set as i32;
const EMPTY_TOKEN: i32 = TokenKind::Empty as i32;

impl AbcEmitter {
    /// `-1` (after an internal error) for an unknown value.
    // java: ActionBlockEmitter.java:2421 getVersionFromOldMetadata(String)
    pub fn get_version_from_old_metadata(&mut self, cx: &mut Cx, s: Atom) -> i32 {
        match api_versions::get_version_from_old_metadata(cx.atoms.str(s)) {
            Some(v) => v,
            None => {
                let msg = format!(
                    "internal error: unrecognized value '{}' in 'Version' metadata",
                    cx.atoms.str(s)
                );
                cx.internal_error(NO_POS, &msg);
                -1
            }
        }
    }

    /// The API versions of a slot (ascending; `{0}` when unmarked). The
    /// pure part is [`api_versions::api_versions_of_slot`]; its internal
    /// errors are reported here, in Java order.
    // java: ActionBlockEmitter.java:2468 apiVersionsOfSlot(Slot, String, ObjectValue)
    pub fn api_versions_of_slot(
        &mut self,
        cx: &mut Cx,
        slot: SlotId,
        name: Atom,
        ns: NsId,
    ) -> BTreeSet<i32> {
        let _ = (name, ns);
        debug_assert!(self.doing_api_versioning, "asc: assert doingAPIVersioning");
        let metadata = cx.sema.slots[slot].aux().and_then(|a| a.metadata.clone());
        let r =
            api_versions::api_versions_of_slot(&cx.sema.metadata, cx.atoms, metadata.as_deref());
        for msg in &r.internal_errors {
            cx.internal_error(NO_POS, msg);
        }
        r.versions
    }

    /// The namespace (set) index of one trait name: a versioned namespace
    /// set with `-apiversioning`, else the namespace.
    // java: n/a — the `if (doingAPIVersioning) … else addNamespace(ns)` block shared by addSlotTrait (:2551) and addMethodTrait (:2785)
    fn trait_ns_index(&mut self, cx: &mut Cx, slot: SlotId, name: Atom, ns: NsId) -> i32 {
        if self.doing_api_versioning {
            let versions = self.api_versions_of_slot(cx, slot, name, ns);
            self.make_versioned_namespace_set(cx, ns, &versions)
        } else {
            self.add_namespace(cx, ns, -1)
        }
    }

    /// The multiname of a trait: a `Multiname` over the versioned set with
    /// `-apiversioning`, else a `QName`.
    // java: n/a — the qname_index block shared by addSlotTrait (:2588) and addMethodTrait (:2818)
    fn trait_name_index(&mut self, cx: &mut Cx, name: Atom, ns_index: i32) -> i32 {
        let name_index = self.add_utf8(cx, name) as u32;
        let key = if self.doing_api_versioning {
            MnKey::Multiname {
                name: name_index,
                nss: ns_index as u32,
                attr: false,
            }
        } else {
            MnKey::QName {
                name: name_index,
                ns: ns_index as u32,
                attr: false,
            }
        };
        self.ab.pools.mn.add(key) as i32
    }

    /// Var, const and class traits for `name` under the namespaces of
    /// `quals` (consecutive namespaces that alias the same slot share one
    /// trait).
    // java: ActionBlockEmitter.java:2510 addSlotTrait(ObjectValue, ObjectList, String, Qualifiers)
    pub fn add_slot_trait(
        &mut self,
        cx: &mut Cx,
        obj: ObjId,
        traits: &mut Vec<Vec<u8>>,
        name: Atom,
        quals: &Qualifiers,
    ) {
        let bui = cx.sema.objects[obj]
            .builder
            .expect("asc: NPE: addSlotTrait on an object without a builder");
        let var_offset = |cx: &Cx| cx.sema.builders[bui].c.var_offset;
        let slot_of = |cx: &mut Cx, index: i32| {
            object::get_slot(cx, obj, index).expect("asc: NPE: addSlotTrait on a missing slot")
        };

        let mut namespaces: Vec<i32> = Vec::with_capacity(quals.len());
        let mut prev_var_index;
        let mut var_index;
        let mut prev_slot: SlotId;

        let mut it = quals
            .iter()
            .map(|(ns, _)| ns)
            .collect::<Vec<_>>()
            .into_iter();
        let mut qual_it = it.next();

        while let Some(first) = qual_it {
            // accumulate namespaces for names that point to the same slot
            namespaces.clear(); // new multiname

            let mut ns = first;
            let mut slot_index = object::get_slot_index(cx, obj, GET_TOKEN, name, Some(ns));
            let mut slot = slot_of(cx, slot_index);
            var_index = cx.sema.slots[slot].get_var_index() + var_offset(cx) + 1; // zero is special

            if cx.sema.slots[slot].declared_by != Some(obj) {
                // if it is inherited, then skip it
                qual_it = it.next();
                continue;
            }

            // Get the api version the binding was introduced and mark the
            // namespace with that version.
            loop {
                // (Java's `ns == null` internal error cannot happen: a
                // Qualifiers key is never null.)
                let ns_index = self.trait_ns_index(cx, slot, name, ns);
                namespaces.push(ns_index);

                qual_it = it.next();
                let Some(next) = qual_it else {
                    break;
                };

                prev_var_index = var_index;
                prev_slot = slot;

                ns = next;
                slot_index = object::get_slot_index(cx, obj, GET_TOKEN, name, Some(ns));
                if slot_index <= 0 {
                    continue;
                }
                slot = slot_of(cx, slot_index);
                var_index = cx.sema.slots[slot].get_var_index() + var_offset(cx) + 1; // zero is special
                // (Java's `flags &= …` here are dead: slot traits have no flags.)

                if var_index < 0
                    || var_index != prev_var_index
                    || cx.sema.slots[slot].declared_by != cx.sema.slots[prev_slot].declared_by
                {
                    var_index = prev_var_index;
                    slot = prev_slot;
                    break; // not an alias of the previous name
                }
            }

            let ns_index = *namespaces
                .last()
                .expect("asc: a slot trait has a namespace");
            let qname_index = self.trait_name_index(cx, name, ns_index);

            // Using the last namespace, get the slot for the name
            let objval = cx.sema.slots[slot].get_initializer_value();
            let mut value_index = 0;
            let mut value_kind = 0;
            let kind;
            let info;
            let class_builder = objval
                .and_then(|o| cx.sema.objects[o].builder)
                .filter(|&b| cx.sema.builders[b].as_class().is_some());
            if let Some(cb) = class_builder {
                kind = TRAIT_CLASS;
                let classname = cx.sema.builders[cb]
                    .c
                    .classname
                    .clone()
                    .expect("asc: NPE: class builder without a classname");
                info = self.get_class_info(cx, &classname);
            } else {
                kind = if cx.sema.slots[slot].flags.contains(SlotFlags::CONST) {
                    TRAIT_CONST
                } else {
                    TRAIT_VAR
                };

                if let Some(objval) = objval {
                    value_index = self.get_value_index(cx, objval);
                    value_kind = self.get_value_kind(cx, objval);
                }

                let ti = cx.sema.slots[slot]
                    .ty
                    .expect("asc: NPE: slot.getType() is null in addSlotTrait");
                let type_name = types::ti_get_name_cx(cx, ti);
                info = self.add_class_name(cx, &type_name);
            }

            let meta_data_indices = self.add_metadata_for_slot(cx, slot);
            let id = if object::can_early_bind(cx.sema, obj) {
                var_index
            } else {
                0
            };
            let mut bytes = Vec::new();
            factory::trait_info(
                &mut bytes,
                qname_index,
                kind,
                id,
                info,
                value_index,
                value_kind as u8,
                &meta_data_indices,
            );
            traits.push(bytes);
        }
    }

    /// Method, getter and setter traits for `name` under the namespaces of
    /// `quals`. Constructors, inherited and internal accessor slots get no
    /// trait.
    // java: ActionBlockEmitter.java:2728 addMethodTrait(int, ObjectValue, ObjectList, String, Qualifiers)
    pub fn add_method_trait(
        &mut self,
        cx: &mut Cx,
        kind: i32,
        obj: ObjId,
        traits: &mut Vec<Vec<u8>>,
        name: Atom,
        quals: &Qualifiers,
    ) {
        if cx.atoms.str(name) == "$construct" {
            return; // ISSUE: experiment. don't define traits for constructors
        }

        let mut namespaces: Vec<i32> = Vec::with_capacity(quals.len());

        let is_interface = cx.sema.objects[obj]
            .ty
            .is_some_and(|t| types::ti_is_interface(cx.sema, t));

        for ns in quals.iter().map(|(ns, _)| ns).collect::<Vec<_>>() {
            let slot_kind = if kind == TRAIT_SETTER {
                SET_TOKEN
            } else {
                GET_TOKEN
            };

            let slot_index = object::get_slot_index(cx, obj, slot_kind, name, Some(ns));
            let mut slot = object::get_slot(cx, obj, slot_index);

            if kind == TRAIT_METHOD {
                let implicit_index = object::get_implicit_index(cx, obj, slot_index, EMPTY_TOKEN);
                slot = object::get_slot(cx, obj, implicit_index);
            }

            // this happens with internal accessors, that are not traits
            let Some(slot) = slot else {
                continue;
            };
            let s = &cx.sema.slots[slot];
            if s.declared_by != Some(obj) || s.get_method_name() == Atom::EMPTY {
                continue;
            }

            let slot_value = s.get_value().and_then(|v| v.as_obj());
            let meta_data = s.aux().and_then(|a| a.metadata.clone());

            // If a name is interface-qualified, emit the trait only if the
            // traits are for an interface definition. In a class, the VM will
            // automatically add the interface-qualified traits when it sees
            // the public method definition.
            if !is_interface && object::is_interface(cx.sema, ns.obj()) {
                continue;
            }

            let s = &cx.sema.slots[slot];
            let is_override = s.flags.contains(SlotFlags::OVERRIDE);

            let mut flags = 0; // final/virtual & 1, override/new & 2
            if s.flags.contains(SlotFlags::FINAL) {
                flags |= TRAIT_FLAG_FINAL;
            }
            if is_override {
                flags |= TRAIT_FLAG_OVERRIDE;
            }

            let ns_index = self.trait_ns_index(cx, slot, name, ns);
            namespaces.push(ns_index);

            let method_info;
            let mut method_id = cx.sema.slots[slot].get_method_id();
            if method_id >= 0 {
                // method
                let method_name = cx.sema.slots[slot].get_method_name();
                method_info = self.get_method_info(cx, method_name);
            } else if let Some(v) = slot_value.filter(|&v| cx.sema.objects[v].method_info >= 0) {
                // function
                method_info = cx.sema.objects[v].method_info;
            } else {
                cx.internal_error(NO_POS, "internal error");
                continue;
            }

            let ns_index = *namespaces
                .last()
                .expect("asc: a method trait has a namespace");
            let qname_index = self.trait_name_index(cx, name, ns_index);

            let meta_data_indices = self.add_metadata(cx, meta_data.as_deref().unwrap_or_default());

            if method_info >= 0 {
                // ISSUE: normalize -1 to 0. refactor to make rest of compiler use 0
                method_id = method_id.max(0);
                let id = if object::can_early_bind(cx.sema, obj) {
                    method_id
                } else {
                    0
                };
                let mut bytes = Vec::new();
                factory::trait_info(
                    &mut bytes,
                    qname_index,
                    kind,
                    id,
                    method_info,
                    flags,
                    0,
                    &meta_data_indices,
                );
                traits.push(bytes);
            } else {
                cx.internal_error(NO_POS, "internal error: invalid method info");
            }
        }
    }

    /// The traits of `obj`: one per name of its builder's object, in `Names`
    /// insertion order, skipping inherited slots, removed names and loop
    /// labels.
    // java: ActionBlockEmitter.java:2872 FinishTraits(ObjectValue, ObjectList)
    pub fn finish_traits(&mut self, cx: &mut Cx, obj: ObjId, traits: &mut Vec<Vec<u8>>) {
        let bui = cx.sema.objects[obj]
            .builder
            .expect("asc: NPE: FinishTraits on an object without a builder");
        if builder::get_names(cx.sema, bui).is_none() {
            return;
        }
        // The `else` branch (Names.entrySet per VAR/METHOD/GET/SET kind) is
        // dead: `Builder.removeBuilderNames` is the constant `true`
        // (PORTING.md §5).
        const _: () = assert!(REMOVE_BUILDER_NAMES);

        // addSlotTraits/addMethodTraits ignore the value of the Qualifier
        let mut q = Qualifiers::new();
        let mut i = 0;
        // ORDERING: `names.hasNext(i)` re-reads the size each step.
        while let Some(e) = builder::get_names(cx.sema, bui).and_then(|n| n.entries.get(i).copied())
        {
            i += 1;
            q.clear();
            let slot_id = e.slot;
            let name = e.name;
            q.put(cx.sema, cx.atoms, e.ns, 0);

            if slot_id < 1 {
                continue;
            }

            let s = object::get_slot(cx, obj, slot_id);

            let Some(s) = s.filter(|_| e.ns != cx.sema.b.loop_label_namespace) else {
                continue;
            };

            if cx.sema.slots[s].declared_by != Some(obj) {
                continue;
            }

            let is_method_slot = matches!(cx.sema.slots[s].kind, SlotKind::Method { .. });
            if !is_method_slot && e.kind != NameKind::Set {
                self.add_slot_trait(cx, obj, traits, name, &q);
            }

            if is_method_slot {
                let mut method_kind = TRAIT_METHOD;
                if cx.sema.slots[s].is_getter() {
                    method_kind = TRAIT_GETTER;
                }
                if e.kind == NameKind::Set {
                    method_kind = TRAIT_SETTER;
                }
                self.add_method_trait(cx, method_kind, obj, traits, name, &q);
            }
        }
    }

    // java: ActionBlockEmitter.java:8527 apiVersioning()
    pub fn api_versioning(&mut self) {
        self.doing_api_versioning = true;
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use asc_sema::builder::{Builder, BuilderKind, GlobalB};
    use asc_sema::idx::FileId;
    use asc_sema::metadata::{MetaData, MetaValue};
    use asc_sema::session::{Options, Session};

    use super::*;

    fn session() -> (Session, FileId) {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("t.as"));
        (sess, f)
    }

    /// A plain object with a (global) builder that built it.
    fn built_object(cx: &mut Cx) -> ObjId {
        let ob = object::new_plain(cx.sema);
        let mut b = Builder::new(BuilderKind::Global(GlobalB::default()));
        b.c.object_value = Some(ob);
        let bui = cx.sema.new_builder(b);
        cx.sema.objects[ob].builder = Some(bui);
        ob
    }

    /// `var name:int` on `ob` (GET and SET names, like `Builder.Variable`).
    fn define_var(cx: &mut Cx, ob: ObjId, name: &str, ns: NsId) -> SlotId {
        let int = cx.int_type();
        let id = object::add_variable_slot(cx, ob, Some(int), 0);
        let name = cx.atoms.intern(name);
        object::define_name(cx, ob, GET_TOKEN, name, ns, id);
        object::define_name(cx, ob, SET_TOKEN, name, ns, id);
        object::get_slot(cx, ob, id).unwrap()
    }

    #[test]
    fn var_trait_from_the_get_name_only() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let ob = built_object(&mut cx);
        let public = cx.public_namespace();
        define_var(&mut cx, ob, "x", public);

        let mut traits = Vec::new();
        em.finish_traits(&mut cx, ob, &mut traits);
        // One trait (the SET name is skipped): QName mn1, var, slot 1
        // (var_index 0 + var_offset 0 + 1), type mn2 (int), no value.
        assert_eq!(traits, vec![vec![1, TRAIT_VAR as u8, 1, 2, 0]]);
        let utf8: Vec<&[u8]> = em.ab.pools.utf8.iter().map(|b| &b[..]).collect();
        assert_eq!(utf8, [&b""[..], b"x", b"int"]);
        assert_eq!(
            em.ab.pools.mn.iter().cloned().collect::<Vec<_>>(),
            [
                MnKey::QName {
                    name: 2,
                    ns: 1,
                    attr: false
                },
                MnKey::QName {
                    name: 3,
                    ns: 1,
                    attr: false
                },
            ]
        );
    }

    #[test]
    fn inherited_removed_and_loop_label_names_have_no_trait() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let ob = built_object(&mut cx);
        let public = cx.public_namespace();
        // Declared by another object.
        let s = define_var(&mut cx, ob, "inherited", public);
        let other = object::new_plain(cx.sema);
        cx.sema.slots[s].declared_by = Some(other);
        // Removed (slot -1).
        define_var(&mut cx, ob, "removed", public);
        let removed = cx.atoms.intern("removed");
        object::remove_name(&mut cx, ob, GET_TOKEN, removed, public);
        // A loop label.
        let ll = cx.sema.b.loop_label_namespace;
        define_var(&mut cx, ob, "label", ll);

        let mut traits = Vec::new();
        em.finish_traits(&mut cx, ob, &mut traits);
        assert!(traits.is_empty());
    }

    #[test]
    fn method_trait_uses_disp_id_method_info_and_flags() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let ob = built_object(&mut cx);
        let public = cx.public_namespace();
        let id = object::add_method_slot(&mut cx, ob, None);
        let s = object::get_slot(&mut cx, ob, id).unwrap();
        let (fname, iname) = (cx.atoms.intern("f"), cx.atoms.intern("f$internal"));
        cx.sema.slots[s].set_getter(false);
        cx.sema.slots[s].set_method_id(3);
        cx.sema.slots[s].set_method_name(iname);
        cx.sema.slots[s].flags.insert(SlotFlags::FINAL);
        object::define_name(&mut cx, ob, GET_TOKEN, fname, public, id);

        let mut traits = Vec::new();
        em.finish_traits(&mut cx, ob, &mut traits);
        // tag = method | (final|override) << 4, disp id 3, method_info 0.
        let tag = (TRAIT_METHOD | ((TRAIT_FLAG_FINAL | TRAIT_FLAG_OVERRIDE) << 4)) as u8;
        assert_eq!(traits, vec![vec![1, tag, 3, 0]]);
        assert_eq!(cx.sema.units[em.unit].method_infos, [iname]);
        assert_eq!(em.ab.methods.len(), 1);
    }

    #[test]
    fn constructors_and_unnamed_methods_have_no_trait() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let ob = built_object(&mut cx);
        let public = cx.public_namespace();
        let construct = cx.atoms.intern("$construct");
        let mut q = Qualifiers::new();
        q.put(cx.sema, cx.atoms, public, 0);
        let mut traits = Vec::new();
        em.add_method_trait(&mut cx, TRAIT_METHOD, ob, &mut traits, construct, &q);
        // A method slot without a method name (an internal accessor).
        let id = object::add_method_slot(&mut cx, ob, None);
        let g = cx.atoms.intern("g");
        object::define_name(&mut cx, ob, GET_TOKEN, g, public, id);
        em.finish_traits(&mut cx, ob, &mut traits);
        assert!(traits.is_empty());
        assert!(em.ab.pools.utf8.is_empty());
    }

    #[test]
    fn slot_metadata_is_written_once_per_key() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let ob = built_object(&mut cx);
        let public = cx.public_namespace();
        let (id, k, v) = (
            cx.atoms.intern("Ruffle"),
            cx.atoms.intern("k"),
            cx.atoms.intern("v"),
        );
        let md = cx.sema.metadata.push(MetaData {
            id: Some(id),
            values: Some(vec![MetaValue::KeyValue { key: k, obj: v }]),
        });
        for name in ["a", "b"] {
            let s = define_var(&mut cx, ob, name, public);
            cx.sema.slots[s].add_metadata(Some(md));
        }
        let mut traits = Vec::new();
        em.finish_traits(&mut cx, ob, &mut traits);
        assert_eq!(traits.len(), 2);
        // Both traits point at metadata 0: tag has the metadata flag, then
        // count 1, index 0.
        for t in &traits {
            assert_eq!(
                t[1],
                (TRAIT_VAR | (asc_abc::consts::TRAIT_FLAG_METADATA << 4)) as u8
            );
            assert_eq!(&t[t.len() - 2..], [1, 0]);
        }
        // name "Ruffle", one pair k=v: utf8 indices after "", "a".
        assert_eq!(em.ab.metadata.len(), 1);
        let utf8: Vec<&[u8]> = em.ab.pools.utf8.iter().map(|b| &b[..]).collect();
        assert_eq!(utf8, [&b""[..], b"a", b"int", b"Ruffle", b"k", b"v", b"b"]);
        assert_eq!(em.ab.metadata[0], [4, 1, 5, 6]);
        let key = cx.atoms.intern("Rufflekv");
        assert_eq!(cx.sema.units[em.unit].metadata_infos, [key]);
    }

    #[test]
    fn api_versioning_marks_traits_with_a_versioned_multiname() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        em.api_versioning();
        let ob = built_object(&mut cx);
        let pkg = cx.sema.new_namespace(asc_sema::namespace::NsKind::Public);
        object::set_package(cx.sema, pkg.obj(), true);
        let (api, v1, v2) = (
            cx.atoms.intern("API"),
            cx.atoms.intern("662"),
            cx.atoms.intern("661"),
        );
        let md = cx.sema.metadata.push(MetaData {
            id: Some(api),
            values: Some(vec![MetaValue::Keyless(v1), MetaValue::Keyless(v2)]),
        });
        let s = define_var(&mut cx, ob, "x", pkg);
        cx.sema.slots[s].add_metadata(Some(md));
        let x = cx.atoms.intern("x");
        let versions = em.api_versions_of_slot(&mut cx, s, x, pkg);
        assert_eq!(versions.into_iter().collect::<Vec<_>>(), [661, 662]);

        let mut traits = Vec::new();
        em.finish_traits(&mut cx, ob, &mut traits);
        assert_eq!(traits.len(), 1);
        // The trait name is a Multiname over the versioned namespace set.
        let mn: Vec<MnKey> = em.ab.pools.mn.iter().cloned().collect();
        assert!(matches!(
            mn[0],
            MnKey::Multiname {
                nss: 1,
                attr: false,
                ..
            }
        ));
        assert_eq!(em.ab.pools.nss.len(), 1);
        assert_eq!(em.ab.pools.nss.iter().next().unwrap().len(), 2);
    }

    #[test]
    fn old_version_metadata_maps_to_api_versions() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let air = cx.atoms.intern("air1.5");
        assert_eq!(em.get_version_from_old_metadata(&mut cx, air), 663);
        let bad = cx.atoms.intern("11");
        assert_eq!(em.get_version_from_old_metadata(&mut cx, bad), -1);
        assert_eq!(cx.error_count(), 1);
    }
}
