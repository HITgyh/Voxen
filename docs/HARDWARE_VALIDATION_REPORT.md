# Voxen Hardware Validation Report (Phase 9)

Date: 2026-12-16
Build under test: Voxen **v0.1.1** (installed NSIS build at `D:\app\Voxen`, product/file version
0.1.1, SHA-256 installer `9a0da913...7d3b66b4`).

## 1. Test environment (verified)

| Item | Value |
|---|---|
| OS | Windows 11, OS build **10.0.26300**, x64 |
| CPU | Intel Core i5-13400F, 10 cores / 16 threads |
| RAM | 32 GB (34,191,036,416 bytes) |
| GPU | NVIDIA GeForce RTX 4060 Ti, 8 GB (8,188 MiB), compute capability 8.9 |
| NVIDIA driver | **616.92**, CUDA UMD **13.4** (`nvidia-smi`) |
| Audio endpoints | Realtek High Definition Audio (`{c40cc652-d258-4d08-b1b8-04dff3f2a71a}`), MCHOSE V9 PRO headset (`{dd0eec0c-0a37-48f0-b4ef-53149781e04d}`); default during tests: MCHOSE V9 PRO |
| Mix format | 48,000 Hz, 8 channels, 32-bit float (Windows default endpoint mix format); process-loopback requested 48,000 Hz stereo PCM16 with `AUTOCONVERTPCM` |
| Runtime | NeMo-Speech.cpp v0.3.1 Windows x64 CUDA (installed archive hash verified); Nemotron Streaming EN 0.6B Q8_0 (699,872,960 bytes, SHA-256 verified); Silero VAD v5 + ONNX Runtime 1.28.2 |
| Bluetooth audio | No Bluetooth audio endpoint present on this machine — **NOT TESTED** |

### Test fixture disclosure

The original LibriSpeech/research benchmark dataset files had been removed locally to save disk
space. No test code was modified; to execute the existing hardware tests locally, ignored
`research/benchmark/...` fixture paths were repopulated with:

- **Model:** local copy of the same official Nemotron Q8_0 GGUF (`699,872,960` bytes, expected
  SHA-256 matched by the test harness).
- **Runtime:** `VOXEN_NEMO_RUNTIME_DIR=D:\app\Voxen\nemo-speech` (the runtime bundled by the
  v0.1.1 installer).
- **Speech WAVs:** 16 kHz mono PCM16 Windows SAPI (Microsoft Zira) synthesized speech WAVs:
  - `1089-134691-0001.wav` — "For a full hour, he had paced up and down, waiting, but he could wait
    no longer." (recognized exactly as `For a full hour he had paced up and down waiting, but he
    could wait no longer`)
  - `1089-134691-0020.wav` — "Hello. This is a separate test application speaking. Hello."
  - `validation/phase3/clip_a_silence.wav` — two copies of `0001.wav` separated by 4 s silence
    with leading/trailing silence (duration 58.81 s).
  - Chrome test playback used `validation/phase3/player_a.html` looping the 0001 fixture.

These are synthetic speech fixtures, not the original LibriSpeech recordings; however the actual
CUDA/CPU ASR engine, Silero VAD, WASAPI Process Loopback, persistence, export, and UI code were
executed on the real hardware. The original LibriSpeech files were not re-downloaded.

## 2. Review of all ignored tests (`#[ignore]`)

All **13** ignored hardware-dependent tests were individually executed with
`--ignored --nocapture` on the reference machine in Phase 9. None were removed or converted to
fake tests. Ignored tests remain ignored for default `cargo test`/hosted CI; result count reported
by normal `cargo test` is 154 passed + 13 ignored.

