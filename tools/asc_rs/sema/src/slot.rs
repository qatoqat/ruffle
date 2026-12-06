// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of Slot.java, VariableSlot.java, MethodSlot.java
//!
//! A slot is the compile-time description of a property access. Slots live
//! in `Sema::slots` and are **shared** between objects (`Builder.Inherit*`
//! adds the same `Slot` to several `ObjectValue`s), so objects hold
//! [`SlotId`]s.
//!
//! `Slot.id` is the Java slot id from the global counter
//! (`ContextStatics.getNextSlotID`, or a replayed/expected id); objects keep
//! their slots sorted by it and look them up by it (`ObjectValue.getSlot`).
//!
//! Java's `Object[] auxDataItems` (a linear `(key, value)` array) becomes the
//! typed [`SlotAux`]; `getAuxData(k)` is the field, `null` is `None`.
//! Plain getters/setters of fields and flag bits are not ported as fns
//! (NAMING.md A2): `isFinal()` is `slot.flags.contains(SlotFlags::FINAL)`.
//! Accessors with logic (the abstract `VariableSlot`/`MethodSlot` pairs, the
//! const check of `VariableSlot.getValue`, …) are ported below.

use bitflags::bitflags;
use indexmap::IndexMap;

use crate::cx::Cx;
use crate::flow::bitset::BitSet;
use crate::idx::{Atom, MetaId, NodeId, ObjId, RefId, SlotId, TypeInfoId};
use crate::session::Sema;
use crate::types::TypeId;
use crate::value::Value;
use asc_syntax::token::TokenKind;

bitflags! {
    /// The boolean part of `Slot.flags` (Java values). The default is
    /// `OVERRIDE` (Java: `private int flags = OVERRIDE_Flag`).
    #[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
    pub struct SlotFlags: u8 {
        /// `FINAL_Flag`
        const FINAL = 1;
        /// `OVERRIDE_Flag`
        const OVERRIDE = 2;
        /// `CONST_Flag`
        const CONST = 4;
        /// `IMPORTED_Flag`
        const IMPORTED = 8;
        /// `INTRINSIC_Flag`
        const INTRINSIC = 16;
        /// `NEEDS_INIT_Flag`
        const NEEDS_INIT = 32;
        /// `METHOD_Flag`: set means "method", clear means "getter"
        /// (`isGetter()` is `!METHOD`).
        const METHOD = 64;
    }
}

impl Default for SlotFlags {
    // java: Slot.java:104 `private int flags = OVERRIDE_Flag`
    fn default() -> Self {
        SlotFlags::OVERRIDE
    }
}

/// `Slot.PUSH_*` bits and the `CALL_*` call sequences built from them
/// (`Slot.getCallSequence()`; Java packs it into bits 8..16 of `flags`).
pub mod call_seq {
    pub const PUSH_NONE: u8 = 0;
    pub const PUSH_ENV: u8 = 0x1 << 0;
    pub const PUSH_THIS: u8 = 0x1 << 1;
    pub const PUSH_OPD1: u8 = 0x1 << 2;
    pub const PUSH_OPD2: u8 = 0x1 << 3;
    pub const PUSH_ARGS: u8 = 0x1 << 4;
    pub const PUSH_SIZE: u8 = 0x1 << 5;

    pub const CALL_EMPTY: u8 = PUSH_NONE;
    pub const CALL_UNARY: u8 = PUSH_OPD1 | PUSH_ARGS;
    pub const CALL_THIS_UNARY: u8 = PUSH_THIS | PUSH_OPD1 | PUSH_ARGS;
    pub const CALL_BINARY: u8 = PUSH_OPD1 | PUSH_OPD2;
    pub const CALL_METHOD: u8 = PUSH_ARGS;
    pub const CALL_THIS_METHOD: u8 = PUSH_THIS | PUSH_ARGS;
    pub const CALL_CLOSURE: u8 = PUSH_ENV | PUSH_THIS | PUSH_ARGS | PUSH_SIZE;
    pub const CALL_ARGS: u8 = PUSH_ARGS;
    pub const CALL_THIS_ARGS: u8 = PUSH_THIS | PUSH_ARGS;
    pub const CALL_ENV_THIS_ARGS: u8 = PUSH_ENV | PUSH_THIS | PUSH_ARGS | PUSH_SIZE;
}

