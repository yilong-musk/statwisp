use std::rc::Rc;

mod editor;
mod menu;
mod metrics;
pub(super) use metrics::{MetricEdit, MetricsEditor};
mod palette;

#[cfg(target_os = "windows")]
pub(super) use menu::Menu;
pub(super) use palette::Palette;

pub(super) use editor::{Edit, Editor};
use gpui::{
    AsyncApp, Context, FontWeight, MouseButton, PathBuilder, Pixels, Size, Window,
    WindowBackgroundAppearance, WindowBounds, WindowControlArea, WindowDecorations, WindowHandle,
    WindowKind, WindowOptions, canvas, div, point, prelude::*, px, rgb, size,
};
use statwisp::{
    runtime::Reading,
    settings::{Metric, OverlaySize, Settings},
    view::{Meter, SEGMENTS, View},
};

use super::{Command, Desktop, Event, Proxy, placement::WindowPlacement};

const TITLE: &str = "StatWisp";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Page {
    Monitor,
    Settings,
    ConfirmQuit,
}

#[derive(Clone, Copy)]
struct Layout(OverlaySize);

impl Layout {
    fn px(self, small: f32, medium: f32, large: f32) -> Pixels {
        px(match self.0 {
            OverlaySize::Small => small,
            OverlaySize::Medium => medium,
            OverlaySize::Large => large,
        })
    }
}

impl Page {
    pub fn size(self, settings: &Settings) -> Size<Pixels> {
        match self {
            Self::Settings if cfg!(target_os = "macos") => size(px(442.), px(620.)),
            Self::Settings => size(px(442.), px(528.)),
            Self::Monitor => {
                let (width, height) = settings
                    .overlay()
                    .size
                    .dimensions_for(&settings.draft().metrics);
                size(px(f32::from(width)), px(f32::from(height)))
            }
            Self::ConfirmQuit => size(px(352.), px(178.)),
        }
    }
}

pub(super) struct Panel {
    pub page: Page,
    pub click_through: bool,
    #[cfg(target_os = "macos")]
    pub all_spaces: bool,
    can_enable: bool,
    proxy: Proxy,
    view: View,
    metrics: Vec<Metric>,
    menu_state: menu::MenuState,
    palette: &'static Palette,
    layout: Layout,
    opacity: f32,
    pin: bool,
    menu: Option<menu::ContextMenu>,
    editor: Option<Rc<Editor>>,
    error: Option<String>,
}

impl Panel {
    pub fn new(app: &Desktop, page: Page, view: View) -> Self {
        let settings = app.runtime.settings();
        let overlay = settings.overlay();
        let skin = app
            .editor
            .as_ref()
            .map_or(overlay.skin, |editor| editor.draft.overlay.skin);
        Self {
            palette: Palette::for_skin(skin),
            page,
            click_through: app.click_through(page),
            #[cfg(target_os = "macos")]
            all_spaces: page == Page::Monitor && settings.draft().macos.all_spaces,
            can_enable: app.supports_click_through && app.tray.is_some(),
            view,
            metrics: settings.draft().metrics.clone(),
            menu: None,
            editor: app.editor.clone(),
            proxy: app.proxy.clone(),
            menu_state: menu::MenuState::new(app, true),
            layout: Layout(overlay.size),
            opacity: f32::from(overlay.opacity_percent) / 100.,
            pin: overlay.always_on_top,
            error: app
                .error
                .as_ref()
                .map(|error| format!("Settings not applied: {error}"))
                .or_else(|| match app.runtime.reading() {
                    Reading::Unavailable(error) => Some(error.clone()),
                    _ => None,
                }),
        }
    }

    pub fn update_readings(&mut self, app: &Desktop, view: View) -> bool {
        if self.view.status != view.status {
            self.refresh(app, None, view);
        } else if self.page == Page::Monitor && !self.view.matches_metrics(&view, &self.metrics) {
            self.view = view;
        } else {
            return false;
        }
        true
    }

    pub fn refresh(&mut self, app: &Desktop, page: Option<Page>, view: View) {
        let mut next = Self::new(app, page.unwrap_or(self.page), view);
        if page.is_none() && self.menu_state == next.menu_state {
            next.menu = self.menu.take();
        }
        *self = next;
    }

