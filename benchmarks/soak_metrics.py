"""Histogramas de latência e janelas de memória do ensaio de estabilidade."""
from collections import Counter
from statistics import median
from threading import Lock


class Pending:
    """Separa requisições recebidas durante a leitura das métricas."""

    def __init__(self):
        self.lock = Lock()
        self.values = []

    def append(self, ms):
        with self.lock:
            self.values.append(ms)

    def drain(self):
        with self.lock:
            values, self.values = self.values, []
            return values


def summary(hist):
    count = sum(hist.values())
    if not count:
        return {"count": 0}
    result = {"count": count}
    cumulative = 0
    for us in sorted(hist):
        cumulative += hist[us]
        for quantile in (50, 95, 99):
            if cumulative*100 >= count*quantile:
                result.setdefault(f"p{quantile}", us/1000)
    result["max"] = max(hist)/1000
    return result


class Windows:
    routes = ("devices", "events")

    def __init__(self, log):
        self.log = log
        self.total = {k: Counter() for k in self.routes}
        self.window = {k: Counter() for k in self.routes}
        self.rows = []
        self.hour = 1

    def add(self, route, samples):
        values = Counter(round(ms*1000) for ms in samples)
        self.total[route].update(values)
        self.window[route].update(values)
        return summary(values)

    def finish(self):
        import json
        if not self.rows:
            return
        row = {"window": self.hour, "end_s": self.rows[-1]["elapsed_s"],
               "cycles": len(self.rows), "wal_max": max(r["wal_bytes"] for r in self.rows)}
        for name in ("api_private", "api_rss", "watch_private", "watch_rss"):
            samples = [r[name] for r in self.rows if r[name] != ""]
            if samples:
                row[name+"_median"] = median(samples)
                row[name+"_max"] = max(samples)
        for route in self.routes:
            row[route] = summary(self.window[route])
            self.window[route].clear()
        print(json.dumps(row), file=self.log, flush=True)
        print(json.dumps(row), flush=True)
        self.rows.clear()
        self.hour += 1
