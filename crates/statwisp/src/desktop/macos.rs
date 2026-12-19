use super::{
    Options,
    panel::{Paint, Rect, TextAlign},
};
use block2::RcBlock;
use objc2::{MainThreadMarker, Message, rc::Retained, runtime::Bool};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSAttributedStringNSStringDrawing, NSBezierPath,
    NSColor, NSFont, NSImage, NSTextFieldCell, NSWindow, NSWindowCollectionBehavior as Behavior,
};
use objc2_foundation::{NSAttributedString, NSPoint, NSRect, NSSize, NSString};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use smol_str::SmolStr;
use std::{cell::RefCell, collections::HashMap, error::Error, rc::Rc};
use winit::window::Window;

const FONT_WEIGHT: f64 = 0.23;

pub(super) fn set_dock_visible(visible: bool) {
    let policy = if visible {
        NSApplicationActivationPolicy::Regular
    } else {
        NSApplicationActivationPolicy::Accessory
    };
    if let Some(main) = MainThreadMarker::new() {
        let app = NSApplication::sharedApplication(main);
        if app.activationPolicy() != policy && !app.setActivationPolicy(policy) {
            eprintln!("Cannot change Dock visibility");
        }
    }
}

pub(super) struct Renderer {
    native: Retained<NSWindow>,
    frame: Rc<[Paint]>,
    size: NSSize,
    scale: f64,
    drawing: Drawing,
}

impl Renderer {
    pub fn new(window: &Rc<Window>, options: Options) -> Result<Self, Box<dyn Error>> {
        let RawWindowHandle::AppKit(handle) = window.window_handle()?.as_raw() else {
            return Err("Expected AppKit".into());
        };
        let main = MainThreadMarker::new().ok_or("AppKit requires the main thread")?;
        let windows = NSApplication::sharedApplication(main).windows();
        let native = windows
            .iter()
            .find(|candidate| {
                candidate.contentView().is_some_and(|content| {
                    Retained::as_ptr(&content).cast() == handle.ns_view.as_ptr()
                })
            })
            .ok_or("Cannot locate AppKit window")?;
        if options.all_spaces {
            let mut behavior = native.collectionBehavior();
            behavior.remove(Behavior::MoveToActiveSpace);
            behavior.insert(Behavior::CanJoinAllSpaces);
            native.setCollectionBehavior(behavior);
        }
        native.setIgnoresMouseEvents(options.click_through);
        native.setAlphaValue(f64::from(options.opacity) / 100.);
        Ok(Self {
            native,
            frame: Rc::default(),
            scale: 0.,
            size: NSSize::default(),
            drawing: Drawing::default(),
        })
    }

    pub fn draw(&mut self, window: &Window, paint: Vec<Paint>) -> Result<(), Box<dyn Error>> {
        let scale = window.scale_factor();
        // AppKit tiles the window background from the top of the title bar.
        let size = self.native.frame().size;
        let top = size.height - window.inner_size().to_logical::<f64>(scale).height;
        if self.size == size && self.scale == scale && self.frame.as_ref() == paint {
            return Ok(());
        }
        self.size = size;
        self.scale = scale;
        self.frame = paint.into();
        let paint = self.frame.clone();
        let image = self.drawing.image(size, move |canvas| {
            for op in paint.iter() {
                match op {
                    Paint::Fill(Rect(x, y, w, h), rgb) => {
                        canvas.fill(
                            (*x).into(),
                            top + f64::from(*y),
                            (*w).into(),
                            (*h).into(),
                            *rgb,
                        );
                    }
                    Paint::Text(Rect(x, y, w, h), text, size, rgb, align) => {
                        let width = f64::from(*w);
                        let x = f64::from(*x) + align.offset(width);
                        let y = top + f64::from(*y) + f64::from(*h) / 2.;
                        canvas.text(
                            text,
                            NSPoint::new(x, y),
                            width,
                            f64::from(*size),
                            *rgb,
                            *align,
                        );
                    }
                }
            }
        });
        // Leave the winit content view unobstructed for mouse and keyboard input.
        self.native
            .setBackgroundColor(Some(&NSColor::colorWithPatternImage(&image)));
        Ok(())
    }
}

