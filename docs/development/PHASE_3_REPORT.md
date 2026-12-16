# Phase 3 Report — Windows Application Audio Capture & Real-Time Audio Pipeline

Date: 2026-12-15
Machine: Windows 11 10.0.26300, Intel Core i5-13400F, **32 GB RAM**, **NVIDIA GeForce RTX 4060 Ti 8 GB**
(driver 616.92, compute capability 8.9). NeMo-Speech.cpp v0.3.1 CUDA runtime + Nemotron Streaming EN
0.6B Q8_0, Silero VAD v5 ONNX + ONNX Runtime 1.28.2 DLL, `ort` 2.0.0-rc.15, `windows` crate 0.101.0.

This report describes the implemented Phase 3 behavior and the evidence collected on the real
machine. No Git repository exists in this workspace, so no commit or push was made.

---

## 1. Scope and result

Implemented:

- Windows application audio-source enumeration from the default playback endpoint's audio sessions.
- Process-tree loopback capture for one explicitly confirmed application
  (`ActivateAudioInterfaceAsync` + `AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK`), with no microphone
  or system/default-device loopback fallback.
- Audio format inspection, PCM16/float32 decoding, stereo-to-mono downmix, windowed-sinc streaming
  resampling to 16 kHz mono float32, and timestamp normalization.
- Bounded 30 s raw ring buffer, dedicated capture and audio-processing/VAD threads, bounded ASR
  queue (256 messages) with backpressure, sequence numbers, gap detection and explicit overflow
  metrics.
- Silero VAD (ONNX Runtime, CPU) at 32 ms / 512-sample frames with a pure segmenter: pre-roll,
  post-roll, endpoint silence, minimum speech, maximum utterance, speech probability/activity.
- Live mode in the existing `AsrManager`/Nemotron worker (same loaded runtime/recognizer, one
  documented `NemoStream` per VAD utterance; WAV test commands and Phase 2 tests preserved).
- Settings + Live Transcript UI for source selection/confirmation, capture controls, honest status,
  real audio/VAD activity, backlog/drop diagnostics, capture/VAD/ASR latencies and error display.
- Hardware-independent unit tests and Windows real-playback integration tests; UI screenshots.

Not started: Phase 4 (persistence/history), floating overlay, export, disk spooling, translation,
LLM, microphone capture, macOS.

---

## 2. Windows APIs and capture behavior

### 2.1 Enumeration

File: `src-tauri/src/audio/windows.rs` (`enumerate_sources`)

- COM MTA on a short-lived thread (`CoInitializeEx(COINIT_MULTITHREADED)` / `CoUninitialize`).
- `CoCreateInstance(MMDeviceEnumerator)` → `GetDefaultAudioEndpoint(eRender, eConsole)` →
  `IMMDevice::Activate::<IAudioSessionManager2>` → `GetSessionEnumerator` →
  `IAudioSessionEnumerator::GetCount/GetSession` → `IAudioSessionControl::GetState/GetDisplayName`
  and `IAudioSessionControl2::GetProcessId/IsSystemSoundsSession`.
- Sessions are grouped by PID; PID 0, system-sounds sessions, and expired sessions are skipped.
  Each entry exposes display name, process name, PID, executable path, session state/count,
  capture scope, capture-supported flag and an explicit unavailable reason.
- Process executable path and creation time come from
  `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` + `QueryFullProcessImageNameW` +
  `GetProcessTimes`. Identity is `normalized executable path | pid | process creation time (ms)`,
  so PID reuse or an app restart produces a different `applicationId`; stale confirmed IDs are
  rejected (`application_unavailable`) rather than silently following a new process.
- Voxen's own process and processes whose details cannot be queried (protected/access denied) are
  listed as unsupported with a reason instead of being captured.
- Live update: UI refreshes automatically while idle (3.5 s) and on demand.

Observed release result (`validation/phase3/windows_enumeration_raw.log`): default endpoint
`{0.0.0.00000000}.{62218d6b-2248-4b2e-a307-2582b7519596}`; two simultaneous active sessions were
listed and grouped by PID: `chrome.exe` PID 23036 and `powershell.exe` PID 40936. Voxen itself was
later shown as `Unsupported` with reason "Voxen cannot capture its own process audio" (screenshot
`08-source-unavailable.png` shows this state).

### 2.2 Process-tree loopback activation and capture

File: `src-tauri/src/audio/windows.rs` (`spawn_process_loopback_capture`, `run_capture_inner`)

