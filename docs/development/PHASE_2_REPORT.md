# Voxen — Phase 2 Report (Native ASR Engine Integration)

Date: 2026-12-15
Phase: **Phase 2 — Native ASR Engine Integration (complete)**
Scope: Windows 11, NeMo-Speech.cpp v0.3.1, Nemotron Speech Streaming EN 0.6B Q8_0, Rust FFI, CUDA.
Validation hardware (per user clarification): **NVIDIA RTX 4060 Ti 8 GB, 32 GB RAM, Intel Core i5-13400F, Windows 11 10.0.26300.**
Phase 3 (audio capture) was **not** started.

---

## 1. Outcome summary

Phase 2 proves real local English streaming recognition through Rust FFI and NVIDIA CUDA on the
actual development machine:

1. **NeMo-Speech.cpp loads through Rust FFI.** `nemo_speech_asr_c.dll` (v0.3.1) is loaded at runtime
   via `libloading`, with the C ABI structs verified against the installed header (MSVC probe:
   `RecognizerConfig` 88 bytes, `RecognitionOptions` 72 bytes, field offsets pinned by unit tests).
2. **CUDA initializes and is reported truthfully.** `nemo_speech_asr_create` with `backend.gpu = 0`
   succeeds (`backend=CUDA0`), status reports `gpuDetected=true`, `cudaRuntimeAvailable=true`,
   `cudaInitialized=true`, `engineLoaded=true`, `modelReady=true`, `activeBackend="cuda"`.
3. **Nemotron model downloads, is licensed, and passes SHA-256.** The NVIDIA Open Model License was
   displayed in the UI, accepted explicitly, and persisted. The model was downloaded through the app
   with a temporary `.partial` file, verified (`699,872,960` bytes, SHA-256
   `d9a01898…603812d`), and atomically installed. The model is **not** bundled in the installer.
4. **A real English WAV streams through the engine.** `1089-134691-0001.wav` (5.415 s, 16 kHz mono
   PCM16) produced 16 partial events and 1 final event with 17 word timestamps:
   > “For a full hour he had paced up and down waiting, but he could wait no longer”
5. **The desktop UI exposes the test mode.** Live Transcript now shows runtime/CUDA/model readiness,
   license acceptance, model download/verify/remove, WAV selection, Start/Stop, provisional and
   confirmed transcript rendering, and real metrics. No simulated transcript or fake data is shown.
6. **Explicit CPU backend works too.** A release-mode test with `backend = Cpu` produced the same
   transcript on CPU (`activeBackend="cpu"`, `rtf=0.299`, first text 678 ms).
7. **Phase 1 remains intact:** all earlier tests and UI pages still pass/build.

---

## 2. Files created and modified

### Created