#[derive(Clone, Default)]
pub(super) struct Drawing(Rc<RefCell<Option<Canvas>>>);

impl Drawing {
    pub fn image(&self, size: NSSize, paint: impl Fn(&mut Canvas) + 'static) -> Retained<NSImage> {
        let cache = self.0.clone();
        let draw = RcBlock::new(move |_: NSRect| {
            let Some(main) = MainThreadMarker::new() else {
                return Bool::NO;
            };
            let Ok(mut cache) = cache.try_borrow_mut() else {
                return Bool::NO;
            };
            let canvas = cache.get_or_insert_with(|| Canvas::new(main));
            canvas.next = 0;
            paint(canvas);
            canvas.labels.truncate(canvas.next);
            Bool::YES
        });
        NSImage::imageWithSize_flipped_drawingHandler(size, true, &draw)
    }
}

struct Label {
    value: SmolStr,
    width: f64,
    size: f64,
    rgb: u32,
    string: Retained<NSAttributedString>,
    bounds: NSSize,
}

pub(super) struct Canvas {
    cell: Retained<NSTextFieldCell>,
    colors: HashMap<u32, Retained<NSColor>>,
    fonts: HashMap<u64, Retained<NSFont>>,
    labels: Vec<Label>,
    next: usize,
}

impl Canvas {
    fn new(main: MainThreadMarker) -> Self {
        Self {
            cell: NSTextFieldCell::initTextCell(main.alloc(), &NSString::new()),
            colors: HashMap::new(),
            fonts: HashMap::new(),
            labels: Vec::new(),
            next: 0,
        }
    }

    fn color(&mut self, rgb: u32) -> &NSColor {
        self.colors.entry(rgb).or_insert_with(|| {
            let [_, r, g, b] = rgb.to_be_bytes();
            let channel = |c| f64::from(c) / 255.;
            NSColor::colorWithSRGBRed_green_blue_alpha(channel(r), channel(g), channel(b), 1.)
        })
    }

    pub fn fill(&mut self, x: f64, y: f64, w: f64, h: f64, rgb: u32) {
        self.color(rgb).setFill();
        NSBezierPath::fillRect(NSRect::new(NSPoint::new(x, y), NSSize::new(w, h)));
    }

    pub fn text(
        &mut self,
        value: &str,
        anchor: NSPoint,
        width: f64,
        size: f64,
        rgb: u32,
        align: TextAlign,
    ) {
        // Retain one layout per visible text slot, never a history of readings.
        let index = self.next;
        self.next += 1;
        if self.labels.get(index).is_none_or(|old| {
            old.value != value || old.width != width || old.size != size || old.rgb != rgb
        }) {
            let color = self.color(rgb).retain();
            self.cell.setStringValue(&NSString::from_str(value));
            self.cell.setTextColor(Some(&color));
            let font = self.fonts.entry(size.to_bits()).or_insert_with(|| {
                NSFont::monospacedDigitSystemFontOfSize_weight(size, FONT_WEIGHT)
            });
            self.cell.setFont(Some(font));
            let mut string = self.cell.attributedStringValue();
            let mut bounds = string.size();
            if bounds.width > width {
                let fit = size * width / bounds.width;
                self.cell
                    .setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(
                        fit,
                        FONT_WEIGHT,
                    )));
                string = self.cell.attributedStringValue();
                bounds = string.size();
            }
            let label = Label {
                value: value.into(),
                width,
                size,
                rgb,
                string,
                bounds,
            };
            if let Some(slot) = self.labels.get_mut(index) {
                *slot = label;
            } else {
                self.labels.push(label);
            }
        }
        let label = &self.labels[index];
        let x = anchor.x - align.offset(label.bounds.width);
        let y = anchor.y - label.bounds.height / 2.;
        label.string.drawAtPoint(NSPoint::new(x.round(), y.round()));
    }
}
