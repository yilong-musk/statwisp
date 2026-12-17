use std::{ffi::OsStr, time::Instant};

use statwisp_core::{Counters, DeviceCounters, Snapshot, rates};
#[cfg(not(target_os = "macos"))]
use sysinfo::{DiskRefreshKind, Disks};
use sysinfo::{MINIMUM_CPU_UPDATE_INTERVAL, MemoryRefreshKind, Networks, System};

#[cfg(any(target_os = "windows", target_os = "linux"))]
mod gpu;
#[cfg(target_os = "macos")]
mod macos;
pub mod runtime;
pub mod settings;
pub mod view;
use settings::{Metric, Settings};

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

#[derive(Clone, Copy)]
struct Sources {
    cpu: bool,
    memory: bool,
    network: bool,
    disk: bool,
    gpu: bool,
}

impl Sources {
    fn for_metrics(metrics: &[Metric]) -> Self {
        Self {
            cpu: metrics.contains(&Metric::Cpu),
            memory: metrics.contains(&Metric::Ram),
            network: metrics.iter().any(|m| m.is_network()),
            disk: metrics.contains(&Metric::Read) || metrics.contains(&Metric::Write),
            gpu: metrics.contains(&Metric::Gpu) || metrics.contains(&Metric::Vram),
        }
    }
}

#[derive(Default)]
struct Baseline {
    at: Option<Instant>,
    cpu: bool,
    network: DeviceCounters,
    disk: DeviceCounters<DiskId>,
}

pub struct Sampler {
    system: Option<System>,
    networks: Option<Networks>,
    #[cfg(not(target_os = "macos"))]
    disks: Option<Disks>,
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    gpu: std::cell::OnceCell<Option<nvml_wrapper::Nvml>>,
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    gpu: macos::AppleGpu,
    previous: Baseline,
    current: Baseline,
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
                gpu: std::cell::OnceCell::new(),
                #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
                gpu: macos::AppleGpu::default(),
                previous: Baseline::default(),
                current: Baseline::default(),
            }),
        }
    }

    pub fn sample(&mut self, settings: &Settings) -> Snapshot {
        self.sample_for(settings, Sources::for_metrics(&Metric::ALL))
    }

    fn sample_for(&mut self, settings: &Settings, sources: Sources) -> Snapshot {
        // Windows can spend several seconds initializing CPU counters on the first refresh.
        if let Some(system) = &mut self.system {
            if sources.cpu {
                system.refresh_cpu_usage();
            }
            if sources.memory || (cfg!(target_os = "macos") && sources.gpu) {
                system.refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram());
            }
        }
        self.current.cpu = sources.cpu;
        self.current.network.clear();
        if sources.network
            && let Some(networks) = &mut self.networks
        {
            networks.refresh(true);
            let selected = settings.interfaces();
            for (name, data) in networks.iter() {
                if selected.is_empty() || selected.iter().any(|s| OsStr::new(s) == name) {
                    self.current.network.insert(
                        name.clone(),
                        Counters {
                            input: data.total_received(),
                            output: data.total_transmitted(),
                        },
                    );
                }
            }
        }

        self.current.disk.clear();
        if sources.disk {
            self.disk_counters();
        }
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
            .at
            .map(|before| at.duration_since(before))
            .filter(|dt| *dt >= MINIMUM_CPU_UPDATE_INTERVAL && *dt <= settings.interval() * 3);
        if let Some(system) = &self.system {
            let total = system.total_memory();
            if sources.memory && total > 0 {
                snapshot.memory_percent = Some(100.0 * system.used_memory() as f32 / total as f32);
            }
            let cpu = system.global_cpu_usage();
            if sources.cpu
                && self.previous.cpu
                && elapsed.is_some()
                && !system.cpus().is_empty()
                && cpu.is_finite()
            {
                snapshot.cpu_percent = Some(cpu.clamp(0.0, 100.0));
            }
        }
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        if sources.gpu
            && let Some(gpu) = self.gpu.get_or_init(gpu::init)
        {
            gpu::sample(gpu, &mut snapshot);
        }
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        if sources.gpu {
            self.gpu.sample(
                &mut snapshot,
                self.system.as_ref().map_or(0, System::total_memory),
            );
        }
        if let Some(dt) = elapsed {
            snapshot.network = rates(&self.previous.network, &self.current.network, dt);
            snapshot.disk = rates(&self.previous.disk, &self.current.disk, dt);
        }
        self.current.at = Some(at);
        std::mem::swap(&mut self.previous, &mut self.current);
        snapshot
    }

    #[cfg(target_os = "macos")]
    fn disk_counters(&mut self) {
        macos::disk_counters(&mut self.current.disk);
    }

    #[cfg(not(target_os = "macos"))]
    fn disk_counters(&mut self) {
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
                    self.current.disk.insert(
                        id,
                        Counters {
                            input: usage.total_read_bytes,
                            output: usage.total_written_bytes,
                        },
                    );
                }
            }
        }
    }
}