| File | Purpose |
|---|---|
| `src-tauri/src/asr/nemo_sys.rs` | Exact `#[repr(C)]` C ABI types/constants, runtime dynamic loader (`libloading`, `LOAD_WITH_ALTERED_SEARCH_PATH`), symbol resolution, `last_error`/status mapping; ABI layout + error mapping tests |
| `src-tauri/src/asr/nemo.rs` | Safe RAII wrappers: `NemoRuntime`, `NemoRecognizer` (drop → `nemo_speech_asr_destroy`), `NemoStream<'a>` (borrows recognizer; drop → `stream_close`), copied `NemoResult` (native result destroyed exactly once) |
| `src-tauri/src/asr/runtime.rs` | Runtime discovery (env → app data → bundled resources → dev workspace), required DLL checks, CUDA DLL checks, diagnostics; tests |
| `src-tauri/src/asr/types.rs` | `AsrState`, `AsrStatus`, `AsrErrorInfo`, `AsrMetrics` serde types; serialization test |
| `src-tauri/src/asr/worker.rs` | Dedicated OS worker thread, `AsrManager`, model load/unload, streaming WAV job, 160 ms chunks, transcript events, metrics, cancellation, backend attempt plan; unit + ignored hardware tests |
| `src-tauri/src/audio/wav.rs`, `audio/mod.rs` | Robust RIFF/WAVE parser (PCM16 + float32, strict 16 kHz mono), tests |
| `src-tauri/src/transcript/mod.rs` | Rust-authoritative `TranscriptSession`: segment IDs, revisions, partial replacement, immutable finals, duplicate prevention, word timestamps, event serialization; tests |
| `src-tauri/src/models/verify.rs` | SHA-256 streaming hashing and model verification (size + checksum) with recovery messages; tests |
| `src-tauri/src/models/download.rs` | Streaming downloader (reqwest blocking + rustls), progress/cancel, `.partial` temp files, atomic install, multi-source fallback, download manager/events; tests with local HTTP server |
| `src-tauri/src/events.rs` | `EventSink` trait, `TauriEventSink`, `NoopEventSink`, test `RecordingEventSink` |
| `src-tauri/src/commands/asr.rs` | Commands: `get_asr_status`, `load_asr_model`, `unload_asr_model`, `start_test_transcription`, `stop_transcription`, `pick_wav_file` |
| `src-tauri/src/commands/models.rs` (replaced Phase 1 stub) | Commands: `list_models`, `accept_model_license`, `download_model`, `cancel_model_download`, `get_model_download_status`, `verify_model`, `remove_model`, `open_model_license` |
| `src/hooks/useAsrEngine.ts` | Frontend event subscription (status, transcript, metrics, errors, model download) and actions; display-only transcript view (no client-side reconciliation) |
| `src/styles/phase2.css` | Transcript stream, chain status, license/download panel, WAV form, metrics styling |
| `scripts/install-nemo-runtime.ps1` | Copies the v0.3.1 CUDA runtime DLLs into `%APPDATA%\com.voxen.desktop\runtime\nemo-speech\bin` |
| `docs/development/PHASE_2_PLAN.md`, `docs/development/PHASE_2_REPORT.md` | Phase 2 plan and this report |
| `validation/phase2/*` | Screenshots, release hardware test logs, model checksum record, README |

### Modified

| File | Change |
|---|---|
| `src-tauri/Cargo.toml` / `Cargo.lock` | Added `libloading`, `sha2`, `hex`, `reqwest` (blocking + rustls), `rfd`, `uuid`, `tokio` (sync) |
| `src-tauri/src/lib.rs` | `AppState` now owns `SharedEventSink`, `Arc<AsrManager>`, `Arc<ModelDownloadManager>`; initializes with `TauriEventSink`; registers Phase 2 commands |
| `src-tauri/src/paths.rs` | Added `resource_dir` and `allow_dev_runtime_search` (tests disable dev fallback) |
| `src-tauri/src/settings/mod.rs` | `OnboardingSettings` adds `acceptedModelIds`, `modelNoticeAcceptedAtMs`, `accepts_model_license()` helper |
| `src-tauri/src/models/mod.rs` | Added `descriptor()`, `model_path()`, exports new submodules; model sources reordered so accessible ModelScope mirror is first with NVIDIA Hugging Face fallback |
| `src-tauri/src/platform/mod.rs`, `windows.rs` | Added `process_rss_mb`, `gpu_memory_used_mb`, `open_url` helpers |
| `src-tauri/src/commands/app.rs` | `get_backend_status` reports actual loaded engine/backend state rather than Phase 1 placeholder |
| `src-tauri/src/commands/mod.rs` | Added `asr` command module |
| `src/services/tauri.ts`, `src/stores/AppStore.tsx` | Phase 2 DTOs, invoke wrappers, `applySettings`, `refreshModels`, `refreshBackendStatus` |
| `src/services/format.ts` | Latency/segment time/speed/short-id formatters |
| `src/features/transcription/LivePage.tsx` | Replaced Phase 1 idle shell with Phase 2 ASR engine test mode UI |
| `src/features/dashboard/DashboardPage.tsx`, `src/app/routes.ts` | Updated Phase 2 labels/roadmap and Live description |
| `src/main.tsx`, `.gitignore`, `README.md` | Import Phase 2 styles; ignore `.partial` files; document Phase 2 |

