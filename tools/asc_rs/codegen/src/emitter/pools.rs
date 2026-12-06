// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ActionBlockEmitter.java (pools)
//!
//! Owner: WP I1. Constant-pool helpers: namespaces, namespace sets,
//! multinames, value indices.
//!
//! ORDERING: mirrors ActionBlockEmitter.addClassName/addNamespace/
//! makeNamespaceSet/makeMultiname/getValueIndex; every `add*Constant` call
//! appends a pool entry on first use, so the call order below is the pool
//! order of the unoptimized output (DESIGN.md §2.12); do not reorder.

use std::collections::BTreeSet;

use asc_abc::consts::{
    CONSTANT_DOUBLE, CONSTANT_FALSE, CONSTANT_INTEGER, CONSTANT_NAMESPACE, CONSTANT_NULL,
    CONSTANT_PACKAGEINTERNALNS, CONSTANT_PACKAGENAMESPACE, CONSTANT_PRIVATENAMESPACE,
    CONSTANT_PROTECTEDNAMESPACE, CONSTANT_STATICPROTECTEDNS, CONSTANT_TRUE, CONSTANT_UINTEGER,
    CONSTANT_UTF8,
};
use asc_abc::jvm::Wtf8Buf;
use asc_sema::Cx;
use asc_sema::cx::NO_POS;
use asc_sema::features::TARGET_AVM1;
use asc_sema::idx::{Atom, ObjId};
use asc_sema::namespace::{NsId, NsKind};
use asc_sema::numeric::{NumberConstantExt, get_value_of_number_literal};
use asc_sema::object;
use asc_sema::types::TypeId;
use asc_sema::value::QName;

use super::AbcEmitter;
use crate::block::{MnKey, NsKey};
use crate::factory;

impl AbcEmitter {
    /// `ab.addUtf8Constant(bytecodeFactory.ConstantUtf8Info(s))`: the
    /// 1-based utf8 pool index of `s` (its `getBytes("UTF8")` bytes).
    // java: n/a — the `ab.addUtf8Constant(bytecodeFactory.ConstantUtf8Info(s))` idiom (ActionBlockEmitter.java:187 + ByteCodeFactory.java:374)
    pub fn add_utf8(&mut self, cx: &Cx, s: Atom) -> i32 {
        self.ab.pools.utf8.add(factory::utf8_key(cx.atoms.wtf8(s))) as i32
    }

    /// `0` for `*`; else the QName multiname of `name` (and, for a
    /// `ParameterizedName`, the TypeName over it, after the parameters).
    // java: ActionBlockEmitter.java:485 addClassName(QName)
    pub fn add_class_name(&mut self, cx: &mut Cx, name: &QName) -> i32 {
        // (`name == null` is the caller's `Option`.)
        let s = name.to_java_string(cx.sema, cx.atoms);
        if cx.atoms.wtf8(s).as_bytes() == b"*" {
            return 0;
        }
        let classname_string = name.name;

        // Java's `addNamespace(null)` throws from `markURI` (`ns.name`).
        let ns = name
            .ns
            .expect("asc: addClassName of a QName without a namespace (NPE)");
        let namespace_index = self.add_namespace(cx, ns, -1);

        let name_index = self.add_utf8(cx, classname_string);
        let mut qname_index = self.ab.pools.mn.add(MnKey::QName {
            name: name_index as u32,
            ns: namespace_index as u32,
            attr: false,
        }) as i32;

        if let Some(type_params) = &name.type_params {
            let mut params = Vec::with_capacity(type_params.len());
            for p in type_params.iter() {
                params.push(self.add_class_name(cx, p) as u32);
            }
            qname_index = self.ab.pools.mn.add(MnKey::TypeName {
                base: qname_index as u32,
                params: params.into_boxed_slice(),
            }) as i32;
        }

        qname_index
    }