| # | Test name | Purpose | Why ignored / hardware & environment required | How to run | Executed in Phase 9 | Last result |
|---|---|---|---|---|---|---|
| 1 | `asr::nemo::tests::real_wav_probe` | Direct NeMo runtime/model WAV streaming probe | Local NeMo runtime, Nemotron model, research WAV | `VOXEN_NEMO_RUNTIME_DIR=D:\app\Voxen\nemo-speech cargo test --lib asr::nemo::tests::real_wav_probe -- --ignored --nocapture` | Yes | **PASSED** — runtime version `nemo-speech-asr 0.3.1`, final transcript matched expected phrase |
| 2 | `asr::worker::tests::real_wav_cuda_end_to_end` | AsrManager full WAV streaming, partial/final, metrics, CUDA | Installed runtime + model; CUDA GPU | same env, test `asr::worker::tests::real_wav_cuda_end_to_end` | Yes | **PASSED** (see CUDA metrics) |
| 3 | `asr::worker::tests::real_wav_cpu_end_to_end` | AsrManager WAV streaming on CPU fallback | Installed runtime + model | same env, test `asr::worker::tests::real_wav_cpu_end_to_end` | Yes | **PASSED** (see CPU metrics) |
| 4 | `audio::vad::tests::real_silero_vad_inference_on_speech_and_silence` | Silero ONNX VAD inference, segmenter events, silence probability | Bundled VAD ONNX + ONNX Runtime + research WAV | `cargo test --lib audio::vad::tests::real_silero_vad_inference_on_speech_and_silence -- --ignored --nocapture` | Yes | **PASSED** — frames=242, max_prob=1.000, avg_infer=0.100 ms, silence_max=0.033, started=1/ended=1/discarded=0 |
| 5 | `audio::windows::tests::real_enumerate_audio_sessions` | WASAPI audio session enumeration | Interactive Windows audio endpoint + active playback | `cargo test --lib audio::windows::tests::real_enumerate_audio_sessions -- --ignored --nocapture` | Yes | **PASSED** — endpoint MCHOSE V9 PRO, Chrome PID 24912 active/supported, sessions=1 |
| 6 | `audio::windows::tests::real_process_loopback_capture_receives_audio` | Raw WASAPI Process Loopback capture | Active playback app on default endpoint | test `audio::windows::tests::real_process_loopback_capture_receives_audio` | Yes | **PASSED** — 120,000 frames, 250 packets, 0 silent, activation 0 ms, error=None |
| 7 | `audio::windows::tests::real_process_loopback_rejects_missing_target_process` | Missing target validation error path | Windows process-loopback API/thread | test `audio::windows::tests::real_process_loopback_rejects_missing_target_process` | Yes | **PASSED** — `target_process_exited`, non-recoverable, notify user |
| 8 | `audio::live::tests::real_live_capture_chrome_transcribes_and_reports_metrics` | Chrome live capture + VAD + CUDA streaming + metrics | Runtime/model/VAD + Chrome playing `player_a.html` | env + test; Chrome test page must be playing | Yes | **PASSED** — 14.05 s captured, 2 finals, ASR CUDA streaming, 0 drops/backlog, RTF 0.0567, first-text 605 ms, finalization 12 ms |
| 9 | `audio::live::tests::real_live_capture_isolates_selected_chrome_from_second_app` | Process-tree isolation Chrome vs second app | Chrome + PowerShell WAV player simultaneously | test `audio::live::tests::real_live_capture_isolates_selected_chrome_from_second_app` with Chrome playing | Yes | **PASSED** — Chrome PID 24912 captured; PowerShell PID 24060 audio did not leak; finals only expected phrase |
| 10 | `audio::live::tests::real_live_capture_stops_on_target_exit_and_restart_requires_new_identity` | Target exit and restarted-process new identity | Chrome/PowerShell playback + runtime/model | test `...stops_on_target_exit_and_restart_requires_new_identity` | Yes | **PASSED** — old PID 18180 → `target_process_exited`; new PID 25056 identified separately and transcribed `hello` |
| 11 | `audio::live::tests::real_live_capture_handles_silent_period_without_fake_speech` | No fake speech during 4 s silence, VAD low probability | Runtime/model + `clip_a_silence.wav` | test `...handles_silent_period_without_fake_speech` | Yes | **PASSED** — 2 speech utterances with gap, 2 finals expected phrase, 22.08 s captured, VAD avg 0.251 ms, 0 discarded |
| 12 | `audio::live::tests::real_live_capture_persists_final_segments_for_history_and_export` | SQLite persistence + history query + TXT/SRT/VTT/JSON export from live capture | Runtime/model + PowerShell WAV player | test `...persists_final_segments_for_history_and_export` | Yes | **PASSED** — session Completed, 16.565 s, 2 segments/5 words, 4 partial/2 final, all export formats contained expected text |
| 13 | `audio::live::tests::real_live_capture_target_exit_finalizes_session_failed_and_preserves_segments` | Failed session finalization on target exit preserves segments | Runtime/model + PowerShell WAV player | test `...target_exit_finalizes_session_failed_and_preserves_segments` | Yes | **PASSED** — state `TargetProcessExited`, DB status Failed, 2 segments/3 words preserved (`dropped=480` reported on exit path) |

