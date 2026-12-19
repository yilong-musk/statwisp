# StatWisp Full window

This independent Rust workspace pins [Rune](https://github.com/anomalyco/rune/tree/8fba5ae961cb2eb6177e9027c61e83d9751e34ab) in its own manifest and lockfile. The host and CLI build without resolving this workspace.

From the repository root, build the client and host into the same directory. Exit any running desktop instance first.

```sh
cargo build --release --locked --manifest-path crates/statwisp-rune/Cargo.toml --target-dir target
cargo run --release --locked --features full --bin statwisp
```

The host starts the adjacent client on launch or when a menu opens a page. [The protocol](../statwisp/src/desktop/rune/protocol.rs) uses newline-delimited JSON over inherited pipes. A bounded queue keeps only the latest screen data while preserving focus requests. The client sends navigation requests, desired pause and overlay states, and button selections. The host validates the process ID and form revision before applying an action. The client has no sampler, configuration writer or update logic.

Close the window to end the client and leave monitoring running. The host retains unsaved settings. A missing or crashed client leaves the desktop widgets and CLI available. The host closes the pipe on exit and terminates an unresponsive client after a short grace period.

When updating Rune, refresh the lockfile and the bundled license and attribution files, then verify all three release builds.
