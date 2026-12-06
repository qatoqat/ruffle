// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ActionBlockEmitter.java (call)
//!
//! Owner: WP I3. Calls, constructs and operators.
//! The `show_instructions` listing (`printNamespaceSet`, `code_out`) is not ported.

use asc_sema::Cx;
use asc_sema::cx::NO_POS;
use asc_sema::idx::Atom;
use asc_sema::namespace::NsId;
use asc_sema::numeric::NumberUsage;
use asc_sema::runtime::*;

use super::{AbcEmitter, InstrKind};

impl AbcEmitter {
    /// The opcode(s) of binary operator `op_index` (`BINARY_*`); with
    /// `es4_numerics` and a non-default `use` pragma, the `_p` forms.
    // java: ActionBlockEmitter.java:4342 InvokeBinary(int, NumberUsage)
    pub fn invoke_binary(&mut self, cx: &mut Cx, op_index: i32, number_usage: Option<NumberUsage>) {
        self.show_line_number();
        self.flush_debug_info(cx);

        let mut param = 0;
        let mut use_param = false;
        if cx.sema.statics.es4_numerics {
            // Java dereferences `numberUsage` without a null check here.
            let nu = number_usage.expect("asc: InvokeBinary without a NumberUsage (NPE)");
            if !nu.is_default() {
                param = nu.encode();
                use_param = true;
            }
        }

        self.last_in = InstrKind::Other;

        match op_index {
            // Integer operators
            BINARY_BINARY_PLUS_OP_II => self.op_add_i(),
            BINARY_BINARY_PLUS_OP => {
                if use_param {
                    self.op_add_p(param)
                } else {
                    self.op_add()
                }
            }
            BINARY_BINARY_MINUS_OP_II => self.op_subtract_i(),
            BINARY_BINARY_MINUS_OP => {
                if use_param {
                    self.op_subtract_p(param)
                } else {
                    self.op_subtract()
                }
            }
            BINARY_MULTIPLY_OP_II => self.op_multiply_i(),
            BINARY_MULTIPLY_OP => {
                if use_param {
                    self.op_multiply_p(param)
                } else {
                    self.op_multiply()
                }
            }
            BINARY_DIVIDE_OP => {
                if use_param {
                    self.op_divide_p(param)
                } else {
                    self.op_divide()
                }
            }
            BINARY_MODULUS_OP => {
                if use_param {
                    self.op_modulo_p(param)
                } else {
                    self.op_modulo()
                }
            }
            BINARY_LEFT_SHIFT_OP_II | BINARY_LEFT_SHIFT_OP => self.op_lshift(),
            BINARY_RIGHT_SHIFT_OP_II | BINARY_RIGHT_SHIFT_OP => self.op_rshift(),
            BINARY_UNSIGNED_RIGHT_SHIFT_OP_II | BINARY_UNSIGNED_RIGHT_SHIFT_OP => self.op_urshift(),
            BINARY_LESS_THAN_OP => self.op_lessthan(),
            BINARY_GREATER_THAN_OP => self.op_greaterthan(),
            BINARY_LESS_THAN_OR_EQUAL_OP => self.op_lessequals(),
            BINARY_GREATER_THAN_OR_EQUAL_OP => self.op_greaterequals(),
            BINARY_EQUALS_OP_II | BINARY_EQUALS_OP => self.op_equals(),
            BINARY_STRICT_EQUALS_OP_II | BINARY_STRICT_EQUALS_OP => self.op_strictequals(),
            BINARY_NOT_EQUALS_OP_II | BINARY_NOT_EQUALS_OP => {
                self.op_equals();
                self.op_not();
            }
            BINARY_STRICT_NOT_EQUALS_OP_II | BINARY_STRICT_NOT_EQUALS_OP => {
                self.op_strictequals();
                self.op_not();
            }
            BINARY_BITWISE_AND_OP_II | BINARY_BITWISE_AND_OP => self.op_bitand(),
            BINARY_BITWISE_XOR_OP_II | BINARY_BITWISE_XOR_OP => self.op_bitxor(),
            BINARY_BITWISE_OR_OP_II | BINARY_BITWISE_OR_OP => self.op_bitor(),
            BINARY_LOGICAL_AND_OP_II
            | BINARY_LOGICAL_AND_OP
            | BINARY_LOGICAL_OR_OP_II
            | BINARY_LOGICAL_OR_OP => {
                // these aren't used
            }
            // Generic operators that return int
            BINARY_INSTANCEOF_OP => self.op_instanceof(),
            BINARY_IN_OP => self.op_in(),
            BINARY_IS_LATE_OP => self.op_istypelate(),
            BINARY_AS_LATE_OP => self.op_astypelate(),
            _ => {}
        }
    }

