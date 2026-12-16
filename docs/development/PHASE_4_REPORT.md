# Phase 4 Report — Transcript Persistence, History Management & Export

Date: 2026-12-15
Machine: Windows 11 10.0.26300, Intel Core i5-13400F, 32 GB RAM, NVIDIA GeForce RTX 4060 Ti 8 GB.
Stack: Tauri 2, React 19, TypeScript, Vite, Rust, bundled SQLite (`rusqlite 0.44` / SQLite with
FTS5), NeMo-Speech.cpp 0.3.1 + Nemotron Streaming EN 0.6B Q8_0, WASAPI process loopback, Silero VAD.

No Git repository exists in this workspace (`git status` reports "not a git repository"), so no
commit or push was made. Phase 5 was not started.

---

## 1. Result

Voxen now turns explicit live transcription sessions into persistent, searchable, exportable local
records:

- A session row is created with a UUID when the user starts live capture; it moves through
  `Created → Recording → Stopping → Completed` (or `Failed` on capture/ASR error, `Interrupted` on
  crash/shutdown recovery).
- Confirmed **final** transcript segments and word timestamps are persisted automatically in
  transactional SQLite writes by a dedicated persistence worker thread. Partial revisions are never
  written.
- Startup recovery marks unfinalized sessions `Interrupted`, preserves every committed segment, and
  never invents text or restarts capture.
- History is a real SQLite-backed library with title/content search (FTS5 with LIKE fallback),
  application and date filters, newest/oldest/duration sorting and pagination.
- A dedicated transcript viewer shows full session metadata and chronological segments with
  timestamps, word counts, search highlighting/navigation, scroll-to-segment, copy segment/full
  transcript, export, delete and return to History.
- TXT, SRT, WebVTT and JSON exports are rendered by a pure Rust export module, saved through the
  native save dialog, and never overwrite existing files silently.
- Live Transcript displays the current session title, recording duration, persisted segment/word
  counts, saving status and final completion state.

---

## 2. Database schema and migration

File: `src-tauri/src/storage/mod.rs` (`SCHEMA_VERSION = 2`)

Migration v2 is additive; existing v1 tables are not dropped or recreated. `schema_migrations` now
contains versions 1 and 2. On this machine the pre-existing application database was at version 1;
launching the Phase 4 build migrated it in place to version 2 (`[(1, …), (2, …)]`) with existing
data intact.

Added columns to `sessions` (existing columns preserved):

| Column | Type | Notes |
|---|---|---|
| `source_process_id` | INTEGER | source PID at session start |
| `source_executable` | TEXT | full executable path when accessible |
| `engine_id` | TEXT | `nemo-speech` (backfilled for v1 rows) |
| `status` | TEXT NOT NULL DEFAULT `completed` | created/recording/stopping/completed/interrupted/failed |
| `segment_count` | INTEGER NOT NULL DEFAULT 0 | maintained transactionally; also computed in reads |
| `word_count` | INTEGER NOT NULL DEFAULT 0 | maintained transactionally; also computed in reads |
| `updated_at` | INTEGER NOT NULL DEFAULT 0 | backfilled from `ended_at`/`created_at` |

Backfill for existing rows: `engine_id='nemo-speech'`, `updated_at = COALESCE(ended_at, created_at,
started_at)`, `status='interrupted'` when `ended_at IS NULL`, and segment/word counts recomputed
from existing child rows.

Added indexes: `idx_sessions_source` on `sessions(source_application)` and
`idx_sessions_status_started` on `sessions(status, started_at DESC)`. Existing indexes
`idx_sessions_started_at`, `idx_segments_session`, `idx_words_segment` remain.

### FTS5 verification and synchronization

- Bundled SQLite (`libsqlite3-sys 0.41` bundled build) compiles with `-DSQLITE_ENABLE_FTS5`; the
  migration additionally checks `sqlite_compileoption_used('ENABLE_FTS5')` at runtime and opens the
  FTS5 setup inside a savepoint. `StorageInfo.ftsEnabled` is exposed to the UI
  ("Search index: SQLite FTS5").
