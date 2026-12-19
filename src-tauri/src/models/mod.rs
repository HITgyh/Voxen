pub mod download;
pub(crate) mod lease;
pub mod verify;

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::models::verify::{verify_model_file, ModelVerification};

pub const PRIMARY_MODEL_ID: &str = "nemotron-streaming-en-0.6b-q8_0";
pub const MULTILINGUAL_MODEL_ID: &str = "nemotron-3.5-asr-streaming-0.6b-q8_0";
pub const COMPANION_MODEL_ID: &str = "parakeet-tdt-0.6b-v3-q8_0";

/// Models this build can actually load and run through NeMo-Speech.cpp v0.3.1.
pub fn model_supports_inference(model_id: &str) -> bool {
    model_id == PRIMARY_MODEL_ID || model_id == MULTILINGUAL_MODEL_ID
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum ModelKind {
    #[default]
    Asr,
    Translation,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelFileDescriptor {
    pub filename: String,
    pub size_bytes: u64,
    pub sha256: String,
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
    /// `asr` for NeMo-Speech.cpp GGUF models, `translation` for native
    /// CTranslate2 OPUS-MT model directories.
    #[serde(default)]
    pub kind: ModelKind,
    /// Pinned per-file metadata for directory-based translation models.
    #[serde(default)]
    pub files: Vec<ModelFileDescriptor>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ModelInstallState {
    Installed,
    Missing,
    SizeMismatch,
    /// Full size + SHA-256 verification failed for an installed model.
    Corrupt,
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
            kind: ModelKind::Asr,
            files: Vec::new(),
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
            kind: ModelKind::Asr,
            files: Vec::new(),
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
            kind: ModelKind::Asr,
            files: Vec::new(),
        },
    ]
}

/// Pinned native CTranslate2 OPUS-MT translation model catalog (Apache-2.0).
/// Weights are downloaded separately and are never bundled in the installer.
fn translation_descriptors() -> Vec<ModelDescriptor> {
    serde_json::from_str(include_str!("../translation/catalog.json"))
        .expect("embedded translation model catalog must be valid JSON")
}

pub struct ModelRegistry {
    models_dir: PathBuf,
    translation_models_dir: PathBuf,
    descriptors: Vec<ModelDescriptor>,
    integrity_overrides: Mutex<HashMap<String, ModelInstallState>>,
}

impl ModelRegistry {
    pub fn new(models_dir: PathBuf) -> Self {
        let translation_models_dir = models_dir.join("translation");
        Self::new_with_translation(models_dir, translation_models_dir)
    }

    pub fn new_with_translation(models_dir: PathBuf, translation_models_dir: PathBuf) -> Self {
        let mut descriptors = builtin_descriptors();
        descriptors.extend(translation_descriptors());
        Self {
            models_dir,
            translation_models_dir,
            descriptors,
            integrity_overrides: Mutex::new(HashMap::new()),
        }
    }

    pub fn models_dir(&self) -> &Path {
        &self.models_dir
    }

    pub fn translation_models_dir(&self) -> &Path {
        &self.translation_models_dir
    }

    /// Record a full-verification failure so status queries do not report a
    /// same-size corrupted translation model as installed.
    pub fn mark_integrity_state(&self, model_id: &str, state: Option<ModelInstallState>) {
        let mut guard = self
            .integrity_overrides
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        match state {
            Some(value) => {
                guard.insert(model_id.to_string(), value);
            }
            None => {
                guard.remove(model_id);
            }
        }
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
        if descriptor.kind == ModelKind::Translation {
            self.translation_models_dir.join(&descriptor.filename)
        } else {
            self.models_dir.join(&descriptor.filename)
        }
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
        if descriptor.kind == ModelKind::Translation {
            let path = self.translation_models_dir.join(&descriptor.filename);
            let (mut status, mut installed, actual_size) =
                classify_translation_install(&path, &descriptor.files);
            if installed {
                let override_state = self
                    .integrity_overrides
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(&descriptor.id)
                    .copied();
                if let Some(state) = override_state {
                    status = state;
                    installed = false;
                }
            }
            let has_path = path.is_dir();
            return ModelInfo {
                descriptor: descriptor.clone(),
                installed,
                status,
                path: if has_path {
                    Some(path.to_string_lossy().to_string())
                } else {
                    None
                },
                actual_size_bytes: actual_size,
                inference_supported: true,
                compatibility_note: "Native CPU INT8 translation via CTranslate2 4.9.3. Loaded and reused by the independent Translation worker when translation is enabled.".to_string(),
            };
        }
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

fn classify_translation_install(
    directory: &Path,
    files: &[ModelFileDescriptor],
) -> (ModelInstallState, bool, Option<u64>) {
    if !directory.is_dir() {
        return (ModelInstallState::Missing, false, None);
    }
    let mut any = false;
    let mut missing = false;
    let mut mismatch = false;
    let mut total = 0u64;
    for file in files {
        match fs::metadata(directory.join(&file.filename)) {
            Ok(meta) if meta.is_file() => {
                any = true;
                total += meta.len();
                if meta.len() != file.size_bytes {
                    mismatch = true;
                }
            }
            _ => {
                missing = true;
            }
        }
    }
    if !any {
        (ModelInstallState::Missing, false, None)
    } else if missing || mismatch {
        (ModelInstallState::SizeMismatch, false, Some(total))
    } else {
        (ModelInstallState::Installed, true, Some(total))
    }
}

/// Full per-file size + SHA-256 verification for a directory-based translation model.
pub fn verify_translation_model(
    descriptor: &ModelDescriptor,
    directory: &Path,
) -> ModelVerification {
    let expected_size_bytes = descriptor.size_bytes;
    let expected_sha256 = descriptor.sha256.to_lowercase();
    if !directory.is_dir() {
        return ModelVerification {
            valid: false,
            expected_size_bytes,
            actual_size_bytes: None,
            expected_sha256,
            actual_sha256: None,
            message: format!(
                "Model directory not found at {}. Download it in Model Manager.",
                directory.display()
            ),
        };
    }
    if descriptor.files.is_empty() {
        return ModelVerification {
            valid: false,
            expected_size_bytes,
            actual_size_bytes: None,
            expected_sha256,
            actual_sha256: None,
            message: "Translation model catalog entry has no pinned files.".to_string(),
        };
    }
    let mut actual_total = 0u64;
    for file in &descriptor.files {
        let path = directory.join(&file.filename);
        match fs::metadata(&path) {
            Ok(meta) if meta.is_file() => actual_total += meta.len(),
            _ => {
                return ModelVerification {
                    valid: false,
                    expected_size_bytes,
                    actual_size_bytes: None,
                    expected_sha256,
                    actual_sha256: None,
                    message: format!(
                        "Required model file missing: {}. Remove and re-download {} in Model Manager.",
                        path.display(),
                        descriptor.name
                    ),
                };
            }
        }
    }
    for file in &descriptor.files {
        let path = directory.join(&file.filename);
        let result = verify_model_file(&path, file.size_bytes, &file.sha256);
        if !result.valid {
            return ModelVerification {
                valid: false,
                expected_size_bytes,
                actual_size_bytes: Some(actual_total),
                expected_sha256,
                actual_sha256: result.actual_sha256,
                message: format!("{}: {}", file.filename, result.message),
            };
        }
    }
    ModelVerification {
        valid: true,
        expected_size_bytes,
        actual_size_bytes: Some(actual_total),
        expected_sha256,
        actual_sha256: Some(descriptor.sha256.to_lowercase()),
        message: format!(
            "All {} model files verified (size and SHA-256 match).",
            descriptor.files.len()
        ),
    }
}

/// Look up one of the built-in translation model descriptors by id.
pub fn translation_descriptor(model_id: &str) -> Option<ModelDescriptor> {
    translation_descriptors()
        .into_iter()
        .find(|descriptor| descriptor.id == model_id)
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
        assert_eq!(response.models.len(), 9);
        let primary = response
            .models
            .iter()
            .find(|model| model.descriptor.id == PRIMARY_MODEL_ID)
            .expect("primary");
        assert_eq!(primary.descriptor.kind, ModelKind::Asr);
        assert_eq!(primary.descriptor.id, PRIMARY_MODEL_ID);
        assert!(primary.descriptor.streaming);
        assert_eq!(primary.descriptor.quantization, "Q8_0");
        assert_eq!(primary.descriptor.license, "NVIDIA Open Model License");
        assert_eq!(primary.descriptor.sha256.len(), 64);
        assert!(!primary.installed);
        assert_eq!(primary.status, ModelInstallState::Missing);
        assert!(primary.inference_supported);
        assert!(primary.compatibility_note.contains("NeMo-Speech.cpp"));

        let multilingual = response
            .models
            .iter()
            .find(|model| model.descriptor.id == MULTILINGUAL_MODEL_ID)
            .expect("multilingual");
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

        let companion = response
            .models
            .iter()
            .find(|model| model.descriptor.id == COMPANION_MODEL_ID)
            .expect("companion");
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

    #[test]
    fn translation_models_are_registered_individually_with_shared_en_zh_and_apache_license() {
        let dir = tempdir().expect("tempdir");
        let registry = ModelRegistry::new(dir.path().to_path_buf());
        let response = registry.response();
        let expected = [
            "opus-mt-en-zh",
            "opus-mt-de-ZH",
            "opus-tatoeba-es-zh",
            "opus-mt-ja-en",
            "opus-mt-ROMANCE-en",
            "opus-mt-fr-en",
        ];
        for id in expected {
            let info = response
                .models
                .iter()
                .find(|model| model.descriptor.id == id)
                .unwrap_or_else(|| panic!("missing translation model {id}"));
            assert_eq!(info.descriptor.kind, ModelKind::Translation);
            assert_eq!(info.descriptor.license, "Apache-2.0");
            assert_eq!(info.descriptor.filename, id);
            assert_eq!(info.status, ModelInstallState::Missing);
            assert!(!info.installed);
            assert!(info.inference_supported);
            assert!(!info.descriptor.files.is_empty());
            assert!(info
                .descriptor
                .files
                .iter()
                .any(|file| file.filename == "model.bin"));
            assert!(info
                .descriptor
                .files
                .iter()
                .any(|file| file.filename == "LICENSE-APACHE-2.0.txt"));
            let total: u64 = info
                .descriptor
                .files
                .iter()
                .map(|file| file.size_bytes)
                .sum();
            assert_eq!(info.descriptor.size_bytes, total);
        }
        // Korean stage-1 model is intentionally not registered.
        assert!(registry.descriptor("opus-mt-ko-en").is_err());
        // Shared en-zh exists exactly once and is used by pivot manifests.
        let en_zh_count = response
            .models
            .iter()
            .filter(|model| model.descriptor.id == "opus-mt-en-zh")
            .count();
        assert_eq!(en_zh_count, 1);
        let en_zh = registry.descriptor("opus-mt-en-zh").unwrap();
        assert_eq!(
            en_zh.sha256,
            "cf4edfd70334511fed9d7609a88b131865fb9277aec6beb04f4baa5f7e0a9540"
        );
        let model_bin = en_zh
            .files
            .iter()
            .find(|file| file.filename == "model.bin")
            .unwrap();
        assert_eq!(
            model_bin.sha256,
            "327584c20bb83c7e89d595bcfa30b6ef3771c10816f707e892c4bbb1f808a8fb"
        );
    }

    #[test]
    fn translation_integrity_states_cover_missing_partial_corrupt_and_verified() {
        let dir = tempdir().expect("tempdir");
        let translation_dir = dir.path().join("translation-models");
        let registry =
            ModelRegistry::new_with_translation(dir.path().join("models"), translation_dir.clone());
        let descriptor = registry.descriptor("opus-mt-en-zh").unwrap().clone();
        let model_dir = translation_dir.join(&descriptor.filename);

        // Missing directory.
        let missing = registry.get("opus-mt-en-zh").unwrap();
        assert_eq!(missing.status, ModelInstallState::Missing);
        assert!(!missing.installed);

        // Partial directory with missing files.
        fs::create_dir_all(&model_dir).unwrap();
        fs::write(model_dir.join("config.json"), vec![0u8; 233]).unwrap();
        let partial = registry.get("opus-mt-en-zh").unwrap();
        assert_eq!(partial.status, ModelInstallState::SizeMismatch);
        assert!(!partial.installed);
        assert!(partial.path.is_some());

        // Full same-size layout is listed as installed until full verification
        // fails or is explicitly marked corrupt.
        fs::remove_dir_all(&model_dir).unwrap();
        fs::create_dir_all(&model_dir).unwrap();
        for file in &descriptor.files {
            fs::write(
                model_dir.join(&file.filename),
                vec![0u8; file.size_bytes as usize],
            )
            .unwrap();
        }
        let size_ok = registry.get("opus-mt-en-zh").unwrap();
        assert_eq!(size_ok.status, ModelInstallState::Installed);
        assert!(size_ok.installed);
        let verification = verify_translation_model(&descriptor, &model_dir);
        assert!(!verification.valid);
        assert!(verification.message.contains("checksum mismatch"));
        registry.mark_integrity_state("opus-mt-en-zh", Some(ModelInstallState::Corrupt));
        let corrupt = registry.get("opus-mt-en-zh").unwrap();
        assert_eq!(corrupt.status, ModelInstallState::Corrupt);
        assert!(!corrupt.installed);
        registry.mark_integrity_state("opus-mt-en-zh", None);
        assert_eq!(
            registry.get("opus-mt-en-zh").unwrap().status,
            ModelInstallState::Installed
        );
    }

    #[test]
    fn translation_file_verification_succeeds_for_exact_hashes() {
        let dir = tempdir().expect("tempdir");
        let content = b"hello";
        let sha = crate::models::verify::sha256_file;
        fs::write(dir.path().join("only.txt"), content).unwrap();
        let actual = sha(&dir.path().join("only.txt")).unwrap();
        let descriptor = ModelDescriptor {
            id: "mini".to_string(),
            name: "Mini".to_string(),
            role: "test".to_string(),
            architecture: "test".to_string(),
            quantization: "INT8".to_string(),
            runtime: "test".to_string(),
            languages: vec!["en".to_string()],
            streaming: false,
            license: "Apache-2.0".to_string(),
            license_url: "https://www.apache.org/licenses/LICENSE-2.0".to_string(),
            size_bytes: content.len() as u64,
            sha256: actual.clone(),
            filename: "mini".to_string(),
            sources: Vec::new(),
            notes: String::new(),
            kind: ModelKind::Translation,
            files: vec![ModelFileDescriptor {
                filename: "only.txt".to_string(),
                size_bytes: content.len() as u64,
                sha256: actual,
            }],
        };
        let result = verify_translation_model(&descriptor, dir.path());
        assert!(result.valid, "{}", result.message);
        fs::write(dir.path().join("only.txt"), b"HELLO").unwrap();
        let corrupt = verify_translation_model(&descriptor, dir.path());
        assert!(!corrupt.valid);
        assert!(corrupt.message.contains("only.txt"));
    }
}
