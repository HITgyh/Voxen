//! Supported translation routes for the eight manual ASR recognition languages.
//!
//! The routes are explicitly fixed by the validated T1 PoC; no automatic
//! language detection or LLM routing is involved. Korean has no supported
//! translation route.

pub const TRANSLATION_TARGET_LANGUAGE: &str = "zh-CN";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StageSpec {
    pub model_id: &'static str,
    pub target_token: Option<&'static str>,
    pub beam_size: u32,
    /// The exact `source_lang` value from the model's tokenizer_config.json.
    /// sacremoses' MosesPunctNormalizer uses it to select quote/number rules.
    pub normalization_language: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RouteSpec {
    pub source_language: &'static str,
    pub target_language: &'static str,
    pub label: &'static str,
    pub passthrough: bool,
    pub stages: &'static [StageSpec],
}

const MODEL_EN_ZH: StageSpec = StageSpec {
    model_id: "opus-mt-en-zh",
    target_token: Some(">>cmn_Hans<<"),
    beam_size: 1,
    normalization_language: "eng",
};
const MODEL_DE_ZH: StageSpec = StageSpec {
    model_id: "opus-mt-de-ZH",
    target_token: Some(">>zh_CN<<"),
    beam_size: 4,
    normalization_language: "de",
};
const MODEL_ES_ZH: StageSpec = StageSpec {
    model_id: "opus-tatoeba-es-zh",
    target_token: Some(">>cmn_Hans<<"),
    beam_size: 4,
    normalization_language: "spa",
};
const MODEL_JA_EN: StageSpec = StageSpec {
    model_id: "opus-mt-ja-en",
    target_token: None,
    beam_size: 1,
    normalization_language: "ja",
};
const MODEL_ROMANCE_EN: StageSpec = StageSpec {
    model_id: "opus-mt-ROMANCE-en",
    target_token: None,
    beam_size: 1,
    normalization_language: "other",
};
const MODEL_FR_EN: StageSpec = StageSpec {
    model_id: "opus-mt-fr-en",
    target_token: None,
    beam_size: 1,
    normalization_language: "fr",
};

static EN_STAGES: [StageSpec; 1] = [MODEL_EN_ZH];
static DE_STAGES: [StageSpec; 1] = [MODEL_DE_ZH];
static ES_STAGES: [StageSpec; 1] = [MODEL_ES_ZH];
static ZH_STAGES: [StageSpec; 0] = [];
static JA_STAGES: [StageSpec; 2] = [MODEL_JA_EN, MODEL_EN_ZH];
static PT_STAGES: [StageSpec; 2] = [MODEL_ROMANCE_EN, MODEL_EN_ZH];
static FR_STAGES: [StageSpec; 2] = [MODEL_FR_EN, MODEL_EN_ZH];

const ROUTE_EN: RouteSpec = RouteSpec {
    source_language: "en",
    target_language: TRANSLATION_TARGET_LANGUAGE,
    label: "en→zh",
    passthrough: false,
    stages: &EN_STAGES,
};
const ROUTE_DE: RouteSpec = RouteSpec {
    source_language: "de",
    target_language: TRANSLATION_TARGET_LANGUAGE,
    label: "de→zh",
    passthrough: false,
    stages: &DE_STAGES,
};
const ROUTE_ES: RouteSpec = RouteSpec {
    source_language: "es",
    target_language: TRANSLATION_TARGET_LANGUAGE,
    label: "es→zh",
    passthrough: false,
    stages: &ES_STAGES,
};
const ROUTE_ZH: RouteSpec = RouteSpec {
    source_language: "zh-CN",
    target_language: TRANSLATION_TARGET_LANGUAGE,
    label: "zh passthrough",
    passthrough: true,
    stages: &ZH_STAGES,
};
const ROUTE_JA: RouteSpec = RouteSpec {
    source_language: "ja",
    target_language: TRANSLATION_TARGET_LANGUAGE,
    label: "ja→en→zh",
    passthrough: false,
    stages: &JA_STAGES,
};
const ROUTE_PT: RouteSpec = RouteSpec {
    source_language: "pt",
    target_language: TRANSLATION_TARGET_LANGUAGE,
    label: "pt→en→zh",
    passthrough: false,
    stages: &PT_STAGES,
};
const ROUTE_FR: RouteSpec = RouteSpec {
    source_language: "fr",
    target_language: TRANSLATION_TARGET_LANGUAGE,
    label: "fr→en→zh",
    passthrough: false,
    stages: &FR_STAGES,
};

/// Map an explicit manual recognition language to its translation route.
/// Korean and unknown values return `None` (translation unavailable).
pub fn route_for_language(language: &str) -> Option<&'static RouteSpec> {
    match language.trim() {
        "en" => Some(&ROUTE_EN),
        "de" => Some(&ROUTE_DE),
        "es" => Some(&ROUTE_ES),
        "zh-CN" | "zh" => Some(&ROUTE_ZH),
        "ja" => Some(&ROUTE_JA),
        "pt" => Some(&ROUTE_PT),
        "fr" => Some(&ROUTE_FR),
        _ => None,
    }
}

