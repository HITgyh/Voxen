# Validation Evidence — Phase 3 (Windows Application Audio Capture & Real-Time Pipeline)

Date: 2026-12-15
Machine used: Windows 11 10.0.26300, Intel Core i5-13400F (10C/16T), **32 GB RAM**,
**NVIDIA GeForce RTX 4060 Ti 8 GB** (driver 616.92, compute capability 8.9).
NeMo-Speech.cpp v0.3.1 CUDA runtime + verified Nemotron Streaming EN 0.6B Q8_0; bundled Silero VAD
v5 ONNX model + ONNX Runtime 1.28.2 DLL under `src-tauri/resources/`.

Everything below was executed on the real machine with the release executable/test binary. No
values are simulated. Test helpers in this folder:

- `player_a.html` — local HTML5 page looping `research/benchmark/datasets/librispeech_subset/1089-134691-0001.wav`
  ("For a full hour he had paced up and down waiting, but he could wait no longer") in Chrome.
- `play_wav_loop.ps1` — hidden PowerShell `System.Media.SoundPlayer` loop used as a second
  application and as a controllable local playback process (used by the ignored tests themselves).
- `clip_a_silence.wav` — clip A + 4 s digital silence + clip A (14.83 s, 16 kHz mono PCM16) for the
  silent-period test.

## Raw artifacts

| File | Contents |
|---|---|
| `vad_silero_raw.log` | Release test: real Silero ONNX model + ONNX Runtime DLL on LibriSpeech WAV: silence/speech probabilities, average inference time, segmenter counts. |
| `windows_enumeration_raw.log` | Release test: real default endpoint + two simultaneous active sessions (Chrome PID 23036 + PowerShell PID 40936), grouped by process identity. |
| `windows_loopback_capture_raw.log` | Release test: real process-loopback setup (requested 48 kHz stereo PCM16; default endpoint mix format 48 kHz stereo 32-bit float extensible; E_NOTIMPL note), 2.5 s capture with frames/packets/non-zero audio, clean stop. |
| `windows_missing_target_raw.log` | Release test: capture thread rejects a non-existent target before activation (`target_process_exited`). |
| `live_chrome_raw.log` | Release full-pipeline test: Chrome playback → process loopback → resample → Silero VAD → existing Nemotron worker → final transcript + live ASR metrics. |
| `live_isolation_raw.log` | Release test: Chrome (clip A) and PowerShell (clip B, "Hello Stephanos…") both active; capturing Chrome transcribes only clip A. |
| `live_silence_raw.log` | Release test: speech + 4 s silence + speech loop; two utterances, no fake speech during silence, low real VAD probability observed during silence, ≥2 s timestamp gap. |
| `live_exit_restart_raw.log` | Release test: target killed → `target_process_exited` error, ASR model still loaded; restarted process gets new identity; stale identity rejected; new capture transcribes PowerShell clip only. |
| `01-dashboard.png` | Release app dashboard with Phase 3 status/roadmap. |
| `02-live-initial.png` | Live Transcript with source list, saved/confirmed Chrome source, capture idle. |
| `04-live-capturing.png` | Active capture UI: "Capturing app audio", Chrome name/PID/path/session/support, scope tags, session metadata. |
| `04b-live-transcript.png` | Live transcript card showing provisional + confirmed segments with global timestamps. |
| `05-live-final-transcript.png` | Confirmed segments after stopping capture. |
| `06-diagnostics-live.png` | Diagnostics card during capture: capture format + default endpoint mix format note, captured/processed durations, backlog/drop counters, capture→processing latency (0.03 ms avg), ASR queue, real RMS/peak/VAD meters. |
| `06b-diagnostics-stopped.png` | Diagnostics after stop: final counters, queue depth 0, VAD/ASR per-utterance latency and session totals. |
| `08-source-unavailable.png` | After closing Chrome: only Voxen listed (unsupported with reason); confirmed source missing and Start disabled with reason. |
| `09-powershell-capturing.png` | PowerShell playback selected/confirmed/capturing in UI; Voxen self listed unsupported. |
| `10-capture-error-target-exited.png` | Target killed: error banner `target_process_exited` with message/action, capture error state, stale confirmed source guidance. |
| `11-settings.png`, `11b-settings-audio.png` | Settings page: application-only capture mode, confirmed source/scope, configurable VAD parameters, scope/fallback notices. |
| `12-dashboard-final.png` | Final dashboard smoke after UI validation. |

