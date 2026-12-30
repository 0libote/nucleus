# Native uptime monitoring

Build with `cargo build --release --locked --features uptime`. In a private state directory run the resulting binary with `NUCLEUS_UPTIME=1`. Open **Uptime** from the dashboard. Build without the feature to omit the monitoring code, UI and SQLite dependencies. Even in a feature build, leaving the variable unset skips the monitoring routes, scheduler, alerts and database.

## Using an existing Kuma installation

Set `NUCLEUS_KUMA_URL` to its web address for **Open Kuma**. Configure the [Kuma adapter](ADAPTERS.md) separately to display the public heartbeat summary on the dashboard. Keep existing checks in Kuma until you have verified their replacements. The two services have independent histories, logins and alerts. Adding a check in both can send duplicate notifications.

The native console covers HTTP GET/HEAD, keywords, JSON Pointer comparisons, TCP, A/AAAA DNS over UDP, WebSocket handshakes, ping, push heartbeats, Steam A2S_INFO and Docker inspect through a restricted proxy. HTTP checks use 2xx by default and never follow redirects. Only HTTP response bodies up to 1 MiB are inspected. Ping requires an installed ping with ICMP permission. Steam accepts one packet and one challenge. HTTPS and WSS show leaf certificate lifetime when available. Set NUCLEUS_HTTP_PROXY to an explicit HTTP proxy URL for HTTP-based checks only.

Use Kuma for provider-specific features outside these checks, including native SMTP and other notification integrations, its two-factor sign-in, advanced HTTP authentication and query rules, additional protocols, recurring maintenance and domain management. The native editor uses explicit maintenance windows. [Alert channels](ALERTS.md) include webhook, ntfy, Discord, Slack, Telegram and Apprise. [Status pages](STATUS.md) have separately configured public labels and badges.

## Operation

- Only trusted operators should have access to the monitor API. They can direct probes to hosts reachable from this process. Restrict network egress, keep the server on loopback and use the [authenticated proxy](deploy/README.md) for LAN access. Keep monitoring separate from AI dashboard imports. The supplied agent role cannot read or modify monitors.
- Treat push URLs as secrets. Redact them in access logs. The supplied nginx setup also requires owner authentication for pushes. Only publish explicitly selected status routes. Never publish the private API.
- Store monitors.json and uptime.sqlite in a private working directory with a restrictive umask. Stop the service before copying those files and any SQLite WAL and SHM sidecars. Keep notification secrets in the service environment. Changes to the integration and alert files require a restart.
- Up to 256 monitors run independently of open tabs, with four concurrent probes. Intervals are 20–86400 seconds and timeouts are 1–60 seconds. Retries are consecutive failures at the normal interval before a confirmed outage. Only confirmed up and down results count toward availability. Missed pushes report failures after the configured interval. Pausing suppresses probes. Check now queues a single check.
- The console shows the latest 60 samples and up to 60 incidents per monitor. Raw samples expire after seven days and hourly summaries after 90 days on subsequent writes. The 30-day percentage approximates the partial first hour beyond raw retention.
- Run `cargo test --locked --features uptime` and `python3 deploy/test_uptime.py target/release/nucleus` after building, with port 7576 free. The latter uses a disposable directory and loopback checks.
