# Phase 5 Report — Floating Subtitle Window & Live Caption Experience

Date: 2026-12-16
Machine: Windows 11 10.0.26300, Intel Core i5-13400F, 32 GB RAM, NVIDIA GeForce RTX 4060 Ti 8 GB
(driver 616.92). Stack: Tauri 2.13.1, React 19, TypeScript, Vite, Rust, existing Phase 1–4 ASR
(Nemotron Streaming EN 0.6B Q8_0 / NeMo-Speech.cpp 0.3.1 CUDA), WASAPI process loopback, Silero VAD
v5, SQLite persistence/history/export.

No Git repository exists in this workspace (`git status` reports no repository); nothing was
committed or pushed. Phase 6 was not started.

---

## 1. Result

Voxen now has an independent, native floating subtitle window that remains usable while the main
window is minimized and over other applications:

- Declarative second Tauri `WebviewWindow` (`label = "overlay"`, `overlay.html` React entry),
  created once at startup hidden and reused; closing it hides it rather than destroying it or
  stopping capture.
- Transparent, undecorated, skippable-taskbar, resizable always-on-top window with minimum
  360×96 (maximum 1600×600), its own hover toolbar, drag bar, keyboard-accessible controls and
  resize grip.
- Receives the same Rust-authoritative `transcript-event` / `capture-status` events as the main
  window over Tauri IPC (no second ASR pipeline, no extra persistence, no DB polling). Partial
  updates replace the provisional line, immutable finals remain stable, duplicates/late revisions
  are ignored, and a new session resets the view.
- Two display modes switchable at runtime and persisted:
  - **Live Captions** (default): previous confirmed sentence (when enabled and height permits),
    latest confirmed sentence, current partial hypothesis; adaptive line budget from window
    height/font size/line height prevents clipping the latest final text.
  - **Live Transcript**: up to `maxLines` recent confirmed sentences in chronological order plus
    the current partial line in a scrollable container with auto-scroll and follow-latest pause.
- Appearance and behavior settings are persisted in the existing `SubtitleSettings` schema
  (backward-compatible `serde(default)` extension, no DB migration) and apply immediately to the
  live overlay through `subtitle-settings` events.
- Optional click-through uses Tauri/Windows `set_ignore_cursor_events` (`WS_EX_TRANSPARENT`),
  is temporarily suspended while editing overlay settings, and is always restorable from the main
  window (persistent banner + Live controls).
- Main-window close/minimize behavior is safe: minimizing/hiding does not affect capture; closing
  the main window with an active session shows a confirmation (stop & finalize then exit, or
  cancel); closing without an active session exits cleanly; an explicit **Exit Voxen** action is
  present in the sidebar. No hidden background process is left running.

---

## 2. Window architecture & lifecycle

### Files

- `src-tauri/tauri.conf.json` — second window entry:
  `label: "overlay"`, `url: "overlay.html"`, `width: 900`, `height: 180`, `minWidth: 360`,
  `minHeight: 96`, `maxWidth: 1600`, `maxHeight: 600`, `transparent: true`,
  `decorations: false`, `alwaysOnTop: true`, `skipTaskbar: true`, `visible: false`,
  `focus: false`, `shadow: false`, `resizable: true`, `center: false`.
- `vite.config.ts` — multi-page build inputs `index.html` (main) and `overlay.html` (overlay);
  build output has separate `overlay.html` and entry bundle.
- `overlay.html`, `src/overlay/main.tsx`, `src/overlay/OverlayApp.tsx`,
  `src/overlay/useOverlayTranscript.ts`, `src/styles/phase5.css`.
- `src-tauri/capabilities/default.json` — includes both `main` and `overlay` windows with
  `core:default` plus only `core:window:allow-start-dragging` and
  `core:window:allow-start-resize-dragging` for the standard Tauri drag/resize handles. All
  privileged window operations (position, size, always-on-top, click-through, show/hide, exit) go
  through typed Rust commands, not broad JS window permissions.
- `src-tauri/src/overlay/mod.rs` — `OverlayManager`, monitor/position resolution, patch/settings
  helpers, geometry debounce worker, event emission, exit helper, pure `OverlayDisplayState`
  (test/reference reducer), and unit tests.
- `src-tauri/src/commands/overlay.rs` — Tauri commands listed below.

### Lifecycle

1. `AppState` is initialized (Phase 1–4 modules unchanged); then `OverlayManager::new(app)` looks up
   the existing `overlay` window from config (`get_webview_window("overlay")`), sets skip-taskbar,
   resolves/apply persisted settings, keeps the window hidden, and starts one geometry debounce
   worker.
