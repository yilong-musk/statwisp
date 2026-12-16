use std::{fs, io, path::PathBuf};

use gpui::{App, Bounds, DisplayId, Pixels, Size, Window, point, px};
use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

#[derive(Deserialize, Serialize, PartialEq)]
struct Position {
    display: Option<String>,
    x: f32,
    y: f32,
}

pub(super) struct Placement {
    path: Option<PathBuf>,
    saved: Option<Position>,
}

pub(super) struct WindowPlacement {
    pub display_id: Option<DisplayId>,
    pub bounds: Bounds<Pixels>,
}

impl Placement {
    pub fn load() -> Self {
        let path = dirs::state_dir()
            .or_else(dirs::data_local_dir)
            .map(|dir| dir.join("statwisp").join("placement.json"));
        let saved = path
            .as_ref()
            .and_then(|p| fs::read(p).ok())
            .and_then(|data| serde_json::from_slice(&data).ok());
        Self { path, saved }
    }

    pub fn resolve(&self, size: Size<Pixels>, cx: &App) -> WindowPlacement {
        let centered = || WindowPlacement {
            display_id: cx.primary_display().map(|display| display.id()),
            bounds: Bounds::centered(None, size, cx),
        };
        let Some(saved) = &self.saved else {
            return centered();
        };
        if cx.compositor_name() == "Wayland" || !saved.x.is_finite() || !saved.y.is_finite() {
            return centered();
        }
        let display = cx
            .displays()
            .into_iter()
            .find(|display| {
                saved.display.is_some()
                    && display.uuid().ok().map(|id| id.to_string()) == saved.display
            })
            .or_else(|| cx.primary_display());
        let Some(display) = display else {
            return centered();
        };
        let area = display.visible_bounds();
        let offset = point(
            px(saved.x).clamp(px(0.), (area.size.width - size.width).max(px(0.))),
            px(saved.y).clamp(px(0.), (area.size.height - size.height).max(px(0.))),
        );
        WindowPlacement {
            display_id: Some(display.id()),
            bounds: Bounds::new(area.origin + offset, size),
        }
    }

    pub fn remember(&mut self, window: &Window, cx: &App) {
        if cx.compositor_name() == "Wayland" {
            return;
        }
        let Some(display) = window.display(cx) else {
            return;
        };
        let offset = window.window_bounds().get_bounds().origin - display.visible_bounds().origin;
        let position = Position {
            display: display.uuid().ok().map(|id| id.to_string()),
            x: offset.x.into(),
            y: offset.y.into(),
        };
        if self.saved.as_ref() != Some(&position) {
            self.saved = Some(position);
            if let Err(error) = self.write() {
                eprintln!("Cannot save overlay position: {error}");
            }
        }
    }

    fn write(&self) -> io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let parent = path.parent().expect("state file has a parent");
        fs::create_dir_all(parent)?;
        let mut file = NamedTempFile::new_in(parent)?;
        serde_json::to_writer(&mut file, &self.saved)?;
        file.persist(path)?;
        Ok(())
    }
}
