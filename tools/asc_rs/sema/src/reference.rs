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

use crate::cx::{Cx, NO_POS};
use crate::diag::ErrorCode;
use crate::flow::bitset::BitSet;
use crate::idx::{Atom, NsSetId, ObjId, RefId, SlotId, TypeInfoId};
use crate::namespace::NsId;
use crate::session::Sema;
use crate::slot::{SlotFlags, call_seq};
use crate::types::TypeId;
use crate::value::{QName, Value};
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
/// overload passes `GET_TOKEN`. The namespace set is interned
/// (`statics.internNamespaces`).
// java: ReferenceValue.java:87 ReferenceValue(Context,ObjectValue,String,Namespaces,int) + :82
pub fn new(cx: &mut Cx, base: Option<ObjId>, name: Atom, namespaces: &[NsId], kind: i32) -> RefId {
    let nss = cx.sema.ns_sets.intern(namespaces);
    cx.sema
        .refs
        .push(ReferenceValue::new_raw(base, name, nss, kind))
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
    new_single_ns_in(cx.sema, base, name, qualifier, kind)
}

/// [`new_single_ns`] on the semantic tables alone (the constructor reads
/// nothing else of the `Context`), for callers that lent the rest of the
/// `Cx` out (the NodeFactory host, `crate::cx::CxHost`).
// java: ReferenceValue.java:61 ReferenceValue(Context,ObjectValue,String,ObjectValue,int)
pub fn new_single_ns_in(
    sema: &mut Sema,
    base: Option<ObjId>,
    name: Atom,
    qualifier: NsId,
    kind: i32,
) -> RefId {
    let nss = sema.ns_sets.intern_single(qualifier);
    let mut r = ReferenceValue::new_raw(base, name, nss, kind);
    r.flags.insert(RefFlags::HAS_QUALIFIER);
    sema.refs.push(r)
}

/// The value of a non-accessor slot this reference binds to.
// java: ReferenceValue.java:114 getValue(Context)
pub fn get_value(cx: &mut Cx, r: RefId) -> Option<Value> {
    let kind = cx.sema.refs[r].get_kind();
    let s = get_slot(cx, r, kind)?;
    let slot = &cx.sema.slots[s];
    // A method id means an accessor.
    if slot.get_method_id() < 0 {
        slot.get_value()
    } else {
        None
    }
}

/// The reference's type, computed once: the definition type from data flow
/// (`cx.getDefType(ud_bits)`) where the slot type includes it, except for
/// numeric and `*` slots, which keep the slot type. `getType(cx)` passes
/// `this.getKind()` (R3).
// java: ReferenceValue.java:148 getType(Context, int) + :143
pub fn get_type(cx: &mut Cx, r: RefId, kind: i32) -> TypeInfoId {
    if let Some(t) = cx.sema.refs[r].ty {
        return t;
    }
    let ud_bits = cx.sema.refs[r].ud_bits.clone();
    let deftype = cx.get_def_type(ud_bits.as_ref());
    let mut slottype = get_slot(cx, r, kind).and_then(|s| cx.sema.slots[s].ty);
    let slottype = match slottype.take() {
        Some(t) => t,
        None => {
            let no_type = cx.no_type();
            crate::types::get_default_type_info(cx.sema, no_type)
        }
    };

    // If the slot type includes (is more generic than) the def type, use
    // the def type. ISSUE (Java): this should follow the coercion rules.
    let tv = cx.sema.type_infos[slottype].get_type_value();
    let def_tv = deftype.map(|d| cx.sema.type_infos[d].get_type_value());
    let ty = if crate::types::includes(cx, tv, def_tv) {
        // Exception for Number and Object.
        if crate::types::is_numeric(cx, tv) || tv == cx.no_type() {
            Some(slottype)
        } else {
            deftype
        }
    } else {
        Some(slottype)
    };
    let ty = match ty {
        Some(t) => t,
        None => {
            let no_type = cx.no_type();
            crate::types::get_default_type_info(cx.sema, no_type)
        }
    };
    cx.sema.refs[r].ty = Some(ty);
    ty
}

