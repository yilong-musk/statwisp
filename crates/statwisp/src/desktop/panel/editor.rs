use std::path::Path;

use gpui::{App, ElementId, FontWeight, SharedString, div, prelude::*, px, rgb};
use statwisp::settings::{
    Draft, MAX_INTERVAL, MAX_OPACITY, MIN_INTERVAL, MIN_OPACITY, OverlaySize, Settings, Skin,
};
use sysinfo::Networks;

use super::{Command, Event, Palette, Proxy};

#[derive(Clone, Copy)]
pub(crate) enum Edit {
    Interval(i64),
    Opacity(i8),
    Skin(Skin),
    Size(OverlaySize),
    #[cfg(not(target_os = "windows"))]
    Visibility,
    #[cfg(target_os = "macos")]
    AllSpaces,
    #[cfg(target_os = "macos")]
    CompactMenuBar,
    Pin,
    ClickThrough,
    All,
    Interface(usize),
}

#[derive(Clone)]
pub(crate) struct Editor {
    pub draft: Draft,
    pub dirty: bool,
    interfaces: Vec<String>,
    path: String,
    notice: &'static str,
}

impl Editor {
    pub fn new(settings: &Settings, path: &Path, notice: &'static str) -> Self {
        let mut interfaces = settings.interfaces().to_vec();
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
        Self {
            draft: settings.draft().clone(),
            dirty: false,
            interfaces,
            path: path.display().to_string(),
            notice,
        }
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
        self.dirty = &self.draft != active.draft();
        self.notice = if self.dirty { "Unsaved changes" } else { "" };
    }

