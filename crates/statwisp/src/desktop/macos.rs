use super::{
    Options,
    panel::{Paint, Rect},
};
use block2::RcBlock;
use objc2::{MainThreadMarker, rc::Retained, runtime::Bool};
use objc2_app_kit::{
    NSApplication, NSAttributedStringNSStringDrawing, NSBezierPath, NSColor, NSFont, NSImage,
    NSTextFieldCell, NSWindow, NSWindowCollectionBehavior as Behavior,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{error::Error, rc::Rc, sync::Arc};
use winit::window::Window;

pub(super) struct Renderer {
    native: Retained<NSWindow>,
    frame: Arc<[Paint]>,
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
            frame: Arc::default(),
        })
    }

    pub fn draw(&mut self, window: &Window, paint: Vec<Paint>) -> Result<(), Box<dyn Error>> {
        let size = window.inner_size().to_logical::<f64>(window.scale_factor());
        let size = NSSize::new(size.width, size.height);
        if self.frame.as_ref() == paint {
            return Ok(());
        }
        self.frame = paint.into();
        let paint = self.frame.clone();
        let draw = RcBlock::new(move |_: NSRect| {
            let Some(main) = MainThreadMarker::new() else {
                return Bool::NO;
            };
            let cell = NSTextFieldCell::initTextCell(main.alloc(), &NSString::new());
            for op in paint.iter() {
                match op {
                    Paint::Fill(Rect(x, y, w, h), rgb) => {
                        color(*rgb).setFill();
                        NSBezierPath::fillRect(NSRect::new(
                            NSPoint::new((*x).into(), (*y).into()),
                            NSSize::new((*w).into(), (*h).into()),
                        ));
                    }
                    Paint::Text(Rect(x, y, w, h), text, size, rgb, center) => {
                        cell.setStringValue(&NSString::from_str(text));
                        cell.setTextColor(Some(&color(*rgb)));
                        let size = f64::from(*size);
                        cell.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(
                            size, 0.3,
                        )));
                        let mut label = cell.attributedStringValue();
                        let width = f64::from(*w);
                        if label.size().width > width {
                            cell.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(
                                size * width / label.size().width,
                                0.3,
                            )));
                            label = cell.attributedStringValue();
                        }
                        let left = if *center {
                            (width - label.size().width) / 2.
                        } else {
                            0.
                        };
                        label.drawAtPoint(NSPoint::new(
                            f64::from(*x) + left.round(),
                            f64::from(*y) + ((f64::from(*h) - label.size().height) / 2.).round(),
                        ));
                    }
                }
            }
            Bool::YES
        });
        let image = NSImage::imageWithSize_flipped_drawingHandler(size, true, &draw);
        // Leave the winit content view unobstructed for mouse and keyboard input.
        self.native
            .setBackgroundColor(Some(&NSColor::colorWithPatternImage(&image)));
        Ok(())
    }
}
pub(super) fn color(rgb: u32) -> Retained<NSColor> {
    let [_, r, g, b] = rgb.to_be_bytes();
    let channel = |c| f64::from(c) / 255.;
    NSColor::colorWithSRGBRed_green_blue_alpha(channel(r), channel(g), channel(b), 1.)
}
