use std::{fs, io, path::PathBuf};

use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;
use winit::{
    dpi::{LogicalSize, PhysicalPosition},
    event_loop::ActiveEventLoop,
    window::Window,
};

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
    pub fn resolve(
        &self,
        size: LogicalSize<u32>,
        event_loop: &ActiveEventLoop,
    ) -> Option<PhysicalPosition<i32>> {
        let display = event_loop
            .available_monitors()
            .find(|m| {
                self.saved
                    .as_ref()
                    .is_some_and(|p| p.display.is_some() && p.display == m.name())
            })
            .or_else(|| event_loop.primary_monitor())?;
        let origin = display.position();
        let scale = display.scale_factor();
        let area = display.size();
        let size = size.to_physical::<u32>(scale);
        if self.saved.is_none() {
            // Keep a new pinned overlay clear of the main window.
            let margin = (20. * scale).round() as u32;
            let x = area.width.saturating_sub(size.width + margin);
            let y = area.height.saturating_sub(size.height).min(3 * margin);
            return Some(PhysicalPosition::new(
                origin.x + x as i32,
                origin.y + y as i32,
            ));
        }
        let offset = |available: u32, needed: u32, value: Option<f32>| {
            let limit = available.saturating_sub(needed) as i32;
            value.filter(|x| x.is_finite()).map_or(limit / 2, |x| {
                ((f64::from(x) * scale).round() as i32).clamp(0, limit)
            })
        };
        Some(PhysicalPosition::new(
            origin.x + offset(area.width, size.width, self.saved.as_ref().map(|p| p.x)),
            origin.y + offset(area.height, size.height, self.saved.as_ref().map(|p| p.y)),
        ))
    }

    pub fn remember(&mut self, window: &Window) {
        let (Some(display), Ok(origin)) = (window.current_monitor(), window.outer_position())
        else {
            return;
        };
        let scale = display.scale_factor() as f32;
        let position = Position {
            display: display.name(),
            x: (origin.x - display.position().x) as f32 / scale,
            y: (origin.y - display.position().y) as f32 / scale,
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