/// `Slot.DISPATCH_*` / `DISP_*` (`Slot.getDispatchKind()`; Java packs it
/// into bits 16..24 of `flags`).
pub mod dispatch_kind {
    pub const DISPATCH_FINAL: u8 = 0;
    pub const DISPATCH_VIRTUAL: u8 = 1;
    pub const DISP_UNDEFINED: u8 = DISPATCH_VIRTUAL;
    pub const DISP_CALL_PROPERTY: u8 = DISP_UNDEFINED + 1;
    pub const DISP_CONSTRUCT_PROPERTY: u8 = DISP_CALL_PROPERTY + 1;
    pub const DISP_CALL_CLOSURE: u8 = DISP_CONSTRUCT_PROPERTY + 1;
    pub const DISP_CONSTRUCT_CLOSURE: u8 = DISP_CALL_CLOSURE + 1;
    pub const DISP_CALL_PROP_LEX: u8 = DISP_CONSTRUCT_CLOSURE + 1;
    pub const DISP_CALL_FINAL: u8 = DISPATCH_FINAL;
}

/// `Slot.THIS_*`.
pub mod this_kind {
    pub const THIS_UNDEFINED: i32 = 0;
    pub const THIS_GLOBAL: i32 = THIS_UNDEFINED + 1;
    pub const THIS_SCOPE: i32 = THIS_GLOBAL + 1;
    pub const THIS_BASE: i32 = THIS_SCOPE + 1;
    pub const THIS_TEMP: i32 = THIS_BASE + 1;
    pub const THIS_NONE: i32 = THIS_TEMP + 1;
}

/// `Slot.PARAM_*` (the `decl_styles` bytes of a method slot).
pub mod param {
    pub const PARAM_REQUIRED: u8 = 0;
    pub const PARAM_OPTIONAL: u8 = PARAM_REQUIRED + 1;
    pub const PARAM_REST: u8 = PARAM_OPTIONAL + 1;
    pub const PARAM_VOID: u8 = PARAM_REST + 1;
}

/// The concrete Java subclass with its own fields.
#[derive(Clone, Debug)]
pub enum SlotKind {
    /// `VariableSlot`
    Variable {
        /// `VariableSlot.var_index`
        var_index: i32,
        /// `VariableSlot.typeref` (cleared by `setType`)
        typeref: Option<RefId>,
    },
    /// `MethodSlot`
    Method {
        /// `MethodSlot.method_id` (default `-1`)
        method_id: i32,
        /// `MethodSlot.method_name` (default `""`)
        method_name: Atom,
        /// `MethodSlot.decl_styles` (`ByteList`, `null` until the first
        /// `addDeclStyle`): `param::PARAM_*` per parameter.
        decl_styles: Option<Vec<u8>>,
    },
}

/// Java `Slot` (abstract) + `VariableSlot`/`MethodSlot`.
#[derive(Clone, Debug)]
pub struct Slot {
    /// `Slot.id`: the slot id (see the module docs).
    pub id: i32,
    /// `Slot.declaredBy`
    pub declared_by: Option<ObjId>,
    /// Boolean bits of `Slot.flags`.
    pub flags: SlotFlags,
    /// `getCallSequence()` (see [`call_seq`]).
    pub call_seq: u8,
    /// `getDispatchKind()` (see [`dispatch_kind`]).
    pub dispatch_kind: u8,
    /// `Slot.def_bits` (`null` = no bits).
    pub def_bits: Option<BitSet>,
    /// `Slot.value` (private; read through [`Slot::get_value`], which hides
    /// non-const variable initialisers).
    pub value: Option<Value>,
    /// `Slot.type`
    pub ty: Option<TypeInfoId>,
    /// `Slot.types` (expected operand/parameter types; Java `null` is empty).
    pub types: Vec<TypeInfoId>,
    /// `Slot.version` (Java `byte`)
    pub version: u8,
    /// `Slot.auxDataItems`, typed; `None` while no aux item was set.
    pub aux: Option<Box<SlotAux>>,
    /// Which subclass.
    pub kind: SlotKind,
}

