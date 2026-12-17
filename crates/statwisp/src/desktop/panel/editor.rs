use super::{Command, Frame, Palette, Rect};
use std::path::Path;

use statwisp::settings::{
    Draft, MAX_INTERVAL, MAX_OPACITY, MIN_INTERVAL, MIN_OPACITY, OverlaySize, Settings, Skin,
};
use sysinfo::Networks;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Edit {
    Interval(i64),
    Opacity(i8),
    Skin(Skin),
    Size(OverlaySize),
    #[cfg(not(target_os = "windows"))]
    Visibility,
    #[cfg(target_os = "macos")]
    AllSpaces,
    #[cfg(target_os = "macos")]
    CompactMenuBar,
    Pin,
    ClickThrough,
    All,
    Interface(usize),
}

pub(in crate::desktop) struct Editor {
    pub draft: Draft,
    pub dirty: bool,
    interfaces: Vec<String>,
    offset: usize,
    path: String,
    notice: &'static str,
}

impl Editor {
    pub fn new(settings: &Settings, path: &Path, notice: &'static str) -> Self {
        let mut interfaces = settings.interfaces().to_vec();
        if let Ok(networks) = Networks::new_with_refreshed_list() {
            interfaces.extend(
                networks
                    .keys()
                    .filter_map(|name| name.to_str())
                    .filter(|name| !name.trim().is_empty())
                    .map(str::to_owned),
            );
        }
        interfaces.sort();
        interfaces.dedup();
        Self {
            draft: settings.draft().clone(),
            dirty: false,
            interfaces,
            offset: 0,
            path: path.display().to_string(),
            notice,
        }
    }

    pub fn edit(&mut self, edit: Edit, active: &Settings) {
        let sampling = &mut self.draft.sampling;
        let overlay = &mut self.draft.overlay;
        match edit {
            Edit::Interval(delta) => {
                sampling.interval_ms = sampling
                    .interval_ms
                    .saturating_add_signed(delta)
                    .clamp(MIN_INTERVAL, MAX_INTERVAL)
            }
            Edit::Opacity(delta) => {
                overlay.opacity_percent = overlay
                    .opacity_percent
                    .saturating_add_signed(delta)
                    .clamp(MIN_OPACITY, MAX_OPACITY)
            }
            Edit::Skin(skin) => overlay.skin = skin,
            Edit::Size(size) => overlay.size = size,
            #[cfg(not(target_os = "windows"))]
            Edit::Visibility => overlay.visible = !overlay.visible,
            Edit::ClickThrough => overlay.click_through = !overlay.click_through,
            #[cfg(target_os = "macos")]
            Edit::AllSpaces => self.draft.macos.all_spaces = !self.draft.macos.all_spaces,
            #[cfg(target_os = "macos")]
            Edit::CompactMenuBar => {
                self.draft.macos.compact_menu_bar = !self.draft.macos.compact_menu_bar
            }
            Edit::Pin => overlay.always_on_top = !overlay.always_on_top,
            Edit::All => sampling.interfaces.clear(),
            Edit::Interface(index) => {
                let Some(name) = self.interfaces.get(index) else {
                    return;
                };
                if sampling.interfaces.contains(name) {
                    sampling.interfaces.retain(|n| n != name);
                } else {
                    sampling.interfaces.push(name.clone());
                }
            }
        }
        self.update_dirty(active);
    }

    pub fn update_dirty(&mut self, active: &Settings) {
        self.dirty = &self.draft != active.draft();
        self.notice = if self.dirty { "Unsaved changes" } else { "" };
    }
}

