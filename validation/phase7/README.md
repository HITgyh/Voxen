# Validation Evidence — Phase 7 (Localization, Audio Recovery & Quick Panel)

Date: 2026-12-16
Machine: Windows 11 10.0.26300, Intel Core i5-13400F, 32 GB RAM, NVIDIA GeForce RTX 4060 Ti 8 GB
(driver 616.92, compute 8.9). Build: `src-tauri/target/release/voxen.exe` (`--no-bundle`).
Runtime: NeMo-Speech.cpp 0.3.1 CUDA + Nemotron Streaming EN 0.6B Q8_0, Silero VAD v5 ONNX,
WASAPI process-tree loopback. Audio endpoints: Realtek speakers and MCHOSE V9 PRO headset.

Detailed chronological observations are in `manual_checks_raw.log`. All results are from the real
release app driven via WebView2 DevTools Protocol, Win32 window/registry inspection, native Windows
Sound control panel interaction, PowerShell screen capture, and direct IPC status queries.

## Raw artifacts

| File | Contents |
|---|---|
| `01-dashboard-zh-CN.png` | Main Dashboard in Simplified Chinese after switching via Settings → General → Application language. |
| `02-tray-zh-CN.png` | Localized Chinese tray context menu with "打开快捷面板" item and dynamic "停止转录"/"隐藏浮动字幕". |
| `07c-after-device-switch.png` | Active capture after switching Windows default output device (Realtek → MCHOSE). |
| `07d-sound-before.png`, `07e-sound-selected.png` | Windows Sound playback device list during real default-output switching test. |
| `07f-recovery-continued-overlay.png` | Main hidden + overlay visible while capture continues across output-device change. |
| `10-quick-panel-zh.png` | Quick Panel (zh-CN) at remembered position 200,140 with all sections visible. |
| `11-quick-panel-capturing.png` | Quick Panel during active Chrome capture showing "正在捕获 chrome", "停止转录", "隐藏浮动字幕" and overlay visible. |
| `12-tray-zh-quick-item.png` | Chinese tray menu including "打开快捷面板". |
| `13-quick-panel-from-tray.png` | Quick Panel reopened from the tray while capture is active. |
| `quick_perf_hidden.txt`, `quick_perf_visible.txt` | 15 s filtered process-tree CPU/memory for Quick Panel hidden vs visible. |
| `quick_perf_*_before.json`, `quick_perf_*_after.json` | Capture/ASR session state and dropped/backlog/latency before and after each 15 s window. |
| `manual_checks_raw.log` | Complete chronological validation values. |

## Reproducible checks

```powershell
powershell -ExecutionPolicy Bypass -File scripts/check.ps1
npm run typecheck
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --lib
npm run tauri build -- --no-bundle
```

Final observed: typecheck/build pass; fmt and clippy `-D warnings` pass; Rust lib tests
**152 passed, 0 failed, 13 ignored** (all Phase 1–6 tests preserved plus Phase 7 tests);
release executable built; `scripts/check.ps1` passed.

## Phase 7A checklist (observed)

- Default `en-US`; legacy `language:"en"` migrates to `en-US` without touching other settings (unit test + live start).
- Settings → General exposes Application language (English / 简体中文); selection applies immediately and persists across restart.
- Locale resources: `src/i18n/locales/en-US.json` and `zh-CN.json`, 969 matching keys across
  common/errors/navigation/app/dialogs/sessionStatus/audio/overlay/dashboard/shell/history/
  transcriptViewer/settings/models/vocab/live/quickPanel; i18next + react-i18next used.
- Main window, overlay toolbar/states, tray menu/tooltips, Quick Panel, notifications and dialog messages follow the locale.
- Main↔overlay↔Quick Panel language synchronization verified in both directions in real time.
- Backend capture errors are mapped by code to localized messages (e.g. `target_process_exited` →
  "所选应用已退出或被另一个进程替换。Voxen 未切换到其他源。") while preserving the structured code;
  unknown errors keep technical detail.
- English recognized transcripts remained unchanged while UI was Chinese; ASR language stayed English.
- Chinese layout screenshots checked for clipping; Phase 7 CSS adds zh-CN spacing/line-height/wrapping tweaks.
- Residual English by design: technical identifiers (Nemotron/CUDA/WASAPI/VAD/ASR/SQLite/FTS5),
  endpoint IDs, backend codes, some descriptive model-registry notes/low-level diagnostic metadata.

## Phase 7B checklist (observed vs NOT TESTED)

Observed on real hardware:
- Real default output switch Realtek → MCHOSE during active Chrome capture: no error, state stayed
  `capturing`, same session, packets kept increasing, ASR stayed streaming on CUDA.
