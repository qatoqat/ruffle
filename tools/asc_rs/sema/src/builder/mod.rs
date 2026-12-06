// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of Builder.java (fields + virtual dispatch) and the fields of every Builder subclass
//!
//! Builders are data plus a kind enum (DESIGN.md §2.5). Each Java virtual
//! method is **one dispatcher** below; each override body lives in the file
//! named after its Java class, the `Builder` defaults in [`base`]. The
//! dispatch tables were derived from the exact Java signatures, including
//! inheritance (`CatchBuilder extends ActivationBuilder`, `GlobalBuilder
//! extends PackageBuilder`) and the overloads that are *not* overrides
//! (`PackageBuilder/GlobalBuilder.Method(cx, ob, name, nss)` without
//! `is_intrinsic`, never called; see those files).
//!
//! Every dispatcher takes the receiver builder `bui` explicitly: Java calls
//! `bui.ExplicitVar(cx, ob, …)` where `bui` is usually, but not always,
//! `ob.builder` (`PackageBuilder.build` runs a temporary `GlobalBuilder`).
//!
//! Java `int` ids with `-1` for "none" (`expected_id`, `method_id`,
//! `var_id`, the results of `Variable`/`Method`) are `Option<i32>`; slot ids
//! are `i32`; token kinds are Java `int`s (see `crate::reference`). The
//! forwarding overloads (fewer ids, `-1` defaults) are merged (NAMING.md R3,
//! R7).
//!
//! ORDERING: mirrors Builder.java and its subclasses: every slot id, var
//! index and disp id is allocated here; do not reorder.

pub mod activation;
pub mod base;
pub mod catch;
pub mod class;
pub mod configuration;
pub mod function;
pub mod global;
pub mod import;
pub mod instance;
pub mod ordinary;
pub mod package;
pub mod with;

use crate::cx::Cx;
use crate::idx::{Atom, BuilderId, FileId, ObjId, RefId, SlotId};
use crate::names::Names;
use crate::namespace::NsId;
use crate::session::Sema;
use crate::types::TypeId;
use crate::value::QName;

/// Java `Builder`: shared fields + the subclass.
#[derive(Clone, Debug)]
pub struct Builder {
    pub c: BuilderCommon,
    pub kind: BuilderKind,
}

/// The `Builder` base-class fields.
///
/// `Builder.names` is not kept: it is only used when `removeBuilderNames`
/// is `false`, and that is the constant `true` ([`REMOVE_BUILDER_NAMES`]).
#[derive(Clone, Debug)]
pub struct BuilderCommon {
    /// `objectValue` (protected): the object this builder last built.
    pub object_value: Option<ObjId>,
    /// `contextId` (`cx.getId()` at `build` time).
    pub context_id: Option<FileId>,
    /// `classname`
    pub classname: Option<QName>,
    /// `pkgname` (default `""`)
    pub pkgname: Atom,
    /// `var_offset`
    pub var_offset: i32,
    /// `method_offset`
    pub method_offset: i32,
    /// `method_count`
    pub method_count: i32,
    /// `local_method_count`
    pub local_method_count: i32,
    /// `reg_offset`
    pub reg_offset: i32,
    /// `temp_reg` (Java default `-1`)
    pub temp_reg: Option<i32>,
    /// `is_intrinsic`
    pub is_intrinsic: bool,
    /// `is_dynamic`
    pub is_dynamic: bool,
    /// `is_final`
    pub is_final: bool,
}

/// `Builder.removeBuilderNames` (a `static final` constant).
pub const REMOVE_BUILDER_NAMES: bool = true;

/// The concrete Java subclass and its own fields.
#[derive(Clone, Debug)]
pub enum BuilderKind {
    /// `GlobalBuilder` (extends `PackageBuilder`)
    Global(GlobalB),
    /// `PackageBuilder`
    Package,
    /// `ClassBuilder`
    Class(ClassB),
    /// `InstanceBuilder`
    Instance(InstanceB),
    /// `ActivationBuilder`
    Activation,
    /// `FunctionBuilder`
    Function,
    /// `CatchBuilder` (extends `ActivationBuilder`)
    Catch(CatchB),
    /// `WithBuilder`
    With,
    /// `ImportBuilder`
    Import,
    /// `OrdinaryBuilder`
    Ordinary,
    /// `ConfigurationBuilder`
    Configuration,
}

