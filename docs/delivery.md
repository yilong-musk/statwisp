# Implementation and verification plan

## Prototype verification

The workspace contains a native desktop executable and a one-shot measurement probe. The checks below include the executable, libraries, examples and tests.

| Target | Check completed | Still requires native execution |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | Formatting, Clippy, unit tests, WSL2 probe, Xvfb recovery using the extracted DEB, Wayland-only checks and WSLg surface commits | Verify placement, interaction and real tray hosts in X11 and Wayland sessions |
| `x86_64-pc-windows-gnu` | Windows portable ZIP, desktop, probe and [shell checks](#windows-host-check) | Mixed DPI, Explorer restart, sustained resource measurements and distribution |
| `x86_64-pc-windows-msvc` | Cross-target compiler check | Link, sample and exercise the Windows shell |
| `aarch64-apple-darwin` | Native release build, probe, [AppKit rendering, input and resource checks](#macos-host-check) | Spaces transitions, mixed scaling, sustained idle resources and clean-machine installation |

Install the [desktop prerequisites](../README.md#prerequisites) on each native runner. Run the following commands from the workspace root with Rust 1.100.1, then exercise the [desktop checklist](platforms.md).

```sh
cargo check --locked --workspace --all-targets
cargo run --locked --example probe -- config/statwisp.example.toml
cargo run --locked
```

For a supplemental Windows check on Linux, run the following commands.

```sh
rustup target add x86_64-pc-windows-msvc
cargo check --locked --workspace --all-targets --target x86_64-pc-windows-msvc
```

### macOS host check

On 2026-12-17, an M1 Pro Mac running macOS 27.3 (26C5035r) at 2× scale ran the native AppKit release. Formatting, Clippy with warnings denied and six workspace tests in both debug and release profiles passed. The probe returned all eight readings.

The [overlay menu](images/macos-menu.png) stayed open after the initial focus change. Switching **Compact menu bar** on and off updated a disposable settings file immediately. The narrow layout occupied 142 points and the template CPU icon occupied 36 points. Pausing replaced the live readings with dashes.

After resuming, removing RAM in [Metrics](images/macos-metrics.png) reduced the overlay width from 300 to 253 points. Reset restored all eight readings and the original width. Switching compact mode on and off from the native status menu preserved an 85% opacity draft while the file retained 80% until Save. A second launch restored a hidden overlay and the context menu quit the process.

One automated run missed a popup after returning to the readings. A subsequent run opened six consecutive menus on the first attempt. Repeat the focus check while other applications are active.

The local arm64 DMG passed verification. The packaging script mounted the image read-only, checked the ad hoc signature and ran the bundled help and version commands. These checks do not cover notarization or installation on another Mac.

#### Native resource comparison

Each mode ran in a fresh process with all eight metrics sampled once per second. Each row covers 30 one-second intervals after six seconds of warm-up. CPU is the change in process user and system time from `proc_pid_rusage`, converted with the Mach timebase and divided by elapsed time. A full core is 100%. Memory columns show medians from `ri_resident_size` and `ri_phys_footprint`. The baseline was `b69ec49`.

| Mode | Median CPU | 95th percentile CPU | Resident MiB | Physical footprint MiB |
| --- | ---: | ---: | ---: | ---: |
| Overlay and menu bar, before | 2.90% | 7.66% | 76.8 | 18.1 |
| Overlay and menu bar, after | 1.72% | 4.12% | 73.4 | 17.3 |
| Menu bar only, before | 1.91% | 2.60% | 69.6 | 15.3 |
| Menu bar only, after | 1.37% | 2.30% | 68.3 | 14.8 |
| CPU icon only, before | 0.51% | 1.66% | 64.5 | 13.7 |
| CPU icon only, after | 0.40% | 1.29% | 63.1 | 12.9 |

Host load varied between runs. Both layouts with live readings still exceeded the [CPU review thresholds](#resource-measurement), and both menu-only modes exceeded the resident memory threshold. A ten-second sample of an intermediate build showed AppKit drawing additional status item snapshots and the network provider resolving interface names on each refresh. The longer idle protocol, drive hot-plug and transitions between Spaces remain unverified.

#### Bulk network counters and menu bar updates

The same Mac exposed 24 interfaces. For 30 consecutive snapshots, every receive and transmit counter from the Darwin interface table fell between two `sysinfo` readings taken immediately before and after the table read. An exact interface filter returned one record and a missing name returned none.

The following pairs compare the first native optimization above with bulk network sampling and a layer-backed menu bar image view. Each fresh process ran all eight metrics once per second for 16 seconds after five seconds of warm-up. The readings occupied 142 points in both builds and the icon occupied 36 points. CPU and memory use the same definitions as above.

| Mode | Median CPU | Resident MiB | Physical footprint MiB |
| --- | ---: | ---: | ---: |
| Overlay and menu bar, before | 1.36% | 71.8 | 15.7 |
| Overlay and menu bar, after | 1.06% | 72.4 | 16.0 |
| Menu bar only, before | 1.00% | 67.1 | 13.8 |
| Menu bar only, after | 0.86% | 67.8 | 13.9 |
| CPU icon only, before | 0.38% | 61.9 | 11.7 |
| CPU icon only, after | 0.08% | 61.8 | 11.7 |

The largest improvement came with the icon alone. Average sampler thread CPU in that mode fell from 0.35% to 0.06% of one core. Memory stayed close to the previous measurements, with small increases in both layouts showing live text. AppKit still captured status item snapshots during a ten-second profile. Removing RAM switched the menu bar to a wider layout and resetting restored the narrow layout. Both displayed the selected readings. Multi-display updates remain unverified.

The packaged arm64 application ran separately for 30 one-second intervals per mode after five seconds of warm-up. Both layouts with live text exceeded the CPU review thresholds. Both menu-only layouts exceeded the resident memory threshold. The runs are shorter than the idle protocol and host load varied. macOS physical footprint and Windows private working set have different accounting rules.

| Packaged mode | Median CPU | 95th percentile CPU | Resident MiB | Physical footprint MiB |
| --- | ---: | ---: | ---: | ---: |
| Overlay and menu bar | 1.37% | 1.80% | 73.8 | 16.7 |
| Menu bar only | 1.12% | 1.44% | 66.6 | 14.8 |
| CPU icon only | 0.12% | 0.26% | 63.7 | 12.7 |

#### Earlier macOS checks

The following observations predate the native UI migration.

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

On 2026-12-17, the Windows 10.0.26300.9974 host ran the portable x64 GNU release with the Win32 overlay and GDI taskbar. The default configuration used all eight readings at one-second intervals and 96 DPI. Each mode started in a new process. An 18-second warm-up preceded 60 seconds of active sampling. Paused checks lasted 20 seconds after five seconds of settling time.

| Mode | Average CPU, one core | Median working set | Median private commit | Million cycles per second |
| --- | ---: | ---: | ---: | ---: |
| Overlay, taskbar and tray | 1.15% | 86.1 MiB | 18.5 MiB | 25.72 |
| Same windows, paused | 0.55% | 90.5 MiB | 18.3 MiB | 16.68 |
| Tray only | 0.26% | 64.0 MiB | 15.7 MiB | 9.38 |
| Tray only, paused | 0.00% | 64.0 MiB | 15.7 MiB | 0.25 |

The previous renderer with the same sampling and taskbar optimizations averaged 2.16% of one core with both windows visible, a 183.0 MiB median working set and 66.2 MiB private commit. Tray-only cycles rose from 8.62 to 9.38 million per second despite lower reported CPU time. Host load varied and Windows CPU time has coarse resolution at these rates. These short checks leave the [longer idle protocol](#resource-measurement) outstanding. The new tray working set still exceeds the 40 MiB review threshold.

#### Windows counter refresh comparison

The same host repeated the active checks with the native renderer before and after separating network discovery from counter updates. The tray-only check used the same sampler in a build with an experimental taskbar change. The taskbar observer stayed off in that mode. Part of that check overlapped a separate desktop test. The final two-window measurement and a 30-second tray-only repeat ran separately with the original taskbar implementation. Each row reports counters for one process.

| Mode | Average CPU, one core | Median working set | Median private commit | Process Mcycles/s | Sampler Mcycles/s |
| --- | ---: | ---: | ---: | ---: | ---: |
| Tray only, before | 0.391% | 64.1 MiB | 15.7 MiB | 11.47 | 10.29 |
| Tray only, after | 0.156% | 64.0 MiB | 15.6 MiB | 3.67 | 2.38 |
| Tray only, final package (30 seconds) | 0.208% | 64.0 MiB | 15.6 MiB | 4.73 | 3.22 |
| Both windows and tray, before | 1.015% | 84.4 MiB | 18.0 MiB | 25.26 | 7.65 |
| Both windows and tray, after | 0.833% | 89.5 MiB | 18.5 MiB | 19.09 | 2.49 |

The sampler used fewer cycles in both modes. With both windows visible, process cycles fell by 24% and median working set grew by 5.1 MiB. Both end-of-run private working set readings were 16.6 MiB. Host CPU load averaged 40% before and 45% after.

With both windows paused for 20 seconds, the sampler consumed zero cycles in both builds. Process CPU rose from 0.156% to 0.625% of one core across those checks. Taskbar and background activity varied between runs. Replacing structure events with repeated button scans also incurred substantial overhead, so the final build retains the original taskbar observer. The sampler resumed when requested.

All four adapter names matched the previous provider. Its receive and transmit counters fell between the new provider's readings immediately before and after the comparison. A selected adapter produced valid rates across rediscovery and an unavailable name produced no rate.

#### Windows memory comparison

On the same GTX 1050 host, the native builds above and the updated x64 GNU package each ran with all eight readings at one-second intervals. Each run used a fresh process, 14 seconds of warm-up and 30 seconds of measurements. Working set and private commit are medians. Private working set comes from the Windows process counter at the end of each run.

| Mode | Working set | Private working set | Private commit | Process Mcycles/s |
| --- | ---: | ---: | ---: | ---: |
| Tray only, before | 63.9 MiB | 14.3 MiB | 15.5 MiB | 3.88 |
| Tray only, after | 52.5 MiB | 3.6 MiB | 4.9 MiB | 3.93 |
| Both windows and tray, before | 88.7 MiB | 16.3 MiB | 17.9 MiB | 40.45 |
| Both windows and tray, after | 75.4 MiB | 5.6 MiB | 7.2 MiB | 30.00 |

The previous driver library accounted for 12.3 MiB of private resident pages. All 24 paired NVAPI and NVML samples agreed on graphics utilization and VRAM to the KiB. Multi-GPU fallback still needs hardware testing. The updated windows skip file-drop registration. Thin LTO, one code generation unit and symbol stripping reduced the Windows executable from 7.07 MiB to 1.88 MiB.

Shared pages still account for about 49 MiB of the tray working set, which exceeds the 40 MiB review threshold. CPU time averaged 0.052% and 0.104% of one core in the two tray runs and 1.46% and 1.25% with both windows. Windows CPU time resolution and varying host load limit comparisons over these short runs.

#### Windows redraw and idle checks

On 2026-12-17, the same Windows host ran x64 GNU release builds before and after retaining the GDI bitmap and replacing the Windows filesystem watcher with a named event. The default layout ran sequentially with ten seconds of warm-up and 45 seconds of sampling at one-second intervals. Host CPU averaged 28% and 27%. The overlay comparison ran both versions concurrently in separate sessions on the same desktop for 45 seconds after relaunching each hidden instance and resuming sampling.

| Active layout | Average CPU, one core | Process Mcycles/s | Main thread Mcycles/s | Median private commit |
| --- | ---: | ---: | ---: | ---: |
| Overlay, taskbar and tray, before | 0.764% | 22.14 | 9.63 | 7.56 MiB |
| Overlay, taskbar and tray, after | 0.521% | 15.79 | 6.21 | 6.82 MiB |
| Overlay and tray, before | 0.486% | 9.54 | 6.43 | 5.45 MiB |
| Overlay and tray, after | 0.278% | 7.70 | 4.84 | 5.48 MiB |

In a paired 15-second check with only the tray visible and sampling paused, process cycles fell from 273,000 to 5,800 per second. CPU time rounded to zero for both. With both windows visible and paused, process cycles rose from 7.28 to 15.23 million per second in separate 15-second checks. The second overlapped compilation and host CPU rose from 25% to 59%. Both the sampler and the new restore thread recorded zero cycles in that run. Shell activity remains variable. Repeat the [idle protocol](#resource-measurement) before drawing conclusions about sustained resource use.

A diagnostic build replayed five fixed reading changes in medium Classic and small Graphite at 96 DPI. All 20 overlay and taskbar captures matched forced full repaints byte for byte, including shorter numbers, unit changes and a missing GPU reading.

![Live StatWisp panel captured on Windows](images/windows-overlay.png)

The following checks on 2026-12-16 covered the earlier desktop renderer on Windows 10.0.26300.9974 at 1920 × 1080 and 96 DPI. Rust 1.100.1 and MinGW linked the x64 GNU executable in WSL.

The probe returned CPU, RAM, disk read and write rates, network rates, GPU usage and VRAM on two consecutive runs. The GeForce GTX 1050 reported 1107 MiB of 2048 MiB used in both the probe and `nvidia-smi` during the first check. The monitor displayed all eight readings in a 352 × 136 client area. Panel and tray readings updated together. The checks covered pause and resume, saving to a disposable TOML file, tray commands, quit and a second launch while hidden. Three hide/show cycles and a relaunch preserved the position and left a single interactive instance. Windows click-through remains disabled.

After the interaction checks, one process snapshot showed a 191 MiB working set and 57 MiB of private committed memory. The working set warrants a release-build measurement under the protocol below.

The [taskbar readings](images/windows-taskbar.png) occupy a transparent 208 × 40 window on the same display. Native checks covered live updates with the overlay hidden, pause and resume, left-click visibility toggling, the shared right-click menu on the overlay, taskbar readings and tray icon, and saving the taskbar switch off and on. A second run with an existing configuration lacking the taskbar table showed the same sample on the Graphite strip and small overlay, with rounded rates and abbreviated units in the taskbar. Crowded taskbars, full-screen transitions, mixed DPI and Explorer restart still need testing.

For each of the three right-click menus, clicking a separate test window dismissed the menu and delivered the first click to that window. The check passed both when the target took focus and when it declined activation.

The [visibility switches](images/windows-menu.png) passed all four combinations on Windows. With both off, a restart left the tray icon available to restore the taskbar widget, which could then restore the overlay. Switching the widget off while editing opacity preserved the pending edit and left the saved opacity unchanged until Save.

The [metrics editor](images/windows-metrics.png) opened from the overlay, taskbar and Settings. In the small Windows layout, removing RAM reduced the overlay from 248 to 209 logical pixels and the taskbar from 208 to 183. Moving CPU between download and upload separated the network rates. Removing all but disk writes produced widths of 82 and 29, with the same window handles throughout the edits. The selection survived a restart. Reset restored the eight defaults. A separate edit from Settings preserved a pending opacity change until Save.

The taskbar covered the original strip for 126–447 ms when raised in three trials. After attaching the strip to the taskbar, the same strip window remained under the center hit test through four raises, a click in empty taskbar space and two clock button invocations. Screen captures confirmed that the readings kept updating.

The overflow chevron expanded from 32 to 57 pixels during animation at 96 DPI. After classifying tray buttons by their horizontal centers, 48 consecutive chevron invocations kept the same strip window visible in all 342 samples. The chevron extended past the tray boundary in 167 samples.

### Linux status host test

Use the default `x11` feature with Xvfb, xauth, dbus-run-session, Cairo and the X11 libraries. Linux CI runs the test on the workspace binary. The Release workflow sets `STATWISP_TEST_BINARY=/usr/bin/statwisp` to run both launches against the installed DEB. To run locally, use the following command from the workspace root.

```sh
cargo test --locked -p statwisp --test status_host -- --ignored
```

The test starts a private display and session bus with a simulated StatusNotifier watcher. It starts hidden, pauses, relaunches while paused and resumes through the D-Bus menu. It reads the X11 input region to verify click-through and recovery via the menu, a second launch and watcher loss. It then restores the watcher, hides the recovered overlay, quits and checks that the configuration is unchanged. Actual panel behavior still needs KDE and GNOME sessions.

The [earlier overlay capture](images/overlay.png) comes from a separate Xvfb session without a status host. That run exercised the context menu from the header and the lower edge, mouse and keyboard selection, dismissal, opening settings and quitting. Hide is unavailable without a host.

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
