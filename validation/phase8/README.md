# Validation Evidence — Phase 8 (UX Simplification & Floating Overlay Simplification)

Date: 2026-12-16
Machine: Windows 11 10.0.26300, Intel Core i5-13400F, 32 GB RAM, NVIDIA GeForce RTX 4060 Ti 8 GB
(driver 616.92, compute 8.9). Build: `src-tauri/target/release/voxen.exe` (`--no-bundle`, final
build includes the Phase 8 frontend and the `AppStore` settings-sync fix).
Runtime: NeMo-Speech.cpp 0.3.1 CUDA + Nemotron Streaming EN 0.6B Q8_0, Silero VAD v5 ONNX,
WASAPI process-tree loopback. Browser audio test sources: isolated Chrome profile
(`voxen_p8_chrome`) and isolated Edge profile (`voxen_p8_edge`) playing
`validation/phase3/player_a.html` (LibriSpeech 1089-134691-0001.wav loop).

Detailed chronological observations are in `manual_checks_raw.log`. Evidence was collected from
the real release app via WebView2 DevTools Protocol (main / overlay / quick-panel targets), Win32
window visibility/geometry/drag/minimize/close helpers, the real system tray overflow menu, and
direct Tauri IPC queries.

## Raw artifacts

| File | Contents |
|---|---|
| `01-live-simplified-ready.png` | Simplified Live Transcript (zh-CN) with friendly source select, dominant primary action, Show/Hide Floating Subtitles and compact status/scope hint. |
| `09-live-simplified-ready.png` | Simplified Live Transcript (en-US) ready state: friendly name selector, Start Listening, Show Floating Subtitles, essential session summary and transcript area. |
| `02-overlay-minimal.png` | Floating subtitle surface with no toolbar/badges/controls — transcript text only. |
| `07-overlay-hover-close.png` | Overlay hovered: small close button, slim top drag strip, native bottom-right resize grip and selected transcript text (mouse drag selected "could wait no longer" region without moving the window). |
| `05-dashboard-overview.png` | Dashboard overview (en-US) with overall readiness, status cards (ASR engine, model, GPU backend, audio capture, selected source, current session, local storage) and recent sessions with English date formatting. |
| `05b-dashboard-diagnostics.png` | Dashboard expanded collapsible diagnostics (ASR diagnostics shown with real runtime/model/CUDA/RTF/latency/errors, Load/Unload model buttons, Open Model Manager and legacy WAV test harness; Audio/Device Recovery/Storage/System sections below). |
| `03-quick-panel-minimal.png`, `06-quick-panel-edge-selected.png`, `10-quick-panel-minimal-en.png` | Minimal Quick Panel at 320×220: header logo/status/close, one friendly-name source selector with immediate persistence, Start/Stop Transcription, Show/Hide Floating Subtitles, small footer Settings/language. |
| `04-quick-panel-reopened-tray.png` | Quick Panel reopened from the real Windows tray menu after being hidden. |
| `08-quick-panel-zh.png` | Minimal Quick Panel in Simplified Chinese after switching language from the Quick Panel footer; Chrome and Edge are shown with friendly names only. |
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

Final observed: `scripts/check.ps1` printed **“All Phase 8 checks passed.”**; typecheck/build
pass; fmt and clippy `-D warnings` pass; Rust tests **153 passed, 0 failed, 13 ignored** (all
Phase 1–7 tests preserved plus Phase 8 backend guard/storage tests); release executable rebuilt.

## Phase 8 checklist (observed on real release build)

- **Live Transcript**
  - Source selector lists friendly names only (`Google Chrome`, `Microsoft Edge`); no PID/path/
    process details in the normal workflow.
  - Selecting a supported application immediately persists it via `save_settings`
    (`audio.applicationId` / `applicationName` updated); primary action changed from
    `Select Audio Source` to `Start Listening` with no Confirm step. Stale saved source shows the
    localized unavailable warning and does not auto-switch; refresh repopulates options.
  - One dominant context-aware primary action: observed `Select Audio Source`, `Start Listening`,
    `Stop Listening`; capturing status showed `Capturing app audio` + friendly source name +
    `Recording`. `Reconnecting`, `Open Model Manager`, `Retry / Diagnostics`, `Loading model`
    branches are implemented from real backend state (not all hardware-triggered, see Limitations).
  - One prominent Show/Hide Floating Subtitles toggle; overlay state mirrored in status row.
  - Advanced subtitle controls, engine/model/license cards, capture/VAD diagnostics and WAV
    harness are absent from Live Transcript; essential session summary (source, session, duration,
    segments), concise process-tree-only scope hint and transcript reading area remain.
