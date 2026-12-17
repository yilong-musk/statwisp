use std::{io, rc::Rc};

use block2::RcBlock;
use objc2::{AnyThread, MainThreadMarker, rc::Retained, runtime::Bool};
use objc2_app_kit::{
    NSAppearance, NSAutoresizingMaskOptions, NSBezierPath, NSCellImagePosition, NSColor, NSImage,
    NSImageView, NSMenu, NSWindowOcclusionState, NSWindowOrderingMode,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, ns_string};
use statwisp::{
    runtime::Runtime,
    settings::{Metric, Skin},
    view::{SEGMENTS, View},
};
use tray_icon::TrayIcon;

use super::super::{
    columns,
    macos::{Canvas, Drawing},
    panel::Palette,
};

#[derive(Default)]
pub(super) struct MenuBar {
    display: Display,
    paired_on: Option<NSRect>,
}

#[derive(Default)]
enum Display {
    #[default]
    Empty,
    Gauge(Option<u8>),
    Readings(Rc<Strip>, Retained<NSImageView>),
}

struct Strip {
    drawing: Drawing,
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
        let main = MainThreadMarker::new().ok_or(tray_icon::Error::NotMainThread)?;
        let button = tray
            .ns_status_item()
            .and_then(|item| item.button(main))
            .ok_or_else(|| io::Error::other("Menu bar button unavailable"))?;
        if draft.macos.compact_menu_bar {
            if matches!(self.display, Display::Gauge(old) if old == level) {
                return Ok(());
            }
            if let Display::Readings(_, view) = &self.display {
                view.removeFromSuperview();
            }
            button.setImage(Some(&gauge(level)));
            if !matches!(self.display, Display::Gauge(_)) {
                button.setImagePosition(NSCellImagePosition::ImageOnly);
                tray.set_title(None::<&str>);
                tray.set_show_menu_on_left_click(true);
            }
            self.display = Display::Gauge(level);
            self.paired_on = None;
            return Ok(());
        }
        let previous = match &self.display {
            Display::Readings(strip, _) => Some(strip.as_ref()),
            _ => None,
        };
        let window = button.window();
        let screen = window
            .as_ref()
            .and_then(|window| window.screen())
            .map(|screen| screen.frame());
        // Keep the narrower layout until the display or selection changes to avoid resize loops.
        let selection_changed = previous.is_none_or(|old| old.metrics != draft.metrics);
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
            && let Some(old) = previous
            && old.paired == paired
            && old.skin == skin
            && old.view.matches_metrics(&view, &draft.metrics)
        {
            return Ok(());
        }
        let strip = Rc::new(Strip {
            drawing: previous.map(|old| old.drawing.clone()).unwrap_or_default(),
            view,
            metrics: draft.metrics.clone(),
            skin,
            paired,
        });
        let width = strip.width();
        let resized = previous.is_none_or(|old| old.width() != width);
        let content = strip.clone();
        let image = strip
            .drawing
            .image(NSSize::new(width, 21.), move |canvas| content.draw(canvas));
        if resized {
            // Keep the native button's image size stable between layout changes.
            let spacer = NSImage::initWithSize(NSImage::alloc(), image.size());
            button.setImage(Some(&spacer));
            button.setImagePosition(NSCellImagePosition::ImageOnly);
            tray.set_title(None::<&str>);
            tray.set_show_menu_on_left_click(false);
        }
        let image_view = match &self.display {
            Display::Readings(_, view) => view.clone(),
            _ => {
                let view = NSImageView::initWithFrame(main.alloc(), button.bounds());
                view.setWantsLayer(true);
                view.setAutoresizingMask(
                    NSAutoresizingMaskOptions::ViewWidthSizable
                        | NSAutoresizingMaskOptions::ViewHeightSizable,
                );
                // Keep tray-icon's tracking view above the readings for both mouse buttons.
                button.addSubview_positioned_relativeTo(&view, NSWindowOrderingMode::Below, None);
                view
            }
        };
        image_view.setImage(Some(&image));
        self.display = Display::Readings(strip, image_view);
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

    fn draw(&self, canvas: &mut Canvas) {
        let light = !NSAppearance::currentDrawingAppearance()
            .name()
            .containsString(ns_string!("Dark"));
        let palette = Palette::for_taskbar(self.skin, light);
        let width = self.width();
        if let Some(label) = self.view.taskbar_status(width as f32) {
            canvas.text(
                &label,
                NSPoint::new(width / 2., 10.5),
                width,
                11.,
                palette.text,
                true,
            );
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
                            canvas.fill(
                                x,
                                y + 4. - f64::from(step),
                                2.,
                                1.,
                                palette.segment(step, 2, reading.lit),
                            );
                        }
                        2.
                    };
                    let size = if self.paired { 8.5 } else { 10. };
                    canvas.text(
                        label,
                        NSPoint::new(x + offset + 4., y),
                        8.,
                        size,
                        tint,
                        true,
                    );
                    canvas.text(
                        &smol_str::format_smolstr!("{reading}"),
                        NSPoint::new(x + (width + offset + 6.) / 2., y),
                        width - offset - 10.,
                        size,
                        palette.text,
                        true,
                    );
                }
            } else {
                let reading = self.view.meter(metric);
                for step in 1..=SEGMENTS {
                    canvas.fill(
                        x,
                        21. - f64::from(step) * 2.,
                        4.,
                        1.,
                        palette.segment(step, 1, reading.lit),
                    );
                }
                let center = x + width / 2. + 2.;
                canvas.text(
                    metric.label(),
                    NSPoint::new(center, 5.),
                    width - 7.,
                    8.5,
                    palette.muted,
                    true,
                );
                canvas.text(
                    &smol_str::format_smolstr!("{reading}"),
                    NSPoint::new(center, 16.),
                    width - 7.,
                    10.,
                    palette.text,
                    true,
                );
            }
            x += width;
        }
    }
}

fn gauge(level: Option<u8>) -> Retained<NSImage> {
    let draw = RcBlock::new(move |_: NSRect| {
        if let Some(level) = level {
            for i in 0..5 {
                let height = 4. + 3. * f64::from(i);
                NSColor::colorWithWhite_alpha(0., if i < level { 1. } else { 0.42 }).setFill();
                NSBezierPath::fillRect(NSRect::new(
                    NSPoint::new(1. + 3.5 * f64::from(i), 17. - height),
                    NSSize::new(2., height),
                ));
            }
        } else {
            NSColor::blackColor().setFill();
            NSBezierPath::fillRect(NSRect::new(NSPoint::new(3., 8.), NSSize::new(12., 2.)));
        }
        Bool::YES
    });
    let image = NSImage::imageWithSize_flipped_drawingHandler(NSSize::new(18., 18.), true, &draw);
    image.setTemplate(true);
    image
}
