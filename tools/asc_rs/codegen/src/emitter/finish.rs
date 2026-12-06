// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ActionBlockEmitter.java (finish)
//!
//! Owner: WP I1/I2. Classes, programs (scripts) and the final `emit`.
//! I1: `emit`, `reorderMainScript`; I2: `StartClass`, `FinishClass`,
//! `StartProgram`, `FinishProgram`.

#[allow(unused_imports)]
use std::collections::BTreeSet;

#[allow(unused_imports)]
use asc_sema::Cx;
#[allow(unused_imports)]
use asc_sema::idx::{Atom, MetaId, ObjId, SlotId, TypeInfoId};
#[allow(unused_imports)]
use asc_sema::metadata::MetaValue;
#[allow(unused_imports)]
use asc_sema::names::Qualifiers;
#[allow(unused_imports)]
use asc_sema::namespace::NsId;
#[allow(unused_imports)]
use asc_sema::numeric::{NumberConstant, NumberUsage};
#[allow(unused_imports)]
use asc_sema::types::TypeId;
#[allow(unused_imports)]
use asc_sema::value::QName;

use super::AbcEmitter;

impl AbcEmitter {
    // java: ActionBlockEmitter.java:665 StartClass(String)
    pub fn start_class(&mut self, cx: &mut Cx, filename: Atom) {
        let _ = (cx, filename);
        self.show_line_number();
    }
    /// Writes the instance and class infos of the class `name` (owner: I2).
    /// The scope chain ends with the class object (unless `is_interface`)
    /// and the instance prototype.
    ///
    /// ORDERING: mirrors ActionBlockEmitter.FinishClass (static traits,
    /// interface names, instance traits, class names, iinit, class info,
    /// protected namespace, cinit); do not reorder.
    // java: ActionBlockEmitter.java:675 FinishClass(Context, QName, QName, boolean, boolean, boolean, boolean)
    pub fn finish_class(
        &mut self,
        cx: &mut Cx,
        name: &QName,
        basename: Option<&QName>,
        is_dynamic: bool,
        is_final: bool,
        is_interface: bool,
        is_nullable: bool,
    ) {
        use asc_abc::consts::{
            CLASS_FLAG_FINAL, CLASS_FLAG_INTERFACE, CLASS_FLAG_NON_NULLABLE, CLASS_FLAG_PROTECTED,
            CLASS_FLAG_SEALED,
        };
        use asc_syntax::token::TokenKind;

        let mut static_traits: Vec<Vec<u8>> = Vec::new();
        let mut instance_traits: Vec<Vec<u8>> = Vec::new();
        let mut interfaces: Vec<i32> = Vec::new();
        let scope_depth = cx.get_scopes().len() as i32;

        let mut protected_namespace = None;

        // Iterate through the members of the class and define the traits

        if !is_interface {
            // Class traits
            let obj = cx.scope_at(scope_depth - 2);
            let bui = cx.sema.objects[obj]
                .builder
                .expect("asc: NPE: class object without a builder in FinishClass");
            protected_namespace = cx.sema.builders[bui]
                .as_class()
                .expect("asc: ClassCastException: FinishClass on a non-ClassBuilder")
                .protected_namespace;

            self.finish_traits(cx, obj, &mut static_traits);
        }

        {
            // Instance vars
            let obj = cx.scope_at(scope_depth - 1);
            let interface_refs = cx.sema.objects[obj]
                .builder
                .and_then(|b| cx.sema.builders[b].as_instance())
                .expect("asc: NPE: FinishClass on a non-InstanceBuilder")
                .interface_refs
                .clone();

            // interfaces can implement other interfaces, must express this in abc
            for r in interface_refs {
                let ref_name = cx.sema.refs[r].name;
                let nss = cx.sema.ns_sets.get(cx.sema.refs[r].namespaces).to_vec();
                interfaces.push(self.make_multiname(cx, ref_name, &nss));
            }

            self.finish_traits(cx, obj, &mut instance_traits);
        }

        // Make a multiname
        let qname_index = self.add_class_name(cx, name);
        let base_index = match basename {
            None => 0,
            Some(b) => self.add_class_name(cx, b),
        };

        let iinit_info = {
            let obj = cx.scope();
            let construct = cx.atoms.intern("$construct");
            let public = cx.public_namespace();
            let slot_id = asc_sema::object::get_slot_index(
                cx,
                obj,
                TokenKind::Get as i32,
                construct,
                Some(public),
            );
            let slot_id =
                asc_sema::object::get_implicit_index(cx, obj, slot_id, TokenKind::Empty as i32);
            let slot = asc_sema::object::get_slot(cx, obj, slot_id)
                .expect("asc: NPE: class without a $construct slot in FinishClass");
            let method_name = cx.sema.slots[slot].get_method_name();
            self.get_method_info(cx, method_name)
        };

        let class_info = self.get_class_info(cx, name);

        let mut flags = 0;
        if !is_dynamic {
            flags |= CLASS_FLAG_SEALED;
        }
        if is_final {
            flags |= CLASS_FLAG_FINAL;
        }
        if is_interface {
            flags |= CLASS_FLAG_INTERFACE;
        }
        if !is_nullable {
            flags |= CLASS_FLAG_NON_NULLABLE;
        }

        let protected_index = match protected_namespace {
            Some(ns) => self.add_namespace(cx, ns, -1),
            None => 0,
        };
        if protected_index != 0 {
            flags |= CLASS_FLAG_PROTECTED;
        }

        // Encoded in place into the entry GetClassInfo allocated (Java's
        // `addBytesToTable(ab.instances, InstanceInfo(ab.instances.at(i), …))`).
        crate::factory::instance_info(
            &mut self.ab.instances[class_info as usize],
            qname_index,
            base_index,
            flags,
            protected_index,
            interfaces.len() as i32,
            &interfaces,
            iinit_info,
            &instance_traits,
            class_info,
        );

        let cinit_name = {
            let full = name.to_java_string(cx.sema, cx.atoms);
            let mut s = asc_sema::jvm::Wtf8Buf::new();
            s.push_wtf8(cx.atoms.wtf8(full));
            s.push_str("$cinit");
            cx.atoms.intern_wtf8(&s)
        };
        let cinit_info = self.get_method_info(cx, cinit_name);
        crate::factory::class_info(
            &mut self.ab.classes[class_info as usize],
            cinit_info,
            &static_traits,
            class_info,
        );

        // (The `const int abcclass_<name> = <index>;` line goes to the `.h`
        // output, which is not ported.)
        if class_info >= self.native_class_count {
            self.native_class_count = class_info + 1;
        }

        self.show_line_number();
    }
    // java: ActionBlockEmitter.java:779 StartProgram(String)
    pub fn start_program(&mut self, cx: &mut Cx, name: Atom) {
        let _ = cx;
        self.modulename = Some(name);
    }
    /// The whole ABC file. Each constant pool count is `size + 1` (entry 0
    /// is implicit), or 0 for an empty pool; the typed pool keys are encoded
    /// here, in pool order (`crate::block`).
    // java: ActionBlockEmitter.java:790 emit(ByteList)
    pub fn emit(&mut self) -> Vec<u8> {
        use crate::factory;

        // java: n/a — the encoded `ObjectList<ByteList>` of a typed pool
        fn encode_all<'a, K: 'a>(
            pool: impl Iterator<Item = &'a K>,
            enc: impl Fn(&mut Vec<u8>, &K),
        ) -> Vec<Vec<u8>> {
            pool.map(|k| {
                let mut b = Vec::new();
                enc(&mut b, k);
                b
            })
            .collect()
        }
        // java: n/a — `(pool.size() == 0 ? 0 : pool.size() + 1)`
        fn pool_count(n: usize) -> i32 {
            if n == 0 { 0 } else { n as i32 + 1 }
        }

        let ab = &self.ab;
        let p = &ab.pools;
        let int_pool = encode_all(p.int.iter(), |b, &v| factory::constant_integer_info(b, v));
        let uint_pool = encode_all(p.uint.iter(), |b, &v| {
            factory::constant_uint_info(b, i64::from(v))
        });
        let double_pool = encode_all(p.double.iter(), |b, &bits| {
            factory::constant_double_info(b, f64::from_bits(bits))
        });
        let decimal_pool = encode_all(p.decimal.iter(), |b, d| b.extend_from_slice(d));
        let utf8_pool = encode_all(p.utf8.iter(), |b, s| factory::constant_utf8_info(b, s));
        let mn_pool = encode_all(p.mn.iter(), |b, k| k.encode(b));
        let nss_pool = encode_all(p.nss.iter(), |b, s| factory::constant_namespace_set(b, s));
        let ns_pool = encode_all(p.ns.iter(), |b, k| k.encode(b));
        let bodies: Vec<Vec<u8>> = ab.bodies.iter().map(|b| b.to_vec()).collect();

        let mut bytes = Vec::new();
        factory::action_block(
            &mut bytes,
            ab.minor_version,
            ab.major_version,
            pool_count(int_pool.len()),
            &int_pool,
            pool_count(uint_pool.len()),
            &uint_pool,
            pool_count(double_pool.len()),
            &double_pool,
            pool_count(decimal_pool.len()),
            &decimal_pool,
            pool_count(utf8_pool.len()),
            &utf8_pool,
            pool_count(mn_pool.len()),
            &mn_pool,
            pool_count(nss_pool.len()),
            &nss_pool,
            pool_count(ns_pool.len()),
            &ns_pool,
            ab.methods.len() as i32,
            &ab.methods,
            ab.metadata.len() as i32,
            &ab.metadata,
            ab.classes.len() as i32,
            &ab.instances,
            &ab.classes,
            ab.scripts.len() as i32,
            &ab.scripts,
            bodies.len() as i32,
            &bodies,
        );
        bytes
    }
    // java: ActionBlockEmitter.java:2837 FinishProgram(Context, String, int)
    pub fn finish_program(&mut self, cx: &mut Cx, name: Atom, init_info: i32) {
        // Owner: I2. The script traits are the innermost scope's.
        let obj = cx.scope();
        let mut traits: Vec<Vec<u8>> = Vec::new();

        self.finish_traits(cx, obj, &mut traits);

        let package_info = self.get_package_info(cx, name, false);

        // Encoded in place into the entry GetPackageInfo allocated.
        crate::factory::script_info(
            &mut self.ab.scripts[package_info as usize],
            init_info,
            &traits,
            package_info,
        );
        // (The commented-out `abcpackage_` header output is not ported.)
    }
    /// `-builtin`: the first script (and its package info) moves to the end,
    /// so the main script is the last one. Java's `remove(0)` throws on an
    /// empty list.
    // java: ActionBlockEmitter.java:8531 reorderMainScript()
    pub fn reorder_main_script(&mut self) {
        assert!(
            !self.ab.scripts.is_empty() && !self.package_infos.is_empty(),
            "asc: reorderMainScript without scripts (IndexOutOfBoundsException)"
        );
        let first = self.ab.scripts.remove(0);
        self.ab.scripts.push(first);
        let first = self.package_infos.remove(0);
        self.package_infos.push(first);
    }
}
