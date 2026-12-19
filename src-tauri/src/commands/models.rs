use std::fs;

use tauri::State;

use crate::error::AppError;
use crate::models::download::{partial_path, ModelDownloadEvent};
use crate::models::verify::{verify_model_file, ModelVerification};
use crate::models::{
    verify_translation_model, ModelDescriptor, ModelInstallState, ModelKind, ModelsResponse,
};
use crate::platform::{now_ms, open_url};
use crate::settings::AppSettings;
use crate::AppState;

const NVIDIA_LICENSE_MARKER: &str = "NVIDIA Open Model License";

fn require_license_accepted(
    state: &AppState,
    descriptor: &ModelDescriptor,
) -> Result<(), AppError> {
    if descriptor.license.contains(NVIDIA_LICENSE_MARKER)
        && !state
            .settings_snapshot()
            .accepts_model_license(&descriptor.id)
    {
        return Err(AppError::new(
            "license_not_accepted",
            format!(
                "Review and accept the {} before downloading {}.",
                descriptor.license, descriptor.name
            ),
        ));
    }
    Ok(())
}

#[tauri::command]
pub fn list_models(state: State<'_, AppState>) -> ModelsResponse {
    state.models.response()
}

#[tauri::command]
pub fn accept_model_license(
    state: State<'_, AppState>,
    model_id: String,
) -> Result<AppSettings, AppError> {
    let _descriptor = state.models.descriptor(&model_id)?.clone();
    let model_id_clone = model_id.clone();
    let settings = state.modify_settings(move |settings| {
        if !settings
            .onboarding
            .accepted_model_ids
            .iter()
            .any(|id| id == &model_id_clone)
        {
            settings
                .onboarding
                .accepted_model_ids
                .push(model_id_clone.clone());
        }
        if model_id_clone == crate::models::PRIMARY_MODEL_ID {
            settings.onboarding.model_notice_accepted = true;
        }
        settings.onboarding.model_notice_accepted_at_ms = Some(now_ms() as i64);
    })?;
    Ok(settings)
}

#[tauri::command]
pub fn download_model(
    state: State<'_, AppState>,
    model_id: String,
) -> Result<ModelDownloadEvent, AppError> {
    let descriptor = state.models.descriptor(&model_id)?.clone();
    require_license_accepted(&state, &descriptor)?;
    if descriptor.license.contains(NVIDIA_LICENSE_MARKER)
        && !state
            .settings_snapshot()
            .accepts_model_license(&descriptor.id)
    {
        return Err(AppError::new(
            "license_not_accepted",
            "Accept the NVIDIA Open Model License before downloading.",
        ));
    }
    let dest = state.models.model_path(&descriptor);
    if descriptor.kind == ModelKind::Translation {
        state.models.mark_integrity_state(&descriptor.id, None);
        let info = state.models.get(&descriptor.id)?;
        if info.installed {
            return Err(AppError::new(
                "model_already_installed",
                "The translation model directory is already present. Use Verify to check its files, or Remove it before downloading again.",
            ));
        }
    } else if let Ok(meta) = fs::metadata(&dest) {
        if meta.is_file() && meta.len() == descriptor.size_bytes {
            return Err(AppError::new(
                "model_already_installed",
                "The model file is already present. Use Verify to check its checksum, or Remove it before downloading again.",
            ));
        }
    }
    state.model_downloads.start(&descriptor, dest)
}

#[tauri::command]
pub fn cancel_model_download(state: State<'_, AppState>, model_id: Option<String>) -> bool {
    state.model_downloads.cancel(model_id.as_deref())
}

#[tauri::command]
pub fn get_model_download_status(
    state: State<'_, AppState>,
    model_id: String,
) -> Option<ModelDownloadEvent> {
    state.model_downloads.last_event(&model_id)
}

