// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ReferenceValue.java
//!
//! A `ReferenceValue` is a name (plus namespace set and optional base) that
//! FlowAnalyzer binds to a [`Slot`](crate::slot::Slot). References live in
//! `Sema::refs`.
//!
//! Java packs `kind` (a token constant, cast to `byte`) and the scope index
//! (cast to `short`) into `Value.flags`. The casts are kept by the setters
//! below because they are observable: `EMPTY_TOKEN` (-133) does not fit a
//! `byte` and reads back as `123` (QUIRK). Token kinds are therefore plain
//! `i32` in this module (Java `int kind`), compared against
//! `TokenKind::X as i32`.
//!
//! The Java `lookup*`/`find*` methods take `final int flags` and only pass it
//! on; it is never read, so the Rust signatures drop it.
//!
//! Owner of the bodies: WP D3 (lookup, binding, types); the representation
//! accessors below are ported here.

use bitflags::bitflags;

use crate::cx::Cx;
use crate::flow::bitset::BitSet;
use crate::idx::{Atom, NsSetId, ObjId, RefId, SlotId, TypeInfoId};
use crate::namespace::NsId;
use crate::session::Sema;
use crate::value::Value;
use asc_syntax::token::TokenKind;

bitflags! {
    /// The boolean bits of `Value.flags` a `ReferenceValue` uses (Java values).
    #[derive(Copy, Clone, PartialEq, Eq, Hash, Debug, Default)]
    pub struct RefFlags: u32 {
        /// `HAS_METHOD_INDEX_Flag`: `set_method_slot_index` holds the method
        /// slot index (else the set slot index).
        const HAS_METHOD_INDEX = 2;
        /// `HAS_QUALIFIER_Flag` (`isQualified()`)
        const HAS_QUALIFIER = 4;
        /// `IS_ATTRID_Flag` (`isAttributeIdentifier()`)
        const IS_ATTRID = 16;
        /// `TYPE_ANNOTATION_Flag` (`isTypeAnnotation()`)
        const TYPE_ANNOTATION = 32;
    }
}

/// Java `ReferenceValue`, every field.
#[derive(Clone, Debug)]
pub struct ReferenceValue {
    /// `ReferenceValue.base`
    pub base: Option<ObjId>,
    /// `get_slot_index` (private; `-1` initially)
    pub get_slot_index: i32,
    /// `set_method_slot_index` (private; set *or* method slot index,
    /// selected by `RefFlags::HAS_METHOD_INDEX`)
    pub set_method_slot_index: i32,
    /// `ud_bits` (private; `null` = no bits)
    pub ud_bits: Option<BitSet>,
    /// `type` (private): the cached result of `getType`.
    pub ty: Option<TypeInfoId>,
    /// `src_position` (`getPosition`/`setPosition`)
    pub src_position: i32,
    /// `ReferenceValue.slot`
    pub slot: Option<SlotId>,
    /// `ReferenceValue.name` (interned)
    pub name: Atom,
    /// `ReferenceValue.namespaces`: an interned set
    /// (`ContextStatics.internNamespaces`); never `null` after construction.
    pub namespaces: NsSetId,
    /// `ReferenceValue.type_params` (`null` = empty)
    pub type_params: Vec<RefId>,
    /// `ReferenceValue.is_nullable` (default `true`)
    pub is_nullable: bool,
    /// `ReferenceValue.has_nullable_anno`
    pub has_nullable_anno: bool,
    /// Boolean bits of `Value.flags`.
    pub flags: RefFlags,
    /// `KIND` bits of `Value.flags`: the token kind cast to `byte`.
    pub kind: i8,
    /// `SCOPE_INDEX` bits of `Value.flags`: the scope index cast to `short`.
    pub scope_index: i16,
}

impl ReferenceValue {
    /// Field state after the Java constructor, before `namespaces` is
    /// interned by the caller ([`new`]/[`new_single_ns`]).
    // java: ReferenceValue.java:87 ReferenceValue(Context,ObjectValue,String,Namespaces,int)
    pub fn new_raw(base: Option<ObjId>, name: Atom, namespaces: NsSetId, kind: i32) -> Self {
        let mut r = ReferenceValue {
            base,
            get_slot_index: 0,
            set_method_slot_index: 0,
            ud_bits: None,
            ty: None,
            src_position: 0,
            slot: None,
            name,
            namespaces,
            type_params: Vec::new(),
            is_nullable: true,
            has_nullable_anno: false,
            flags: RefFlags::empty(),
            kind: 0,
            scope_index: 0,
        };
        r.set_kind(kind);
        r.set_get_slot_index(-1);
        r.set_set_slot_index(-1);
        r.set_scope_index(-1);
        r
    }

