// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of CodeGenerator.java (expr)
//!
//! Owner: WP H1. The `evaluate` arms for `QualifiedIdentifierNode`, `QualifiedExpressionNode`, `ThisExpressionNode`, `LiteralBooleanNode`, `LiteralNullNode`, `LiteralNumberNode`, `LiteralStringNode`, `LiteralRegExpNode`, `LiteralObjectNode`, `LiteralFieldNode`, `LiteralArrayNode`, `LiteralVectorNode`, `EmptyElementNode`, `UnaryExpressionNode`, `BinaryExpressionNode`, `ConditionalExpressionNode`, `ListNode`, `IdentifierNode`, `ToObjectNode`, `LoadRegisterNode`, `StoreRegisterNode`, `RegisterNode`, `HasNextNode`, `BoxNode`, `CoerceNode`, `SuperExpressionNode`, `LiteralXMLNode`, `ErrorNode`, `RestExpressionNode`, `ParenListExpressionNode`, `ParenExpressionNode`, `TypeExpressionNode`,
//! and the helper `If(Context, Node)` (shared with H3's `IfStatementNode`).
//!
//! Java's `if (debug)` trace blocks are dropped (`debug` is `false`,
//! PORTING.md §5).

use asc_sema::Cx;
use asc_sema::flow::defuse::in_terminal_block;
use asc_sema::idx::{Atom, NodeId, ObjId};
use asc_sema::jvm::Wtf8Buf;
use asc_sema::namespace::{NsId, NsKind};
use asc_sema::runtime::*;
use asc_sema::slot::call_seq::{PUSH_OPD1, PUSH_THIS};
use asc_sema::types::{ti_get_name_cx, ti_get_type_id};
use asc_sema::value::{QName, Value};
use asc_syntax::ast::{
    ArgumentList, BinaryExpression, BoxExpr, Coerce, ConditionalExpression, HasNext, List,
    LiteralArray, LiteralBoolean, LiteralField, LiteralNull, LiteralNumber, LiteralObject,
    LiteralRegExp, LiteralString, LiteralVector, LiteralXml, LoadRegister, NumberConstant,
    QualifiedExpression, QualifiedIdentifier, Register, StoreRegister, SuperExpression, ToObject,
    TokenKind, TypeExpression, UnaryExpression, query,
};

use super::CodeGenerator;

/// `TypeValue.getTypeId()` of a node's `TypeValue` field (`null` is an NPE).
// java: n/a — `node.type.getTypeId()` on a field typed `TypeValue`
fn type_value_id(cx: &Cx, t: Option<ObjId>) -> i32 {
    let t = t.expect("asc: NPE: TypeValue field is null in CodeGenerator");
    cx.sema.type_data(cx.sema.as_type(t)).type_id
}

/// `new Namespaces()` + `add(cx.publicNamespace())`.
// java: n/a — the `Namespaces` list built by several arms
fn public_namespaces(cx: &mut Cx) -> [NsId; 1] {
    [cx.public_namespace()]
}

/// The `ArgumentListNode.items` of an element list (`null` items are NPEs
/// in Java's `evaluate`).
// java: n/a — `node.elementlist.items.get(i)`
fn arg_item(cx: &Cx, list: NodeId, i: usize) -> NodeId {
    cx.ast.get::<ArgumentList>(list).items[i].expect("asc: NPE: null list item in CodeGenerator")
}

/// The `String.substring(begin, end)` of a WTF-8 string, in UTF-16 units.
// java: n/a — `String.substring(int, int)` on the Java string
fn substring(units: &[u16], begin: usize, end: usize) -> Wtf8Buf {
    Wtf8Buf::from_utf16(&units[begin..end])
}

