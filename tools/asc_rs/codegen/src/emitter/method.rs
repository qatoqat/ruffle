// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ActionBlockEmitter.java (method)
//!
//! Owner: WP I2. `StartMethod`/`FinishMethod` and method bodies.
//!
//! ORDERING: mirrors ActionBlockEmitter.StartMethod (asks `GetMethodInfo`
//! first, which numbers the method_infos) and FinishMethod (pool entries:
//! activation traits, debug name, return type, parameter types and default
//! values, parameter names; then the body); do not reorder.

use asc_abc::consts::{
    CONSTANT_DOUBLE, CONSTANT_FALSE, CONSTANT_INTEGER, CONSTANT_NAMESPACE, CONSTANT_NULL,
    CONSTANT_TRUE, CONSTANT_UINTEGER, CONSTANT_UTF8, METHOD_ACTIVATION, METHOD_HASOPTIONAL,
    METHOD_HASPARAMNAMES, METHOD_NATIVE, METHOD_SETSDXNS,
};
use asc_sema::Cx;
use asc_sema::features::TARGET_AVM1;
use asc_sema::idx::{Atom, ObjId, TypeInfoId};
use asc_sema::numeric::{NumberConstantExt, get_value_of_number_literal};
use asc_sema::object;
use asc_sema::types;

use super::{AbcEmitter, InstrKind};
use crate::factory;

impl AbcEmitter {
    /// With `-d`, a `debug` local entry for a parameter or local.
    // java: ActionBlockEmitter.java:923 DefineSlotVariable(Context, String, String, int, TypeInfo, int)
    pub fn define_slot_variable(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        func_name: Atom,
        pos: i32,
        ty: Option<TypeInfoId>,
        slot_index: i32,
    ) {
        let _ = (func_name, pos, ty);
        if self.emit_debug_info {
            let linenum = self.debug_info.debug_linenum;
            self.debug_slot(cx, name, slot_index, linenum);
        }
    }

    /// Resets the per-method state and allocates the method_info of `name`.
    // java: ActionBlockEmitter.java:936 StartMethod(String, int, int, int, boolean, int)
    pub fn start_method(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        param_count: i32,
        local_count: i32,
        temp_count: i32,
        needs_activation: bool,
        needs_arguments: i32,
    ) {
        self.cur_stack = 0;
        self.max_stack = 0;
        self.cur_scope = 0;
        self.max_scope = 0;
        self.max_params = param_count + 1; // implicit this
        let locals = if !needs_activation {
            param_count + local_count + temp_count + 1 // implicit this
        } else {
            param_count + temp_count + i32::from(needs_arguments != 0) + 1 // implicit this
        };
        self.cur_locals = locals;
        self.max_locals = locals;
        self.ab.code = Vec::new();
        self.last_in = InstrKind::Other;

        // If starting a new script, might redefine the same method name, like $init.
        let name_str = cx.atoms.str(name);
        if name_str == "$init" {
            cx.sema.units[self.unit].forget_method_info(name);
        }
        let suppress = name_str.contains("$iinit") || name_str.contains("$cinit");

        self.get_method_info(cx, name); // this must happen before FinishMethod gets called

        // Reset debug line number for new method
        self.debug_info.debug_file_dirty = true;
        self.debug_info.debug_linenum_dirty = true;
        self.debug_info.suppress_debug_method = suppress;
        self.sets_dxns = false;
    }

