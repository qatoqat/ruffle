// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of AbcData.java
//!
//! The decoded tables of an imported ABC (`AbcData.readAbc` and the `scan*`
//! methods), plus the accessors `AbcParser` reads them through.
//!
//! # Shape
//!
//! - Java's parallel `int[]` records become small structs; Java arrays that
//!   leave index 0 empty (`namespaces`, `namespaceSets`, `nameData`) are
//!   `Vec<Option<_>>` with `None` at 0, so an access to entry 0 is the error
//!   Java's `NullPointerException` would be.
//! - Every Java exception is a [`DecodeError`]: a read past the end, a
//!   negative array size, an index out of range, a `null` entry, an unknown
//!   multiname or trait kind. `AbcParser.parseAbc` catches them (it returns
//!   `null`); the constructor does not (see `super::AbcParser::new`).
//! - Strings are interned when they are read, as Java does
//!   (`readString(length).intern()`).
//!
//! # Not ported
//!
//! The persistent `AbcDataCache` (`/tmp/AbcDataCache.ser`, `contains`,
//! `getCacheEntry`, `finish`, `preload`) and the `Externalizable`
//! serialisation: asc reads each import afresh ([`AbcData::read`] is
//! `new AbcData("")` followed by `readAbc`, and a fresh `AbcData` is always
//! `isBuilding()`). Decimal constants are kept as their 16 raw bytes:
//! `Decimal128` is a non-goal (DESIGN.md §1), and only reading one as a
//! value is unported (`super::AbcParser`).

use asc_abc::bytes::Reader;
use asc_abc::consts::*;
use asc_abc::optimize::DecodeError;

use crate::idx::{Atom, Interner, MetaId};
use crate::metadata::{MetaData, MetaValue};
use crate::session::Sema;

/// `Result` with the Java exception as the error.
pub type R<T> = Result<T, DecodeError>;

/// `array[index]` with Java's bounds check.
// java: n/a — Java array indexing (ArrayIndexOutOfBoundsException)
pub(crate) fn at<'a, T>(items: &'a [T], index: i32, what: &str) -> R<&'a T> {
    usize::try_from(index)
        .ok()
        .and_then(|i| items.get(i))
        .ok_or_else(|| {
            DecodeError::new(format!(
                "{what} index {index} out of bounds for length {}",
                items.len()
            ))
        })
}

/// `array[index]` of a Java array whose entry may be `null`; `null` is the
/// `NullPointerException` of the dereference that follows in Java.
// java: n/a — Java array indexing + dereference (NullPointerException)
fn at_some<'a, T>(items: &'a [Option<T>], index: i32, what: &str) -> R<&'a T> {
    at(items, index, what)?
        .as_ref()
        .ok_or_else(|| DecodeError::new(format!("{what} {index} is null")))
}

/// `new T[size]`: a negative size is `NegativeArraySizeException`. The
/// capacity is capped by the bytes left, so a corrupt size cannot exhaust
/// memory before the reads fail.
// java: n/a — Java `new T[size]`
fn array_len(size: i32, what: &str) -> R<usize> {
    usize::try_from(size).map_err(|_| DecodeError::new(format!("negative {what} count {size}")))
}

// java: n/a — capacity for a Java `new T[len]` read from `r`
fn capacity(r: &Reader<'_>, len: usize) -> usize {
    len.min(r.data().len().saturating_sub(r.pos()))
}

/// `int[n]` of `readU32`s.
// java: n/a — the `for (…) a[j] = buf.readU32()` loops of the scan methods
fn read_u32s(r: &mut Reader<'_>, count: i32, what: &str) -> R<Box<[i32]>> {
    let len = array_len(count, what)?;
    let mut out = Vec::with_capacity(capacity(r, len));
    for _ in 0..len {
        out.push(r.read_u32()?);
    }
    Ok(out.into_boxed_slice())
}