- `transcript_search` is an FTS5 table `(segment_id UNINDEXED, session_id UNINDEXED, text,
  tokenize='unicode61')`. AFTER INSERT / UPDATE OF text / DELETE triggers on `transcript_segments`
  keep it synchronized for normal inserts, updates and deletes; `delete_session` also explicitly
  removes FTS rows for the session before cascade deletion. Existing segments are backfilled during
  migration.
- If FTS5 is unavailable (or disabled in tests), migration still succeeds with `fts_enabled=false`;
  content search then uses escaped parameterized `LIKE` over `transcript_segments.text`. Tests cover
  both the FTS5 path and the LIKE fallback (including literal `%` and `_` user input).
- Database connection settings: WAL, `foreign_keys=ON`, `synchronous=NORMAL`, 5 s busy timeout,
  `wal_autocheckpoint=1000`, and a passive checkpoint after session finalization.

---

## 3. Session lifecycle

Files: `src-tauri/src/sessions/mod.rs`, `src-tauri/src/audio/live.rs`,
`src-tauri/src/commands/capture.rs`

- `start_capture` validates the selected application/source and model, checks capture isn't
  already active, generates UUID `session_id`/`stream_id`, generates a title
  `"{application} — {local YYYY-MM-DD HH:MM}"`, and creates a `Created` database session **before**
  starting capture/ASR.
- The capture supervisor marks the session `Recording` once process-loopback capture is ready, and
  `stop_capture` marks it `Stopping` promptly.
- When the supervisor finishes, it waits for the processing thread, capture thread, and ASR worker
  (final stream flushed), then finalizes the session:
  - clean user stop → `Completed`
  - capture/ASR/processing error (e.g. target exit) → `Failed`; committed segments are preserved
  - if capture start itself fails after the session row was created → command finalizes `Failed`
- One session spans any number of VAD utterances/streams. A short utterance end only flushes a
  final transcript segment; it never creates another session. Capture never auto-restarts and there
  is no auto-created session on unexpected capture end. While a session is active,
  `SessionManager::create_session` rejects another (`session_active`), and duplicate IDs are
  rejected (`session_exists`).
- Stored metadata: id, title, source application display name, source PID, source executable,
  model_id, engine_id, started_at, ended_at, duration_ms, status, segment_count, word_count,
  created_at, updated_at.
- `duration_ms` uses `max(ended_at - started_at, latest segment end_ms)`; `ended_at` is adjusted
  accordingly.

---

## 4. Persistence architecture

Files: `src-tauri/src/sessions/mod.rs`, `src-tauri/src/events.rs`

```
ASR worker (existing thread)
   └─ EventSink::transcript(event)
        ├─ PersistingEventSink forwards to Tauri/base sink (UI events)
        └─ if event.is_final && sessionId == active session
              try_send (non-blocking) into bounded sync_channel(512)
                    ▼
voxen-persistence worker thread — owns its own SQLite WAL connection
   - INSERT OR IGNORE final segment (PRIMARY KEY id → idempotent)
   - batched prepared inserts for word rows (deterministic id "{segment}:{index}")
   - recompute session segment_count/word_count + updated_at in same transaction
   - emit SessionEvent (session-event Tauri event) with counts/saving state
```

- Partials are forwarded to the UI only and are never enqueued for persistence.
- Events for sessions other than the active live session are ignored by the persistence path (the
  Phase 2 WAV test harness remains a non-persisted engine diagnostic).
- The ASR/audio/capture threads never perform synchronous database I/O; the enqueue path is
  `try_send` only. A full or disconnected queue updates `persistenceError` and emits a
  `session-event`, so loss is surfaced rather than silent.
