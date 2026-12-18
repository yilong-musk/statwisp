use std::time::Instant;

use statwisp_core::{DeviceCounters, Snapshot, rates};
#[cfg(not(target_os = "macos"))]
use sysinfo::{DiskRefreshKind, Disks};
use sysinfo::{MINIMUM_CPU_UPDATE_INTERVAL, MemoryRefreshKind, System};

#[cfg(any(target_os = "windows", target_os = "linux"))]
mod gpu;
#[cfg(target_os = "macos")]
mod macos;
mod network;
pub mod runtime;
pub mod settings;
pub mod view;
#[cfg(target_os = "windows")]
mod windows;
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
    networks: Option<network::Networks>,
    #[cfg(target_os = "macos")]
    disks: macos::Disks,
    #[cfg(not(target_os = "macos"))]
    disks: Option<Disks>,
    #[cfg(target_os = "windows")]
    volumes: windows::VolumeList,
    #[cfg(target_os = "windows")]
    cpu_times: Option<windows::CpuTimes>,
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    gpu: std::cell::OnceCell<Option<gpu::Gpu>>,
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    gpu: macos::AppleGpu,
    previous: Baseline,
    current: Baseline,
}

impl Sampler {
    pub fn new() -> Result<Self, String> {
        let system = System::new();
        let networks = network::Networks::new();
        match (system, networks) {
            (Err(cpu), Err(net)) => Err(format!("System source: {cpu}. Network source: {net}")),
            (system, networks) => Ok(Self {
                system: system.ok(),
                networks: networks.ok(),
                #[cfg(target_os = "macos")]
                disks: macos::Disks::default(),
                #[cfg(not(target_os = "macos"))]
                disks: Disks::new().ok(),
                #[cfg(target_os = "windows")]
                volumes: windows::VolumeList::default(),
                #[cfg(target_os = "windows")]
                cpu_times: windows::CpuTimes::new(),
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

    fn cpu_usage(&mut self) -> Option<f32> {
        #[cfg(target_os = "windows")]
        if let Some(times) = &mut self.cpu_times {
            return times.sample();
        }
        let system = self.system.as_mut()?;
        system.refresh_cpu_usage();
        let cpu = system.global_cpu_usage();
        (!system.cpus().is_empty() && cpu.is_finite()).then(|| cpu.clamp(0.0, 100.0))
    }

    fn sample_for(&mut self, settings: &Settings, sources: Sources) -> Snapshot {
        let cpu = if sources.cpu { self.cpu_usage() } else { None };
        if let Some(system) = &mut self.system
            && (sources.memory || (cfg!(target_os = "macos") && sources.gpu))
        {
            system.refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram());
        }
        self.current.cpu = sources.cpu;
        self.current.network.clear();
        if sources.network {
            network::collect(
                self.networks.as_mut(),
                settings.interfaces(),
                &mut self.current.network,
            );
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
            if self.previous.cpu {
                snapshot.cpu_percent = cpu;
            }
            snapshot.network = rates(&self.previous.network, &self.current.network, dt);
            snapshot.disk = rates(&self.previous.disk, &self.current.disk, dt);
        }
        self.current.at = Some(at);
        std::mem::swap(&mut self.previous, &mut self.current);
        snapshot
    }

    #[cfg(target_os = "macos")]
    fn disk_counters(&mut self) {
        self.disks.collect(&mut self.current.disk);
    }

    #[cfg(not(target_os = "macos"))]
    fn disk_counters(&mut self) {
        if let Some(disks) = &mut self.disks {
            let refresh = DiskRefreshKind::nothing().with_io_usage();
            #[cfg(target_os = "windows")]
            self.volumes.refresh(disks, refresh);
            #[cfg(not(target_os = "windows"))]
            disks.refresh_specifics(true, refresh);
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
                        statwisp_core::Counters {
                            input: usage.total_read_bytes,
                            output: usage.total_written_bytes,
                        },
                    );
                }
            }
        }
    }
}
