// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ActionBlockEmitter.java (property)
//!
//! Owner: WP I3. Property access (NAMING.md R6 triads `x`, `x_rt_ns`, `x_late`), `CheckType`, default xml namespace.
//! The `show_instructions` listing (`printNamespaceSet`, `code_out`) is not ported.
//!
//! ORDERING: mirrors ActionBlockEmitter: in every method the name's utf8
//! entry is added before the namespace (set), and both before the multiname
//! (DESIGN.md §2.12, unoptimized pool order); do not reorder.

use asc_sema::Cx;
use asc_sema::idx::Atom;
use asc_sema::namespace::NsId;
use asc_sema::value::QName;

use super::{AbcEmitter, InstrKind};
use crate::block::MnKey;

impl AbcEmitter {
    /// `name == "*"` is the any-name `0`; else the utf8 index of `name`.
    // java: n/a — the `name.equals("*") ? 0 : ab.addUtf8Constant(…)` prologue of every ActionBlockEmitter.java property method (e.g. :3132)
    fn property_name_index(&mut self, cx: &Cx, name: Atom) -> u32 {
        if cx.atoms.str(name) == "*" {
            0 // any name
        } else {
            self.add_utf8(cx, name) as u32
        }
    }

    /// A `CONSTANT_Qname(A)` when the reference is qualified by exactly one
    /// namespace, else a `CONSTANT_Multiname(A)` over the namespace set.
    // java: n/a — the `is_qualified && qualifiers.size() == 1` choice repeated in ActionBlockEmitter.java:3141 GetProperty, :3289 SetProperty, :3439 DeleteProperty, :3575 GetDescendants, :3676 DeleteDescendants, :3734 FindProperty, :4599 callPropertyCommon
    pub(super) fn qualified_or_multiname(
        &mut self,
        cx: &mut Cx,
        name_index: u32,
        qualifiers: &[NsId],
        is_qualified: bool,
        is_attr: bool,
    ) -> i32 {
        if is_qualified && qualifiers.len() == 1 {
            let ns = *qualifiers.last().expect("asc: one qualifier");
            let namespace = self.add_namespace(cx, ns, -1) as u32;
            self.ab.pools.mn.add(MnKey::QName {
                name: name_index,
                ns: namespace,
                attr: is_attr,
            }) as i32
        } else {
            let namespaces_set = self.make_namespace_set(cx, qualifiers) as u32;
            self.ab.pools.mn.add(MnKey::Multiname {
                name: name_index,
                nss: namespaces_set,
                attr: is_attr,
            }) as i32
        }
    }

    /// `CONSTANT_MultinameL(A)` over `used_def_namespaces`.
    // java: n/a — `ab.addMultiNameConstant(bytecodeFactory.ConstantMultinameLate(makeNamespaceSet(nss), is_attr))` (e.g. ActionBlockEmitter.java:3017)
    pub(super) fn multiname_late(
        &mut self,
        cx: &mut Cx,
        used_def_namespaces: &[NsId],
        is_attr: bool,
    ) -> i32 {
        let namespaces_set = self.make_namespace_set(cx, used_def_namespaces) as u32;
        self.ab.pools.mn.add(MnKey::MultinameL {
            nss: namespaces_set,
            attr: is_attr,
        }) as i32
    }

    /// Coerce the top of the stack to `name`. A coerce directly after
    /// another one replaces it (the earlier bytes are erased).
    // java: ActionBlockEmitter.java:2243 CheckType(QName)
    pub fn check_type(&mut self, cx: &mut Cx, name: &QName) {
        let fullname = name.to_java_string(cx.sema, cx.atoms);
        let fullname = cx.atoms.str(fullname).to_owned();
        if fullname.is_empty() {
            return; // do nothing
        }

        self.show_line_number();
        self.flush_debug_info(cx);

        if self.last_in == InstrKind::Coerce {
            self.stack(0);
            // "* ERASING n bytes" went to the listing only.
            self.ab.code.truncate(self.last_ip as usize);
        }

        self.last_ip = self.get_ip();
        self.last_in = InstrKind::Coerce;

        match fullname.as_str() {
            "*" => self.op_coerce_a(),
            "String" => self.op_coerce_s(),
            "Boolean" => self.op_convert_b(),
            "Number" => self.op_convert_d(),
            "int" => self.op_convert_i(),
            "uint" => self.op_convert_u(),
            _ => {
                let class_index = self.add_class_name(cx, name);
                self.op_coerce(class_index);
            }
        }
    }

