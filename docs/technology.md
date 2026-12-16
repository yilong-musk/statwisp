# Technology decisions

The probe and desktop prototype share one measurement path. The desktop choices below are in use. They remain subject to the [native acceptance checks](platforms.md). The workspace [lockfile](../Cargo.lock) pins dependencies across all targets.

## Decisions at a glance

| Concern | Selection | Status |
| --- | --- | --- |
| Application language | Rust 2024, toolchain 1.100.1, Cargo workspace, resolver 3 | In use |
| Measurements | `sysinfo 0.40.4` with `system`, `network` and `disk`, plus `nvml-wrapper 0.13` on Windows and Linux and `iokit 0.7` on macOS | In use |
| Configuration | `serde` derive and `toml` for validation, `toml_edit` for edits and `tempfile` for replacement | In use |
| Scheduling | One standard-library worker, interruptible command channel, latest-value slot | In use |
| Desktop lifecycle | `gpui_platform` application with explicit quit and a `futures` channel | In use |
| Tray and native menus | `tray-icon` with its menu API, Linux KSNI backend | In use |
| Windows taskbar | GPUI tool window, `winsafe` for geometry and positioning, `uiautomation` for button bounds | In use |
| Session recovery | Standard file lock and native filesystem events through `notify` | In use |
| Window placement | Disposable JSON state through `serde_json` | Where supported |
| Overlay and settings editor | Native `gpui` elements, canvas and window APIs | In use |

All application logic, UI definitions and target-specific adapters are written in Rust. Native window systems, graphics drivers and system libraries are normal dependencies. This design does not require a bundled browser, JavaScript runtime or second application language. The workspace forbids unsafe blocks in first-party crates. Review any future need for a narrow native adapter before changing that lint.

## 1. Use an independent measurement layer

