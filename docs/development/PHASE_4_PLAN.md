# Phase 4 Implementation Plan — Transcript Persistence, History & Export

## Audit summary

- No Git repository exists in this workspace (`git status` fatal); no commits/pushes will be made.
- SQLite schema v1 (`src-tauri/src/storage/mod.rs`) has `schema_migrations`, `sessions`,
  `transcript_segments`, `transcript_words` with cascade deletes and base indexes. `sessions` lacks
  status/counts/source identity/updated_at. `Database` is opened once in `AppState.storage`; WAL is
  enabled.
- Rust owns transcript state in `TranscriptSession` (`src-tauri/src/transcript/mod.rs`); final
  `TranscriptEvent`s carry immutable `segment_id`, `segment_index`, text, global start/end ms and
  optional word timestamps. Live capture (`src-tauri/src/audio/live.rs`) uses a supervisor thread,
  a processing thread, and the existing ASR worker; final events are emitted through `EventSink`.
- Live sessions start in `commands/capture.rs` with UUID `session_id`/`stream_id`; the supervisor
  knows the final stop/error outcome and currently only updates in-memory `CaptureStatus`.
- History page is a static read of the store's `listSessions(100)` result; no detail viewer, search
  queries, export, or delete. Dashboard uses `list_sessions(100)` and storage info.
- Bundled SQLite (`libsqlite3-sys` build script) compiles with `SQLITE_ENABLE_FTS5`.

## Design

### 1. Schema migration v2 (additive, no table drops)

Append to `migrations` while preserving v1:

- `sessions`: add `source_process_id INTEGER`, `source_executable TEXT`, `engine_id TEXT`,
  `status TEXT NOT NULL DEFAULT 'completed'`, `segment_count INTEGER NOT NULL DEFAULT 0`,
  `word_count INTEGER NOT NULL DEFAULT 0`, `updated_at INTEGER NOT NULL DEFAULT 0`.
  Backfill `updated_at`, counts, and `engine_id='nemo-speech'` for existing rows; sessions with
  `ended_at IS NULL` become `interrupted`.
- Add indexes `idx_sessions_source` and `idx_sessions_status_started`.
- Verify FTS5 via `sqlite_compileoption_used('ENABLE_FTS5')`; if available create content-sync FTS5
  table `transcript_search(segment_id UNINDEXED, session_id UNINDEXED, text, tokenize='unicode61')`
  plus AFTER INSERT/UPDATE/DELETE triggers on `transcript_segments`; backfill existing segments.
  If FTS5 is unavailable, migration still succeeds and `Database` records `fts_enabled=false`;
  content search falls back to `LIKE` over `transcript_segments`.
- `session_migrations` remains the source of truth; `SCHEMA_VERSION = 2`.

### 2. Session manager + persistence worker (`src-tauri/src/sessions/`)

- `SessionManager` opens its own SQLite connection to the same WAL database on a dedicated
  `voxen-persistence` thread. Tauri commands and the capture supervisor send bounded messages over
  an mpsc channel; the ASR/capture/audio threads never perform synchronous DB writes.
- `SessionEvent` (`session-event` Tauri event) carries title/status/timestamps/duration/counts/
  source/saving/persistence error for Live UI and History refresh.
- Lifecycle: explicit `start_capture` creates a `Created` session before capture starts;
  supervisor marks `Recording` when capture is ready; `stop_capture` marks `Stopping`; supervisor
  finalizes `Completed` (clean user stop) or `Failed` (capture/ASR error); explicit start failures
  finalize `Failed`. One session spans many VAD utterances; unexpected capture end never creates a
  new session and never auto-restarts.
- Persistence: a `PersistingEventSink` wrapper forwards all events and asynchronously enqueues only
  `is_final` events belonging to the active live session; partial revisions are never persisted.
  Transactional `INSERT OR IGNORE` into `transcript_segments` (idempotent unique segment id), batched
  prepared word inserts with deterministic IDs, recomputed session counts/updated_at in the same
  transaction. Duplicate finals are safely ignored.
