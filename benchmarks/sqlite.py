"""Benchmark local da CLI. Apenas bancos temporários e biblioteca padrão."""
import argparse
import ctypes
import json
import os
from pathlib import Path
import shutil
import sqlite3
import statistics
import subprocess
import tempfile
import time


def peak_mib(proc):
    if os.name != "nt":
        return None
    # PROCESS_MEMORY_COUNTERS: cb, PageFaultCount, PeakWorkingSetSize...
    counters = (ctypes.c_size_t * 12)()
    if not ctypes.windll.psapi.GetProcessMemoryInfo(
        ctypes.c_void_p(int(proc._handle)), counters, ctypes.sizeof(counters)
    ):
        return None
    return round(counters[8 // ctypes.sizeof(ctypes.c_size_t)] / 1048576, 2)


def execute(exe, db, args, days=0, cap=0, discard=False):
    env = dict(os.environ, SENTINEL_DB=str(db), SENTINEL_RETENTION_DAYS=str(days),
               SENTINEL_MAX_EVENTS=str(cap))
    start = time.perf_counter()
    with subprocess.Popen([exe, *args], env=env, stdout=subprocess.DEVNULL if discard
                          else subprocess.PIPE) as proc:
        output, _ = proc.communicate(timeout=300)
        ms = (time.perf_counter() - start) * 1000
        peak = peak_mib(proc)
        if proc.returncode:
            raise RuntimeError(args)
    return ms, peak, None if discard else json.loads(output)


def populate(path, n):
    db = sqlite3.connect(path)
    db.execute("DELETE FROM events")
    db.execute("""WITH RECURSIVE seq(x) AS (
        VALUES(1) UNION ALL SELECT x+1 FROM seq WHERE x < ?
    ) INSERT INTO events SELECT x, unixepoch() - CASE WHEN x<=? THEN 172800 ELSE 0 END,
       'changed','7@192.0.2.0/24',printf('host-%d',x%1000),'192.0.2.9','reachable'
       FROM seq""", (n, n // 2))
    db.commit()
    db.close()


def report(label, samples):
    print(label, "ms", [round(s[0], 1) for s in samples],
          "median", round(statistics.median(s[0] for s in samples), 1),
          "peak_MiB", [s[1] for s in samples], flush=True)


def bench(opts, root):
    seed, work = root / "seed.db", root / "work.db"
    execute(opts.exe, seed, ["events"])
    populate(seed, 100000)
    report("events-100k", [execute(opts.exe, seed, ["events"], discard=True)
                           for _ in range(opts.repeat)])
    populate(seed, 1000000)
    if not opts.legacy:
        for cursor in (1000001, 1001):
            samples = [execute(opts.exe, seed, ["events", "--limit", "100",
                       "--before", str(cursor)]) for _ in range(opts.repeat)]
            for _, _, rows in samples:
                assert [r["id"] for r in rows] == list(range(cursor-1, cursor-101, -1))
            report(f"page-{cursor}", samples)
    for label, days, cap, keep in [
        ("count", 0, 100000, 100000), ("age", 1, 0, 500000),
        ("both", 1, 100000, 100000), ("noop", 0, 1000000, 1000000)
    ]:
        samples = []
        for _ in range(opts.repeat):
            shutil.copyfile(seed, work)
            result = execute(opts.exe, work, ["prune"], days, cap)
            assert result[2]["events_removed"] == 1000000 - keep
            db = sqlite3.connect(work)
            assert db.execute("SELECT count(*),min(id),max(id) FROM events").fetchone() == (
                keep, 1000001-keep, 1000000)
            assert db.execute("PRAGMA quick_check").fetchone() == ("ok",)
            db.close()
            samples.append(result)
        report(label, samples)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("exe", type=Path)
    parser.add_argument("--legacy", action="store_true")
    parser.add_argument("--repeat", type=int, default=3)
    options = parser.parse_args()
    options.exe = options.exe.resolve()
    with tempfile.TemporaryDirectory() as directory:
        bench(options, Path(directory))