- Activation uses `ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
  IID_IAudioClient, VT_BLOB PROPVARIANT, handler)` with
  `AUDIOCLIENT_ACTIVATION_PARAMS { ActivationType = PROCESS_LOOPBACK,
  TargetProcessId, ProcessLoopbackMode = INCLUDE_TARGET_PROCESS_TREE }`.
- The completion handler is a Rust COM object via `#[implement(IActivateAudioInterfaceCompletionHandler)]`
  (windows 0.101 default agile support adds `IAgileObject`/`IMarshal`). The callback calls
  `IActivateAudioInterfaceAsyncOperation::GetActivateResult`, passes the raw `IAudioClient`
  ownership to the capture thread through a condvar slot, and never blocks on processing/ASR.
  The stack-backed `PROPVARIANT` is wrapped in `ManuallyDrop` because windows-rs's `Drop` calls
  `PropVariantClear`, which would otherwise try to free the stack blob pointer.
- Requested capture format: **48 kHz, 2 channels, 16-bit PCM** with
  `Initialize(AUDCLNT_SHAREMODE_SHARED, LOOPBACK | EVENTCALLBACK | AUTOCONVERTPCM |
  SRC_DEFAULT_QUALITY, 0, 0, &WAVEFORMATEX, NULL)`.
- Format inspection: the process-loopback client's `GetMixFormat` returns `E_NOTIMPL`
  (`0x80004001`), so Voxen additionally activates an `IAudioClient` on the default render endpoint
  and parses its `GetMixFormat` (`WAVEFORMATEX` / `WAVEFORMATEXTENSIBLE` SubFormat GUID). Observed:
  default endpoint mix format **48,000 Hz, 2 ch, 32-bit, WAVE_FORMAT_EXTENSIBLE IEEE float**;
  Windows `AUTOCONVERTPCM` converts it to the requested 48 kHz stereo PCM16 capture format. This
  distinction is exposed in status/diagnostics (`systemMixFormat`, `systemMixFormatNote`).
- Event-driven loop: `CreateEventW`, `SetEventHandle`, `Start`, `WaitForSingleObject(event, 100 ms)`,
  `GetNextPacketSize`/`GetBuffer`/`ReleaseBuffer`. The capture thread only copies packets into the
  bounded ring (`try_lock`; it never waits on processing or ASR). Silent buffers
  (`AUDCLNT_BUFFERFLAGS_SILENT`) are zero-filled; discontinuity flags and QPC/device positions are
  read and surfaced; packet sequence, absolute source frame index and receive wall time are recorded.
- Health monitoring on the capture thread: target process liveness + creation-time check every
  250 ms; every 2 s checks the default endpoint ID and that the target still owns a render session.
  A target exit/PID replacement (`target_process_exited`), two consecutive missing sessions
  (`application_session_missing`), default endpoint change (`device_changed`), or WASAPI errors
  (`AUDCLNT_E_DEVICE_INVALIDATED`, access denied, unsupported format, etc.) stop capture and report
  an error; no source switch or fallback occurs.
- Cleanup stops the client, closes the event/handles, releases COM objects, closes the ring
  producer (waking the processing thread), and calls `CoUninitialize` on the capture thread.

Observed release result (`validation/phase3/windows_loopback_capture_raw.log`): activation
succeeded for Chrome PID 23036; `GetBufferSize` reported 480 frames; 2.5 s test captured
120,000–120,480 frames in 250–251 packets with non-zero audio (max abs sample 17,382; 235,633
non-zero samples in the test window), `error=None`, stop requested. Missing-target validation
(`windows_missing_target_raw.log`) rejected a fabricated PID before activation with
`target_process_exited`.

### 2.3 Runtime and library errors

ASCII/HRESULT mapping is a pure function (`map_hresult` in `src-tauri/src/audio/capture.rs`) with
unit tests covering `AUDCLNT_E_DEVICE_INVALIDATED` → `device_changed`,
`AUDCLNT_E_UNSUPPORTED_FORMAT` → `unsupported_format`, `AUDCLNT_E_SERVICE_NOT_RUNNING`,
`AUDCLNT_E_DEVICE_IN_USE`, `AUDCLNT_E_ENDPOINT_CREATE_FAILED`, `AUDCLNT_E_BUFFER_ERROR`,
`E_ACCESSDENIED`, `E_INVALIDARG`, `E_NOINTERFACE`, `E_FAIL`, `CO_E_NOTINITIALIZED`, and unknown
HRESULTs. Every user-visible error has code, message, suggested action, `notifyUser=true`.

