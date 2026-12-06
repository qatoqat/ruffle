// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of Version.java and the API-versioning helpers of Context.java, ActionBlockEmitter.java and AbcData.java
//!
//! `util/APIVersions.java` is empty (PORTING.md §5.3). `-apiversioning`
//! (ScriptCompiler, builtins only) marks a versioned namespace URI with one
//! private-use character U+E000+v, and every versioned trait gets a namespace
//! set of one marked namespace per API version of the trait. The pure parts
//! of that scheme live here; the stateful callers delegate to them:
//!
//! | Java | Caller (owner) | Here |
//! |---|---|---|
//! | `Context.getVersion(String)` | `cx::get_version` (D3) | [`uri_version`] |
//! | `Context.stripVersion(String)` | `cx::strip_version` (D3), `ContextStatics.getNamespace` | [`strip_version_mark`] |
//! | `ActionBlockEmitter.markURI` | `codegen::emitter::pools` (I1/I2) | [`mark_uri`] |
//! | `ActionBlockEmitter.isVersionedNamespace` | `codegen::emitter::pools` (I1/I2) | [`is_versioned_namespace`] |
//! | `ActionBlockEmitter.getVersionFromOldMetadata` | `codegen::emitter::traits` (I2) | [`get_version_from_old_metadata`] |
//! | `ActionBlockEmitter.apiVersionsOfSlot` | `codegen::emitter::traits` (I2) | [`api_versions_of_slot`] |
//! | `AbcData.NameData.getVersion(String)` | `abc_import` (J) | [`name_data_get_version`] |
//!
//! The rest of the scheme stays with its owner: the version stack
//! (`Context.pushVersion`/`popVersion`/`version`, `-versioncheck`, D3), `Slot.version`
//! and `kError_WrongVersion` (D1/D3), MetaDataEvaluator's `isVersionMetadata` (E),
//! `makeVersionedNamespaceSet` and the `doingAPIVersioning` trait paths (I2), and
//! ScriptCompiler's `-apiversioning` flag (K).

use std::borrow::Cow;
use std::collections::BTreeSet;

use crate::idx::{IndexVec, Interner, MetaId};
use crate::jvm::Wtf8;
use crate::metadata::MetaData;
use crate::namespace::NsKind;

/// `Context.MIN_API_MARK`: the mark of API version 0.
pub const MIN_API_MARK: u16 = 0xE000;
/// `Context.MAX_API_MARK`: the last character `getVersion` accepts.
pub const MAX_API_MARK: u16 = 0xF8FF;

/// `Version.java`: the strings `asc -help` prints as
/// `version <get_version()> build <get_build()>` (Main.java:389).
pub mod version {
    /// `Version.VERSION`
    pub const VERSION: &str = "1.0";

    /// The `build` property of `macromedia/asc/util/version.properties`.
    // JAR: the shipped jar has `version.properties` with `build=20220715`, so
    // `getBuild()` never falls back to "cyclone" (the manifest's
    // `Implementation-Version: 1.0 build cyclone` is not what asc prints).
    pub const BUILD: &str = "20220715";

    // java: Version.java:36 getVersion()
    pub fn get_version() -> &'static str {
        VERSION
    }

    // java: Version.java:44 getBuild()
    pub fn get_build() -> &'static str {
        BUILD
    }
}

/// The API version marked on `uri`: its last UTF-16 unit minus
/// [`MIN_API_MARK`] if that unit is in `MIN_API_MARK..=MAX_API_MARK`, else
/// `None` (Java `-1`).
///
/// `uri.codePointAt(length-1)` reads a single unit (there is nothing after
/// it to pair with), so a trailing supplementary character never matches.
// java: Context.java:1393 getVersion(String)
pub fn uri_version(uri: &Wtf8) -> Option<i32> {
    let last = uri.code_units().last()?;
    (MIN_API_MARK..=MAX_API_MARK)
        .contains(&last)
        .then(|| i32::from(last - MIN_API_MARK))
}

/// `uri` without its API mark (the caller interns the result, as Java does).
// java: Context.java:1402 stripVersion(String)
pub fn strip_version_mark(uri: &Wtf8) -> &Wtf8 {
    match uri_version(uri) {
        // A mark is one BMP character, three bytes in WTF-8.
        Some(_) => {
            let bytes = uri.as_bytes();
            Wtf8::from_bytes(&bytes[..bytes.len() - 3])
                .expect("asc: an API mark is a whole 3-byte character")
        }
        None => uri,
    }
}

