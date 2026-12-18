use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use crate::{Baseline, DiskId, Snapshot, Sources};

#[derive(Default)]
pub(super) struct Hardware {
    scanned: Option<Instant>,
    power: Option<PathBuf>,
    energy: Option<PathBuf>,
}

fn read(path: &Path) -> Option<u64> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}

fn entries(dir: &str) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
}

impl Hardware {
    fn scan(&mut self) {
        self.power = None;
        self.energy = entries("/sys/class/powercap")
            .find(|p| fs::read_to_string(p.join("name")).is_ok_and(|s| s.trim() == "package-0"))
            .map(|p| p.join("energy_uj"));
        for dir in entries("/sys/class/hwmon") {
            let Ok(name) = fs::read_to_string(dir.join("name")) else {
                continue;
            };
            if !matches!(
                name.trim(),
                "coretemp"
                    | "k10temp"
                    | "zenpower"
                    | "cpu_thermal"
                    | "x86_pkg_temp"
                    | "amdgpu_cpu"
                    | "k8temp"
            ) {
                continue;
            }
            self.power = ["power1_average", "power1_input"]
                .into_iter()
                .map(|name| dir.join(name))
                .find(|path| path.is_file());
            if self.power.is_some() {
                break;
            }
        }
    }

    pub fn collect(&mut self, sources: Sources, baseline: &mut Baseline, snapshot: &mut Snapshot) {
        if sources.activity {
            for disk in entries("/sys/block") {
                if !disk.join("device").exists() {
                    continue;
                }
                let Ok(stats) = fs::read_to_string(disk.join("stat")) else {
                    continue;
                };
                if let Some(ms) = stats.split_whitespace().nth(9).and_then(|s| s.parse().ok())
                    && let Some(name) = disk.file_name()
                {
                    baseline
                        .disk_times
                        .insert(DiskId::Source(name.to_owned()), Duration::from_millis(ms));
                }
            }
        }
        if sources.cpu_power {
            if self
                .scanned
                .is_none_or(|at| at.elapsed() >= Duration::from_secs(30))
            {
                self.scan();
                self.scanned = Some(Instant::now());
            }
            baseline.package_joules = self
                .energy
                .as_deref()
                .and_then(read)
                .map(|n| n as f64 / 1e6);
            if baseline.package_joules.is_none() {
                snapshot.cpu_sensors.power_w =
                    self.power.as_deref().and_then(read).map(|n| n as f32 / 1e6);
            }
        }
    }
}
