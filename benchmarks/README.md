# Nucleus performance checks

From the repository root on Linux with Python 3.10+ and Rust installed:

```sh
cargo build --release --locked
python3 benchmarks/run.py > /tmp/nucleus-results.json
python3 -c 'import json; print(json.load(open("/tmp/nucleus-results.json"))["metrics"])'
```

The runner needs access to its child's Linux procfs entries. Leave
`127.0.0.1:7576` free and run one benchmark at a time. It waits for the child's
successful bind announcement before making requests. Each run uses a temporary
directory seeded with `web/example.json`. No links are followed or services
contacted outside loopback.

Five trials each launch a fresh process with the same fixture and sequence:

1. **Startup** runs from just before spawn through the first complete successful
   GET of `/`. Report the median. Compilation is excluded and OS caches are
   left intact.
2. **Warm HTTP** alternates GET `/` and GET `/board` on the same HTTP/1.1
   connection, one request at a time. Discard 10 pairs and time 100 pairs
   through body consumption. Check the returned board against the fixture
   outside the timer. Report the median of per-trial nearest-rank p95s per
   route. These are Python client round trips, including loopback overhead.
   They exclude browser rendering, concurrency and remote network latency.
3. **Idle** closes the client, allows 250 ms to settle, then waits three seconds
   without requests. Report the largest end-of-window RSS from smaps_rollup
   in MiB, including shared pages. CPU is total process user and system ticks
   from /proc/PID/stat divided by ticks per second and total measured idle
   seconds, as a percentage of one core. At 100 Hz one tick over 15 seconds
   is about 0.067%. Zero means no ticks observed. Increase `--idle-seconds`
   for finer resolution.

All metrics must be strictly below the limits in [budgets.json](budgets.json).
The idle limits follow the project goals. The startup and HTTP limits are
initial CI guardrails. Supply a complete replacement via `--budgets path.json`.
A breach exits 1 with diagnostics on stderr and preserves the JSON report,
including raw samples, limits, failures, platform and binary and fixture hashes.
GitHub Actions uploads it as `nucleus-benchmarks` even on a budget failure.

For comparisons use `--binary PATH` for each release build on the same quiet
host with the same runner, fixture, Rust toolchain, trial count (`--trials`)
and idle duration. Repeat in alternating build order. Shared CI runners can
introduce scheduling noise. Rerun unexpected results before drawing conclusions.

## Native uptime memory

Build with `cargo build --release --locked --features uptime` and run `python3 benchmarks/uptime.py` on Linux with port 7576 free. Three pairs of fresh processes use the same binary, first with the module disabled and then with 16 HTTP checks on 60-second intervals against a local 204 responder. Each process receives one monitoring API request after 2.5 seconds. The runner verifies disabled returns 404 and all enabled monitors are up, then samples process RSS after another 250 ms. This measures early resident memory after the first checks, excluding browser and mock server. It does not measure peak usage, long-term history, TLS or actual notifications.
