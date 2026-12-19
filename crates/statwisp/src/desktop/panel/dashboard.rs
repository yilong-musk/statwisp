use super::{Command, Frame, Labels, Metric, Palette, Rect, Settings, View};
use crate::{desktop::Surface, updater::CURRENT};
use statwisp::runtime::Runtime;
use winit::dpi::LogicalSize;

pub(in crate::desktop) const MAIN_SIZE: LogicalSize<u32> = LogicalSize::new(840, 568);

#[derive(Clone, Copy, PartialEq)]
pub(in crate::desktop) enum Section {
    Overview,
    Metrics,
    Settings,
}

impl Frame {
    pub(super) fn panel(&mut self, Rect(x, y, w, h): Rect, color: u32) {
        for (dy, inset) in [4, 2, 1, 1].into_iter().enumerate() {
            for top in [y + dy as i32, y + h - 1 - dy as i32] {
                self.fill(Rect(x + inset, top, w - 2 * inset, 1), color);
            }
        }
        self.fill(Rect(x, y + 4, w, h - 8), color);
    }

    pub(super) fn switch(
        &mut self,
        p: &Palette,
        r: Rect,
        title: &str,
        enabled: bool,
        cmd: Command,
    ) {
        let Rect(x, y, w, h) = r;
        self.label(
            Rect(x, y, w - 48, h),
            title,
            13,
            if self.hover == Some(cmd) {
                p.accent
            } else {
                p.text
            },
        );
        let right = x + w;
        let top = y + h / 2 - 9;
        self.panel(
            Rect(right - 34, top, 34, 18),
            if enabled { p.accent } else { p.border },
        );
        self.panel(
            Rect(right - if enabled { 15 } else { 31 }, top + 3, 12, 12),
            if enabled { p.background } else { p.muted },
        );
        self.hits.push((r, cmd));
    }

    pub fn sidebar(
        &mut self,
        p: &Palette,
        labels: &Labels,
        section: Section,
        view: &View,
        runtime: &Runtime,
        dirty: bool,
    ) {
        self.fill(
            Rect(0, 0, MAIN_SIZE.width as i32, MAIN_SIZE.height as i32),
            p.background,
        );
        self.fill(Rect(0, 0, 190, 568), p.surface);
        self.fill(Rect(189, 0, 1, 568), p.idle);
        for (i, height) in [11, 19, 29, 22, 14].into_iter().enumerate() {
            self.fill(
                Rect(24 + i as i32 * 6, 53 - height, 4, height),
                if i < 3 { p.accent } else { p.upload },
            );
        }
        self.label(Rect(65, 21, 116, 34), "StatWisp", 21, p.text);
        self.label(Rect(66, 51, 110, 18), &format!("v{CURRENT}"), 12, p.muted);
        for (i, (page, title)) in [
            (Section::Overview, labels.overview),
            (Section::Metrics, labels.displayed_metrics),
            (Section::Settings, labels.settings),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 98 + i as i32 * 48;
            let r = Rect(12, y, 165, 40);
            let cmd = Command::Open(page);
            let selected = page == section;
            if selected || self.hover == Some(cmd) {
                self.panel(r, if selected { p.selection } else { p.control });
            }
            let color = if selected { p.accent } else { p.muted };
            for j in 0..3 {
                match page {
                    Section::Overview => {
                        self.fill(Rect(26 + j * 6, y + 20 - j * 4, 4, 8 + j * 4), color)
                    }
                    Section::Metrics => {
                        self.fill(Rect(26, y + 13 + j * 6, 3, 3), color);
                        self.fill(Rect(32, y + 13 + j * 6, 10, 3), color);
                    }
                    Section::Settings => {
                        self.fill(Rect(26, y + 13 + j * 6, 16, 2), color);
                        self.fill(Rect(28 + (j % 2) * 8, y + 12 + j * 6, 4, 4), color);
                    }
                }
            }
            self.label(Rect(54, y, 120, 40), title, 13, color);
            self.hits.push((r, cmd));
        }
        if dirty {
            self.fill(Rect(155, 211, 6, 6), p.accent);
        }
        self.fill(Rect(20, 444, 150, 1), p.border);
        let color = if view.status.is_some() {
            p.muted
        } else {
            p.accent
        };
        self.panel(Rect(23, 473, 10, 10), color);
        self.label(
            Rect(41, 463, 135, 30),
            &format!(
                "{}  ·  {} ms",
                view.state(),
                runtime.settings().draft().sampling.interval_ms
            ),
            13,
            color,
        );
        self.button(
            p,
            Rect(18, 508, 153, 34),
            if runtime.paused() {
                labels.resume
            } else {
                labels.pause
            },
            Command::TogglePause,
            false,
        );
    }

