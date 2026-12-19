use std::time::{Duration, Instant};

use statwisp_core::{DeviceCounters, Snapshot, rates};
#[cfg(not(target_os = "macos"))]
use sysinfo::{DiskRefreshKind, Disks};
use sysinfo::{MINIMUM_CPU_UPDATE_INTERVAL, MemoryRefreshKind, System};

#[cfg(any(target_os = "windows", target_os = "linux"))]
mod gpu;
pub mod i18n;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(target_os = "windows")]
use windows as platform;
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
    activity: bool,
    cpu_freq: bool,
    cpu_power: bool,
    gpu_freq: bool,
    gpu_power: bool,
}

impl Sources {
    fn gpu_sensors(self) -> bool {
        self.gpu_freq || self.gpu_power
    }

    fn for_metrics(metrics: &[Metric], tray: bool) -> Self {
        let detailed_tooltip = tray && cfg!(target_os = "macos");
        Self {
            cpu: tray || metrics.contains(&Metric::Cpu),
            memory: tray || metrics.contains(&Metric::Ram),
            network: tray || metrics.iter().any(|m| m.is_network()),
            disk: detailed_tooltip
                || metrics.contains(&Metric::Read)
                || metrics.contains(&Metric::Write),
            activity: detailed_tooltip || metrics.contains(&Metric::DiskActivity),
            cpu_freq: metrics.contains(&Metric::CpuFreq),
            cpu_power: metrics.contains(&Metric::CpuPower),
            gpu_freq: metrics.contains(&Metric::GpuFreq),
            gpu_power: metrics.contains(&Metric::GpuPower),
            gpu: detailed_tooltip
                || metrics.contains(&Metric::Gpu)
                || metrics.contains(&Metric::Vram),
        }
    }
}

#[derive(Default)]
struct Baseline {
    at: Option<Instant>,
    cpu: bool,
    network: DeviceCounters,
    disk: DeviceCounters<DiskId>,
    #[cfg(not(target_os = "windows"))]
    disk_times: std::collections::HashMap<DiskId, Duration>,
    #[cfg(target_os = "windows")]
    disk_total: Option<windows::DiskTotal>,
    #[cfg(not(target_os = "macos"))]
    energy_clock: Option<Duration>,
    #[cfg(not(target_os = "macos"))]
    package_joules: Option<f64>,
}

#[cfg(not(target_os = "macos"))]
fn counter_interval(
    now: Option<Duration>,
    previous: Option<Duration>,
    elapsed: Duration,
) -> Option<Duration> {
    match (now, previous) {
        (Some(now), Some(previous)) => now.checked_sub(previous).filter(|dt| !dt.is_zero()),
        (None, None) => Some(elapsed),
        _ => None,
    }
}

impl Baseline {
    #[cfg(target_os = "windows")]
    fn activity(&self, before: &Self, _elapsed: Duration) -> Option<f32> {
        self.disk_total
            .as_ref()?
            .activity(before.disk_total.as_ref()?)
    }

    #[cfg(not(target_os = "windows"))]
    fn activity(&self, before: &Self, dt: Duration) -> Option<f32> {
        let busy = self
            .disk_times
            .iter()
            .filter_map(|(disk, now)| now.checked_sub(*before.disk_times.get(disk)?))
            .max()?;
        Some((100. * busy.as_secs_f32() / dt.as_secs_f32()).min(100.))
    }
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
    hardware: platform::Hardware,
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
                hardware: platform::Hardware::default(),
                previous: Baseline::default(),
                current: Baseline::default(),
            }),
        }
    }

    pub fn sample_selected(&mut self, settings: &Settings) -> Snapshot {
        self.sample_for(
            settings,
            Sources::for_metrics(&settings.draft().metrics, false),
        )
    }

    pub fn sample(&mut self, settings: &Settings) -> Snapshot {
        self.sample_for(settings, Sources::for_metrics(&Metric::ALL, false))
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
        #[cfg(not(target_os = "windows"))]
        self.current.disk_times.clear();
        #[cfg(target_os = "windows")]
        {
            self.current.disk_total = None;
        }
        #[cfg(not(target_os = "macos"))]
        {
            self.current.package_joules = None;
            self.current.energy_clock = None;
        }
        if sources.disk || (cfg!(target_os = "macos") && sources.activity) {
            self.disk_counters();
        }
        let at = Instant::now();
        let mut snapshot = Snapshot {
            at,
            cpu_percent: None,
            memory_percent: None,
            network: None,
            disk: None,
            disk_activity: None,
            cpu_sensors: Default::default(),
            gpu_sensors: Default::default(),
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
        if (sources.gpu || sources.gpu_sensors())
            && let Some(gpu) = self.gpu.get_or_init(gpu::init)
        {
            gpu::sample(gpu, sources, &mut snapshot);
        }
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        if sources.gpu {
            self.gpu.sample(
                &mut snapshot,
                self.system.as_ref().map_or(0, System::total_memory),
            );
        }
        self.hardware
            .collect(sources, &mut self.current, &mut snapshot);
        if sources.cpu_freq
            && snapshot.cpu_sensors.frequency_mhz.is_none()
            && let Some(system) = &mut self.system
        {
            system.refresh_cpu_frequency();
            let clocks = system
                .cpus()
                .iter()
                .map(|cpu| cpu.frequency())
                .filter(|&mhz| mhz > 0);
            let count = clocks.clone().count();
            if count > 0 {
                snapshot.cpu_sensors.frequency_mhz =
                    Some(clocks.sum::<u64>() as f32 / count as f32);
            }
        }
        if let Some(dt) = elapsed {
            if sources.activity {
                snapshot.disk_activity = self.current.activity(&self.previous, dt);
            }
            #[cfg(not(target_os = "macos"))]
            if snapshot.cpu_sensors.power_w.is_none()
                && let (Some(before), Some(now)) =
                    (self.previous.package_joules, self.current.package_joules)
                && now >= before
                && let Some(dt) =
                    counter_interval(self.current.energy_clock, self.previous.energy_clock, dt)
            {
                snapshot.cpu_sensors.power_w = Some(((now - before) / dt.as_secs_f64()) as f32);
            }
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
        self.disks.collect(&mut self.current);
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
