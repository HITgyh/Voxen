use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::AppError;
use crate::settings::AppSettings;

/// JSON settings persistence with atomic temp-file replacement.
pub struct SettingsStore {
    path: PathBuf,
}

impl SettingsStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// Load settings. A missing file or unreadable/corrupt JSON yields defaults so the
    /// application can still start; corrupt files are preserved beside the original.
    pub fn load(&self) -> Result<AppSettings, AppError> {
        if !self.path.exists() {
            return Ok(AppSettings::default());
        }
        let raw = match fs::read_to_string(&self.path) {
            Ok(raw) => raw,
            Err(error) => {
                return Err(AppError::io("Failed to read settings file", error));
            }
        };
        match serde_json::from_str::<AppSettings>(&raw) {
            Ok(mut settings) => {
                settings.sanitize();
                Ok(settings)
            }
            Err(_) => {
                let _ = self.backup_corrupt_file();
                Ok(AppSettings::default())
            }
        }
    }

    pub fn save(&self, settings: &AppSettings) -> Result<(), AppError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| AppError::io("Failed to create settings directory", e))?;
        }
        let json = serde_json::to_string_pretty(settings)?;
        let tmp_path = self.temp_path();
        fs::write(&tmp_path, json.as_bytes())
            .map_err(|e| AppError::io("Failed to write temporary settings file", e))?;
        if let Err(error) = fs::rename(&tmp_path, &self.path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(AppError::io("Failed to replace settings file", error));
        }
        Ok(())
    }

    fn temp_path(&self) -> PathBuf {
        let mut tmp = self.path.clone().into_os_string();
        tmp.push(".tmp");
        PathBuf::from(tmp)
    }

    fn backup_corrupt_file(&self) -> std::io::Result<()> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or_default();
        let backup = self.path.with_extension(format!("json.corrupt-{stamp}"));
        fs::rename(&self.path, backup)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{AudioMode, ThemePreference};
    use tempfile::tempdir;

    #[test]
    fn missing_file_returns_defaults_without_creating_file() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("nested").join("settings.json");
        let store = SettingsStore::new(path.clone());
        let settings = store.load().expect("load");
        assert_eq!(settings, AppSettings::default());
        assert!(!path.exists());
    }

    #[test]
    fn save_and_reload_round_trip() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("nested").join("settings.json");
        let store = SettingsStore::new(path.clone());
        let settings = AppSettings {
            theme: ThemePreference::Dark,
            audio: crate::settings::AudioSettings {
                mode: AudioMode::System,
                ..Default::default()
            },
            model: crate::settings::ModelSettings {
                selection: "nemotron-streaming-en-0.6b-q8_0".to_string(),
            },
            subtitle: crate::settings::SubtitleSettings {
                font_size: 42,
                ..Default::default()
            },
            ..AppSettings::default()
        };

        store.save(&settings).expect("save");
        assert!(path.exists());
        let loaded = store.load().expect("load");
        assert_eq!(loaded, settings);
    }

    #[test]
    fn legacy_auto_recognition_language_repairs_to_english_on_load() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("settings.json");
        fs::write(
            &path,
            r#"{"language":"zh-CN","recognitionLanguage":"auto"}"#,
        )
        .expect("write legacy settings");
        let store = SettingsStore::new(path.clone());
        let loaded = store.load().expect("load");
        assert_eq!(loaded.language, "zh-CN");
        assert_eq!(loaded.recognition_language, "en");
        store.save(&loaded).expect("save repaired");
        let reloaded = store.load().expect("reload");
        assert_eq!(reloaded.recognition_language, "en");
    }

    #[test]
    fn save_clamps_values_through_sanitize_on_reload() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("settings.json");
        let store = SettingsStore::new(path);
        let settings = AppSettings {
            subtitle: crate::settings::SubtitleSettings {
                font_size: 900,
                ..Default::default()
            },
            ..AppSettings::default()
        };
        store.save(&settings).expect("save");
        let loaded = store.load().expect("load");
        assert_eq!(loaded.subtitle.font_size, 96);
    }

    #[test]
    fn corrupt_file_falls_back_to_defaults_and_is_backed_up() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("settings.json");
        fs::write(&path, "{ not valid json").expect("write corrupt");
        let store = SettingsStore::new(path.clone());
        let loaded = store.load().expect("load");
        assert_eq!(loaded, AppSettings::default());
        assert!(!path.exists());
        let backups = fs::read_dir(dir.path())
            .expect("read dir")
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().contains("corrupt"))
            .count();
        assert_eq!(backups, 1);
    }

    #[test]
    fn overwrite_existing_file_works() {
        let dir = tempdir().expect("tempdir");
        let store = SettingsStore::new(dir.path().join("settings.json"));
        let first = AppSettings {
            theme: ThemePreference::Light,
            ..AppSettings::default()
        };
        store.save(&first).expect("save 1");
        let second = AppSettings {
            theme: ThemePreference::Dark,
            ..AppSettings::default()
        };
        store.save(&second).expect("save 2");
        assert_eq!(store.load().expect("load"), second);
    }
}
