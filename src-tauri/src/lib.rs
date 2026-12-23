mod actions;
mod asr;
mod audio;
mod commands;
mod edition;
mod error;
mod events;
mod export;
mod i18n;
mod language;
mod models;
mod overlay;
mod paths;
mod platform;
mod quick_panel;
mod sessions;
mod settings;
mod shortcuts;
mod startup;
mod storage;
mod transcript;
mod translation;
mod tray;
mod vocabulary;

use std::sync::{Arc, Mutex, RwLock};

use tauri::Manager;

use crate::asr::worker::AsrManager;
use crate::audio::live::CaptureManager;
use crate::error::AppError;
use crate::events::{NoopEventSink, SharedEventSink, TauriEventSink};
use crate::models::download::ModelDownloadManager;
use crate::models::ModelRegistry;
use crate::overlay::{OverlayManager, MAIN_LABEL, OVERLAY_LABEL};
use crate::paths::AppPaths;
use crate::platform::{EnvironmentInfo, EnvironmentProbe, SystemEnvironmentProbe};
use crate::quick_panel::{QuickPanelManager, QUICK_PANEL_LABEL};
use crate::sessions::{PersistingEventSink, SessionManager};
use crate::settings::{store::SettingsStore, AppSettings};
use crate::storage::Database;
use crate::translation::TranslationManager;
use crate::vocabulary::VocabularyRuntime;

pub struct AppState {
    pub paths: AppPaths,
    settings: RwLock<AppSettings>,
    pub storage: Mutex<Database>,
    pub models: ModelRegistry,
    pub environment: EnvironmentInfo,
    pub events: SharedEventSink,
    pub asr: Arc<AsrManager>,
    pub capture: Arc<CaptureManager>,
    pub sessions: Arc<SessionManager>,
    pub model_downloads: Arc<ModelDownloadManager>,
    pub vocabulary: Arc<RwLock<VocabularyRuntime>>,
    pub translation: Arc<TranslationManager>,
}

impl AppState {
    pub fn initialize(paths: AppPaths) -> Result<Self, AppError> {
        Self::initialize_with_sink(paths, Arc::new(NoopEventSink))
    }

    pub fn initialize_with_sink(paths: AppPaths, sink: SharedEventSink) -> Result<Self, AppError> {
        paths.ensure_directories()?;

        let settings_store = SettingsStore::new(paths.settings_file.clone());
        let mut settings = settings_store.load()?;
        if let Some(full_id) = match paths.config_dir.file_name().and_then(|s| s.to_str()) {
            Some("com.voxen.lite") => Some("com.voxen.desktop"),
            Some("com.voxen.lite.beta") => Some("com.voxen.desktop.beta"),
            _ => None,
        } {
            let full = paths
                .config_dir
                .with_file_name(full_id)
                .join("settings.json");
            if let Some(previous) = std::fs::read(full)
                .ok()
                .and_then(|bytes| serde_json::from_slice::<AppSettings>(&bytes).ok())
            {
                // Only carry over explicit confirmations for the same model IDs.
                settings
                    .onboarding
                    .accepted_model_ids
                    .extend(previous.onboarding.accepted_model_ids);
                settings.sanitize();
            }
        }
        // Persist the normalized defaults on first launch so the file is always valid.
        settings_store.save(&settings)?;

        let storage = Database::open(&paths.database_file)?;
        let vocabulary_terms = storage.enabled_vocabulary_terms().unwrap_or_default();
        let vocabulary = Arc::new(RwLock::new(VocabularyRuntime {
            terms: vocabulary_terms,
            correction_enabled: settings.vocabulary.correction_enabled,
        }));
        let models = ModelRegistry::new_with_translation(
            paths.models_dir.clone(),
            paths.translation_models_dir.clone(),
        );
        let environment = SystemEnvironmentProbe.probe();
        // The session manager opens its own WAL connection and recovers any
        // interrupted sessions left by a previous run/crash.
        let sessions = Arc::new(SessionManager::new(&paths, Arc::clone(&sink))?);
        let translation = Arc::new(TranslationManager::new(
            paths.clone(),
            Arc::clone(&sink),
            Some(Arc::clone(&sessions)),
            settings.translation_enabled,
            &settings.recognition_language,
        ));
        let events: SharedEventSink = Arc::new(PersistingEventSink::new_with_runtime(
            Arc::clone(&sink),
            Arc::clone(&sessions),
            Arc::clone(&vocabulary),
            Arc::clone(&translation),
        ));
        let asr = Arc::new(AsrManager::new(
            paths.clone(),
            environment.cuda_device_detected,
            settings.inference.backend,
            Arc::clone(&events),
        ));
        let model_downloads = Arc::new(ModelDownloadManager::new(
            Arc::clone(&events),
            paths.clone(),
        ));
        let capture = Arc::new(CaptureManager::with_session_manager(
            paths.clone(),
            Arc::clone(&asr),
            Arc::clone(&events),
            Arc::clone(&sessions),
        ));

        Ok(Self {
            paths,
            settings: RwLock::new(settings),
            storage: Mutex::new(storage),
            models,
            environment,
            events,
            asr,
            capture,
            sessions,
            model_downloads,
            vocabulary,
            translation,
        })
    }

