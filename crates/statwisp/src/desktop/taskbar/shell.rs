use std::{error::Error, sync::mpsc, thread, time::Duration};

use uiautomation::{
    UIAutomation,
    types::{ControlType, TreeScope, UIProperty},
};
use winsafe::{self as win, AtomStr, HWND, HwndPlace, POINT, SIZE, co};

use super::{Event, Proxy};

const HEIGHT: i32 = 40;
const GAP: i32 = 6;

#[derive(PartialEq, Eq)]
pub(crate) struct Space {
    bar: HWND,
    left: i32,
    right: i32,
    y: i32,
    height: i32,
    dpi: u32,
    light: bool,
}

#[derive(PartialEq, Eq)]
pub(super) struct Slot {
    bar_id: isize,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub dpi: u32,
    pub light: bool,
}

pub(super) fn watch(proxy: Proxy, paused: bool) -> std::io::Result<mpsc::Sender<bool>> {
    let (control, receiver) = mpsc::channel();
    thread::Builder::new()
        .name("statwisp-taskbar".into())
        .spawn(move || {
            if let Err(error) = observe(proxy, receiver, paused) {
                eprintln!("Taskbar monitoring unavailable: {error}");
            }
        })?;
    Ok(control)
}

fn observe(
    proxy: Proxy,
    control: mpsc::Receiver<bool>,
    mut paused: bool,
) -> Result<(), Box<dyn Error>> {
    let _com = win::CoInitializeEx(co::COINIT::MULTITHREADED)?;
    let automation = UIAutomation::new_direct()?;
    let buttons = automation.create_property_condition(
        UIProperty::ControlType,
        (ControlType::Button as i32).into(),
        None,
    )?;
    let cache = automation.create_cache_request()?;
    cache.add_property(UIProperty::BoundingRectangle)?;
    loop {
        let slot = locate(&automation, &buttons, &cache);
        match control.try_recv() {
            Ok(value) => paused = value,
            Err(mpsc::TryRecvError::Disconnected) => return Ok(()),
            Err(mpsc::TryRecvError::Empty) => {}
        }
        if proxy.unbounded_send(Event::Taskbar(slot)).is_err() {
            return Ok(());
        }
        let interval = Duration::from_secs(if paused { 3 } else { 1 });
        match control.recv_timeout(interval) {
            Ok(value) => paused = value,
            Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
}

fn locate(
    automation: &UIAutomation,
    buttons: &uiautomation::core::UICondition,
    cache: &uiautomation::core::UICacheRequest,
) -> Option<Space> {
    let bar = HWND::FindWindow(Some(AtomStr::from_str("Shell_TrayWnd")), None).ok()??;
    let bounds = bar.GetWindowRect().ok()?;
    let screen = bar
        .MonitorFromWindow(co::MONITOR::DEFAULTTONULL)
        .GetMonitorInfo()
        .ok()?;
    let monitor = screen.rcMonitor;
    if !bar.IsWindowVisible()
        || bounds.left != monitor.left
        || bounds.right != monitor.right
        || bounds.top < monitor.top
        || bounds.bottom > monitor.bottom
        || !(bounds.top == screen.rcWork.bottom || bounds.bottom == screen.rcWork.top)
    {
        return None;
    }
    if let Some(active) = HWND::GetForegroundWindow()
        && let Ok(rect) = active.GetWindowRect()
        && rect.left <= monitor.left
        && rect.right >= monitor.right
        && rect.top <= monitor.top
        && rect.bottom >= monitor.bottom
        && !matches!(active.GetClassName().ok()?.as_str(), "Progman" | "WorkerW")
    {
        return None;
    }
    let tray = bar
        .FindWindowEx(None, AtomStr::from_str("TrayNotifyWnd"), None)
        .ok()??;
    let notification = tray.GetWindowRect().ok()?;
    if !tray.IsWindowVisible() || notification.left >= notification.right {
        return None;
    }
    let right = notification.left;
    let dpi = bar.GetDpiForWindow();
    let scale = |n| (n * dpi as i32 + 48) / 96;
    let height = scale(HEIGHT).min(bounds.bottom - bounds.top);
    if dpi == 0 || height < scale(36) || right > bounds.right {
        return None;
    }

    // On Windows 11 the legacy task list window can end before the last visible button.
    let root = automation
        .element_from_handle((bar.ptr() as isize).into())
        .ok()?;
    let mut left = None;
    for button in root
        .find_all_build_cache(TreeScope::Descendants, buttons, cache)
        .ok()?
    {
        let rect = button.get_cached_bounding_rectangle().ok()?;
        // The overflow chevron expands past the tray edge while its center stays inside.
        if rect.get_left().midpoint(rect.get_right()) >= right
            || rect.get_right() <= bounds.left
            || rect.get_bottom() <= bounds.top
            || rect.get_top() >= bounds.bottom
        {
            continue;
        }
        left = left.max(Some(rect.get_right()));
    }
    Some(Space {
        bar,
        left: left? + scale(GAP),
        right: right - scale(GAP),
        y: (bounds.top + bounds.bottom - height) / 2,
        height,
        dpi,
        light: matches!(
            win::HKEY::CURRENT_USER.RegGetValue(
                Some(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
                Some("SystemUsesLightTheme"),
                co::RRF::RT_REG_DWORD,
            ),
            Ok(win::RegistryValue::Dword(1))
        ),
    })
}

impl Space {
    pub(super) fn fit(&self, logical_width: i32) -> Option<Slot> {
        let width = (logical_width * self.dpi as i32 + 48) / 96;
        let x = self.right - width;
        (x >= self.left).then_some(Slot {
            bar_id: self.bar.ptr() as isize,
            x,
            y: self.y,
            width,
            height: self.height,
            dpi: self.dpi,
            light: self.light,
        })
    }

    pub(super) fn position(&self, slot: &Slot, window: &HWND) -> win::SysResult<()> {
        let origin = self.bar.ScreenToClient(POINT::with(slot.x, slot.y))?;
        let mut flags = co::SWP::NOACTIVATE;
        if window.GetParent().as_ref() != Ok(&self.bar) {
            // Keep the readings above the taskbar even when Explorer raises it.
            window.set_style((window.style() & !(co::WS::CAPTION | co::WS::POPUP)) | co::WS::CHILD);
            window.set_style_ex(window.style_ex() | co::WS_EX::NOACTIVATE);
            win::SetLastError(co::ERROR::SUCCESS);
            window.SetParent(&self.bar)?;
            flags |= co::SWP::SHOWWINDOW | co::SWP::FRAMECHANGED;
        }
        window.SetWindowPos(
            HwndPlace::Place(co::HWND_PLACE::TOP),
            origin,
            SIZE::with(slot.width, slot.height),
            flags,
        )
    }
}
