use std::{
    collections::HashMap,
    ffi::OsString,
    hash::Hash,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug)]
pub struct Snapshot {
    pub at: Instant,
    pub cpu_percent: Option<f32>,
    pub memory_percent: Option<f32>,
    pub network: Option<Rates>,
    pub disk: Option<Rates>,
    pub disk_activity: Option<f32>,
    pub cpu_sensors: Sensors,
    pub gpu_sensors: Sensors,
    pub gpu_percent: Option<f32>,
    pub vram: Option<VideoMemory>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Sensors {
    pub frequency_mhz: Option<f32>,
    pub power_w: Option<f32>,
}

#[derive(Clone, Copy, Debug)]
pub struct VideoMemory {
    pub used: u64,
    pub total: u64,
}

impl VideoMemory {
    pub fn percent(self) -> f32 {
        100. * self.used as f32 / self.total as f32
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rates {
    pub input_bytes_per_sec: f64,
    pub output_bytes_per_sec: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Counters {
    pub input: u64,
    pub output: u64,
}

pub type DeviceCounters<K = OsString> = HashMap<K, Counters>;

pub fn rates<K: Eq + Hash>(
    previous: &DeviceCounters<K>,
    current: &DeviceCounters<K>,
    elapsed: Duration,
) -> Option<Rates> {
    if elapsed.is_zero() || current.is_empty() || current.len() != previous.len() {
        return None;
    }
    let mut input = 0.0;
    let mut output = 0.0;
    for (name, now) in current {
        let before = previous.get(name)?;
        input += now.input.checked_sub(before.input)? as f64;
        output += now.output.checked_sub(before.output)? as f64;
    }
    Some(Rates {
        input_bytes_per_sec: input / elapsed.as_secs_f64(),
        output_bytes_per_sec: output / elapsed.as_secs_f64(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(name: &str, bytes: u64) -> DeviceCounters {
        DeviceCounters::from([(
            name.into(),
            Counters {
                input: bytes,
                output: 42,
            },
        )])
    }

    #[test]
    fn measures_real_elapsed_time_and_distinguishes_idle_from_reset() {
        let dt = Duration::from_millis(1500);
        let a = sample("a", 100);
        let b = sample("a", 160);
        assert_eq!(
            rates(&a, &b, dt),
            Some(Rates {
                input_bytes_per_sec: 40.0,
                output_bytes_per_sec: 0.0
            })
        );
        assert_eq!(rates(&b, &a, dt), None);
        assert_eq!(rates(&a, &sample("b", 170), dt), None);
    }
}