/// `AbcData.Trait`: a trait as stored, before `AbcParser` turns it into
/// slots. `kind` is the raw kind byte (tag in the low four bits, attributes
/// above).
#[derive(Clone, Debug)]
pub struct Trait {
    /// `nameIndex` (a multiname index)
    pub name_index: i32,
    /// `kind`
    pub kind: i32,
    /// `data`, typed by the tag.
    pub data: TraitData,
    /// `metadata` (`null` without `TRAIT_FLAG_metadata`).
    pub metadata: Option<Box<[i32]>>,
}

/// `Trait.data` by tag group.
#[derive(Copy, Clone, Debug)]
pub enum TraitData {
    /// `TRAIT_Var`/`TRAIT_Const`: `{slot_id, trait_type, value_index, value_kind}`
    Slot {
        slot_id: i32,
        type_name: i32,
        value_index: i32,
        value_kind: i32,
    },
    /// `TRAIT_Method`/`Getter`/`Setter`: `{disp_id, method}`
    Method { disp_id: i32, method: i32 },
    /// `TRAIT_Class`/`TRAIT_Function`: `{slot_id, class_id}`
    Class { slot_id: i32, class_id: i32 },
}

impl Trait {
    // java: AbcData.java:292 Trait.getAttrs()
    pub fn get_attrs(&self) -> i32 {
        self.kind >> 4
    }

    // java: AbcData.java:297 Trait.getTag()
    pub fn get_tag(&self) -> i32 {
        self.kind & 0xf
    }

    // java: AbcData.java:301 Trait.hasMetadata()
    pub fn has_metadata(&self) -> bool {
        (self.get_attrs() & TRAIT_FLAG_METADATA) != 0
    }

    // java: AbcData.java:305 Trait.isConstTrait()
    pub fn is_const_trait(&self) -> bool {
        self.get_tag() == TRAIT_CONST
    }
}

/// `AbcData.NameData`: one multiname pool entry as stored. The variants
/// keep the kind byte (the `A` forms share a variant with the plain ones).
#[derive(Clone, Debug)]
pub enum NameData {
    /// `CONSTANT_Qname`/`QnameA`: `{ns, name}`
    QName { kind: u8, ns: i32, name: i32 },
    /// `CONSTANT_RTQname`/`RTQnameA`: `{name}`
    RtqName { kind: u8, name: i32 },
    /// `CONSTANT_Multiname`/`MultinameA`: `{name, ns_set}`
    Multiname { kind: u8, name: i32, ns_set: i32 },
    /// `CONSTANT_MultinameL`/`MultinameLA`: `{ns_set}`
    MultinameL { kind: u8, ns_set: i32 },
    /// `CONSTANT_TypeName`: `{base, count, params…}`
    TypeName { base: i32, params: Box<[i32]> },
    /// `CONSTANT_RTQnameL`/`RTQnameLA`: no data
    RtqNameL { kind: u8 },
}

/// `AbcData.BinaryMN`: the view of a multiname `AbcParser` works with.
#[derive(Clone, Debug)]
pub struct BinaryMn {
    /// `kind` (the `CONSTANT_*` byte)
    pub kind: u8,
    /// `nameID` (0 for a TypeName)
    pub name_id: i32,
    /// `nsID`: a namespace id, or a namespace-set id when `ns_is_set`
    pub ns_id: i32,
    /// `nsIsSet`
    pub ns_is_set: bool,
    /// `baseMN` (TypeName only)
    pub base_mn: i32,
    /// `params` (TypeName only; empty otherwise, Java `null`)
    pub params: Box<[i32]>,
    /// `versions`: the API version marked on the name's namespace. Java keeps
    /// a one-element `TreeSet<Integer>`; nothing reads it.
    pub versions: Option<i32>,
}

/// `AbcData.Namespace`
#[derive(Copy, Clone, Debug)]
pub struct Namespace {
    /// `nameOffset` (a string index)
    pub name_offset: i32,
    /// `nsKind` (`(byte) ns_kind`; kept unsigned, which compares the same
    /// against the `CONSTANT_*` kinds)
    pub ns_kind: u8,
}

