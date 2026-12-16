# Voxen Phase 6 Report — Product Experience & Workflow Optimization

Date: 2026-12-16
Scope: incremental Phase 6 implementation on top of Phases 1–5. Phase 7 was not started.

## 1. Outcome summary

Phase 6 delivers a native Windows system tray, configurable global keyboard shortcuts, a full Model
Manager, local custom vocabulary with conservative post-processing correction, richer session
management (rename, description, tags, filters, separate manual edits with restore-original and
version-aware exports), real per-user Windows startup registration with minimized/overlay restore
and main-window geometry memory, and a sectioned Settings page. Existing ASR, audio capture,
persistence, floating subtitle, and export architectures are preserved; database changes are
additive (schema v2 → v3).

Quality gates after final changes:

| Gate | Result |
|---|---|
| `npm run typecheck` | Pass |
| `npm run build` | Pass (multi-page `index.html` + `overlay.html`) |
| `cargo fmt --all -- --check` | Pass |
| `cargo clippy --all-targets -- -D warnings` | Pass |
| `cargo test --lib` | **145 passed, 0 failed, 13 ignored** (123 existing + 22 new tests) |
| `scripts/check.ps1` | "All Phase 6 checks passed." |
| `npm run tauri build -- --no-bundle` | Release executable built at `src-tauri/target/release/voxen.exe` |
| Real Windows validation | Recorded in `validation/phase6/README.md` + `manual_checks_raw.log` |

Git condition: at the start of Phase 6 the workspace had no Git repository (`git status` reported
no repository). During validation a local `.git` directory appeared (branch `master`, no commits,
no remote configured; `.git/HEAD` timestamp 00:27). Phase 6 did not initialize that repository, did
not add a remote, and made no commits or pushes. No model weights or audio recordings were added to
the workspace repository content. Earlier Phase 1–5 reports retain their original Git statements
and were not rewritten.

## 2. What was implemented

### 2.1 Native Windows system tray

- `src-tauri/src/tray.rs` creates exactly one Tauri 2 tray icon (`voxen-tray`) in setup using the
  application icon. A duplicate-creation guard checks `app.tray_by_id(TRAY_ID)` and logs/skips if an
  icon with that id already exists.
- Menu (native Windows context menu): **Show Voxen**, dynamic **Show/Hide Floating Subtitles**,
  dynamic **Start/Stop Transcription**, separator, **Settings…**, separator, **Exit Voxen**.
- Left-click/double-click restores and focuses the main window.
- A dedicated `voxen-tray-refresh` thread polls observable capture/overlay state every 300 ms and
  only updates menu labels/tooltip when the state changes. Tooltip shows `Voxen — Idle`,
  `Voxen — Capturing chrome`, `Voxen — Starting transcription…`, `Voxen — Stopping and finalizing…`,
  `Voxen — Capture error`, plus `· Subtitles visible` when appropriate.
- Start/Stop share the UI capture path (`commands::capture::start_capture_blocking`): Start uses the
  saved explicitly confirmed application only and never auto-selects another source; Stop invokes
  the existing supervisor finalization. Start work is spawned on a worker thread; tray callbacks
  never block capture/UI.
- Tray Exit uses the existing safe exit flow (`overlay::request_exit`): an active session restores
  the hidden main window, shows the confirmation dialog (Stop & finalize / Cancel), and exits only
  after finalization; with no active session it exits cleanly.
- Main-window close (`CloseRequested`) now hides the main window to the tray (`api.prevent_close()`
  + `hide()`); active capture, ASR, overlay and shortcuts continue. Explicit exit remains in the
  sidebar, tray menu, and global actions. Overlay close still hides the overlay.

### 2.2 Configurable global keyboard shortcuts

- Implemented natively with Win32 `RegisterHotKey` / `UnregisterHotKey` in
  `src-tauri/src/shortcuts.rs` (the `tauri-plugin-global-shortcut` crate is not present in the local
  offline cargo registry; no dependency was added). Uses a dedicated message-loop thread and
  `MOD_NOREPEAT`.
- Defaults: Start/Stop transcription `Ctrl+Shift+R`, Show/Hide overlay `Ctrl+Shift+O`, Show main
  `Ctrl+Shift+V`, Pause/Resume follow-latest `Ctrl+Shift+P`; persisted in `AppSettings.shortcuts`.
