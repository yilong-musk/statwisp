# Using StatWisp

[Build and run StatWisp](../README.md#run-from-source) before following this guide. Run `statwisp --version` or `statwisp -V` to print the version without opening the desktop app.

## Command line

All editions include `statwisp-cli`. Run it from the extracted directory or add that directory to your PATH. The desktop packages place the CLI beside the host executable. On macOS the installed path is `/Applications/StatWisp.app/Contents/MacOS/statwisp-cli`.

```sh
statwisp-cli snapshot
statwisp-cli watch --json
statwisp-cli config path
statwisp-cli config show
statwisp-cli config set sampling.interval_ms 1500
statwisp-cli config set metrics '["download", "upload", "cpu", "ram"]'
statwisp-cli config set overlay.visible false
statwisp-cli config set language '"en"'
statwisp-cli config check
```

A snapshot waits one interval for rate counters. Watch prints one line per interval until interrupted. JSON uses numeric fields with units in their names and null for unavailable or unsampled values. The CLI runs its own sampler, even when desktop sampling is paused.

The examples use shell quoting for TOML values. Use `--config PATH` before the command to choose another file. **config show** prints the effective settings, **config check** validates an existing file and **config set** validates and writes a change, creating the file if needed. See the [configuration reference](architecture.md#configuration-and-storage) for all keys. In a running desktop session, choose **Reload file** to apply CLI changes. This also replaces unsaved changes in Full.

## Desktop editions

Lite starts the status item and any enabled widgets. It has no main window. In Full, a separate Rune window opens on **Overview**. It shows the same readings in the same order as the overlay. Use **Pause sampling**, **Manage metrics** or **Settings**. Use the arrow buttons to page through lists and **‹ StatWisp** to return to the overview.

<img src="images/main-window.png" width="720" alt="StatWisp Full overview with live readings and controls">

Close the main window to keep the status item and any visible overlay running. Choose **Open StatWisp** from either menu to return to Overview. **Metrics…** and **Settings…** open the corresponding page in the same window. **Quit** in either menu stops the entire app.

Drag the header to move the overlay. **Right-click anywhere on the monitor** to open the overlay menu. Select an action with a click or use the arrow keys and Enter. Press Escape or click outside the menu to dismiss it.

<img src="images/overlay-menu.png" width="180" alt="macOS overlay menu with Overlay and Menu bar widget switches">

Turning off **Overlay** hides the monitor and saves that choice for the next launch. Use the tray or menu bar to show it again. The switch appears only when a tray or menu bar item is available.

The second switch controls the readings independently of the overlay. On macOS, turn off **Menu bar widget** to keep just the CPU icon. Turn it back on to restore the readings. On Windows, **Taskbar widget** shows or hides the taskbar readings. Linux has no separate widget switch.

## Update StatWisp

In either desktop edition, choose **Check for updates…** from the status menu or right-click the overlay. Updates preserve your edition. Update the standalone CLI manually. Manual checks work even when daily checks are off and leave unsaved settings intact.

**View release** opens the release notes on GitHub. Save or discard pending settings before choosing **Update and restart**. You can cancel a download until installation begins. If verification or installation fails, choose **Retry** or use **GitHub Releases** to download a package manually.

**Settings → Check GitHub for updates daily** is off by default. Enabling it allows a check when due and every 24 hours while StatWisp runs. Only newer stable releases are offered. **Later** dismisses the prompt. **Skip version** suppresses automatic prompts for that version. Manual checks still show it. Downloads and installation always require your approval.

- **Windows** updates the registered installation in its original folder, including custom paths. If you moved an installed copy or its registration is missing, run the installer manually to repair it. The portable ZIP includes a `statwisp.portable` marker. Keep it beside `statwisp.exe` in a writable folder. Copies without a matching registration or a portable marker require a manual update. The updater uses system curl, Windows PowerShell and, for ZIPs, tar.
- **macOS** requires an Apple silicon app in a writable installation folder. Copy the app out of the DMG before updating. A read-only or translocated copy needs manual installation.
- **Linux** uses system curl. For a DEB installation, PackageKit handles system authorization and installation. Without a compatible PackageKit service, use the [manual DEB instructions](releases.md#packages). For a portable installation, keep the extracted `usr` tree together in a writable directory. The updater replaces the executable.

Source builds and builds without a trusted update key may offer only manual downloads. Older versions without this menu need a one-time manual upgrade.

## Read the meters

By default, the overlay keeps download and upload rates in the draggable header. The down arrow marks downloads and the up arrow marks uploads. Vertical meters below the header light up from the bottom and show their readings underneath.

- CPU, RAM, GPU and disk activity use ten segments, each covering ten percentage points.
- On Apple silicon, the optional **Shared** meter (`vram`) shows GiB of system memory in use by the GPU. The segments show its share of physical RAM. This memory is already part of system usage.
- On Windows and Linux with a supported NVIDIA driver, **VRAM** shows used and total memory on the first GPU. Its segments show the percentage in use.
- **Disk** shows the percentage of the last interval spent handling I/O. Windows shows average activity across all physical disks, like the **Disk** column header on Task Manager’s **Processes** tab. Linux and macOS show the busiest physical disk. On macOS the estimate can include overlapping requests and stops at 100%.
- **C.Freq** and **C.Pwr** show CPU frequency and power. The corresponding GPU meters use the **G.** prefix. All segments light at 6 GHz or 250 W for the CPU and 3 GHz or 500 W for the GPU. These scales only control the bars. The numbers can exceed them.
- Optional disk reads and writes share a logarithmic scale. Idle rates leave all segments dark. The first segment covers up to 4 KiB/s. Each additional segment quadruples the upper bound, reaching 1 GiB/s at ten segments. Higher rates still appear in the numeric readout.

Missing readings appear as `--`. GPU counters depend on driver support and are unavailable on Intel Macs.

On Windows, CPU power uses package energy counters when available. On Linux, CPU sensors depend on access to hardware monitoring and powercap files. Windows and Linux use the NVIDIA driver for GPU sensors. When the direct power reading is unavailable, StatWisp averages the latest second of recent GPU power samples. Apple silicon uses the sensors available on the device. Some drivers expose frequency without power.

CPU usage, disk activity, disk rates and network rates appear after one full interval. Hiding the overlay keeps the tray running. Without a tray, the menu omits the option to hide the overlay and closing it asks whether to quit.

On Windows, network rates update at the sampling interval. StatWisp checks for adapter changes about every ten seconds at the default interval. After switching networks, allow one more sample for rates to appear.

## Choose and order metrics

In Full, choose **Manage metrics** on Overview. You can also choose **Metrics…** from the overlay, tray, macOS menu bar or Windows taskbar widget. Use **↑** and **↓** to move a reading. **Remove** moves it to the available list and **+ Add** appends it to the visible list. Keep at least one reading. **Reset defaults** restores download, upload, CPU, RAM, GPU and disk activity. Windows and Linux also restore VRAM. On Apple silicon, use **+ Add** beside **Shared** to include it. Existing saved lists keep their order until edited or reset.

<img src="images/displayed-metrics.png" width="720" alt="Displayed metrics with controls to reorder, remove and add readings">

Changes save immediately and resize the overlay, Windows taskbar widget and macOS menu bar readings while you edit. With four or more readings, network rates at the start of the list appear in the overlay header. In other positions and smaller selections they appear as vertical meters. Adjacent network rates share a taskbar column, with the first rate on top. The native status menu contains only actions. Hover over the icon or readings for a summary where the desktop supports tooltips. Removing a metric stops sampling its source once the remaining metrics, tray icon and tooltip no longer need it. When added back, CPU and transfer rates need one full interval to appear.

## macOS controls

The Dock icon appears when the main window opens. Use the red close button or **⌘W** to close the window and remove the icon. Minimizing keeps the icon in the Dock. If the status item fails to initialize or update, StatWisp restores the Dock icon and an interactive window.

The menu bar shows the selected metrics in order. Neighboring download and upload rates share one column. Other columns pair each value with a segmented meter. Network and disk rates use `K`, `M` and `G` for KiB/s, MiB/s and GiB/s. **Shared** uses GiB.

![Menu bar readings](images/macos-menu-bar.png)

Left-click or right-click the readings to open the same menu. Choose **Show overlay** or **Hide overlay** to change the overlay’s visibility. You can also pause, restore interaction, open **Metrics…** or change settings. Hover over the readings for details.

Choosing **Compact menu bar** from the menu bar item has the same effect as turning off **Menu bar widget** in the overlay menu. This shortcut saves immediately and keeps unrelated Settings edits pending. Each bright bar represents up to 20% CPU usage. A dash means the reading is unavailable. Click the icon to open the menu and turn **Compact menu bar** off to restore the readings.

StatWisp keeps the same layout across displays. If the menu bar runs out of space, macOS may hide the readings. If the item is hidden, [restore the overlay](#restore-the-overlay), then right-click it and choose **Metrics…** to select fewer readings or turn off **Menu bar widget** to use the CPU icon.

In Full, use **Settings…** in the menu bar. The following options default to off. Choose **Save** to apply them to the monitor.

- **Compact menu bar** sets the same CPU icon preference when you save the draft.
- **Show overlay on all Spaces** keeps the monitor visible across regular desktops. Settings stays on one desktop. Full-screen apps can cover the monitor.
- **Click-through** sends clicks to the app underneath. Choose **Restore interaction** from the menu bar item to move the monitor again. Turn off **Click-through** and save for a permanent change.

Press **⌘Q** to quit.

## Windows taskbar

![StatWisp context menu on Windows](images/windows-menu.png)

The default layout uses 183 logical pixels of taskbar width. Download and upload speeds sit beside five vertical meters for CPU, RAM, GPU, VRAM and disk activity. For network and disk rates, `K` means KiB/s, `M` means MiB/s and `G` means GiB/s. VRAM shows used and total GiB, for example `0.9/2G`. The overlay retains the full units and precision.

Right-click the overlay, taskbar readings or tray icon to switch **Overlay** and **Taskbar widget** on or off independently. Each switch saves its setting immediately. With both off, right-click the tray icon to bring either one back. The same menu offers **Pause sampling** or **Resume sampling**, **Reload file** and **Quit**. Full also includes **Settings…**.

Left-clicking the taskbar readings has no effect. Left-click the tray icon for the native menu, including **Restore interaction** and **Metrics…**.

![Windows taskbar readings](images/windows-taskbar-default.png)

The readings occupy free space immediately left of the notification area on the primary horizontal taskbar. StatWisp checks the layout every second during sampling and every three seconds while paused. Resuming triggers an immediate check. The strip hides when space runs out, when a full-screen app covers the display or when the taskbar layout cannot be verified. Auto-hide and vertical taskbars are unsupported. The tray menu remains available.

## Settings

In Full, open **Settings…** to see the active configuration path. The desktop uses the [per-user configuration](architecture.md#configuration-and-storage) by default. If that file is missing, the app starts with built-in defaults.

Choose **Language** to preview English, Simplified Chinese or Traditional Chinese in Settings. Select **Save** to update menus, settings and editor controls immediately, or **Discard** to keep the previous language. Metric names, readings, units and sampling status stay in English in every language. English is the default regardless of the system language. In TOML, set `language` above the first section to `"en"`, `"zh-CN"` or `"zh-TW"`. Existing files without this key use English.

Chinese text requires a system font with Chinese glyphs. On Ubuntu, install `fonts-noto-cjk` if characters appear as boxes.

To try different settings, build the [Rune client](../README.md#start-the-monitor), quit StatWisp and copy [the example](../config/statwisp.example.toml) to `config/statwisp.local.toml`. Git ignores this copy. Run the following command from the workspace root.

```sh
cargo run --release --locked --features full --bin statwisp -- config/statwisp.local.toml
```

The desktop saves changes to the file you pass in. Keep the original example unchanged because it also supplies the defaults for new builds.

- Choose **Overlay size** in Settings. With the default metrics, **Small**, **Medium** and **Large** measure 186 × 100, 214 × 116 and 242 × 136 logical pixels on macOS. On Windows and Linux they measure 209 × 100, 253 × 116 and 297 × 136. The app uses Medium when no size is saved. Select **Save** to apply the new size. Width adjusts to the selected metrics.
- Choose a **Skin** for the widgets. **Classic** is the default with colored meters. **Graphite** uses muted gray tones across the monitor and context menu. Select **Save** to apply the skin.
- Overlay opacity defaults to 80% and adjusts in five percentage points. Windows and macOS apply opacity to the whole monitor. X11 needs a compositor that supports window opacity. Wayland uses an opaque surface. Existing files keep their saved opacity. Sampling intervals adjust in 500 ms steps. Select one or more network interfaces, or choose **All** to clear the filter. The editor includes configured interfaces even when disconnected.
- On macOS and Linux, **Show overlay at startup** in Settings controls whether the overlay opens on the next launch. On Windows, use the **Overlay** switch in the taskbar or tray context menu. **Always on top** requests pinning where supported. Wayland controls stacking.
- **Save** writes and applies the draft. Switching pages or closing the window keeps unsaved changes in memory until you quit. **Discard** restores the active settings. **Reload file** replaces the draft and active settings with a valid external edit. Exact intervals and opacity values can also be set in TOML.
- If the file has been deleted, Save recreates it from the current draft. If the file contains invalid or conflicting changes, Save leaves it untouched. Correct the file if necessary and reload before editing again. Paused sampling stays paused.

### Size previews

The three examples below show disk reads and writes in place of disk activity and use Graphite at 80% overlay opacity on Windows.

| Overlay size | Windows preview |
| --- | --- |
| Large · 352 × 136 | ![Large overlay](images/windows-graphite.png) |
| Medium · 300 × 116 | ![Medium overlay](images/windows-medium.png) |
| Small · 248 × 100 | ![Small overlay](images/windows-small.png) |

## Restore the overlay

Launch StatWisp again in the same desktop session to bring back an interactive window. On macOS, run `open -n /Applications/StatWisp.app` in Terminal, adjusting the path if needed. For a source build, run the same executable again. The original process keeps its configuration path, pause state and any open settings draft. To start with a different configuration file, quit the current instance first.

With a working status item on macOS or an X11 tray with X Shape input support, **Settings → Click-through** lets mouse clicks reach the window underneath the monitor. Select **Save** to enable it. Choose **Restore interaction** in the tray or relaunch StatWisp to regain control. Losing the tray also restores input. These recovery actions leave the saved preference intact. Saving, reloading or explicitly showing the hidden overlay from the tray reapplies it.

The monitor remembers its position when hidden and on normal quit. Where the desktop supports absolute placement, StatWisp fits the window within the reported display area when it reopens. Wayland controls placement. On X11 the window manager decides whether to honor **Always on top**.
