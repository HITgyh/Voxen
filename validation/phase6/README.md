# Validation Evidence — Phase 6 (Product Experience & Workflow Optimization)

Date: 2026-12-16
Machine: Windows 11 10.0.26300, Intel Core i5-13400F, 32 GB RAM, NVIDIA GeForce RTX 4060 Ti 8 GB
(driver 616.92, compute 8.9). Build: `src-tauri/target/release/voxen.exe` (`--no-bundle`).
Runtime: NeMo-Speech.cpp 0.3.1 CUDA + Nemotron Streaming EN 0.6B Q8_0, Silero VAD v5 ONNX,
WASAPI process loopback. Playback source for live tests: isolated Chrome profile playing
`validation/phase3/player_a.html` (LibriSpeech 1089-134691-0001.wav loop).

All artifacts are from the real release application driven through WebView2 DevTools Protocol
(DOM/state), native Windows UI interaction (mouse/keyboard/WM_CLOSE), PowerShell screen captures,
Win32 window/registry inspection, and direct SQLite inspection after exit. No result is simulated.
Detailed chronological observations are in `manual_checks_raw.log`.

## Raw artifacts

| File | Contents |
|---|---|
| `00-initial.png` | Release app after launch with Phase 6 dashboard/status; tray icon present in the Windows hidden-icons overflow. |
| `01-tray-overflow.png` | Windows notification-area overflow showing exactly one Voxen tray icon. |
| `03-tray-menu-tooltip.png` | Open Voxen tray context menu (Show Voxen / Show Floating Subtitles / Start Transcription / Settings… / Exit Voxen) with tooltip "Voxen — Idle". |
| `04-tray-overlay-shown.png` | Tray menu after toggling overlay: label changed to "Hide Floating Subtitles"; tooltip "Voxen — Idle · Subtitles visible"; floating window visible. |
| `05-capturing-overlay-tray.png` | Active capture started from global shortcut `Ctrl+Shift+R`: Live Transcript streaming Chrome, overlay showing live captions over desktop. |
| `06-main-hidden-overlay-continues.png` | Main window closed (hidden to tray) during active capture: only the floating overlay remains on the desktop and keeps receiving new captions. |
| `07-tray-capturing.png` | Tray menu/tooltip during capture: "Stop Transcription" and "Voxen — Capturing chrome · Subtitles visible". |
| `09-exit-confirm-active.png` | Tray "Exit Voxen" while recording: main window restored with the stop-and-finalize confirmation dialog. |
| `10-settings-general-startup.png` | Settings > General: Theme + Startup & background section with real HKCU Run status, executable path, and startup toggles. |
| `11-settings-vocabulary.png` | Settings > Vocabulary section (post-processing explanation, correction toggle, search/filter, import/export, add form). |
| `12-vocab-export-dialog.png` | Native Windows Save dialog opened by Vocabulary > Export CSV. |
| `14-settings-models.png` | Settings > Models (Model Manager): engine status, Nemotron installed/loaded/CUDA, SHA-256, license, verify/unload labels, Parakeet explicitly "Inference not implemented". |
| `15-live-vocab-correction.png` | Live overlay during capture with vocabulary canonicalization (`waiting` → `WAITING`) while raw ASR text remains unchanged on disk. |
| `16-viewer-metadata-tags.png` | Transcript Viewer after renaming the session, adding a description and user tags. |
| `17-viewer-edited-segment.png` | Transcript Viewer with an edited segment (Edited badge, Edit text, Restore original) and Display text vs Original ASR control. |
| `18-history-tag-model-filter.png` | History page showing renamed/tagged session and tag/model filter controls. |
| `19-settings-shortcuts.png` | Settings > Shortcuts with four configurable shortcut inputs, per-action Active status, defaults restore, and conflict/registration guidance. |
| `20-startup-minimized-overlay-restored.png` | Restart with start-minimized + restore-overlay enabled: main window minimized to taskbar, floating overlay explicitly restored, no recording started. |
| `21-settings-subtitles.png` | Sectioned Settings > Subtitles showing preserved overlay preview and controls (navigation also verified from the overlay's Settings button). |
| `22-exit-confirm-final.png` | Final active-session Exit Voxen confirmation ("Stop & finalize, then exit" / "Cancel exit"). |
| `vocab-export.csv` | Real CSV exported through the native dialog: header `term,category,enabled` and two entries. |
| `vocab-import.json` | JSON import fixture used for the real UI import test. |
| `export-display.txt` | TXT export from Transcript Viewer with Display text selected (contains edited sentence + corrected `WAITING`). |
| `export-original.txt` | TXT export from Transcript Viewer with Original ASR selected (raw lowercase `waiting`, original unedited segment). |
| `export-display.json` | JSON export from Display text mode; contains `text`, `rawText`, `correctedText`, `editedText`, `isEdited`, `textSource`, plus session description/tags. |
| `perf_before.json`, `perf_process_15s.txt`, `perf_after.json` | 15 s capture measurement with tray + global shortcuts active and overlay visible. |
| `pre_fix_runtime_reload_assert.log` | Native log from the crash found during validation (before the runtime-library caching fix). |
| `manual_checks_raw.log` | Full chronological observed values for every check below. |

## Reproducible quality checks

```powershell
powershell -ExecutionPolicy Bypass -File scripts/check.ps1

# Individual checks
npm run typecheck
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --lib
npm run tauri build -- --no-bundle
```

Observed after final changes: typecheck pass; production frontend build pass; `cargo fmt --check`
pass; clippy `-D warnings` pass; Rust tests **145 passed, 0 failed, 13 ignored** (all Phase 1–5
tests preserved, 22 new Phase 6 tests); release executable built; `scripts/check.ps1` printed
"All Phase 6 checks passed."

## Manual Windows test checklist (all observed)

1. **Tray icon & menu** — one Voxen tray icon in hidden-icons overflow; tooltip `Voxen — Idle`;
   menu Show Voxen / Show Floating Subtitles / Start Transcription / Settings… / Exit Voxen.
2. **Tray overlay toggle** — Show Floating Subtitles made overlay visible (`x=510,y=724,900×260`);
   menu label updated to Hide Floating Subtitles and tooltip to `Voxen — Idle · Subtitles visible`.
3. **Tray start failure** — with the saved Chrome PID no longer running, Start Transcription did
   not switch sources; it showed the main window on Live Transcript with the saved-source-unavailable
   message and left capture idle.
4. **Audio source restoration & confirmation** — a fresh Chrome PID 4032 was listed, explicitly
   selected and confirmed; `settings.audio.applicationId` updated; saved source now starts normally.
5. **Global shortcuts** — `Ctrl+Shift+R` started capture (Chrome, CUDA streaming); `Ctrl+Shift+O`
   hid/showed overlay; `Ctrl+Shift+P` paused/resumed follow-latest with notices; `Ctrl+Shift+V`
   restored a hidden main window. Rapid double press (120 ms) produced a single session (debounce +
   `MOD_NOREPEAT`).
6. **Main close hides to tray** — WM_CLOSE during capture hid main (`visible=False`); overlay stayed
   visible, capture stayed `capturing`, ASR stayed `streaming` on CUDA and kept emitting captions.
7. **Tray Start/Stop** — tray Stop finalized session `7285c391…` (completed, 9 segments, 138 words);
   tray Start created and ran a new capture from the confirmed source; shortcut Stop finalized it.
8. **Safe exit with active recording** — tray Exit Voxen restored hidden main and displayed the
   confirmation; Cancel kept capture running; final sidebar Exit + "Stop & finalize, then exit"
   finalized session `118a4600…` as completed (2 segments, 18 words) and exited cleanly. Exit with
   no active session exited immediately. After exit, `Ctrl+Shift+R` was free to register again.
9. **Start with Windows** — toggling on wrote `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Voxen`
   with the quoted current executable path and `matchesCurrentExecutable=true`; toggling off removed
   the value cleanly (`REG_ABSENT`) and persisted `false`.
10. **Startup behavior** — with Start minimized + Restore floating subtitles on launch saved,
    restarting started with main minimized (`IsIconic=True`), overlay visible, capture idle, no
    auto-recording; `Ctrl+Shift+V` restored main to the remembered outer bounds `120,80–1300,840`.
    Minimized/maximized window events no longer corrupt remembered geometry.
11. **Model Manager** — Nemotron listed installed/loaded/CUDA/inference supported; Parakeet listed
    not downloaded/inference not implemented. Verify SHA-256 returned valid. Removing the loaded
    model was rejected (`model_in_use`) and the UI disabled Remove… with explanation. Unload then
    Load through the UI succeeded after fixing the native reload crash. Parakeet download reached
    5% (36.0 MB / 680.9 MB) then Cancel stopped it, cleaned `.partial`, showed Cancelled +
    `download_cancelled` + Retry download; no Parakeet file remained.
12. **Vocabulary CRUD/filter/import/export** — UI added, edited, disabled, deleted (inline confirm),
    filtered by category/enabled; native Export CSV saved `vocab-export.csv`; native Import JSON
    reported `2 added, 0 updated, 1 unchanged/skipped (3 rows)` and merged by case-insensitive term.
13. **Live vocabulary correction + raw preservation** — term `WAITING` corrected the final live
    caption and overlay text; persisted row kept raw lowercase `waiting` and separate
    `corrected_text`; viewer showed corrected text/badge. Disabling the correction setting made
    the viewer show raw ASR without badges; re-enabling restored corrected text.
14. **Session workflow** — renamed session, added description, added/removed/re-added tags; tag and
    model filters worked (History refreshed immediately after edits). Segment edit stored separate
    `edited_text` (Edited badge), preserved raw/corrected text, 17 words and word timestamps;
    Restore original cleared the edit. Viewer toggled Original ASR vs Display text; TXT exports
    matched the selected version; JSON contained all versions; existing destination was never
    overwritten; JSON export included description/tags/raw/corrected/edited fields.
15. **Sectioned Settings** — all nine sections present and functional: General (theme/startup),
    Audio, Recognition, Models, Vocabulary, Subtitles, Shortcuts, Storage, About; overlay Settings
    button navigated main to Settings > Subtitles.
16. **Shortcut validation & registration failure** — duplicate draft produced a named conflict
    error without persisting; `Ctrl+Alt+Delete` was rejected as Windows-reserved; custom
    `Ctrl+Alt+K` saved, registered and actually started/stopped capture; when an external process
    held `Ctrl+Alt+K`, the UI/status reported "Not registered" with the Win32 error while the other
    three shortcuts stayed active and the app stayed alive; restoring defaults re-registered all four.

## Performance (`perf_*.json`, `perf_process_15s.txt`)

15 s active capture with tray refresh worker + four registered global shortcuts + overlay visible:

| Metric | Observed |
|---|---|
| Process tree entries | 8 (voxen.exe + WebView2 children) |
| CPU time / % of one core | 1.234 s / 8.23% |
| Working set | 1078.3 MB |
| Private memory | 6202.6 MB |
| Dropped frames | 0 |
| Ring backlog (end) / peak | 0 ms / 480 frames (~10 ms) |
| ASR queue dropped chunks | 0 |
| Capture→processing latency avg / max | 0.0066 ms / 1 ms |
| Packets processed in window | 1605 (360 → 1965) |
| Overlay visible | true |

Tray/shortcut handling introduced no capture backlog, dropped frames, ASR queue drops, or
measurable latency; tray work runs on its own refresh thread and shortcut dispatch runs on a
dedicated Win32 message-loop thread with capture start spawned off-thread.

## Bugs found and fixed during real validation

1. **Native reload crash (critical)** — unload model then load again aborted the process in
   `ucrtbase.dll` (`0xc0000409`) with `GGML_ASSERT(prev != ggml_uncaught_exception)` from
   ggml.cpp:22. Cause: dropping the last `Arc<NemoLibrary>` unloaded `nemo_speech_asr_c.dll`;
   reloading re-ran ggml static initialization. Fix: keep runtime DLLs mapped for process lifetime
   (`cached_library` in `src-tauri/src/asr/nemo.rs`) while still destroying the recognizer and
   freeing model/GPU memory on Unload. Verified load → unload → load repeatedly via backend and UI.
2. **Minimized window geometry overwrite** — minimizing the main window triggered Moved/Resized
   with Windows' `-32000,-32000` sentinel and a minimum size, corrupting remembered geometry.
   Fix: ignore main-window geometry events while minimized/maximized and reject the sentinel
   position. Verified minimized restart keeps saved geometry and restores correctly.
3. **History list stale after metadata edits** — returning from the viewer after rename/tags showed
   the old title and missing tag filter options. Fix: HistoryPage `onChanged` now refreshes the
   History query as well as the store. Verified after restart and in-place edits.

## NOT TESTED / limitations

- Native vocabulary biasing is unavailable: NeMo-Speech.cpp v0.3.1 exposes no documented
  hotword/biasing parameters in the integrated C ABI; vocabulary support is explicitly conservative
  post-processing (whole word/phrase, case-insensitive canonical spelling, no fuzzy/LLM rewriting).
  Corrected text is emitted on finalized live segments and stored separately; partial hypotheses
  remain raw ASR until finalized. Existing persisted rows are not retroactively re-corrected when
  vocabulary changes; manual editing/restore covers those.
- Automatic "Start with Windows" logon was not exercised by signing out/in; the registry value was
  verified directly, and both start-minimized and restore-overlay behaviors were verified on a real
  restart of the same executable.
- Only one physical monitor was present; multi-monitor/negative-coordinate geometry restoration is
  covered by unit tests over synthetic monitor rectangles plus the real off-screen/geometry checks.
- Parakeet TDT 0.6B v3 remains registered/downloadable but inference is not implemented and the UI
  states that explicitly; no full Parakeet download was performed (download reached 5% then was
  cancelled to validate cancel/cleanup/retry UI without downloading ~681 MB).
- Exclusive-fullscreen games can still cover always-on-top windows; overlay background blur is not
  implemented (Phase 5 documented limitation preserved).
- No installer bundle was built (`--no-bundle`); macOS, cloud sync, general-purpose LLM features,
  AI summaries, online/subtitle translation, speaker diarization and automatic video playback
  control are out of scope.
- Git condition: the workspace had no Git repository when Phase 6 began; during validation a local
  empty `.git` appeared (branch `master`, no commits, no remote). Phase 6 did not initialize,
  commit to, or push that repository. Model weights and recordings were not added to repository
  content; validation exports live under `validation/phase6/` and local sessions remain only in the
  developer machine's app data.
