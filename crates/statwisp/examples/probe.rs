use std::{env, fs, process::ExitCode, thread};

use statwisp::{Sampler, settings::Settings};

fn run() -> Result<(), String> {
    let settings = match env::args_os().nth(1) {
        Some(path) => {
            Settings::parse(&fs::read_to_string(&path).map_err(|e| format!("{path:?}: {e}"))?)?
        }
        None => Settings::defaults()?,
    };
    let mut sampler = Sampler::new()?;
    sampler.sample(&settings);
    thread::sleep(settings.interval());
    let snapshot = sampler.sample(&settings);
    let percent = |v: Option<f32>| v.map_or_else(|| "--".into(), |n| format!("{n:.1}%"));
    let network = snapshot.network.map_or_else(
        || "down --  up --".into(),
        |r| {
            format!(
                "down {:.0} B/s  up {:.0} B/s",
                r.input_bytes_per_sec, r.output_bytes_per_sec
            )
        },
    );
    let disk = snapshot.disk.map_or_else(
        || "read --  write --".into(),
        |r| {
            format!(
                "read {:.0} B/s  write {:.0} B/s",
                r.input_bytes_per_sec, r.output_bytes_per_sec
            )
        },
    );
    let vram = snapshot.vram.map_or_else(
        || "--".into(),
        |m| format!("{} / {} MiB", m.used >> 20, m.total >> 20),
    );
    println!(
        "CPU {}  RAM {}  {network}  {disk}  GPU {}  VRAM {vram}",
        percent(snapshot.cpu_percent),
        percent(snapshot.memory_percent),
        percent(snapshot.gpu_percent)
    );
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
