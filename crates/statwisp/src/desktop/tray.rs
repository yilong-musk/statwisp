#[cfg(target_os = "macos")]
mod menu_bar;

use std::error::Error;

use statwisp::{i18n::Labels, runtime::Runtime, settings::Metric, view::View};
use tray_icon::{
    TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
};

use super::{Command, Event, Proxy};

#[cfg(feature = "full")]
use super::Section;

pub(super) fn install_handlers(proxy: &Proxy) {
    let target = std::sync::Arc::downgrade(proxy);
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        let command = match event.id.0.as_str() {
            "overlay" => Command::ToggleOverlay,
            #[cfg(target_os = "macos")]
            "compact" => Command::ToggleCompact,
            "restore" => Command::Restore,
            "pause" => Command::TogglePause,
            "reload" => Command::Reload,
            #[cfg(feature = "full")]
            "main" => Command::Open(Section::Overview),

            #[cfg(feature = "full")]
            "metrics" => Command::Open(Section::Metrics),
            #[cfg(feature = "full")]
            "settings" => Command::Open(Section::Settings),
            "updates" => Command::CheckUpdates,
            "quit" => Command::Quit,
            _ => return,
        };
        if let Some(proxy) = target.upgrade() {
            let _ = proxy.send_event(Event::Command(command));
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
                let _ = proxy.send_event(Event::StatusMenu(winit::dpi::PhysicalPosition::new(
                    position.x as i32,
                    position.y as i32,
                )));
            }
        }));
    }
    #[cfg(not(target_os = "windows"))]
    TrayIconEvent::set_event_handler(Some(|_: TrayIconEvent| {}));
}

pub(super) struct Tray {
    native: TrayIcon,
    #[cfg(feature = "full")]
    main: MenuItem,
    overlay: MenuItem,
    pause: MenuItem,
    restore: MenuItem,
    #[cfg(feature = "full")]
    settings: MenuItem,
    reload: MenuItem,
    updates: MenuItem,
    quit: MenuItem,
    #[cfg(feature = "full")]
    metrics: MenuItem,
    #[cfg(target_os = "macos")]
    menu_bar: menu_bar::MenuBar,
    #[cfg(target_os = "macos")]
    compact: tray_icon::menu::CheckMenuItem,
    overlay_label: &'static str,
    pause_label: &'static str,
    last: Option<View>,
}

impl Tray {
    pub fn new(labels: &Labels) -> Result<Self, Box<dyn Error>> {
        #[cfg(feature = "full")]
        let main = MenuItem::with_id("main", labels.open_main, true, None);
        let overlay = MenuItem::with_id("overlay", labels.show_overlay, true, None);
        let pause = MenuItem::with_id("pause", labels.pause, true, None);
        #[cfg(target_os = "macos")]
        let compact =
            tray_icon::menu::CheckMenuItem::with_id("compact", labels.compact, true, false, None);
        let restore = MenuItem::with_id("restore", labels.restore, true, None);
        #[cfg(feature = "full")]
        let settings = MenuItem::with_id("settings", labels.open_settings, true, None);
        let reload = MenuItem::with_id("reload", labels.reload, true, None);
        let updates = MenuItem::with_id("updates", labels.check_updates, true, None);
        let quit = MenuItem::with_id("quit", labels.quit, true, None);
        #[cfg(feature = "full")]
        let metrics = MenuItem::with_id("metrics", labels.open_metrics, true, None);
        let menu = Menu::with_items(&[
            #[cfg(feature = "full")]
            &main,
            #[cfg(feature = "full")]
            &PredefinedMenuItem::separator(),
            &overlay,
            #[cfg(target_os = "macos")]
            &compact,
            &restore,
            &pause,
            #[cfg(feature = "full")]
            &metrics,
            #[cfg(feature = "full")]
            &settings,
            &reload,
            &updates,
            &PredefinedMenuItem::separator(),
            &quit,
        ])?;
        let builder = TrayIconBuilder::new().with_id("StatWisp");
        #[cfg(not(target_os = "macos"))]
        let builder = builder.with_icon(icon(None));
        let native = builder
            .with_menu_on_right_click(!cfg!(target_os = "windows"))
            .with_menu(Box::new(menu))
            .with_tooltip("StatWisp")
            .build()?;
        Ok(Self {
            native,
            #[cfg(feature = "full")]
            main,
            overlay,
            pause,
            restore,
            #[cfg(feature = "full")]
            settings,
            reload,
            updates,
            quit,
            #[cfg(feature = "full")]
            metrics,
            #[cfg(target_os = "macos")]
            menu_bar: menu_bar::MenuBar::default(),
            #[cfg(target_os = "macos")]
            compact,
            overlay_label: labels.show_overlay,
            pause_label: labels.pause,
            last: None,
        })
    }

