use tauri::{AppHandle, Emitter, Manager, State};

use crate::error::AppError;
use crate::overlay::MAIN_LABEL;
use crate::settings::AppSettings;
use crate::shortcuts::ShortcutManager;
use crate::AppState;

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> AppSettings {
    state.settings_snapshot()
}

#[tauri::command]
pub fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    mut settings: AppSettings,
) -> Result<AppSettings, AppError> {
    settings.sanitize();
    // Reject unknown manual model selections instead of silently persisting them.
    state.models.resolve_selection(&settings.model.selection)?;
    // Reject invalid/conflicting/reserved shortcuts before anything is saved.
    crate::shortcuts::validate_shortcut_settings(&settings.shortcuts)?;

    // Main-window geometry and OS startup registration are owned by backend
    // actions/commands, never by the general settings form. Preserve the live
    // values so an older draft cannot overwrite them.
    let current = state.settings_snapshot();
    // Audio source selection is part of live capture semantics: switching the
    // source while a session is recording must wait for a safe stop/finalize.
    let capture_active = state.capture.is_active() || state.sessions.get_active_session().is_some();
    if capture_active && audio_source_selection_changed(&current, &settings) {
        return Err(AppError::new(
            "source_change_while_capturing",
            "Stop transcription before changing the audio source. The current session will be finalized safely first.",
        ));
    }
    if recognition_language_change_blocked(&current, &settings, capture_active) {
        return Err(AppError::new(
            "language_change_while_capturing",
            "Stop transcription before changing the recognition language. The current session keeps its language and model; the new selection will apply to the next session.",
        ));
    }
    settings.window = current.window.clone();
    settings.startup.start_with_windows = current.startup.start_with_windows;

    // Translation can only be enabled after the required model files for the
    // selected recognition language are verified and initialized. Chinese
    // passthrough requires no model; Korean has no translation route.
    let route_changed = update_translation_setting(&current, &mut settings, |language| {
        state.translation.validate_route_ready(language)?;
        state.translation.prepare_route(language)
    })?;

    let previous_language = current.language.clone();
    let saved = state.modify_settings(move |current| *current = settings)?;
    state.refresh_vocabulary_runtime();
    if route_changed {
        state
            .translation
            .configure(saved.translation_enabled, &saved.recognition_language);
    }
    crate::overlay::notify_settings_changed(&app, &saved);
    app.apply_interface_language(&previous_language, &saved);
    let _ = app.emit("app-settings", &saved);
    if saved.shortcuts != current.shortcuts {
        if let Some(manager) = app.try_state::<ShortcutManager>() {
            if let Err(error) = manager.apply(&app, &saved.shortcuts) {
                eprintln!("[voxen] shortcut re-registration failed after save: {error}");
            }
        }
    }
    Ok(saved)
}

#[tauri::command]
pub fn reset_settings(app: AppHandle, state: State<'_, AppState>) -> Result<AppSettings, AppError> {
    let current_settings = state.settings_snapshot();
    if (state.capture.is_active() || state.sessions.get_active_session().is_some())
        && current_settings.recognition_language != crate::language::DEFAULT_RECOGNITION_LANGUAGE
    {
        return Err(AppError::new(
            "language_change_while_capturing",
            "Stop transcription before resetting recognition settings. The current session keeps its language and model.",
        ));
    }
    let previous_language = current_settings.language;
    let saved = state.modify_settings(|current| *current = AppSettings::default())?;
    state.refresh_vocabulary_runtime();
    state
        .translation
        .configure(saved.translation_enabled, &saved.recognition_language);
    crate::overlay::notify_settings_changed(&app, &saved);
    app.apply_interface_language(&previous_language, &saved);
    let _ = app.emit("app-settings", &saved);
    let _ = app.emit_window_settings(&saved);
    if let Some(manager) = app.try_state::<ShortcutManager>() {
        if let Err(error) = manager.apply(&app, &saved.shortcuts) {
            eprintln!("[voxen] shortcut re-registration failed after reset: {error}");
        }
    }
    Ok(saved)
}

fn update_translation_setting(
    current: &AppSettings,
    next: &mut AppSettings,
    prepare: impl FnOnce(&str) -> Result<(), AppError>,
) -> Result<bool, AppError> {
    let changed = current.recognition_language != next.recognition_language;
    if next.translation_enabled && (changed || !current.translation_enabled) {
        if let Err(error) = prepare(&next.recognition_language) {
            if !changed {
                return Err(error);
            }
            // ASR language selection remains usable without a translation route.
            next.translation_enabled = false;
        }
    }
    Ok(changed || current.translation_enabled != next.translation_enabled)
}