- Parser supports Ctrl/Control, Shift, Alt/Option, Win/Windows/Super/Meta plus letters, digits,
  F1–F24, Space, Tab, Enter, Esc, Backspace, Insert, Delete, Home, End, PageUp/PageDown and arrow
  keys. Requires at least Ctrl/Alt/Win; rejects Shift-only, reserved Windows combinations
  (Alt+Tab, Alt+Shift+Tab, Alt+Esc, Alt+F4, Alt+Space, Ctrl+Alt+Delete, Win+L/D/E/R/Tab), invalid
  syntax, and duplicates among Voxen actions (`shortcut_invalid` / `shortcut_conflict`). Empty
  string disables an action.
- `save_settings` validates before persisting; `reset_settings` re-registers defaults. A failed
  `RegisterHotKey` (e.g. owned by another app) does not crash or roll back other shortcuts: the
  per-action status shows `registered=false` with a clear error, emits `shortcut-status`, and the
  Settings Shortcuts section displays it. The message loop remains alive.
- Each action handler is debounced (250 ms) in addition to `MOD_NOREPEAT` to prevent key-repeat
  double triggers. On shutdown (`RunEvent::Exit` and `Drop`) the manager posts wake/shutdown to its
  thread, unregisters every hotkey and joins the thread. Real validation confirmed `Ctrl+Shift+R`
  was free immediately after app exit.

### 2.3 Model Manager

- Model registry adds explicit compatibility metadata (`inferenceSupported`, `compatibilityNote`):
  Nemotron is supported by the bundled NeMo-Speech.cpp runtime; Parakeet is registered for
  metadata/license/download only and explicitly labeled "Inference not implemented".
- New Settings **Models** section (`ModelManagerSection.tsx`) shows display name, model ID,
  architecture, quantization, size, role, streaming, languages, runtime, full SHA-256, file path,
  license + View license, installed/missing/size-mismatch state, loaded state + active backend,
  engine status, and compatibility notes.
- Supports license acceptance (NVIDIA Open Model License; persisted; Parakeet CC-BY-4.0 shown and
  linkable), user-initiated download with progress/speed/source/phases, cancel, retry failed/cancelled
  download, SHA-256 verification with result, load/unload, and removal behind an inline confirmation.
- In-use protection: backend rejects removal while busy, while the model is loaded
  (`model_in_use`), or while a download is active; UI disables Remove… for loaded models/active
  capture and requires confirmation otherwise. Model switching cannot interrupt active sessions
  (backend busy checks; UI blocks Load/Unload/Remove during active capture).
- No automatic large-model downloads; Parakeet inference is never claimed.

### 2.4 Custom vocabulary

- Runtime inspection confirmed the integrated NeMo-Speech.cpp v0.3.1 C ABI (`nemo_sys.rs`) exposes
  no documented hotword/biasing parameter; none was invented. Vocabulary is explicitly conservative
  post-processing.
- Additive SQLite table `vocabulary_entries` (`id`, `term`, `category`, `enabled`, `created_at`,
  `updated_at`) with unique case-insensitive term index and category index. Categories: Artificial
  Intelligence, Computer Science, Mathematics, Physics, Chemistry, General Academic English.
- `src-tauri/src/vocabulary/mod.rs` implements:
  - term sanitization/validation (trim, collapse whitespace, max 80 chars, reject control/punctuation-only);
  - conservative whole-word/phrase correction: ASCII/Unicode case-insensitive literal matching with
    word boundaries, longest match first, canonical spelling replacement only; no fuzzy, phonetic,
    stemming or substring rewriting; unmatched text/punctuation/whitespace preserved exactly;
  - RFC4180-style CSV export/parse (quoted fields, doubled quotes, CRLF/LF, optional BOM, headerless
    or headered) and JSON export/parse (array or `{entries:[...]}`); lenient category labels.
- Raw ASR text is always preserved in `transcript_segments.text`. At final-segment persistence, the
  corrected copy is stored separately in `corrected_text` (null when identical). A shared
  `VocabularyRuntime` snapshot, refreshed on vocabulary CRUD/import and on settings save/reset,
  lets `PersistingEventSink` forward a corrected copy of finalized transcript events to the live UI
  (overlay/Live Transcript) while persistence receives the untouched raw event. Partial hypotheses
  remain raw until finalized. `vocabulary.correctionEnabled` (default true) controls whether the
  corrected version is displayed/exported; manual edits take precedence. Existing persisted rows
  are not retroactively rewritten.
- Commands: `list_vocabulary`, `create_vocabulary_entry`, `update_vocabulary_entry`,
  `set_vocabulary_enabled`, `delete_vocabulary_entry`, `import_vocabulary_content`,
  `import_vocabulary_file`, `export_vocabulary_file`. File dialog import/export runs on blocking
  threads; 5 MB import limit; export uses the no-overwrite file writer.
