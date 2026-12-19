# StatWisp

StatWisp is a Rust system monitor for macOS, Windows and Linux. Choose the edition that fits your workflow.

| Edition | Included | Configuration |
| --- | --- | --- |
| CLI | Standalone `statwisp-cli` for snapshots, continuous output and JSON | [CLI commands](docs/usage.md#command-line) or TOML |
| Lite | CLI, tray, floating overlay and platform status widgets | CLI or TOML, then **Reload file** |
| Full | Lite plus a separate Rune window for live readings, metrics and settings | CLI, TOML or the main window |

[Run from source](#run-from-source) · [Build a macOS app](#build-a-local-macos-app) · [User guide](docs/usage.md) · [Updates](docs/usage.md#update-statwisp) · [Configuration](docs/architecture.md#configuration-and-storage)

| macOS | Windows |
| :---: | :---: |
| <img src="docs/images/macos-overlay.png" width="358" alt="Mac overlay with GPU usage and shared memory"> | ![Windows overlay with GPU usage and dedicated video memory](docs/images/windows-overlay-default.png) |
| <img src="docs/images/macos-menu-bar.png" width="317" alt="Live readings in the macOS menu bar"> | ![Live readings beside the Windows notification area](docs/images/windows-taskbar-default.png) |

The default view shows download and upload speeds, CPU, RAM, GPU and disk activity. Windows and Linux also show graphics memory by default. On Apple silicon, add **Shared** from **Metrics…** to see GPU memory usage. Add disk transfer rates or CPU and GPU frequency and power where supported. Choose which readings to show and in what order. StatWisp samples local counters once a second by default and keeps no sample history. Menus and settings default to English. Metric labels always use English. Switch to Simplified or Traditional Chinese in [Settings](docs/usage.md#settings).

## Platform status

StatWisp is a prototype. See the [release guide](docs/releases.md) for package formats, verification and signing status. The [verification notes](docs/delivery.md) list tested environments and remaining work.

| Platform | Desktop integration | GPU readings |
| --- | --- | --- |
| [macOS](docs/usage.md#macos-controls) | Menu bar meters with an optional icon-only mode. The Dock icon follows the main window. The overlay supports click-through and all Spaces. | Apple silicon reports utilization and **Shared** memory when available. GPU readings are unavailable on Intel Macs. |
| [Windows](docs/usage.md#windows-taskbar) | Tray icon and a widget on the primary horizontal taskbar. The widget hides when space runs out. | NVIDIA usage and VRAM via NVAPI with an NVML fallback. |
| [Linux](docs/platforms.md#linux) | [Overlay](docs/images/overlay.png) on X11 and Wayland. The tray needs a StatusNotifier host. Click-through requires X11 input shapes and an active tray. | NVIDIA usage and VRAM via NVML. |

## Run from source

### Prerequisites

Install [rustup](https://rustup.rs/). The [toolchain file](rust-toolchain.toml) selects Rust 1.100.1, rustfmt and Clippy.

- **macOS** requires Xcode and its Swift compiler.
- **Windows** requires the MSVC toolchain and Windows SDK.
- **Linux** uses Pango and Cairo with X11 or Wayland. On Ubuntu, install the following build and runtime dependencies.

```sh
sudo apt install build-essential pkg-config libcairo2-dev libpango1.0-dev libx11-dev libx11-xcb-dev libxcursor-dev libxi-dev libxrandr-dev \
  libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev
```

### Start the monitor

Run the standalone CLI from the repository root without desktop dependencies.

```sh
cargo run --locked --no-default-features --features cli --bin statwisp-cli -- snapshot --json
```

In a graphical desktop session, run Lite with `cargo run --locked`. For Full, quit any running desktop instance and build both executables in the same directory.

```sh
cargo build --release --locked --manifest-path crates/statwisp-rune/Cargo.toml --target-dir target
cargo run --release --locked --features full --bin statwisp
```

For a Wayland-only Linux build, use `cargo run --locked --no-default-features --features desktop` to skip X11 and `libxkbcommon-x11-dev`.

CPU usage and transfer rates appear after one full sampling interval. A reading that stays at `--` is unavailable. See [how to read the meters](docs/usage.md#read-the-meters) for units and driver requirements.

### Build a local macOS app

From the repository root on your Mac, run the [packaging script](packaging/macos.sh) and open the app.

```sh
./packaging/macos.sh
open target/dist/full/StatWisp.app
```

The script builds for the host architecture and writes the CLI tarball, Lite and Full DMGs, and their app bundles to `target/dist/`. Use `target/dist/lite/StatWisp.app` to run Lite. The app uses an ad hoc signature for local testing. Public distribution still requires Developer ID signing and notarization.

## Using StatWisp

Full opens a [live overview](docs/usage.md) with **Manage metrics** and **Settings**. Close the window to keep monitoring in the background. Choose **Open StatWisp** from the status menu or the overlay’s right-click menu to bring it back. Choose **Quit** from either menu to stop the app. Lite starts directly in the background. Use `statwisp --edition` to identify the desktop build.

| Task | Action |
| --- | --- |
| Move the overlay | Drag its header. |
| Show or hide the overlay | Right-click the overlay and turn off **Overlay**. Use the tray or menu bar to show it again. |
| Choose and reorder readings in Full | Open [Metrics…](docs/usage.md#choose-and-order-metrics). Changes save immediately. |
| Change appearance or sampling in Full | Open [Settings…](docs/usage.md#settings), adjust the skin, size, opacity, interval or network interfaces, then choose **Save**. |
| Pause or resume | Choose **Pause sampling** or **Resume sampling** from the menu. |
| [Restore interaction](docs/usage.md#restore-the-overlay) | Launch StatWisp again in the same desktop session, even if click-through is enabled or the status item is hidden. |

On first launch, StatWisp uses the [built-in defaults](config/statwisp.example.toml). Use `statwisp-cli config path` to see the default file path. The [configuration reference](docs/architecture.md#configuration-and-storage) lists file locations, keys and valid ranges.

### Check readings without a desktop session

The probe takes two samples, prints the readings and exits without writing settings. Run it with the defaults or pass a TOML file.

```sh
cargo run --locked --example probe
cargo run --locked --example probe -- config/statwisp.example.toml
```

## Development

- [Contributing](CONTRIBUTING.md) covers the workspace layout, development checks and bug reports.
- [Architecture](docs/architecture.md) and [technology decisions](docs/technology.md) explain how the sampler, interface and native controls work together.
- [Platform checklist](docs/platforms.md) and [verification notes](docs/delivery.md) track desktop behavior and release readiness.

## License

StatWisp is available under the [MIT License](LICENSE).
