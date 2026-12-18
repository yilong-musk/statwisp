mod editor;
mod menu;
mod metrics;
mod palette;
mod updates;

use super::Command;
pub(super) use editor::{Edit, Editor};
pub(super) use menu::Menu;
pub(super) use metrics::{METRICS_HEIGHT, MetricEdit};
pub(super) use palette::Palette;
use statwisp::{
    i18n::Labels,
    settings::{Metric, Settings},
    view::View,
};
use winit::dpi::LogicalSize;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Page {
    Monitor,
    Settings,
    ConfirmQuit,
}

impl Page {
    pub fn size(self, settings: &Settings) -> LogicalSize<u32> {
        match self {
            Self::Monitor => {
                let (w, h) = settings
                    .overlay()
                    .size
                    .dimensions_for(&settings.draft().metrics);
                LogicalSize::new(w.into(), h.into())
            }
            Self::Settings => LogicalSize::new(416, Editor::HEIGHT as u32),
            Self::ConfirmQuit => LogicalSize::new(300, 112),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Rect(pub i32, pub i32, pub i32, pub i32);

impl Rect {
    pub fn contains(self, (x, y): (i32, i32)) -> bool {
        x >= self.0 && y >= self.1 && x < self.0 + self.2 && y < self.1 + self.3
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum TextAlign {
    Left,
    Center,
    Right,
}

#[cfg(not(target_os = "windows"))]
impl TextAlign {
    pub fn offset(self, width: f64) -> f64 {
        match self {
            Self::Left => 0.,
            Self::Center => width / 2.,
            Self::Right => width,
        }
    }
}

#[derive(PartialEq)]
pub(super) enum Paint {
    Fill(Rect, u32),
    Text(Rect, smol_str::SmolStr, i32, u32, TextAlign),
}

#[derive(Default)]
pub(super) struct Frame {
    pub paint: Vec<Paint>,
    pub hits: Vec<(Rect, Command)>,
    pub hover: Option<Command>,
}

impl Frame {
    pub fn fill(&mut self, r: Rect, color: u32) {
        self.paint.push(Paint::Fill(r, color))
    }
    pub fn text(&mut self, r: Rect, s: &str, size: i32, color: u32) {
        self.paint
            .push(Paint::Text(r, s.into(), size, color, TextAlign::Center))
    }
    fn label(&mut self, r: Rect, s: &str, size: i32, color: u32) {
        self.paint
            .push(Paint::Text(r, s.into(), size, color, TextAlign::Left))
    }
    fn button(&mut self, p: &Palette, r: Rect, label: &str, cmd: Command, selected: bool) {
        let hover = self.hover == Some(cmd);
        self.fill(
            r,
            if hover {
                p.hover
            } else if selected {
                p.selection
            } else {
                p.control
            },
        );
        self.text(r, label, 13, if selected { p.accent } else { p.text });
        self.hits.push((r, cmd));
    }

    fn background(&mut self, p: &Palette, w: i32, h: i32) {
        self.fill(Rect(0, 0, w, h), p.border);
        self.fill(Rect(1, 1, w - 2, h - 2), p.background);
    }

    pub fn monitor(&mut self, settings: &Settings, view: &View) {
        let p = Palette::for_skin(settings.overlay().skin);
        let size = Page::Monitor.size(settings);
        let (w, h) = (size.width as i32, size.height as i32);
        let (header, metrics) = Metric::split_header(&settings.draft().metrics);
        let title = h * 22 / 100;
        let font = h / 10 + 1;
        self.background(p, w, h);
        self.hits.push((Rect(0, 0, w, title), Command::Drag));
        self.fill(Rect(9, title, w - 18, 1), p.border);
        if let Some(status) = view.status {
            self.text(Rect(4, 0, w - 8, title), status, font, p.accent);
        } else {
            let name = (h * 3 / 4).min(w - 8);
            self.text(Rect(4, 0, name, title), "StatWisp", font + 1, p.text);
            for (i, &metric) in header.iter().rev().enumerate() {
                let width = ((w - name - 13) / header.len() as i32).min(font * 8);
                let right = w - 9 - i as i32 * width;
                let (arrow, color) = if metric == Metric::Download {
                    ("↓", p.accent)
                } else {
                    ("↑", p.upload)
                };
                self.paint.push(Paint::Text(
                    Rect(right - width + 4, 0, width - 4, title),
                    smol_str::format_smolstr!("{arrow} {}", view.meter(metric)),
                    font,
                    color,
                    TextAlign::Right,
                ));
            }
        }
        let step = (w - 16) as f32 / metrics.len() as f32;
        let start = title + h * 15 / 100;
        let end = h - h * 29 / 100;
        for (i, &metric) in metrics.iter().enumerate() {
            let x = 8 + (step * i as f32).round() as i32;
            let width = step.round() as i32;
            let meter = view.meter(metric);
            self.text(
                Rect(x, title, width, start - title),
                metric.label(),
                font - 1,
                p.muted,
            );
            let bar = (width * 7 / 10).min(52);
            self.bars(
                p,
                Rect(x + (width - bar) / 2, start, bar, end - start),
                meter.lit,
            );
            let mid = end + (h - end) / 2;
            self.text(
                Rect(x, end, width, mid - end),
                &meter.value,
                font + 1,
                p.text,
            );
            self.text(
                Rect(x, mid - 1, width, h - mid - 2),
                &meter.unit,
                font - 1,
                p.muted,
            );
        }
    }

    pub fn bars(&mut self, p: &Palette, Rect(x, y, w, h): Rect, lit: u8) {
        let step = if h >= 20 { 1 } else { 2 };
        for index in (1..=10).step_by(step) {
            let top = y + h * (11 - index as i32 - step as i32) / 10;
            let bottom = y + h * (11 - index as i32) / 10;
            self.fill(
                Rect(x, top, w, (bottom - top - 1).max(1)),
                p.segment(index, step as u8, lit),
            );
        }
    }

    pub fn confirm(&mut self, p: &Palette, labels: &Labels) {
        self.background(p, 300, 112);
        self.label(Rect(16, 8, 268, 28), labels.confirm_quit, 17, p.text);
        self.label(Rect(16, 36, 268, 20), labels.no_tray, 13, p.muted);
        self.button(
            p,
            Rect(110, 68, 80, 28),
            labels.cancel,
            Command::Back,
            false,
        );
        self.button(p, Rect(200, 68, 84, 28), labels.quit, Command::Quit, true);
    }
}
