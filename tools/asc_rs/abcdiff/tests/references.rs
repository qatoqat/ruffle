// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! The L package's acceptance (DESIGN.md §5): the self-diff of every
//! reference is IDENTICAL, and every reference decodes completely. Plus
//! mutation tests: known edits of a reference give the expected category.

use std::path::{Path, PathBuf};

use asc_abcdiff::corpus::discover;
use asc_abcdiff::layout::layout;
use asc_abcdiff::{Category, Model, Verdict, diff, diff_models, extract};
use swf::avm2::types as t;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn references() -> Vec<(String, Vec<u8>)> {
    discover(&repo())
        .into_iter()
        .filter_map(|i| i.reference.ok().map(|r| (i.name, r)))
        .collect()
}

#[test]
fn every_reference_self_diffs_identical_and_decodes() {
    let refs = references();
    assert!(refs.len() > 100, "only {} references found", refs.len());
    let mut problems = Vec::new();
    for (name, abc) in &refs {
        let report = diff(abc, abc);
        if report.verdict != Verdict::Identical || !report.findings.is_empty() {
            problems.push(format!("{name}: self-diff is {}", report.verdict));
        }
        let l = layout(abc);
        if l.error.is_some() || l.end() != abc.len() {
            problems.push(format!("{name}: layout {:?}, ends at {}", l.error, l.end()));
        }
        let m = match Model::parse(abc) {
            Ok(m) => m,
            Err(e) => {
                problems.push(format!("{name}: {e}"));
                continue;
            }
        };
        let findings = diff_models(&m, &m);
        if !findings.is_empty() {
            problems.push(format!("{name}: model self-diff: {}", findings[0]));
        }
        for (i, b) in m.bodies.iter().enumerate() {
            match &b.code {
                Ok(code) => {
                    let bad = code.bad_targets(b.code_len);
                    if !bad.is_empty() {
                        problems.push(format!("{name}: body {i}: bad branch targets {bad:?}"));
                    }
                }
                Err(e) => problems.push(format!("{name}: body {i}: {e}")),
            }
        }
        let dump = m.dump();
        if dump.contains("<bad ") {
            problems.push(format!("{name}: unresolved index in the dump"));
        }
        // Re-encoded by the `swf` crate, the bytes may change but the model
        // must not. Except metadata: `swf::avm2::write` writes metadata items
        // as interleaved (key, value) pairs, while the reader (and asc) keep
        // all keys, then all values, so items with two or more entries come
        // back scrambled.
        let rewritten = diff(&write(read(abc)), abc);
        if let Some(f) = rewritten
            .findings
            .iter()
            .find(|f| !matches!(f.category, Category::Encoding | Category::Metadata))
        {
            problems.push(format!("{name}: re-encoded: {f}"));
        }
    }
    assert!(
        refs.iter().any(|(n, _)| n == "playerglobal"),
        "playerglobal has no valid reference"
    );
    eprintln!("{} references checked", refs.len());
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The smallest Asc test (HELLO_PATH.md).
fn hello() -> Vec<u8> {
    let swf = repo().join("tests/tests/swfs/avm2/uncaught_error_basic/test.swf");
    extract::abc_from_file(&swf, 0).unwrap()
}

fn read(abc: &[u8]) -> t::AbcFile {
    swf::avm2::read::Reader::new(abc).read().unwrap()
}

fn write(file: t::AbcFile) -> Vec<u8> {
    let mut out = Vec::new();
    swf::avm2::write::Writer::new(&mut out).write(file).unwrap();
    out
}

/// `edit` applied to hello, both sides written by the `swf` crate.
fn mutated(edit: impl FnOnce(&mut t::AbcFile)) -> (Vec<u8>, Vec<u8>) {
    let original = read(&hello());
    let mut changed = original.clone();
    edit(&mut changed);
    (write(changed), write(original))
}

#[test]
fn rewriting_keeps_the_model() {
    let abc = hello();
    let again = write(read(&abc));
    let r = diff(&again, &abc);
    assert!(
        r.findings.iter().all(|f| f.category == Category::Encoding),
        "{}",
        r.to_text(10, None)
    );
}

#[test]
fn slot_id_change_is_a_slot_id_finding() {
    let (a, b) = mutated(|f| {
        if let t::TraitKind::Class { slot_id, .. } = &mut f.scripts[0].traits.owned_mut()[0].kind {
            *slot_id = 7;
        }
    });
    let r = diff(&a, &b);
    assert_eq!(r.verdict, Verdict::Structural(1), "{}", r.to_text(10, None));
    assert_eq!(r.category(), Some(Category::SlotId));
    assert_eq!(r.findings[0].path, "script[0][\"Test\" class].slot_id");
    assert_eq!(r.findings[0].detail, "7 ≠ 1");
}

#[test]
fn string_pool_order_is_pool_order_only() {
    let (a, b) = mutated(|f| {
        // Swap strings 1 and 2 and every reference to them.
        let n = f.constant_pool.strings.len();
        let mut strings: Vec<Vec<u8>> =
            f.constant_pool.strings.iter().map(<[u8]>::to_vec).collect();
        strings.swap(0, 1);
        f.constant_pool.strings = strings.iter().collect();
        assert_eq!(f.constant_pool.strings.len(), n);
        let swap = |i: &mut t::Index<String>| {
            i.0 = match i.0 {
                1 => 2,
                2 => 1,
                x => x,
            }
        };
        for ns in &mut f.constant_pool.namespaces {
            match ns {
                t::Namespace::Namespace(s)
                | t::Namespace::Package(s)
                | t::Namespace::PackageInternal(s)
                | t::Namespace::Protected(s)
                | t::Namespace::Explicit(s)
                | t::Namespace::StaticProtected(s)
                | t::Namespace::Private(s) => swap(s),
            }
        }
        for m in &mut f.constant_pool.multinames {
            match m {
                t::Multiname::QName { name, .. }
                | t::Multiname::QNameA { name, .. }
                | t::Multiname::RTQName { name }
                | t::Multiname::RTQNameA { name }
                | t::Multiname::Multiname { name, .. }
                | t::Multiname::MultinameA { name, .. } => swap(name),
                _ => {}
            }
        }
        for m in &mut f.methods {
            swap(&mut m.name);
        }
        for body in &mut f.method_bodies {
            // Re-encode pushstring operands.
            let code = body.code.owned().to_vec();
            let mut reader = swf::avm2::read::Reader::new(&code);
            let mut ops = Vec::new();
            while let Ok(op) = reader.read_op() {
                ops.push(op);
            }
            let mut out = Vec::new();
            let mut w = swf::avm2::write::Writer::new(&mut out);
            for mut op in ops {
                if let t::Op::PushString { value } = &mut op {
                    swap(value);
                }
                w.write_op(&op).unwrap();
            }
            body.code = t::MethodCode::Owned(out.into_boxed_slice());
        }
    });
    let r = diff(&a, &b);
    assert_eq!(r.verdict, Verdict::PoolOrderOnly, "{}", r.to_text(10, None));
    assert_eq!(r.findings.len(), 1);
    assert_eq!(r.findings[0].path, "cpool.string[1]");
}

#[test]
fn code_and_stack_changes_are_found() {
    let (a, b) = mutated(|f| {
        let body = &mut f.method_bodies[1];
        body.max_stack += 1;
        let mut code = body.code.owned().to_vec();
        // getlocal0 → getlocal1 at offset 2 (iinit: getlocal0 pushscope getlocal0 ...).
        assert_eq!(code[2], 0xd0);
        code[2] = 0xd1;
        body.code = t::MethodCode::Owned(code.into_boxed_slice());
    });
    let r = diff(&a, &b);
    let cats: Vec<Category> = r.findings.iter().map(|f| f.category).collect();
    assert_eq!(
        cats,
        [Category::MaxStack, Category::Code],
        "{}",
        r.to_text(10, None)
    );
    assert_eq!(r.findings[1].key, "getlocal1 ≠ getlocal0");
    assert!(r.findings[1].path.starts_with("body[Test/iinit].code[2]"));
}

#[test]
fn method_order_is_one_finding() {
    let (a, b) = mutated(|f| {
        // Swap method infos 0 and 1 (cinit and iinit) and their references.
        f.methods.swap(0, 1);
        let swap = |m: &mut t::Index<t::Method>| {
            m.0 = match m.0 {
                0 => 1,
                1 => 0,
                x => x,
            }
        };
        for c in &mut f.classes {
            swap(&mut c.init_method);
        }
        for i in &mut f.instances {
            swap(&mut i.init_method);
        }
        for b in &mut f.method_bodies {
            swap(&mut b.method);
        }
    });
    let r = diff(&a, &b);
    let cats: Vec<Category> = r.findings.iter().map(|f| f.category).collect();
    assert_eq!(cats, [Category::MethodOrder], "{}", r.to_text(10, None));
}