/// The `AUX_*` items of a slot (`Slot.getAuxData`), one field per key.
#[derive(Clone, Debug, Default)]
pub struct SlotAux {
    /// `AUX_OverriddenSlot`
    pub overridden: Option<SlotId>,
    /// `AUX_EmbeddedData` (`Object`; only ever a string in asc).
    pub embedded_data: Option<Atom>,
    /// `AUX_MetaData` (`ArrayList<MetaData>`; `None` = Java `null`).
    pub metadata: Option<Vec<MetaId>>,
    /// `AUX_BaseNode`
    pub base_node: Option<NodeId>,
    /// `AUX_ImplNode`
    pub impl_node: Option<NodeId>,
    /// `AUX_UnaryOverloads` (`HashMap<TypeValue,Integer>`).
    // NONDET-IN-JAVA: identity-hashed keys and `dispatch` returns the first
    // compatible entry; insertion order here.
    pub unary_overloads: Option<IndexMap<TypeId, i32>>,
    /// `AUX_BinaryOverloads` (`HashMap<TypeValue, HashMap<TypeValue,Integer>>`).
    // NONDET-IN-JAVA: as `unary_overloads`.
    pub binary_overloads: Option<IndexMap<TypeId, IndexMap<TypeId, i32>>>,
    /// `AUX_DebugName`
    pub debug_name: Option<Atom>,
    /// `AUX_ImplicitCall`
    pub implicit_call: Option<i32>,
    /// `AUX_ImplicitConstruct`
    pub implicit_construct: Option<i32>,
    /// `AUX_MethodName` (only `VariableSlot` stores its method name here).
    pub method_name: Option<Atom>,
}

impl Slot {
    /// `new VariableSlot(type, id, var_index)` (both the `TypeValue` and the
    /// `TypeInfo` overloads: callers pass `type.getDefaultTypeInfo()`).
    // java: VariableSlot.java:26 VariableSlot(TypeInfo,int,int) + :32
    pub fn new_variable(ty: Option<TypeInfoId>, id: i32, var_index: i32) -> Self {
        Self::new_common(
            ty,
            id,
            SlotKind::Variable {
                var_index,
                typeref: None,
            },
        )
    }

    /// `new MethodSlot(type, id)` (both overloads, as `new_variable`).
    // java: MethodSlot.java:26 MethodSlot(TypeInfo,int) + :31
    pub fn new_method(ty: Option<TypeInfoId>, id: i32) -> Self {
        Self::new_common(
            ty,
            id,
            SlotKind::Method {
                method_id: -1,
                method_name: Atom::EMPTY,
                decl_styles: None,
            },
        )
    }

    /// The abstract `Slot(TypeInfo, int)` constructor: call sequence
    /// `CALL_ThisUnary`, dispatch kind `DISPATCH_final`, flags `OVERRIDE`.
    // java: Slot.java:176 Slot(TypeInfo,int) + :171
    fn new_common(ty: Option<TypeInfoId>, id: i32, kind: SlotKind) -> Self {
        Slot {
            id,
            declared_by: None,
            flags: SlotFlags::OVERRIDE,
            call_seq: call_seq::CALL_THIS_UNARY,
            dispatch_kind: dispatch_kind::DISPATCH_FINAL,
            def_bits: None,
            value: None,
            ty,
            types: Vec::new(),
            version: 0,
            aux: None,
            kind,
        }
    }

    /// The aux record, created on first write (Java grows the array).
    // java: Slot.java:127 setAuxData(int, Object)
    pub fn aux_mut(&mut self) -> &mut SlotAux {
        self.aux.get_or_insert_with(Default::default)
    }

    /// The aux record, if any item was ever set.
    // java: Slot.java:156 getAuxData(int)
    pub fn aux(&self) -> Option<&SlotAux> {
        self.aux.as_deref()
    }

    /// `def_bits |= mask` (`mask` is `null` once the flow graph stopped
    /// numbering defs; then nothing changes).
    // java: Slot.java:201 addDefBits(BitSet)
    pub fn add_def_bits(&mut self, mask: Option<&BitSet>) {
        crate::flow::bitset::set(&mut self.def_bits, mask);
    }

    /// `kind` is `EMPTY_TOKEN` (implicit call) or `NEW_TOKEN` (implicit
    /// construct); anything else is a Java `assert false`.
    // java: Slot.java:211 implicit(int, int)
    pub fn implicit(&mut self, kind: i32, slot_index: i32) {
        if kind == TokenKind::Empty as i32 {
            self.aux_mut().implicit_call = Some(slot_index);
        } else if kind == TokenKind::New as i32 {
            self.aux_mut().implicit_construct = Some(slot_index);
        }
        // else: Java `assert false` (assertions are off in the shipped jar).
    }