/// The slot of `kind` this reference binds to, binding it on first use
/// (`lookup`). For `kind` other than get/set (`EMPTY_TOKEN`, `NEW_TOKEN`) the
/// get slot is bound first and its implied call/construct slot returned.
/// `getSlot(cx)` passes `GET_TOKEN` (R3).
// java: ReferenceValue.java:202 getSlot(Context, int) + :196
pub fn get_slot(cx: &mut Cx, r: RefId, kind: i32) -> Option<SlotId> {
    let get = TokenKind::Get as i32;
    let set = TokenKind::Set as i32;
    if cx.sema.refs[r].slot.is_none() {
        if cx.sema.refs[r].flags.contains(RefFlags::IS_ATTRID) {
            return None; // never bind attribute references at compile time
        }
        cx.sema.refs[r].set_kind(if kind == set { set } else { get });
        if lookup(cx, r) {
            // lookup binds this reference to its defining slot.
            if kind == cx.sema.refs[r].get_kind() {
                return cx.sema.refs[r].slot;
            } // Otherwise, continue below.
        } else if kind != get {
            // `Builder.removeBuilderNames` is always true.
            return None;
        }
    }

    let mut slot = cx.sema.refs[r].slot;

    // The current slot is the wrong kind: get the desired slot in the
    // current frame/object.
    if cx.sema.refs[r].get_kind() != kind {
        let rv = &cx.sema.refs[r];
        let scope_index = rv.get_scope_index();
        let base = if let Some(base) = rv.base {
            // Must be an object, since a slot was found.
            base
        } else if scope_index >= 0 && (scope_index as usize) < cx.get_scopes().len() {
            // FIXME (Java, ASC-3734): the second condition works around
            // FunctionCommonNode not managing nested scopes.
            cx.get_scopes()[scope_index as usize]
        } else {
            return None; // a lexical reference with no binding
        };

        if kind == set {
            let i = cx.sema.refs[r].get_set_slot_index();
            slot = crate::object::get_slot(cx, base, i);
            cx.sema.refs[r].slot = slot;
            cx.sema.refs[r].set_kind(set);
        } else if kind == get {
            let i = cx.sema.refs[r].get_slot_index;
            slot = crate::object::get_slot(cx, base, i);
            cx.sema.refs[r].slot = slot;
            cx.sema.refs[r].set_kind(get);
        } else {
            // The getter slot becomes current; then its implied slot.
            let i = cx.sema.refs[r].get_slot_index;
            slot = crate::object::get_slot(cx, base, i);
            cx.sema.refs[r].slot = slot;
            cx.sema.refs[r].set_kind(get);
            if let Some(s) = slot {
                let index = cx.sema.slots[s].implies(kind);
                slot = crate::object::get_slot(cx, base, index);
            }
        }
        if let Some(s) = slot {
            check_slot_version(cx, r, s);
        }
    }
    slot
}

/// `cx.checkVersion() && slot.getVersion() > cx.version()` →
/// `kError_WrongVersion`.
// java: ReferenceValue.java:289 getSlot(Context, int) (version check) + :560
fn check_slot_version(cx: &mut Cx, r: RefId, s: SlotId) {
    if !cx.check_version() {
        return;
    }
    // `Slot.version` is a Java `byte`.
    let version = i32::from(cx.sema.slots[s].version as i8);
    if version > cx.version() {
        let rv = &cx.sema.refs[r];
        let (pos, name) = (java_pos(rv.src_position), rv.name);
        let name = cx.atoms.str(name).to_owned();
        let cur = cx.version().to_string();
        cx.error(
            pos,
            ErrorCode::WrongVersion,
            &[&name, &version.to_string(), &cur],
        );
    }
}

/// A Java `int` position as a `Cx` position (`-1` is [`NO_POS`]).
// java: n/a — `int pos` → `u32`
fn java_pos(pos: i32) -> u32 {
    u32::try_from(pos).unwrap_or(NO_POS)
}

