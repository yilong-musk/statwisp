mod download;
#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod platform;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod platform;
#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod platform;
#[cfg(unix)]
mod replace;

use ed25519_dalek::{Signature, VerifyingKey};
use semver::Version;
use serde::Deserialize;
use std::{env, fs, io, path::Path, process::Command, sync::atomic::AtomicBool};
use tempfile::TempDir;

pub const EDITION: &str = if cfg!(feature = "full") {
    "full"
} else {
    "lite"
};
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES: &str = "https://github.com/yilong-musk/statwisp/releases";
const LATEST: &str = "https://api.github.com/repos/yilong-musk/statwisp/releases/latest";
const MAX_SIZE: u64 = 128 * 1024 * 1024;
const KEY: Option<&str> = option_env!("STATWISP_UPDATE_PUBLIC_KEY");

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
}

#[derive(Deserialize)]
struct Manifest {
    version: String,
    packages: Vec<Package>,
}

#[derive(Deserialize)]
struct Package {
    file: String,
    size: u64,
    sha256: String,
}

pub struct Update {
    pub version: Version,
    package: Option<Package>,
}

impl Update {
    pub fn size(&self) -> Option<u64> {
        self.package.as_ref().map(|p| p.size)
    }
}

fn newer(release: Release) -> io::Result<Option<Version>> {
    let version = release
        .tag_name
        .strip_prefix('v')
        .and_then(|v| Version::parse(v).ok())
        .ok_or_else(|| io::Error::other("Invalid release version"))?;
    if release.draft || release.prerelease || !version.pre.is_empty() || !version.build.is_empty() {
        return Err(io::Error::other("Expected a stable release"));
    }
    Ok((version > Version::parse(CURRENT).expect("Cargo version")).then_some(version))
}

fn decode_hex(value: &str) -> io::Result<[u8; 32]> {
    if value.len() != 64 || !value.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(io::Error::other("Invalid 32-byte hex value"));
    }
    let mut bytes = [0; 32];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&value[i * 2..i * 2 + 2], 16).expect("Validated hex pair");
    }
    Ok(bytes)
}

fn verify(
    key: &str,
    data: &[u8],
    signature: &[u8],
    version: &Version,
    suffix: &str,
) -> io::Result<Package> {
    let invalid = || io::Error::other("Untrusted update manifest");
    let bytes = decode_hex(key)?;
    let public = VerifyingKey::from_bytes(&bytes).map_err(|_| invalid())?;
    let sig = Signature::from_slice(signature).map_err(|_| invalid())?;
    public.verify_strict(data, &sig).map_err(|_| invalid())?;
    let manifest: Manifest = serde_json::from_slice(data)?;
    if manifest.version != version.to_string() {
        return Err(invalid());
    }
    let expected = format!("StatWisp-{version}-{EDITION}-{suffix}");
    let mut matches = manifest.packages.into_iter().filter(|p| p.file == expected);
    let package = matches.next().ok_or_else(invalid)?;
    if matches.next().is_some()
        || !(1..=MAX_SIZE).contains(&package.size)
        || decode_hex(&package.sha256).is_err()
    {
        return Err(invalid());
    }
    Ok(package)
}

fn asset(version: &Version, file: &str) -> String {
    format!("{RELEASES}/download/v{version}/{file}")
}

