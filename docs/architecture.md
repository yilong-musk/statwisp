# Desktop architecture

**Scope** · One resident host per desktop session, an independent command line and an optional Rune client. Windows, macOS and Linux share the same release milestones. The [platform contracts](platforms.md) specify each desktop's behavior.

## What the user sees

The [CLI](../crates/statwisp/src/cli.rs) and desktop share the sampler, configuration schema, validation and atomic writes. The CLI build disables desktop dependencies. Lite compiles the widget host with no main window. Full adds the [host controller](../crates/statwisp/src/desktop/rune.rs) and ships the [Rune client](../crates/statwisp-rune/README.md) in a separate process. Only the client links Rune. It displays the live overview, metric list and settings using data from the host. Closing the window releases the client process, including its Dock icon on macOS. The status item, overlay and sampler remain in the host.

The default overlay shows two network rates and four meters on macOS (214 × 116). Windows and Linux include a fifth meter for graphics memory (253 × 116). A user can hide the overlay, pause measurements, reload settings, restore interaction or quit from the status menu. The monitor’s [right-click menu](../crates/statwisp/src/desktop/panel/menu.rs) uses the same item order on all platforms. The overlay switch comes first when a status item is available. Windows and macOS add a second switch for taskbar or menu bar readings. All platforms then offer pause or resume, reload, update checks and quit. Full also offers the overview, metric editing and settings. The panel retains the open menu across sample updates. On Windows the overlay, taskbar and tray share the same context menu. Visibility switches save immediately, preserving pending edits in Settings. Left-clicking the tray icon opens its native menu with recovery controls.

[Overlay on Windows](images/windows-overlay-default.png) · [Right-click menu](images/windows-menu.png)

The tray icon encodes CPU in coarse steps. The Mac menu bar displays selected readings by default. The overlay’s Menu bar widget switch and the status menu’s Compact menu bar option control the same preference with opposite states. Both shortcuts save only the compact preference and synchronize it with an open Settings draft. Native status menus contain only actions. The tooltip shows CPU, RAM, network rates and selected CPU sensors. On macOS it also includes GPU usage, graphics memory, selected GPU sensors, disk activity and transfer rates.

On Windows a [taskbar window](../crates/statwisp/src/desktop/taskbar.rs) shows the selected metrics independently of overlay visibility. The strip shares the overlay’s direction arrows, meter order and segment colors. It adapts contrast to the Windows system theme and combines adjacent segments in pairs on short taskbars. It uses the same commands as the tray. The taskbar has its own window handle and never writes overlay placement.

The [Windows taskbar observer](../crates/statwisp/src/desktop/taskbar/shell.rs) checks shell geometry and full-screen coverage every second, or every three seconds while paused. It coalesces UI Automation structure changes and scans button bounds when the layout changes. A ten-second rescan catches missed notifications. If the subscription fails, the observer scans on each check.

Each Windows renderer retains one GDI bitmap, the previous drawing commands, fonts and brushes. With a stable layout it repaints only changed rectangles, including any overlapping layers. A size, scale or layout change triggers a full repaint. Every paint request still copies the complete bitmap to the window so exposed areas are restored. The taskbar readings use color-key transparency. Windows passes clicks on those transparent pixels to Explorer, so a second window at 1/255 opacity covers the same rectangle and routes clicks to the strip. Both windows move and hide together. Hiding the last window drops its drawing resources immediately. The status icon and sampler can run alone.

## Ownership and dependency direction

```mermaid
flowchart LR
    OS[Local OS counters] --> Sampler[Sampler worker]
    Sampler -->|Snapshot| Slot[Latest value]
    Slot -->|SampleReady| Loop[Native event loop]
    Native[Native actions] -->|Command| Loop
    Loop -->|Status view| Tray[Tray or menu bar]
    Shell[Windows taskbar observer] -->|Available space| Loop
    Loop -->|Status view| Taskbar[Windows taskbar readings]
    Loop -->|Request redraw| Main[Main window]
    Loop -->|Request redraw| Overlay[Overlay]
    Loop -->|Pause, resume, configure, stop| Sampler
    Config[Validated settings] --> Loop
    Storage[Per-user files] -->|Startup or reload| Config
```