/// Searches the scope chain from the inside out (without a base: the
/// scope index is recorded and the base cleared again), or the base object
/// and its proto chain.
// java: ReferenceValue.java:303 lookup(Context, int)
pub fn lookup(cx: &mut Cx, r: RefId) -> bool {
    if cx.sema.refs[r].base.is_some() {
        return lookup_with_base(cx, r);
    }
    let mut is_found = false;
    let lowest_scope = if cx.sema.refs[r].flags.contains(RefFlags::TYPE_ANNOTATION) {
        0
    } else {
        cx.sema.statics.with_depth + 1
    };
    let mut i = cx.get_scopes().len() as i32 - 1;
    while i >= lowest_scope {
        cx.sema.refs[r].base = Some(cx.get_scopes()[i as usize]); // temporary base
        is_found = lookup_with_base(cx, r);
        if is_found {
            cx.sema.refs[r].set_scope_index(i);
            break;
        }
        i -= 1;
    }
    // Clear the temporary base, for a later lookup of a different kind.
    cx.sema.refs[r].base = None;
    is_found
}

// java: ReferenceValue.java:344 lookupWithBase(Context, int)
pub fn lookup_with_base(cx: &mut Cx, r: RefId) -> bool {
    if !cx.sema.refs[r].flags.contains(RefFlags::HAS_QUALIFIER) {
        find_unqualified(cx, r)
    } else {
        find_qualified(cx, r)
    }
}

/// A qualified reference: the first qualifier, in set order, under which
/// the base or an object of its proto chain has the name.
// java: ReferenceValue.java:356 findQualified(Context, int)
pub fn find_qualified(cx: &mut Cx, r: RefId) -> bool {
    let nss = cx.sema.ns_sets.get(cx.sema.refs[r].namespaces).to_vec();
    for qualifier in nss {
        let mut obj = cx.sema.refs[r].base;
        while let Some(o) = obj {
            let (kind, name) = (cx.sema.refs[r].get_kind(), cx.sema.refs[r].name);
            if crate::object::has_name(cx, o, kind, name, qualifier) {
                if !cx.sema.refs[r].type_params.is_empty() {
                    let index = crate::object::get_slot_index(cx, o, kind, name, Some(qualifier));
                    let slot = crate::object::get_slot(cx, o, index)
                        .expect("asc: NPE: bindToTypeParamSlot without a slot");
                    bind_to_type_param_slot(cx, r, o, Some(qualifier), slot);
                } else {
                    bind_to_slot(cx, r, name, o, Some(qualifier));
                }
                return true;
            }
            obj = crate::object::proto(cx.sema, o);
        }
    }
    false
}

/// An unqualified reference: the first object of the proto chain that has
/// the name in any open namespace. Reports `kError_AmbiguousReference` when
/// the matches name different (non-imported) slots, or when a getter/setter
/// pair is split across namespaces.
// java: ReferenceValue.java:383 findUnqualified(Context, int)
pub fn find_unqualified(cx: &mut Cx, r: RefId) -> bool {
    let get = TokenKind::Get as i32;
    let set = TokenKind::Set as i32;
    let mut obj = cx.sema.refs[r].base;
    while let Some(o) = obj {
        let (kind, name) = (cx.sema.refs[r].get_kind(), cx.sema.refs[r].name);
        // Java passes the interned set itself (hasNames swaps and restores
        // the protected namespace in it); a copy behaves the same.
        let mut nss = cx.sema.ns_sets.get(cx.sema.refs[r].namespaces).to_vec();
        if let Some(mut has_namespaces) =
            crate::object::has_names(cx, o, kind, name, &mut nss, true)
        {
            let mut local_qualifier: Option<NsId> = None;
            let mut error_reported = false;

            if kind == set || kind == get {
                // A getter or setter: a matching accessor of the opposite
                // kind in another open namespace would be ambiguous at run
                // time.
                let opposite_kind = if kind == set { get } else { set };
                let mut nss = cx.sema.ns_sets.get(cx.sema.refs[r].namespaces).to_vec();
                if let Some(has_namespaces2) =
                    crate::object::has_names(cx, o, opposite_kind, name, &mut nss, true)
                {
                    let is_only_protected = has_namespaces.len() == 1
                        && crate::object::is_protected(cx.sema, has_namespaces[0].obj());
                    for &q in &has_namespaces2 {
                        local_qualifier = Some(q);
                        // Ignore protected namespaces if the only match is a
                        // protected one.
                        if !error_reported
                            && !(is_only_protected && crate::object::is_protected(cx.sema, q.obj()))
                            && !has_namespaces.contains(&q)
                        {
                            has_namespaces.push(q); // triggers the error below
                            break;
                        }
                    }
                }
            }

            // Verify that all matched names point to a single slot.
            let mut last_index = 0;
            let mut slot: Option<SlotId> = None;
            for &q in &has_namespaces {
                local_qualifier = Some(q);
                let index = crate::object::get_slot_index(cx, o, kind, name, Some(q));
                slot = crate::object::get_slot(cx, o, index);
                match slot {
                    // Seems to happen only after an override-not-found error.
                    None => {}
                    // Only count the non-imported bindings.
                    Some(s) if cx.sema.slots[s].aux().and_then(|a| a.base_node).is_none() => {
                        if last_index != 0 && index != last_index && !error_reported {
                            // Two different indices: ambiguous (reported once).
                            let rv = &cx.sema.refs[r];
                            let pos = java_pos(rv.src_position);
                            let n = cx.atoms.str(rv.name).to_owned();
                            cx.error(pos, ErrorCode::AmbiguousReference, &[&n]);
                            error_reported = true;
                        }
                        last_index = index;
                    }
                    Some(_) => {}
                }
            }

            if !cx.sema.refs[r].type_params.is_empty() {
                let slot = slot.expect("asc: NPE: bindToTypeParamSlot without a slot");
                bind_to_type_param_slot(cx, r, o, local_qualifier, slot);
            } else {
                bind_to_slot(cx, r, name, o, local_qualifier);
            }
            return true;
        }
        obj = crate::object::proto(cx.sema, o);
    }
    false
}