    pub async fn open(
        self,
        placement: WindowPlacement,
        cx: &mut AsyncApp,
    ) -> Result<WindowHandle<Self>, String> {
        if cx.update(|cx| cx.compositor_name() == "headless") {
            return Err("The overlay needs a graphical desktop session".into());
        }
        let kind = match (self.pin, std::env::consts::OS) {
            (true, "macos") => WindowKind::Floating,
            (true, "windows") => WindowKind::PopUp,
            _ => WindowKind::Normal,
        };
        let WindowPlacement { display_id, bounds } = placement;
        let options = WindowOptions {
            kind,
            display_id,
            focus: !self.click_through,
            titlebar: None,
            app_id: Some("statwisp".into()),
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_background: WindowBackgroundAppearance::Transparent,
            window_decorations: Some(WindowDecorations::Client),
            app_owns_titlebar_drag: true,
            is_resizable: false,
            ..Default::default()
        };
        cx.open_window(options, move |window, cx| {
            window.set_window_title(TITLE);
            #[cfg(target_os = "macos")]
            if (self.all_spaces || self.click_through)
                && let Err(error) =
                    super::macos::configure(window, self.all_spaces, self.click_through)
            {
                eprintln!("macOS overlay setup failed: {error}");
            }
            #[cfg(all(target_os = "linux", feature = "x11"))]
            if cx.compositor_name() == "X11"
                && let Err(error) =
                    super::x11::configure(window, bounds, self.pin, self.click_through)
            {
                eprintln!("X11 overlay setup failed: {error}");
            }
            let proxy = self.proxy.clone();
            window.on_window_should_close(cx, move |_, _| {
                let _ = proxy.unbounded_send(Event::Command(Command::Close));
                false
            });
            cx.new(|cx: &mut Context<Self>| {
                cx.observe_window_activation(window, |panel, window, cx| {
                    if !window.is_window_active() {
                        panel.dismiss_menu(cx);
                    }
                })
                .detach();
                self
            })
        })
        .await
        .map_err(|e| e.to_string())
    }

    fn header(&self) -> impl IntoElement {
        let palette = self.palette;
        let monitor = self.page == Page::Monitor;
        let layout = self.layout;
        let (rates, _) = Metric::split_header(&self.metrics);
        let (width, _) = layout.0.dimensions_for(&self.metrics);
        let title_space = px(f32::from(width))
            - layout.px(14., 18., 24.)
            - layout.px(86., 98., 109.) * rates.len() as f32;
        let show_title = !monitor || title_space >= layout.px(52., 60., 68.);
        let show_status = self.view.status.is_some() && !show_title;
        let title = if monitor {
            self.view.status.unwrap_or("StatWisp")
        } else {
            "StatWisp"
        };
        let color = if self.view.status.is_none() {
            palette.accent
        } else {
            palette.muted
        };
        div()
            .flex()
            .items_center()
            .justify_between()
            .h(if monitor {
                layout.px(19., 21., 23.)
            } else {
                px(31.)
            })
            .pb(if monitor {
                layout.px(0., 2., 4.)
            } else {
                px(9.)
            })
            .border_b_1()
            .border_color(rgb(palette.border))
            .when(self.menu.is_none(), |header| {
                header
                    .window_control_area(WindowControlArea::Drag)
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
            })
            .when(show_title || show_status, |header| {
                header.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(if monitor {
                            layout.px(0., 5., 8.)
                        } else {
                            px(8.)
                        })
                        .when(
                            !monitor || (layout.0 != OverlaySize::Small && title_space >= px(86.)),
                            |title| {
                                title.child(line_icon(
                                    color,
                                    1.,
                                    &[
                                        (0., 9.),
                                        (4., 9.),
                                        (7., 3.),
                                        (12., 15.),
                                        (15., 9.),
                                        (20., 9.),
                                    ],
                                ))
                            },
                        )
                        .child(
                            div()
                                .whitespace_nowrap()
                                .text_size(if monitor {
                                    layout.px(11., 13., 14.)
                                } else {
                                    px(16.)
                                })
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(title),
                        )
                        .overflow_hidden(),
                )
            })
            .map(|header| {
                if show_status {
                    header
                } else if monitor {
                    header.child(
                        network_rates(
                            &self.view,
                            rates,
                            palette,
                            layout.px(85., 96., 106.),
                            layout.px(11., 12., 13.),
                        )
                        .gap(layout.px(2., 4., 6.)),
                    )
                } else {
                    header.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.))
                            .text_color(rgb(color))
                            .child(div().size(px(7.)).rounded_full().bg(rgb(color)))
                            .child(self.view.state()),
                    )
                }
            })
    }

    fn monitor(&self) -> impl IntoElement {
        let (_, columns) = Metric::split_header(&self.metrics);
        div().flex().children(columns.iter().map(|&metric| {
            let label = match metric {
                Metric::Download => "Down",
                Metric::Upload => "Up",
                _ => metric.label(),
            };
            meter(label, self.view.meter(metric), self.palette, self.layout)
        }))
    }

    pub fn monitor_size(&self) -> Size<Pixels> {
        let (width, height) = self.layout.0.dimensions_for(&self.metrics);
        size(px(f32::from(width)), px(f32::from(height)))
    }

    fn controls(&self) -> Option<gpui::Div> {
        let palette = self.palette;
        let button = |label: &'static str, command: Command| {
            let proxy = self.proxy.clone();
            let save = matches!(command, Command::Save);
            div()
                .id(label)
                .flex()
                .flex_1()
                .h(px(29.))
                .items_center()
                .justify_center()
                .rounded(px(6.))
                .cursor_pointer()
                .bg(rgb(palette.control))
                .hover(move |d| {
                    d.bg(rgb(if save {
                        palette.accent_hover
                    } else {
                        palette.hover
                    }))
                })
                .when(save, |d| {
                    d.bg(rgb(palette.accent))
                        .text_color(rgb(palette.background))
                        .font_weight(FontWeight::SEMIBOLD)
                })
                .active(move |d| {
                    d.bg(rgb(if save {
                        palette.accent_pressed
                    } else {
                        palette.pressed
                    }))
                })
                .child(label)
                .on_click(move |_, _, _| {
                    let _ = proxy.unbounded_send(Event::Command(command));
                })
        };
        let row = div().flex().flex_none().gap(px(8.));
        let controls = match self.page {
            Page::Monitor => return None,
            Page::Settings => row
                .child(button(
                    if self.editor.as_ref().is_some_and(|e| e.dirty) {
                        "Discard"
                    } else {
                        "Back"
                    },
                    Command::Back,
                ))
                .child(button("Reload file", Command::Reload))
                .child(button("Save", Command::Save)),
            Page::ConfirmQuit => row.child(button("Cancel", Command::Back)),
        };
        Some(controls.child(button("Quit", Command::Quit)))
    }
}

