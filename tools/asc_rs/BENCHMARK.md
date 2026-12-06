# asc-rs vs asc.jar: benchmark record

Measured once, 2026-12-06 19:00, so nobody needs to re-derive it. Raw data: `bench_vs_jar.json` (next to this
file). Re-run: `scripts/bench_vs_jar.py` and `scripts/bench_startup.py` (they need `java` on PATH, installed only
for the run; nothing in the tree runs Java).

## Setup

| | |
|---|---|
| Machine | AMD Ryzen 5 7600X (6 cores / 12 threads), Linux 7.3, idle (load 0.8-2.2 during the run) |
| asc-rs | ruffle `55422c58c`, release build of `asc_compiler` (`asc` binary, 2.96 MB) |
| asc.jar | `tools/asc_rs/reference/asc.jar` (ASC 1.0 "build cyclone", 1.36 MB) on OpenJDK 27.0.1.1 |
| java | default JVM flags |
| java-tuned | `-XX:TieredStopAtLevel=1 -XX:+UseSerialGC` (the usual flags for short command-line JVM runs) |
| Method | same arguments and inputs for all three; runs interleaved (one of each per round); 7 rounds per job, 3 passes for the corpus; wall clock, CPU (user+sys) and peak RSS of the process via `wait4`; medians |
| Import | `playerglobal_import.abc` from Ruffle's build (292,852 bytes) |

## Output equality

Every job's output was byte-compared across the three runs: **all identical**, including all **166/166** Ruffle test
compilations, the 14 bench programs, glacier's `Launcher.swf`/`Ui.swf` (with `-swf`) and playerglobal. This is a
comparison against Java run fresh, not against stored references.

## Results

Wall time, median (ms):

| Job | asc-rs | java | java-tuned | speed-up vs java | vs java-tuned |
|---|---:|---:|---:|---:|---:|
| hello (avm2/uncaught_error_basic, 528 B ABC) | 15.9 | 113.6 | 92.9 | 7.1x | 5.8x |
| bench3, 14 programs (each; range) | 16.0-16.8 | 115.4-122.8 | 93.1-98.5 | ~7.3x | ~5.8x |
| glacier Launcher (`-swf`, 3 files, 10.8 KB) | 21.0 | 153.0 | 115.8 | 7.3x | 5.5x |
| glacier Ui (`-swf`, 15 files, 40.7 KB) | 35.0 | 225.1 | 151.4 | 6.4x | 4.3x |
| playerglobal (`-builtin -apiversioning -optimize`, 486 files, 22.6k lines, 292.9 KB ABC) | 165.6 | 620.5 | 423.6 | 3.7x | 2.6x |
| **Ruffle test corpus, 166 compilations in sequence** | **2.70 s** | **21.48 s** | **16.70 s** | **8.0x** | **6.2x** |

CPU time (user+sys) and peak memory, median:

| Job | asc-rs | java | java-tuned |
|---|---|---|---|
| hello | 16 ms, 20 MB | 328 ms, 78 MB | 153 ms, 54 MB |
| bench3 (each) | 16-17 ms, 20 MB | 327-384 ms, 77-89 MB | 154-175 ms, 54-58 MB |
| glacier Launcher | 21 ms, 20 MB | 507 ms, 89 MB | 226 ms, 60 MB |
| glacier Ui | 35 ms, 20 MB | 835 ms, 111 MB | 323 ms, 65 MB |
| playerglobal | 165 ms, 64 MB | 2,586 ms, 214 MB | 709 ms, 100 MB |
| test corpus (166, total CPU; peak) | 2.68 s, 28 MB | 66.34 s, 103 MB | 29.58 s, 63 MB |

Default Java uses several cores at once (JIT and GC threads): for the test corpus it burns 66 s of CPU in 21 s of
wall time; asc-rs is single-threaded and uses 25x less CPU.

Startup alone (`scripts/bench_startup.py`, printing usage and exiting, 9 runs):

| | wall | CPU | RSS |
|---|---:|---:|---:|
| asc-rs `--help` | 0.5 ms | 0.4 ms | 15.0 MB |
| java (asc.jar usage) | 27.0 ms | 47.8 ms | 44.8 MB |
| java-tuned | 23.1 ms | 36.2 ms | 40.6 MB |

So bare JVM startup is only ~25 ms. Most of Java's ~115 ms on a small file is loading and warming up the compiler's
~360 classes (interpreted, then JIT-compiled) on every run. Most of asc-rs's 16 ms on a small file is reading the
292 KB playerglobal import ABC; the compile itself is a few ms.

## Summary

- **Small programs (tests, bench, glacier UI): 6-7x faster** than default Java, 4-6x faster than tuned Java.
- **playerglobal (the largest job): 3.7x faster**, 2.6x vs tuned Java; here the JVM amortises its warm-up.
- **Ruffle's whole test corpus: 8x faster** (2.7 s vs 21.5 s), with 25x less CPU.
- **Memory: 2.7-5.5x less** (20 MB vs 54-111 MB on small jobs; playerglobal 64 MB vs 100-214 MB).
- **Output: byte-identical in every case**, so the compiled code runs exactly the same in Ruffle.
