# Voxen — ASR Engine Architecture & Transcript Pipeline Design

Status: Research deliverable · 2026-12-15
Scope: Windows 11 (RTX 4060 8 GB) and macOS 15+ (Apple Silicon, 16 GB unified memory)
Companion documents: [`../ASR_MODEL_EVALUATION.md`](../ASR_MODEL_EVALUATION.md) · [`COMPATIBILITY_MATRIX.md`](COMPATIBILITY_MATRIX.md) · [`../benchmark/README.md`](../benchmark/README.md)

---

## 1. Design intent and non-negotiable constraints

Voxen is an ASR-first desktop application. The engine layer must therefore optimise, in this order:

1. **Recognition accuracy** — never trade model quality for a smaller binary by default.
2. **Low, predictable latency** — measured from captured audio to visible stable text, not just model RTF.
3. **Zero audio loss** — the capture path must never wait on inference.
4. **Long-session stability** — 60 minutes continuous, bounded memory, no drift or death spiral.
5. **One interface across platforms** — Windows and macOS may use different backends, but the Rust core and React UI see one event model.
6. **Privacy** — no network dependency on the critical path; transcripts and audio stay local unless the user explicitly exports or opts in.

The architecture separates three concerns that are commonly conflated:

| Concern | Owner | Why it matters |
|---|---|---|
| **Audio transport** | Platform capture → lock-free ring → DSP/VAD | Must never block; deterministic and lossless |
| **Recognition strategy** | Engine adapter (`native streaming`, `VAD-chunked`, `LocalAgreement`) | Only native models should be advertised as native |
| **Presentation** | Reconciler → event bus → React store / SQLite | Partial text may change; final text must be immutable |

A model adapter must never leak model-specific objects into the frontend. React renders `TranscriptEvent`s, never tensors, ONNX sessions, or CTranslate2 models.

---

## 2. System architecture

```mermaid
flowchart LR
    subgraph Platform["Platform capture layer"]
        WASAPI["Windows: WASAPI loopback<br/>(48 kHz stereo f32, event-driven)"]
        SCK["macOS: ScreenCaptureKit<br/>(SCStream audio output)"]
    end

    subgraph Capture["Capture process (Rust)"]
        CAP["Capture thread<br/>(no await, no allocation in callback)"]
        RB["Lock-free SPSC ring buffer<br/>native format, 60 s capacity"]
        RES["Downmix + resample worker<br/>→ 16 kHz mono f32, 20 ms frames"]
        SPOOL["Disk spool (optional)<br/>crash/backpressure safety"]
    end

    subgraph Speech["Speech front-end (Rust)"]
        VAD["Silero VAD (ONNX)<br/>32 ms frames + endpointing"]
        SEG["Segmenter / scheduler<br/>native | VAD-chunk | LocalAgreement"]
    end

    subgraph Engines["Pluggable ASR engines"]
        NEMO["NeMoSpeechEngine<br/>FFI → NeMo-Speech.cpp C API<br/>Nemotron Streaming / Parakeet"]
        FW["FasterWhisperEngine<br/>child process / sidecar<br/>Whisper large-v3-turbo, small.en"]
        SHERPA["SherpaOnnxEngine<br/>sherpa-rs / C API<br/>Zipformer, Parakeet ONNX"]
        QWEN["Qwen3AsrEngine (optional)<br/>offline sidecar"]
    end

    subgraph Core["Transcript core"]
        REC["Reconciler<br/>LocalAgreement, dedup, revisions"]
        BUS["Event bus (tokio broadcast)<br/>partial / final / state / metrics"]
        DB["SQLite (WAL)<br/>sessions, segments, words, metrics"]
    end

    UI["React + TypeScript UI<br/>Tauri events; idempotent store"]
    TRAY["Tray / hotkeys / settings"]

    WASAPI --> CAP
    SCK --> CAP
    CAP --> RB --> RES
    RES --> SPOOL
    RES --> VAD --> SEG
    SEG --> NEMO
    SEG --> FW
    SEG --> SHERPA
    SEG --> QWEN
    NEMO --> REC
    FW --> REC
    SHERPA --> REC
    QWEN --> REC
    REC --> BUS --> UI
    REC --> DB
    BUS --> TRAY
```

### 2.1 Why capture, DSP, and inference are separate threads

* **WASAPI loopback** delivers packets on a high-priority thread; blocking there causes glitches or dropped packets. The capture callback only copies interleaved samples into a ring buffer and returns.
* **ScreenCaptureKit** delivers `CMSampleBuffer`s on a dispatch queue. The Rust bridge copies PCM into the same ring buffer abstraction and signals a condvar; no inference work is done on the SCK queue.
* **DSP/VAD** runs on a dedicated high-priority OS thread (not the Tokio compute pool) because it is periodic and latency-sensitive. Resampling and VAD model execution are short (<5 ms per 20 ms frame on the target CPUs).
* **Inference** runs on a single GPU worker (or bounded pool) behind a bounded queue. Keeping one worker avoids VRAM contention and keeps order deterministic.

### 2.2 Audio data contract

| Stage | Format | Notes |
|---|---|---|
| Capture | Native mix format (typically 48 kHz stereo f32) | Never resampled in the capture callback |
| Ring buffer | Native frames + timestamp + sequence | 60 s at 48 kHz stereo f32 ≈ 23 MB; SPSC lock-free |
| ASR bus | 16 kHz mono f32, 20 ms frames (320 samples) | Matches Whisper, Parakeet, Nemotron, Zipformer, Silero VAD |
| Backlog | 16 kHz mono PCM16 on disk (`spool/`) | ~115 MB/hour; optional, deleted at session end |
| Model boundary | Whatever the engine requires (all candidates accept 16 kHz mono f32) | Adapter converts PCM16 back to f32 for ONNX/FFI engines |

