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
        let shared = app
            .path()
            .data_dir()
            .map_err(|e| AppError::io("Failed to resolve shared models", e))?;
        let mut paths = Self::for_edition(config_dir, data_dir, &shared, crate::edition::current());
        paths.resource_dir = resource_dir;
        Ok(paths)
    }

    fn for_edition(
        config: PathBuf,
        data: PathBuf,
        shared: &std::path::Path,
        edition: crate::edition::Edition,
    ) -> Self {
        let mut paths = Self::from_dirs(config, data);
        if edition.lite {
            paths.database_file = PathBuf::from(":memory:");
        }
        if std::env::var_os("VOXEN_MODELS_DIR").is_none() {
            paths.models_dir = shared.join("com.voxen.desktop").join("models");
        }
        if std::env::var_os("VOXEN_TRANSLATION_MODELS_DIR").is_none() {
            let local = std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(|| shared.join("com.voxen.desktop"));
            paths.translation_models_dir = local.join("VoxenTranslationModels");
        }
        paths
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{edition::Edition, settings::ShortcutSettings};
    #[test]
    fn four_editions_share_models_but_isolate_user_state() {
        let tmp = tempfile::tempdir().unwrap();
        let ids = [
            "com.voxen.desktop",
            "com.voxen.lite",
            "com.voxen.desktop.beta",
            "com.voxen.lite.beta",
        ];
        let mut names = std::collections::HashSet::new();
        let paths = ids.map(|id| {
            let e = Edition::parse(id).unwrap();
            assert!(names.insert(e.name));
            assert!(e.validate(Some(e.name), !e.preview).is_err());
            assert!(e.validate(Some("other"), e.preview).is_err());
            let keys = ShortcutSettings::for_edition(e);
            if e.preview || e.lite {
                assert!([
                    keys.start_stop,
                    keys.toggle_overlay,
                    keys.show_main,
                    keys.toggle_follow
                ]
                .iter()
                .all(String::is_empty));
            }
            let dir = tmp.path().join(id);
            let p = AppPaths::for_edition(dir.clone(), dir, tmp.path(), e);
            fs::create_dir_all(&p.data_dir).unwrap();
            fs::write(&p.settings_file, id).unwrap();
            if e.lite {
                assert_eq!(p.database_file, PathBuf::from(":memory:"));
            } else {
                fs::write(&p.database_file, id).unwrap();
            }
            p
        });
        assert!(Edition::parse("com.voxen.unknown").is_err());
        for (p, id) in paths.iter().zip(ids) {
            assert_eq!(fs::read_to_string(&p.settings_file).unwrap(), id);
            assert_eq!(paths[0].models_dir, p.models_dir);
            assert_eq!(paths[0].translation_models_dir, p.translation_models_dir);
        }
        assert_eq!(fs::read_to_string(&paths[2].database_file).unwrap(), ids[2]);
        for p in &paths[2..] {
            fs::remove_dir_all(&p.data_dir).unwrap();
        }
        assert_eq!(fs::read_to_string(&paths[0].database_file).unwrap(), ids[0]);
        assert!(paths[1].settings_file.exists());
    }
}
