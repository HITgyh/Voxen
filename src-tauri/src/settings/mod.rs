pub mod store;

use serde::{Deserialize, Serialize};

use crate::audio::vad::VadConfig;

pub const CURRENT_SETTINGS_VERSION: u32 = 1;
pub const DEFAULT_LANGUAGE: &str = crate::i18n::Locale::EN_US;
pub const SUPPORTED_LANGUAGES: [&str; 2] = [crate::i18n::Locale::EN_US, crate::i18n::Locale::ZH_CN];
pub const AUTO_MODEL_SELECTION: &str = "auto";

fn default_language() -> String {
    DEFAULT_LANGUAGE.to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemePreference {
    #[default]
    System,
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AudioMode {
    #[default]
    Application,
    Device,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum BackendPreference {
    #[default]
    Auto,
    Cuda,
    Cpu,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AudioSettings {
    pub mode: AudioMode,
    pub device_id: Option<String>,
    pub device_name: Option<String>,
    pub application_id: Option<String>,
    pub application_name: Option<String>,
    pub vad: VadConfig,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            mode: AudioMode::Application,
            device_id: None,
            device_name: None,
            application_id: None,
            application_name: None,
            vad: VadConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ModelSettings {
    /// Either "auto" or a model id from the registry.
    pub selection: String,
}

impl Default for ModelSettings {
    fn default() -> Self {
        Self {
            selection: AUTO_MODEL_SELECTION.to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct InferenceSettings {
    pub backend: BackendPreference,
    pub device_index: u32,
}

impl Default for InferenceSettings {
    fn default() -> Self {
        Self {
            backend: BackendPreference::Auto,
            device_index: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SubtitleDisplayMode {
    #[default]
    Captions,
    Transcript,
}

/// How original and translated text are shown in live transcript/subtitles
/// while optional translation is enabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TranslationDisplayMode {
    Original,
    #[default]
    Bilingual,
    Translation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SubtitleTextAlign {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SubtitleVerticalAlign {
    Top,
    Center,
    #[default]
    Bottom,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SubtitleSettings {
    pub font_family: String,
    pub font_size: u32,
    pub hide_after_seconds: u32,
    pub font_weight: u32,
    pub font_color: String,
    pub text_align: SubtitleTextAlign,
    pub line_height: f32,
    pub background_color: String,
    pub background_opacity: f32,
    pub window_opacity: f32,
    pub width: u32,
    pub height: u32,
    pub padding: u32,
    pub border_radius: u32,
    pub vertical_align: SubtitleVerticalAlign,
    pub max_lines: u32,
    pub display_mode: SubtitleDisplayMode,
    pub show_previous: bool,
    pub always_on_top: bool,
    pub auto_scroll: bool,
    pub follow_latest: bool,
    pub click_through: bool,
    /// Persisted overlay top-left position in physical screen coordinates.
    pub overlay_x: Option<i32>,
    pub overlay_y: Option<i32>,
}

impl Default for SubtitleSettings {
    fn default() -> Self {
        Self {
            font_family: "Segoe UI Variable".to_string(),
            font_size: 18,
            hide_after_seconds: 0,
            font_weight: 600,
            font_color: "#ffffff".to_string(),
            text_align: SubtitleTextAlign::Center,
            line_height: 1.35,
            background_color: "#0b0d12".to_string(),
            background_opacity: 0.72,
            window_opacity: 1.0,
            width: 900,
            height: 260,
            padding: 16,
            border_radius: 16,
            vertical_align: SubtitleVerticalAlign::Bottom,
            max_lines: 5,
            display_mode: SubtitleDisplayMode::Captions,
            show_previous: true,
            always_on_top: true,
            auto_scroll: true,
            follow_latest: true,
            click_through: false,
            overlay_x: None,
            overlay_y: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct StorageSettings {
    pub persist_sessions: bool,
    pub history_limit: u32,
}

impl Default for StorageSettings {
    fn default() -> Self {
        Self {
            persist_sessions: true,
            history_limit: 200,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct StartupSettings {
    /// Mirrors the HKCU Run registration managed by the backend.
    pub start_with_windows: bool,
    /// Minimize the main window on launch. Recording is never auto-started.
    pub start_minimized: bool,
    /// Explicitly restore the floating subtitle window on launch.
    pub restore_overlay: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ShortcutSettings {
    pub start_stop: String,
    pub toggle_overlay: String,
    pub show_main: String,
    pub toggle_follow: String,
}

impl Default for ShortcutSettings {
    fn default() -> Self {
        Self::for_edition(crate::edition::current())
    }
}

impl ShortcutSettings {
    pub fn for_edition(edition: crate::edition::Edition) -> Self {
        if edition.preview || edition.lite {
            return Self {
                start_stop: String::new(),
                toggle_overlay: String::new(),
                show_main: String::new(),
                toggle_follow: String::new(),
            };
        }
        Self {
            start_stop: "Ctrl+Shift+R".to_string(),
            toggle_overlay: "Ctrl+Shift+O".to_string(),
            show_main: "Ctrl+Shift+V".to_string(),
            toggle_follow: "Ctrl+Shift+P".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct VocabularySettings {
    /// Apply conservative post-processing vocabulary corrections to finalized
    /// transcript display/export. Raw ASR text is always preserved.
    pub correction_enabled: bool,
}

impl Default for VocabularySettings {
    fn default() -> Self {
        Self {
            correction_enabled: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct WindowSettings {
    pub main_x: Option<i32>,
    pub main_y: Option<i32>,
    pub main_width: Option<u32>,
    pub main_height: Option<u32>,
    pub quick_x: Option<i32>,
    pub quick_y: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct OnboardingSettings {
    /// Legacy/summary flag: true once the NVIDIA model notice has been accepted.
    pub model_notice_accepted: bool,
    /// Model ids whose license notice the user has explicitly accepted.
    pub accepted_model_ids: Vec<String>,
    /// Timestamp (ms since Unix epoch) of the most recent license acceptance.
    pub model_notice_accepted_at_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub version: u32,
    pub theme: ThemePreference,
    /// Interface locale (`en-US` or `zh-CN`), independent from ASR recognition.
    pub language: String,
    /// Manually selected ASR recognition language: `en` (default), `zh-CN`,
    /// `ja`, `de`, `pt`, `fr`, `es`, or `ko`. Independent from the interface
    /// locale.
    pub recognition_language: String,
    pub audio: AudioSettings,
    pub model: ModelSettings,
    pub inference: InferenceSettings,
    pub subtitle: SubtitleSettings,
    pub storage: StorageSettings,
    pub startup: StartupSettings,
    pub shortcuts: ShortcutSettings,
    pub vocabulary: VocabularySettings,
    pub window: WindowSettings,
    pub onboarding: OnboardingSettings,
    /// Optional local translation is off by default and never affects ASR.
    pub translation_enabled: bool,
    /// Original / Bilingual / Translation display when translation is enabled.
    pub subtitle_display_mode: TranslationDisplayMode,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            version: CURRENT_SETTINGS_VERSION,
            theme: ThemePreference::System,
            language: default_language(),
            recognition_language: crate::language::DEFAULT_RECOGNITION_LANGUAGE.to_string(),
            audio: AudioSettings::default(),
            model: ModelSettings::default(),
            inference: InferenceSettings::default(),
            subtitle: SubtitleSettings::default(),
            storage: StorageSettings::default(),
            startup: StartupSettings::default(),
            shortcuts: ShortcutSettings::default(),
            vocabulary: VocabularySettings::default(),
            window: WindowSettings::default(),
            onboarding: OnboardingSettings::default(),
            translation_enabled: false,
            subtitle_display_mode: TranslationDisplayMode::Bilingual,
        }
    }
}

impl AppSettings {
    /// Clamp or reset values that could break the UI or downstream pipeline.
    /// Model selection is validated against the registry by the command layer.
    pub fn sanitize(&mut self) {
        self.version = CURRENT_SETTINGS_VERSION;
        // Interface locale only; ASR recognition language is a separate manual
        // setting below. Legacy settings stored "en"; migrate it to "en-US"
        // without touching any other preference.
        let language = self.language.trim();
        self.language = if language == "en" {
            DEFAULT_LANGUAGE.to_string()
        } else if SUPPORTED_LANGUAGES.contains(&language) {
            language.to_string()
        } else {
            DEFAULT_LANGUAGE.to_string()
        };

        // Recognition language is independent from the interface language.
        self.recognition_language =
            crate::language::sanitize_recognition_language(&self.recognition_language);

        let selection = self.model.selection.trim().to_string();
        if selection.is_empty() {
            self.model.selection = AUTO_MODEL_SELECTION.to_string();
        } else {
            self.model.selection = selection;
        }

        let trimmed_opt = |value: &Option<String>| -> Option<String> {
            value
                .as_ref()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        };
        self.audio.device_id = trimmed_opt(&self.audio.device_id);
        self.audio.device_name = trimmed_opt(&self.audio.device_name);
        self.audio.application_id = trimmed_opt(&self.audio.application_id);
        self.audio.application_name = trimmed_opt(&self.audio.application_name);
        self.audio.vad = self.audio.vad.clone().sanitized();

        let subtitle_defaults = SubtitleSettings::default();
        let sub = &mut self.subtitle;
        sub.font_family = sub.font_family.trim().to_string();
        if sub.font_family.is_empty() {
            sub.font_family = subtitle_defaults.font_family;
        }
        if !matches!(sub.hide_after_seconds, 0 | 2 | 3 | 5 | 10) {
            sub.hide_after_seconds = 0;
        }
        sub.font_size = sub.font_size.clamp(12, 96);
        if !is_hex_color(&sub.font_color) {
            sub.font_color = subtitle_defaults.font_color;
        } else {
            sub.font_color = sub.font_color.to_ascii_lowercase();
        }
        if !is_hex_color(&sub.background_color) {
            sub.background_color = subtitle_defaults.background_color;
        } else {
            sub.background_color = sub.background_color.to_ascii_lowercase();
        }
        sub.background_opacity =
            clamp_unit(sub.background_opacity, subtitle_defaults.background_opacity);
        sub.window_opacity = clamp_unit(sub.window_opacity, subtitle_defaults.window_opacity);
        sub.width = sub.width.clamp(240, 1600);
        sub.height = sub.height.clamp(64, 600);
        sub.font_weight = sub.font_weight.clamp(100, 900);
        if !sub.line_height.is_finite() {
            sub.line_height = subtitle_defaults.line_height;
        }
        sub.line_height = sub.line_height.clamp(0.9, 2.5);
        sub.padding = sub.padding.min(64);
        sub.border_radius = sub.border_radius.min(48);
        sub.max_lines = sub.max_lines.clamp(1, 12);

        self.storage.history_limit = self.storage.history_limit.clamp(10, 1000);

        // Shortcut strings are trimmed and bounded here; syntactic validation and
        // duplicate detection happen in the shortcut layer before registration.
        let shortcut_fields = [
            &mut self.shortcuts.start_stop,
            &mut self.shortcuts.toggle_overlay,
            &mut self.shortcuts.show_main,
            &mut self.shortcuts.toggle_follow,
        ];
        for field in shortcut_fields {
            *field = field.trim().chars().take(64).collect();
        }

        let win = &mut self.window;
        if let Some(width) = win.main_width {
            win.main_width = Some(width.clamp(1024, 7680));
        }
        if let Some(height) = win.main_height {
            win.main_height = Some(height.clamp(680, 4320));
        }
        win.main_x = win.main_x.map(|v| v.clamp(-100_000, 100_000));
        win.main_y = win.main_y.map(|v| v.clamp(-100_000, 100_000));
        win.quick_x = win.quick_x.map(|v| v.clamp(-100_000, 100_000));
        win.quick_y = win.quick_y.map(|v| v.clamp(-100_000, 100_000));

        self.onboarding.accepted_model_ids = self
            .onboarding
            .accepted_model_ids
            .iter()
            .map(|id| id.trim().to_string())
            .filter(|id| !id.is_empty())
            .collect();
        self.onboarding.accepted_model_ids.sort();
        self.onboarding.accepted_model_ids.dedup();
    }

    pub fn accepts_model_license(&self, model_id: &str) -> bool {
        self.onboarding
            .accepted_model_ids
            .iter()
            .any(|id| id == model_id)
            || (model_id == "nemotron-streaming-en-0.6b-q8_0"
                && self.onboarding.model_notice_accepted)
    }
}

fn clamp_unit(value: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        fallback
    }
}

fn is_hex_color(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value[1..].chars().all(|c| c.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid() {
        let mut settings = AppSettings::default();
        let before = settings.clone();
        settings.sanitize();
        assert_eq!(settings, before);
        assert_eq!(settings.language, "en-US");
        assert_eq!(settings.recognition_language, "en");
        assert_eq!(settings.model.selection, "auto");
        assert_eq!(settings.audio.mode, AudioMode::Application);
        assert!(!settings.translation_enabled);
        assert_eq!(
            settings.subtitle_display_mode,
            TranslationDisplayMode::Bilingual
        );
    }

    #[test]
    fn multilingual_license_requires_its_own_explicit_acceptance() {
        let mut settings = AppSettings::default();
        // Legacy English notice acceptance covers only the original English model.
        settings.onboarding.model_notice_accepted = true;
        assert!(settings.accepts_model_license(crate::models::PRIMARY_MODEL_ID));
        assert!(!settings.accepts_model_license(crate::models::MULTILINGUAL_MODEL_ID));

        settings
            .onboarding
            .accepted_model_ids
            .push(crate::models::MULTILINGUAL_MODEL_ID.to_string());
        assert!(settings.accepts_model_license(crate::models::MULTILINGUAL_MODEL_ID));
        assert!(!settings.accepts_model_license(crate::models::COMPANION_MODEL_ID));
    }

    #[test]
    fn recognition_language_is_separate_from_interface_locale_and_round_trips() {
        // Legacy settings without the field default to English for compatibility.
        let legacy = r#"{"language":"zh-CN","theme":"dark"}"#;
        let decoded: AppSettings = serde_json::from_str(legacy).expect("legacy decode");
        assert_eq!(decoded.language, "zh-CN");
        assert_eq!(decoded.recognition_language, "en");

        for value in ["en", "zh-CN", "ja", "de", "pt", "fr", "es", "ko"] {
            let mut settings = AppSettings {
                language: "zh-CN".to_string(),
                recognition_language: value.to_string(),
                ..AppSettings::default()
            };
            settings.sanitize();
            assert_eq!(settings.recognition_language, value);
            // Changing the interface locale never changes recognition language.
            settings.language = "en-US".to_string();
            settings.sanitize();
            assert_eq!(settings.recognition_language, value);
            let json = serde_json::to_value(&settings).expect("serialize");
            assert_eq!(json["recognitionLanguage"], value);
            assert_eq!(json["language"], "en-US");
        }

        // Unknown values and the removed auto-detection value fall back to English.
        for legacy_value in ["klingon", "auto", "", "AUTO"] {
            let mut invalid = AppSettings {
                recognition_language: legacy_value.to_string(),
                ..AppSettings::default()
            };
            invalid.sanitize();
            assert_eq!(invalid.recognition_language, "en", "{legacy_value:?}");
        }

        // A persisted v0.2 Phase 10 JSON containing auto is repaired on load.
        let old = r#"{"language":"zh-CN","recognitionLanguage":"auto"}"#;
        let mut decoded: AppSettings = serde_json::from_str(old).expect("old decode");
        assert_eq!(decoded.recognition_language, "auto");
        decoded.sanitize();
        assert_eq!(decoded.recognition_language, "en");
        assert_eq!(decoded.language, "zh-CN");
    }

    #[test]
    fn sanitize_clamps_and_repairs_invalid_values() {
        let mut settings = AppSettings {
            language: "fr".to_string(),
            subtitle: SubtitleSettings {
                font_size: 500,
                font_color: "red".to_string(),
                background_opacity: 4.0,
                window_opacity: f32::NAN,
                width: 10,
                height: 9000,
                ..Default::default()
            },
            storage: StorageSettings {
                history_limit: 1,
                ..Default::default()
            },
            audio: AudioSettings {
                device_id: Some("   ".to_string()),
                ..Default::default()
            },
            ..AppSettings::default()
        };
        settings.sanitize();

        assert_eq!(settings.language, "en-US");
        assert_eq!(settings.subtitle.font_size, 96);
        assert_eq!(settings.subtitle.font_color, "#ffffff");
        assert_eq!(settings.subtitle.background_opacity, 1.0);
        assert_eq!(settings.subtitle.window_opacity, 1.0);
        assert_eq!(settings.subtitle.width, 240);
        assert_eq!(settings.subtitle.height, 600);
        assert_eq!(settings.storage.history_limit, 10);
        assert_eq!(settings.audio.device_id, None);
    }

    #[test]
    fn subtitle_extensions_default_sanitize_and_remain_backward_compatible() {
        let defaults = SubtitleSettings::default();
        assert_eq!(defaults.font_weight, 600);
        assert_eq!(defaults.text_align, SubtitleTextAlign::Center);
        assert_eq!(defaults.line_height, 1.35);
        assert_eq!(defaults.padding, 16);
        assert_eq!(defaults.border_radius, 16);
        assert_eq!(defaults.vertical_align, SubtitleVerticalAlign::Bottom);
        assert_eq!(defaults.max_lines, 5);
        assert_eq!(defaults.display_mode, SubtitleDisplayMode::Captions);
        assert!(defaults.show_previous);
        assert!(defaults.always_on_top);
        assert!(defaults.auto_scroll);
        assert!(defaults.follow_latest);
        assert!(!defaults.click_through);
        assert_eq!(defaults.overlay_x, None);
        assert_eq!(defaults.overlay_y, None);

        let mut settings = AppSettings {
            subtitle: SubtitleSettings {
                font_weight: 5000,
                line_height: f32::NAN,
                padding: 999,
                border_radius: 999,
                max_lines: 0,
                ..Default::default()
            },
            ..AppSettings::default()
        };
        settings.sanitize();
        assert_eq!(settings.subtitle.font_weight, 900);
        assert_eq!(settings.subtitle.line_height, 1.35);
        assert_eq!(settings.subtitle.padding, 64);
        assert_eq!(settings.subtitle.border_radius, 48);
        assert_eq!(settings.subtitle.max_lines, 1);

        // Old Phase 1-4 settings JSON lacks the new fields; defaults fill them.
        let legacy = r#"{"version":1,"subtitle":{"fontSize":36,"clickThrough":true,"width":800,"height":200,"overlayX":-1200,"overlayY":-40}}"#;
        let decoded: AppSettings = serde_json::from_str(legacy).expect("legacy settings");
        assert_eq!(decoded.subtitle.font_size, 36);
        assert!(decoded.subtitle.click_through);
        assert_eq!(decoded.subtitle.width, 800);
        assert_eq!(decoded.subtitle.overlay_x, Some(-1200));
        assert_eq!(decoded.subtitle.overlay_y, Some(-40));
        assert_eq!(decoded.subtitle.display_mode, SubtitleDisplayMode::Captions);
        assert!(decoded.subtitle.always_on_top);
        assert_eq!(decoded.subtitle.font_weight, 600);

        // New behavior fields round-trip through JSON.
        let mut changed = AppSettings::default();
        changed.subtitle.display_mode = SubtitleDisplayMode::Transcript;
        changed.subtitle.show_previous = false;
        changed.subtitle.always_on_top = false;
        changed.subtitle.auto_scroll = false;
        changed.subtitle.follow_latest = false;
        changed.subtitle.text_align = SubtitleTextAlign::Left;
        changed.subtitle.vertical_align = SubtitleVerticalAlign::Top;
        let json = serde_json::to_string(&changed).expect("serialize");
        let decoded: AppSettings = serde_json::from_str(&json).expect("decode");
        assert_eq!(decoded.subtitle, changed.subtitle);
        let value = serde_json::to_value(&changed.subtitle).expect("value");
        assert_eq!(value["displayMode"], "transcript");
        assert_eq!(value["alwaysOnTop"], false);
        assert_eq!(value["clickThrough"], false);
    }

    #[test]
    fn json_round_trip_and_missing_fields_use_defaults() {
        let settings = AppSettings::default();
        let json = serde_json::to_string(&settings).expect("serialize");
        let decoded: AppSettings = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(settings, decoded);

        let partial = r#"{"theme":"dark","subtitle":{"fontSize":44}}"#;
        let decoded: AppSettings = serde_json::from_str(partial).expect("partial");
        assert_eq!(decoded.theme, ThemePreference::Dark);
        assert_eq!(decoded.subtitle.font_size, 44);
        assert_eq!(decoded.subtitle.width, 900);
        assert_eq!(decoded.model.selection, "auto");
    }

    #[test]
    fn phase6_settings_defaults_sanitize_and_round_trip() {
        let defaults = AppSettings::default();
        assert_eq!(defaults.shortcuts.start_stop, "Ctrl+Shift+R");
        assert_eq!(defaults.shortcuts.toggle_overlay, "Ctrl+Shift+O");
        assert_eq!(defaults.shortcuts.show_main, "Ctrl+Shift+V");
        assert_eq!(defaults.shortcuts.toggle_follow, "Ctrl+Shift+P");
        assert!(defaults.vocabulary.correction_enabled);
        assert!(!defaults.startup.start_with_windows);
        assert!(!defaults.startup.start_minimized);
        assert!(!defaults.startup.restore_overlay);
        assert_eq!(defaults.window, WindowSettings::default());

        let mut modified = AppSettings::default();
        modified.shortcuts.start_stop = "  Ctrl+Alt+K  ".to_string();
        modified.startup.start_with_windows = true;
        modified.startup.restore_overlay = true;
        modified.window = WindowSettings {
            main_x: Some(-1920),
            main_y: Some(120),
            main_width: Some(400),
            main_height: Some(9000),
            ..WindowSettings::default()
        };
        modified.sanitize();
        assert_eq!(modified.shortcuts.start_stop, "Ctrl+Alt+K");
        assert_eq!(modified.window.main_width, Some(1024));
        assert_eq!(modified.window.main_height, Some(4320));

        // Settings written by Phase 5 (no shortcuts/vocabulary/window) stay valid.
        let legacy =
            r#"{"version":1,"startup":{"startMinimized":true},"subtitle":{"fontSize":32}}"#;
        let decoded: AppSettings = serde_json::from_str(legacy).expect("legacy decode");
        assert!(decoded.startup.start_minimized);
        assert!(!decoded.startup.start_with_windows);
        assert_eq!(decoded.shortcuts.start_stop, "Ctrl+Shift+R");
        assert!(decoded.vocabulary.correction_enabled);
        assert_eq!(decoded.window.main_x, None);

        let json = serde_json::to_string(&modified).expect("serialize");
        let round_trip: AppSettings = serde_json::from_str(&json).expect("decode");
        assert_eq!(round_trip.startup, modified.startup);
        assert_eq!(round_trip.shortcuts, modified.shortcuts);
        assert_eq!(round_trip.window, modified.window);
    }

    #[test]
    fn interface_language_supports_en_us_zh_cn_and_legacy_en() {
        assert_eq!(AppSettings::default().language, "en-US");
        let mut zh = AppSettings {
            language: "zh-CN".to_string(),
            ..AppSettings::default()
        };
        zh.sanitize();
        assert_eq!(zh.language, "zh-CN");

        let mut legacy = AppSettings {
            language: "en".to_string(),
            ..AppSettings::default()
        };
        legacy.sanitize();
        assert_eq!(legacy.language, "en-US");

        let mut unsupported = AppSettings {
            language: "fr".to_string(),
            ..AppSettings::default()
        };
        unsupported.sanitize();
        assert_eq!(unsupported.language, "en-US");

        let decoded: AppSettings = serde_json::from_str(r#"{"language":"zh-CN"}"#).expect("json");
        assert_eq!(decoded.language, "zh-CN");
        let old: AppSettings =
            serde_json::from_str(r#"{"version":1,"language":"en"}"#).expect("legacy");
        let mut old = old;
        old.sanitize();
        assert_eq!(old.language, "en-US");
    }

    #[test]
    fn translation_settings_default_off_bilingual_and_round_trip() {
        let defaults = AppSettings::default();
        assert!(!defaults.translation_enabled);
        assert_eq!(
            defaults.subtitle_display_mode,
            TranslationDisplayMode::Bilingual
        );
        let value = serde_json::to_value(&defaults).expect("json");
        assert_eq!(value["translationEnabled"], false);
        assert_eq!(value["subtitleDisplayMode"], "bilingual");

        // Legacy settings without translation fields load with safe defaults.
        let legacy = r#"{"version":1,"language":"zh-CN","recognitionLanguage":"ja"}"#;
        let decoded: AppSettings = serde_json::from_str(legacy).expect("legacy");
        assert!(!decoded.translation_enabled);
        assert_eq!(
            decoded.subtitle_display_mode,
            TranslationDisplayMode::Bilingual
        );

        for (mode, text) in [
            (TranslationDisplayMode::Original, "original"),
            (TranslationDisplayMode::Bilingual, "bilingual"),
            (TranslationDisplayMode::Translation, "translation"),
        ] {
            let mut settings = AppSettings {
                translation_enabled: true,
                subtitle_display_mode: mode,
                ..AppSettings::default()
            };
            settings.sanitize();
            assert_eq!(settings.subtitle_display_mode, mode);
            let json = serde_json::to_string(&settings).expect("serialize");
            let round_trip: AppSettings = serde_json::from_str(&json).expect("deserialize");
            assert!(round_trip.translation_enabled);
            assert_eq!(round_trip.subtitle_display_mode, mode);
            let serialized = serde_json::to_value(&settings).expect("value");
            assert_eq!(serialized["subtitleDisplayMode"], text);
        }
    }
}
