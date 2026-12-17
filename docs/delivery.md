# Implementation and verification plan

## Prototype verification

The workspace contains a GPUI desktop executable and a one-shot measurement probe. The checks below include the executable, libraries, examples and tests.

| Target | Check completed | Still requires native execution |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | Formatting, Clippy, unit tests, WSL2 probe, Xvfb panel and status host checks, Wayland-only build | Verify placement, interaction and real tray hosts in X11 and Wayland sessions |
| `x86_64-pc-windows-gnu` | Native Windows desktop, probe, six unit tests and [shell checks](#windows-host-check) | Mixed DPI, Explorer restart, sustained resource measurements and distribution |
| `x86_64-pc-windows-msvc` | Debug type check from Linux with GPUI's placeholder shaders | Compile shaders, link, sample and exercise the Windows shell |
| `aarch64-apple-darwin` | [Native release build](#macos-host-check), Metal shaders, GPU and disk counters, menu bar, click-through recovery, settings, local app bundle and DMG | Desktop and full-screen Spaces transitions, idle resource baseline, signing, notarization and clean-machine testing |

Install the [desktop prerequisites](../README.md#prerequisites) on each native runner. Run the following commands from the workspace root with Rust 1.100.1, then exercise the [desktop checklist](platforms.md).

```sh
cargo check --locked --workspace --all-targets
cargo run --locked --example probe -- config/statwisp.example.toml
cargo run --locked
```

For a supplemental Windows check on Linux, put `llvm-rc` on `PATH` and run the following commands. Use the Windows SDK and `fxc.exe` for native shader verification.

```sh
rustup target add x86_64-pc-windows-msvc
cargo check --locked --workspace --all-targets --target x86_64-pc-windows-msvc
```

### macOS host check

On 2026-12-16, an M1 Pro Mac with 16 GiB of memory ran the ARM64 release build on macOS 27.3 (26C5035r) with Xcode 27.1, Metal Toolchain 27A266a and Rust 1.100.1. Formatting, Clippy with warnings denied and six tests in both debug and release profiles passed. The probe returned all eight readings. Both the probe and a separate IOKit registry query reported 851 MiB of system memory in use by the GPU during one check. GPU utilization varied between samples.

![StatWisp on an Apple silicon Mac with network, CPU, RAM, GPU, shared memory and disk readings](images/macos-overlay.png)

The read-only APFS system volume and its Data volume both reported the same cumulative bytes from IOKit. A 128 MiB write with a full sync in a one-second sample produced about 256 MiB/s before the fix and about 128 MiB/s after switching to per-device IOKit counters. Other system activity contributes to these rates.

The menu bar allowed pause, resume, hide and quit. A second launch restored the hidden overlay without resuming paused sampling. With the built-in and external displays at 2×, relaunching with a saved position on the external display restored its display UUID and logical offsets. The status item could disappear on a crowded menu bar. The application menu restored the window from a hidden launch. Command-comma opened Settings and Command-Q quit the app. An opacity, skin and size draft survived multiple sampling intervals and the file changed only on Save. Relaunching loaded the small layout.

The [menu bar widget](images/macos-menu-bar.png) occupied 238 points with eight readings on the external display. On the crowded built-in display, AppKit reported the item occluded and the [narrow layout](images/macos-menu-bar-narrow.png) showed the same eight readings in 142 points. The icon-only setting used 36 points. Checks covered left-click overlay toggling, right-click pause and resume, opening Metrics, removing readings, resetting the selection and switching icon mode.

With click-through and all Spaces enabled, a macOS accessibility hit test at the monitor center reached the application underneath. A second launch restored input. Command-comma opened an interactive Settings window. Saving a change to compact mode and returning to the monitor reapplied click-through. Restore Interaction returned input to the same process. AppKit accepted the all-Spaces flag. Switching between desktops and full-screen apps still needs manual verification.

Run [the macOS packaging script](../packaging/macos.sh) from the workspace root. It generates the app icon, signs the bundle ad hoc and verifies the disk image. The DMG checksum matched and the bundled app passed strict signature verification. A copy of the app launched from a temporary folder after the image was ejected. This local test does not cover Gatekeeper on another Mac, upgrades or notarization.

#### Mac resource observations

Before the menu bar widget was added, with the overlay hidden, the compact status item occupied 36 points and the regular item occupied 70 points with a two-digit CPU percentage. Both tooltips included CPU, RAM and network rates. Two sequential 45-second checks with eight seconds of warm-up and one-second sampling gave the following results. System load varied, so these are preliminary observations.

| Menu bar mode | Median CPU (one core) | 95th percentile CPU | Median resident memory |
| --- | ---: | ---: | ---: |
| Compact | 0.22% | 0.92% | 64.2 MiB |
| CPU title | 1.93% | 2.83% | 76.1 MiB |

Earlier development runs used AC power, Metal and a one-second interval. The machine was busy, including periods of full CPU utilization. Isolated instances overlapped while testing menus and packaging. The following measurements predate the new IOKit counters and compact menu option. Repeat on an idle machine before making release decisions.

| Mode | Samples | Median CPU (one core) | 95th percentile CPU | Median resident memory |
| --- | ---: | ---: | ---: | ---: |
| Menu bar only | 300 | 1.08% | 1.91% | 65.5 MiB |
| Stationary overlay | 300 | 2.13% | 2.96% | 74.2 MiB |
| Paused with overlay hidden | 60 | 0.00% | 0.01% | 73.1 MiB |

Active runs warmed up for about a minute. The paused spot check followed menu interaction with five seconds of settling time. CPU uses the change in user and system time from `proc_pid_rusage`, converted with the Mach timebase and divided by elapsed monotonic time. Memory uses `ri_resident_size`. Both active CPU medians and menu-only resident memory exceed the [initial review thresholds](#resource-measurement).

### Windows host check

On 2026-12-16, the Windows 10.0.26300.9974 host ran the x64 GNU development build on a 1920 × 1080 display at 96 DPI. Rust 1.100.1 and MinGW linked the executable in WSL. Windows compiled all 16 GPUI 0.3 shader entry points with `D3DCompile` from `d3dcompiler_47.dll`, using the vertex and pixel shader 4.1 profiles. The build used those objects through `GPUI_SHADERS_DIR`.

![Live StatWisp panel captured on Windows](images/windows-overlay.png)

The probe returned CPU, RAM, disk read and write rates, network rates, GPU usage and VRAM on two consecutive runs. The GeForce GTX 1050 reported 1107 MiB of 2048 MiB used in both the probe and `nvidia-smi` during the first check. The monitor displayed all eight readings in a 352 × 136 client area. Panel and tray readings updated together. The checks covered pause and resume, saving to a disposable TOML file, tray commands, quit and a second launch while hidden. Three hide/show cycles and a relaunch preserved the position and left a single interactive instance. Windows click-through remains disabled.

After the interaction checks, one process snapshot showed a 191 MiB working set and 57 MiB of private committed memory. The working set warrants a release-build measurement under the protocol below.

The [taskbar readings](images/windows-taskbar.png) occupy a transparent 208 × 40 window on the same display. Native checks covered live updates with the overlay hidden, pause and resume, left-click visibility toggling, the shared right-click menu on the overlay, taskbar readings and tray icon, and saving the taskbar switch off and on. A second run with an existing configuration lacking the taskbar table showed the same sample on the Graphite strip and small overlay, with rounded rates and abbreviated units in the taskbar. Crowded taskbars, full-screen transitions, mixed DPI and Explorer restart still need testing.

For each of the three right-click menus, clicking a separate test window dismissed the menu and delivered the first click to that window. The check passed both when the target took focus and when it declined activation.

The [visibility switches](images/windows-menu.png) passed all four combinations on Windows. With both off, a restart left the tray icon available to restore the taskbar widget, which could then restore the overlay. Switching the widget off while editing opacity preserved the pending edit and left the saved opacity unchanged until Save.

The [metrics editor](images/windows-metrics.png) opened from the overlay, taskbar and Settings. In the small Windows layout, removing RAM reduced the overlay from 248 to 209 logical pixels and the taskbar from 208 to 183. Moving CPU between download and upload separated the network rates. Removing all but disk writes produced widths of 82 and 29, with the same window handles throughout the edits. The selection survived a restart. Reset restored the eight defaults. A separate edit from Settings preserved a pending opacity change until Save.

The taskbar covered the original strip for 126–447 ms when raised in three trials. After attaching the strip to the taskbar, the same strip window remained under the center hit test through four raises, a click in empty taskbar space and two clock button invocations. Screen captures confirmed that the readings kept updating.

The overflow chevron expanded from 32 to 57 pixels during animation at 96 DPI. After classifying tray buttons by their horizontal centers, 48 consecutive chevron invocations kept the same strip window visible in all 342 samples. The chevron extended past the tray boundary in 167 samples.

### Linux status host test

Use the default `x11` feature with Xvfb, xauth, dbus-run-session, the X11 libraries and a GPUI-compatible graphics driver. Linux CI runs the test on the workspace binary. The Release workflow sets `STATWISP_TEST_BINARY=/usr/bin/statwisp` to run both launches against the installed DEB. To run locally, use the following command from the workspace root.

```sh
cargo test --locked -p statwisp --test status_host -- --ignored
```

The test starts a private display and session bus with a simulated StatusNotifier watcher. It starts hidden, pauses, relaunches while paused and resumes through the D-Bus menu. It reads the X11 input region to verify click-through and recovery via the menu, a second launch and watcher loss. It then restores the watcher, hides the recovered overlay, quits and checks that the configuration is unchanged. Actual panel behavior still needs KDE and GNOME sessions.

The [GPUI overlay capture](images/overlay.png) comes from a separate Xvfb session without a status host. That run exercised the context menu from the header and the lower edge, mouse and keyboard selection, dismissal, opening settings and quitting. Hide is unavailable without a host.

## Shared milestones

Advance Windows, macOS and Linux through the same sequence. Each milestone has an observable exit condition on every target. Track unsupported window features explicitly using the [platform contracts](platforms.md).

| Stage | Deliverable | Exit condition |
| --- | --- | --- |
| 0 · Sampling | Typed snapshot, interface deltas, validated TOML, command-line probe | Compare two native readings under idle and load with each OS monitor. Document RAM and interface scope differences. |
| 1 · Status item | Add the desktop binary, main loop, worker and native menu. Provide a basic interactive fallback when no host exists. | CPU, RAM and rates update from one sampler. Pause, resume and Quit work while the overlay is hidden. Confirm recovery after panel restart. |
| 2 · Overlay | On-demand rendering, text, drag area, opacity and supported placement options | Status and overlay show values from the same sample. Confirm scale changes, fallback rendering, closed-window recovery and no background frame loop. |
| 3 · Preferences | Settings editor, atomic saves, instance recovery, optional click-through | Invalid edits preserve the previous file. A relaunch restores interaction. Unavailable options have a visible explanation. |
| 4 · Distribution | Native Windows package, macOS application bundle and Linux desktop package | Clean-machine installation, launch, upgrade, removal and resource checks pass. Record signing and package prerequisites per OS. |

Stage 0 has Linux, Windows and macOS sampling evidence. Stages 1 and 2 have a working prototype and require further native verification. Stage 3 includes an editor, atomic saves, reload, single-instance recovery, placement persistence and click-through on macOS and X11. Xvfb runs exercised draft retention, saving, external edit conflicts, reloading, reopening near the screen edge and recovery from out-of-bounds placement. The local macOS bundle covers part of Stage 4. Full desktop acceptance and distribution remain pending.

### Settings acceptance

Use a disposable configuration file on each desktop. Edit the interval, interface selection and opacity, then wait for two samples. Confirm that the draft survives and the file stays unchanged until Save. Pause sampling and save. Check that the pause state survives and relaunch to verify persisted values. Change a value externally and try saving a conflicting draft. Verify that the external file survives, then reload it. Repeat with a malformed file and verify that the previous active settings remain in effect. Additional hardware sensors, custom panel integrations, login startup and third-party extensions remain outside this first sequence.

## Resource measurement

The following values are proposed review thresholds for the production desktop binary. They are not benchmark results. Capture a baseline before tuning or committing to release limits.

1. Use a release build at a one-second interval on an idle machine. Record hardware, power mode, OS build, display backend, scale and renderer.
2. Measure the process with only the status item, then with one stationary overlay, then paused. Allow one minute of warm-up and record five minutes per case. Test interactive dragging separately.
3. Calculate CPU from process CPU seconds divided by wall seconds, multiplied by 100. One fully occupied logical core counts as 100%. Record the median and the 95th percentile over one-second samples.
4. Report resident memory using the OS-native measure and label it. Record GPU allocation separately where available. Compare deltas within a platform and watch for growth through 100 show/hide cycles.
5. Capture the monotonic delay between snapshot completion and UI consumption. Count worker samples and redraws separately. Exercise shutdown with the longest configured period.

| Indicator | Initial review threshold |
| --- | --- |
| Median CPU usage | Below 0.5% of one core in tray mode and 1% with a stationary overlay |
| Resident memory | Investigate above 40 MiB in tray mode or 100 MiB with one overlay |
| Update delay | 95th percentile below 250 ms from sample completion to UI consumption |
| Idle behavior | One scheduled sampling cycle per period. No scheduled sampling while paused and no continuous rendering while hidden |
| Exit | Below one second during a normal sampling wait at a ten-second interval |

If measurements exceed the thresholds, first compare the probe, tray-only mode and overlay mode. Check sensor cost, wakeups and graphics allocations separately before changing the stack.

## Checks by change type

Run formatting, Clippy with warnings denied, and focused tests on each native runner. Keep rate arithmetic and schema invariants in small deterministic checks. Use the compiler to enforce crate boundaries and explicit command handling. Exercise native menus, compositor policies, suspend and scaling with the desktop checklist. A missing native run stays marked untested.
