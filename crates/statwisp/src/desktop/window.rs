use super::{
    Command, Options, Renderer,
    panel::{Frame, Rect},
};
use std::{error::Error, rc::Rc};
use winit::{
    dpi::{LogicalSize, PhysicalPosition},
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::ActiveEventLoop,
    keyboard::{Key, NamedKey},
    window::{Window, WindowLevel},
};

pub(super) struct Native {
    pub window: Rc<Window>,
    pub renderer: Renderer,
    #[cfg(target_os = "macos")]
    occluded: bool,
    hits: Vec<(Rect, Command)>,
    cursor: PhysicalPosition<f64>,
    pressed: Option<Command>,
    hover: Option<Command>,
}

impl Native {
    pub fn open(
        el: &ActiveEventLoop,
        title: &str,
        size: LogicalSize<u32>,
        position: Option<PhysicalPosition<i32>>,
        options: Options,
    ) -> Result<Self, Box<dyn Error>> {
        let mut attrs = Window::default_attributes()
            .with_title(title)
            .with_decorations(options.decorated)
            .with_resizable(false)
            .with_active(options.activate && !options.strip && !options.click_through)
            .with_window_level(if options.pin {
                WindowLevel::AlwaysOnTop
            } else {
                WindowLevel::Normal
            })
            .with_inner_size(size);
        if let Some(position) = position {
            attrs = attrs.with_position(position);
        }
        #[cfg(target_os = "windows")]
        {
            use winit::platform::windows::WindowAttributesExtWindows;
            attrs = attrs
                .with_skip_taskbar(!options.decorated)
                .with_drag_and_drop(false)
                .with_visible(false);
        }
        #[cfg(target_os = "macos")]
        {
            use winit::platform::macos::WindowAttributesExtMacOS;
            attrs = attrs.with_accepts_first_mouse(true);
        }
        let window = Rc::new(el.create_window(attrs)?);
        let renderer = Renderer::new(&window, options)?;
        #[cfg(target_os = "windows")]
        if !options.strip {
            window.set_visible(true);
        }
        window.request_redraw();
        Ok(Self {
            window,
            renderer,
            #[cfg(target_os = "macos")]
            occluded: false,
            hits: Vec::new(),
            cursor: PhysicalPosition::new(-1., -1.),
            pressed: None,
            hover: None,
        })
    }

    pub fn request_redraw(&self) {
        #[cfg(target_os = "macos")]
        if self.occluded {
            return;
        }
        self.window.request_redraw();
    }

    pub fn draw(&mut self, layout: impl FnOnce(&mut Frame)) {
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        let mut f = Frame {
            hover: self.hover,
            ..Default::default()
        };
        layout(&mut f);
        self.hits = f.hits;
        if let Err(error) = self.renderer.draw(&self.window, f.paint) {
            eprintln!("Cannot draw window: {error}");
        }
    }

    fn hit(&self) -> Option<Command> {
        let point = self.cursor.to_logical::<f64>(self.window.scale_factor());
        self.hits
            .iter()
            .rev()
            .find(|(r, _)| r.contains((point.x.floor() as i32, point.y.floor() as i32)))
            .map(|(_, cmd)| *cmd)
    }

    pub fn input(&mut self, event: WindowEvent) -> Option<Command> {
        match event {
            #[cfg(target_os = "macos")]
            WindowEvent::Occluded(occluded) => {
                self.occluded = occluded;
                if !occluded {
                    self.window.request_redraw();
                }
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                self.window.request_redraw()
            }
            WindowEvent::CloseRequested => return Some(Command::Close),
            WindowEvent::KeyboardInput { event, .. }
                if event.state.is_pressed()
                    && event.logical_key == Key::Named(NamedKey::Escape) =>
            {
                return Some(Command::Back);
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = position;
                let hover = self.hit().filter(|cmd| *cmd != Command::Drag);
                if hover != self.hover {
                    self.hover = hover;
                    self.window.request_redraw();
                }
            }
            WindowEvent::CursorLeft { .. } => {
                self.cursor = PhysicalPosition::new(-1., -1.);
                if self.hover.take().is_some() {
                    self.window.request_redraw();
                }
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state: ElementState::Pressed,
                ..
            } => {
                self.pressed = self.hit();
                if self.pressed == Some(Command::Drag) {
                    self.pressed = None;
                    let _ = self.window.drag_window();
                }
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state: ElementState::Released,
                ..
            } => {
                let hit = self.hit();
                if self.pressed.take() == hit {
                    return hit;
                }
            }
            WindowEvent::MouseInput {
                button: MouseButton::Right,
                state: ElementState::Released,
                ..
            } => {
                let mut origin = self.window.inner_position().unwrap_or_default();
                origin.x += self.cursor.x as i32;
                origin.y += self.cursor.y as i32;
                return Some(Command::Menu(origin));
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let y = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(pos) => pos.y as f32,
                };
                if y != 0. {
                    return Some(Command::Scroll(if y > 0. { -1 } else { 1 }));
                }
            }
            _ => {}
        }
        None
    }
}
