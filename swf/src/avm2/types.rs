use bitflags::bitflags;
use std::marker::PhantomData;

#[derive(Clone, Debug, PartialEq)]
pub struct AbcFile {
    pub major_version: u16,
    pub minor_version: u16,
    pub constant_pool: ConstantPool,
    pub methods: Vec<Method>,
    pub metadata: Vec<Metadata>,
    pub instances: Vec<Instance>,
    pub classes: Vec<Class>,
    pub scripts: Vec<Script>,
    pub method_bodies: Vec<MethodBody>,
    /// With `Reader::new_ranged`, `methods` and `method_bodies` stay empty: each method info is
    /// kept as where it is in the data read (and its body's index), each body as its offset,
    /// and parsed again when wanted (`method_in`, `method_body_in`). A loaded method is read
    /// once, and most methods of a client's libraries never are.
    pub method_refs: Vec<MethodRef>,
    /// With `Reader::new_ranged`: the offset of each method body in the data read.
    pub method_body_offsets: Vec<u32>,
}

/// A method info of a ranged read: where it is in the data read, and its body's index
/// (`u32::MAX` without one).
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct MethodRef {
    pub pos: u32,
    pub body: u32,
}

/// The fixed fields at the start of a method body.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct MethodBodyHeader {
    pub max_stack: u32,
    pub num_locals: u32,
    pub init_scope_depth: u32,
    pub max_scope_depth: u32,
}

impl AbcFile {
    /// The number of method infos.
    pub fn method_count(&self) -> usize {
        self.methods.len() + self.method_refs.len()
    }

    /// The index of method `i`'s body, if it has one.
    pub fn method_body_index(&self, i: usize) -> Option<u32> {
        if let Some(r) = self.method_refs.get(i) {
            return (r.body != u32::MAX).then_some(r.body);
        }
        self.methods.get(i)?.body.map(|b| b.0)
    }