- Vocabulary Settings UI: correction toggle, explanation, search/category/enabled filters with
  category counts, add/edit form, inline enable switch, delete confirmation, CSV/JSON import/export
  via native dialogs, result notices.

### 2.5 Session management improvements

Additive schema v3 changes:
- `sessions.description TEXT`;
- `session_tags(session_id, tag, created_at)` with index and cascade delete;
- `transcript_segments.corrected_text TEXT`, `edited_text TEXT`, `is_edited INTEGER NOT NULL DEFAULT 0`;
- FTS triggers recreated to index raw + corrected + manually edited text, with FTS rebuilt for
  existing rows.
Existing v1/v2 databases upgrade in place without losing sessions/segments/words; migration tests
cover v1→v3 and v2→v3 with FTS search after upgrade.

Behavior:
- Rename title and optional description via `update_session_details` (title required, max 160;
  description optional, max 2000; original started/ended/duration/source/model/created timestamps
  preserved).
- Tags via `add_session_tag` / `remove_session_tag` (trimmed, lowercase, max 32 chars, `#` stripped,
  duplicates idempotent). `SessionSummary` includes `description` and `tags`.
- History filters add `tag` and `model`; `HistoryPageResult` returns available `tags` and `models`
  alongside applications. UI adds Tag/Model selects, preserves filters, shows tag chips; list
  refreshes after viewer edits.
- Manual transcript editing: `set_segment_edited_text(segment_id, Option<text>)` stores
  `edited_text`/`is_edited`; null/blank restores original. Raw text, corrected text, words and word
  timestamps are never modified. FTS indexes the edit and removes it on restore.
- `TranscriptSegmentRecord` now carries `text` (effective selection), `raw_text`, `corrected_text`,
  `edited_text`, `is_edited`, `text_source` (`original`/`corrected`/`edited`). Storage resolves
  effective text from explicit options (`correction_enabled`, `use_original`).
- Transcript Viewer: Display text vs Original ASR segmented control; Edited and Vocabulary
  corrected badges; per-segment Edit/Save/Cancel, Restore original; metadata editor for title,
  description and tags (add/remove); copy and export use the selected version. `export_session`
  accepts `use_original`; TXT/SRT/VTT render the selected text; JSON always contains effective
  `text` plus `rawText`, `correctedText`, `editedText`, `isEdited`, `textSource`, and session
  description/tags. Existing no-overwrite behavior is preserved.

### 2.6 Audio source preferences

Existing confirmed-source persistence was preserved and extended to tray/shortcut start:
- Saved `audio.applicationId`/`applicationName` restores only when the exact application identity is
  still present and supported.
- When the saved source is gone, tray/shortcut Start fails with an actionable message (`saved source …
  is not available … will not switch automatically`), opens Live Transcript, and requires explicit
  refresh/selection/confirmation of a replacement. No automatic switch, no microphone/system
  fallback; process-tree scope warning remains in Audio settings and Live Transcript.

### 2.7 Startup, background behavior, and window memory

