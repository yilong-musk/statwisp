# Technology decisions

CLI, Lite and Full share one measurement path. The desktop choices below are in use. They remain subject to the [native acceptance checks](platforms.md). The workspace [lockfile](../Cargo.lock) pins dependencies across all targets.

## Decisions at a glance

| Concern | Selection | Status |
| --- | --- | --- |
| Application language | Rust 2024, toolchain 1.100.1, Cargo workspace, resolver 3 | In use |
| Measurements | `sysinfo 0.40.4`, Windows network counters via `sysinfo 0.32.1` and graphics via `nvapi 0.1.4` and `nvml-wrapper 0.12.1`, Linux graphics via `singe-nvml 0.2`, and macOS counters via `iokit 0.7` and `sysctl 0.7` | In use |
| Configuration | `toml_edit` with `serde` for validation and edits, `tempfile` for replacement | In use |
| Scheduling | One standard-library worker, interruptible command channel, latest-value slot | In use |
| Desktop lifecycle | `winit` event loop with typed user events and explicit quit | In use |
| Tray and native menus | `tray-icon` with its menu API, Linux KSNI backend | In use |
| Windows taskbar | Win32 child window, `winsafe` for geometry and positioning, `uiautomation` for button bounds | In use |
| Session recovery | Standard file lock with a Windows named event or native filesystem events through `notify` elsewhere | In use |
| Window placement | Disposable JSON state through `serde_json` | Where supported |
| Overlay and context menu | Shared Rust layout with GDI, AppKit and Cairo renderers | In use |

These choices apply to the resident desktop host. Full uses a [separate Rune client](../crates/statwisp-rune/README.md) and lockfile for the main window.

All application logic, UI definitions and target-specific adapters are written in Rust. Window servers and system libraries provide the platform integration. This design does not require a bundled browser, JavaScript runtime or second application language. The workspace forbids unsafe blocks in first-party crates. Review any future need for a narrow native adapter before changing that lint.

## 1. Use an independent measurement layer