    /// Method info `i`, given the ABC bytes a ranged file was read from (ignored when owned).
    pub fn method_in<'a>(
        &'a self,
        i: usize,
        abc: &[u8],
    ) -> Result<Option<std::borrow::Cow<'a, Method>>, crate::error::AbcParseError> {
        if let Some(r) = self.method_refs.get(i) {
            let mut reader = crate::avm2::read::Reader::new_ranged(abc);
            reader.seek_absolute(abc, r.pos as usize);
            let mut method = reader.read_method()?;
            method.body = (r.body != u32::MAX).then(|| Index::new(r.body));
            return Ok(Some(std::borrow::Cow::Owned(method)));
        }
        Ok(self.methods.get(i).map(std::borrow::Cow::Borrowed))
    }

    /// Method body `i`, given the ABC bytes a ranged file was read from (ignored when owned).
    pub fn method_body_in<'a>(
        &'a self,
        i: usize,
        abc: &[u8],
    ) -> Result<Option<std::borrow::Cow<'a, MethodBody>>, crate::error::AbcParseError> {
        if let Some(&pos) = self.method_body_offsets.get(i) {
            let mut reader = crate::avm2::read::Reader::new_ranged(abc);
            reader.seek_absolute(abc, pos as usize);
            return Ok(Some(std::borrow::Cow::Owned(reader.read_method_body()?)));
        }
        Ok(self.method_bodies.get(i).map(std::borrow::Cow::Borrowed))
    }

    /// The fixed fields of method body `i` (see `method_body_in`).
    pub fn method_body_header_in(
        &self,
        i: usize,
        abc: &[u8],
    ) -> Result<Option<MethodBodyHeader>, crate::error::AbcParseError> {
        if let Some(&pos) = self.method_body_offsets.get(i) {
            let mut reader = crate::avm2::read::Reader::new(abc);
            reader.seek_absolute(abc, pos as usize);
            return reader.read_method_body_header().map(Some);
        }
        Ok(self.method_bodies.get(i).map(|b| MethodBodyHeader {
            max_stack: b.max_stack,
            num_locals: b.num_locals,
            init_scope_depth: b.init_scope_depth,
            max_scope_depth: b.max_scope_depth,
        }))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConstantPool {
    pub ints: Vec<i32>,
    pub uints: Vec<u32>,
    pub doubles: Vec<f64>,
    pub strings: StringPool,
    pub namespaces: Vec<Namespace>,
    pub namespace_sets: Vec<NamespaceSet>,
    pub multinames: Vec<Multiname>,
    /// The parameter lists of `Multiname::TypeName`s, kept out of line so that a `Multiname`
    /// is 12 bytes.
    pub type_parameters: Vec<Box<[Index<Multiname>]>>,
    /// With `Reader::new_ranged`, `multinames` and `type_parameters` stay empty: each
    /// multiname is kept as its offset in the data read and parsed again when wanted
    /// (`multiname_in`; a loaded multiname is read once, and most never are).
    pub multiname_offsets: Vec<u32>,
}

impl ConstantPool {
    /// The number of multinames (without the implicit 0th).
    pub fn multiname_count(&self) -> usize {
        self.multinames.len() + self.multiname_offsets.len()
    }

    /// Multiname `i` (0-based: pool index `i + 1`), given the ABC bytes a ranged pool was read
    /// from (ignored when owned). The `parameters` of a ranged `TypeName` mean nothing: use
    /// `type_parameters_in`.
    pub fn multiname_in<'a>(
        &'a self,
        i: usize,
        abc: &[u8],
    ) -> Result<Option<std::borrow::Cow<'a, Multiname>>, crate::error::AbcParseError> {
        if let Some(&pos) = self.multiname_offsets.get(i) {
            let mut reader = crate::avm2::read::Reader::new(abc);
            reader.seek_absolute(abc, pos as usize);
            let (multiname, _) = reader.read_multiname_with_params()?;
            return Ok(Some(std::borrow::Cow::Owned(multiname)));
        }
        Ok(self.multinames.get(i).map(std::borrow::Cow::Borrowed))
    }

    /// The parameters of multiname `i` (0-based), if it is a `TypeName` (see `multiname_in`).
    pub fn type_parameters_in<'a>(
        &'a self,
        i: usize,
        abc: &[u8],
    ) -> Result<Option<std::borrow::Cow<'a, [Index<Multiname>]>>, crate::error::AbcParseError> {
        if let Some(&pos) = self.multiname_offsets.get(i) {
            let mut reader = crate::avm2::read::Reader::new(abc);
            reader.seek_absolute(abc, pos as usize);
            let (_, params) = reader.read_multiname_with_params()?;
            return Ok(params.map(std::borrow::Cow::Owned));
        }
        Ok(match self.multinames.get(i) {
            Some(Multiname::TypeName { parameters, .. }) => self
                .type_parameters
                .get(*parameters as usize)
                .map(|p| std::borrow::Cow::Borrowed(&p[..])),
            _ => None,
        })
    }
}

/// All constant-pool strings: stored in one buffer, or, when read with `Reader::new_ranged`, as
/// offsets into the ABC bytes the reader was given (the caller keeps those alive; see `get_in`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StringPool {
    /// The strings' bytes, back to back. Empty when ranged.
    data: Vec<u8>,
    /// Owned: `offsets[i]` is the end of string `i` in `data`. Ranged: the offset of string
    /// `i`'s u30 length prefix in the ABC bytes.
    offsets: Vec<u32>,
    ranged: bool,
}

impl StringPool {
    /// A pool of strings that stay in the ABC bytes: `offsets[i]` is where string `i`'s u30
    /// length prefix starts in them.
    pub fn ranged(offsets: Vec<u32>) -> Self {
        Self {
            data: Vec::new(),
            offsets,
            ranged: true,
        }
    }

    pub fn len(&self) -> usize {
        self.offsets.len()
    }

    pub fn is_empty(&self) -> bool {
        self.offsets.is_empty()
    }

    /// Whether the strings are offsets into the ABC bytes (`get_in` needs those bytes).
    pub fn is_ranged(&self) -> bool {
        self.ranged
    }