/// `AbcData.Method`: a `method_info` as `AbcParser` needs it.
#[derive(Clone, Debug)]
pub struct Method {
    /// `returnType`
    pub return_type: i32,
    /// `paramTypes`
    pub param_types: Box<[i32]>,
    /// `nameIndex`
    pub name_index: i32,
    /// `flags`
    pub flags: i32,
    /// `optionalParamTypes` (the value indices)
    pub optional_param_types: Box<[i32]>,
    /// `optionalParamKinds`
    pub optional_param_kinds: Box<[i32]>,
    /// `paramNames` (string indices)
    pub param_names: Box<[i32]>,
}

impl Method {
    // java: AbcData.java:752 Method.getNeedsRest()
    pub fn get_needs_rest(&self) -> bool {
        (self.flags & METHOD_NEEDREST) != 0 || (self.flags & METHOD_IGNOREREST) != 0
    }

    // java: AbcData.java:755 Method.getHasOptional()
    pub fn get_has_optional(&self) -> bool {
        (self.flags & METHOD_HASOPTIONAL) != 0
    }

    // java: AbcData.java:758 Method.getHasParamNames()
    pub fn get_has_param_names(&self) -> bool {
        (self.flags & METHOD_HASPARAMNAMES) != 0
    }
}

/// `AbcData.Metadata`: a raw `metadata_info`.
#[derive(Clone, Debug)]
pub struct Metadata {
    /// `nameIndex`
    pub name_index: i32,
    /// `keys` (string indices; 0 = keyless)
    pub keys: Box<[i32]>,
    /// `values` (string indices)
    pub values: Box<[i32]>,
}

/// `AbcData.InstanceInfo`
#[derive(Clone, Debug)]
pub struct InstanceInfo {
    /// `nameIndex`
    pub name_index: i32,
    /// `superIndex`
    pub super_index: i32,
    /// `flags`
    pub flags: i32,
    /// `protectedNs`
    pub protected_ns: i32,
    /// `interfaces`
    pub interfaces: Box<[i32]>,
    /// `initIndex`
    pub init_index: i32,
    /// `iTraits`
    pub itraits: Vec<Trait>,
}

/// `AbcData.ClassInfo`
#[derive(Clone, Debug)]
pub struct ClassInfo {
    /// `clinitIndex`
    pub clinit_index: i32,
    /// `cTraits`
    pub ctraits: Vec<Trait>,
}

/// `AbcData.ScriptInfo`
#[derive(Clone, Debug)]
pub struct ScriptInfo {
    /// `initIndex`
    pub init_index: i32,
    /// `scriptTraits`
    pub traits: Vec<Trait>,
}

/// Java `AbcData`: the decoded tables of one ABC.
#[derive(Clone, Debug, Default)]
pub struct AbcData {
    /// `strings` (`strings[0]` is `""`)
    pub strings: Vec<Atom>,
    /// `ints`
    pub ints: Vec<i32>,
    /// `uints` (`readU32() & 0xFFFFFFFFL`)
    pub uints: Vec<i64>,
    /// `doubles`
    pub doubles: Vec<f64>,
    /// `decimals` (raw `Decimal128` bytes; `None` before ABC minor 17)
    pub decimals: Option<Vec<[u8; 16]>>,
    /// `namespaces`
    pub namespaces: Vec<Option<Namespace>>,
    /// `namespaceSets` (the namespace ids of each set)
    pub namespace_sets: Vec<Option<Box<[i32]>>>,
    /// `nameData`
    pub name_data: Vec<Option<NameData>>,
    /// `methods`
    pub methods: Vec<Method>,
    /// `raw_metadata`
    pub raw_metadata: Vec<Metadata>,
    /// `semantic_metadata`: the `MetaData` made from each entry, on first use
    /// (`getMetadata`), shared by every node that refers to the entry.
    pub semantic_metadata: Vec<Option<MetaId>>,
    /// `instanceInfos`
    pub instance_infos: Vec<InstanceInfo>,
    /// `classInfos`
    pub class_infos: Vec<ClassInfo>,
    /// `scriptInfos`
    pub script_infos: Vec<ScriptInfo>,
}