The resampler uses a polyphase windowed-sinc (`rubato` or `soxr`) with anti-aliasing; naive linear interpolation is not acceptable for ASR quality. Timestamp accounting is done in **sample counts**, never wall-clock deltas, to avoid drift.

---

## 3. Unified ASR Engine interface (Rust)

The interface is split into a **trait** plus a **stream handle**. The handle owns the per-stream event channels so `receive_partial()` and `receive_final()` are ordinary `async` pulls and cannot lose events.

```rust
// voxen-core/src/asr/mod.rs
use std::sync::Arc;
use std::time::Duration;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

pub type EngineId = String;
pub type SegmentId = Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StreamId(pub Uuid);

/// 16 kHz mono f32 frame on the ASR bus. `samples.len()` is normally 320 (20 ms).
#[derive(Debug, Clone)]
pub struct AudioFrame {
    pub stream_id: StreamId,
    pub seq: u64,
    /// Presentation timestamp of the first sample, relative to stream start.
    pub pts_ms: u64,
    pub sample_rate: u32,
    pub channels: u16,
    pub samples: Arc<[f32]>,
}

#[derive(Debug, Clone)]
pub struct StreamParams {
    /// "en" for Voxen's English-only product mode; adapters may auto-detect if None.
    pub language: Option<String>,
    /// Ask the engine/adapter for word-level timings when available.
    pub word_timestamps: bool,
    /// Maximum segment duration before the scheduler forces an endpoint.
    pub max_segment_ms: u32,
    /// Trailing silence used by endpointing (native or adapter VAD).
    pub endpoint_silence_ms: u32,
    /// True when the caller needs low-latency partials rather than batch output.
    pub realtime: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Finality { Partial, Final }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FinalReason { Endpoint, StopRequested, Flush, MaxSegmentLength, ErrorRecovery }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranscriptWord {
    pub text: String,
    pub start_ms: u32,
    pub end_ms: u32,
    pub confidence: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartialTranscript {
    pub stream_id: StreamId,
    pub segment_id: SegmentId,
    /// Monotonic per (stream_id, segment_id). Higher revision replaces lower.
    pub revision: u64,
    pub text: String,
    /// Byte length of the prefix that the adapter considers stable (LocalAgreement);
    /// None when the engine revises the whole utterance or exposes no stability hint.
    pub stable_prefix_bytes: Option<usize>,
    pub words: Option<Vec<TranscriptWord>>,
    pub start_ms: Option<u32>,
    pub end_ms: Option<u32>,
    /// 0.0..=1.0 when the backend provides it; never fabricated from log-probs.
    pub confidence: Option<f32>,
    pub language: Option<String>,
    pub engine: EngineId,
    /// "native" means the backend produced incremental text itself.
    pub source: EventSource,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FinalTranscript {
    pub stream_id: StreamId,
    pub segment_id: SegmentId,
    pub revision: u64,
    pub text: String,
    pub words: Option<Vec<TranscriptWord>>,
    pub start_ms: Option<u32>,
    pub end_ms: Option<u32>,
    pub confidence: Option<f32>,
    pub language: Option<String>,
    pub engine: EngineId,
    pub source: EventSource,
    pub reason: FinalReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventSource {
    /// Incremental output produced by the model/runtime itself (cache-aware streaming,
    /// transducer online decoder).
    Native,
    /// Produced by Voxen's adapter around an offline model (VAD chunking,
    /// LocalAgreement rolling windows). Never labelled native.
    AdapterVadSegment,
    AdapterLocalAgreement,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AsrEvent {
    Partial(PartialTranscript),
    Final(FinalTranscript),
    Error(AsrErrorEvent),
    State(EngineStateEvent),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AsrErrorEvent {
    pub stream_id: StreamId,
    pub code: String,
    pub message: String,
    pub retryable: bool,
}

#[derive(Debug, Error, Clone)]
pub enum AsrError {
    #[error("engine not initialized")] NotInitialized,
    #[error("model load failed: {0}")] ModelLoadFailed(String),
    #[error("unsupported model/backend combination: {0}")] Unsupported(String),
    #[error("invalid audio frame: {0}")] InvalidAudio(String),
    #[error("inference queue full (backlog {backlog_ms} ms)")] Backpressure { backlog_ms: u32 },
    #[error("inference timed out after {0:?}")] Timeout(Duration),
    #[error("operation cancelled")] Cancelled,
    #[error("backend device error: {0}")] DeviceLost(String),
    #[error("out of memory: {0}")] OutOfMemory(String),
    #[error("engine protocol error: {0}")] Protocol(String),
    #[error("internal error: {0}")] Internal(String),
}

impl AsrError {
    pub fn retryable(&self) -> bool {
        matches!(self, Self::Timeout(_) | Self::Backpressure { .. } | Self::DeviceLost(_) | Self::OutOfMemory(_))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineState { Uninitialized, Initializing, LoadingModel, Ready, Streaming, Stopping, Recovering, Failed }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineStateEvent {
    pub engine: EngineId,
    pub state: EngineState,
    pub model: Option<String>,
    pub detail: Option<String>,
}

/// Capabilities are facts reported by the adapter, not feature wishes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineCapabilities {
    pub engine: EngineId,
    pub streaming: StreamingMode,
    pub word_timestamps: SupportLevel,
    pub segment_timestamps: SupportLevel,
    pub confidence: SupportLevel,
    pub language_id: SupportLevel,
    pub punctuation: SupportLevel,
    pub capitalization: SupportLevel,
    pub cancellation: SupportLevel,
    pub preferred_sample_rate: u32,
    pub supported_quantizations: Vec<String>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StreamingMode {
    /// The model itself consumes chunks and emits incremental text.
    Native { min_chunk_ms: u32, recommended_chunk_ms: u32, lookahead_ms: u32 },
    /// An adapter synthesises streaming from an offline model.
    Simulated { method: SimulationMethod },
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SimulationMethod {
    VadSegment { endpoint_silence_ms: u32, max_segment_ms: u32 },
    LocalAgreement { window_ms: u32, step_ms: u32, agreement_n: u8 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SupportLevel { Native, EmulatedByAdapter, Unavailable }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelSpec {
    pub model_id: String,
    pub path: std::path::PathBuf,
    pub quantization: Option<String>,
    pub sha256: Option<String>,
    /// Optional extra files (tokens, ONNX graphs, config, adapter plugin).
    pub files: std::collections::BTreeMap<String, std::path::PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelInfo {
    pub model_id: String,
    pub engine: EngineId,
    pub load_time_ms: u32,
    pub memory_estimate_mb: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineConfig {
    pub device: DevicePreference,
    pub max_queue_ms: u32,
    pub threads: Option<u16>,
    pub log_level: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DevicePreference { Auto, Cuda(u32), Metal, Cpu, Vulkan(u32) }

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EngineMetrics {
    pub engine: EngineId,
    pub model: Option<String>,
    pub state: Option<EngineState>,
    pub audio_captured_ms: u64,
    pub audio_processed_ms: u64,
    pub backlog_ms: u32,
    pub audio_queue_depth: u32,
    pub frames_captured: u64,
    pub frames_dropped: u64,
    pub partials_emitted: u64,
    pub finals_emitted: u64,
    pub inference_ms_p50: Option<f32>,
    pub inference_ms_p90: Option<f32>,
    pub rtf: Option<f32>,
    pub realtime_x: Option<f32>,
    pub process_rss_mb: Option<f32>,
    pub gpu_memory_mb: Option<f32>,
    pub gpu_utilization_pct: Option<f32>,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub last_error: Option<String>,
    pub updated_at_ms: u64,
}

/// The nine operations required by the product brief.
#[async_trait]
pub trait AsrEngine: Send + Sync {
    fn id(&self) -> EngineId;
    fn capabilities(&self) -> EngineCapabilities;

    /// Allocate runtime resources and start background workers. No model required.
    async fn initialize(&mut self, config: EngineConfig) -> Result<(), AsrError>;

    /// Load weights atomically. On failure the previous model (if any) remains loaded
    /// or the engine transitions to Failed with a structured error.
    async fn load_model(&mut self, spec: &ModelSpec) -> Result<ModelInfo, AsrError>;

    /// Unload weights and free VRAM/RAM; cancels active streams first.
    async fn unload_model(&mut self) -> Result<(), AsrError>;

    /// Create an isolated stream/session and start the adapter pipeline.
    async fn start_stream(&mut self, params: StreamParams) -> Result<StreamHandle, AsrError>;

    /// Push one 16 kHz mono frame. Awaiting applies backpressure to the scheduler,
    /// never to the capture thread.
    async fn push_audio(&self, stream: &StreamHandle, frame: AudioFrame) -> Result<(), AsrError>;

    /// Await the next partial for this stream. `Ok(None)` means timeout.
    async fn receive_partial(
        &self,
        stream: &StreamHandle,
        timeout: Duration,
    ) -> Result<Option<PartialTranscript>, AsrError>;

    /// Await the next confirmed segment. `Ok(None)` means timeout.
    async fn receive_final(
        &self,
        stream: &StreamHandle,
        timeout: Duration,
    ) -> Result<Option<FinalTranscript>, AsrError>;

    /// Flush/cancel the stream and return its summary. Idempotent.
    async fn stop_stream(&self, stream: StreamHandle, mode: StopMode) -> Result<StreamSummary, AsrError>;

    /// Snapshot of counters and resource usage. Cheap; called at 1 Hz.
    async fn get_metrics(&self) -> EngineMetrics;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopMode {
    /// Flush buffered audio and emit a final segment for everything spoken.
    Graceful,
    /// Cancel immediately and discard uncommitted audio (used on model unload/quit).
    Immediate,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamSummary {
    pub stream_id: StreamId,
    pub segments: u64,
    pub audio_ms: u64,
    pub inference_ms: u64,
    pub first_text_ms: Option<u32>,
    pub finalization_lag_ms: Option<u32>,
    pub dropped_frames: u64,
    pub cancelled: bool,
}

/// Per-stream handle: owns separate channels so partials and finals cannot be lost
/// by a caller that is only polling one of them.
pub struct StreamHandle {
    pub id: StreamId,
    pub(crate) partial_rx: tokio::sync::Mutex<mpsc::Receiver<PartialTranscript>>,
    pub(crate) final_rx: tokio::sync::Mutex<mpsc::Receiver<FinalTranscript>>,
    pub(crate) cancel: CancellationToken,
    pub(crate) metrics: Arc<watch::Receiver<EngineMetrics>>,
}

impl StreamHandle {
    pub async fn receive_partial(&self, timeout: Duration) -> Result<Option<PartialTranscript>, AsrError> {
        let mut rx = self.partial_rx.lock().await;
        match tokio::time::timeout(timeout, rx.recv()).await {
            Ok(Some(p)) => Ok(Some(p)),
            Ok(None) => Ok(None),                       // stream closed
            Err(_) => Ok(None),                         // caller timeout
        }
    }

    pub async fn receive_final(&self, timeout: Duration) -> Result<Option<FinalTranscript>, AsrError> {
        let mut rx = self.final_rx.lock().await;
        match tokio::time::timeout(timeout, rx.recv()).await {
            Ok(Some(f)) => Ok(Some(f)),
            Ok(None) => Ok(None),
            Err(_) => Ok(None),
        }
    }
}
```

