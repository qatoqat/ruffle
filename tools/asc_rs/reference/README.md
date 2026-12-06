# asc.jar reference files

asc-rs replaced `asc.jar` (Java) everywhere in the build and the tests. These files from the Java
era stay as oracles for asc-rs development only; nothing in the build reads them and nothing runs
Java.

- `asc.jar`: the asc 1.0 build Ruffle used (formerly `tools/asc/asc.jar`). `scripts/jar_dump.py`
  and `scripts/hello_path.py` read its class files (no JVM).
- `playerglobal_avm2.abc`: asc.jar's raw ABC of `core/src/avm2/globals/` (formerly
  `core/playerglobal_cache/`), compiled as `core/build_playerglobal` does.
  `playerglobal_avm2.key` is the FNV-1a key of the sources it was compiled from; while it matches,
  `asc-corpus` uses the ABC as the playerglobal reference. (The key covers every file under
  `core/src/avm2/globals/`; it was recomputed once, when that directory's `README.md`, which asc
  does not read, dropped its Java requirement.) The corpus also imports it for the
  Ruffle test items, and the `asc_abc`/`asc_sema` tests read it.

The Ruffle tests' committed SWFs are the other references: `source_sha256` in a `test.toml`
records the sources asc.jar built the SWF from (see `tests/README.md`).
