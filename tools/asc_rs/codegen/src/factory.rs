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

use asc_abc::jvm::Wtf8;

use crate::block::{MnKey, NsKey};

/// `ConstantValue(value)`: the one-byte encoding of a `CONSTANT_False`/
/// `CONSTANT_True`/`CONSTANT_Null`/other value kind.
// java: ByteCodeFactory.java:98 ConstantValue(byte)
pub fn constant_value(value: u8) -> Vec<u8> {
    let _ = value;
    asc_abc::unported_panic!("ByteCodeFactory.java:98 ConstantValue(byte)")
}

impl NsKey {
    /// Kind byte + `Int(uri_index)`.
    // java: ByteCodeFactory.java:131 ConstantNamespace(int) + :152 ConstantPrivateNamespace, :173 ConstantPackageNamespace, :195 ConstantInternalNamespace, :217 ConstantProtectedNamespace, :239 ConstantStaticProtectedNamespace
    pub fn encode(&self, out: &mut Vec<u8>) {
        let _ = out;
        asc_abc::unported_panic!("ByteCodeFactory.java:131 ConstantNamespace(int)")
    }
}

impl MnKey {
    // java: ByteCodeFactory.java:508 ConstantQualifiedName(ByteList, int, int, boolean) + :323 ConstantMultiname, :348 ConstantMultinameLate, :531 ConstantRuntimeQualifiedName, :549 ConstantRuntimeQualifiedLate, :294 ConstantTypeName (and the allocating overloads)
    pub fn encode(&self, out: &mut Vec<u8>) {
        let _ = out;
        asc_abc::unported_panic!(
            "ByteCodeFactory.java:508 ConstantQualifiedName(ByteList, int, int, boolean)"
        )
    }
}

/// `Int(size)` then each namespace index, in set order.
// java: ByteCodeFactory.java:268 ConstantNamespaceSet(ByteList, Set) + :261
pub fn constant_namespace_set(out: &mut Vec<u8>, namespaces: &[u32]) {
    let _ = (out, namespaces);
    asc_abc::unported_panic!("ByteCodeFactory.java:268 ConstantNamespaceSet(ByteList, Set)")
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
    let _ = (out, utf8);
    asc_abc::unported_panic!("ByteCodeFactory.java:374 ConstantUtf8Info(String)")
}

// java: ByteCodeFactory.java:410 ConstantIntegerInfo(int)
pub fn constant_integer_info(out: &mut Vec<u8>, value: i32) {
    let _ = (out, value);
    asc_abc::unported_panic!("ByteCodeFactory.java:410 ConstantIntegerInfo(int)")
}

// java: ByteCodeFactory.java:436 ConstantUintInfo(long)
pub fn constant_uint_info(out: &mut Vec<u8>, value: i64) {
    let _ = (out, value);
    asc_abc::unported_panic!("ByteCodeFactory.java:436 ConstantUintInfo(long)")
}

/// The pool key of a double: its bits after `Double(…)`'s NaN
/// canonicalisation.
// java: ByteCodeFactory.java:1358 Double(ByteList, double) (the bit pattern)
pub fn double_key(value: f64) -> u64 {
    let _ = value;
    asc_abc::unported_panic!("ByteCodeFactory.java:1358 Double(ByteList, double)")
}

// java: ByteCodeFactory.java:467 ConstantDoubleInfo(ByteList, double) + :480
pub fn constant_double_info(out: &mut Vec<u8>, value: f64) {
    let _ = (out, value);
    asc_abc::unported_panic!("ByteCodeFactory.java:467 ConstantDoubleInfo(ByteList, double)")
}

// Not ported: ConstantDecimalInfo (:489, :499): decimal is unsupported.

