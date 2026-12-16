# Phase 7B Plan — Audio Device Hot-Switch Recovery

## Current behavior (audited)

- `src-tauri/src/audio/windows.rs` uses `ActivateAudioInterfaceAsync` with
  `AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK` + `INCLUDE_TARGET_PROCESS_TREE`
  (native process-tree loopback only; no endpoint/system/microphone fallback).
- The Phase 3 capture thread polls the default render endpoint every 2 s and stops
  with `device_changed` whenever the endpoint id changes, even if the loopback
  client might still be valid. It also stops on target exit (`target_process_exited`)
  and on a sustained missing application session (`application_session_missing`).
- `audio/live.rs` runs one supervisor thread, one processing/VAD thread and one
  ASR live job per capture session. When capture ends, the processor sends
  `LiveAudioInput::Finish`, the ASR job exits, the session is finalized, and
  recovery requires a manual restart (which creates a new session).

## Implementation plan

1. **Device notifications (`IMMNotificationClient`)**
   - Implement `IMMNotificationClient` via `#[implement]` in an MTA capture thread;
     register with `IMMDeviceEnumerator::RegisterEndpointNotificationCallback`.
   - Callback only copies event data and sends on an `mpsc` channel (never blocks).
   - Monitor default render endpoint changes, device state changes and removals.
   - Coalesce duplicate notifications; keep a documented polling fallback
     (existing 2 s default-endpoint check) when callback registration fails.

2. **Invalidation probe (do not rebuild blindly)**
   - On a notification, the capture loop keeps reading packets for a short grace
     window (800 ms). If packets continue, capture is still valid: record
     `endpoint_change_observed_capture_continued = true`, update the current
     endpoint id, and do not reconnect.
   - Rebuild only when the WASAPI client returns `AUDCLNT_E_DEVICE_INVALIDATED`
     (mapped to `device_changed`) or stops delivering packets after the notification.
   - Target process exit (`process_matches_source` with PID + creation time + path)
     immediately ends recovery with `target_process_exited`; never attach to a
     reused PID.
   - Missing audio session (`application_session_missing`) is treated as a
     recoverable condition while the selected process still matches, and bounded
     retries apply.

3. **Explicit recovery state machine**
   - Extend `CaptureState` with `device_changed`, `reconnecting`, `resuming`,
     `reconnected`, `reconnect_failed`, `target_process_exited`.
   - Supervisors preserve the same capture supervisor, processing pipeline, ASR
     live job, loaded Nemotron recognizer/CUDA runtime, session id, stream id and
     timeline. Only the Windows loopback capture client/thread, ring, converter and
     VAD state are rebuilt per attempt.
   - Bounded retries: 4 automatic attempts with delays 0 s, 1 s, 2 s, 4 s. Retries are
     interruptible by user stop. Each attempt revalidates process identity, re-enumerates
     audio sessions, activates Process Loopback, configures a new ring/converter/fresh
     VAD instance and waits for real packets (`resuming` → `reconnected` only after
     packets are observed, with first-packet timestamps recorded).
   - On user stop during recovery: flush/finalize committed segments and mark the session
     completed. On exhausted/fatal failure: finalize the existing session as failed,
     keep metadata/committed segments, show localized recovery failure, and allow manual
     restart if the same process identity is still valid.

4. **Audio gap / timeline preservation**
   - Processor flushes the active utterance on capture loss (VAD flush + explicit
     utterance end, no `Finish`) so ASR finalizes/persists confirmed text using the
     existing native stream APIs.
   - Next attempt gets a fresh resampler history and VAD recurrent state, continues the
     global utterance index and advances the 16 kHz timeline by the measured wall-clock
     audio gap; no fabricated text or concatenated audio. Reset `expected_frame` per
     attempt; preserve cumulative ring/drop metrics.

5. **Diagnostics and frontend**
   - Add `CaptureRecoveryDiagnostics` to `CaptureStatus` (previous/new endpoint id,
     notification timestamp, attempt count/max, reconnect duration, process identity,
     format before/after, activation result, first packet/non-silent packet latency,
     audio gap ms, dropped frames, ASR state, session id, rebuild decision, notification
     mode) and update Rust/TypeScript DTOs.
   - Localize recovery states/notices (English + Simplified Chinese) in Live
     Transcript, overlay, tray tooltip and Quick Panel.

6. **Tests / validation**
   - Pure state-machine/retry-delay tests; notification event coalescing/probe helper tests.
   - Existing Phase 3 ignored real-capture tests updated for explicit
     `target_process_exited` state.
   - Real Windows device-switch validation where hardware permits (enumerate actual
     endpoints; switch default output device without changing it back automatically),
     otherwise mark NOT TESTED with evidence. Verify same session id, model/CUDA stays
     loaded, gap recorded, no extra session, overlay/main hidden behavior, and no fallback
     capture.

## Deliverables

`docs/development/PHASE_7B_PLAN.md`, `docs/development/PHASE_7B_REPORT.md`, updated audio modules/status DTOs/UI,
and validation evidence in `validation/phase7/`.
