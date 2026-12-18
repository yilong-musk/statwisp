use super::{Package, command};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};

pub(super) fn fetch(
    url: &str,
    path: &Path,
    limit: u64,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u8),
) -> io::Result<()> {
    #[cfg(unix)]
    let curl = "/usr/bin/curl";
    #[cfg(target_os = "windows")]
    let curl = super::platform::system("curl.exe")?;
    let mut child = command(curl)
        .args([
            "-q",
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--max-redirs",
            "5",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "10",
            "--max-time",
            if limit > 1024 * 1024 { "300" } else { "30" },
            "--user-agent",
            "StatWisp",
            "--max-filesize",
            &limit.to_string(),
            "--output",
        ])
        .arg(path)
        .arg(url)
        .spawn()?;
    let mut previous = 0;
    loop {
        let size = fs::metadata(path).map_or(0, |m| m.len());
        if cancel.load(Ordering::Acquire) || size > limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::other("Transfer cancelled or too large"));
        }
        if let Some(status) = child.try_wait()? {
            if !status.success() || fs::metadata(path)?.len() > limit {
                return Err(io::Error::other(format!("Transfer failed: {status}")));
            }
            return Ok(());
        }
        let percent = (size * 100 / limit) as u8;
        if percent > previous {
            progress(percent);
            previous = percent;
        }
        thread::sleep(Duration::from_millis(100));
    }
}

pub(super) fn verify(path: &Path, package: &Package) -> io::Result<()> {
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 32768];
    let mut total = 0;
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        hash.update(&buffer[..n]);
    }
    if total != package.size || hash.finalize()[..] != super::decode_hex(&package.sha256)? {
        return Err(io::Error::other("Package integrity check failed"));
    }
    Ok(())
}