impl AbcData {
    /// `new AbcData("")` + `readAbc(new BytecodeBuffer(bytes))`.
    // java: AbcData.java:247 AbcData(String) + :1107 readAbc(BytecodeBuffer)
    pub fn read(bytes: &[u8], atoms: &mut Interner) -> R<Self> {
        let mut data = AbcData::default();
        data.read_abc(&mut Reader::new(bytes), atoms)?;
        Ok(data)
    }

    /// Reads the tables `AbcParser` uses; method bodies are not read.
    // java: AbcData.java:1107 readAbc(BytecodeBuffer)
    fn read_abc(&mut self, buf: &mut Reader<'_>, atoms: &mut Interner) -> R<()> {
        let minor_version = buf.read_u16()?;
        let _major_version = buf.read_u16()?;

        // Scan the bytecode for the stuff we care about
        self.scan_cpool(buf, minor_version >= MINOR_WITH_DECIMAL, atoms)?;
        self.scan_methods(buf)?;
        self.scan_metadata(buf)?;
        self.scan_classes(buf)?;
        self.scan_scripts(buf)?;
        Ok(())
    }

    // java: AbcData.java:1125 scanCpool(BytecodeBuffer,boolean)
    fn scan_cpool(
        &mut self,
        buf: &mut Reader<'_>,
        has_decimal: bool,
        atoms: &mut Interner,
    ) -> R<()> {
        let size = buf.read_u32()?;
        let len = array_len(size, "int")?;
        self.ints = Vec::with_capacity(capacity(buf, len));
        if len > 0 {
            self.ints.push(0);
        }
        for _ in 1..len {
            let v = buf.read_u32()?;
            self.ints.push(v);
        }

        let size = buf.read_u32()?;
        let len = array_len(size, "uint")?;
        self.uints = Vec::with_capacity(capacity(buf, len));
        if len > 0 {
            self.uints.push(0);
        }
        for _ in 1..len {
            let v = i64::from(buf.read_u32()?) & 0xFFFF_FFFF;
            self.uints.push(v);
        }

        let size = buf.read_u32()?;
        let len = array_len(size, "double")?;
        self.doubles = Vec::with_capacity(capacity(buf, len));
        if len > 0 {
            self.doubles.push(0.0);
        }
        for _ in 1..len {
            let v = buf.read_double()?;
            self.doubles.push(v);
        }

        if has_decimal {
            let size = buf.read_u32()?;
            let len = array_len(size, "decimal")?;
            let mut decimals = Vec::with_capacity(capacity(buf, len));
            if len > 0 {
                decimals.push([0; 16]);
            }
            for _ in 1..len {
                let mut rep = [0; 16];
                rep.copy_from_slice(buf.read_bytes(16)?);
                decimals.push(rep);
            }
            self.decimals = Some(decimals);
        }

        let size = buf.read_u32()?;
        let len = array_len(size, "string")?;
        self.strings = Vec::with_capacity(capacity(buf, len));
        // QUIRK: `strings[0] = ""` throws on an empty pool (size 0).
        if len == 0 {
            return Err(DecodeError::new(
                "string pool of size 0 (strings[0] out of bounds)",
            ));
        }
        self.strings.push(atoms.intern(""));
        for _ in 1..len {
            let length = buf.read_u32()?;
            let length = usize::try_from(length)
                .map_err(|_| DecodeError::new(format!("negative string length {length}")))?;
            let s = buf.read_string(length)?;
            self.strings.push(atoms.intern(&s));
            buf.skip(length as i64)?; //  readString() doesn't reset pos pointer.
        }

        let size = buf.read_u32()?;
        let len = array_len(size, "namespace")?;
        self.namespaces = Vec::with_capacity(capacity(buf, len));
        if len > 0 {
            self.namespaces.push(None);
        }
        for _ in 1..len {
            let ns_kind = buf.read_u8()?; // kind byte
            let name_offset = buf.read_u32()?;
            self.namespaces.push(Some(Namespace {
                name_offset,
                ns_kind: ns_kind as u8,
            }));
        }

        let size = buf.read_u32()?;
        let len = array_len(size, "namespace set")?;
        self.namespace_sets = Vec::with_capacity(capacity(buf, len));
        if len > 0 {
            self.namespace_sets.push(None);
        }
        for _ in 1..len {
            let count = buf.read_u32()?; // count
            let ns_ids = read_u32s(buf, count, "namespace set entry")?;
            self.namespace_sets.push(Some(ns_ids));
        }

        let size = buf.read_u32()?;
        let len = array_len(size, "multiname")?;
        self.name_data = Vec::with_capacity(capacity(buf, len));
        if len > 0 {
            self.name_data.push(None);
        }
        for _ in 1..len {
            let kind = buf.read_u8()? as u8;
            let nd = match kind {
                CONSTANT_QNAME | CONSTANT_QNAMEA => {
                    let ns = buf.read_u32()?;
                    let name = buf.read_u32()?;
                    NameData::QName { kind, ns, name }
                }
                CONSTANT_RTQNAME | CONSTANT_RTQNAMEA => NameData::RtqName {
                    kind,
                    name: buf.read_u32()?,
                },
                CONSTANT_MULTINAME | CONSTANT_MULTINAMEA => {
                    let name = buf.read_u32()?;
                    let ns_set = buf.read_u32()?;
                    NameData::Multiname { kind, name, ns_set }
                }
                CONSTANT_MULTINAMEL | CONSTANT_MULTINAMELA => NameData::MultinameL {
                    kind,
                    ns_set: buf.read_u32()?,
                },
                CONSTANT_TYPENAME => {
                    let name_index = buf.read_u32()?; // name index
                    let count = buf.read_u32()?; // param count;
                    // `new int[count+2]`: wraps like Java for count near i32::MAX.
                    array_len(count.wrapping_add(2), "type name parameter")?;
                    let params = read_u32s(buf, count, "type name parameter")?;
                    NameData::TypeName {
                        base: name_index,
                        params,
                    }
                }
                CONSTANT_RTQNAMEL | CONSTANT_RTQNAMELA => NameData::RtqNameL { kind },
                _ => {
                    return Err(DecodeError::new(format!("bad multiname type: {kind}")));
                }
            };
            self.name_data.push(Some(nd));
        }
        Ok(())
    }