fn staging() -> io::Result<TempDir> {
    let mut builder = tempfile::Builder::new();
    builder.prefix("statwisp-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    builder.tempdir()
}

pub fn check(cancel: &AtomicBool) -> io::Result<Option<Update>> {
    let dir = staging()?;
    let fetch = |name: &str, url: &str, limit| {
        let path = dir.path().join(name);
        download::fetch(url, &path, limit, cancel, |_| {})?;
        fs::read(path)
    };
    let release = serde_json::from_slice(&fetch("release", LATEST, 1024 * 1024)?)?;
    let Some(version) = newer(release)? else {
        return Ok(None);
    };
    let package = match (
        KEY.filter(|k| !k.is_empty()),
        platform::suffix(&env::current_exe()?),
    ) {
        (Some(key), Some(suffix)) => {
            let data = fetch("manifest", &asset(&version, "update.json"), 16384)?;
            let signature = fetch("signature", &asset(&version, "update.json.sig"), 64)?;
            Some(verify(key, &data, &signature, &version, suffix)?)
        }
        _ => None,
    };
    Ok(Some(Update { version, package }))
}

pub struct Download {
    dir: TempDir,
    version: Version,
    package: Package,
}

pub fn download(
    update: Update,
    cancel: &AtomicBool,
    progress: impl FnMut(u8),
) -> io::Result<Download> {
    let package = update
        .package
        .ok_or_else(|| io::Error::other("No verified package"))?;
    let dir = staging()?;
    let path = dir.path().join(&package.file);
    download::fetch(
        &asset(&update.version, &package.file),
        &path,
        package.size,
        cancel,
        progress,
    )?;
    download::verify(&path, &package)?;
    Ok(Download {
        dir,
        version: update.version,
        package,
    })
}

impl Download {
    pub fn install(self) -> io::Result<Restart> {
        let exe = env::current_exe()?;
        let suffix =
            platform::suffix(&exe).ok_or_else(|| io::Error::other("Unsupported installation"))?;
        if self.package.file != format!("StatWisp-{}-{EDITION}-{suffix}", self.version) {
            return Err(io::Error::other("Installation changed"));
        }
        platform::install(self, &exe)
    }
}

fn command(path: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut cmd = Command::new(path);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.stdin(std::process::Stdio::null());
    cmd
}

fn run(cmd: &mut Command) -> io::Result<()> {
    let status = cmd.status()?;
    if !status.success() {
        return Err(io::Error::other(format!(
            "{:?} failed: {status}",
            cmd.get_program()
        )));
    }
    Ok(())
}

fn probe(exe: &Path, version: &Version) -> io::Result<()> {
    let result = command(exe).arg("--version").output()?;
    if !result.status.success()
        || String::from_utf8_lossy(&result.stdout).trim() != format!("StatWisp {version}")
    {
        return Err(io::Error::other("Installed version check failed"));
    }
    let result = command(exe).arg("--edition").output()?;
    if !result.status.success() || String::from_utf8_lossy(&result.stdout).trim() != EDITION {
        return Err(io::Error::other("Installed edition check failed"));
    }
    Ok(())
}

#[cfg(target_os = "windows")]
pub use platform::Restart;
#[cfg(unix)]
pub use replace::Restart;

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    #[test]
    fn stable_release_only_advances_the_current_version() {
        let release = |tag_name: &str| Release {
            tag_name: tag_name.to_owned(),
            draft: false,
            prerelease: false,
        };
        assert!(newer(release("v0.0.0")).expect("stable").is_none());
        assert!(newer(release("v1.0.0-rc.2")).is_err());
        assert!(newer(release("v1.0.0/other")).is_err());
        let current = Version::parse(CURRENT).expect("Cargo version");
        let next = Version::new(current.major + 1, 0, 0);
        assert_eq!(
            newer(release(&format!("v{next}"))).expect("stable"),
            Some(next)
        );
    }

    #[test]
    fn signature_binds_version_target_size_and_file() -> io::Result<()> {
        use std::fmt::Write;
        let signing = SigningKey::from_bytes(&[17; 32]);
        let mut key = String::new();
        for byte in signing.verifying_key().as_bytes() {
            write!(key, "{byte:02x}").expect("string");
        }
        let version = Version::new(1, 2, 3);
        let data = r#"{"version":"1.2.3","packages":[{"file":"StatWisp-1.2.3-EDITION-linux-x86_64.deb","size":3,"sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}]}"#.replace("EDITION", EDITION);
        let data = data.as_bytes();
        let signature = signing.sign(data).to_bytes();
        let check = |data: &[u8], version: &Version, suffix: &str| {
            verify(&key, data, &signature, version, suffix)
        };
        let suffix = "linux-x86_64.deb";
        let package = check(data, &version, suffix)?;
        assert!(check(data, &Version::new(1, 2, 4), suffix).is_err());
        assert!(check(data, &version, "linux-x86_64.tar.gz").is_err());
        let mut tampered = data.to_vec();
        tampered.push(b' ');
        assert!(check(&tampered, &version, suffix).is_err());
        let dir = staging()?;
        let path = dir.path().join(&package.file);
        fs::write(&path, b"abc")?;
        download::verify(&path, &package)?;
        fs::write(&path, b"abd")?;
        assert!(download::verify(&path, &package).is_err());
        Ok(())
    }
}
