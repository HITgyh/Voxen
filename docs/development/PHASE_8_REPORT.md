# Phase 8 Report — Core UX Simplification & Workflow Optimization

Date: 2026-12-16
Scope: incremental UX/information-architecture simplification plus the requested **Floating
Subtitle Window UI Simplification**. No new AI capabilities were added; the ASR, audio capture,
persistence, device-recovery, tray, shortcut and localization architectures are preserved.

## Summary of outcomes

| Area | Result |
|---|---|
| Live Transcript | Focused daily workflow: friendly-name source selector with **immediate persistence** (no separate Confirm source), one dominant context-aware Start/Stop Listening primary action, one Show/Hide Floating Subtitles toggle, concise scope warning, essential session summary and transcript reading area. Advanced subtitle controls, engine/model cards, diagnostics and WAV harness removed from this page. |
| Dashboard | Central status + diagnostics surface: overall readiness, seven real-data status cards (ASR engine, model, GPU backend, capture, selected source, current session, storage), recent sessions, and five collapsible diagnostics sections (ASR, Audio, Device Recovery, Storage, System). Engine Load/Unload, Open Model Manager and the legacy WAV test harness live in ASR diagnostics. No invented metrics. |
| Quick Panel | Minimal 320×220 logical panel: header logo/status dot/status label/close, one friendly-name source selector with immediate persistence, context-aware Start/Stop Transcription, Show/Hide Floating Subtitles, small footer Settings + language. ASR grid, technical hints, PID/chips, Confirm source and Dashboard footer removed. Position memory, hide-without-stopping, tray reopen, language sync and shared backend state preserved. |
| Floating subtitles | Clean minimal subtitle surface: only a small close/hide button, an unobtrusive top drag strip and a native bottom-right resize handle. All toolbars/badges/advanced controls removed; transcript text is selectable and auto-following defaults remain. All configuration remains in Settings → Subtitles. |
| Navigation / Settings / localization | Dashboard / Live Transcript / History / Settings navigation and all nine Settings tabs preserved. en-US and zh-CN remain in sync across main, overlay, tray, notifications and Quick Panel; key sets match (1160 each). |
| Shared state | Fixed a real sync gap discovered during validation: the main `AppStore` now listens to `app-settings` (previously only `app-language`) so Quick Panel source/settings changes update the main window immediately. |
| Quality gates | `scripts/check.ps1` → “All Phase 8 checks passed.”; typecheck, Vite build, Rust fmt/clippy `-D warnings`, Rust tests **153 passed / 0 failed / 13 ignored**; release `voxen.exe` rebuilt. |

## Implementation details

### 1. Source-selection semantics

- `src/services/applicationNames.ts` (new): shared friendly-name mapping used by Live Transcript,
  Quick Panel and Dashboard cards (`chrome → Google Chrome`, `msedge → Microsoft Edge`,
  `vlc → VLC Media Player`, `spotify → Spotify`, etc.; fallback capitalizes the backend display
  name). Normal selectors show friendly names only; PID/path/process details remain available in
  Dashboard → Audio diagnostics.
- `src/hooks/useLiveCapture.ts`: selection mirrors the persisted confirmed source; `selectSource()`
  validates that the source is supported, rejects changes while capture is active
  (`source_change_while_capturing`, localized), persists immediately through `onSelectSource`
  (`save_settings`), and updates the selector. `confirmSource` was removed; `startLive` uses the
  selected supported source (persisting it first if it differs from the saved source).
- Backend `src-tauri/src/commands/settings.rs`: `save_settings` rejects audio source/mode changes
  while capture or an active recording session exists, returning structured
  `source_change_while_capturing`; existing session state is untouched. Unit test added for the
  source-change comparison helper.
- Selecting a source never auto-switches or falls back: a saved-but-missing source shows the
  localized unavailable warning and a placeholder until the user picks a replacement. Selecting
  while capturing is rejected in both main and Quick Panel.

### 2. Live Transcript simplification (`src/features/transcription/LivePage.tsx`)

- Top workflow card: friendly source `<select>` + refresh; one dominant primary action whose label/
  behavior follows real backend state — Ready → **Start Listening**, Capturing → **Stop Listening**,
  Reconnecting/device-change/resuming → **Reconnecting…** (disabled), no valid source → **Select
  Audio Source**, model missing/license needed/unsupported → **Open Model Manager**, ASR error →
  **Retry** (with Diagnostics entry), loading → loading label. One prominent
  **Show/Hide Floating Subtitles** toggle. Compact status row shows capture state, friendly source,
  session status, overlay visibility and a link to Settings → Subtitles. Concise process-tree-only
  scope hint is kept.
- Essential summary card (source, current session, duration, persisted segment count) and the
  transcript reading area (finals/partials/empty state, language label) remain.
- Removed: advanced subtitle controls, engine/model/license/download cards, capture/VAD
  diagnostics, WAV harness, separate confirm action and PID/path display.

### 3. Dashboard information architecture (`src/features/dashboard/DashboardPage.tsx`)

