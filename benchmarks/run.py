"""Benchmark a local Nucleus release build on Linux."""

import argparse
import hashlib
import json
import math
import os
import platform
import select
import subprocess
import sys
import tempfile
import time
from http.client import HTTPConnection
from pathlib import Path
from statistics import median

ROOT = Path(__file__).resolve().parents[1]
ADDRESS = "127.0.0.1:7576"
TICKS = os.sysconf("SC_CLK_TCK")
WARMUP = 10
REQUESTS = 100
ROUTES = {"index": "/", "board": "/board"}


def get(client, path, board):
    start = time.perf_counter_ns()
    client.request("GET", path)
    response = client.getresponse()
    body = response.read()
    elapsed = (time.perf_counter_ns() - start) / 1e6
    if response.status != 200 or not body or response.will_close:
        raise RuntimeError(f"Unexpected GET {path} response: {response.status}")
    if path == "/board" and json.loads(body) != board:
        raise RuntimeError("Server did not return the benchmark fixture")
    return elapsed


def cpu_ticks(proc):
    # Fields 14 and 15 follow a parenthesized command that can contain spaces.
    fields = (proc / "stat").read_text().rsplit(")", 1)[1].split()
    return int(fields[11]) + int(fields[12])


def idle(pid, seconds):
    proc = Path("/proc") / str(pid)
    before = cpu_ticks(proc)
    start = time.perf_counter()
    time.sleep(seconds)
    ticks = cpu_ticks(proc) - before
    elapsed = time.perf_counter() - start
    rss = (proc / "smaps_rollup").read_text().split("Rss:", 1)[1].split()[0]
    return {"idle_seconds": elapsed, "cpu_ticks": ticks, "idle_rss_mib": int(rss) / 1024}


def trial(binary, directory, board, seconds):
    client = HTTPConnection(ADDRESS, timeout=5)
    start = time.perf_counter_ns()
    env = os.environ.copy()
    env.pop("NUCLEUS_INTEGRATIONS", None)
    with subprocess.Popen([binary], cwd=directory, stdout=subprocess.PIPE, env=env) as child:
        try:
            # Only the child that successfully bound the fixed port prints this line.
            ready, _, _ = select.select([child.stdout], [], [], 5)
            banner = f"Nucleus at http://{ADDRESS}\n".encode()
            if not ready or not os.read(child.stdout.fileno(), 4096).startswith(banner):
                raise RuntimeError(f"Nucleus failed to start. Check that {ADDRESS} is free.")
            get(client, "/", board)
            startup_ms = (time.perf_counter_ns() - start) / 1e6
            samples = {key: [] for key in ROUTES}
            for i in range(WARMUP + REQUESTS):
                for key, path in ROUTES.items():
                    duration = get(client, path, board)
                    if i >= WARMUP:
                        samples[key].append(duration)
            client.close()
            time.sleep(0.25)
            return {
                "startup_ms": startup_ms,
                "http_ms": samples,
                **idle(child.pid, seconds),
            }
        finally:
            client.close()
            child.kill()


def summarize(trials):
    metrics = {
        "startup_ms": median(t["startup_ms"] for t in trials),
        "idle_rss_mib": max(t["idle_rss_mib"] for t in trials),
        "idle_cpu_percent": 100 * sum(t["cpu_ticks"] for t in trials)
        / TICKS / sum(t["idle_seconds"] for t in trials),
    }
    for route in ROUTES:
        rank = math.ceil(0.95 * REQUESTS) - 1
        metrics[f"{route}_p95_ms"] = median(
            sorted(t["http_ms"][route])[rank] for t in trials
        )
    return metrics


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/nucleus")
    parser.add_argument("--budgets", type=Path, default=Path(__file__).with_name("budgets.json"))
    parser.add_argument("--trials", type=int, default=5)
    parser.add_argument("--idle-seconds", type=float, default=3)
    args = parser.parse_args()
    if args.trials < 1 or not math.isfinite(args.idle_seconds) or args.idle_seconds <= 0:
        parser.error("trials and idle seconds must be positive")
    budgets = json.loads(args.budgets.read_text())
    binary = args.binary.resolve(strict=True)
    fixture = (ROOT / "web/example.json").read_bytes()
    with tempfile.TemporaryDirectory() as directory:
        (Path(directory) / "dashboard.json").write_bytes(fixture)
        trials = [
            trial(binary, directory, json.loads(fixture), args.idle_seconds)
            for _ in range(args.trials)
        ]
    metrics = summarize(trials)
    if not isinstance(budgets, dict) or budgets.keys() != metrics.keys() or any(
        type(v) not in (int, float) or not math.isfinite(v) or v <= 0 for v in budgets.values()
    ):
        parser.error(f"expected positive limits for {', '.join(metrics)}")
    failed = [key for key, value in metrics.items() if value >= budgets[key]]
    print(json.dumps({
        "platform": platform.platform(),
        "python": platform.python_version(),
        "binary_sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
        "fixture_sha256": hashlib.sha256(fixture).hexdigest(),
        "ticks_per_second": TICKS,
        "warmup_per_route": WARMUP,
        "requests_per_route": REQUESTS,
        "metrics": metrics,
        "budgets": budgets,
        "failed": failed,
        "trials": trials,
    }, indent=2))
    for key in failed:
        print(f"{key}: {metrics[key]} >= {budgets[key]}", file=sys.stderr)
    return int(bool(failed))


if __name__ == "__main__":
    raise SystemExit(main())