Notes:
- Test 13 reported `dropped=480` frames in the shutdown/target-exit path while still passing its
  persistence assertions; this is recorded as observed rather than hidden. It is not a test
  failure, but should be monitored for backlog/drop behavior on abrupt target termination.
- `cargo test` default still reports these tests as ignored; hosted GitHub CI does not run them.

## 3. CUDA hardware validation results

From `real_wav_cuda_end_to_end` (CUDA backend, real-time-paced 7.405 s fixture):

1. **NVIDIA GPU detection:** Verified — `NVIDIA GeForce RTX 4060 Ti`, 8 GB, compute capability 8.9.
2. **Driver version:** Verified — 616.92, CUDA UMD 13.4.
3. **CUDA runtime initialization:** Verified — `cudaInitialized=true`, `activeBackend=cuda`,
   runtime call reports `nemo-speech-asr 0.3.1`.
4. **NeMo-Speech.cpp CUDA backend:** Verified — active backend CUDA; CUBLAS/cuBLASLt bundled
   libraries loaded; streaming worked.
5. **Nemotron model loading:** Verified — Q8_0 GGUF size/SHA-256 verification matched registry;
   model verify 11,296 ms (including 700 MB SHA-256 check), native model load 116 ms, runtime load
   55 ms.
6. **Real WAV streaming recognition:** Verified — 18 transcript events, final transcript:
   `For a full hour he had paced up and down waiting, but he could wait no longer`.
7. **Partial transcript generation:** Verified — 17 partial events produced before final.
8. **Final transcript generation:** Verified — 1 final event with 17 words and word timestamps
   (e.g. `For 480..560ms`, `a 720..800ms`, `full 800..880ms`, `hour 1040..1120ms`).
9. **Model unloading:** Existing unit tests cover unload/load lifecycle; the Phase 9 hardware test
   dropped the manager after completion without crash. Direct hardware unload/reload UI was not
   separately benchmarked in Phase 9 (**NOT TESTED**).
10. **Repeated initialization and shutdown:** Installed app **20 start/stop cycles** with CUDA
    streaming succeeded (see §6); per-capture start averaged 61 ms (max 653 ms) with model/runtime
    reuse; no startup errors.

| CUDA metric (Phase 9) | Measured value |
|---|---|
| Audio fixture duration | 7.405 s |
| Processed audio | 7.405 s |
| Runtime load | 55 ms |
| Model SHA-256 verification | 11,296 ms |
| Model load (native create) | 116 ms |
| Stream open | 0 ms |
| Compute time | 594 ms |
| Compute RTF | **0.0802** |
| First-text latency | **490 ms** (first-text compute 392 ms) |
| Finalization latency | **12 ms** |
| Partial / final events | 17 / 1 |
| Process RSS | **568.7 MB** |
| GPU memory used (nvidia-smi total, includes desktop baseline) | **2,056 MB** (baseline ~1,007 MiB; incremental ~1 GB) |
| Transcript output | `For a full hour he had paced up and down waiting, but he could wait no longer` |

### CPU fallback comparison (same fixture)

| CPU metric (Phase 9) | Measured value |
|---|---|
| Active backend | `cpu` (CUDA initialized false) |
| Runtime load / model verify / model load | 51 ms / 11,469 ms / 36 ms |
| Compute time / RTF | 2,055 ms / **0.2775** |
| First-text latency | **520 ms** |
| Finalization latency | **115 ms** |
| Partial / final events | 17 / 1 |
| Process RSS | **1,082.3 MB** |
| GPU memory used | 1,004 MB (system baseline; CPU mode did not initialize CUDA) |
| Transcript output | Same exact phrase |

## 4. Audio hardware validation results

### Verified in Phase 9

- **Google Chrome Process Loopback:** passed live capture/transcription test (`Chrome PID 24912`,
  14.05 s captured, 2 finals, 0 dropped frames, 0 backlog ms, VAD 32 ms frames, inference average
  0.263 ms, CUDA streaming).