impl Editor {
    pub fn draw(&mut self, f: &mut Frame, error: Option<&str>, click_through: bool, wayland: bool) {
        let overlay = &self.draft.overlay;
        let sampling = &self.draft.sampling;
        let p = Palette::for_skin(overlay.skin);
        let h = if cfg!(target_os = "macos") { 584 } else { 526 };
        f.background(p, 416, h);
        f.hits.push((Rect(0, 0, 416, 62), Command::Drag));
        f.label(Rect(16, 8, 200, 28), "Settings", 19, p.text);
        f.label(Rect(16, 36, 384, 22), &self.path, 12, p.muted);
        let label = |f: &mut Frame, y, text: &str| f.label(Rect(16, y, 158, 26), text, 13, p.text);
        for (y, name, value, minus, plus) in [
            (
                68,
                "Sampling interval",
                format!("{} ms", sampling.interval_ms),
                Edit::Interval(-500),
                Edit::Interval(500),
            ),
            (
                101,
                "Opacity",
                format!("{}%", overlay.opacity_percent),
                Edit::Opacity(-5),
                Edit::Opacity(5),
            ),
        ] {
            if wayland && matches!(minus, Edit::Opacity(_)) {
                f.label(
                    Rect(16, y, 384, 26),
                    "Wayland controls window placement and stacking.",
                    12,
                    p.muted,
                );
                continue;
            }
            label(f, y, name);
            f.button(p, Rect(208, y, 38, 26), "−", Command::Edit(minus), false);
            f.text(Rect(246, y, 116, 26), &value, 13, p.text);
            f.button(p, Rect(362, y, 38, 26), "+", Command::Edit(plus), false);
        }
        label(f, 134, "Skin");
        for (i, skin) in Skin::ALL.into_iter().enumerate() {
            f.button(
                p,
                Rect(180 + i as i32 * 112, 134, 108, 26),
                skin.label(),
                Command::Edit(Edit::Skin(skin)),
                skin == overlay.skin,
            );
        }
        label(f, 167, "Overlay size");
        for (i, size) in OverlaySize::ALL.into_iter().enumerate() {
            f.button(
                p,
                Rect(180 + i as i32 * 75, 167, 70, 26),
                size.label(),
                Command::Edit(Edit::Size(size)),
                size == overlay.size,
            );
        }
        label(f, 200, "Displayed metrics");
        f.button(p, Rect(310, 200, 90, 26), "Edit…", Command::Metrics, false);
        let mut y = 233;
        let mut toggle = |title: &str, enabled, edit| {
            label(f, y, title);
            f.button(
                p,
                Rect(330, y, 70, 24),
                if enabled { "On" } else { "Off" },
                Command::Edit(edit),
                enabled,
            );
            y += 29;
        };
        if !wayland {
            toggle("Always on top", overlay.always_on_top, Edit::Pin);
        }
        #[cfg(not(target_os = "windows"))]
        toggle("Show overlay at startup", overlay.visible, Edit::Visibility);
        #[cfg(target_os = "macos")]
        {
            toggle(
                "Show on all Spaces",
                self.draft.macos.all_spaces,
                Edit::AllSpaces,
            );
            toggle(
                "Compact menu bar",
                self.draft.macos.compact_menu_bar,
                Edit::CompactMenuBar,
            );
        }
        if click_through || overlay.click_through {
            toggle("Click-through", overlay.click_through, Edit::ClickThrough);
        }
        label(f, y, "Network interfaces");
        f.button(
            p,
            Rect(330, y, 70, 24),
            "All",
            Command::Edit(Edit::All),
            sampling.interfaces.is_empty(),
        );
        y += 30;
        let count = ((h - 84 - y) / 29) as usize;
        self.offset = self.offset.min(self.interfaces.len().saturating_sub(count));
        for (i, name) in self
            .interfaces
            .iter()
            .enumerate()
            .skip(self.offset)
            .take(count)
        {
            f.button(
                p,
                Rect(16, y, 340, 24),
                name,
                Command::Edit(Edit::Interface(i)),
                sampling.interfaces.contains(name),
            );
            y += 29;
        }
        if self.interfaces.len() > count {
            f.button(
                p,
                Rect(364, y - 58, 36, 24),
                "↑",
                Command::Scroll(-1),
                false,
            );
            f.button(p, Rect(364, y - 29, 36, 24), "↓", Command::Scroll(1), false);
        }
        f.label(
            Rect(16, h - 82, 384, 26),
            error.unwrap_or(self.notice),
            12,
            if error.is_some() { p.danger } else { p.accent },
        );
        f.button(
            p,
            Rect(16, h - 44, 106, 28),
            "Reload file",
            Command::Reload,
            false,
        );
        f.button(
            p,
            Rect(198, h - 44, 96, 28),
            if self.dirty { "Discard" } else { "Back" },
            Command::Back,
            false,
        );
        f.button(p, Rect(304, h - 44, 96, 28), "Save", Command::Save, true);
    }

    pub fn scroll(&mut self, delta: isize) {
        self.offset = self.offset.saturating_add_signed(delta);
    }
}
