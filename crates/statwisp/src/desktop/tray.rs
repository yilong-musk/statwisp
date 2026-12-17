#[cfg(target_os = "macos")]
mod menu_bar;

use std::error::Error;

use statwisp::{runtime::Runtime, settings::Metric, view::View};
use tray_icon::{
    Icon, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
};

use super::{Command, Event, Proxy};

#[cfg(target_os = "macos")]
pub(super) fn install_app_menu(cx: &mut gpui::App, proxy: &Proxy) {
    use gpui::{KeyBinding, Menu, MenuItem};

    gpui::actions!(statwisp, [Restore, OpenMetrics, OpenSettings, Quit]);

    fn handler<A>(proxy: &Proxy, command: Command) -> impl Fn(&A, &mut gpui::App) + use<A> {
        let proxy = proxy.clone();
        move |_, _| {
            let _ = proxy.unbounded_send(Event::Command(command));
        }
    }

    cx.on_action::<Restore>(handler(proxy, Command::Restore));
    cx.on_action::<OpenMetrics>(handler(proxy, Command::Metrics));
    cx.on_action::<OpenSettings>(handler(proxy, Command::Settings));
    cx.on_action::<Quit>(handler(proxy, Command::Quit));
    cx.bind_keys([
        KeyBinding::new("cmd-,", OpenSettings, None),
        KeyBinding::new("cmd-q", Quit, None),
    ]);
    cx.set_menus([Menu::new("StatWisp").items([
        MenuItem::action("Restore Interaction", Restore),
        MenuItem::action("Metrics…", OpenMetrics),
        MenuItem::action("Settings…", OpenSettings),
        MenuItem::separator(),
        MenuItem::action("Quit StatWisp", Quit),
    ])]);
}

pub(super) fn install_handlers(proxy: &Proxy) {
    let target = std::sync::Arc::downgrade(proxy);
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        let command = match event.id.0.as_str() {
            "overlay" => Command::ToggleOverlay,
            "restore" => Command::Restore,
            "pause" => Command::TogglePause,
            "metrics" => Command::Metrics,
            "settings" => Command::Settings,
            "quit" => Command::Quit,
            _ => return,
        };
        if let Some(proxy) = target.upgrade() {
            let _ = proxy.unbounded_send(Event::Command(command));
        }
    }));
    #[cfg(target_os = "windows")]
    {
        let target = std::sync::Arc::downgrade(proxy);
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            if let TrayIconEvent::Click {
                button: tray_icon::MouseButton::Right,
                button_state: tray_icon::MouseButtonState::Up,
                position,
                ..
            } = event
                && let Some(proxy) = target.upgrade()
            {
                let dpi = winsafe::HWND::FindWindow(
                    Some(winsafe::AtomStr::from_str("Shell_TrayWnd")),
                    None,
                )
                .ok()
                .flatten()
                .map(|bar| bar.GetDpiForWindow())
                .filter(|dpi| *dpi > 0)
                .unwrap_or(96);
                let logical = |value: f64| gpui::px(value as f32 * 96. / dpi as f32);
                let position = gpui::point(logical(position.x), logical(position.y));
                let _ = proxy.unbounded_send(Event::StatusMenu(position));
            }
        }));
    }
    #[cfg(target_os = "macos")]
    {
        let target = std::sync::Arc::downgrade(proxy);
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            if let TrayIconEvent::Click {
                button: tray_icon::MouseButton::Left,
                button_state: tray_icon::MouseButtonState::Up,
                ..
            } = event
                && let Some(proxy) = target.upgrade()
            {
                let _ = proxy.unbounded_send(Event::Command(Command::MenuBarClick));
            }
        }));
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    TrayIconEvent::set_event_handler(Some(|_: TrayIconEvent| {}));
}

pub(super) struct Tray {
    native: TrayIcon,
    summary: MenuItem,
    graphics: MenuItem,
    disk: MenuItem,
    traffic: MenuItem,
    overlay: MenuItem,
    pause: MenuItem,
    #[cfg(target_os = "macos")]
    menu_bar: menu_bar::MenuBar,
    overlay_label: &'static str,
    paused: bool,
    last: Option<View>,
}