2. Show/hide is controlled by `show_overlay` / `hide_overlay` (and the overlay toolbar). Hiding
   keeps the window and its React listeners alive, so it immediately shows current captions when
   reopened; the window is never duplicated (`get_webview_window` reused).
3. Overlay `CloseRequested` is intercepted in the builder's `on_window_event` handler:
   `api.prevent_close()` then `OverlayManager::hide()`. Capture/ASR/persistence continue;
   verified by sending `WM_CLOSE` to the overlay HWND (window hidden, capture still saving).
4. `Moved` / `Resized` events on the overlay update in-memory geometry and send a coalesced
   `GeometryUpdate` to the dedicated `voxen-overlay-geometry` worker; after 300 ms of quiet it
   writes logical width/height and physical `overlay_x`/`overlay_y` into `SubtitleSettings` via
   `AppState::modify_settings` (settings lock + atomic settings file write) and broadcasts
   `subtitle-settings`/`overlay-state`. Rapid drag/resize events do not cause a write per event.
   Applying settings from Rust sets the runtime state before native calls and ignores
   self-generated matching events, avoiding feedback loops.
5. On app exit all windows close with the process; `OverlayManager::drop` drops the geometry sender
   and joins its worker (the worker flushes any pending geometry before exiting).

### Commands

`get_overlay_state`, `show_overlay`, `hide_overlay`, `update_overlay_preferences(patch)`,
`set_overlay_editing(editing)`, `reset_overlay_position`, `show_main_window`,
`open_overlay_settings`, `request_exit`, `exit_application(stop_session)`.

Events emitted through Tauri broadcast: `subtitle-settings` (full `SubtitleSettings`),
`overlay-state` (`visible`, saved/effective click-through, `editing`, `alwaysOnTop`,
`displayMode`, width/height/x/y), `navigate-page` ("settings" when opened from the overlay),
`exit-requested` (`{ activeSession: true }`).

---

## 3. Event synchronization & transcript rendering

- The overlay listens to the same Tauri events emitted by the existing Rust pipeline:
  `transcript-event`, `capture-status`, `subtitle-settings`, `overlay-state`. The main window
  continues to receive the same events. There is no second ASR pipeline, no separate capture, no
  WebSocket, and no database polling.
- `useOverlayTranscript` applies events with reducer semantics mirroring the pure Rust-tested
  `OverlayDisplayState`:
  - Session id change clears finals/partial/seq.
  - Stale `seq` events are ignored; partial updates require a newer `revision` for the same
    segment; stale revisions are ignored.
  - Final events reuse the partial's `segment_id` in `TranscriptSession`; the final replaces the
    provisional line and is immutable. Duplicate finals (same `segment_id`) are ignored; late
    partials for a confirmed segment are ignored.
  - Finals are sorted by `segment_index` and bounded to 64 recent events for overlay display;
    persistence continues to be handled exclusively by the existing Phase 4 persistence worker.
- Rust remains authoritative for segment ids, ordering, revisions, global timestamps, and storage.
  The overlay never re-times or persists events.
- Rendering modes:
  - **Live Captions**: computes `lineBudget = min(maxLines, floor(usableHeight / (fontSize *
    lineHeight)))` using the effective logical window size minus padding and drag-bar space.
    Previous sentence is shown only when enabled and the budget is ≥5 lines (single-line ellipsis),
    latest final and partial each receive adaptive line clamps so final words are not clipped at
    default 900×260, font 30, maxLines 5. With fewer lines available (e.g. user resized smaller),
    the latest final gets priority. Vertical alignment from settings controls block placement.
  - **Live Transcript**: renders the newest `maxLines` finals chronologically plus partial in a
    scrollable container; auto-scrolls to the bottom when `autoScroll` and `followLatest` are on.
  - `followLatest=false` freezes a snapshot of the currently displayed finals/partial and shows a
    subtle "Paused" badge until re-enabled; events continue to be received but the display does not
    jump.
- No fake data: when idle with no transcript the overlay shows "Start live transcription in Voxen"
  (or "Listening for speech…"/capture error state from real `capture-status`).

---

## 4. Subtitle appearance settings

Extended `SubtitleSettings` in `src-tauri/src/settings/mod.rs` using backward-compatible
`#[serde(default)]` fields; no database migration and existing Phase 1–4 settings JSON loads with
defaults. Sanitization clamps every new numeric/color value; `CURRENT_SETTINGS_VERSION` remains 1.

