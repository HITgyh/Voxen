# Voxen — Phase 2 Implementation Plan (Native ASR Engine Integration)

Date: 2026-12-15
Scope: Windows 11 only, native Rust FFI to NeMo-Speech.cpp v0.3.1, Nemotron Speech Streaming EN 0.6B Q8_0.
Hardware used for validation (user clarification): **RTX 4060 Ti 8 GB, 32 GB RAM, Intel i5-13400F, Windows 11**.

## 1. Audit

- Repository root includes the completed Phase 1 Tauri 2 + React 19 + TypeScript 7 + Vite 8 app,
  docs, research materials (`research/` untouched), and validation assets.
- **Git:** no repository exists (no `.git`, branch, or remote); no commits/pushes will be fabricated.
  Existing files are preserved.
- **NeMo-Speech.cpp runtime:** `research/benchmark/tools/nemo-speech/nemo-speech-0.3.1-windows-x86_64-cuda/`
  contains `include/nemo_speech/asr.h`, `bin/nemo_speech_asr_c.dll` (60 KB wrapper), `nemo_speech_asr.dll`,
  `nemo_speech_speechlm.dll`, `ggml*.dll`, `llama*.dll`, `cublas64_13.dll`, `cublasLt64_13.dll`, MSVC runtime DLLs.
  The ABI layout was verified against the installed header with MSVC:
  - `nemo_speech_asr_recognizer_config` = 88 bytes, `nemo_speech_asr_recognition_options` = 72 bytes.
  - Offsets match the header; `runtime version`, `create/destroy`, `streaming_recognize`, `stream_push_f32`,
    `stream_next`, `stream_finish`, `stream_close`, result accessors, `last_error` confirmed as exported symbols.
- **Model:** `research/benchmark/models/gguf/nemotron-speech-streaming-en-0.6b.q8_0.gguf` (699,872,960 bytes,
  SHA-256 `d9a01898…603812d`) exists in research for reference, but Phase 2 must implement the app's own
  consented download + verification flow; the model is not bundled into the installer.
- **Download sources:** Hugging Face was unreachable from this network; ModelScope mirror responds (302 → CDN).
  The downloader will try registered sources in order with fallback and record which source succeeded.
- **Test WAV:** `research/benchmark/datasets/librispeech_subset/1089-134691-0001.wav`
  (5.415 s, PCM16, mono, 16 kHz). Expected reference: “For a full hour he had paced up and down waiting,
  but he could wait no longer.”

## 2. Implementation steps

1. **Audio WAV module** (`src-tauri/src/audio/wav.rs`)
   - Robust RIFF chunk parser for PCM16 and float32; require mono 16 kHz; convert to `Vec<f32>`;
     explicit errors for unsupported formats; unit tests.
2. **FFI bindings** (`src-tauri/src/asr/nemo_sys.rs`)
   - `#[repr(C)]` structs/enums matching the installed header exactly (layout constants verified above).
   - Runtime dynamic loading with `libloading`; Windows `LOAD_WITH_ALTERED_SEARCH_PATH` / DLL directory
     loading for runtime-local dependencies; `NemoApi` function-pointer table; symbol resolution errors
     listed explicitly; no invented functions.
3. **Safe wrapper** (`src-tauri/src/asr/nemo.rs`)
   - RAII `NemoRuntime` (owns loaded library), `NemoRecognizer` (owns native pointer, drop calls
     `nemo_speech_asr_destroy`), `NemoStream<'a>` (borrows recognizer, drop calls `stream_close`).
   - Result reading copies text/words/confidence/audio_processed into owned Rust structs then destroys the
     native result exactly once. Strings converted from C with `CStr::to_string_lossy`.
   - Native status → `AppError` mapping with `last_error()` text; unit tests.