    /// The URI of `ns` as written to the pool: with `-apiversioning`, a
    /// versioned namespace gets the version mark `(char)(0xE000 + v)`.
    // java: ActionBlockEmitter.java:531 markURI(ObjectValue, int)
    pub fn mark_uri(&mut self, cx: &mut Cx, ns: NsId, v: i32) -> Atom {
        if v < 0 || !self.is_versioned_namespace(cx, ns) {
            return cx.sema.ns_name(ns);
        }
        debug_assert!(
            self.doing_api_versioning,
            "asc: markURI without apiVersioning()"
        );
        let mut uri = Wtf8Buf::new();
        uri.push_wtf8(cx.atoms.wtf8(cx.sema.ns_name(ns)));
        // `(char)(0xE000+v)`: a Java char keeps the low 16 bits.
        uri.push_code_unit((0xE000 + v) as u16);
        cx.atoms.intern_wtf8(&uri)
    }

    /// Only public (and other non-private, non-protected, non-internal,
    /// non-explicit) package namespaces are versioned.
    // java: ActionBlockEmitter.java:555 isVersionedNamespace(ObjectValue)
    pub fn is_versioned_namespace(&mut self, cx: &mut Cx, ns: NsId) -> bool {
        match cx.sema.ns_kind(ns) {
            NsKind::Private
            | NsKind::Protected
            | NsKind::StaticProtected
            | NsKind::Internal
            | NsKind::Explicit => {}
            _ => {
                if object::is_package(cx.sema, ns.obj()) {
                    return true;
                }
            }
        }
        false
    }

    /// `0` for the any-namespace (`*`); else the namespace pool index (the
    /// URI's utf8 entry is added first). `v` is the API version (`-1`: none).
    /// The write-only `nsConstants` map is not ported (PORTING.md §1 #34).
    // java: ActionBlockEmitter.java:574 addNamespace(ObjectValue, int) + :527
    pub fn add_namespace(&mut self, cx: &mut Cx, ns: NsId, v: i32) -> i32 {
        if ns == cx.any_namespace() {
            return 0;
        }
        let uri = self.mark_uri(cx, ns, v);
        let namespace_name_index = self.add_utf8(cx, uri) as u32;
        let kind = if object::is_package(cx.sema, ns.obj()) {
            CONSTANT_PACKAGENAMESPACE
        } else {
            match cx.sema.ns_kind(ns) {
                NsKind::Internal => CONSTANT_PACKAGEINTERNALNS,
                NsKind::Private => CONSTANT_PRIVATENAMESPACE,
                NsKind::Protected => CONSTANT_PROTECTEDNAMESPACE,
                NsKind::StaticProtected => CONSTANT_STATICPROTECTEDNS,
                _ => CONSTANT_NAMESPACE,
            }
        };
        self.ab.pools.ns.add(NsKey {
            kind,
            name: namespace_name_index,
        }) as i32
    }

    /// The namespace-set pool index of `namespaces`: each namespace is added
    /// in list order, the set is written in ascending index order
    /// (`TreeSet<Integer>`). (Java's `null`-element internal error cannot
    /// occur: the slice holds ids.)
    // java: ActionBlockEmitter.java:613 makeNamespaceSet(ObjectList)
    pub fn make_namespace_set(&mut self, cx: &mut Cx, namespaces: &[NsId]) -> i32 {
        let mut namespace_set = BTreeSet::new();
        for &ns in namespaces {
            let ns_index = self.add_namespace(cx, ns, -1);
            namespace_set.insert(ns_index as u32);
        }
        self.add_ns_set(namespace_set)
    }

    /// One namespace in each of `versions` (ascending), as a namespace set.
    // java: ActionBlockEmitter.java:632 makeVersionedNamespaceSet(ObjectValue, TreeSet)
    pub fn make_versioned_namespace_set(
        &mut self,
        cx: &mut Cx,
        ns: NsId,
        versions: &BTreeSet<i32>,
    ) -> i32 {
        let mut namespace_set = BTreeSet::new();
        if versions.is_empty() {
            // Java still adds the (empty) set below.
            cx.internal_error(NO_POS, "internal error: empty versions set");
        } else {
            for &v in versions {
                let ns_index = self.add_namespace(cx, ns, v);
                namespace_set.insert(ns_index as u32);
            }
        }
        self.add_ns_set(namespace_set)
    }