---

## 3. Audio format conversion and resampling

File: `src-tauri/src/audio/format.rs`

- `AudioFormat { sample_rate, channels, sample_format }` validates buffers are whole frames and
  supports PCM16 LE and float32 LE, mono/stereo/multichannel (1–8 channels).
- `decode_to_mono_f32`: PCM16 → normalized float32 (`/32768`), float32 sanitizes non-finite values,
  equal-weight channel averaging, clamp to [-1, 1].
- `StreamingResampler`: continuous-time windowed-sinc resampler (Hann window, 32 taps, cutoff
  `min(1, out/in) * 0.92`, local weight normalization, bounded history, zero-padded flush, exact
  pass-through when rates match). `AudioConverter` combines decode/downmix/resample into 16 kHz mono
  float32.
- Timestamp helpers convert 16 kHz sample indices to integer ms and back; session timeline is
  maintained in 16 kHz sample units with gap offsets when audio is dropped.

Unit test coverage (all passing):

| Test | Input | Result |
|---|---|---|
| `pcm16_stereo_downmix_averages_channels` | PCM16 stereo | exact average, clamping |
| `float32_stereo_downmix_averages_and_sanitizes` | float32 stereo including NaN | average, NaN→0 |
| `float32_mono_and_pcm16_passthrough_at_16k` | 16 kHz mono f32/PCM16 | bit/level-exact passthrough |
| `converts_48k_stereo_pcm16_to_16k_mono_with_expected_length` | 48 kHz stereo PCM16 sine 1 kHz | 8000 samples for 0.5 s; SNR > 45 dB (measured ~>50 dB in test), RMS ≈ 0.3535 |
| `converts_48k_mono_float32_to_16k` | 48 kHz mono float32 sine | length 8000; SNR > 45 dB |
| `converts_44k1_stereo_pcm16_to_16k_with_expected_length_and_quality` | 44.1 kHz stereo PCM16 | length 8000 for 0.5 s; SNR > 45 dB |
| `converts_44k1_stereo_float32_to_16k` | 44.1 kHz stereo float32 | length 6400 for 0.4 s; SNR > 45 dB |
| `streaming_chunk_boundaries_match_offline_output` | 48 kHz stereo PCM16 in odd 333-frame chunks | identical to offline within 1e-6 |
| `rejects_malformed_buffers_and_formats` | partial frames, zero rate/channels, >8 ch | `invalid_audio_buffer` / validation errors |
| `timestamp_helpers_round_trip_16k_samples` | 16k sample/ms | 512 samples = 32 ms, 250 ms = 4000 samples |

---

## 4. Buffering, threads and overflow policy

Files: `src-tauri/src/audio/ring.rs`, `src-tauri/src/audio/live.rs`, `src-tauri/src/asr/worker.rs`

Threads per session:

1. **Supervisor** (`voxen-capture-session`): loads VAD runtime/Silero session, starts the existing ASR
   worker live job (reusing/loading the single recognizer), spawns processing + capture threads,
   owns status transitions/errors, joins threads and waits for the ASR worker's done signal.
2. **Capture** (`voxen-capture`): Windows process loopback only; pushes raw packets with `try_push`
   into the ring and never waits on downstream work.
3. **Audio processing/VAD** (`voxen-audio-processing`): converts/resamples, runs Silero VAD per
   32 ms frame, runs the segmenter, forwards utterance events to the bounded ASR queue, and emits
   throttled (10 Hz) real metrics.
4. **Existing ASR worker** (`voxen-asr-worker`): unchanged thread; consumes live messages until
   Finish/cancel/disconnect, manages one native stream per utterance.

Bounded queues:

- Raw ring: 30 s at 48 kHz = **1,440,000 source frames**, ~5.76 MB peak backpressure window.
  On overflow the oldest whole packets are dropped; `dropped_frames`, `dropped_ms`,
  `dropped_packets`, `overflow_events`, `peak_buffered_frames` and `sequence_gaps`/`gap_frames` are
  recorded. A detected source-frame gap flushes the current VAD/ASR utterance with reason
  `audio_overflow`, resets resampler/VAD history, advances the timeline by the dropped duration,
  and never splices unrelated audio. A contended `try_lock` drops the packet non-blockingly and is
  counted separately (`contention_drops`/`contention_dropped_frames`).