// java: ByteCodeFactory.java:569 ConstantPool(ByteList, ObjectList)
pub fn constant_pool(out: &mut Vec<u8>, constants: &[Vec<u8>]) {
    let _ = (out, constants);
    asc_abc::unported_panic!("ByteCodeFactory.java:569 ConstantPool(ByteList, ObjectList)")
}
// java: ByteCodeFactory.java:585 Namespaces(ByteList, IntList)
pub fn namespaces(out: &mut Vec<u8>, namespaces: &[i32]) {
    let _ = (out, namespaces);
    asc_abc::unported_panic!("ByteCodeFactory.java:585 Namespaces(ByteList, IntList)")
}
// java: ByteCodeFactory.java:599 Interfaces(ByteList, IntList)
pub fn interfaces(out: &mut Vec<u8>, interfaces: &[i32]) {
    let _ = (out, interfaces);
    asc_abc::unported_panic!("ByteCodeFactory.java:599 Interfaces(ByteList, IntList)")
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
    let _ = (out, name_index, tag, id, info, other, other2, metadata);
    asc_abc::unported_panic!(
        "ByteCodeFactory.java:615 TraitInfo(ByteList, int, int, int, int, int, byte, IntList)"
    )
}
// java: ByteCodeFactory.java:704 Traits(ByteList, ObjectList)
pub fn traits(out: &mut Vec<u8>, traits: &[Vec<u8>]) {
    let _ = (out, traits);
    asc_abc::unported_panic!("ByteCodeFactory.java:704 Traits(ByteList, ObjectList)")
}
// java: ByteCodeFactory.java:729 VarInfo(ByteList, int, int, int, int)
pub fn var_info(
    out: &mut Vec<u8>,
    type_index: i32,
    value_index: i32,
    slot_index: i32,
    var_info: i32,
) {
    let _ = (out, type_index, value_index, slot_index, var_info);
    asc_abc::unported_panic!("ByteCodeFactory.java:729 VarInfo(ByteList, int, int, int, int)")
}
// java: ByteCodeFactory.java:749 Vars(ByteList, ObjectList)
pub fn vars(out: &mut Vec<u8>, vars: &[Vec<u8>]) {
    let _ = (out, vars);
    asc_abc::unported_panic!("ByteCodeFactory.java:749 Vars(ByteList, ObjectList)")
}
// java: ByteCodeFactory.java:764 Methods(ByteList, ObjectList)
pub fn methods(out: &mut Vec<u8>, methods: &[Vec<u8>]) {
    let _ = (out, methods);
    asc_abc::unported_panic!("ByteCodeFactory.java:764 Methods(ByteList, ObjectList)")
}
// java: ByteCodeFactory.java:775 Metadata(ByteList, ObjectList)
pub fn metadata(out: &mut Vec<u8>, metadata: &[Vec<u8>]) {
    let _ = (out, metadata);
    asc_abc::unported_panic!("ByteCodeFactory.java:775 Metadata(ByteList, ObjectList)")
}
// java: ByteCodeFactory.java:786 Bodies(ByteList, ObjectList)
pub fn bodies(out: &mut Vec<u8>, bodies: &[Vec<u8>]) {
    let _ = (out, bodies);
    asc_abc::unported_panic!("ByteCodeFactory.java:786 Bodies(ByteList, ObjectList)")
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
    let _ = (
        out,
        name_index,
        base_index,
        flags,
        protected_index,
        interfaces_count,
        interfaces,
        iinit_index,
        itraits,
        class_info,
    );
    asc_abc::unported_panic!(
        "ByteCodeFactory.java:817 InstanceInfo(ByteList, int, int, int, int, int, IntList, int, ObjectList, int)"
    )
}
// java: ByteCodeFactory.java:869 ClassInfo(ByteList, int, ObjectList, int)
pub fn class_info(out: &mut Vec<u8>, cinit_index: i32, ctraits: &[Vec<u8>], class_info: i32) {
    let _ = (out, cinit_index, ctraits, class_info);
    asc_abc::unported_panic!("ByteCodeFactory.java:869 ClassInfo(ByteList, int, ObjectList, int)")
}
// java: ByteCodeFactory.java:886 ScriptInfo(ByteList, int, ObjectList, int)
pub fn script_info(out: &mut Vec<u8>, init_index: i32, traits: &[Vec<u8>], pkg_info: i32) {
    let _ = (out, init_index, traits, pkg_info);
    asc_abc::unported_panic!("ByteCodeFactory.java:886 ScriptInfo(ByteList, int, ObjectList, int)")
}
// java: ByteCodeFactory.java:902 Classes(ByteList, ObjectList)
pub fn classes(out: &mut Vec<u8>, classes: &[Vec<u8>]) {
    let _ = (out, classes);
    asc_abc::unported_panic!("ByteCodeFactory.java:902 Classes(ByteList, ObjectList)")
}
// java: ByteCodeFactory.java:912 Instances(ByteList, ObjectList)
pub fn instances(out: &mut Vec<u8>, instances: &[Vec<u8>]) {
    let _ = (out, instances);
    asc_abc::unported_panic!("ByteCodeFactory.java:912 Instances(ByteList, ObjectList)")
}
// java: ByteCodeFactory.java:926 Packages(ByteList, ObjectList)
pub fn packages(out: &mut Vec<u8>, scripts: &[Vec<u8>]) {
    let _ = (out, scripts);
    asc_abc::unported_panic!("ByteCodeFactory.java:926 Packages(ByteList, ObjectList)")
}
// java: ByteCodeFactory.java:941 Attributes(ByteList, ObjectList)
pub fn attributes(out: &mut Vec<u8>, attributes: &[Vec<u8>]) {
    let _ = (out, attributes);
    asc_abc::unported_panic!("ByteCodeFactory.java:941 Attributes(ByteList, ObjectList)")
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
    let _ = (
        out,
        param_count,
        return_type,
        param_types,
        param_values,
        param_kinds,
        param_names,
        debug_name_index,
        flags,
        method_info_index,
    );
    asc_abc::unported_panic!(
        "ByteCodeFactory.java:957 MethodInfo(ByteList, int, int, IntList, IntList, ByteList, IntList, int, int, int)"
    )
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
    let _ = (
        out,
        max_stack,
        max_locals,
        scope_depth,
        max_scope,
        code_length,
        code,
        exception_table_length,
        exception_table,
        traits,
        method_info_index,
    );
    asc_abc::unported_panic!(
        "ByteCodeFactory.java:1066 MethodBody(ByteList, int, int, int, int, int, ByteList, int, ByteList, ObjectList, int)"
    )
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
    let _ = (
        out,
        name_index,
        values_count,
        keys,
        values,
        metadata_info_index,
    );
    asc_abc::unported_panic!(
        "ByteCodeFactory.java:1115 MetadataInfo(ByteList, int, int, IntList, IntList, int)"
    )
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
    let _ = (
        out,
        minor_version,
        major_version,
        constant_int_pool_count,
        constant_int_pool,
        constant_uint_pool_count,
        constant_uint_pool,
        constant_double_pool_count,
        constant_double_pool,
        constant_decimal_pool_count,
        constant_decimal_pool,
        constant_utf8_pool_count,
        constant_utf8_pool,
        constant_mn_pool_count,
        constant_mn_pool,
        constant_nss_pool_count,
        constant_nss_pool,
        constant_ns_pool_count,
        constant_ns_pool,
        methods_count,
        methods,
        metadata_count,
        metadata,
        classes_count,
        instances,
        classes,
        scripts_count,
        scripts,
        bodies_count,
        bodies,
    );
    asc_abc::unported_panic!(
        "ByteCodeFactory.java:1161 ActionBlock(ByteList, int, int, int, ObjectList, int, ObjectList, int, ObjectList, int, ObjectList, int, ObjectList, int, ObjectList, int, ObjectList, int, ObjectList, int, ObjectList, int, ObjectList, int, ObjectList, ObjectList, int, ObjectList, int, ObjectList)"
    )
}
// java: ByteCodeFactory.java:1286 Byte(ByteList, int)
pub fn byte(out: &mut Vec<u8>, v: i32) {
    let _ = (out, v);
    asc_abc::unported_panic!("ByteCodeFactory.java:1286 Byte(ByteList, int)")
}
// java: ByteCodeFactory.java:1293 RealShort(ByteList, int)
pub fn real_short(out: &mut Vec<u8>, v: i32) {
    let _ = (out, v);
    asc_abc::unported_panic!("ByteCodeFactory.java:1293 RealShort(ByteList, int)")
}
// java: ByteCodeFactory.java:1300 Int24(ByteList, int)
pub fn int24(out: &mut Vec<u8>, v: i32) {
    let _ = (out, v);
    asc_abc::unported_panic!("ByteCodeFactory.java:1300 Int24(ByteList, int)")
}
// java: ByteCodeFactory.java:1322 Int(ByteList, long)
pub fn int(out: &mut Vec<u8>, v: i64) {
    let _ = (out, v);
    asc_abc::unported_panic!("ByteCodeFactory.java:1322 Int(ByteList, long)")
}
// java: ByteCodeFactory.java:1358 Double(ByteList, double)
pub fn double(out: &mut Vec<u8>, v: f64) {
    let _ = (out, v);
    asc_abc::unported_panic!("ByteCodeFactory.java:1358 Double(ByteList, double)")
}
