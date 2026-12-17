use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::error::Error;
use x11rb::{
    protocol::{
        shape::ConnectionExt as _,
        xproto::{AtomEnum, ConnectionExt, PropMode},
    },
    wrapper::ConnectionExt as _,
};

pub(super) fn supports_input_shape() -> bool {
    let check = || -> Result<bool, Box<dyn Error>> {
        let (connection, _) = x11rb::connect(None)?;
        let version = connection.shape_query_version()?.reply()?;
        Ok((version.major_version, version.minor_version) >= (1, 1))
    };
    check().unwrap_or(false)
}

pub(super) fn opacity(window: &winit::window::Window, percent: u8) -> Result<(), Box<dyn Error>> {
    let RawWindowHandle::Xlib(handle) = window.window_handle()?.as_raw() else {
        return Ok(());
    };
    let (connection, _) = x11rb::connect(None)?;
    let atom = connection
        .intern_atom(false, b"_NET_WM_WINDOW_OPACITY")?
        .reply()?
        .atom;
    let alpha = (u64::from(percent) * u64::from(u32::MAX) / 100) as u32;
    connection
        .change_property32(
            PropMode::REPLACE,
            handle.window as u32,
            atom,
            AtomEnum::CARDINAL,
            &[alpha],
        )?
        .check()?;
    Ok(())
}