impl Tray {
    pub fn new() -> Result<Self, Box<dyn Error>> {
        let summary = MenuItem::new("StatWisp", false, None);
        let graphics = MenuItem::new("GPU", false, None);
        let disk = MenuItem::new("Disk", false, None);
        let traffic = MenuItem::new("Starting", false, None);
        let overlay = MenuItem::with_id("overlay", "Show overlay", true, None);
        let pause = MenuItem::with_id("pause", "Pause sampling", true, None);
        let menu = Menu::with_items(&[
            &summary,
            &graphics,
            &disk,
            &traffic,
            &PredefinedMenuItem::separator(),
            &overlay,
            &MenuItem::with_id("restore", "Restore interaction", true, None),
            &pause,
            #[cfg(target_os = "macos")]
            &MenuItem::with_id("metrics", "Metrics…", true, None),
            &MenuItem::with_id("settings", "Settings…", true, None),
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id("quit", "Quit", true, None),
        ])?;
        let native = TrayIconBuilder::new()
            .with_id("StatWisp")
            .with_icon(icon(None))
            .with_menu_on_right_click(!cfg!(target_os = "windows"))
            .with_menu(Box::new(menu))
            .with_tooltip("StatWisp")
            .build()?;
        Ok(Self {
            native,
            summary,
            graphics,
            disk,
            traffic,
            overlay,
            pause,
            #[cfg(target_os = "macos")]
            menu_bar: menu_bar::MenuBar::default(),
            overlay_label: "Show overlay",
            paused: false,
            last: None,
        })
    }

    pub fn update(
        &mut self,
        view: &View,
        visible: bool,
        runtime: &Runtime,
        failed: bool,
    ) -> tray_icon::Result<()> {
        let overlay_label = if failed {
            "Overlay failed · Retry"
        } else if visible {
            "Hide overlay"
        } else {
            "Show overlay"
        };
        if self.overlay_label != overlay_label {
            self.overlay.set_text(overlay_label);
            self.overlay_label = overlay_label;
        }
        if self.paused != runtime.paused() {
            self.paused = runtime.paused();
            self.pause.set_text(if self.paused {
                "Resume sampling"
            } else {
                "Pause sampling"
            });
        }
        #[cfg(target_os = "macos")]
        self.menu_bar.update(&self.native, runtime, view.level)?;
        let last = self.last.as_ref();
        if last == Some(view) {
            return Ok(());
        }
        let changed =
            |metrics: &[Metric]| last.is_none_or(|old| !old.matches_metrics(view, metrics));
        let summary_changed = changed(&[Metric::Cpu, Metric::Ram]);
        let traffic_changed = changed(&[Metric::Download, Metric::Upload]);
        let graphics_changed = changed(&[Metric::Gpu, Metric::Vram]);
        let disk_changed = changed(&[Metric::Read, Metric::Write]);
        if summary_changed || traffic_changed || cfg!(target_os = "macos") {
            let summary = view.summary();
            let traffic = view.traffic();
            if summary_changed {
                self.summary.set_text(&summary);
            }
            if traffic_changed {
                self.traffic.set_text(view.status.unwrap_or(&traffic));
            }
            let tooltip = format!("StatWisp · {}\n{summary}\n{traffic}", view.state());
            #[cfg(target_os = "macos")]
            let tooltip = format!("{tooltip}\n{}\n{}", view.graphics(), view.disk());
            self.native.set_tooltip(Some(tooltip))?;
        }
        if graphics_changed {
            self.graphics.set_text(view.graphics());
        }
        if disk_changed {
            self.disk.set_text(view.disk());
        }
        #[cfg(not(target_os = "macos"))]
        if last.and_then(|v| v.level) != view.level {
            self.native.set_icon(Some(icon(view.level)))?;
        }
        self.last = Some(view.clone());
        Ok(())
    }
}

fn icon(level: Option<u8>) -> Icon {
    let mut pixels = Vec::with_capacity(32 * 32 * 4);
    for y in 0..32_i32 {
        for x in 0..32_i32 {
            let bar = (x - 4) / 5;
            let color = match level {
                None if (7..25).contains(&x) && (14..18).contains(&y) => [235, 244, 255, 255],
                Some(filled)
                    if (4..28).contains(&x)
                        && (x - 4) % 5 < 4
                        && (21 - bar * 4..27).contains(&y) =>
                {
                    if bar < i32::from(filled) {
                        [90, 239, 190, 255]
                    } else {
                        [96, 114, 137, 255]
                    }
                }
                _ if (x - 16).abs() + (y - 16).abs() > 27 => [0; 4],
                _ => [18, 28, 42, 255],
            };
            pixels.extend_from_slice(&color);
        }
    }
    Icon::from_rgba(pixels, 32, 32).expect("32 by 32 RGBA icon")
}