    /// Stores `(byte) kind` (QUIRK: `EMPTY_TOKEN` reads back as `123`).
    // java: ReferenceValue.java:739 setKind(int)
    pub fn set_kind(&mut self, kind: i32) {
        self.kind = kind as i8;
    }

    // java: ReferenceValue.java:745 getKind()
    pub fn get_kind(&self) -> i32 {
        i32::from(self.kind)
    }

    /// Stores `(short) scope_index`.
    // java: ReferenceValue.java:727 setScopeIndex(int)
    pub fn set_scope_index(&mut self, scope_index: i32) {
        self.scope_index = scope_index as i16;
    }

    /// `getScopeIndex()` and `getScopeIndex(int kind)` (the kind is ignored).
    // java: ReferenceValue.java:733 getScopeIndex() + :665
    pub fn get_scope_index(&self) -> i32 {
        i32::from(self.scope_index)
    }

    // java: ReferenceValue.java:751 setGetSlotIndex(int)
    pub fn set_get_slot_index(&mut self, i: i32) {
        self.get_slot_index = i;
    }

    // java: ReferenceValue.java:761 setMethodSlotIndex(int)
    pub fn set_method_slot_index(&mut self, i: i32) {
        self.flags.insert(RefFlags::HAS_METHOD_INDEX);
        self.set_method_slot_index = i;
    }

    // java: ReferenceValue.java:767 getMethodSlotIndex()
    pub fn get_method_slot_index(&self) -> i32 {
        if self.flags.contains(RefFlags::HAS_METHOD_INDEX) {
            self.set_method_slot_index
        } else {
            -1
        }
    }

    // java: ReferenceValue.java:772 setSetSlotIndex(int)
    pub fn set_set_slot_index(&mut self, i: i32) {
        self.flags.remove(RefFlags::HAS_METHOD_INDEX);
        self.set_method_slot_index = i;
    }

    // java: ReferenceValue.java:778 getSetSlotIndex()
    pub fn get_set_slot_index(&self) -> i32 {
        if self.flags.contains(RefFlags::HAS_METHOD_INDEX) {
            -1
        } else {
            self.set_method_slot_index
        }
    }

    /// `kind` is `GET_TOKEN`, `SET_TOKEN` or `EMPTY_TOKEN`; anything else is a
    /// Java `assert false` and returns `-1`.
    // java: ReferenceValue.java:646 getSlotIndex(int)
    pub fn get_slot_index(&self, kind: i32) -> i32 {
        if kind == TokenKind::Get as i32 {
            return self.get_slot_index;
        }
        if kind == TokenKind::Set as i32 {
            return self.get_set_slot_index();
        }
        if kind == TokenKind::Empty as i32 {
            return self.get_method_slot_index();
        }
        // Java `assert(false)` (off in the shipped jar).
        -1
    }

    // java: ReferenceValue.java:793 setNullableAnnotation(boolean, boolean)
    pub fn set_nullable_annotation(&mut self, is_explicit: bool, is_nullable: bool) {
        self.has_nullable_anno = is_explicit;
        self.is_nullable = is_nullable;
    }

    // java: ReferenceValue.java:805 addTypeParam(ReferenceValue)
    pub fn add_type_param(&mut self, ty: RefId) {
        self.type_params.push(ty);
    }
}

// Not ported as fns (NAMING.md A2, plain field/flag access):
// `setPosition/getPosition` (`src_position`), `set/isAttributeIdentifier`
// (`RefFlags::IS_ATTRID`), `setBase/getBase` (`base`), `isQualified`/
// `setQualified` (`RefFlags::HAS_QUALIFIER`), `set/getImmutableNamespaces`
// (`namespaces`), `set/isTypeAnnotation` (`RefFlags::TYPE_ANNOTATION`),
// `getGetSlotIndex` (`get_slot_index`), `isReference` (`Value::is_reference`).

