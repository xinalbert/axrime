#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use axrime_config::{Error, Settings, SettingsStore, validate_candidate_count};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SettingsSnapshot {
    config: Settings,
    path: String,
}

#[derive(Serialize)]
struct CommandError {
    kind: &'static str,
    detail: String,
}

impl From<Error> for CommandError {
    fn from(error: Error) -> Self {
        let kind = match error {
            Error::Conflict(_) => "conflict",
            Error::CandidateCount(_) => "candidate_count",
            _ => "config",
        };
        Self {
            kind,
            detail: error.to_string(),
        }
    }
}

#[tauri::command]
fn get_config() -> Result<SettingsSnapshot, CommandError> {
    let store = SettingsStore::for_user()?;
    Ok(SettingsSnapshot {
        config: store.read()?,
        path: store.path().display().to_string(),
    })
}

#[tauri::command]
fn get_config_schema() -> serde_json::Value {
    Settings::schema().into()
}

#[tauri::command]
fn validate_config(candidate_count: usize) -> Result<(), CommandError> {
    Ok(validate_candidate_count(candidate_count)?)
}

#[tauri::command]
fn update_config(candidate_count: usize, expected_count: usize) -> Result<Settings, CommandError> {
    Ok(SettingsStore::for_user()?.set_candidate_count(candidate_count, Some(expected_count))?)
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            get_config,
            get_config_schema,
            validate_config,
            update_config
        ])
        .run(tauri::generate_context!())
        .expect("run AxRime Settings");
}
