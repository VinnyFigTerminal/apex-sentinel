"""Carga HTTP com discover sintético e prune concorrentes. Apenas loopback."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import http.client
import json
import math
import os
from pathlib import Path
import sqlite3
import statistics
import subprocess
import tempfile
import threading
import time

from api import HOST, N, get, server
from sqlite import execute, populate

SIZE = 1000
KEEP = N // 2
IPS = [f"198.18.{i // 250}.{i % 250 + 1}" for i in range(SIZE)]
CLIENTS = 8


def snapshot(state):
    return json.dumps({
        "interfaces": [{"id": 7, "name": "lab", "ip": "198.18.255.1", "prefix": 16}],
        "neighbors": {"7": [{"ip": ip, "state": state} for ip in IPS]}
    })


def check_page(url, body):
    rows = json.loads(body)
    if url == "/devices":
        assert len(rows) == SIZE and {r["ip"] for r in rows} == set(IPS)
        assert len({r["status"] for r in rows}) == 1
        assert rows[0]["status"] in ("reachable", "unreachable")
        assert all(r["last_seen"] >= r["first_seen"] for r in rows)
        return
    ids = [r["id"] for r in rows]
    if "before" in url:
        assert ids == [] or ids == list(range(10000, 9900, -1))
    else:
        assert len(ids) == 100 and ids == list(range(ids[0], ids[0]-100, -1))
        assert N <= ids[0] <= N+4*SIZE and (ids[0]-N) % SIZE == 0
        assert rows[0]["status"] == ("reachable" if (ids[0]-N)//SIZE % 2 == 0 else "unreachable")
        assert len({r["status"] for r in rows}) == 1


def percentile(samples):
    return round(sorted(samples)[math.ceil(.95*len(samples))-1], 3)


def trial(exe, root):
    fixture = root / "lab.jsonl"
    db = Path(str(fixture)+".db")
    env = dict(os.environ, SENTINEL_DB=str(db), SENTINEL_MAX_EVENTS="0",
               SENTINEL_RETENTION_DAYS="0")
    discover = [exe, "--simulate", fixture, "discover", "7"]
    fixture.write_text(snapshot("Reachable"), encoding="utf8")
    subprocess.run(discover, env=env, check=True, capture_output=True, timeout=30)
    populate(db, N)
    gate = threading.Barrier(CLIENTS+2, timeout=30)
    done = threading.Event()

    def reader(i):
        url = ("/devices" if i == 0 else "/events?limit=100&before=10001"
               if i == 1 else "/events?limit=100")
        conn = http.client.HTTPConnection(HOST, port, timeout=30)
        samples = []
        try:
            last = get(conn, url)
            check_page(url, last)
            gate.wait()
            start = time.perf_counter()
            while not done.is_set():
                t = time.perf_counter()
                body = get(conn, url)
                samples.append(1000*(time.perf_counter()-t))
                if body != last:
                    check_page(url, body)
                    last = body
            assert samples
            return start, time.perf_counter(), samples
        except Exception:
            gate.abort()
            raise
        finally:
            conn.close()

    def prune():
        gate.wait()
        t = time.perf_counter()
        _, _, result = execute(exe, db, ["prune"], days=1)
        assert result["events_removed"] == KEEP
        return t, time.perf_counter()

    with server(exe, db) as port, ThreadPoolExecutor(CLIENTS+1) as pool:
        readers = [pool.submit(reader, i) for i in range(CLIENTS)]
        cleanup = pool.submit(prune)
        writes = []
        try:
            gate.wait()
            begin=time.perf_counter()
            for i in range(4):
                fixture.write_text(snapshot(("Unreachable", "Reachable")[i % 2]), encoding="utf8")
                if i == 1:
                    prune_start, prune_end = cleanup.result(timeout=60)
                    prune_ms = round(1000*(prune_end-prune_start), 1)
                    pair_ms = round(1000*(max(prune_end, write_end)-min(prune_start, write_start)), 1)
                    assert max(write_start, prune_start) < min(write_end, prune_end)
                    env["SENTINEL_MAX_EVENTS"] = str(KEEP)
                t = time.perf_counter()
                out = subprocess.run(discover, env=env, capture_output=True, timeout=30, check=True)
                end=time.perf_counter()
                if not i:
                    write_start, write_end = t, end
                writes.append(round(1000*(end-t), 1))
                assert json.loads(out.stdout)["observations"] == SIZE
                if i:
                    assert json.loads(out.stderr)["events_removed"] == SIZE * (2 if i == 1 else 1)
        finally:
            done.set()
        data = [job.result() for job in readers]
        conn = http.client.HTTPConnection(HOST, port, timeout=30)
        try:
            assert not json.loads(get(conn, "/events?limit=100&before=10001"))
            assert json.loads(get(conn, "/events?limit=1"))[0]["id"] == N+4*SIZE
            assert all(r["status"] == "reachable" for r in json.loads(get(conn, "/devices")))
        finally:
            conn.close()
    sql = sqlite3.connect(db)
    try:
        assert sql.execute("PRAGMA integrity_check").fetchone() == ("ok",)
        assert sql.execute("SELECT count(*), min(id), max(id) FROM events").fetchone() == (
            KEEP, N+4*SIZE-KEEP+1, N+4*SIZE)
        assert sql.execute("SELECT count(*) FROM devices WHERE status='reachable'").fetchone() == (SIZE,)
        assert sql.execute("SELECT count(*) FROM events WHERE id>? AND kind='changed'", (N,)).fetchone() == (4*SIZE,)
    finally:
        sql.close()
    elapsed = max(r[1] for r in data)-min(r[0] for r in data)
    pages = [t for r in data[2:] for t in r[2]]
    total = sum(len(r[2]) for r in data)
    print(json.dumps(dict(binary=exe.name, requests=total, req_s=round(total/elapsed, 1),
                          latest_p95=percentile(pages), devices_p95=percentile(data[0][2]),
                          total_ms=round(1000*(end-begin),1), pair_ms=pair_ms,
                          prune_ms=prune_ms, first_ms=writes[0],
                          retained_write_ms=statistics.median(writes[1:]))), flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("exe", nargs="+", type=Path)
    parser.add_argument("--repeat", type=int, default=5)
    opts = parser.parse_args()
    if not __debug__ or opts.repeat < 1:
        parser.error("Use Python sem -O e repeat positivo")
    for n in range(opts.repeat):
        for path in (opts.exe if n % 2 == 0 else reversed(opts.exe)):
            with tempfile.TemporaryDirectory() as tmp:
                trial(path.resolve(), Path(tmp))