/// [`strip_version_mark`] on an atom, re-interned (`uri.intern()`).
// java: Context.java:1402 stripVersion(String)
pub fn strip_version(atoms: &mut Interner, uri: crate::idx::Atom) -> crate::idx::Atom {
    let stripped = strip_version_mark(atoms.wtf8(uri)).to_owned();
    atoms.intern_wtf8(stripped.as_wtf8())
}

/// Whether `-apiversioning` marks a namespace of this kind: only public
/// (and other non-listed kinds) **package** namespaces are versioned.
// java: ActionBlockEmitter.java:555 isVersionedNamespace(ObjectValue)
pub fn is_versioned_namespace(ns_kind: NsKind, is_package: bool) -> bool {
    match ns_kind {
        NsKind::Private
        | NsKind::Protected
        | NsKind::StaticProtected
        | NsKind::Internal
        | NsKind::Explicit => false,
        NsKind::Public => is_package,
    }
}

/// The URI written for namespace `name` at API version `v`: `name` itself
/// when `v < 0` or the namespace is not versioned
/// ([`is_versioned_namespace`]), else `name + (char)(0xE000 + v)`.
/// The caller asserts `doingAPIVersioning` on the marked path.
// java: ActionBlockEmitter.java:530 markURI(ObjectValue, int)
pub fn mark_uri(name: &Wtf8, versioned: bool, v: i32) -> Cow<'_, Wtf8> {
    if v < 0 || !versioned {
        return Cow::Borrowed(name);
    }
    let mut uri = name.to_owned();
    // QUIRK: Java's `(char)` keeps the low 16 bits; a version past 0x1FFF
    // wraps (and may produce a lone surrogate, which WTF-8 keeps).
    uri.push_code_unit(i32::from(MIN_API_MARK).wrapping_add(v) as u16);
    Cow::Owned(uri)
}

/// The API version of an old-style `[Version("…")]` value, or `None` for
/// an unknown value (Java reports "internal error: unrecognized value '…'
/// in 'Version' metadata" and returns `-1`; see [`api_versions_of_slot`]).
// java: ActionBlockEmitter.java:2421 getVersionFromOldMetadata(String)
pub fn get_version_from_old_metadata(s: &str) -> Option<i32> {
    Some(match s {
        "9" => 660, // never happens
        "air1" => 661,
        "10" => 662,
        "air1.5" => 663,
        "air1.5.1" => 664,
        "10.0.32" => 665,
        "air1.5.2" => 666,
        "10.1" => 667,
        "airAthena" | "air2.0" => 668,
        "100" => 668, // TESTAUTOMATION
        _ => return None,
    })
}

/// The result of [`api_versions_of_slot`]: the versions in ascending order
/// (Java `TreeSet<Integer>`) and the `cx.internalError` messages Java
/// reports along the way, in order. The caller reports each message.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SlotApiVersions {
    pub versions: BTreeSet<i32>,
    pub internal_errors: Vec<String>,
}

/// The API versions of a trait from its `[API("n", …)]` and old-style
/// `[Version("…")]` metadata; `{0}` when it has none (avmshell maps 0 to the
/// smallest available version). `metadata` is the slot's `AUX_MetaData`
/// (`slot.getMetadata()`).
///
/// An unparsable `API` value is skipped with an internal error. An unknown
/// `Version` value adds `-1` (QUIRK: Java adds the `-1` that
/// `getVersionFromOldMetadata` returns after its internal error).
// java: ActionBlockEmitter.java:2468 apiVersionsOfSlot(Slot, String, ObjectValue)
pub fn api_versions_of_slot(
    arena: &IndexVec<MetaId, MetaData>,
    atoms: &Interner,
    metadata: Option<&[MetaId]>,
) -> SlotApiVersions {
    let mut out = SlotApiVersions::default();
    for &mid in metadata.unwrap_or_default() {
        let md = &arena[mid];
        let id = md.id.map(|a| atoms.str(a));
        if id == Some("API") {
            for i in 0..md.count() {
                let value = md.value_at(i).map(|a| atoms.str(a));
                match value.and_then(parse_int) {
                    Some(v) => {
                        out.versions.insert(v);
                    }
                    None => out.internal_errors.push(format!(
                        "internal error: unrecognized version '{}' in API metadata",
                        value.unwrap_or("null")
                    )),
                }
            }
        } else if id == Some("Version") {
            for i in 0..md.count() {
                // A null value is a Java NPE in `s.equals` (ICE).
                let s = atoms.str(md.get_value_at(i));
                let v = get_version_from_old_metadata(s).unwrap_or_else(|| {
                    out.internal_errors.push(format!(
                        "internal error: unrecognized value '{s}' in 'Version' metadata"
                    ));
                    -1
                });
                out.versions.insert(v);
            }
        }
    }
    if out.versions.is_empty() {
        // by default mark builtin traits with the zero version number
        out.versions.insert(0);
    }
    out
}

