"""Teste de estabilidade Windows. Os bancos e as entradas são sempre temporários."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import csv
import ctypes as ct
from datetime import datetime, timezone
import http.client
import json
import os
from pathlib import Path
import queue
import sqlite3
import math
import subprocess
import tempfile
import threading
import time

from api import HOST, N, get, server
from api_mixed import SIZE, snapshot
from soak_metrics import Pending, Windows, summary
from sqlite import populate
from wal import validate


class Memory(ct.Structure):
    # PROCESS_MEMORY_COUNTERS_EX
    _fields_ = [("cb", ct.c_uint32), ("faults", ct.c_uint32)] + [
        (field, ct.c_size_t) for field in (
            "peak_rss", "rss", "peak_paged", "paged", "peak_nonpaged",
            "nonpaged", "pagefile", "peak_pagefile", "private")]


def memory(proc):
    counters = Memory()
    counters.cb = ct.sizeof(counters)
    if not ct.windll.psapi.GetProcessMemoryInfo(
            ct.c_void_p(int(proc._handle)), ct.byref(counters), counters.cb):
        raise ct.WinError()
    return counters.rss, counters.private, counters.peak_rss


def http_reader(port, devices, stop, times, errors):
    conn = http.client.HTTPConnection(HOST, port, timeout=15)
    route = "/devices" if devices else "/events?limit=100"
    previous = None
    try:
        while not stop.is_set():
            start = time.perf_counter()
            data = get(conn, route)
            ms = 1000*(time.perf_counter()-start)
            if data != previous:
                validate(data, devices)
                previous = data
            times.append(ms)
            stop.wait(.2)
    except Exception as error:
        errors.append(str(error))
        raise
    finally:
        conn.close()


def output_lines(stream, messages):
    for line in stream:
        messages.put(line)
    messages.put(None)


def measure(exe, root, report, windows, seconds, interval):
    fixture = root / "run.jsonl"
    db = Path(str(fixture)+".db")
    wal = Path(str(db)+"-wal")
    env = dict(os.environ, SENTINEL_DB=str(db), SENTINEL_INTERVAL=str(interval),
               SENTINEL_MAX_EVENTS=str(N), SENTINEL_RETENTION_DAYS="0",
               SENTINEL_WAL_PAGES="384", SENTINEL_WAL_LIMIT_MIB="2")
    frames = [snapshot(s) for s in ("Reachable", "Unreachable")]
    fixture.write_text(frames[0], encoding="utf8")
    subprocess.run([exe, "--simulate", fixture, "discover", "7"], env=env,
                   check=True, capture_output=True, timeout=30)
    populate(db, N)
    cycles = math.ceil(seconds/interval)+1
    with fixture.open("w", encoding="utf8") as data:
        for i in range(1, cycles+1):
            print(frames[i % 2], file=data)
    stop, messages = threading.Event(), queue.Queue()
    times, errors = [Pending(), Pending()], []
    with server(exe, db, connections=2, with_process=True) as (port, api), ThreadPoolExecutor(4) as pool:
        readers = [pool.submit(http_reader, port, i == 0, stop, times[int(i != 0)], errors)
                   for i in range(4)]
        proc = subprocess.Popen([exe, "--simulate", fixture, "watch", "7"],
                                stdout=subprocess.PIPE, stderr=subprocess.STDOUT, env=env)
        pump = threading.Thread(target=output_lines, args=(proc.stdout, messages), daemon=True)
        pump.start()
        start_utc = datetime.now(timezone.utc).isoformat()
        start = last = time.perf_counter()
        max_interval = 0
        try:
            for i in range(1, cycles+1):
                for job in readers:
                    if job.done():
                        job.result()
                assert api.poll() is None
                for key in ("observations", "events_removed"):
                    line = messages.get(timeout=interval+45)
                    if not line or json.loads(line).get(key) != SIZE:
                        raise RuntimeError((i, line))
                now = time.perf_counter()
                if i > 1:
                    max_interval = max(max_interval, now-last)
                last = now
                if i < cycles:
                    rss, private, peak = memory(proc)
                a_rss, a_private, a_peak = memory(api)
                row = dict(cycle=i, elapsed_s=round(now-start, 3), wal_bytes=wal.stat().st_size,
                           api_rss=a_rss, api_private=a_private, api_peak=a_peak,
                           watch_rss=rss if i < cycles else "", watch_private=private if i < cycles else "",
                           watch_peak=peak if i < cycles else "")
                if i == cycles:
                    stop.set()
                    for job in readers:
                        job.result()
                for j, route in enumerate(windows.routes):
                    latency = windows.add(route, times[j].drain())
                    row[route+"_requests"] = latency["count"]
                    row[route+"_p95_ms"] = latency.get("p95", "")
                windows.rows.append(row)
                if now-start >= windows.hour*3600 or i == cycles:
                    windows.finish()
                if i == 1:
                    writer = csv.DictWriter(report, fieldnames=list(row))
                    writer.writeheader()
                writer.writerow(row)
                report.flush()
                if i == 1 or i == cycles:
                    print(json.dumps(row), flush=True)
            assert proc.wait(timeout=15) == 0
            elapsed = last-start
            assert elapsed >= seconds
        finally:
            stop.set()
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=10)
            pump.join(timeout=5)
            proc.stdout.close()
        for job in readers:
            job.result()
        assert not errors
        conn = http.client.HTTPConnection(HOST, port, timeout=15)
        try:
            assert json.loads(get(conn, "/events?limit=1"))[0]["id"] == N+cycles*SIZE
            validate(get(conn, "/devices"), True)
        finally:
            conn.close()
    sql = sqlite3.connect(db)
    try:
        assert sql.execute("PRAGMA integrity_check").fetchone() == ("ok",)
        assert sql.execute("SELECT count(*), min(id), max(id) FROM events").fetchone() == (
            N, cycles*SIZE+1, N+cycles*SIZE)
        final = ("reachable", "unreachable")[cycles % 2]
        assert sql.execute("SELECT count(*),min(status),max(status) FROM devices").fetchone() == (
            SIZE, final, final)
    finally:
        sql.close()
    return dict(start_utc=start_utc, elapsed_s=round(elapsed, 3), cycles=cycles,
                seconds_requested=seconds, interval_s=interval,
                events=summary(windows.total["events"]), devices=summary(windows.total["devices"]),
                errors=errors, max_cycle_s=round(max_interval, 3), integrity="ok",
                retained=N, inventory=SIZE, inserted=cycles*SIZE, removed=cycles*SIZE)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("exe", type=Path)
    parser.add_argument("results", type=Path)
    parser.add_argument("--seconds", type=int, default=3600)
    parser.add_argument("--interval", type=int, default=1)
    opts = parser.parse_args()
    if not 1 <= opts.interval <= min(opts.seconds, 86400):
        parser.error("intervalo inválido")
    if not __debug__ or os.name != "nt" or opts.seconds < 2:
        parser.error("Use Windows, Python sem -O e pelo menos dois segundos")
    opts.results.mkdir()
    with tempfile.TemporaryDirectory() as tmp, (opts.results/"samples.csv").open(
            "x", newline="", encoding="utf8") as csv_file:
        with (opts.results/"hourly.jsonl").open("x", encoding="utf8") as hourly:
            result = measure(opts.exe.resolve(), Path(tmp), csv_file, Windows(hourly),
                             opts.seconds, opts.interval)
    (opts.results/"summary.json").write_text(json.dumps(result, indent=2), encoding="utf8")
    print(json.dumps(result), flush=True)