    // java: ActionBlockEmitter.java:4494 ApplyType(int)
    pub fn apply_type(&mut self, cx: &mut Cx, size: i32) {
        self.show_line_number();
        self.flush_debug_info(cx);
        self.op_apply_type(size);
    }

    /// A closure is an object that captures the environment of some code.
    // java: ActionBlockEmitter.java:4526 InvokeClosure(boolean, int)
    pub fn invoke_closure(&mut self, cx: &mut Cx, as_construct: bool, size: i32) {
        self.show_line_number();
        self.flush_debug_info(cx);
        self.last_in = InstrKind::Other;
        self.op_callfunction(as_construct, size);
    }

    // java: ActionBlockEmitter.java:4548 ConstructProperty(String, ObjectList, int, boolean, boolean, boolean)
    pub fn construct_property(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        qualifiers: &[NsId],
        size: i32,
        is_qualified: bool,
        is_super: bool,
        is_attr: bool,
    ) {
        self.call_property_common(
            cx,
            name,
            qualifiers,
            size,
            is_qualified,
            is_super,
            is_attr,
            true, // is_new
            false,
        );
    }

    // java: ActionBlockEmitter.java:4553 CallProperty(String, ObjectList, int, boolean, boolean, boolean, boolean)
    pub fn call_property(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        qualifiers: &[NsId],
        size: i32,
        is_qualified: bool,
        is_super: bool,
        is_attr: bool,
        is_lex: bool,
    ) {
        self.call_property_common(
            cx,
            name,
            qualifiers,
            size,
            is_qualified,
            is_super,
            is_attr,
            false, // is_new
            is_lex,
        );
    }

    // java: ActionBlockEmitter.java:4558 callPropertyCommon(String, ObjectList, int, boolean, boolean, boolean, boolean, boolean)
    pub fn call_property_common(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        qualifiers: &[NsId],
        size: i32,
        is_qualified: bool,
        is_super: bool,
        is_attr: bool,
        is_new: bool,
        is_lex: bool,
    ) {
        self.show_line_number();
        self.flush_debug_info(cx);

        self.last_ip = self.get_ip();

        let name_index = if cx.atoms.str(name) == "*" {
            0 // any name
        } else {
            self.add_utf8(cx, name) as u32
        };

        let index = self.qualified_or_multiname(cx, name_index, qualifiers, is_qualified, is_attr);

        if is_super {
            self.op_callsuper(index, size);
        } else if is_new {
            self.op_constructproperty(index, size);
        } else if is_lex {
            self.op_callproplex(index, size);
        } else {
            self.op_callproperty(index, size);
        }

        self.last_in = InstrKind::Other;
    }

    // java: ActionBlockEmitter.java:4637 InvokeMethod(boolean, int, int)
    pub fn invoke_method(&mut self, cx: &mut Cx, local_dispatch: bool, method_id: i32, size: i32) {
        self.show_line_number();
        self.flush_debug_info(cx);
        self.last_in = InstrKind::Other;
        if local_dispatch {
            self.op_callmethod(method_id, size);
        } else {
            self.op_callstatic(method_id, size);
        }
    }

