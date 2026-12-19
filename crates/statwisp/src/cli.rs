use statwisp::{Sampler, runtime::Reading, settings::Settings, view::View};
use std::{
    env,
    io::{self, Write},
    path::Path,
    process::ExitCode,
    thread,
};

const HELP: &str = r#"Usage: statwisp-cli [--config PATH] [snapshot | watch] [--json]
       statwisp-cli [--config PATH] config path|show|check
       statwisp-cli [--config PATH] config set KEY TOML_VALUE

Without a command, print one sample. Watch prints one sample per interval.
JSON uses percentages, bytes, bytes per second, MHz and watts. Missing readings are null.
Examples:
  statwisp-cli config set sampling.interval_ms 1500
  statwisp-cli config set overlay.visible false
  statwisp-cli config set metrics '["cpu", "ram", "download"]'
Select Reload file in a running desktop menu to apply changes."#;

fn configure(path: &Path, args: &[&str]) -> Result<(), String> {
    if args == ["path"] {
        println!("{}", path.display());
        return Ok(());
    }
    let editing = matches!(args, ["set", _, _]);
    let active = Settings::read(path, editing || args == ["show"])?;
    let mut doc = toml_edit::ser::to_document(active.draft()).map_err(|e| e.to_string())?;
    match args {
        ["show"] => print!("{doc}"),
        ["check"] => println!("Valid configuration"),
        ["set", key, value] => {
            let mut field = doc.as_item_mut();
            for part in key.split('.') {
                field = field
                    .get_mut(part)
                    .ok_or_else(|| format!("Unknown key: {key}"))?;
            }
            if !field.is_value() || *key == "schema_version" {
                return Err(format!("Not an editable setting: {key}"));
            }
            let value = value
                .parse::<toml_edit::Value>()
                .map_err(|e| e.to_string())?;
            *field = toml_edit::Item::Value(value);
            Settings::parse(&doc.to_string())?
                .draft()
                .save(path, &active)?;
            println!("Saved {}", path.display());
        }
        _ => return Err(HELP.into()),
    }
    Ok(())
}

fn monitor(settings: Settings, watch: bool, json: bool) -> Result<(), String> {
    let mut sampler = Sampler::new()?;
    sampler.sample_selected(&settings);
    let mut out = io::stdout().lock();
    loop {
        thread::sleep(settings.interval());
        let s = sampler.sample_selected(&settings);
        let line = if json {
            serde_json::json!({
                "cpu_percent": s.cpu_percent, "memory_percent": s.memory_percent,
                "gpu_percent": s.gpu_percent, "vram_used_bytes": s.vram.map(|v| v.used),
                "vram_total_bytes": s.vram.map(|v| v.total),
                "disk_activity_percent": s.disk_activity,
                "download_bytes_per_sec": s.network.map(|r| r.input_bytes_per_sec),
                "upload_bytes_per_sec": s.network.map(|r| r.output_bytes_per_sec),
                "read_bytes_per_sec": s.disk.map(|r| r.input_bytes_per_sec),
                "write_bytes_per_sec": s.disk.map(|r| r.output_bytes_per_sec),
                "cpu_frequency_mhz": s.cpu_sensors.frequency_mhz,
                "cpu_power_w": s.cpu_sensors.power_w,
                "gpu_frequency_mhz": s.gpu_sensors.frequency_mhz,
                "gpu_power_w": s.gpu_sensors.power_w,
            })
            .to_string()
        } else {
            let view = View::from_reading(&Reading::Live(s));
            settings
                .draft()
                .metrics
                .iter()
                .map(|m| format!("{} {}", m.long_name(), view.meter(*m)))
                .collect::<Vec<_>>()
                .join("  ")
        };
        if let Err(error) = writeln!(out, "{line}").and_then(|_| out.flush()) {
            if error.kind() == io::ErrorKind::BrokenPipe {
                return Ok(());
            }
            return Err(error.to_string());
        }
        if !watch {
            return Ok(());
        }
    }
}

fn run() -> Result<(), String> {
    let mut args = env::args_os().skip(1).peekable();
    let explicit = args.next_if(|arg| arg == "--config").is_some();
    let path = if explicit {
        args.next().ok_or(HELP)?.into()
    } else {
        Settings::default_path()?
    };
    let args = args
        .map(|s| s.into_string().map_err(|_| HELP))
        .collect::<Result<Vec<_>, _>>()?;
    let args = args.iter().map(String::as_str).collect::<Vec<_>>();
    match args.as_slice() {
        ["--help" | "-h"] => println!("{HELP}"),
        ["--version" | "-V"] => println!("StatWisp {}", env!("CARGO_PKG_VERSION")),
        ["config", tail @ ..] => configure(&path, tail)?,
        [] | ["snapshot" | "watch" | "--json"] | ["snapshot" | "watch", "--json"] => {
            monitor(
                Settings::read(&path, !explicit)?,
                args.first() == Some(&"watch"),
                args.last() == Some(&"--json"),
            )?;
        }
        _ => return Err(HELP.into()),
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("statwisp-cli: {error}");
            ExitCode::FAILURE
        }
    }
}
