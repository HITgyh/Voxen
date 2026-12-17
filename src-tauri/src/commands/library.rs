use tauri::State;

use crate::error::AppError;
use crate::export::{self, ExportFormat, ExportOptions, ExportReceipt};
use crate::storage::{HistoryPageResult, HistoryQuery, SessionDetail};
use crate::AppState;

fn correction_enabled(state: &AppState) -> bool {
    state.settings_snapshot().vocabulary.correction_enabled
}

fn detail_for_ui(state: &AppState, session_id: &str) -> Result<SessionDetail, AppError> {
    let db = state.storage.lock().unwrap_or_else(|e| e.into_inner());
    db.get_session_detail_with_options(session_id, correction_enabled(state), false)
}

#[tauri::command]
pub fn list_history_sessions(
    state: State<'_, AppState>,
    query: Option<HistoryQuery>,
) -> Result<HistoryPageResult, AppError> {
    let mut query = query.unwrap_or_default();
    if let (Some(from), Some(to)) = (query.date_from_ms, query.date_to_ms) {
        if from > to {
            return Err(AppError::invalid_input(
                "The start of the date filter must not be after its end.",
            ));
        }
    }
    for field in [
        query.search.as_mut(),
        query.application.as_mut(),
        query.tag.as_mut(),
        query.model.as_mut(),
    ]
    .into_iter()
    .flatten()
    {
        *field = field.trim().to_string();
    }
    if query.search.as_deref() == Some("") {
        query.search = None;
    }
    if query.application.as_deref() == Some("") {
        query.application = None;
    }
    if query.tag.as_deref() == Some("") {
        query.tag = None;
    }
    if query.model.as_deref() == Some("") {
        query.model = None;
    }
    let db = state.storage.lock().unwrap_or_else(|e| e.into_inner());
    db.list_sessions_filtered(query)
}

#[tauri::command]
pub fn get_session_detail(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<SessionDetail, AppError> {
    detail_for_ui(&state, &session_id)
}

#[tauri::command]
pub fn delete_session(state: State<'_, AppState>, session_id: String) -> Result<bool, AppError> {
    if state.sessions.is_active_session(&session_id) {
        return Err(AppError::new(
            "session_active",
            "This session is currently recording. Stop capture before deleting it.",
        ));
    }
    let db = state.storage.lock().unwrap_or_else(|e| e.into_inner());
    db.delete_session(&session_id)
}

#[tauri::command]
pub fn update_session_details(
    state: State<'_, AppState>,
    session_id: String,
    title: String,
    description: Option<String>,
) -> Result<SessionDetail, AppError> {
    {
        let db = state.storage.lock().unwrap_or_else(|e| e.into_inner());
        db.update_session_details(&session_id, &title, description.as_deref())?;
    }
    detail_for_ui(&state, &session_id)
}

#[tauri::command]
pub fn add_session_tag(
    state: State<'_, AppState>,
    session_id: String,
    tag: String,
) -> Result<SessionDetail, AppError> {
    {
        let db = state.storage.lock().unwrap_or_else(|e| e.into_inner());
        db.add_session_tag(&session_id, &tag)?;
    }
    detail_for_ui(&state, &session_id)
}

#[tauri::command]
pub fn remove_session_tag(
    state: State<'_, AppState>,
    session_id: String,
    tag: String,
) -> Result<SessionDetail, AppError> {
    {
        let db = state.storage.lock().unwrap_or_else(|e| e.into_inner());
        db.remove_session_tag(&session_id, &tag)?;
    }
    detail_for_ui(&state, &session_id)
}

/// Store a manual segment edit, or restore the original when `edited_text` is
/// null/blank. Raw text, corrected text and word timestamps are untouched.
#[tauri::command]
pub fn set_segment_edited_text(
    state: State<'_, AppState>,
    segment_id: String,
    edited_text: Option<String>,
) -> Result<SessionDetail, AppError> {
    let session_id = {
        let db = state.storage.lock().unwrap_or_else(|e| e.into_inner());
        db.set_segment_edited_text(&segment_id, edited_text.as_deref())?
    };
    detail_for_ui(&state, &session_id)
}

#[tauri::command]
pub async fn export_session(
    state: State<'_, AppState>,
    session_id: String,
    format: ExportFormat,
    content: Option<crate::settings::TranslationDisplayMode>,
    include_metadata: Option<bool>,
    include_timestamps: Option<bool>,
    use_original: Option<bool>,
) -> Result<Option<ExportReceipt>, AppError> {
    let use_original = use_original.unwrap_or(false);
    let correction = correction_enabled(&state) && !use_original;
    let mut detail = {
        let db = state.storage.lock().unwrap_or_else(|e| e.into_inner());
        db.get_session_detail_with_options(&session_id, correction, use_original)?
    };
    let options = ExportOptions {
        include_metadata: include_metadata.unwrap_or(true),
        include_timestamps: include_timestamps.unwrap_or(true),
        include_translation: export::select_export_content(
            &mut detail,
            content.unwrap_or(crate::settings::TranslationDisplayMode::Original),
        ),
    };
    let default_name = export::suggested_filename(&detail, format);
    let filter_name = format.dialog_filter();
    let extension = format.extension();
    let result =
        tauri::async_runtime::spawn_blocking(move || -> Result<Option<ExportReceipt>, AppError> {
            let picked = rfd::FileDialog::new()
                .set_title("Export transcript")
                .set_file_name(&default_name)
                .add_filter(filter_name, &[extension])
                .save_file();
            let Some(path) = picked else {
                return Ok(None);
            };
            export::export_to_path(&detail, format, &options, &path).map(Some)
        })
        .await
        .map_err(|error| AppError::internal(format!("Export task failed: {error}")))?;
    result
}

#[tauri::command]
pub fn copy_to_clipboard(text: String) -> Result<(), AppError> {
    crate::platform::copy_text_to_clipboard(&text)
}