- Startup recovery / shutdown: worker marks `created|recording|stopping` sessions `Interrupted`,
  computes duration/ended_at from persisted timestamps/segments, preserves committed segments and
  counts, never invents text or resumes capture. Clean worker shutdown also interrupts any active
  session so an in-flight recording is not lost/labelled completed.

### 3. History queries and detail

Extend `Database` with transactional/parameterized SQL queries:

- `list_sessions_filtered(HistoryQuery)` with `search` (title LIKE OR FTS5 content prefix MATCH;
  LIKE fallback), `application` exact filter, `date_from_ms`/`date_to_ms` on `started_at`, sort
  (`newest`, `oldest`, `duration_desc`, `duration_asc`), `limit`/`offset` pagination and total
  count; returns distinct applications for filter UI. Content search does not load all transcripts
  into memory.
- `get_session_detail(id)` loads session metadata + segments ordered by `segment_index` + words
  ordered by `word_index` in three queries (no N+1).
- `delete_session(id)` transaction deletes FTS rows then session (cascade segments/words);
  active session deletion is rejected by the manager.

### 4. Export module (`src-tauri/src/export/`)

Pure renderers + safe file writer:

- TXT: readable transcript, optional metadata header (title/source/PID/executable/model/engine/
  start/end UTC/duration/status/counts) and optional `[HH:MM:SS.mmm]` timestamps; original segment
  text untouched.
- SRT: sequential cues with `HH:MM:SS,mmm --> HH:MM:SS,mmm`.
- VTT: `WEBVTT` header + cues with `.` millisecond separator and cue-text escaping.
- JSON: stable structured export with session metadata, segments, words, model/engine, source app,
  duration, schema version, exportedAt.
- Writes UTF-8 with `create_new(true)` so existing destinations are never silently overwritten;
  clear `export_destination_exists` error; removes partial output on write failure.
- Tauri command opens native `rfd` save dialog, suggests a sanitized filename, renders and writes;
  returns receipt or `None` when cancelled.

### 5. Frontend

- Typed API additions in `src/services/tauri.ts`.
- `useLiveCapture`: listens for `session-event`, loads active session on mount, exposes session
  title/status/persisted counts/saving status for Live Transcript; AppStore refreshes sessions and
  storage info when a session finalizes.
- Live Transcript: session save strip in the capture card (title, status, duration, persisted
  segments/words, saving/persistence error) and a diagnostics row.
- History: server-side search/filter/sort/pagination list with status, counts, preview, open,
  export, delete, loading/error/empty states. Dedicated Transcript Viewer view (same page) with
  metadata, chronological segments, timestamps/word counts, search highlighting + next/prev scroll,
  copy segment/full transcript, copy feedback, export controls (TXT/SRT/VTT/JSON), delete, return.

### 6. Tests and validation

- Storage/migration/recovery/query/FTS/fallback tests; session manager tests (create, duplicate
  prevention, final persistence, partial exclusion, duplicate final, timestamps/words, rollback/FK,
  finalize, recovery, delete); export tests (TXT/SRT/VTT/JSON, timestamp boundaries, Unicode,
  destination exists); existing Phase 1–3 tests preserved.
- Live integration validation: run a real Chrome/PowerShell capture, stop, verify SQLite session +
  final segments + counts + words, History search, detail, exports (TXT/SRT/VTT/JSON), delete, and
  interrupted-session recovery on restart; release app UI screenshots under `validation/phase4/`.
- Deliverables: `docs/development/PHASE_4_REPORT.md`, `validation/phase4/README.md`; stop before Phase 5.

## Non-goals

Floating overlay, macOS, cloud sync, translation, LLM rewriting, diarization, manual transcript
editing, video playback. No audio recordings or model weights are committed/bundled.