/// `new ReferenceValue(cx, base, name, namespaces[, kind])`; the 4-argument
/// overload passes `GET_TOKEN`.
// java: ReferenceValue.java:87 ReferenceValue(Context,ObjectValue,String,Namespaces,int) + :82
pub fn new(cx: &mut Cx, base: Option<ObjId>, name: Atom, namespaces: &[NsId], kind: i32) -> RefId {
    let _ = (cx, base, name, namespaces, kind);
    asc_abc::unported_panic!(
        "ReferenceValue.java:87 ReferenceValue(Context,ObjectValue,String,Namespaces,int)"
    )
}

/// `new ReferenceValue(cx, base, name, qualifier[, kind])`: sets
/// `HAS_QUALIFIER` iff `qualifier != null` and interns `[qualifier]`.
///
/// Java would accept `null` (interning the set `[null]`), but no asc call
/// site passes one (all pass a namespace object), so the Rust type is
/// non-optional.
// java: ReferenceValue.java:61 ReferenceValue(Context,ObjectValue,String,ObjectValue,int) + :56
pub fn new_single_ns(
    cx: &mut Cx,
    base: Option<ObjId>,
    name: Atom,
    qualifier: NsId,
    kind: i32,
) -> RefId {
    let _ = (cx, base, name, qualifier, kind);
    asc_abc::unported_panic!(
        "ReferenceValue.java:61 ReferenceValue(Context,ObjectValue,String,ObjectValue,int)"
    )
}

// java: ReferenceValue.java:114 getValue(Context)
pub fn get_value(cx: &mut Cx, r: RefId) -> Option<Value> {
    let _ = (cx, r);
    asc_abc::unported_panic!("ReferenceValue.java:114 getValue(Context)")
}

/// `getType(cx)` passes `this.getKind()` (R3).
// java: ReferenceValue.java:148 getType(Context, int) + :143
pub fn get_type(cx: &mut Cx, r: RefId, kind: i32) -> TypeInfoId {
    let _ = (cx, r, kind);
    asc_abc::unported_panic!("ReferenceValue.java:148 getType(Context, int)")
}

/// `getSlot(cx)` passes `GET_TOKEN` (R3).
// java: ReferenceValue.java:202 getSlot(Context, int) + :196
pub fn get_slot(cx: &mut Cx, r: RefId, kind: i32) -> Option<SlotId> {
    let _ = (cx, r, kind);
    asc_abc::unported_panic!("ReferenceValue.java:202 getSlot(Context, int)")
}

// java: ReferenceValue.java:303 lookup(Context, int)
pub fn lookup(cx: &mut Cx, r: RefId) -> bool {
    let _ = (cx, r);
    asc_abc::unported_panic!("ReferenceValue.java:303 lookup(Context, int)")
}

// java: ReferenceValue.java:344 lookupWithBase(Context, int)
pub fn lookup_with_base(cx: &mut Cx, r: RefId) -> bool {
    let _ = (cx, r);
    asc_abc::unported_panic!("ReferenceValue.java:344 lookupWithBase(Context, int)")
}

// java: ReferenceValue.java:356 findQualified(Context, int)
pub fn find_qualified(cx: &mut Cx, r: RefId) -> bool {
    let _ = (cx, r);
    asc_abc::unported_panic!("ReferenceValue.java:356 findQualified(Context, int)")
}

// java: ReferenceValue.java:383 findUnqualified(Context, int)
pub fn find_unqualified(cx: &mut Cx, r: RefId) -> bool {
    let _ = (cx, r);
    asc_abc::unported_panic!("ReferenceValue.java:383 findUnqualified(Context, int)")
}

// java: ReferenceValue.java:462 bindToTypeParamSlot(Context, ObjectValue, ObjectValue, Slot)
pub fn bind_to_type_param_slot(
    cx: &mut Cx,
    r: RefId,
    obj: ObjId,
    qualifier: Option<NsId>,
    s: SlotId,
) {
    let _ = (cx, r, obj, qualifier, s);
    asc_abc::unported_panic!(
        "ReferenceValue.java:462 bindToTypeParamSlot(Context, ObjectValue, ObjectValue, Slot)"
    )
}