    // java: n/a — `ab.addNsSetConstant(bytecodeFactory.ConstantNamespaceSet(set))` (ActionBlockEmitter.java:244 + ByteCodeFactory.java:268)
    fn add_ns_set(&mut self, set: BTreeSet<u32>) -> i32 {
        self.ab
            .pools
            .nss
            .add(set.into_iter().collect::<Box<[u32]>>()) as i32
    }

    /// A `CONSTANT_Multiname` of `name` in the set of `namespaces` (the
    /// name's utf8 entry first, then the set).
    // java: ActionBlockEmitter.java:656 makeMultiname(String, ObjectList)
    pub fn make_multiname(&mut self, cx: &mut Cx, name: Atom, namespaces: &[NsId]) -> i32 {
        let name_index = self.add_utf8(cx, name);
        let namespaces_set = self.make_namespace_set(cx, namespaces);
        self.ab.pools.mn.add(MnKey::Multiname {
            name: name_index as u32,
            nss: namespaces_set as u32,
            attr: false,
        }) as i32
    }

    /// The `value_index` of a trait or optional parameter whose default is
    /// the constant `obj` (its kind is [`Self::get_value_kind`]).
    // java: ActionBlockEmitter.java:826 getValueIndex(ObjectValue)
    pub fn get_value_index(&mut self, cx: &mut Cx, obj: ObjId) -> i32 {
        let mut value_index = 0;
        let value = object::get_value(cx.sema, obj);
        let default_value_type = default_value_type(cx, obj);
        let number_usage = cx.sema.objects[obj]
            .number_usage
            .map(|u| cx.sema.number_usages[u]);
        // TODO (Java): this should probably deal with non-nullable object types
        if default_value_type == Some(cx.boolean_type()) {
            // The index doesn't matter, as long as it is non 0: the kind
            // byte carries the value.
            value_index = i32::from(if cx.atoms.str(value) == "true" {
                CONSTANT_TRUE
            } else {
                CONSTANT_FALSE
            });
        } else if default_value_type == Some(cx.string_type()) {
            value_index = self.add_utf8(cx, value);
        } else if default_value_type == Some(cx.int_type()) {
            let mut ty = None;
            let v = get_value_of_number_literal(cx, value, &mut ty, number_usage).int_value();
            value_index = self.ab.pools.int.add(v) as i32;
        } else if default_value_type == Some(cx.double_type())
            // QUIRK: `abcVersion(TARGET_AVM1)` is `abc_version >= 0`, always
            // true, so uint defaults go to the double pool.
            || (cx.abc_version(TARGET_AVM1) && default_value_type == Some(cx.uint_type()))
        {
            let mut ty = None;
            let v = get_value_of_number_literal(cx, value, &mut ty, number_usage).double_value();
            value_index = self.ab.pools.double.add(factory::double_key(v)) as i32;
        } else if default_value_type == Some(cx.uint_type()) {
            let mut ty = None;
            let v = get_value_of_number_literal(cx, value, &mut ty, number_usage).uint_value();
            // `Int(bytes, long)` of a uintValue() encodes the same bytes as
            // its low 32 bits (block.rs, `ConstPools::uint`).
            value_index = self.ab.pools.uint.add(v as u32) as i32;
        } else if cx.sema.statics.es4_numerics && default_value_type == cx.decimal_type() {
            asc_abc::unported_panic!(
                "ActionBlockEmitter.java:860 getValueIndex(ObjectValue) decimal constant (decimal is unsupported)"
            )
        } else if default_value_type == Some(cx.null_type()) {
            // Like boolean: the kind byte carries the (only) value.
            value_index = i32::from(CONSTANT_NULL);
        } else if default_value_type == Some(cx.void_type()) {
            value_index = 0; // undefined at runtime
        } else if cx.is_namespace_obj(Some(obj)) {
            // Every object in the namespace tables is a NamespaceValue
            // (a plain ObjectValue here would be an ICE, see open issues).
            let ns = cx.sema.as_ns(obj);
            value_index = self.add_namespace(cx, ns, -1);
        }
        value_index
    }