- **Microsoft Edge Process Loopback:** passed installed-app capture test during Phase 9 while
  Chrome was simultaneously playing a different fixture: Edge source `msedge.exe` PID 29704
  captured (`capturing`, CUDA streaming), overlay visible/no error, dropped 0/backlog 0, and
  overlay received only Edge's fixture text (`Hello`, `This is a separate test application
  speaking`, `Hello`) — no Chrome `full hour` speech leaked.
- **Multiple applications playing simultaneously / selected-application isolation:** Chrome and a
  separate PowerShell `SoundPlayer` WAV process were both active; Voxen captured only Chrome
  (PID 24912) and the finals contained only Chrome speech (no PowerShell/second-app phrases).
- **Silent period:** two speech utterances separated by 4 s real silence produced exactly two
  expected finals, no spurious extra segments, low VAD probability observed during silence, VAD
  average 0.251 ms; no fake speech.
- **Target application termination:** `target_process_exited` reported; capture stopped without
  source switch; restarted PowerShell process got a new identity (PID 18180 → 25056) and was
  transcribed as `hello`; failed session finalized as `Failed` preserving 2 segments/3 words.
- **Persistence/export while capturing:** session `Completed`, 16,565 ms, 2 segments/5 words;
  history filter, session detail, TXT/SRT/VTT/JSON exports verified by test.
- **Default render endpoint during tests:** MCHOSE V9 PRO (`{dd0eec0c-...}`), 48 kHz 8-ch float32
  mix format; process-loopback activation 0 ms, event-driven buffer 480 frames, 0 silent packets
  in loopback test.

### NOT TESTED in Phase 9 (explicit)

| Required scenario | Status / reason |
|---|---|
| VLC Media Player Process Loopback | **NOT TESTED** — VLC is not installed on the validation machine. |
| Microsoft Edge Process Loopback | **PASSED in Phase 9** (see §4 verified section; captured `msedge.exe` PID 29704 while Chrome played a different fixture; overlay text isolated to Edge audio). |
| Default output device changes during active capture | **NOT TESTED in Phase 9** (two endpoints Realtek/MCHOSE present; Phase 7 earlier observed Process Loopback continuing across a default switch with no rebuild, but this is not a new Phase 9 measurement). |
| Wired headphone hot-plug / switching | **NOT TESTED** — no explicit wired headphone endpoint change performed in Phase 9. |
| Bluetooth audio device changes | **NOT TESTED** — no Bluetooth audio endpoint available. |
| Audio format changes (different sample rate/channel count) | **NOT TESTED** — both available endpoints report 48 kHz 8-ch float32; no alternate format device available. |
| Forced device-invalidation rebuild/recovery (`AUDCLNT_E_DEVICE_INVALIDATED`) | **NOT TESTED** on hardware in Phase 9; logic remains unit-tested/Phase 7 documented as not hardware-reproduced. |

## 5. Installed release validation (v0.1.1)

- Installed NSIS `Voxen_0.1.1_x64-setup.exe` via silent per-user install to `D:\app\Voxen`
  (`installer_exit=0`); registry `DisplayName=Voxen`, `InstallLocation=D:\app\Voxen`,
  `DisplayVersion=0.1.1`; `voxen.exe` ProductVersion/FileVersion `0.1.1`; bundled runtime and
  licenses present.
- Installed app scenarios A–E (default/automatic source, manual source, saved source after restart,
  Quick Panel start, overlay lifecycle/language/shift/restart) passed in v0.1.1 validation as
  recorded in `docs/V0.1.1_BUGFIX_REPORT.md`; no managed-state error observed.
- Installer signature audit: unsigned installer/exe/uninstaller; vendor DLL signatures noted in
  `docs/CODE_SIGNING_AND_SMARTSCREEN.md`.

## 6. Repeated lifecycle and short stress tests (Phase 9)

Executed on installed v0.1.1 app (`D:\app\Voxen\voxen.exe`) with real Chrome audio loop and
backend/IPC commands:

- **20 start/stop capture cycles** (each start → 600 ms capture → stop/wait idle → overlay
  show/hide toggle → Quick Panel show/hide toggle):
  - Sessions before 56 → after 76 (**+20 sessions**, one per start; finalized normally).
  - Per-cycle capture state `capturing`, ASR state `streaming`, backend `cuda` for all 20 cycles.
  - Start call average **61 ms**, max **653 ms**; 0 start errors/capture errors; all cycles reached
    idle.
  - Overlay showed/hid and Quick Panel showed/hid 20 times; no initialization errors or managed
    state errors.
- **30-minute continuous transcription soak:** see §7.
- **60-minute continuous transcription:** **NOT TESTED** (not practical within this validation
  session; not claimed as passed).

## 7. Long-duration continuous transcription (30 minutes)

*(This section is populated from the running soak log below; see final results.)*

- Plan: installed v0.1.1, Chrome playing the looping 0001 speech fixture, selected via normal
  automatic source selection; one continuous capture session; 60 s metric samples; measured
  capture/processed duration, backlog, dropped frames/packets, ASR queue drops, utterance counts,
  ASR state/backend, process working set/CPU, GPU memory/utilisation; final stop, session
  completion, persisted history check, final memory.

**Result: PASSED — 30-minute continuous transcription completed.**

- Build: installed v0.1.1 (`D:\app\Voxen\voxen.exe`), source `chrome.exe|24912|1797410925059`, capture resumed automatically from saved/auto-selected Chrome; no manual interaction during soak.
- Actual elapsed: **1801 s (30 min 1 s)**; 30 one-minute samples plus start/end records.
- Capture/ASR: state remained `capturing`, ASR `streaming`, backend `cuda`, error/asrError `null` for all samples; 0 `backlogMs`, 0 `bufferedFrames` at every sample, 0 dropped frames, 0 dropped packets, 0 ASR queue drops.
- Audio processed: captured **1,801,720 ms**, processed **1,801,696 ms**.
- VAD/transcript: utterances started **241**, ended **240** before stop; final flush produced **240** active-session segments before completion and final session record **241 segments**, status `completed`, duration **1,801,857 ms** in `list_sessions`.
- Freshness/backlog peak: peak buffered frames max **5,280** (~110 ms at 48 kHz) across the 30-min run; no growing backlog.
- Memory: process working set **627 MB → 628 MB** (samples min 627 MB, max 629 MB; no growth trend); GPU memory used `nvidia-smi` total **2,144–2,218 MiB** (includes ~1 GiB Windows desktop baseline; no growth trend), GPU utilisation **0–7%**.
- CPU: process CPU time 97.2 s over ~1,801 s elapsed (~5.4% of one logical core average; sample-to-sample ~3.2 s/min).
- Persistence/finalization: `stop_capture` returned session to `idle`; latest session `69502209-9868-4741-ba6b-e28f0eb9725d` status `completed`, 241 segments, duration 1,801,857 ms; no error.
- UI responsiveness: main WebView IPC remained responsive to 30 periodic metric queries; overlay/Quick Panel open/close cycles were exercised separately in the 20-cycle stress test (overlay/Quick Panel were hidden during the continuous soak to avoid interacting with the measured session). Full UI interaction during soak is **NOT TESTED**; no hang/error occurred in IPC.
- 60-minute continuous transcription: **NOT TESTED** (not practical in this validation session; not claimed).

## 8. Remaining unverified items / limitations

- Clean Windows VM install and run (including missing/older VC++ runtime, missing WebView2) —
  **NOT TESTED**.
- Windows 10 build 20348+, Windows Server, ARM64/32-bit — **NOT TESTED/Not supported**.
- Non-reference NVIDIA GPUs/VRAM (<8 GB, RTX 4060 non-Ti, etc.), low-RAM (8/16 GB) and low-core CPU
  configurations — **NOT TESTED**.
- VLC/default-output switching/wired/Bluetooth/format-change scenarios listed in §4 — **NOT
  TESTED** (Edge passed).
- 60-minute soak — **NOT TESTED**.
- Model unload/load benchmark on real hardware — **NOT TESTED** (covered by existing unit tests;
  repeated capture init/shutdown covered by 20 cycles).
- Hardware tests used locally synthesized 16 kHz TTS speech fixtures instead of original
  LibriSpeech recordings (see fixture disclosure); real engine/audio code paths executed.
