mod shell;

use std::sync::mpsc;

use gpui::{
    AsyncApp, Bounds, Context, FontWeight, MouseButton, Window, WindowBackgroundAppearance,
    WindowBounds, WindowHandle, WindowKind, WindowOptions, div, point, prelude::*, px, rgb, size,
};
use statwisp::{
    runtime::Reading,
    settings::{Metric, Settings, Skin},
    view::{Meter, View},
};
use winsafe::HWND;

use super::{
    Command, Event, Proxy,
    panel::{Palette, meter_bars, network_rates},
};
use shell::Slot;
pub(super) use shell::Space;

const NETWORK_WIDTH: i32 = 42;
fn columns(metrics: &[Metric]) -> impl Iterator<Item = (&[Metric], i32)> {
    metrics
        .chunk_by(|a, b| a.is_network() && b.is_network())
        .map(|column| {
            let width = match column[0] {
                Metric::Download | Metric::Upload => NETWORK_WIDTH,
                Metric::Cpu | Metric::Ram | Metric::Gpu => 25,
                Metric::Vram => 33,
                Metric::Read | Metric::Write => 29,
            };
            (column, width)
        })
}
const VALUE_SIZE: f32 = 9.;
const TITLE: &str = "StatWisp Taskbar";

#[derive(Default)]
pub(super) struct Taskbar {
    observer: Option<mpsc::Sender<()>>,
    window: Option<Strip>,
    space: Option<Space>,
}

struct Strip {
    handle: WindowHandle<Readings>,
    native: HWND,
    slot: Slot,
}

impl Taskbar {
    pub fn hide(&mut self, cx: &mut AsyncApp) {
        if let Some(Strip { handle, .. }) = self.window.take() {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        }
    }

    pub fn set_space(&mut self, space: Option<Space>) {
        self.space = space;
    }

    pub async fn sync(
        &mut self,
        settings: &Settings,
        proxy: &Proxy,
        reading: &Reading,
        cx: &mut AsyncApp,
    ) {
        if !settings.draft().taskbar.visible {
            self.observer = None;
            self.space = None;
            self.hide(cx);
            return;
        }
        if self.observer.is_none() {
            self.space = None;
            match shell::watch(proxy.clone()) {
                Ok(observer) => self.observer = Some(observer),
                Err(error) => eprintln!("Cannot monitor taskbar: {error}"),
            }
            return;
        }
        if self.window.as_ref().is_some_and(|strip| {
            strip.native.GetWindowThreadProcessId().0 != winsafe::GetCurrentThreadId()
        }) {
            self.hide(cx);
        }
        let metrics = &settings.draft().metrics;
        let width = columns(metrics).map(|(_, width)| width).sum();
        let Some(space) = &self.space else {
            self.hide(cx);
            return;
        };
        let Some(slot) = space.fit(width) else {
            self.hide(cx);
            return;
        };
        let skin = settings.overlay().skin;
        let view = View::for_taskbar(reading);
        let logical = |value: i32| px(value as f32 * 96. / slot.dpi as f32);
        let origin = point(logical(slot.x), logical(slot.y));
        if let Some(strip) = &mut self.window {
            if strip.slot != slot
                && let Err(error) = space.position(&slot, &strip.native)
            {
                eprintln!("Cannot position taskbar readings: {error}");
                self.hide(cx);
                return;
            }
            let _ = strip.handle.update(cx, |readings, _, cx| {
                if readings.view != view
                    || readings.skin != skin
                    || readings.metrics != *metrics
                    || strip.slot != slot
                {
                    readings.origin = origin;
                    readings.light = slot.light;
                    readings.skin = skin;
                    readings.view = view;
                    readings.metrics.clone_from(metrics);
                    cx.notify();
                }
            });
            strip.slot = slot;
            return;
        }
        let options = WindowOptions {
            kind: WindowKind::PopUp,
            focus: false,
            titlebar: None,
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                origin,
                size(logical(slot.width), logical(slot.height)),
            ))),
            window_background: WindowBackgroundAppearance::Transparent,
            is_resizable: false,
            is_movable: false,
            is_minimizable: false,
            ..Default::default()
        };
        let proxy = proxy.clone();
        let light = slot.light;
        let metrics = metrics.clone();
        let handle = match cx
            .open_window(options, move |window, cx| {
                window.set_window_title(TITLE);
                window.on_window_should_close(cx, |_, _| false);
                cx.new(|_| Readings {
                    origin,
                    metrics,
                    view,
                    skin,
                    proxy,
                    light,
                })
            })
            .await
        {
            Ok(handle) => handle,
            Err(error) => {
                eprintln!("Taskbar readings unavailable: {error}");
                return;
            }
        };
        let Some(native) = super::native_window(TITLE) else {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
            return;
        };
        if let Err(error) = space.position(&slot, &native) {
            eprintln!("Cannot attach taskbar readings: {error}");
            let _ = handle.update(cx, |_, window, _| window.remove_window());
            return;
        }
        self.window = Some(Strip {
            handle,
            native,
            slot,
        });
    }
}

struct Readings {
    metrics: Vec<Metric>,
    origin: gpui::Point<gpui::Pixels>,
    view: View,
    skin: Skin,
    light: bool,
    proxy: Proxy,
}

impl Render for Readings {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::for_taskbar(self.skin, self.light);
        let short = window.viewport_size().height < px(40.);
        let left = self.proxy.clone();
        let right = self.proxy.clone();
        let origin = self.origin;
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(10.))
            .line_height(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(palette.text))
            .whitespace_nowrap()
            .cursor_pointer()
            .on_mouse_up(MouseButton::Left, move |_, _, _| {
                let _ = left.unbounded_send(Event::Command(Command::ToggleOverlay));
            })
            .on_mouse_up(MouseButton::Right, move |event, _, cx| {
                cx.stop_propagation();
                let position = origin + event.position;
                let _ = right.unbounded_send(Event::StatusMenu(position));
            })
            .overflow_hidden()
            .map(|panel| match self.view.status {
                Some(status) if window.viewport_size().width >= px(120.) => {
                    panel.child(format!("StatWisp · {status}"))
                }
                Some(status) if window.viewport_size().width >= px(65.) => panel.child(status),
                Some(status) => panel.child(match status {
                    "Paused" => "Ⅱ",
                    "Starting" => "…",
                    _ => "--",
                }),
                None => panel.children(columns(&self.metrics).map(|(column, width)| {
                    let metric = column[0];
                    if metric.is_network() {
                        network_rates(
                            &self.view,
                            column,
                            &palette,
                            px(width as f32),
                            px(VALUE_SIZE),
                        )
                        .flex_col()
                        .when(!short, |rates| rates.gap(px(4.)))
                        .into_any_element()
                    } else {
                        meter(
                            metric.label(),
                            self.view.meter(metric),
                            &palette,
                            width,
                            short,
                        )
                        .into_any_element()
                    }
                })),
            })
    }
}

fn meter(
    label: &'static str,
    reading: &Meter,
    palette: &Palette,
    width: i32,
    short: bool,
) -> impl IntoElement {
    let value = reading.to_string();
    let bar_width = px(width as f32 - 5.);
    div()
        .flex()
        .flex_col()
        .items_center()
        .w(px(width as f32))
        .child(
            div()
                .text_size(px(8.))
                .line_height(px(10.))
                .text_color(rgb(palette.muted))
                .child(label),
        )
        .child(meter_bars(reading, palette, bar_width, px(1.), short))
        .child(
            div()
                .text_size(px(if value.len() > 4 { 8. } else { VALUE_SIZE }))
                .line_height(px(11.))
                .child(value),
        )
}
