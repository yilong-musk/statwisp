use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::TempDir;

pub struct Restart {
    pub(super) executable: PathBuf,
    pub(super) backup: Option<Backup>,
}

pub(super) struct Backup {
    dir: TempDir,
    target: PathBuf,
}

impl Backup {
    fn restore(self) -> io::Result<()> {
        let dir = self.dir.keep();
        if self.target.exists() {
            fs::rename(&self.target, dir.join("failed"))?;
        }
        fs::rename(dir.join("previous"), &self.target)?;
        fs::remove_dir_all(dir)
    }
}

pub(super) fn stage(target: &Path) -> io::Result<TempDir> {
    use std::os::unix::fs::PermissionsExt;
    tempfile::Builder::new()
        .prefix(".statwisp-")
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in(
            target
                .parent()
                .ok_or_else(|| io::Error::other("Missing install directory"))?,
        )
}

pub(super) fn swap(dir: TempDir, target: &Path, new: &Path, exe: &Path) -> io::Result<Restart> {
    let backup = Backup {
        dir,
        target: target.into(),
    };
    let previous = backup.dir.path().join("previous");
    #[cfg(target_os = "linux")]
    {
        fs::hard_link(target, previous)?;
        fs::rename(new, target)?;
    }
    #[cfg(target_os = "macos")]
    {
        fs::rename(target, previous)?;
        if let Err(error) = fs::rename(new, target) {
            backup.restore()?;
            return Err(error);
        }
    }
    Ok(Restart {
        executable: exe.into(),
        backup: Some(backup),
    })
}

impl Restart {
    pub fn launch(self) -> io::Result<()> {
        let start = || {
            Command::new(&self.executable)
                .args(env::args_os().skip(1))
                .spawn()
        };
        if let Err(error) = start() {
            if let Some(backup) = self.backup {
                backup.restore()?;
                start()?;
            }
            return Err(error);
        }
        Ok(())
    }
}