/// `bindToSlot(cx, obj, qualifier)` forwards with `this.name` (R3).
// java: ReferenceValue.java:546 bindToSlot(Context, String, ObjectValue, ObjectValue) + :541
pub fn bind_to_slot(cx: &mut Cx, r: RefId, name: Atom, obj: ObjId, qualifier: Option<NsId>) {
    let _ = (cx, r, name, obj, qualifier);
    asc_abc::unported_panic!(
        "ReferenceValue.java:546 bindToSlot(Context, String, ObjectValue, ObjectValue)"
    )
}

// java: ReferenceValue.java:606 calcUseDefinitions(Context, BitSet)
pub fn calc_use_definitions(cx: &mut Cx, r: RefId, rch_bits: &BitSet) {
    let _ = (cx, r, rch_bits);
    asc_abc::unported_panic!("ReferenceValue.java:606 calcUseDefinitions(Context, BitSet)")
}

// java: ReferenceValue.java:641 usedBeforeInitialized()
pub fn used_before_initialized(sema: &Sema, r: RefId) -> bool {
    let _ = (sema, r);
    asc_abc::unported_panic!("ReferenceValue.java:641 usedBeforeInitialized()")
}

/// Sets `HAS_QUALIFIER` and re-interns `[qual]` (the only callers pass the
/// label namespaces, never `null`).
// java: ReferenceValue.java:686 setQualifier(Context, ObjectValue)
pub fn set_qualifier(cx: &mut Cx, r: RefId, qual: NsId) {
    let _ = (cx, r, qual);
    asc_abc::unported_panic!("ReferenceValue.java:686 setQualifier(Context, ObjectValue)")
}

/// `namespaces.toString() + "::" + name` (debug/diagnostic text).
// java: ReferenceValue.java:692 toMultiName()
pub fn to_multi_name(sema: &Sema, atoms: &crate::idx::Interner, r: RefId) -> String {
    let _ = (sema, atoms, r);
    asc_abc::unported_panic!("ReferenceValue.java:692 toMultiName()")
}

// java: ReferenceValue.java:799 isConfigRef()
pub fn is_config_ref(sema: &Sema, r: RefId) -> bool {
    let _ = (sema, r);
    asc_abc::unported_panic!("ReferenceValue.java:799 isConfigRef()")
}

// java: ReferenceValue.java:822 getDiagnosticTypeName()
pub fn get_diagnostic_type_name(sema: &Sema, r: RefId) -> Atom {
    let _ = (sema, r);
    asc_abc::unported_panic!("ReferenceValue.java:822 getDiagnosticTypeName()")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::idx::Idx;

    fn r(kind: i32) -> ReferenceValue {
        ReferenceValue::new_raw(None, Atom::EMPTY, NsSetId::from_index(0), kind)
    }

    #[test]
    fn kind_is_stored_as_java_byte() {
        assert_eq!(r(TokenKind::Get as i32).get_kind(), TokenKind::Get as i32);
        // QUIRK: EMPTY_TOKEN (-133) does not survive the (byte) cast.
        assert_eq!(TokenKind::Empty as i32, -133);
        assert_eq!(r(TokenKind::Empty as i32).get_kind(), 123);
    }

    #[test]
    fn scope_index_is_stored_as_java_short() {
        let mut v = r(TokenKind::Get as i32);
        assert_eq!(v.get_scope_index(), -1);
        v.set_scope_index(5);
        assert_eq!(v.get_scope_index(), 5);
        v.set_scope_index(0x1_8000);
        assert_eq!(v.get_scope_index(), -32768);
    }

    #[test]
    fn set_and_method_slot_index_share_a_field() {
        let mut v = r(TokenKind::Get as i32);
        assert_eq!(v.get_slot_index(TokenKind::Get as i32), -1);
        assert_eq!(v.get_slot_index(TokenKind::Set as i32), -1);
        assert_eq!(v.get_slot_index(TokenKind::Empty as i32), -1);
        v.set_set_slot_index(7);
        assert_eq!(v.get_slot_index(TokenKind::Set as i32), 7);
        assert_eq!(v.get_slot_index(TokenKind::Empty as i32), -1);
        v.set_method_slot_index(9);
        assert_eq!(v.get_slot_index(TokenKind::Set as i32), -1);
        assert_eq!(v.get_slot_index(TokenKind::Empty as i32), 9);
        // The quirky kind 123 (EMPTY_TOKEN read back) is no known kind.
        assert_eq!(v.get_slot_index(123), -1);
    }
}
