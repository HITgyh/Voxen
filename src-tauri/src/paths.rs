use std::fs;
use std::path::PathBuf;

use tauri::Manager;

use crate::error::AppError;

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub settings_file: PathBuf,
    pub database_file: PathBuf,
    pub models_dir: PathBuf,
    /// Native CTranslate2 OPUS-MT translation models (`%LOCALAPPDATA%\VoxenTranslationModels`
    /// in production). Kept separate from the ASR GGUF model directory and never overwritten.
    pub translation_models_dir: PathBuf,
    /// Platform resource directory (used for a bundled NeMo runtime in release builds).
    pub resource_dir: Option<PathBuf>,
    /// Development fallback allows discovering the research runtime archive; disable in tests.
    pub allow_dev_runtime_search: bool,
}

impl AppPaths {
    pub fn from_dirs(config_dir: PathBuf, data_dir: PathBuf) -> Self {
        let settings_file = config_dir.join("settings.json");
        let database_file = data_dir.join("voxen.db");
        let models_dir = std::env::var_os("VOXEN_MODELS_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| data_dir.join("models"));
        let translation_models_dir = std::env::var_os("VOXEN_TRANSLATION_MODELS_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| data_dir.join("translation-models"));
        Self {
            config_dir,
            data_dir,
            settings_file,
            database_file,
            models_dir,
            translation_models_dir,
            resource_dir: None,
            allow_dev_runtime_search: true,
        }
    }

    pub fn resolve<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Result<Self, AppError> {
        let config_dir = app
            .path()
            .app_config_dir()
            .map_err(|e| AppError::io("Failed to resolve app config directory", e))?;
        let data_dir = app
            .path()
            .app_data_dir()
            .map_err(|e| AppError::io("Failed to resolve app data directory", e))?;
        let resource_dir = app.path().resource_dir().ok();
        let translation_override = std::env::var_os("VOXEN_TRANSLATION_MODELS_DIR");
        let mut paths = Self::from_dirs(config_dir, data_dir);
        if app.config().identifier == "com.voxen.lite" {
            // Keep session rows out of the full edition's persistent library.
            paths.database_file = PathBuf::from(":memory:");
            if std::env::var_os("VOXEN_MODELS_DIR").is_none() {
                paths.models_dir = app
                    .path()
                    .data_dir()
                    .map_err(|e| AppError::io("Failed to resolve shared models", e))?
                    .join("com.voxen.desktop")
                    .join("models");
            }
        }
        paths.resource_dir = resource_dir;
        if translation_override.is_none() {
            let local = std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(|| paths.data_dir.clone());
            paths.translation_models_dir = local.join("VoxenTranslationModels");
        }
        Ok(paths)
    }

    pub fn ensure_directories(&self) -> Result<(), AppError> {
        fs::create_dir_all(&self.config_dir)
            .map_err(|e| AppError::io("Failed to create config directory", e))?;
        fs::create_dir_all(&self.data_dir)
            .map_err(|e| AppError::io("Failed to create data directory", e))?;
        fs::create_dir_all(&self.models_dir)
            .map_err(|e| AppError::io("Failed to create models directory", e))?;
        fs::create_dir_all(&self.translation_models_dir)
            .map_err(|e| AppError::io("Failed to create translation models directory", e))?;
        Ok(())
    }
}
