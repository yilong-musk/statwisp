# Platform contracts and native acceptance

The targets advance together. A platform can offer a different presentation when the desktop owns placement or input. Each release needs evidence for the shared behavior and any fallback it advertises.

## Presentation contract

| Capability | Windows | macOS | Linux |
| --- | --- | --- | --- |
| Status surface | Taskbar readings and a notification area icon with CPU gauge, tooltip and menu | Menu bar meters, optional CPU icon and native menu | D-Bus StatusNotifierItem icon and menu where a host exists |
| Exact measurements | Selected readings in the taskbar and a summary in the tray tooltip | Selected readings in the menu bar and details in the tooltip | Tooltip if the host displays it |
| Floating panel | Borderless window, monitor-aware placement | Borderless window with native scaling | X11 placement where honored. Wayland compositor controls placement |
| Topmost mode | Request always-on-top | Request elevated window level and check Spaces behavior | Window-manager request on X11. Omit where unavailable on Wayland |
| Click-through | Disabled | AppKit with a menu bar item | X11 with Shape 1.1 and a tray. Disabled on Wayland |
| Recovery | Restore interaction from tray or relaunch | Restore from menu bar or relaunch | Restore from host or relaunch. Interactive window when host is missing |

**Windows taskbar scope.** The readings and their non-activating input window share a free gap to the left of the primary notification area. Explorer retains ownership of all taskbar space. The strip can disappear when applications fill the gap. It requires a horizontal taskbar with a reserved work area, readable button geometry and a visible notification area. The tray and floating panel work independently.

**Linux panel scope.** The panel decides whether to show the item or tooltip. A text feed for Waybar or another panel can be added later using the same view model. No desktop extension is required for standalone overlay mode.

## Native window behavior

The panel requests a borderless, fixed-size window. Dragging the header starts a native window move. Pinned panels request `WindowLevel::AlwaysOnTop`. The [AppKit adapter](../crates/statwisp/src/desktop/macos.rs) requests `CanJoinAllSpaces` when enabled. Verify focus, input and scaling on each desktop.

On X11, winit requests pinning and configures the X Shape input region. The [platform adapter](../crates/statwisp/src/desktop/x11.rs) requests opacity through `_NET_WM_WINDOW_OPACITY`. Wayland uses an opaque shared memory buffer and leaves placement and stacking to the compositor.

## Recovery cases

Use runtime capabilities for `status_available`, `absolute_position`, `topmost`, `pass_through` and `alpha`. The current display backend and confirmed control paths determine effective options. A stored preference never overrides a failed capability check.

| Trigger | Required response |
| --- | --- |
| No usable status host at startup | Show a reachable interactive window with settings and Quit. Suppress click-through and tray-only mode. |
| User enables click-through | Require a reachable status action and a tested independent recovery route. Otherwise disable the toggle and explain why. |
| Status host disappears | Restore hit testing and show an interactive window. Attempt re-registration without creating another sampler. |
| User launches again | Send a restore command to the current user session's instance. Show and unlock the overlay. Use a user-scoped endpoint and accept only known commands. |
| Last visible window closes | Hide only when the status controls remain usable. Otherwise offer Quit or Cancel. |
| Display removed or scaling changes | Recompute logical size and clamp a restorable position to a visible work area. Let Wayland assign position. |
| System resumes or a provider resets | Rebuild the affected baseline. Keep valid fields visible and suppress bogus spikes. |
| Overlay renderer fails | Preserve the status menu if available. If no control path survives, report the startup failure and exit. |

Click-through defaults to off. Xvfb checks cover X11 input regions and recovery. Check monitor placement and reserved desktop areas under a real window manager. A user should never have to edit the settings file to regain control.

## Platform evidence

### Windows

Use the [notification area](https://learn.microsoft.com/en-us/windows/win32/shell/notification-area) and verify recovery when the [taskbar](https://learn.microsoft.com/en-us/windows/win32/shell/taskbar) is recreated. Test per-monitor scaling using the [Windows DPI guidance](https://learn.microsoft.com/en-us/windows/win32/hidpi/high-dpi-desktop-application-development-on-windows).

- Move the overlay between 100% and 150% monitors. Check that text stays crisp and the hit area follows the panel.
- Recreate Explorer in a disposable desktop session. Verify one icon returns and Quit still works.
- Exercise the overflow area, a full-screen window and mixed-DPI startup. Record which shell controls remain visible.
- Right-click a label, a gap between readings and the strip edges. Verify the StatWisp menu opens and the readings stay visible. Repeat while paused. Left-click the readings and gaps with the overlay hidden and visible. Verify its visibility stays unchanged and clicks just outside the strip still reach Explorer.
- Check left-aligned and centered taskbar buttons. Fill the space beside the notification area and verify the strip withdraws, then returns when space becomes available. Check the taskbar switch with the overlay hidden and sampling paused.
- Right-click empty taskbar space and leave the system menu open for several samples. Verify the readings stay visible, then dismiss the menu and check that the strip still responds to clicks.

### macOS

Use an [NSStatusItem](https://developer.apple.com/documentation/appkit/nsstatusitem) through the tray backend. Create menu and window resources on the running main loop. Keep the reading layout stable when the status item is occluded. The user can also select a single CPU icon in Settings.

- Change appearance, display scale and Spaces. Verify menu readability and avoid taking focus on each sample.
- Hide every application window. Reopen from the status item, then quit from the menu.
- Verify that the Dock icon appears at launch, stays when minimized, disappears on main window close and returns when the window reopens. Check that Quit from both the overlay and the menu bar stops the process. With click-through enabled, check recovery from the menu bar and with `open -n` when the menu bar is crowded. Verify that a status item failure restores the Dock icon and an interactive window.

### Linux

Validate host behavior against the [StatusNotifierItem specification](https://specifications.freedesktop.org/status-notifier-item/latest-single/). D-Bus registration and window placement are separate capabilities.

- Test KDE Plasma with a host, GNOME without a status extension, and an X11 session with a compositor. Record desktop, display protocol and host availability.
- On Wayland initiate a move from a user drag. Hide absolute-coordinate controls and unsupported pinning options.
- Stop and restart a test status host. Verify the fallback stays interactive, the menu returns once and the sample rate remains unchanged.

## Evidence to collect

For each environment, record OS build, backend, display scaling, sample cadence, tray and overlay screenshots, recovery results, and the [resource measurements](delivery.md#resource-measurement). Mark each capability as passed, supported by fallback, failed or untested. Cross-target type checks alone do not qualify a desktop for release.