    /// Writes the method_info of `name` (into the entry `StartMethod`
    /// allocated) and, unless native or an interface method, its body.
    /// Returns the method_info index.
    ///
    /// `arg_names` empty stands for Java's `null` (CodeGenerator passes
    /// `null` exactly when the function has no parameter list).
    // java: ActionBlockEmitter.java:973 FinishMethod(Context, String, TypeInfo, ObjectList, ObjectValue, int, int, String, boolean, boolean, String[])
    pub fn finish_method(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        ty: Option<TypeInfoId>,
        types: &[Option<TypeInfoId>],
        activation: Option<ObjId>,
        needs_arguments: i32,
        scope_depth: i32,
        debug_name: Atom,
        is_native: bool,
        is_interface: bool,
        arg_names: &[Atom],
    ) -> i32 {
        let _ = types;
        self.show_line_number();

        let method_info = self.get_method_info(cx, name);

        let mut traits: Vec<Vec<u8>> = Vec::new();

        // Traits
        if let Some(obj) = activation {
            self.finish_traits(cx, obj, &mut traits);
        }

        let mut flags = 0;
        flags |= needs_arguments; // needs arguments &2=arguments, &4=rest
        if activation.is_some() {
            flags |= METHOD_ACTIVATION; // needs activation
        }

        let debug_name_str = if self.emit_code_hints {
            debug_name
        } else {
            Atom::EMPTY
        };
        let debug_name_index = self.add_utf8(cx, debug_name_str);
        if is_native {
            flags |= METHOD_NATIVE;
        }

        if self.sets_dxns {
            flags |= METHOD_SETSDXNS;
        }

        let return_type = match ty {
            Some(ti) => {
                let n = types::ti_get_name_cx(cx, ti);
                self.add_class_name(cx, &n)
            }
            None => 0,
        };

        let mut param_types: Vec<i32> = Vec::new();
        let mut param_values: Vec<i32> = Vec::new(); // default values
        let mut param_kinds: Vec<u8> = Vec::new();

        {
            let obj = cx.scope();
            // `obj.slots` is a direct field read (not delegated by a wrapper).
            let slots = cx.sema.objects[obj].slots.clone();
            param_types.reserve(slots.len());

            let mut value_required = false;
            // (Java's `it.next(); // first one is this` is commented out.)
            for (slot, _) in slots.iter().zip(1..self.max_params) {
                let slot = *slot;
                let ti = cx.sema.slots[slot]
                    .ty
                    .expect("asc: NPE: parameter slot without a type in FinishMethod");
                let type_name = types::ti_get_name_cx(cx, ti);
                let type_index = self.add_class_name(cx, &type_name);
                param_types.push(type_index);

                let mut value_index = 0;
                let mut value_kind = 0u8;
                if let Some(iv) = cx.sema.slots[slot].get_initializer_value() {
                    value_required = true;
                    let value = object::get_value(cx.sema, iv);
                    let number_usage = cx.sema.objects[iv]
                        .number_usage
                        .map(|u| cx.sema.number_usages[u]);
                    let default_value_type = cx.sema.objects[iv]
                        .ty
                        .map(|t| cx.sema.type_infos[t].get_type_value());
                    let is_true = cx.atoms.str(value) == "true";
                    if default_value_type == Some(cx.boolean_type()) {
                        // The index doesn't matter, as long as its non 0
                        // there are no boolean values in any cpool, instead
                        // the value will be determined by the kind byte
                        let k = if is_true {
                            CONSTANT_TRUE
                        } else {
                            CONSTANT_FALSE
                        };
                        value_index = i32::from(k);
                        value_kind = k;
                    } else if default_value_type == Some(cx.string_type()) {
                        value_index = self.add_utf8(cx, value);
                        value_kind = CONSTANT_UTF8;
                    } else if default_value_type == Some(cx.int_type()) {
                        let n = get_value_of_number_literal(cx, value, &mut None, number_usage);
                        value_index = self.ab.pools.int.add(n.int_value()) as i32;
                        value_kind = CONSTANT_INTEGER;
                    } else if default_value_type == Some(cx.double_type())
                        || (cx.abc_version(TARGET_AVM1)
                            && default_value_type == Some(cx.uint_type()))
                    {
                        let n = get_value_of_number_literal(cx, value, &mut None, number_usage);
                        let key = factory::double_key(n.double_value());
                        value_index = self.ab.pools.double.add(key) as i32;
                        value_kind = CONSTANT_DOUBLE;
                    } else if default_value_type == Some(cx.uint_type()) {
                        let n = get_value_of_number_literal(cx, value, &mut None, number_usage);
                        // `ConstantUintInfo(long)` writes the low 32 bits.
                        value_index = self.ab.pools.uint.add(n.uint_value() as u32) as i32;
                        value_kind = CONSTANT_UINTEGER;
                    } else if cx.sema.statics.es4_numerics
                        && default_value_type.is_some()
                        && default_value_type == cx.decimal_type()
                    {
                        asc_abc::unported_panic!(
                            "ActionBlockEmitter.java:1067 FinishMethod: decimal default value (decimal is unsupported)"
                        );
                    } else if default_value_type == Some(cx.null_type()) {
                        // Similar to boolean above, the value will be
                        // determined by the kind byte (there is only 1
                        // possible value for null)
                        value_index = i32::from(CONSTANT_NULL);
                        value_kind = CONSTANT_NULL;
                    } else if default_value_type == Some(cx.void_type()) {
                        value_index = 0; // will be undefined at runtime
                        value_kind = 0;
                    } else if let Some(ns) = cx.sema.try_ns(iv) {
                        value_index = self.add_namespace(cx, ns, -1);
                        value_kind = CONSTANT_NAMESPACE;
                    }
                }
                if value_required {
                    param_values.push(value_index);
                    param_kinds.push(value_kind);
                }
            }
            if value_required {
                flags |= METHOD_HASOPTIONAL;
            }
        }

        let mut param_names: Vec<i32> = Vec::new();
        if self.emit_code_hints && !arg_names.is_empty() {
            flags |= METHOD_HASPARAMNAMES;
            param_names.reserve(arg_names.len());
            for &n in arg_names {
                param_names.push(self.add_utf8(cx, n));
            }
        }
        // This is modifying the ab->methods table directly and does not need
        // to call addBytesToTable.
        factory::method_info(
            &mut self.ab.methods[method_info as usize],
            self.max_params - 1,
            return_type,
            &param_types,
            &param_values,
            &param_kinds,
            &param_names,
            debug_name_index,
            flags,
            method_info, // debug
        );

        if !is_native {
            if !is_interface {
                let mut body = Vec::new();
                factory::method_body(
                    &mut body,
                    i32::from(self.max_stack as i16), // QUIRK: Java's `(short) max_stack`
                    self.max_locals,
                    scope_depth,
                    scope_depth + self.max_scope,
                    self.ab.code.len() as i32,
                    &self.ab.code,
                    self.ab.exception_count,
                    &self.ab.exception_table,
                    &traits,
                    method_info, // debug
                );
                self.ab.bodies.add(body.into_boxed_slice());
            }
        } else if method_info >= self.native_method_count {
            // (The `const int <name> = <index>;` line goes to the `.h`
            // output, which is not ported.)
            self.native_method_count = method_info + 1;
        }

        self.cur_locals = 0;
        self.max_locals = 0;

        self.ab.exception_count = 0;
        self.ab.exception_table.clear();

        self.clear_position_info();

        method_info
    }

