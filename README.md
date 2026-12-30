# Nucleus

A small, self-hosted dashboard written in Rust. Describe your services to an agent, open its proposal, then change any part of the board yourself.

**Early prototype** · One local dashboard, grouped shortcuts and search. The release binary includes the frontend. No Node runtime, external fonts, database or model account required.

## Try it

With stable Rust installed, run `cargo run --release --locked` and open [Nucleus](http://127.0.0.1:7576). The example uses placeholder hosts. Choose **Edit dashboard** to replace them. Click a link in edit mode to change its name, address or group. Use the arrows to reorder, **Undo** to step back and **Save dashboard** to publish locally.

The binary reads and writes `dashboard.json` in its working directory. Run one instance per directory. Use **Export** for a portable copy. Unsaved changes live in the tab and disappear on reload.

## Give it to an agent

For an agent running on the same machine, try this prompt with your own service addresses.

> Read http://127.0.0.1:7576/agent.md and build my dashboard. Put the services I use every day first. Group the rest by task. Ask for missing URLs and send me the review link.

For a remote model, use **Build with AI** to copy the instructions and current board. Check what you're sharing, add your request, then paste the JSON response into **Import**. Preview, edit and save. No model receives data from Nucleus automatically.

[Dashboard format and agent workflow](DASHBOARD.md) · [Example board](web/example.json)

Validate a file offline with `cargo run --locked -- check web/example.json`.

## Design rules

The author chooses content, order and a small set of semantic icons. Nucleus owns the grid, type scale, colors, spacing and responsive behavior. Both authoring paths produce the same document. Every field in an agent proposal has a corresponding editor control, apart from the format version.

New widget types should ship with an editor, validation and an export round-trip test. Keep credentials outside the board. Prefer measured data over decorative graphs or invented health indicators.

## Local trust boundary

The server binds to 127.0.0.1:7576 and expects that exact host. It has no authentication. Local processes can read and write the board. The review workflow is a convention for trusted agents, not a permission boundary. Do not expose the server to the network or put tokens in URLs. Review destinations before visiting them.

Only the latest agent proposal is retained in memory. The review link opens that slot. Saving clears it. A stale save returns HTTP 409. Export your edits before refreshing.

## Development

Run `cargo fmt --check`, `cargo test --locked` and `cargo clippy --locked --all-targets -- -D warnings`. Rebuild after editing embedded assets.

The next milestone is a live service widget with shared polling, followed by drag-and-drop ordering and authenticated LAN access. Performance goals include idle RSS under 10 MiB and idle CPU below 0.1% of one core. Measure these again with live integrations before making comparisons.
