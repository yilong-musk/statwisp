# StatWisp

StatWisp is a desktop system monitor written in Rust with [GPUI](https://www.gpui.rs/). Keep CPU, RAM, GPU, VRAM, disk activity and network speeds in view while you work. The floating overlay, native status menu and Windows taskbar widget share one set of readings.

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
| macOS | Overlay and menu bar implementation. Native build and desktop behavior still need verification. |

GPU and VRAM readings require the NVIDIA driver’s NVML library on Windows or Linux. Unavailable readings show `--`. CPU usage and transfer rates need one full sampling interval.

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