/// `GlobalBuilder` fields.
#[derive(Clone, Debug, Default)]
pub struct GlobalB {
    /// `is_in_package`
    pub is_in_package: bool,
}

/// `ClassBuilder` fields.
#[derive(Clone, Debug, Default)]
pub struct ClassB {
    /// `basebui`
    pub basebui: Option<BuilderId>,
    /// `is_interface`
    pub is_interface: bool,
    /// `protected_namespace` (alias of the namespace the class definition made)
    pub protected_namespace: Option<NsId>,
    /// `static_protected_namespace`
    pub static_protected_namespace: Option<NsId>,
}

/// `InstanceBuilder` fields.
#[derive(Clone, Debug)]
pub struct InstanceB {
    /// `has_ctor`
    pub has_ctor: bool,
    /// `calls_super_ctor`
    pub calls_super_ctor: bool,
    /// `ctor_name`
    pub ctor_name: Option<Atom>,
    /// `basebui`
    pub basebui: Option<BuilderId>,
    /// `canEarlyBind` (default `true`)
    pub can_early_bind: bool,
    /// `interface_refs` (in declaration order; `InterfaceWalker` walks them)
    pub interface_refs: Vec<RefId>,
}

/// `CatchBuilder` fields.
#[derive(Clone, Debug, Default)]
pub struct CatchB {
    /// `hasParameter`
    pub has_parameter: bool,
}

/// Copyable discriminant of [`BuilderKind`] for dispatch without a borrow.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum BuilderTag {
    Global,
    Package,
    Class,
    Instance,
    Activation,
    Function,
    Catch,
    With,
    Import,
    Ordinary,
    Configuration,
}

impl Builder {
    /// `protected Builder()`: Java field defaults (`pkgname = ""`,
    /// `temp_reg = -1`, everything else 0/false/null).
    // java: Builder.java:77 Builder()
    pub fn new(kind: BuilderKind) -> Self {
        Builder {
            c: BuilderCommon {
                object_value: None,
                context_id: None,
                classname: None,
                pkgname: Atom::EMPTY,
                var_offset: 0,
                method_offset: 0,
                method_count: 0,
                local_method_count: 0,
                reg_offset: 0,
                temp_reg: None,
                is_intrinsic: false,
                is_dynamic: false,
                is_final: false,
            },
            kind,
        }
    }

    // java: n/a — copyable discriminant for dispatch
    pub fn tag(&self) -> BuilderTag {
        match self.kind {
            BuilderKind::Global(_) => BuilderTag::Global,
            BuilderKind::Package => BuilderTag::Package,
            BuilderKind::Class(_) => BuilderTag::Class,
            BuilderKind::Instance(_) => BuilderTag::Instance,
            BuilderKind::Activation => BuilderTag::Activation,
            BuilderKind::Function => BuilderTag::Function,
            BuilderKind::Catch(_) => BuilderTag::Catch,
            BuilderKind::With => BuilderTag::With,
            BuilderKind::Import => BuilderTag::Import,
            BuilderKind::Ordinary => BuilderTag::Ordinary,
            BuilderKind::Configuration => BuilderTag::Configuration,
        }
    }

    /// `instanceof ClassBuilder`.
    // java: n/a — `instanceof ClassBuilder` + cast
    pub fn as_class(&self) -> Option<&ClassB> {
        match &self.kind {
            BuilderKind::Class(c) => Some(c),
            _ => None,
        }
    }

    // java: n/a — `instanceof ClassBuilder` + cast
    pub fn as_class_mut(&mut self) -> Option<&mut ClassB> {
        match &mut self.kind {
            BuilderKind::Class(c) => Some(c),
            _ => None,
        }
    }