Keep one long-lived [System](https://docs.rs/sysinfo/0.40.4/sysinfo/struct.System.html) and [Networks](https://docs.rs/sysinfo/0.40.4/sysinfo/struct.Networks.html) per sampler. Read [cumulative network counters](https://docs.rs/sysinfo/0.40.4/sysinfo/struct.NetworkData.html) to handle timing drift and resets explicitly. On Windows and Linux, keep a long-lived `Disks` instance and refresh only the volume I/O counters. Apply the same delta calculation to all disk counters.

The [macOS adapter](../crates/statwisp/src/macos.rs) reads storage driver statistics from IOKit on each sample to handle device changes. On Apple silicon it caches the accelerator service and reads utilization and shared memory from its performance statistics. If the service stops returning statistics, the next sample looks it up again.

The [GPU adapter](../crates/statwisp/src/gpu.rs) loads the NVIDIA driver library once per sampler on Windows and Linux. It reads utilization and memory in the worker without spawning a helper process. A missing driver leaves GPU and VRAM unavailable.

Maintaining three separate OS collectors would duplicate units, error handling and reset logic. Importing a terminal application's state would couple sensor lifetime to a particular UI. When a platform needs a more accurate provider, compare simultaneous measurements and document the discrepancy before adding it.

The [source adapter](../crates/statwisp/src/lib.rs) and [pure calculations](../crates/statwisp-core/src/lib.rs) can be exercised without a display server. The workspace locks a tested version. Dependency upgrades must repeat the native sample checks, especially after changes to memory semantics or interface naming.

## 2. Use GPUI for the application lifecycle

The [desktop](../crates/statwisp/src/desktop/mod.rs) starts [GPUI](https://docs.rs/gpui/latest/gpui/) through its official [platform crate](https://docs.rs/gpui_platform/latest/gpui_platform/). Both crates use the 0.3 release line. Upgrade them together and repeat the native checks because the API is still evolving.

GPUI owns the main thread and window lifecycle. Explicit quit keeps the foreground task alive when the user hides the last window. A `futures` channel forwards menu commands, host changes and worker wakeups. The task waits for the next event or a GPUI timer for the active sample’s expiry. This keeps the tray responsive while paused without a polling loop.

## 3. Share a tray abstraction and retain native behavior

Use [tray-icon](https://docs.rs/tray-icon/latest/tray_icon/) and its re-exported menu types. It provides a common event path for the Windows notification area, AppKit status items and Linux StatusNotifierItem. On Linux disable the default features and enable `ksni`. Inspect the resolved feature tree to ensure no dependency re-enables the GTK backend. Create the status item after the main loop has started, especially on macOS.

The [macOS menu bar adapter](../crates/statwisp/src/desktop/tray/menu_bar.rs) draws an AppKit image in the existing status button. It shares compact number formatting, column grouping, status labels and meter colors with the Windows taskbar. It skips image replacement when only unselected readings change. When AppKit reports an occluded status window with a visible menu bar, the adapter pairs adjacent readings until the screen or metric selection changes.

Pass the current readings, icon level, tooltip and menu labels to each adapter. Keep native menu objects on their owner thread. Do not assume a successful constructor means a panel is displaying the icon. If the host cannot be monitored, keep the interactive window available.

On Linux the [host observer](../crates/statwisp/src/desktop/host.rs) uses `zbus` to receive watcher ownership changes and host signals. The tray backend checks for a registered host when constructing the item. Losing the host releases the item and restores an interactive panel. A later registration reuses the same sampler.

On Windows the [taskbar observer](../crates/statwisp/src/desktop/taskbar/shell.rs) reads the primary taskbar and notification area rectangles and requests button bounds in a single UI Automation query on a separate COM thread. While enabled it checks once per second, including during sampling pauses. The GPUI foreground task attaches the strip as a child of the primary taskbar so the readings stay visible when Explorer raises the taskbar. It skips unchanged layouts and retries failed attachments on the next check. Positioning uses taskbar client coordinates while the context menu uses screen coordinates. Unknown geometry leaves the tray menu available.

## 4. Build the panel from native GPUI elements

The [panel](../crates/statwisp/src/desktop/panel.rs) uses `div` and flex layout for controls, labels and meters. GPUI canvas paths draw the pulse mark and direction arrows. The overlay places leading network rates in the header for selections of four or more metrics. The remaining metrics use equal columns with a label, ten stacked segments and a numeric reading with its unit. The taskbar computes its width from the same ordered list and fits it into the most recent free space reported by the shell observer. The shared view computes the number of lit segments and formats values for the panel and tray. The [skin palette](../crates/statwisp/src/desktop/panel/palette.rs) defines colors for the monitor, context menu and settings. Settings preview the draft skin while the monitor uses the saved selection. The root requests a transparent background and applies the configured alpha to the panel fill. Text and indicators retain their own colors. GPUI handles composition, GPU resources and input for all pages. The application uses no additional widget framework.

On Linux the default `x11` feature enables GPUI's X11 backend and a [small adapter](../crates/statwisp/src/desktop/x11.rs) that uses `raw-window-handle` and `x11rb` to correct initial placement, request pinning and configure the X Shape input region. Wayland support stays enabled when building with `--no-default-features`. The compositor controls stacking there.

A visible panel requests a window from GPUI. When creation returns an error, a working tray offers a retry. If no control surface remains, startup fails with a diagnostic. Hiding the panel releases its window. GPUI may retain platform and graphics resources for the lifetime of the application.

The two GPUI crates reduce the number of rendering APIs maintained by StatWisp. The Linux platform crate still pulls in a graphics backend and its transitive dependencies. Review `cargo tree --locked -p statwisp` and [measure](delivery.md#resource-measurement) resident memory, startup and idle work separately.

## 5. Treat settings as a versioned input

Resolve the per-user configuration root with `dirs`. Use [Serde](https://serde.rs/container-attrs.html) with unknown-field rejection and [TOML](https://docs.rs/toml/latest/toml/). A single file is sufficient for scalar preferences and interface names. The example is parsed in tests to catch schema drift. Only a validated draft can become active. Preserve document formatting around edited values and use a temporary file in the destination directory. An unsupported schema must remain readable by its original application version.

## Revisit after the first native prototype

- Verify menu updates during sleep, lock, session changes and panel restarts. Measure whether dynamic icons impose avoidable shell work.
- Verify focus, scaling, accessibility and transparency on native desktops before adding custom window effects.
- Compare the cost of the default renderer against a software-only rendering experiment if the measured budget is exceeded. Keep sensor and menu code unchanged during that comparison.
