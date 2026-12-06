# swfasm 0.2.0, vendored for Ruffle

This is [swfasm](https://github.com/kjarosh/swfasm) 0.2.0 (crates.io; git commit
`f2b543e922c5`), used by Ruffle's test framework through `[patch.crates-io]` in the
workspace `Cargo.toml`. Upstream, `Asc(...)` data runs `asc.jar` with Java. Here it runs asc-rs
(`tools/asc_rs`, Ruffle's Rust port of asc 1.0), in-process, with the same command line
(`-AS3 -md -import <playerglobal> [-optimize] [-d] [-in <script>]... <main>`). asc-rs output is
byte-identical to asc.jar's, so the SWFs are unchanged. Nothing here needs Java.

The patch, against the crates.io package:
- `src/asc.rs`: `compile` hands the scripts and the playerglobal to `asc_compiler::compile` in a
  `MemLoader`, instead of writing them to a temporary directory and running
  `java -classpath asc.jar macromedia.asc.embedding.Main`. `AscConfig` loses its `jar` field
  (`AscConfig { playerglobal }`), and `AscConfig::vendored` includes only the playerglobal.
- `Cargo.toml`: written from the package's normalized manifest; the `asc` feature depends on
  `asc_compiler` instead of `tempfile`; `publish = false`.
- `tests/compile.rs`: `vendored_asc()` without the jar.
- Left out: `vendor/asc/asc.jar`, the `examples/` directory and its test (`tests/examples.rs`),
  `Cargo.lock`, the CLI (not part of the package).

Everything else is the package as published. To update swfasm, take the new release and apply
the same change to `src/asc.rs`. A `native-asc` feature upstream would make this vendoring
unnecessary (tools/asc_rs/DESIGN.md §7).
