# Nucleus

**A homelab dashboard built to use as little memory and CPU as possible.**

One Rust binary serves the entire dashboard. One JSON file stores your links. You can search, rearrange and edit them in your browser without running a database, a Node.js server or an AI model.

Nucleus also offers a **built-in alternative to Uptime Kuma**. Enable [uptime monitoring](UPTIME.md) to check your services, get outage alerts and publish status pages without running a separate monitoring server.

**6.1 MiB of RAM at idle** was the highest reading across five Linux runs with the example dashboard and monitoring off. [See how we measured it](#how-light-is-it).

![Nucleus in dark mode with infrastructure, media and workspace shortcuts](docs/images/dark.png)

[Light mode](docs/images/light.png) · [Uptime console](docs/images/uptime.png) · [Example dashboard](web/example.json) · [Roadmap](#roadmap)

## How light is it?

On a Linux x86-64 host, the server took a median **2.1 ms** from launch to the first complete response over loopback. Across five three-second idle windows, the OS recorded **no CPU ticks** for Nucleus.

These [benchmark results](benchmarks/README.md) are for the server process at `352de49`, built with `cargo build --release --locked --all-features`. We used the [example board](web/example.json) with integrations and uptime monitoring off. Memory is resident set size (RSS), including shared pages. Startup excludes browser rendering, and CPU use below the OS timer’s resolution can go unrecorded.

## How Nucleus compares

Nucleus can be your start page, your uptime monitor, or both. Turn on monitoring and the same process keeps checking your services after you close the browser.

| Project | App launcher | Service checks | Outage alerts & status pages |
| --- | --- | --- | --- |
| **Nucleus** | **Visual editor** | **HTTP, DNS, TCP, ping and more** | **[Built in, opt-in](UPTIME.md)** |
| [Homepage](https://gethomepage.dev/configs/services/) | YAML | Ping and URL response time | — |
| [Homarr](https://homarr.dev/docs/management/apps/) | Visual editor | HTTP app status | [Displays Uptime Kuma status](https://homarr.dev/docs/integrations/uptime-kuma/) |
| [Glance](https://github.com/glanceapp/glance/blob/main/docs/configuration.md) | YAML | HTTP monitor widget | — |
| [Uptime Kuma](https://github.com/louislam/uptime-kuma) | — | HTTP, DNS, TCP, ping and more | Built in |
| [Gatus](https://github.com/TwiN/gatus) | — | [YAML rules for response time, content and more](https://github.com/TwiN/gatus/blob/master/config.yaml) | Built in |

A dash means the project focuses on other tasks. Already running Uptime Kuma? [Show its heartbeat summary in Nucleus](ADAPTERS.md) and keep your existing checks and alerts.

## What you can do

- **Make it yours.** Search across groups, drag links into place and choose a grid or list. Each browser remembers its own theme, wallpaper and layout.
- **Connect live services.** Add [read-only integrations](ADAPTERS.md) for Proxmox, Docker, Jellyfin and Uptime Kuma. Each configured link gets one check per minute, however many tabs you open.
- **Track uptime.** Enable [native monitoring](UPTIME.md) for heartbeat history, incidents, [notifications](ALERTS.md) and [status pages](STATUS.md).
- **Work with an agent.** Review a proposed dashboard, edit individual changes and save when ready. You can also do everything by hand.

> **Keep the backend private.** Nucleus listens on loopback without built-in authentication. Use the [authenticated proxy](deploy/README.md) for trusted LAN access. See the [security policy](SECURITY.md) before sharing access.

## Container images

Choose a channel from [GitHub Container Registry](https://github.com/0libote/nucleus/pkgs/container/nucleus). Images support Linux AMD64 and ARM64.

| Image tag | Updates |
| --- | --- |
| `ghcr.io/0libote/nucleus:nightly` | Each successfully built push to `main` |
| `ghcr.io/0libote/nucleus:latest` | Newest stable version |
| `ghcr.io/0libote/nucleus:1.2.3` | One specific release, using its number without the leading `v` |

Use a published version from [Releases](https://github.com/0libote/nucleus/releases) in place of the example. The first stable tag creates `latest`. Pull the image and recreate the container to pick up a new build.

```sh
docker run --rm -p 127.0.0.1:7576:7576 -v nucleus-data:/data ghcr.io/0libote/nucleus:nightly
```

Open [Nucleus](http://127.0.0.1:7576). The image runs as UID 10001 and stores state in `/data`. Add `-e NUCLEUS_UPTIME=1` before the image name to enable monitoring. The image listens on all interfaces **inside the container**. Keep the host mapping on loopback, avoid host networking and use a network isolated from untrusted containers.

The [rolling nightly prerelease](https://github.com/0libote/nucleus/releases/tag/nightly) and [stable releases](https://github.com/0libote/nucleus/releases/latest) both include Linux AMD64 and ARM64 binaries, a versioned source archive and SHA-256 checksums. Nightly downloads are replaced on each successful build. Run `nucleus --version` to identify a build.

## Try it from source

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