#[tauri::command]
pub async fn verify_model(
    state: State<'_, AppState>,
    model_id: String,
) -> Result<ModelVerification, AppError> {
    let descriptor = state.models.descriptor(&model_id)?.clone();
    let path = state.models.model_path(&descriptor);
    let _lease = crate::models::lease::acquire(&path, false)?;
    if descriptor.kind == ModelKind::Translation {
        let paths = state.paths.clone();
        let directory_exists = path.is_dir();
        let verification = tauri::async_runtime::spawn_blocking(move || {
            let result = verify_translation_model(&descriptor, &path);
            if !result.valid {
                return result;
            }
            let Some(spec) = crate::translation::routes::model_load_spec(&descriptor.id) else {
                return ModelVerification {
                    valid: false,
                    expected_size_bytes: descriptor.size_bytes,
                    actual_size_bytes: result.actual_size_bytes,
                    expected_sha256: descriptor.sha256.clone(),
                    actual_sha256: result.actual_sha256.clone(),
                    message: format!(
                        "No native load configuration exists for {}.",
                        descriptor.id
                    ),
                };
            };
            match crate::translation::native::verify_model_initializes(&paths, &path, &spec) {
                Ok(()) => result,
                Err(error) => ModelVerification {
                    valid: false,
                    expected_size_bytes: descriptor.size_bytes,
                    actual_size_bytes: result.actual_size_bytes,
                    expected_sha256: descriptor.sha256.clone(),
                    actual_sha256: result.actual_sha256.clone(),
                    message: format!(
                        "Model files passed SHA-256 verification, but native tokenizer/model initialization failed: {}",
                        error.message
                    ),
                },
            }
        })
        .await
        .map_err(|e| AppError::internal(format!("Model verification task failed: {e}")))?;
        state.models.mark_integrity_state(
            &model_id,
            if verification.valid || !directory_exists {
                None
            } else {
                Some(ModelInstallState::Corrupt)
            },
        );
        return Ok(verification);
    }
    let expected_size = descriptor.size_bytes;
    let expected_sha256 = descriptor.sha256.clone();
    tauri::async_runtime::spawn_blocking(move || {
        verify_model_file(&path, expected_size, &expected_sha256)
    })
    .await
    .map_err(|e| AppError::internal(format!("Model verification task failed: {e}")))
}

#[tauri::command]
pub fn remove_model(
    state: State<'_, AppState>,
    model_id: String,
) -> Result<ModelsResponse, AppError> {
    let descriptor = state.models.descriptor(&model_id)?.clone();
    if state.asr.is_busy() {
        return Err(AppError::new(
            "engine_busy",
            "Stop transcription before removing a model file.",
        ));
    }
    let asr_status = state.asr.status();
    if asr_status.model_id.as_deref() == Some(model_id.as_str()) {
        return Err(AppError::new(
            "model_in_use",
            "Unload the ASR model before removing it.",
        ));
    }
    if let Some(active) = state.model_downloads.active_model() {
        if active == model_id {
            return Err(AppError::new(
                "download_in_progress",
                "Cancel the active download before removing the model file.",
            ));
        }
    }
    let path = state.models.model_path(&descriptor);
    if descriptor.kind == ModelKind::Translation {
        state.translation.unload_models()?;
    }
    let _lease = crate::models::lease::acquire(&path, true)?;
    if descriptor.kind == ModelKind::Translation {
        if let Err(error) = fs::remove_dir_all(&path) {
            if error.kind() != std::io::ErrorKind::NotFound {
                return Err(AppError::io(
                    "Failed to remove translation model directory",
                    error,
                ));
            }
        }
        let staging = partial_path(&path);
        let _ = fs::remove_dir_all(&staging);
        state.models.mark_integrity_state(&model_id, None);
    } else {
        if let Err(error) = fs::remove_file(&path) {
            if error.kind() != std::io::ErrorKind::NotFound {
                return Err(AppError::io("Failed to remove model file", error));
            }
        }
        let tmp = partial_path(&path);
        let _ = fs::remove_file(tmp);
    }
    let info = state.models.get(&model_id)?;
    if info.status == ModelInstallState::Installed {
        return Err(AppError::internal(
            "Model file still appears installed after removal.",
        ));
    }
    Ok(state.models.response())
}

#[tauri::command]
pub fn open_model_license(state: State<'_, AppState>, model_id: String) -> Result<(), AppError> {
    let descriptor = state.models.descriptor(&model_id)?;
    open_url(&descriptor.license_url)
}
