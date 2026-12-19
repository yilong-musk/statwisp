use super::{Download, Restart, command, probe, replace, run};
use futures::StreamExt;
use std::{fs, io, path::Path};
use zbus::{Connection, Proxy, zvariant::OwnedObjectPath};

const DEB: &str = "linux-x86_64.deb";
const ARCHIVE: &str = "linux-x86_64.tar.gz";

pub(super) fn suffix(exe: &Path) -> Option<&'static str> {
    if !cfg!(target_arch = "x86_64") {
        return None;
    }
    if exe == Path::new("/usr/bin/statwisp") {
        let output = command("/usr/bin/dpkg-query")
            .args(["-S", "/usr/bin/statwisp"])
            .output()
            .ok()?;
        return (output.status.success() && output.stdout.starts_with(b"statwisp: "))
            .then_some(DEB);
    }
    (exe.ends_with("usr/bin/statwisp")
        && exe
            .parent()?
            .parent()?
            .join("share/applications/statwisp.desktop")
            .is_file())
    .then_some(ARCHIVE)
}

async fn package_kit(file: &Path) -> zbus::Result<bool> {
    const SERVICE: &str = "org.freedesktop.PackageKit";
    let bus = Connection::system().await?;
    let service = Proxy::new(&bus, SERVICE, "/org/freedesktop/PackageKit", SERVICE).await?;
    let path: OwnedObjectPath = service.call("CreateTransaction", &()).await?;
    let transaction = Proxy::new(
        &bus,
        SERVICE,
        path,
        "org.freedesktop.PackageKit.Transaction",
    )
    .await?;
    let mut finished = transaction.receive_signal("Finished").await?;
    transaction
        .call::<_, _, ()>("SetHints", &(vec!["interactive=true"],))
        .await?;
    transaction
        .call::<_, _, ()>(
            "InstallFiles",
            &(0u64, vec![file.to_string_lossy().as_ref()]),
        )
        .await?;
    let timeout = async_io::Timer::after(std::time::Duration::from_secs(600));
    let futures::future::Either::Left((Some(message), _)) =
        futures::future::select(finished.next(), timeout).await
    else {
        return Ok(false);
    };
    let (exit, _elapsed): (u32, u32) = message.body().deserialize()?;
    Ok(exit == 1)
}

pub(super) fn install(download: Download, exe: &Path) -> io::Result<Restart> {
    let path = download.dir.path().join(&download.package.file);
    if download.package.file.ends_with(DEB) {
        if !futures::executor::block_on(package_kit(&path)).map_err(io::Error::other)? {
            return Err(io::Error::other("PackageKit did not install the update"));
        }
        probe(exe, &download.version)?;
        return Ok(Restart {
            executable: exe.into(),
            backup: None,
        });
    }
    let stage = replace::stage(exe)?;
    let mut files = Vec::new();
    for name in [
        "statwisp-cli",
        #[cfg(feature = "full")]
        "statwisp-rune",
        "statwisp",
    ] {
        let new = stage.path().join(name);
        let member = format!(
            "StatWisp-{}-{}-linux-x86_64/usr/bin/{name}",
            download.version,
            super::EDITION
        );
        run(command("/usr/bin/tar")
            .arg("-xOzf")
            .arg(&path)
            .arg(member)
            .stdout(fs::File::create_new(&new)?))?;
        if new.metadata()?.len() == 0 {
            return Err(io::Error::other("Empty update component"));
        }
        fs::set_permissions(&new, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
        files.push((exe.with_file_name(name), new));
    }
    probe(&stage.path().join("statwisp"), &download.version)?;
    let targets = files
        .iter()
        .map(|(target, new)| (target.as_path(), new.as_path()))
        .collect::<Vec<_>>();
    replace::swap(stage, &targets, exe)
}