    // java: AbcData.java:1238 scanMethods(BytecodeBuffer)
    fn scan_methods(&mut self, buf: &mut Reader<'_>) -> R<()> {
        let method_entries = buf.read_u32()?;
        let len = array_len(method_entries, "method")?;
        self.methods = Vec::with_capacity(capacity(buf, len));

        for _ in 0..len {
            let param_count = buf.read_u32()?;
            let return_type = buf.read_u32()?;
            let param_types = read_u32s(buf, param_count, "parameter")?;
            let name_index = buf.read_u32()?;
            let flags = buf.read_u8()?;

            let optional_param_count = if (flags & METHOD_HASOPTIONAL) != 0 {
                buf.read_u32()?
            } else {
                0
            };
            let opt_len = array_len(optional_param_count, "optional parameter")?;
            let mut optional_param_types = Vec::with_capacity(capacity(buf, opt_len));
            let mut optional_param_kinds = Vec::with_capacity(capacity(buf, opt_len));
            for _ in 0..opt_len {
                optional_param_types.push(buf.read_u32()?);
                optional_param_kinds.push(buf.read_u8()?);
            }

            let param_name_count = if (flags & METHOD_HASPARAMNAMES) != 0 {
                param_count
            } else {
                0
            };
            let param_names = read_u32s(buf, param_name_count, "parameter name")?;

            self.methods.push(Method {
                return_type,
                param_types,
                name_index,
                flags,
                optional_param_types: optional_param_types.into_boxed_slice(),
                optional_param_kinds: optional_param_kinds.into_boxed_slice(),
                param_names,
            });
        }
        Ok(())
    }

