use super::{Command, Frame, Palette, Rect};
use crate::desktop::Desktop;

pub(in crate::desktop) struct Menu {
    pub items: Vec<(&'static str, Command, Option<bool>)>,
    pub selected: Option<usize>,
}

impl Menu {
    pub fn new(app: &Desktop) -> Self {
        let mut items = Vec::new();
        #[cfg(target_os = "macos")]
        if app.tray.is_some() {
            items.push((
                "Compact menu bar",
                Command::ToggleCompact,
                Some(app.runtime.settings().draft().macos.compact_menu_bar),
            ));
        }
        #[cfg(target_os = "windows")]
        {
            use crate::desktop::Surface;
            let draft = app.runtime.settings().draft();
            for (label, surface, on) in [
                ("Overlay", Surface::Overlay, draft.overlay.visible),
                ("Taskbar widget", Surface::Taskbar, draft.taskbar.visible),
            ] {
                if app.tray.is_some() || surface == Surface::Taskbar {
                    items.push((label, Command::SetVisibility(surface, !on), Some(on)));
                }
            }
        }
        items.push((
            if app.runtime.paused() {
                "Resume sampling"
            } else {
                "Pause sampling"
            },
            Command::TogglePause,
            None,
        ));
        items.push(("Metrics…", Command::Metrics, None));
        items.push(("Settings…", Command::Settings, None));
        #[cfg(not(target_os = "windows"))]
        if app.tray.is_some() {
            items.push(("Hide overlay", Command::Close, None));
        }
        items.push(("Quit", Command::Quit, None));
        Self {
            items,
            selected: None,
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