- Each final segment is inserted in one transaction together with its words and count updates.
  `INSERT OR IGNORE` on segment ID makes duplicate final events safe (no duplicate rows/words).
- Word rows preserve text, start_ms, end_ms and confidence (NULL when unavailable); segment text is
  stored verbatim from the final `TranscriptEvent`.
- `SessionEvent` (emitted as `"session-event"`) carries sessionId, title, status, timestamps,
  duration, persisted segment/word counts, source/model fields, `saving`, `persistenceError` and
  `updatedAt`. The worker emits it after create/status change/each persisted segment/finalize; DB
  errors are emitted with the last known snapshot and `saving=false`.
- On graceful `SessionManager` drop/shutdown, any still-active session is marked `Interrupted` so a
  closed app does not leave a session pretending to record.

---

## 5. Crash recovery

`Database::recover_interrupted_sessions()` runs in `SessionManager::new` on startup (and on clean
worker shutdown):

1. Finds sessions with status `created`, `recording`, or `stopping`.
2. For each, computes `ended_at` from the last persisted activity timestamp and latest segment
   `end_ms`, computes duration, recomputes segment/word counts, and sets status `Interrupted` inside
   one transaction.
3. Leaves all committed segments and words untouched; does not synthesize text.
4. No audio capture is resumed; the user can open the interrupted session in History.

Real validation: a second live recording was force-terminated mid-session (Voxen process killed
while `Recording` with 2 committed segments / 34 words). Before restart SQLite showed status
`recording`; after relaunch the session was `interrupted` with `ended_at` set, duration 12,914 ms,
segment_count 2, word_count 34. History displayed it as **Interrupted** and the viewer showed both
preserved segments. The interrupted validation session was then deleted through the viewer UI
(2 rows → 1 row, storage counts updated).

---

## 6. History queries and search

File: `src-tauri/src/storage/mod.rs` (`list_sessions_filtered`, `get_session_detail`,
`delete_session`); commands in `src-tauri/src/commands/library.rs`.

- `HistoryQuery { search, application, dateFromMs, dateToMs, sort, limit, offset }` is executed in
  SQLite, never by loading all transcripts into React. Limit is clamped to 1..200; default 20.
