use std::{ffi::OsStr, time::Instant};

use statwisp_core::{Counters, DeviceCounters, Snapshot, rates};
#[cfg(not(target_os = "macos"))]
use sysinfo::{DiskRefreshKind, Disks};
use sysinfo::{MINIMUM_CPU_UPDATE_INTERVAL, Networks, System};

#[cfg(any(target_os = "windows", target_os = "linux"))]
mod gpu;
#[cfg(target_os = "macos")]
mod macos;
pub mod runtime;
pub mod settings;
pub mod view;
use settings::Settings;

#[cfg(target_os = "linux")]
#[derive(Eq, Hash, PartialEq)]
enum DiskId {
    Device(u64),
    Source(std::ffi::OsString),
}

#[cfg(target_os = "macos")]
type DiskId = u64;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
type DiskId = std::ffi::OsString;

struct Baseline {
    at: Instant,
    network: DeviceCounters,
    disk: DeviceCounters<DiskId>,
}

pub struct Sampler {
    system: Option<System>,
    networks: Option<Networks>,
    #[cfg(not(target_os = "macos"))]
    disks: Option<Disks>,
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    gpu: Option<nvml_wrapper::Nvml>,
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    gpu: macos::AppleGpu,
    previous: Option<Baseline>,
}

impl Sampler {
    pub fn new() -> Result<Self, String> {
        let system = System::new();
        let networks = Networks::new();
        match (system, networks) {
            (Err(cpu), Err(net)) => Err(format!("System source: {cpu}. Network source: {net}")),
            (system, networks) => Ok(Self {
                system: system.ok(),
                networks: networks.ok(),
                #[cfg(not(target_os = "macos"))]
                disks: Disks::new().ok(),
                #[cfg(any(target_os = "windows", target_os = "linux"))]
                gpu: gpu::init(),
                #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
                gpu: macos::AppleGpu::default(),
                previous: None,
            }),
        }
    }

    pub fn sample(&mut self, settings: &Settings) -> Snapshot {
        // Windows can spend several seconds initializing CPU counters on the first refresh.
        if let Some(system) = &mut self.system {
            system.refresh_cpu_usage();
            system.refresh_memory();
        }
        let mut current = DeviceCounters::new();
        if let Some(networks) = &mut self.networks {
            networks.refresh(true);
            let selected = settings.interfaces();
            for (name, data) in networks.iter() {
                if selected.is_empty() || selected.iter().any(|s| OsStr::new(s) == name) {
                    current.insert(
                        name.clone(),
                        Counters {
                            input: data.total_received(),
                            output: data.total_transmitted(),
                        },
                    );
                }
            }
        }

        let disk = self.disk_counters();
        let at = Instant::now();
        let mut snapshot = Snapshot {
            at,
            cpu_percent: None,
            memory_percent: None,
            network: None,
            disk: None,
            gpu_percent: None,
            vram: None,
        };
        let elapsed = self
            .previous
            .as_ref()
            .map(|before| at.duration_since(before.at))
            .filter(|dt| *dt >= MINIMUM_CPU_UPDATE_INTERVAL && *dt <= settings.interval() * 3);
        if let Some(system) = &self.system {
            let total = system.total_memory();
            if total > 0 {
                snapshot.memory_percent = Some(100.0 * system.used_memory() as f32 / total as f32);
            }
            let cpu = system.global_cpu_usage();
            if elapsed.is_some() && !system.cpus().is_empty() && cpu.is_finite() {
                snapshot.cpu_percent = Some(cpu.clamp(0.0, 100.0));
            }
        }
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        if let Some(gpu) = &self.gpu {
            gpu::sample(gpu, &mut snapshot);
        }
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        self.gpu.sample(
            &mut snapshot,
            self.system.as_ref().map_or(0, System::total_memory),
        );
        if let (Some(dt), Some(before)) = (elapsed, &self.previous) {
            snapshot.network = rates(&before.network, &current, dt);
            snapshot.disk = rates(&before.disk, &disk, dt);
        }
        self.previous = Some(Baseline {
            at,
            network: current,
            disk,
        });
        snapshot
    }

    #[cfg(target_os = "macos")]
    fn disk_counters(&self) -> DeviceCounters<DiskId> {
        macos::disk_counters()
    }

    #[cfg(not(target_os = "macos"))]
    fn disk_counters(&mut self) -> DeviceCounters<DiskId> {
        let mut disk = DeviceCounters::new();
        if let Some(disks) = &mut self.disks {
            disks.refresh_specifics(true, DiskRefreshKind::nothing().with_io_usage());
            for volume in disks.iter() {
                let usage = volume.usage();
                if usage.total_read_bytes != 0 || usage.total_written_bytes != 0 {
                    #[cfg(target_os = "linux")]
                    let id = volume
                        .id()
                        .map_or_else(|| DiskId::Source(volume.name().to_owned()), DiskId::Device);
                    #[cfg(not(target_os = "linux"))]
                    let id = volume.mount_point().as_os_str().to_owned();
                    disk.insert(
                        id,
                        Counters {
                            input: usage.total_read_bytes,
                            output: usage.total_written_bytes,
                        },
                    );
                }
            }
        }

        disk
    }
}