impl Render for Panel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = self.palette;
        let body = match self.page {
            Page::Monitor => self.monitor().into_any_element(),
            Page::Settings => self
                .editor
                .as_ref()
                .expect("settings page has an editor")
                .render(
                    &self.proxy,
                    palette,
                    self.error.clone(),
                    self.can_enable,
                    cx,
                )
                .into_any_element(),
            Page::ConfirmQuit => div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(div().text_size(px(17.)).child("Quit StatWisp?"))
                .child("No status menu is available. Closing this window will stop sampling.")
                .into_any_element(),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .justify_between()
            .map(|panel| match self.page {
                Page::Monitor => panel
                    .px(self.layout.px(6., 8., 11.))
                    .py(self.layout.px(3., 4., 6.)),
                _ => panel.px(px(16.)).py(px(12.)),
            })
            .bg(
                rgb(palette.background).opacity(if self.page == Page::Monitor {
                    self.opacity
                } else {
                    0.97
                }),
            )
            .border_1()
            .border_color(rgb(palette.border))
            .rounded(px(12.))
            .text_size(px(13.))
            .line_height(px(18.))
            .text_color(rgb(palette.text))
            .child(self.header())
            .child(body)
            .children(self.controls())
            .when(self.page == Page::Monitor, |panel| {
                panel
                    .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                    .on_mouse_up(MouseButton::Right, cx.listener(Self::open_menu))
                    .when_some(self.menu.as_ref(), |panel, menu| {
                        panel.child(menu.anchored(self.layout))
                    })
            })
    }
}

pub(super) fn network_rates(
    view: &View,
    metrics: &[Metric],
    palette: &Palette,
    width: Pixels,
    font_size: Pixels,
) -> gpui::Div {
    div().flex().children(metrics.iter().map(|&metric| {
        let (color, arrow) = if metric == Metric::Download {
            (
                palette.accent,
                &[(8., 2.), (8., 15.), (3., 10.), (8., 15.), (13., 10.)],
            )
        } else {
            (
                palette.upload,
                &[(8., 16.), (8., 3.), (3., 8.), (8., 3.), (13., 8.)],
            )
        };
        network_rate(
            width,
            font_size,
            view.meter(metric).to_string(),
            color,
            arrow,
        )
    }))
}

