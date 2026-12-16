# Phase 7B Report — Audio Device Hot-Switch Recovery

## What was implemented

- **Native device notifications** (`src-tauri/src/audio/windows.rs`):
  `IMMNotificationClient` (via `#[implement]`) registered with
  `IMMDeviceEnumerator::RegisterEndpointNotificationCallback` on the capture thread's MTA COM
  apartment. Callbacks only copy the event and enqueue on an `mpsc` channel; unregistered on
  capture thread exit. Monitors default render endpoint changes, device state changes and removals.
  If registration fails, the existing default-endpoint polling check is used as a documented
  fallback (`notification_mode = "imm_notification" | "polling_fallback"`).
- **Only rebuild when necessary**: on a relevant notification, capture keeps running through an
  800 ms probe grace (`DEVICE_PROBE_GRACE`). If real packets continue arriving,
  `endpointChangeObservedCaptureContinued = true`, `rebuildRequired = false`, and capture is not
  disturbed. Rebuild happens only when `AUDCLNT_E_DEVICE_INVALIDATED` is returned or packets stop
  arriving after the notification.
- **Explicit recovery states** (`CaptureState`): `device_changed`, `reconnecting`, `resuming`,
  `reconnected`, `reconnect_failed`, `target_process_exited` added alongside existing states and
  reflected in tray tooltip/overlay/UI/TrayView tests.
- **Supervisor recovery without losing ASR/session** (`src-tauri/src/audio/live.rs`):
  - ASR live job, loaded Nemotron recognizer and CUDA runtime are started once and preserved across
    recovery attempts. Session id, stream id, process identity, committed segments and timeline are
    preserved; no new DB session on recovery.
  - On capture loss, `Processor` flushes the active VAD segment/utterance (new `Interrupted`
    utterance end reason) without sending `Finish`, then exits; the supervisor reuses the same
    `LiveAudioInput` channel for the next attempt. A fresh ring, processor and Silero VAD instance
    (recurrent state reset), fresh converter/resampler and new Process Loopback client are created
    per attempt. Utterance numbering continues via `SpeechSegmenter::set_next_utterance_index`;
    global 16 kHz timeline advances monotonically by the measured interruption gap without feeding
    fabricated audio; cumulative ring/VAD metrics are preserved.
  - Bounded retries: 4 automatic attempts with delays 0 s, 1 s, 2 s, 4 s (`recovery_retry_delay_ms`),
    interruptible by user stop. Each attempt revalidates PID + creation time + executable path,
    re-enumerates audio sessions, preserves the exact selected application identity, and waits for
    real packets before transitioning `resuming` → `reconnected`. Recovery is never declared on API
    activation alone.
  - Target process exit or replaced PID stops recovery immediately (`target_process_exited`,
    non-recoverable, no attach to reused PID). Exhausted/fatal failure finalizes the existing
    session as failed preserving committed segments and metadata; user stop during recovery
    finalizes as completed.
- **Recovery diagnostics** (`CaptureRecoveryDiagnostics` on `CaptureStatus`, Rust + TS + Live
  Transcript UI): previous/new endpoint id, notification timestamp, attempt count/max, reconnect
  start/duration, selected process identity, format before/after, activation result, first
  packet/first non-silent packet latency, audio gap ms/frames, dropped frames, ASR state, session
  id, last notification, rebuild decision, notification mode. Localized status/diagnostic strings
  added to both locales.

## Real hardware validation

Available endpoints: Realtek speakers `{c40cc652-…}` and MCHOSE V9 PRO headset `{dd0eec0c-…}`;
Chrome (isolated profile) played LibriSpeech while Voxen captured its process tree.

- Switching **Realtek → MCHOSE** during active capture: capture stayed `capturing`, no error,
  ASR stayed streaming on CUDA, same session `9db046bb-…`, packets increased 6188 → 6559.
- Switching **MCHOSE → Realtek** with main hidden and overlay visible: live diagnostics showed
  previous/new endpoint IDs, `notificationMode=imm_notification`, `attemptCount=0`,
  `rebuildRequired=false`, `endpointChangeObservedCaptureContinued=true`, format before/after
  48000 Hz 8-channel float32, same process identity and session `fde9ac92-…`; transcript continued
  (segments 9 → 13), overlay remained visible, packets 1876 → 3543 → 4738. Switching back to
  MCHOSE while still hidden/overlay visible updated diagnostics again (previous `{c40c…}` → new
  `{dd0e…}`), same session continued.
- **Investigation conclusion**: on Windows 11 with native Process Loopback, default render endpoint
  changes did not invalidate the Process Loopback client; Voxen detected the change via
  `IMMNotificationClient`, probed for 800 ms, confirmed packets continued, and correctly avoided an
  unnecessary rebuild. No virtual audio device, system-wide loopback, microphone or other
  application fallback was used.
- **Target exit**: killing the selected Chrome process during capture produced
  `state=target_process_exited`, `stopReason=target_process_exited`, `lastError` non-recoverable,
  `attemptCount=0`, session finalized `failed` with 13 committed segments preserved, no PID-reuse
  attachment.

## Tests

- Added unit tests: `recovery_retry_delays_are_bounded_immediate_then_1_2_4_seconds`,
  `capture_errors_classify_recoverable_versus_terminal_failures`,
  `device_notification_relevance_and_probe_decisions_are_conservative`; updated existing Phase 3
  target-exit test expectations to the explicit `TargetProcessExited` state.
- All previous tests preserved; final Rust lib suite 152 passed, 0 failed, 13 ignored.
- Quality gates pass.

## NOT TESTED / limitations

- Hardware-forced `AUDCLNT_E_DEVICE_INVALIDATED` / device disable or removal was **NOT TESTED**
  (no admin elevation to disable endpoints; default endpoint switches did not invalidate capture).
  The rebuild/retry/resuming/reconnected path is implemented and unit-tested for state/retry/probe
  logic but not hardware-reproduced end-to-end.
- Bluetooth disconnect/reconnect, differing output sample rates (both available endpoints reported
  48 kHz 8-ch float32), and switching while Chrome was silent were **NOT TESTED**.
- Existing audio gap timeline/reconnect code paths for an actual rebuild are covered by logic/tests
  but real gap values were not observed because no rebuild was required on this hardware.