/// Load configuration for a single physical model directory. Shared stage-2
/// `opus-mt-en-zh` always uses the same target token and beam size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelLoadSpec {
    pub model_id: &'static str,
    pub target_token: Option<&'static str>,
    pub beam_size: u32,
}

pub fn model_load_spec(model_id: &str) -> Option<ModelLoadSpec> {
    match model_id {
        "opus-mt-en-zh" => Some(ModelLoadSpec {
            model_id: "opus-mt-en-zh",
            target_token: Some(">>cmn_Hans<<"),
            beam_size: 1,
        }),
        "opus-mt-de-ZH" => Some(ModelLoadSpec {
            model_id: "opus-mt-de-ZH",
            target_token: Some(">>zh_CN<<"),
            beam_size: 4,
        }),
        "opus-tatoeba-es-zh" => Some(ModelLoadSpec {
            model_id: "opus-tatoeba-es-zh",
            target_token: Some(">>cmn_Hans<<"),
            beam_size: 4,
        }),
        "opus-mt-ja-en" => Some(ModelLoadSpec {
            model_id: "opus-mt-ja-en",
            target_token: None,
            beam_size: 1,
        }),
        "opus-mt-ROMANCE-en" => Some(ModelLoadSpec {
            model_id: "opus-mt-ROMANCE-en",
            target_token: None,
            beam_size: 1,
        }),
        "opus-mt-fr-en" => Some(ModelLoadSpec {
            model_id: "opus-mt-fr-en",
            target_token: None,
            beam_size: 1,
        }),
        _ => None,
    }
}

/// Deduplicated list of model ids required by a route (the shared en→zh model
/// appears once for pivot routes).
pub fn required_models(route: &RouteSpec) -> Vec<&'static str> {
    let mut ids = Vec::new();
    for stage in route.stages {
        if !ids.contains(&stage.model_id) {
            ids.push(stage.model_id);
        }
    }
    ids
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_match_the_supported_language_matrix() {
        assert_eq!(route_for_language("en").unwrap().stages.len(), 1);
        assert_eq!(
            route_for_language("de").unwrap().stages[0].model_id,
            "opus-mt-de-ZH"
        );
        assert_eq!(
            route_for_language("de").unwrap().stages[0].target_token,
            Some(">>zh_CN<<")
        );
        assert_eq!(
            route_for_language("es").unwrap().stages[0].model_id,
            "opus-tatoeba-es-zh"
        );
        assert_eq!(route_for_language("es").unwrap().stages[0].beam_size, 4);

        for (lang, stage1) in [
            ("ja", "opus-mt-ja-en"),
            ("pt", "opus-mt-ROMANCE-en"),
            ("fr", "opus-mt-fr-en"),
        ] {
            let route = route_for_language(lang).unwrap();
            assert_eq!(route.stages.len(), 2, "{lang}");
            assert_eq!(route.stages[0].model_id, stage1);
            assert_eq!(route.stages[1].model_id, "opus-mt-en-zh");
            assert_eq!(route.stages[1].target_token, Some(">>cmn_Hans<<"));
            assert_eq!(route.stages[1].beam_size, 1);
            assert_eq!(required_models(route), vec![stage1, "opus-mt-en-zh"]);
            assert!(!route.passthrough);
        }

        let zh = route_for_language("zh-CN").unwrap();
        assert!(zh.passthrough);
        assert!(zh.stages.is_empty());
        assert!(route_for_language("zh").unwrap().passthrough);

        // Korean translation is intentionally not provided.
        assert!(route_for_language("ko").is_none());
        assert!(route_for_language("").is_none());
        assert!(route_for_language("auto").is_none());
    }

    #[test]
    fn shared_stage_two_is_loaded_once_per_route() {
        let route = route_for_language("ja").unwrap();
        assert_eq!(required_models(route).len(), 2);
        assert_eq!(model_load_spec("opus-mt-en-zh").unwrap().beam_size, 1);
        assert_eq!(
            model_load_spec("opus-mt-en-zh").unwrap().target_token,
            Some(">>cmn_Hans<<")
        );
        assert!(model_load_spec("opus-mt-ko-en").is_none());
    }
}