    // java: AbcData.java:1274 scanMetadata(BytecodeBuffer)
    fn scan_metadata(&mut self, buf: &mut Reader<'_>) -> R<()> {
        let metadata_entries = buf.read_u32()?;
        let len = array_len(metadata_entries, "metadata")?;
        self.raw_metadata = Vec::with_capacity(capacity(buf, len));

        for _ in 0..len {
            let name_index = buf.read_u32()?;
            let value_count = buf.read_u32()?; //returnType

            let keys = read_u32s(buf, value_count, "metadata key")?;
            let values = read_u32s(buf, value_count, "metadata value")?;

            self.raw_metadata.push(Metadata {
                name_index,
                keys,
                values,
            });
        }
        self.semantic_metadata = vec![None; self.raw_metadata.len()];
        Ok(())
    }

    // java: AbcData.java:1302 scanClasses(BytecodeBuffer)
    fn scan_classes(&mut self, buf: &mut Reader<'_>) -> R<()> {
        let class_entries = buf.read_u32()?;
        let len = array_len(class_entries, "class")?;

        // InstanceInfos
        self.instance_infos = Vec::with_capacity(capacity(buf, len));
        for _ in 0..len {
            let name_index = buf.read_u32()?;
            let super_index = buf.read_u32()?; //super_index
            let flags = buf.read_u8()?;
            let mut protected_ns = 0;
            if (flags & CLASS_FLAG_PROTECTED) != 0 {
                protected_ns = buf.read_u32()?;
            }

            let interface_count = buf.read_u32()?;
            let interfaces = read_u32s(buf, interface_count, "interface")?;
            let init_index = buf.read_u32()?;
            let itraits = Self::scan_traits(buf)?;

            self.instance_infos.push(InstanceInfo {
                name_index,
                super_index,
                flags,
                protected_ns,
                interfaces,
                init_index,
                itraits,
            });
        }

        // ClassInfos
        self.class_infos = Vec::with_capacity(capacity(buf, len));
        for _ in 0..len {
            let clinit_index = buf.read_u32()?;
            let ctraits = Self::scan_traits(buf)?;

            self.class_infos.push(ClassInfo {
                clinit_index,
                ctraits,
            });
        }
        Ok(())
    }

    // java: AbcData.java:1342 scanScripts(BytecodeBuffer)
    fn scan_scripts(&mut self, buf: &mut Reader<'_>) -> R<()> {
        let script_count = buf.read_u32()?;
        let len = array_len(script_count, "script")?;
        self.script_infos = Vec::with_capacity(capacity(buf, len));
        for _ in 0..len {
            let init_index = buf.read_u32()?;
            let traits = Self::scan_traits(buf)?;
            self.script_infos.push(ScriptInfo { init_index, traits });
        }
        Ok(())
    }

    /// Read traits from the bytecode into AbcData cache form.
    // java: AbcData.java:1356 scanTraits(BytecodeBuffer)
    fn scan_traits(buf: &mut Reader<'_>) -> R<Vec<Trait>> {
        let count = buf.read_u32()?;
        let len = array_len(count, "trait")?;

        let mut result = Vec::with_capacity(capacity(buf, len));

        for _ in 0..len {
            let name_index = buf.read_u32()?;
            let kind = buf.read_u8()?;
            let tag = kind & 0x0f;

            let data = match tag {
                TRAIT_VAR | TRAIT_CONST => {
                    let slot_id = buf.read_u32()?;
                    let type_name = buf.read_u32()?;
                    let value_index = buf.read_u32()?;
                    let mut value_kind = 0;
                    if value_index > 0 {
                        value_kind = buf.read_u8()?;
                    }
                    TraitData::Slot {
                        slot_id,
                        type_name,
                        value_index,
                        value_kind,
                    }
                }
                TRAIT_METHOD | TRAIT_GETTER | TRAIT_SETTER => {
                    let disp_id = buf.read_u32()?;
                    let method = buf.read_u32()?;
                    TraitData::Method { disp_id, method }
                }
                TRAIT_CLASS | TRAIT_FUNCTION => {
                    let slot_id = buf.read_u32()?;
                    let class_id = buf.read_u32()?;
                    TraitData::Class { slot_id, class_id }
                }
                // Java leaves the trait `null` and then dereferences it
                // (`new_trait.hasMetadata()`): a NullPointerException.
                _ => {
                    return Err(DecodeError::new(format!("Invalid trait kind: {kind}")));
                }
            };

            let mut new_trait = Trait {
                name_index,
                kind,
                data,
                metadata: None,
            };

            if new_trait.has_metadata() {
                let metadata_count = buf.read_u32()?;
                new_trait.metadata = Some(read_u32s(buf, metadata_count, "trait metadata")?);
            }
            result.push(new_trait);
        }

        Ok(result)
    }