- **Dashboard**
  - Compact overview: overall readiness (“Voxen is ready”), Open Live Transcript / Open Model
    Manager actions; status cards show real backend values: engine state/backend, model install
    state/size, GPU name/VRAM/driver, capture state/source/idle, confirmed selected source,
    current session (recording + duration + segment count) and storage (`FTS5`, real session
    count, real `SQLite 3.55.0`, DB size).
  - Collapsible `<details>` diagnostics verified with real data: ASR Diagnostics (model identity,
    runtime version/path, loading state, CUDA initialized, backend, compute RTF, first-text and
    finalization latency, inference errors, Load/Unload model, Open Model Manager, legacy WAV test
    harness), Audio Diagnostics (WASAPI process loopback, selected application, process identity,
    process-tree scope, capture/mix formats, resampler, VAD state, captured/processed duration,
    backlog 0 ms, dropped 0), Device Recovery (default endpoint, no events yet / event fields when
    present), Storage Diagnostics (WAL available, DB path, SQLite version, schema v3, FTS5,
    database size, session/segment counts, persistence errors), System Information (Windows, CPU,
    GPU/CC, VRAM, RAM, driver, NeMo runtime path/status, required/CUDA DLL readiness).
  - No invented metrics: fields without live data render “Not available”.
- **Quick Panel**
  - Dedicated window configured 320×220 logical default (min 300×190, max 420×360); minimal DOM
    contains only header logo/status dot/label/close ×, one source `<select>`, primary action,
    secondary Show/Hide Floating Subtitles and footer Settings + language `<select>`; no ASR grid,
    technical hints, PID/badges/chips, Confirm source, or Dashboard footer.
  - Selecting `Microsoft Edge` in the Quick Panel immediately persisted it (`audio.applicationName
    = msedge`, matching identity) and showed friendly name only; no Confirm step.
  - Start/Stop Transcription worked: Start created a session with capture `capturing`, ASR
    `streaming` on CUDA; Stop returned to `Ready` / `Start Transcription`.
  - While capturing, attempting to switch source in Quick Panel was rejected with
    “Stop transcription before changing the source.” and persisted source stayed `msedge` (no
    silent source switch).
  - Show/Hide Floating Subtitles toggled the overlay and label changed between Show/Hide; hiding
    Quick Panel with × did not stop capture (same `sessionId`, ASR streaming); reopened from main
    sidebar and from the real Windows tray menu (`Open Quick Panel`).
  - Language switch in Quick Panel footer synchronized main window, Live Transcript, Quick Panel
    and overlay labels in both directions (en-US ↔ zh-CN); persisted across restart.
  - Remembered Quick Panel position `(200, 140)` persisted across restart.
- **Navigation / Settings / localization**
  - Main navigation Dashboard / Live Transcript / History / Settings preserved; all nine Settings
    tabs present (General, Audio, Recognition, Models, Vocabulary, Subtitles, Shortcuts, Storage,
    About); Settings → Subtitles still contains display mode, show previous, always-on-top,
    auto-scroll, follow-latest, click-through, typography/layout/preview/position controls.
  - Localization resources en-US / zh-CN have matching key sets (1160 keys each); simplified copy
    updated where it previously referenced “Confirm source”; Dashboard dates follow interface
    language (`Dec 16, 01:43 PM` in en-US).