    /// The implicit call/construct slot index, or `0`.
    // java: Slot.java:226 implies(Context, int)
    pub fn implies(&self, kind: i32) -> i32 {
        let aux = self.aux();
        let value = if kind == TokenKind::Empty as i32 {
            aux.and_then(|a| a.implicit_call)
        } else if kind == TokenKind::New as i32 {
            aux.and_then(|a| a.implicit_construct)
        } else {
            // Java `assert false` (off in the shipped jar).
            None
        };
        value.unwrap_or(0)
    }

    // java: Slot.java:244 overload(TypeValue, int)
    pub fn overload_unary(&mut self, t1: TypeId, slot_index: i32) {
        self.aux_mut()
            .unary_overloads
            .get_or_insert_with(IndexMap::new)
            .insert(t1, slot_index);
    }

    /// Replaces the whole inner map for `t1` (Java `put(t1, new Overload{t2})`).
    // java: Slot.java:255 overload(TypeValue, TypeValue, int)
    pub fn overload_binary(&mut self, t1: TypeId, t2: TypeId, slot_index: i32) {
        let mut o = IndexMap::new();
        o.insert(t2, slot_index);
        self.aux_mut()
            .binary_overloads
            .get_or_insert_with(IndexMap::new)
            .insert(t1, o);
    }

    // java: Slot.java:359 attrs(int, int)
    pub fn attrs(&mut self, call_seq: u8, method_id: i32) {
        self.call_seq = call_seq;
        self.set_method_id(method_id);
    }

    /// `addMetadata(MetaDataNode)`: the caller passes `meta.getMetadata()`
    /// (the node's `MetaData`, possibly `null`).
    // java: Slot.java:365 addMetadata(MetaDataNode)
    pub fn add_metadata_node(&mut self, meta: Option<MetaId>) {
        self.add_metadata(meta);
    }

    // java: Slot.java:370 addMetadata(MetaData)
    pub fn add_metadata(&mut self, meta: Option<MetaId>) {
        let Some(meta) = meta else { return };
        self.aux_mut()
            .metadata
            .get_or_insert_with(Vec::new)
            .push(meta);
    }

    /// `(ObjectValue) getValue()`: a `ReferenceValue` here is a Java
    /// `ClassCastException` (ICE).
    // java: Slot.java:546 getObjectValue()
    pub fn get_object_value(&self) -> Option<ObjId> {
        self.get_value()
            .map(|v| v.as_obj().expect("asc: slot value is not an ObjectValue"))
    }

    // java: Slot.java:541 setObjectValue(ObjectValue)
    pub fn set_object_value(&mut self, o: Option<ObjId>) {
        self.value = o.map(Value::Obj);
    }

    /// The initializer regardless of const-ness (`VariableSlot`), or the value.
    // java: Slot.java:551 getInitializerValue() + VariableSlot.java:113
    pub fn get_initializer_value(&self) -> Option<ObjId> {
        self.value
            .map(|v| v.as_obj().expect("asc: slot value is not an ObjectValue"))
    }

    // java: Slot.java:561 getDebugName()
    pub fn get_debug_name(&self) -> Atom {
        self.aux().and_then(|a| a.debug_name).unwrap_or(Atom::EMPTY)
    }

    // java: Slot.java:567 isGetter()
    pub fn is_getter(&self) -> bool {
        !self.flags.contains(SlotFlags::METHOD)
    }

    // java: Slot.java:572 setGetter(boolean)
    pub fn set_getter(&mut self, is_getter: bool) {
        self.flags.set(SlotFlags::METHOD, !is_getter);
    }

    // java: Slot.java:613 addType(TypeInfo)
    pub fn add_type(&mut self, ty: TypeInfoId) {
        self.types.push(ty);
    }

    /// `VariableSlot.getValue()` returns the value only for a const;
    /// `MethodSlot` returns it always.
    // java: Slot.java:625 getValue() + VariableSlot.java:105
    pub fn get_value(&self) -> Option<Value> {
        match self.kind {
            SlotKind::Variable { .. } if !self.flags.contains(SlotFlags::CONST) => None,
            _ => self.value,
        }
    }