    /// `instanceof InstanceBuilder`.
    // java: n/a — `instanceof InstanceBuilder` + cast
    pub fn as_instance(&self) -> Option<&InstanceB> {
        match &self.kind {
            BuilderKind::Instance(i) => Some(i),
            _ => None,
        }
    }

    // java: n/a — `instanceof InstanceBuilder` + cast
    pub fn as_instance_mut(&mut self) -> Option<&mut InstanceB> {
        match &mut self.kind {
            BuilderKind::Instance(i) => Some(i),
            _ => None,
        }
    }

    /// `instanceof ActivationBuilder` (true for `CatchBuilder` too).
    // java: n/a — `instanceof ActivationBuilder`
    pub fn is_activation(&self) -> bool {
        matches!(self.kind, BuilderKind::Activation | BuilderKind::Catch(_))
    }

    /// `instanceof PackageBuilder` (true for `GlobalBuilder` too).
    // java: n/a — `instanceof PackageBuilder`
    pub fn is_package(&self) -> bool {
        matches!(self.kind, BuilderKind::Package | BuilderKind::Global(_))
    }

    /// `false` for `CatchBuilder` and `WithBuilder`.
    // java: Builder.java:546 hasRegisterOffset() + CatchBuilder.java:26 + WithBuilder.java:34
    pub fn has_register_offset(&self) -> bool {
        !matches!(self.kind, BuilderKind::Catch(_) | BuilderKind::With)
    }
}

impl Sema {
    // java: n/a — copyable discriminant for dispatch
    pub fn builder_tag(&self, bui: BuilderId) -> BuilderTag {
        self.builders[bui].tag()
    }

    /// Put a builder in the arena.
    // java: n/a — `new XxxBuilder(…)` placed in the arena
    pub fn new_builder(&mut self, b: Builder) -> BuilderId {
        self.builders.push(b)
    }
}

// ---- non-virtual Builder methods ----

/// `getNamesAndCreate().putAll(names)` on the built object.
// java: Builder.java:102 addNames(Names)
pub fn add_names(sema: &mut Sema, bui: BuilderId, names: Option<&Names>) {
    if let Some(names) = names {
        let ov = sema.builders[bui]
            .c
            .object_value
            .expect("asc: builder used before build()");
        with_names_and_create(sema, ov, |own, sema| own.put_all(sema, names));
    }
}

/// The built object's names (`removeBuilderNames`).
// java: Builder.java:110 getNames()
pub fn get_names(sema: &Sema, bui: BuilderId) -> Option<&Names> {
    let ov = sema.builders[bui]
        .c
        .object_value
        .expect("asc: builder used before build()");
    crate::object::get_names(sema, ov)
}

/// `ob.getNamesAndCreate()` followed by a `Names` method that also reads
/// the semantic graph (namespace names): the table is taken out of the
/// arena for the call and put back. A wrapper's table is its wrapped
/// object's (`ObjectValueWrapper.getNamesAndCreate`).
// java: n/a — `getNamesAndCreate().putMask/putAll(…)` without a double borrow
pub(crate) fn with_names_and_create<R>(
    sema: &mut Sema,
    ob: ObjId,
    f: impl FnOnce(&mut Names, &Sema) -> R,
) -> R {
    let mut owner = ob;
    while let crate::value::ObjKind::Wrapper(w) = sema.objects[owner].kind {
        owner = w;
    }
    let mut names = sema.objects[owner].names.take().unwrap_or_default();
    let r = f(&mut names, sema);
    sema.objects[owner].names = Some(names);
    r
}

/// A piece of a Java string concatenation (see [`concat`]).
#[derive(Copy, Clone, Debug)]
pub(crate) enum Piece<'a> {
    Atom(Atom),
    Str(&'a str),
}