`research/` and `RESEARCH_HANDOFF.md` were **not modified**.

---

## 3. Native APIs integrated

Authoritative header: `research/benchmark/tools/nemo-speech/nemo-speech-0.3.1-windows-x86_64-cuda/include/nemo_speech/asr.h`.
Exports verified with `dumpbin /exports`. Functions bound and used:

- `nemo_speech_asr_version` → `"nemo-speech-asr 0.3.1"`
- `nemo_speech_asr_create` / `nemo_speech_asr_destroy`
- `nemo_speech_asr_recognition_options_default`
- `nemo_speech_asr_streaming_recognize`
- `nemo_speech_asr_stream_push_f32`
- `nemo_speech_asr_stream_finish`
- `nemo_speech_asr_stream_next`
- `nemo_speech_asr_stream_close`
- `nemo_speech_asr_result_is_final`
- `nemo_speech_asr_result_audio_processed`
- `nemo_speech_asr_result_alternative_count`
- `nemo_speech_asr_result_transcript`
- `nemo_speech_asr_result_confidence`
- `nemo_speech_asr_result_word_count`
- `nemo_speech_asr_result_word_text`
- `nemo_speech_asr_result_word_start_time`
- `nemo_speech_asr_result_word_end_time`
- `nemo_speech_asr_result_word_confidence`
- `nemo_speech_asr_result_destroy`
- `nemo_speech_asr_last_error`

Ownership/threading:

- Opaque handles are owned by `NemoRecognizer` / `NemoStream`; each has a single `Drop` that calls the
  matching native destroy/close exactly once. `NemoResult` is copied to owned Rust data, then
  `nemo_speech_asr_result_destroy` is called exactly once before returning.
- `NemoStream<'a>` borrows its recognizer, so it cannot outlive it.
- Every native call runs on the single dedicated `voxen-asr-worker` thread. Tauri commands only send
  messages / await oneshot replies; no blocking native call runs on the UI/command thread.
- `AsrManager::drop` cancels work, sends `Shutdown`, and joins the worker; worker drop releases the
  stream (if any), recognizer, and DLL library in order.
- Recognizer config: `backend.gpu = 0` for CUDA / `-1` for CPU, `model.path` absolute, all optional
  subsystem pointers null (runtime defaults). Recognition options from
  `nemo_speech_asr_recognition_options_default()` with `interim_results=true`,
  `enable_word_time_offsets=true`, `enable_automatic_punctuation=true`.

Runtime behavior observed from the native log:

```
[asr] model=nemotron-speech-streaming-en-0.6b.q8_0.gguf head=rnnt backend=CUDA0
[asr] mode=streaming head=rnnt left=70 center=1 right=1 attention=72 encoder-frames step=160ms
```

---

## 4. Runtime discovery, DLLs and CUDA

Search order (`src-tauri/src/asr/runtime.rs`):