| Owner | Contract | State today |
| --- | --- | --- |
| `statwisp-core` | Defines `Snapshot`, `Rates`, `Counters` and per-device deltas. Depends only on `std`. | Implemented |
| `statwisp::Sampler` | Owns persistent system sources and the previous counters. Returns a value without retaining a UI reference. | Used by the worker and the synchronous probe |
| `statwisp::settings` | Parses and validates a complete versioned TOML file. | Validated drafts, atomic saves and explicit reload |
| `statwisp::runtime` | Owns the sampler worker, control channel, latest sample and stale deadline. | Implemented |
| `statwisp::desktop` | Runs the native event loop, receives events and owns the status item and optional window handles. | Desktop prototype |
| `statwisp::view` | Maps one snapshot to status text, icon level, units and overlay values. | Implemented |

The application depends on the core. Keep platform libraries and configuration syntax in the application. A new sensor supplies values through the sampler. A new view consumes snapshots without opening a sensor. Extract a third crate only when there is another consumer or a dependency that must be isolated.

The [panel](../crates/statwisp/src/desktop/panel.rs) lays out controls and meters in logical pixels. The [window adapter](../crates/statwisp/src/desktop/window.rs) routes input through the same rectangles used to draw controls. Each platform draws the resulting text and rectangles with its own renderer. The [metrics editor](../crates/statwisp/src/desktop/rune/forms.rs) shares the main window with Settings. Edits update the active configuration and the metric list in any pending settings draft, leaving unrelated fields untouched.

## Measurement contract

A snapshot carries a monotonic `Instant`, optional CPU, RAM and GPU percentages, graphics memory usage and its meter reference in bytes, optional disk activity and transfer rates, and optional CPU and GPU frequency (MHz) and power (W). All desktop views use the same snapshot and formatting rules. Convert bytes per second to binary units at display time. The command-line probe prints raw B/s.

| Input | Rule | Missing or discontinuous data |
| --- | --- | --- |
| CPU | On Windows with fewer than 64 available logical processors, compute busy time from changes in idle, kernel and user times. Other configurations use the aggregate from `sysinfo`. Display 0–100%. | Suppress the first result, invalid deltas, non-finite values and samples outside the timing window. |
| RAM | Compute 100 × used bytes / total bytes. | A zero denominator or missing system source yields `None`. |
| GPU | Windows uses NVAPI for a single supported NVIDIA GPU. Other Windows configurations and Linux read utilization and used/total VRAM on NVML device 0. On Apple silicon, use the IOAccelerator utilization and in-use system memory counters. Physical RAM sets the scale for the Shared meter. | Each reading can be missing independently. Omit VRAM if the total is zero or used exceeds total. |
| CPU and GPU sensors | Poll selected sensors on the worker. Convert package energy deltas to watts using the meter interval when available. | Ignore invalid energy deltas and leave unsupported readings empty. |
| Disk activity | Windows uses the physical disk `_Total` counter. Subtract the change in idle time from the elapsed counter time and divide by that interval. Linux and macOS use the largest per-device busy fraction based on block device I/O time and summed read and write durations, respectively. | Skip new and reset counters. Clamp activity to 0–100%. |
| Disk rates | Divide cumulative byte deltas by actual elapsed seconds. On macOS, use IOBlockStorageDriver registry IDs, excluding virtual interfaces. Each device counts once across all APFS volumes, even when unmounted. Linux counts mounted devices once by device ID, falling back to the mount source when the ID is unavailable. Windows uses mounted volumes. | Keep idle devices on macOS. Skip volumes with two zero counters elsewhere. A device set change or counter reset invalidates one interval. |
| Network | For each selected interface, subtract previous cumulative counts, sum deltas, divide by actual elapsed seconds. | Empty, renamed, added, removed or reset counters invalidate one interval. Preserve a genuine zero. |
| Timing | Take a fresh baseline after reconfiguration or resume. | Ignore CPU, disk and network deltas below the library minimum or above three configured periods. RAM, GPU and VRAM can still update. |

The [macOS sampler](../crates/statwisp/src/macos.rs) retains physical storage drivers and checks their registry membership and byte counters on every disk sample. It repeats discovery on the first disk sample after ten seconds or on the next sample after a driver disappears or fails to return counters. Newly attached disks can take up to one scan period plus a sampling interval to contribute rates.

The [Windows sampler](../crates/statwisp/src/windows.rs) refreshes I/O counters on known volumes each interval. It enumerates volumes again when the drive-letter mask changes or becomes unavailable, and on the first sample after ten seconds to catch folder mounts.

On Windows the [network sampler](../crates/statwisp/src/network.rs) discovers adapters on the first network sample and on the first sample at least ten seconds after each discovery. In between, it updates counters by interface ID. Rebuilding the list also picks up a replacement adapter with the same name. A disconnected adapter can appear idle until the next scan.

