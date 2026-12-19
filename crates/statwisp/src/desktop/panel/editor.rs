use super::{Command, Frame, Palette, Rect};
use std::path::Path;

use statwisp::i18n::Language;
use statwisp::settings::{
    Draft, MAX_INTERVAL, MAX_OPACITY, MIN_INTERVAL, MIN_OPACITY, OverlaySize, Settings, Skin,
};
use sysinfo::Networks;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Edit {
    Interval(i64),
    Opacity(i8),
    Language(Language),
    Skin(Skin),
    Size(OverlaySize),
    #[cfg(not(target_os = "windows"))]
    Visibility,
    #[cfg(target_os = "macos")]
    AllSpaces,
    #[cfg(target_os = "macos")]
    CompactMenuBar,
    AutoCheck,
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
        Self {
            draft: settings.draft().clone(),
            dirty: false,
            interfaces: Vec::new(),
            offset: 0,
            path: path.display().to_string(),
            notice,
        }
    }

    pub fn refresh_interfaces(&mut self) {
        let mut interfaces = self.draft.sampling.interfaces.clone();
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
        self.interfaces = interfaces;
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
            Edit::Language(language) => self.draft.language = language,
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
            Edit::AutoCheck => self.draft.updates.auto_check = !self.draft.updates.auto_check,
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
        self.notice = if self.dirty {
            self.draft.language.labels().unsaved
        } else {
            ""
        };
    }
}

impl Editor {
    pub fn draw(&mut self, f: &mut Frame, error: Option<&str>, click_through: bool, wayland: bool) {
        let labels = self.draft.language.labels();
        let overlay = &self.draft.overlay;
        let sampling = &self.draft.sampling;
        let p = Palette::for_skin(overlay.skin);
        f.label(Rect(218, 16, 330, 34), labels.settings, 23, p.text);
        f.button(
            p,
            Rect(620, 18, 192, 32),
            labels.check_updates,
            Command::CheckUpdates,
            false,
        );
        f.label(Rect(218, 53, 594, 22), &self.path, 12, p.muted);
        let label = |f: &mut Frame, y, text: &str| f.label(Rect(218, y, 144, 28), text, 13, p.text);
        for (y, name, value, minus, plus) in [
            (
                90,
                labels.sampling_interval,
                format!("{} ms", sampling.interval_ms),
                Edit::Interval(-500),
                Edit::Interval(500),
            ),
            (
                126,
                labels.opacity,
                format!("{}%", overlay.opacity_percent),
                Edit::Opacity(-5),
                Edit::Opacity(5),
            ),
        ] {
            if wayland && matches!(minus, Edit::Opacity(_)) {
                f.label(Rect(218, y, 376, 28), labels.wayland, 12, p.muted);
                continue;
            }
            label(f, y, name);
            f.button(p, Rect(370, y, 40, 28), "−", Command::Edit(minus), false);
            f.text(Rect(410, y, 140, 28), &value, 14, p.text);
            f.button(p, Rect(550, y, 40, 28), "+", Command::Edit(plus), false);
        }
        label(f, 162, labels.skin);
        for (i, skin) in Skin::ALL.into_iter().enumerate() {
            f.button(
                p,
                Rect(370 + i as i32 * 112, 162, 108, 28),
                skin.label(labels),
                Command::Edit(Edit::Skin(skin)),
                skin == overlay.skin,
            );
        }
        label(f, 198, labels.overlay_size);
        for (i, size) in OverlaySize::ALL.into_iter().enumerate() {
            f.button(
                p,
                Rect(370 + i as i32 * 75, 198, 70, 28),
                size.label(labels),
                Command::Edit(Edit::Size(size)),
                size == overlay.size,
            );
        }
        label(f, 234, labels.language);
        for (i, language) in Language::ALL.into_iter().enumerate() {
            f.button(
                p,
                Rect(370 + i as i32 * 75, 234, 70, 28),
                language.labels().name,
                Command::Edit(Edit::Language(language)),
                language == self.draft.language,
            );
        }
        f.fill(Rect(218, 277, 372, 1), p.idle);
        let mut y = 284;
        let mut toggle = |title: &str, enabled, edit| {
            f.switch(
                p,
                Rect(218, y, 372, 32),
                title,
                enabled,
                Command::Edit(edit),
            );
            y += 32;
        };
        toggle(
            labels.auto_check,
            self.draft.updates.auto_check,
            Edit::AutoCheck,
        );
        if !wayland {
            toggle(labels.pin, overlay.always_on_top, Edit::Pin);
        }
        #[cfg(not(target_os = "windows"))]
        toggle(labels.startup, overlay.visible, Edit::Visibility);
        #[cfg(target_os = "macos")]
        {
            toggle(
                labels.all_spaces,
                self.draft.macos.all_spaces,
                Edit::AllSpaces,
            );
            toggle(
                labels.compact,
                self.draft.macos.compact_menu_bar,
                Edit::CompactMenuBar,
            );
        }
        if click_through || overlay.click_through {
            toggle(
                labels.click_through,
                overlay.click_through,
                Edit::ClickThrough,
            );
        }
        f.panel(Rect(614, 90, 198, 386), p.surface);
        f.label(Rect(626, 96, 174, 28), labels.interfaces, 14, p.text);
        f.button(
            p,
            Rect(626, 130, 174, 26),
            labels.all,
            Command::Edit(Edit::All),
            sampling.interfaces.is_empty(),
        );
        let count = 9;
        self.offset = self.offset.min(self.interfaces.len().saturating_sub(count));
        for (row, (i, name)) in self
            .interfaces
            .iter()
            .enumerate()
            .skip(self.offset)
            .take(count)
            .enumerate()
        {
            f.button(
                p,
                Rect(626, 161 + row as i32 * 31, 174, 26),
                name,
                Command::Edit(Edit::Interface(i)),
                sampling.interfaces.contains(name),
            );
        }
        if self.interfaces.len() > count {
            f.button(p, Rect(626, 440, 84, 26), "↑", Command::Scroll(-1), false);
            f.button(p, Rect(716, 440, 84, 26), "↓", Command::Scroll(1), false);
        }
        f.label(
            Rect(218, 479, 594, 26),
            error.unwrap_or(self.notice),
            12,
            if error.is_some() { p.danger } else { p.accent },
        );
        f.button(
            p,
            Rect(218, 510, 138, 34),
            labels.reload,
            Command::Reload,
            false,
        );
        if self.dirty {
            f.button(
                p,
                Rect(580, 510, 108, 34),
                labels.discard,
                Command::Discard,
                false,
            );
        }
        f.button(p, Rect(698, 510, 114, 34), labels.save, Command::Save, true);
    }

    pub fn scroll(&mut self, delta: isize) {
        self.offset = self.offset.saturating_add_signed(delta);
    }
}