## Build and static quality gates

```powershell
npm run typecheck
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --lib
npm run tauri build -- --no-bundle
```

Observed: typecheck/build pass; fmt and clippy `-D warnings` pass; Rust lib tests pass
(hardware tests are `#[ignore]`); release executable built at `src-tauri/target/release/voxen.exe`.

## Reproducing the hardware validation

### 1. Chrome local playback (local audio page)

```powershell
$profile = Join-Path $env:TEMP "voxen-chrome-a-profile"
$chrome = "C:\Program Files\Google\Chrome\Application\chrome.exe"
$p = Start-Process $chrome -ArgumentList @(
  "--user-data-dir=$profile", "--no-first-run", "--no-default-browser-check",
  "--autoplay-policy=no-user-gesture-required", "--new-window",
  "validation/phase3/player_a.html"
) -PassThru
# Wait until the page is playing (title "PLAYING Voxen Test Audio A"); then run tests.
# Stop only processes you started (e.g. taskkill /PID $p.Id /T /F) and remove $profile afterwards.
```

### 2. Release hardware tests (each test launches/stops its own PowerShell player where needed)

```powershell
cargo test --release --manifest-path src-tauri/Cargo.toml --lib `
  audio::vad::tests::real_silero_vad_inference_on_speech_and_silence -- --ignored --nocapture
cargo test --release --manifest-path src-tauri/Cargo.toml --lib `
  audio::windows::tests::real_enumerate_audio_sessions -- --ignored --nocapture
cargo test --release --manifest-path src-tauri/Cargo.toml --lib `
  audio::windows::tests::real_process_loopback_capture_receives_audio -- --ignored --nocapture
cargo test --release --manifest-path src-tauri/Cargo.toml --lib `
  audio::windows::tests::real_process_loopback_rejects_missing_target_process -- --ignored --nocapture
cargo test --release --manifest-path src-tauri/Cargo.toml --lib `
  audio::live::tests::real_live_capture_chrome_transcribes_and_reports_metrics -- --ignored --nocapture
cargo test --release --manifest-path src-tauri/Cargo.toml --lib `
  audio::live::tests::real_live_capture_isolates_selected_chrome_from_second_app -- --ignored --nocapture
cargo test --release --manifest-path src-tauri/Cargo.toml --lib `
  audio::live::tests::real_live_capture_handles_silent_period_without_fake_speech -- --ignored --nocapture
cargo test --release --manifest-path src-tauri/Cargo.toml --lib `
  audio::live::tests::real_live_capture_stops_on_target_exit_and_restart_requires_new_identity -- --ignored --nocapture
```

The Chrome-dependent tests require Chrome playing `player_a.html`. The isolation and
exit/restart tests spawn their own PowerShell `SoundPlayer` child via `play_wav_loop.ps1` and kill
only that child (or their own PowerShell child). The silence test uses `clip_a_silence.wav`.

### 3. UI validation

The release app was launched with
`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222` only for validation and driven
via the WebView2 DevTools Protocol (DOM button clicks and `Page.captureScreenshot`) to capture the
screenshots above. No test hooks or fake data were added to the app.

UI flow verified:

1. Open Live Transcript; Refresh lists active sessions; select `chrome`; Confirm source (persisted
   in settings; restored after app restart).
2. Start listening → capture card shows Chrome PID/path/session/scope; transcript shows provisional
   then confirmed segments; diagnostics shows real meters/latencies; Stop returns to idle.