- Overview card with real readiness state (ready / setup needed / error) and Open Live Transcript /
  Open Model Manager actions.
- Seven status cards using real backend/store state: ASR engine status/backend, model install
  state/size, GPU backend/VRAM/driver, audio capture state/source, confirmed selected source,
  current session state/duration/segments, local storage FTS5/session count/SQLite version/size.
- Recent sessions list with interface-language date formatting.
- Collapsible `<details>` diagnostics (real values only; missing metrics render “Not available”):
  - **ASR Diagnostics**: active model identity, runtime version/path, loading state, CUDA
    initialized, active backend, compute RTF, first-text latency, finalization latency, inference
    errors; Load model / Unload model / Open Model Manager; nested legacy WAV test harness
    (Refresh/Browse/Start test transcription/Stop + transcript output).
  - **Audio Diagnostics**: capture backend/scope, selected application, process identity, input and
    system mix formats (plus backend note), resampler, VAD state/details, captured/processed
    durations, backlog, dropped frames, packet/sequence details.
  - **Device Recovery**: default endpoint, previous/new endpoint, notification mode/summary,
    recovery state/attempts/result, audio gap/error, notification timestamp; real event data when
    present, otherwise explicit “no events” text.
  - **Storage Diagnostics**: WAL status, DB path, SQLite version, schema version, FTS5
    availability, DB size, session/segment counts, persistence errors.
  - **System Information**: OS, CPU, GPU/CC, VRAM, RAM, driver version, NeMo runtime path/state,
    required DLLs, CUDA runtime DLL readiness.
- Backend additions: `StorageInfo.sqlite_version` populated via real `SELECT sqlite_version()`
  (`src-tauri/src/storage/mod.rs`); tests updated/asserted.
- No polling loops added: Dashboard uses existing store data plus existing Tauri events
  (`capture-status`, `capture-metrics`, `live-asr-metrics`, `session-event`) and manual Refresh.

### 4. Quick Panel redesign (`src/quick-panel/QuickPanelApp.tsx`, `src-tauri/tauri.conf.json`)

- Window size updated to 320×220 logical default, min 300×190, max 420×360; undecorated,
  skip-taskbar, custom drag header preserved.
- Minimal layout: header logo + status dot/label + close ×; body source `<select>` (friendly names,
  immediate settings persistence, unavailable warning when saved source is missing); primary
  context action (Start/Stop, Reconnecting disabled, Select Audio Source, Open Model Manager,
  Retry/Open Dashboard, Loading); secondary Show/Hide Floating Subtitles; footer Settings text
  button + language selector.
- Preserved: remembered monitor-aware position (`window.quickX/quickY`, 300 ms debounce), hide on ×
  without stopping capture, tray/menu reopen via existing `show_quick_panel`, Dashboard/Settings
  navigation commands, language synchronization, shared backend state and context action logic.
- Removed from Quick Panel: ASR status grid, technical hints, PID/chips/badges, Confirm source,
  Dashboard footer button.

### 5. Floating subtitle window simplification

Detailed in `docs/development/FLOATING_OVERLAY_SIMPLIFICATION.md`. In brief:
`src/overlay/OverlayApp.tsx` now renders only transcript content, a small hide button
(`overlay-close-btn`), a slim top drag strip and a native `startResizeDragging("SouthEast")` grip.
All previous toolbar buttons/badges/status/size hint were removed; advanced controls remain in
Settings → Subtitles. Existing Rust transcript events and settings handling are unchanged; no new
state manager or polling was introduced. `src/styles/phase8.css` adds overlay minimal styles
(including selectable text and higher-specificity overrides because Vite emits the shared phase8
CSS chunk before the phase5 CSS chunk in `overlay.html`).

### 6. Localization, copy and sync

- `src/i18n/locales/en-US.json` / `zh-CN.json`: new Phase 8 keys (`live.simple.*`,
  `dashboard.v2.*`, `quickPanel.v2.*`, `overlay.close`, `dashboard.v2.card.sourceMeta`) and updated
  user-facing copy that previously referenced “Confirm source” (errors, Dashboard, Settings Audio
  hint, shortcut description). Both locales contain 1160 matching keys.
- `src/services/format.ts`: date/time formatting now follows the interface language instead of the
  OS locale (fixes Chinese dates appearing under English UI).
- `src/stores/AppStore.tsx`: added `app-settings` event listener (in addition to `app-language`,
  `subtitle-settings`, `window-settings`, `overlay-state`, `session-event`) so settings saved by
  Quick Panel or other windows update the main window immediately.
- `scripts/check.ps1` label updated to Phase 8; `README.md` status/feature list updated.

## Validation performed

Full evidence, raw values and screenshots are in `validation/phase8/README.md` and
`validation/phase8/manual_checks_raw.log`.

Real release build (`src-tauri/target/release/voxen.exe`, `--no-bundle`) on Windows 11 with
RTX 4060 Ti CUDA + Nemotron Streaming EN 0.6B Q8_0, driven via WebView2 CDP, Win32 helpers and the
real Windows tray menu:

- **Live Transcript**: source selection immediately persisted Chrome (and Edge via Quick Panel),
  friendly names only, no Confirm action; Start Listening started capture/ASR on CUDA; Show/Hide
  Floating Subtitles worked; close overlay left capture/session running; stale source warning
  observed; simplified page contains no removed technical/control cards.
- **Dashboard**: overview + all seven cards + recent sessions with real backend values; all five
  collapsible diagnostics sections opened and showed real values (ASR runtime/model/RTF 0.036/
  first-text 514 ms/finalization 12 ms, Audio formats/process identity/backlog 0/drops 0,
  Device recovery no-events state, Storage SQLite 3.55.0/schema v3/FTS5/1.2 MB, System info
  CPU/GPU/VRAM/RAM/driver/DLLs); WAV harness and engine Load/Unload/Open Model Manager present.
- **Quick Panel**: 320×220 minimal DOM verified; selecting Microsoft Edge immediately persisted
  and showed friendly name; Start/Stop worked (capturing, ASR streaming CUDA); changing source
  while capturing was rejected with localized message and source unchanged; × hid without stopping
  capture; reopened from main sidebar and from the real tray menu `Open Quick Panel`; language
  en-US ↔ zh-CN synced main/Live/Quick/overlay; position `(200,140)` persisted across restart.
- **Settings/persistence**: all nine Settings tabs present; Settings → Subtitles retains all
  advanced controls; click-through toggle persisted and suspended while editing the Subtitles page
  (`effectiveClickThrough` false while editing, true on Dashboard), then restored; `alwaysOnTop`,
  `followLatest=true`, `autoScroll=true`, display mode and geometry persisted across a real
  process restart.
- **Main sync fix**: reproduced stale main selector after Quick Panel source change, fixed with the
  `app-settings` listener, rebuilt, re-tested both Edge and Chrome updates in main Live Transcript.
- **Overlay**: DOM minimal (one button, zero selects/toolbars/badges); drag moved window
  `(319,838) → (20,693)`; native resize `822×192 → 882×222`; text selection by real mouse drag
  selected “could wait no long…” while window stayed stationary; close while capturing hid the
  overlay without stopping capture; main hidden to tray and minimized both kept overlay visible;
  hover shows small close button; labels localized.

## Discovered issues fixed during the phase

1. **Main window stale source after Quick Panel change** — `AppStore` had no `app-settings`
   listener; Quick Panel saved the source in the backend but main kept its old select/summary until
   remount. Added listener; verified live in both directions.
2. **Dates followed OS locale instead of interface language** — `formatDateTime` used
   `Intl.DateTimeFormat(undefined)`; switched to the active interface language.
3. **Vite CSS chunk order overrode overlay minimal rules** — shared `phase8.css` was linked before
   `phase5.css` in `overlay.html`, which disabled text selection and changed drag-strip sizing;
   overlay override selectors now use `body.overlay-body` specificity and were verified computed
   in the running app.
4. **Duplicate Dashboard values / outdated copy** — storage session count duplicated the number
   (“25 25 sessions”), selected-source card repeated the app name, and several error/settings
   strings still told users to “confirm the source”; fixed and re-verified.

## Limitations / NOT TESTED

- Simplified Live/Quick primary states for Reconnecting, model unavailable, ASR error Retry/
  Diagnostics and Loading were not triggered on hardware in this pass; they reuse existing Phase 7
  readiness/recovery state logic and localization keys.
- Multi-monitor geometry, mixed-DPI scaling and touch interaction on the minimal overlay were not
  re-run (single 1920×1080 monitor verified; existing Phase 5/7 monitor logic unchanged).
- `followLatest=false` freeze/snapshot behavior was not re-triggered; defaults `true` were verified
  and the existing freeze code is preserved.
- Physical click-through pass-through was not re-clicked end-to-end; setting persistence and
  effective state/suspension were verified, backend implementation unchanged.
- Load/Unload buttons and WAV harness are present in Dashboard diagnostics; the WAV transcription
  operation itself was not re-executed in this pass.
- No bundled model weights/audio recordings were added; test browser profiles and processes were
  cleaned up. Local settings left at language `en-US`, source Chrome, capture idle, overlay hidden
  on exit.

## Quality gates

```
npm run typecheck                         pass
npm run build                             pass
cargo fmt --all -- --check                pass
cargo clippy --all-targets -- -D warnings pass
cargo test                                153 passed; 0 failed; 13 ignored
powershell -File scripts/check.ps1        All Phase 8 checks passed.
npm run tauri build -- --no-bundle        release voxen.exe built
```

Git: workspace is a local Git repository on `master` with no commits/remote; no commits, pushes or
force-pushes were made. `.gitignore` excludes dependencies, build outputs, caches, logs/temp
artifacts and model weights/recordings; validation evidence and docs remain trackable.

Phase 8 is complete. No subsequent phase was started.
