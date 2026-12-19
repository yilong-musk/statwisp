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
    targets: Vec<PathBuf>,
}

impl Backup {
    fn restore(self) -> io::Result<()> {
        let dir = self.dir.keep();
        for (index, target) in self.targets.iter().enumerate().rev() {
            #[cfg(target_os = "macos")]
            if target.exists() {
                fs::rename(target, dir.join("failed"))?;
            }
            fs::rename(dir.join(format!("previous-{index}")), target)?;
        }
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

pub(super) fn swap(dir: TempDir, files: &[(&Path, &Path)], exe: &Path) -> io::Result<Restart> {
    let mut backup = Backup {
        dir,
        targets: Vec::new(),
    };
    for &(target, new) in files {
        let previous = backup
            .dir
            .path()
            .join(format!("previous-{}", backup.targets.len()));
        #[cfg(target_os = "linux")]
        let result = fs::hard_link(target, previous);
        #[cfg(target_os = "macos")]
        let result = fs::rename(target, previous);
        if let Err(error) = result {
            backup.restore()?;
            return Err(error);
        }
        backup.targets.push(target.into());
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