/// The API version marked on an imported namespace URI, or `None` (Java
/// `null`; Java wraps the version in a one-element `TreeSet`).
///
/// QUIRK: the upper bound is `0xF000`, not [`MAX_API_MARK`]. The result only
/// feeds `BinaryMN.versions`, which nothing reads.
// java: AbcData.java:440 NameData.getVersion(String)
pub fn name_data_get_version(uri: &Wtf8) -> Option<i32> {
    let last = uri.code_units().last()?;
    (0xE000..=0xF000)
        .contains(&last)
        .then(|| i32::from(last) - 0xE000)
}

/// Java `Integer.parseInt(String)` (and `Integer.valueOf`): an optional
/// `+`/`-`, then at least one decimal digit, within `i32`; `None` where Java
/// throws `NumberFormatException`. Java also accepts non-ASCII Unicode
/// decimal digits (`Character.digit`); that case is not ported.
// java: n/a — Integer.parseInt(String), used by apiVersionsOfSlot and MetaDataEvaluator.isVersionMetadata
pub fn parse_int(s: &str) -> Option<i32> {
    if s.chars().any(|c| !c.is_ascii() && c.is_numeric()) {
        asc_abc::unported_panic!("Integer.parseInt with non-ASCII digits");
    }
    // `i32::from_str` has Java's grammar for ASCII input: sign, then digits,
    // no whitespace, overflow is an error.
    s.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jvm::Wtf8Buf;
    use crate::metadata::MetaValue;

    fn marked(base: &str, unit: u16) -> Wtf8Buf {
        let mut s = Wtf8::new(base).to_owned();
        s.push_code_unit(unit);
        s
    }

    #[test]
    fn version_strings() {
        assert_eq!(version::get_version(), "1.0");
        assert_eq!(version::get_build(), "20220715");
    }

    #[test]
    fn uri_marks() {
        assert_eq!(uri_version(Wtf8::new("")), None);
        assert_eq!(uri_version(Wtf8::new("flash.display")), None);
        assert_eq!(
            uri_version(marked("flash.display", 0xE000).as_wtf8()),
            Some(0)
        );
        assert_eq!(uri_version(marked("", 0xE000 + 661).as_wtf8()), Some(661));
        assert_eq!(uri_version(marked("a", 0xF8FF).as_wtf8()), Some(0x18FF));
        assert_eq!(uri_version(marked("a", 0xF900).as_wtf8()), None);
        assert_eq!(uri_version(marked("a", 0xDFFF).as_wtf8()), None);
        // A trailing supplementary character: codePointAt(len-1) is its low
        // surrogate.
        assert_eq!(uri_version(Wtf8::new("a\u{1F600}")), None);
        // A lone trailing high surrogate.
        assert_eq!(uri_version(marked("a", 0xD800).as_wtf8()), None);
    }

    #[test]
    fn strip_marks() {
        let m = marked("flash.display", 0xE000 + 662);
        assert_eq!(strip_version_mark(m.as_wtf8()).as_bytes(), b"flash.display");
        assert_eq!(strip_version_mark(Wtf8::new("x")).as_bytes(), b"x");
        assert_eq!(strip_version_mark(Wtf8::new("")).as_bytes(), b"");
        let mut atoms = Interner::new();
        let a = atoms.intern_wtf8(m.as_wtf8());
        let b = strip_version(&mut atoms, a);
        assert_eq!(b, atoms.intern("flash.display"));
        let plain = atoms.intern("q");
        assert_eq!(strip_version(&mut atoms, plain), plain);
    }

    #[test]
    fn versioned_namespaces_and_marks() {
        assert!(is_versioned_namespace(NsKind::Public, true));
        assert!(!is_versioned_namespace(NsKind::Public, false));
        for k in [
            NsKind::Private,
            NsKind::Protected,
            NsKind::StaticProtected,
            NsKind::Internal,
            NsKind::Explicit,
        ] {
            assert!(!is_versioned_namespace(k, true));
        }
        let name = Wtf8::new("flash.utils");
        assert!(matches!(mark_uri(name, true, -1), Cow::Borrowed(_)));
        assert!(matches!(mark_uri(name, false, 3), Cow::Borrowed(_)));
        let m = mark_uri(name, true, 661);
        assert_eq!(m.as_bytes(), marked("flash.utils", 0xE295).as_bytes());
        assert_eq!(uri_version(&m), Some(661));
        // Round trip through strip.
        assert_eq!(strip_version_mark(&m).as_bytes(), b"flash.utils");
        // (char) truncation: 0xE000 + 0x2000 = 0x10000 -> 0x0000.
        assert_eq!(mark_uri(name, true, 0x2000).as_bytes(), b"flash.utils\0");
    }

    #[test]
    fn old_version_metadata() {
        let table = [
            ("9", 660),
            ("air1", 661),
            ("10", 662),
            ("air1.5", 663),
            ("air1.5.1", 664),
            ("10.0.32", 665),
            ("air1.5.2", 666),
            ("10.1", 667),
            ("airAthena", 668),
            ("air2.0", 668),
            ("100", 668),
        ];
        for (s, v) in table {
            assert_eq!(get_version_from_old_metadata(s), Some(v), "{s}");
        }
        assert_eq!(get_version_from_old_metadata("10.2"), None);
        assert_eq!(get_version_from_old_metadata(""), None);
    }

    #[test]
    fn java_parse_int() {
        assert_eq!(parse_int("661"), Some(661));
        assert_eq!(parse_int("+7"), Some(7));
        assert_eq!(parse_int("-0"), Some(0));
        assert_eq!(parse_int("007"), Some(7));
        assert_eq!(parse_int("2147483647"), Some(i32::MAX));
        assert_eq!(parse_int("-2147483648"), Some(i32::MIN));
        for bad in ["", "+", "-", " 1", "1 ", "2147483648", "1e3", "0x10", "1_0"] {
            assert_eq!(parse_int(bad), None, "{bad:?}");
        }
    }

    fn md(atoms: &mut Interner, id: &str, values: &[Option<&str>]) -> MetaData {
        MetaData {
            id: Some(atoms.intern(id)),
            values: Some(
                values
                    .iter()
                    .map(|v| match v {
                        Some(v) => MetaValue::Keyless(atoms.intern(v)),
                        None => MetaValue::Null,
                    })
                    .collect(),
            ),
        }
    }

    #[test]
    fn slot_versions() {
        let mut atoms = Interner::new();
        let mut arena = IndexVec::<MetaId, MetaData>::new();
        let api = arena.push(md(&mut atoms, "API", &[Some("663"), Some("661")]));
        let ruffle = arena.push(md(&mut atoms, "Ruffle", &[Some("NativeAccessible")]));
        let old = arena.push(md(&mut atoms, "Version", &[Some("10")]));
        let bad_api = arena.push(md(&mut atoms, "API", &[Some("x"), None, Some("661")]));
        let bad_old = arena.push(md(&mut atoms, "Version", &[Some("11")]));

        // No metadata (or none relevant): {0}.
        let none = api_versions_of_slot(&arena, &atoms, None);
        assert_eq!(none.versions, BTreeSet::from([0]));
        assert!(none.internal_errors.is_empty());
        let other = api_versions_of_slot(&arena, &atoms, Some(&[ruffle]));
        assert_eq!(other.versions, BTreeSet::from([0]));

        // Sorted, merged across tags.
        let r = api_versions_of_slot(&arena, &atoms, Some(&[ruffle, api, old]));
        assert_eq!(r.versions.into_iter().collect::<Vec<_>>(), [661, 662, 663]);
        assert!(r.internal_errors.is_empty());

        // Errors in order; a bad API value is skipped, a bad Version adds -1.
        let r = api_versions_of_slot(&arena, &atoms, Some(&[bad_api, bad_old]));
        assert_eq!(r.versions.into_iter().collect::<Vec<_>>(), [-1, 661]);
        assert_eq!(
            r.internal_errors,
            [
                "internal error: unrecognized version 'x' in API metadata",
                "internal error: unrecognized version 'null' in API metadata",
                "internal error: unrecognized value '11' in 'Version' metadata",
            ]
        );

        // Only bad API values: the empty set becomes {0}.
        let only_bad = arena.push(md(&mut atoms, "API", &[Some("?")]));
        let r = api_versions_of_slot(&arena, &atoms, Some(&[only_bad]));
        assert_eq!(r.versions, BTreeSet::from([0]));
        assert_eq!(r.internal_errors.len(), 1);
    }

    #[test]
    fn abc_data_versions() {
        assert_eq!(name_data_get_version(Wtf8::new("")), None);
        assert_eq!(name_data_get_version(Wtf8::new("flash.events")), None);
        assert_eq!(
            name_data_get_version(marked("p", 0xE000).as_wtf8()),
            Some(0)
        );
        assert_eq!(
            name_data_get_version(marked("p", 0xF000).as_wtf8()),
            Some(0x1000)
        );
        // Context accepts up to U+F8FF; AbcData stops at U+F000.
        assert_eq!(name_data_get_version(marked("p", 0xF001).as_wtf8()), None);
        assert_eq!(uri_version(marked("p", 0xF001).as_wtf8()), Some(0x1001));
    }
}
