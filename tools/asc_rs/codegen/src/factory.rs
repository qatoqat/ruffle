// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ByteCodeFactory.java
//!
//! Owner: WP I1 (signatures: WP0d). The ABC encoders. Java's instance has no
//! state that matters: the per-value caches (`utfConstants`, `nsConstants`,
//! …) are deleted (DESIGN.md §2.10, PORTING.md §1 #38–46), `show_bytecode`
//! / `cpool_out` are listing only, so every encoder is a free function that
//! appends to `out` (Java's `ByteList bytes` parameter; the Java return
//! value is that same list). `allocBytes` and `IL_FormatDoubleAsString` are
//! not ported.
//!
//! The `Constant*` encoders produce the pool entry bytes from the typed pool
//! keys of [`crate::block`]; Java's allocating overloads without `bytes` are
//! merged into them (NAMING.md §6, R3).

#![allow(clippy::too_many_arguments)]

use asc_abc::consts::{
    CONSTANT_MULTINAME, CONSTANT_MULTINAMEA, CONSTANT_MULTINAMEL, CONSTANT_MULTINAMELA,
    CONSTANT_QNAME, CONSTANT_QNAMEA, CONSTANT_RTQNAME, CONSTANT_RTQNAMEA, CONSTANT_RTQNAMEL,
    CONSTANT_RTQNAMELA, CONSTANT_TYPENAME, METHOD_HASOPTIONAL, METHOD_HASPARAMNAMES,
    MINOR_WITH_DECIMAL, TRAIT_CLASS, TRAIT_CONST, TRAIT_FLAG_METADATA, TRAIT_FUNCTION,
    TRAIT_GETTER, TRAIT_METHOD, TRAIT_SETTER, TRAIT_VAR,
};
use asc_abc::jvm::{self, Wtf8};

use crate::block::{MnKey, NsKey};

/// `ConstantValue(value)`: the one-byte encoding of a `CONSTANT_False`/
/// `CONSTANT_True`/`CONSTANT_Null`/other value kind.
// java: ByteCodeFactory.java:98 ConstantValue(byte)
pub fn constant_value(value: u8) -> Vec<u8> {
    vec![value]
}

impl NsKey {
    /// Kind byte + `Int(uri_index)`.
    // java: ByteCodeFactory.java:131 ConstantNamespace(int) + :152 ConstantPrivateNamespace, :173 ConstantPackageNamespace, :195 ConstantInternalNamespace, :217 ConstantProtectedNamespace, :239 ConstantStaticProtectedNamespace
    pub fn encode(&self, out: &mut Vec<u8>) {
        byte(out, i32::from(self.kind));
        int(out, i64::from(self.name));
    }
}

impl MnKey {
    // java: ByteCodeFactory.java:508 ConstantQualifiedName(ByteList, int, int, boolean) + :323 ConstantMultiname, :348 ConstantMultinameLate, :531 ConstantRuntimeQualifiedName, :549 ConstantRuntimeQualifiedLate, :294 ConstantTypeName (and the allocating overloads)
    pub fn encode(&self, out: &mut Vec<u8>) {
        match self {
            MnKey::QName { name, ns, attr } => {
                byte(
                    out,
                    i32::from(if *attr {
                        CONSTANT_QNAMEA
                    } else {
                        CONSTANT_QNAME
                    }),
                );
                int(out, i64::from(*ns));
                int(out, i64::from(*name));
            }
            MnKey::Multiname { name, nss, attr } => {
                byte(
                    out,
                    i32::from(if *attr {
                        CONSTANT_MULTINAMEA
                    } else {
                        CONSTANT_MULTINAME
                    }),
                );
                int(out, i64::from(*name));
                int(out, i64::from(*nss));
            }
            MnKey::RtqName { name, attr } => {
                byte(
                    out,
                    i32::from(if *attr {
                        CONSTANT_RTQNAMEA
                    } else {
                        CONSTANT_RTQNAME
                    }),
                );
                int(out, i64::from(*name));
            }
            MnKey::RtqNameL { attr } => {
                byte(
                    out,
                    i32::from(if *attr {
                        CONSTANT_RTQNAMELA
                    } else {
                        CONSTANT_RTQNAMEL
                    }),
                );
            }
            MnKey::MultinameL { nss, attr } => {
                byte(
                    out,
                    i32::from(if *attr {
                        CONSTANT_MULTINAMELA
                    } else {
                        CONSTANT_MULTINAMEL
                    }),
                );
                int(out, i64::from(*nss));
            }
            MnKey::TypeName { base, params } => {
                byte(out, i32::from(CONSTANT_TYPENAME));
                int(out, i64::from(*base));
                int(out, params.len() as i64);
                for &p in params.iter() {
                    int(out, i64::from(p));
                }
            }
        }
    }
}