    /// The `CONSTANT_*` kind byte that goes with [`Self::get_value_index`].
    // java: ActionBlockEmitter.java:879 getValueKind(ObjectValue)
    pub fn get_value_kind(&mut self, cx: &mut Cx, obj: ObjId) -> i32 {
        let mut value_kind = 0u8;
        let value = object::get_value(cx.sema, obj);
        let default_value_type = default_value_type(cx, obj);
        if default_value_type == Some(cx.boolean_type()) {
            value_kind = if cx.atoms.str(value) == "true" {
                CONSTANT_TRUE
            } else {
                CONSTANT_FALSE
            };
        } else if default_value_type == Some(cx.string_type()) {
            value_kind = CONSTANT_UTF8;
        } else if default_value_type == Some(cx.int_type()) {
            value_kind = CONSTANT_INTEGER;
        } else if default_value_type == Some(cx.double_type())
            // QUIRK: always true, see get_value_index.
            || (cx.abc_version(TARGET_AVM1) && default_value_type == Some(cx.uint_type()))
        {
            value_kind = CONSTANT_DOUBLE;
        } else if default_value_type == Some(cx.uint_type()) {
            value_kind = CONSTANT_UINTEGER;
        } else if cx.sema.statics.es4_numerics && default_value_type == cx.decimal_type() {
            value_kind = asc_abc::consts::CONSTANT_DECIMAL;
        } else if default_value_type == Some(cx.null_type()) {
            value_kind = CONSTANT_NULL;
        } else if default_value_type == Some(cx.void_type()) {
            value_kind = CONSTANT_NULL; // undefined at runtime
        } else if cx.is_namespace_obj(Some(obj)) {
            value_kind = CONSTANT_NAMESPACE;
        }
        i32::from(value_kind)
    }
}