    pub fn settings_snapshot(&self) -> AppSettings {
        self.settings
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Refresh the in-memory correction snapshot used for live final transcript
    /// events. Raw persistence remains independent and always stores the
    /// untouched ASR text plus its own corrected copy.
    pub fn refresh_vocabulary_runtime(&self) {
        let terms = {
            let db = self.storage.lock().unwrap_or_else(|e| e.into_inner());
            db.enabled_vocabulary_terms().unwrap_or_default()
        };
        let correction_enabled = self.settings_snapshot().vocabulary.correction_enabled;
        let mut guard = self.vocabulary.write().unwrap_or_else(|e| e.into_inner());
        guard.terms = terms;
        guard.correction_enabled = correction_enabled;
    }

    pub fn replace_settings(&self, settings: AppSettings) {
        *self.settings.write().unwrap_or_else(|e| e.into_inner()) = settings;
    }

    /// Serialize settings mutations (commands and overlay geometry persistence),
    /// sanitize, write atomically, then update the in-memory snapshot.
    pub fn modify_settings(
        &self,
        mutate: impl FnOnce(&mut AppSettings),
    ) -> Result<AppSettings, AppError> {
        let mut guard = self.settings.write().unwrap_or_else(|e| e.into_inner());
        let mut next = guard.clone();
        mutate(&mut next);
        next.sanitize();
        let store = SettingsStore::new(self.paths.settings_file.clone());
        store.save(&next)?;
        *guard = next.clone();
        Ok(next)
    }
}

/// Create a configured Tauri window programmatically. Windows are configured
/// with `"create": false` so none of their webviews can issue commands before
/// managed application state and window managers are registered in setup.
fn create_configured_window(
    app: &tauri::App,
    label: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == label)
        .cloned()
        .ok_or_else(|| AppError::internal(format!("Window configuration missing for {label}")))?;
    tauri::WebviewWindowBuilder::from_config(app.handle(), &config)?.build()?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            edition::initialize(
                &app.config().identifier,
                app.config().product_name.as_deref(),
            )?;
            let paths = AppPaths::resolve(app.handle())?;
            let sink: SharedEventSink = Arc::new(TauriEventSink::new(app.handle().clone()));
            let state = AppState::initialize_with_sink(paths, sink)?;
            let startup_preferences = state.settings_snapshot().startup;
            // Managed state is registered before any webview window is created,
            // eliminating cold-start "state not managed" command failures.
            app.manage(state);

            // Overlay window + manager: overlay frontend only needs AppState for
            // get_settings/get_capture_status during initialization.
            create_configured_window(app, OVERLAY_LABEL)?;
            let overlay = OverlayManager::new(app.handle().clone())?;
            app.manage(overlay);

            // Quick Panel initial state calls get_overlay_state, so create it
            // after OverlayManager is managed; its own manager is registered
            // immediately after creation.
            if !crate::edition::current().lite {
                create_configured_window(app, QUICK_PANEL_LABEL)?;
                let quick_panel = QuickPanelManager::new(app.handle().clone())?;
                app.manage(quick_panel);
            }

            match crate::tray::TrayManager::new(app.handle()) {
                Ok(manager) => {
                    app.manage(manager);
                }
                Err(error) if error.code == "tray_already_initialized" => {
                    eprintln!("[voxen] tray icon already exists; skipping duplicate creation");
                }
                Err(error) => return Err(error.into()),
            }
            let shortcuts = crate::shortcuts::ShortcutManager::new(app.handle().clone())?;
            app.manage(shortcuts);

