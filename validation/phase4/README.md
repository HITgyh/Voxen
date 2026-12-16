# Validation Evidence — Phase 4 (Transcript Persistence, History & Export)

Date: 2026-12-15
Machine: Windows 11 10.0.26300, Intel Core i5-13400F, 32 GB RAM, NVIDIA GeForce RTX 4060 Ti 8 GB,
driver 616.92. Bundled SQLite with FTS5 (verified at runtime), NeMo-Speech.cpp v0.3.1 CUDA +
Nemotron Streaming EN 0.6B Q8_0, Silero VAD v5 ONNX + ONNX Runtime 1.28.2.

All results below were produced on the real machine with the release executable / release test
binary. No transcript or metric is simulated.

## Raw artifacts

| File | Contents |
|---|---|
| `01-history-empty.png` | History initial state after v1→v2 migration: empty library, search index shown as SQLite FTS5. |
| `02-live-persisting.png` | Live capture in progress: recording session title `chrome — 2026-12-15 23:43`, `Recording · saving`, recording duration, persisted segment/word counts, saving status. |
| `03-live-finalized.png` | After Stop capture: `Completed & saved`, finalized duration 0:11, 3 persisted segments / 37 persisted words. |
| `04-history-list.png` | History library listing the real completed session (title, chrome PID 35852, recorded date/time, Completed status, duration 0:12, 37 words, 3 segments, preview). |
| `05-viewer.png` | Transcript viewer: metadata (source/PID/executable/model/engine/start/end/duration/segments/words/session id) and chronological segments with timestamps and word counts. |
| `06-viewer-search.png` | Viewer search `wait`: 1 / 4 matches, 4 highlighted occurrences, active segment selected/scrolled. |
| `07-history-search.png` | History title/content search `full hour` matching the persisted transcript. |
| `08-history-no-match.png` | Empty filter state (`No sessions match your filters`). |
| `09-history-with-interrupted.png` | After force-killing Voxen during a second recording and relaunching: recovered session shown as `Interrupted` with 2 segments / 34 words preserved beside the completed session. |
| `10-viewer-interrupted.png` | Interrupted session opened in viewer: preserved committed segments, Interrupted pill. |
| `11-delete-confirm.png` | Inline delete confirmation in viewer. |
| `12-history-after-delete.png` | After deleting the interrupted session: 1 session remains, summary counts updated. |
| `13-viewer-copied.png` | Copy transcript feedback (clipboard verified via `Get-Clipboard`; individual segment copy verified too). |
| `14-dashboard.png` | Dashboard after Phase 4 (4 of 5 roadmap complete, refreshed session/storage metadata). |
| `export-ui.txt` | TXT exported from the viewer through the native Save dialog (626 bytes; metadata + timestamps + original text). |
| `export-ui.srt` | SRT exported from the viewer through the native Save dialog (267 bytes; 3 cues with `HH:MM:SS,mmm`). |
| `export-ui.vtt` | VTT exported from the viewer through the native Save dialog (275 bytes; `WEBVTT` + dot-millisecond cues). |
| `export-ui.json` | JSON exported from the viewer through the native Save dialog (9,348 bytes; session metadata, segments, 37 words with timestamps/confidence). |
| `live_persistence_raw.log` | Release hardware test: PowerShell WAV player → process loopback → VAD → Nemotron → SessionManager → SQLite; Completed session, 1 segment / 7 words, 14 partial events excluded, FTS5 search, all export renderers, session events, dropped frames 0. |
| `live_exit_failed_raw.log` | Release hardware test: target process killed mid-recording → capture Error `target_process_exited`, DB session `Failed` with 1 flushed final segment / 7 words, ended_at set, model still loaded, dropped frames 0. |

## Reproducible checks

```powershell
# Full quality gate (typecheck, frontend build, fmt, clippy -D warnings, Rust tests)
powershell -ExecutionPolicy Bypass -File scripts/check.ps1

# Individual checks
npm run typecheck
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --lib
npm run tauri build -- --no-bundle

# Release hardware persistence tests (self-launching PowerShell WAV player; run sequentially)
cargo test --release --manifest-path src-tauri/Cargo.toml --lib `
  audio::live::tests::real_live_capture_persists_final_segments_for_history_and_export -- --ignored --nocapture
cargo test --release --manifest-path src-tauri/Cargo.toml --lib `
  audio::live::tests::real_live_capture_target_exit_finalizes_session_failed_and_preserves_segments -- --ignored --nocapture
```

## Observed results

### Automated tests

- `cargo test --lib`: **115 passed, 0 failed, 13 ignored** (Phase 1–3 tests preserved).
- Long-session storage test: 1,500 final segments / 3,000 words inserted in **1,188 ms** (debug, one
  transaction per final event); FTS5 search **1 ms**; detail and SRT ordering verified.
