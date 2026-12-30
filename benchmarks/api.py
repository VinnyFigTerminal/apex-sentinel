"""Benchmark HTTP local de páginas sintéticas. Execute sem python -O."""
import argparse
from contextlib import contextmanager
from concurrent.futures import ThreadPoolExecutor
import http.client
import json
import math
import os
from pathlib import Path
import socket
import sqlite3
import statistics
import subprocess
import tempfile
import threading
import time

from sqlite import execute, populate

HOST = "127.0.0.1"
N = 250000


def get(conn, url, status=200):
    conn.request("GET", url)
    response = conn.getresponse()
    body = response.read()
    if response.status != status:
        raise RuntimeError((url, response.status, body[:200]))
    return body


def verify(port, db):
    # Conferir os corpos completos antes da carga e comparar os bytes durante o teste.
    expected = {}
    conn = http.client.HTTPConnection(HOST, port, timeout=20)
    sql = sqlite3.connect(db)
    sql.row_factory = sqlite3.Row
    try:
        assert json.loads(get(conn, "/devices")) == []
        tail = json.loads(get(conn, "/events?before=10"))
        assert [row["id"] for row in tail] == list(range(9, 0, -1))
        assert json.loads(get(conn, "/events?limit=1"))[0]["id"] == N
        for url in ("/events?limit=0", "/events?limit=10001", "/events?before=-1",
                    "/events?limit=2&limit=3", "/events?bad=1"):
            get(conn, url, 400)
        for count in (100, 1000, 2000, 10000):
            for cursor in (N+1, N//2, 10001, 1):
                url = f"/events?limit={count}&before={cursor}"
                body = get(conn, url)
                rows = sql.execute("SELECT * FROM events WHERE id < ? ORDER BY id DESC LIMIT ?",
                                   (cursor, count))
                assert json.loads(body) == [dict(r) for r in rows]
                expected[count, cursor] = (url, body)
    finally:
        conn.close()
        sql.close()
    return expected


def load(port, expected, clients, mixed, rounds, size):
    gate = threading.Barrier(clients, timeout=30)

    def worker(i):
        conn = http.client.HTTPConnection(HOST, port, timeout=30)
        count = 2000 if mixed and i == 0 else size
        samples = []
        try:
            cases = [expected[count, cursor] for cursor in (N+1, N//2, 10001)]
            for path, body in cases:
                assert get(conn, path) == body
            gate.wait()
            start = time.perf_counter()
            for j in range(rounds):
                path, body = cases[(i+j) % len(cases)]
                before = time.perf_counter()
                result = get(conn, path)
                samples.append(1000 * (time.perf_counter()-before))
                if result != body:
                    raise RuntimeError(f"Resposta divergente em {path}")
            return start, time.perf_counter(), samples
        finally:
            conn.close()

    with ThreadPoolExecutor(max_workers=clients) as pool:
        data = list(pool.map(worker, range(clients)))
    duration = max(d[1] for d in data) - min(d[0] for d in data)
    small = sorted(t for d in data[int(mixed):] for t in d[2])
    return dict(clients=clients, mixed=mixed, size=size, requests=clients*rounds,
                req_s=round(clients*rounds/duration, 1),
                p50=round(statistics.median(small), 3),
                p95=round(small[math.ceil(.95*len(small))-1], 3))


@contextmanager
def server(exe, db, connections=None, *, with_process=False):
    with socket.socket() as sock:
        sock.bind((HOST, 0))
        port = sock.getsockname()[1]
    env = dict(os.environ, SENTINEL_DB=str(db), SENTINEL_PORT=str(port))
    env.pop("SENTINEL_API_CONNECTIONS", None)
    if connections:
        env["SENTINEL_API_CONNECTIONS"] = str(connections)
    proc = subprocess.Popen([exe, "serve"], env=env, stderr=subprocess.PIPE)
    try:
        line = proc.stderr.readline()
        if json.loads(line).get("listen") != f"{HOST}:{port}":
            raise RuntimeError(line)
        yield (port, proc) if with_process else port
    finally:
        if proc.poll() is None:
            proc.terminate()
        proc.wait(timeout=10)
        proc.stderr.close()


def run(exe, db, opts):
    with server(exe, db, opts.connections) as port:
        expected = verify(port, db)
        for clients, mixed, size in [(1, False, 100), (8, False, 100), (16, False, 100),
                                     (8, False, 1000), (8, True, 100)]:
            row = load(port, expected, clients, mixed, opts.rounds, size)
            print(json.dumps(dict(binary=exe.name, **row)), flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("exe", type=Path, nargs="+")
    parser.add_argument("--repeat", type=int, default=3)
    parser.add_argument("--rounds", type=int, default=60)
    parser.add_argument("--connections", type=int)
    options = parser.parse_args()
    if not __debug__ or min(options.rounds, options.repeat) < 1:
        parser.error("use repetições positivas e Python sem -O")
    binaries = [p.resolve() for p in options.exe]
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp)/"api.db"
        execute(binaries[0], path, ["events"])
        populate(path, N)
        for rep in range(options.repeat):
            for binary in (binaries if rep % 2 == 0 else reversed(binaries)):
                run(binary, path, options)
        db = sqlite3.connect(path)
        assert db.execute("PRAGMA integrity_check").fetchone() == ("ok",)
        assert db.execute("SELECT count(*) FROM events").fetchone() == (N,)
        db.close()




