pub mod download;
pub mod verify;

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::AppError;

pub const PRIMARY_MODEL_ID: &str = "nemotron-streaming-en-0.6b-q8_0";
pub const MULTILINGUAL_MODEL_ID: &str = "nemotron-3.5-asr-streaming-0.6b-q8_0";
pub const COMPANION_MODEL_ID: &str = "parakeet-tdt-0.6b-v3-q8_0";

/// Models this build can actually load and run through NeMo-Speech.cpp v0.3.1.
pub fn model_supports_inference(model_id: &str) -> bool {
    model_id == PRIMARY_MODEL_ID || model_id == MULTILINGUAL_MODEL_ID
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelSource {
    pub label: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelDescriptor {
    pub id: String,
    pub name: String,
    pub role: String,
    pub architecture: String,
    pub quantization: String,
    pub runtime: String,
    pub languages: Vec<String>,
    pub streaming: bool,
    pub license: String,
    pub license_url: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub filename: String,
    pub sources: Vec<ModelSource>,
    pub notes: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ModelInstallState {
    Installed,
    Missing,
    SizeMismatch,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    #[serde(flatten)]
    pub descriptor: ModelDescriptor,
    pub installed: bool,
    pub status: ModelInstallState,
    pub path: Option<String>,
    pub actual_size_bytes: Option<u64>,
    /// Whether the bundled native runtime can perform inference with this model.
    pub inference_supported: bool,
    /// Human-readable compatibility statement; no unsupported capability is claimed.
    pub compatibility_note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelsResponse {
    pub default_model_id: String,
    pub models_dir: String,
    pub models: Vec<ModelInfo>,
}

fn source(label: &str, url: &str) -> ModelSource {
    ModelSource {
        label: label.to_string(),
        url: url.to_string(),
    }
}

fn builtin_descriptors() -> Vec<ModelDescriptor> {
    vec![
        ModelDescriptor {
            id: PRIMARY_MODEL_ID.to_string(),
            name: "Nemotron Speech Streaming EN 0.6B".to_string(),
            role: "Primary live engine".to_string(),
            architecture: "Cache-Aware FastConformer-RNNT".to_string(),
            quantization: "Q8_0".to_string(),
            runtime: "NeMo-Speech.cpp v0.3.1".to_string(),
            languages: vec!["en".to_string()],
            streaming: true,
            license: "NVIDIA Open Model License".to_string(),
            license_url: "https://www.nvidia.com/en-us/agreements/enterprise-software/nvidia-open-model-license/".to_string(),
            size_bytes: 699_872_960,
            sha256: "d9a01898d2a611c8764e23a1c2f45e70bbd5a425dc4de93692ac951dd603812d".to_string(),
            filename: "nemotron-speech-streaming-en-0.6b.q8_0.gguf".to_string(),
            sources: vec![
                source(
                    "ModelScope mirror (NVIDIA weights)",
                    "https://www.modelscope.cn/models/nv-community/nemotron-speech-streaming-en-0.6b/resolve/master/nemotron-speech-streaming-en-0.6b.q8_0.gguf",
                ),
                source(
                    "NVIDIA (Hugging Face)",
                    "https://huggingface.co/nvidia/nemotron-speech-streaming-en-0.6b/resolve/main/nemotron-speech-streaming-en-0.6b.q8_0.gguf",
                ),
            ],
            notes: "Native cache-aware streaming English model (80/160/560/1120 ms chunks) with punctuation and capitalization. Recommended primary live engine for manual English on CUDA (CPU fallback supported by the runtime). Weight distribution requires the NVIDIA Open Model License notice and agreement copy.".to_string(),
        },
        ModelDescriptor {
            id: MULTILINGUAL_MODEL_ID.to_string(),
            name: "Nemotron 3.5 ASR Streaming 0.6B".to_string(),
            role: "Multilingual live engine".to_string(),
            architecture: "Cache-Aware FastConformer-RNNT (Multilingual, LangID prompt)".to_string(),
            quantization: "Q8_0".to_string(),
            runtime: "NeMo-Speech.cpp v0.3.1".to_string(),
            languages: vec![
                "en".to_string(),
                "zh-CN".to_string(),
                "ja".to_string(),
                "de".to_string(),
                "pt".to_string(),
                "fr".to_string(),
                "es".to_string(),
                "ko".to_string(),
            ],
            streaming: true,
            license: "NVIDIA Open Model License (OpenMDW 1.1)".to_string(),
            license_url: "https://openmdw.ai/license/1-1/".to_string(),
            size_bytes: 741_548_352,
            sha256: "a5c435f294eea8f88ce68dd27b8c3bfea7f777cb2fbba04fcd30eaa555f429ae".to_string(),
            filename: "nemotron-3.5-asr-streaming-0.6b.q8_0.gguf".to_string(),
            sources: vec![
                source(
                    "Hugging Face mirror (hf-mirror.com)",
                    "https://hf-mirror.com/nvidia/nemotron-3.5-asr-streaming-0.6b/resolve/1c8deaecc64b91f034d73e08dd8b64625eb3395d/nemotron-3.5-asr-streaming-0.6b.q8_0.gguf",
                ),
                source(
                    "NVIDIA (Hugging Face)",
                    "https://huggingface.co/nvidia/nemotron-3.5-asr-streaming-0.6b/resolve/1c8deaecc64b91f034d73e08dd8b64625eb3395d/nemotron-3.5-asr-streaming-0.6b.q8_0.gguf",
                ),
            ],
            notes: "Multilingual cache-aware streaming model supporting 40 language-locales; Voxen exposes explicit manual recognition for English, Simplified Chinese, Japanese, German, Portuguese, French, Spanish and Korean. Prompt-conditioned manual language selection only. The seven non-English manual languages use this model; manual English uses the existing English model. Requires the NVIDIA Open Model License (OpenMDW 1.1) acceptance; weights are downloaded separately and are not bundled.".to_string(),
        },
        ModelDescriptor {
            id: COMPANION_MODEL_ID.to_string(),
            name: "Parakeet TDT 0.6B v3".to_string(),
            role: "Accuracy companion (offline)".to_string(),
            architecture: "FastConformer-TDT".to_string(),
            quantization: "Q8_0".to_string(),
            runtime: "NeMo-Speech.cpp v0.3.1".to_string(),
            languages: vec!["en".to_string()],
            streaming: false,
            license: "CC-BY-4.0".to_string(),
            license_url: "https://creativecommons.org/licenses/by/4.0/legalcode.en".to_string(),
            size_bytes: 713_975_456,
            sha256: "e3880d0aaaaf2c308ea2c35016b2b895c423eb3fda924c1b463d1c19b7f4d32e".to_string(),
            filename: "parakeet-tdt-0.6b-v3.q8_0.gguf".to_string(),
            sources: vec![
                source(
                    "ModelScope mirror (NVIDIA weights)",
                    "https://www.modelscope.cn/models/nv-community/parakeet-tdt-0.6b-v3/resolve/master/parakeet-tdt-0.6b-v3.q8_0.gguf",
                ),
                source(
                    "NVIDIA (Hugging Face)",
                    "https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3/resolve/main/parakeet-tdt-0.6b-v3.q8_0.gguf",
                ),
            ],
            notes: "Offline-only model for accuracy/export passes. Must be segmented at pauses (recommended <=25 s); do not feed long raw files directly. Attribution required under CC-BY-4.0.".to_string(),
        },
    ]
}

pub struct ModelRegistry {
    models_dir: PathBuf,
    descriptors: Vec<ModelDescriptor>,
}

impl ModelRegistry {
    pub fn new(models_dir: PathBuf) -> Self {
        Self {
            models_dir,
            descriptors: builtin_descriptors(),
        }
    }

    pub fn models_dir(&self) -> &Path {
        &self.models_dir
    }

    pub fn default_model_id(&self) -> &'static str {
        PRIMARY_MODEL_ID
    }

    pub fn contains(&self, model_id: &str) -> bool {
        self.descriptors.iter().any(|d| d.id == model_id)
    }

    pub fn descriptor(&self, model_id: &str) -> Result<&ModelDescriptor, AppError> {
        self.descriptors
            .iter()
            .find(|d| d.id == model_id)
            .ok_or_else(|| AppError::unknown_model(model_id))
    }

    pub fn model_path(&self, descriptor: &ModelDescriptor) -> PathBuf {
        self.models_dir.join(&descriptor.filename)
    }

    pub fn resolve_selection(&self, selection: &str) -> Result<&ModelDescriptor, AppError> {
        let target = if selection == "auto" {
            PRIMARY_MODEL_ID
        } else {
            selection
        };
        self.descriptors
            .iter()
            .find(|d| d.id == target)
            .ok_or_else(|| AppError::unknown_model(selection))
    }

    pub fn list(&self) -> Vec<ModelInfo> {
        self.descriptors
            .iter()
            .map(|descriptor| self.info_for(descriptor))
            .collect()
    }

    pub fn get(&self, model_id: &str) -> Result<ModelInfo, AppError> {
        let descriptor = self
            .descriptors
            .iter()
            .find(|d| d.id == model_id)
            .ok_or_else(|| AppError::unknown_model(model_id))?;
        Ok(self.info_for(descriptor))
    }

    pub fn response(&self) -> ModelsResponse {
        ModelsResponse {
            default_model_id: self.default_model_id().to_string(),
            models_dir: self.models_dir.to_string_lossy().to_string(),
            models: self.list(),
        }
    }

    fn info_for(&self, descriptor: &ModelDescriptor) -> ModelInfo {
        let path = self.models_dir.join(&descriptor.filename);
        let actual_size = fs::metadata(&path)
            .ok()
            .filter(|meta| meta.is_file())
            .map(|meta| meta.len());
        let (status, installed) = classify_install(actual_size, descriptor.size_bytes);
        let inference_supported = model_supports_inference(&descriptor.id);
        let compatibility_note = if descriptor.id == MULTILINGUAL_MODEL_ID {
            "Supported by the bundled NeMo-Speech.cpp v0.3.1 runtime (CUDA with explicit CPU fallback); explicit manual language prompts verified in Phase 10."
                .to_string()
        } else if inference_supported {
            "Supported by the bundled NeMo-Speech.cpp runtime (CUDA with explicit CPU fallback)."
                .to_string()
        } else {
            "Registered for metadata, license and download only — inference for this model is not implemented or tested in this build."
                .to_string()
        };
        ModelInfo {
            descriptor: descriptor.clone(),
            installed,
            status,
            path: actual_size.map(|_| path.to_string_lossy().to_string()),
            actual_size_bytes: actual_size,
            inference_supported,
            compatibility_note,
        }
    }
}

/// Size-based availability check for startup; full SHA-256 verification happens when a
/// model is downloaded or imported, not on every status query.
fn classify_install(actual_size: Option<u64>, expected_size: u64) -> (ModelInstallState, bool) {
    match actual_size {
        None => (ModelInstallState::Missing, false),
        Some(size) if size == expected_size => (ModelInstallState::Installed, true),
        Some(_) => (ModelInstallState::SizeMismatch, false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn registry_lists_primary_multilingual_and_companion_with_expected_metadata() {
        let dir = tempdir().expect("tempdir");
        let registry = ModelRegistry::new(dir.path().to_path_buf());
        let response = registry.response();
        assert_eq!(response.default_model_id, PRIMARY_MODEL_ID);
        assert_eq!(response.models.len(), 3);
        let primary = &response.models[0];
        assert_eq!(primary.descriptor.id, PRIMARY_MODEL_ID);
        assert!(primary.descriptor.streaming);
        assert_eq!(primary.descriptor.quantization, "Q8_0");
        assert_eq!(primary.descriptor.license, "NVIDIA Open Model License");
        assert_eq!(primary.descriptor.sha256.len(), 64);
        assert!(!primary.installed);
        assert_eq!(primary.status, ModelInstallState::Missing);
        assert!(primary.inference_supported);
        assert!(primary.compatibility_note.contains("NeMo-Speech.cpp"));

        let multilingual = &response.models[1];
        assert_eq!(multilingual.descriptor.id, MULTILINGUAL_MODEL_ID);
        assert_eq!(multilingual.descriptor.size_bytes, 741_548_352);
        assert_eq!(
            multilingual.descriptor.sha256,
            "a5c435f294eea8f88ce68dd27b8c3bfea7f777cb2fbba04fcd30eaa555f429ae"
        );
        assert_eq!(
            multilingual.descriptor.filename,
            "nemotron-3.5-asr-streaming-0.6b.q8_0.gguf"
        );
        assert_eq!(
            multilingual.descriptor.languages,
            vec!["en", "zh-CN", "ja", "de", "pt", "fr", "es", "ko"]
        );
        assert!(multilingual.descriptor.streaming);
        assert!(multilingual.descriptor.license.contains("OpenMDW 1.1"));
        assert!(multilingual.inference_supported);
        assert!(multilingual.compatibility_note.contains("v0.3.1"));
        assert!(multilingual
            .compatibility_note
            .contains("manual language prompts"));
        assert!(!multilingual.compatibility_note.contains("Auto Detect"));
        assert!(!multilingual.descriptor.notes.contains("Auto Detect"));
        assert!(!multilingual
            .descriptor
            .notes
            .contains("automatic language detection"));
        assert_eq!(multilingual.descriptor.sources.len(), 2);

        let companion = &response.models[2];
        assert_eq!(companion.descriptor.id, COMPANION_MODEL_ID);
        assert!(!companion.inference_supported);
        assert!(companion.compatibility_note.contains("not implemented"));
        assert!(model_supports_inference(PRIMARY_MODEL_ID));
        assert!(model_supports_inference(MULTILINGUAL_MODEL_ID));
        assert!(!model_supports_inference(COMPANION_MODEL_ID));
    }

    #[test]
    fn auto_selection_resolves_to_primary_and_unknown_is_rejected() {
        let dir = tempdir().expect("tempdir");
        let registry = ModelRegistry::new(dir.path().to_path_buf());
        assert_eq!(
            registry.resolve_selection("auto").expect("auto").id,
            PRIMARY_MODEL_ID
        );
        assert_eq!(
            registry
                .resolve_selection(COMPANION_MODEL_ID)
                .expect("companion")
                .id,
            COMPANION_MODEL_ID
        );
        let err = registry
            .resolve_selection("missing-model")
            .expect_err("unknown");
        assert_eq!(err.code, "unknown_model");
    }

    #[test]
    fn install_state_distinguishes_missing_size_mismatch_and_installed() {
        assert_eq!(
            classify_install(None, 100),
            (ModelInstallState::Missing, false)
        );
        assert_eq!(
            classify_install(Some(10), 100),
            (ModelInstallState::SizeMismatch, false)
        );
        assert_eq!(
            classify_install(Some(100), 100),
            (ModelInstallState::Installed, true)
        );
    }

    #[test]
    fn registry_detects_missing_directory_and_file() {
        let dir = tempdir().expect("tempdir");
        let registry = ModelRegistry::new(dir.path().join("models"));
        let info = registry.get(PRIMARY_MODEL_ID).expect("get");
        assert_eq!(info.status, ModelInstallState::Missing);
        assert!(info.path.is_none());

        let unknown = registry.get("nope").expect_err("unknown");
        assert_eq!(unknown.code, "unknown_model");
    }
}
