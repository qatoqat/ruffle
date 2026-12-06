// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! WP A1 acceptance: the Decoder (with its Scanner and ConstantPool) reads
//! every reference ABC without error — each `DoAbc`/`DoAbc2` of the
//! `test.swf` of every test compiled by Asc, and
//! `core/playerglobal_cache/playerglobal_avm2.abc` — and visits every
//! section the way the Encoder does (two opcode passes). It also merges each
//! ABC's constant pool through `IndexHistory`, numbers every entry, and
//! checks that the written pool reads back with the same strings.

use std::path::{Path, PathBuf};

use asc_abc::optimize::buffer::BytecodeBuffer;
use asc_abc::optimize::decoder::Decoder;
use asc_abc::optimize::pool::{ConstantPool, cp};
use asc_abc::optimize::visit::{AbcVisitor, OpcodeVisitor};

fn ruffle_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// The output file of every Asc compilation (`[[compilers]] type = "Asc"`,
/// its `target`, default `test.swf`) under `dir`, recursively. The target
/// may differ from the `test.swf` the test runs (which can be a patched
/// copy).
fn asc_targets(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            asc_targets(&path, out);
        } else if path.file_name().is_some_and(|n| n == "test.toml") {
            let toml = std::fs::read_to_string(&path).unwrap_or_default();
            let dir = path.parent().unwrap();
            // Each `[[compilers]]` table runs to the next table header.
            let mut table: Option<Vec<&str>> = None;
            for line in toml.lines().chain(std::iter::once("[end]")) {
                let line = line.trim();
                if line.starts_with('[') {
                    if let Some(lines) = table.take()
                        && lines.iter().any(|l| l.replace(' ', "") == "type=\"Asc\"")
                    {
                        let target = lines
                            .iter()
                            .find_map(|l| {
                                let (k, v) = l.split_once('=')?;
                                (k.trim() == "target").then(|| v.trim().trim_matches('"'))
                            })
                            .unwrap_or("test.swf");
                        out.push(dir.join(target));
                    }
                    if line == "[[compilers]]" {
                        table = Some(Vec::new());
                    }
                } else if let Some(lines) = table.as_mut() {
                    lines.push(line);
                }
            }
        }
    }
}

fn abcs_of_swf(bytes: &[u8]) -> Vec<Vec<u8>> {
    let buf = swf::decompress_swf(bytes).expect("decompress test.swf");
    let swf = swf::parse_swf(&buf).expect("parse test.swf");
    swf.tags
        .iter()
        .filter_map(|t| match t {
            swf::Tag::DoAbc(data) => Some(data.to_vec()),
            swf::Tag::DoAbc2(do_abc) => Some(do_abc.data.to_vec()),
            _ => None,
        })
        .collect()
}

/// Counts callbacks, and checks the opcode stream of each body stays inside
/// it.
#[derive(Default)]
struct Counter {
    methods: usize,
    metadata: usize,
    instances: usize,
    classes: usize,
    scripts: usize,
    bodies: usize,
    traits: usize,
    opcodes: usize,
    targets: usize,
    exceptions: usize,
}

impl OpcodeVisitor for Counter {
    fn target(&mut self, _pos: i32) {
        self.targets += 1;
    }
    fn op_returnvoid(&mut self) {
        self.opcodes += 1;
    }
    fn op_returnvalue(&mut self) {
        self.opcodes += 1;
    }
    fn op_throw(&mut self) {
        self.opcodes += 1;
    }
    fn op_jump(&mut self, _jump: i32, _pos: i32) {
        self.opcodes += 1;
    }
}

impl AbcVisitor for Counter {
    fn method_info(&mut self, _: i32, _: &[i32], _: i32, _: i32, _: &[i32], _: &[i32], _: &[i32]) {
        self.methods += 1;
    }
    fn metadata_info(&mut self, _: i32, _: i32, keys: &[i32], values: &[i32]) {
        assert_eq!(keys.len(), values.len());
        self.metadata += 1;
    }
    fn start_instance(
        &mut self,
        _: i32,
        _: i32,
        _: bool,
        _: bool,
        _: bool,
        _: &[i32],
        _: i32,
        _: i32,
    ) {
        self.instances += 1;
    }
    fn start_class(&mut self, _: i32, _: i32) {
        self.classes += 1;
    }
    fn start_script(&mut self, _: i32) {
        self.scripts += 1;
    }
    fn start_method_body(&mut self, _: i32, _: i32, _: i32, _: i32, _: i32, _: i32, _: i64) {
        self.bodies += 1;
    }
    fn exception(&mut self, start: i64, end: i64, target: i64, _: i32, _: i32) {
        assert!(start <= end && start >= 0 && target >= 0);
        self.exceptions += 1;
    }
    fn trait_count(&mut self, n: i32) {
        self.traits += n as usize;
    }
}