Existing fields kept: fontFamily, fontSize, fontColor, backgroundColor, backgroundOpacity,
windowOpacity, width, height, clickThrough.

Added:

| Group | Fields (defaults) |
|---|---|
| Typography | `fontWeight` 600 (100–900), `textAlign` `center` (`left/center/right`), `lineHeight` 1.35 (0.9–2.5) |
| Background/layout | `padding` 16 (0–64), `borderRadius` 16 (0–48), `verticalAlign` `bottom` (`top/center/bottom`), `maxLines` 5 (1–12); `width` 900, `height` 260 (sanitize 240–1600 / 64–600; native overlay enforces 360×96 minimum and 1600×600 maximum) |
| Behavior | `displayMode` `captions` (`captions/transcript`), `showPrevious` true, `alwaysOnTop` true, `autoScroll` true, `followLatest` true, `clickThrough` false |
| Geometry | `overlayX`, `overlayY` physical screen coordinates (nullable) |

- **Immediate application**: `save_settings`/`reset_settings` call
  `overlay::notify_settings_changed(&app, &saved)`, which applies window properties (size,
  always-on-top, click-through) and emits `subtitle-settings`; the overlay updates inline styles
  immediately. Quick controls on Live Transcript and the overlay toolbar call
  `update_overlay_preferences(patch)`, which serializes via `AppState::modify_settings`, applies,
  and broadcasts. Verified live: font 30→38, weight 600→500, alignment center→left, line height
  1.35→1.45, background opacity 0.72→0.42, window opacity 1→0.9, padding 16→22, radius 16→24,
  maxLines 4→6 applied to overlay DOM instantly and survived restart.
- **Preview**: Settings page preview uses the same shared `overlaySurfaceStyle` /
  `overlayTextStyle` / `verticalJustify` helpers as the actual overlay, shows previous/latest/
  partial samples in the selected mode, and displays effective window size.
- **Background blur**: intentionally not implemented. Transparent WebView2 windows do not reliably
  composite Windows desktop backdrop blur; the Settings page states this instead of faking it.
  Background color/opacity and whole-window opacity are fully supported.

---

## 5. Click-through & interaction

- Implementation: Tauri `WebviewWindow::set_ignore_cursor_events(bool)` (documented API; on Windows
  adds/removes `WS_EX_TRANSPARENT`). Verified with `GetWindowLongPtr(GWL_EXSTYLE)`:
  - click-through active: `0xC0138` (`WS_EX_TRANSPARENT` present, `WS_EX_TOPMOST` present)
  - restored: `0x40118` (no `WS_EX_TRANSPARENT`, topmost present)
- Reliability:
  - Enabling click-through from the overlay toolbar immediately persists `clickThrough=true`,
    removes the toolbar/resize handle and shows a subtle "Click-through · restore in Voxen" badge.
  - The main window always shows a persistent banner on every page while `clickThrough` is true:
    "Overlay click-through is ON…" with a **Restore overlay interaction** button. The Live
    Transcript overlay card also has a dedicated toggle/restore button.
  - While the Settings page is open, the page calls `set_overlay_editing(true)` on mount
    (cleanup sets false on leave). `effective_click_through = saved && !editing`, so the overlay is
    temporarily interactive while editing overlay settings; leaving Settings re-applies saved
    click-through. `overlay-state` reports both saved and effective values; main UI shows
    "On (suspended while editing)".
- Dragging/resizing: dedicated transparent 18 px top drag bar uses Tauri's standard
  `data-tauri-drag-region` (`core:window:allow-start-dragging`); the bottom-right resize handle
  (keyboard accessible `role=button`, Enter/Space) calls Tauri JS
  `getCurrentWindow().startResizeDragging("SouthEast")` (`core:window:allow-start-resize-dragging`).
  The surface itself is not a drag region, preventing drag/resize gesture conflicts. Verified real
  mouse drag moved window (510,724 → 310,622) and resize grew to 1008×346 with position unchanged.
- Overlay toolbar is hover/focus-revealed (opacity/pointer-events, not display:none so keyboard
  focus reveals it): mode toggle, previous toggle, auto-scroll (transcript), follow, always-on-top,
  click-through, open main window, open overlay settings (restores main + navigates to Settings),
  hide. Reduced-motion CSS disables caret/toolbar transitions; focus-visible outlines are present.
