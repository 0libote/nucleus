# Shared polling benchmark

On Linux with Python 3.10+, readable child procfs entries and Rust, run from
the repository root with 127.0.0.1:7576 free. Run separately from the
[baseline](README.md).

```sh
cargo build --release --locked
python3 -B benchmarks/polling.py > /tmp/nucleus-polling.json
python3 -c 'import json; print(json.load(open("/tmp/nucleus-polling.json"))["metrics"])'
```

Each of three trials starts a fresh Nucleus process in a temporary directory.
The child receives only a generated configuration path and a dummy token.
One ephemeral loopback HTTP server simulates the Proxmox, Docker and Jellyfin
endpoints with 50 ms delay per request. The dashboard link IDs use reserved
.invalid names. Only loopback IPs receive requests.

After the bind announcement, one client waits for the initial three readings.
All 16 clients warm up once on separate persistent HTTP connections. Then
each client issues 650 GETs of `/live`, starting together at a thread barrier
each round. Rounds target 100 ms spacing, with the prior round completed
before the next begins. This is a synthetic burst workload of 10,400 measured
reads per trial, much faster than the browser's normal 60-second cadence.

Each upstream must receive exactly two GETs, one at startup and one 60 ± 1
seconds later. Every response must contain all three successful summaries.
Each mock changes its counts at the refresh. Mixed generations are allowed
during the transition and every client's final read must show all new values.
A failed check exits nonzero. A heavily delayed host may miss the timing
window. Use `--clients 1` for a single-client control, `--trials N` to repeat,
or `--binary PATH` to select another local release build.

The JSON includes raw round-trip samples in round then client order, upstream
counts and intervals, binary hash, platform, Python version and tick rate.

- CPU is Nucleus user plus system ticks from /proc/PID/stat across all
  measured rounds divided by ticks per second and total measured wall time,
  expressed as a percentage of one core. It includes waits between rounds
  in the denominator. Zero means no ticks observed.
- RSS is the largest end-of-trial /proc/PID/smaps_rollup RSS in MiB while
  connections remain open. It includes shared pages and can miss peaks.
- Latency is the median of per-trial nearest-rank p95s. Timing starts after
  the barrier just before sending and ends after reading the entire body,
  before JSON validation. It includes Python thread scheduling and loopback
  overhead. It excludes rendering and external network latency.

Only the request and response checks gate success. Resource and latency
results describe this workload on the measured host.
