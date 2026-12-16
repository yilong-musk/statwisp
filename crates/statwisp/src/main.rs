#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod desktop;

use std::{env, path::PathBuf, process::ExitCode};

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let path = args.next();
    if args.next().is_some() {
        eprintln!("Usage: statwisp [CONFIG]");
        return ExitCode::FAILURE;
    }
    if path.as_deref().is_some_and(|p| p == "--help" || p == "-h") {
        println!("Usage: statwisp [CONFIG]");
        return ExitCode::SUCCESS;
    }
    match desktop::run(path.map(PathBuf::from)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("StatWisp: {error}");
            ExitCode::FAILURE
        }
    }
}
