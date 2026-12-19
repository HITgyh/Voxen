//! Shared desktop actions used by the tray menu, global shortcuts, and main UI.
//! Long-running work (capture start) is always moved off the caller's thread so
//! tray/shortcut event loops never block audio capture or the webview.

use std::thread;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::error::AppError;
use crate::i18n::{tr, tr_args, Locale};
use crate::overlay::{OverlayManager, SubtitlePatch, MAIN_LABEL};
use crate::shortcuts::ShortcutAction;
use crate::AppState;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppNotice {
    /// "info", "good" or "danger".
    pub tone: String,
    pub message: String,
}

pub fn current_locale(app: &AppHandle) -> Locale {
    app.try_state::<AppState>()
        .map(|state| Locale::from_setting(&state.settings_snapshot().language))
        .unwrap_or_default()
}

pub fn emit_notice(app: &AppHandle, tone: &str, message: impl Into<String>) {
    let payload = AppNotice {
        tone: tone.to_string(),
        message: message.into(),
    };
    let _ = app.emit_to(MAIN_LABEL, "app-notice", payload);
}

/// Emit a notification localized using the current interface language.
pub fn emit_notice_localized(app: &AppHandle, tone: &str, key: &str, args: &[(&str, &str)]) {
    let locale = current_locale(app);
    let message = if args.is_empty() {
        tr(locale, key)
    } else {
        tr_args(locale, key, args)
    };
    emit_notice(app, tone, message);
}

/// Open (or focus) the compact Quick Panel window. Implemented in Phase 7C.
pub fn open_quick_panel(app: &AppHandle) -> Result<(), AppError> {
    crate::quick_panel::show_quick_panel(app)
}

pub fn show_main_window(app: &AppHandle) -> Result<(), AppError> {
    let window = app
        .get_webview_window(MAIN_LABEL)
        .ok_or_else(|| AppError::new("main_window_missing", "Main window is not available."))?;
    let _ = window.unminimize();
    window.show().map_err(|error| {
        AppError::new(
            "window_error",
            format!("Could not show main window: {error}"),
        )
    })?;
    window.set_focus().map_err(|error| {
        AppError::new(
            "window_error",
            format!("Could not focus main window: {error}"),
        )
    })?;
    Ok(())
}

/// Show the main window and navigate to Settings (optionally a specific section).
pub fn open_settings(app: &AppHandle, section: Option<&str>) -> Result<(), AppError> {
    show_main_window(app)?;
    app.emit_to(MAIN_LABEL, "navigate-page", "settings")
        .map_err(|error| {
            AppError::new("window_error", format!("Could not open settings: {error}"))
        })?;
    if let Some(section) = section {
        let _ = app.emit_to(MAIN_LABEL, "navigate-settings-section", section);
    }
    Ok(())
}

pub fn toggle_overlay(app: &AppHandle) -> Result<(), AppError> {
    let overlay = app
        .try_state::<OverlayManager>()
        .ok_or_else(|| AppError::new("overlay_unavailable", "Overlay manager is not available."))?;
    if overlay.state().visible {
        overlay.hide()?;
    } else {
        overlay.show()?;
    }
    Ok(())
}

pub fn toggle_follow_latest(app: &AppHandle) -> Result<bool, AppError> {
    let overlay = app
        .try_state::<OverlayManager>()
        .ok_or_else(|| AppError::new("overlay_unavailable", "Overlay manager is not available."))?;
    let current = app
        .try_state::<AppState>()
        .map(|state| state.settings_snapshot().subtitle.follow_latest)
        .unwrap_or(true);
    let next = !current;
    overlay.apply_preferences_patch(SubtitlePatch {
        follow_latest: Some(next),
        ..Default::default()
    })?;
    Ok(next)
}

fn stop_active_capture(app: &AppHandle) -> bool {
    let Some(state) = app.try_state::<AppState>() else {
        return false;
    };
    state.capture.stop()
}

pub fn is_capture_active(app: &AppHandle) -> bool {
    app.try_state::<AppState>()
        .map(|state| state.capture.is_active() || state.sessions.get_active_session().is_some())
        .unwrap_or(false)
}

