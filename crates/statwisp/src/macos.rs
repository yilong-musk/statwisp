use std::ffi::OsString;

use iokit::{CFValue, Service};
use statwisp_core::{Counters, DeviceCounters};
#[cfg(target_arch = "aarch64")]
use statwisp_core::{Snapshot, VideoMemory};

fn counter(value: &CFValue) -> Option<u64> {
    match value {
        CFValue::Integer(n) => u64::try_from(*n).ok(),
        CFValue::UnsignedInteger(n) => Some(*n),
        _ => None,
    }
}

pub(super) fn disk_counters() -> DeviceCounters {
    let Ok(drivers) = iokit::matching_services("IOBlockStorageDriver") else {
        return DeviceCounters::new();
    };
    drivers.into_iter().filter_map(disk_counter).collect()
}

fn disk_counter(driver: Service) -> Option<(OsString, Counters)> {
    let device = driver.parent(iokit::SERVICE_PLANE).ok()??;
    if let Some(CFValue::Dictionary(protocol)) = device.property("Protocol Characteristics").ok()?
        && let Some(CFValue::String(kind)) = protocol.get("Physical Interconnect")
        && kind == "Virtual Interface"
    {
        return None;
    }
    let CFValue::Dictionary(stats) = driver.property("Statistics").ok()?? else {
        return None;
    };
    let id = driver.registry_entry_id().ok()?;
    let counters = Counters {
        input: counter(stats.get("Bytes (Read)")?)?,
        output: counter(stats.get("Bytes (Write)")?)?,
    };
    Some((id.to_string().into(), counters))
}

#[cfg(target_arch = "aarch64")]
#[derive(Default)]
pub(super) struct AppleGpu {
    device: Option<Service>,
}

#[cfg(target_arch = "aarch64")]
impl AppleGpu {
    pub fn sample(&mut self, snapshot: &mut Snapshot, physical_memory: u64) {
        if self.device.is_none() {
            self.device = iokit::matching_service("IOAccelerator").ok().flatten();
        }
        let Some(device) = &self.device else {
            return;
        };
        let Ok(Some(CFValue::Dictionary(stats))) = device.property("PerformanceStatistics") else {
            self.device = None;
            return;
        };
        snapshot.gpu_percent = stats
            .get("Device Utilization %")
            .and_then(counter)
            .filter(|&n| n <= 100)
            .map(|n| n as f32);
        snapshot.vram = stats
            .get("In use system memory")
            .and_then(counter)
            .filter(|&used| physical_memory > 0 && used <= physical_memory)
            .map(|used| VideoMemory {
                used,
                total: physical_memory,
            });
    }
}
