#[cfg(target_os = "linux")]
mod host;
mod instance;
#[cfg(target_os = "macos")]
mod macos;
mod panel;
mod placement;
#[cfg(target_os = "windows")]
mod taskbar;
mod tray;
#[cfg(all(target_os = "linux", feature = "x11"))]
mod x11;

use std::{
    cell::Cell,
    fs, io,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Instant,
};

use futures::{FutureExt, StreamExt, channel::mpsc, future};
use gpui::{AsyncApp, QuitMode, WindowHandle};
use statwisp::{runtime::Runtime, settings::Settings, view::View};

use panel::{Edit, Editor, MetricEdit, MetricsEditor, Page, Panel};
use placement::Placement;
use tray::Tray;

#[cfg(any(target_os = "macos", target_os = "windows"))]
use statwisp::settings::Metric;

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn columns(metrics: &[Metric]) -> impl Iterator<Item = (&[Metric], i32)> {
    metrics
        .chunk_by(|a, b| a.is_network() && b.is_network())
        .map(|column| {
            let width = match column[0] {
                Metric::Download | Metric::Upload => 42,
                Metric::Cpu | Metric::Ram | Metric::Gpu => 25,
                Metric::Vram => 33,
                Metric::Read | Metric::Write => 29,
            };
            (column, width)
        })
}

type Proxy = Arc<mpsc::UnboundedSender<Event>>;

#[cfg(target_os = "windows")]
fn native_window(title: &str) -> Option<winsafe::HWND> {
    let mut result = None;
    winsafe::EnumThreadWindows(winsafe::GetCurrentThreadId(), |window| {
        if window.GetWindowText().as_deref() == Ok(title) {
            result = Some(window);
        }
        true
    })
    .ok()?;
    result
}

enum Event {
    SampleReady,
    Expire,
    Wake,
    Command(Command),
    #[cfg(target_os = "linux")]
    StatusHost(bool),
    #[cfg(target_os = "windows")]
    Taskbar(Option<taskbar::Space>),
    #[cfg(target_os = "windows")]
    StatusMenu(gpui::Point<gpui::Pixels>),
}

#[cfg(target_os = "windows")]
#[derive(Clone, Copy)]
enum Surface {
    Overlay,
    Taskbar,
}

#[derive(Clone, Copy)]
enum Command {
    #[cfg(target_os = "windows")]
    SetVisibility(Surface, bool),
    #[cfg(target_os = "macos")]
    MenuBarClick,
    TogglePause,
    ToggleOverlay,
    Close,
    Restore,
    Back,
    Settings,
    Metrics,
    Metric(MetricEdit),
    Edit(Edit),
    Save,
    Reload,
    Quit,
}

fn read_settings(path: &Path, default_if_missing: bool) -> Result<Settings, String> {
    match fs::read_to_string(path) {
        Ok(source) => Settings::parse(&source),
        Err(error) if error.kind() == io::ErrorKind::NotFound && default_if_missing => {
            Settings::defaults()
        }
        Err(error) => Err(error.to_string()),
    }
}