    /// String `i` of an owned pool; `None` for a ranged pool (use `get_in`).
    pub fn get(&self, i: usize) -> Option<&[u8]> {
        if self.ranged {
            return None;
        }
        let end = *self.offsets.get(i)? as usize;
        let start = if i == 0 { 0 } else { self.offsets[i - 1] as usize };
        Some(&self.data[start..end])
    }

    /// String `i`, given the ABC bytes a ranged pool was read from (ignored when owned).
    pub fn get_in<'a>(&'a self, i: usize, abc: &'a [u8]) -> Option<&'a [u8]> {
        if !self.ranged {
            return self.get(i);
        }
        let mut pos = *self.offsets.get(i)? as usize;
        // The u30 length prefix, as `ReadSwfExt::read_encoded_u32`.
        let mut len: u32 = 0;
        for shift in (0..35).step_by(7) {
            let byte = u32::from(*abc.get(pos)?);
            pos += 1;
            len |= (byte & 0b0111_1111) << shift;
            if byte & 0b1000_0000 == 0 {
                break;
            }
        }
        abc.get(pos..pos.checked_add(len as usize)?)
    }

    pub fn push(&mut self, s: &[u8]) {
        assert!(!self.ranged, "push to a ranged StringPool");
        self.data.extend_from_slice(s);
        self.offsets.push(self.data.len() as u32);
    }

    /// The strings of an owned pool.
    pub fn iter(&self) -> impl Iterator<Item = &[u8]> {
        (0..self.len()).map(|i| &self[i])
    }
}

impl std::ops::Index<usize> for StringPool {
    type Output = [u8];

    fn index(&self, i: usize) -> &[u8] {
        self.get(i).expect("string index out of bounds")
    }
}

