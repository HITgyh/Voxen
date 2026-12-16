use tauri::{AppHandle, Manager, State};

use crate::error::AppError;
use crate::shortcuts::{ShortcutManager, ShortcutStatusResponse};
use crate::startup::{self, StartupStatus};
use crate::AppState;

#[tauri::command]
pub fn get_startup_status() -> StartupStatus {
    startup::get_startup_status()
}

/// Enable/disable Voxen in the per-user Windows Run registry value. The
/// persisted setting changes only after the registry operation succeeds; if
/// saving settings fails, the registry change is rolled back.
#[tauri::command]
pub async fn set_start_with_windows(
    app: AppHandle,
    enabled: bool,
) -> Result<StartupStatus, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let previous = state.settings_snapshot().startup.start_with_windows;
        let status = startup::set_start_with_windows(enabled)?;
        match state.modify_settings(|settings| {
            settings.startup.start_with_windows = enabled;
        }) {
            Ok(_) => Ok(status),
            Err(error) => {
                let _ = startup::set_start_with_windows(previous);
                Err(error)
            }
        }
    })
    .await
    .map_err(|error| AppError::internal(format!("Startup registration task failed: {error}")))?
}

#[tauri::command]
pub fn get_shortcut_status(state: State<'_, ShortcutManager>) -> ShortcutStatusResponse {
    ShortcutStatusResponse {
        shortcuts: state.status(),
        backend: "Win32 RegisterHotKey (MOD_NOREPEAT)".to_string(),
    }
}
