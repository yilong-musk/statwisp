#[cfg(target_os = "windows")]
mod gdi;
#[cfg(target_os = "linux")]
mod host;
mod instance;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
mod panel;
mod placement;
#[cfg(feature = "full")]
mod rune;
#[cfg(target_os = "windows")]
mod taskbar;
mod tray;
mod updates;
mod window;
#[cfg(all(target_os = "linux", feature = "x11"))]
mod x11;
#[cfg(target_os = "windows")]
use gdi::Renderer;
#[cfg(target_os = "linux")]
use linux::Renderer;
#[cfg(target_os = "macos")]
use macos::Renderer;

use panel::{Menu, Page, Palette};
use placement::Placement;
#[cfg(feature = "full")]
use rune::{Edit, Editor, MetricEdit, Section};
use statwisp::{runtime::Runtime, settings::Settings, view::View};
use std::{path::PathBuf, sync::Arc, time::Instant};
use tray::Tray;
use window::Native;
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalPosition},
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::{Key, NamedKey},
    window::WindowId,
};

type Proxy = Arc<EventLoopProxy<Event>>;

#[derive(Clone, Copy)]
struct Options {
    pin: bool,
    activate: bool,
    click_through: bool,
    strip: bool,
    opacity: u8,
    #[cfg(target_os = "macos")]
    all_spaces: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            pin: true,
            activate: true,
            click_through: false,
            strip: false,
            opacity: 100,
            #[cfg(target_os = "macos")]
            all_spaces: false,
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
use statwisp::settings::Metric;

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn columns(metrics: &[Metric]) -> impl Iterator<Item = (&[Metric], i32)> {
    metrics
        .chunk_by(|a, b| a.is_network() && b.is_network())
        .map(|column| {
            let width = match column[0] {
                Metric::Download | Metric::Upload => 46,
                Metric::Cpu | Metric::Ram | Metric::Gpu => 25,
                Metric::Vram => 33,
                Metric::Read | Metric::Write | Metric::DiskActivity => 29,
                Metric::CpuFreq | Metric::CpuPower | Metric::GpuFreq | Metric::GpuPower => 34,
            };
            (column, width)
        })
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn network_arrow(metric: Metric, radius: i32, stem: i32) -> impl Iterator<Item = panel::Rect> {
    use panel::Rect;
    let down = metric == Metric::Download;
    let shaft = Rect(-1, if down { 0 } else { radius + 1 }, 3, stem);
    std::iter::once(shaft).chain((0..=radius).map(move |i| {
        let y = if down { stem + radius - i } else { i };
        Rect(-i, y, i * 2 + 1, 1)
    }))
}

enum Event {
    #[cfg(feature = "full")]
    Rune(u32, Option<rune::Request>),
    SampleReady,
    Update(updates::Message),
    Command(Command),
    #[cfg(target_os = "linux")]
    StatusHost(bool),
    #[cfg(target_os = "windows")]
    Taskbar(Option<taskbar::Space>),
    #[cfg(target_os = "windows")]
    StatusMenu(PhysicalPosition<i32>),
}

#[derive(Clone, Copy, PartialEq)]
enum Surface {
    Overlay,
    #[cfg(target_os = "windows")]
    Taskbar,
}

#[derive(Clone, Copy, PartialEq)]
enum Command {
    Drag,
    #[cfg(feature = "full")]
    Open(Section),
    #[cfg(feature = "full")]
    Discard,
    #[cfg(feature = "full")]
    Scroll(isize),
    Menu(PhysicalPosition<i32>),
    SetVisibility(Surface, bool),
    #[cfg(target_os = "macos")]
    ToggleCompact,
    TogglePause,
    ToggleOverlay,
    Close,
    Restore,
    Back,
    CheckUpdates,
    Update(updates::Action),
    #[cfg(feature = "full")]
    Metric(MetricEdit),
    #[cfg(feature = "full")]
    Edit(Edit),
    #[cfg(feature = "full")]
    Save,
    Reload,
    Quit,
}

pub fn run(path: Option<PathBuf>) -> Result<(), String> {
    let mut builder = EventLoop::<Event>::with_user_event();
    #[cfg(target_os = "macos")]
    {
        use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
        builder
            .with_activation_policy(ActivationPolicy::Accessory)
            .with_activate_ignoring_other_apps(false)
            .with_default_menu(false);
    }
    let event_loop = builder.build().map_err(|e| e.to_string())?;
    let proxy = Arc::new(event_loop.create_proxy());
    let Some(instance) =
        instance::acquire(&proxy).map_err(|e| format!("Session setup failed: {e}"))?
    else {
        return Ok(());
    };
    let use_defaults = path.is_none();
    let path = match path {
        Some(path) => path,
        None => Settings::default_path()?,
    };
    let (settings, error) = match Settings::read(&path, use_defaults) {
        Ok(settings) => (settings, None),
        Err(error) => {
            eprintln!("{}: {error}", path.display());
            (Settings::defaults()?, Some(error))
        }
    };
    let worker = proxy.clone();
    let runtime = Runtime::start(settings, move || {
        worker.send_event(Event::SampleReady).is_ok()
    })
    .map_err(|e| e.to_string())?;
    let view = View::from_reading(runtime.reading());
    let mut app = Desktop {
        #[cfg(feature = "full")]
        editor: Editor::new(runtime.settings(), &path, ""),
        runtime,
        proxy,
        path,
        error,
        view,
        initialized: false,
        updates: updates::Controller::new(),
        placement: Placement::load(),
        supports_click_through: cfg!(target_os = "macos"),
        force_interactive: false,
        tray: None,
        overlay: None,
        page: Page::Monitor,
        #[cfg(feature = "full")]
        section: Section::Overview,
        menu: None,
        #[cfg(feature = "full")]
        rune: None,
        failure: None,
        renderer_failed: false,
        #[cfg(target_os = "windows")]
        taskbar: taskbar::Taskbar::default(),
        #[cfg(target_os = "linux")]
        observer: None,
        #[cfg(target_os = "macos")]
        app_menu: None,
    };
    event_loop.run_app(&mut app).map_err(|e| e.to_string())?;
    drop(instance);
    if let Some(restart) = app.updates.restart {
        restart.launch().map_err(|e| e.to_string())?;
    }
    app.failure.map_or(Ok(()), Err)
}

struct Desktop {
    runtime: Runtime,
    proxy: Proxy,
    path: PathBuf,
    error: Option<String>,
    view: View,
    initialized: bool,
    updates: updates::Controller,
    placement: Placement,
    supports_click_through: bool,
    force_interactive: bool,
    tray: Option<Tray>,
    overlay: Option<Native>,
    page: Page,
    #[cfg(feature = "full")]
    editor: Editor,
    #[cfg(feature = "full")]
    section: Section,
    menu: Option<(Native, Menu)>,
    #[cfg(feature = "full")]
    rune: Option<rune::Rune>,
    failure: Option<String>,
    renderer_failed: bool,
    #[cfg(target_os = "windows")]
    taskbar: taskbar::Taskbar,
    #[cfg(target_os = "linux")]
    observer: Option<zbus::Task<()>>,
    #[cfg(target_os = "macos")]
    app_menu: Option<tray_icon::menu::Menu>,
}
impl Desktop {
    fn click_through(&self, page: Page) -> bool {
        self.supports_click_through
            && self.tray.is_some()
            && page == Page::Monitor
            && !self.force_interactive
            && self.runtime.settings().overlay().click_through
    }

    fn set_visibility(&mut self, surface: Surface, enabled: bool) -> Result<(), String> {
        let active = self.runtime.settings();
        let mut draft = active.draft().clone();
        match surface {
            Surface::Overlay => draft.overlay.visible = enabled,
            #[cfg(target_os = "windows")]
            Surface::Taskbar => draft.taskbar.visible = enabled,
        }
        if &draft != active.draft() {
            let settings = draft.save(&self.path, active)?;
            #[cfg(feature = "full")]
            {
                match surface {
                    Surface::Overlay => self.editor.draft.overlay.visible = enabled,
                    #[cfg(target_os = "windows")]
                    Surface::Taskbar => self.editor.draft.taskbar.visible = enabled,
                }
                self.editor.update_dirty(&settings);
            }
            self.runtime.configure(settings);
        }
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn install_app_menu_with(&mut self, labels: &statwisp::i18n::Labels) {
        match tray::app_menu(labels) {
            Ok(menu) => self.app_menu = Some(menu),
            Err(e) => eprintln!("App menu unavailable: {e}"),
        }
    }

    fn register(&mut self) {
        match Tray::new(self.runtime.settings().draft().language.labels()) {
            Ok(tray) => self.tray = Some(tray),
            Err(e) => {
                eprintln!("Status item unavailable: {e}");
                #[cfg(target_os = "macos")]
                macos::set_dock_visible(true);
            }
        }
    }

    fn dirty(&self) -> bool {
        #[cfg(feature = "full")]
        {
            self.editor.dirty
        }
        #[cfg(not(feature = "full"))]
        {
            false
        }
    }

    fn report_error(&mut self, error: String) {
        eprintln!("{}: {error}", self.path.display());
        self.error = Some(error);
    }

    fn hide_overlay(&mut self) {
        if let Some(native) = self.overlay.take()
            && self.page == Page::Monitor
        {
            self.placement.remember(&native.window);
        }
    }

    fn show_overlay(&mut self, el: &ActiveEventLoop, page: Page) {
        self.hide_overlay();
        self.page = page;
        let settings = self.runtime.settings();
        let size = page.size(settings);
        let position = self.placement.resolve(size, el);
        let options = Options {
            pin: settings.overlay().always_on_top,
            activate: page != Page::Monitor,
            click_through: self.click_through(page),
            opacity: if page == Page::Monitor {
                settings.overlay().opacity_percent
            } else {
                100
            },
            #[cfg(target_os = "macos")]
            all_spaces: page == Page::Monitor && settings.draft().macos.all_spaces,
            ..Default::default()
        };
        match Native::open(el, "StatWisp Overlay", size, position, options) {
            Ok(native) => {
                self.renderer_failed = false;
                self.overlay = Some(native);
            }
            Err(e) => {
                self.renderer_failed = true;
                if self.tray.is_some() {
                    eprintln!("Overlay unavailable: {e}");
                } else {
                    self.failure = Some(e.to_string());
                    el.exit();
                }
            }
        }
    }

    fn lost_tray(&mut self, el: &ActiveEventLoop) {
        self.tray = None;
        #[cfg(target_os = "macos")]
        macos::set_dock_visible(true);
        self.force_interactive = true;
        self.show_overlay(el, Page::Monitor);
    }

    fn refresh(&mut self, el: &ActiveEventLoop, sample: bool) {
        let view = View::from_reading(self.runtime.reading());
        if let Some(tray) = &mut self.tray
            && let Err(e) = tray.update(
                &view,
                self.overlay.is_some(),
                &self.runtime,
                self.renderer_failed,
            )
        {
            eprintln!("Status update failed: {e}");
            self.lost_tray(el);
        }
        self.runtime.set_tray_available(self.tray.is_some());
        #[cfg(target_os = "windows")]
        self.taskbar.sync(el, &self.proxy, &self.runtime);
        let changed = !sample
            || !self
                .view
                .matches_metrics(&view, &self.runtime.settings().draft().metrics);
        if let Some(native) = &self.overlay
            && (!sample || (self.page == Page::Monitor && changed))
        {
            native.request_redraw();
        }
        self.view = view;
        #[cfg(feature = "full")]
        if changed && self.rune.is_some() && (!sample || self.section == Section::Overview) {
            self.publish();
        }
    }

    fn popup(&mut self, el: &ActiveEventLoop, mut pos: PhysicalPosition<i32>) {
        let menu = Menu::new(self);
        let size = LogicalSize::new(180, menu.height() as u32);
        for monitor in el.available_monitors() {
            let origin = monitor.position();
            let extent = monitor.size();
            let right = origin.x + extent.width as i32;
            let bottom = origin.y + extent.height as i32;
            if (origin.x..right).contains(&pos.x) && (origin.y..bottom).contains(&pos.y) {
                let pixels = size.to_physical::<i32>(monitor.scale_factor());
                pos.x = pos.x.min(right - pixels.width);
                if pos.y + pixels.height > bottom {
                    pos.y -= pixels.height
                }
                break;
            }
        }
        match Native::open(
            el,
            self.runtime.settings().draft().language.labels().menu_title,
            size,
            Some(pos),
            Options::default(),
        ) {
            Ok(native) => {
                native.window.focus_window();
                self.menu = Some((native, menu));
            }
            Err(e) => eprintln!("Cannot show menu: {e}"),
        }
    }

    #[cfg(feature = "full")]
    fn metric(&mut self, el: &ActiveEventLoop, edit: MetricEdit) {
        let active = self.runtime.settings();
        let mut draft = active.draft().clone();
        edit.apply(&mut draft.metrics);
        if &draft == active.draft() {
            return;
        }
        match draft.save(&self.path, active) {
            Ok(settings) => {
                self.error = None;
                self.editor.draft.metrics = draft.metrics;
                self.runtime.configure(settings);
                if let Some(native) = &self.overlay
                    && self.page == Page::Monitor
                {
                    let size = Page::Monitor.size(self.runtime.settings());
                    self.placement.remember(&native.window);
                    let _ = native.window.request_inner_size(size);
                    if let Some(pos) = self.placement.resolve(size, el) {
                        native.window.set_outer_position(pos);
                    }
                }
            }
            Err(e) => self.report_error(e),
        }
    }

    fn apply_settings(
        &mut self,
        el: &ActiveEventLoop,
        result: Result<Settings, String>,
        saving: bool,
    ) {
        let settings = match result {
            Ok(settings) => settings,
            Err(error) => return self.report_error(error),
        };
        self.error = None;
        self.force_interactive = false;
        let labels = settings.draft().language.labels();
        #[cfg(feature = "full")]
        {
            let notice = if saving {
                labels.saved
            } else {
                labels.reloaded
            };
            self.editor = Editor::new(&settings, &self.path, notice);
            self.editor.refresh_interfaces();
        }
        if settings.draft().language != self.runtime.settings().draft().language {
            if let Some(tray) = &self.tray {
                tray.set_language(labels);
            }
            #[cfg(target_os = "macos")]
            self.install_app_menu_with(labels);
        }
        let visibility_changed =
            self.runtime.settings().overlay().visible != settings.overlay().visible;
        self.runtime.configure(settings);
        if !saving
            && visibility_changed
            && self.tray.is_some()
            && !self.runtime.settings().overlay().visible
        {
            self.hide_overlay();
        } else if (self.overlay.is_some() && self.page == Page::Monitor)
            || (!saving && visibility_changed && self.runtime.settings().overlay().visible)
        {
            self.show_overlay(el, Page::Monitor);
        }
    }

    fn command(&mut self, el: &ActiveEventLoop, cmd: Command) {
        self.menu = None;
        if self.updates.installing() && !matches!(cmd, Command::Update(_)) {
            self.show_updates(el);
            return;
        }
        match cmd {
            Command::CheckUpdates => self.check_updates(el),
            Command::Update(action) => self.update_action(action),
            Command::Drag => return,
            Command::Menu(pos) => {
                self.popup(el, pos);
                return;
            }
            Command::Quit => {
                el.exit();
                return;
            }
            Command::TogglePause => self.runtime.toggle_pause(),
            Command::Restore => {
                self.force_interactive = true;
                self.show_overlay(el, Page::Monitor);
            }
            #[cfg(target_os = "macos")]
            Command::ToggleCompact => {
                let active = self.runtime.settings();
                let mut draft = active.draft().clone();
                draft.macos.compact_menu_bar = !draft.macos.compact_menu_bar;
                match draft.save(&self.path, active) {
                    Ok(settings) => {
                        #[cfg(feature = "full")]
                        {
                            self.editor.draft.macos.compact_menu_bar = draft.macos.compact_menu_bar;
                            self.editor.update_dirty(&settings);
                        }
                        self.runtime.configure(settings);
                    }
                    Err(error) => {
                        self.report_error(error);
                    }
                }
            }
            Command::SetVisibility(surface, enabled) => {
                if let Err(error) = self.set_visibility(surface, enabled) {
                    self.report_error(error);
                } else if surface == Surface::Overlay {
                    if enabled {
                        self.show_overlay(el, Page::Monitor);
                    } else if self.tray.is_some() {
                        self.hide_overlay();
                    }
                }
            }
            Command::ToggleOverlay if self.overlay.is_none() => {
                self.force_interactive = false;
                self.show_overlay(el, Page::Monitor);
            }
            Command::Close | Command::ToggleOverlay => {
                if self.tray.is_some() {
                    self.hide_overlay();
                } else {
                    self.show_overlay(el, Page::ConfirmQuit);
                }
            }
            Command::Back => {
                #[cfg(target_os = "windows")]
                if self.tray.is_some() && !self.runtime.settings().overlay().visible {
                    self.hide_overlay();
                    self.refresh(el, false);
                    return;
                }
                self.show_overlay(el, Page::Monitor);
            }
            #[cfg(feature = "full")]
            Command::Open(section) => self.open_main(section),
            #[cfg(feature = "full")]
            Command::Metric(edit) => self.metric(el, edit),
            #[cfg(feature = "full")]
            Command::Scroll(delta) => self.editor.scroll(delta),
            #[cfg(feature = "full")]
            Command::Edit(edit) => self.editor.edit(edit, self.runtime.settings()),
            #[cfg(feature = "full")]
            Command::Discard => {
                self.editor = Editor::new(self.runtime.settings(), &self.path, "");
                self.editor.refresh_interfaces();
                self.error = None;
            }
            #[cfg(feature = "full")]
            Command::Save => {
                let result = self.editor.draft.save(&self.path, self.runtime.settings());
                self.apply_settings(el, result, true);
            }
            Command::Reload => {
                let result = Settings::read(&self.path, false);
                self.apply_settings(el, result, false);
            }
        }
        if let Some(native) = &self.updates.window {
            native.window.set_title(
                self.runtime
                    .settings()
                    .draft()
                    .language
                    .labels()
                    .update_title,
            );
            native.request_redraw();
        }
        self.refresh(el, false);
    }
}

impl ApplicationHandler<Event> for Desktop {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.initialized {
            if !self.runtime.paused() {
                self.runtime.restart();
            }
            self.refresh(el, true);
            return;
        }
        self.initialized = true;
        tray::install_handlers(&self.proxy);
        #[cfg(target_os = "macos")]
        self.install_app_menu_with(self.runtime.settings().draft().language.labels());
        #[cfg(all(target_os = "linux", feature = "x11"))]
        {
            use winit::platform::x11::ActiveEventLoopExtX11;
            self.supports_click_through = el.is_x11() && x11::supports_input_shape();
        }
        #[cfg(target_os = "linux")]
        match futures::executor::block_on(host::watch(self.proxy.clone())) {
            Ok(observer) => {
                self.observer = Some(observer);
                self.register();
            }
            Err(e) => eprintln!("Status host monitoring unavailable: {e}"),
        }
        #[cfg(not(target_os = "linux"))]
        self.register();
        if self.tray.is_none() || self.runtime.settings().overlay().visible {
            self.show_overlay(el, Page::Monitor);
        }
        #[cfg(feature = "full")]
        self.open_main(if self.error.is_some() {
            Section::Settings
        } else {
            Section::Overview
        });
        self.refresh(el, false);
    }

    fn user_event(&mut self, el: &ActiveEventLoop, event: Event) {
        match event {
            Event::Update(message) => self.update_message(el, message),
            Event::SampleReady => {
                self.runtime.sample_ready(Instant::now());
                self.refresh(el, true);
            }
            Event::Command(cmd) => self.command(el, cmd),
            #[cfg(feature = "full")]
            Event::Rune(pid, request) => self.rune_request(el, pid, request),
            #[cfg(target_os = "linux")]
            Event::StatusHost(available) => {
                if available {
                    if self.tray.is_none() {
                        self.register();
                    }
                } else {
                    self.lost_tray(el);
                }
                self.refresh(el, false);
            }
            #[cfg(target_os = "windows")]
            Event::Taskbar(space) => {
                self.taskbar.space = space;
                self.taskbar.sync(el, &self.proxy, &self.runtime);
            }
            #[cfg(target_os = "windows")]
            Event::StatusMenu(pos) => self.command(el, Command::Menu(pos)),
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let settings = self.runtime.settings();
        let p = Palette::for_skin(settings.overlay().skin);
        if let Some((native, menu)) = &mut self.menu
            && native.window.id() == id
        {
            match event {
                WindowEvent::RedrawRequested => native.draw(|f| menu.draw(f, p)),
                // AppKit and X11 can report focus loss before the popup becomes key.
                #[cfg(any(target_os = "macos", all(target_os = "linux", feature = "x11")))]
                WindowEvent::Focused(true) => menu.was_focused = true,
                #[cfg(all(target_os = "linux", feature = "x11"))]
                WindowEvent::Focused(false)
                    if !menu.was_focused
                        && winit::platform::x11::ActiveEventLoopExtX11::is_x11(el) => {}
                #[cfg(target_os = "macos")]
                WindowEvent::Focused(false) if !menu.was_focused || native.window.has_focus() => {}
                WindowEvent::Focused(false) | WindowEvent::CloseRequested => self.menu = None,
                WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed() => {
                    match event.logical_key {
                        Key::Named(NamedKey::Escape) => self.menu = None,
                        Key::Named(NamedKey::ArrowDown | NamedKey::ArrowUp) => {
                            menu.cycle(event.logical_key == Key::Named(NamedKey::ArrowDown));
                            native.window.request_redraw();
                        }
                        Key::Named(NamedKey::Enter) => {
                            if let Some(i) = menu.selected {
                                let cmd = menu.items[i].1;
                                self.command(el, cmd);
                            }
                        }
                        _ => {}
                    }
                }
                other => {
                    if matches!(other, WindowEvent::CursorMoved { .. }) {
                        menu.selected = None;
                    }
                    if let Some(cmd) = native.input(other)
                        && !matches!(cmd, Command::Menu(_))
                    {
                        self.command(el, cmd);
                    }
                }
            }
            return;
        }
        if matches!(
            event,
            WindowEvent::MouseInput {
                state: winit::event::ElementState::Pressed,
                ..
            }
        ) {
            self.menu = None;
        }
        #[cfg(target_os = "windows")]
        if let Some(strip) = &mut self.taskbar.window
            && (strip.native.window.id() == id || strip.input.window.id() == id)
        {
            match event {
                WindowEvent::Destroyed => self.taskbar.window = None,
                WindowEvent::RedrawRequested if strip.native.window.id() == id => strip.draw(),
                WindowEvent::RedrawRequested => {}
                other => {
                    if let Some(cmd @ Command::Menu(_)) = strip.native.input(other) {
                        self.command(el, cmd);
                    }
                }
            }
            return;
        }
        let dirty = self.dirty();
        if let Some(native) = &mut self.updates.window
            && native.window.id() == id
        {
            if matches!(event, WindowEvent::RedrawRequested) {
                native.draw(|f| {
                    f.updates(
                        p,
                        settings.draft().language.labels(),
                        &self.updates.state,
                        dirty,
                    )
                });
            } else if let Some(cmd) = native.input(event) {
                match cmd {
                    Command::Back | Command::Close => self.update_action(updates::Action::Dismiss),
                    Command::Update(action) => self.update_action(action),
                    _ => {}
                }
            }
            return;
        }
        if let Some(native) = &mut self.overlay
            && native.window.id() == id
        {
            if matches!(event, WindowEvent::RedrawRequested) {
                native.draw(|f| match self.page {
                    Page::Monitor => f.monitor(settings, &self.view),
                    Page::ConfirmQuit => f.confirm(p, settings.draft().language.labels()),
                });
            } else if let Some(cmd) = native.input(event) {
                match cmd {
                    Command::Back if self.page == Page::Monitor => self.menu = None,
                    Command::Menu(_) if self.page != Page::Monitor => {}
                    _ => self.command(el, cmd),
                }
            }
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self.runtime.expire(Instant::now()) {
            self.refresh(el, true);
        }
        let next = self.update_deadline();
        let deadline = self.runtime.deadline().into_iter().chain(next).min();
        el.set_control_flow(deadline.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        #[cfg(feature = "full")]
        {
            self.rune = None;
        }
        self.updates.stop();
        self.runtime.stop();
        self.tray = None;
        self.hide_overlay();
        self.menu = None;
        #[cfg(target_os = "windows")]
        {
            self.taskbar = taskbar::Taskbar::default();
        }
    }
}
