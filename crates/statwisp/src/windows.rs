use std::time::{Duration, Instant};

use sysinfo::{DiskRefreshKind, Disks};

#[derive(Default)]
pub(super) struct CpuTimes {
    previous: Option<(u64, u64)>,
}

impl CpuTimes {
    pub fn new() -> Option<Self> {
        // GetSystemTimes is scoped to one processor group on large machines.
        let count = std::thread::available_parallelism().ok()?;
        (count.get() < 64).then(Self::default)
    }

    pub fn sample(&mut self) -> Option<f32> {
        let previous = self.previous.take();
        let (idle, kernel, user) = winsafe::GetSystemTimes().ok()?;
        let idle = u64::from(idle);
        let total = u64::from(kernel).checked_add(user.into())?;
        self.previous = Some((idle, total));
        let (old_idle, old_total) = previous?;
        let elapsed = total.checked_sub(old_total)?;
        let busy = elapsed.checked_sub(idle.checked_sub(old_idle)?)?;
        (elapsed > 0).then(|| 100.0 * busy as f32 / elapsed as f32)
    }
}

#[derive(Default)]
pub(super) struct VolumeList {
    drives: u32,
    scanned: Option<Instant>,
}

impl VolumeList {
    pub fn refresh(&mut self, disks: &mut Disks, refresh: DiskRefreshKind) {
        let drives = winsafe::GetLogicalDrives();
        // Folder-mounted volumes can change without changing the drive-letter mask.
        if drives == 0
            || drives != self.drives
            || self
                .scanned
                .is_none_or(|at| at.elapsed() >= Duration::from_secs(10))
        {
            disks.refresh_specifics(true, refresh);
            self.drives = drives;
            self.scanned = Some(Instant::now());
        } else {
            for disk in disks.iter_mut() {
                disk.refresh_specifics(refresh);
            }
        }
    }
}
