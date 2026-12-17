use tauri::State;

use crate::translation::TranslationStatus;
use crate::AppState;

/// Current translation availability for the manual recognition language.
/// Verifies required model files (size + SHA-256) and reports native runtime
/// availability/version. Chinese passthrough needs no model or runtime; Korean
/// is explicitly unavailable. Models are initialized by the translation worker
/// when translation is enabled (and during Model Manager download/verify).
#[tauri::command]
pub fn get_translation_status(state: State<'_, AppState>) -> TranslationStatus {
    let settings = state.settings_snapshot();
    state
        .translation
        .route_status(&settings.recognition_language, settings.translation_enabled)
}