- `src-tauri/src/startup.rs` uses Win32 registry APIs for
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Voxen` with the quoted current executable
  path (no service/task/scheduled helper). `get_startup_status` reports registration, whether it
  matches the current executable, executable path and stored command. `set_start_with_windows`
  writes/deletes the value and persists `startup.startWithWindows` only on success (rolls back the
  registry change if settings save fails); missing value deletion is idempotent.
- `StartupSettings`: `startWithWindows`, `startMinimized`, `restoreOverlay` (defaults all false).
  On launch: optional `minimize()` of the main window and explicit overlay `show()` when enabled;
  recording is never auto-started. Overlay visibility is still not persisted automatically.
- `WindowSettings` stores remembered main-window `mainX/mainY/mainWidth/mainHeight`. Main Moved/
  Resized events are debounced 300 ms on a dedicated `voxen-main-window-geometry` worker; updates
  ignore minimized/maximized windows and the Windows `-32000,-32000` minimized sentinel; worker
  persists only changed values and emits `window-settings` to keep an open Settings draft in sync.
- At startup `resolve_main_window` validates saved position against actual monitor rectangles,
  clamps size (1024×680–7680×4320 logical) and restores size/position when visible on a current
  monitor. Real validation confirmed minimized restart preserves saved geometry and restores exactly.
- Settings form save preserves backend-owned `window` and `startup.startWithWindows` values so a
  stale draft cannot overwrite live geometry or registry state.

### 2.8 Settings navigation and UI

The Settings page now uses a section navigation bar (no redesign of the visual language) with
**General, Audio, Recognition, Models, Vocabulary, Subtitles, Shortcuts, Storage, About**.
Existing Theme, Audio/VAD, Recognition, Subtitles/overlay preview, Storage controls were retained and
distributed into sections; General includes the new Startup & background card; new Views cover
Models, Vocabulary, Shortcuts and About. The overlay's Settings button opens Settings > Subtitles
via `navigate-settings-section`; tray Settings opens Settings > General. The Settings draft syncs
only externally-owned fields (subtitle, window, startWithWindows) so unsaved edits in other fields
are not lost. New `phase6.css` styles match existing design tokens; no decorative controls were
added. App notices from tray/shortcut actions appear as a dismissible banner in the shell.

## 3. Key files

Added:
- `src-tauri/src/actions.rs` — shared main/overlay/transcription/follow actions + app notices
- `src-tauri/src/shortcuts.rs` — shortcut parser/validator, Win32 message-loop registration, debounce, status, shutdown
- `src-tauri/src/startup.rs` — HKCU Run registry status/enable/disable + command formatting
- `src-tauri/src/tray.rs` — tray icon, dynamic menu/tooltip, refresh worker, duplicate guard
- `src-tauri/src/vocabulary/mod.rs` — categories, sanitization, conservative correction, CSV/JSON I/O, runtime snapshot
- `src-tauri/src/commands/system.rs` — startup and shortcut status commands
- `src-tauri/src/commands/vocabulary.rs` — vocabulary CRUD/import/export commands
- `src/features/settings/{StartupSection,ShortcutsSection,VocabularySection,ModelManagerSection,AboutSection}.tsx`
- `src/styles/phase6.css`
- `docs/development/PHASE_6_PLAN.md`, `docs/development/PHASE_6_REPORT.md`, `validation/phase6/` artifacts and README

Modified (highlights):
- `src-tauri/Cargo.toml` — Tauri `tray-icon`; Windows features `Win32_System_Registry`, `Win32_UI_Input_KeyboardAndMouse`, `Win32_UI_WindowsAndMessaging`
- `src-tauri/src/lib.rs` — modules, AppState vocabulary runtime, tray/shortcut/startup setup, main close-to-tray, main geometry events, RunEvent::Exit cleanup, new commands
- `src-tauri/src/settings/mod.rs` — Startup/Shortcut/Vocabulary/Window settings, sanitization, tests
- `src-tauri/src/storage/mod.rs` — schema v3 migration, FTS rebuild, metadata/tags/edit/vocabulary CRUD/filters/options, tests
- `src-tauri/src/export/mod.rs` — description/tags/raw/corrected/edited JSON/TXT metadata
- `src-tauri/src/sessions/mod.rs` — `PersistingEventSink` corrected-live/raw-persisted forwarding, test
- `src-tauri/src/overlay/mod.rs` — `resolve_main_window`, restore/persist main geometry, close/exit behavior, tests
- `src-tauri/src/asr/nemo.rs` — process-lifetime cached runtime libraries (reload crash fix)
- `src-tauri/src/models/mod.rs`, `src-tauri/src/commands/*` — compatibility fields, shared capture start, session/vocabulary/system commands, settings validation/re-registration
- `src/services/tauri.ts`, `src/stores/AppStore.tsx`, `src/app/AppShell.tsx` — Phase 6 DTOs/commands, window-settings sync, notices
- `src/features/settings/SettingsPage.tsx` — sectioned navigation and new sections
- `src/features/history/{HistoryPage,TranscriptViewer}.tsx` — tag/model filters, metadata/tag editing, segment edit/restore, display/original selection, export version
- `src/features/dashboard/DashboardPage.tsx`, `src/main.tsx`, `README.md`, `scripts/check.ps1`

No changes were made to the Phase 1–5 research artifacts under `research/`.

## 4. Tests added (22 new)

- `settings::tests::phase6_settings_defaults_sanitize_and_round_trip`
- `vocabulary::tests` (6): conservative correction/canonicalization; word boundaries/longest match/disabled terms; sanitization; CSV/JSON round-trip/quoting; malformed import errors; runtime snapshot behavior
- `storage::tests` (4): v2→v3 migration preserving data/FTS; session rename/description/tags/filters preserving capture metadata; vocabulary correction + segment edit/restore/raw/word-timestamp/FTS preservation; vocabulary CRUD/filter/import/duplicates
- `shortcuts::tests` (4): defaults parse/validate; invalid/reserved/duplicate validation; key-repeat debounce; status serialization
- `startup::tests` (2): command formatting/quoted paths; real registry round-trip using a unique test value cleaned up
- `tray::tests` (2): dynamic labels/tooltips; duplicate-creation guard error
- `overlay::tests::main_window_geometry_restores_valid_position_clamps_size_and_rejects_offscreen`
- `export::tests::export_uses_selected_text_and_json_records_raw_corrected_and_edited_versions`
- `sessions::tests::persisting_sink_corrects_live_final_events_but_persists_raw_text_separately`
- `models::tests::registry_lists_primary_and_companion_with_expected_metadata` extended with compatibility assertions
- All prior Phase 1–5 tests remain and pass (145 total; 13 ignored require real model/audio/CUDA and were unchanged).

## 5. Real Windows validation and bugs found

Full evidence is in `validation/phase6/README.md`, `manual_checks_raw.log`, screenshots 00–22,
export files, performance files, and `pre_fix_runtime_reload_assert.log`. Highlights:

- Tray menu/tooltip live updates, tray overlay toggle, tray Start (saved source + unavailable source
  handling), tray Stop, safe tray Exit confirmation with hidden main window, and overlay/capture
  continuation after main close were all exercised on the release build.
- Global shortcuts started/stopped capture on CUDA, toggled overlay, paused/resumed follow-latest,
  restored hidden main, handled rapid double press without duplicate sessions, rejected conflicts and
  reserved combinations, accepted a custom `Ctrl+Alt+K`, reported an externally held hotkey as Not
  registered while staying alive, and released hotkeys on exit.
- Startup registry enable/disable verified against the real HKCU Run value; start-minimized/restore-
  overlay and remembered main window bounds verified across a real restart.
- Model Manager verified SHA-256, in-use removal rejection, unload/load via UI, and download/cancel/
  retry-progress on Parakeet; no large model was auto-downloaded and Parakeet inference remains
  labeled unsupported.
- Vocabulary CRUD/search/filters, CSV export and JSON import through native dialogs, live and
  persisted conservative correction (`waiting` → `WAITING`) with raw preservation, correction
  disable/enable, session rename/description/tags, filters, manual edit/restore-original, and
  display-vs-original TXT/JSON exports were verified with real files/DOM/SQLite inspection.
- 15 s performance window with tray + shortcuts + overlay visible: 0 dropped frames, 0 ms backlog,
  peak 480 frames (~10 ms), 0 ASR queue drops, capture→processing avg 0.0066 ms / max 1 ms,
  process tree CPU 1.234 s (8.23% of one core), working set 1078.3 MB.

Three issues were discovered and fixed during real validation (details and evidence in the
validation README):
1. **Native model reload crash** — dropping the last runtime library reference unloaded
   `nemo_speech_asr_c.dll`; reloading aborted in ggml static init
   (`GGML_ASSERT(prev != ggml_uncaught_exception)`). Fixed by keeping runtime DLLs mapped for the
   process lifetime while still destroying recognizers/freeing model memory on Unload; verified
   repeated load/unload/load via commands and UI.
2. **Minimized-window geometry corruption** — minimizing emitted `-32000,-32000`/minimum-size
   events that overwrote remembered geometry. Fixed by ignoring main-window geometry events while
   minimized/maximized and rejecting the sentinel; verified minimized restart preserves and restores
   saved bounds.
3. **Stale History list after viewer edits** — list title/filter options did not update after
   rename/tag changes until manual refresh. Fixed by refreshing the History query in `onChanged`;
   verified in-place and after restart.

## 6. Limitations / not implemented

- No native vocabulary biasing (unavailable in integrated NeMo-Speech.cpp v0.3.1 C ABI); correction
  is conservative post-processing only and does not retroactively rewrite existing persisted text.
- Automatic "Start with Windows" at user sign-in was verified by inspecting the registry value and
  by restarting the executable (start-minimized/restore-overlay); a full Windows sign-out/sign-in
  cycle was not performed on the validation machine.
- Single physical monitor on the validation machine; multi-monitor and negative-coordinate logic is
  covered by unit tests and prior Phase 5 validation; geometry guards verified on real restarts.
- Parakeet TDT 0.6B v3 inference remains unimplemented (explicitly labeled); only download/cancel UI
  was exercised, not a full 681 MB download.
- No installer bundle was built (`--no-bundle`); macOS, cloud sync, general-purpose LLM features,
  AI summaries, online translation, subtitle translation, speaker diarization, automatic playback
  control and deeper long-session hardening (Phase 7) remain out of scope.
- Tray icon was verified through the Windows hidden-icons overflow and native menu interaction; it
  was not pinned to the visible taskbar area.

## 7. Next phase

Phase 6 stops here. Phase 7 has not been started.