### 3.1 Why this shape

* **Separate partial/final channels** mean a UI task awaiting finals cannot accidentally drop partials, and vice versa. The reconciler selects over both.
* **Capabilities are explicit** (`StreamingMode::Native` vs `StreamingMode::Simulated`). The UI can show "Native streaming" only when the adapter reports it. Zipformer and Nemotron report `Native`; Whisper via `faster-whisper`/`whisper.cpp` reports `Simulated { LocalAgreement }` or `Simulated { VadSegment }`.
* **No capability inflation** — optional fields are `Option<T>` and `SupportLevel::Unavailable` where a backend truly lacks them. For example, Qwen3-ASR via the Transformers backend reports `streaming: None`; a future vLLM sidecar adapter may report Native only if it implements the streaming contract.
* **Cancellation** is carried in the handle (`CancellationToken`); `stop_stream` and engine unload both signal it. Adapters that call blocking native code check the token between chunks and use engine-level cancel hooks where available.
* **Metrics** are collected by the adapter, not by the UI. `frames_dropped` must remain 0 in acceptance tests; if the capture ring overflows, the count is reported and the session is marked degraded.

### 3.2 Adapter layer for differing streaming capabilities

```
             ┌────────────────────────────────────────────┐
             │                EngineRouter                │
             │  selects adapter from model registry +     │
             │  requested capabilities, owns fallback     │
             └───────────────┬────────────────────────────┘
                             │ AsrEngine
       ┌─────────────────────┼──────────────────────┬──────────────────┐
       │                     │                      │                  │
 NemoSpeechEngine     FasterWhisperEngine     SherpaOnnxEngine    Qwen3AsrSidecar
 (Native streaming +   (Offline only)          (Native online      (Offline only)
  offline models)            │                  transducer +            │
       │                     │                  offline models)          │
       │              LocalAgreementAdapter          │              VadSegmentAdapter
       │              or VadSegmentAdapter           │              (explicit Simulated)
       │                     │                      │                  │
       └─────────────────────┴──────────────────────┴──────────────────┘
                             │
                    capabilities() + events with
                    source = Native | Adapter*
```