    // java: ActionBlockEmitter.java:4662 InvokeSuper(boolean, int)
    pub fn invoke_super(&mut self, cx: &mut Cx, construct: bool, size: i32) {
        self.show_line_number();
        self.flush_debug_info(cx);
        self.last_in = InstrKind::Other;
        if construct {
            self.op_constructsuper(size);
        } else {
            cx.internal_error(NO_POS, "internal error in InvokeSuper()");
        }
    }

    /// The opcode(s) of unary operator `operator_id` (`UNARY_*`); `data` is
    /// the local register of the `*LocalOp` forms.
    // java: ActionBlockEmitter.java:4692 InvokeUnary(int, int, int, Namespaces, NumberUsage)
    pub fn invoke_unary(
        &mut self,
        cx: &mut Cx,
        operator_id: i32,
        size: i32,
        data: i32,
        used_def_namespaces: &[NsId],
        number_usage: Option<NumberUsage>,
    ) {
        let _ = size; // listing only
        self.show_line_number();

        let mut param = 0;
        let mut use_param = false;
        if cx.sema.statics.es4_numerics
            && let Some(nu) = number_usage
            && !nu.is_default()
        {
            param = nu.encode();
            use_param = true;
        }

        self.flush_debug_info(cx);

        self.last_in = InstrKind::Other;

        match operator_id {
            UNARY_TYPEOF_OP_B => self.push_typeof_string(cx, "boolean"),
            UNARY_TYPEOF_OP_I | UNARY_TYPEOF_OP_D => self.push_typeof_string(cx, "number"),
            // The ES4 committee decided this should return number
            UNARY_TYPEOF_OP_M => self.push_typeof_string(cx, "number"),
            UNARY_TYPEOF_OP_S => self.push_typeof_string(cx, "string"),
            UNARY_TYPEOF_OP_U => self.push_typeof_string(cx, "undefined"),
            UNARY_TYPEOF_OP => self.op_typeof(),
            UNARY_INCREMENT_OP => {
                if use_param {
                    self.op_increment_p(param)
                } else {
                    self.op_increment()
                }
            }
            UNARY_INCREMENT_OP_I => self.op_increment_i(),
            UNARY_INCREMENT_LOCAL_OP => {
                if use_param {
                    self.op_inclocal_p(data, param)
                } else {
                    self.op_inclocal(data)
                }
            }
            UNARY_INCREMENT_LOCAL_OP_I => self.op_inclocal_i(data),
            UNARY_DECREMENT_OP => {
                if use_param {
                    self.op_decrement_p(param)
                } else {
                    self.op_decrement()
                }
            }
            UNARY_DECREMENT_OP_I => self.op_decrement_i(),
            UNARY_DECREMENT_LOCAL_OP => {
                if use_param {
                    self.op_declocal_p(data, param)
                } else {
                    self.op_declocal(data)
                }
            }
            UNARY_DECREMENT_LOCAL_OP_I => self.op_declocal_i(data),
            UNARY_UNARY_PLUS_OP_I => {
                // do nothing
            }
            UNARY_UNARY_PLUS_OP => self.op_convert_d(),
            UNARY_UNARY_PLUS_OP_M => self.op_convert_m(),
            UNARY_UNARY_MINUS_OP_I | UNARY_UNARY_MINUS_OP => {
                if use_param {
                    self.op_negate_p(param)
                } else {
                    self.op_negate()
                }
            }
            UNARY_LOGICAL_NOT_OP_B | UNARY_LOGICAL_NOT_OP_I => self.op_not(),
            UNARY_PUT => {
                let index = self.multiname_late(cx, used_def_namespaces, false);
                self.op_setproperty(index);
            }
            UNARY_GET => {
                let index = self.multiname_late(cx, used_def_namespaces, false);
                self.op_getproperty(index);
            }
            UNARY_LOGICAL_NOT_OP => self.op_not(),
            UNARY_HAS_MORE_NAMES => self.op_hasnext(),
            UNARY_DELETE_OP => {
                let index = self.multiname_late(cx, used_def_namespaces, false);
                self.op_delproperty(index);
            }
            UNARY_BITWISE_NOT_OP_I | UNARY_BITWISE_NOT_OP => self.op_bitnot(),
            UNARY_NEXT_NAME => self.op_nextname(),
            UNARY_NEXT_VALUE => self.op_nextvalue(),
            UNARY_VOID_OP => {}
            UNARY_TO_XML_STRING => self.op_esc_xelem(),
            UNARY_TO_XML_ATTR_STRING => self.op_esc_xattr(),
            UNARY_CHECK_FILTER_OP => self.op_checkfilter(),
            _ => {
                // ISSUE: error
            }
        }
    }