    // ---- accessors ----

    // java: AbcData.java:655 getString(int)
    pub fn get_string(&self, i: i32) -> R<Atom> {
        at(&self.strings, i, "string").copied()
    }

    // java: AbcData.java:665 getInt(int)
    pub fn get_int(&self, i: i32) -> R<i32> {
        at(&self.ints, i, "int").copied()
    }

    // java: AbcData.java:675 getUint(int)
    pub fn get_uint(&self, i: i32) -> R<i64> {
        at(&self.uints, i, "uint").copied()
    }

    // java: AbcData.java:685 getDouble(int)
    pub fn get_double(&self, i: i32) -> R<f64> {
        at(&self.doubles, i, "double").copied()
    }

    /// The raw `Decimal128` bytes (an ABC without a decimal pool is Java's
    /// `NullPointerException`).
    // java: AbcData.java:695 getDecimal(int)
    pub fn get_decimal(&self, i: i32) -> R<[u8; 16]> {
        let decimals = self
            .decimals
            .as_deref()
            .ok_or_else(|| DecodeError::new("no decimal pool (decimals is null)"))?;
        at(decimals, i, "decimal").copied()
    }

    // java: AbcData.java:599 getNamespace(int)
    pub fn get_namespace(&self, i: i32) -> R<Namespace> {
        at_some(&self.namespaces, i, "namespace").copied()
    }

    /// `getNamespace(i).getName()`.
    // java: AbcData.java:578 Namespace.getName()
    pub fn namespace_name(&self, ns: Namespace) -> R<Atom> {
        self.get_string(ns.name_offset)
    }

    /// `getNamespaceSet(id).getNamespaceIds()`.
    // java: AbcData.java:644 getNamespaceSet(int) + :616 NamespaceSet.getNamespaceIds()
    pub fn get_namespace_set(&self, id: i32) -> R<&[i32]> {
        at_some(&self.namespace_sets, id, "namespace set").map(|s| &**s)
    }

    // java: AbcData.java:790 getMethod(int)
    pub fn get_method(&self, index: i32) -> R<&Method> {
        at(&self.methods, index, "method")
    }

    /// `m.getParamNames()`: the parameter names as strings.
    // java: AbcData.java:744 Method.getParamNames()
    pub fn get_param_names(&self, m: &Method) -> R<Vec<Atom>> {
        m.param_names.iter().map(|&i| self.get_string(i)).collect()
    }

    // java: AbcData.java:956 getInstanceInfo(int)
    pub fn get_instance_info(&self, i: i32) -> R<&InstanceInfo> {
        at(&self.instance_infos, i, "instance info")
    }

    // java: AbcData.java:997 getClassInfoSize()
    pub fn get_class_info_size(&self) -> i32 {
        self.class_infos.len() as i32
    }

    // java: AbcData.java:1002 getClassInfo(int)
    pub fn get_class_info(&self, idx: i32) -> R<&ClassInfo> {
        at(&self.class_infos, idx, "class info")
    }

