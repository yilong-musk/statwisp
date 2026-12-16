use gpui::{
    Anchor, Context, Entity, FocusHandle, KeyDownEvent, MouseUpEvent, Pixels, Point, WeakEntity,
    Window, anchored, deferred, div, prelude::*, px, rgb,
};

#[cfg(target_os = "windows")]
use super::super::Surface;
use super::{Command, Desktop, Event, Layout, Palette, Panel, Proxy};

#[cfg(target_os = "windows")]
const TITLE: &str = "StatWisp Menu";
const WIDTH: f32 = 156.;

impl Layout {
    fn menu_row(self) -> Pixels {
        self.px(17., 20., 23.)
    }

    fn menu_separator(self) -> Pixels {
        px(1.)
    }

    fn menu_padding(self) -> Pixels {
        px(2.)
    }
}

pub(super) struct ContextMenu {
    position: Point<Pixels>,
    anchor: Anchor,
    menu: Entity<Menu>,
}

impl ContextMenu {
    pub(super) fn anchored(&self, layout: Layout) -> impl IntoElement {
        deferred(
            anchored()
                .anchor(self.anchor)
                .position(self.position)
                .snap_to_window_with_margin(layout.menu_padding())
                .child(self.menu.clone()),
        )
    }
}

impl Panel {
    pub(super) fn open_menu(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        #[cfg(target_os = "windows")]
        if window.viewport_size().width < px(WIDTH) + self.layout.menu_padding() * 2.
            || window.viewport_size().height < self.menu_state.height(self.layout)
        {
            let position = window.bounds().origin + event.position;
            let _ = self.proxy.unbounded_send(Event::StatusMenu(position));
            return;
        }
        let owner = cx.weak_entity();
        let menu = cx.new(|cx| {
            Menu::new(
                Some(owner),
                self.proxy.clone(),
                self.palette,
                self.layout,
                self.menu_state.actions(),
                window,
                cx,
            )
        });
        self.menu = Some(ContextMenu {
            position: event.position,
            anchor: if event.position.x > window.viewport_size().width / 2. {
                Anchor::TopRight
            } else {
                Anchor::TopLeft
            },
            menu,
        });
        cx.notify();
    }

    pub(super) fn dismiss_menu(&mut self, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            cx.notify();
        }
    }
}

