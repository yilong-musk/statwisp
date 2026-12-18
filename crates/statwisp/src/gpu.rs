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
    Nvapi(windows::Adapter),
}

#[cfg(target_os = "windows")]
pub(super) fn init() -> Option<Gpu> {
    let system = winsafe::GetSystemDirectory().ok()?;
    if let Some(adapter) = windows::Adapter::open(&system) {
        return Some(Gpu::Nvapi(adapter));
    }
    let library = std::path::PathBuf::from(system).join("nvml.dll");
    let nvml = Nvml::builder().lib_path(library.as_os_str()).init().ok()?;
    Some(Gpu::Nvml(Box::new(nvml)))
}

#[cfg(target_os = "linux")]
pub(super) fn init() -> Option<Gpu> {
    Nvml::create(InitFlags::empty()).ok()
}

pub(super) fn sample(gpu: &Gpu, snapshot: &mut Snapshot) {
    #[cfg(target_os = "windows")]
    let gpu = match gpu {
        Gpu::Nvml(nvml) => nvml,
        Gpu::Nvapi(adapter) => {
            snapshot.gpu_percent = adapter.usage();
            snapshot.vram = adapter.memory();
            return;
        }
    };
    #[cfg(target_os = "linux")]
    let device = gpu.device(0);
    #[cfg(target_os = "windows")]
    let device = gpu.device_by_index(0);
    let Ok(device) = device else { return };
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
