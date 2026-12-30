"""Carga concorrente local em processos reais. Requer Python 3.10+."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import sqlite3
import statistics
import subprocess
import tempfile
import threading
import time

from sqlite import execute, populate


def snapshot(state, size):
    return {
        "interfaces": [{"id": i, "name": f"lab-{i}", "ip": f"192.0.{i}.1",
                        "prefix": 24} for i in (2, 3)],
        "neighbors": {str(i): [{"ip": f"192.0.{i}.{x}", "state": state}
                               for x in range(2, size + 2)] for i in (2, 3)}
    }


def run_round(exe, fixture, writers, delay, size, env):
    # Uma exportação parada no pipe mantém a transação de leitura aberta.
    reader = subprocess.Popen([exe, "events"], env=env, stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE)
    gate = threading.Barrier(writers + 2, timeout=30)

    def client(idx):
        args = (["events", "--limit", "100"] if idx == 0 else
                ["--simulate", str(fixture), "discover", str(idx+1)])
        gate.wait()
        start = time.perf_counter()
        result = subprocess.run([exe, *args], env=env, capture_output=True, timeout=60)
        ms = round(1000 * (time.perf_counter() - start), 1)
        if result.returncode:
            error = result.stderr.decode(errors="replace")
            if not idx or "locked" not in error.lower():
                raise RuntimeError(error)
            return None
        data = json.loads(result.stdout)
        if idx:
            assert data["observations"] == size
        else:
            ids = [item["id"] for item in data]
            assert len(ids) == 100 and ids == sorted(set(ids), reverse=True)
        return ms

    try:
        if not reader.stdout.read(1):
            raise RuntimeError(reader.stderr.read())
        with ThreadPoolExecutor(max_workers=writers + 1) as pool:
            tasks = [pool.submit(client, idx) for idx in range(writers + 1)]
            gate.wait()
            time.sleep(delay)
            # Drenar sem armazenar o histórico inteiro.
            while reader.stdout.read(262144):
                pass
            if reader.wait(timeout=60):
                raise RuntimeError(reader.stderr.read())
            return [t.result() for t in tasks]
    finally:
        if reader.poll() is None:
            reader.kill()
            reader.wait()
        reader.stdout.close()
        reader.stderr.close()


def benchmark(opts, root, writers):
    fixture = root / f"load-{writers}.jsonl"
    db = Path(str(fixture) + ".db")
    env = dict(os.environ, SENTINEL_DB=str(db), SENTINEL_RETENTION_DAYS="0",
               SENTINEL_MAX_EVENTS="0", SENTINEL_CONCURRENCY="1")
    execute(opts.exe, db, ["events"])
    populate(db, opts.events)
    states = {}
    changes = 0
    pages, writes = [], []
    for n in range(opts.repeat):
        state = ("Reachable", "Unreachable")[n % 2]
        fixture.write_text(json.dumps(snapshot(state, opts.size)), encoding="utf-8")
        page, *results = run_round(opts.exe, fixture, writers, opts.delay,
                                   opts.size, env)
        pages.append(page)
        writes.extend(results)
        for i, elapsed in enumerate(results, 2):
            if elapsed is not None and states.get(i) != state:
                changes += opts.size
                states[i] = state
        conn = sqlite3.connect(db)
        try:
            mode = conn.execute("PRAGMA journal_mode").fetchone()[0]
            rows = conn.execute("SELECT scope,status,count(*) FROM devices GROUP BY scope,status")
            assert sorted(rows) == sorted((f"{i}@192.0.{i}.0/24", s.lower(), opts.size)
                                          for i, s in states.items())
            assert conn.execute("SELECT count(*) FROM events").fetchone()[0] == opts.events + changes
        finally:
            conn.close()
    conn = sqlite3.connect(db)
    assert conn.execute("PRAGMA integrity_check").fetchone() == ("ok",)
    conn.close()
    ok = [value for value in writes if value is not None]
    print(json.dumps(dict(mode=mode, writers=writers, pages_ms=pages, writes_ms=writes,
                          page_median=statistics.median(pages), failed=writes.count(None),
                          write_median=statistics.median(ok) if ok else None,
                          committed_events=changes)), flush=True)
    return writes.count(None)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("exe", type=Path)
    parser.add_argument("--events", type=int, default=250000)
    parser.add_argument("--repeat", type=int, default=6)
    parser.add_argument("--size", type=int, default=100)
    parser.add_argument("--delay", type=float, default=0.3)
    opts = parser.parse_args()
    if opts.events < 10000 or not 1 <= opts.size <= 253 or opts.repeat < 1 or opts.delay < 0:
        parser.error("parâmetros fora dos limites")
    opts.exe = opts.exe.resolve()
    with tempfile.TemporaryDirectory() as tmp:
        failures = sum(benchmark(opts, Path(tmp), count) for count in (1, 2))
    if failures:
        raise SystemExit(f"{failures} gravações bloqueadas")

