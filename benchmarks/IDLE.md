# Idle server comparison

This measures the cost of leaving a server running before adding integrations or monitors. It does not predict resource use with active checks, clients, history or a populated dashboard.

[Raw readings (CSV)](idle.csv) · [README comparison](../README.md#how-light-is-it)

## Workload

We ran all six applications together on one Linux x86-64 host with a four-core CPU quota and 11 GiB memory limit. Each of three trials started fresh processes with the same local state. Databases had already been initialized. Six seconds after launch we requested `GET /` once per server over loopback, read the response, closed the connection and left the servers alone. After 15 seconds to settle, we measured all processes over the same 30-second window. No browser was open.

The apps were at different stages of setup. Homarr returned a 307 to `/init` and Uptime Kuma returned a 302 to `/dashboard`. We didn't follow redirects or complete onboarding. The other four returned 200. Homarr redirected repeatedly when we tried to follow its setup link during preparation, so its measurement describes the initial server only. During preparation and testing, Homarr’s icon updater could not create its usual `/appdata` cache directory and its analytics request failed. Treat its result as provisional. These are process measurements, excluding browsers, container overhead and reverse proxies.

## Builds and configuration

Nucleus used the embedded example board at `352de49`, built with Rust 1.101.0 and `cargo build --release --locked --all-features`. Uptime was compiled in and left off. The binary SHA-256 was `6e849266d885bd5b1137800ac1812a0f215a24e4b1c8c7759f563cd61cd023e7`.

For the other projects we extracted the Linux AMD64 images below and ran the application entry points directly, using the supplied Node.js runtimes where applicable. No Docker daemon was involved.

| Project | Server and starting state |
| --- | --- |
| Glance 0.8.9 | `/app/glance` with one bookmarks widget linking to example.org |
| Gatus | `/gatus` with one disabled HTTP endpoint and in-memory storage |
| Homepage 2.11.0 | `node server.js` with the bundled skeleton configuration |
| Uptime Kuma 2.5.14 | `node server/server.js` with SQLite and no monitors |
| Homarr 2.17.1 | `node apps/nextjs/server.js` with SQLite, the image's 4 MiB V8 semi-space setting and dedicated Redis 8.8.4. Includes Redis, excludes nginx. |

<details>
<summary>Exact image digests</summary>

```text
ghcr.io/gethomepage/homepage@sha256:c9971307e471765dcab92e25358c9c0842abda442d8e03ff43d00d0eb03b1873
ghcr.io/homarr-labs/homarr@sha256:61dad78bc2e8d6e5373d2793d47ce08515abc789c6098f9a0a371d42e4943de3
docker.io/glanceapp/glance@sha256:489d6d6827c786891d68228926c162f9f417bfb12f3f52102ff909d026bad77c
ghcr.io/twin/gatus@sha256:dbb9f98b1f16537222e7e4dcc357d4079d93fde374102b66542e8e6569bef990
docker.io/louislam/uptime-kuma@sha256:b6e72ff74cc16cd94ed6c08437206d0bebda8e510efec2a18f8efc05f0aae244
```

</details>

## Reading the results

A quiet app can have brief bursts of background work. The CSV records elapsed wall time and consumed CPU time in nanoseconds, plus the final RSS in KiB. Redis has a separate row. Convert KiB to MiB by dividing by 1024. Compute single-core CPU as `100 × cpu_ns / elapsed_ns`.

The README shows the median of each metric across the three trials. RAM is end-of-window resident set size (RSS), including shared pages. For Homarr we added the app and Redis measurements before taking medians, so shared pages can count twice. CPU is process CPU time across all threads divided by elapsed wall time, expressed as a percentage of one logical core. Background work can fall inside or outside the sample. Homepage ranged from below 0.01% to 0.27% of one core, and Uptime Kuma ranged from 0.30% to 0.97%. A reading below 0.01% does not mean the server never uses CPU.

To repeat the sampling step, pass the running process IDs to this Python snippet on Linux as the same user. Pass both PIDs together for Homarr. Start sampling after the settling period.

```python
from pathlib import Path
import sys
import time

pids = list(map(int, sys.argv[1:]))
# Linux process CPU clock IDs include all threads in the process.
clocks = [(~pid << 3) | 2 for pid in pids]

def sample():
    cpu = sum(time.clock_gettime_ns(clock) for clock in clocks)
    rss = sum(int(line.split()[1]) for pid in pids
              for line in Path(f"/proc/{pid}/smaps_rollup").read_text().splitlines()
              if line.startswith("Rss:"))
    return time.monotonic_ns(), cpu, rss

start, before, _ = sample()
time.sleep(30)
end, after, kib = sample()
print(kib / 1024, "MiB", 100 * (after - before) / (end - start), "% of one core")
```
