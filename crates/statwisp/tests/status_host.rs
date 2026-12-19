#![cfg(all(target_os = "linux", feature = "x11"))]

use std::{
    collections::HashMap,
    env,
    error::Error,
    fs,
    process::Command,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use x11rb::{
    connection::Connection,
    protocol::{
        shape::{ConnectionExt as _, SK},
        xproto::{AtomEnum, ConnectionExt as _},
    },
};
use zbus::{
    Proxy,
    zvariant::{OwnedValue, Value},
};

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const TIMEOUT: Duration = Duration::from_secs(8);
type Result<T> = std::result::Result<T, Box<dyn Error>>;

struct Host(mpsc::Sender<String>);

#[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
impl Host {
    fn register_status_notifier_item(&self, service: String) {
        let _ = self.0.send(service);
    }

    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        true
    }
}

async fn item(menu: &Proxy<'_>, prefix: &str) -> Result<i32> {
    let start = Instant::now();
    loop {
        let items: Vec<(i32, HashMap<String, OwnedValue>)> = menu
            .call(
                "GetGroupProperties",
                &(Vec::<i32>::new(), vec!["label", "enabled"]),
            )
            .await?;
        let labels: Vec<_> = items
            .into_iter()
            .filter_map(|(id, mut fields)| {
                let label = String::try_from(fields.remove("label")?).ok()?;
                if let Some(enabled) = fields.remove("enabled") {
                    assert!(
                        bool::try_from(enabled).expect("boolean enabled property"),
                        "Disabled menu row: {label}"
                    );
                }
                Some((id, label))
            })
            .collect();
        if let Some((id, _)) = labels.iter().find(|(_, text)| text.starts_with(prefix)) {
            return Ok(*id);
        }
        if start.elapsed() >= TIMEOUT {
            return Err(format!("Menu is missing {prefix:?}: {labels:?}").into());
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn click_event(id: i32) -> (i32, &'static str, Value<'static>, u32) {
    (id, "clicked", Value::from(0), 0)
}

async fn click(menu: &Proxy<'_>, label: &str) -> Result<()> {
    let event = click_event(item(menu, label).await?);
    menu.call::<_, _, ()>("Event", &event).await?;
    Ok(())
}

fn wait_for_overlay(click_through: bool) -> Result<()> {
    let (x, screen) = x11rb::connect(None)?;
    let root = x.setup().roots[screen].root;
    let title = x.intern_atom(false, b"_NET_WM_NAME")?.reply()?.atom;
    let start = Instant::now();
    while start.elapsed() < TIMEOUT {
        for window in x.query_tree(root)?.reply()?.children {
            let Ok(name) = x
                .get_property(false, window, title, AtomEnum::ANY, 0, 32)?
                .reply()
            else {
                continue;
            };
            if name.value == b"StatWisp Overlay"
                && let Ok(shape) = x.shape_get_rectangles(window, SK::INPUT)?.reply()
                && shape.rectangles.is_empty() == click_through
            {
                return Ok(());
            }
        }
        thread::sleep(Duration::from_millis(50));
    }
    Err(format!("Overlay did not reach click_through={click_through}").into())
}

async fn show_click_through(menu: &Proxy<'_>) -> Result<()> {
    click(menu, "Hide overlay").await?;
    click(menu, "Show overlay").await?;
    wait_for_overlay(true)
}

fn app_command() -> Command {
    Command::new(
        env::var_os("STATWISP_TEST_BINARY")
            .unwrap_or_else(|| env!("CARGO_BIN_EXE_statwisp").into()),
    )
}

fn relaunch() -> Result<()> {
    let mut second = app_command().spawn()?;
    let start = Instant::now();
    while second.try_wait()?.is_none() {
        if start.elapsed() >= TIMEOUT {
            let _ = second.kill();
            let _ = second.wait();
            return Err("Second launch did not exit".into());
        }
        thread::sleep(Duration::from_millis(25));
    }
    assert!(second.wait()?.success());
    Ok(())
}

#[test]
#[ignore = "requires Xvfb, xauth and dbus-run-session"]
fn status_host_recovery() -> Result<()> {
    if env::var_os("STATWISP_PRIVATE_SESSION").is_none() {
        let private = tempfile::tempdir()?;
        let status = Command::new("xvfb-run")
            .args(["-a", "dbus-run-session", "--"])
            .arg(env::current_exe()?)
            .args([
                "--ignored",
                "--exact",
                "status_host_recovery",
                "--nocapture",
            ])
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("WAYLAND_SOCKET")
            .env("XDG_STATE_HOME", private.path())
            .env("XDG_RUNTIME_DIR", private.path())
            .env("STATWISP_PRIVATE_SESSION", "1")
            .status()?;
        assert!(status.success());
        return Ok(());
    }

    futures::executor::block_on(async {
        let (sender, registrations) = mpsc::channel();
        let bus = zbus::connection::Builder::session()?
            .name(WATCHER)?
            .serve_at("/StatusNotifierWatcher", Host(sender))?
            .build()
            .await?;
        let config = tempfile::tempdir()?;
        let path = config.path().join("tray.toml");
        let source = include_str!("../../../config/statwisp.example.toml")
            .replace("visible = true", "visible = false")
            .replace("click_through = false", "click_through = true")
            .replace("interval_ms = 1000", "interval_ms = 500");
        fs::write(&path, &source)?;
        let mut app = app_command().arg(&path).spawn()?;
        let result: Result<()> = async {
            let name = registrations
                .recv_timeout(TIMEOUT)
                .map_err(|e| format!("Initial status registration failed: {e}"))?;
            let menu = Proxy::new(&bus, name, "/MenuBar", "com.canonical.dbusmenu").await?;
            item(&menu, "Show overlay").await?;
            item(&menu, "Reload file").await?;
            #[cfg(feature = "full")]
            item(&menu, "Open StatWisp").await?;
            item(&menu, "Check for updates").await?;
            #[cfg(feature = "full")]
            item(&menu, "Metrics").await?;
            click(&menu, "Pause sampling").await?;
            item(&menu, "Resume sampling").await?;
            relaunch()?;
            item(&menu, "Hide overlay").await?;
            wait_for_overlay(false)?;
            click(&menu, "Resume sampling").await?;
            item(&menu, "Pause sampling").await?;
            show_click_through(&menu).await?;
            click(&menu, "Restore interaction").await?;
            wait_for_overlay(false)?;
            show_click_through(&menu).await?;
            relaunch()?;
            wait_for_overlay(false)?;
            show_click_through(&menu).await?;
            bus.release_name(WATCHER).await?;
            wait_for_overlay(false)?;
            let start = Instant::now();
            while menu
                .call::<_, _, bool>("AboutToShow", &(0i32,))
                .await
                .is_ok()
            {
                if start.elapsed() >= TIMEOUT {
                    return Err("Old status item remained registered".into());
                }
                thread::sleep(Duration::from_millis(50));
            }
            bus.request_name(WATCHER).await?;
            let name = registrations
                .recv_timeout(Duration::from_secs(30))
                .map_err(|e| {
                    format!("Status registration after opening the fallback failed: {e}")
                })?;
            let menu = Proxy::new(&bus, name, "/MenuBar", "com.canonical.dbusmenu").await?;
            click(&menu, "Hide overlay").await?;
            item(&menu, "Show overlay").await?;
            // Quit can close the bus before the reply. Verify the process exit below.
            let quit = click_event(item(&menu, "Quit").await?);
            menu.call_noreply("Event", &quit).await?;
            let start = Instant::now();
            while app.try_wait()?.is_none() {
                if start.elapsed() >= TIMEOUT {
                    return Err("App did not quit".into());
                }
                thread::sleep(Duration::from_millis(25));
            }
            assert!(app.wait()?.success());
            assert_eq!(fs::read_to_string(&path)?, source);
            Ok(())
        }
        .await;
        let _ = app.kill();
        let _ = app.wait();
        result
    })
}