/// Start capture from the explicitly confirmed audio source stored in settings.
/// Never chooses a replacement source automatically.
pub fn start_capture_from_saved_source(app: &AppHandle) -> Result<(), AppError> {
    let state = app
        .try_state::<AppState>()
        .ok_or_else(|| AppError::internal("Application state is not available."))?;
    let settings = state.settings_snapshot();
    if settings.audio.mode != crate::settings::AudioMode::Application {
        return Err(AppError::new(
            "unsupported_audio_mode",
            "Voxen only captures a selected application's process tree in this build.",
        ));
    }
    let Some(application_id) = settings.audio.application_id.clone() else {
        return Err(AppError::new(
            "no_confirmed_source",
            "No application source is confirmed yet. Open Voxen, select an application under Audio source, then start transcription. Voxen will not pick a source automatically.",
        ));
    };
    let source_name = settings
        .audio
        .application_name
        .clone()
        .unwrap_or_else(|| "the saved application".to_string());
    crate::commands::capture::start_capture_blocking(&state, &application_id).map_err(|error| {
        if error.code == "application_unavailable" {
            AppError::new(
                "application_unavailable",
                format!(
                    "The saved source \"{source_name}\" is not available: {} Open Voxen to refresh and confirm a source; Voxen will not switch automatically.",
                    error.message
                ),
            )
        } else {
            error
        }
    })?;
    Ok(())
}

/// Tray/shortcut Start/Stop action. Stopping is immediate; starting runs on a
/// short-lived worker thread and reports failures through the main UI.
pub fn toggle_transcription(app: &AppHandle) {
    if is_capture_active(app) {
        let stopped = stop_active_capture(app);
        if stopped {
            emit_notice_localized(app, "info", "actions.starting", &[]);
        } else {
            emit_notice_localized(app, "danger", "actions.stop_failed", &[]);
        }
        return;
    }
    let app_clone = app.clone();
    let spawn_result = thread::Builder::new()
        .name("voxen-action-start".to_string())
        .spawn(move || match start_capture_from_saved_source(&app_clone) {
            Ok(()) => {
                if app_clone.config().identifier == "com.voxen.lite" {
                    if let Some(overlay) = app_clone.try_state::<crate::overlay::OverlayManager>() {
                        let _ = overlay.show();
                    }
                }
                emit_notice_localized(&app_clone, "good", "actions.started", &[]);
            }
            Err(error) => {
                let _ = show_main_window(&app_clone);
                let _ = app_clone.emit_to(MAIN_LABEL, "navigate-page", "transcription");
                emit_notice_localized(
                    &app_clone,
                    "danger",
                    "actions.start_failed",
                    &[("detail", &error.message)],
                );
            }
        });
    if let Err(error) = spawn_result {
        emit_notice_localized(
            app,
            "danger",
            "actions.start_task_failed",
            &[("detail", &error.to_string())],
        );
    }
}

pub fn dispatch_shortcut(app: &AppHandle, action: ShortcutAction) {
    match action {
        ShortcutAction::StartStop => toggle_transcription(app),
        ShortcutAction::ToggleOverlay => {
            if let Err(error) = toggle_overlay(app) {
                emit_notice_localized(
                    app,
                    "danger",
                    "actions.overlay_failed",
                    &[("detail", &error.message)],
                );
            }
        }
        ShortcutAction::ShowMain => {
            if let Err(error) = show_main_window(app) {
                eprintln!("[voxen] show-main shortcut failed: {error}");
            }
        }
        ShortcutAction::ToggleFollow => match toggle_follow_latest(app) {
            Ok(following) => emit_notice_localized(
                app,
                "info",
                if following {
                    "actions.follow_resumed"
                } else {
                    "actions.follow_paused"
                },
                &[],
            ),
            Err(error) => emit_notice_localized(
                app,
                "danger",
                "actions.follow_failed",
                &[("detail", &error.message)],
            ),
        },
    }
}
