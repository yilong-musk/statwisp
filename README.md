# StatWisp

StatWisp is a desktop system monitor written in Rust with [GPUI](https://www.gpui.rs/). Keep CPU, RAM, GPU, graphics memory, disk activity and network speeds in view while you work. The floating overlay, native status menu and Windows taskbar widget share one set of readings.

| Floating overlay | Windows taskbar |
| --- | --- |
| ![Classic overlay with network speeds and six meters](docs/images/overlay.png) | ![Compact readings beside the Windows notification area](docs/images/windows-taskbar.png) |

Choose which readings to show, rearrange them, and adjust the size, colors and opacity. StatWisp samples local counters once a second by default. It keeps no sample history.

## Platform status

StatWisp is a prototype. Build it from source and see the [verification notes](docs/delivery.md) for tested environments and remaining work.

| Platform | Current support |
| --- | --- |
| Windows | Overlay, tray icon and a widget that fits beside the notification area on a horizontal primary taskbar. The widget hides when space runs out. |
| Linux | X11 and Wayland overlays. A D-Bus StatusNotifier host enables the tray. Click-through requires X11 input shapes and a working tray. |
| macOS | Live menu bar meters with an automatic two-row layout for limited space, an optional icon-only mode and a floating overlay with click-through and Spaces controls. Tested on Apple silicon. A local build script produces an app bundle and disk image. |

On Apple silicon, **GPU** shows utilization and **Shared** shows system memory in use by the GPU when the driver exposes these counters. Windows and Linux use the NVIDIA driver’s NVML library for GPU and VRAM readings. Unavailable readings show `--`. CPU usage and transfer rates need one full sampling interval.

## Run from source

### Prerequisites

Install [rustup](https://rustup.rs/). The [toolchain file](rust-toolchain.toml) selects Rust 1.100.1, rustfmt and Clippy. Run all commands from the workspace root.

- **Windows** requires the MSVC toolchain and Windows SDK with `fxc.exe`.
- **macOS** requires Xcode with the Metal toolchain.
- **Linux** requires a graphics driver compatible with GPUI. On Ubuntu, install the build dependencies with the following command.

```sh
sudo apt install build-essential pkg-config libfontconfig1-dev \
  libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev
```

### Start the monitor

Start StatWisp from a terminal in a graphical desktop session.

```sh
cargo run --locked
```

For a Wayland-only Linux build, use `cargo run --locked --no-default-features`. This skips the X11 backend and its `libxkbcommon-x11-dev` dependency.

Drag the header to move the overlay. **Right-click the overlay** to choose metrics, open settings, pause sampling or quit. If you lose access to the overlay, launch StatWisp again in the same session to restore it.

The app starts with built-in defaults if you have no [per-user settings file](docs/architecture.md#configuration-and-storage). To try a custom file, follow the [settings guide](docs/usage.md#settings).

### Build a local macOS app

With the Rust and Xcode prerequisites installed, run the following commands on the Mac that will use StatWisp.

```sh
./packaging/macos.sh
open target/dist/StatWisp.app
```

The script builds for the host architecture and writes the app, a DMG with an Applications shortcut and a SHA-256 checksum to `target/dist/`. The app uses an ad hoc signature for local testing. Public distribution still requires Developer ID signing and notarization.

![StatWisp showing GPU usage and shared memory on Apple silicon](docs/images/macos-overlay.png)

![Live network, CPU, RAM, GPU, shared memory and disk readings in the Mac menu bar](docs/images/macos-menu-bar.png)

Click the menu bar readings to show or hide the overlay. Right-click for detailed readings, **Metrics…** and sampling controls. In the app, press **⌘,** for Settings or **⌘Q** to quit. If the status icon is hidden, reopen StatWisp from the Dock or choose **StatWisp → Restore Interaction**. See [macOS controls](docs/usage.md#macos-controls) for menu bar and overlay options.

### Check readings without a desktop session

The probe takes two samples, prints one line and exits without writing settings. It uses built-in defaults unless you supply a file.

```sh
cargo run --locked --example probe
cargo run --locked --example probe -- config/statwisp.example.toml
```

## Documentation

- [User guide](docs/usage.md) covers meters, display options, the taskbar and overlay recovery.
- [Configuration reference](docs/architecture.md#configuration-and-storage) lists file locations, defaults and valid ranges for the [example TOML](config/statwisp.example.toml).
- [Architecture](docs/architecture.md) and [technology decisions](docs/technology.md) explain how sampling, rendering and native controls fit together.
- [Platform checklist](docs/platforms.md) and [verification notes](docs/delivery.md) describe native testing and release goals.

## Contributing

See the [contribution guide](CONTRIBUTING.md) for the workspace layout, development checks and details to include in a bug report.

## License

StatWisp is available under the [MIT License](LICENSE).