#### Adapter rules

1. **Native engines** forward chunks to the runtime and translate native partial/final callbacks into `PartialTranscript`/`FinalTranscript` with `source: Native`. Timestamps are offset by the stream's `start_pts_ms`.
2. **`VadSegmentAdapter`** wraps an offline engine. It buffers speech with 250 ms pre-roll and 250 ms post-roll, cuts at silence, queues finalized segments to the worker, and emits only `Final` events (plus optional draft partial events marked `AdapterVadSegment` if the UI wants them). It sets `streaming: Simulated { VadSegment }` and `partial_transcript: EmulatedByAdapter` (or `Unavailable` if drafts are disabled).
3. **`LocalAgreementAdapter`** wraps Whisper. It maintains a rolling audio window, runs inference on a fixed step, computes the longest common prefix (LCP) between consecutive token/word sequences, commits agreed tokens, and drops committed audio by word timestamps. Partials carry `stable_prefix_bytes` and `source: AdapterLocalAgreement`. It sets `streaming: Simulated { LocalAgreement }`.
4. **Unsupported requests fail early** with `AsrError::Unsupported` (e.g., asking for `word_timestamps` on a backend that cannot produce them, when the caller marked them required). The router can also auto-downgrade and emit a `FeatureUnavailable` state event if the request allows optional features.

---

## 4. Audio pipeline, buffering, and backpressure

### 4.1 Capture semantics

**Windows — WASAPI loopback**

* Open the default render endpoint in shared mode with `AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK`.
* Request the device mix format (typically 48 kHz, stereo, IEEE float 32); avoid `AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM` to keep conversion under our control.
* Loopback produces no packets while the endpoint is silent. A watchdog synthesizes silence frames based on the endpoint's clock so the stream timeline (and VAD/endpointing) continues correctly.
* Register `IAudioSessionEvents` / `IMMNotificationClient` to detect default device changes and `AUDCLNT_E_DEVICE_INVALIDATED`. On invalidation: close the client, re-open on the new default render device, emit a `StreamBoundary` event, and continue with the same logical session.
* Do not capture the microphone by default. WASAPI loopback captures all system audio for the default output device; when the user selects a non-default device, use `AUDCLNT_STREAMFLAGS_LOOPBACK` with that endpoint.

**macOS — ScreenCaptureKit**

* `SCShareableContent.current` → pick the display (or application filter) → `SCStreamConfiguration.capturesAudio = true`, `sampleRate = 48000`, `channelCount = 2`, `excludesCurrentProcessAudio = true`.
* Add an `SCStreamOutput` of type `.audio`; the callback receives `CMSampleBuffer`s with `CMFormatDescription` audio format. Convert to the ring-buffer format in Rust (or AVAudioConverter in a thin Swift shim) and return quickly.
* Requires Screen Recording permission (`NSScreenCaptureUsageDescription` in Info.plist). If permission is denied, show a clear onboarding screen with a deep link to System Settings; never silently fall back to the microphone.
* ScreenCaptureKit stops when the display configuration changes or the user revokes permission. Handle `SCStreamDelegate.stream(_:didStopWithError:)` and restart with capped exponential backoff.
* Unlike WASAPI, SCK delivers audio continuously (including silence), but timestamps must still be derived from sample counts and `CMSampleBufferGetPresentationTimeStamp` for A/V alignment.

### 4.2 Ring buffer and zero-loss policy

* Use a **single-producer/single-consumer lock-free ring** (`rtrb` or a fixed `ringbuf` SPSC). Capacity: 60 s of native audio; overflow increments `frames_dropped` and records a recovery marker, but the design target is that overflow never occurs.
* **Backpressure never reaches the capture callback.** Downstream stages have bounded queues:
  * DSP/VAD → scheduler: 5 s speech queue.
  * Scheduler → inference worker: 30 s segment queue (native engines receive 20–80 ms chunks; queue holds compressed frames).
  * If the inference queue is full, the scheduler **coalesces partial work** (drop stale partial windows, keep the newest) but **never drops speech that has not yet been finalized**. Unfinalized audio remains in the ring buffer.