On Linux the sampler reads receive and transmit byte counters together from `/proc/net/dev`. On macOS a single `IFMIB_IFALLDATA` table supplies the interface names and both byte counters without enumerating addresses per interface. On either platform a read or parse failure discards partial results and falls back to `sysinfo` for the entire sample. With no interface filter the probe sums all interfaces exposed by the provider. This measures aggregate interface traffic. VPNs, bridges and loopback can count the same payload more than once. For a physical-link reading select the exact interface name. A filter matches the available names in its list and returns no network reading if none match.

Example: 15,000 additional received bytes over 1.5 seconds gives 10,000 B/s even when the requested period is one second. If an adapter vanishes at the next tick, both rate fields show `--` for one interval.

The [desktop binary](../crates/statwisp/src/desktop/mod.rs) owns the native adapters. The [runtime](../crates/statwisp/src/runtime.rs) passes a wakeup through a callback so it remains usable without a display. A populated slot represents a pending wakeup. Each restart advances a generation counter to discard in-flight results from an earlier sampling session.

## Runtime protocol for the desktop

1. Run the `winit` event loop on the main thread. Install menu callbacks before registering the status item. Open the panel when requested, when startup settings fail validation or when the status item is unavailable.
2. Create the sampler on its worker. Collect the selected metrics and any additional readings the tray icon and tooltip need. The command-line probe requests every metric. Without a tray, refresh only the sources needed by the selected metrics. Reuse disk and network counter maps across samples. Newly enabled CPU and rate sources require a fresh baseline. Wait for a control message or the next monotonic deadline. Skip missed ticks. Pause stops periodic work. Application resume and changes to sampling reset the active baseline.
3. Replace the latest update under a short-lived mutex. Send `SampleReady` only when the slot was empty. Post after unlocking. Stop the worker if delivery fails.
4. The main thread awaits a typed event or the stale deadline. The receiver takes the newest sample under the same lock. It formats a shared `View` after unlocking. Menu and window commands use the event channel directly and never overwrite one another.
5. Mark readings stale after three periods even when the worker stops. Pausing removes the deadline. A missing provider leaves the other metrics live.
6. Refresh the tray icon and tooltip when their readings change. Update native menu labels when the language, overlay visibility, renderer status or pause state changes. A status transition also refreshes the error and menu state. Settings and window commands still refresh the panel immediately. Hide removes the window while the event loop continues to handle tray commands. The application schedules no frame loop of its own.
7. Quit closes event delivery, wakes the worker, releases the native tray and panel on the main thread and joins the worker.