/// Java `String` concatenation (`classname + "$" + name`), exact on UTF-16
/// code units (a lone lead surrogate followed by a lone trail joins), interned.
// java: n/a — Java `+` on strings
pub(crate) fn concat(atoms: &mut crate::idx::Interner, pieces: &[Piece<'_>]) -> Atom {
    let mut units: Vec<u16> = Vec::new();
    for piece in pieces {
        match *piece {
            Piece::Atom(a) => units.extend(atoms.wtf8(a).code_units()),
            Piece::Str(s) => units.extend(s.encode_utf16()),
        }
    }
    atoms.intern_wtf8(&asc_abc::jvm::Wtf8Buf::from_utf16(&units))
}

/// `"" + classname`: `QName.toString()`, or `"null"` for a `null` QName.
// java: QName.java:51 toString() (as a concatenation operand)
pub(crate) fn qname_to_string(cx: &mut Cx, q: Option<&QName>) -> Atom {
    match q {
        Some(q) => q.to_java_string(cx.sema, cx.atoms),
        None => cx.atoms.intern("null"),
    }
}

/// A no-op while `removeBuilderNames` (the private `getNamesAndCreate` is
/// `object::get_names_and_create` on `object_value`).
// java: Builder.java:126 clearNames() + :115
pub fn clear_names(sema: &mut Sema, bui: BuilderId) {
    let _ = (sema, bui);
}

/// See [`base::check_slot_index`].
// java: Builder.java:503 CHECK_SLOT_INDEX(int,int) (final)
pub fn check_slot_index(a: Option<i32>, b: i32) {
    base::check_slot_index(a, b);
}

// ---- virtual dispatch (one fn per Java virtual) ----

/// Initialise `ob` for this builder (sets `object_value`, `context_id`, offsets).
// java: Builder.java:100 build(Context,ObjectValue) (abstract)
pub fn build(cx: &mut Cx, bui: BuilderId, ob: ObjId) {
    use BuilderTag as T;
    match cx.sema.builder_tag(bui) {
        T::Global => global::build(cx, bui, ob),
        T::Package => package::build(cx, bui, ob),
        T::Class => class::build(cx, bui, ob),
        T::Instance => instance::build(cx, bui, ob),
        T::Activation | T::Catch => activation::build(cx, bui, ob),
        T::Function => function::build(cx, bui, ob),
        T::With => with::build(cx, bui, ob),
        T::Import => import::build(cx, bui, ob),
        T::Ordinary => ordinary::build(cx, bui, ob),
        T::Configuration => configuration::build(cx, bui, ob),
    }
}

// java: Builder.java:135 UnaryOperator(Context,ObjectValue,TypeValue,int,int) (virtual dispatch)
pub fn unary_operator(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    ty: Option<TypeId>,
    call_seq: u8,
    slot_id: i32,
) {
    base::unary_operator(cx, bui, ob, ty, call_seq, slot_id)
}

// java: Builder.java:143 UnaryOverload(Context,ObjectValue,int,TypeValue,TypeValue,int,int) (virtual dispatch)
pub fn unary_overload(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    slot_id: i32,
    ty: Option<TypeId>,
    opd_type: TypeId,
    call_seq: u8,
    over_id: i32,
) {
    base::unary_overload(cx, bui, ob, slot_id, ty, opd_type, call_seq, over_id)
}

// java: Builder.java:151 BinaryOperator(Context,ObjectValue,TypeValue,int) (virtual dispatch)
pub fn binary_operator(cx: &mut Cx, bui: BuilderId, ob: ObjId, ty: Option<TypeId>, slot_id: i32) {
    base::binary_operator(cx, bui, ob, ty, slot_id)
}

// java: Builder.java:159 BinaryOverload(Context,ObjectValue,int,TypeValue,TypeValue,TypeValue,int) (virtual dispatch)
pub fn binary_overload(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    slot_id: i32,
    ty: Option<TypeId>,
    lhs_type: TypeId,
    rhs_type: TypeId,
    over_id: i32,
) {
    base::binary_overload(cx, bui, ob, slot_id, ty, lhs_type, rhs_type, over_id)
}

// java: Builder.java:177 ExplicitGet(Context,ObjectValue,String,ObjectValue,TypeValue,boolean,boolean,int,int,int) (virtual dispatch)
pub fn explicit_get_single_ns(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    name: Atom,
    ns: NsId,
    ty: Option<TypeId>,
    is_final: bool,
    is_override: bool,
    expected_id: Option<i32>,
    method_id: Option<i32>,
    var_id: Option<i32>,
) -> i32 {
    base::explicit_get_single_ns(
        cx,
        bui,
        ob,
        name,
        ns,
        ty,
        is_final,
        is_override,
        expected_id,
        method_id,
        var_id,
    )
}

// java: Builder.java:199 ExplicitGet(Context,ObjectValue,String,Namespaces,TypeValue,boolean,boolean,int,int,int) (virtual dispatch)
pub fn explicit_get(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    name: Atom,
    nss: &[NsId],
    ty: Option<TypeId>,
    is_final: bool,
    is_override: bool,
    expected_id: Option<i32>,
    method_id: Option<i32>,
    var_id: Option<i32>,
) -> i32 {
    use BuilderTag as T;
    match cx.sema.builder_tag(bui) {
        T::Class => class::explicit_get(
            cx,
            bui,
            ob,
            name,
            nss,
            ty,
            is_final,
            is_override,
            expected_id,
            method_id,
            var_id,
        ),
        T::Instance => instance::explicit_get(
            cx,
            bui,
            ob,
            name,
            nss,
            ty,
            is_final,
            is_override,
            expected_id,
            method_id,
            var_id,
        ),
        T::Import => import::explicit_get(
            cx,
            bui,
            ob,
            name,
            nss,
            ty,
            is_final,
            is_override,
            expected_id,
            method_id,
            var_id,
        ),
        _ => base::explicit_get(
            cx,
            bui,
            ob,
            name,
            nss,
            ty,
            is_final,
            is_override,
            expected_id,
            method_id,
            var_id,
        ),
    }
}

// java: Builder.java:235 ExplicitSet(Context,ObjectValue,String,ObjectValue,TypeValue,boolean,boolean,int,int,int) (virtual dispatch)
pub fn explicit_set_single_ns(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    name: Atom,
    ns: NsId,
    ty: Option<TypeId>,
    is_final: bool,
    is_override: bool,
    expected_id: Option<i32>,
    method_id: Option<i32>,
    var_id: Option<i32>,
) -> i32 {
    use BuilderTag as T;
    match cx.sema.builder_tag(bui) {
        T::Class => class::explicit_set_single_ns(
            cx,
            bui,
            ob,
            name,
            ns,
            ty,
            is_final,
            is_override,
            expected_id,
            method_id,
            var_id,
        ),
        T::Instance => instance::explicit_set_single_ns(
            cx,
            bui,
            ob,
            name,
            ns,
            ty,
            is_final,
            is_override,
            expected_id,
            method_id,
            var_id,
        ),
        _ => base::explicit_set_single_ns(
            cx,
            bui,
            ob,
            name,
            ns,
            ty,
            is_final,
            is_override,
            expected_id,
            method_id,
            var_id,
        ),
    }
}

// java: Builder.java:261 ExplicitSet(Context,ObjectValue,String,Namespaces,TypeValue,boolean,boolean,int,int,int) (virtual dispatch)
pub fn explicit_set(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    name: Atom,
    nss: &[NsId],
    ty: Option<TypeId>,
    is_final: bool,
    is_override: bool,
    expected_id: Option<i32>,
    method_id: Option<i32>,
    var_id: Option<i32>,
) -> i32 {
    use BuilderTag as T;
    match cx.sema.builder_tag(bui) {
        T::Class => class::explicit_set(
            cx,
            bui,
            ob,
            name,
            nss,
            ty,
            is_final,
            is_override,
            expected_id,
            method_id,
            var_id,
        ),
        T::Instance => instance::explicit_set(
            cx,
            bui,
            ob,
            name,
            nss,
            ty,
            is_final,
            is_override,
            expected_id,
            method_id,
            var_id,
        ),
        T::Import => import::explicit_set(
            cx,
            bui,
            ob,
            name,
            nss,
            ty,
            is_final,
            is_override,
            expected_id,
            method_id,
            var_id,
        ),
        _ => base::explicit_set(
            cx,
            bui,
            ob,
            name,
            nss,
            ty,
            is_final,
            is_override,
            expected_id,
            method_id,
            var_id,
        ),
    }
}

// java: Builder.java:292 ExplicitVar(Context,ObjectValue,String,ObjectValue,TypeValue,int,int,int) (virtual dispatch)
pub fn explicit_var_single_ns(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    name: Atom,
    ns: NsId,
    ty: Option<TypeId>,
    expected_id: Option<i32>,
    method_id: Option<i32>,
    var_id: Option<i32>,
) -> i32 {
    use BuilderTag as T;
    match cx.sema.builder_tag(bui) {
        T::Class => {
            class::explicit_var_single_ns(cx, bui, ob, name, ns, ty, expected_id, method_id, var_id)
        }
        T::Instance => instance::explicit_var_single_ns(
            cx,
            bui,
            ob,
            name,
            ns,
            ty,
            expected_id,
            method_id,
            var_id,
        ),
        _ => {
            base::explicit_var_single_ns(cx, bui, ob, name, ns, ty, expected_id, method_id, var_id)
        }
    }
}

// java: Builder.java:314 ExplicitVar(Context,ObjectValue,String,Namespaces,TypeValue,int,int,int) (virtual dispatch)
pub fn explicit_var(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    name: Atom,
    nss: &[NsId],
    ty: Option<TypeId>,
    expected_id: Option<i32>,
    method_id: Option<i32>,
    var_id: Option<i32>,
) -> i32 {
    use BuilderTag as T;
    match cx.sema.builder_tag(bui) {
        T::Class => class::explicit_var(cx, bui, ob, name, nss, ty, expected_id, method_id, var_id),
        T::Instance => {
            instance::explicit_var(cx, bui, ob, name, nss, ty, expected_id, method_id, var_id)
        }
        T::Import => {
            import::explicit_var(cx, bui, ob, name, nss, ty, expected_id, method_id, var_id)
        }
        _ => base::explicit_var(cx, bui, ob, name, nss, ty, expected_id, method_id, var_id),
    }
}

// java: Builder.java:341 ImplicitVar(Context,ObjectValue,String,ObjectValue,TypeValue,int,int,int) (virtual dispatch)
pub fn implicit_var(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    name: Atom,
    ns: NsId,
    ty: Option<TypeId>,
    expected_id: Option<i32>,
    method_id: Option<i32>,
    var_id: Option<i32>,
) -> i32 {
    base::implicit_var(cx, bui, ob, name, ns, ty, expected_id, method_id, var_id)
}

// java: Builder.java:354 ImplicitCall(Context,ObjectValue,int,TypeValue,int,int,int) (virtual dispatch)
pub fn implicit_call(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    slot_id: i32,
    ty: Option<TypeId>,
    call_seq: u8,
    method_id: Option<i32>,
    expected_id: Option<i32>,
) {
    use BuilderTag as T;
    match cx.sema.builder_tag(bui) {
        T::Class => {
            class::implicit_call(cx, bui, ob, slot_id, ty, call_seq, method_id, expected_id)
        }
        T::Instance => {
            instance::implicit_call(cx, bui, ob, slot_id, ty, call_seq, method_id, expected_id)
        }
        _ => base::implicit_call(cx, bui, ob, slot_id, ty, call_seq, method_id, expected_id),
    }
}

// java: Builder.java:369 ExplicitCall(Context,ObjectValue,String,ObjectValue,TypeValue,boolean,boolean,int,int,int) (virtual dispatch)
pub fn explicit_call_single_ns(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    name: Atom,
    ns: NsId,
    ty: Option<TypeId>,
    is_final: bool,
    is_override: bool,
    expected_id: Option<i32>,
    method_id: Option<i32>,
    var_id: Option<i32>,
) -> i32 {
    use BuilderTag as T;
    match cx.sema.builder_tag(bui) {
        T::Instance => instance::explicit_call_single_ns(
            cx,
            bui,
            ob,
            name,
            ns,
            ty,
            is_final,
            is_override,
            expected_id,
            method_id,
            var_id,
        ),
        _ => base::explicit_call_single_ns(
            cx,
            bui,
            ob,
            name,
            ns,
            ty,
            is_final,
            is_override,
            expected_id,
            method_id,
            var_id,
        ),
    }
}

// java: Builder.java:387 ExplicitCall(Context,ObjectValue,String,Namespaces,TypeValue,boolean,boolean,int,int,int) (virtual dispatch)
pub fn explicit_call(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    name: Atom,
    nss: &[NsId],
    ty: Option<TypeId>,
    is_final: bool,
    is_override: bool,
    expected_id: Option<i32>,
    method_id: Option<i32>,
    var_id: Option<i32>,
) -> i32 {
    use BuilderTag as T;
    match cx.sema.builder_tag(bui) {
        T::Global => global::explicit_call(
            cx,
            bui,
            ob,
            name,
            nss,
            ty,
            is_final,
            is_override,
            expected_id,
            method_id,
            var_id,
        ),
        T::Package => package::explicit_call(
            cx,
            bui,
            ob,
            name,
            nss,
            ty,
            is_final,
            is_override,
            expected_id,
            method_id,
            var_id,
        ),
        T::Class => class::explicit_call(
            cx,
            bui,
            ob,
            name,
            nss,
            ty,
            is_final,
            is_override,
            expected_id,
            method_id,
            var_id,
        ),
        T::Instance => instance::explicit_call(
            cx,
            bui,
            ob,
            name,
            nss,
            ty,
            is_final,
            is_override,
            expected_id,
            method_id,
            var_id,
        ),
        T::Activation | T::Catch => activation::explicit_call(
            cx,
            bui,
            ob,
            name,
            nss,
            ty,
            is_final,
            is_override,
            expected_id,
            method_id,
            var_id,
        ),
        T::Import => import::explicit_call(
            cx,
            bui,
            ob,
            name,
            nss,
            ty,
            is_final,
            is_override,
            expected_id,
            method_id,
            var_id,
        ),
        _ => base::explicit_call(
            cx,
            bui,
            ob,
            name,
            nss,
            ty,
            is_final,
            is_override,
            expected_id,
            method_id,
            var_id,
        ),
    }
}

// java: Builder.java:412 ImplicitConstruct(Context,ObjectValue,int,TypeValue,int,int,int) (virtual dispatch)
pub fn implicit_construct(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    slot_id: i32,
    ty: Option<TypeId>,
    call_seq: u8,
    method_id: Option<i32>,
    expected_id: Option<i32>,
) {
    base::implicit_construct(cx, bui, ob, slot_id, ty, call_seq, method_id, expected_id)
}

/// Allocate a variable index (`None` = Java `-1`, intrinsic).
// java: Builder.java:420 Variable(Context,ObjectValue) (virtual dispatch)
pub fn variable(cx: &mut Cx, bui: BuilderId, ob: ObjId) -> Option<i32> {
    use BuilderTag as T;
    match cx.sema.builder_tag(bui) {
        T::Global | T::Package => package::variable(cx, bui, ob),
        T::Class => class::variable(cx, bui, ob),
        T::Instance => instance::variable(cx, bui, ob),
        T::Import => import::variable(cx, bui, ob),
        _ => base::variable(cx, bui, ob),
    }
}

/// The disp id for a method (`None` = Java `-1`, intrinsic).
// java: Builder.java:425 Method(Context,ObjectValue,String,Namespaces,boolean) (virtual dispatch)
pub fn method(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    name: Atom,
    nss: &[NsId],
    is_intrinsic: bool,
) -> Option<i32> {
    use BuilderTag as T;
    match cx.sema.builder_tag(bui) {
        T::Class => class::method(cx, bui, ob, name, nss, is_intrinsic),
        T::Instance => instance::method(cx, bui, ob, name, nss, is_intrinsic),
        T::Activation | T::Catch => activation::method(cx, bui, ob, name, nss, is_intrinsic),
        T::Import => import::method(cx, bui, ob, name, nss, is_intrinsic),
        _ => base::method(cx, bui, ob, name, nss, is_intrinsic),
    }
}

/// Local method table index (with `removeBuilderNames`: the existing method id of a slot declared by this object, else `++local_method_count`).
// java: Builder.java:447 GetMethodId(Context,String,Namespaces) (virtual dispatch)
pub fn get_method_id(cx: &mut Cx, bui: BuilderId, name: Atom, nss: &[NsId]) -> i32 {
    base::get_method_id(cx, bui, name, nss)
}

/// Record a builder name (a no-op for VAR/METHOD names while `removeBuilderNames`).
// java: Builder.java:491 Name(Context,int,String,ObjectValue) (virtual dispatch)
pub fn name(cx: &mut Cx, bui: BuilderId, kind: i32, name: Atom, qualifier: NsId) {
    use BuilderTag as T;
    match cx.sema.builder_tag(bui) {
        T::Import => import::name(cx, bui, kind, name, qualifier),
        _ => base::name(cx, bui, kind, name, qualifier),
    }
}

// java: Builder.java:511 InheritCall(Context,ObjectValue,String,ObjectValue,Slot,Slot) (virtual dispatch)
pub fn inherit_call(
    cx: &mut Cx,
    bui: BuilderId,
    ob: ObjId,
    name: Atom,
    ns: NsId,
    explicit_slot: SlotId,
    implicit_slot: SlotId,
) {
    base::inherit_call(cx, bui, ob, name, ns, explicit_slot, implicit_slot)
}

// java: Builder.java:520 InheritGet(Context,ObjectValue,String,ObjectValue,Slot) (virtual dispatch)
pub fn inherit_get(cx: &mut Cx, bui: BuilderId, ob: ObjId, name: Atom, ns: NsId, slot: SlotId) {
    base::inherit_get(cx, bui, ob, name, ns, slot)
}

// java: Builder.java:527 InheritSet(Context,ObjectValue,String,ObjectValue,Slot) (virtual dispatch)
pub fn inherit_set(cx: &mut Cx, bui: BuilderId, ob: ObjId, name: Atom, ns: NsId, slot: SlotId) {
    base::inherit_set(cx, bui, ob, name, ns, slot)
}

// java: Builder.java:534 InheritVar(Context,ObjectValue,String,ObjectValue,Slot) (virtual dispatch)
pub fn inherit_var(cx: &mut Cx, bui: BuilderId, ob: ObjId, name: Atom, ns: NsId, slot: SlotId) {
    base::inherit_var(cx, bui, ob, name, ns, slot)
}

#[cfg(test)]
mod tests {
    use super::{Piece, concat};
    use crate::idx::Interner;
    use asc_abc::jvm::Wtf8Buf;

    #[test]
    fn concat_is_java_string_concatenation() {
        let mut atoms = Interner::new();
        let a = atoms.intern("flash.display:Sprite");
        let m = atoms.intern("addChild");
        let r = concat(
            &mut atoms,
            &[Piece::Atom(a), Piece::Str("$"), Piece::Atom(m)],
        );
        assert_eq!(atoms.str(r), "flash.display:Sprite$addChild");
        // A lone lead and a lone trail surrogate join into one code point.
        let lead = atoms.intern_wtf8(&Wtf8Buf::from_utf16(&[0xD83D]));
        let trail = atoms.intern_wtf8(&Wtf8Buf::from_utf16(&[0xDE00]));
        let r = concat(&mut atoms, &[Piece::Atom(lead), Piece::Atom(trail)]);
        assert_eq!(atoms.str(r), "\u{1F600}");
    }
}