- **Shared state / persistence**
  - Restart persisted language `en-US`, selected source Chrome, overlay geometry `882×222` at
    `(20, 693)`, Quick Panel position `(200, 140)`, `followLatest=true`, `autoScroll=true`,
    `displayMode=transcript`, `alwaysOnTop=true`, `clickThrough=false`; capture remained idle.
  - During active Chrome capture: single session, ASR streaming on CUDA, backlog 0 ms, dropped
    frames 0, no duplicate workers/sessions.
  - Found and fixed a real main-window sync gap: main `AppStore` listened to `app-language` but not
    `app-settings`, so a Quick Panel source change left the main selector stale. Added an
    `app-settings` listener; re-tested Quick Panel edge/chrome selection updating the main Live
    Transcript selector and summary immediately.

## Floating Overlay Simplification checklist (observed)

- Overlay DOM: exactly one button (`overlay-close-btn`, localized `Hide floating subtitles` /
  `隐藏浮动字幕`), one drag strip (`overlay-drag-bar`), one native resize handle
  (`overlay-resize-handle`); zero selects, zero toolbar, zero badges (locked/paused), no status
  line/size hint.
- Close button hides the overlay without stopping capture: while Chrome capture session
  `0269a6fa-...` was recording, clicking close gave overlay `visible=false`, capture remained
  `capturing`, ASR `streaming`, same session, segment count 3, backlog 0 ms, dropped 0.
- Drag strip moved the window from `(319, 838)` to `(20, 693)`; persisted overlay position
  updated (`get_overlay_state` x=20, y=693).
- Native resize handle resized the window from `822×192` to `882×222` (window at 20,693); size
  persisted across restart. (The very outer rounded-corner pixels are clipped by the overlay
  border radius; the 22×22 handle works from its visible grip area.)
- Transcript text is selectable (`user-select: text`): real mouse drag over a transcript line
  selected “could wait no long…” while the window position stayed `(20, 693)`. The drag strip is
  limited to the top 16 px (with 32 px right clearance for the close button) and does not cover
  the text area.
- Hovering the surface reveals the small close button and resize grip (screenshot 07).
- Advanced settings verified in Settings → Subtitles; toggled click-through on and saved:
  `settings.subtitle.clickThrough=true`, overlay state `clickThrough=true`,
  `effectiveClickThrough=false` while the Subtitles settings page was editing, then
  `editing=false` and `effectiveClickThrough=true` on Dashboard; restored to `false` afterwards.
  `alwaysOnTop=true` persisted; `followLatest=true` and `autoScroll=true` defaults unchanged;
  overlay auto-followed live captions with the default settings. Freeze/snapshot behaviour for
  `followLatest=false` was not re-triggered in this Phase 8 pass (existing Phase 5/7 code kept).
- Main window hidden to tray (`WM_CLOSE` → main hidden, overlay visible) and minimized
  (`SW_MINIMIZE` → `IsIconic=true`, overlay visible) did not affect the overlay.
- Language sync: overlay close label updated to English/Chinese immediately.

## Limitations / NOT TESTED in this Phase 8 pass

- Simplified Live Transcript / Quick Panel context branches for `Reconnecting` / model-unavailable /
  ASR-error primary states were not induced on hardware in this pass; they reuse existing Phase 7
  recovery/readiness state and localization logic. Ready, source-unavailable, capturing, stopping,
  and stop-error rejection were exercised live.
- Multi-monitor geometry restoration, mixed-DPI scaling and touch input on the minimal overlay were
  not re-run in Phase 8 (existing Phase 5/7 monitor/geometry logic unchanged). Single-monitor
  1920×1080 geometry/drag/resize/restart persistence were verified.
- Physical mouse pass-through in click-through mode was not re-clicked end-to-end in Phase 8;
  setting persistence plus effective-click-through state/suspension were verified, and the Win32
  click-through implementation is unchanged from Phase 5/7.
- The legacy WAV test harness and Load/Unload engine controls are present and rendered in
  Dashboard diagnostics; the WAV transcription operation itself was not re-executed in Phase 8
  (covered in Phase 2/6 validation).
- Workspace remains a local Git repository (`master`, no commits, no remote); no commits or pushes
  were made. Test browser profiles were removed and local settings left at language `en-US`,
  source Chrome, capture idle, overlay hidden on exit.