- Window focus: showing overlay uses `show()` without calling `set_focus()`, so opening it does not
  steal focus from the video/application; the user clicks it when interacting. Main taskbar entry
  remains; overlay is `skip_taskbar`.

---

## 6. Position persistence & multi-monitor

- Persisted `overlayX`/`overlayY` are physical pixels from Tauri `Moved` events and logical
  width/height restored with `LogicalSize`, avoiding primary-monitor-origin assumptions.
- `resolve_overlay_position(saved, physical_w, physical_h, monitors)` is pure and unit-tested:
  - Saved position is accepted only if the window overlaps some current monitor by at least
    `min(window_w, 120) × min(window_h, 48)` physical px (so a mostly off-screen/stale position is
    rejected).
  - Otherwise it resets to the primary monitor's **work area** (falling back to the first monitor
    if no primary is flagged), horizontally centered and 48 px above the work-area bottom, with
    coordinate clamping for windows larger than the monitor. Handles negative monitor origins.
  - With no monitors available returns `(100, 100)` deterministically.
- `reset_overlay_position` command computes the default and persists it immediately; main Settings
  and Live page expose **Reset position** buttons.
- If a persisted position is off all screens or missing at startup, `OverlayManager` resolves a
  safe default and now persists the resolved coordinates back to settings. Verified: saved
  `overlayX=99999, overlayY=99999` on launch resolved to primary work-area default `456,638`
  (1008×346) and settings.json was updated to `456,638`.
- Hardware has one monitor only; multi-monitor geometry (including negative-origin secondary
  displays), disconnected-monitor fallback and primary fallback are covered by Rust unit tests;
  simulated off-screen persisted coordinates covered the end-to-end fallback path.

---

## 7. Main window behavior, background operation & exit

- Minimizing or hiding the main window does not stop capture/ASR/VAD/persistence (capture runs in
  its own threads independent of window visibility; overlay updates from Tauri events). Verified by
  minimizing main via Win32 `ShowWindow(SW_MINIMIZE)` while Chrome played and observing overlay
  captions continue updating.
- Closing the overlay never stops capture (WM_CLOSE intercepted → hidden).
- Main window close (`CloseRequested`) and the sidebar **Exit Voxen** action both route through
  `overlay::request_exit(&app)`:
  - Active capture/session → `api.prevent_close()`, emit `exit-requested` to main; AppShell shows
    an accessible `role="alertdialog"` asking: **Stop & finalize, then exit** or **Cancel exit**.
    Cancel leaves capture running. Confirm calls `exit_application(true)` which stops capture,
    waits up to 10 s for the supervisor to flush/finalize the session (SQLite `Completed` with
    captured segments/words), then calls `app.exit(0)`. On timeout the app stays running with a
    clear error so the session is not lost.
  - No active session → `app.exit(0)` immediately (no lingering hidden background process).
- Verified: during recording, main-window WM_CLOSE was intercepted and dialog appeared; Cancel
  kept capture active; "Stop & finalize, then exit" finalized
  `chrome — 2026-12-16 00:14` (completed, 33 segments, 560 words, 180,640 ms) and exited; Exit with
  no active session exited immediately.
- No tray icon was added (optional); the taskbar entry and overlay "Voxen" button restore the main
  window; the explicit Exit action is always available in the sidebar.

---

## 8. Performance

`validation/phase5/performance_raw.txt` — same active Chrome capture session, 15 s measurement
windows, process tree = voxen.exe + its msedgewebview2 child processes (the overlay window exists
hidden in both conditions):

| Metric (15 s) | Overlay hidden | Overlay visible (Live Transcript updating) |
|---|---|---|
| Process tree entries | 8 | 8 |
| CPU time / % of one core | 4.344 s / 28.96% | 4.078 s / 27.19% |
| Working set | 1106.8 MB | 1111.9 MB (+5.1 MB) |
| Dropped frames | 0 | 0 |
| Ring backlog after / peak | 0 ms / 960 frames (~20 ms) | 0 ms / 960 frames (~20 ms) |
| Capture→processing latency avg / max | 0.020 ms / 3 ms | 0.020 ms / 3 ms |
| Packets processed | 1587 | 1580 |
| Processed duration delta | 15,872 ms | 15,776 ms |

No audio backlog or dropped frames; capture latency unchanged; CPU delta within noise; working set
+5.1 MB. Overlay updates only on transcript/capture events (~6 Hz during speech) with a single
React reducer, no polling, no animations except the caret, and transparent WebView surface kept at
the user-selected size. WebView2 processes for the hidden overlay exist in both configurations
because the window is created once hidden; the measured delta reflects rendering/updating the
visible overlay.