/// True when the persisted audio source selection or mode differs.
pub(crate) fn audio_source_selection_changed(before: &AppSettings, after: &AppSettings) -> bool {
    before.audio.mode != after.audio.mode
        || before.audio.application_id != after.audio.application_id
        || before.audio.device_id != after.audio.device_id
}

/// Recognition language/model changes are unsafe during an active recording.
/// The UI disables the selector; the backend remains authoritative.
pub(crate) fn recognition_language_change_blocked(
    before: &AppSettings,
    after: &AppSettings,
    capture_active: bool,
) -> bool {
    capture_active && before.recognition_language != after.recognition_language
}

/// Navigate the main window to a specific Settings section (used by the
/// simplified workflow and diagnostics links).
#[tauri::command]
pub fn open_settings_section(
    app: AppHandle,
    section: String,
    model_id: Option<String>,
) -> Result<(), AppError> {
    let section = match section.trim() {
        "general" | "audio" | "recognition" | "models" | "vocabulary" | "subtitles"
        | "shortcuts" | "storage" | "about" | "translation" => section.trim().to_string(),
        _ => "general".to_string(),
    };
    crate::actions::show_main_window(&app)?;
    app.emit_to(MAIN_LABEL, "navigate-page", "settings")
        .map_err(|error| {
            AppError::new("window_error", format!("Could not open settings: {error}"))
        })?;
    let _ = app.emit_to(MAIN_LABEL, "navigate-settings-section", section);
    if let Some(model_id) = model_id.filter(|id| !id.trim().is_empty()) {
        let _ = app.emit_to(MAIN_LABEL, "navigate-model-entry", model_id);
    }
    Ok(())
}

trait EmitWindowSettings {
    fn emit_window_settings(&self, settings: &AppSettings) -> tauri::Result<()>;
    fn apply_interface_language(&self, previous: &str, saved: &AppSettings);
}

impl EmitWindowSettings for AppHandle {
    fn emit_window_settings(&self, settings: &AppSettings) -> tauri::Result<()> {
        self.emit("window-settings", &settings.window)
    }

    /// Broadcast a language change to all webviews and refresh native tray labels.
    fn apply_interface_language(&self, previous: &str, saved: &AppSettings) {
        if let Some(tray) = self.try_state::<crate::tray::TrayManager>() {
            tray.refresh_now(self);
        }
        let locale = crate::i18n::Locale::from_setting(&saved.language);
        if crate::i18n::Locale::from_setting(previous) != locale {
            let _ = self.emit("app-language", locale.code());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translation_preparation_only_runs_on_enable_or_language_change() {
        let current = AppSettings {
            translation_enabled: true,
            ..Default::default()
        };
        let mut next = current.clone();
        next.subtitle.font_size = 24;
        assert!(
            !update_translation_setting(&current, &mut next, |_| panic!("unrelated save")).unwrap()
        );
        next.recognition_language = "ko".into();
        assert!(
            update_translation_setting(&current, &mut next, |_| Err(AppError::internal(
                "unsupported"
            )))
            .unwrap()
        );
        assert!(!next.translation_enabled);
        let mut enable = current.clone();
        assert!(
            update_translation_setting(&AppSettings::default(), &mut enable, |_| Err(
                AppError::internal("missing")
            ))
            .is_err()
        );
    }

    #[test]
    fn audio_source_selection_change_detection_covers_source_mode_and_device() {
        let base = AppSettings::default();
        assert!(!audio_source_selection_changed(&base, &base));
        let mut other_source = base.clone();
        other_source.audio.application_id = Some("chrome|1|2".to_string());
        assert!(audio_source_selection_changed(&base, &other_source));
        let mut same_source_new_name = other_source.clone();
        same_source_new_name.audio.application_name = Some("Google Chrome".to_string());
        assert!(!audio_source_selection_changed(
            &other_source,
            &same_source_new_name
        ));
        let mut mode_changed = base.clone();
        mode_changed.audio.mode = crate::settings::AudioMode::Device;
        assert!(audio_source_selection_changed(&base, &mode_changed));
    }

    #[test]
    fn recognition_language_change_is_only_blocked_while_capturing() {
        let before = AppSettings::default();
        let mut after = before.clone();
        after.recognition_language = "zh-CN".to_string();
        assert!(!recognition_language_change_blocked(&before, &after, false));
        assert!(recognition_language_change_blocked(&before, &after, true));
        // Changing only the interface locale is never a recognition-language change.
        let mut interface_only = before.clone();
        interface_only.language = "zh-CN".to_string();
        assert!(!recognition_language_change_blocked(
            &before,
            &interface_only,
            true
        ));
    }
}