    /// `VariableSlot.setType` also drops the resolved `typeref`.
    // java: Slot.java:593 setType(TypeInfo) + VariableSlot.java:58
    pub fn set_type(&mut self, ty: Option<TypeInfoId>) {
        if let SlotKind::Variable { typeref, .. } = &mut self.kind {
            *typeref = None;
        }
        self.ty = ty;
    }

    /// `-1` for a method slot.
    // java: VariableSlot.java:38 getVarIndex() + MethodSlot.java:78
    pub fn get_var_index(&self) -> i32 {
        match self.kind {
            SlotKind::Variable { var_index, .. } => var_index,
            SlotKind::Method { .. } => -1,
        }
    }

    /// A method slot throws `IllegalArgumentException` (ICE).
    // java: VariableSlot.java:43 setVarIndex(int) + MethodSlot.java:73
    pub fn set_var_index(&mut self, v: i32) {
        match &mut self.kind {
            SlotKind::Variable { var_index, .. } => *var_index = v,
            SlotKind::Method { .. } => panic!("asc: setVarIndex on a MethodSlot"),
        }
    }

    /// `-1` for a variable slot.
    // java: MethodSlot.java:46 getMethodID() + VariableSlot.java:74
    pub fn get_method_id(&self) -> i32 {
        match self.kind {
            SlotKind::Method { method_id, .. } => method_id,
            SlotKind::Variable { .. } => -1,
        }
    }

    /// A variable slot accepts only `-1` (else `IllegalArgumentException`).
    // java: MethodSlot.java:51 setMethodID(int) + VariableSlot.java:66
    pub fn set_method_id(&mut self, id: i32) {
        match &mut self.kind {
            SlotKind::Method { method_id, .. } => *method_id = id,
            SlotKind::Variable { .. } => {
                assert!(id == -1, "asc: setMethodID({id}) on a VariableSlot");
            }
        }
    }

    /// `VariableSlot` keeps it in `AUX_MethodName` (default `""`).
    // java: MethodSlot.java:36 getMethodName() + VariableSlot.java:84
    pub fn get_method_name(&self) -> Atom {
        match self.kind {
            SlotKind::Method { method_name, .. } => method_name,
            SlotKind::Variable { .. } => self
                .aux()
                .and_then(|a| a.method_name)
                .unwrap_or(Atom::EMPTY),
        }
    }

    // java: MethodSlot.java:41 setMethodName(String) + VariableSlot.java:79
    pub fn set_method_name(&mut self, name: Atom) {
        match &mut self.kind {
            SlotKind::Method { method_name, .. } => *method_name = name,
            SlotKind::Variable { .. } => self.aux_mut().method_name = Some(name),
        }
    }

    /// `null` for a method slot.
    // java: VariableSlot.java:53 getTypeRef() + MethodSlot.java:88
    pub fn get_type_ref(&self) -> Option<RefId> {
        match self.kind {
            SlotKind::Variable { typeref, .. } => typeref,
            SlotKind::Method { .. } => None,
        }
    }

    /// A method slot throws `IllegalArgumentException` (ICE).
    // java: VariableSlot.java:48 setTypeRef(ReferenceValue) + MethodSlot.java:83
    pub fn set_type_ref(&mut self, r: Option<RefId>) {
        match &mut self.kind {
            SlotKind::Variable { typeref, .. } => *typeref = r,
            SlotKind::Method { .. } => panic!("asc: setTypeRef on a MethodSlot"),
        }
    }

    /// `null` for a variable slot.
    // java: MethodSlot.java:61 getDeclStyles() + VariableSlot.java:95
    pub fn get_decl_styles(&self) -> Option<&[u8]> {
        match &self.kind {
            SlotKind::Method { decl_styles, .. } => decl_styles.as_deref(),
            SlotKind::Variable { .. } => None,
        }
    }

    /// A variable slot throws `IllegalArgumentException` (ICE).
    // java: MethodSlot.java:56 setDeclStyles(ByteList) + VariableSlot.java:90
    pub fn set_decl_styles(&mut self, styles: Option<Vec<u8>>) {
        match &mut self.kind {
            SlotKind::Method { decl_styles, .. } => *decl_styles = styles,
            SlotKind::Variable { .. } => panic!("asc: setDeclStyles on a VariableSlot"),
        }
    }

