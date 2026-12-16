# Validation Evidence — Phase 2 (Native ASR Engine)

Date: 2026-12-15
Machine used (per user clarification): Windows 11 10.0.26300, Intel Core i5-13400F (10C/16T),
**32 GB RAM**, **NVIDIA GeForce RTX 4060 Ti 8 GB**, driver 616.92.
This is the actual development machine; the earlier brief's RTX 4060 8 GB / 16 GB RAM figures are
not the measured hardware for these results.

## Raw artifacts in this directory

| File | Contents |
|---|---|
| `cuda_e2e_raw.log` | Release-mode headless worker test: real NeMo runtime + downloaded/verified model + real WAV, CUDA backend. Includes status, transcript events, metrics JSON. |
| `cpu_e2e_raw.log` | Same test with explicit CPU backend (`gpu=-1`). |
| `model_download.txt` | `stat` size + `sha256sum` of the model file installed by the desktop UI download flow, with expected SHA-256. |
| `01-dashboard.png` | Phase 2 release app launch — dashboard (Phase 1 pages preserved). |
| `02-live-initial.png` | Live Transcript test mode before license/model setup: readiness chain shows GPU detected + CUDA DLLs, CUDA initialized No, engine/model not loaded. |
| `03-live-scrolled.png` | Model card with NVIDIA Open Model License notice and acceptance button. |
| `04-license-accepted.png` | After clicking Accept: license state persisted; Download enabled. |
| `05-download-starting.png`, `06-download-progress.png` | Download started / model Installed after SHA-256 verification (status changed to Installed; Download button replaced by Verify/Remove). |
| `07-engine-ready.png` | After Load model: Engine ready, CUDA initialized Yes, Model ready Loaded, Active backend CUDA. |
| `08-test-audio-panel.png` | WAV test harness panel. |
| `09-wav-running.png` | WAV path pasted, Start enabled (before starting). |
| `10-wav-running.png` | Real-time streaming in progress: provisional transcript text (`Provisional`, revision 14) visible, status Transcribing, CUDA initialized Yes, active backend CUDA. |
| `11-wav-finished-metrics.png` | Final confirmed segment for the WAV (`Confirmed`, 0:00.6 – 0:04.8, Segment 1, 17 words) and Engine ready status. |
| `12-wav-metrics.png`, `12b-wav-metrics.png` | Test panel and Engine metrics card populated from the real run (first text 645 ms, compute 422 ms, finalization 8 ms, compute RTF 0.104, wall RTF 1.001, 16 partial + 1 final, RSS 591 MB, GPU memory 2538 MB whole GPU). |

## Reproducible commands

```powershell
# Static quality gates (no GPU required)
npm run typecheck
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --lib

# Release hardware tests (GPU/runtime/model required; run separately from CI)
cargo test --release --manifest-path src-tauri/Cargo.toml --lib asr::worker::tests::real_wav_cuda_end_to_end -- --ignored --nocapture
cargo test --release --manifest-path src-tauri/Cargo.toml --lib asr::worker::tests::real_wav_cpu_end_to_end -- --ignored --nocapture

# Release app
npm run tauri build -- --no-bundle
.\src-tauri\target\release\voxen.exe
```

## Key observed results

### Model download + license (desktop UI)

- Accepted NVIDIA Open Model License in UI; persisted to `settings.json`:
  - `onboarding.modelNoticeAccepted = true`
  - `onboarding.acceptedModelIds = ["nemotron-streaming-en-0.6b-q8_0"]`
  - `onboarding.modelNoticeAcceptedAtMs = 1797343490613` (local timestamp)
- Download completed via ModelScope mirror fallback (Hugging Face unreachable in this network);
  installed file:
  - `%APPDATA%\com.voxen.desktop\models\nemotron-speech-streaming-en-0.6b.q8_0.gguf`
  - 699,872,960 bytes
  - SHA-256 `d9a01898d2a611c8764e23a1c2f45e70bbd5a425dc4de93692ac951dd603812d` (matches registry)
  - No `.partial` or temp files remained afterward.

### CUDA headless release run (WAV `1089-134691-0001.wav`, 5.415 s, 16 kHz mono PCM16)

- Runtime: `nemo-speech-asr 0.3.1`, located via development workspace fallback from
  `research/benchmark/tools/nemo-speech/nemo-speech-0.3.1-windows-x86_64-cuda/bin/nemo_speech_asr_c.dll`.
- Native log: `backend=CUDA0`, `mode=streaming head=rnnt left=70 center=1 right=1 attention=72 encoder-frames step=160ms`.
- Status: `gpuDetected=true`, `cudaRuntimeAvailable=true`, `cudaInitialized=true`,
  `engineLoaded=true`, `modelReady=true`, `activeBackend="cuda"`, `loadTimeMs=629`.
- Transcript: 17 events (16 partial + 1 final). Final text:
  `For a full hour he had paced up and down waiting, but he could wait no longer`
  - Final segment: start 640 ms, end 4800 ms, 17 words; first words: `For 640..720ms`,
    `a 880..960ms`, `full 1120..1200ms`, `hour 1280..1360ms`.
- Metrics: runtime load 51 ms; SHA-256 verify 444 ms; native model load 130 ms; first text latency
  645 ms (compute 437 ms); finalization 8 ms; compute 589 ms; compute RTF 0.1088; wall 5424 ms;
  wall RTF 1.0017; RSS 573 MB; whole-GPU memory used 2406 MB.

### Explicit CPU headless release run

- Status: `activeBackend="cpu"`, `cudaInitialized=false`, note “CPU backend selected explicitly.”
- Same final transcript; compute 1621 ms; compute RTF 0.2994; first text 678 ms; finalization 77 ms;
  RSS 1081 MB.

### Unit tests

`cargo test --lib` → **60 passed, 0 failed, 3 ignored** (the 3 ignored are real-hardware tests:
probe, CUDA e2e, CPU e2e). Includes Phase 1 tests, so earlier functionality remains intact.

## NOT TESTED / limitations

- Phase 3 capture (WASAPI/process loopback, microphone, VAD, app enumeration) — not implemented.
- RTX 4060 8 GB / 16 GB RAM target — validation used the actual RTX 4060 Ti 8 GB / 32 GB machine.
- Actual forced CUDA-failure → CPU fallback in `Auto` mode (explicit CPU was tested; attempt plan
  unit-tested).
- Installer NSIS bundle (build used `--no-bundle`); runtime not bundled into installer (discovery
  supports env/appdata/resource/dev paths; see `scripts/install-nemo-runtime.ps1`).
- Long-duration (30/60 min) streaming and SQLite transcript persistence.
- UI download cancellation/progress timing was unit-tested but not visually captured end-to-end
  (local mirror download completed quickly).