    /// `Pushstring` of the constant `typeof` result `s`.
    // java: n/a — `ab.addUtf8Constant(ConstantUtf8Info("…")); Pushstring(…)` in the UNARY_TypeofOp_* arms of ActionBlockEmitter.java:4692 InvokeUnary
    fn push_typeof_string(&mut self, cx: &mut Cx, s: &str) {
        let atom = cx.atoms.intern(s);
        let str_index = self.add_utf8(cx, atom);
        self.op_pushstring(str_index);
    }
}

#[cfg(test)]
mod tests {
    use asc_abc::consts::op;
    use asc_sema::namespace::NsKind;

    use super::super::property::tests::{mns, ns, session, utf8};
    use super::*;
    use crate::block::MnKey;

    #[test]
    fn call_property_variants() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let a = ns(&mut cx, NsKind::Public, "");
        let b = ns(&mut cx, NsKind::Internal, "p");
        let trace = cx.atoms.intern("trace");
        em.call_property(&mut cx, trace, &[a, b], 1, false, false, false, true);
        em.call_property(&mut cx, trace, &[a], 2, true, false, false, false);
        em.construct_property(&mut cx, trace, &[a], 0, true, false, false);
        em.call_property(&mut cx, trace, &[a], 0, true, true, false, false);
        assert_eq!(utf8(&em), ["trace", "", "p"]);
        assert_eq!(
            mns(&em),
            [
                MnKey::Multiname {
                    name: 1,
                    nss: 1,
                    attr: false
                },
                MnKey::QName {
                    name: 1,
                    ns: 1,
                    attr: false
                },
            ]
        );
        assert_eq!(
            em.ab.code,
            [
                op::CALLPROPLEX,
                1,
                1,
                op::CALLPROPERTY,
                2,
                2,
                op::CONSTRUCTPROP,
                2,
                0,
                op::CALLSUPER,
                2,
                0,
            ]
        );
    }

    #[test]
    fn operators() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        em.invoke_binary(&mut cx, BINARY_STRICT_NOT_EQUALS_OP, None);
        em.invoke_binary(&mut cx, BINARY_BINARY_PLUS_OP_II, None);
        em.invoke_binary(&mut cx, BINARY_LOGICAL_AND_OP, None);
        em.invoke_unary(&mut cx, UNARY_TYPEOF_OP_S, 1, -1, &[], None);
        em.invoke_unary(&mut cx, UNARY_INCREMENT_LOCAL_OP_I, 1, 5, &[], None);
        em.invoke_unary(&mut cx, UNARY_UNARY_PLUS_OP_I, 1, -1, &[], None);
        em.invoke_method(&mut cx, true, 3, 0);
        em.invoke_closure(&mut cx, true, 2);
        assert_eq!(utf8(&em), ["string"]);
        assert_eq!(
            em.ab.code,
            [
                op::STRICTEQUALS,
                op::NOT,
                op::ADD_I,
                op::PUSHSTRING,
                1,
                op::INCLOCAL_I,
                5,
                op::CALLMETHOD,
                3,
                0,
                op::CONSTRUCT,
                2,
            ]
        );
    }

    #[test]
    fn invoke_super_without_construct_is_an_internal_error() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        em.invoke_super(&mut cx, false, 0);
        assert!(em.ab.code.is_empty());
        assert_eq!(cx.error_count(), 1);
    }
}
