use super::{Command, Frame, Palette, Rect};
#[cfg(feature = "full")]
use crate::desktop::Section;
use crate::desktop::{Desktop, Surface};

pub(in crate::desktop) struct Menu {
    pub items: Vec<(&'static str, Command, Option<bool>)>,
    pub selected: Option<usize>,
    #[cfg(any(target_os = "macos", all(target_os = "linux", feature = "x11")))]
    pub was_focused: bool,
}

impl Menu {
    pub fn new(app: &Desktop) -> Self {
        let draft = app.runtime.settings().draft();
        let labels = draft.language.labels();
        let mut items = Vec::new();
        if app.tray.is_some() {
            let visible = app.overlay.is_some();
            items.push((
                labels.overlay,
                Command::SetVisibility(Surface::Overlay, !visible),
                Some(visible),
            ));
            #[cfg(target_os = "macos")]
            items.push((
                labels.menu_bar_widget,
                Command::ToggleCompact,
                Some(!draft.macos.compact_menu_bar),
            ));
        }
        #[cfg(target_os = "windows")]
        items.push((
            labels.taskbar,
            Command::SetVisibility(Surface::Taskbar, !draft.taskbar.visible),
            Some(draft.taskbar.visible),
        ));
        items.push((
            if app.runtime.paused() {
                labels.resume
            } else {
                labels.pause
            },
            Command::TogglePause,
            None,
        ));
        #[cfg(feature = "full")]
        {
            items.push((labels.open_main, Command::Open(Section::Overview), None));
            items.push((labels.open_metrics, Command::Open(Section::Metrics), None));
            items.push((labels.open_settings, Command::Open(Section::Settings), None));
        }
        items.push((labels.reload, Command::Reload, None));
        items.push((labels.check_updates, Command::CheckUpdates, None));
        items.push((labels.quit, Command::Quit, None));
        Self {
            items,
            selected: None,
            #[cfg(any(target_os = "macos", all(target_os = "linux", feature = "x11")))]
            was_focused: false,
        }
    }

    pub fn height(&self) -> i32 {
        self.items.len() as i32 * 26 + 8
    }
    pub fn cycle(&mut self, down: bool) {
        let len = self.items.len();
        self.selected = Some(if down {
            self.selected.map_or(0, |i| (i + 1) % len)
        } else {
            (self.selected.unwrap_or(0) + len - 1) % len
        });
    }
    pub fn draw(&self, f: &mut Frame, p: &Palette) {
        f.background(p, 180, self.height());
        for (i, &(label, cmd, on)) in self.items.iter().enumerate() {
            let y = i as i32 * 26 + 4;
            let r = Rect(4, y, 172, 26);
            if self.selected.map_or(f.hover == Some(cmd), |row| row == i) {
                f.fill(r, p.hover)
            }
            f.label(
                Rect(13, y, 150, 26),
                label,
                13,
                if cmd == Command::Quit {
                    p.danger
                } else {
                    p.text
                },
            );
            if let Some(enabled) = on {
                f.fill(
                    Rect(140, y + 7, 26, 12),
                    if enabled { p.accent } else { p.muted },
                );
                f.fill(
                    Rect(if enabled { 155 } else { 143 }, y + 9, 8, 8),
                    p.background,
                );
            }
            f.hits.push((r, cmd));
        }
    }
}
