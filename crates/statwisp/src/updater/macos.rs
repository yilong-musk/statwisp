use super::{Download, Restart, command, probe, replace, run};
use std::{fs, io, path::Path};

fn bundle(exe: &Path) -> Option<&Path> {
    let app = exe.ancestors().nth(3)?;
    (cfg!(target_arch = "aarch64")
        && exe.ends_with("Contents/MacOS/StatWisp")
        && app.extension()? == "app"
        && !app.starts_with("/Volumes")
        && !app
            .components()
            .any(|c| c.as_os_str() == "AppTranslocation"))
    .then_some(app)
}

pub(super) fn suffix(exe: &Path) -> Option<&'static str> {
    bundle(exe).map(|_| "macos-arm64.dmg")
}

pub(super) fn install(download: Download, exe: &Path) -> io::Result<Restart> {
    let app = bundle(exe).ok_or_else(|| io::Error::other("Move StatWisp to Applications first"))?;
    let stage = replace::stage(app)?;
    let new = stage.path().join("StatWisp.app");
    let mount = download.dir.path().join("mounted");
    fs::create_dir(&mount)?;
    run(command("/usr/bin/hdiutil")
        .args(["attach", "-quiet", "-readonly", "-nobrowse", "-mountpoint"])
        .arg(&mount)
        .arg(download.dir.path().join(&download.package.file)))?;
    let copy = run(command("/usr/bin/ditto")
        .arg(mount.join("StatWisp.app"))
        .arg(&new));
    run(command("/usr/bin/hdiutil")
        .args(["detach", "-quiet"])
        .arg(&mount))?;
    copy?;
    run(command("/usr/bin/codesign")
        .args(["--verify", "--strict"])
        .arg(&new))?;
    let bin = new.join("Contents/MacOS");
    if !bin.join("statwisp-cli").is_file()
        || bin.join("statwisp-rune").is_file() != cfg!(feature = "full")
    {
        return Err(io::Error::other("Incomplete application bundle"));
    }
    probe(&bin.join("StatWisp"), &download.version)?;
    replace::swap(stage, &[(app, &new)], exe)
}
