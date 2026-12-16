# Voxen Phase 6 — Product Experience & Workflow Optimization

## 1. Scope and constraints

Phase 6 is an incremental product-experience phase on top of the Phase 1–5
implementation. It preserves the existing architecture and behavior:

- ASR: NeMo-Speech.cpp v0.3.1 C ABI, Nemotron Streaming EN 0.6B Q8_0 (CUDA with
  explicit CPU fallback), one loaded recognizer reused per utterance, Silero VAD
  and the existing streaming segmenter.
- Audio capture: Windows WASAPI process loopback for an explicitly confirmed
  application process tree only; no microphone, no system-wide fallback, no
  silent source switching.
- Persistence: SQLite WAL, dedicated persistence thread, final segments only,
  idempotent transactional inserts, crash recovery, FTS5 with LIKE fallback.
- Floating subtitle window: independent WebView2 window, click-through,
  multi-monitor restoration, live captions/transcript modes.
- No cloud dependency, no general-purpose LLM, no online translation, no
  speaker diarization, no automatic video control.

At the start of Phase 6 the workspace had no Git repository (`git status`
reported no repository). Later during validation a local `.git` directory
appeared (branch `master`, no commits, no remote configured); Phase 6 did not
create/initialize it, no remote was added, and nothing is committed or pushed.

## 2. Existing state audit

| Area | Current state (end of Phase 5) | Phase 6 gap |
| --- | --- | --- |
| Tray | None | Native Tauri 2 tray icon, dynamic menu/tooltip, single-instance guard |
| Main window close | `CloseRequested` calls `request_exit` (exit or confirm) | Close hides main to tray; explicit Exit Voxen uses safe finalization flow |
| Global shortcuts | None | Native Win32 `RegisterHotKey` with `MOD_NOREPEAT`, validation, persistence, status, cleanup |
| Settings | One long Settings page with two columns | Sectioned Settings page (General, Audio, Recognition, Models, Vocabulary, Subtitles, Shortcuts, Storage, About) |
| Models | Registry metadata + download/cancel/verify/remove/load/unload on Live page | Dedicated Model Manager; compatibility/verification state; no Parakeet inference claims |
| Vocabulary | None | SQLite vocabulary table, CRUD, category filter, CSV/JSON import-export, conservative correction preserving raw text |
| Sessions | Title fixed at creation, no description/tags, no transcript edits | Rename, description, tags, tag/model filters, edited text separate from original, restore original, export version choice |
| Audio source | Saved app id/name, restored when still valid, confirmation required | Keep behavior; validate saved source and use it for tray/shortcut start; clear unavailable errors |
| Startup | `startup.startMinimized` persisted only | Real HKCU Run registration, start minimized, restore overlay, main window geometry persistence |
| DB schema | Version 2 (FTS5) | Additive migration to version 3 |
| Tests | 123 unit tests + 13 ignored real-model/audio tests | Add Phase 6 unit tests and preserve all existing tests |

The vendored `tauri-plugin-global-shortcut` crate is not present in the local
cargo registry, so global shortcuts are implemented directly with the Win32
`RegisterHotKey` API already covered by the existing `windows` crate (adding
only features). Tray support is enabled through Tauri 2's built-in `tray-icon`
feature. Windows startup uses the Win32 registry API (no background service).
Nemotron runtime inspection: NeMo-Speech.cpp v0.3.1 exposes no hotword/biasing
parameter in its C ABI or the wrapper used here; no invented parameters are
added. Vocabulary support is therefore explicitly post-processing.

## 3. Implementation plan

### 3.1 Settings model (backend + frontend types)

Extend `AppSettings` with serde-defaulted fields (backwards compatible JSON):

- `shortcuts`: start/stop, show/hide overlay, show main, pause/resume follow
  with defaults `Ctrl+Shift+R`, `Ctrl+Shift+O`, `Ctrl+Shift+V`, `Ctrl+Shift+P`.
- `vocabulary`: `correctionEnabled` (default `true`).
- `startup`: `startWithWindows` (synced with registry), `startMinimized`,
  `restoreOverlay` (default `false`).
- `window`: remembered main window `x`, `y`, `width`, `height`.

Sanitize values (clamps, trim, allow empty shortcut to disable an action).
Update settings tests and legacy JSON compatibility tests.

### 3.2 System tray

Add `src-tauri/src/tray.rs`:

- Create one tray icon with id `voxen-tray` in `setup`, using the app's default
  window icon. A duplicate guard (`TrayManager::already_initialized`) prevents
  creating a second icon on repeated setup and logs/returns cleanly.
- Menu: Show Voxen, Show/Hide Overlay, Start/Stop Transcription, Open Settings,
  Exit Voxen (plus separators). Menu items and tooltip reflect live state.
- Left click/double click shows/focuses the main window.
- A lightweight refresh worker (500 ms, only rebuilds labels when the state
  signature changes) keeps tray state in sync with capture/session/overlay
  changes without touching audio threads or blocking the UI.