/// `Int(size)` then each namespace index, in set order.
// java: ByteCodeFactory.java:268 ConstantNamespaceSet(ByteList, Set) + :261
pub fn constant_namespace_set(out: &mut Vec<u8>, namespaces: &[u32]) {
    int(out, namespaces.len() as i64);
    for &ns_id in namespaces {
        int(out, i64::from(ns_id));
    }
}

/// The utf8 pool key of a string: `str.getBytes("UTF8")` (lone surrogates
/// become `?`, `jvm::utf8_java`).
// java: ByteCodeFactory.java:374 ConstantUtf8Info(String) (the byte conversion)
pub fn utf8_key(s: &Wtf8) -> Box<[u8]> {
    asc_abc::jvm::utf8_java(s).into_boxed_slice()
}

/// `Int(length)` + the UTF-8 bytes.
// java: ByteCodeFactory.java:374 ConstantUtf8Info(String)
pub fn constant_utf8_info(out: &mut Vec<u8>, utf8: &[u8]) {
    int(out, utf8.len() as i64);
    out.extend_from_slice(utf8);
}

// java: ByteCodeFactory.java:410 ConstantIntegerInfo(int)
pub fn constant_integer_info(out: &mut Vec<u8>, value: i32) {
    int(out, i64::from(value));
}

// java: ByteCodeFactory.java:436 ConstantUintInfo(long)
pub fn constant_uint_info(out: &mut Vec<u8>, value: i64) {
    int(out, value);
}

/// The pool key of a double: its bits after `Double(…)`'s NaN
/// canonicalisation.
// java: ByteCodeFactory.java:1358 Double(ByteList, double) (the bit pattern)
pub fn double_key(value: f64) -> u64 {
    jvm::double_to_long_bits(value) as u64
}

// java: ByteCodeFactory.java:467 ConstantDoubleInfo(ByteList, double) + :480
pub fn constant_double_info(out: &mut Vec<u8>, value: f64) {
    double(out, value);
}

// Not ported: ConstantDecimalInfo (:489, :499): decimal is unsupported.