* **Disk spool**: when the ring buffer exceeds 75% occupancy (e.g., a GPU fault or model reload), a spool thread writes unprocessed audio frames to a temporary PCM16 WAV (or raw PCM with an index) in the app cache. Once the engine recovers, the scheduler replays from the spool. This converts a potential audio-loss event into increased latency, with an explicit `backlog_ms` metric and UI indicator. Delete spool files on clean session close and on startup for sessions older than 24 h.

### 4.3 VAD and segmentation

* **Silero VAD v5 ONNX** (MIT) runs on 30–32 ms frames at 16 kHz. Use pre-roll 250–300 ms and post-roll 250–500 ms; endpoint silence is configurable (default 650–800 ms for Voxen captions).
* VAD is used for three purposes:
  1. gate silence before expensive inference (saves GPU and reduces Whisper hallucination);
  2. provide endpoints for adapters around offline models;
  3. provide a cheap "speech active" indicator for UI and for native-streaming fallback.
* Native streaming models (Nemotron, Zipformer, Parakeet Unified) do **not** require VAD for decoding; VAD is used only for endpointing, silence gating, and optional segmentation/analytics. Never discard audio solely because VAD missed a quiet onset — keep a pre-roll ring and only gate long confirmed silence.
* For offline models, segment at pauses with a target 5–25 s max segment (our Earnings22 test showed 60 s fixed chunks are unsafe for Parakeet in some runtimes; 25 s VAD segments performed best). Never feed 15–22 minute files directly to Parakeet-class offline models on 8 GB GPUs: measured 14.9% vs 7.15% WER with VAD segmentation due to long-context tail truncation in the tested runtime.

### 4.4 Duplicate removal and overlap

For overlapping windows, store word timestamps when available. When appending a new segment hypothesis, strip the longest suffix of committed normalized tokens that matches a prefix of the new hypothesis, up to a bounded token count (e.g., 12 tokens), and require the overlap duration to be within ±300 ms of the window overlap. Without word timestamps, fall back to token suffix/prefix matching only for a single repeated boundary token; never aggressively delete repeated words inside a fluent utterance (stutter/repetition is real speech). All dedup decisions are logged at debug level with the committed text and trimmed token count.

---

## 5. Transcript management and reconciliation

### 5.1 State model

```
Stream
 └── Segment (segment_id, start_pts, state: Open | Committed)
      ├── revision: u64            # increments per partial/final revision
      ├── stable_prefix: String    # confirmed by LocalAgreement or native final
      ├── draft_suffix: String     # may still change
      ├── words: Vec<Word>         # optional
      └── final: Option<FinalTranscript>
```

* **Partial** = provisional text for an open segment. It may rewrite the draft suffix; the UI replaces the segment's draft text idempotently by `(segment_id, revision)` and ignores older revisions.
* **Final** = immutable confirmed text. Once a `FinalTranscript` is accepted for a segment, any later partial/final with the same segment or overlapping audio range is discarded (or merged only by the explicit overlap dedup step before emitting the final).
* **One writer**: only the reconciler mutates committed state. Engine events are channel messages, not shared-memory mutations.

### 5.2 Hard rules

1. Never rewrite a confirmed segment's text (except an explicit user edit, stored separately as `user_edited = true`).
2. Never emit two finals with overlapping committed words; overlap is resolved by token/timestamp matching before finalization.
3. Segment IDs are generated by the reconciler (UUID v7 for time order), not reused across streams; after device interruption, start a new stream ID and keep the session ID.
4. Every emitted event carries a monotonically increasing global `seq`; React drops `seq <= last_seq` for the same stream. Rust also persists only finals.
5. Partial text is capped (e.g., 2,000 chars) and throttled to at most 30 Hz in the UI event bus; text revisions within 33 ms are coalesced.
6. Punctuation/capitalization are preserved from the model; Voxen does not rewrite confirmed text to add punctuation. Models without PnC (e.g., raw Zipformer) are only used with an explicit post-processor that is either part of the engine adapter (marking data as post-processed) or disabled for proofreading mode.
7. Timestamps are stored in milliseconds relative to stream start; session start epoch is stored separately. On concatenation across device/stream boundaries, apply the stream's `start_pts_ms` offset.

### 5.3 LocalAgreement-2 (Whisper simulated streaming)

1. Buffer audio from the last committed point; trim silence on both ends with VAD but keep 200 ms context.
2. Every `step_ms` (default 800–1000 ms), if buffer length ≥ `min_window_ms` (2–3 s), run Whisper on `min(buffer, window_ms)` (window 10–15 s) with `condition_on_previous_text=false` (or only committed context as prompt).
3. Word-level timestamps (or token timestamps) give words `w_1..w_n`. Compare with previous hypothesis; commit the longest common prefix of **normalized** words across two consecutive hypotheses (LocalAgreement-N; N=2 is the latency/accuracy compromise). Preserve original casing/punctuation from the newer hypothesis for committed words.
4. Trim committed audio from the buffer using the end timestamp of the last committed word (minus 200 ms overlap). Emit a partial containing `committed + current draft suffix` with `stable_prefix_bytes` at the commit boundary.
5. On endpoint (VAD silence) or `max_segment_ms`, run one final pass on the remaining buffer and emit `FinalTranscript`, resetting the buffer and prompt.

Cost: each step processes up to `window_ms` of audio, so effective compute multiplier ≈ `window_ms / step_ms` (e.g., 10–15× for 10 s window / 0.8 s step). On RTX 4060 Ti, faster-whisper turbo FP16 RTF is 0.043, so 10× gives ≈0.43 RTF — feasible but leaves little headroom for other GPU work. On base M1 with WhisperKit measured ≈0.10 RTF offline, a 5–10× multiplier approaches or exceeds 1.0 RTF; Mac should use 6–8 s windows with 1.0–1.5 s steps or prefer native streaming. Accuracy on partials is lower than full-file because windows lack right context; always treat the endpoint final as authoritative.

### 5.4 Event format exchanged between Rust and React