pub(in crate::desktop) struct Menu {
    owner: Option<WeakEntity<Panel>>,
    actions: Vec<(&'static str, Command)>,
    focus: FocusHandle,
    selected: Option<usize>,
    proxy: Proxy,
    palette: &'static Palette,
    layout: Layout,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct MenuState {
    paused: bool,
    overlay: Option<bool>,
    #[cfg(target_os = "windows")]
    taskbar: bool,
}

impl MenuState {
    pub(super) fn new(app: &Desktop, overlay: bool) -> Self {
        Self {
            paused: app.runtime.paused(),
            overlay: app.tray.as_ref().map(|_| overlay),
            #[cfg(target_os = "windows")]
            taskbar: app.runtime.settings().draft().taskbar.visible,
        }
    }

    #[cfg(target_os = "windows")]
    fn height(self, layout: Layout) -> Pixels {
        layout.menu_row() * self.actions().len() as f32
            + (layout.menu_padding() + layout.menu_separator()) * 2.
            + px(3.)
    }

    fn actions(self) -> Vec<(&'static str, Command)> {
        let pause = if self.paused {
            "Resume sampling"
        } else {
            "Pause sampling"
        };
        let mut actions = Vec::with_capacity(6);
        #[cfg(target_os = "windows")]
        {
            if let Some(visible) = self.overlay {
                actions.push((
                    "Overlay",
                    Command::SetVisibility(Surface::Overlay, !visible),
                ));
            }
            actions.push((
                "Taskbar widget",
                Command::SetVisibility(Surface::Taskbar, !self.taskbar),
            ));
        }
        actions.push((pause, Command::TogglePause));
        actions.push(("Metrics…", Command::Metrics));
        actions.push(("Settings…", Command::Settings));
        #[cfg(not(target_os = "windows"))]
        if self.overlay.is_some() {
            actions.push(("Hide overlay", Command::ToggleOverlay));
        }
        actions.push(("Quit", Command::Quit));
        actions
    }
}

#[cfg(target_os = "windows")]
fn switch(enabled: bool, palette: &Palette) -> impl IntoElement {
    div()
        .flex()
        .flex_none()
        .items_center()
        .w(px(22.))
        .h(px(12.))
        .px(px(2.))
        .rounded_full()
        .bg(rgb(if enabled {
            palette.accent
        } else {
            palette.menu_border
        }))
        .when(enabled, |track| track.justify_end())
        .child(div().size(px(8.)).rounded_full().bg(rgb(if enabled {
            palette.background
        } else {
            palette.text
        })))
}

impl Menu {
    fn new(
        owner: Option<WeakEntity<Panel>>,
        proxy: Proxy,
        palette: &'static Palette,
        layout: Layout,
        actions: Vec<(&'static str, Command)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        #[cfg(target_os = "windows")]
        Self::watch_outside_clicks(
            if owner.is_some() { super::TITLE } else { TITLE },
            window,
            cx,
        );
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self {
            owner,
            actions,
            focus,
            selected: None,
            proxy,
            palette,
            layout,
        }
    }

    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(owner) = &self.owner {
            let _ = owner.update(cx, |panel, cx| panel.dismiss_menu(cx));
        } else {
            window.remove_window();
        }
    }

    fn choose(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        self.dismiss(window, cx);
        let _ = self.proxy.unbounded_send(Event::Command(command));
    }

    fn menu_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.actions.len();
        match event.keystroke.key.as_str() {
            "escape" => self.dismiss(window, cx),
            "up" => self.selected = Some((self.selected.unwrap_or(0) + count - 1) % count),
            "down" => self.selected = Some(self.selected.map_or(0, |i| (i + 1) % count)),
            "enter" => {
                let Some(index) = self.selected else { return };
                self.choose(self.actions[index].1, window, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl Render for Menu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = self.palette;
        let layout = self.layout;
        let items = self
            .actions
            .iter()
            .copied()
            .enumerate()
            .map(|(index, (label, command))| {
                let quit = matches!(command, Command::Quit);
                div()
                    .when(quit, |d| {
                        d.mt(layout.menu_separator())
                            .pt(layout.menu_separator())
                            .border_t_1()
                            .border_color(rgb(palette.border))
                    })
                    .child(
                        div()
                            .id(label)
                            .flex()
                            .items_center()
                            .px(px(10.))
                            .h(layout.menu_row())
                            .rounded(px(5.))
                            .cursor_pointer()
                            .when(quit, |d| d.text_color(rgb(palette.danger)))
                            .when(self.selected == Some(index), |d| {
                                d.bg(rgb(palette.menu_hover))
                            })
                            .hover(move |d| d.bg(rgb(palette.menu_hover)))
                            .child(label)
                            .map(|row| {
                                #[cfg(target_os = "windows")]
                                if let Command::SetVisibility(_, next) = command {
                                    return row.justify_between().child(switch(!next, palette));
                                }
                                row
                            })
                            .on_click(cx.listener(move |menu, _, window, cx| {
                                menu.choose(command, window, cx)
                            })),
                    )
            });
        div()
            .occlude()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::menu_key))
            .on_mouse_down_out(cx.listener(|menu, _, window, cx| menu.dismiss(window, cx)))
            .w(px(WIDTH))
            .p(layout.menu_padding())
            .bg(rgb(palette.menu))
            .text_size(px(13.))
            .line_height(px(18.))
            .text_color(rgb(palette.text))
            .border_1()
            .border_color(rgb(palette.menu_border))
            .rounded(px(9.))
            .shadow_lg()
            .children(items)
    }
}

#[cfg(target_os = "windows")]
impl Menu {
    fn watch_outside_clicks(title: &str, window: &Window, cx: &Context<Self>) {
        use std::time::Duration;
        use winsafe::{self as win, HWND, co::VK};

        let Some(host) = super::super::native_window(title) else {
            return;
        };
        host.SetForegroundWindow();

        // A click on a non-activating window won't trigger a focus change.
        cx.spawn_in(window, async move |menu, cx| {
            let buttons = [
                VK::LBUTTON,
                VK::RBUTTON,
                VK::MBUTTON,
                VK::XBUTTON1,
                VK::XBUTTON2,
            ];
            let mut pressed = false;
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(12))
                    .await;
                if menu.upgrade().is_none() {
                    break;
                }
                let down = buttons.into_iter().any(win::GetAsyncKeyState);
                if down
                    && !pressed
                    && let Ok(point) = win::GetCursorPos()
                    && HWND::WindowFromPoint(point).as_ref() != Some(&host)
                {
                    let _ = menu.update_in(cx, Self::dismiss);
                    break;
                }
                pressed = down;
            }
        })
        .detach();
    }

    pub(in crate::desktop) async fn open(
        app: &super::Desktop,
        position: Point<Pixels>,
        cx: &mut gpui::AsyncApp,
    ) -> Result<gpui::WindowHandle<Self>, String> {
        use gpui::{
            Bounds, WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, size,
        };

        let settings = app.runtime.settings().overlay();
        let layout = Layout(settings.size);
        let palette = Palette::for_skin(settings.skin);
        let visible = if app.editor.is_some() {
            settings.visible
        } else {
            app.window.is_some()
        };
        let state = MenuState::new(app, visible);
        let actions = state.actions();
        let proxy = app.proxy.clone();
        let height = state.height(layout);
        let size = size(px(WIDTH), height);
        let display = cx
            .update(|cx| cx.primary_display())
            .ok_or("No primary display")?;
        let area = display.visible_bounds();
        let max = area.bottom_right() - gpui::point(size.width, size.height);
        let origin = gpui::point(
            position.x.min(max.x).max(area.left()),
            (position.y - height).min(max.y).max(area.top()),
        );
        let options = WindowOptions {
            kind: WindowKind::PopUp,
            titlebar: None,
            focus: true,
            display_id: Some(display.id()),
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(origin, size))),
            window_background: WindowBackgroundAppearance::Transparent,
            is_resizable: false,
            is_minimizable: false,
            is_movable: false,
            ..Default::default()
        };
        cx.open_window(options, move |window, cx| {
            window.set_window_title(TITLE);
            cx.new(|cx| {
                cx.observe_window_activation(window, |_, window, _| {
                    if !window.is_window_active() {
                        window.remove_window();
                    }
                })
                .detach();
                Self::new(None, proxy, palette, layout, actions, window, cx)
            })
        })
        .await
        .map_err(|e| e.to_string())
    }
}