- Processing → ASR queue: `sync_channel(256)`. Sends use `try_send` with 1 ms retry and abort on ASR
  failure/disconnect; when the ASR worker is slower than real time the processing thread waits here,
  allowing the raw ring to fill and report overflow explicitly. Queue depth is tracked and shown in
  diagnostics and reset to 0 when the worker completes. No audio is silently discarded.

Ring unit tests (all passing): FIFO order/sequence preservation; overflow drops oldest and reports
400 dropped frames / 1 event in a 1,000-frame ring; oversized packet rejected; consumer timeout and
close wake-up; multiple overflows accumulate counters (8 events, 3,200 dropped frames for 10×400
frames in a 1,000-frame ring); default ring is 1,440,000 frames (30 s at 48 kHz).

---

## 5. Silero VAD and utterance segmentation

Files: `src-tauri/src/audio/vad.rs`, `src-tauri/src/audio/live.rs`

- Model: official Silero VAD v5 `silero_vad.onnx` (2,204,103 bytes, MIT) at
  `src-tauri/resources/vad/silero_vad.onnx`; ONNX Runtime DLL at
  `src-tauri/resources/onnxruntime/onnxruntime.dll`; `ort` dynamic-loading mode.
- Input contract: 16 kHz mono float32; 512-sample (32 ms) frames; input tensor is the previous 64
  context samples + 512 current samples (576) matching official `OnnxWrapper`; recurrent state
  `state [2,1,128]` and `stateN [2,1,128]`; scalar `sr=16000`. The wrapper keeps the state/context
  across frames and clears them on reset/discontinuity.
- Runtime discovery (`locate_vad_runtime`): env vars `VOXEN_VAD_MODEL_PATH` / `VOXEN_ORT_DLL_PATH`,
  Tauri resource dir (`vad/…`, `onnxruntime/…`), app-data runtime dir, and development fallback
  `src-tauri/resources/…`. Model and DLL are mapped in `tauri.conf.json` bundle resources.

### Configuration (defaults; editable in Settings and persisted)

| Parameter | Default | Effective frames (32 ms quantization) |
|---|---|---|
| VAD frame | 32 ms (fixed) | 512 samples |
| Speech threshold | 0.50 | — |
| Endpoint silence | 700 ms (UI range 600–800) | 22 frames = 704 ms |
| Pre-roll | 250 ms | 8 frames = 256 ms |
| Post-roll | 250 ms | 8 frames = 256 ms |
| Minimum speech | 200 ms | 7 frames = 224 ms |
| Maximum utterance | 25,000 ms | 25,000 ms from speech onset (plus pre-roll included in output) |

`sanitized()` clamps settings in Rust: threshold 0.05–0.95, min speech 32–2000 ms, endpoint
128–3000 ms, pre/post-roll 0–2000 ms, max 1000–60,000 ms.

### Segmenter state machine (`SpeechSegmenter`)

- **Candidate**: a speech frame above threshold starts a candidate containing the last up-to-8
  pre-roll frames plus the onset frame. No ASR stream is opened until enough speech frames reach the
  minimum (224 ms at default), preserving the first phoneme in the buffered initial packet and
  adding ~200 ms of VAD confirmation before streaming. A candidate that times out/dips below the
  minimum is discarded and counted (`discarded_candidates`).
- **Active**: emits `SpeechStarted` with pre-roll + candidate samples (start timestamp is the
  pre-roll start; `speech_onset_ms` is also emitted separately), then emits each speech frame live.
  Short pauses (< endpoint silence) are withheld in a pending-silence buffer and flushed in order if
  speech resumes, so no first/last phoneme or intra-utterance speech is lost.
- **End**: after 704 ms of consecutive silence, only the first 8 pending frames (~256 ms) are
  appended as post-roll (`tail_samples`) before `SpeechEnded` with reason `endpoint_silence`; the
  extra silence is discarded. Maximum utterance forces a cut with reason `max_length` and clears
  pre-roll history so the next utterance does not duplicate the previous tail. Stop and audio gaps
  flush with `stopped`/`audio_overflow`.
- VAD is independent of native ASR streaming and does not call any invented native reset/endpoint
  API.

Unit tests (all passing): defaults and sanitization; silence never starts an utterance; minimum
speech delay preserves pre-roll and first speech frame markers; sub-minimum candidate discarded;
short pause held and flushed on resume; endpoint silence trims to post-roll (16 total frames sent,
tail 8 frames, end sample/ms checks, last end reason); max-length cuts repeat with cleared history;
flush discards candidate but ends active; non-contiguous sample offsets preserved; serialization.

