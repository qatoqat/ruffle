// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Checkpoint C1' (DESIGN.md §6.3): the optimizer is a fixpoint on ABC that
//! the jar's optimizer produced. `playerglobal_avm2.abc` is the only
//! reference that went through `-optimize` (HELLO_PATH.md §2.1).

use std::path::{Path, PathBuf};

use asc_abc::optimize::optimize;

fn ruffle_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// `None` when equal, else a description of the first difference.
fn first_difference(expected: &[u8], actual: &[u8]) -> Option<String> {
    if expected == actual {
        return None;
    }
    let at = expected
        .iter()
        .zip(actual)
        .position(|(a, b)| a != b)
        .unwrap_or(expected.len().min(actual.len()));
    Some(format!(
        "lengths {} vs {}, first difference at byte {at:#x}",
        expected.len(),
        actual.len()
    ))
}

#[test]
fn playerglobal_is_a_fixpoint() {
    let path = ruffle_root().join("core/playerglobal_cache/playerglobal_avm2.abc");
    let reference = std::fs::read(&path).expect("read playerglobal_avm2.abc");
    let optimized = optimize(&reference).expect("optimize playerglobal");
    if let Some(diff) = first_difference(&reference, &optimized) {
        panic!("optimize(playerglobal) != playerglobal: {diff}");
    }
}

#[test]
fn optimizing_twice_is_stable() {
    // A tiny hand-made ABC: one method info, one body `getlocal0; pushscope;
    // returnvoid`, one script.
    let abc: &[u8] = &[
        16, 0, 46, 0, // minor 16, major 46
        0, 0, 0, 0, 0, 0, 0, // empty pools: int uint double string ns nsset mn
        1, 0, 0, 0, 0, // 1 method: 0 params, return *, name 0, flags 0
        0, // 0 metadata
        0, // 0 classes
        1, 0, 0, // 1 script: init 0, 0 traits
        1, 0, 1, 1, 0, 1, // 1 body: method 0, stack 1, locals 1, scope 0..1
        3, 0xd0, 0x30, 0x47, // code
        0, 0, // 0 exceptions, 0 traits
    ];
    let once = optimize(abc).expect("optimize");
    assert_eq!(once, abc);
    let twice = optimize(&once).expect("optimize again");
    assert_eq!(once, twice);
}

#[test]
fn pools_are_renumbered_by_first_use_and_metadata_is_shared() {
    let abc: &[u8] = &[
        16, 0, 46, 0, // minor 16, major 46
        0, 0, 0, // int, uint, double
        4, 6, b'u', b'n', b'u', b's', b'e', b'd', 1, b'b', 1, b'a', // strings
        2, 0x16, 0, // ns: package ""
        0, // nsset
        3, 0x07, 1, 2, 0x07, 1, 3, // mn: b, a
        1, 0, 0, 0, 0, // 1 method
        2, 3, 0, 3, 0, // 2 identical metadata: [a]
        0, // 0 classes
        1, 0, 2, // 1 script, init 0, 2 traits:
        2, 0x40, 1, 0, 0, 1, 1, // var a, slot 1, metadata [1]
        1, 0x40, 2, 0, 0, 1, 0, // var b, slot 2, metadata [0]
        1, 0, 1, 1, 0, 1, 1, 0x47, 0, 0, // 1 body: returnvoid
    ];
    let expected: &[u8] = &[
        16, 0, 46, 0, // minor 16, major 46
        0, 0, 0, // int, uint, double
        3, 1, b'a', 1, b'b', // strings in first-use order, "unused" dropped
        2, 0x16, 0, // ns
        0, // nsset
        3, 0x07, 1, 1, 0x07, 1, 2, // mn: a, b
        1, 0, 0, 0, 0, // 1 method
        1, 1, 0, // 1 metadata (shared)
        0, // 0 classes
        1, 0, 2, // 1 script, init 0, 2 traits:
        1, 0x40, 1, 0, 0, 1, 0, // var a, slot 1, metadata [0]
        2, 0x40, 2, 0, 0, 1, 0, // var b, slot 2, metadata [0]
        1, 0, 1, 1, 0, 1, 1, 0x47, 0, 0, // 1 body
    ];
    assert_eq!(optimize(abc).expect("optimize"), expected);
}

/// Optimizes every `*.abc` in `$ASC_ABC_DIR` and reports which come back
/// unchanged. The Asc test references are **raw** (unoptimized) emitter
/// output, so differences are expected there; this is a survey, not an
/// assertion. Run with
/// `ASC_ABC_DIR=/tmp/abcs cargo test -p asc_abc --test optimizer_fixpoint -- --ignored --nocapture`.
#[test]
#[ignore]
fn survey_dir() {
    let Ok(dir) = std::env::var("ASC_ABC_DIR") else {
        eprintln!("ASC_ABC_DIR not set");
        return;
    };
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .expect("read ASC_ABC_DIR")
        .map(|e| e.expect("dir entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "abc"))
        .collect();
    files.sort();
    let (mut same, mut differ, mut failed) = (0, 0, 0);
    for path in &files {
        let abc = std::fs::read(path).expect("read abc");
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        match optimize(&abc) {
            Ok(out) => match first_difference(&abc, &out) {
                None => same += 1,
                Some(diff) => {
                    differ += 1;
                    // a second round must be a fixpoint
                    let again = optimize(&out).expect("re-optimize");
                    let stable = first_difference(&out, &again)
                        .map_or("stable".to_string(), |d| format!("NOT STABLE: {d}"));
                    println!("{name}: {diff}; second round {stable}");
                }
            },
            Err(e) => {
                failed += 1;
                println!("{name}: {e}");
            }
        }
    }
    println!(
        "{} files: {same} unchanged, {differ} changed, {failed} failed",
        files.len()
    );
}
