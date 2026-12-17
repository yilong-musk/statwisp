use std::{
    env,
    fs::{self, File, TryLockError},
    hash::{DefaultHasher, Hash, Hasher},
    io,
    path::{Path, PathBuf},
};

#[cfg(not(target_os = "windows"))]
use notify::{RecommendedWatcher as SessionWatcher, RecursiveMode, Watcher};
#[cfg(target_os = "windows")]
use windows::SessionWatcher;

use super::{Command, Event, Proxy};

pub(super) struct Instance {
    _watcher: SessionWatcher,
    _lock: File,
}

fn session_directory() -> io::Result<PathBuf> {
    let base = dirs::runtime_dir()
        .filter(|dir| dir.is_dir())
        .or_else(dirs::data_local_dir)
        .ok_or_else(|| io::Error::other("Cannot locate the user session directory"))?;
    let mut session = DefaultHasher::new();
    for key in [
        "XDG_SESSION_ID",
        "WAYLAND_DISPLAY",
        "DISPLAY",
        "SESSIONNAME",
    ] {
        env::var_os(key).hash(&mut session);
    }
    let path = base
        .join("statwisp")
        .join(format!("{:016x}", session.finish()));
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.recursive(true).create(&path)?;
    Ok(path)
}

fn restore(request: &Path, proxy: &Proxy) {
    match fs::remove_file(request) {
        Ok(()) => {
            let _ = proxy.send_event(Event::Command(Command::Restore));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => eprintln!("Cannot consume restore request: {error}"),
    }
}

pub(super) fn acquire(proxy: &Proxy) -> io::Result<Option<Instance>> {
    let directory = session_directory()?;
    let request = directory.join("restore");
    let lock = File::options()
        .create(true)
        .write(true)
        .truncate(false)
        .open(directory.join("instance.lock"))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => {
            match File::create_new(&request) {
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
            #[cfg(target_os = "windows")]
            windows::event(&request)?
                .SetEvent()
                .map_err(io::Error::other)?;
            return Ok(None);
        }
        Err(TryLockError::Error(error)) => return Err(error),
    }

    #[cfg(target_os = "windows")]
    let watcher = windows::watch(&request, proxy)?;
    #[cfg(not(target_os = "windows"))]
    let watcher = watch(&directory, &request, proxy)?;
    // A second launch may have arrived between locking and starting the watcher.
    restore(&request, proxy);
    Ok(Some(Instance {
        _watcher: watcher,
        _lock: lock,
    }))
}

#[cfg(not(target_os = "windows"))]
fn watch(directory: &Path, request: &Path, proxy: &Proxy) -> io::Result<SessionWatcher> {
    let marker = request.to_owned();
    let target = proxy.clone();
    let mut watcher =
        notify::recommended_watcher(move |event: notify::Result<notify::Event>| match event {
            Ok(_) => restore(&marker, &target),
            Err(error) => eprintln!("Session watcher failed: {error}"),
        })
        .map_err(io::Error::other)?;
    watcher
        .watch(directory, RecursiveMode::NonRecursive)
        .map_err(io::Error::other)?;
    Ok(watcher)
}

#[cfg(target_os = "windows")]
mod windows {
    use super::{DefaultHasher, Hash, Hasher, Path, Proxy, io, restore};
    use std::{
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        thread,
    };
    use winsafe::{HEVENT, guard::CloseHandleGuard};

    pub(super) fn event(request: &Path) -> io::Result<CloseHandleGuard<HEVENT>> {
        let mut key = DefaultHasher::new();
        request.hash(&mut key);
        let name = format!(r"Local\StatWisp.Restore.{:016x}", key.finish());
        HEVENT::CreateEvent(None, false, false, Some(&name)).map_err(io::Error::other)
    }

    pub(super) struct SessionWatcher {
        wake: CloseHandleGuard<HEVENT>,
        stopping: Arc<AtomicBool>,
        worker: Option<thread::JoinHandle<()>>,
    }

    pub(super) fn watch(request: &Path, proxy: &Proxy) -> io::Result<SessionWatcher> {
        let request = request.to_owned();
        let proxy = proxy.clone();
        let wake = event(&request)?;
        let wait = event(&request)?;
        let stopping = Arc::new(AtomicBool::new(false));
        let stop = stopping.clone();
        let worker = thread::Builder::new()
            .name("statwisp-restore".into())
            .spawn(move || {
                loop {
                    if let Err(error) = wait.WaitForSingleObject(None) {
                        eprintln!("Session watcher failed: {error}");
                        break;
                    }
                    if stop.load(Ordering::Acquire) {
                        break;
                    }
                    restore(&request, &proxy);
                }
            })?;
        Ok(SessionWatcher {
            wake,
            stopping,
            worker: Some(worker),
        })
    }

    impl Drop for SessionWatcher {
        fn drop(&mut self) {
            self.stopping.store(true, Ordering::Release);
            if self.wake.SetEvent().is_ok()
                && let Some(worker) = self.worker.take()
            {
                let _ = worker.join();
            }
        }
    }
}