Events are serialized with `serde` (`#[serde(tag = "type", rename_all = "snake_case")]`) and delivered through Tauri's `emit`/`Channel` on dedicated event names, or a single batched envelope (`transcript.batch`) to reduce IPC overhead.

```json
// Event: transcript://partial
{
  "type": "partial",
  "seq": 1042,
  "session_id": "0193f0d2-...",
  "stream_id": "0193f0d3-...",
  "segment_id": "0193f0d4-...",
  "revision": 7,
  "engine": "nemo-speech",
  "model": "nemotron-speech-streaming-en-0.6b.q8_0",
  "source": "native",
  "text": "For a full hour he had paced up and down, waiting, but he could wait no",
  "stable_prefix_bytes": null,
  "words": [
    {"text": "For", "start_ms": 720, "end_ms": 860, "confidence": 0.98},
    {"text": "a", "start_ms": 880, "end_ms": 960, "confidence": 0.99}
  ],
  "start_ms": 720,
  "end_ms": 4890,
  "confidence": 0.96,
  "language": "en",
  "emitted_at_ms": 4940
}
```

```json
// Event: transcript://final
{
  "type": "final",
  "seq": 1043,
  "session_id": "0193f0d2-...",
  "stream_id": "0193f0d3-...",
  "segment_id": "0193f0d4-...",
  "revision": 8,
  "engine": "nemo-speech",
  "model": "nemotron-speech-streaming-en-0.6b.q8_0",
  "source": "native",
  "reason": "endpoint",
  "text": "For a full hour he had paced up and down, waiting, but he could wait no longer.",
  "stable_prefix_bytes": null,
  "words": [
    {"text": "For", "start_ms": 720, "end_ms": 860, "confidence": 0.98},
    {"text": "longer.", "start_ms": 4720, "end_ms": 4890, "confidence": 0.97}
  ],
  "start_ms": 720,
  "end_ms": 4890,
  "confidence": 0.96,
  "language": "en",
  "emitted_at_ms": 5975
}
```

```json
// Event: engine://state
{
  "type": "state",
  "engine": "nemo-speech",
  "state": "ready",
  "model": "nemotron-speech-streaming-en-0.6b.q8_0",
  "device": "cuda:0",
  "detail": "loaded in 420 ms",
  "at_ms": 1742045912345
}
```

```json
// Event: metrics://tick (1 Hz, also exposed via get_metrics)
{
  "type": "metrics",
  "engine": "nemo-speech",
  "state": "streaming",
  "audio_captured_ms": 312500,
  "audio_processed_ms": 311700,
  "backlog_ms": 800,
  "audio_queue_depth": 2,
  "frames_captured": 15625,
  "frames_dropped": 0,
  "partials_emitted": 1412,
  "finals_emitted": 37,
  "inference_ms_p50": 2.4,
  "inference_ms_p90": 3.1,
  "rtf": 0.031,
  "realtime_x": 32.3,
  "process_rss_mb": 628.0,
  "gpu_memory_mb": 1408.0,
  "gpu_utilization_pct": 14.0,
  "last_error": null
}
```

**TypeScript discriminated union (frontend)**

```ts
export type TranscriptEvent =
  | (PartialTranscript & { type: "partial"; seq: number; session_id: string })
  | (FinalTranscript & { type: "final"; seq: number; session_id: string });

export type EngineEvent =
  | TranscriptEvent
  | { type: "state"; engine: string; state: EngineState; model: string | null; detail: string | null }
  | { type: "metrics"; [k: string]: unknown }
  | { type: "error"; code: string; message: string; retryable: boolean };

// Store reducer: idempotent, revision-aware
function applyPartial(state: SessionState, ev: PartialTranscript & { seq: number }) {
  if (ev.seq <= state.lastSeq) return state;
  const existing = state.segments[ev.segment_id];
  if (existing?.final) return state;                 // confirmed text is never rewritten
  if (existing && ev.revision <= existing.revision) return state;
  state.segments[ev.segment_id] = { ...existing, ...ev, final: false };
  state.lastSeq = ev.seq;
  return state;
}
```

### 5.5 SQLite persistence

Use WAL mode, one writer (Rust), `synchronous=NORMAL`.

```sql
CREATE TABLE sessions (
  id TEXT PRIMARY KEY, started_at_ms INTEGER NOT NULL, ended_at_ms INTEGER,
  platform TEXT, engine TEXT, model TEXT, quantization TEXT, app_version TEXT
);
CREATE TABLE segments (
  id TEXT PRIMARY KEY, session_id TEXT NOT NULL, stream_id TEXT NOT NULL,
  seq INTEGER NOT NULL, start_ms INTEGER, end_ms INTEGER,
  text TEXT NOT NULL, stable_prefix_bytes INTEGER,
  confidence REAL, language TEXT, engine TEXT, source TEXT,
  reason TEXT, user_edited INTEGER NOT NULL DEFAULT 0,
  FOREIGN KEY(session_id) REFERENCES sessions(id)
);
CREATE TABLE words (
  segment_id TEXT NOT NULL, idx INTEGER NOT NULL, text TEXT NOT NULL,
  start_ms INTEGER, end_ms INTEGER, confidence REAL,
  PRIMARY KEY(segment_id, idx), FOREIGN KEY(segment_id) REFERENCES segments(id)
);
CREATE TABLE metrics_samples (
  session_id TEXT NOT NULL, at_ms INTEGER NOT NULL, payload_json TEXT NOT NULL
);
```

Partials are **not** persisted per revision; only the latest partial may be kept in memory for crash recovery. Finals are inserted in a single transaction with their words.

---

## 6. Threading and concurrency