    /// Ignored for a variable slot.
    // java: MethodSlot.java:66 addDeclStyle(int) + VariableSlot.java:100
    pub fn add_decl_style(&mut self, style: u8) {
        if let SlotKind::Method { decl_styles, .. } = &mut self.kind {
            decl_styles.get_or_insert_with(Vec::new).push(style);
        }
    }
}

/// `t1 != null && t2 != null && (t1.getTypeId() & t2.getTypeId()) != 0`.
// java: Slot.java:196 isCompatible(TypeValue, TypeValue)
pub fn is_compatible(sema: &Sema, t1: Option<TypeId>, t2: Option<TypeId>) -> bool {
    match (t1, t2) {
        (Some(a), Some(b)) => (sema.type_data(a).type_id & sema.type_data(b).type_id) != 0,
        _ => false,
    }
}

/// The unary overload for `t1`, or `0`.
// java: Slot.java:268 dispatch(Context, TypeValue)
///
/// Order-independent: every key is a builtin type with its own `TYPE_*` bit
/// (PORTING.md §1.3), so at most one key is compatible with `t1`.
pub fn dispatch_unary(sema: &Sema, slot: SlotId, t1: Option<TypeId>) -> i32 {
    let Some(overloads) = sema.slots[slot]
        .aux()
        .and_then(|a| a.unary_overloads.as_ref())
    else {
        return 0;
    };
    let mut found = None;
    for (&t, &v) in overloads {
        if Some(t) == t1 {
            return v;
        } else if is_compatible(sema, Some(t), t1) {
            if found.is_some() {
                return 0;
            }
            found = Some(v);
        }
    }
    found.unwrap_or(0)
}

