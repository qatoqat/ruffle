#!/usr/bin/env python3
"""bench_startup.py ASC JAR: cost of just starting each compiler (asc-rs --help vs asc.jar's usage), 9 runs, medians."""
import os, statistics, subprocess, sys, time

asc, jar = sys.argv[1], sys.argv[2]
cmds = {
    "asc-rs --help": [asc, "--help"],
    "java Main (usage only)": ["java", "-cp", jar, "macromedia.asc.embedding.Main"],
    "java-tuned Main (usage only)": ["java", "-XX:TieredStopAtLevel=1", "-XX:+UseSerialGC", "-cp", jar, "macromedia.asc.embedding.Main"],
}
for name, cmd in cmds.items():
    wall, cpu, rss = [], [], []
    for _ in range(9):
        t = time.perf_counter()
        p = subprocess.Popen(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        _, _, ru = os.wait4(p.pid, 0)
        wall.append(time.perf_counter() - t)
        cpu.append(ru.ru_utime + ru.ru_stime)
        rss.append(ru.ru_maxrss)
    print(f"{name:30s} wall {statistics.median(wall) * 1000:6.1f} ms  cpu {statistics.median(cpu) * 1000:6.1f} ms  "
          f"rss {statistics.median(rss) / 1024:5.1f} MB")