/// Binds a reference with type arguments (`Vector.<T>`): resolves each
/// argument, instantiates (or reuses) the parameterized type, defines it as
/// a const slot of `obj` named `Vector.<T>` and binds to that. An
/// unresolvable argument leaves the reference unbound.
// java: ReferenceValue.java:462 bindToTypeParamSlot(Context, ObjectValue, ObjectValue, Slot)
pub fn bind_to_type_param_slot(
    cx: &mut Cx,
    r: RefId,
    obj: ObjId,
    qualifier: Option<NsId>,
    s: SlotId,
) {
    let Some(Value::Obj(factory)) = cx.sema.slots[s].get_value() else {
        return;
    };
    let Some(factory) = cx.sema.try_type(factory) else {
        return;
    };

    let type_params = cx.sema.refs[r].type_params.clone();
    let mut types: Vec<TypeId> = Vec::with_capacity(type_params.len());
    for (i, &tp) in type_params.iter().enumerate() {
        match get_slot(cx, tp, TokenKind::Get as i32) {
            Some(type_slot) => {
                if let Some(Value::Obj(v)) = cx.sema.slots[type_slot].get_value()
                    && let Some(t) = cx.sema.try_type(v)
                {
                    types.push(t);
                }
            }
            None => {
                let tp_name = cx.sema.refs[tp].name;
                if cx.atoms.str(tp_name) == "*" {
                    let public = cx.public_namespace();
                    let nss = cx.sema.ns_sets.get(cx.sema.refs[tp].namespaces);
                    if nss.contains(&public) {
                        let no_type = cx.no_type();
                        types.push(no_type);
                    }
                }
            }
        }
        if types.len() != i + 1 {
            // A type argument did not resolve: the whole type is unknown.
            cx.sema.refs[r].slot = None;
            return;
        }
    }

    if !cx.sema.type_data(factory).is_parameterized {
        cx.internal_error(NO_POS, "type parameters with a non-parameterized type");
        return;
    }
    let type_names = types
        .iter()
        .map(|&t| cx.sema.type_data(t).qname.clone())
        .collect();
    let ref_name = cx.sema.refs[r].name;
    let fullname = QName::new_parameterized(type_names, qualifier, ref_name);
    let name = fullname.get_name_part(cx.sema, cx.atoms);
    let qualifier = qualifier.expect("asc: NPE: parameterized type without a qualifier");
    if !crate::object::has_name(cx, obj, TokenKind::Get as i32, name, qualifier) {
        let bui = cx.sema.objects[obj]
            .builder
            .expect("asc: NPE: ObjectValue.builder");
        let type_type = cx.type_type();
        let slot_id = crate::builder::implicit_var(
            cx,
            bui,
            obj,
            name,
            qualifier,
            Some(type_type),
            None,
            None,
            None,
        );
        let cframe = match crate::types::get_parameterized_type(cx.sema, types[0], name) {
            Some(cframe) => cframe,
            None => {
                let cframe = crate::types::instantiate_parameterized_type(cx, &fullname);
                crate::types::add_parameterized_type(cx.sema, types[0], name, cframe);
                cframe
            }
        };
        let slot = crate::object::get_slot(cx, obj, slot_id)
            .expect("asc: NPE: the implicit var slot of a parameterized type");
        let sl = &mut cx.sema.slots[slot];
        sl.set_object_value(Some(cframe.obj()));
        sl.flags.insert(SlotFlags::CONST);
        sl.declared_by = None;
        let bui = cx.sema.objects[obj]
            .builder
            .expect("asc: NPE: ObjectValue.builder");
        crate::builder::implicit_call(
            cx,
            bui,
            obj,
            slot_id,
            Some(cframe),
            call_seq::CALL_METHOD,
            None,
            None,
        );
        let bui = cx.sema.objects[obj]
            .builder
            .expect("asc: NPE: ObjectValue.builder");
        crate::builder::implicit_construct(
            cx,
            bui,
            obj,
            slot_id,
            Some(cframe),
            call_seq::CALL_METHOD,
            None,
            None,
        );
        if factory == cx.vector_type() {
            cx.sema.type_data_mut(cframe).indexed_type = Some(types[0]);
        }
    }
    // else: Java reads the existing slot into a dead local.
    bind_to_slot(cx, r, name, obj, fullname.ns);
}