    pub fn overview(
        &mut self,
        p: &Palette,
        labels: &Labels,
        settings: &Settings,
        view: &View,
        overlay: Option<bool>,
    ) {
        let draft = settings.draft();
        let metrics = &draft.metrics;
        self.label(Rect(218, 22, 340, 38), labels.overview, 24, p.text);
        self.button(
            p,
            Rect(654, 25, 158, 32),
            labels.manage_metrics,
            Command::Open(Section::Metrics),
            false,
        );
        let columns = match metrics.len() {
            1..=3 => 1,
            4..=6 => 2,
            _ => 3,
        };
        let rows = metrics.len().div_ceil(columns);
        let width = 606 / columns as i32;
        let height = 396 / rows as i32;
        for (i, &metric) in metrics.iter().enumerate() {
            let x = 218 + (i % columns) as i32 * width;
            let y = 82 + (i / columns) as i32 * height;
            let meter = view.meter(metric);
            let color = match metric {
                Metric::Upload | Metric::Write => p.upload,
                Metric::Download | Metric::Read => p.accent,
                _ => p.text,
            };
            self.panel(Rect(x, y, width - 12, height - 12), p.surface);
            let compact = height < 110;
            let inset = if compact { 12 } else { 18 };
            let inner = width - 12 - inset * 2;
            let left = x + inset;
            let value = meter.to_string();
            let font = if columns == 3 && value.len() > 13 {
                15
            } else if compact {
                16
            } else if columns == 3 || value.len() > 13 {
                20
            } else {
                29
            };
            self.label(
                Rect(left, y + if compact { 4 } else { 12 }, inner, 20),
                metric.long_name(),
                13,
                p.muted,
            );
            self.label(
                Rect(
                    left,
                    y + if compact { 21 } else { 32 },
                    inner,
                    height - if compact { 49 } else { 79 },
                ),
                &value,
                font,
                color,
            );
            for j in 0..10 {
                let start = j * (inner + 3) / 10;
                let end = (j + 1) * (inner + 3) / 10;
                let shade = if j >= i32::from(meter.lit) {
                    p.idle
                } else if color == p.text {
                    p.segment(j as u8 + 1, 1, meter.lit)
                } else {
                    color
                };
                self.fill(
                    Rect(
                        left + start,
                        y + height - if compact { 25 } else { 36 },
                        end - start - 3,
                        if compact { 4 } else { 7 },
                    ),
                    shade,
                );
            }
        }
        let y = 82 + rows as i32 * height + 12;
        if let Some(visible) = overlay {
            self.fill(Rect(218, y, 594, 1), p.idle);
            self.switch(
                p,
                Rect(218, y + 12, 274, 40),
                labels.overlay,
                visible,
                Command::SetVisibility(Surface::Overlay, !visible),
            );
            #[cfg(target_os = "macos")]
            self.switch(
                p,
                Rect(538, y + 12, 274, 40),
                labels.menu_bar_widget,
                !draft.macos.compact_menu_bar,
                Command::ToggleCompact,
            );
        }
        #[cfg(target_os = "windows")]
        self.switch(
            p,
            Rect(538, y + 12, 274, 40),
            labels.taskbar,
            draft.taskbar.visible,
            Command::SetVisibility(Surface::Taskbar, !draft.taskbar.visible),
        );
    }
}