impl CodeGenerator<'_> {
    /// The used-namespaces set on top of `used_namespaces_sets`
    /// (`used_namespaces_sets.back()`), as namespace handles.
    // java: n/a — `used_namespaces_sets.back()` (ObjectList.back() on an empty list throws)
    fn used_namespaces_back(&self, cx: &Cx) -> Vec<NsId> {
        let set = *self
            .used_namespaces_sets
            .last()
            .expect("asc: used_namespaces_sets.back() on an empty list");
        cx.ast.ns_lists[set]
            .iter()
            .map(|&o| cx.sema.as_ns(o))
            .collect()
    }

    // java: CodeGenerator.java:137 evaluate(Context, QualifiedIdentifierNode)
    pub fn qualified_identifier(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if let Some(qualifier) = cx.ast.get::<QualifiedIdentifier>(id).qualifier {
            self.eval(cx, qualifier);
            let name = QName::new(Some(cx.public_namespace()), cx.atoms.intern("Namespace"));
            self.em.check_type(cx, &name);
        }
        None
    }

    // java: CodeGenerator.java:157 evaluate(Context, QualifiedExpressionNode)
    pub fn qualified_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let node = cx.ast.get::<QualifiedExpression>(id);
        // node.nss == null means static namespace qualifier
        if let (Some(qualifier), None) = (node.qual.qualifier, &node.nss) {
            self.eval(cx, qualifier);
            let name = QName::new(Some(cx.public_namespace()), cx.atoms.intern("Namespace"));
            self.em.check_type(cx, &name);
        }
        None
    }

    // java: CodeGenerator.java:177 evaluate(Context, ThisExpressionNode)
    pub fn this_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = id;
        if cx.get_scopes().len() == 1 {
            self.em.get_global_scope(cx);
        } else {
            self.em.load_this(cx); // reg 1 always holds 'this'
        }
        None
    }

    // java: CodeGenerator.java:200 evaluate(Context, LiteralBooleanNode)
    pub fn literal_boolean(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let LiteralBoolean { value, void_result } = *cx.ast.get::<LiteralBoolean>(id);
        if !void_result {
            self.em.push_boolean(cx, value);
        }
        None
    }

    // java: CodeGenerator.java:219 evaluate(Context, LiteralNullNode)
    pub fn literal_null(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let LiteralNull { void_result } = *cx.ast.get::<LiteralNull>(id);
        if !void_result {
            self.em.push_null(cx);
        }
        None
    }

    // java: CodeGenerator.java:238 evaluate(Context, LiteralNumberNode)
    pub fn literal_number(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let node = *cx.ast.get::<LiteralNumber>(id);
        if !node.void_result {
            let value = node
                .numeric_value
                .expect("asc: NPE: LiteralNumberNode.numericValue is null in CodeGenerator");
            let type_id = type_value_id(cx, node.r#type);
            self.em.push_number(cx, value, type_id);
        }
        None
    }

    // java: CodeGenerator.java:257 evaluate(Context, LiteralStringNode)
    pub fn literal_string(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let node = *cx.ast.get::<LiteralString>(id);
        if !node.void_result {
            self.em.push_string(cx, node.value);
        }
        None
    }

    // java: CodeGenerator.java:276 evaluate(Context, LiteralRegExpNode)
    pub fn literal_reg_exp(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let node = *cx.ast.get::<LiteralRegExp>(id);
        if !node.void_result {
            let namespaces = public_namespaces(cx);
            let reg_exp = cx.atoms.intern("RegExp");

            self.em.find_property(
                cx,
                reg_exp,
                &namespaces,
                true,  /*is_strict*/
                true,  /*is_qualified*/
                false, /*is_attr*/
            );
            self.em.get_property(
                cx,
                reg_exp,
                &namespaces,
                true,  /*is_qualified*/
                false, /*is_super*/
                false, /*is_attr*/
            );
            // `String` indices are UTF-16 units.
            let units: Vec<u16> = cx.atoms.wtf8(node.value).code_units().collect();
            let end_index = units.iter().rposition(|&u| u == u16::from(b'/'));
            let length = units.len();
            match end_index {
                // if there were options after the terminator
                Some(end) if end > 0 && end < length - 1 => {
                    // parser has already validated that the flag(s) are valid (i.e. are made up of
                    //  at most one occurance of the characters g i m
                    let source = substring(&units, 1, end); // skip over '/' sentinals
                    let flags = substring(&units, end + 1, length);
                    let source = cx.atoms.intern_wtf8(source.as_wtf8());
                    let flags = cx.atoms.intern_wtf8(flags.as_wtf8());
                    self.em.push_string(cx, source);
                    self.em.push_string(cx, flags);
                    self.em.invoke_closure(cx, true, 2);
                }
                _ => {
                    // QUIRK: Java's `substring(1, length-1)` throws on a
                    // one-unit value; the parser never produces one.
                    let source = substring(&units, 1, length - 1); // skip over '/' sentinals
                    let source = cx.atoms.intern_wtf8(source.as_wtf8());
                    self.em.push_string(cx, source);
                    self.em.invoke_closure(cx, true, 1);
                }
            }
        }
        None
    }

    // java: CodeGenerator.java:314 evaluate(Context, LiteralObjectNode)
    pub fn literal_object(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let LiteralObject {
            fieldlist,
            void_result,
        } = *cx.ast.get::<LiteralObject>(id);
        if let Some(fieldlist) = fieldlist {
            self.eval(cx, fieldlist);
        }

        let size = match fieldlist {
            Some(fieldlist) => query::size(cx.ast, fieldlist),
            None => 0,
        };
        self.em.new_object(cx, size);

        if void_result {
            self.em.pop(cx);
        }
        None
    }

    // java: CodeGenerator.java:340 evaluate(Context, LiteralFieldNode)
    pub fn literal_field(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let LiteralField { name, value, r#ref } = *cx.ast.get::<LiteralField>(id);
        if let Some(r) = r#ref {
            let name = cx.sema.refs[r].name;
            self.em.push_string(cx, name);
        } else {
            let name = name.expect("asc: NPE: LiteralFieldNode.name is null");
            self.eval(cx, name);
            self.em.to_string(cx);
        }

        let value = value.expect("asc: NPE: LiteralFieldNode.value is null");
        self.eval(cx, value);
        None
    }

    // java: CodeGenerator.java:367 evaluate(Context, LiteralArrayNode)
    pub fn literal_array(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let LiteralArray {
            elementlist,
            void_result,
            ..
        } = *cx.ast.get::<LiteralArray>(id);
        let size = match elementlist {
            Some(list) => query::size(cx.ast, list),
            None => 0,
        };
        if self.c_call_sequence {
            if let Some(list) = elementlist {
                self.eval(cx, list);
            }
            self.em.push_null(cx);
        } else if let Some(list) = elementlist {
            self.eval(cx, list);
        }
        self.em.new_array(cx, size);

        if void_result {
            self.em.pop(cx);
        }
        None
    }

    // java: CodeGenerator.java:404 evaluate(Context, LiteralVectorNode)
    pub fn literal_vector(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let LiteralVector {
            elementlist,
            r#type,
            void_result,
            ..
        } = *cx.ast.get::<LiteralVector>(id);

        let vec_name = cx.atoms.intern("__AS3__.vec");
        let vec_ns = [cx.get_namespace(vec_name, NsKind::Public)];
        let vector = cx.atoms.intern("Vector");
        self.em.find_property(
            cx, vector, &vec_ns, true,  /*is_strict*/
            false, /*is_qualified*/
            false, /*is_attribute*/
        );
        let ty = r#type.expect("asc: NPE: LiteralVectorNode.type is null");
        self.eval(cx, ty);

        let n_elements = match elementlist {
            Some(list) => query::size(cx.ast, list),
            None => 0,
        };

        let int_type = cx.int_type();
        let int_id = cx.sema.type_data(int_type).type_id;
        self.em
            .push_number(cx, NumberConstant::Int(n_elements), int_id);
        self.em.invoke_closure(cx, true /* construct */, 1);

        if let Some(list) = elementlist {
            let elements_nss = public_namespaces(cx);

            let size = cx.ast.get::<ArgumentList>(list).items.len();
            for i in 0..size {
                let item = arg_item(cx, list, i);
                //  Keep the new Vector on the stack
                self.em.dup(cx);

                //  Push the index
                let int_type = cx.int_type();
                let int_id = cx.sema.type_data(int_type).type_id;
                self.em
                    .push_number(cx, NumberConstant::Int(i as i32), int_id);

                //  Push the value
                self.eval(cx, item);

                //  setproperty with null operand => use indexed access
                self.em
                    .set_property_late(cx, false, false, false, &elements_nss, false);
            }
        }

        if void_result {
            self.em.pop(cx);
        }
        None
    }

    // java: CodeGenerator.java:453 evaluate(Context, EmptyElementNode)
    pub fn empty_element(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = id;
        self.em.push_undefined(cx);
        None
    }

    /// There are two kinds of unary operators: those that operate on
    /// references; and those that operate on values. The reference operators
    /// (Get, Put, Delete, Call, Construct) are implemented as methods in the
    /// ObjectValue. The value operators are implemented as methods of the
    /// global object.
    // java: CodeGenerator.java:2201 evaluate(Context, UnaryExpressionNode)
    pub fn unary_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let node = *cx.ast.get::<UnaryExpression>(id);
        match node.op {
            TokenKind::Void => {
                if !query::is_literal_number(cx.ast, node.expr) {
                    query::void_result(cx.ast, node.expr);
                    self.eval(cx, node.expr);
                }
                if !node.void_result {
                    self.em.push_undefined(cx);
                }
            }
            _ => {
                let slot = node
                    .slot
                    .expect("asc: NPE: UnaryExpressionNode.slot is null in CodeGenerator");
                let call_seq = cx.sema.slots[slot].call_seq;
                if call_seq & PUSH_THIS != 0 {
                    self.em.get_global_scope(cx);
                }
                if call_seq & PUSH_OPD1 != 0 {
                    if node.op == TokenKind::Typeof {
                        // its possible to use an expression which contains typeof as the argument to another typeof
                        let old_in_typeof = self.in_typeof;
                        // typeof undeclaredVar should not through RTE, use flag to force non-strict property lookup in MemberExpressionNode
                        self.in_typeof = true;
                        self.eval(cx, node.expr);
                        self.in_typeof = old_in_typeof;
                    } else {
                        self.eval(cx, node.expr);
                    }
                }
                let method_id = cx.sema.slots[slot].get_method_id();
                let used = self.used_namespaces_back(cx);
                let number_usage = node.number_usage.map(|u| cx.sema.number_usages[u]);
                self.em
                    .invoke_unary(cx, method_id, 0, -1, &used, number_usage);
                if node.void_result {
                    self.em.pop(cx);
                }
            }
        }
        None
    }

    // java: CodeGenerator.java:2258 evaluate(Context, BinaryExpressionNode)
    pub fn binary_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let node = *cx.ast.get::<BinaryExpression>(id);

        if node.op == TokenKind::Empty {
            self.eval(cx, node.lhs);
        } else {
            let slot = node
                .slot
                .expect("asc: NPE: BinaryExpressionNode.slot is null in CodeGenerator");
            let method_id = cx.sema.slots[slot].get_method_id();
            let lhs_type_id = |cx: &Cx| {
                node.lhstype
                    .map_or(TYPE_NONE, |t| ti_get_type_id(cx.sema, t))
            };
            match method_id {
                BINARY_LOGICAL_AND_OP_II | BINARY_LOGICAL_AND_OP_BB => {
                    self.eval(cx, node.lhs);
                    self.em.dup(cx);
                    self.em.if_(cx, IF_FALSE); // if false, jump past then actions
                    self.em.pop(cx);
                    self.eval(cx, node.rhs);
                    let ip = self.em.get_ip();
                    self.em.patch_if(cx, ip); // patch target of if jump
                }
                BINARY_LOGICAL_AND_OP => {
                    self.eval(cx, node.lhs);
                    self.em.dup(cx);
                    let t = lhs_type_id(cx);
                    self.em.to_boolean(cx, t);
                    self.em.to_native_bool(cx);
                    self.em.if_(cx, IF_FALSE); // if false, jump past then actions
                    self.em.pop(cx);
                    self.eval(cx, node.rhs);
                    let ip = self.em.get_ip();
                    self.em.patch_if(cx, ip); // patch target of if jump
                }
                BINARY_LOGICAL_OR_OP_II | BINARY_LOGICAL_OR_OP_BB => {
                    self.eval(cx, node.lhs);
                    self.em.dup(cx);
                    self.em.if_(cx, IF_TRUE); // if true, jump past then actions
                    self.em.pop(cx);
                    self.eval(cx, node.rhs);
                    let ip = self.em.get_ip();
                    self.em.patch_if(cx, ip); // patch target of if jumps
                }
                BINARY_LOGICAL_OR_OP => {
                    self.eval(cx, node.lhs);
                    self.em.dup(cx);
                    let t = lhs_type_id(cx);
                    self.em.to_boolean(cx, t);
                    self.em.to_native_bool(cx);
                    self.em.if_(cx, IF_TRUE); // if false, jump past then actions
                    self.em.pop(cx);
                    self.eval(cx, node.rhs);
                    let ip = self.em.get_ip();
                    self.em.patch_if(cx, ip); // patch target of if jumps
                }
                // BINARY_AsOp: static version, not yet implemented
                BINARY_IS_OP | BINARY_AS_OP => {
                    self.eval(cx, node.lhs);
                }
                _ => {
                    if !self.traverse_binop_right_to_left {
                        self.eval(cx, node.lhs);
                        self.eval(cx, node.rhs);
                    } else {
                        self.eval(cx, node.rhs);
                        self.eval(cx, node.lhs);
                    }

                    let number_usage = node.number_usage.map(|u| cx.sema.number_usages[u]);
                    self.em.invoke_binary(cx, method_id, number_usage);
                }
            }
        }

        if node.void_result {
            self.em.pop(cx);
        }
        None
    }

    // java: CodeGenerator.java:2343 evaluate(Context, ConditionalExpressionNode)
    pub fn conditional_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let ConditionalExpression {
            condition,
            thenexpr,
            elseexpr,
            ..
        } = *cx.ast.get::<ConditionalExpression>(id);

        self.if_(cx, condition); // if false, jump past then actions
        self.eval(cx, thenexpr);
        if !in_terminal_block(cx.ast, cx.sema, thenexpr) {
            self.em.else_(cx); // jump past else actions
        }

        let ip = self.em.get_ip();
        self.em.patch_if(cx, ip); // patch target of if jump
        self.eval(cx, elseexpr);

        if !in_terminal_block(cx.ast, cx.sema, thenexpr) {
            let ip = self.em.get_ip();
            self.em.patch_else(cx, ip); // patch target of else jumps
        }
        None
    }

    // java: CodeGenerator.java:2414 evaluate(Context, ListNode)
    pub fn list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let size = cx.ast.get::<List>(id).items.len();
        for i in 0..size {
            let item = cx.ast.get::<List>(id).items[i]
                .expect("asc: NPE: null ListNode item in CodeGenerator");
            self.eval(cx, item);
        }
        None
    }

    /// The conditional jump for `if`/`?:`: when the condition is (a coerced)
    /// comparison as the last item of a list, its operands are evaluated and
    /// the negated comparison jump is emitted directly; otherwise the whole
    /// condition is evaluated and followed by `iffalse`.
    // java: CodeGenerator.java:2558 If(Context, Node)
    pub fn if_(&mut self, cx: &mut Cx, expr: NodeId) {
        // check if the condition matches one of the supported if comparisions
        let mut ben: Option<NodeId> = None;

        if let Some(ln) = cx.ast.try_get::<List>(expr) {
            let temp = *ln
                .items
                .last()
                .expect("asc: ListNode.items.last() on an empty list");
            if let Some(temp) = temp {
                if let Some(cn) = cx.ast.try_get::<Coerce>(temp) {
                    let e = cn.expr;
                    ben = cx.ast.is::<BinaryExpression>(e).then_some(e);
                } else {
                    ben = cx.ast.is::<BinaryExpression>(temp).then_some(temp);
                }
            }
        }

        // All `HAS_IF_*` are true (PORTING.md §5.4): only the `then` arms exist.
        let mut kind = IF_FALSE;
        if let Some(ben) = ben {
            let slot = cx
                .ast
                .get::<BinaryExpression>(ben)
                .slot
                .expect("asc: NPE: BinaryExpressionNode.slot is null in If()");
            kind = match cx.sema.slots[slot].get_method_id() {
                BINARY_LESS_THAN_OP => IF_NLT,
                BINARY_GREATER_THAN_OP => IF_NGT,
                BINARY_LESS_THAN_OR_EQUAL_OP => IF_NLE,
                BINARY_GREATER_THAN_OR_EQUAL_OP => IF_NGE,
                BINARY_EQUALS_OP_II | BINARY_EQUALS_OP => IF_NE,
                BINARY_NOT_EQUALS_OP_II | BINARY_NOT_EQUALS_OP => IF_EQ,
                BINARY_STRICT_EQUALS_OP_II | BINARY_STRICT_EQUALS_OP => IF_STRICTNE,
                BINARY_STRICT_NOT_EQUALS_OP_II | BINARY_STRICT_NOT_EQUALS_OP => IF_STRICTEQ,
                _ => IF_FALSE,
            };
        }

        match kind {
            IF_LT | IF_GE | IF_LE | IF_GT | IF_EQ | IF_NE | IF_STRICTEQ | IF_STRICTNE | IF_NLT
            | IF_NGE | IF_NLE | IF_NGT => {
                let ben = ben.expect("asc: a comparison kind implies a BinaryExpressionNode");
                let BinaryExpression { lhs, rhs, .. } = *cx.ast.get::<BinaryExpression>(ben);
                self.eval(cx, lhs);
                self.eval(cx, rhs);
                self.em.if_(cx, kind);
            }
            _ => {
                self.eval(cx, expr);
                self.em.if_(cx, kind); // if false, jump past then actions
            }
        }
    }

    // java: CodeGenerator.java:4105 evaluate(Context, IdentifierNode)
    pub fn identifier(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: CodeGenerator.java:4140 evaluate(Context, ToObjectNode)
    pub fn to_object(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let ToObject { expr } = *cx.ast.get::<ToObject>(id);
        self.eval(cx, expr);
        self.em.to_object(cx);
        None
    }

    // java: CodeGenerator.java:4147 evaluate(Context, LoadRegisterNode)
    pub fn load_register(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let LoadRegister {
            reg,
            r#type,
            void_result,
        } = *cx.ast.get::<LoadRegister>(id);
        self.eval(cx, reg);
        // CodeGenerator.getRegisterOffset (CodeGenerator.java:4953) has the
        // same body as the emitter's.
        let reg_offset = self.em.get_register_offset(cx);
        if !void_result {
            let index = cx.ast.get::<Register>(reg).index;
            let type_id = type_value_id(cx, r#type);
            self.em.load_register(cx, reg_offset + index, type_id);
        }
        None
    }

    // java: CodeGenerator.java:4158 evaluate(Context, StoreRegisterNode)
    pub fn store_register(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let StoreRegister {
            reg,
            expr,
            r#type,
            void_result,
        } = *cx.ast.get::<StoreRegister>(id);
        self.eval(cx, reg);
        let reg_offset = self.em.get_register_offset(cx);
        self.eval(cx, expr);
        if !void_result {
            self.em.dup(cx);
        }
        let index = cx.ast.get::<Register>(reg).index;
        let type_id = type_value_id(cx, r#type);
        // Emitter.StoreRegister(int, int) passes the name "".
        self.em
            .store_register(cx, reg_offset + index, type_id, Atom::EMPTY);
        None
    }

    /// Allocates the temp on the first visit: a `RegisterNode` shared by
    /// several nodes gets its number from the first path visited
    /// (PORTING.md A11).
    // java: CodeGenerator.java:4171 evaluate(Context, RegisterNode)
    pub fn register(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if cx.ast.get::<Register>(id).index < 0 {
            let t = self.em.allocate_temp();
            cx.ast.get_mut::<Register>(id).index = t;
        }
        None
    }

    // java: CodeGenerator.java:4180 evaluate(Context, HasNextNode)
    pub fn has_next(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let HasNext {
            object_register,
            index_register,
        } = *cx.ast.get::<HasNext>(id);
        self.eval(cx, object_register);
        self.eval(cx, index_register);
        let reg_offset = self.em.get_register_offset(cx);
        let object_index = cx.ast.get::<Register>(object_register).index;
        let index_index = cx.ast.get::<Register>(index_register).index;
        self.em
            .has_next(cx, reg_offset + object_index, reg_offset + index_index);
        None
    }

    // java: CodeGenerator.java:4190 evaluate(Context, BoxNode)
    pub fn box_(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let BoxExpr {
            expr,
            actual,
            void_result,
        } = *cx.ast.get::<BoxExpr>(id);
        self.eval(cx, expr);

        if !void_result {
            let type_id = type_value_id(cx, actual);
            match type_id {
                TYPE_BOOL => self.em.to_boolean(cx, type_id),
                TYPE_INT => self.em.to_double(cx, type_id), // RES what about decimal here
                _ => {}
            }
        }
        None
    }

    // java: CodeGenerator.java:4210 evaluate(Context, CoerceNode)
    pub fn coerce(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let Coerce {
            expr,
            actual,
            expected,
            void_result,
            is_explicit,
        } = *cx.ast.get::<Coerce>(id);
        self.eval(cx, expr);

        if void_result {
            return None;
        }
        let expected = expected.expect("asc: NPE: CoerceNode.expected is null");
        let actual_tv = actual.map(|a| cx.sema.type_infos[a].get_type_value());
        let actual_id = actual.map_or(TYPE_NONE, |a| ti_get_type_id(cx.sema, a));
        if is_explicit {
            // The `cx.xxxType()` calls stay behind Java's short circuits:
            // the well-known type accessors may allocate.
            match ti_get_type_id(cx.sema, expected) {
                TYPE_UINT => {
                    if actual_tv.is_none() || actual_tv != Some(cx.uint_type()) {
                        self.em.to_uint(cx);
                    }
                }
                // cn: TYPE_uint == TYPE_int for internal handling.  Must
                // explicitly compare against cx.uintType()
                TYPE_INT => {
                    // (Java keeps a commented-out uint test here.)
                    if actual_tv.is_none() || actual_tv != Some(cx.int_type()) {
                        self.em.to_int(cx);
                    }
                }
                TYPE_DOUBLE | TYPE_NUMBER => {
                    if actual_tv.is_none()
                        || !(actual_tv == Some(cx.double_type())
                            || actual_tv == Some(cx.number_type()))
                    {
                        self.em.to_double(cx, actual_id);
                    }
                }
                TYPE_DECIMAL => {
                    if cx.sema.statics.es4_numerics
                        && (actual_tv.is_none() || actual_tv != cx.decimal_type())
                    {
                        self.em.to_decimal(cx, actual_id);
                    }
                }
                TYPE_BOOLEAN => {
                    if actual_tv.is_none() || actual_tv != Some(cx.boolean_type()) {
                        self.em.to_boolean(cx, actual_id);
                    }
                }
                _ => {
                    let name = ti_get_name_cx(cx, expected);
                    self.em.check_type(cx, &name);
                }
            }
        } else {
            let name = ti_get_name_cx(cx, expected);
            self.em.check_type(cx, &name);
        }
        None
    }

    // java: CodeGenerator.java:4715 evaluate(Context, SuperExpressionNode)
    pub fn super_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        match cx.ast.get::<SuperExpression>(id).expr {
            Some(expr) => {
                self.eval(cx, expr);
            }
            None => self.em.load_this(cx),
        }
        None
    }

    // java: CodeGenerator.java:4812 evaluate(Context, LiteralXMLNode)
    pub fn literal_xml(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let LiteralXml {
            list,
            is_xmllist,
            void_result,
        } = *cx.ast.get::<LiteralXml>(id);
        if !void_result {
            let namespaces = public_namespaces(cx);

            let name = cx.atoms.intern(if is_xmllist { "XMLList" } else { "XML" });

            self.em.find_property(
                cx,
                name,
                &namespaces,
                true,  /*is_strict*/
                true,  /*is_qualified*/
                false, /*is_attr*/
            );
            self.em.get_property(
                cx,
                name,
                &namespaces,
                true,  /*is_qualified*/
                false, /*is_super*/
                false, /*is_attr*/
            );
            let list = list.expect("asc: NPE: LiteralXMLNode.list is null");
            self.eval(cx, list);
            self.em.invoke_closure(cx, true, 1);
        }
        None
    }

    // java: CodeGenerator.java:4860 evaluate(Context, ErrorNode)
    pub fn error(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let pos = query::pos(cx.ast, id);
        cx.internal_error(pos, "ErrorNode not yet implemented");
        None
    }

    // java: CodeGenerator.java:4866 evaluate(Context, RestExpressionNode)
    pub fn rest_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let pos = query::pos(cx.ast, id);
        cx.internal_error(pos, "RestExpressionNode not yet implemented");
        None
    }

    // java: CodeGenerator.java:4877 evaluate(Context, ParenListExpressionNode)
    pub fn paren_list_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let pos = query::pos(cx.ast, id);
        cx.internal_error(pos, "ParenListExpressionNode not yet implemented");
        None
    }

    // java: CodeGenerator.java:4883 evaluate(Context, ParenExpressionNode)
    pub fn paren_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let pos = query::pos(cx.ast, id);
        cx.internal_error(pos, "ParenExpressionNode not yet implemented");
        None
    }

    // java: CodeGenerator.java:5126 evaluate(Context, TypeExpressionNode)
    pub fn type_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let expr = cx
            .ast
            .get::<TypeExpression>(id)
            .expr
            .expect("asc: NPE: TypeExpressionNode.expr is null");
        self.eval(cx, expr)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use asc_abc::consts::op;
    use asc_sema::diag::Diagnostic;
    use asc_sema::idx::{FileId, SlotId};
    use asc_sema::session::{Options, Session};
    use asc_sema::slot::Slot;
    use asc_sema::slot::call_seq::CALL_BINARY;
    use asc_sema::types::get_default_type_info;
    use asc_syntax::ast::{NodeKind, ParseError};

    use super::*;
    use crate::emitter::AbcEmitter;

    fn session() -> (Session, FileId) {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("t.as"));
        (sess, f)
    }

    fn alloc(cx: &mut Cx, kind: NodeKind) -> NodeId {
        let f = cx.file;
        cx.ast.alloc(f, 1, kind)
    }

    fn boolean(cx: &mut Cx, value: bool) -> NodeId {
        alloc(
            cx,
            NodeKind::LiteralBoolean(LiteralBoolean {
                value,
                void_result: false,
            }),
        )
    }

    fn string(cx: &mut Cx, s: &str, void_result: bool) -> NodeId {
        let value = cx.atoms.intern(s);
        alloc(
            cx,
            NodeKind::LiteralString(LiteralString {
                value,
                delimiter: Default::default(),
                void_result,
            }),
        )
    }

    fn list(cx: &mut Cx, items: &[NodeId]) -> NodeId {
        alloc(
            cx,
            NodeKind::List(Box::new(List {
                items: items.iter().map(|&i| Some(i)).collect(),
                values: Vec::new(),
            })),
        )
    }

    fn binary_slot(cx: &mut Cx, method_id: i32) -> SlotId {
        let mut slot = Slot::new_method(None, -1);
        slot.attrs(CALL_BINARY, method_id);
        cx.sema.slots.push(slot)
    }

    fn binary(cx: &mut Cx, lhs: NodeId, rhs: NodeId, method_id: i32) -> NodeId {
        let slot = Some(binary_slot(cx, method_id));
        alloc(
            cx,
            NodeKind::BinaryExpression(BinaryExpression {
                lhs,
                rhs,
                op: TokenKind::LogicalAnd,
                slot,
                lhstype: None,
                rhstype: None,
                number_usage: None,
                void_result: false,
            }),
        )
    }

    fn utf8(em: &AbcEmitter) -> Vec<String> {
        em.ab
            .pools
            .utf8
            .iter()
            .map(|b| String::from_utf8(b.to_vec()).unwrap())
            .collect()
    }

    #[test]
    fn literals_push_their_value_unless_void() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let mut cg = CodeGenerator::new(&mut em);
        let t = boolean(&mut cx, true);
        let s = string(&mut cx, "hello", false);
        let v = string(&mut cx, "dropped", true);
        let n = alloc(
            &mut cx,
            NodeKind::LiteralNull(LiteralNull { void_result: false }),
        );
        let l = list(&mut cx, &[t, s, v, n]);
        cg.eval(&mut cx, l);
        let code = &cg.em.ab.code;
        assert_eq!(code[0], op::PUSHTRUE);
        assert_eq!(code[1], op::PUSHSTRING);
        assert_eq!(code[code.len() - 1], op::PUSHNULL);
        assert!(utf8(cg.em).contains(&"hello".to_owned()));
        assert!(!utf8(cg.em).contains(&"dropped".to_owned()));
        assert_eq!(cx.diags.len(), 0);
    }

    #[test]
    fn regexp_literal_splits_source_and_flags() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let mut cg = CodeGenerator::new(&mut em);
        let a = cx.atoms.intern("/a\u{e9}/b/gi");
        let with_flags = alloc(
            &mut cx,
            NodeKind::LiteralRegExp(LiteralRegExp {
                value: a,
                void_result: false,
            }),
        );
        let b = cx.atoms.intern("/x\u{e9}y/");
        let plain = alloc(
            &mut cx,
            NodeKind::LiteralRegExp(LiteralRegExp {
                value: b,
                void_result: false,
            }),
        );
        cg.eval(&mut cx, with_flags);
        cg.eval(&mut cx, plain);
        let pool = utf8(cg.em);
        for s in ["RegExp", "a\u{e9}/b", "gi", "x\u{e9}y"] {
            assert!(pool.contains(&s.to_owned()), "{s} in {pool:?}");
        }
        assert_eq!(cg.em.ab.code[0], op::FINDPROPSTRICT);
        assert!(cg.em.ab.code.contains(&op::CONSTRUCT));
    }

    #[test]
    fn logical_and_jumps_over_the_rhs() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let mut cg = CodeGenerator::new(&mut em);
        let l = boolean(&mut cx, true);
        let r = boolean(&mut cx, false);
        let and = binary(&mut cx, l, r, BINARY_LOGICAL_AND_OP_BB);
        cg.eval(&mut cx, and);
        // pushtrue; dup; iffalse +2; pop; pushfalse
        assert_eq!(
            cg.em.ab.code,
            [
                op::PUSHTRUE,
                op::DUP,
                op::IFFALSE,
                2,
                0,
                0,
                op::POP,
                op::PUSHFALSE
            ]
        );
    }

    #[test]
    fn if_uses_the_negated_comparison_of_the_last_list_item() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let mut cg = CodeGenerator::new(&mut em);
        let l = boolean(&mut cx, true);
        let r = boolean(&mut cx, false);
        let lt = binary(&mut cx, l, r, BINARY_LESS_THAN_OP);
        let cond = list(&mut cx, &[lt]);
        cg.if_(&mut cx, cond);
        // The comparison itself is never evaluated: its operands are.
        assert_eq!(cg.em.ab.code[..3], [op::PUSHTRUE, op::PUSHFALSE, op::IFNLT]);
        assert!(!cg.em.ab.code.contains(&op::LESSTHAN));
    }

    #[test]
    fn conditional_expression_jumps_around_the_else_value() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let mut cg = CodeGenerator::new(&mut em);
        let c = boolean(&mut cx, true);
        let t = string(&mut cx, "t", false);
        let e = string(&mut cx, "e", false);
        let cond = alloc(
            &mut cx,
            NodeKind::ConditionalExpression(ConditionalExpression {
                condition: c,
                thenexpr: t,
                elseexpr: e,
                thenvalue: None,
                elsevalue: None,
            }),
        );
        cg.eval(&mut cx, cond);
        let code = &cg.em.ab.code;
        assert_eq!(code[0], op::PUSHTRUE);
        assert_eq!(code[1], op::IFFALSE);
        assert!(code.contains(&op::JUMP));
        assert_eq!(code.iter().filter(|&&b| b == op::PUSHSTRING).count(), 2);
    }

    #[test]
    fn shared_register_is_allocated_on_first_visit() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let mut cg = CodeGenerator::new(&mut em);
        cg.em.cur_locals = 3; // `this` + two locals, as after StartMethod
        let reg = alloc(&mut cx, NodeKind::Register(Register::default()));
        cg.register(&mut cx, reg);
        let first = cx.ast.get::<Register>(reg).index;
        assert_eq!(first, 2);
        cg.register(&mut cx, reg);
        assert_eq!(cx.ast.get::<Register>(reg).index, first);
    }

    #[test]
    fn explicit_coerce_to_boolean_converts_only_other_types() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let mut cg = CodeGenerator::new(&mut em);
        let bt = cx.boolean_type();
        let bti = get_default_type_info(cx.sema, bt);
        let coerce = |cx: &mut Cx, actual| {
            let e = boolean(cx, true);
            alloc(
                cx,
                NodeKind::Coerce(Coerce {
                    expr: e,
                    actual,
                    expected: Some(bti),
                    void_result: false,
                    is_explicit: true,
                }),
            )
        };
        let same = coerce(&mut cx, Some(bti));
        let unknown = coerce(&mut cx, None);
        cg.eval(&mut cx, same);
        assert_eq!(cg.em.ab.code, [op::PUSHTRUE]);
        cg.eval(&mut cx, unknown);
        assert_eq!(cg.em.ab.code[1..], [op::PUSHTRUE, op::CONVERT_B]);
    }

    #[test]
    fn unsupported_nodes_report_an_internal_error() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let mut cg = CodeGenerator::new(&mut em);
        let id = alloc(
            &mut cx,
            NodeKind::Error(ParseError {
                error_arg: Atom::EMPTY,
                error_code: 0,
            }),
        );
        cg.eval(&mut cx, id);
        assert_eq!(cx.diags.len(), 1);
        let d: &Diagnostic = cx.diags.iter().next().unwrap();
        assert!(!d.is_port_failure());
    }

    #[test]
    fn qualified_identifier_without_qualifier_emits_nothing() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let mut cg = CodeGenerator::new(&mut em);
        let name = cx.atoms.intern("x");
        let id = alloc(
            &mut cx,
            NodeKind::QualifiedIdentifier(QualifiedIdentifier {
                ident: asc_syntax::ast::Identifier {
                    name,
                    r#ref: None,
                    auth_orig_type_token: None,
                },
                qualifier: None,
                is_config_name: false,
            }),
        );
        cg.eval(&mut cx, id);
        assert!(cg.em.ab.code.is_empty());
        assert_eq!(cx.diags.len(), 0);
    }
}
