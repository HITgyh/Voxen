use std::path::Path;
use std::sync::atomic::Ordering;

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::asr::types::AsrStatus;
use crate::asr::worker::{ModelLoadSpec, WavJob};
use crate::audio::wav::read_mono_16k_wav;
use crate::error::AppError;
use crate::models::PRIMARY_MODEL_ID;
use crate::AppState;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WavTestStarted {
    pub session_id: String,
    pub stream_id: String,
    pub wav_path: String,
    pub audio_duration_ms: u64,
    pub realtime_paced: bool,
    pub model_id: String,
    pub active_backend: Option<String>,
}

pub(crate) fn selected_model_spec(
    state: &AppState,
    model_id: Option<&str>,
) -> Result<ModelLoadSpec, AppError> {
    let settings = state.settings_snapshot();
    let selection = model_id
        .map(str::to_string)
        .unwrap_or_else(|| settings.model.selection.clone());
    let target = if selection == "auto" {
        state.models.default_model_id().to_string()
    } else {
        selection
    };
    let descriptor = state.models.descriptor(&target)?.clone();
    if target != PRIMARY_MODEL_ID {
        return Err(AppError::unsupported(format!(
            "This build only implements inference for {PRIMARY_MODEL_ID}; '{}' remains registered but cannot be loaded yet.",
            descriptor.name
        )));
    }
    if descriptor.license.contains("NVIDIA Open Model License")
        && !settings.accepts_model_license(&target)
    {
        return Err(AppError::new(
            "license_not_accepted",
            format!(
                "Review and accept the {} before loading or downloading {}.",
                descriptor.license, descriptor.name
            ),
        ));
    }
    let path = state.models.model_path(&descriptor);
    if !path.is_file() {
        return Err(AppError::new(
            "model_not_installed",
            format!(
                "Model file not found at {}. Download the model from the Models section in Settings first.",
                path.display()
            ),
        ));
    }
    Ok(ModelLoadSpec {
        model_id: descriptor.id.clone(),
        path,
        expected_size: descriptor.size_bytes,
        expected_sha256: descriptor.sha256.clone(),
        filename: descriptor.filename.clone(),
    })
}

#[tauri::command]
pub fn get_asr_status(state: State<'_, AppState>) -> AsrStatus {
    let mut status = state.asr.status();
    status.backend_preference = state.settings_snapshot().inference.backend;
    status
}

#[tauri::command]
pub async fn load_asr_model(
    state: State<'_, AppState>,
    model_id: Option<String>,
) -> Result<AsrStatus, AppError> {
    let settings = state.settings_snapshot();
    let spec = selected_model_spec(&state, model_id.as_deref())?;
    let manager = state.asr.clone();
    let receiver = manager.load_model(
        spec,
        settings.inference.backend,
        settings.inference.device_index,
    )?;
    match receiver.await {
        Ok(result) => result,
        Err(_) => Err(AppError::internal(
            "ASR worker dropped the model load request unexpectedly.",
        )),
    }
}

#[tauri::command]
pub async fn unload_asr_model(state: State<'_, AppState>) -> Result<AsrStatus, AppError> {
    let manager = state.asr.clone();
    let receiver = manager.unload_model()?;
    match receiver.await {
        Ok(result) => result,
        Err(_) => Err(AppError::internal(
            "ASR worker dropped the unload request unexpectedly.",
        )),
    }
}

#[tauri::command]
pub async fn start_test_transcription(
    state: State<'_, AppState>,
    wav_path: String,
    realtime_paced: Option<bool>,
) -> Result<WavTestStarted, AppError> {
    if state.asr.is_busy() {
        return Err(AppError::new(
            "engine_busy",
            "The ASR engine is busy. Wait for the current operation to finish or stop transcription.",
        ));
    }
    let settings = state.settings_snapshot();
    let spec = selected_model_spec(&state, None)?;
    let wav = read_mono_16k_wav(Path::new(&wav_path))?;
    let audio_duration_ms = wav.duration_ms();
    let realtime_paced = realtime_paced.unwrap_or(true);
    let session_id = uuid::Uuid::new_v4().to_string();
    let stream_id = uuid::Uuid::new_v4().to_string();
    let cancel = state.asr.cancel_token();
    cancel.store(false, Ordering::SeqCst);

    let job = WavJob {
        session_id: session_id.clone(),
        stream_id: stream_id.clone(),
        wav_path: wav_path.clone(),
        samples: wav.samples,
        sample_rate: wav.sample_rate,
        model: spec,
        backend: settings.inference.backend,
        device_index: settings.inference.device_index,
        realtime_paced,
        cancel,
    };
    let manager = state.asr.clone();
    let receiver = manager.start_wav(job)?;
    match receiver.await {
        Ok(Ok(())) => {
            let status = manager.status();
            Ok(WavTestStarted {
                session_id,
                stream_id,
                wav_path,
                audio_duration_ms,
                realtime_paced,
                model_id: status
                    .model_id
                    .unwrap_or_else(|| PRIMARY_MODEL_ID.to_string()),
                active_backend: status.active_backend,
            })
        }
        Ok(Err(error)) => Err(error),
        Err(_) => Err(AppError::internal(
            "ASR worker did not acknowledge the transcription request.",
        )),
    }
}

#[tauri::command]
pub fn stop_transcription(state: State<'_, AppState>) -> bool {
    state.asr.stop_transcription()
}

#[tauri::command]
pub async fn pick_wav_file() -> Result<Option<String>, AppError> {
    let picked = tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("Select a 16 kHz mono WAV file")
            .add_filter("WAV audio", &["wav"])
            .pick_file()
    })
    .await
    .map_err(|e| AppError::internal(format!("File dialog failed: {e}")))?;
    Ok(picked.map(|path| path.to_string_lossy().to_string()))
}
