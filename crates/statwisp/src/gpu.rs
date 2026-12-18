#[cfg(target_os = "windows")]
use nvml_wrapper::Nvml;
#[cfg(target_os = "linux")]
use singe_nvml::{library::Library as Nvml, types::InitFlags};
use statwisp_core::{Snapshot, VideoMemory};

#[cfg(target_os = "linux")]
pub(super) type Gpu = Nvml;

#[cfg(target_os = "windows")]
pub(super) enum Gpu {
    Nvml(Box<Nvml>),
    Nvapi(windows::Adapter, std::cell::OnceCell<Option<Box<Nvml>>>),
}

#[cfg(target_os = "windows")]
pub(super) fn init() -> Option<Gpu> {
    let system = winsafe::GetSystemDirectory().ok()?;
    if let Some(adapter) = windows::Adapter::open(&system) {
        return Some(Gpu::Nvapi(adapter, std::cell::OnceCell::new()));
    }
    load_nvml().map(Gpu::Nvml)
}

#[cfg(target_os = "windows")]
fn load_nvml() -> Option<Box<Nvml>> {
    let library = std::path::PathBuf::from(winsafe::GetSystemDirectory().ok()?).join("nvml.dll");
    let nvml = Nvml::builder().lib_path(library.as_os_str()).init().ok()?;
    Some(Box::new(nvml))
}

#[cfg(target_os = "linux")]
pub(super) fn init() -> Option<Gpu> {
    Nvml::create(InitFlags::empty()).ok()
}

pub(super) fn sample(gpu: &Gpu, sources: crate::Sources, snapshot: &mut Snapshot) {
    #[cfg(target_os = "windows")]
    let gpu = match gpu {
        Gpu::Nvml(nvml) => nvml,
        Gpu::Nvapi(adapter, sensors) => {
            snapshot.gpu_percent = adapter.usage();
            snapshot.vram = adapter.memory();
            if !sources.gpu_sensors() {
                return;
            }
            let Some(library) = sensors.get_or_init(load_nvml) else {
                return;
            };
            library
        }
    };
    #[cfg(target_os = "linux")]
    let device = gpu.device(0);
    #[cfg(target_os = "windows")]
    let device = gpu.device_by_index(0);
    let Ok(device) = device else { return };
    #[cfg(target_os = "windows")]
    use nvml_wrapper::enum_wrappers::device::Clock;
    #[cfg(target_os = "linux")]
    use singe_nvml::types::ClockType as Clock;
    if sources.gpu_freq {
        #[cfg(target_os = "linux")]
        let clock = device.clock(Clock::Graphics);
        #[cfg(target_os = "windows")]
        let clock = device.clock_info(Clock::Graphics);
        snapshot.gpu_sensors.frequency_mhz = clock.ok().map(|n| n as f32);
    }
    if sources.gpu_power {
        snapshot.gpu_sensors.power_w = device
            .power_usage()
            .ok()
            .map(|mw| mw as f32 / 1000.)
            .or_else(|| sampled_power(&device));
    }
    if !sources.gpu || (snapshot.gpu_percent.is_some() && snapshot.vram.is_some()) {
        return;
    }
    #[cfg(target_os = "linux")]
    let usage = device.utilization();
    #[cfg(target_os = "windows")]
    let usage = device.utilization_rates();
    if let Ok(usage) = usage {
        snapshot.gpu_percent = Some(usage.gpu as f32);
    }
    if let Ok(memory) = device.memory_info()
        && memory.total > 0
        && memory.used <= memory.total
    {
        snapshot.vram = Some(VideoMemory {
            used: memory.used,
            total: memory.total,
        });
    }
}

// Some drivers expose total power samples even when the direct query is unsupported.
fn sampled_power(
    #[cfg(target_os = "windows")] device: &nvml_wrapper::Device<'_>,
    #[cfg(target_os = "linux")] device: &singe_nvml::device::Device,
) -> Option<f32> {
    use std::time::SystemTime;

    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .ok()?
        .as_micros() as u64;
    let since = now.saturating_sub(3_000_000);
    #[cfg(target_os = "windows")]
    let samples = device
        .samples(nvml_wrapper::enum_wrappers::device::Sampling::Power, since)
        .ok()?;
    #[cfg(target_os = "linux")]
    let samples = device
        .samples(singe_nvml::types::SamplingType::TotalPower, since)
        .ok()?
        .samples;
    // The driver may publish samples in batches. Anchor the average to its newest sample.
    let latest = samples.iter().map(|s| s.timestamp).max()?;
    let mut total = 0_u64;
    let mut count = 0_u32;
    for sample in samples {
        if latest - sample.timestamp >= 1_000_000 {
            continue;
        }
        let mw = match sample.value {
            #[cfg(target_os = "windows")]
            nvml_wrapper::enums::device::SampleValue::U32(mw) => mw,
            #[cfg(target_os = "linux")]
            singe_nvml::types::FieldValue::UnsignedInt(mw) => mw,
            _ => continue,
        };
        total += u64::from(mw);
        count += 1;
    }
    (count > 0).then(|| total as f32 / count as f32 / 1000.)
}

#[cfg(target_os = "windows")]
mod windows {
    use nvapi::{PhysicalGpu, UtilizationDomain};
    use statwisp_core::VideoMemory;

    struct Session;

    impl Drop for Session {
        fn drop(&mut self) {
            let _ = nvapi::unload();
        }
    }

    pub(crate) struct Adapter {
        device: PhysicalGpu,
        _session: Session,
    }

    impl Adapter {
        pub(super) fn open(system: &str) -> Option<Self> {
            let dll = if cfg!(target_pointer_width = "64") {
                "nvapi64.dll"
            } else {
                "nvapi.dll"
            };
            // Preload the system copy before the bindings look it up by name.
            let _library = winsafe::HINSTANCE::LoadLibrary(&format!(r"{system}\{dll}")).ok()?;
            nvapi::initialize().ok()?;
            let session = Session;
            // Keep NVML's device ordering on multi-GPU systems.
            let [device] = PhysicalGpu::enumerate().ok()?.try_into().ok()?;
            let adapter = Self {
                device,
                _session: session,
            };
            adapter.usage()?;
            adapter.memory()?;
            Some(adapter)
        }

        pub(super) fn usage(&self) -> Option<f32> {
            let domains = self.device.dynamic_pstates_info().ok()?;
            Some(domains.get(&UtilizationDomain::Graphics)?.0 as f32)
        }

        pub(super) fn memory(&self) -> Option<VideoMemory> {
            let m = self.device.memory_info().ok()?;
            // Exclude memory reserved by the driver from the usage count.
            let used = m
                .dedicated_available
                .0
                .checked_sub(m.dedicated_available_current.0)?;
            let total = m.dedicated.0;
            (total > 0 && used <= total).then_some(VideoMemory {
                used: u64::from(used) << 10,
                total: u64::from(total) << 10,
            })
        }
    }
}
