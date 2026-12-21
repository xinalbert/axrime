use std::env;
use std::error::Error;
use std::path::PathBuf;
use std::process::ExitCode;

use axrime_config::SettingsStore;

fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let assets = match args.as_slice() {
        [] => env::current_exe()?.with_file_name("settings"),
        [flag, path] if flag == "--assets" => PathBuf::from(path),
        _ => return Err("usage: axrime-settings [--assets DIST_DIR]".into()),
    };
    Ok(axrime_settings::open_browser(
        SettingsStore::for_user()?,
        &assets,
    )?)
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("axrime-settings: {error}");
            ExitCode::FAILURE
        }
    }
}
