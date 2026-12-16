# Phase 3 Implementation Plan — Windows Application Audio Capture & Real-Time Pipeline

## Audit summary (existing Phase 2 state)

- Tauri 2 / React 19 / TypeScript / Vite frontend with Settings, Models, Live Transcript page, SQLite storage, model downloader, and native ASR status/metrics events.
- `src-tauri/src/asr/` owns one dedicated `voxen-asr-worker` OS thread and one loaded `NemoSpeech` runtime/recognizer (`NemoRuntime`, `NemoRecognizer`, `NemoStream` RAII wrapper in `nemo.rs`). The Phase 2 WAV harness streams a local 16 kHz mono WAV in 160 ms chunks and emits partial/final events through `TranscriptSession`. These commands and tests will be preserved.
- `src-tauri/src/audio/` currently only parses 16 kHz mono WAV. `src-tauri/src/transcript/` is Rust-authoritative for segment identity and timestamps.
- `EventSink` abstracts Tauri event emission so the pipeline can be tested headlessly.
- No Git repository exists in the workspace; no commits/pushes are made.

## Architecture

```
Windows app audio session (selected PID + process tree)
        │  WASAPI process loopback (ActivateAudioInterfaceAsync + IAudioClient/IAudioCaptureClient)
        ▼
[voxen-capture] capture thread
   - waits on WASAPI event (never on ASR)
   - copies raw packets (48 kHz stereo PCM16, requested via AUTOCONVERTPCM)
   - records sequence number, absolute frame index, receive wall time
   - try-lock bounded ring push; overflow drops oldest and counts frames/events
        ▼
Bounded in-memory raw ring buffer (30 s, 1,440,000 frames, explicit overflow metrics)
        ▼
[voxen-audio-processing] processing thread
   - downmix + PCM16/Float32 → mono float32 + windowed-sinc resample → 16 kHz mono f32
   - Silero VAD (ONNX Runtime, CPU) 512-sample / 32 ms frames
   - speech segmenter: 250 ms pre-roll, 250 ms post-roll, 700 ms endpoint silence,
     200 ms min speech, 25 s max utterance; buffered withheld trailing silence
   - 160 ms chunks sent on a bounded channel (backpressure; ring overflow is explicit)
        ▼
Existing ASR worker (same thread, same NemoRuntime/NemoRecognizer, never reloaded per utterance)
   - opens a documented NemoStream per VAD utterance
   - pushes 160 ms chunks, drains partial results while speaking
   - calls stream_finish() + drains final at utterance end, drops stream
   - adds utterance sample offset to word timestamps and transcript timestamps
        ▼
TranscriptSession → transcript-event; AsrStatus/asr-metrics → existing events
CaptureMetrics/VadStatus + LiveAsrMetrics → new events for Settings/Live UI
```

## Decisions

1. **Source enumeration**: default render endpoint (`eRender`, `eConsole`) → `IAudioSessionManager2` → session enumerator → `IAudioSessionControl2`. Group sessions by PID, skip PID 0 and system-sounds sessions. Query process path and creation time with `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` / `QueryFullProcessImageNameW` / `GetProcessTimes`. Identity is `path|pid|creation_time`; PID reuse cannot be mistaken for the same app. Protected/inaccessible processes or Voxen's own process are listed but marked unsupported with a reason.
2. **Capture scope**: only `PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE` on `VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK` with `AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK` and a `VT_BLOB` `PROPVARIANT`. No microphone APIs and no default-device loopback fallback are implemented. If the target exits, loses its session, or capture fails, capture stops and reports an error; it never switches source.
3. **Activation**: completion handler implemented with `#[implement(IAgileObject, IActivateAudioInterfaceCompletionHandler)]` so the callback works from MTA; capture thread waits on a condvar with a timeout. After activation `GetMixFormat` is recorded for diagnostics, then `Initialize(AUDCLNT_SHAREMODE_SHARED, LOOPBACK|EVENTCALLBACK|AUTOCONVERTPCM|SRC_DEFAULT_QUALITY, 0, 0, requested 48 kHz stereo PCM16, null)`.
4. **Format conversion**: pure-Rust module supporting PCM16 and IEEE float32, arbitrary channel counts, stereo→mono averaging, and a streaming windowed-sinc polyphase-style resampler to 16 kHz. Unit tests cover 44.1 kHz stereo, 48 kHz stereo, 48 kHz mono, float32, PCM16, timestamps, and malformed buffers.
5. **Buffering**: bounded raw ring with atomic counters for sequence, buffered frames, peak, dropped frames, overflow events and capture→processing latency. Capture uses `try_lock` so it never blocks on processing/ASR. Processing uses bounded-channel backpressure toward the ASR worker; sustained slowness causes explicit ring overflow reporting, not silent loss.
6. **VAD**: Silero VAD v5 ONNX model (MIT) loaded via `ort` 2.0-rc with `load-dynamic` against a bundled/installed ONNX Runtime DLL. Frame = 512 samples (32 ms). The segmenter is a pure state machine tested with injected probabilities; real model inference is tested separately. Speech probability, speech active, utterances, discards and max-length cuts are recorded. VAD is independent from ASR streaming.
7. **ASR lifecycle**: the existing worker loads the recognizer once; live mode opens/finishes/closes one native stream per utterance, preserving global timestamps with an offset. WAV test jobs and Phase 2 tests remain unchanged. No second Nemotron runtime is created.
8. **Settings/UI**: extend `AudioSettings` with capture/VAD fields (serde defaults for backward compatibility) and add an application source selector (name, PID, executable, session state, support, unavailable reason, refresh/confirm), live capture controls, honest capture/audio/VAD/ASR status, activity meters (real RMS/peak, speech probability), durations, backlog/dropped frames, and latency comparisons. Phase 2 WAV test harness stays available for diagnostics/tests.
9. **Verification**: hardware-independent unit tests for conversion/downmix/resample/ring/segmenter/identity/error mapping; Windows integration tests for enumeration, activation and real capture using real playback processes (Chrome local audio page, PowerShell SoundPlayer / second Chrome instance), target termination/restart, silence and source isolation; final acceptance with Chrome and a second simultaneous app.

## Known constraints / limits to document if confirmed

- Process loopback requires Windows 10 build 20348+ / Windows 11; no fallback to system loopback or microphone is provided.
- DRM/protected audio may be silent or unavailable via loopback; this is reported honestly (silence/silent buffer flags) rather than worked around.
- Capture format is requested as 48 kHz stereo PCM16 with Windows format conversion; mix-format diagnostics are surfaced. If initialization with this format fails, the error is shown and no alternate source is selected.
- No disk spooling in Phase 3. No floating subtitle overlay, translation or LLM features.
