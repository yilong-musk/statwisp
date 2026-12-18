use super::{
    Options,
    panel::{Paint, Rect},
};
use pangocairo::{
    cairo::{Context, Format, ImageSurface},
    functions, pango,
};
use std::{error::Error, num::NonZeroU32, rc::Rc};
use winit::window::Window;

pub(super) struct Renderer {
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
    image: Option<ImageSurface>,
}

impl Renderer {
    pub fn new(window: &Rc<Window>, options: Options) -> Result<Self, Box<dyn Error>> {
        #[cfg(feature = "x11")]
        if options.opacity < 100
            && let Err(error) = super::x11::opacity(window, options.opacity)
        {
            eprintln!("Cannot set monitor opacity: {error}");
        }
        #[cfg(not(feature = "x11"))]
        let _ = options.opacity;
        if options.click_through {
            window.set_cursor_hittest(false)?;
        }
        let context = softbuffer::Context::new(window.clone())?;
        Ok(Self {
            surface: softbuffer::Surface::new(&context, window.clone())?,
            image: None,
        })
    }

    pub fn draw(&mut self, window: &Window, paint: Vec<Paint>) -> Result<(), Box<dyn Error>> {
        let size = window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return Ok(());
        };
        self.surface.resize(w, h)?;
        let (width, height) = (size.width as i32, size.height as i32);
        if self
            .image
            .as_ref()
            .is_none_or(|image| image.width() != width || image.height() != height)
        {
            self.image = Some(ImageSurface::create(Format::Rgb24, width, height)?);
        }
        let image = self.image.as_mut().expect("surface initialized");
        let ctx = Context::new(&*image)?;
        let scale = window.scale_factor();
        let px = |n: i32| (f64::from(n) * scale).round();
        let color = |rgb: u32| {
            let [_, r, g, b] = rgb.to_be_bytes();
            ctx.set_source_rgb(
                f64::from(r) / 255.,
                f64::from(g) / 255.,
                f64::from(b) / 255.,
            );
        };
        let layout = functions::create_layout(&ctx);
        let mut font = pango::FontDescription::from_string("Sans Bold");
        let mut measure = |size: f64| {
            font.set_absolute_size(size * f64::from(pango::SCALE));
            layout.set_font_description(Some(&font));
            layout.pixel_size()
        };
        for op in paint {
            match op {
                Paint::Fill(Rect(x, y, w, h), rgb) => {
                    color(rgb);
                    ctx.rectangle(px(x), px(y), px(x + w) - px(x), px(y + h) - px(y));
                    ctx.fill()?;
                }
                Paint::Text(Rect(x, y, w, h), text, size, rgb, align) => {
                    color(rgb);
                    layout.set_text(&text);
                    let (mut width, mut height) = measure(px(size));
                    if f64::from(width) > px(w) {
                        (width, height) = measure((px(size) * px(w) / f64::from(width)).max(px(8)));
                    }
                    ctx.save()?;
                    ctx.rectangle(px(x), px(y), px(w), px(h));
                    ctx.clip();
                    let left = align.offset(px(w) - f64::from(width));
                    ctx.move_to(
                        px(x) + left.round(),
                        px(y) + ((px(h) - f64::from(height)) / 2.).round(),
                    );
                    functions::show_layout(&ctx, &layout);
                    ctx.restore()?;
                }
            }
        }
        drop(ctx);
        let mut buffer = self.surface.buffer_mut()?;
        for (pixel, bytes) in buffer.iter_mut().zip(image.data()?.as_chunks::<4>().0) {
            *pixel = u32::from_ne_bytes(*bytes) & 0xffffff;
        }
        window.pre_present_notify();
        buffer.present()?;
        Ok(())
    }
}
