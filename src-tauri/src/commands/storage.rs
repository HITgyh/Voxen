use tauri::State;

use crate::error::AppError;
use crate::storage::{SessionSummary, StorageInfo};
use crate::AppState;

#[tauri::command]
pub fn get_storage_info(state: State<'_, AppState>) -> Result<StorageInfo, AppError> {
    let db = state.storage.lock().unwrap_or_else(|e| e.into_inner());
    db.storage_info()
}

#[tauri::command]
pub fn list_sessions(
    state: State<'_, AppState>,
    limit: Option<u32>,
) -> Result<Vec<SessionSummary>, AppError> {
    let db = state.storage.lock().unwrap_or_else(|e| e.into_inner());
    db.list_sessions(limit.unwrap_or(100))
}
