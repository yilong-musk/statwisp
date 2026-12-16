use std::error::Error;

use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{NSApplication, NSWindowCollectionBehavior as Behavior};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

pub(super) fn configure(
    window: &gpui::Window,
    all_spaces: bool,
    click_through: bool,
) -> Result<(), Box<dyn Error>> {
    let RawWindowHandle::AppKit(handle) = HasWindowHandle::window_handle(window)?.as_raw() else {
        return Err("Expected an AppKit window".into());
    };
    let main = MainThreadMarker::new().ok_or("AppKit requires the main thread")?;
    let windows = NSApplication::sharedApplication(main).windows();
    // GPUI installs its rendering view directly under the window's content view.
    let native = windows
        .iter()
        .find(|candidate| {
            candidate.contentView().is_some_and(|content| {
                content
                    .subviews()
                    .iter()
                    .any(|view| Retained::as_ptr(&view).cast() == handle.ns_view.as_ptr())
            })
        })
        .ok_or("Could not locate the overlay in AppKit")?;
    if all_spaces {
        let mut behavior = native.collectionBehavior();
        behavior.remove(Behavior::MoveToActiveSpace);
        behavior.insert(Behavior::CanJoinAllSpaces);
        native.setCollectionBehavior(behavior);
        if !native
            .collectionBehavior()
            .contains(Behavior::CanJoinAllSpaces)
        {
            return Err("AppKit declined the all-Spaces request".into());
        }
    }
    if click_through {
        native.setIgnoresMouseEvents(true);
        if !native.ignoresMouseEvents() {
            return Err("AppKit declined click-through".into());
        }
    }
    Ok(())
}
