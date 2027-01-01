# Nucleus

A self-hosted dashboard for your homelab. Group your services, see what’s running and check when a service last went down.

![Nucleus in dark mode with infrastructure, media and workspace shortcuts](docs/images/dark.png)

[Light mode](docs/images/light.png) · [Uptime console](docs/images/uptime.png) · [Example dashboard](web/example.json) · [Roadmap](#roadmap)

Nucleus ships the frontend inside one Rust binary. The default dashboard stores your links in a JSON file and needs no database, Node runtime or model account.

- **Make it yours.** Search across groups, drag links into place and choose a grid or list. Each browser remembers its own theme, wallpaper and layout.
- **Connect live services.** Add [read-only integrations](ADAPTERS.md) for Proxmox, Docker, Jellyfin and Uptime Kuma. Open tabs share the same server-side poll.
- **Track uptime.** Enable [native monitoring](UPTIME.md) for heartbeat history, incidents, [notifications](ALERTS.md) and [status pages](STATUS.md).
- **Work with an agent.** Review a proposed dashboard, edit individual changes and save when ready. You can also do everything by hand.

> **Keep the backend private.** Nucleus listens on loopback without built-in authentication. Use the [authenticated proxy](deploy/README.md) for trusted LAN access. See the [security policy](SECURITY.md) before sharing access.

## Try it

With stable Rust installed, run `cargo run --release --locked` and open [Nucleus](http://127.0.0.1:7576). The example uses placeholder hosts. Choose **Edit dashboard** to replace them. Click a link in edit mode to change its name, address or group. Drag the handles or use the arrows to reorder, **Undo** to step back and **Save dashboard** to publish locally.

Open **Settings** in the header to choose a theme, wallpaper, grid or list layout, and where service links open. Preferences save in this browser. **Restore defaults** leaves your shared dashboard and monitors untouched.

The binary reads and writes `dashboard.json` in its working directory. Run one instance per directory. Use **Export** for a portable copy. Unsaved changes live in the tab and disappear on reload.

## Build a dashboard with an agent

For an agent running on the same machine, try this prompt with your own service addresses.

> Read http://127.0.0.1:7576/agent.md and build my dashboard. Put the services I use every day first. Group the rest by task. Ask for missing URLs and send me the review link.

For a remote model, use **Build with AI** to copy the instructions and current board. Check what you're sharing, add your request, then paste the JSON response into **Import**. Review the Before and After columns, edit the draft and save. Changing both the name and URL may show as a removal and an addition. No model receives data from Nucleus automatically.

[Dashboard format and agent workflow](DASHBOARD.md) · [Example board](web/example.json)

Validate a file offline with `cargo run --locked -- check web/example.json`.

## Optional uptime monitoring

[Enable the uptime console](UPTIME.md) for scheduled checks, heartbeat history, incidents, notifications, maintenance and status pages. The default build omits this module.

<details>
<summary>Preview the uptime console with simulated services</summary>

![Five example monitors with their latest check results](docs/images/uptime.png)

</details>

## Live services

Configure [Proxmox, Docker, Jellyfin and Uptime Kuma](ADAPTERS.md) on the server. Each configured link gets one shared poll every 60 seconds, even with no open tabs. The dashboard reads the snapshot from `GET /live`. A failed or expired reading shows as unavailable. With no integrations configured, the client checks once on page load.

Anyone with access to `/live` can see all configured link URLs and summaries, even if a link is absent from the board. Remove retired entries from the integration file and restart Nucleus.

## Local trust boundary

The server binds to 127.0.0.1:7576 and expects that exact host. It has no authentication. Local processes can read and write the board. The review workflow is a convention for trusted agents, not a permission boundary. For LAN use, follow the [authenticated nginx setup](deploy/README.md). Keep the backend private and tokens out of URLs. Review destinations before visiting them.

Only the latest agent proposal is retained in memory. The review link opens that slot. Saving clears it. A stale save returns HTTP 409. Export your edits before refreshing.

## Roadmap

Current priorities are responsive layouts on smaller screens, easier access to search and more background choices. These are proposals and may change as people try the dashboard.

## Contributing

See the [contributor guide](CONTRIBUTING.md) for development checks, design principles and benchmarks. The [changelog](CHANGELOG.md) tracks changes on the main branch.

## License

Nucleus is available under the [MIT license](LICENSE).

The day and night wallpapers are WebP conversions of [Orbit’s Horizon artwork](https://github.com/ashhart/Orbit/tree/main/Orbit/Assets.xcassets/Horizon.imageset), © 2026 Orbit contributors, distributed under the [MIT license](web/art/LICENSE). The embedded server includes the license at `/art-license`.
