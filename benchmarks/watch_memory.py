"""Perfil isolado do processo watch em Windows, com cargas repetidas."""
import argparse
import csv
import ctypes as ct
import json
import os
from pathlib import Path
import sqlite3
import statistics
import subprocess
import tempfile
import time

from soak import memory
from api_mixed import snapshot
from sqlite import populate


def handles(proc):
    value = ct.c_uint32()
    if not ct.windll.kernel32.GetProcessHandleCount(ct.c_void_p(int(proc._handle)), ct.byref(value)):
        raise ct.WinError()
    return value.value


def frame(size, down):
    state = "Unreachable" if down else "Reachable"
    return json.dumps({
        "interfaces": [{"id": 7, "name": "lab", "ip": "198.18.255.254", "prefix": 16}],
        "neighbors": {"7": [{"ip": f"198.18.{i//250}.{i%250+1}", "state": state,
                             "mac": f"02:00:00:00:{i//256:02X}:{i%256:02X}",
                             "hostname": f"node-{i}.lab"} for i in range(size)]}
    }, separators=(",", ":"))


def run(exe, root, writer, small, large, steady):
    fixture = root/"frames.jsonl"
    db = Path(str(fixture)+".db")
    if steady:
        frames = {(1000, down): snapshot("Unreachable" if down else "Reachable")
                  for down in (False, True)}
        phases = [(1000, 200)] * 6
    else:
        frames = {(s, down): frame(s, down) for s in (1000, 10000) for down in (False, True)}
        phases = [(1000, small), (10000, large)]*3 + [(1000, small)]
    inventory = max(size for size, _ in phases)
    env = dict(os.environ, SENTINEL_INTERVAL="1", SENTINEL_MAX_EVENTS="250000",
               SENTINEL_RETENTION_DAYS="0", SENTINEL_WAL_PAGES="384", SENTINEL_WAL_LIMIT_MIB="2")
    fixture.write_text(frames[inventory, False], encoding="utf8")
    subprocess.run([exe, "--simulate", fixture, "discover", "7"], check=True,
                   capture_output=True, env=env, timeout=45)
    populate(db, 250000)
    # Inventário constante. Blocos pares sempre terminam em Reachable.
    with fixture.open("w", encoding="utf8") as out:
        for size, length in phases:
            for i in range(length):
                print(frames[size, i % 2 == 0], file=out)
        print(frames[1000, True], file=out)
    proc = subprocess.Popen([exe, "--simulate", fixture, "watch", "7"], env=env,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    start = time.perf_counter()
    count = 0
    added = 0
    try:
        for phase, (size, length) in enumerate(phases, 1):
            private_samples = []
            for _ in range(length):
                assert json.loads(proc.stdout.readline())["observations"] == size
                assert json.loads(proc.stdout.readline())["events_removed"] == size
                count += 1
                added += size
                time.sleep(.15)
                rss, private, peak = memory(proc)
                writer.writerow([exe.name, phase, count, size, round(time.perf_counter()-start, 3),
                                 rss, private, peak, handles(proc)])
                private_samples.append(private)
            print(exe.name, phase, count, "private median MiB",
                  round(statistics.median(private_samples)/1048576, 3), "peak RSS MiB",
                  round(peak/1048576, 3), "handles", handles(proc), flush=True)
        assert json.loads(proc.stdout.readline())["observations"] == 1000
        assert json.loads(proc.stdout.readline())["events_removed"] == 1000
        assert proc.wait(timeout=30) == 0
    finally:
        if proc.poll() is None:
            proc.terminate()
            proc.wait(timeout=10)
        proc.stdout.close()
    sql = sqlite3.connect(db)
    try:
        assert sql.execute("PRAGMA integrity_check").fetchone() == ("ok",)
        assert sql.execute("SELECT count(*),max(id),min(id) FROM events").fetchone() == (
            250000, 250000+added+1000, added+1001)
        assert sql.execute("SELECT count(*),sum(status='unreachable') FROM devices").fetchone() == (
            inventory, 1000)
    finally:
        sql.close()
    print("integrity OK", count+1, "cycles", round(time.perf_counter()-start, 2), "seconds", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("exe", type=Path)
    parser.add_argument("csv", type=Path)
    parser.add_argument("--small", type=int, default=40)
    parser.add_argument("--large", type=int, default=10)
    parser.add_argument("--steady", action="store_true")
    args = parser.parse_args()
    if not __debug__ or os.name != "nt" or any(n < 2 or n % 2 for n in (args.small, args.large)):
        parser.error("Windows, Python sem -O e blocos pares positivos são necessários")
    with tempfile.TemporaryDirectory() as tmp, args.csv.open("x", newline="", buffering=1) as f:
        writer = csv.writer(f)
        writer.writerow(["binary", "block", "cycle", "neighbors", "seconds",
                         "rss_bytes", "private_bytes", "peak_rss_bytes", "handles"])
        run(args.exe.resolve(), Path(tmp), writer, args.small, args.large, args.steady)

