use serde::{Deserialize, Serialize};

use crate::asr::runtime::RuntimeInfo;
use crate::settings::BackendPreference;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AsrState {
    Unloaded,
    LoadingRuntime,
    LoadingModel,
    Ready,
    Streaming,
    Stopping,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AsrErrorInfo {
    pub code: String,
    pub message: String,
    pub at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AsrStatus {
    pub state: AsrState,
    pub runtime: RuntimeInfo,
    pub runtime_loaded: bool,
    pub runtime_version: Option<String>,
    pub runtime_path: Option<String>,
    /// GPU detected by the OS/platform probe (nvidia-smi). Not proof CUDA works.
    pub gpu_detected: bool,
    /// GPU detected AND CUDA runtime DLLs present in the runtime directory.
    pub cuda_runtime_available: bool,
    /// True only after recognizer creation succeeded on a CUDA device.
    pub cuda_initialized: bool,
    /// Native recognizer instance exists.
    pub engine_loaded: bool,
    /// Model verified and loaded, ready for streaming.
    pub model_ready: bool,
    pub model_id: Option<String>,
    /// Actual backend of the loaded engine: "cuda" or "cpu".
    pub active_backend: Option<String>,
    pub backend_preference: BackendPreference,
    pub load_time_ms: Option<u64>,
    pub active_session_id: Option<String>,
    pub last_error: Option<AsrErrorInfo>,
    pub engine_note: Option<String>,
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AsrMetrics {
    pub session_id: String,
    pub stream_id: String,
    pub model_id: String,
    pub engine: String,
    pub active_backend: String,
    pub runtime_version: Option<String>,
    pub realtime_paced: bool,
    pub audio_duration_ms: u64,
    pub processed_audio_ms: u64,
    pub runtime_load_ms: Option<u64>,
    pub model_verify_ms: Option<u64>,
    pub model_load_ms: Option<u64>,
    pub stream_open_ms: Option<u64>,
    pub wall_time_ms: u64,
    pub compute_ms: u64,
    pub rtf: f64,
    pub wall_rtf: f64,
    pub first_text_latency_ms: Option<u64>,
    pub first_text_compute_ms: Option<u64>,
    pub finalization_latency_ms: Option<u64>,
    pub partial_events: u64,
    pub final_events: u64,
    pub process_rss_mb: Option<f64>,
    pub gpu_memory_used_mb: Option<f64>,
    pub cancelled: bool,
    pub started_at_ms: u64,
    pub finished_at_ms: u64,
}

/// Per-utterance live ASR metrics emitted after each VAD utterance finishes.
/// Values are measured by the ASR worker; nothing here is simulated.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LiveAsrMetrics {
    pub session_id: String,
    pub utterance_index: u64,
    pub model_id: String,
    pub active_backend: String,
    pub runtime_version: Option<String>,
    pub reason: String,
    pub partial_events: u64,
    pub final_events: u64,
    pub audio_ms: u64,
    pub compute_ms: u64,
    pub rtf: f64,
    pub stream_open_ms: Option<u64>,
    /// Wall time from speech onset (pipeline timestamp) to first text event.
    pub first_text_latency_ms: Option<u64>,
    pub first_text_compute_ms: Option<u64>,
    /// Time from VAD endpoint notification to final result drained.
    pub finalization_latency_ms: Option<u64>,
    pub total_utterances: u64,
    pub total_partial_events: u64,
    pub total_final_events: u64,
    pub total_audio_ms: u64,
    pub total_compute_ms: u64,
    pub total_rtf: f64,
    pub at_ms: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asr_state_and_status_serialize_camel_case() {
        let json = serde_json::to_value(AsrState::LoadingModel).expect("serialize");
        assert_eq!(json, "loading_model");
        let status = AsrStatus {
            state: AsrState::Ready,
            runtime: RuntimeInfo {
                found: true,
                root_dir: None,
                bin_dir: None,
                dll_path: None,
                source: Some("test".into()),
                searched: vec![],
                required_dlls_present: true,
                missing_dlls: vec![],
                cuda_runtime_available: true,
                missing_cuda_dlls: vec![],
                notes: vec![],
            },
            runtime_loaded: true,
            runtime_version: Some("nemo-speech-asr 0.3.1".into()),
            runtime_path: None,
            gpu_detected: true,
            cuda_runtime_available: true,
            cuda_initialized: true,
            engine_loaded: true,
            model_ready: true,
            model_id: Some("nemotron".into()),
            active_backend: Some("cuda".into()),
            backend_preference: BackendPreference::Auto,
            load_time_ms: Some(1234),
            active_session_id: None,
            last_error: None,
            engine_note: None,
            updated_at_ms: 1,
        };
        let value = serde_json::to_value(&status).expect("status");
        assert_eq!(value["state"], "ready");
        assert_eq!(value["cudaInitialized"], true);
        assert_eq!(value["activeBackend"], "cuda");
        assert_eq!(value["backendPreference"], "auto");
    }
}