    /// The register offset of the innermost scope that has one (catch and
    /// with scopes do not), or `-1`.
    // java: ActionBlockEmitter.java:8447 getRegisterOffset(Context)
    pub fn get_register_offset(&mut self, cx: &mut Cx) -> i32 {
        for i in (0..cx.get_scopes().len() as i32).rev() {
            let scope = cx.scope_at(i);
            let bui = cx.sema.objects[scope]
                .builder
                .expect("asc: NPE: scope without a builder in getRegisterOffset");
            let builder = &cx.sema.builders[bui];
            if builder.has_register_offset() {
                return builder.c.reg_offset;
            }
        }
        -1
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use asc_sema::builder::{Builder, BuilderKind, GlobalB};
    use asc_sema::idx::FileId;
    use asc_sema::session::{Options, Session};
    use asc_sema::value::QName;

    use super::*;

    fn session() -> (Session, FileId) {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("t.as"));
        (sess, f)
    }

    #[test]
    fn start_method_numbers_methods_and_re_adds_init() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let (cinit, iinit, init) = (
            cx.atoms.intern("Test$cinit"),
            cx.atoms.intern("Test$iinit"),
            cx.atoms.intern("$init"),
        );
        em.start_method(&mut cx, cinit, 0, 0, 0, false, 0);
        assert!(em.debug_info.suppress_debug_method);
        em.start_method(&mut cx, iinit, 2, 3, 1, false, 0);
        assert_eq!((em.max_params, em.max_locals, em.cur_locals), (3, 7, 7));
        em.start_method(&mut cx, init, 2, 3, 1, true, 4);
        assert!(!em.debug_info.suppress_debug_method);
        // With an activation, locals are params + temps + arguments + this.
        assert_eq!(em.max_locals, 2 + 1 + 1 + 1);
        assert_eq!(em.get_method_info(&mut cx, cinit), 0);
        assert_eq!(em.get_method_info(&mut cx, init), 2);
        // A second script's `$init` gets a new method_info.
        em.start_method(&mut cx, init, 0, 0, 0, false, 0);
        assert_eq!(em.get_method_info(&mut cx, init), 3);
        assert_eq!(em.ab.methods.len(), 4);
        assert_eq!(em.last_in, InstrKind::Other);
    }

    #[test]
    fn class_and_package_infos_in_first_call_order() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let public = cx.public_namespace();
        let (a, b) = (cx.atoms.intern("A"), cx.atoms.intern("B"));
        assert_eq!(em.get_class_info(&mut cx, &QName::new(Some(public), a)), 0);
        assert_eq!(em.get_class_info(&mut cx, &QName::new(Some(public), b)), 1);
        assert_eq!(em.get_class_info(&mut cx, &QName::new(Some(public), a)), 0);
        assert_eq!((em.ab.classes.len(), em.ab.instances.len()), (2, 2));

        assert_eq!(em.get_package_info(&mut cx, a, true), -1);
        assert_eq!(em.get_package_info(&mut cx, a, false), 0);
        assert_eq!(em.get_package_info(&mut cx, b, false), 1);
        assert_eq!(em.get_package_info(&mut cx, a, true), 0);
        assert_eq!(em.ab.scripts.len(), 2);
    }

    #[test]
    fn disp_ids_live_in_the_unit() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let g = cx.atoms.intern("g");
        assert_eq!(em.get_method_id(&mut cx, g, &[]), 1);
        assert_eq!(em.get_method_name(&mut cx, 1), g);
        assert_eq!(em.get_method_name(&mut cx, 2), Atom::EMPTY);
        assert_eq!(cx.error_count(), 1);
    }

    #[test]
    fn metadata_infos_are_shared_by_key() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let (id, x) = (cx.atoms.intern("Event"), cx.atoms.intern("x"));
        let vals = [asc_sema::metadata::MetaValue::Keyless(x)];
        assert_eq!(em.add_metadata_info(&mut cx, id, &vals), 0);
        assert_eq!(em.add_metadata_info(&mut cx, id, &vals), 0);
        assert_eq!(em.add_metadata_info(&mut cx, id, &[]), 1);
        // name 1 ("Event"), one value: key 0, value 2 ("x").
        assert_eq!(em.ab.metadata, [vec![1, 1, 0, 2], vec![1, 0]]);
        let key = cx.atoms.intern("Eventx");
        assert_eq!(cx.sema.units[em.unit].metadata_infos, [key, id]);
    }

    #[test]
    fn finish_program_writes_the_script_info() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let ob = object::new_plain(cx.sema);
        let mut b = Builder::new(BuilderKind::Global(GlobalB::default()));
        b.c.object_value = Some(ob);
        let bui = cx.sema.new_builder(b);
        cx.sema.objects[ob].builder = Some(bui);
        cx.push_scope(ob);
        let name = cx.atoms.intern("Test.as");
        em.start_program(&mut cx, name);
        assert_eq!(em.modulename, Some(name));
        em.finish_program(&mut cx, name, 2);
        // init m2, no traits.
        assert_eq!(em.ab.scripts, [vec![2, 0]]);
        assert_eq!(em.package_infos, [name]);
    }

    #[test]
    fn register_offset_skips_catch_scopes() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        assert_eq!(em.get_register_offset(&mut cx), -1);
        for (kind, off) in [
            (BuilderKind::Global(GlobalB::default()), 3),
            (BuilderKind::Catch(Default::default()), 7),
        ] {
            let ob = object::new_plain(cx.sema);
            let mut b = Builder::new(kind);
            b.c.reg_offset = off;
            let bui = cx.sema.new_builder(b);
            cx.sema.objects[ob].builder = Some(bui);
            cx.push_scope(ob);
        }
        assert_eq!(em.get_register_offset(&mut cx), 3);
    }
}