| Thread / task | Runtime | Responsibility | Must never |
|---|---|---|---|
| Capture callback (WASAPI/SCK) | OS real-time / dispatch queue | Copy PCM into SPSC ring; timestamp | Allocate large buffers, lock, await, run inference |
| Resample/DSP thread | `std::thread` with high priority | Downmix, anti-alias resample to 16 kHz f32, frame into 20 ms | Block on inference queue |
| VAD thread | same DSP thread or dedicated | Silero VAD inference, endpoint state | Drop pre-roll |
| Scheduler | Tokio task | Route frames to native engine or adapter; manage segments/backlog/spool | Hold locks across FFI |
| Inference worker | Dedicated OS thread per GPU (one model at a time) | Call engine backend; publish results via channels | Run on Tokio blocking pool with unbounded concurrency |
| Adapter timers | Tokio interval tasks | LocalAgreement steps, max-segment timers, heartbeat | Fire after cancellation |
| Reconciler | Tokio task | Revision/dedup/final immutability; emit events; persist finals | Rewrite finals |
| Metrics sampler | Tokio task 1 Hz | RSS (sysinfo), GPU memory (NVML/DXGI/Metal), queue depth | Block UI |
| Sidecar engine (optional) | child process | Isolate Python/CUDA stack for faster-whisper/Qwen if not linked | Share GPU with primary engine |

**Concurrency rules**

* Use `tokio::sync::mpsc::channel(capacity)` for audio/segment queues; `watch` for metrics/state; `broadcast` for UI events.
* One inference worker per engine. If a secondary engine is loaded (e.g., Whisper export mode), serialize GPU access through a semaphore of size 1.
* Native FFI calls (`nemo_speech_asr_*`) run on a dedicated thread; the CUDA context is thread-affine in some backends, so keep all calls for one recognizer on the same thread. Never call from arbitrary Tokio workers.
* Cancellation: `CancellationToken` checked between frames/callbacks; for blocking native calls, stop pushing new audio and wait for the current `next()` to return, with a watchdog timeout; if the backend hangs, mark engine failed and restart the worker process (sidecar) or recreate the recognizer.
* Backpressure: `push_audio` awaits queue capacity only in the scheduler; the capture ring remains the buffer of last resort and spills to disk at 75% occupancy.

---

## 7. Error handling and recovery

| Failure | Detection | Recovery | User-visible state |
|---|---|---|---|
| Model file missing/corrupt | SHA-256/size check before load; load error | Re-download (if online allowed by user), or fall back to last-known-good/default model | Error banner + retry; session stays on audio-only buffering |
| Model load OOM | Backend error / alloc failure | Unload other models, retry once with lower quantization (if available), then fall back to smaller engine | "High-accuracy model unavailable; using …" |
| CUDA device lost / driver reset | `cudaErrorDevicesUnavailable`/backend error; inference timeout | Tear down recognizer, recreate on same or CPU backend, replay unprocessed spool audio | "Recovering audio engine…" + backlog indicator |
| Metal/Core ML command buffer error | Backend error | Recreate session; fallback to CPU/sherpa engine | Degraded mode badge |
| Inference timeout | Watchdog per job (e.g., 2× p99 or 10 s max) | Cancel job, keep audio in spool, retry once; repeated → engine switch | Latency warning; no text loss |
| Audio device unplugged / default changed | WASAPI invalidation / `IMMNotificationClient`; SCK `didStopWithError` | Close and re-enumerate after 250 ms → 2 s backoff; new stream ID; continue session | "Audio source changed — reconnected" |
| App suspended/sleep (macOS) | `NSWorkspace` sleep/wake or missing callbacks | Pause capture, drop stale device handle, reinitialize on wake, create new stream, mark timeline gap | Gap marker in transcript timeline |
| Permission revoked (Screen Recording) | SCK error / permission API | Stop capture, show onboarding, do not record microphone | Blocking prompt with System Settings link |
| Memory pressure | RSS/GPU threshold; OS pressure flags | Reduce ring/spool, drop cached partial audio, unload non-active models; never drop unspooled capture audio | One-time notice in settings/diagnostics |
| Disk full (spool) | Write error | Disable spool, keep ring buffer, immediately resume processing once engine catches up; alert user | Warning; session continues if engine keeps up |
| Transcript event out of order/duplicate | `seq`/`revision` check | Drop stale; log counter | None (diagnostic metric) |

**Recovery principle**: the audio ring/spool is the source of truth until a final transcript is persisted. A model crash is an availability incident, not a data-loss incident.

---

## 8. Performance monitoring

### 8.1 Definitions used consistently in Rust, UI, and benchmark scripts

| Metric | Definition |
|---|---|
| **Time to First Text (TTFT)** | Wall time from the start of a stream/speech segment to the first non-empty partial (or final if no partials). Report both from stream start and from estimated speech onset when VAD is available. |
| **Time to Stable Text (TST)** | Wall time when the text for an utterance reaches its final committed words (the last native delta / LocalAgreement commit), measured relative to speech end. Distinguish from **Finalization Lag**, the delay until a `Final` event is emitted after endpoint silence. |
| **P50 / P90** | Percentiles over utterances/segments in a session; never over raw frames alone. |
| **RTF** | Processing seconds / audio seconds for a closed workload. For real-time pacing it is ~1.0 by construction; also report **compute RTF** (`compute_ms / audio_ms`, excluding idle waiting). |
| **Audio backlog** | `audio_captured_ms - audio_processed_ms` at the engine boundary. |
| **Dropped audio frames** | Frames lost at capture ring or before spooling; target 0. |
| **Recognition throughput** | `audio_seconds / processing_seconds` (×RT). |

### 8.2 Collection

* Adapter records per-job timing around inference calls (not around queue wait) and per-stream counters for capture, queue, VAD, partial/final counts, revisions, text bytes.
* A 1 Hz sampler writes `metrics_samples` and emits a `metrics://tick` event. A session summary is stored on stop (`sessions`, `session_metrics`).
* UI displays: engine/model, state, latency p50/p90, RTF, backlog, dropped frames, RAM/VRAM, GPU %, error count. Diagnostics can export a JSON bundle **without audio or transcript text** (only hashes/metrics) for privacy-preserving bug reports.
* Continuous soak test (60 min) records RSS/VRAM drift, backlog trend, dropped frames, engine restarts, and WER on a periodic sample. Acceptance gate: no monotonic memory growth, zero dropped frames, p90 latency within target, no engine restart.

