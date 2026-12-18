use crate::{Baseline, Snapshot, Sources};
use iokit::{CFValue, Service};
#[cfg(target_arch = "aarch64")]
use statwisp_core::VideoMemory;
use statwisp_core::{Counters, DeviceCounters};
use std::time::{Duration, Instant};

pub(super) fn network_counters(selected: &[String], counters: &mut DeviceCounters) -> Option<()> {
    use libc::{
        CTL_NET, IFDATA_GENERAL, IFMIB_IFALLDATA, IFNAMSIZ, NETLINK_GENERIC, PF_LINK, ifmibdata,
    };
    use std::{ffi::OsStr, mem::offset_of, os::unix::ffi::OsStrExt};
    use sysctl::{Ctl, CtlValue, Sysctl};

    let table = Ctl::Oid(vec![
        CTL_NET,
        PF_LINK,
        NETLINK_GENERIC,
        IFMIB_IFALLDATA,
        0,
        IFDATA_GENERAL,
    ]);
    let (CtlValue::Node(bytes) | CtlValue::Struct(bytes)) = table.value().ok()? else {
        return None;
    };
    let (rows, remainder) = bytes.as_chunks::<{ size_of::<ifmibdata>() }>();
    if rows.is_empty() || !remainder.is_empty() {
        return None;
    }
    for row in rows {
        let end = row[..IFNAMSIZ].iter().position(|&b| b == 0)?;
        let name = OsStr::from_bytes(&row[..end]);
        if name.is_empty() {
            return None;
        }
        if !selected.is_empty() && !selected.iter().any(|s| OsStr::new(s) == name) {
            continue;
        }
        // The packed Darwin records can have unaligned 64-bit counters.
        let read = |offset: usize| {
            Some(u64::from_ne_bytes(
                row.get(offset..offset + 8)?.try_into().ok()?,
            ))
        };
        let values = Counters {
            input: read(offset_of!(ifmibdata, ifmd_data.ifi_ibytes))?,
            output: read(offset_of!(ifmibdata, ifmd_data.ifi_obytes))?,
        };
        if counters.insert(name.to_owned(), values).is_some() {
            return None;
        }
    }
    Some(())
}

fn counter(value: &CFValue) -> Option<u64> {
    match value {
        CFValue::Integer(n) => u64::try_from(*n).ok(),
        CFValue::UnsignedInteger(n) => Some(*n),
        _ => None,
    }
}

#[derive(Default)]
pub(super) struct Disks {
    drivers: Vec<(u64, Service)>,
    scanned: Option<Instant>,
}

impl Disks {
    pub fn collect(&mut self, baseline: &mut Baseline) {
        if self
            .scanned
            .is_none_or(|at| at.elapsed() >= Duration::from_secs(10))
        {
            let Ok(drivers) = iokit::matching_services("IOBlockStorageDriver") else {
                return;
            };
            self.drivers = drivers.into_iter().filter_map(physical_disk).collect();
            self.scanned = Some(Instant::now());
        }
        for (id, driver) in &self.drivers {
            if let Some((counters, busy)) = disk_counter(driver) {
                baseline.disk.insert(*id, counters);
                if let Some(ns) = busy {
                    baseline.disk_times.insert(*id, Duration::from_nanos(ns));
                }
            } else {
                self.scanned = None;
            }
        }
    }
}

fn physical_disk(driver: Service) -> Option<(u64, Service)> {
    let device = driver.parent(iokit::SERVICE_PLANE).ok()??;
    if let Some(CFValue::Dictionary(protocol)) = device.property("Protocol Characteristics").ok()?
        && let Some(CFValue::String(kind)) = protocol.get("Physical Interconnect")
        && kind == "Virtual Interface"
    {
        return None;
    }
    Some((driver.registry_entry_id().ok()?, driver))
}

fn disk_counter(driver: &Service) -> Option<(Counters, Option<u64>)> {
    if !driver.in_plane(iokit::SERVICE_PLANE).ok()? {
        return None;
    }
    let CFValue::Dictionary(stats) = driver.property("Statistics").ok()?? else {
        return None;
    };
    let busy = stats
        .get("Total Time (Read)")
        .and_then(counter)
        .and_then(|read| read.checked_add(counter(stats.get("Total Time (Write)")?)?));
    Some((
        Counters {
            input: counter(stats.get("Bytes (Read)")?)?,
            output: counter(stats.get("Bytes (Write)")?)?,
        },
        busy,
    ))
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

#[derive(Default)]
pub(super) struct Hardware {
    #[cfg(target_arch = "aarch64")]
    sampler: std::cell::OnceCell<Option<Box<macmon::Sampler>>>,
}

impl Hardware {
    pub fn collect(&mut self, sources: Sources, _: &mut Baseline, snapshot: &mut Snapshot) {
        if !(sources.cpu_freq || sources.cpu_power || sources.gpu_sensors()) {
            return;
        }
        #[cfg(not(target_arch = "aarch64"))]
        let _ = snapshot;
        #[cfg(target_arch = "aarch64")]
        {
            self.sampler
                .get_or_init(|| macmon::Sampler::new().ok().map(Box::new));
            let Some(Some(sampler)) = self.sampler.get_mut() else {
                return;
            };
            let Ok(metrics) = sampler.get_metrics_now() else {
                return;
            };
            if sources.cpu_power {
                snapshot.cpu_sensors.power_w = Some(metrics.cpu_power);
            }
            if sources.cpu_freq {
                let cores = metrics
                    .cpu_tiers
                    .iter()
                    .map(|tier| tier.cores.len())
                    .sum::<usize>();
                if cores > 0 {
                    let sum = metrics
                        .cpu_tiers
                        .iter()
                        .map(|tier| tier.freq_mhz as usize * tier.cores.len())
                        .sum::<usize>();
                    snapshot.cpu_sensors.frequency_mhz = Some(sum as f32 / cores as f32);
                }
            }
            if sources.gpu_freq {
                snapshot.gpu_sensors.frequency_mhz = Some(metrics.gpu_freq_mhz as f32);
            }
            if sources.gpu_power {
                snapshot.gpu_sensors.power_w = Some(metrics.gpu_power);
            }
        }
    }
}