/// Records the get, set and method slot indices of `name` in `obj` and
/// binds to the slot of the reference's kind. In strict mode (and not for
/// XML properties, which XML data may shadow, or type-parameterized
/// references) the reference becomes qualified by `qualifier`.
/// `bindToSlot(cx, obj, qualifier)` forwards with `this.name` (R3).
// java: ReferenceValue.java:546 bindToSlot(Context, String, ObjectValue, ObjectValue) + :541
pub fn bind_to_slot(cx: &mut Cx, r: RefId, name: Atom, obj: ObjId, qualifier: Option<NsId>) {
    use crate::object::get_slot_index as index_of;
    let set_slot_index = index_of(cx, obj, TokenKind::Set as i32, name, qualifier);
    let get_slot_index = index_of(cx, obj, TokenKind::Get as i32, name, qualifier);
    let method_slot_index = index_of(cx, obj, TokenKind::Empty as i32, name, qualifier);

    let rv = &mut cx.sema.refs[r];
    rv.set_get_slot_index(get_slot_index);
    if method_slot_index != -1 {
        rv.set_method_slot_index(method_slot_index);
    } else {
        rv.set_set_slot_index(set_slot_index);
    }
    let kind = rv.get_kind();
    let index = index_of(cx, obj, kind, name, qualifier);
    let slot = crate::object::get_slot(cx, obj, index);
    cx.sema.refs[r].slot = slot;

    if cx.check_version() {
        let s = slot.expect("asc: NPE: bindToSlot without a slot (version check)");
        check_slot_version(cx, r, s);
    }
    // Do not early bind to XML properties: XML tags show up as dynamic
    // properties that trump declared ones of the same name.
    let declared_type = slot
        .and_then(|s| cx.sema.slots[s].declared_by)
        .and_then(|d| cx.sema.objects[d].ty);
    let is_xml_property = match declared_type {
        Some(ti) => {
            let tv = cx.sema.type_infos[ti].get_type_value();
            tv == cx.xml_type() || tv == cx.xml_list_type()
        }
        None => false,
    };
    if cx.use_static_semantics() && !is_xml_property && cx.sema.refs[r].type_params.is_empty() {
        let q = qualifier.expect("asc: setQualifier(null) would intern [null]");
        set_qualifier(cx, r, q);
    }
}