- Actions:
  - Show Voxen: unminimize/show/focus main.
  - Show/Hide Overlay: `OverlayManager::show/hide`.
  - Start Transcription: start capture from the last confirmed audio source
    using the same shared backend helper as the UI command; if there is no
    confirmed source or it is unavailable, show the main window and emit an
    `app-notice` explaining what to do; never select another source.
  - Stop Transcription: `CaptureManager::stop()`; finalization stays in the
    existing supervisor/persistence path.
  - Open Settings: show main and navigate to Settings.
  - Exit Voxen: existing `request_exit` flow — if a session is active, emits
    `exit-requested` so the UI confirms Stop & finalize, then exit; otherwise
    exits cleanly.
- Main window `CloseRequested`: hide main window (capture/overlay continue).
  Explicit exit remains available from the sidebar, tray, and shortcut-driven
  flows. Overlay `CloseRequested` continues to hide the overlay.
- Drop/shutdown sends the refresh worker a stop signal and joins it; the tray
  icon is owned by the managed `TrayManager` so exactly one icon exists.

### 3.3 Global shortcuts

Add `src-tauri/src/shortcuts.rs`:

- Pure parser/validator producing `HOT_KEY_MODIFIERS` + virtual key:
  modifiers Ctrl/Shift/Alt/Win; keys A–Z, 0–9, F1–F24, Space, Tab, Enter, Esc,
  arrows, Home/End/Insert/Delete/PageUp/PageDown. Reject invalid strings,
  no-modifier bindings, and reserved OS combinations (Alt+Tab, Alt+F4, Win+L,
  Ctrl+Alt+Del, etc.). Reject duplicate shortcuts among Voxen actions.
- Dedicated message-loop thread calls `RegisterHotKey(NULL, id, mods |
  MOD_NOREPEAT, vk)`; `WM_HOTKEY` dispatches the action off-thread (start/stop
  capture work is spawned; overlay/main calls are dispatched to Tauri, no
  blocking of the message loop).
- `ShortcutManager` keeps per-action registration status (`registered`,
  `error`) and exposes `status()` + emits `shortcut-status`; registration
  failures are reported per action without crashing the app. On settings
  change the manager unregisters all and re-registers the new set. On Drop it
  posts `WM_QUIT`, joins the thread, and the thread unregisters every hotkey
  before exiting.
- Actions: Start/Stop transcription (same shared helper as tray/UI),
  Show/Hide overlay, Show main window, Pause/Resume follow-latest.
- Key-repeat guard: `MOD_NOREPEAT` plus a per-action debounce (250 ms) in the
  handler.
- Commands: `get_shortcut_status`, `validate_shortcut_settings` (used by save
  settings before persisting).

### 3.4 Model Manager

- Extend `ModelInfo` (additive) with `inference_supported` and
  `compatibility_note`: Nemotron is supported by the native engine; Parakeet is
  registered for metadata/license/download only and explicitly labeled as not
  implemented for inference yet.
- Keep download/cancel/verify/remove/load/unload/retry commands; ensure
  `load_asr_model`/`unload_asr_model`/`remove_model` refuse while an active
  session is busy, and removing an in-use/loaded model is rejected with
  `model_in_use`.
- Build a dedicated **Models** section in Settings with for each model:
  display name, model ID, architecture, quantization, size, license (with
  View license), installed status, SHA-256 checksum verification control and
  last result, download progress/cancel/retry, load/unload + loaded status,
  active backend status, compatibility label, and confirmation before remove.
  No automatic downloads of large models.

### 3.5 Custom vocabulary

- New migration v3 table `vocabulary_entries` (`id`, `term`, `category`,
  `enabled`, `created_at`, `updated_at`) with unique case-insensitive index on
  `term` and category index. Categories: Artificial Intelligence, Computer
  Science, Mathematics, Physics, Chemistry, General Academic English.
- Pure module `src-tauri/src/vocabulary/mod.rs`:
  - Term sanitization/validation.
  - Conservative correction: whole-word/phrase, case-insensitive exact token
    matching, longest-first, canonical vocabulary spelling replacement only.
    No fuzzy/Levenshtein/phonetic edits; all surrounding text, punctuation,
    spacing and unmatched words preserved; disabled terms ignored.
  - CSV (RFC4180-style quoting) and JSON import/export; import skips duplicates
    case-insensitively in a transaction and reports imported/skipped/errors.
- Persistence: `transcript_segments.corrected_text` is computed from enabled
  vocabulary when a final segment is persisted; raw ASR text stays in `text`.
  `vocabulary.correctionEnabled` controls whether corrected text is used for
  display/export; when off, raw text is used. Manual edits win over correction.
- Commands: list/filter/search vocabulary, create/update/delete, enable/disable,
  import/export via native file dialogs, rescan terms for UI. Settings toggle
  for correction.