Real model test (`validation/phase3/vad_silero_raw.log`, release): loading the bundled ONNX model
and ONNX Runtime DLL succeeded; 180 frames over LibriSpeech `1089-134691-0001.wav`; speech max
probability **1.000**, leading-silence max **0.033**; average inference **0.086 ms/frame**; 1
utterance started, ended on flush. Live pipeline tests measured 0.20–0.29 ms/frame average.

---

## 6. ASR integration and stream lifecycle

Files: `src-tauri/src/asr/worker.rs`, `src-tauri/src/transcript/mod.rs`, `src-tauri/src/audio/live.rs`

- One loaded `NemoRuntime`/`NemoRecognizer` is reused for the entire live session (and across
  sessions); the model is not reloaded per utterance and remains loaded after capture stops/errors
  (confirmed in exit/restart test: `asr_ready=true`, `asr_busy=false` after target exit).
- Live job starts through the existing worker: `StartLive` loads/reuses the engine, then runs
  `run_live_session`. No second Nemotron runtime is created.
- Per utterance: `NemoRecognizer::start_stream(true)` → push 16 kHz float32 chunks in native
  160 ms (2,560-sample) chunks, with any final remainder pushed at utterance end → drain results
  after each push (partials while speaking) → at `UtteranceEnd`, push tail, `stream_finish()`, drain
  final result, drop stream (`stream_close`). These are the same documented Phase 2 functions; no
  reset/endpoint API was invented. `finish` does not unload the recognizer.
- Native partial results are cumulative for that stream; final results carry word timestamps. The
  worker adds the utterance's global pre-roll sample offset to native word timestamps and passes a
  global audio-processed timestamp to `TranscriptSession`. `advance_timeline_to(start_ms)` offsets
  new provisional segments so timestamps remain monotonic across stream boundaries/utterance gaps.
  Segment IDs/indices/revisions remain Rust-authoritative; final segments are immutable.
- Bounded input queue depth is shared via `AtomicUsize`; `LiveAsrControl` lets the worker report an
  ASR failure that stops the audio pipeline and is surfaced as `asr_failed`.
- Per-utterance `LiveAsrMetrics` are emitted (`live-asr-metrics` event): partial/final counts,
  utterance audio ms, compute ms/RTF, stream open ms, speech-onset→first-text latency, first-text
  compute ms, endpoint→final latency, reason, and session totals. Existing `AsrStatus`,
  `asr-metrics` and transcript events remain unchanged for WAV tests.

Phase 2 WAV commands (`start_test_transcription`, `stop_transcription`, `pick_wav_file`) and its
CUDA/CPU ignored tests are untouched; all unit tests still pass.

---

## 7. Real audio validation results (release build)

All raw logs are in `validation/phase3/`; screenshots are from the release executable driven via
WebView2 DevTools protocol (DOM clicks + `Page.captureScreenshot`) and show the real UI.

### 7.1 Live Chrome capture (`live_chrome_raw.log`)

