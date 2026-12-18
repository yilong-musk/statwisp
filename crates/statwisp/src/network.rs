use std::ffi::OsStr;

use statwisp_core::{Counters, DeviceCounters};
#[cfg(not(target_os = "windows"))]
pub(super) use sysinfo::Networks;

#[cfg(target_os = "windows")]
pub(super) struct Networks {
    adapters: interface_counters::Networks,
    scanned: Option<std::time::Instant>,
}

#[cfg(target_os = "windows")]
impl Networks {
    pub(super) fn new() -> Result<Self, std::convert::Infallible> {
        Ok(Self {
            adapters: interface_counters::Networks::new(),
            scanned: None,
        })
    }

    fn sample(&mut self) -> &interface_counters::Networks {
        use std::time::{Duration, Instant};
        if self
            .scanned
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(10))
        {
            self.adapters = interface_counters::Networks::new_with_refreshed_list();
            self.scanned = Some(Instant::now());
        } else {
            self.adapters.refresh();
        }
        &self.adapters
    }
}

pub(super) fn collect(
    networks: Option<&mut Networks>,
    selected: &[String],
    counters: &mut DeviceCounters,
) {
    #[cfg(target_os = "macos")]
    {
        if crate::macos::network_counters(selected, counters).is_some() {
            return;
        }
        counters.clear();
    }
    #[cfg(target_os = "linux")]
    if let Ok(data) = std::fs::read_to_string("/proc/net/dev") {
        if parse_dev(&data, selected, counters).is_some() {
            return;
        }
        counters.clear();
    }

    if let Some(networks) = networks {
        #[cfg(not(target_os = "windows"))]
        networks.refresh(true);
        #[cfg(target_os = "windows")]
        let networks = networks.sample();
        for (name, data) in networks.iter() {
            if selected.is_empty() || selected.iter().any(|s| OsStr::new(s) == OsStr::new(name)) {
                counters.insert(
                    name.into(),
                    Counters {
                        input: data.total_received(),
                        output: data.total_transmitted(),
                    },
                );
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn parse_dev(data: &str, selected: &[String], counters: &mut DeviceCounters) -> Option<()> {
    let mut lines = data.lines();
    lines.next()?;
    lines.next()?;
    for line in lines {
        let (name, stats) = line.rsplit_once(':')?;
        let name = name.trim_ascii_start();
        if !selected.is_empty() && !selected.iter().any(|s| s == name) {
            continue;
        }
        // Receive and transmit each occupy eight columns, starting with bytes.
        let mut fields = stats.split_ascii_whitespace();
        let input = fields.next()?.parse().ok()?;
        let output = fields.nth(7)?.parse().ok()?;
        counters.insert(name.into(), Counters { input, output });
    }
    Some(())
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn selects_exact_interfaces_and_reads_both_byte_columns() {
        let data = "Inter-| Receive | Transmit\n face |bytes ...\n\
                    eth0: 90 1 2 3 4 5 6 7 80 9 10 11 12 13 14 15\n  eth0.1:4294967297 1 2 3 4 5 6 7 0 9 10 11 12 13 14 15\n";
        let mut counters = DeviceCounters::new();
        parse_dev(data, &["eth0.1".into()], &mut counters).expect("valid counters");
        assert_eq!(counters.len(), 1);
        let selected = counters[OsStr::new("eth0.1")];
        assert_eq!((selected.input, selected.output), (4_294_967_297, 0));
        assert!(parse_dev("a\nb\neth0: 1 2 3", &[], &mut counters).is_none());
    }
}