            // Main window is created last, once all shared managed state and
            // window managers are available to its initial IPC calls.
            create_configured_window(app, MAIN_LABEL)?;
            if let Some(overlay) = app.try_state::<OverlayManager>() {
                if let Err(error) = overlay.restore_main_window() {
                    eprintln!("[voxen] failed to restore main window geometry: {error}");
                }
            }
            // Startup preferences: optional minimized main window and explicit
            // overlay restoration. Recording is never auto-started.
            if startup_preferences.start_minimized {
                if let Some(main) = app.get_webview_window(MAIN_LABEL) {
                    if let Err(error) = main.minimize() {
                        eprintln!("[voxen] could not start minimized: {error}");
                    }
                }
            }
            if startup_preferences.restore_overlay {
                if let Some(overlay) = app.try_state::<OverlayManager>() {
                    if let Err(error) = overlay.show() {
                        eprintln!("[voxen] could not restore overlay on startup: {error}");
                    }
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| match event {
            tauri::WindowEvent::CloseRequested { api, .. } => {
                if window.label() == OVERLAY_LABEL {
                    // Closing the overlay hides it; capture/ASR keep running.
                    api.prevent_close();
                    if let Some(overlay) = window.app_handle().try_state::<OverlayManager>() {
                        let _ = overlay.hide();
                    }
                } else if window.label() == QUICK_PANEL_LABEL {
                    // Closing the Quick Panel hides it; capture/ASR keep running.
                    api.prevent_close();
                    if let Some(quick) = window.app_handle().try_state::<QuickPanelManager>() {
                        let _ = quick.hide();
                    }
                } else if window.label() == MAIN_LABEL {
                    // Closing the main window hides it to the system tray.
                    // Capture, overlay and shortcuts keep running; explicit
                    // Exit Voxen (sidebar/tray) follows the safe finalization flow.
                    api.prevent_close();
                    if let Some(main) = window.app_handle().get_webview_window(MAIN_LABEL) {
                        let _ = main.hide();
                    }
                }
            }
            tauri::WindowEvent::Moved(position) if window.label() == OVERLAY_LABEL => {
                if let Some(overlay) = window.app_handle().try_state::<OverlayManager>() {
                    overlay.on_moved(*position);
                }
            }
            tauri::WindowEvent::Resized(size) if window.label() == OVERLAY_LABEL => {
                if let Some(overlay) = window.app_handle().try_state::<OverlayManager>() {
                    overlay.on_resized(*size);
                }
            }
            tauri::WindowEvent::Moved(position) if window.label() == MAIN_LABEL => {
                if let Some(overlay) = window.app_handle().try_state::<OverlayManager>() {
                    overlay.on_main_moved(*position);
                }
            }
            tauri::WindowEvent::Resized(size) if window.label() == MAIN_LABEL => {
                if let Some(overlay) = window.app_handle().try_state::<OverlayManager>() {
                    overlay.on_main_resized(*size);
                }
            }
            tauri::WindowEvent::Moved(position) if window.label() == QUICK_PANEL_LABEL => {
                if let Some(quick) = window.app_handle().try_state::<QuickPanelManager>() {
                    quick.on_moved(*position);
                }
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::app::get_app_info,
            commands::app::get_environment,
            commands::app::get_backend_status,
            commands::app::open_data_directory,
            commands::settings::get_settings,
            commands::settings::save_settings,
            commands::settings::reset_settings,
            commands::settings::open_settings_section,
            commands::storage::get_storage_info,
            commands::storage::list_sessions,
            commands::models::list_models,
            commands::models::accept_model_license,
            commands::models::download_model,
            commands::models::cancel_model_download,
            commands::models::get_model_download_status,
            commands::models::verify_model,
            commands::models::remove_model,
            commands::models::open_model_license,
            commands::asr::get_asr_status,
            commands::asr::load_asr_model,
            commands::asr::unload_asr_model,
            commands::asr::start_test_transcription,
            commands::asr::stop_transcription,
            commands::asr::pick_wav_file,
            commands::capture::list_capture_sources,
            commands::capture::list_microphones,
            commands::capture::start_microphone,
            commands::capture::get_capture_status,
            commands::capture::start_capture,
            commands::capture::stop_capture,
            commands::capture::get_active_session,
            commands::library::list_history_sessions,
            commands::library::get_session_detail,
            commands::library::delete_session,
            commands::library::export_session,
            commands::library::copy_to_clipboard,
            commands::overlay::get_overlay_state,
            commands::overlay::show_overlay,
            commands::overlay::hide_overlay,
            commands::overlay::set_overlay_silent,
            commands::overlay::update_overlay_preferences,
            commands::overlay::set_overlay_editing,
            commands::overlay::reset_overlay_position,
            commands::overlay::show_main_window,
            commands::overlay::open_overlay_settings,
            commands::overlay::request_exit,
            commands::overlay::exit_application,
            commands::vocabulary::list_vocabulary,
            commands::vocabulary::create_vocabulary_entry,
            commands::vocabulary::update_vocabulary_entry,
            commands::vocabulary::set_vocabulary_enabled,
            commands::vocabulary::delete_vocabulary_entry,
            commands::vocabulary::import_vocabulary_content,
            commands::vocabulary::import_vocabulary_file,
            commands::vocabulary::export_vocabulary_file,
            commands::library::update_session_details,
            commands::library::add_session_tag,
            commands::library::remove_session_tag,
            commands::library::set_segment_edited_text,
            commands::system::get_startup_status,
            commands::system::set_start_with_windows,
            commands::system::get_shortcut_status,
            commands::translation::get_translation_status,
            commands::overlay::show_quick_panel,
            commands::overlay::hide_quick_panel,
            commands::overlay::open_quick_panel_dashboard,
            commands::overlay::open_quick_panel_settings,
            commands::overlay::open_quick_panel_page,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Voxen")
        .run(|app_handle, event| {
            if let tauri::RunEvent::Exit = event {
                if let Some(manager) = app_handle.try_state::<crate::shortcuts::ShortcutManager>() {
                    manager.shutdown();
                }
                if let Some(state) = app_handle.try_state::<AppState>() {
                    state.translation.shutdown();
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configured_windows_are_deferred_until_setup_registers_managed_state() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).expect("parse tauri config");
        let windows = config["app"]["windows"].as_array().expect("windows array");
        let labels: Vec<&str> = windows
            .iter()
            .filter_map(|window| window["label"].as_str())
            .collect();
        assert_eq!(labels, vec!["main", "overlay", "quick-panel"]);
        for window in windows {
            assert_eq!(
                window.get("create"),
                Some(&serde_json::Value::Bool(false)),
                "window {} must be created programmatically after managed state",
                window["label"]
            );
        }
    }

    #[test]
    fn lite_reuses_confirmed_models_without_copying_audio_selection() {
        let dir = tempfile::tempdir().unwrap();
        let full = dir.path().join("com.voxen.desktop");
        std::fs::create_dir_all(&full).unwrap();
        let mut previous = AppSettings::default();
        previous.audio.application_id = Some("private".into());
        previous
            .onboarding
            .accepted_model_ids
            .push("nemotron-streaming-en-0.6b-q8_0".into());
        SettingsStore::new(full.join("settings.json"))
            .save(&previous)
            .unwrap();
        let lite = dir.path().join("com.voxen.lite");
        let state = AppState::initialize(AppPaths::from_dirs(lite.clone(), lite)).unwrap();
        let settings = state.settings_snapshot();
        assert_eq!(
            settings.onboarding.accepted_model_ids,
            previous.onboarding.accepted_model_ids
        );
        assert!(settings.audio.application_id.is_none());

        // A preview must not silently adopt a stable user's model consent.
        let preview = dir.path().join("com.voxen.lite.beta");
        let open = || {
            AppState::initialize(AppPaths::from_dirs(preview.clone(), preview.clone()))
                .unwrap()
                .settings_snapshot()
        };
        assert!(open().onboarding.accepted_model_ids.is_empty());
        let beta_full = dir.path().join("com.voxen.desktop.beta");
        std::fs::create_dir_all(&beta_full).unwrap();
        SettingsStore::new(beta_full.join("settings.json"))
            .save(&previous)
            .unwrap();
        let beta = open();
        assert_eq!(
            beta.onboarding.accepted_model_ids,
            previous.onboarding.accepted_model_ids
        );
        assert!(beta.audio.application_id.is_none());
    }

    #[test]
    fn initialize_creates_settings_and_database_in_isolated_dirs() {
        let dir = tempfile::tempdir().expect("tempdir");
        let paths = AppPaths::from_dirs(dir.path().join("config"), dir.path().join("data"));
        let state = AppState::initialize(paths.clone()).expect("initialize");

        assert!(paths.settings_file.exists());
        assert!(paths.database_file.exists());
        assert!(paths.models_dir.exists());
        assert_eq!(state.settings_snapshot(), AppSettings::default());

        let info = state
            .storage
            .lock()
            .expect("lock storage")
            .storage_info()
            .expect("storage info");
        assert_eq!(info.schema_version, storage::SCHEMA_VERSION);
        assert_eq!(info.journal_mode.to_lowercase(), "wal");
        assert_eq!(state.models.default_model_id(), models::PRIMARY_MODEL_ID);
    }
}
