#!/usr/bin/env python3
"""bench_vs_jar.py: asc-rs vs asc.jar (Java) on the same jobs, same arguments, interleaved runs.

Measures per job and compiler: wall time (median/min of N runs), CPU time (user+sys, median), peak RSS
(median), and whether the outputs are byte-identical between the compilers. Needs `java` on PATH (only for
this benchmark; nothing else in the tree runs Java), the release `asc` binary and playerglobal_import.abc.
Java is measured twice: default JVM flags, and tuned for short runs (C1 only, serial GC).

usage: bench_vs_jar.py --asc PATH --jar PATH --import ABC [--runs N] [--corpus-runs N] [--out FILE.json]
"""
import argparse, json, os, shutil, statistics, subprocess, tempfile, time, tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]  # ruffle checkout
GLACIER = Path.home() / "Code/rust/glacier"
BENCH3 = Path.home() / "Code/rust/avm1-bench-records/bench3"


def run(cmd, cwd):
    """Runs cmd in cwd; returns (wall_s, cpu_s, maxrss_kib, returncode)."""
    t0 = time.perf_counter()
    p = subprocess.Popen(cmd, cwd=cwd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    _, status, ru = os.wait4(p.pid, 0)
    wall = time.perf_counter() - t0
    return wall, ru.ru_utime + ru.ru_stime, ru.ru_maxrss, os.waitstatus_to_exitcode(status)


def compilers(args):
    def java(flags):
        def mk(mode, a):
            cls = "macromedia.asc.embedding." + ("ScriptCompiler" if mode == "script" else "Main")
            return ["java"] + flags + ["-cp", args.jar, cls] + a
        return mk
    return {
        "asc-rs": lambda mode, a: [args.asc] + (["--script-compiler"] if mode == "script" else []) + a,
        "java": java([]),
        "java-tuned": java(["-XX:TieredStopAtLevel=1", "-XX:+UseSerialGC"]),
    }


def asc_tests():
    """Every Asc compilation in Ruffle's SWF tests, with the framework's arguments (tests/framework/src/compiler/asc.rs)."""
    out = []
    for toml in sorted((ROOT / "tests/tests/swfs").rglob("test.toml")):
        text = toml.read_text()
        try:
            cfg = tomllib.loads(text)
        except tomllib.TOMLDecodeError:
            # A few AVM1 tests use TOML 1.1 multi-line inline tables, which Python's tomllib rejects.
            if '"Asc"' in text:
                raise
            continue
        for c in cfg.get("compilers", []):
            if c.get("type") != "Asc":
                continue
            cls = c["class"]
            a = ["-AS3", "-md", "-import", "{IMPORT}"]
            if c.get("optimize", True):
                a.append("-optimize")
            if c.get("debug", False):
                a.append("-d")
            for s in c["scripts"]:
                if s != cls + ".as":
                    a += ["-in", s]
            a.append(cls + ".as")
            out.append((toml.parent, a, cls + ".abc"))
    return out


def jobs():
    """(name, mode, source dir, args, outputs). Args may contain {IMPORT} and {OUT}."""
    j = []
    hello = ROOT / "tests/tests/swfs/avm2/uncaught_error_basic"
    j.append(("hello (avm2/uncaught_error_basic)", "main", hello, ["-AS3", "-md", "-import", "{IMPORT}", "-optimize", "Test.as"], ["Test.abc"]))
    for f in sorted(BENCH3.glob("*.as")):
        j.append((f"bench3/{f.stem}", "main", BENCH3, ["-md", "-import", "{IMPORT}", f.name], [f.stem + ".abc"]))
    launcher = GLACIER / "launcher"
    j.append(("glacier Launcher (-swf, 3 files)", "main", launcher, ["-AS3", "-strict", "-import", "{IMPORT}", "-in", "AddServerForm.as", "-in", "LoadingCover.as", "-swf", "Launcher,950,600,30", "Launcher.as"], ["Launcher.swf"]))
    ui_in = "Pieces Frames Console Buddies BuddyPanel Slider Search SettingsTabs Level PopupMenu InputLock BestTip FriendImages Notice".split()
    j.append(("glacier Ui (-swf, 15 files)", "main", launcher, ["-AS3", "-strict", "-import", "{IMPORT}"] + sum([["-in", s + ".as"] for s in ui_in], []) + ["-swf", "Ui,760,480,30", "Ui.as"], ["Ui.swf"]))
    g = ROOT / "core/src/avm2/globals"
    j.append(("playerglobal (486 files, 22.6k lines)", "script", g, ["-optimize", "-builtin", "-apiversioning", "-version", "9", "-outdir", "{OUT}", "-out", "playerglobal_avm2", "Toplevel.as", "globals.as"], ["playerglobal_avm2.abc"]))
    return j


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--asc", required=True)
    ap.add_argument("--jar", required=True)
    ap.add_argument("--import", dest="imp", required=True)
    ap.add_argument("--runs", type=int, default=7)
    ap.add_argument("--corpus-runs", type=int, default=3)
    ap.add_argument("--out", default="bench_vs_jar.json")
    args = ap.parse_args()
    comp = compilers(args)
    cpu = next(l.split(":", 1)[1].strip() for l in open("/proc/cpuinfo") if l.startswith("model name"))
    results = {"env": {
        "date": time.strftime("%Y-%m-%d %H:%M"), "cpu": cpu, "nproc": os.cpu_count(),
        "java": subprocess.run(["java", "-version"], capture_output=True, text=True).stderr.splitlines()[0],
        "asc_rs": subprocess.run(["git", "-C", str(ROOT), "log", "-1", "--format=%h %s"], capture_output=True, text=True).stdout.strip(),
        "loadavg_start": open("/proc/loadavg").read().split()[:3], "runs": args.runs, "corpus_runs": args.corpus_runs},
        "jobs": [], "corpus": {}}
    tmp = Path(tempfile.mkdtemp(prefix="ascbench-"))
    for name, mode, src, a, outs in jobs():
        row = {"job": name}
        work, samples = {}, {}
        for c in comp:
            w = tmp / c / name.replace("/", "_").replace(" ", "_")
            shutil.copytree(src, w, ignore=shutil.ignore_patterns("*.swf", "*.abc", "target"))
            (w / "_out").mkdir()
            work[c], samples[c] = w, {"wall": [], "cpu": [], "rss": [], "rc": []}
        for _ in range(args.runs):  # interleaved: one run of each compiler per round
            for c, mk in comp.items():
                cmd = mk(mode, [x.replace("{IMPORT}", args.imp).replace("{OUT}", str(work[c] / "_out")) for x in a])
                wall, cpu_s, rss, rc = run(cmd, work[c])
                for k, v in (("wall", wall), ("cpu", cpu_s), ("rss", rss), ("rc", rc)):
                    samples[c][k].append(v)
        produced = {}
        for c in comp:
            data = b""
            for o in outs:
                p = (work[c] / "_out" / o) if mode == "script" else (work[c] / o)
                data += p.read_bytes() if p.exists() else b"<missing>"
            produced[c] = data
            s = samples[c]
            row[c] = {"wall_median": statistics.median(s["wall"]), "wall_min": min(s["wall"]),
                      "cpu_median": statistics.median(s["cpu"]), "rss_kib_median": statistics.median(s["rss"]),
                      "ok": all(x == 0 for x in s["rc"])}
        row["identical"] = produced["asc-rs"] == produced["java"] == produced["java-tuned"] and b"<missing>" not in produced["asc-rs"]
        row["output_bytes"] = len(produced["asc-rs"])
        results["jobs"].append(row)
        print(f"{name:40s} rs {row['asc-rs']['wall_median']*1000:8.1f} ms  java {row['java']['wall_median']*1000:8.1f} ms  "
              f"tuned {row['java-tuned']['wall_median']*1000:8.1f} ms  identical={row['identical']}", flush=True)
    # Whole Ruffle test corpus: every Asc compilation once, sequentially, per compiler.
    tests = asc_tests()
    corpus_out = {}
    for c, mk in comp.items():
        walls, cpus, peak, fails, outs = [], [], 0, 0, {}
        for _ in range(args.corpus_runs):
            wall_sum = cpu_sum = 0.0
            for i, (d, a, o) in enumerate(tests):
                w = tmp / ("corpus_" + c) / str(i)
                if not w.exists():
                    shutil.copytree(d, w, ignore=shutil.ignore_patterns("*.swf", "*.abc", "*.png"))
                wall, cpu_s, rss, rc = run(mk("main", [x.replace("{IMPORT}", args.imp) for x in a]), w)
                wall_sum += wall; cpu_sum += cpu_s; peak = max(peak, rss); fails += rc != 0
                outs[i] = (w / o).read_bytes() if (w / o).exists() else b"<missing>"
            walls.append(wall_sum); cpus.append(cpu_sum)
        corpus_out[c] = outs
        results["corpus"][c] = {"items": len(tests), "wall_median": statistics.median(walls), "cpu_median": statistics.median(cpus),
                                "peak_rss_kib": peak, "failed_runs": fails}
        print(f"corpus ({len(tests)} compilations) {c:10s} {statistics.median(walls):8.2f} s wall, {statistics.median(cpus):8.2f} s cpu", flush=True)
    rs, jv = corpus_out["asc-rs"], corpus_out["java"]
    results["corpus"]["identical_items"] = sum(1 for i in rs if rs[i] == jv.get(i) and rs[i] != b"<missing>")
    results["env"]["loadavg_end"] = open("/proc/loadavg").read().split()[:3]
    shutil.rmtree(tmp, ignore_errors=True)
    Path(args.out).write_text(json.dumps(results, indent=1))
    print("written", args.out)


if __name__ == "__main__":
    main()
