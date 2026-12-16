use std::sync::atomic::Ordering;

use tauri::{AppHandle, Manager, State};

use crate::audio::capture::{CaptureSnapshot, CaptureSourcesResponse};
use crate::audio::live::LiveSessionConfig;
use crate::commands::asr::selected_model_spec;
use crate::error::AppError;
use crate::platform::{local_datetime_label, now_ms};
use crate::settings::AudioMode;
use crate::storage::{NewSessionRecord, SessionStatus, DEFAULT_ENGINE_ID};
use crate::AppState;

#[tauri::command]
pub fn list_capture_sources() -> Result<CaptureSourcesResponse, AppError> {
    #[cfg(target_os = "windows")]
    {
        crate::audio::windows::enumerate_sources()
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err(AppError::unsupported(
            "Application audio capture is only implemented on Windows in Phase 3.",
        ))
    }
}

#[tauri::command]
pub fn get_capture_status(state: State<'_, AppState>) -> CaptureSnapshot {
    state.capture.snapshot()
}

/// Shared blocking start path used by the UI command, tray, and global shortcut.
/// The source must already be an explicitly confirmed application id; this
/// function never substitutes another application, system loopback, or a
/// microphone when the source is unavailable.
pub(crate) fn start_capture_blocking(
    state: &AppState,
    application_id: &str,
) -> Result<CaptureSnapshot, AppError> {
    let settings = state.settings_snapshot();
    if settings.audio.mode != AudioMode::Application {
        return Err(AppError::new(
            "unsupported_audio_mode",
            "Voxen only captures a selected application's process tree. System/device loopback and microphone capture are not used and Voxen will not fall back to them.",
        ));
    }
    let application_id = application_id.trim().to_string();
    if application_id.is_empty() {
        return Err(AppError::invalid_input(
            "Select an application source before starting capture.",
        ));
    }
    let spec = selected_model_spec(state, None)?;
    let capture = state.capture.clone();
    let asr = state.asr.clone();
    let sessions = state.sessions.clone();

    let sources = list_capture_sources()?;
    let source = sources
        .sources
        .into_iter()
        .find(|source| source.application_id == application_id)
        .ok_or_else(|| {
            AppError::new(
                "application_unavailable",
                "The selected application is no longer present in the Windows audio session list. Refresh the list and select it again; Voxen will not switch to another source.",
            )
        })?;
    if !source.capture_supported {
        return Err(AppError::new(
            "application_unavailable",
            source
                .capture_support_reason
                .clone()
                .unwrap_or_else(|| "The selected application cannot be captured.".to_string()),
        ));
    }
    if capture.is_active() {
        return Err(AppError::new(
            "capture_busy",
            "A live capture session is already active. Stop it before starting another.",
        ));
    }
    let session_id = uuid::Uuid::new_v4().to_string();
    let stream_id = uuid::Uuid::new_v4().to_string();
    let title = format!("{} — {}", source.display_name, local_datetime_label());
    let record = NewSessionRecord {
        id: session_id.clone(),
        title,
        source_application: Some(source.display_name.clone()),
        source_process_id: Some(source.process_id as i64),
        source_executable: source.executable_path.clone(),
        model_id: Some(spec.model_id.clone()),
        recognition_language: Some(settings.recognition_language.clone()),
        engine_id: DEFAULT_ENGINE_ID.to_string(),
        started_at: now_ms() as i64,
    };
    sessions.create_session(record)?;
    asr.cancel_token().store(false, Ordering::SeqCst);
    match capture.start(LiveSessionConfig {
        session_id: session_id.clone(),
        stream_id,
        source,
        model: spec,
        recognition_language: settings.recognition_language.clone(),
        backend: settings.inference.backend,
        device_index: settings.inference.device_index,
        vad: settings.audio.vad.clone(),
    }) {
        Ok(snapshot) => Ok(snapshot),
        Err(error) => {
            let _ = sessions.finalize_session(&session_id, SessionStatus::Failed, now_ms() as i64);
            Err(error)
        }
    }
}

#[tauri::command]
pub async fn start_capture(
    app: AppHandle,
    application_id: String,
) -> Result<CaptureSnapshot, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        start_capture_blocking(&state, &application_id)
    })
    .await
    .map_err(|error| AppError::internal(format!("Capture start task failed: {error}")))?
}

#[tauri::command]
pub fn stop_capture(state: State<'_, AppState>) -> bool {
    state.capture.stop()
}

#[tauri::command]
pub fn get_active_session(state: State<'_, AppState>) -> Option<crate::sessions::SessionEvent> {
    state.sessions.get_active_session()
}
