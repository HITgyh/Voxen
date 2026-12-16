# Phase 8 Plan — Core UX Simplification & Workflow Optimization

## Goal

Reduce daily Voxen operation to three clear actions — select an audio source, start/stop
transcription, show/hide floating subtitles — while moving technical diagnostics into a
dedicated Dashboard diagnostics area and keeping advanced configuration in Settings.

No new AI capabilities; ASR, audio capture, persistence, overlay, tray, shortcuts, recovery and
localization architecture are preserved.

## Current-state audit

- Live Transcript currently exposes source list buttons with PID/path/session details, a
  separate Confirm source action, duplicate Start/Stop controls, overlay display-mode/font/opacity
  quick controls, engine/model/license/download cards, capture/VAD diagnostics and a WAV test
  harness.
- `useLiveCapture` keeps selection separate from the confirmed source until Confirm source is
  clicked; start uses `confirmedApplicationId`.
- Quick Panel shows source chip/warnings/PID, ASR status grid, primary/secondary buttons,
  Dashboard/Settings footer and language selector.
- Dashboard is still an engineering-style hero + roadmap + status strip with limited technical
  diagnostics.

## Implementation plan

1. **Source-selection semantics**
   - Selecting a valid supported source immediately persists it via existing `save_settings`
     (`audio.applicationId/applicationName/mode=application`), updating shared `AppState` and
     broadcasting `app-settings` so main, Quick Panel, overlay and tray stay synchronized.
   - Remove Confirm source from Live Transcript and Quick Panel workflows.
   - Backend guard in `save_settings`: reject audio source/mode changes while capture/recording is
     active (`source_change_while_capturing`), preserving existing session state; UI disables the
     selector while capturing/reconnecting.
   - Saved source missing → clear unavailable state, placeholder + warning, explicit replacement
     selection, never auto-select or fall back.
   - Add shared friendly application-name mapping (Google Chrome, Microsoft Edge, VLC, Spotify,
     etc.) for normal selectors; technical identity (PID/path/process scope) only in Dashboard
     diagnostics.

2. **Live Transcript simplification**
   - Rebuild page around: simple source selector (friendly names + refresh), one dominant
     context-aware Start/Stop Listening button (plus Reconnecting / Select Audio Source /
     Open Model Manager / Retry Diagnostics states), one prominent Show/Hide Floating Subtitles
     toggle, compact essential session info (source name, session title, duration, status,
     persisted segment count) and the transcript reading area.
   - Remove all advanced subtitle controls, engine/model/license cards, diagnostics and WAV harness
     from the Live Transcript page; subtitle appearance/behavior remains in Settings → Subtitles.
   - Keep process-tree scope safety text as a concise info hint, not technical source details.
   - `useLiveCapture` updated for immediate selection persistence and direct start from the
     selected/confirmed source; reuses existing `start_capture`/`stop_capture`.

3. **Dashboard information architecture**
   - Compact overview: overall readiness, ASR engine, model, GPU/backend, audio capture, selected
     source, current session, local storage and recent sessions.
   - Collapsible diagnostic sections using existing diagnostics/events only (no invented metrics):
     ASR Diagnostics (model/runtime/CUDA/backend/state/RTF/latency/errors + engine load/unload and
     preserved WAV test harness), Audio Diagnostics (capture backend, application identity,
     process-tree scope, formats/resampler, VAD, durations, backlog/drops), Device Recovery
     (endpoints, notifications, state, attempts, result, audio gap), Storage Diagnostics (SQLite
     version, schema, FTS5, size/counts, persistence errors), System Information (OS/CPU/GPU/VRAM/
     RAM/driver/native dependency status).
   - Add `sqlite_version` to `StorageInfo` (real `SELECT sqlite_version()`).
   - Add small backend command `open_settings_section(section)` for navigating main Settings.

4. **Quick Panel redesign**
   - Compact 320×220 logical window (min 300×190) with header logo/status/close, one friendly-name
     source selector with immediate persistence, primary Start/Stop Transcription button,
     secondary Show/Hide Floating Subtitles button, small footer settings/language controls.
   - Remove ASR status grid, technical hints, PID/badges, Confirm Source and Dashboard footer.
   - Preserve position memory, monitor-aware fallback, hide-without-stopping, tray reopen and
     language sync/shared backend state.

5. **Localization, tests, validation, docs**
   - Add en-US/zh-CN keys for new simplified workflow, diagnostics, Quick Panel.
   - Backend unit test for source-change-while-capturing guard; storage sqlite_version assertions;
     keep all Phase 1–7 tests.
   - Real release validation: select Chrome → Start Listening without extra confirmation → Show
     subtitles → hide main → Quick Panel from tray (three functions) → stop same session → switch
     zh-CN (windows/tray sync) → Dashboard diagnostics → advanced subtitle settings still apply.
   - Deliver `docs/development/PHASE_8_REPORT.md`, `validation/phase8/README.md`, logs/screenshots.
