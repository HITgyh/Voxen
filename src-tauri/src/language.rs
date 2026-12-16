//! Recognition-language settings, model routing and runtime prompt mapping.
//!
//! Voxen supports explicit manual recognition-language selection only.
//! Recognition language is independent from the interface locale
//! (`en-US` / `zh-CN`). Values persisted in settings are restricted to the
//! eight supported manual recognition languages below.

use crate::models::{MULTILINGUAL_MODEL_ID, PRIMARY_MODEL_ID};

pub const DEFAULT_RECOGNITION_LANGUAGE: &str = "en";

/// The exact settings values accepted for `recognitionLanguage`.
pub const SUPPORTED_RECOGNITION_LANGUAGES: [&str; 8] =
    ["en", "zh-CN", "ja", "de", "pt", "fr", "es", "ko"];

pub fn sanitize_recognition_language(value: &str) -> String {
    let trimmed = value.trim();
    if is_supported_recognition_language(trimmed) {
        trimmed.to_string()
    } else {
        // Covers missing legacy values (including the removed auto-detection
        // value) and any unknown/corrupt setting with the English default.
        DEFAULT_RECOGNITION_LANGUAGE.to_string()
    }
}

pub fn is_supported_recognition_language(value: &str) -> bool {
    SUPPORTED_RECOGNITION_LANGUAGES.contains(&value)
}

/// Manual English keeps using the existing English-only model; the other seven
/// manual languages use the multilingual Nemotron 3.5 model. Invalid values
/// safely fall back to English routing.
pub fn model_id_for_recognition_language(language: &str) -> &'static str {
    match sanitize_recognition_language(language).as_str() {
        "en" => PRIMARY_MODEL_ID,
        _ => MULTILINGUAL_MODEL_ID,
    }
}

/// Exact manual language prompt key for the loaded model, or `None` to keep
/// the runtime default (used by the English-only model). The multilingual model
/// always receives an explicit manual locale—never the runtime's automatic
/// detection prompt/fallback.
pub fn runtime_language_prompt(model_id: &str, language: &str) -> Option<&'static str> {
    if model_id != MULTILINGUAL_MODEL_ID {
        return None;
    }
    match sanitize_recognition_language(language).as_str() {
        "en" => Some("en-US"),
        "zh-CN" => Some("zh-CN"),
        "ja" => Some("ja-JP"),
        "de" => Some("de-DE"),
        "pt" => Some("pt-BR"),
        "fr" => Some("fr-FR"),
        "es" => Some("es-ES"),
        "ko" => Some("ko-KR"),
        // Unreachable after sanitize, kept explicit as an English manual
        // locale rather than an automatic-selection request.
        _ => Some("en-US"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supported_values_are_exactly_the_eight_manual_languages() {
        assert_eq!(
            SUPPORTED_RECOGNITION_LANGUAGES,
            ["en", "zh-CN", "ja", "de", "pt", "fr", "es", "ko"]
        );
        for value in SUPPORTED_RECOGNITION_LANGUAGES {
            assert_eq!(sanitize_recognition_language(value), value);
        }
        assert_eq!(sanitize_recognition_language(" zh-CN "), "zh-CN");
        assert_eq!(sanitize_recognition_language("fr"), "fr");
        assert_eq!(sanitize_recognition_language("zh"), "en");
        assert_eq!(sanitize_recognition_language("auto"), "en");
        assert_eq!(sanitize_recognition_language(""), "en");
        assert_eq!(sanitize_recognition_language("klingon"), "en");
        assert_eq!(DEFAULT_RECOGNITION_LANGUAGE, "en");
        assert!(!SUPPORTED_RECOGNITION_LANGUAGES.contains(&"auto"));
    }

    #[test]
    fn routing_sends_english_to_english_model_and_other_seven_to_multilingual() {
        assert_eq!(model_id_for_recognition_language("en"), PRIMARY_MODEL_ID);
        for language in ["zh-CN", "ja", "de", "pt", "fr", "es", "ko"] {
            assert_eq!(
                model_id_for_recognition_language(language),
                MULTILINGUAL_MODEL_ID,
                "{language} must route to Nemotron 3.5"
            );
        }
        // Invalid/legacy values safely fall back to the English route.
        for language in ["auto", "", "not-a-language"] {
            assert_eq!(
                model_id_for_recognition_language(language),
                PRIMARY_MODEL_ID
            );
        }
    }

    #[test]
    fn runtime_prompt_keys_are_manual_locales_and_never_auto() {
        assert_eq!(runtime_language_prompt(PRIMARY_MODEL_ID, "en"), None);
        assert_eq!(runtime_language_prompt(PRIMARY_MODEL_ID, "zh-CN"), None);
        assert_eq!(
            runtime_language_prompt(MULTILINGUAL_MODEL_ID, "en"),
            Some("en-US")
        );
        assert_eq!(
            runtime_language_prompt(MULTILINGUAL_MODEL_ID, "zh-CN"),
            Some("zh-CN")
        );
        assert_eq!(
            runtime_language_prompt(MULTILINGUAL_MODEL_ID, "ja"),
            Some("ja-JP")
        );
        assert_eq!(
            runtime_language_prompt(MULTILINGUAL_MODEL_ID, "de"),
            Some("de-DE")
        );
        assert_eq!(
            runtime_language_prompt(MULTILINGUAL_MODEL_ID, "pt"),
            Some("pt-BR")
        );
        assert_eq!(
            runtime_language_prompt(MULTILINGUAL_MODEL_ID, "fr"),
            Some("fr-FR")
        );
        assert_eq!(
            runtime_language_prompt(MULTILINGUAL_MODEL_ID, "es"),
            Some("es-ES")
        );
        assert_eq!(
            runtime_language_prompt(MULTILINGUAL_MODEL_ID, "ko"),
            Some("ko-KR")
        );
        // Even a legacy/unknown value must never send the runtime's detection prompt.
        assert_eq!(
            runtime_language_prompt(MULTILINGUAL_MODEL_ID, "auto"),
            Some("en-US")
        );
        assert_eq!(
            runtime_language_prompt(MULTILINGUAL_MODEL_ID, "unexpected"),
            Some("en-US")
        );
        for language in SUPPORTED_RECOGNITION_LANGUAGES {
            let prompt = runtime_language_prompt(MULTILINGUAL_MODEL_ID, language);
            assert!(prompt.is_some());
            assert_ne!(prompt, Some("auto"), "{language}");
        }
    }
}