/// `ud_bits = rch_bits & slot.def_bits` for a reference bound in the
/// global or innermost scope, or through a `*`-typed base.
// java: ReferenceValue.java:606 calcUseDefinitions(Context, BitSet)
pub fn calc_use_definitions(cx: &mut Cx, r: RefId, rch_bits: Option<&BitSet>) {
    get_slot(cx, r, TokenKind::Get as i32); // find the slot

    let get_index = cx.sema.refs[r].get_slot_index;
    if get_index < 0 {
        return;
    }
    let base = cx.sema.refs[r].base;
    let scope_index = cx.sema.refs[r].get_scope_index();
    let base_is_untyped = match base {
        Some(b) => {
            let ti = crate::object::get_type(cx, b);
            cx.sema.type_infos[ti].get_type_value() == cx.no_type()
        }
        None => false,
    };
    let slot = if let (true, Some(b)) = (base_is_untyped, base) {
        crate::object::get_slot(cx, b, get_index)
    } else if scope_index == 0 {
        let global = cx
            .global_scope()
            .expect("asc: NPE: calcUseDefinitions without a global scope");
        crate::object::get_slot(cx, global, get_index)
    } else if scope_index == cx.get_scopes().len() as i32 - 1 {
        let scope = cx.scope();
        crate::object::get_slot(cx, scope, get_index)
    } else {
        return;
    };

    // A slot was found: compute the use-definition bits.
    if let Some(s) = slot {
        let ud = crate::flow::bitset::and(rch_bits, cx.sema.slots[s].def_bits.as_ref());
        cx.sema.refs[r].ud_bits = ud;
    }
}

// java: ReferenceValue.java:641 usedBeforeInitialized()
pub fn used_before_initialized(sema: &Sema, r: RefId) -> bool {
    sema.refs[r]
        .ud_bits
        .as_ref()
        .is_none_or(|b| b.bits.iter().all(|&w| w == 0))
}

/// Sets `HAS_QUALIFIER` and re-interns `[qual]` (the only callers pass the
/// label namespaces, never `null`).
// java: ReferenceValue.java:686 setQualifier(Context, ObjectValue)
pub fn set_qualifier(cx: &mut Cx, r: RefId, qual: NsId) {
    let nss = cx.sema.ns_sets.intern_single(qual);
    let rv = &mut cx.sema.refs[r];
    rv.flags.insert(RefFlags::HAS_QUALIFIER);
    rv.namespaces = nss;
}

/// `namespaces.toString() + "::" + name`: `ArrayList.toString` of the
/// namespaces, each printed as its value (`ObjectValue.toString()` is
/// `getValue()`), e.g. `[flash.display, ]::Sprite`. Reaches
/// `kError_UnknownType` text.
// java: ReferenceValue.java:692 toMultiName()
pub fn to_multi_name(sema: &Sema, atoms: &crate::idx::Interner, r: RefId) -> String {
    let rv = &sema.refs[r];
    let values: Vec<&str> = sema
        .ns_sets
        .get(rv.namespaces)
        .iter()
        .map(|&ns| atoms.str(crate::object::get_value(sema, ns.obj())))
        .collect();
    format!("[{}]::{}", values.join(", "), atoms.str(rv.name))
}

/// A reference qualified by exactly one config namespace.
// java: ReferenceValue.java:799 isConfigRef()
pub fn is_config_ref(sema: &Sema, r: RefId) -> bool {
    match sema.ns_sets.get(sema.refs[r].namespaces) {
        // Java's virtual isConfigNS(): a plain ObjectValue qualifier answers
        // false (ObjectValue.java:922) instead of failing the cast.
        [ns] => crate::object::is_config_ns(sema, ns.obj()),
        _ => false,
    }
}