- Source: Chrome PID 23036 playing local page `validation/phase3/player_a.html` looping LibriSpeech
  `1089-134691-0001.wav` (Speech: "For a full hour he had paced up and down waiting, but he could
  wait no longer").
- Captured 8,620 ms (413,760 source frames, 862 packets), processed 8,640 ms (138,240 samples);
  dropped 0, overflow 0, sequence gaps 0, peak ring occupancy 480 frames (10 ms), queue depth 0 at
  end; capture→processing latency avg 0.007 ms, max 1.0 ms; VAD 270 frames avg 0.233 ms.
- Final transcript segments: `Waiting, but he could wait no longer` (960–2400 ms, tail of previous
  loop) and `For a full hour he had paced up and down waiting, but he could wait no longer`
  (3616–7776 ms). 25 transcript events incl. 16 partials in the full utterance.
- Utterance 1 live metrics: audio 5,056 ms, compute 153 ms, RTF 0.030, stream open 0 ms, speech
  onset→first text 404 ms (ASR compute 22 ms), endpoint→final 12 ms, backend CUDA0; session totals
  2 utterances, 7,712 ms audio, 600 ms compute, RTF 0.078.

### 7.2 Simultaneous second application / process-tree isolation (`live_isolation_raw.log`)

- Chrome PID 23036 (clip A, "For a full hour…") and PowerShell PID 27752 playing clip B
  (`1089-134691-0020.wav`, "Hello Stephanos, here comes the Dedalus") were active at the same time;
  both were listed by enumeration.
- Capture was started for Chrome's identity only. Final transcript contained only
  `for a full hour he had paced up and down waiting, but he could wait no longer` — no words from
  clip B. Captured 5,920 ms, 1 utterance, dropped 0.
- A second real check is embedded in the exit/restart test: capturing PowerShell while Chrome
  played produced only PowerShell's clip (`hello stefanos, here comes the daedalus`) and no Chrome
  text. The UI screenshot `09-powershell-capturing.png` shows the PowerShell session selected while
  Voxen's own process is listed as unsupported.

### 7.3 Silent period handling (`live_silence_raw.log`)

- Fixture `validation/phase3/clip_a_silence.wav`: clip A + 4 s digital silence + clip A (14.83 s),
  looped in a PowerShell SoundPlayer process captured via process loopback.
- Captured 14,450 ms, processed 14,464 ms, 2 utterances started/ended, 0 discarded candidates,
  VAD average 0.204 ms/frame. Finals: `full hour he had paced up and down waiting, but he could wait
  no longer` and `for a full hour he had paced up and down waiting, but he could wait no longer`.
  No extra/fake segments appeared during the 4 s silence; capture metrics events recorded during
  the gap showed `speechActive=false` and low speech probability; the test asserts a ≥2 s gap
  between finalized segment timestamps.

### 7.4 Target exit, restart, PID/identity change (`live_exit_restart_raw.log`)

- Spawned PowerShell WAV player PID 40788; capture produced frames, then the test killed that
  process.
- Capture stopped by itself with state `Error`, code `target_process_exited`, user-visible message
  "…exited or was replaced by another process, so capture stopped. Voxen did not switch to another
  source."; captured 740 ms; ASR model remained loaded (`asr_ready=true`, `asr_busy=false`).
- Spawned the same app again: new PID 39988, new creation time, new `applicationId`; starting with
  the old identity returned `application_unavailable`; starting with the new identity worked and
  transcribed "hello stefanos, here comes the daedalus" twice with no Chrome audio leakage.
- The same error path is shown in the release UI (`10-capture-error-target-exited.png`); stale
  confirmed source UI is in `08-source-unavailable.png` and `10-capture-error-target-exited.png`.

### 7.5 UI evidence (release app screenshots)

| File | View |
|---|---|
| `01-dashboard.png`, `12-dashboard-final.png` | Dashboard with Phase 3 status and 3-of-4 roadmap complete |
| `02-live-initial.png` | Live Transcript, saved/chosen Chrome source, capture idle, live capture card |
| `04-live-capturing.png` | Active capture: status "Capturing app audio", Chrome PID/path, scope tags, session info |
| `04b-live-transcript.png` | Live partial + confirmed transcript segments with global timestamps |
| `05-live-final-transcript.png` | Confirmed segments after stopping; transcript-only auto-scroll (page no longer jumps) |
| `06-diagnostics-live.png` | Live diagnostics: source, 48 kHz stereo PCM16 requested vs 48 kHz stereo float32 default mix format, backlog/dropped 0, 0.03 ms capture latency, real RMS/peak/VAD meters |
| `06b-diagnostics-stopped.png` | Diagnostics after stop (queue depth 0, final counters, VAD/ASR per-utterance latency) |
| `08-source-unavailable.png` | Chrome closed: only Voxen listed unsupported; stale confirmed source disabled with reason |
| `09-powershell-capturing.png` | PowerShell player selected/capturing; Voxen self listed unsupported |
| `10-capture-error-target-exited.png` | Target killed: error banner with code, action text, capture error state, start disabled |
| `11-settings.png`, `11b-settings-audio.png` | Settings: application-only capture mode, confirmed source/scope, configurable VAD parameters, notice about browser process trees and no fallback |
| `12-dashboard-final.png` | Final dashboard smoke after UI validation |

UI behavior verified: source list refresh/selection/confirm persistence; saved selection restored
after app restart; Start disabled with explicit reason when no app/unsupported/confirmed app
missing/engine busy; Stop transitions back to idle; error banner dismiss; Settings saves VAD
defaults; the page no longer scrolls away from the capture card while partials arrive (only the
transcript container scrolls). Real values only: no fabricated meters or transcripts.

---

## 8. Recovery and failure matrix

| Scenario | Behavior | Evidence |
|---|---|---|
| Selected app exits / is killed | Capture stops, state Error `target_process_exited`, user-notified, no source switch; ASR worker finishes and model stays loaded | Hardware test `live_exit_restart_raw.log`; UI `10-capture-error-target-exited.png` |
| App restarted / PID reused | New `applicationId` (path+PID+creation time); stale ID rejected `application_unavailable`; user must refresh/confirm | Hardware test `live_exit_restart_raw.log` |
| Saved/confirmed app not in session list | UI shows confirmed app missing, disables Start with reason; no auto-selection | UI `08-source-unavailable.png` |
| App loses audio session | Capture thread checks every 2 s; two consecutive missing-session checks stop capture with `application_session_missing` | Implemented in `windows.rs`; logic/error mapping unit-tested; not separately hardware-induced (process exit covered) |
| Default output device changes | Endpoint ID monitored every 2 s; `device_changed` stops capture and notifies; `AUDCLNT_E_DEVICE_INVALIDATED` mapped to same | Implemented; error mapping unit-tested; hardware default-device switch was not performed |
| Format changes / rejected format | Capture requests fixed 48 kHz stereo PCM16 via Windows conversion; `AUDCLNT_E_UNSUPPORTED_FORMAT`/`E_INVALIDARG` mapped; default endpoint mix format inspected and reported | `windows_loopback_capture_raw.log` mix format; unit tests for conversion; not hardware-induced mid-stream |
| Activation failure / timeout | `ActivateAudioInterfaceAsync` HRESULT mapped, 10 s timeout, capture setup error shown; missing target rejected before activation | `windows_missing_target_raw.log`; mapping unit tests |
| ASR failure during live capture | Worker emits `asr_error`, sets shared failure, audio processing stops, supervisor sets capture Error `asr_failed`; model loaded state cleared by worker error path | Implemented; not hardware-fault-injected |
| Buffer overflow / slow ASR | Ring drops oldest, counts frames/events; gap detection flushes utterance with `audio_overflow`, resets VAD/resampler, advances timeline; ASR queue backpressure bounded; UI shows dropped frames/warning | Ring unit tests; live runs observed 0 drops with peak 480 frames |
| Shutdown/stop | Stop flag wakes processing (50 ms poll), flushes VAD `stopped`, finishes active stream, sends Finish, stops capture, joins threads, waits worker done with cancel fallback | Live test runs and UI stop; exit happened cleanly in all tests |
| No active audio session | Enumeration shows no sources + guidance; Start disabled | UI/empty logic; PowerShell/Chrome tests |
| Protected/DRM audio | Not bypassed; silence/silent-packet metrics surface behavior; VAD produces no fake speech | Not tested with DRM content; limitation below |

---

## 9. Automated tests and quality gates

- Rust unit/hardware-independent tests: **95 passed, 0 failed, 11 ignored** (last full `cargo test
  --lib` after cleanup; ignored includes real NeMo/WAV/VAD/Windows/live tests). They include all
  Phase 1/2 tests plus Phase 3 format/resampler, ring/overflow, segmenter, source identity/error
  mapping, live queue/transcript timeline tests.
- Frontend: `npm run typecheck`, `npm run build` pass.
- Rust: `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings` pass.
- Release build: `npm run tauri build -- --no-bundle` produced
  `src-tauri/target/release/voxen.exe` with bundled resources mapping; VAD model and ONNX Runtime
  DLL resolve from `src-tauri/resources` in this build.
- Release hardware tests executed and logged: `vad_silero_raw.log`,
  `windows_enumeration_raw.log`, `windows_loopback_capture_raw.log`,
  `windows_missing_target_raw.log`, `live_chrome_raw.log`, `live_isolation_raw.log`,
  `live_silence_raw.log`, `live_exit_restart_raw.log`.
- CI (`.github/workflows/ci.yml`) remains hardware-independent; real audio tests stay `#[ignore]`.

---

## 10. Limitations and NOT TESTED

- **YouTube acceptance not completed**: `https://www.youtube.com` connections were reset on this
  validation network, so a YouTube video could not be played. Chrome playing a local HTML5 audio
  page (local LibriSpeech WAV) plus a simultaneous PowerShell `SoundPlayer` WAV player were used to
  verify real process-tree capture and isolation. Legacy Windows Media Player (`wmplayer.exe`)
  launched with `/play` exited immediately without creating an audio session in this environment
  (likely first-run state), so it was not used as the local video player; the PowerShell WAV player
  served as the local playback application. Browser playback parity (local file vs YouTube) is not
  separately verified; process loopback sees the same Chrome process tree in both cases.
- **No hardware default-device change test**: changing the Windows default output device was not
  performed automatically to avoid altering the user's audio configuration. Detection/error mapping
  is implemented and unit-tested; the `device_changed`/`AUDCLNT_E_DEVICE_INVALIDATED` hardware path
  is unverified.
- **No mid-stream format-change test**: hardware format changes were not induced. Conversion tests
  cover 44.1/48 kHz, PCM16/float32, mono/stereo; actual capture uses AUTOCONVERTPCM to 48 kHz stereo
  PCM16 and reports the default endpoint mix format (48 kHz stereo float32 extensible here).
- **DRM/protected audio** was not tested; no bypass exists. Loopback may deliver silent audio, which
  the UI reports via RMS/peak and silent-packet counters instead of inventing speech.
- **Long-duration sessions** (30/60 min) were not run in Phase 3. The ring is bounded (30 s) and
  overflow is unit-tested, but sustained multi-hour stability and memory behavior remain for later
  hardening. No real overflow occurred in live tests (peak ring occupancy 480 frames).
- **Session-disappearance path** (app process alive but audio session removed) is implemented with a
  2 s monitor and two consecutive misses, but the hardware test exercised process exit/restart
  rather than session disappearance while the process stays alive.
- **ASR failure mid-capture** and **double-pending** rare concurrency paths are implemented and
  compiled but not fault-injected on hardware.
- **Installer bundle**: NSIS bundling was not built (`--no-bundle`); `tauri.conf.json` maps VAD
  resources for bundling, and dev/resource discovery was verified in the release executable. NeMo
  runtime and Nemotron model still follow Phase 2 setup (not bundled).
- **No persistence/export/overlay**: transcripts are in-memory UI events; Phase 4+ not started.
- **Process-tree scope for browsers**: selecting a browser's audio-session PID captures that
  process tree (all audio rendered by it, not a single tab). Chrome may expose a child audio process
  as the session PID; including the target process tree is what captures its audio.

---

## 11. Key source files

| Path | Role |
|---|---|
| `src-tauri/src/audio/capture.rs` | Capture DTOs, source identity, error mapping, status/metrics types |
| `src-tauri/src/audio/format.rs` | Format decode, downmix, streaming windowed-sinc resampler, timestamps |
| `src-tauri/src/audio/ring.rs` | Bounded raw ring buffer and counters |
| `src-tauri/src/audio/vad.rs` | Silero VAD ONNX wrapper, speech segmenter, VAD status |
| `src-tauri/src/audio/windows.rs` | Windows session enumeration, process-loopback activation/capture, health monitoring |
| `src-tauri/src/audio/live.rs` | CaptureManager/supervisor, processing/VAD thread, live metrics, error lifecycle |
| `src-tauri/src/asr/worker.rs` | Existing ASR worker extended with live job/stream lifecycle and metrics |
| `src-tauri/src/asr/types.rs` | `LiveAsrMetrics` |
| `src-tauri/src/transcript/mod.rs` | Live timeline advancement preserving global timestamps |
| `src-tauri/src/events.rs` | `capture-status`, `capture-metrics`, `live-asr-metrics` events |
| `src-tauri/src/commands/capture.rs` | Tauri commands: `list_capture_sources`, `get_capture_status`, `start_capture`, `stop_capture` |
| `src-tauri/src/settings/mod.rs` | `VadConfig` in persisted audio settings |
| `src-tauri/src/lib.rs` | `CaptureManager` in `AppState` + command registration |
| `src-tauri/resources/vad/…`, `src-tauri/resources/onnxruntime/…` | Bundled Silero model + license, ONNX Runtime DLL + license |
| `src/hooks/useLiveCapture.ts` | Sources, capture status/metrics, start/stop/confirm state and events |
| `src/features/transcription/LivePage.tsx` | Source selector/confirm, live controls, transcript, diagnostics card |
| `src/features/settings/SettingsPage.tsx` | Application-only capture mode, VAD settings |
| `src/styles/phase3.css` | Phase 3 UI styles |
| `docs/development/PHASE_3_PLAN.md`, `docs/development/PHASE_3_REPORT.md`, `validation/phase3/README.md` | Plan, report, reproducible validation evidence |