4. **Runtime discovery & DLL checks** (`src-tauri/src/asr/runtime.rs`)
   - Search order: `VOXEN_NEMO_RUNTIME_DIR`; app data `runtime/nemo-speech`; Tauri resource dir;
     development workspace fallback (walking up from exe/current dir to
     `research/benchmark/tools/nemo-speech/nemo-speech-0.3.1-windows-x86_64-cuda`).
   - Distinguish: GPU detected (platform probe) / CUDA runtime DLLs available / CUDA initialized
     (only after recognizer creation succeeds on GPU) / engine loaded / model ready.
   - Report actual active backend (`cuda` or `cpu`); auto mode tries CUDA then explicit CPU fallback
     (`gpu = -1`) and records why fallback happened. Explicit CPU preference skips CUDA.
5. **Model management** (`src-tauri/src/models/download.rs`, manager state)
   - License acceptance command, persisted in settings (`onboarding.modelNoticeAccepted` +
     accepted model ids), UI requires acceptance before download.
   - Downloader: streaming HTTP (reqwest blocking + rustls), redirects, `.partial` temp file in the models
     directory, progress/cancel/atomic rename, expected-size and SHA-256 verification, cleanup on
     cancel/error; state machine Idle/Downloading/Verifying/Installing/Installed/Failed/Cancelled.
   - Commands: `accept_model_license`, `download_model`, `cancel_model_download`, `verify_model`,
     `remove_model`, `get_model_download_state`; launch-time availability from registry.
   - Parakeet remains registered metadata-only; only Nemotron loads in Phase 2.
6. **ASR worker & transcript state** (`src-tauri/src/asr/worker.rs`, `src-tauri/src/transcript/mod.rs`)
   - Dedicated OS worker thread owns all native calls (create/stream/next/finish/close/destroy).
   - Commands to worker through channels: load/unload model, start WAV job, stop/cancel. Native calls never
     run on Tauri command threads. Worker checks cancellation between 160 ms chunks.
   - WAV job: ensure model loaded (with SHA/size verification), create stream with interim results +
     word timestamps + punctuation, push 16 kHz mono f32 chunks (160 ms = 2560 samples), drain results,
     finish, collect final results; optional real-time pacing for live subtitle feel (metrics separate
     compute time from wall time). Emit structured events: `transcript-partial`, `transcript-final`,
     `asr-status`, `asr-metrics`, `asr-error`.
   - Rust `TranscriptState` assigns session/stream/segment IDs, revision numbers, keeps provisional vs
     confirmed text immutable; frontend only renders events.
   - Metrics: model load ms, first-text latency, finalization latency, compute RTF, wall RTF, audio/processed
     duration, result counts, RSS (sysinfo), GPU memory (`nvidia-smi`), active backend, runtime version.
7. **Frontend Live Transcript Phase 2 test mode**
   - Shows runtime/CUDA/model readiness chain and active backend with diagnostics.
   - License notice + acceptance, model download progress/cancel/verify/remove, load/unload.
   - WAV path input + Browse (rfd) + Start/Stop test transcription; explicitly labelled “ASR engine test mode”
     (not live system audio capture).
   - Renders real partial events as provisional text and final events as confirmed segments with timestamps;
     error banner; metrics panel populated from real events only. No fake transcripts.
8. **Tests, validation, docs**
   - Unit tests: WAV parser, FFI ABI layout/error mapping, runtime DLL/required checks, downloader
     (atomic install, SHA mismatch, cancellation/interruption via local HTTP test server), transcript
     reconciliation/event serialization, worker state transitions/cancellation.
   - Ignored hardware integration test (`cargo test -- --ignored --nocapture`) for real runtime + model +
     WAV; actual validation on this RTX 4060 Ti machine; report results and NOT TESTED items.
   - `docs/development/PHASE_2_PLAN.md`, `docs/development/PHASE_2_REPORT.md`, `validation/phase2/README.md` + raw logs.
   - Preserve Phase 1 tests; run typecheck, build, fmt, clippy, tests; Tauri release build.

## 3. Out of scope (unchanged)

WASAPI/process-loopback capture, application enumeration, microphone, Silero VAD, floating overlay,
history export/delete, SRT/VTT, translation, LLM, Qwen3-ASR, Parakeet inference, macOS.