/// The name, or (for `Vector.<T>`) the first type argument's diagnostic
/// name, recursively.
// java: ReferenceValue.java:822 getDiagnosticTypeName()
pub fn get_diagnostic_type_name(sema: &Sema, r: RefId) -> Atom {
    match sema.refs[r].type_params.first() {
        None => sema.refs[r].name,
        Some(&tp) => get_diagnostic_type_name(sema, tp),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::idx::{FileId, Idx};
    use crate::namespace::NsKind;
    use crate::session::{Options, Session};
    use std::path::PathBuf;

    fn session() -> (Session, FileId) {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        (sess, f)
    }

    /// A variable slot named `name` in `ns` (get and set names).
    fn define_var(cx: &mut Cx, ob: ObjId, name: Atom, ns: NsId) -> i32 {
        let id = crate::object::add_variable_slot(cx, ob, None, 0);
        crate::object::define_name(cx, ob, TokenKind::Get as i32, name, ns, id);
        crate::object::define_name(cx, ob, TokenKind::Set as i32, name, ns, id);
        id
    }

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

    #[test]
    fn unqualified_lookup_binds_innermost_scope_first() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let get = TokenKind::Get as i32;
        let public = cx.get_namespace(Atom::EMPTY, NsKind::Public);
        let x = cx.atoms.intern("x");
        let outer = crate::object::new_plain(cx.sema);
        let inner = crate::object::new_plain(cx.sema);
        define_var(&mut cx, outer, x, public);
        let inner_id = define_var(&mut cx, inner, x, public);
        cx.push_scope(outer);
        cx.push_scope(inner);
        let r = new(&mut cx, None, x, &[public], get);
        let slot = get_slot(&mut cx, r, get).expect("bound");
        assert_eq!(cx.sema.slots[slot].id, inner_id);
        let rv = &cx.sema.refs[r];
        assert_eq!((rv.get_scope_index(), rv.base), (1, None));
        assert_eq!(
            rv.get_slot_index(get),
            rv.get_slot_index(TokenKind::Set as i32)
        );
        // A second lookup of the set slot uses the recorded scope.
        assert_eq!(get_slot(&mut cx, r, TokenKind::Set as i32), Some(slot));
        assert_eq!(cx.sema.refs[r].get_kind(), TokenKind::Set as i32);
        // Unknown names stay unbound; attribute references are never bound.
        let y = cx.atoms.intern("y");
        let ry = new(&mut cx, None, y, &[public], get);
        assert_eq!(get_slot(&mut cx, ry, get), None);
        let ra = new(&mut cx, None, x, &[public], get);
        cx.sema.refs[ra].flags.insert(RefFlags::IS_ATTRID);
        assert_eq!(get_slot(&mut cx, ra, get), None);
        assert_eq!(sess.diags.error_count(), 0);
    }

    #[test]
    fn qualified_lookup_and_strict_qualification() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let get = TokenKind::Get as i32;
        let public = cx.get_namespace(Atom::EMPTY, NsKind::Public);
        let n2 = cx.atoms.intern("ns2");
        let ns2 = cx.get_namespace(n2, NsKind::Explicit);
        let x = cx.atoms.intern("x");
        let ob = crate::object::new_plain(cx.sema);
        define_var(&mut cx, ob, x, public);
        let id2 = define_var(&mut cx, ob, x, ns2);
        // Qualified by ns2, with a base object.
        let r = new_single_ns(&mut cx, Some(ob), x, ns2, get);
        let slot = get_slot(&mut cx, r, get).expect("bound");
        assert_eq!(cx.sema.slots[slot].id, id2);
        // Strict mode qualifies an unqualified reference by the namespace
        // it bound in.
        cx.sema.statics.use_static_semantics = true;
        let ob2 = crate::object::new_plain(cx.sema);
        define_var(&mut cx, ob2, x, ns2);
        let r2 = new(&mut cx, Some(ob2), x, &[public, ns2], get);
        assert!(get_slot(&mut cx, r2, get).is_some());
        let rv = &cx.sema.refs[r2];
        assert!(rv.flags.contains(RefFlags::HAS_QUALIFIER));
        assert_eq!(cx.sema.ns_sets.get(rv.namespaces), [ns2]);
    }

    #[test]
    fn ambiguous_unqualified_reference_is_reported_once() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let get = TokenKind::Get as i32;
        let public = cx.get_namespace(Atom::EMPTY, NsKind::Public);
        let (a, b) = (cx.atoms.intern("a"), cx.atoms.intern("b"));
        let (na, nb) = (
            cx.get_namespace(a, NsKind::Explicit),
            cx.get_namespace(b, NsKind::Explicit),
        );
        let x = cx.atoms.intern("x");
        let ob = crate::object::new_plain(cx.sema);
        define_var(&mut cx, ob, x, na);
        define_var(&mut cx, ob, x, nb);
        let r = new(&mut cx, Some(ob), x, &[public, na, nb], get);
        cx.sema.refs[r].src_position = 5;
        assert!(get_slot(&mut cx, r, get).is_some());
        let d: Vec<_> = sess.diags.iter().collect();
        assert_eq!(d.len(), 1);
        assert_eq!(
            d[0].code,
            crate::diag::DiagCode::Error(ErrorCode::AmbiguousReference)
        );
        assert_eq!(
            (d[0].pos, d[0].args.as_slice()),
            (Some(5), &["x".to_owned()][..])
        );
    }

    #[test]
    fn value_type_and_use_bits() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let get = TokenKind::Get as i32;
        let public = cx.get_namespace(Atom::EMPTY, NsKind::Public);
        let x = cx.atoms.intern("x");
        let ob = crate::object::new_plain(cx.sema);
        let id = define_var(&mut cx, ob, x, public);
        let slot = crate::object::get_slot(&mut cx, ob, id).expect("slot");
        let val = crate::object::new_plain(cx.sema);
        cx.sema.slots[slot].set_object_value(Some(val));
        let r = new(&mut cx, Some(ob), x, &[public], get);
        // A non-const variable hides its value.
        assert_eq!(get_value(&mut cx, r), None);
        cx.sema.slots[slot].flags.insert(SlotFlags::CONST);
        assert_eq!(get_value(&mut cx, r), Some(Value::Obj(val)));

        assert!(used_before_initialized(cx.sema, r));
        cx.sema.slots[slot].def_bits = Some(BitSet { bits: vec![0b110] });
        cx.push_scope(ob);
        cx.sema.refs[r].base = None;
        cx.sema.refs[r].set_scope_index(0);
        calc_use_definitions(
            &mut cx,
            r,
            Some(&BitSet {
                bits: vec![0b011, 1],
            }),
        );
        assert_eq!(cx.sema.refs[r].ud_bits, Some(BitSet { bits: vec![0b010] }));
        assert!(!used_before_initialized(cx.sema, r));
        assert_eq!(
            crate::flow::bitset::and(
                Some(&BitSet { bits: vec![1] }),
                Some(&BitSet { bits: vec![2] })
            ),
            Some(BitSet { bits: vec![0] })
        );
        assert_eq!(
            crate::flow::bitset::and(None, Some(&BitSet { bits: vec![2] })),
            None
        );
    }

    #[test]
    fn names_for_diagnostics() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let get = TokenKind::Get as i32;
        let public = cx.get_namespace(Atom::EMPTY, NsKind::Public);
        let fd = cx.atoms.intern("flash.display");
        let pkg = cx.get_namespace(fd, NsKind::Public);
        let (vector, int) = (cx.atoms.intern("Vector"), cx.atoms.intern("int"));
        let r = new(&mut cx, None, vector, &[pkg, public], get);
        assert_eq!(
            to_multi_name(cx.sema, cx.atoms, r),
            "[flash.display, ]::Vector"
        );
        let t = new(&mut cx, None, int, &[public], get);
        cx.sema.refs[r].add_type_param(t);
        assert_eq!(get_diagnostic_type_name(cx.sema, r), int);
        assert!(!is_config_ref(cx.sema, r));
        let c = cx.atoms.intern("CONFIG");
        let config = cx.get_namespace(c, NsKind::Public);
        cx.sema.ns_data_mut(config).config_ns = true;
        let rc = new_single_ns(&mut cx, None, int, config, get);
        assert!(is_config_ref(cx.sema, rc));
    }

    #[test]
    fn multi_name_prints_the_namespace_values_as_a_java_list() {
        // ScriptCompiler's "… not resolved" line starts with this.
        let (mut sess, f) = session();
        let cx = sess.cx(f);
        let pkg = cx.sema.new_namespace(NsKind::Public);
        let v = cx.atoms.intern("flash.display");
        crate::object::set_value(cx.sema, pkg.obj(), v);
        let public = cx.sema.new_namespace(NsKind::Public);
        let sprite = cx.atoms.intern("Sprite");
        let rv = new_single_ns_in(cx.sema, None, sprite, pkg, 0);
        assert_eq!(
            to_multi_name(cx.sema, cx.atoms, rv),
            "[flash.display]::Sprite"
        );
        cx.sema.refs[rv].namespaces = cx.sema.ns_sets.intern(&[pkg, public]);
        assert_eq!(
            to_multi_name(cx.sema, cx.atoms, rv),
            "[flash.display, ]::Sprite"
        );
        cx.sema.refs[rv].namespaces = cx.sema.ns_sets.intern(&[]);
        assert_eq!(to_multi_name(cx.sema, cx.atoms, rv), "[]::Sprite");
    }
}