- Search: title `LIKE` substring OR content search. With FTS5, user text is split into
  alphanumeric tokens bounded to 16 and converted to a safe quoted prefix query
  (`"token"* AND ...`), avoiding FTS syntax injection; tokens without any alphanumeric characters
  fall back to LIKE. Without FTS5, content uses parameterized LIKE with `%`, `_`, `\` escaped.
  The result reports `searchEngine: "fts5" | "like"` and distinct `applications` for the filter.
- Filters: exact source application, inclusive `started_at >= dateFromMs` / `<= dateToMs`.
- Sort: `newest`, `oldest`, `duration_desc`, `duration_asc` with deterministic tie-breakers.
- Returns total count plus page (`limit`, `offset`) and preview (first segment text).
- `get_session_detail` performs three ordered queries (session, segments by segment_index/start_ms/
  created_at, words joined by segment ordered by word_index) — no N+1 queries.
- `delete_session` is transactional: FTS rows removed where session_id matches, then session delete
  cascades to segments/words. Active recording sessions are rejected by the command layer
  (`session_active`).

Performance test: a 1,500-segment / 3,000-word session inserted in **1,188 ms** (debug build, one
transaction per final event) and content-searched via FTS5 in **1 ms**; detail loading and SRT
rendering preserved segment order (`word0` … `word1499`).

---

## 7. Export system and clipboard

Files: `src-tauri/src/export/mod.rs`, `src-tauri/src/commands/library.rs`,
`src-tauri/src/platform/windows.rs`

`ExportFormat` = `txt | srt | vtt | json`. All outputs are UTF-8.

- **TXT** (`render_txt`): optional metadata header (title, source application, PID, executable,
  model, engine, started/ended ISO-8601 UTC, duration, status, segment/word counts) and optional
  `[HH:MM:SS.mmm - HH:MM:SS.mmm]` timestamps; original segment text is preserved verbatim.
  Options default to including metadata and timestamps; the UI exports with both enabled.
- **SRT** (`render_srt`): sequential cues `1`, `HH:MM:SS,mmm --> HH:MM:SS,mmm`, segment text,
  blank-line separated; timestamps clamp negative input to zero and handle hour rollover.
- **VTT** (`render_vtt`): `WEBVTT` header, numbered cues with `HH:MM:SS.mmm --> HH:MM:SS.mmm`, and
  cue-text XML escaping for `&`, `<`, `>`; recognized text otherwise unchanged.
- **JSON** (`render_json`): pretty-printed object with `schemaVersion`, `exportedAtMs`,
  `exportedAtIso`, complete `session` metadata (including source/model/engine/status/duration),
  and ordered `segments` with `words` (start/end ms, confidence).
- **Safe writing** (`write_export_file`): opens with `create_new(true)` and returns
  `export_destination_exists` if the destination exists — no silent overwrite. Partial files are
  removed if a write fails.
- **Native destination**: `export_session` command opens `rfd` Save dialog from a blocking task
  with a sanitized suggested filename and format filter; returns an `ExportReceipt` or `None` when
  cancelled; errors are shown in the viewer.
- **Clipboard**: copy transcript / copy segment calls a Rust `copy_to_clipboard` command using
  Win32 clipboard APIs (`CF_UNICODETEXT`), avoiding browser clipboard permission prompts; verified
  with `Get-Clipboard` in validation.

### UI-exported real session artifacts (`validation/phase4/export-ui.*`)

Exported from the real completed Chrome recording (3 segments, 37 words, 12.55 s):

- `export-ui.txt` — 626 bytes, metadata + timestamps + all three segment texts.
- `export-ui.srt` — 267 bytes, cues at `00:00:00,480 --> 00:00:02,880`,
  `00:00:04,160 --> 00:00:08,320`, `00:00:09,664 --> 00:00:11,664`.
- `export-ui.vtt` — 275 bytes, `WEBVTT` header + matching dot-millisecond cues.
- `export-ui.json` — 9,348 bytes, session metadata, 3 segments and 37 word entries with
  word-level timestamps/confidence.

---

## 8. Frontend integration

Files: `src/features/history/HistoryPage.tsx`, `src/features/history/TranscriptViewer.tsx`,
`src/features/history/sessionStatus.ts`, `src/hooks/useLiveCapture.ts`,
`src/features/transcription/LivePage.tsx`, `src/stores/AppStore.tsx`,
`src/services/tauri.ts`, `src/styles/phase4.css`.

### Live Transcript

- New "Recording session" strip in the capture card shows session title, status pill
  (Created/Recording/Finalizing/Completed/Failed/Interrupted), recording duration, persisted
  segment and word counts, and saving status / persistence error / finalized message.
- Diagnostics card adds a persisted-session row.
- `useLiveCapture` listens to `session-event`, loads the active session on mount, and resets the
  saved state on a new start. AppStore refreshes session summaries/storage stats when a session is
  finalized/interrupted/failed.

### History library

- Summary cards: saved sessions, transcript segments, database size, search index (FTS5 vs LIKE).
- Filters: debounced title/content search, application filter (distinct apps from DB), from/to
  date (local day boundaries converted to epoch ms), sort select (newest, oldest, longest,
  shortest), clear filters, refresh.
- Server-side pagination (20/page) with Showing X–Y of Z, Previous/Next, Page X of Y.
- Session rows: title, source application + PID, recorded date/time, status pill, duration, word
  count, segment count, preview, Open, inline-confirm Delete (disabled while recording/stopping).
- Loading, empty-library, no-match-filter, and error/retry states.

### Transcript viewer

- Toolbar: Back to History, Copy transcript, Find in transcript (search count, previous/next,
  highlighted matches, auto-scroll to active segment), TXT/SRT/VTT/JSON export buttons, Delete with
  inline confirmation.
- Metadata card: title, status, source app/PID/executable, model, engine, started/ended, duration,
  segment/word counts, session ID.
- Segment list: chronological, segment number button scrolls to segment, start–end timestamps,
  word count, Copy segment, selectable original text, `<mark>` search highlighting, selected
  segment highlight; empty state explains that no text is invented for an interrupted session with
  no final segments.
- Copy uses the Rust clipboard command; inline notices report success/error for copy, export and
  delete.

---

## 9. Tests and quality gates

Commands run on 2026-12-15:

- `npm run typecheck` — pass
- `npm run build` — pass
- `cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check` — pass
- `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` — pass
- `cargo test --lib` — **115 passed, 0 failed, 13 ignored**
- `scripts/check.ps1` — all checks passed
- `npm run tauri build -- --no-bundle` — release executable built at
  `src-tauri/target/release/voxen.exe`

Phase 1–3 tests remain and pass. New Phase 4 tests cover:

- **Storage/migration**: v2 schema/indexes/FTS table, v1→v2 upgrade preserving legacy rows,
  transactional insert/rollback via injected trigger failure, foreign-key integrity and cascade,
  FTS trigger synchronization on update/delete, LIKE fallback including `%`/`_` escaping, empty
  database query states, long 1,500-segment session insert/search/detail/export ordering.
- **History**: title search, FTS5 content prefix search, application filter + distinct app list,
  inclusive date range, newest/oldest/duration sort, pagination totals, no-match results.
- **Session management/persistence**: session creation and duplicate ID rejection, active-session
  duplicate prevention (`session_active`), recording/stopping/completed transitions, duration and
  ended_at calculation, final segment and word persistence, timestamp/confidence preservation,
  partial event exclusion, duplicate final suppression, missing-session rejection, transactional
  rollback, startup recovery of crashed sessions, graceful shutdown interruption, manager reuse for
  a second session.
- **Export**: TXT with/without metadata/timestamps and verbatim Unicode text; SRT cue formatting
  and millisecond/hour boundaries; VTT header/cues/escaping; JSON metadata/segments/words/Unicode;
  ISO-8601 UTC boundaries including leap day; UTF-8 write; existing destination refusal without
  modifying the original file; sanitized filenames.
- **Hardware (ignored by default, release logs in `validation/phase4/`)**:
  - `live_persistence_raw.log` — real Chrome-equivalent PowerShell capture through the full
    pipeline + SessionManager: Completed session, 1 segment / 7 words, 14 partial events excluded,
    final text/timestamps/words match DB, FTS5 search returns the session, all four export formats
    render from the persisted detail, session events emitted (Created/Recording/saving/Completed),
    dropped frames 0.
  - `live_exit_failed_raw.log` — target process killed mid-recording: capture Error
    `target_process_exited`, DB session finalized `Failed` with 1 flushed final segment / 7 words,
    ended_at set, model remained loaded, dropped frames 0.

---

## 10. Real UI validation evidence (`validation/phase4/`)

Release executable driven through WebView2 DevTools (DOM clicks and screenshots) plus PowerShell
screen captures for native dialogs:

| File | Evidence |
|---|---|
| `01-history-empty.png` | History empty library state; summary shows SQLite FTS5, 0 sessions. |
| `02-live-persisting.png` | Live Transcript during capture: title `chrome — 2026-12-15 23:43`, Recording · saving, duration 0:08, persisted segments 1 / words 10. |
| `03-live-finalized.png` | After Stop: Completed & saved, duration 0:11, persisted 3 segments / 37 words, "Session finalized and saved to History". |
| `04-history-list.png` | History list with the real session: title, chrome + PID, recorded date/time, Completed, duration, 37 words, 3 segments, preview. |
| `05-viewer.png` | Full transcript viewer with metadata (PID, executable, model, engine, started/ended, 3 segments, 37 words, session ID) and chronological segments. |
| `06-viewer-search.png` | In-transcript search `wait`: 1 / 4 matches, 4 highlighted `<mark>` occurrences, active segment scrolled/selected. |
| `07-history-search.png` | History content search `full hour` returning the session via FTS5. |
| `08-history-no-match.png` | No-match filter empty state with Clear filters. |
| `09-history-with-interrupted.png` | After force-killing Voxen mid-recording and relaunching: recovered session shown as Interrupted alongside Completed session (2 segments / 34 words preserved). |
| `10-viewer-interrupted.png` | Interrupted session viewer showing preserved committed segments and Interrupted status. |
| `11-delete-confirm.png` | Inline delete confirmation in viewer. |
| `12-history-after-delete.png` | History after deletion: 1 session, counts updated. |
| `13-viewer-copied.png` | Copy transcript feedback; clipboard content verified via PowerShell `Get-Clipboard`; segment copy also verified. |
| `14-dashboard.png` | Dashboard reflects Phase 4 roadmap and refreshed session/storage counts. |
| `export-ui.txt/.srt/.vtt/.json` | Actual files exported from the viewer through the native save dialog. |
| `live_persistence_raw.log`, `live_exit_failed_raw.log` | Release hardware test logs. |

Observed DB after validation (application data directory):

- `schema_migrations`: versions 1 and 2.
- One retained completed session: title `chrome — 2026-12-15 23:43`, status `completed`,
  3 segments, 37 words, duration 12,553 ms; 3 segment rows and 37 word rows.
- A force-killed second session and a deleted interrupted validation session were used to verify
  recovery and delete; the interrupted session was removed through the UI (storage counts updated
  to 1 session / 3 segments).

---

## 11. Known limitations

- Session titles are generated automatically (`{application} — local date/time`); renaming/editing
  is not implemented. Segment text is immutable and preserved verbatim; no manual editing.
- Only live capture sessions are persisted. Phase 2 WAV test harness events remain an engine
  diagnostic and are not written to the library.
- FTS5 content search is token-prefix based (prefix of each token, Unicode61 tokenizer), so a
  substring in the middle of a word is not matched via FTS; punctuation-only queries and
  installations without FTS5 use escaped `LIKE` substring search. Title search always uses LIKE.
- The database persists on the same local SQLite file with a second WAL connection; a permanently
  unavailable/locked database surfaces `persistenceError` in Live events and fails session
  create/finalize with clear errors, while already committed rows and the in-memory session state
  are preserved. A finalize DB failure leaves the row in its prior active state so the next startup
  recovery marks it Interrupted.
- Crash recovery preserves committed segments only; speech that had not reached a final event at
  the moment of process termination is not recoverable and is not invented.
- Export TXT options (metadata/timestamps) are supported by the backend command and renderer, but
  the viewer toolbar currently always exports with both enabled; there is no per-export options
  popover.
- Native save dialog behavior is provided by Windows; the app refuses to overwrite a chosen path
  (`export_destination_exists`) instead of relying on the dialog's overwrite prompt. Validation
  automation saved TXT/SRT to the default Documents folder and VTT/JSON to the validation folder;
  all four files were inspected and copied into `validation/phase4/`.
- Very long single sessions (hours) and multi-hour WAL growth were not run on hardware; a
  1,500-segment synthetic session (1,188 ms insert, 1 ms FTS search in debug) and the 12.5 s live
  session were exercised. SQLite WAL autocheckpoint and passive checkpoint on finalize are enabled.
- Installer NSIS bundling was not exercised (`--no-bundle`); no model weights or audio recordings
  are committed. Transcript text only is stored in SQLite.
- A retained real validation session (`chrome — 2026-12-15 23:43`) remains in the local app data
  library for inspection and can be deleted from History.
