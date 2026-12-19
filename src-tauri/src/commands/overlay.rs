use std::time::Duration;

use tauri::{AppHandle, Emitter, State};

use crate::error::AppError;
use crate::overlay::{OverlayManager, OverlayState, SubtitlePatch};

#[tauri::command]
pub fn show_quick_panel(
    app: AppHandle,
    quick: State<'_, crate::quick_panel::QuickPanelManager>,
) -> Result<(), AppError> {
    let _ = &app;
    quick.show()
}

#[tauri::command]
pub fn hide_quick_panel(
    quick: State<'_, crate::quick_panel::QuickPanelManager>,
) -> Result<(), AppError> {
    quick.hide()
}

#[tauri::command]
pub fn open_quick_panel_dashboard(
    app: AppHandle,
    quick: State<'_, crate::quick_panel::QuickPanelManager>,
) -> Result<(), AppError> {
    let _ = quick.hide();
    crate::actions::show_main_window(&app)?;
    app.emit_to(crate::overlay::MAIN_LABEL, "navigate-page", "dashboard")
        .map_err(|error| {
            AppError::new("window_error", format!("Could not open Dashboard: {error}"))
        })?;
    Ok(())
}

#[tauri::command]
pub fn open_quick_panel_page(
    app: AppHandle,
    quick: State<'_, crate::quick_panel::QuickPanelManager>,
    page: String,
) -> Result<(), AppError> {
    let _ = quick.hide();
    crate::actions::show_main_window(&app)?;
    app.emit_to(crate::overlay::MAIN_LABEL, "navigate-page", &page)
        .map_err(|error| AppError::new("window_error", format!("Could not open page: {error}")))?;
    Ok(())
}

#[tauri::command]
pub fn open_quick_panel_settings(
    app: AppHandle,
    quick: State<'_, crate::quick_panel::QuickPanelManager>,
    section: Option<String>,
) -> Result<(), AppError> {
    let _ = quick.hide();
    crate::actions::open_settings(&app, section.as_deref().or(Some("general")))
}
use crate::AppState;

#[tauri::command]
pub fn get_overlay_state(overlay: State<'_, OverlayManager>) -> OverlayState {
    overlay.state()
}

#[tauri::command]
pub fn show_overlay(overlay: State<'_, OverlayManager>) -> Result<OverlayState, AppError> {
    overlay.show()
}

// Timed silence changes only native visibility. A user-hidden overlay stays hidden.
#[tauri::command]
pub fn set_overlay_silent(
    overlay: State<'_, OverlayManager>,
    silent: bool,
) -> Result<(), AppError> {
    overlay.set_silent(silent)
}

#[tauri::command]
pub fn hide_overlay(overlay: State<'_, OverlayManager>) -> Result<OverlayState, AppError> {
    overlay.hide()
}

#[tauri::command]
pub fn update_overlay_preferences(
    overlay: State<'_, OverlayManager>,
    patch: SubtitlePatch,
) -> Result<OverlayState, AppError> {
    overlay.apply_preferences_patch(patch)
}

#[tauri::command]
pub fn set_overlay_editing(
    overlay: State<'_, OverlayManager>,
    editing: bool,
) -> Result<OverlayState, AppError> {
    overlay.set_editing(editing)
}

#[tauri::command]
pub fn reset_overlay_position(
    overlay: State<'_, OverlayManager>,
) -> Result<OverlayState, AppError> {
    overlay.reset_position()
}

#[tauri::command]
pub fn show_main_window(app: AppHandle) -> Result<(), AppError> {
    crate::actions::show_main_window(&app)
}

#[tauri::command]
pub fn open_overlay_settings(app: AppHandle) -> Result<(), AppError> {
    crate::actions::open_settings(&app, Some("subtitles"))
}

/// Explicit application exit request from the main UI. With an active session
/// the backend emits `exit-requested` so the main window can confirm first.
#[tauri::command]
pub fn request_exit(app: AppHandle) -> Result<(), AppError> {
    crate::overlay::request_exit(&app);
    Ok(())
}

#[tauri::command]
pub async fn exit_application(
    app: AppHandle,
    state: State<'_, AppState>,
    stop_session: bool,
) -> Result<(), AppError> {
    let capture = state.capture.clone();
    let sessions = state.sessions.clone();
    let translation = state.translation.clone();
    let asr = state.asr.clone();
    let active = capture.is_active() || sessions.get_active_session().is_some() || asr.is_busy();
    if active && !stop_session {
        return Err(AppError::new(
            "session_active",
            "An active recording session must be stopped and finalized before Voxen exits.",
        ));
    }
    if active {
        let capture_for_stop = capture;
        let stopped = tauri::async_runtime::spawn_blocking(move || {
            capture_for_stop.stop();
            if !capture_for_stop.wait_until_idle(Duration::from_secs(10)) {
                return false;
            }
            // A WAV transcription can also run without a capture session.
            if asr.is_busy() {
                asr.stop_transcription();
                let deadline = std::time::Instant::now() + Duration::from_secs(10);
                while asr.is_busy() {
                    if std::time::Instant::now() >= deadline {
                        return false;
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
            true
        })
        .await
        .map_err(|error| AppError::internal(format!("Exit stop task failed: {error}")))?;
        if !stopped {
            return Err(AppError::new(
                "exit_stop_timeout",
                "The active recording did not stop in time. Voxen is still running so the session is not lost.",
            ));
        }
    }
    tauri::async_runtime::spawn_blocking(move || {
        let translated = translation.flush(Duration::from_secs(10));
        // Always flush the original transcript, including on translation timeout.
        sessions.flush()?;
        translated?;
        translation.shutdown();
        Ok::<(), AppError>(())
    })
    .await
    .map_err(|e| AppError::internal(format!("Exit flush failed: {e}")))??;
    app.exit(0);
    Ok(())
}