// java: ByteCodeFactory.java:569 ConstantPool(ByteList, ObjectList)
pub fn constant_pool(out: &mut Vec<u8>, constants: &[Vec<u8>]) {
    for list in constants {
        out.extend_from_slice(list);
    }
}
// java: ByteCodeFactory.java:585 Namespaces(ByteList, IntList)
pub fn namespaces(out: &mut Vec<u8>, namespaces: &[i32]) {
    for &ns in namespaces {
        int(out, i64::from(ns));
    }
}
// java: ByteCodeFactory.java:599 Interfaces(ByteList, IntList)
pub fn interfaces(out: &mut Vec<u8>, interfaces: &[i32]) {
    for &i in interfaces {
        int(out, i64::from(i));
    }
}
// java: ByteCodeFactory.java:615 TraitInfo(ByteList, int, int, int, int, int, byte, IntList)
pub fn trait_info(
    out: &mut Vec<u8>,
    name_index: i32,
    tag: i32,
    id: i32,
    info: i32,
    other: i32,
    other2: u8,
    metadata: &[i32],
) {
    let mut tag_flags = tag;
    // Java passes `null` for "no metadata"; `addMetadata` returns a non-null
    // list only when it has entries, so `null` is the empty slice here.
    if !metadata.is_empty() {
        tag_flags |= TRAIT_FLAG_METADATA << 4;
    }
    if tag == TRAIT_METHOD || tag == TRAIT_GETTER || tag == TRAIT_SETTER {
        // `other` (final/override) goes in the high bits of the tag.
        tag_flags |= other << 4;
    }
    int(out, i64::from(name_index));
    byte(out, tag_flags);
    match tag {
        TRAIT_VAR | TRAIT_CONST => {
            int(out, i64::from(id));
            int(out, i64::from(info));
            int(out, i64::from(other));
            if other != 0 {
                byte(out, i32::from(other2));
            }
        }
        TRAIT_CLASS | TRAIT_FUNCTION | TRAIT_METHOD | TRAIT_GETTER | TRAIT_SETTER => {
            int(out, i64::from(id));
            int(out, i64::from(info));
        }
        // ISSUE (Java): handle internal error
        _ => {}
    }
    if !metadata.is_empty() {
        int(out, metadata.len() as i64);
        for &m in metadata {
            int(out, i64::from(m));
        }
    }
}
// java: ByteCodeFactory.java:704 Traits(ByteList, ObjectList)
pub fn traits(out: &mut Vec<u8>, traits: &[Vec<u8>]) {
    for list in traits {
        out.extend_from_slice(list);
    }
}
// java: ByteCodeFactory.java:729 VarInfo(ByteList, int, int, int, int)
pub fn var_info(
    out: &mut Vec<u8>,
    type_index: i32,
    value_index: i32,
    slot_index: i32,
    var_info: i32,
) {
    let _ = var_info; // listing only
    int(out, i64::from(slot_index));
    int(out, i64::from(type_index));
    int(out, i64::from(value_index));
}
// java: ByteCodeFactory.java:749 Vars(ByteList, ObjectList)
pub fn vars(out: &mut Vec<u8>, vars: &[Vec<u8>]) {
    for list in vars {
        out.extend_from_slice(list);
    }
}
// java: ByteCodeFactory.java:764 Methods(ByteList, ObjectList)
pub fn methods(out: &mut Vec<u8>, methods: &[Vec<u8>]) {
    for list in methods {
        out.extend_from_slice(list);
    }
}
// java: ByteCodeFactory.java:775 Metadata(ByteList, ObjectList)
pub fn metadata(out: &mut Vec<u8>, metadata: &[Vec<u8>]) {
    for list in metadata {
        out.extend_from_slice(list);
    }
}
// java: ByteCodeFactory.java:786 Bodies(ByteList, ObjectList)
pub fn bodies(out: &mut Vec<u8>, bodies: &[Vec<u8>]) {
    for list in bodies {
        out.extend_from_slice(list);
    }
}
// java: ByteCodeFactory.java:817 InstanceInfo(ByteList, int, int, int, int, int, IntList, int, ObjectList, int)
pub fn instance_info(
    out: &mut Vec<u8>,
    name_index: i32,
    base_index: i32,
    flags: i32,
    protected_index: i32,
    interfaces_count: i32,
    interfaces: &[i32],
    iinit_index: i32,
    itraits: &[Vec<u8>],
    class_info: i32,
) {
    let _ = class_info; // listing only
    int(out, i64::from(name_index));
    int(out, i64::from(base_index));
    byte(out, flags);
    if protected_index != 0 {
        int(out, i64::from(protected_index));
    }
    int(out, i64::from(interfaces_count));
    self::interfaces(out, interfaces);
    int(out, i64::from(iinit_index));
    int(out, itraits.len() as i64);
    self::traits(out, itraits);
}
// java: ByteCodeFactory.java:869 ClassInfo(ByteList, int, ObjectList, int)
pub fn class_info(out: &mut Vec<u8>, cinit_index: i32, ctraits: &[Vec<u8>], class_info: i32) {
    let _ = class_info; // listing only
    int(out, i64::from(cinit_index));
    int(out, ctraits.len() as i64);
    self::traits(out, ctraits);
}
// java: ByteCodeFactory.java:886 ScriptInfo(ByteList, int, ObjectList, int)
pub fn script_info(out: &mut Vec<u8>, init_index: i32, traits: &[Vec<u8>], pkg_info: i32) {
    let _ = pkg_info; // listing only
    int(out, i64::from(init_index));
    int(out, traits.len() as i64);
    self::traits(out, traits);
}
// java: ByteCodeFactory.java:902 Classes(ByteList, ObjectList)
pub fn classes(out: &mut Vec<u8>, classes: &[Vec<u8>]) {
    for list in classes {
        out.extend_from_slice(list);
    }
}
// java: ByteCodeFactory.java:912 Instances(ByteList, ObjectList)
pub fn instances(out: &mut Vec<u8>, instances: &[Vec<u8>]) {
    for list in instances {
        out.extend_from_slice(list);
    }
}
// java: ByteCodeFactory.java:926 Packages(ByteList, ObjectList)
pub fn packages(out: &mut Vec<u8>, scripts: &[Vec<u8>]) {
    for list in scripts {
        out.extend_from_slice(list);
    }
}
// java: ByteCodeFactory.java:941 Attributes(ByteList, ObjectList)
pub fn attributes(out: &mut Vec<u8>, attributes: &[Vec<u8>]) {
    for list in attributes {
        out.extend_from_slice(list);
    }
}
// java: ByteCodeFactory.java:957 MethodInfo(ByteList, int, int, IntList, IntList, ByteList, IntList, int, int, int)
pub fn method_info(
    out: &mut Vec<u8>,
    param_count: i32,
    return_type: i32,
    param_types: &[i32],
    param_values: &[i32],
    param_kinds: &[u8],
    param_names: &[i32],
    debug_name_index: i32,
    flags: i32,
    method_info_index: i32,
) {
    let _ = method_info_index; // listing only
    int(out, i64::from(param_count));
    int(out, i64::from(return_type));
    for &t in param_types.iter().take(param_count.max(0) as usize) {
        int(out, i64::from(t));
    }
    int(out, i64::from(debug_name_index));
    byte(out, flags); // 0x01 = need_arguments | 0x02 = need_activation
    if flags & METHOD_HASOPTIONAL != 0 {
        int(out, param_values.len() as i64);
        for (&v, &k) in param_values.iter().zip(param_kinds) {
            int(out, i64::from(v));
            out.push(k);
        }
    }
    if flags & METHOD_HASPARAMNAMES != 0 {
        for &n in param_names.iter().take(param_count.max(0) as usize) {
            int(out, i64::from(n));
        }
    }
}
// java: ByteCodeFactory.java:1066 MethodBody(ByteList, int, int, int, int, int, ByteList, int, ByteList, ObjectList, int)
pub fn method_body(
    out: &mut Vec<u8>,
    max_stack: i32,
    max_locals: i32,
    scope_depth: i32,
    max_scope: i32,
    code_length: i32,
    code: &[u8],
    exception_table_length: i32,
    exception_table: &[u8],
    traits: &[Vec<u8>],
    method_info_index: i32,
) {
    int(out, i64::from(method_info_index));
    int(out, i64::from(max_stack));
    int(out, i64::from(max_locals));
    int(out, i64::from(scope_depth));
    int(out, i64::from(max_scope));
    int(out, i64::from(code_length));
    if code_length != 0 {
        out.extend_from_slice(code);
    }
    int(out, i64::from(exception_table_length));
    if exception_table_length != 0 {
        out.extend_from_slice(exception_table);
    }
    int(out, traits.len() as i64);
    self::traits(out, traits);
}
// java: ByteCodeFactory.java:1115 MetadataInfo(ByteList, int, int, IntList, IntList, int)
pub fn metadata_info(
    out: &mut Vec<u8>,
    name_index: i32,
    values_count: i32,
    keys: &[i32],
    values: &[i32],
    metadata_info_index: i32,
) {
    let _ = metadata_info_index; // listing only
    int(out, i64::from(name_index));
    int(out, i64::from(values_count));
    for &k in keys.iter().take(values_count.max(0) as usize) {
        int(out, i64::from(k));
    }
    for &v in values.iter().take(values_count.max(0) as usize) {
        int(out, i64::from(v));
    }
}
// java: ByteCodeFactory.java:1161 ActionBlock(ByteList, int, int, int, ObjectList, int, ObjectList, int, ObjectList, int, ObjectList, int, ObjectList, int, ObjectList, int, ObjectList, int, ObjectList, int, ObjectList, int, ObjectList, int, ObjectList, ObjectList, int, ObjectList, int, ObjectList)
pub fn action_block(
    out: &mut Vec<u8>,
    minor_version: i32,
    major_version: i32,
    constant_int_pool_count: i32,
    constant_int_pool: &[Vec<u8>],
    constant_uint_pool_count: i32,
    constant_uint_pool: &[Vec<u8>],
    constant_double_pool_count: i32,
    constant_double_pool: &[Vec<u8>],
    constant_decimal_pool_count: i32,
    constant_decimal_pool: &[Vec<u8>],
    constant_utf8_pool_count: i32,
    constant_utf8_pool: &[Vec<u8>],
    constant_mn_pool_count: i32,
    constant_mn_pool: &[Vec<u8>],
    constant_nss_pool_count: i32,
    constant_nss_pool: &[Vec<u8>],
    constant_ns_pool_count: i32,
    constant_ns_pool: &[Vec<u8>],
    methods_count: i32,
    methods: &[Vec<u8>],
    metadata_count: i32,
    metadata: &[Vec<u8>],
    classes_count: i32,
    instances: &[Vec<u8>],
    classes: &[Vec<u8>],
    scripts_count: i32,
    scripts: &[Vec<u8>],
    bodies_count: i32,
    bodies: &[Vec<u8>],
) {
    real_short(out, minor_version);
    real_short(out, major_version);
    int(out, i64::from(constant_int_pool_count));
    if constant_int_pool_count != 0 {
        constant_pool(out, constant_int_pool);
    }
    int(out, i64::from(constant_uint_pool_count));
    if constant_uint_pool_count != 0 {
        constant_pool(out, constant_uint_pool);
    }
    int(out, i64::from(constant_double_pool_count));
    if constant_double_pool_count != 0 {
        constant_pool(out, constant_double_pool);
    }
    if minor_version < MINOR_WITH_DECIMAL {
        debug_assert_eq!(constant_decimal_pool_count, 0);
    } else {
        int(out, i64::from(constant_decimal_pool_count));
        if constant_decimal_pool_count != 0 {
            constant_pool(out, constant_decimal_pool);
        }
    }
    int(out, i64::from(constant_utf8_pool_count));
    if constant_utf8_pool_count != 0 {
        constant_pool(out, constant_utf8_pool);
    }
    int(out, i64::from(constant_ns_pool_count));
    if constant_ns_pool_count != 0 {
        constant_pool(out, constant_ns_pool);
    }
    int(out, i64::from(constant_nss_pool_count));
    if constant_nss_pool_count != 0 {
        constant_pool(out, constant_nss_pool);
    }
    int(out, i64::from(constant_mn_pool_count));
    if constant_mn_pool_count != 0 {
        constant_pool(out, constant_mn_pool);
    }
    int(out, i64::from(methods_count));
    if methods_count != 0 {
        self::methods(out, methods);
    }
    int(out, i64::from(metadata_count));
    if metadata_count != 0 {
        self::metadata(out, metadata);
    }
    int(out, i64::from(classes_count));
    if classes_count != 0 {
        self::instances(out, instances);
        self::classes(out, classes);
    }
    int(out, i64::from(scripts_count));
    if scripts_count != 0 {
        packages(out, scripts);
    }
    int(out, i64::from(bodies_count));
    if bodies_count != 0 {
        self::bodies(out, bodies);
    }
}
// java: ByteCodeFactory.java:1286 Byte(ByteList, int)
pub fn byte(out: &mut Vec<u8>, v: i32) {
    out.push(v as u8);
}
// java: ByteCodeFactory.java:1293 RealShort(ByteList, int)
pub fn real_short(out: &mut Vec<u8>, v: i32) {
    out.push(v as u8);
    out.push((v >> 8) as u8);
}
// java: ByteCodeFactory.java:1300 Int24(ByteList, int)
pub fn int24(out: &mut Vec<u8>, v: i32) {
    out.push(v as u8);
    out.push((v >> 8) as u8);
    out.push((v >> 16) as u8);
}
// java: ByteCodeFactory.java:1322 Int(ByteList, long)
pub fn int(out: &mut Vec<u8>, v: i64) {
    // The U30/U32 varint, exactly as Java writes it: only `0 <= v < 2^28`
    // takes the short forms; everything else (negative ints included) is 5
    // bytes holding the low 32 bits.
    if (0..128).contains(&v) {
        out.push(v as u8);
    } else if (0..16384).contains(&v) {
        out.push(((v & 0x7F) | 0x80) as u8);
        out.push(((v >> 7) & 0x7F) as u8);
    } else if (0..2_097_152).contains(&v) {
        out.push(((v & 0x7F) | 0x80) as u8);
        out.push(((v >> 7) | 0x80) as u8);
        out.push(((v >> 14) & 0x7F) as u8);
    } else if (0..268_435_456).contains(&v) {
        out.push(((v & 0x7F) | 0x80) as u8);
        out.push(((v >> 7) | 0x80) as u8);
        out.push(((v >> 14) | 0x80) as u8);
        out.push(((v >> 21) & 0x7F) as u8);
    } else {
        out.push(((v & 0x7F) | 0x80) as u8);
        out.push(((v >> 7) | 0x80) as u8);
        out.push(((v >> 14) | 0x80) as u8);
        out.push(((v >> 21) | 0x80) as u8);
        out.push(((v >> 28) & 0x0F) as u8);
    }
}
// java: ByteCodeFactory.java:1358 Double(ByteList, double)
pub fn double(out: &mut Vec<u8>, v: f64) {
    let bits = jvm::double_to_long_bits(v);
    out.extend_from_slice(&bits.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enc(f: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
        let mut b = Vec::new();
        f(&mut b);
        b
    }

    #[test]
    fn int_is_javas_varint() {
        assert_eq!(enc(|b| int(b, 0)), [0x00]);
        assert_eq!(enc(|b| int(b, 127)), [0x7F]);
        assert_eq!(enc(|b| int(b, 128)), [0x80, 0x01]);
        assert_eq!(enc(|b| int(b, 16383)), [0xFF, 0x7F]);
        assert_eq!(enc(|b| int(b, 16384)), [0x80, 0x80, 0x01]);
        assert_eq!(enc(|b| int(b, 2_097_152)), [0x80, 0x80, 0x80, 0x01]);
        assert_eq!(enc(|b| int(b, 268_435_456)), [0x80, 0x80, 0x80, 0x80, 0x01]);
        // Negative ints: 5 bytes, the low 32 bits.
        assert_eq!(enc(|b| int(b, -1)), [0xFF, 0xFF, 0xFF, 0xFF, 0x0F]);
        assert_eq!(
            enc(|b| int(b, 0xFFFF_FFFF)),
            enc(|b| constant_integer_info(b, -1))
        );
        assert_eq!(
            enc(|b| int(b, i64::from(i32::MIN))),
            [0x80, 0x80, 0x80, 0x80, 0x08]
        );
    }

    #[test]
    fn small_writers() {
        assert_eq!(enc(|b| byte(b, 0x1FF)), [0xFF]);
        assert_eq!(enc(|b| real_short(b, 0x2E10)), [0x10, 0x2E]);
        assert_eq!(enc(|b| int24(b, -3)), [0xFD, 0xFF, 0xFF]);
        assert_eq!(enc(|b| double(b, 1.0)), 1.0f64.to_le_bytes());
        // NaN is canonical (Double.doubleToLongBits).
        let odd_nan = f64::from_bits(0xFFF8_0000_0000_0001);
        assert_eq!(enc(|b| double(b, odd_nan)), [0, 0, 0, 0, 0, 0, 0xF8, 0x7F]);
        assert_eq!(double_key(odd_nan), double_key(f64::NAN));
        assert_ne!(double_key(0.0), double_key(-0.0));
        assert_eq!(constant_value(CONSTANT_TYPENAME), [CONSTANT_TYPENAME]);
    }

    #[test]
    fn pool_entries() {
        assert_eq!(
            enc(|b| NsKey {
                kind: 0x16,
                name: 200
            }
            .encode(b)),
            [0x16, 0xC8, 0x01]
        );
        assert_eq!(
            enc(|b| MnKey::QName {
                name: 3,
                ns: 2,
                attr: false
            }
            .encode(b)),
            [CONSTANT_QNAME, 2, 3]
        );
        assert_eq!(
            enc(|b| MnKey::QName {
                name: 3,
                ns: 2,
                attr: true
            }
            .encode(b)),
            [CONSTANT_QNAMEA, 2, 3]
        );
        assert_eq!(
            enc(|b| MnKey::Multiname {
                name: 3,
                nss: 4,
                attr: false
            }
            .encode(b)),
            [CONSTANT_MULTINAME, 3, 4]
        );
        assert_eq!(
            enc(|b| MnKey::RtqName {
                name: 5,
                attr: true
            }
            .encode(b)),
            [CONSTANT_RTQNAMEA, 5]
        );
        assert_eq!(
            enc(|b| MnKey::RtqNameL { attr: false }.encode(b)),
            [CONSTANT_RTQNAMEL]
        );
        assert_eq!(
            enc(|b| MnKey::MultinameL { nss: 1, attr: true }.encode(b)),
            [CONSTANT_MULTINAMELA, 1]
        );
        assert_eq!(
            enc(|b| MnKey::TypeName {
                base: 7,
                params: vec![8, 9].into()
            }
            .encode(b)),
            [CONSTANT_TYPENAME, 7, 2, 8, 9]
        );
        assert_eq!(enc(|b| constant_namespace_set(b, &[1, 3])), [2, 1, 3]);
        assert_eq!(enc(|b| constant_utf8_info(b, b"ab")), [2, b'a', b'b']);
        assert_eq!(utf8_key(Wtf8::new("é")), Box::from(&[0xC3u8, 0xA9][..]));
        assert_eq!(
            enc(|b| constant_uint_info(b, 0xFFFF_FFFF)),
            [0xFF, 0xFF, 0xFF, 0xFF, 0x0F]
        );
    }

    #[test]
    fn traits_and_infos() {
        // var with a value: kind byte follows.
        assert_eq!(
            enc(|b| trait_info(b, 1, TRAIT_VAR, 2, 3, 4, 0x0B, &[])),
            [1, 0x00, 2, 3, 4, 0x0B]
        );
        // const without a value: no kind byte.
        assert_eq!(
            enc(|b| trait_info(b, 1, TRAIT_CONST, 2, 3, 0, 0x0B, &[])),
            [1, 0x06, 2, 3, 0]
        );
        // final override getter with metadata.
        assert_eq!(
            enc(|b| trait_info(b, 1, TRAIT_GETTER, 2, 3, 0x03, 0, &[5])),
            [1, 0x72, 2, 3, 1, 5]
        );
        assert_eq!(
            enc(|b| trait_info(b, 1, TRAIT_CLASS, 2, 0, 0, 0, &[])),
            [1, 0x04, 2, 0]
        );
        assert_eq!(enc(|b| var_info(b, 1, 2, 3, 9)), [3, 1, 2]);
        assert_eq!(
            enc(|b| instance_info(b, 1, 2, 0x08, 3, 1, &[4], 5, &[vec![0xAA]], 0)),
            [1, 2, 0x08, 3, 1, 4, 5, 1, 0xAA]
        );
        assert_eq!(
            enc(|b| instance_info(b, 1, 0, 0x01, 0, 0, &[], 5, &[], 0)),
            [1, 0, 0x01, 0, 5, 0]
        );
        assert_eq!(enc(|b| class_info(b, 6, &[], 0)), [6, 0]);
        assert_eq!(enc(|b| script_info(b, 7, &[vec![1, 2]], 0)), [7, 1, 1, 2]);
        assert_eq!(
            enc(|b| method_info(
                b,
                2,
                1,
                &[3, 4],
                &[5],
                &[0x0C],
                &[6, 7],
                8,
                METHOD_HASOPTIONAL | METHOD_HASPARAMNAMES,
                0
            )),
            [2, 1, 3, 4, 8, 0x88, 1, 5, 0x0C, 6, 7]
        );
        assert_eq!(
            enc(|b| method_body(b, 1, 2, 3, 4, 2, &[0xD0, 0x47], 0, &[], &[], 9)),
            [9, 1, 2, 3, 4, 2, 0xD0, 0x47, 0, 0]
        );
        assert_eq!(
            enc(|b| metadata_info(b, 1, 2, &[3, 4], &[5, 6], 0)),
            [1, 2, 3, 4, 5, 6]
        );
    }

    #[test]
    fn empty_action_block() {
        let none: &[Vec<u8>] = &[];
        let out = enc(|b| {
            action_block(
                b, 16, 46, 0, none, 0, none, 0, none, 0, none, 0, none, 0, none, 0, none, 0, none,
                0, none, 0, none, 0, none, none, 0, none, 0, none,
            )
        });
        assert_eq!(out, [16, 0, 46, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    }
}
