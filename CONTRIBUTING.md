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

## Publishing

The [Publish workflow](.github/workflows/publish.yml) builds on native Linux AMD64 and ARM64 runners. Both builds must pass the uptime lifecycle and container smoke tests before a channel moves. Each push to `main` builds a nightly. The workflow moves the `nightly` tag to the built commit and refreshes one GitHub prerelease with fixed download names. Keep that tag and prerelease mutable. A superseded build skips the channel update.

To publish a stable release, create and push one new tag on the intended commit after the workflow is on `main`. For example, replace `v1.2.3` with the next version.

```sh
git tag v1.2.3 origin/main
git push origin v1.2.3
```

Use either `v1.2.3` or `1.2.3` once per version. Let the workflow create the GitHub Release and generate its notes. The tag sets the version in Cargo metadata, both binaries and the image labels. Backfills get their own image tag and release while the highest stable version retains `latest`.

After publication, the workflow advances the Cargo manifest and lockfile on `main` if behind. The original Git tag and GitHub’s automatic source snapshots retain the tagged files. Use the attached `nucleus-<version>-source.tar.gz` for the stamped source. If branch rules block the bot push, run `python3 .github/scripts/version.py v1.2.3 --sync` on a branch and merge the two Cargo files through normal review.

Actions needs write access to packages and repository contents. Confirm the GHCR package allows public pulls before advertising anonymous access. A private package requires authentication even when the repository is public.