1. `VOXEN_NEMO_RUNTIME_DIR` (root containing `bin\`, or the `bin` directory itself)
2. `%APPDATA%\com.voxen.desktop\runtime\nemo-speech`
3. Tauri bundled `resource_dir\nemo-speech` (and `resource_dir\resources\nemo-speech`)
4. Development workspace fallback: walks up from exe/current dir to
   `research/benchmark/tools/nemo-speech/nemo-speech-0.3.1-windows-x86_64-cuda`

Required DLLs checked before loading (verified via `dumpbin /dependents`):
`nemo_speech_asr_c.dll`, `nemo_speech_asr.dll`, `nemo_speech_speechlm.dll`, `ggml.dll`,
`ggml-base.dll`, `ggml-cpu.dll`, `llama.dll`, `llama-common.dll`, `vcomp140.dll`, `concrt140.dll`,
the MSVC runtime DLLs; CUDA availability additionally requires `ggml-cuda.dll`, `cublas64_13.dll`,
`cublasLt64_13.dll`. Loading uses `LOAD_WITH_ALTERED_SEARCH_PATH` on the absolute DLL path so
runtime-local dependencies resolve from the runtime `bin` directory.

Readiness is reported as distinct flags (not conflated):

| Field | Meaning on validation machine |
|---|---|
| `gpuDetected` | `true` (`NVIDIA GeForce RTX 4060 Ti · 8.0 GB` via nvidia-smi) |
| `cudaRuntimeAvailable` | `true` (GPU + all CUDA runtime DLLs present) |
| `cudaInitialized` | `true` only after `nemo_speech_asr_create` succeeded with `gpu=0` |
| `runtimeLoaded` | `true` (`nemo-speech-asr 0.3.1`) |
| `engineLoaded` | `true` (native recognizer exists) |
| `modelReady` | `true` (model verified and loaded) |
| `activeBackend` | `"cuda"` (or `"cpu"` when CPU fallback/selected) |

Backend selection (`backend_attempt_plan`):

- `Auto` → try CUDA device `deviceIndex`, then explicit CPU fallback (`gpu=-1`); if CUDA fails, status
  note records the CUDA error and `activeBackend` is `"cpu"`, `cudaInitialized=false`.
- `Cuda` → CUDA only; failure returns a structured error (`nemo_*`) with native `last_error` text.
- `Cpu` → CPU only (`gpu=-1`); status note "CPU backend selected explicitly."

Validation result: CUDA loaded and inferred successfully; explicit CPU also succeeded (see §7).
The Auto-failure→CPU fallback branch is unit-tested for the attempt plan, but an actual forced CUDA
failure was not induced on this machine (documented as not empirically exercised).

---

## 5. Model licensing, download and verification

- License UI: Live Transcript displays the NVIDIA Open Model License notice, explains it is not OSI
  open-source, includes the required distribution notice text, and links to the license.
- Explicit acceptance: "Accept NVIDIA Open Model License" writes
  `onboarding.modelNoticeAccepted=true`, `acceptedModelIds=["nemotron-streaming-en-0.6b-q8_0"]`, and
  `modelNoticeAcceptedAtMs` to `%APPDATA%\com.voxen.desktop\settings.json`. Validation screenshot
  `04-license-accepted.png`; settings file confirmed the persisted values. Load and download refuse
  the model with `license_not_accepted` until accepted.
- Downloader: streams HTTP/HTTPS (reqwest blocking + rustls) into
  `<model>.partial` in the models directory, checks content length vs expected size, reports
  progress/cancel, verifies exact size and SHA-256, then atomically renames into place. On cancel or
  error the partial file is removed. Multiple registered sources are tried in order; current code
  lists the ModelScope mirror first (accessible in this network) with NVIDIA Hugging Face fallback.
- **Actual UI download result (validation):** clicked Download in the built release UI; the download
  completed, progress events updated the model card, the status changed to `Installed`, and the only
  file left in `%APPDATA%\com.voxen.desktop\models\` is:
  - `nemotron-speech-streaming-en-0.6b.q8_0.gguf` — **699,872,960 bytes**
  - SHA-256 **`d9a01898d2a611c8764e23a1c2f45e70bbd5a425dc4de93692ac951dd603812d`** (matches registry;
    recorded in `validation/phase2/model_download.txt`)
- Corruption/recovery: every model load runs size + SHA-256 verification before native creation;
  on mismatch returns `model_corrupt` with recovery text. UI also exposes **Verify SHA-256** and
  **Remove model** for recovery.
- Parakeet TDT 0.6B v3 remains registered (metadata/checksum) but is explicitly rejected for
  inference/load with an `unsupported` error in Phase 2.

---

## 6. WAV test input and transcript output

- Test WAV: `research/benchmark/datasets/librispeech_subset/1089-134691-0001.wav`
  - 16 kHz, mono, PCM16, 5.415 s (86,640 samples) → converted to float32.
  - Expected reference: “For a full hour he had paced up and down waiting, but he could wait no longer.”
- Streaming input contract: 160 ms chunks = 2,560 samples at 16 kHz (same chunking as the official
  C ABI smoke test); audio pushed as 16 kHz mono float32.
- **Actual output (release UI and release headless worker test):**
  > `For a full hour he had paced up and down waiting, but he could wait no longer`
- Event stream (release headless test): **17 events = 16 partial + 1 final**.
  - First partial: `seq=1, isFinal=false, revision=1, text="For", startMs=0, endMs=730, segmentId=<uuid>`
  - Final: `seq=17, isFinal=true, revision=17, startMs=640, endMs=4800, words=17, segmentId=<same uuid>`
  - Word examples from final result: `For 640..720ms`, `a 880..960ms`, `full 1120..1200ms`,
    `hour 1280..1360ms` (confidence 1.0 reported by native runtime for words; partial confidence 0
    is treated as unavailable / `null`).
  - Partial transcripts from the native engine are cumulative for the stream; the final result
    carries the full confirmed transcript plus word timings. `TranscriptSession` assigns segment
    IDs/revisions, keeps provisional vs confirmed separate, ignores duplicate final events, and the
    frontend only renders events (no client-side reconciliation).
- UI verified: provisional text appears in the amber dashed panel while streaming; after finish the
  provisional panel is replaced by a `Confirmed` segment with `0:00.6 – 0:04.8`, `Segment 1`,
  `17 words` (screenshots `10-wav-running.png`, `11-wav-finished-metrics.png`).

---

## 7. Performance measurements (actual hardware)

Hardware: RTX 4060 Ti 8 GB, 32 GB RAM, i5-13400F, Windows 11. **Not the RTX 4060/16 GB brief target.**
All values below are actual measurements from the release build; no estimates are included.

### Release headless worker test — CUDA (`validation/phase2/cuda_e2e_raw.log`)

| Metric | Value |
|---|---:|
| Active backend | `cuda` |
| Runtime version | `nemo-speech-asr 0.3.1` |
| Audio duration / processed | 5,415 ms / 5,415 ms |
| Runtime load | 51 ms |
| Model SHA-256 verification (700 MB) | 444 ms |
| Native model load (`create_recognizer`, includes CUDA init) | 130 ms |
| Total load (status `load_time_ms`, includes runtime + verify + create) | 629 ms |
| Stream open | 0 ms |
| First text latency (streaming wall, real-time paced) | **645 ms** |
| First text model compute time | 437 ms |
| Finalization latency (end of audio → final) | **8 ms** |
| Total model compute (push + next + finish) | 589 ms |
| Compute RTF (model-only) | **0.1088** |
| Wall time (real-time pacing) / Wall RTF | 5,424 ms / 1.0017 |
| Partial / final events | 16 / 1 |
| Process RSS peak (sample) | 573 MB |
| Whole-GPU memory used (includes desktop baseline) | 2,406 MB |

### Release UI end-to-end test (same WAV, real-time paced; screenshot `12b-wav-metrics.png`)

| Metric | UI value |
|---|---:|
| First text latency | 645 ms (model compute 422 ms) |
| Finalization latency | 8 ms |
| Compute RTF | 0.104 (563 ms compute / 5 s audio) |
| Wall RTF | 1.001 (5.42 s wall) |
| Model load (native create) | 172 ms (runtime load 61 ms; SHA-256 verify 476 ms) |
| Events | 16 partial · 1 final |
| Process RSS | 591 MB |
| Whole-GPU memory used | 2,538 MB |

### Release headless worker test — explicit CPU (`validation/phase2/cpu_e2e_raw.log`)

| Metric | Value |
|---|---:|
| Active backend | `cpu` |
| First text latency | 678 ms |
| First text compute | 402 ms |
| Finalization latency | 77 ms |
| Compute time / Compute RTF | 1,621 ms / **0.2994** |
| Wall time / Wall RTF | 5,493 ms / 1.0144 |
| Partial / final events | 16 / 1 |
| Process RSS | 1,081 MB |

Interpretation / separation:

- **Model-only inference** = compute time (push/next/finish) and compute RTF (CUDA 0.109, CPU 0.299
  for this 5.4 s sample) plus model-load timings.
- **Complete application-level latency in Phase 2** covers WAV file input → worker → FFI → transcript
  event → UI. First text latency 645 ms includes real-time pacing to the first produced words plus
  inference; finalization 8 ms is the end-of-audio → final result delay. It does **not** include
  WASAPI/process capture, microphone, or VAD because those are Phase 3 and are not implemented.
- GPU memory numbers are whole-GPU `nvidia-smi` readings including the Windows desktop baseline
  (~1.3 GB idle on this machine); they are not per-process VRAM.
- UI end-to-end numbers were manually observed from the running release app; the headless release
  test provides reproducible machine-readable logs.

---

## 8. Tests and quality checks

| Check | Result |
|---|---|
| `npm run typecheck` | Pass |
| `npm run build` | Pass |
| `cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check` | Pass |
| `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | Pass (0 warnings) |
| `cargo test --manifest-path src-tauri/Cargo.toml --lib` | **60 passed, 0 failed; 3 ignored** |
| `cargo test --release ... real_wav_cuda_end_to_end -- --ignored --nocapture` | Pass (actual CUDA inference; log saved) |
| `cargo test --release ... real_wav_cpu_end_to_end -- --ignored --nocapture` | Pass (actual CPU inference; log saved) |
| `npm run tauri build -- --no-bundle` | Pass (`src-tauri/target/release/voxen.exe`) |
| Manual release UI validation | Pass (license acceptance, download/SHA verify, engine load, WAV streaming, partial + final display, metrics, screenshots in `validation/phase2/`) |

Phase 2 unit-test additions include: C ABI layout/offset pinning and native error mapping; runtime
discovery/DLL checks; WAV PCM16/float32 parsing and format rejection; SHA-256 verification (known
vector, mismatch, missing, size); downloader atomic install, SHA/size mismatch cleanup, truncated
download, pre-cancellation cleanup, overwrite semantics; transcript partial revisioning, immutable
final, duplicate final suppression, timestamp conversion, event serialization; worker backend
attempt plan, missing-runtime error handling, unsupported model rejection; settings license
acceptance helper.

Hardware tests are intentionally `#[ignore]` and separate from ordinary CI; compilation success was
not treated as CUDA success (both release hardware tests were actually executed).

---

## 9. Known limitations / remaining issues

1. **Runtime distribution:** NeMo-Speech.cpp runtime DLLs are not bundled into the installer in Phase 2.
   Discovery supports env override, per-user app data runtime directory (see
   `scripts/install-nemo-runtime.ps1`), Tauri resource dir, and dev research fallback (used in
   validation). Installer bundling/copying of the ~620 MB runtime remains to be configured and tested.
2. **RTX 4060 / 16 GB target not measured:** actual validation hardware is RTX 4060 Ti 8 GB / 32 GB RAM
   as clarified; no RTX 4060 8 GB / 16 GB measurements exist yet.
3. **System/application audio capture not implemented:** Phase 2 only accepts WAV file input; no
   WASAPI, process loopback, microphone, VAD, or application enumeration. Phase 3 is untouched.
4. **Transcript UI persistence:** transcript events are displayed and held in Rust/worker memory, but
   sessions/segments are not yet written to SQLite (Phase 4/6); closing the app discards test
   transcripts. History remains empty.
5. **Endpointing/stream structure:** Phase 2 streams a whole WAV as one native stream with a single
   final result at `stream_finish` (endpointing is left at runtime defaults/disabled for this test).
   VAD-driven multi-segment streaming arrives in Phase 3/4.
6. **WAV format contract:** only 16 kHz mono PCM16 or float32 WAV is accepted; conversion of other
   rates/channels is rejected with a clear message (resampling/capture conversion belongs to Phase 3).
7. **Auto CUDA → CPU fallback branch:** implemented and unit-tested for the attempt plan; an actual
   forced CUDA failure was not induced. Explicit CPU backend was executed successfully.
8. **Model download source order:** validation download tried Hugging Face first (blocked in this
   network) then succeeded via the ModelScope mirror; the registry now lists the ModelScope mirror
   first to avoid the ~30 s connect timeout in this environment. Both sources are in metadata.
   Download cancellation/progress UI was unit-tested but not visually observed end-to-end because the
   local mirror completed quickly.
9. **Installer bundle (NSIS/MSI) and code signing** still not tested; build used `--no-bundle`.
10. **No Git repository/remote:** none exists in the workspace; no commits/pushes were made.
11. **Parakeet TDT 0.6B v3 inference** remains unsupported/disabled by design; only metadata is
    registered.
12. **Confidence fields:** Nemotron partial confidence is 0.0 and is surfaced as `null`; final word
    confidence is 1.0 from the runtime. They are not calibrated probabilities.
13. **Long-form/continuous test:** Phase 2 WAV validation used a 5.4 s sample; 30/60-minute continuous
    sessions require Phase 3 capture + Phase 7 soak testing.

---

## 10. Recovery procedures

| Problem | Action |
|---|---|
| Runtime not found / missing DLLs | Run `scripts/install-nemo-runtime.ps1` (source default: research runtime) to copy DLLs to `%APPDATA%\com.voxen.desktop\runtime\nemo-speech\bin`, or set `VOXEN_NEMO_RUNTIME_DIR` to the runtime root/bin. Restart or click Refresh/Load model. |
| Model file corrupt / SHA mismatch | Live Transcript → **Verify SHA-256** to confirm; **Remove model**, then re-accept/download. Loading a corrupt model fails with `model_corrupt` and does not call the engine. |
| Download interrupted/cancelled/failed | Partial file is removed automatically; click Download again. Check network access to the ModelScope mirror or Hugging Face. |
| CUDA initialization failure with `Auto` | Worker falls back to CPU explicitly, sets `activeBackend="cpu"`, `cudaInitialized=false`, and reports the CUDA error in the engine note. With `Cuda` preference, an error is shown instead of silent fallback. |
| Engine error during streaming | Worker releases the native recognizer and reports `asr-error`/status `error`; click Load model or start the test again to recreate runtime/recognizer. |
| App/engine shutdown | Model unload or app exit cancels the job, closes stream, destroys recognizer, unloads DLL, joins worker thread. |

---

## 11. WAV test procedures

**Desktop UI (release build):**

1. `npm run tauri build -- --no-bundle`; run `src-tauri\target\release\voxen.exe`.
2. Open **Live Transcript**.
3. Accept the NVIDIA Open Model License (once); click **Download model** and wait for `Installed`
   (SHA-256 verified). Optional: **Verify SHA-256**.
4. Click **Load model** (or start a test directly). Confirm readiness chain: GPU detected, CUDA
   runtime DLLs available, CUDA initialized Yes, Engine loaded Ready, Model ready Loaded/Active
   backend CUDA.
5. In **WAV test harness**, paste/browse `research/benchmark/datasets/librispeech_subset/1089-134691-0001.wav`
   (16 kHz mono PCM16). Keep "Pace audio at real time" checked.
6. Click **Start test transcription**. Observe provisional text, then Confirmed segment, and Engine
   metrics.

**Headless hardware tests (release):**

```powershell
# CUDA end-to-end (uses the research runtime fallback + research model WAV)
cargo test --release --manifest-path src-tauri/Cargo.toml --lib asr::worker::tests::real_wav_cuda_end_to_end -- --ignored --nocapture

# Explicit CPU end-to-end
cargo test --release --manifest-path src-tauri/Cargo.toml --lib asr::worker::tests::real_wav_cpu_end_to_end -- --ignored --nocapture
```

---

## 12. Next phase (not started)

Phase 3 — Windows application-level audio capture (process loopback, application enumeration,
device loopback option, resampling, Silero VAD, bounded audio pipeline) — was **not** begun, per
instructions. Stop after Phase 2 and wait for further instructions.