/// `objValue.type != null ? objValue.type.getTypeValue() : null` (the
/// object's own `type` field; a wrapper has its own).
// java: n/a — shared first lines of ActionBlockEmitter.java:826 getValueIndex and :879 getValueKind
fn default_value_type(cx: &Cx, obj: ObjId) -> Option<TypeId> {
    cx.sema.objects[obj]
        .ty
        .and_then(|ti| cx.sema.type_infos[ti].ty)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use asc_sema::session::{Options, Session};

    use super::*;

    fn session() -> (Session, asc_sema::idx::FileId) {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("t.as"));
        (sess, f)
    }

    fn ns(cx: &mut Cx, kind: NsKind, name: &str) -> NsId {
        let n = cx.sema.new_namespace(kind);
        cx.sema.objects[n.obj()].name = cx.atoms.intern(name);
        n
    }

    #[test]
    fn namespaces_add_their_uri_first_and_deduplicate() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let a = ns(&mut cx, NsKind::Private, "a");
        let b = ns(&mut cx, NsKind::Internal, "b");
        let b2 = ns(&mut cx, NsKind::Internal, "b");
        let any = cx.any_namespace();
        assert_eq!(em.add_namespace(&mut cx, any, -1), 0);
        assert_eq!(em.add_namespace(&mut cx, a, -1), 1);
        assert_eq!(em.add_namespace(&mut cx, b, -1), 2);
        // Equal bytes (kind + URI index) share one entry.
        assert_eq!(em.add_namespace(&mut cx, b2, -1), 2);
        let ns_pool: Vec<NsKey> = em.ab.pools.ns.iter().copied().collect();
        assert_eq!(
            ns_pool,
            vec![
                NsKey {
                    kind: CONSTANT_PRIVATENAMESPACE,
                    name: 1
                },
                NsKey {
                    kind: CONSTANT_PACKAGEINTERNALNS,
                    name: 2
                },
            ]
        );
        let utf8: Vec<&[u8]> = em.ab.pools.utf8.iter().map(|b| &b[..]).collect();
        assert_eq!(utf8, vec![&b"a"[..], &b"b"[..]]);
    }

    #[test]
    fn namespace_sets_are_sorted_and_multinames_add_the_name_first() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let a = ns(&mut cx, NsKind::Protected, "a");
        let b = ns(&mut cx, NsKind::Explicit, "b");
        em.add_namespace(&mut cx, b, -1); // ns 1
        let x = cx.atoms.intern("x");
        let mn = em.make_multiname(&mut cx, x, &[a, b]);
        assert_eq!(mn, 1);
        // utf8: "b", "x", "a"; ns: b=1, a=2; set sorted {1, 2}.
        let utf8: Vec<&[u8]> = em.ab.pools.utf8.iter().map(|b| &b[..]).collect();
        assert_eq!(utf8, vec![&b"b"[..], &b"x"[..], &b"a"[..]]);
        let sets: Vec<&[u32]> = em.ab.pools.nss.iter().map(|s| &s[..]).collect();
        assert_eq!(sets, vec![&[1u32, 2][..]]);
        let mns: Vec<MnKey> = em.ab.pools.mn.iter().cloned().collect();
        assert_eq!(
            mns,
            vec![MnKey::Multiname {
                name: 2,
                nss: 1,
                attr: false
            }]
        );
        // The same set in another order is the same entry.
        assert_eq!(em.make_namespace_set(&mut cx, &[b, a]), 1);
    }

    #[test]
    fn versioned_uris_carry_the_version_mark() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        em.doing_api_versioning = true;
        let p = ns(&mut cx, NsKind::Public, "flash.display");
        object::set_package(cx.sema, p.obj(), true);
        let q = ns(&mut cx, NsKind::Private, "priv");
        object::set_package(cx.sema, q.obj(), true);
        assert!(em.is_versioned_namespace(&mut cx, p));
        assert!(!em.is_versioned_namespace(&mut cx, q));
        let marked = em.mark_uri(&mut cx, p, 2);
        let mut expected = "flash.display".encode_utf16().collect::<Vec<u16>>();
        expected.push(0xE002);
        assert_eq!(
            asc_abc::jvm::utf8_java(cx.atoms.wtf8(marked)),
            String::from_utf16(&expected).unwrap().into_bytes()
        );
        assert_eq!(em.mark_uri(&mut cx, p, -1), cx.sema.ns_name(p));
        assert_eq!(em.mark_uri(&mut cx, q, 2), cx.sema.ns_name(q));
        let versions: BTreeSet<i32> = [3, 1].into_iter().collect();
        assert_eq!(em.make_versioned_namespace_set(&mut cx, p, &versions), 1);
        // Two package namespaces (v1, v3), in version order.
        assert_eq!(em.ab.pools.ns.len(), 2);
        let sets: Vec<&[u32]> = em.ab.pools.nss.iter().map(|s| &s[..]).collect();
        assert_eq!(sets, vec![&[1u32, 2][..]]);
        // An empty version set is an internal error, and still a set.
        assert_eq!(
            em.make_versioned_namespace_set(&mut cx, p, &BTreeSet::new()),
            2
        );
        assert_eq!(cx.error_count(), 1);
    }

    #[test]
    fn class_names_and_type_names() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let public = ns(&mut cx, NsKind::Public, "");
        let star = QName::new(Some(public), cx.atoms.intern("*"));
        assert_eq!(em.add_class_name(&mut cx, &star), 0);
        let int = QName::new(Some(public), cx.atoms.intern("int"));
        let vec =
            QName::new_parameterized(vec![int.clone()], Some(public), cx.atoms.intern("Vector"));
        // QName(Vector) = 1, QName(int) = 2, TypeName(1, [2]) = 3.
        assert_eq!(em.add_class_name(&mut cx, &vec), 3);
        assert_eq!(em.add_class_name(&mut cx, &int), 2);
        let mns: Vec<MnKey> = em.ab.pools.mn.iter().cloned().collect();
        assert_eq!(
            mns,
            vec![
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
                MnKey::TypeName {
                    base: 1,
                    params: vec![2].into_boxed_slice()
                },
            ]
        );
    }

    #[test]
    fn emit_writes_pools_with_their_counts() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let empty = em.emit();
        assert_eq!(empty, [16, 0, 46, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);

        em.ab.pools.int.add(-1);
        em.ab.pools.uint.add(5);
        em.ab.pools.double.add(factory::double_key(0.5));
        let a = ns(&mut cx, NsKind::Public, "a");
        let x = cx.atoms.intern("x");
        em.make_multiname(&mut cx, x, &[a]);
        em.ab.methods.push(vec![0xA1]);
        em.ab.metadata.push(vec![0xA2]);
        em.ab.instances.push(vec![0xA3]);
        em.ab.classes.push(vec![0xA4]);
        em.ab.scripts.push(vec![0xA5]);
        em.ab.bodies.add(vec![0xA6].into_boxed_slice());
        let mut expected = vec![16, 0, 46, 0];
        expected.extend([2, 0xFF, 0xFF, 0xFF, 0xFF, 0x0F]); // int
        expected.extend([2, 5]); // uint
        expected.push(2); // double
        expected.extend(0.5f64.to_le_bytes());
        expected.extend([3, 1, b'x', 1, b'a']); // utf8
        expected.extend([2, CONSTANT_NAMESPACE, 2]); // ns
        expected.extend([2, 1, 1]); // ns sets
        expected.extend([2, asc_abc::consts::CONSTANT_MULTINAME, 1, 1]); // multinames
        expected.extend([1, 0xA1, 1, 0xA2, 1, 0xA3, 0xA4, 1, 0xA5, 1, 0xA6]);
        assert_eq!(em.emit(), expected);
    }

    #[test]
    fn reorder_main_script_moves_the_first_script_last() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        em.ab.scripts = vec![vec![1], vec![2], vec![3]];
        let names: Vec<Atom> = ["m", "a", "b"].iter().map(|s| cx.atoms.intern(s)).collect();
        em.package_infos = names.clone();
        em.reorder_main_script();
        assert_eq!(em.ab.scripts, vec![vec![2], vec![3], vec![1]]);
        assert_eq!(em.package_infos, vec![names[1], names[2], names[0]]);
    }

    #[test]
    fn value_indices_and_kinds() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let constant = |cx: &mut Cx, ty: TypeId, value: &str| {
            let o = object::new_plain(cx.sema);
            let ti = cx.sema.type_data(ty).default_ti;
            cx.sema.objects[o].ty = ti;
            cx.sema.objects[o].value = cx.atoms.intern(value);
            o
        };
        let t = cx.boolean_type();
        let b = constant(&mut cx, t, "true");
        assert_eq!(em.get_value_index(&mut cx, b), i32::from(CONSTANT_TRUE));
        assert_eq!(em.get_value_kind(&mut cx, b), i32::from(CONSTANT_TRUE));
        let t = cx.string_type();
        let s = constant(&mut cx, t, "hi");
        assert_eq!(em.get_value_index(&mut cx, s), 1);
        assert_eq!(em.get_value_kind(&mut cx, s), i32::from(CONSTANT_UTF8));
        let t = cx.int_type();
        let i = constant(&mut cx, t, "-3");
        assert_eq!(em.get_value_index(&mut cx, i), 1);
        assert_eq!(em.get_value_kind(&mut cx, i), i32::from(CONSTANT_INTEGER));
        assert_eq!(em.ab.pools.int.index_of(&-3), Some(1));
        // QUIRK: uint defaults are doubles.
        let t = cx.uint_type();
        let u = constant(&mut cx, t, "7");
        assert_eq!(em.get_value_index(&mut cx, u), 1);
        assert_eq!(em.get_value_kind(&mut cx, u), i32::from(CONSTANT_DOUBLE));
        assert_eq!(
            em.ab.pools.double.index_of(&factory::double_key(7.0)),
            Some(1)
        );
        assert!(em.ab.pools.uint.is_empty());
        let t = cx.null_type();
        let n = constant(&mut cx, t, "null");
        assert_eq!(em.get_value_index(&mut cx, n), i32::from(CONSTANT_NULL));
        let t = cx.void_type();
        let v = constant(&mut cx, t, "undefined");
        assert_eq!(em.get_value_index(&mut cx, v), 0);
        assert_eq!(em.get_value_kind(&mut cx, v), i32::from(CONSTANT_NULL));
    }
}
