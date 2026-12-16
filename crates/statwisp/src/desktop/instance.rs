use std::{
    env,
    fs::{self, File, TryLockError},
    hash::{DefaultHasher, Hash, Hasher},
    io,
    path::{Path, PathBuf},
};

use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use super::{Command, Event, Proxy};

pub(super) struct Instance {
    _watcher: RecommendedWatcher,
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
            let _ = proxy.unbounded_send(Event::Command(Command::Restore));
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
            match File::create_new(request) {
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
            return Ok(None);
        }
        Err(TryLockError::Error(error)) => return Err(error),
    }

    let marker = request.clone();
    let target = proxy.clone();
    let mut watcher =
        notify::recommended_watcher(move |event: notify::Result<notify::Event>| match event {
            Ok(_) => restore(&marker, &target),
            Err(error) => eprintln!("Session watcher failed: {error}"),
        })
        .map_err(io::Error::other)?;
    watcher
        .watch(&directory, RecursiveMode::NonRecursive)
        .map_err(io::Error::other)?;
    // A second launch may have arrived between locking and starting the watcher.
    restore(&request, proxy);
    Ok(Some(Instance {
        _watcher: watcher,
        _lock: lock,
    }))
}
