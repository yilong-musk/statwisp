use std::time::{Duration, Instant};

use sysinfo::{DiskRefreshKind, Disks};

#[derive(Default)]
pub(super) struct CpuTimes {
    previous: Option<(u64, u64)>,
}

impl CpuTimes {
    pub fn new() -> Option<Self> {
        // GetSystemTimes is scoped to one processor group on large machines.
        let count = std::thread::available_parallelism().ok()?;
        (count.get() < 64).then(Self::default)
    }

    pub fn sample(&mut self) -> Option<f32> {
        let previous = self.previous.take();
        let (idle, kernel, user) = winsafe::GetSystemTimes().ok()?;
        let idle = u64::from(idle);
        let total = u64::from(kernel).checked_add(user.into())?;
        self.previous = Some((idle, total));
        let (old_idle, old_total) = previous?;
        let elapsed = total.checked_sub(old_total)?;
        let busy = elapsed.checked_sub(idle.checked_sub(old_idle)?)?;
        (elapsed > 0).then(|| 100.0 * busy as f32 / elapsed as f32)
    }
}

#[derive(Default)]
pub(super) struct VolumeList {
    drives: u32,
    scanned: Option<Instant>,
}

impl VolumeList {
    pub fn refresh(&mut self, disks: &mut Disks, refresh: DiskRefreshKind) {
        let drives = winsafe::GetLogicalDrives();
        // Folder-mounted volumes can change without changing the drive-letter mask.
        if drives == 0
            || drives != self.drives
            || self
                .scanned
                .is_none_or(|at| at.elapsed() >= Duration::from_secs(10))
        {
            disks.refresh_specifics(true, refresh);
            self.drives = drives;
            self.scanned = Some(Instant::now());
        } else {
            for disk in disks.iter_mut() {
                disk.refresh_specifics(refresh);
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Hardware {
    system: std::cell::OnceCell<Option<wmi::WMIConnection>>,
    frequency: Option<Processor>,
    monitor: Option<wmi::WMIConnection>,
    scanned: Option<Instant>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PhysicalDisk {
    name: String,
    percent_idle_time: u64,
    #[serde(rename = "Timestamp_Sys100NS")]
    timestamp: u64,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
struct EnergyMeter {
    energy: u64,
    time: u64,
}

#[derive(serde::Deserialize)]
struct Processor {
    #[serde(rename = "ProcessorFrequency")]
    base_mhz: u32,
    #[serde(rename = "PercentProcessorPerformance")]
    performance: u64,
    #[serde(rename = "PercentProcessorPerformance_Base")]
    ticks: u32,
}

impl Processor {
    fn frequency(&self, previous: &Self) -> Option<f32> {
        let ticks = self.ticks.wrapping_sub(previous.ticks);
        let performance = self.performance.checked_sub(previous.performance)?;
        let mhz = self.base_mhz as f64 * performance as f64 / (100. * f64::from(ticks));
        (mhz > 0. && mhz < 15000.).then_some(mhz as f32)
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Sensor {
    name: String,
    value: Option<f32>,
}

impl Hardware {
    pub fn collect(
        &mut self,
        sources: crate::Sources,
        baseline: &mut crate::Baseline,
        snapshot: &mut crate::Snapshot,
    ) {
        let previous = self.frequency.take();
        if !(sources.activity || sources.cpu_power || sources.cpu_freq) {
            return;
        }
        if let Some(wmi) = self.system.get_or_init(|| wmi::WMIConnection::new().ok()) {
            if sources.activity {
                collect_disks(wmi, baseline);
            }
            if sources.cpu_freq {
                let query = "SELECT ProcessorFrequency, PercentProcessorPerformance, PercentProcessorPerformance_Base \
                    FROM Win32_PerfRawData_Counters_ProcessorInformation WHERE Name = '_Total'";
                self.frequency = wmi
                    .raw_query::<Processor>(query)
                    .ok()
                    .and_then(|mut rows| rows.pop());
                if let (Some(before), Some(now)) = (previous, &self.frequency) {
                    snapshot.cpu_sensors.frequency_mhz = now.frequency(&before);
                }
            }
            if sources.cpu_power {
                let query = "SELECT Energy, Time FROM Win32_PerfRawData_PowerMeterCounter_EnergyMeter \
                    WHERE Name = 'RAPL_Package0_PKG'";
                if let Ok(rows) = wmi.raw_query::<EnergyMeter>(query)
                    && let Some(row) = rows.first()
                {
                    // Windows EMI reports accumulated energy in picowatt-hours.
                    baseline.package_joules = Some(row.energy as f64 * 3.6e-9);
                    baseline.energy_clock = Some(Duration::from_millis(row.time));
                }
            }
        }
        if !sources.cpu_power || baseline.package_joules.is_some() {
            return;
        }
        if self.monitor.is_none()
            && self
                .scanned
                .is_none_or(|last| last.elapsed() >= Duration::from_secs(30))
        {
            self.scanned = Some(Instant::now());
            self.monitor = [r"ROOT\LibreHardwareMonitor", r"ROOT\OpenHardwareMonitor"]
                .into_iter()
                .find_map(|path| wmi::WMIConnection::with_namespace_path(path).ok());
        }
        let Some(monitor) = &self.monitor else { return };
        let Ok(sensors) = monitor.raw_query::<Sensor>(
            "SELECT Name, Value FROM Sensor WHERE Parent LIKE '%cpu%' AND SensorType = 'Power'",
        ) else {
            self.monitor = None;
            return;
        };
        snapshot.cpu_sensors.power_w = sensors
            .iter()
            .find(|s| s.name.contains("Package"))
            .and_then(|s| s.value);
    }
}

fn collect_disks(wmi: &wmi::WMIConnection, baseline: &mut crate::Baseline) {
    let query = "SELECT Name, PercentIdleTime, Timestamp_Sys100NS \
        FROM Win32_PerfRawData_PerfDisk_PhysicalDisk";
    let Ok(disks) = wmi.raw_query::<PhysicalDisk>(query) else {
        return;
    };
    for disk in disks {
        if disk.name == "_Total" {
            continue;
        }
        let Some(time) = disk.timestamp.checked_mul(100) else {
            continue;
        };
        let Some(idle) = disk.percent_idle_time.checked_mul(100) else {
            continue;
        };
        baseline.disk_clock = Some(Duration::from_nanos(time));
        baseline
            .disk_times
            .insert(disk.name.into(), Duration::from_nanos(idle));
    }
}