- UI: **Vocabulary** section with search, category filter, add/edit form,
  enable toggle, delete confirmation, import/export buttons, category counts,
  and explanation that this is post-processing (not native model biasing).

### 3.6 Session management

- Migration v3 also adds `sessions.description`, `session_tags(session_id,
  tag, created_at)` with tag index, and transcript columns
  `corrected_text`, `edited_text`, `is_edited`. FTS triggers are recreated to
  index raw + corrected + edited text and rebuilt; existing rows preserved.
- Storage additions:
  - `update_session_details(id, title, description)`, tag add/remove/list,
    with normalization and validation. `SessionSummary` gains `description` and
    `tags`; `HistoryQuery` gains `tag` and `model`; `HistoryPageResult` gains
    `tags` and `models` for filter options.
  - `set_segment_edited_text(segment_id, Option<text>)`; `None`/empty restores
    original. Original `text`, `corrected_text`, word rows and word timestamps
    are never overwritten. `TranscriptSegmentRecord` adds `raw_text`,
    `corrected_text`, `edited_text`, `is_edited`, `text_source`; `text` is the
    effective display/export text selected by options (original vs
    corrected/edited).
  - FTS updated on edit; search includes corrected/edited text.
- Export: `export_session` accepts `use_original`; viewer offers a clear
  "Display text / Original ASR" toggle that also controls copy and export.
  JSON includes raw/corrected/edited/effective fields. TXT/SRT/VTT render the
  selected version.
- UI: History adds tag/model filters and displays tags; viewer adds metadata
  edit (title, description, tags), per-segment edit/save/cancel/restore,
  Edited/Corrected badges, and original/display toggle.

### 3.7 Audio source preferences

Reuse existing confirmed source persistence (`audio.applicationId/name`):
- Saved source is restored only if it is still present and supported.
- Missing/unavailable saved source produces a clear message; no automatic
  replacement. Selecting a replacement requires explicit Confirm Source.
- Tray/shortcut "Start transcription" only starts from the saved confirmed
  source; if unavailable it shows the main window with an actionable notice
  and never falls back to system or another app.
- Process-tree scope warning remains visible in Live.

### 3.8 Startup and window/background preferences

Add `src-tauri/src/platform/startup.rs` (or platform/windows module):
- Win32 registry `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` value
  `Voxen` containing the quoted current executable path. Read status includes
  `registered`, `matchesCurrentExecutable`, and stored command. Disable deletes
  the value cleanly. No service, no scheduled task.
- Commands `get_startup_status`, `set_start_with_windows(enabled)` persist the
  setting only after the registry operation succeeds; failures return clear
  errors and leave state unchanged.
- On startup: restore main window geometry if valid for current monitors;
  `startMinimized` minimizes main window after setup; `restoreOverlay` explicitly
  shows the overlay on launch. Recording is never auto-started.
- Main window move/resize events are debounced (300 ms) and persisted into
  `settings.window` with a `window-settings` event so an open Settings draft
  does not overwrite them.

### 3.9 Settings navigation and UI

Reorganize the existing Settings page into section navigation without redesign:
General (theme, startup/background), Audio (source/VAD), Recognition (model
selection/inference), Models (Model Manager), Vocabulary, Subtitles (existing
overlay settings + preview), Shortcuts, Storage (data/storage/history),
About (app info, environment, third-party notices, local-only statement).
All controls bind to real persisted settings/backend state; no decorative
controls. Add CSS consistent with existing tokens.

### 3.10 Tests, validation, documentation

- Unit tests added for: tray menu/state labels and duplicate guard; shortcut
  parsing/validation/conflicts/reserved/defaults/debounce; startup command
  formatting and registry round-trip (unique test value cleaned up); settings
  migration/sanitization; vocabulary correction/import/export/CRUD/filter;
  session rename/description/tags/filter/model/edit/restore/FTS; export
  original vs edited; migration v2→v3 preserving data; model compatibility and
  in-use protection; main window position resolution.
- Preserve and update all Phase 1–5 tests that are affected only by additive
  schema/version/DTO changes.
- Run quality gates: `npm run typecheck`, `npm run build`, `cargo fmt --all --
  --check`, `cargo clippy --all-targets -- -D warnings`, `npm test`/`cargo test`.
- Real Windows validation for release build: tray icon/menu actions, hide/show
  main with active capture, safe exit confirm, global shortcuts and
  conflict/invalid feedback, startup registry toggle/removal, minimized start,
  overlay restore, model manager states, vocabulary CRUD/import-export and
  correction, session rename/tags/filters/edit/restore/export, saved source
  unavailable handling, performance non-regression.
- Deliver `docs/development/PHASE_6_REPORT.md` and `validation/phase6/README.md` with
  captured logs/screenshots. Stop after Phase 6; do not start Phase 7.
