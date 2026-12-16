use std::path::Path;
use std::sync::atomic::Ordering;

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::asr::types::AsrStatus;
use crate::asr::worker::{ModelLoadSpec, WavJob};
use crate::audio::wav::read_mono_16k_wav;
use crate::error::AppError;
use crate::models::{model_supports_inference, PRIMARY_MODEL_ID};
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
    // Explicit ids are used by Model Manager's Load action. Capture/test paths
    // pass None and follow manual recognition-language routing: English ->
    // existing English model; the other seven languages -> Nemotron 3.5.
    let target = match model_id
        .map(str::trim)
        .filter(|id| !id.is_empty() && *id != "auto")
    {
        Some(explicit) => explicit.to_string(),
        None => crate::language::model_id_for_recognition_language(&settings.recognition_language)
            .to_string(),
    };
    let descriptor = state.models.descriptor(&target)?.clone();
    if !model_supports_inference(&target) {
        return Err(AppError::unsupported(format!(
            "Inference is not implemented for '{}' in this build.",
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
        let has_explicit = model_id.is_some();
        return Err(AppError::new(
            "model_not_installed",
            if has_explicit {
                format!(
                    "Model file not found at {}. Open Settings > Models (Model Manager) to download {}.",
                    path.display(),
                    descriptor.name
                )
            } else {
                format!(
                    "The {} model needed for recognition language '{}' is not installed (expected at {}). Open Settings > Models (Model Manager) to download it; Voxen will not fall back to another model.",
                    descriptor.name,
                    settings.recognition_language,
                    path.display()
                )
            },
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
        recognition_language: settings.recognition_language.clone(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{COMPANION_MODEL_ID, MULTILINGUAL_MODEL_ID};
    use crate::paths::AppPaths;

    #[test]
    fn selected_model_spec_routes_language_and_requires_license_and_installed_model() {
        let dir = tempfile::tempdir().expect("tempdir");
        let paths = AppPaths::from_dirs(dir.path().join("config"), dir.path().join("data"));
        let state = AppState::initialize(paths).expect("state");

        // Default recognition language is manual English -> English model;
        // license acceptance is required before the missing-file check.
        let error = selected_model_spec(&state, None).expect_err("license needed");
        assert_eq!(error.code, "license_not_accepted");
        state
            .modify_settings(|settings| {
                settings
                    .onboarding
                    .accepted_model_ids
                    .push(PRIMARY_MODEL_ID.to_string());
            })
            .expect("accept English license");
        let error = selected_model_spec(&state, None).expect_err("English model missing");
        assert_eq!(error.code, "model_not_installed");
        assert!(error.message.contains("Nemotron Speech Streaming EN 0.6B"));
        assert!(error.message.contains("Settings > Models"));

        // Manual Chinese routes to Nemotron 3.5 and has its own license gate.
        state
            .modify_settings(|settings| {
                settings.recognition_language = "zh-CN".to_string();
            })
            .expect("set zh-CN");
        let error = selected_model_spec(&state, None).expect_err("multilingual license needed");
        assert_eq!(error.code, "license_not_accepted");
        state
            .modify_settings(|settings| {
                settings
                    .onboarding
                    .accepted_model_ids
                    .push(MULTILINGUAL_MODEL_ID.to_string());
            })
            .expect("accept multilingual license");
        let error = selected_model_spec(&state, None).expect_err("multilingual model missing");
        assert_eq!(error.code, "model_not_installed");
        assert!(error.message.contains("Nemotron 3.5 ASR Streaming 0.6B"));
        assert!(error.message.contains("Settings > Models"));

        // Once the routed file exists, the spec is for Nemotron 3.5.
        let multilingual = state
            .models
            .descriptor(MULTILINGUAL_MODEL_ID)
            .expect("descriptor")
            .clone();
        std::fs::write(state.models.model_path(&multilingual), b"placeholder")
            .expect("placeholder model");
        let spec = selected_model_spec(&state, None).expect("multilingual spec");
        assert_eq!(spec.model_id, MULTILINGUAL_MODEL_ID);

        // Every non-English manual language routes to the multilingual model.
        for language in ["zh-CN", "ja", "de", "pt", "fr", "es", "ko"] {
            state
                .modify_settings(|settings| {
                    settings.recognition_language = language.to_string();
                })
                .expect("set language");
            assert_eq!(
                selected_model_spec(&state, None)
                    .expect("routed spec")
                    .model_id,
                MULTILINGUAL_MODEL_ID,
                "{language}"
            );
        }

        // Model Manager can explicitly load the English model while the
        // recognition language is zh-CN; capture routing still follows language.
        let english = state
            .models
            .descriptor(PRIMARY_MODEL_ID)
            .expect("English descriptor")
            .clone();
        std::fs::write(state.models.model_path(&english), b"placeholder")
            .expect("placeholder English model");
        let explicit =
            selected_model_spec(&state, Some(PRIMARY_MODEL_ID)).expect("explicit English load");
        assert_eq!(explicit.model_id, PRIMARY_MODEL_ID);

        let error = selected_model_spec(&state, Some(COMPANION_MODEL_ID))
            .expect_err("Parakeet inference unsupported");
        assert_eq!(error.code, "unsupported");
        drop(state);
    }
}