/// The binary overload for `(t1, t2)`, or `0`. Mutates: a miss records a
/// `0` entry for `(t1, t2)` (Java behaviour, which changes later iteration).
// java: Slot.java:313 dispatch(Context, TypeValue, TypeValue)
///
/// The first compatible `(i, j)` pair wins; PORTING.md §1.3 shows the result
/// does not depend on Java's (identity-hash) iteration order, because only
/// the inserted `0` entries can share a type bit.
pub fn dispatch_binary(cx: &mut Cx, slot: SlotId, t1: TypeId, t2: TypeId) -> i32 {
    // (`i == null || t1 == null` cannot happen: both are non-null ids.)
    if let Some(overloads) = cx.sema.slots[slot]
        .aux()
        .and_then(|a| a.binary_overloads.as_ref())
    {
        let mut hit = None;
        for (&i, o) in overloads {
            if is_compatible(cx.sema, Some(i), Some(t1))
                && let Some((_, &v)) = o
                    .iter()
                    .find(|(j, _)| is_compatible(cx.sema, Some(**j), Some(t2)))
            {
                hit = Some(v);
                break;
            }
        }
        if let Some(v) = hit {
            debug_assert!(
                overloads
                    .iter()
                    .filter(|(i, _)| is_compatible(cx.sema, Some(**i), Some(t1)))
                    .flat_map(|(_, o)| o.iter())
                    .all(|(j, w)| *w == v || !is_compatible(cx.sema, Some(*j), Some(t2))),
                "asc: order-sensitive binary overload (PORTING.md §1.3)"
            );
            return v;
        }
    }
    // A miss records `t1 -> {t2: 0}` (or adds `t2: 0`), then reads it back.
    let overloads = cx.sema.slots[slot]
        .aux_mut()
        .binary_overloads
        .get_or_insert_with(IndexMap::new);
    *overloads.entry(t1).or_default().entry(t2).or_insert(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::idx::Idx;

    #[test]
    fn defaults_follow_the_java_constructors() {
        let v = Slot::new_variable(None, 3, 2);
        assert_eq!(v.flags, SlotFlags::OVERRIDE);
        assert_eq!(v.call_seq, call_seq::CALL_THIS_UNARY);
        assert_eq!(v.dispatch_kind, dispatch_kind::DISPATCH_FINAL);
        assert_eq!((v.get_var_index(), v.get_method_id()), (2, -1));
        assert!(v.is_getter());
        let m = Slot::new_method(None, 4);
        assert_eq!((m.get_var_index(), m.get_method_id()), (-1, -1));
        assert_eq!(m.get_method_name(), Atom::EMPTY);
    }

    #[test]
    fn variable_value_is_hidden_unless_const() {
        let o = ObjId::from_index(0);
        let mut v = Slot::new_variable(None, 1, 0);
        v.set_object_value(Some(o));
        assert_eq!(v.get_value(), None);
        assert_eq!(v.get_initializer_value(), Some(o));
        v.flags.insert(SlotFlags::CONST);
        assert_eq!(v.get_object_value(), Some(o));
        let mut m = Slot::new_method(None, 2);
        m.set_object_value(Some(o));
        assert_eq!(m.get_object_value(), Some(o));
    }

    #[test]
    fn implicit_slots_by_token_kind() {
        let mut s = Slot::new_method(None, 1);
        assert_eq!(s.implies(TokenKind::Empty as i32), 0);
        s.implicit(TokenKind::Empty as i32, 5);
        s.implicit(TokenKind::New as i32, 6);
        assert_eq!(s.implies(TokenKind::Empty as i32), 5);
        assert_eq!(s.implies(TokenKind::New as i32), 6);
        assert_eq!(s.implies(TokenKind::Get as i32), 0);
    }

    #[test]
    fn getter_flag_and_metadata() {
        let mut s = Slot::new_method(None, 1);
        s.set_getter(false);
        assert!(s.flags.contains(SlotFlags::METHOD) && !s.is_getter());
        s.add_metadata(None);
        assert!(s.aux().is_none());
        s.add_metadata(Some(MetaId::from_index(0)));
        assert_eq!(
            s.aux().and_then(|a| a.metadata.as_ref()).map(Vec::len),
            Some(1)
        );
        s.add_decl_style(param::PARAM_OPTIONAL);
        assert_eq!(s.get_decl_styles(), Some(&[param::PARAM_OPTIONAL][..]));
    }

    #[test]
    fn binary_overload_replaces_the_inner_map() {
        let t = |i| TypeId(ObjId::from_index(i));
        let mut s = Slot::new_method(None, 1);
        s.overload_binary(t(0), t(1), 10);
        s.overload_binary(t(0), t(2), 11);
        let bo = s.aux().and_then(|a| a.binary_overloads.as_ref()).unwrap();
        assert_eq!(bo.len(), 1);
        assert_eq!(bo[&t(0)].iter().collect::<Vec<_>>(), vec![(&t(2), &11)]);
    }

    #[test]
    fn dispatch_picks_the_compatible_overload_and_records_misses() {
        let mut sess = crate::session::Session::new(crate::session::Options::default());
        let f = sess.add_file(std::path::PathBuf::from("t.as"));
        let mut cx = sess.cx(f);
        let (int, num, string) = (cx.int_type(), cx.number_type(), cx.string_type());
        let s = cx.sema.slots.push(Slot::new_method(None, 1));
        // No overloads: 0, and a binary miss records `t1 -> {t2: 0}`.
        assert_eq!(dispatch_unary(cx.sema, s, Some(int)), 0);
        assert_eq!(dispatch_binary(&mut cx, s, string, int), 0);
        let bo = |cx: &Cx| {
            cx.sema.slots[s]
                .aux()
                .unwrap()
                .binary_overloads
                .clone()
                .unwrap()
        };
        assert_eq!(bo(&cx)[&string].get(&int), Some(&0));
        cx.sema.slots[s].overload_unary(int, 7);
        cx.sema.slots[s].overload_unary(num, 8);
        assert_eq!(dispatch_unary(cx.sema, s, Some(int)), 7);
        assert_eq!(dispatch_unary(cx.sema, s, Some(num)), 8);
        assert_eq!(dispatch_unary(cx.sema, s, Some(string)), 0);
        assert_eq!(dispatch_unary(cx.sema, s, None), 0);
        cx.sema.slots[s].overload_binary(int, int, 9);
        assert_eq!(dispatch_binary(&mut cx, s, int, int), 9);
        // `int, Number` misses: the inner map of `int` gains `Number: 0`.
        assert_eq!(dispatch_binary(&mut cx, s, int, num), 0);
        assert_eq!(bo(&cx)[&int].len(), 2);
        assert_eq!(dispatch_binary(&mut cx, s, int, int), 9);
    }
}