    pub fn set_language(&self, labels: &Labels) {
        #[cfg(feature = "full")]
        self.main.set_text(labels.open_main);
        self.restore.set_text(labels.restore);
        #[cfg(feature = "full")]
        self.settings.set_text(labels.open_settings);
        self.reload.set_text(labels.reload);
        self.updates.set_text(labels.check_updates);
        self.quit.set_text(labels.quit);
        #[cfg(feature = "full")]
        self.metrics.set_text(labels.open_metrics);
        #[cfg(target_os = "macos")]
        self.compact.set_text(labels.compact);
    }

    pub fn update(
        &mut self,
        view: &View,
        visible: bool,
        runtime: &Runtime,
        failed: bool,
    ) -> tray_icon::Result<()> {
        let labels = runtime.settings().draft().language.labels();
        let overlay_label = if failed {
            labels.retry_overlay
        } else if visible {
            labels.hide_overlay
        } else {
            labels.show_overlay
        };
        if self.overlay_label != overlay_label {
            self.overlay.set_text(overlay_label);
            self.overlay_label = overlay_label;
        }
        let pause_label = if runtime.paused() {
            labels.resume
        } else {
            labels.pause
        };
        if self.pause_label != pause_label {
            self.pause.set_text(pause_label);
            self.pause_label = pause_label;
        }
        #[cfg(target_os = "macos")]
        {
            let compact = runtime.settings().draft().macos.compact_menu_bar;
            if self.compact.is_checked() != compact {
                self.compact.set_checked(compact);
            }
            self.menu_bar.update(&self.native, runtime, view.level)?;
        }
        let last = self.last.as_ref();
        if last == Some(view) {
            return Ok(());
        }
        const SUMMARY_METRICS: &[Metric] = &[
            Metric::Cpu,
            Metric::Ram,
            Metric::CpuFreq,
            Metric::CpuPower,
            Metric::Download,
            Metric::Upload,
        ];
        if cfg!(target_os = "macos")
            || last.is_none_or(|old| !old.matches_metrics(view, SUMMARY_METRICS))
        {
            let tooltip = format!(
                "StatWisp · {}\n{}\n{}",
                view.state(),
                view.summary(),
                view.traffic()
            );
            #[cfg(target_os = "macos")]
            let tooltip = format!("{tooltip}\n{}\n{}", view.graphics(), view.disk());
            self.native.set_tooltip(Some(tooltip))?;
        }
        #[cfg(not(target_os = "macos"))]
        if last.and_then(|v| v.level) != view.level {
            self.native.set_icon(Some(icon(view.level)))?;
        }
        self.last = Some(view.clone());
        Ok(())
    }
}

#[cfg(not(target_os = "macos"))]
fn icon(level: Option<u8>) -> tray_icon::Icon {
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
    tray_icon::Icon::from_rgba(pixels, 32, 32).expect("32 by 32 RGBA icon")
}

#[cfg(target_os = "macos")]
pub(super) fn app_menu(labels: &Labels) -> Result<Menu, Box<dyn Error>> {
    use tray_icon::menu::{
        Submenu,
        accelerator::{Accelerator, Code, Modifiers},
    };
    let shortcut = |key| Some(Accelerator::new(Modifiers::META, key));
    let app = Submenu::with_items(
        "StatWisp",
        true,
        &[
            #[cfg(feature = "full")]
            &MenuItem::with_id("main", labels.open_main, true, None),
            &MenuItem::with_id("updates", labels.check_updates, true, None),
            &MenuItem::with_id("restore", labels.restore_app, true, None),
            #[cfg(feature = "full")]
            &MenuItem::with_id("metrics", labels.open_metrics, true, None),
            #[cfg(feature = "full")]
            &MenuItem::with_id(
                "settings",
                labels.open_settings,
                true,
                shortcut(Code::Comma),
            ),
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id("quit", labels.quit_app, true, shortcut(Code::KeyQ)),
        ],
    )?;
    let menu = Menu::with_items(&[&app])?;
    menu.init_for_nsapp();
    Ok(menu)
}