impl<S: AsRef<[u8]>> FromIterator<S> for StringPool {
    fn from_iter<I: IntoIterator<Item = S>>(iter: I) -> Self {
        let mut pool = Self::default();
        for s in iter {
            pool.push(s.as_ref());
        }
        pool.data.shrink_to_fit();
        pool.offsets.shrink_to_fit();
        pool
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct Index<T>(pub u32, pub PhantomData<T>);

// see: https://github.com/rust-lang/rust/issues/26925
impl<T> Copy for Index<T> {}

// see: https://github.com/rust-lang/rust/issues/26925
impl<T> Clone for Index<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Index<T> {
    pub fn new(i: u32) -> Index<T> {
        Index(i, PhantomData)
    }

    pub fn as_u30(&self) -> u32 {
        self.0
    }
}

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum Namespace {
    Namespace(Index<String>),
    Package(Index<String>),
    PackageInternal(Index<String>),
    Protected(Index<String>),
    Explicit(Index<String>),
    StaticProtected(Index<String>),
    Private(Index<String>),
}

pub type NamespaceSet = Box<[Index<Namespace>]>;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Multiname {
    QName {
        namespace: Index<Namespace>,
        name: Index<String>,
    },
    QNameA {
        namespace: Index<Namespace>,
        name: Index<String>,
    },
    RTQName {
        name: Index<String>,
    },
    RTQNameA {
        name: Index<String>,
    },
    RTQNameL,
    RTQNameLA,
    Multiname {
        namespace_set: Index<NamespaceSet>,
        name: Index<String>,
    },
    MultinameA {
        namespace_set: Index<NamespaceSet>,
        name: Index<String>,
    },
    MultinameL {
        namespace_set: Index<NamespaceSet>,
    },
    MultinameLA {
        namespace_set: Index<NamespaceSet>,
    },
    TypeName {
        base_type: Index<Multiname>,
        /// An index into `ConstantPool::type_parameters`.
        parameters: u32,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Method {
    pub name: Index<String>,
    pub params: Box<[MethodParam]>,
    pub return_type: Index<Multiname>,
    pub flags: MethodFlags,
    // not an ABC MethodInfo property; bound when parsing MethodBodies
    pub body: Option<Index<MethodBody>>,
}

bitflags! {
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct MethodFlags: u8 {
        const NEED_ARGUMENTS  = 1 << 0;
        const NEED_ACTIVATION = 1 << 1;
        const NEED_REST       = 1 << 2;
        const HAS_OPTIONAL    = 1 << 3;
        const IGNORE_REST     = 1 << 4;
        const NATIVE          = 1 << 5;
        const SET_DXNS        = 1 << 6;
        const HAS_PARAM_NAMES = 1 << 7;
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MethodParam {
    pub name: Option<Index<String>>,
    pub kind: Index<Multiname>,
    pub default_value: Option<DefaultValue>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MethodBody {
    pub method: Index<Method>,
    pub max_stack: u32,
    pub num_locals: u32,
    pub init_scope_depth: u32,
    pub max_scope_depth: u32,
    pub code: MethodCode,
    /// Exceptions and traits, which most bodies have none of.
    pub rare: Option<Box<MethodBodyRare>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MethodBodyRare {
    pub exceptions: Box<[Exception]>,
    pub traits: Box<[Trait]>,
}

impl MethodBody {
    pub fn exceptions(&self) -> &[Exception] {
        self.rare.as_ref().map_or(&[], |r| &r.exceptions)
    }

    pub fn traits(&self) -> &[Trait] {
        self.rare.as_ref().map_or(&[], |r| &r.traits)
    }

    /// The rare parts, made if not there yet.
    pub fn rare_mut(&mut self) -> &mut MethodBodyRare {
        self.rare.get_or_insert_with(Default::default)
    }
}

/// A method body's bytecode.
#[derive(Clone, Debug, PartialEq)]
pub enum MethodCode {
    Owned(Box<[u8]>),
    /// Where the code is in the data read, with `Reader::new_ranged`.
    Range(u32, u32),
}

impl MethodCode {
    /// The code, given the ABC bytes a ranged body was read from (ignored when owned).
    pub fn get_in<'a>(&'a self, abc: &'a [u8]) -> &'a [u8] {
        match self {
            Self::Owned(code) => code,
            Self::Range(start, end) => abc.get(*start as usize..*end as usize).unwrap_or_default(),
        }
    }

    /// The code of an owned body (empty for a ranged one).
    pub fn owned(&self) -> &[u8] {
        match self {
            Self::Owned(code) => code,
            Self::Range(..) => &[],
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Exception {
    pub from_offset: u32,
    pub to_offset: u32,
    pub target_offset: u32,
    // Both of the following fields are actually `Multiname` indexes
    // despite AVM 2 description saying they are `String` ones.
    pub variable_name: Index<Multiname>,
    pub type_name: Index<Multiname>,
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub enum DefaultValue {
    Int(Index<i32>),
    Uint(Index<u32>),
    Double(Index<f64>),
    String(Index<String>),
    True,
    False,
    Null,
    Undefined,
    Namespace(Index<Namespace>),
    Package(Index<Namespace>),
    PackageInternal(Index<Namespace>),
    Protected(Index<Namespace>),
    Explicit(Index<Namespace>),
    StaticProtected(Index<Namespace>),
    Private(Index<Namespace>),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Metadata {
    pub name: Index<String>,
    pub items: Vec<MetadataItem>,
}

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub struct MetadataItem {
    pub key: Index<String>,
    pub value: Index<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Instance {
    pub name: Index<Multiname>,
    pub super_name: Index<Multiname>,
    pub is_sealed: bool,
    pub is_final: bool,
    pub is_interface: bool,
    pub protected_namespace: Option<Index<Namespace>>,
    pub interfaces: Vec<Index<Multiname>>,
    pub init_method: Index<Method>,
    pub traits: Traits,
}

/// The traits of an instance, class or script: parsed, or, when read with `Reader::new_ranged`,
/// where the list is in the data read (it was checked then), parsed again by `get_in` when
/// wanted: a class's traits are read once, when it is built, and many never are.
#[derive(Clone, Debug, PartialEq)]
pub enum Traits {
    Owned(Box<[Trait]>),
    /// The offset of the list's u30 count in the data read.
    At(u32),
}

impl Default for Traits {
    fn default() -> Self {
        Self::Owned(Box::default())
    }
}

impl From<Vec<Trait>> for Traits {
    fn from(traits: Vec<Trait>) -> Self {
        Self::Owned(traits.into_boxed_slice())
    }
}

impl Traits {
    /// The traits, given the ABC bytes a ranged list was read from (ignored when owned).
    pub fn get_in<'a>(
        &'a self,
        abc: &[u8],
    ) -> Result<std::borrow::Cow<'a, [Trait]>, crate::error::AbcParseError> {
        match self {
            Self::Owned(traits) => Ok(std::borrow::Cow::Borrowed(traits)),
            Self::At(pos) => {
                let data = abc.get(*pos as usize..).unwrap_or_default();
                crate::avm2::read::Reader::new(data)
                    .read_traits()
                    .map(std::borrow::Cow::Owned)
            }
        }
    }

    /// The traits of an owned list (empty for a ranged one).
    pub fn owned(&self) -> &[Trait] {
        match self {
            Self::Owned(traits) => traits,
            Self::At(_) => &[],
        }
    }

    /// The traits of an owned list (empty for a ranged one).
    pub fn owned_mut(&mut self) -> &mut [Trait] {
        match self {
            Self::Owned(traits) => traits,
            Self::At(_) => &mut [],
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Trait {
    pub name: Index<Multiname>,
    pub kind: TraitKind,
    pub metadata: Box<[Index<Metadata>]>,
    pub is_final: bool,
    pub is_override: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TraitKind {
    Slot {
        slot_id: u32,
        type_name: Index<Multiname>,
        value: Option<DefaultValue>,
    },
    Method {
        disp_id: u32,
        method: Index<Method>,
    },
    Getter {
        disp_id: u32,
        method: Index<Method>,
    },
    Setter {
        disp_id: u32,
        method: Index<Method>,
    },
    Class {
        slot_id: u32,
        class: Index<Class>,
    },
    Function {
        slot_id: u32,
        function: Index<Method>,
    },
    Const {
        slot_id: u32,
        type_name: Index<Multiname>,
        value: Option<DefaultValue>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Class {
    pub init_method: Index<Method>,
    pub traits: Traits,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Script {
    pub init_method: Index<Method>,
    pub traits: Traits,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LookupSwitch {
    pub default_offset: i32,
    pub case_offsets: Box<[i32]>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Add,
    AddI,
    ApplyType {
        num_types: u32,
    },
    AsType {
        type_name: Index<Multiname>,
    },
    AsTypeLate,
    BitAnd,
    BitNot,
    BitOr,
    BitXor,
    Bkpt,
    BkptLine {
        line_num: u32,
    },
    Call {
        num_args: u32,
    },
    CallMethod {
        index: u32,
        num_args: u32,
    },
    CallProperty {
        index: Index<Multiname>,
        num_args: u32,
    },
    CallPropLex {
        index: Index<Multiname>,
        num_args: u32,
    },
    CallPropVoid {
        index: Index<Multiname>,
        num_args: u32,
    },
    CallStatic {
        index: Index<Method>,
        num_args: u32,
    },
    CallSuper {
        index: Index<Multiname>,
        num_args: u32,
    },
    CallSuperVoid {
        index: Index<Multiname>,
        num_args: u32,
    },
    CheckFilter,
    Coerce {
        index: Index<Multiname>,
    },
    CoerceA,
    CoerceB,
    CoerceD,
    CoerceI,
    CoerceO,
    CoerceS,
    CoerceU,
    Construct {
        num_args: u32,
    },
    ConstructProp {
        index: Index<Multiname>,
        num_args: u32,
    },
    ConstructSuper {
        num_args: u32,
    },
    ConvertB,
    ConvertD,
    ConvertI,
    ConvertO,
    ConvertS,
    ConvertU,
    Debug {
        is_local_register: bool,
        register_name: Index<String>,
        register: u8,
    },
    DebugFile {
        file_name: Index<String>,
    },
    DebugLine {
        line_num: u32,
    },
    DecLocal {
        index: u32,
    },
    DecLocalI {
        index: u32,
    },
    Decrement,
    DecrementI,
    DeleteProperty {
        index: Index<Multiname>,
    },
    Divide,
    Dup,
    Dxns {
        index: Index<String>,
    },
    DxnsLate,
    Equals,
    EscXAttr,
    EscXElem,
    FindDef {
        index: Index<Multiname>,
    },
    FindProperty {
        index: Index<Multiname>,
    },
    FindPropStrict {
        index: Index<Multiname>,
    },
    GetDescendants {
        index: Index<Multiname>,
    },
    GetGlobalScope,
    GetGlobalSlot {
        index: u32,
    },
    GetLex {
        index: Index<Multiname>,
    },
    GetLocal {
        index: u32,
    },
    GetOuterScope {
        index: u32,
    },
    GetProperty {
        index: Index<Multiname>,
    },
    GetScopeObject {
        index: u8,
    },
    GetSlot {
        index: u32,
    },
    GetSuper {
        index: Index<Multiname>,
    },
    GreaterEquals,
    GreaterThan,
    HasNext,
    HasNext2 {
        object_register: u32,
        index_register: u32,
    },
    IfEq {
        offset: i32,
    },
    IfFalse {
        offset: i32,
    },
    IfGe {
        offset: i32,
    },
    IfGt {
        offset: i32,
    },
    IfLe {
        offset: i32,
    },
    IfLt {
        offset: i32,
    },
    IfNe {
        offset: i32,
    },
    IfNge {
        offset: i32,
    },
    IfNgt {
        offset: i32,
    },
    IfNle {
        offset: i32,
    },
    IfNlt {
        offset: i32,
    },
    IfStrictEq {
        offset: i32,
    },
    IfStrictNe {
        offset: i32,
    },
    IfTrue {
        offset: i32,
    },
    In,
    IncLocal {
        index: u32,
    },
    IncLocalI {
        index: u32,
    },
    Increment,
    IncrementI,
    InitProperty {
        index: Index<Multiname>,
    },
    InstanceOf,
    IsType {
        index: Index<Multiname>,
    },
    IsTypeLate,
    Jump {
        offset: i32,
    },
    Kill {
        index: u32,
    },
    Label,
    LessEquals,
    LessThan,
    Lf32,
    Lf64,
    Li16,
    Li32,
    Li8,
    LookupSwitch(Box<LookupSwitch>),
    LShift,
    Modulo,
    Multiply,
    MultiplyI,
    Negate,
    NegateI,
    NewActivation,
    NewArray {
        num_args: u32,
    },
    NewCatch {
        index: Index<Exception>,
    },
    NewClass {
        index: Index<Class>,
    },
    NewFunction {
        index: Index<Method>,
    },
    NewObject {
        num_args: u32,
    },
    NextName,
    NextValue,
    Nop,
    Not,
    Pop,
    PopScope,
    PushByte {
        value: u8,
    },
    PushDouble {
        value: Index<f64>,
    },
    PushFalse,
    PushInt {
        value: Index<i32>,
    },
    PushNamespace {
        value: Index<Namespace>,
    },
    PushNaN,
    PushNull,
    PushScope,
    PushShort {
        value: i16,
    },
    PushString {
        value: Index<String>,
    },
    PushTrue,
    PushUint {
        value: Index<u32>,
    },
    PushUndefined,
    PushWith,
    ReturnValue,
    ReturnVoid,
    RShift,
    SetGlobalSlot {
        index: u32,
    },
    SetLocal {
        index: u32,
    },
    SetProperty {
        index: Index<Multiname>,
    },
    SetSlot {
        index: u32,
    },
    SetSuper {
        index: Index<Multiname>,
    },
    Sf32,
    Sf64,
    Si16,
    Si32,
    Si8,
    StrictEquals,
    Subtract,
    SubtractI,
    Swap,
    Sxi1,
    Sxi16,
    Sxi8,
    Throw,
    TypeOf,
    Timestamp,
    URShift,
}