---

## 9. Tests and quality gates

Commands run on 2026-12-16:

- `npm run typecheck` — pass
- `npm run build` — pass (multi-page build emits `dist/index.html`, `dist/overlay.html`)
- `cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check` — pass
- `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` — pass
- `cargo test --lib` — **123 passed, 0 failed, 13 ignored**
- `scripts/check.ps1` — all Phase 5 checks passed
- `npm run tauri build -- --no-bundle` — release executable built at
  `src-tauri/target/release/voxen.exe`

New Phase 5 unit tests:

- Settings: new subtitle defaults, sanitization clamps, legacy Phase 1–4 JSON missing new fields
  loads with defaults and retains `overlayX/Y` negative coordinates, behavior fields round-trip.
- Overlay geometry: valid saved position on negative-origin secondary monitor preserved;
  disconnected monitor resets to primary work area; mostly off-screen rejected; sufficient partial
  overlap preserved; no primary falls back to first monitor; oversized window clamps; no monitors
  returns deterministic fallback.
- Window policy: effective size enforces 360×96 minimum and 1600×600 maximum; click-through
  effective state is false while editing; patch application updates only specified fields and
  sanitizes; overlay state/patch serialization camelCase.
- Transcript display reducer: partial revision updates/stale revisions ignored, final replaces
  partial and remains stable, duplicate final/late partial ignored, new session resets, recent
  finals bounded, captions previous/latest/partial selection, transcript mode limit/reset.

Phase 1–4 tests remain passing (including persistence/recovery/history/export and hardware tests
ignored by default).

---

## 10. Real UI validation evidence (`validation/phase5/`)

- `00-live-overlay-controls.png`, `06-live-overlay-controls.png` — Live Transcript overlay control
  card (status, display mode, always-on-top, click-through, position/size, show/hide, mode switch,
  reset position, quick font size/window opacity controls).
- `01-overlay-main-minimized.png` — transparent, rounded, always-on-top overlay over the desktop
  with main window minimized; previous/latest/partial captions readable without clipping.
- `02-settings-overlay.png` — Settings overlay preview + new typography/background/layout/behavior
  controls.
- `03-overlay-restyled.png` — restyled overlay (`font 38`, left aligned, opacity/background/padding/
  radius changed) applied immediately from Settings while main is minimized.
- `04-overlay-transcript.png` — Live Transcript mode showing recent confirmed sentences chronologically
  with scrollbar and partial caret.
- `05-clickthrough-banner.png` — main window banner while click-through is active with restore
  control.
- `07-exit-confirm.png` — exit confirmation dialog while recording.
- `performance_raw.txt`, `manual_checks_raw.log` — raw measurements and observed checks.
- `README.md` — full checklist, reproducible commands, results and limitations.

---

## 11. Known limitations

- **Exclusive fullscreen**: `alwaysOnTop` uses normal Windows topmost semantics; exclusive-mode
  fullscreen games/DirectX exclusive apps can cover all topmost windows. Voxen does not use
  undocumented fullscreen-bypass APIs. Windowed/borderless fullscreen videos work normally with
  always-on-top.
- **Background blur**: not implemented because transparent WebView2 + Windows desktop backdrop
  blur is not reliably supported/composited across Windows versions; documented in Settings and UI.
- **Multi-monitor hardware**: the validation machine had one physical monitor; multi-monitor and
  disconnected-monitor logic is covered by unit tests using actual monitor rectangles and by
  simulated out-of-bounds persisted coordinates. Hot-plug monitor disconnect while running relies
  on Windows moving/clamping the window; Tauri's window events update persisted coordinates; a
  restart with stale coordinates falls back to the primary work area.
- **Click-through accessibility**: while click-through is active, the overlay intentionally
  ignores mouse events, so it cannot be restored from the overlay itself; the main Voxen window
  always displays click-through status and a restore button (and temporarily disables it while
  overlay settings are being edited).
- **No tray icon**: not added; main window taskbar entry and overlay "Voxen" button are used.
  Closing the main window while a session is active never hides the process silently — it requires
  confirm/cancel.
- **Overlay scope**: browser-level capture still covers the selected process tree (all audio from
  that browser process tree, not a single tab), unchanged from Phase 3.
- **NSIS installer** was not built (`--no-bundle`); macOS overlay/audio are out of scope and not
  implemented.
- No model weights or audio recordings are committed; overlay displays transcript text only.
