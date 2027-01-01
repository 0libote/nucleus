# Contributing to Nucleus

For a bug, include the commit and steps to reproduce with the [example board](web/example.json). For a feature, describe the task you want to make easier. Follow the [security policy](SECURITY.md) for confidential reports.

## Design principles

The author chooses the content, order and semantic icons. Nucleus owns spacing, typography and responsive layout. Keep the editor and [agent format](DASHBOARD.md) in sync. A new widget needs editor controls, validation and an export round-trip test.

Keep credentials outside the board. Use measured readings for service health and show when data is unavailable.

## Check a change

Use stable Rust with rustfmt and Clippy. Rebuild after changing embedded web assets.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo run --locked -- check web/example.json
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-features
```

Run `cargo audit` for dependency changes. For deployment changes, run the [LAN](deploy/README.md), [session](deploy/login/README.md) and [uptime](UPTIME.md) integration checks on an isolated Linux host. They create disposable credentials and state.

For UI work, compare the same example data, viewport and theme before and after. For performance work, describe the workload and repeat measurements. See the [Linux benchmarks](benchmarks/README.md) and [shared polling benchmark](benchmarks/POLLING.md).

Keep pull requests focused. Explain the problem, what changed and how you checked it. Use fictional data in screenshots and remove private information from logs.
