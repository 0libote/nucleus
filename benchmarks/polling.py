"""Exercise shared /live polling against loopback fixtures on Linux."""

import argparse
import hashlib
import json
import math
import os
import platform
import select
import subprocess
import tempfile
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from http.client import HTTPConnection
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from statistics import median

from run import ADDRESS, ROOT, TICKS, cpu_ticks

INTERVAL = 30
DELAY = 0.05
PERIOD = 0.1
ROUNDS = 320
PATHS = {
    "/api2/json/cluster/resources": "proxmox",
    "/containers/json?all=true": "docker",
    "/Items/Counts": "jellyfin",
}


def payload(kind, generation):
    if kind == "proxmox":
        return {"data": [{"type": "node", "status": "online"}] * generation}
    if kind == "docker":
        return [{"State": "running"}] * generation
    return {"MovieCount": generation, "SeriesCount": 7}


def expected(n):
    return {
        f"http://{kind}.invalid": {"status": "ok", "summary": summary}
        for kind, summary in {
            "proxmox": f"Nodes online {n}/{n} · Guests running 0/0",
            "docker": f"{n}/{n} containers running",
            "jellyfin": f"{n} movies · 7 series",
        }.items()
    }


class Integration(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        with self.server.lock:
            calls = self.server.calls.setdefault(self.path, [])
            calls.append(time.perf_counter())
            generation = len(calls)
        if self.path not in PATHS or generation > 2:
            self.send_error(404)
            return
        time.sleep(DELAY)
        body = json.dumps(payload(PATHS[self.path], generation)).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


def read(client):
    start = time.perf_counter_ns()
    client.request("GET", "/live")
    response = client.getresponse()
    body = response.read()
    elapsed = (time.perf_counter_ns() - start) / 1e6
    if response.status != 200 or response.will_close:
        raise RuntimeError(f"Unexpected /live response {response.status}")
    return elapsed, json.loads(body)


def measure(pid, count):
    proc = Path("/proc") / str(pid)
    first, second = expected(1), expected(2)
    with ExitStack() as stack:
        clients = [HTTPConnection(ADDRESS, timeout=5) for _ in range(count)]
        for client in clients:
            stack.callback(client.close)
        pool = stack.enter_context(ThreadPoolExecutor(max_workers=count))
        deadline = time.perf_counter() + 5
        while read(clients[0])[1] != first:
            if time.perf_counter() > deadline:
                raise RuntimeError("Initial integration data unavailable")
            time.sleep(0.01)
        barrier = threading.Barrier(count, timeout=5)

        def poll(client):
            barrier.wait()
            return read(client)

        if any(snapshot != first for _, snapshot in pool.map(poll, clients)):
            raise RuntimeError("Unexpected warmup snapshot")
        samples = []
        before = cpu_ticks(proc)
        start = time.perf_counter()
        for i in range(ROUNDS):
            time.sleep(max(0, start + i * PERIOD - time.perf_counter()))
            for elapsed, snapshot in pool.map(poll, clients):
                # Independent workers can publish the two generations at different times.
                if snapshot.keys() != first.keys() or any(
                    value not in (first[key], second[key]) for key, value in snapshot.items()
                ):
                    raise RuntimeError(f"Invalid snapshot: {snapshot}")
                if i == ROUNDS - 1 and snapshot != second:
                    raise RuntimeError(f"Missing refresh: {snapshot}")
                samples.append(elapsed)
        ticks = cpu_ticks(proc) - before
        seconds = time.perf_counter() - start
        rss = (proc / "smaps_rollup").read_text().split("Rss:", 1)[1].split()[0]
        return {
            "seconds": seconds,
            "cpu_ticks": ticks,
            "rss_mib": int(rss) / 1024,
            "p95_ms": sorted(samples)[math.ceil(0.95 * len(samples)) - 1],
            "http_ms": samples,
        }


def trial(binary, count):
    with ExitStack() as stack:
        directory = Path(stack.enter_context(tempfile.TemporaryDirectory()))
        server = stack.enter_context(ThreadingHTTPServer(("127.0.0.1", 0), Integration))
        server.calls = {}
        server.lock = threading.Lock()
        threading.Thread(target=server.serve_forever, daemon=True).start()
        stack.callback(server.shutdown)
        config = directory / "integrations.json"
        config.write_text(json.dumps([
            {
                "kind": kind,
                "link": f"http://{kind}.invalid",
                "base_url": f"http://127.0.0.1:{server.server_port}",
                "token_env": "MOCK_TOKEN",
            }
            for kind in PATHS.values()
        ]))
        child = stack.enter_context(subprocess.Popen(
            [binary], cwd=directory, stdout=subprocess.PIPE,
            env={"NUCLEUS_INTEGRATIONS": str(config), "MOCK_TOKEN": "fixture"},
        ))
        stack.callback(child.kill)
        ready, _, _ = select.select([child.stdout], [], [], 5)
        if not ready or child.stdout.readline() != f"Nucleus at http://{ADDRESS}\n".encode():
            raise RuntimeError(f"Nucleus failed to bind {ADDRESS}")
        result = measure(child.pid, count)
        with server.lock:
            if server.calls.keys() != PATHS.keys() or any(
                len(times) != 2 or abs(times[1] - times[0] - INTERVAL) > 1
                for times in server.calls.values()
            ):
                raise RuntimeError(f"Expected two calls per endpoint 30s apart: {server.calls}")
            result["upstream_requests"] = {PATHS[k]: len(v) for k, v in server.calls.items()}
            result["interval_seconds"] = {PATHS[k]: v[1] - v[0] for k, v in server.calls.items()}
        return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/nucleus")
    parser.add_argument("--clients", type=int, default=16)
    parser.add_argument("--trials", type=int, default=3)
    args = parser.parse_args()
    if args.clients < 1 or args.trials < 1:
        parser.error("clients and trials must be positive")
    binary = args.binary.resolve(strict=True)
    trials = [trial(binary, args.clients) for _ in range(args.trials)]
    print(json.dumps({
        "platform": platform.platform(),
        "python": platform.python_version(),
        "binary_sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
        "ticks_per_second": TICKS,
        "clients": args.clients,
        "rounds": ROUNDS,
        "period_seconds": PERIOD,
        "mock_delay_seconds": DELAY,
        "metrics": {
            "cpu_percent": 100 * sum(t["cpu_ticks"] for t in trials)
            / TICKS / sum(t["seconds"] for t in trials),
            "max_end_rss_mib": max(t["rss_mib"] for t in trials),
            "median_p95_ms": median(t["p95_ms"] for t in trials),
        },
        "trials": trials,
    }, indent=2))


if __name__ == "__main__":
    main()
