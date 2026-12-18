use std::{
    error::Error,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use uiautomation::{
    UIAutomation, UIElement,
    events::{CustomStructureChangedEventHandlerFn, UIStructureChangeEventHandler},
    types::{ControlType, TreeScope, UIProperty},
};
use winsafe::{self as win, AtomStr, HWND, HwndPlace, POINT, SIZE, co};

use super::{Event, Proxy};

const HEIGHT: i32 = 40;
const GAP: i32 = 6;
const RESCAN: Duration = Duration::from_secs(10);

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
    let menu = automation.create_property_condition(
        UIProperty::ControlType,
        (ControlType::Menu as i32).into(),
        None,
    )?;
    let cache = automation.create_cache_request()?;
    cache.add_property(UIProperty::BoundingRectangle)?;
    let dirty = Arc::new(AtomicBool::new(true));
    let signal = dirty.clone();
    let callback: Box<CustomStructureChangedEventHandlerFn> = Box::new(move |_, _, _| {
        signal.store(true, Ordering::Relaxed);
        Ok(())
    });
    let handler = UIStructureChangeEventHandler::from(callback);
    let mut subscription: Option<(isize, UIElement)> = None;
    let mut previous = None;
    let mut next_scan = Instant::now();
    loop {
        let layout = locate();
        let bar = layout.as_ref().map(|l| l.bar.ptr() as isize);
        if subscription.as_ref().map(|(id, _)| *id) != bar {
            if let Some((_, root)) = subscription.take() {
                let _ = automation.remove_structure_changed_event_handler(&root, &handler);
            }
            if let Some(id) = bar
                && let Ok(root) = automation.element_from_handle(id.into())
                && automation
                    .add_structure_changed_event_handler(&root, TreeScope::Subtree, None, &handler)
                    .is_ok()
            {
                subscription = Some((id, root));
            }
        }
        // Coalesce Explorer events and periodically recover from missed layout changes.
        let geometry = layout
            .as_ref()
            .map(|l| (l.bar.ptr(), l.bounds, l.right, l.dpi, l.light));
        if dirty.swap(false, Ordering::Relaxed)
            || previous != geometry
            || Instant::now() >= next_scan
        {
            let slot = layout.and_then(|layout| layout.measure(&automation, &buttons, &cache));
            next_scan = if slot.is_some() && subscription.is_some() || bar.is_none() {
                Instant::now() + RESCAN
            } else {
                Instant::now()
            };
            // Explorer temporarily replaces the taskbar buttons with its context menu.
            let menu_open = slot.is_none()
                && previous == geometry
                && subscription.as_ref().is_some_and(|(_, root)| {
                    root.find_first(TreeScope::Descendants, &menu).is_ok()
                });
            previous = geometry;
            if !menu_open && proxy.send_event(Event::Taskbar(slot)).is_err() {
                break;
            }
        }
        match control.try_recv() {
            Ok(value) => paused = value,
            Err(mpsc::TryRecvError::Disconnected) => break,
            Err(mpsc::TryRecvError::Empty) => {}
        }
        let interval = Duration::from_secs(if paused { 3 } else { 1 });
        match control.recv_timeout(interval) {
            Ok(value) => paused = value,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
    if let Some((_, root)) = subscription {
        let _ = automation.remove_structure_changed_event_handler(&root, &handler);
    }
    Ok(())
}

struct Layout {
    bar: HWND,
    bounds: win::RECT,
    right: i32,
    dpi: u32,
    height: i32,
    light: bool,
}

fn locate() -> Option<Layout> {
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

    let light = matches!(
        win::HKEY::CURRENT_USER.RegGetValue(
            Some(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            Some("SystemUsesLightTheme"),
            co::RRF::RT_REG_DWORD,
        ),
        Ok(win::RegistryValue::Dword(1))
    );
    Some(Layout {
        bar,
        bounds,
        right,
        dpi,
        height,
        light,
    })
}

impl Layout {
    fn measure(
        self,
        automation: &UIAutomation,
        buttons: &uiautomation::core::UICondition,
        cache: &uiautomation::core::UICacheRequest,
    ) -> Option<Space> {
        let Self {
            bar,
            bounds,
            right,
            dpi,
            height,
            light,
        } = self;
        let gap = (GAP * dpi as i32 + 48) / 96;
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
            left: left? + gap,
            right: right - gap,
            y: (bounds.top + bounds.bottom - height) / 2,
            height,
            dpi,
            light,
        })
    }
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

    pub(super) fn position(
        &self,
        slot: &Slot,
        readings: &HWND,
        input: &HWND,
    ) -> win::SysResult<()> {
        // Color-keyed gaps pass clicks to Explorer. Cover the strip with a hit surface at minimum nonzero alpha.
        self.place(slot, readings, 255, co::LWA::COLORKEY)?;
        self.place(slot, input, 1, co::LWA::ALPHA)
    }

    fn place(&self, slot: &Slot, window: &HWND, alpha: u8, mode: co::LWA) -> win::SysResult<()> {
        let origin = self.bar.ScreenToClient(POINT::with(slot.x, slot.y))?;
        let mut flags = co::SWP::NOACTIVATE;
        if window.GetParent().as_ref() != Ok(&self.bar) {
            // Keep the readings above the taskbar even when Explorer raises it.
            window.set_style((window.style() & !(co::WS::CAPTION | co::WS::POPUP)) | co::WS::CHILD);
            window.set_style_ex(
                window.style_ex() | co::WS_EX::NOACTIVATE | co::WS_EX::NOPARENTNOTIFY,
            );
            win::SetLastError(co::ERROR::SUCCESS);
            window.SetParent(&self.bar)?;
            // Explorer resets the layered surface when the window becomes a child.
            window.set_style_ex(window.style_ex() | co::WS_EX::LAYERED);
            window.SetLayeredWindowAttributes(super::gdi::color(super::gdi::KEY), alpha, mode)?;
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
