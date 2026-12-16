use nvml_wrapper::Nvml;
use statwisp_core::{Snapshot, VideoMemory};

#[cfg(target_os = "windows")]
pub fn init() -> Option<Nvml> {
    let root = std::env::var_os("SystemRoot")?;
    let library = std::path::PathBuf::from(root)
        .join("System32")
        .join("nvml.dll");
    Nvml::builder().lib_path(library.as_os_str()).init().ok()
}

#[cfg(target_os = "linux")]
pub fn init() -> Option<Nvml> {
    Nvml::init().ok()
}

pub fn sample(nvml: &Nvml, snapshot: &mut Snapshot) {
    let Ok(device) = nvml.device_by_index(0) else {
        return;
    };
    if let Ok(usage) = device.utilization_rates() {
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