---

## 9. Model lifecycle and pluggability

* **Model registry** (JSON/bundled TOML): model id, family, path, quantization, SHA-256, size, license/attribution, supported engines, capabilities, default per platform, recommendation tier.
* **Storage**: `%LOCALAPPDATA%/Voxen/models` (Windows) / `~/Library/Application Support/Voxen/models` (macOS); atomic download to `.partial`, verify, rename; never execute model files. Model downloads are explicit user actions; the app remains functional offline with bundled or previously downloaded models.
* **Engine factory**: `EngineRegistry::create(engine_id)` returns `Box<dyn AsrEngine>`. Adding an engine means implementing the trait + registering capabilities; the frontend requires no change unless new capability flags are surfaced.
* **Hot-swap**: load new model in a staging handle → verify `Ready` → atomically swap stream routing → unload old model. If loading fails, keep the old model; active streams continue unaffected.
* **Platform selection** lives in config, not code paths in the UI: e.g., Windows default `nemo-speech/nemotron-en-q8_0`; macOS default validated after Hardware Validation Gate (see evaluation report), fallback list in registry.

---

## 10. Platform integration notes

### 10.1 Tauri 2 + Rust

* Rust core is a library crate (`voxen-core`) with thin Tauri commands; heavy work in Rust, React only renders.
* Use Tauri `Channel` for high-frequency partial events (lower overhead than global `emit`), or batch events at 30 Hz in a single `transcript.batch` payload. Final events are sent immediately and also persisted before ack.
* Frontend commands: `start_capture`, `stop_capture`, `select_audio_source`, `load_model`, `get_metrics`, `export_transcript`, `list_devices`. State is owned by Rust; React never holds model handles.
* Long-running operations expose progress/state events; Tauri command timeouts must not kill inference jobs.

### 10.2 NeMo-Speech.cpp integration

* The shipped Windows CUDA build includes `nemo_speech_asr_c.dll` and `lib/nemo_speech_asr_c.lib`; `include/nemo_speech/asr.h` exposes a stable C ABI: `nemo_speech_asr_create`, `nemo_speech_asr_streaming_recognize`, `nemo_speech_asr_stream_push_f32`, `nemo_speech_asr_stream_next`, `nemo_speech_asr_stream_finish`, `nemo_speech_asr_stream_close`, and result accessors for `is_final`, `audio_processed`, transcript, confidence, word text/start/end/confidence, language codes, and `last_error`.
* Rust integration options:
  1. **Preferred**: `bindgen` bindings to the C header, link against `nemo_speech_asr_c.lib` on Windows and the equivalent dylib/static lib on macOS; run the recognizer on a dedicated thread; ship required DLLs next to the Tauri binary and set DLL search path or copy beside the exe.
  2. **Fallback / development**: spawn `nemo-speech serve` as a sidecar and speak the documented HTTP/WebSocket API (`/v1/audio/transcriptions/realtime`). This is heavier (extra process) and is not the production default, but it was used to validate latency and event semantics in this research.
* The C API supports endpointing, VAD configuration, batching, word offsets, diarization hooks (optional, not in Voxen's critical path), and explicit `stream_finish` flush — matching the Voxen stream lifecycle. See the compatibility matrix for which models are supported by the runtime (Nemotron Streaming, Nemotron 3.5, Parakeet TDT 0.6B v3, Parakeet CTC 1.1B; Parakeet Unified and TDT 1.1B are not in v0.3.1).

### 10.3 Backends that stay out of the critical path

* **Translation** consumes `FinalTranscript` events asynchronously; it never blocks recognition or rendering.
* **LLM features** are absent in v1. Any future summarization/chat feature is an optional consumer of finals with an explicit toggle, separate process/model, and no audio access.
* **Qwen3-ASR** is optional and offline-only in the desktop architecture until a lightweight cross-platform runtime exists; streaming requires vLLM and is not part of the default pipeline.

---

## 11. Open design questions to validate in implementation

1. Exact WASAPI loopback silence behavior on the RTX target and virtual audio devices (needs a 60-minute capture soak with a virtual sink).
2. ScreenCaptureKit audio latency and permission UX on macOS 15 base Apple Silicon (requires Mac hardware).
3. Whether the NeMo-Speech.cpp C API streaming path produces the same token timing/partials as the WebSocket path; validate in a Rust FFI spike.
4. LocalAgreement tuning for Whisper on RTX 4060 (window/step/agreement N) and whether it can meet the P90 stable-text target without exceeding RTF 0.6.
5. Whether `sherpa-onnx` Parakeet Unified streaming meets accuracy and CPU latency targets on both platforms (model download was incomplete during this research; see compatibility matrix).
6. Quantization deltas for Q5/Q4 (not benchmarked here) and long-session memory drift for 60+ minutes.

---

## 12. Sources for implementation facts

See `../ASR_MODEL_EVALUATION.md` §Sources for full references. Key runtime references:

* NeMo-Speech.cpp repository, C API header (`include/nemo_speech/asr.h`), install/backend docs, and BENCHMARK.md — https://github.com/NVIDIA/NeMo-Speech.cpp
* NeMo-Speech.cpp realtime HTTP/WebSocket contract (`docs/api.md`) — https://github.com/NVIDIA/NeMo-Speech.cpp/blob/main/docs/api.md
* sherpa-onnx Rust/C APIs and online/offline recognizers — https://github.com/k2-fsa/sherpa-onnx
* faster-whisper (CTranslate2, Silero VAD integration) — https://github.com/SYSTRAN/faster-whisper
* whisper.cpp (Metal/Core ML/Vulkan/CUDA) — https://github.com/ggml-org/whisper.cpp
* Silero VAD — https://github.com/snakers4/silero-vad
