use gpui::{
    AsyncApp, Bounds, Context, FocusHandle, FontWeight, MouseButton, Window,
    WindowBackgroundAppearance, WindowBounds, WindowControlArea, WindowHandle, WindowKind,
    WindowOptions, div, prelude::*, px, rgb, size,
};
use statwisp::settings::Metric;

use super::{Command, Desktop, Event, Palette, Proxy};

#[derive(Clone, Copy)]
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
            Self::Reset => *metrics = Metric::ALL.to_vec(),
            _ => {}
        }
    }
}

pub(in crate::desktop) struct MetricsEditor {
    metrics: Vec<Metric>,
    palette: &'static Palette,
    proxy: Proxy,
    focus: FocusHandle,
    error: Option<String>,
}

impl MetricsEditor {
    pub(in crate::desktop) async fn open(
        app: &Desktop,
        cx: &mut AsyncApp,
    ) -> Result<WindowHandle<Self>, String> {
        let bounds = cx.update(|cx| Bounds::centered(None, size(px(344.), px(438.)), cx));
        let settings = app.runtime.settings();
        let palette = Palette::for_skin(settings.overlay().skin);
        let metrics = settings.draft().metrics.clone();
        let proxy = app.proxy.clone();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            kind: if cfg!(target_os = "windows") {
                WindowKind::PopUp
            } else if cfg!(target_os = "macos") && settings.overlay().always_on_top {
                WindowKind::Floating
            } else {
                WindowKind::Normal
            },
            titlebar: None,
            app_owns_titlebar_drag: true,
            window_background: WindowBackgroundAppearance::Transparent,
            is_resizable: false,
            is_minimizable: false,
            ..Default::default()
        };
        cx.open_window(options, move |window, cx| {
            window.set_window_title("StatWisp Metrics");
            let focus = cx.focus_handle();
            window.focus(&focus, cx);
            cx.new(|_| Self {
                metrics,
                palette,
                proxy,
                focus,
                error: None,
            })
        })
        .await
        .map_err(|e| e.to_string())
    }

    pub(in crate::desktop) fn refresh(
        &mut self,
        app: &Desktop,
        error: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.metrics
            .clone_from(&app.runtime.settings().draft().metrics);
        self.palette = Palette::for_skin(app.runtime.settings().overlay().skin);
        self.error = error;
        cx.notify();
    }

    fn button(
        &self,
        id: (&'static str, usize),
        label: &'static str,
        width: f32,
        edit: MetricEdit,
        enabled: bool,
    ) -> impl IntoElement {
        let proxy = self.proxy.clone();
        let palette = self.palette;
        div()
            .id(id)
            .flex()
            .justify_center()
            .items_center()
            .h(px(26.))
            .w(px(width))
            .rounded(px(6.))
            .bg(rgb(palette.control))
            .text_color(rgb(if matches!(edit, MetricEdit::Add(_)) {
                palette.accent
            } else {
                palette.text
            }))
            .child(label)
            .when(!enabled, |d| d.opacity(0.3))
            .when(enabled, move |d| {
                d.cursor_pointer()
                    .hover(move |d| d.bg(rgb(palette.hover)))
                    .on_click(move |_, _, _| {
                        let _ = proxy.unbounded_send(Event::Command(Command::Metric(edit)));
                    })
            })
    }

    fn row(&self, metric: Metric, index: Option<usize>) -> impl IntoElement {
        let palette = self.palette;
        let id = metric as usize;
        let name = match metric {
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            Metric::Vram => "GPU shared memory",
            Metric::Read => "Disk read",
            Metric::Write => "Disk write",
            _ => metric.label(),
        };
        div()
            .h(px(36.))
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .w(px(20.))
                    .text_color(rgb(palette.muted))
                    .child(index.map_or_else(|| "–".into(), |i| (i + 1).to_string())),
            )
            .child(
                div()
                    .flex_1()
                    .text_color(rgb(if index.is_some() {
                        palette.text
                    } else {
                        palette.muted
                    }))
                    .child(name),
            )
            .map(|row| match index {
                Some(i) => row
                    .child(self.button(("up", id), "↑", 30., MetricEdit::Move(metric, -1), i > 0))
                    .child(self.button(
                        ("down", id),
                        "↓",
                        30.,
                        MetricEdit::Move(metric, 1),
                        i + 1 < self.metrics.len(),
                    ))
                    .child(self.button(
                        ("remove", id),
                        "Remove",
                        68.,
                        MetricEdit::Remove(metric),
                        self.metrics.len() > 1,
                    )),
                None => {
                    row.child(self.button(("add", id), "+ Add", 68., MetricEdit::Add(metric), true))
                }
            })
    }
}

impl Render for MetricsEditor {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let palette = self.palette;
        div()
            .size_full()
            .flex()
            .flex_col()
            .p(px(16.))
            .rounded(px(12.))
            .bg(rgb(palette.background))
            .border_1()
            .border_color(rgb(palette.border))
            .text_size(px(13.))
            .line_height(px(18.))
            .text_color(rgb(palette.text))
            .track_focus(&self.focus)
            .on_key_down(|event, window, _| {
                if event.keystroke.key == "escape" {
                    window.remove_window();
                }
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(26.))
                    .window_control_area(WindowControlArea::Drag)
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
                    .child(
                        div()
                            .text_size(px(17.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Displayed metrics"),
                    )
                    .child(div().text_color(rgb(palette.accent)).child(format!(
                        "{} / {}",
                        self.metrics.len(),
                        Metric::ALL.len()
                    ))),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(palette.muted))
                    .mt(px(3.))
                    .mb(px(8.))
                    .child("Changes apply and save immediately."),
            )
            .child(
                div()
                    .border_y_1()
                    .border_color(rgb(palette.border))
                    .py(px(4.))
                    .children(
                        self.metrics
                            .iter()
                            .enumerate()
                            .map(|(i, &metric)| self.row(metric, Some(i))),
                    )
                    .children(
                        Metric::ALL
                            .into_iter()
                            .filter(|m| !self.metrics.contains(m))
                            .map(|metric| self.row(metric, None)),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .text_color(rgb(palette.danger))
                    .text_size(px(11.))
                    .line_height(px(13.))
                    .overflow_hidden()
                    .children(self.error.clone()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(self.button(
                        ("reset", 0),
                        "Reset defaults",
                        100.,
                        MetricEdit::Reset,
                        self.metrics != Metric::ALL,
                    ))
                    .child(
                        div()
                            .id("done")
                            .w(px(78.))
                            .h(px(28.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(6.))
                            .bg(rgb(palette.accent))
                            .text_color(rgb(palette.background))
                            .font_weight(FontWeight::SEMIBOLD)
                            .cursor_pointer()
                            .hover(move |d| d.bg(rgb(palette.accent_hover)))
                            .child("Done")
                            .on_click(|_, window, _| window.remove_window()),
                    ),
            )
    }
}