Window visibility, click-through and sampling are independent. Hiding a view does not pause the tray. Losing the final control path must force the visible overlay back into interactive mode. See [recovery cases](platforms.md#recovery-cases).

## Configuration and storage

The [example](../config/statwisp.example.toml) omits `metrics` so the desktop and probe load the [platform defaults](../crates/statwisp/src/settings.rs). The parser accepts schema 1 and rejects unknown keys. The `taskbar` and `macos` tables and the `overlay.skin` and `overlay.size` fields are optional for compatibility with existing files. The desktop keeps requested preferences separate from effective platform capabilities.

| Key | Default | Policy |
| --- | --- | --- |
| `language` | `"en"` | Optional desktop language. Choose `"en"`, `"zh-CN"` or `"zh-TW"`. |
| `metrics` | `download`, `upload`, `cpu`, `ram`, `gpu`, `disk_activity` | Windows and Linux also include `vram` before `disk_activity` by default. Optional ordered array of unique keys. Also accepts `read`, `write`, `cpu_freq`, `cpu_power`, `gpu_freq` and `gpu_power`. At least one entry is required. |
| `sampling.interval_ms` | 1000 | Integer from 500 through 10000. Reset the baseline on change. |
| `sampling.interfaces` | `[]` | Array of exact, nonblank interface names. An empty list selects all. |
| `taskbar.visible` | true | Show readings beside the Windows notification area when space permits. Other platforms preserve this value. |
| `overlay.visible` | true | Restore only when a usable control path remains. |
| `overlay.always_on_top` | true | Apply when supported. Reloading a changed pin preference recreates the panel. |
| `overlay.click_through` | false | Pass monitor clicks to the window underneath on macOS or X11 with a working status item. |
| `macos.all_spaces` | false | Request all desktop Spaces for the monitor only. |
| `macos.compact_menu_bar` | false | Replace live columns with a CPU icon and retain the tooltip and action menu. |
| `overlay.opacity_percent` | 80 | Integer from 20 through 100. Applies to the monitor window where supported. |
| `overlay.skin` | `"classic"` | Use `"classic"` or `"graphite"`. Older files open in Classic until a skin is saved. |
| `overlay.size` | `"medium"` | Select `"small"`, `"medium"` or `"large"`. See [overlay sizes](usage.md#settings) for dimensions with the default metrics. Width adapts to the selection. The main and confirmation windows have independent sizes. |

The [localized UI glossaries](../crates/statwisp/locales) document the interface strings for each language. The build generates a Rust struct from the English keys and initializes it for each language. Missing, extra and empty translations fail the build. The desktop embeds all three glossaries and refreshes cached labels on a language change, even while sampling is paused.

Default file locations use the current user's configuration directory.

| Platform | File |
| --- | --- |
| Windows | `%APPDATA%\StatWisp\statwisp.toml` |
| macOS | `~/Library/Application Support/StatWisp/statwisp.toml` |
| Linux | `$XDG_CONFIG_HOME/statwisp/statwisp.toml`, falling back to `~/.config/statwisp/statwisp.toml` |

The desktop reads settings at startup and on explicit reload. A missing default file uses the embedded example. A missing explicit path reports an error. Reload preserves pause state and applies changes to the saved overlay visibility. If parsing fails, show the error and leave the original untouched. Reject invalid edits before updating running state. The desktop owns the [editor](../crates/statwisp/src/desktop/rune/editor.rs) draft independently of sample delivery. The interface list includes configured names. The draft survives page changes and closing the main window. Reload replaces the draft only on success.

Save validates the draft, checks existing values against the active settings and edits the TOML document. A changed interface selection replaces the array, including any comments inside it. The writer re-parses the output, syncs a sibling temporary file and persists it before applying the new settings. New files use a no-clobber operation. Existing files use atomic replacement. The conflict check does not lock out concurrent writers. A failed save keeps the draft and current settings. Display-only changes preserve the sampling baseline.

## Session and window recovery

Before starting the worker, the [instance guard](../crates/statwisp/src/desktop/instance.rs) locks a file in a per-user directory keyed by desktop session and display variables. It prefers the runtime directory and falls back to local application data. A second launch creates a restore marker and signals a session-local event on Windows. The first process waits for that event on Windows or a filesystem notification on other platforms. It consumes the marker before forwarding the same restore command as the tray. The marker carries no payload. The operating system releases the lock on process exit.

The [placement store](../crates/statwisp/src/desktop/placement.rs) keeps logical offsets from the display origin and a monitor name in `statwisp/placement.json` under the user state directory, falling back to local application data. Linux normally uses `~/.local/state/statwisp/placement.json`. The monitor saves on hide and normal exit. Without saved placement the overlay starts near the top right to leave the main window clear. A missing display falls back to the primary display. The main window uses independent system placement. Wayland skips positioning.

Click-through requires a registered status item. The monitor uses AppKit’s `ignoresMouseEvents` on macOS and an empty input shape on X11. Settings and recovery open an interactive window. The controller recreates the window when its input mode changes, leaving the sampler intact.

## Application updates

The [update controller](../crates/statwisp/src/desktop/updates.rs) shares the desktop event loop and uses a separate worker during checks, downloads and installation. The monitor keeps running while the update window is open. The `[updates]` setting `auto_check` defaults to false. The last check time and skipped version live beside the placement file in `updates.json`. There is no resident updater, telemetry or sample history.

The [updater](../crates/statwisp/src/updater/mod.rs) contacts GitHub Releases through the system curl client over HTTPS. It accepts only newer stable versions and constructs asset paths from a fixed repository and the local installation type and edition. A compiled Ed25519 public key authenticates the manifest before the client trusts a package name, byte length or digest. The maximum package size is 128 MiB. The client checks the downloaded length and SHA-256 before invoking any installation tool.

Windows starts a short-lived PowerShell process that waits for the application to exit. The Linux portable and macOS installers stage a candidate on the destination filesystem and probe its version and edition before replacement. They retain a backup until the new process spawns. DEB updates use a PackageKit transaction on the system bus. The desktop releases its instance lock before relaunching with the original arguments. A successful process launch does not guarantee a healthy desktop session. See [release validation](releases.md#check-in-app-upgrades).
