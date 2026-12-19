# Contributing to StatWisp

## Report a bug

Include the steps to reproduce it, what you expected and what happened. Give the revision, OS version, display scale and, on Linux, the desktop environment and display protocol. For tray issues, mention whether a status icon appeared. For a missing reading, include the output of `cargo run --locked --example probe`.

Remove personal paths, interface names and unrelated desktop content from screenshots, logs and configuration excerpts.

## Find the code

| Area | Entry points |
| --- | --- |
| Metric types and rate calculations | [statwisp-core](crates/statwisp-core/src/lib.rs), which uses only the standard library |
| Sampling and diagnostics | [Sampler](crates/statwisp/src/lib.rs), [GPU provider](crates/statwisp/src/gpu.rs) and [probe](crates/statwisp/examples/probe.rs) |
| Scheduling and presentation | [Worker](crates/statwisp/src/runtime.rs) and [shared view](crates/statwisp/src/view.rs) |
| Configuration | [Parser and writer](crates/statwisp/src/settings.rs) and [embedded defaults](config/statwisp.example.toml) |
| Standalone CLI | [Commands](crates/statwisp/src/cli.rs) |
| Full window | [Rune client](crates/statwisp-rune/README.md) and [host controller](crates/statwisp/src/desktop/rune.rs) |
| Desktop | [Event loop](crates/statwisp/src/desktop/mod.rs), [panel](crates/statwisp/src/desktop/panel.rs), [tray](crates/statwisp/src/desktop/tray.rs) and [Windows taskbar](crates/statwisp/src/desktop/taskbar.rs) |

Read the [project rules](AGENTS.md) and [architecture](docs/architecture.md) before editing. Keep code and general documentation in English. Prefer type constraints and lint checks for invariants that can be enforced at compile time.

## Verify a change

Install the [build prerequisites](README.md#prerequisites) and run these checks from the workspace root.

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo clippy --locked --no-default-features --features cli --all-targets -- -D warnings
cargo clippy --locked --features full --all-targets -- -D warnings
cargo fmt --manifest-path crates/statwisp-rune/Cargo.toml -- --check
cargo clippy --locked --manifest-path crates/statwisp-rune/Cargo.toml --all-targets -- -D warnings
cargo test --locked --workspace
```

For changes to the Linux desktop, also check the Wayland-only build.

```sh
cargo clippy --locked --workspace --all-targets --no-default-features --features desktop -- -D warnings
```

The [X11 status host test](docs/delivery.md#linux-status-host-test) runs separately in a private Xvfb and D-Bus session. For UI changes, exercise the relevant [native desktop checks](docs/platforms.md#platform-evidence). Use a [local configuration copy](docs/usage.md#settings) when testing saves.

## Submit a change

Start a short-lived branch from the latest `main`. Open a pull request against `main` when you want CI to run. New pushes supersede earlier CI runs on the same PR or on `main`. Manual and tag runs are independent of these push runs. You can also start CI manually from the Actions tab.

CI skips the three native builds for PRs that only change files under `docs/`, the README, contribution guide, agent instructions or PR template. Code and workflow changes, pushes to `main`, tags and manual runs always run the full checks. Each platform caches Rust dependencies between runs, except on tags.

Keep each pull request focused. Explain the user-visible effect, list the checks you ran and identify any untested platforms. Include a cropped screenshot for visual changes. When changing the configuration format, update the [reference](docs/architecture.md#configuration-and-storage) and check that older settings still load.

## Merge a pull request

Anyone can open a PR. Only people with write access can merge it or enable auto-merge for that PR. No approving review is required.

Resolve open review threads and any merge conflicts, then wait for the Linux, macOS and Windows checks to pass. Repository administrators can bypass the [branch rules](https://github.com/yilong-musk/statwisp/rules/29702193) only when merging a PR.

Choose **Squash and merge** or **Rebase and merge**. For a squash merge, GitHub defaults to the PR title and description for the commit message. To merge automatically once the requirements are met, select **Enable auto-merge** on the PR while checks are pending.

GitHub deletes the merged branch in this repository. Switch back to `main` locally and run `git pull --ff-only`.

The branch rules block direct pushes, force pushes and deletion of `main`. When renaming a CI job or changing a runner label, update the required check names in the ruleset as part of the change.
