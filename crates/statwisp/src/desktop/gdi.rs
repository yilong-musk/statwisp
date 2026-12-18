use super::{
    Options,
    panel::{Paint, Rect, TextAlign},
};
use std::{collections::HashMap, error::Error, rc::Rc};
use winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};
use winsafe::{
    COLORREF, HBITMAP, HBRUSH, HFONT, HRGN, HWND, LOGFONT, POINT, RECT, SIZE, co,
    guard::DeleteObjectGuard,
};

struct BackBuffer {
    bitmap: DeleteObjectGuard<HBITMAP>,
    size: SIZE,
    scale: f64,
    paint: Vec<Paint>,
}

impl BackBuffer {
    fn damage(
        &self,
        next: &[Paint],
        pixels: impl Fn(Rect) -> RECT,
    ) -> winsafe::SysResult<Option<DeleteObjectGuard<HRGN>>> {
        if self.paint.len() != next.len() {
            return Ok(None);
        }
        let region = HRGN::CreateRectRgn(RECT::default())?;
        for (old, new) in self.paint.iter().zip(next) {
            if old == new {
                continue;
            }
            if bounds(old) != bounds(new) {
                return Ok(None);
            }
            // Replay all layers inside each changed rectangle, including the background.
            let area = HRGN::CreateRectRgn(pixels(bounds(new)))?;
            region.CombineRgn(&region, &area, co::RGN::OR)?;
        }
        Ok(Some(region))
    }
}

fn bounds(op: &Paint) -> Rect {
    match op {
        Paint::Fill(r, _) | Paint::Text(r, ..) => *r,
    }
}

pub(super) struct Renderer {
    pub hwnd: HWND,
    previous: Option<BackBuffer>,
    strip: bool,
    fonts: HashMap<i32, DeleteObjectGuard<HFONT>>,
    brushes: HashMap<u32, DeleteObjectGuard<HBRUSH>>,
}

pub(super) const KEY: u32 = 0xff00ff;

pub(super) fn color(rgb: u32) -> COLORREF {
    let [_, r, g, b] = rgb.to_be_bytes();
    COLORREF::from_rgb(r, g, b)
}

impl Renderer {
    pub fn new(window: &Rc<Window>, options: Options) -> Result<Self, Box<dyn Error>> {
        let RawWindowHandle::Win32(handle) = window.window_handle()?.as_raw() else {
            return Err("Expected Win32".into());
        };
        let mut found = None;
        winsafe::EnumThreadWindows(winsafe::GetCurrentThreadId(), |hwnd| {
            if hwnd.ptr() as isize == handle.hwnd.get() {
                found = Some(hwnd)
            }
            true
        })?;
        let hwnd = found.ok_or("Cannot locate the native window")?;
        if !options.strip {
            hwnd.set_style_ex(hwnd.style_ex() | co::WS_EX::LAYERED);
            hwnd.SetLayeredWindowAttributes(
                color(KEY),
                (u16::from(options.opacity) * 255 / 100) as u8,
                co::LWA::ALPHA,
            )?;
        }
        Ok(Self {
            hwnd,
            previous: None,
            strip: options.strip,
            fonts: HashMap::new(),
            brushes: HashMap::new(),
        })
    }

    fn font(&mut self, height: i32) -> winsafe::SysResult<&HFONT> {
        if let std::collections::hash_map::Entry::Vacant(entry) = self.fonts.entry(height) {
            let mut font = LOGFONT::new_face(-height, "Segoe UI");
            font.lfWeight = co::FW::NORMAL;
            font.lfQuality = if self.strip {
                co::QUALITY::NONANTIALIASED
            } else {
                co::QUALITY::ANTIALIASED
            };
            entry.insert(HFONT::CreateFontIndirect(&font)?);
        }
        Ok(&self.fonts[&height])
    }

    pub fn draw(&mut self, window: &Window, paint: Vec<Paint>) -> Result<(), Box<dyn Error>> {
        let size = window.inner_size();
        let scale = window.scale_factor();
        let px = |v: i32| (f64::from(v) * scale).round() as i32;
        let rect = |Rect(x, y, w, h)| RECT {
            left: px(x),
            right: px(x + w),
            top: px(y),
            bottom: px(y + h),
        };
        let target = self.hwnd.GetDC()?;
        let dc = target.CreateCompatibleDC()?;
        let size = SIZE::with(size.width as i32, size.height as i32);
        let mut buffer = match self.previous.take() {
            Some(b) if b.size == size && b.scale == scale => b,
            _ => BackBuffer {
                bitmap: target.CreateCompatibleBitmap(size.cx, size.cy)?,
                size,
                scale,
                paint: Vec::new(),
            },
        };
        let selected = dc.SelectObject(&*buffer.bitmap)?;
        dc.SetBkMode(co::BKMODE::TRANSPARENT)?;
        let damage = buffer.damage(&paint, rect)?;
        if let Some(region) = &damage {
            dc.SelectClipRgn(region)?;
        }
        for op in &paint {
            if damage
                .as_ref()
                .is_some_and(|r| !r.RectInRegion(rect(bounds(op))))
            {
                continue;
            }
            match *op {
                Paint::Fill(r, rgb) => {
                    if let std::collections::hash_map::Entry::Vacant(entry) =
                        self.brushes.entry(rgb)
                    {
                        entry.insert(HBRUSH::CreateSolidBrush(color(rgb))?);
                    }
                    dc.FillRect(rect(r), &self.brushes[&rgb])?;
                }
                Paint::Text(r, ref text, size, rgb, align) if !text.is_empty() => {
                    let mut area = rect(r);
                    let height = px(size);
                    let first = dc.SelectObject(self.font(height)?)?;
                    let width = dc.GetTextExtentPoint32(text)?.cx;
                    let limit = area.right - area.left;
                    let _fit = if width > limit {
                        drop(first);
                        Some(dc.SelectObject(self.font((height * limit / width).max(px(8)))?)?)
                    } else {
                        None
                    };
                    dc.SetTextColor(color(rgb))?;
                    let align = match align {
                        TextAlign::Left => co::DT::LEFT,
                        TextAlign::Center => co::DT::CENTER,
                        TextAlign::Right => co::DT::RIGHT,
                    };
                    dc.DrawText(
                        text,
                        &mut area,
                        align
                            | co::DT::VCENTER
                            | co::DT::SINGLELINE
                            | co::DT::NOPREFIX
                            | co::DT::END_ELLIPSIS,
                    )?;
                }
                _ => {}
            }
        }
        target.BitBlt(POINT::new(), size, &dc, POINT::new(), co::ROP::SRCCOPY)?;
        drop(selected);
        buffer.paint = paint;
        self.previous = Some(buffer);
        Ok(())
    }
}
