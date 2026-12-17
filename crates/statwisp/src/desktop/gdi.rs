use super::{
    Options,
    panel::{Paint, Rect},
};
use std::{collections::HashMap, error::Error, rc::Rc};
use winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};
use winsafe::{
    COLORREF, HBRUSH, HFONT, HWND, LOGFONT, POINT, RECT, SIZE, co, guard::DeleteObjectGuard,
};

pub(super) struct Renderer {
    pub hwnd: HWND,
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
        let (w, h) = (size.width as i32, size.height as i32);
        let bitmap = target.CreateCompatibleBitmap(w, h)?;
        let _selected = dc.SelectObject(&*bitmap)?;
        dc.SetBkMode(co::BKMODE::TRANSPARENT)?;
        for op in paint {
            match op {
                Paint::Fill(r, rgb) => {
                    if let std::collections::hash_map::Entry::Vacant(entry) =
                        self.brushes.entry(rgb)
                    {
                        entry.insert(HBRUSH::CreateSolidBrush(color(rgb))?);
                    }
                    dc.FillRect(rect(r), &self.brushes[&rgb])?;
                }
                Paint::Text(r, text, size, rgb, center) if !text.is_empty() => {
                    let mut area = rect(r);
                    let height = px(size);
                    let first = dc.SelectObject(self.font(height)?)?;
                    let width = dc.GetTextExtentPoint32(&text)?.cx;
                    let limit = area.right - area.left;
                    let _fit = if width > limit {
                        drop(first);
                        Some(dc.SelectObject(self.font((height * limit / width).max(px(8)))?)?)
                    } else {
                        None
                    };
                    dc.SetTextColor(color(rgb))?;
                    let align = if center { co::DT::CENTER } else { co::DT::LEFT };
                    dc.DrawText(
                        &text,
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
        target.BitBlt(
            POINT::new(),
            SIZE::with(w, h),
            &dc,
            POINT::new(),
            co::ROP::SRCCOPY,
        )?;
        Ok(())
    }
}
