use std::error::Error;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use x11rb::{
    connection::Connection,
    protocol::{
        shape::{ConnectionExt as _, SK, SO},
        xproto::{ClientMessageEvent, ClipOrdering, ConfigureWindowAux, ConnectionExt, EventMask},
    },
};

pub(super) fn supports_input_shape() -> bool {
    let check = || -> Result<bool, Box<dyn Error>> {
        let (connection, _) = x11rb::connect(None)?;
        let version = connection.shape_query_version()?.reply()?;
        Ok((version.major_version, version.minor_version) >= (1, 1))
    };
    check().unwrap_or(false)
}

pub(super) fn configure(
    window: &gpui::Window,
    bounds: gpui::Bounds<gpui::Pixels>,
    pin: bool,
    click_through: bool,
) -> Result<(), Box<dyn Error>> {
    let RawWindowHandle::Xcb(handle) = HasWindowHandle::window_handle(window)?.as_raw() else {
        return Ok(());
    };
    let (connection, screen) = x11rb::connect(None)?;
    let id = handle.window.get();
    let origin = bounds.to_device_pixels(window.scale_factor()).origin;
    let geometry = connection.get_geometry(id)?.reply()?;
    // GPUI 0.3 adds two device pixels to X at creation. Leave other WM placements alone.
    if i32::from(geometry.x) == origin.x.0 + 2 && i32::from(geometry.y) == origin.y.0 {
        connection
            .configure_window(id, &ConfigureWindowAux::new().x(origin.x.0))?
            .check()?;
    }
    if click_through {
        connection
            .shape_rectangles(SO::SET, SK::INPUT, ClipOrdering::UNSORTED, id, 0, 0, &[])?
            .check()?;
    }
    if !pin {
        return Ok(());
    }
    let root = connection.setup().roots[screen].root;
    let state = connection
        .intern_atom(false, b"_NET_WM_STATE")?
        .reply()?
        .atom;
    let above = connection
        .intern_atom(false, b"_NET_WM_STATE_ABOVE")?
        .reply()?
        .atom;
    // The window is already mapped. Ask the window manager to add the state.
    let event = ClientMessageEvent::new(32, handle.window.get(), state, [1, above, 0, 1, 0]);
    connection
        .send_event(
            false,
            root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            event,
        )?
        .check()?;
    Ok(())
}