fn network_rate(
    width: Pixels,
    font_size: Pixels,
    rate: String,
    color: u32,
    arrow: &'static [(f32, f32)],
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .w(width)
        .whitespace_nowrap()
        .text_color(rgb(color))
        .text_size(font_size)
        .font_weight(FontWeight::SEMIBOLD)
        .child(line_icon(
            color,
            if font_size < px(11.) { 0.7 } else { 1. },
            arrow,
        ))
        .child(rate)
}

pub(super) fn meter_bars(
    reading: &Meter,
    palette: &Palette,
    width: Pixels,
    height: Pixels,
    paired: bool,
) -> gpui::Div {
    let step = if paired { 2_u8 } else { 1 };
    let segments = (1..=SEGMENTS)
        .step_by(usize::from(step))
        .rev()
        .map(|index| {
            let color = palette.segment(index, step, reading.lit);
            div()
                .w(width)
                .h(height)
                .when(height > px(1.), |bar| bar.rounded(px(0.7)))
                .bg(rgb(color))
        });
    div().flex().flex_col().gap(px(1.)).children(segments)
}

fn meter(
    label: &'static str,
    reading: &Meter,
    palette: &'static Palette,
    layout: Layout,
) -> impl IntoElement {
    let small = || {
        div()
            .text_size(layout.px(10., 10., 11.))
            .line_height(layout.px(11., 12., 13.))
            .text_color(rgb(palette.muted))
    };
    div()
        .flex()
        .flex_col()
        .flex_1()
        .items_center()
        .whitespace_nowrap()
        .child(
            small()
                .text_size(layout.px(10., 11., 12.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(label),
        )
        .child(
            meter_bars(
                reading,
                palette,
                layout.px(28., 33., 38.),
                layout.px(2., 3., 4.),
                false,
            )
            .my(layout.px(2., 2., 3.)),
        )
        .child(
            div()
                .text_size(layout.px(12., 13., 14.))
                .line_height(layout.px(14., 15., 16.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(gpui::SharedString::from(reading.value.as_str())),
        )
        .child(
            small()
                .when(reading.unit.len() > 7, |unit| unit.text_size(px(9.)))
                .child(gpui::SharedString::from(reading.unit.as_str())),
        )
}

fn line_icon(color: u32, scale: f32, points: &'static [(f32, f32)]) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let mut path = PathBuilder::stroke(px(1.7 * scale));
            for (i, &(x, y)) in points.iter().enumerate() {
                let p = bounds.origin + point(px(x * scale), px(y * scale));
                if i == 0 {
                    path.move_to(p);
                } else {
                    path.line_to(p);
                }
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, rgb(color));
            }
        },
    )
    .w(px(20. * scale))
    .h(px(18. * scale))
}

// SetWindowPos delivers WM_SIZE synchronously, so release GPUI's window borrow first.
pub(super) fn resize_monitor(handle: WindowHandle<Panel>, size: Size<Pixels>, cx: &mut AsyncApp) {
    #[cfg(target_os = "windows")]
    if let Some(native) = super::native_window(TITLE)
        && let Ok(bounds) = native.GetWindowRect()
        && let Ok(client) = native.GetClientRect()
        && let Ok(display) = native
            .MonitorFromWindow(winsafe::co::MONITOR::DEFAULTTONEAREST)
            .GetMonitorInfo()
    {
        use winsafe::{HwndPlace, POINT, SIZE, co::SWP};
        let work = display.rcWork;
        let width = (size.width.as_f32() * native.GetDpiForWindow() as f32 / 96.).round() as i32
            + bounds.right
            - bounds.left
            - client.right;
        let x = if work.right - bounds.right <= 12 {
            bounds.right - width
        } else {
            bounds.left
        };
        let x = x.min(work.right - width).max(work.left);
        if native
            .SetWindowPos(
                HwndPlace::None,
                POINT::with(x, bounds.top),
                SIZE::with(width, bounds.bottom - bounds.top),
                SWP::NOACTIVATE | SWP::NOZORDER,
            )
            .is_ok()
        {
            return;
        }
    }
    let _ = handle.update(cx, |_, window, _| window.resize(size));
}
