"""Mede o WAL sem executar checkpoints de diagnóstico ou modificar bancos existentes."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import http.client
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import tempfile
import threading
import time

from api import HOST, N, get, server
from api_mixed import SIZE, snapshot, percentile
from sqlite import populate


def validate(body, devices):
    rows = json.loads(body)
    assert len(rows) == (SIZE if devices else 100)
    assert len({r["status"] for r in rows}) == 1
    if devices:
        assert len({r["ip"] for r in rows}) == SIZE
    else:
        head = rows[0]["id"]
        assert head >= N and (head-N) % SIZE == 0
        assert [r["id"] for r in rows] == list(range(head, head-100, -1))
        assert rows[0]["status"] == ("unreachable" if (head-N)//SIZE % 2 else "reachable")


def reader(port, devices, stop):
    conn = http.client.HTTPConnection(HOST, port, timeout=15)
    route = "/devices" if devices else "/events?limit=100"
    previous = None
    samples = []
    try:
        while not stop.is_set():
            start = time.perf_counter()
            body = get(conn, route)
            samples.append(1000 * (time.perf_counter()-start))
            if body != previous:
                validate(body, devices)
                previous = body
            stop.wait(0.05)
        return samples
    finally:
        conn.close()


def monitor(exe, root, cycles):
    fixture = root / "long.jsonl"
    db = Path(str(fixture) + ".db")
    wal = Path(str(db) + "-wal")
    env = dict(os.environ, SENTINEL_DB=str(db), SENTINEL_INTERVAL="1",
               SENTINEL_MAX_EVENTS=str(N), SENTINEL_RETENTION_DAYS="0")
    for name in ("SENTINEL_WAL_PAGES", "SENTINEL_WAL_LIMIT_MIB"):
        env.pop(name, None)
    states = [snapshot(s) for s in ("Reachable", "Unreachable")]
    fixture.write_text(states[0], encoding="utf8")
    subprocess.run([exe, "--simulate", fixture, "discover", "7"], env=env,
                   capture_output=True, timeout=30, check=True)
    populate(db, N)
    with fixture.open("w", encoding="utf8") as f:
        for i in range(1, 3*cycles+1):
            print(states[i % 2], file=f)
    stop = threading.Event()
    with server(exe, db) as port, ThreadPoolExecutor(4) as pool:
        pin = sqlite3.connect(db)
        assert pin.execute("PRAGMA journal_mode").fetchone()[0] == "wal"
        page = pin.execute("PRAGMA page_size").fetchone()[0]
        readers = [pool.submit(reader, port, i == 0, stop) for i in range(4)]
        proc = subprocess.Popen([exe, "--simulate", fixture, "watch", "7"],
                                stdout=subprocess.PIPE, stderr=subprocess.STDOUT, env=env)
        start = time.perf_counter()
        previous = start
        try:
            for phase in ("normal", "pinned", "recovery"):
                if phase == "pinned":
                    pin.execute("BEGIN")
                    head = pin.execute("SELECT max(id) FROM events").fetchone()[0]
                    assert head == N+cycles*SIZE
                sizes, intervals = [], []
                for i in range(cycles):
                    for job in readers:
                        if job.done():
                            job.result()
                    report = json.loads(proc.stdout.readline())
                    assert report.get("observations") == SIZE, report
                    removed = json.loads(proc.stdout.readline())
                    assert removed.get("events_removed") == SIZE, removed
                    now = time.perf_counter()
                    intervals.append(1000*(now-previous))
                    previous = now
                    sizes.append(wal.stat().st_size)
                    if (i+1) % 20 == 0 or i+1 == cycles:
                        print(json.dumps(dict(phase=phase, cycle=i+1, page_bytes=page,
                                              elapsed_s=round(now-start, 2), wal_bytes=sizes[-1],
                                              peak_bytes=max(sizes), min_bytes=min(sizes),
                                              p95_interval_ms=percentile(intervals))), flush=True)
                if phase == "pinned":
                    assert pin.execute("SELECT max(id) FROM events").fetchone()[0] == head
                    pin.commit()
            assert proc.wait(timeout=15) == 0
        finally:
            stop.set()
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=10)
            proc.stdout.close()
            pin.close()
        samples = [job.result() for job in readers]
        print(json.dumps(dict(requests=sum(map(len, samples)), devices_p95=percentile(samples[0]),
                              events_p95=percentile(sum(samples[1:], [])))), flush=True)
    sql = sqlite3.connect(db)
    try:
        last = N + 3*cycles*SIZE
        assert sql.execute("PRAGMA integrity_check").fetchone() == ("ok",)
        assert sql.execute("SELECT count(*), min(id), max(id) FROM events").fetchone() == (
            N, last-N+1, last)
        state = "unreachable" if cycles % 2 else "reachable"
        assert sql.execute("SELECT count(*),min(status),max(status) FROM devices").fetchone() == (
            SIZE, state, state)
    finally:
        sql.close()
    print("integrity OK", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("exe", type=Path)
    parser.add_argument("--cycles", type=int, default=60, help="ciclos por fase")
    opts = parser.parse_args()
    if not __debug__ or opts.cycles < 1:
        parser.error("use ciclos positivos e Python sem -O")
    with tempfile.TemporaryDirectory() as tmp:
        monitor(opts.exe.resolve(), Path(tmp), opts.cycles)