fn check_abc(name: &str, abc: &[u8]) -> Counter {
    let mut decoder = Decoder::from_bytes(abc).unwrap_or_else(|e| panic!("{name}: {e}"));
    let mut counter = Counter::default();
    decoder
        .decode_all(2, &mut counter)
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(
        counter.methods,
        decoder.method_info.size() as usize,
        "{name}"
    );
    assert_eq!(
        counter.instances,
        decoder.class_info.size() as usize,
        "{name}"
    );
    assert_eq!(
        counter.classes,
        decoder.class_info.size() as usize,
        "{name}"
    );
    assert_eq!(
        counter.scripts,
        decoder.script_info.size() as usize,
        "{name}"
    );
    assert_eq!(
        counter.bodies,
        decoder.method_bodies.size() as usize,
        "{name}"
    );
    // The method bodies are the last section.
    assert_eq!(decoder.pos() as usize, abc.len(), "{name}: trailing bytes");
    check_pool(name, &decoder.constant_pool);
    counter
}

/// Number every entry of the pool through an `IndexHistory`, write the
/// merged pool and read it back: every string must survive under its new
/// index, and every entry must have been numbered.
fn check_pool(name: &str, pool: &ConstantPool) {
    let mut merged = ConstantPool::merge(std::slice::from_ref(pool));
    let history = merged.history.as_deref_mut().unwrap();
    let kinds = [
        (cp::INT, pool.intpositions.len()),
        (cp::UINT, pool.uintpositions.len()),
        (cp::DOUBLE, pool.doublepositions.len()),
        (cp::STRING, pool.strpositions.len()),
        (cp::NS, pool.nspositions.len()),
        (cp::NSSET, pool.nsspositions.len()),
        (cp::MN, pool.mnpositions.len()),
    ];
    // Multinames first, so the recursion does most of the numbering.
    let mut new_strings = Vec::new();
    for &(kind, len) in kinds.iter().rev() {
        for j in 1..len as i32 {
            let i = history.get_index(0, kind, j);
            assert!(i > 0, "{name}: kind {kind} #{j} not numbered");
            if kind == cp::STRING {
                new_strings.push((j, i));
            }
        }
    }
    assert!(history.error.is_none(), "{name}: {:?}", history.error);
    assert!(
        history.map.iter().all(|&m| m > 0),
        "{name}: unnumbered map slot"
    );

    let mut out = BytecodeBuffer::with_capacity(0);
    history.write_to(&mut out);
    let written_len = out.size;
    let mut back = BytecodeBuffer::from_bytes(out.as_bytes().to_vec());
    let reread = ConstantPool::new(&mut back, false).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(back.pos, written_len, "{name}: merged pool length");
    for (old, new) in new_strings {
        assert_eq!(
            pool.get_string(&pool.input, old).unwrap(),
            reread.get_string(&back, new).unwrap(),
            "{name}: string #{old}"
        );
    }
}

#[test]
fn decodes_playerglobal() {
    let path = ruffle_root().join("core/playerglobal_cache/playerglobal_avm2.abc");
    let abc = std::fs::read(&path).expect("read playerglobal_avm2.abc");
    let c = check_abc("playerglobal_avm2.abc", &abc);
    // PORTING.md §5.5: 474 classes and 40 metadata entries.
    assert_eq!(c.instances, 474);
    assert_eq!(c.metadata, 40);
    assert!(c.opcodes > 0 && c.targets > 0 && c.traits > 0);
}

#[test]
fn decodes_every_asc_test_swf() {
    let mut targets = Vec::new();
    asc_targets(&ruffle_root().join("tests/tests/swfs"), &mut targets);
    assert!(
        targets.len() >= 166,
        "found only {} Asc compilations",
        targets.len()
    );
    let mut abc_count = 0;
    for swf_path in targets {
        let bytes =
            std::fs::read(&swf_path).unwrap_or_else(|e| panic!("{}: {e}", swf_path.display()));
        for (n, abc) in abcs_of_swf(&bytes).into_iter().enumerate() {
            check_abc(&format!("{}#{n}", swf_path.display()), &abc);
            abc_count += 1;
        }
    }
    assert!(abc_count >= 166, "decoded only {abc_count} ABCs");
}