    // java: AbcData.java:1045 getScriptInfoSize()
    pub fn get_script_info_size(&self) -> i32 {
        self.script_infos.len() as i32
    }

    // java: AbcData.java:1050 getScriptInfo(int)
    pub fn get_script_info(&self, idx: i32) -> R<&ScriptInfo> {
        at(&self.script_infos, idx, "script info")
    }

    /// The multiname view of pool entry `idx`. Java caches the object per
    /// index; it is immutable, so building it again is the same.
    // java: AbcData.java:513 getName(int)
    pub fn get_name(&self, idx: i32, atoms: &Interner) -> R<BinaryMn> {
        let nd = at_some(&self.name_data, idx, "multiname")?;
        match *nd {
            NameData::QName { kind, ns, name } => Ok(BinaryMn {
                kind,
                name_id: name,
                ns_id: ns,
                ns_is_set: false,
                base_mn: 0,
                params: Box::default(),
                versions: self.get_versions(nd, atoms)?,
            }),
            NameData::TypeName { base, ref params } => Ok(BinaryMn {
                kind: CONSTANT_TYPENAME,
                name_id: 0,
                ns_id: 0,
                ns_is_set: false,
                base_mn: base,
                params: params.clone(),
                versions: None,
            }),
            NameData::Multiname { kind, name, ns_set } => Ok(BinaryMn {
                kind,
                name_id: name,
                ns_id: ns_set,
                ns_is_set: true,
                base_mn: 0,
                params: Box::default(),
                versions: self.get_versions(nd, atoms)?,
            }),
            NameData::RtqName { kind, .. }
            | NameData::MultinameL { kind, .. }
            | NameData::RtqNameL { kind } => Err(DecodeError::new(format!(
                "Unexpected multiname type: {kind}"
            ))),
        }
    }

    /// The API version on the name's namespace (the first namespace of a
    /// multiname's set). Only its failures matter: the result is never read.
    // java: AbcData.java:405 NameData.getVersions()
    fn get_versions(&self, nd: &NameData, atoms: &Interner) -> R<Option<i32>> {
        let ns = match *nd {
            NameData::QName { ns, .. } => at(&self.namespaces, ns, "namespace")?.as_ref(),
            NameData::Multiname { ns_set, .. } => {
                let nss = at_some(&self.namespace_sets, ns_set, "namespace set")?;
                match nss.first() {
                    Some(&first) => at(&self.namespaces, first, "namespace")?.as_ref(),
                    None => None,
                }
            }
            _ => None,
        };
        match ns {
            Some(ns) => {
                let uri = self.get_string(ns.name_offset)?;
                Ok(crate::api_versions::name_data_get_version(atoms.wtf8(uri)))
            }
            None => Ok(None),
        }
    }

    /// The `MetaData` of entry `idx`, made on first use. Java also sets it
    /// on the node it was asked for (`metaNode.setId`/`setValues`); the
    /// caller stores the returned id on the node, which is the same object.
    // java: AbcData.java:853 getMetadata(int,MetaDataNode)
    pub fn get_metadata(&mut self, idx: i32, sema: &mut Sema) -> R<MetaId> {
        if let Some(md) = *at(&self.semantic_metadata, idx, "metadata")? {
            return Ok(md);
        }
        let m = at(&self.raw_metadata, idx, "metadata")?;
        let id = self.get_string(m.name_index)?;

        let mut vals = Vec::with_capacity(m.keys.len());
        for (i, &key) in m.keys.iter().enumerate() {
            let value = self.get_string(*at(&m.values, i as i32, "metadata value")?)?;
            vals.push(if key == 0 {
                MetaValue::Keyless(value)
            } else {
                MetaValue::KeyValue {
                    key: self.get_string(key)?,
                    obj: value,
                }
            });
        }

        let md = sema.metadata.push(MetaData {
            id: Some(id),
            values: Some(vals),
        });
        self.semantic_metadata[idx as usize] = Some(md);
        Ok(md)
    }
}