- Migration test: synthetic v1 database upgraded to v2 preserving legacy session/segment/word rows
  and making them searchable; real app database migrated from schema version 1 to versions 1+2.
- FTS5 fallback test: content search with FTS disabled uses escaped LIKE and handles literal `%`
  and `_`; transaction rollback via injected trigger failure leaves zero partial segment/word rows.

### Real desktop UI flow (release app, WebView2 DevTools driven)

1. Existing app DB at schema v1 migrated to v2 on launch; History showed 0 sessions and
   `SQLite FTS5` search index.
2. Chrome (PID 35852) playing `validation/phase3/player_a.html`; selected + confirmed on Live
   Transcript; Start listening. During capture the session strip showed title, recording status,
   duration 0:08, 1 persisted segment / 10 words, "Saving confirmed segments automatically…".
3. Stop capture: session finalized `Completed & saved`, 3 persisted segments / 37 words; History
   listed the session with metadata and preview.
4. Viewer opened the session: 3 chronological segments `#1 0:00.5–0:02.9 (10 words)`,
   `#2 0:04.2–0:08.3 (17 words)`, `#3 0:09.7–0:11.7 (10 words)`; metadata shows PID 35852, Chrome
   executable, Nemotron model, nemo-speech engine, session ID.
5. In-transcript search `wait` showed `1 / 4`, 4 `<mark>` highlights and scrolled to the containing
   segment; History search `full hour` matched via FTS5; unmatched search showed the filtered empty
   state and Clear filters restored the list.
6. Copy transcript and Copy segment used the Rust Win32 clipboard command; notices appeared and
   `Get-Clipboard -Raw` returned the complete transcript / first segment text.
7. Viewer exports through the native Save dialog produced:
   - TXT: 626 bytes — metadata header, UTC start/end, `Duration: 00:00:12.553`, 3 timed segments.
   - SRT: 267 bytes — cues `00:00:00,480 --> 00:00:02,880`, `00:00:04,160 --> 00:00:08,320`,
     `00:00:09,664 --> 00:00:11,664`.
   - VTT: 275 bytes — `WEBVTT` header and dot-millisecond cues.
   - JSON: 9,348 bytes — `schemaVersion: 1`, session metadata, 3 segments, 37 words with
     `startMs`/`endMs`/`confidence`.
   (TXT/SRT were saved to the default Documents folder; VTT/JSON were saved into this validation
   folder; all four were copied here as `export-ui.*`.)
8. Crash recovery: started a second live recording; waited until Live UI showed 1 persisted segment
   / 17 words (DB showed 2 segments / 34 words at kill time after another final); force-killed the
   Voxen process (PID 40080) without stopping. SQLite still showed status `recording` before
   restart. Relaunched the release app: startup recovery changed it to `interrupted` with
   `ended_at` set, duration 12,914 ms, 2 segments / 34 words preserved; History showed
   `Interrupted` and the viewer displayed the preserved segments.
9. Deleted the interrupted session through the viewer (Delete → Confirm delete): returned to
   History with 1 completed session; storage summary dropped to 1 session / 3 segments; SQLite
   retained only the completed session with 3 segments and 37 words.

### Release hardware logs

- `live_persistence_raw.log`: Completed session, duration 5,763 ms, 1 segment / 7 words, 14
  partial events never persisted, persisted text/timestamps/words matched finals, FTS5 search
  returned the session, TXT/SRT/VTT/JSON renderers and session events verified, dropped frames 0.
- `live_exit_failed_raw.log`: capture state Error / `target_process_exited`; DB session status
  `Failed`, 1 flushed final segment / 7 words, duration 5,607 ms, dropped frames 0.

## NOT TESTED / limitations

- Multi-hour real recording sessions and large WAL growth were not run; the 1,500-segment
  synthetic session and 12.5 s live session were exercised. WAL autocheckpoint=1000 and passive
  checkpoint on finalize are enabled.
- FTS5 content search matches token prefixes (Unicode61 tokenizer); mid-word substrings are not
  matched by FTS (fallback LIKE is used only when FTS is unavailable or the query has no
  alphanumeric tokens). Title search is always LIKE substring.
- TXT metadata/timestamp options are implemented in the backend and tested; the viewer exports TXT
  with both enabled.
- Existing-destination refusal (`export_destination_exists`) is unit-tested with real temporary
  files; the UI dialog's overwrite-prompt path itself was not deliberately invoked because the app
  refuses to overwrite.
- Session title renaming and manual transcript editing are out of scope and not implemented.
- Phase 2 WAV test harness events are intentionally not saved to the library.
- NSIS installer bundle was not built (`--no-bundle`); no model weights or audio recordings are
  committed. A single completed validation session remains in the local app data database for
  inspection and can be deleted from History.