3. Settings shows application-only capture mode and VAD fields; saved VAD defaults persisted.
4. Launched PowerShell `SoundPlayer` playing clip B; Refresh; select/confirm PowerShell; Start
   listening → transcript shows PowerShell clip ("Hello Stephanos…") with Voxen self listed
   unsupported.
5. Killed the PowerShell player → error banner `target_process_exited`, capture error state, stale
   confirmed application guidance and disabled Start.
6. Closed Chrome (our test process tree) and verified stale confirmed source handling.

## Key measured results (release)

- **Silero VAD**: 180 frames on LibriSpeech clip; max speech probability 1.000; leading-silence max
  0.033; average inference **0.086 ms/frame**; live tests 0.20–0.29 ms/frame.
- **Process-loopback capture**: requested 48 kHz stereo PCM16; default endpoint mix format detected as
  48 kHz stereo 32-bit float (WAVE_FORMAT_EXTENSIBLE IEEE float); process-loopback `GetMixFormat`
  returns E_NOTIMPL and is reported honestly; 2.5 s test captured 120,000+ frames / 250+ packets of
  non-silent audio with no error.
- **Live Chrome (release)**: 8,620 ms captured / 8,640 ms processed; 413,760 source frames;
  dropped 0, overflow 0, gaps 0; peak ring occupancy 480 frames; capture→processing latency avg
  0.007 ms / max 1 ms; final transcript:
  "For a full hour he had paced up and down waiting, but he could wait no longer"; utterance 1:
  5,056 ms audio, 153 ms compute, RTF 0.030, speech onset→first text 404 ms (ASR compute 22 ms),
  endpoint→final 12 ms, CUDA0.
- **Isolation (release)**: Chrome PID 23036 and PowerShell PID 27752 active simultaneously;
  capturing Chrome produced only clip A and no clip B words; 5,920 ms captured, dropped 0.
- **Silence (release)**: 14,450 ms captured, 14,464 ms processed, 2 utterances, 0 discarded;
  low VAD probability observed during silence; two speech segments separated by the inserted 4 s
  silence; no fake segments.
- **Exit/restart (release)**: PowerShell PID 40788 killed after 740 ms captured → state Error
  `target_process_exited`, ASR model still loaded (`asr_ready=true`, `asr_busy=false`); restarted
  PID 39988 had a new identity; old identity rejected `application_unavailable`; new capture
  transcribed "hello stefanos, here comes the daedalus" (twice) with no Chrome audio.

## NOT TESTED / limitations

- **YouTube** (`https://www.youtube.com`) was unreachable on the validation network (connection
  reset). Chrome playing a local HTML5 audio page and the PowerShell WAV player were used for the
  real browser + second-app acceptance flow. Legacy Windows Media Player (`wmplayer.exe /play`)
  exited without creating an audio session (likely first-run setup) and was not used.
- **Default audio device change** was not hardware-switched; monitoring (`device_changed`) and
  HRESULT mapping are implemented/unit-tested only.
- **Mid-stream format change** was not hardware-induced; captured format is fixed 48 kHz stereo
  PCM16 via Windows AUTOCONVERTPCM; unit tests cover 44.1/48 kHz, PCM16/float32, mono/stereo.
- **Protected/DRM audio** was not tested; no bypass exists (silent/zero audio is reported via
  RMS/peak/silent-packet metrics; no fake transcripts).
- **Session disappearance while the process stays alive** is implemented (2 s monitor, two
  consecutive missing checks) but not separately hardware-tested; process exit/restart is tested.
- **Long-duration sessions** (30/60 min) were not run; the 30 s bounded ring overflow behavior is
  covered by unit tests, and no real overflow occurred during live tests.
- **ASR failure mid-capture** and **installer NSIS bundle** were not exercised (`--no-bundle` used;
  VAD resources are mapped in `tauri.conf.json` and resolved in the release executable).
