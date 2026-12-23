use serde::{Deserialize, Serialize};
use tauri::State;

use crate::error::AppError;
use crate::platform::{open_in_file_manager, EnvironmentInfo};
use crate::settings::BackendPreference;
use crate::AppState;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    pub tagline: String,
    pub phase: String,
    pub platform: String,
    pub config_dir: String,
    pub data_dir: String,
    pub models_dir: String,
    pub database_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackendStatus {
    pub preference: BackendPreference,
    pub effective: String,
    pub cuda_available: bool,
    pub gpu_name: Option<String>,
    pub engine_ready: bool,
    pub engine_note: String,
}

#[tauri::command]
pub fn get_app_info(state: State<'_, AppState>) -> AppInfo {
    let paths = &state.paths;
    AppInfo {
        name: crate::edition::current().name.to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        tagline: "Listen locally. Transcribe instantly.".to_string(),
        phase: "Phase 6 — Product Experience & Workflow".to_string(),
        platform: std::env::consts::OS.to_string(),
        config_dir: paths.config_dir.to_string_lossy().to_string(),
        data_dir: paths.data_dir.to_string_lossy().to_string(),
        models_dir: paths.models_dir.to_string_lossy().to_string(),
        database_path: paths.database_file.to_string_lossy().to_string(),
    }
}

#[tauri::command]
pub fn get_environment(state: State<'_, AppState>) -> EnvironmentInfo {
    state.environment.clone()
}

#[tauri::command]
pub fn get_backend_status(state: State<'_, AppState>) -> BackendStatus {
    let preference = state.settings_snapshot().inference.backend;
    let cuda_available = state.environment.cuda_device_detected;
    let asr = state.asr.status();
    // Report the actually active backend once the native engine has been initialized.
    let effective = asr
        .active_backend
        .clone()
        .unwrap_or_else(|| match preference {
            BackendPreference::Cpu => "cpu".to_string(),
            BackendPreference::Cuda | BackendPreference::Auto => {
                if cuda_available {
                    "cuda".to_string()
                } else {
                    "cpu".to_string()
                }
            }
        });
    let engine_note = if let Some(note) = asr.engine_note.clone() {
        note
    } else if let Some(error) = asr.last_error.as_ref() {
        format!("{}: {}", error.code, error.message)
    } else if asr.model_ready {
        format!(
            "ASR engine loaded (NeMo-Speech.cpp {}, {} backend).",
            asr.runtime_version.as_deref().unwrap_or("unknown"),
            effective
        )
    } else {
        "ASR engine is loaded on demand from the Live Transcript test mode.".to_string()
    };
    BackendStatus {
        preference,
        effective,
        cuda_available,
        gpu_name: state.environment.gpus.first().map(|gpu| gpu.name.clone()),
        engine_ready: asr.model_ready,
        engine_note,
    }
}

#[tauri::command]
pub fn open_data_directory(state: State<'_, AppState>) -> Result<(), AppError> {
    open_in_file_manager(&state.paths.data_dir)
}