- Reverse switch MCHOSE → Realtek while main was hidden and overlay visible: live recovery
  diagnostics recorded `previousEndpointId`, `newEndpointId`, `notificationTimestampMs`,
  `attemptCount=0`, `maxAttempts=4`, `notificationMode=imm_notification`,
  `lastNotification=default_render_changed`, `rebuildRequired=false`,
  `endpointChangeObservedCaptureContinued=true`, session id/process identity preserved,
  format before/after 48000 Hz 8-ch float32; transcript continued (segments 9→13) and no duplicate
  session was created.
- Investigation result: Process Loopback remained valid across these default-endpoint changes, so
  Voxen correctly did not rebuild capture (probe grace 800 ms). No virtual audio device or fallback
  capture mode was used.
- Target process exit during capture: state `target_process_exited`, non-recoverable error,
  `attemptCount=0`, existing session finalized `failed` with committed segments preserved, no attach
  to reused PID.
- Unit tests: bounded retry delays (0/1/2/4 s, max 4), recoverable vs terminal error classification,
  `IMMNotificationClient` relevance/coalescing helper, probe decision wait/continue/rebuild.
- Existing ignored real-capture tests updated for explicit `TargetProcessExited` state (not re-run
  automatically because they require live playback/CUDA; live hardware scenario above covers target exit).

NOT TESTED (marked explicitly):
- Hardware-forced client invalidation (`AUDCLNT_E_DEVICE_INVALIDATED` / device disable/removal) and
  therefore the real rebuild/retry/resume path (reconnecting → resuming → reconnected) were not
  triggered by the available endpoint switches; this path is implemented and unit-tested for state/
  retry/probe logic but not hardware-reproduced. No admin rights were available to disable endpoints.
- Bluetooth disconnect/reconnect, different output sample rates (both available endpoints reported
  48 kHz 8-ch float32), and switching while Chrome was silent were NOT TESTED.
- No automatic fallback to default-endpoint loopback, system-wide capture, microphone or virtual
  audio device exists; none was used.

## Phase 7C checklist (observed)

- Dedicated Tauri window `label="quick-panel"` (`quick-panel.html`), 340×360 logical default
  (min 320×240, max 520×640), undecorated, skipTaskbar, hidden by default, custom drag header,
  close hides without stopping capture, single reused window, remembered position 200,140 across
  restart, monitor-aware fallback unit test.
- Opened from main sidebar button and from tray "打开快捷面板"; both reuse the same backend state.
- Audio source: source list refresh, explicit selection + Confirm source (saved to settings),
  saved-but-missing application warning, no automatic replacement, process-tree-only scope hint.
- ASR status grid shows model name, backend, model readiness, capture/reconnection status.
- Primary action context tests: no valid source → Select Audio Source; confirmed+ready → Start
  Transcription; capturing → Stop Transcription; reconnecting → Reconnecting (disabled); model not
  installed/license not accepted/unsupported → Open Model Manager; target exited → Select Audio
  Source; ASR error → Retry/Open Diagnostics (code path; not all branches exercised on hardware).
- Start transcription from Quick Panel → Chrome captured on CUDA, one session; Show Floating
  Subtitles → overlay visible and label toggles; Stop → session completed (14 segments), overlay
  stays; closing Quick Panel mid-capture did not stop capture.
- Open Dashboard / Settings from Quick Panel hides it and navigates the main window.
- Language select in Quick Panel synchronized main window/overlay immediately (en-US ↔ zh-CN).
- Performance (15 s, active capture, overlay hidden, filtered Voxen+WebView2 process tree):

| Metric | Quick Panel hidden | Quick Panel visible |
|---|---|---|
| Processes | 9 | 9 |
| CPU time / % of one core | 1.062 s / 7.08% | 1.188 s / 7.92% |
| Working set | 1177.8 MB | 1177.8 MB |
| Private memory | 6247.3 MB | 6247.6 MB |
| Dropped frames | 0 | 0 |
| Ring backlog / peak | 0 ms / 1440 frames | 0 ms / 1440 frames |
| Capture→process avg / max | 0.0271 ms / 4 ms | 0.0277 ms / 4 ms |
| Session | a6d08439-… (single) | a6d08439-… (same session) |

No duplicate workers/sessions/model loads; no backlog or dropped frames introduced.

## Limitations

- Localization covers all main UI chrome/pages/settings sections/overlay/tray/Quick Panel/dialogs/
  notifications/errors; some backend technical metadata strings (e.g. model registry notes and raw
  diagnostic notes) remain English and are treated as technical identifiers/descriptions.
- Real device-invalidation rebuild path and Bluetooth/different-format switching remain NOT TESTED
  as noted above.
- Workspace is a local Git repository (`master`, no commits, no remote configured); no commits or
  pushes were made. `.gitignore` now excludes dependencies, build outputs, caches, logs and temporary
  artifacts while keeping validation evidence and research reports trackable.
