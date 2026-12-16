use std::{io, sync::Arc};

use block2::RcBlock;
use objc2::{MainThreadMarker, rc::Retained, runtime::Bool};
use objc2_app_kit::{
    NSAppearance, NSAttributedStringNSStringDrawing, NSBezierPath, NSColor, NSFont, NSImage,
    NSMenu, NSTextFieldCell, NSWindowOcclusionState,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use statwisp::{
    runtime::Runtime,
    settings::{Metric, Skin},
    view::{SEGMENTS, View},
};
use tray_icon::TrayIcon;

use super::super::{columns, panel::Palette};

#[derive(Default)]
pub(super) struct MenuBar {
    strip: Option<Arc<Strip>>,
    paired_on: Option<NSRect>,
    level: Option<u8>,
}

struct Strip {
    view: View,
    metrics: Vec<Metric>,
    skin: Skin,
    paired: bool,
}

impl MenuBar {
    pub fn update(
        &mut self,
        tray: &TrayIcon,
        runtime: &Runtime,
        level: Option<u8>,
    ) -> tray_icon::Result<()> {
        let draft = runtime.settings().draft();
        if draft.macos.compact_menu_bar {
            self.paired_on = None;
            let switched = self.strip.take().is_some();
            if switched {
                tray.set_show_menu_on_left_click(true);
            }
            if switched || self.level != level {
                tray.set_icon(Some(super::icon(level)))?;
                self.level = level;
            }
            return Ok(());
        }

        let main = MainThreadMarker::new().ok_or(tray_icon::Error::NotMainThread)?;
        let button = tray
            .ns_status_item()
            .and_then(|item| item.button(main))
            .ok_or_else(|| io::Error::other("Menu bar button unavailable"))?;
        let window = button.window();
        let screen = window
            .as_ref()
            .and_then(|window| window.screen())
            .map(|screen| screen.frame());
        // Keep the narrower layout until the display or selection changes to avoid resize loops.
        let selection_changed = self
            .strip
            .as_ref()
            .is_none_or(|old| old.metrics != draft.metrics);
        let display_changed = self.paired_on.is_some() && screen != self.paired_on;
        if selection_changed || display_changed || draft.metrics.len() < 2 {
            self.paired_on = None;
        } else if self.paired_on.is_none()
            && let Some(window) = window
            && window.frame().size.height > 0.
            && NSMenu::menuBarVisible(main)
            && !window
                .occlusionState()
                .contains(NSWindowOcclusionState::Visible)
        {
            self.paired_on = screen;
        }
        let view = View::for_taskbar(runtime.reading());
        let paired = self.paired_on.is_some();
        let skin = draft.overlay.skin;
        if !selection_changed
            && let Some(old) = &self.strip
            && old.paired == paired
            && old.skin == skin
            && old.view.status == view.status
            && draft
                .metrics
                .iter()
                .all(|&metric| old.view.meter(metric) == view.meter(metric))
        {
            return Ok(());
        }
        let strip = Arc::new(Strip {
            view,
            metrics: draft.metrics.clone(),
            skin,
            paired,
        });
        let width = strip.width();
        let content = strip.clone();
        let draw = RcBlock::new(move |_: NSRect| {
            let Some(main) = MainThreadMarker::new() else {
                return Bool::NO;
            };
            content.draw(main);
            Bool::YES
        });
        let image =
            NSImage::imageWithSize_flipped_drawingHandler(NSSize::new(width, 21.), true, &draw);
        button.setImage(Some(&image));
        if self.strip.as_ref().is_none_or(|old| old.width() != width) {
            // Refresh tray-icon's mouse tracking view after changing the native image width.
            tray.set_title(None::<&str>);
            tray.set_show_menu_on_left_click(false);
        }
        self.strip = Some(strip);
        Ok(())
    }
}

impl Strip {
    fn columns(&self) -> impl Iterator<Item = (&[Metric], f64)> {
        let mut full = columns(&self.metrics);
        let mut pairs = self.metrics.chunks(2);
        std::iter::from_fn(move || {
            if self.paired {
                pairs.next().map(|pair| (pair, 31.))
            } else {
                full.next().map(|(column, width)| {
                    let gap = if column[0].is_network() { 0. } else { 2. };
                    (column, f64::from(width) + gap)
                })
            }
        })
    }

    fn width(&self) -> f64 {
        self.columns().map(|(_, width)| width).sum()
    }

    fn draw(&self, main: MainThreadMarker) {
        let light = !NSAppearance::currentDrawingAppearance()
            .name()
            .to_string()
            .contains("Dark");
        let palette = Palette::for_taskbar(self.skin, light);
        let cell = NSTextFieldCell::initTextCell(main.alloc(), &NSString::new());
        let text = |value: &str, center: f64, y: f64, width: f64, size: f64, rgb| {
            cell.setStringValue(&NSString::from_str(value));
            cell.setTextColor(Some(&color(rgb)));
            cell.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(
                size, 0.3,
            )));
            let mut label = cell.attributedStringValue();
            if label.size().width > width {
                let fit = size * width / label.size().width;
                cell.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(
                    fit, 0.3,
                )));
                label = cell.attributedStringValue();
            }
            let bounds = label.size();
            label.drawAtPoint(NSPoint::new(
                (center - bounds.width / 2.).round(),
                (y - bounds.height / 2.).round(),
            ));
        };
        let width = self.width();
        if let Some(label) = self.view.taskbar_status(width as f32) {
            text(&label, width / 2., 10.5, width, 11., palette.text);
            return;
        }
        let mut x = 0.;
        for (column, width) in self.columns() {
            let metric = column[0];
            if self.paired || metric.is_network() {
                for (row, &metric) in column.iter().enumerate() {
                    let reading = self.view.meter(metric);
                    let y = if column.len() == 1 {
                        10.5
                    } else {
                        5. + row as f64 * 11.
                    };
                    let (label, tint) = match metric {
                        Metric::Download => ("↓", palette.accent),
                        Metric::Upload => ("↑", palette.upload),
                        Metric::Cpu => ("C", palette.muted),
                        Metric::Ram => ("M", palette.muted),
                        Metric::Gpu => ("G", palette.muted),
                        Metric::Vram => ("S", palette.muted),
                        Metric::Read => ("R", palette.muted),
                        Metric::Write => ("W", palette.muted),
                    };
                    let offset = if metric.is_network() {
                        0.
                    } else {
                        for step in (1..=SEGMENTS).step_by(2) {
                            color(palette.segment(step, 2, reading.lit)).setFill();
                            NSBezierPath::fillRect(NSRect::new(
                                NSPoint::new(x, y + 4. - f64::from(step)),
                                NSSize::new(2., 1.),
                            ));
                        }
                        2.
                    };
                    let size = if self.paired { 8.5 } else { 10. };
                    text(label, x + offset + 4., y, 8., size, tint);
                    text(
                        &reading.to_string(),
                        x + (width + offset + 6.) / 2.,
                        y,
                        width - offset - 10.,
                        size,
                        palette.text,
                    );
                }
            } else {
                let reading = self.view.meter(metric);
                for step in 1..=SEGMENTS {
                    color(palette.segment(step, 1, reading.lit)).setFill();
                    NSBezierPath::fillRect(NSRect::new(
                        NSPoint::new(x, 21. - f64::from(step) * 2.),
                        NSSize::new(4., 1.),
                    ));
                }
                let center = x + width / 2. + 2.;
                text(metric.label(), center, 5., width - 8., 8.5, palette.muted);
                text(
                    &reading.to_string(),
                    center,
                    16.,
                    width - 8.,
                    10.,
                    palette.text,
                );
            }
            x += width;
        }
    }
}

fn color(rgb: u32) -> Retained<NSColor> {
    let [_, r, g, b] = rgb.to_be_bytes();
    let channel = |c| f64::from(c) / 255.;
    NSColor::colorWithSRGBRed_green_blue_alpha(channel(r), channel(g), channel(b), 1.)
}