Keep one long-lived [System](https://docs.rs/sysinfo/0.40.4/sysinfo/struct.System.html) per sampler. Read cumulative network counters to handle timing drift and resets explicitly. On Windows and Linux, keep a long-lived `Disks` instance and refresh only the volume I/O counters. Compute disk activity from the physical disk `_Total` instance on Windows and per device on Linux and macOS.

Windows uses `wmi 0.18.4` for raw physical disk, processor and energy counters. It can read CPU package power from a compatible LibreHardwareMonitor or OpenHardwareMonitor WMI provider. Linux reads block device statistics, hwmon and powercap counters from sysfs. NVML supplies optional NVIDIA graphics clock and power readings on both platforms. If the power query fails, the sampler requests up to three seconds of total power samples and averages the newest second to account for delayed batches. Apple silicon initializes `macmon 0.12.3` on demand for CPU and GPU sensors.

The [Windows network sampler](../crates/statwisp/src/network.rs) pins the network feature of `sysinfo 0.32.1` as `interface-counters`. Its separate refresh method reads known interfaces with `GetIfEntry2`. Version 0.40.4 also enumerates adapter addresses on each refresh. Remove the extra dependency when the main provider supports counter-only refreshes.

The [macOS adapter](../crates/statwisp/src/macos.rs) reads network byte counters from the Darwin interface table. If the table is unavailable or malformed, it uses `sysinfo` for that sample. It reads IOKit counters from retained physical storage drivers. It repeats discovery after ten seconds or a failed counter or membership check. On Apple silicon it caches the accelerator service and reads utilization and shared memory from its performance statistics. If the service stops returning statistics, the next sample looks it up again.

The [GPU adapter](../crates/statwisp/src/gpu.rs) reads NVIDIA utilization and memory on the worker. Windows tries the system NVAPI library first. It uses NVAPI only when it finds one physical GPU and can read both counters at startup. Used VRAM is the difference between the dedicated memory available to applications and the amount currently free. The meter uses total physical VRAM as its scale.

On Windows with multiple NVIDIA GPUs or incomplete NVAPI support, the sampler falls back to NVML device 0. The Windows binding retains support for the v2 memory query without the expanded vGPU bindings in 0.13. Linux uses NVML device 0 through a binding that resolves functions on demand. Keep the v2 memory query on both platforms to exclude driver reservations from used VRAM. A missing driver leaves GPU and VRAM unavailable.

Maintaining three separate OS collectors would duplicate units, error handling and reset logic. Importing a terminal application's state would couple sensor lifetime to a particular UI. When a platform needs a more accurate provider, compare simultaneous measurements and document the discrepancy before adding it.

The [source adapter](../crates/statwisp/src/lib.rs) and [pure calculations](../crates/statwisp-core/src/lib.rs) can be exercised without a display server. The workspace locks a tested version. Dependency upgrades must repeat the native sample checks, especially after changes to memory semantics or interface naming.

## 2. Wait for native events

The [desktop](../crates/statwisp/src/desktop/mod.rs) implements `winit::application::ApplicationHandler`. Its main thread owns the windows, menus and input state. An event proxy delivers sampling notifications, tray commands and host changes to that thread.

The event loop waits until the active reading expires or a native event arrives. Pausing cancels the expiry deadline. Closing the final window keeps the tray responsive, and quitting releases the tray and stops the worker.

## 3. Share a tray abstraction and retain native behavior

Use [tray-icon](https://docs.rs/tray-icon/latest/tray_icon/) and its re-exported menu types. It provides a common event path for the Windows notification area, AppKit status items and Linux StatusNotifierItem. On Linux disable the default features and enable `ksni`. Inspect the resolved feature tree to ensure no dependency re-enables the GTK backend. Create the status item after the main loop has started, especially on macOS.

The [macOS menu bar adapter](../crates/statwisp/src/desktop/tray/menu_bar.rs) uses a layer-backed `NSImageView` beneath the status button’s mouse tracking view. A blank image reserves the native button width. Only layout changes replace this spacer, so updating the readings avoids resizing the button. It shares compact number formatting, column grouping, status labels and meter colors with the Windows taskbar. It skips image replacement when only unselected readings change. The selected metrics determine the width, which stays the same when the menu bar becomes crowded.

Pass the current readings, icon level, tooltip and menu labels to each adapter. Keep native menu objects on their owner thread. Do not assume a successful constructor means a panel is displaying the icon. If the host cannot be monitored, keep the interactive window available.

On Linux the [host observer](../crates/statwisp/src/desktop/host.rs) uses `zbus` to receive watcher ownership changes and host signals. The tray backend checks for a registered host when constructing the item. Losing the host releases the item and restores an interactive panel. A later registration reuses the same sampler.

On Windows the [taskbar observer](../crates/statwisp/src/desktop/taskbar/shell.rs) reads the primary taskbar and notification area rectangles and requests button bounds in a single UI Automation query on a separate COM thread. Geometry checks run every second or every three seconds while paused. Structure notifications and a periodic rescan refresh button bounds. The event loop attaches the strip as a child of the primary taskbar so the readings stay visible when Explorer raises the taskbar. It skips unchanged layouts and retries failed attachments on the next check. Positioning uses taskbar client coordinates while the context menu uses screen coordinates. Unknown geometry leaves the tray menu available.

## 4. Draw only when the display changes

The [panel](../crates/statwisp/src/desktop/panel.rs) uses the shared metric order, formatted readings and [palette](../crates/statwisp/src/desktop/panel/palette.rs). Its layout produces a short list of rectangles and labels whenever a redraw is requested. Monitor and taskbar updates compare the selected readings and status to their previous values. Sampling leaves open editors alone.

The [Windows renderer](../crates/statwisp/src/desktop/gdi.rs) draws with GDI and copies the finished bitmap to the window. The [macOS renderer](../crates/statwisp/src/desktop/macos.rs) draws an AppKit image using native text metrics. The [Linux renderer](../crates/statwisp/src/desktop/linux.rs) uses Pango for text layout and font fallback, draws with Cairo and presents a software buffer through X11 or Wayland. The desktop creates no GPU rendering device or continuous frame timer.

On macOS each window and the menu bar strip keep their own AppKit drawing resources. They reuse fonts, palette colors and the last measured string in each text position. Size and scale changes invalidate the window image. While AppKit reports the monitor fully occluded, samples still update the menu bar. The monitor requests a redraw when it becomes visible again.

The default `x11` feature enables X Shape input control and [window opacity](../crates/statwisp/src/desktop/x11.rs). Wayland stays enabled with `--no-default-features --features desktop`. Its compositor controls placement and stacking.

If creating the monitor fails, a working tray offers a retry. If no control surface remains, startup fails with a diagnostic.

## 5. Treat settings as a versioned input

Resolve the per-user configuration root with `dirs`. Use [Serde](https://serde.rs/container-attrs.html) with unknown-field rejection and [toml_edit](https://docs.rs/toml_edit/0.25/toml_edit/) for both parsing and editing. A single file is sufficient for scalar preferences and interface names. The example is parsed in tests to catch schema drift. Only a validated draft can become active. Preserve document formatting around edited values and use a temporary file in the destination directory. An unsupported schema must remain readable by its original application version.

## Revisit after the first native prototype

- Verify menu updates during sleep, lock, session changes and panel restarts. Measure whether dynamic icons impose avoidable shell work.
- Verify focus, scaling, accessibility and transparency on native desktops before adding custom window effects.
- [Measure](delivery.md#resource-measurement) the tray, monitor and taskbar separately to isolate sampling, shell integration and drawing costs.
