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
    pub(super) interfaces: Vec<String>,
    pub(super) offset: usize,
    pub(super) path: String,
    pub(super) notice: &'static str,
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
    pub fn scroll(&mut self, delta: isize) {
        self.offset = self.offset.saturating_add_signed(delta);
    }
}

use statwisp::settings::Metric;

#[derive(Clone, Copy, PartialEq)]
pub(in crate::desktop) enum MetricEdit {
    Add(Metric),
    Remove(Metric),
    Move(Metric, isize),
    Reset,
}

impl MetricEdit {
    pub(in crate::desktop) fn apply(self, metrics: &mut Vec<Metric>) {
        match self {
            Self::Add(metric) if !metrics.contains(&metric) => metrics.push(metric),
            Self::Remove(metric) if metrics.len() > 1 => metrics.retain(|m| *m != metric),
            Self::Move(metric, delta) => {
                if let Some(index) = metrics.iter().position(|m| *m == metric)
                    && let Some(to) = index.checked_add_signed(delta)
                    && to < metrics.len()
                {
                    metrics.swap(index, to);
                }
            }
            Self::Reset => *metrics = Metric::DEFAULTS.to_vec(),
            _ => {}
        }
    }
}
