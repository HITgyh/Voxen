use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use crate::error::AppError;
use crate::export;
use crate::vocabulary::{
    export_csv, export_json, parse_import, VocabularyEntry, VocabularyImportSummary,
    VocabularyInput, VocabularyListResult, VocabularyQuery,
};
use crate::AppState;

const MAX_IMPORT_BYTES: u64 = 5 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VocabularyExportReceipt {
    pub path: String,
    pub format: String,
    pub bytes_written: u64,
    pub count: usize,
}

#[tauri::command]
pub fn list_vocabulary(
    state: State<'_, AppState>,
    query: Option<VocabularyQuery>,
) -> Result<VocabularyListResult, AppError> {
    let db = state.storage.lock().unwrap_or_else(|e| e.into_inner());
    db.list_vocabulary(query.unwrap_or_default())
}

#[tauri::command]
pub fn create_vocabulary_entry(
    state: State<'_, AppState>,
    input: VocabularyInput,
) -> Result<VocabularyEntry, AppError> {
    let entry = {
        let db = state.storage.lock().unwrap_or_else(|e| e.into_inner());
        db.create_vocabulary_entry(input)?
    };
    state.refresh_vocabulary_runtime();
    Ok(entry)
}

#[tauri::command]
pub fn update_vocabulary_entry(
    state: State<'_, AppState>,
    id: String,
    input: VocabularyInput,
) -> Result<VocabularyEntry, AppError> {
    let entry = {
        let db = state.storage.lock().unwrap_or_else(|e| e.into_inner());
        db.update_vocabulary_entry(&id, input)?
    };
    state.refresh_vocabulary_runtime();
    Ok(entry)
}

#[tauri::command]
pub fn set_vocabulary_enabled(
    state: State<'_, AppState>,
    id: String,
    enabled: bool,
) -> Result<VocabularyEntry, AppError> {
    let entry = {
        let db = state.storage.lock().unwrap_or_else(|e| e.into_inner());
        db.set_vocabulary_enabled(&id, enabled)?
    };
    state.refresh_vocabulary_runtime();
    Ok(entry)
}

#[tauri::command]
pub fn delete_vocabulary_entry(state: State<'_, AppState>, id: String) -> Result<bool, AppError> {
    let deleted = {
        let db = state.storage.lock().unwrap_or_else(|e| e.into_inner());
        db.delete_vocabulary_entry(&id)?
    };
    state.refresh_vocabulary_runtime();
    Ok(deleted)
}

/// Import vocabulary entries from CSV or JSON text (used by tests and advanced
/// integrations). The Vocabulary UI uses the native file dialog command.
#[tauri::command]
pub fn import_vocabulary_content(
    state: State<'_, AppState>,
    format: String,
    content: String,
) -> Result<VocabularyImportSummary, AppError> {
    if content.len() as u64 > MAX_IMPORT_BYTES {
        return Err(AppError::invalid_input(
            "Vocabulary import file is larger than 5 MB.",
        ));
    }
    let inputs = parse_import(&format, &content)?;
    let summary = {
        let db = state.storage.lock().unwrap_or_else(|e| e.into_inner());
        db.import_vocabulary(inputs)?
    };
    state.refresh_vocabulary_runtime();
    Ok(summary)
}

#[tauri::command]
pub async fn import_vocabulary_file(
    app: AppHandle,
) -> Result<Option<VocabularyImportSummary>, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let picked = rfd::FileDialog::new()
            .set_title("Import vocabulary")
            .add_filter("Vocabulary files", &["csv", "json"])
            .pick_file();
        let Some(path) = picked else {
            return Ok(None);
        };
        let format = path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.to_ascii_lowercase())
            .unwrap_or_default();
        if format != "csv" && format != "json" {
            return Err(AppError::invalid_input(
                "Choose a .csv or .json vocabulary file.",
            ));
        }
        let meta = fs::metadata(&path)
            .map_err(|error| AppError::io("Could not inspect the vocabulary file", error))?;
        if meta.len() > MAX_IMPORT_BYTES {
            return Err(AppError::invalid_input(
                "Vocabulary import file is larger than 5 MB.",
            ));
        }
        let content = fs::read_to_string(&path)
            .map_err(|error| AppError::io("Could not read the vocabulary file as UTF-8", error))?;
        let inputs = parse_import(&format, &content)?;
        let state = app.state::<AppState>();
        let summary = {
            let db = state.storage.lock().unwrap_or_else(|e| e.into_inner());
            db.import_vocabulary(inputs)?
        };
        state.refresh_vocabulary_runtime();
        Ok(Some(summary))
    })
    .await
    .map_err(|error| AppError::internal(format!("Vocabulary import task failed: {error}")))?
}

#[tauri::command]
pub async fn export_vocabulary_file(
    app: AppHandle,
    format: String,
) -> Result<Option<VocabularyExportReceipt>, AppError> {
    let format = format.trim().to_ascii_lowercase();
    if format != "csv" && format != "json" {
        return Err(AppError::invalid_input(
            "Vocabulary export format must be CSV or JSON.",
        ));
    }
    tauri::async_runtime::spawn_blocking(move || {
        let (entries, content) = {
            let state = app.state::<AppState>();
            let db = state.storage.lock().unwrap_or_else(|e| e.into_inner());
            let entries = db.all_vocabulary_entries()?;
            let content = if format == "csv" {
                export_csv(&entries)
            } else {
                export_json(&entries)?
            };
            (entries, content)
        };
        let extension = format.as_str();
        let picked = rfd::FileDialog::new()
            .set_title("Export vocabulary")
            .set_file_name(format!("voxen-vocabulary.{extension}"))
            .add_filter(
                if format == "csv" {
                    "CSV vocabulary"
                } else {
                    "JSON vocabulary"
                },
                &[extension],
            )
            .save_file();
        let Some(mut path) = picked else {
            return Ok(None);
        };
        if path.extension().is_none() {
            path = PathBuf::from(format!("{}.{}", path.to_string_lossy(), extension));
        }
        let bytes_written = export::write_export_file(&path, &content)?;
        Ok(Some(VocabularyExportReceipt {
            path: path.to_string_lossy().to_string(),
            format,
            bytes_written,
            count: entries.len(),
        }))
    })
    .await
    .map_err(|error| AppError::internal(format!("Vocabulary export task failed: {error}")))?
}
