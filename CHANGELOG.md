# Changelog

## Unreleased

### Added

- A rolling GitHub nightly prerelease, stable releases, container images, Linux AMD64 and ARM64 archives, checksums and a `--version` command.
- Dashboard settings for theme, wallpaper, layout and where service links open.
- Automated checks for both Rust feature configurations, proxy access, uptime and dependency advisories.

### Changed

- Uptime keeps the dashboard header and layout when switching views.
- Scheduled probes default to one minute and discard stale connections.
- The browser session proxy example uses generic owner and agent accounts and a documentation subnet. Adapt these to your existing accounts and network before replacing a site configuration.

### Removed

- The Activity view and its navigation entry.

### Security

- Updated the optional DNS and bundled SQLite dependencies to address RustSec advisories.
- Disabled access and error logs in the Basic authentication proxy example to keep heartbeat credentials out of request logs.