    pub(super) fn render(
        &self,
        proxy: &Proxy,
        palette: &'static Palette,
        error: Option<String>,
        can_enable: bool,
        cx: &App,
    ) -> impl IntoElement {
        let sampling = &self.draft.sampling;
        let overlay = &self.draft.overlay;
        let interval = sampling.interval_ms;
        let opacity = overlay.opacity_percent;
        let (width, height) = overlay.size.dimensions_for(&self.draft.metrics);
        let toggle = |id, on: bool, edit| {
            choice(proxy, palette, id, if on { "On" } else { "Off" }, on, edit).min_w(px(62.))
        };
        let heading = div()
            .flex()
            .justify_between()
            .items_center()
            .child(
                div()
                    .text_size(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Settings"),
            )
            .child(
                div()
                    .text_color(rgb(palette.accent))
                    .child(if error.is_some() { "" } else { self.notice }),
            );
        div()
            .id("settings")
            .flex_1()
            .min_h_0()
            .my(px(12.))
            .overflow_y_scroll()
            .child(heading)
            .when_some(error, |d, message| {
                d.child(
                    div()
                        .mt(px(6.))
                        .text_color(rgb(palette.danger))
                        .child(message),
                )
            })
            .child(row(
                format!(
                    "Displayed metrics   {} / {}",
                    self.draft.metrics.len(),
                    statwisp::settings::Metric::ALL.len()
                ),
                div()
                    .id("edit-metrics")
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(92.))
                    .h(px(28.))
                    .cursor_pointer()
                    .rounded(px(6.))
                    .bg(rgb(palette.control))
                    .hover(move |d| d.bg(rgb(palette.hover)))
                    .child("Edit…")
                    .on_click({
                        let proxy = proxy.clone();
                        move |_, _, _| {
                            let _ = proxy.unbounded_send(Event::Command(Command::Metrics));
                        }
                    }),
            ))
            .child(row(
                "Sampling interval",
                stepper(
                    proxy,
                    palette,
                    "interval",
                    format!("{interval} ms"),
                    Edit::Interval(-500),
                    Edit::Interval(500),
                ),
            ))
            .child(row(
                "Background opacity",
                stepper(
                    proxy,
                    palette,
                    "opacity",
                    format!("{opacity}%"),
                    Edit::Opacity(-5),
                    Edit::Opacity(5),
                ),
            ))
            .child(row(
                "Skin",
                div()
                    .flex()
                    .gap(px(6.))
                    .children(Skin::ALL.into_iter().map(|skin| {
                        choice(
                            proxy,
                            palette,
                            skin.key(),
                            skin.label(),
                            overlay.skin == skin,
                            Edit::Skin(skin),
                        )
                        .min_w(px(74.))
                    })),
            ))
            .child(row(
                format!("Overlay size   {width} × {height}"),
                div()
                    .flex()
                    .gap(px(6.))
                    .children(OverlaySize::ALL.into_iter().map(|size| {
                        choice(
                            proxy,
                            palette,
                            size.key(),
                            size.label(),
                            overlay.size == size,
                            Edit::Size(size),
                        )
                        .min_w(px(66.))
                    })),
            ))
            .map(|settings| {
                #[cfg(not(target_os = "windows"))]
                let settings = settings.child(row(
                    "Show overlay at startup",
                    toggle("startup", overlay.visible, Edit::Visibility),
                ));
                #[cfg(target_os = "macos")]
                let settings = settings
                    .child(row(
                        "Show overlay on all Spaces",
                        toggle("spaces", self.draft.macos.all_spaces, Edit::AllSpaces),
                    ))
                    .child(row(
                        "Compact menu bar",
                        toggle(
                            "compact",
                            self.draft.macos.compact_menu_bar,
                            Edit::CompactMenuBar,
                        ),
                    ));
                settings
            })
            .child(if cx.compositor_name() == "Wayland" {
                row(
                    "Always on top",
                    div()
                        .text_color(rgb(palette.muted))
                        .child("Controlled by Wayland"),
                )
            } else {
                row(
                    "Always on top",
                    toggle("pin", overlay.always_on_top, Edit::Pin),
                )
            })
            .when(can_enable, |d| {
                d.child(row(
                    "Click-through",
                    toggle("click-through", overlay.click_through, Edit::ClickThrough),
                ))
            })
            .child(
                div()
                    .mt(px(8.))
                    .text_size(px(12.))
                    .text_color(rgb(palette.muted))
                    .child(if cfg!(target_os = "macos") && can_enable {
                        "To restore clicks, reopen StatWisp or choose Restore Interaction."
                    } else if cfg!(target_os = "macos") {
                        "Click-through requires a menu bar item."
                    } else if cfg!(target_os = "windows") {
                        "Click-through is unavailable on Windows."
                    } else if cx.compositor_name() == "Wayland" {
                        "Click-through is unavailable on Wayland."
                    } else if can_enable {
                        "To restore clicks, relaunch StatWisp or use the tray menu."
                    } else {
                        "Click-through requires X11 input shapes and an active tray."
                    }),
            )
            .child(div().mt(px(10.)).child("Network interfaces"))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.))
                    .mt(px(6.))
                    .child(choice(
                        proxy,
                        palette,
                        "all",
                        "All",
                        sampling.interfaces.is_empty(),
                        Edit::All,
                    ))
                    .children(self.interfaces.iter().enumerate().map(|(i, name)| {
                        choice(
                            proxy,
                            palette,
                            ("interface", i),
                            name.clone(),
                            sampling.interfaces.contains(name),
                            Edit::Interface(i),
                        )
                    })),
            )
            .child(
                div()
                    .mt(px(6.))
                    .text_size(px(12.))
                    .text_color(rgb(palette.muted))
                    .child(self.path.clone()),
            )
    }
}

fn row(label: impl Into<SharedString>, control: impl IntoElement) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .mt(px(9.))
        .h(px(29.))
        .child(label.into())
        .child(control)
}

fn stepper(
    proxy: &Proxy,
    palette: &'static Palette,
    id: &'static str,
    value: String,
    less: Edit,
    more: Edit,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .child(choice(proxy, palette, (id, 0_usize), "−", false, less))
        .child(div().flex().justify_center().w(px(90.)).child(value))
        .child(choice(proxy, palette, (id, 1_usize), "+", false, more))
}

fn choice(
    proxy: &Proxy,
    palette: &'static Palette,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    edit: Edit,
) -> gpui::Stateful<gpui::Div> {
    let proxy = proxy.clone();
    let label: SharedString = label.into();
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .px(px(10.))
        .min_w(px(32.))
        .h(px(28.))
        .rounded(px(6.))
        .cursor_pointer()
        .text_color(rgb(if selected {
            palette.accent
        } else {
            palette.text
        }))
        .bg(rgb(if selected {
            palette.selection
        } else {
            palette.control
        }))
        .hover(move |d| {
            d.bg(rgb(if selected {
                palette.selection_hover
            } else {
                palette.hover
            }))
        })
        .child(label)
        .on_click(move |_, _, _| {
            let _ = proxy.unbounded_send(Event::Command(Command::Edit(edit)));
        })
}
