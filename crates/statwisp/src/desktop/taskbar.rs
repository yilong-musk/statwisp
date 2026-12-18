mod shell;
use super::{
    Event, Native, Options, Proxy, columns, gdi,
    panel::{Palette, Rect},
};
pub(super) use shell::Space;
use statwisp::{
    runtime::Runtime,
    settings::{Metric, Skin},
    view::View,
};
use std::sync::mpsc;
use winit::{dpi::LogicalSize, event_loop::ActiveEventLoop};

#[derive(Default)]
pub(super) struct Taskbar {
    observer: Option<mpsc::Sender<bool>>,
    paused: bool,
    pub window: Option<Strip>,
    pub space: Option<Space>,
}

pub(super) struct Strip {
    pub native: Native,
    pub input: Native,
    slot: shell::Slot,
    view: View,
    metrics: Vec<Metric>,
    skin: Skin,
}

impl Taskbar {
    pub fn sync(&mut self, el: &ActiveEventLoop, proxy: &Proxy, runtime: &Runtime) {
        let settings = runtime.settings();
        if !settings.draft().taskbar.visible {
            *self = Self::default();
            return;
        }
        if self.paused != runtime.paused() {
            self.paused = runtime.paused();
            if let Some(observer) = &self.observer
                && observer.send(self.paused).is_err()
            {
                self.observer = None;
            }
        }
        if self.observer.is_none() {
            self.space = None;
            match shell::watch(proxy.clone(), self.paused) {
                Ok(observer) => self.observer = Some(observer),
                Err(e) => eprintln!("Cannot monitor taskbar: {e}"),
            }
            return;
        }
        let metrics = &settings.draft().metrics;
        let width = columns(metrics).map(|(_, width)| width).sum();
        let Some((space, slot)) = self
            .space
            .as_ref()
            .and_then(|s| s.fit(width).map(|slot| (s, slot)))
        else {
            self.window = None;
            return;
        };
        let view = View::for_taskbar(runtime.reading());
        let skin = settings.overlay().skin;
        if let Some(strip) = &mut self.window {
            if strip.slot != slot
                && let Err(e) = space.position(
                    &slot,
                    &strip.native.renderer.hwnd,
                    &strip.input.renderer.hwnd,
                )
            {
                eprintln!("Cannot position taskbar: {e}");
                self.window = None;
                return;
            }
            if strip.slot != slot
                || strip.skin != skin
                || *metrics != strip.metrics
                || !view.matches_metrics(&strip.view, metrics)
            {
                strip.slot = slot;
                strip.view = view;
                strip.skin = skin;
                strip.metrics.clone_from(metrics);
                strip.native.window.request_redraw();
            }
            return;
        }
        let options = Options {
            strip: true,
            ..Default::default()
        };
        let open =
            |title| Native::open(el, title, LogicalSize::new(width as u32, 40), None, options);
        match open("StatWisp Taskbar")
            .and_then(|native| open("StatWisp Taskbar Input").map(|input| (native, input)))
        {
            Ok((native, input)) => {
                if let Err(e) = space.position(&slot, &native.renderer.hwnd, &input.renderer.hwnd) {
                    eprintln!("Cannot attach taskbar: {e}");
                    return;
                }
                native.window.request_redraw();
                self.window = Some(Strip {
                    native,
                    input,
                    slot,
                    view,
                    skin,
                    metrics: metrics.clone(),
                });
            }
            Err(e) => eprintln!("Taskbar unavailable: {e}"),
        }
    }
}

impl Strip {
    pub fn draw(&mut self) {
        let palette = Palette::for_taskbar(self.skin, self.slot.light);
        let logical = |v: i32| (v as f64 * 96. / f64::from(self.slot.dpi)).round() as i32;
        let w = logical(self.slot.width);
        let h = logical(self.slot.height);
        self.native.draw(|f| {
            let full = Rect(0, 0, w, h);
            f.fill(Rect(0, 0, w + 1, h + 1), gdi::KEY);
            if let Some(state) = self.view.taskbar_status(w as f32) {
                f.text(full, &state, 11, palette.text);
                return;
            }
            let mut x = 0;
            for (column, width) in columns(&self.metrics) {
                let metric = column[0];
                if metric.is_network() {
                    let row = h / column.len() as i32;
                    for (i, &m) in column.iter().enumerate() {
                        let tint = if m == Metric::Download {
                            palette.accent
                        } else {
                            palette.upload
                        };
                        let y = i as i32 * row;
                        let top = y + (row - 13) / 2;
                        for Rect(dx, dy, w, h) in super::network_arrow(m, 5, 7) {
                            f.fill(Rect(x + 6 + dx, top + dy, w, h), tint);
                        }
                        f.text(
                            Rect(x + 14, y, width - 14, row),
                            &self.view.meter(m).to_string(),
                            10,
                            palette.text,
                        );
                    }
                } else {
                    let meter = self.view.meter(metric);
                    let label = h / 4;
                    f.text(Rect(x, 0, width, label), metric.label(), 9, palette.muted);
                    f.bars(
                        &palette,
                        Rect(x + 2, label, width - 4, h - 2 * label),
                        meter.lit,
                    );
                    f.text(
                        Rect(x, h - label, width, label),
                        &meter.to_string(),
                        9,
                        palette.text,
                    );
                }
                x += width;
            }
        });
    }
}