pub fn run(path: Option<PathBuf>) -> Result<(), String> {
    let (sender, events) = mpsc::unbounded();
    let proxy = Arc::new(sender);
    let Some(_instance) =
        instance::acquire(&proxy).map_err(|e| format!("Session setup failed: {e}"))?
    else {
        return Ok(());
    };
    let use_defaults = path.is_none();
    let path = match path {
        Some(path) => path,
        None => dirs::config_dir()
            .ok_or("Cannot locate the user configuration directory")?
            .join(if cfg!(target_os = "linux") {
                "statwisp"
            } else {
                "StatWisp"
            })
            .join("statwisp.toml"),
    };
    let (settings, error) = match read_settings(&path, use_defaults) {
        Ok(settings) => (settings, None),
        Err(error) => {
            eprintln!("{}: {error}", path.display());
            (Settings::defaults()?, Some(error))
        }
    };
    let worker = proxy.clone();
    let runtime = Runtime::start(settings, move || {
        worker.unbounded_send(Event::SampleReady).is_ok()
    })
    .map_err(|e| e.to_string())?;
    let failure = Rc::new(Cell::new(None));
    let result = failure.clone();
    let app = gpui_platform::application().with_quit_mode(QuitMode::Explicit);
    let reopen = proxy.clone();
    app.on_reopen(move |_| {
        let _ = reopen.unbounded_send(Event::Command(Command::Restore));
    });
    app.run(move |cx| {
        tray::install_handlers(&proxy);
        #[cfg(target_os = "macos")]
        tray::install_app_menu(cx, &proxy);
        let wake = proxy.clone();
        cx.on_system_wake(move |_| {
            let _ = wake.unbounded_send(Event::Wake);
        })
        .detach();
        let shutdown = proxy.clone();
        cx.on_app_quit(move |_| {
            shutdown.close_channel();
            async {}
        })
        .detach();
        #[cfg(all(target_os = "linux", feature = "x11"))]
        let supports_click_through = cx.compositor_name() == "X11" && x11::supports_input_shape();
        #[cfg(not(all(target_os = "linux", feature = "x11")))]
        let supports_click_through = cfg!(target_os = "macos");
        let desktop = Desktop {
            supports_click_through,
            force_interactive: false,
            runtime,
            path,
            placement: Placement::load(),
            error,
            editor: None,
            metrics_window: None,
            proxy,
            tray: None,
            #[cfg(target_os = "windows")]
            taskbar: taskbar::Taskbar::default(),
            #[cfg(target_os = "windows")]
            status_menu: None,
            window: None,
            renderer_failed: false,
        };
        cx.spawn(async move |cx| {
            result.set(desktop.run(events, cx).await.err());
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
    failure.take().map_or(Ok(()), Err)
}

struct Desktop {
    supports_click_through: bool,
    force_interactive: bool,
    runtime: Runtime,
    path: PathBuf,
    placement: Placement,
    error: Option<String>,
    editor: Option<Rc<Editor>>,
    metrics_window: Option<WindowHandle<MetricsEditor>>,
    proxy: Proxy,
    tray: Option<Tray>,
    #[cfg(target_os = "windows")]
    taskbar: taskbar::Taskbar,
    #[cfg(target_os = "windows")]
    status_menu: Option<WindowHandle<panel::Menu>>,
    window: Option<WindowHandle<Panel>>,
    renderer_failed: bool,
}

impl Desktop {
    fn click_through(&self, page: Page) -> bool {
        self.supports_click_through
            && self.tray.is_some()
            && page == Page::Monitor
            && !self.force_interactive
            && self.runtime.settings().overlay().click_through
    }

    #[cfg(target_os = "windows")]
    fn set_visibility(&mut self, surface: Surface, enabled: bool) -> Result<(), String> {
        let active = self.runtime.settings();
        let mut draft = active.draft().clone();
        match surface {
            Surface::Overlay => draft.overlay.visible = enabled,
            Surface::Taskbar => draft.taskbar.visible = enabled,
        }
        if &draft != active.draft() {
            let settings = draft.save(&self.path, active)?;
            if let Some(editor) = &mut self.editor {
                let pending = &mut Rc::make_mut(editor).draft;
                pending.overlay.visible = draft.overlay.visible;
                pending.taskbar.visible = draft.taskbar.visible;
            }
            self.runtime.configure(settings);
        }
        Ok(())
    }

    fn toggle_overlay(&mut self, cx: &mut AsyncApp) -> Option<Page> {
        if self.window.is_some() {
            if self.tray.is_none() {
                return Some(Page::ConfirmQuit);
            }
            self.hide(cx);
            return None;
        }
        self.force_interactive = false;
        #[cfg(target_os = "macos")]
        if !self.click_through(Page::Monitor) {
            cx.update(|cx| cx.activate(true));
        }
        Some(Page::Monitor)
    }

    fn register(&mut self) {
        match Tray::new() {
            Ok(tray) => self.tray = Some(tray),
            Err(e) => eprintln!("Status item unavailable: {e}"),
        }
    }

    async fn run(
        mut self,
        mut events: mpsc::UnboundedReceiver<Event>,
        cx: &mut AsyncApp,
    ) -> Result<(), String> {
        #[cfg(target_os = "linux")]
        let _observer = match host::watch(self.proxy.clone()).await {
            Ok(observer) => {
                self.register();
                Some(observer)
            }
            Err(e) => {
                eprintln!("Status host monitoring unavailable: {e}");
                None
            }
        };
        #[cfg(not(target_os = "linux"))]
        self.register();

        let page = if self.error.is_some() {
            Some(Page::Settings)
        } else {
            (self.tray.is_none() || self.runtime.settings().overlay().visible)
                .then_some(Page::Monitor)
        };
        self.refresh(page, false, cx).await?;
        loop {
            let event = match self.runtime.deadline() {
                Some(deadline) => {
                    let timer = cx
                        .background_executor()
                        .timer(deadline.saturating_duration_since(Instant::now()));
                    future::select(events.next(), timer.map(|_| Some(Event::Expire)))
                        .await
                        .factor_first()
                        .0
                }
                None => events.next().await,
            };
            let Some(event) = event else { break };
            #[cfg(target_os = "windows")]
            if matches!(event, Event::StatusMenu(_) | Event::Command(_))
                && let Some(handle) = self.status_menu.take()
            {
                let _ = handle.update(cx, |_, window, _| window.remove_window());
            }
            #[cfg(target_os = "macos")]
            if matches!(
                event,
                Event::Command(Command::Settings | Command::Metrics | Command::Restore)
            ) {
                cx.update(|cx| cx.activate(true));
            }
            let sample_only = matches!(event, Event::SampleReady | Event::Expire);
            let mut show = None;
            match event {
                Event::SampleReady => self.runtime.sample_ready(Instant::now()),
                Event::Expire => {
                    self.runtime.expire(Instant::now());
                }
                Event::Wake => {
                    if !self.runtime.paused() {
                        self.runtime.restart();
                    }
                }
                #[cfg(target_os = "linux")]
                Event::StatusHost(available) => {
                    if available {
                        if self.tray.is_none() {
                            self.register();
                        }
                    } else {
                        self.tray = None;
                        self.force_interactive = true;
                        if self.window.is_none() || self.editor.is_none() {
                            show = Some(Page::Monitor);
                        }
                    }
                }
                #[cfg(target_os = "windows")]
                Event::StatusMenu(position) => {
                    match panel::Menu::open(&self, position, cx).await {
                        Ok(handle) => self.status_menu = Some(handle),
                        Err(error) => eprintln!("Cannot open status menu: {error}"),
                    }
                    continue;
                }
                #[cfg(target_os = "windows")]
                Event::Taskbar(space) => {
                    if self.taskbar.set_space(space) {
                        self.sync_taskbar(cx).await;
                    }
                    continue;
                }
                Event::Command(command) => match command {
                    Command::Quit => break,
                    Command::TogglePause => self.runtime.toggle_pause(),
                    #[cfg(target_os = "windows")]
                    Command::SetVisibility(surface, enabled) => {
                        if let Err(error) = self.set_visibility(surface, enabled) {
                            self.error = Some(error);
                            show = Some(Page::Settings);
                        } else if matches!(surface, Surface::Overlay) && self.editor.is_none() {
                            if enabled {
                                show = Some(Page::Monitor);
                            } else if self.tray.is_some() {
                                self.hide(cx);
                            }
                        }
                    }
                    #[cfg(target_os = "windows")]
                    Command::Back
                        if self.tray.is_some() && !self.runtime.settings().overlay().visible =>
                    {
                        self.hide(cx)
                    }
                    Command::Back => show = Some(Page::Monitor),
                    Command::Restore => {
                        self.force_interactive = true;
                        show = Some(if self.editor.is_some() {
                            Page::Settings
                        } else {
                            Page::Monitor
                        });
                    }
                    Command::Settings => show = Some(Page::Settings),
                    Command::Metrics => {
                        if let Some(handle) = self.metrics_window
                            && handle
                                .update(cx, |_, window, _| window.activate_window())
                                .is_ok()
                        {
                            continue;
                        }
                        match MetricsEditor::open(&self, cx).await {
                            Ok(handle) => self.metrics_window = Some(handle),
                            Err(error) => {
                                self.error = Some(error);
                                show = Some(Page::Settings);
                            }
                        }
                    }
                    Command::Metric(edit) => {
                        let active = self.runtime.settings();
                        let mut draft = active.draft().clone();
                        edit.apply(&mut draft.metrics);
                        let error = if &draft == active.draft() {
                            None
                        } else {
                            match draft.save(&self.path, active) {
                                Ok(settings) => {
                                    if let Some(editor) = &mut self.editor {
                                        Rc::make_mut(editor).draft.metrics = draft.metrics;
                                    }
                                    self.runtime.configure(settings);
                                    None
                                }
                                Err(error) => Some(error),
                            }
                        };
                        self.sync_metrics_editor(error, cx);
                    }
                    #[cfg(target_os = "macos")]
                    Command::MenuBarClick => {
                        if self.runtime.settings().draft().macos.compact_menu_bar {
                            continue;
                        }
                        show = self.toggle_overlay(cx);
                    }
                    Command::ToggleOverlay => show = self.toggle_overlay(cx),
                    Command::Close => {
                        if self.tray.is_some() {
                            self.hide(cx);
                        } else {
                            show = Some(Page::ConfirmQuit);
                        }
                    }
                    Command::Edit(edit) => {
                        if let Some(editor) = &mut self.editor {
                            Rc::make_mut(editor).edit(edit, self.runtime.settings());
                        }
                    }
                    Command::Save | Command::Reload => {
                        let Some(editor) = &self.editor else { continue };
                        let saving = matches!(command, Command::Save);
                        let result = if saving {
                            editor.draft.save(&self.path, self.runtime.settings())
                        } else {
                            read_settings(&self.path, false)
                        };
                        match result {
                            Ok(settings) => {
                                self.error = None;
                                self.force_interactive = false;
                                if settings.overlay().always_on_top
                                    != self.runtime.settings().overlay().always_on_top
                                {
                                    self.hide(cx);
                                    show = Some(Page::Settings);
                                }
                                self.editor = Some(Rc::new(Editor::new(
                                    &settings,
                                    &self.path,
                                    if saving { "Saved" } else { "Reloaded" },
                                )));
                                self.runtime.configure(settings);
                                self.sync_metrics_editor(None, cx);
                            }
                            Err(error) => self.error = Some(error),
                        }
                    }
                },
            }
            self.refresh(show, sample_only, cx).await?;
        }
        events.close();
        self.runtime.stop();
        #[cfg(target_os = "windows")]
        self.taskbar.hide(cx);
        self.tray = None;
        self.hide(cx);
        Ok(())
    }

    fn sync_metrics_editor(&mut self, error: Option<String>, cx: &mut AsyncApp) {
        if let Some(handle) = self.metrics_window
            && handle
                .update(cx, |editor, _, cx| editor.refresh(self, error, cx))
                .is_err()
        {
            self.metrics_window = None;
        }
    }

    #[cfg(target_os = "windows")]
    async fn sync_taskbar(&mut self, cx: &mut AsyncApp) {
        self.taskbar
            .sync(
                self.runtime.settings(),
                &self.proxy,
                self.runtime.reading(),
                cx,
            )
            .await;
    }

    fn hide(&mut self, cx: &mut AsyncApp) {
        self.editor = None;
        if let Some(window) = self.window.take() {
            let _ = window.update(cx, |panel, window, cx| {
                if panel.page == Page::Monitor {
                    self.placement.remember(window, cx);
                }
                window.remove_window();
            });
        }
    }

    async fn refresh(
        &mut self,
        page: Option<Page>,
        mut sample_only: bool,
        cx: &mut AsyncApp,
    ) -> Result<(), String> {
        let view = View::from_reading(self.runtime.reading());
        if let Some(page) = page {
            if let Some(handle) = self.window {
                let reopen = handle
                    .update(cx, |panel, window, cx| {
                        #[cfg(target_os = "macos")]
                        if panel.all_spaces
                            != (page == Page::Monitor
                                && self.runtime.settings().draft().macos.all_spaces)
                        {
                            return true;
                        }
                        if panel.click_through != self.click_through(page) {
                            return true;
                        }
                        if page == panel.page || cx.compositor_name() == "Wayland" {
                            return false;
                        }
                        if panel.page == Page::Monitor {
                            self.placement.remember(window, cx);
                        }
                        let target = self
                            .placement
                            .resolve(page.size(self.runtime.settings()), cx);
                        target.display_id != window.display(cx).map(|display| display.id())
                            || target.bounds.origin != window.window_bounds().get_bounds().origin
                    })
                    .map_err(|e| e.to_string())?;
                if reopen {
                    self.hide(cx);
                }
            }
            if page == Page::Settings {
                self.editor.get_or_insert_with(|| {
                    Rc::new(Editor::new(self.runtime.settings(), &self.path, ""))
                });
            } else {
                self.editor = None;
            }
            if self.window.is_none() {
                self.show(page, &view, cx).await?;
            }
        }
        if let Some(tray) = &mut self.tray
            && let Err(error) = tray.update(
                &view,
                self.window.is_some(),
                &self.runtime,
                self.renderer_failed,
            )
        {
            eprintln!("Status update failed: {error}");
            sample_only = false;
            if self.click_through(Page::Monitor) && self.editor.is_none() {
                self.hide(cx);
            }
            self.tray = None;
            self.force_interactive = true;
            if self.window.is_none() {
                self.show(Page::Monitor, &view, cx).await?;
            }
        }
        self.runtime.set_tray_available(self.tray.is_some());
        #[cfg(target_os = "windows")]
        self.sync_taskbar(cx).await;
        if let Some(window) = self.window {
            let resize = window
                .update(cx, |panel, window, cx| {
                    if sample_only {
                        if panel.update_readings(self, view) {
                            cx.notify();
                        }
                        return None;
                    }
                    if let Some(page) = page {
                        if page != panel.page {
                            window.resize(page.size(self.runtime.settings()));
                        }
                        if !self.click_through(page) {
                            window.activate_window();
                        }
                    }
                    let next = Page::Monitor.size(self.runtime.settings());
                    let resize = page.is_none()
                        && panel.page == Page::Monitor
                        && panel.monitor_size() != next;
                    panel.refresh(self, page, view);
                    cx.notify();
                    resize.then_some(next)
                })
                .map_err(|e| e.to_string())?;
            if let Some(size) = resize {
                panel::resize_monitor(window, size, cx);
            }
        }
        Ok(())
    }

    async fn show(&mut self, page: Page, view: &View, cx: &mut AsyncApp) -> Result<(), String> {
        let panel = Panel::new(self, page, view.clone());
        let placement = cx.update(|cx| {
            self.placement
                .resolve(page.size(self.runtime.settings()), cx)
        });
        match panel.open(placement, cx).await {
            Ok(handle) => {
                self.window = Some(handle);
                self.renderer_failed = false;
            }
            Err(error) if self.tray.is_some() => {
                eprintln!("Overlay unavailable: {error}");
                self.renderer_failed = true;
            }
            Err(error) => return Err(error),
        }
        Ok(())
    }
}