    // java: ActionBlockEmitter.java:2995 GetProperty(boolean, boolean, boolean, Namespaces)
    pub fn get_property_late(
        &mut self,
        cx: &mut Cx,
        is_qualified: bool,
        is_super: bool,
        is_attr: bool,
        used_def_namespaces: &[NsId],
    ) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_ip = self.get_ip();

        let index = if is_qualified {
            let index = self.rtq_name_late(is_attr);
            self.stack(-2);
            index
        } else {
            let index = self.multiname_late(cx, used_def_namespaces, is_attr);
            self.stack(-1);
            index
        };

        if is_super {
            self.op_getsuper(index);
        } else {
            self.op_getproperty(index);
        }

        self.last_in = InstrKind::Other;
    }

    // java: ActionBlockEmitter.java:3037 GetProperty(String, boolean, boolean)
    pub fn get_property_rt_ns(&mut self, cx: &mut Cx, name: Atom, is_super: bool, is_attr: bool) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_ip = self.get_ip();

        let index = self.rtq_name(cx, name, is_attr);

        if is_super {
            self.op_getsuper(index);
        } else {
            self.op_getproperty(index);
        }

        self.stack(-1); // for the rt namespace

        self.last_in = InstrKind::Other;
    }

    // java: ActionBlockEmitter.java:3111 GetProperty(String, Namespaces, boolean, boolean, boolean)
    pub fn get_property(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        qualifiers: &[NsId],
        is_qualified: bool,
        is_super: bool,
        is_attr: bool,
    ) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_ip = self.get_ip();

        let name_index = self.property_name_index(cx, name);
        let index = self.qualified_or_multiname(cx, name_index, qualifiers, is_qualified, is_attr);

        if is_super {
            self.op_getsuper(index);
        } else {
            self.op_getproperty(index);
        }

        self.last_in = InstrKind::Other;
    }

    // java: ActionBlockEmitter.java:3170 SetProperty(boolean, boolean, boolean, Namespaces, boolean)
    pub fn set_property_late(
        &mut self,
        cx: &mut Cx,
        is_qualified: bool,
        is_super: bool,
        is_attr: bool,
        used_def_namespaces: &[NsId],
        is_constinit: bool,
    ) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_ip = self.get_ip();

        let index = if is_qualified {
            let index = self.rtq_name_late(is_attr);
            self.stack(-4);
            index
        } else {
            let index = self.multiname_late(cx, used_def_namespaces, is_attr);
            self.stack(-3);
            index
        };

        if is_super {
            self.op_setsuper(index);
        } else if is_constinit {
            self.op_initproperty(index);
        } else {
            self.op_setproperty(index);
        }

        self.last_in = InstrKind::Other;
    }

    // java: ActionBlockEmitter.java:3217 SetProperty(String, boolean, boolean)
    pub fn set_property_rt_ns(&mut self, cx: &mut Cx, name: Atom, is_super: bool, is_attr: bool) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_ip = self.get_ip();

        let index = self.rtq_name(cx, name, is_attr);

        if is_super {
            self.op_setsuper(index);
        } else {
            self.op_setproperty(index);
        }

        self.stack(-3); // for base, ns, val

        self.last_in = InstrKind::Other;
    }

    // java: ActionBlockEmitter.java:3260 SetProperty(String, Namespaces, boolean, boolean, boolean, boolean)
    pub fn set_property(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        qualifiers: &[NsId],
        is_qualified: bool,
        is_super: bool,
        is_attr: bool,
        is_constinit: bool,
    ) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_ip = self.get_ip();

        let name_index = self.property_name_index(cx, name);
        let index = self.qualified_or_multiname(cx, name_index, qualifiers, is_qualified, is_attr);

        if is_super {
            self.op_setsuper(index);
        } else if is_constinit {
            self.op_initproperty(index);
        } else {
            self.op_setproperty(index);
        }

        self.stack(-2); // base val

        self.last_in = InstrKind::Other;
    }

    // java: ActionBlockEmitter.java:3325 DeleteProperty(boolean, boolean, boolean, Namespaces)
    pub fn delete_property_late(
        &mut self,
        cx: &mut Cx,
        is_qualified: bool,
        is_super: bool,
        is_attr: bool,
        used_def_namespaces: &[NsId],
    ) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_ip = self.get_ip();

        let index = if is_qualified {
            let index = self.rtq_name_late(is_attr);
            self.stack(-2);
            index
        } else {
            let index = self.multiname_late(cx, used_def_namespaces, is_attr);
            self.stack(-1);
            index
        };

        if is_super {
            // error (Java emits nothing)
        } else {
            self.op_delproperty(index);
        }

        self.last_in = InstrKind::Other;
    }

    // java: ActionBlockEmitter.java:3367 DeleteProperty(String, boolean, boolean)
    pub fn delete_property_rt_ns(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        is_super: bool,
        is_attr: bool,
    ) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_ip = self.get_ip();

        let index = self.rtq_name(cx, name, is_attr);

        if is_super {
            // error (Java emits nothing)
        } else {
            self.op_delproperty(index);
        }

        self.stack(-1); // for the rt namespace

        self.last_in = InstrKind::Other;
    }

    // java: ActionBlockEmitter.java:3410 DeleteProperty(String, Namespaces, boolean, boolean, boolean)
    pub fn delete_property(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        qualifiers: &[NsId],
        is_qualified: bool,
        is_super: bool,
        is_attr: bool,
    ) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_ip = self.get_ip();

        let name_index = self.property_name_index(cx, name);
        let index = self.qualified_or_multiname(cx, name_index, qualifiers, is_qualified, is_attr);

        if is_super {
            // error (Java emits nothing)
        } else {
            self.op_delproperty(index);
        }

        self.last_in = InstrKind::Other;
    }

    // java: ActionBlockEmitter.java:3468 GetDescendants(boolean, boolean, Namespaces)
    pub fn get_descendants_late(
        &mut self,
        cx: &mut Cx,
        is_qualified: bool,
        is_attr: bool,
        used_def_namespaces: &[NsId],
    ) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_ip = self.get_ip();

        let index = if is_qualified {
            let index = self.rtq_name_late(is_attr);
            self.stack(-2);
            index
        } else {
            let index = self.multiname_late(cx, used_def_namespaces, is_attr);
            self.stack(-1);
            index
        };

        self.op_descendants(index);

        self.last_in = InstrKind::Other;
    }

    // java: ActionBlockEmitter.java:3503 GetDescendants(String, boolean, boolean)
    pub fn get_descendants_rt_ns(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        is_super: bool,
        is_attr: bool,
    ) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_ip = self.get_ip();

        let index = self.rtq_name(cx, name, is_attr);

        if is_super {
            // error (Java emits nothing)
        } else {
            self.op_descendants(index);
        }

        self.stack(-1); // for the rt namespace

        self.last_in = InstrKind::Other;
    }

    // java: ActionBlockEmitter.java:3546 GetDescendants(String, Namespaces, boolean, boolean, boolean)
    pub fn get_descendants(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        qualifiers: &[NsId],
        is_qualified: bool,
        is_super: bool,
        is_attr: bool,
    ) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_ip = self.get_ip();

        let name_index = self.property_name_index(cx, name);
        let index = self.qualified_or_multiname(cx, name_index, qualifiers, is_qualified, is_attr);

        if is_super {
            // error (Java emits nothing)
        } else {
            self.op_descendants(index);
        }

        self.last_in = InstrKind::Other;
    }

    // java: ActionBlockEmitter.java:3604 DeleteDescendants(String, boolean, boolean)
    pub fn delete_descendants_rt_ns(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        is_super: bool,
        is_attr: bool,
    ) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_ip = self.get_ip();

        let index = self.rtq_name(cx, name, is_attr);

        if is_super {
            // error (Java emits nothing)
        } else {
            self.op_deletedescendants(index);
        }

        self.stack(-1); // for the rt namespace

        self.last_in = InstrKind::Other;
    }

    // java: ActionBlockEmitter.java:3647 DeleteDescendants(String, Namespaces, boolean, boolean, boolean)
    pub fn delete_descendants(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        qualifiers: &[NsId],
        is_qualified: bool,
        is_super: bool,
        is_attr: bool,
    ) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_ip = self.get_ip();

        let name_index = self.property_name_index(cx, name);
        let index = self.qualified_or_multiname(cx, name_index, qualifiers, is_qualified, is_attr);

        if is_super {
            // error (Java emits nothing)
        } else {
            self.op_deletedescendants(index);
        }

        self.last_in = InstrKind::Other;
    }

    // java: ActionBlockEmitter.java:3705 FindProperty(String, Namespaces, boolean, boolean, boolean)
    pub fn find_property(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        qualifiers: &[NsId],
        is_strict: bool,
        is_qualified: bool,
        is_attr: bool,
    ) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_ip = self.get_ip();
        self.last_in = InstrKind::Other;

        let name_index = self.property_name_index(cx, name);
        let index = self.qualified_or_multiname(cx, name_index, qualifiers, is_qualified, is_attr);

        // name, needs to be a multiname if with is involved
        if is_strict {
            self.op_findpropstrict(index);
        } else {
            self.op_findproperty(index);
        }
    }

    // java: ActionBlockEmitter.java:3761 FindProperty(String, boolean, boolean)
    pub fn find_property_rt_ns(&mut self, cx: &mut Cx, name: Atom, is_strict: bool, is_attr: bool) {
        self.show_line_number();
        self.flush_debug_info(cx);
        self.stack(-1);
        self.last_ip = self.get_ip();
        self.last_in = InstrKind::Other;

        let index = self.rtq_name(cx, name, is_attr);

        if is_strict {
            self.op_findpropstrict(index);
        } else {
            self.op_findproperty(index);
        }
    }

    // java: ActionBlockEmitter.java:3803 FindProperty(boolean, boolean, boolean, Namespaces)
    pub fn find_property_late(
        &mut self,
        cx: &mut Cx,
        is_strict: bool,
        is_attr: bool,
        is_qualified: bool,
        used_def_namespaces: &[NsId],
    ) {
        self.show_line_number();
        self.flush_debug_info(cx);
        self.last_ip = self.get_ip();
        self.last_in = InstrKind::Other;

        let index = if is_qualified {
            let index = self.rtq_name_late(is_attr);
            self.stack(-2);
            index
        } else {
            let index = self.multiname_late(cx, used_def_namespaces, is_attr);
            self.stack(-1);
            index
        };

        if is_strict {
            self.op_findpropstrict(index);
        } else {
            self.op_findproperty(index);
        }
    }

    /// `CONSTANT_RTQname(A)` of `name` (`*` is the any-name `0`).
    // java: n/a — the `ConstantRuntimeQualifiedName(name_index, is_attr)` prologue of the `_rt_ns` methods (e.g. ActionBlockEmitter.java:3060)
    fn rtq_name(&mut self, cx: &Cx, name: Atom, is_attr: bool) -> i32 {
        let name_index = self.property_name_index(cx, name);
        self.ab.pools.mn.add(MnKey::RtqName {
            name: name_index,
            attr: is_attr,
        }) as i32
    }

    /// `CONSTANT_RTQnameL(A)`.
    // java: n/a — `ab.addMultiNameConstant(bytecodeFactory.ConstantRuntimeQualifiedLate(is_attr))` (e.g. ActionBlockEmitter.java:3011)
    fn rtq_name_late(&mut self, is_attr: bool) -> i32 {
        self.ab.pools.mn.add(MnKey::RtqNameL { attr: is_attr }) as i32
    }

    /// `default xml namespace = <expr>` (the namespace is on the stack).
    // java: ActionBlockEmitter.java:6532 DefaultXMLNamespace()
    pub fn default_xml_namespace_late(&mut self, cx: &mut Cx) {
        self.show_line_number();
        self.flush_debug_info(cx);
        self.op_dxnslate();
        self.sets_dxns = true;
        self.last_in = InstrKind::Other;
    }

    // java: ActionBlockEmitter.java:6554 DefaultXMLNamespace(String)
    pub fn default_xml_namespace(&mut self, cx: &mut Cx, name: Atom) {
        self.show_line_number();
        self.flush_debug_info(cx);
        let index = self.add_utf8(cx, name);
        self.op_dxns(index);
        self.sets_dxns = true;
        self.last_in = InstrKind::Other;
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::path::PathBuf;

    use asc_abc::consts::op;
    use asc_sema::idx::FileId;
    use asc_sema::namespace::NsKind;
    use asc_sema::session::{Options, Session};

    use super::*;

    pub(in crate::emitter) fn session() -> (Session, FileId) {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("t.as"));
        (sess, f)
    }

    pub(in crate::emitter) fn ns(cx: &mut Cx, kind: NsKind, name: &str) -> NsId {
        let n = cx.sema.new_namespace(kind);
        cx.sema.objects[n.obj()].name = cx.atoms.intern(name);
        n
    }

    pub(in crate::emitter) fn utf8(em: &AbcEmitter) -> Vec<String> {
        em.ab
            .pools
            .utf8
            .iter()
            .map(|b| String::from_utf8(b.to_vec()).unwrap())
            .collect()
    }

    pub(in crate::emitter) fn mns(em: &AbcEmitter) -> Vec<MnKey> {
        em.ab.pools.mn.iter().cloned().collect()
    }

    #[test]
    fn single_qualifier_gives_a_qname_else_a_multiname() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let a = ns(&mut cx, NsKind::Internal, "a");
        let b = ns(&mut cx, NsKind::Private, "b");
        let x = cx.atoms.intern("x");
        let star = cx.atoms.intern("*");

        let xi = em.property_name_index(&cx, x);
        assert_eq!(em.property_name_index(&cx, star), 0);
        // Qualified by exactly one namespace: QName.
        assert_eq!(em.qualified_or_multiname(&mut cx, xi, &[a], true, false), 1);
        // Same name and namespace, attribute: another entry.
        assert_eq!(em.qualified_or_multiname(&mut cx, xi, &[a], true, true), 2);
        // Not qualified, or two namespaces: Multiname over the set.
        assert_eq!(
            em.qualified_or_multiname(&mut cx, xi, &[a], false, false),
            3
        );
        assert_eq!(
            em.qualified_or_multiname(&mut cx, 0, &[b, a], true, false),
            4
        );
        assert_eq!(em.multiname_late(&mut cx, &[a, b], true), 5);
        assert_eq!(em.rtq_name(&cx, x, false), 6);
        assert_eq!(em.rtq_name(&cx, star, true), 7);
        assert_eq!(em.rtq_name_late(false), 8);
        assert_eq!(em.rtq_name_late(false), 8);

        assert_eq!(utf8(&em), ["x", "a", "b"]);
        assert_eq!(
            mns(&em),
            [
                MnKey::QName {
                    name: 1,
                    ns: 1,
                    attr: false
                },
                MnKey::QName {
                    name: 1,
                    ns: 1,
                    attr: true
                },
                MnKey::Multiname {
                    name: 1,
                    nss: 1,
                    attr: false
                },
                MnKey::Multiname {
                    name: 0,
                    nss: 2,
                    attr: false
                },
                MnKey::MultinameL { nss: 2, attr: true },
                MnKey::RtqName {
                    name: 1,
                    attr: false
                },
                MnKey::RtqName {
                    name: 0,
                    attr: true
                },
                MnKey::RtqNameL { attr: false },
            ]
        );
        let sets: Vec<&[u32]> = em.ab.pools.nss.iter().map(|s| &s[..]).collect();
        assert_eq!(sets, [&[1u32][..], &[1, 2][..]]);
    }

    #[test]
    fn property_access_writes_the_multiname_operand() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let a = ns(&mut cx, NsKind::Public, "");
        let x = cx.atoms.intern("x");
        em.find_property(&mut cx, x, &[a], true, true, false);
        em.get_property(&mut cx, x, &[a], true, false, false);
        em.set_property(&mut cx, x, &[a], true, false, false, true);
        em.get_property_late(&mut cx, false, true, false, &[a]);
        assert_eq!(
            em.ab.code,
            [
                op::FINDPROPSTRICT,
                1,
                op::GETPROPERTY,
                1,
                op::INITPROPERTY,
                1,
                op::GETSUPER,
                2
            ]
        );
        // findpropstrict +1, getproperty 0, initproperty -2, getsuper -1.
        assert_eq!(em.cur_stack, -2);
        assert_eq!(em.max_stack, 1);
        assert_eq!(em.last_in, InstrKind::Other);
    }

    #[test]
    fn check_type_replaces_a_preceding_coerce() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let public = cx.public_namespace();
        let s = cx.atoms.intern("String");
        let foo = cx.atoms.intern("Foo");
        em.op_pushnull();
        em.check_type(&mut cx, &QName::new(Some(public), s));
        assert_eq!(em.ab.code, [op::PUSHNULL, op::COERCE_S]);
        em.check_type(&mut cx, &QName::new(Some(public), foo));
        assert_eq!(em.ab.code, [op::PUSHNULL, op::COERCE, 1]);
        assert_eq!(utf8(&em), ["", "Foo"]);
        assert_eq!(em.last_in, InstrKind::Coerce);
        assert_eq!(em.last_ip, 1);
    }

    #[test]
    fn default_xml_namespace_sets_dxns() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let u = cx.atoms.intern("http://x");
        em.default_xml_namespace(&mut cx, u);
        em.default_xml_namespace_late(&mut cx);
        assert_eq!(em.ab.code, [op::DXNS, 1, op::DXNSLATE]);
        assert!(em.sets_dxns);
    }
}
