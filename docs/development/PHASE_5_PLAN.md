# Phase 5 Implementation Plan — Floating Subtitle Window & Live Caption Experience

## Audit summary

- No Git repository exists in this workspace (`git status` fatal); no commit/push will be made.
- Tauri 2.13.1 desktop app with one `main` window declared in `src-tauri/tauri.conf.json`, single
  Vite React entry (`index.html` / `src/main.tsx`), capability `default.json` for `main` with
  `core:default`.
- `SubtitleSettings` already exists in `src-tauri/src/settings/mod.rs`
  (fontFamily/fontSize/fontColor/backgroundColor/backgroundOpacity/windowOpacity/width/height/
  clickThrough + sanitize) and is persisted in `settings.json`; Settings page has a basic preview
  and style controls. `save_settings`/`reset_settings` update `AppState.settings`.
- Live Transcript receives Rust-authoritative `transcript-event` (segmentId/revision/seq/isFinal/
  timestamps), `capture-status`, `session-event`; Transcript persistence/history/export are
  completed Phase 4 modules and must not be changed.
- Main window is created by config; there is no window-close interception, exit confirmation,
  overlay window, or background behavior yet. `AppInfo.phase` still reads Phase 3.
- Tauri 2 window APIs confirmed available: `WebviewWindow::{show, hide, set_always_on_top,
  set_ignore_cursor_events, set_position, set_size, outer_position, outer_size, scale_factor,
  available_monitors, primary_monitor, start_resize_dragging, unminimize, set_focus}` and
  `tauri::WindowEvent::{Moved, Resized, CloseRequested}`. Monitor geometry exposes position,
  size, work area and scale factor.

## Design

### 1. Independent overlay window

- Add a second declarative window in `tauri.conf.json`:
  `label: "overlay"`, `url: "overlay.html"`, `visible: false`, `decorations: false`,
  `transparent: true`, `alwaysOnTop: true`, `skipTaskbar: true`, `focus: false`, `shadow: false`,
  `resizable: true`, `minWidth: 360`, `minHeight: 96`, width/height initial 900×180.
- Vite multi-page build: `index.html` (main) + `overlay.html` → `src/overlay/main.tsx` mounting
  `OverlayApp`. Capability `default.json` includes both `main` and `overlay` windows with
  `core:default` plus only needed window permissions (`allow-start-dragging` if using
  `data-tauri-drag-region`); all privileged overlay actions go through typed Rust commands.
- The window is declared once by config; Rust `OverlayManager` looks it up by label
  (`app.get_webview_window("overlay")`), never builds duplicates. Closing the overlay is
  intercepted (`CloseRequested` → hide), so capture/ASR continue.

### 2. Overlay manager & window lifecycle (`src-tauri/src/overlay/`)

- `OverlayManager` managed in Tauri setup with an `AppHandle`, settings access (`AppState`), and
  cached runtime state (visible, editing, effective click-through, geometry).
- `initialize`: read persisted subtitle settings, resolve position against actual monitors
  (pure `resolve_overlay_position` function), apply size/position/always-on-top/click-through,
  keep hidden on startup.
- Commands (Rust validation + state updates + events):
  - `get_overlay_state`, `show_overlay`, `hide_overlay`, `toggle_overlay`,
    `reset_overlay_position`, `show_main_window`, `open_overlay_settings`,
    `overlay_start_drag`, `overlay_start_resize(direction)`.
  - `update_overlay_preferences(patch)` for display mode / behavior / typography / quick
    appearance toggles from overlay and Live page; persists via `AppState` settings lock and
    applies immediately.
  - `set_overlay_click_through(enabled)` and `set_overlay_editing(editing)` (temporarily
    disables click-through while Settings page is open).
  - `exit_application(stop_session)` — safe explicit exit; if a session is active when the
    main window is closed, backend prevents close and emits `exit-requested` to the main window;
    frontend confirmation stops/finalizes the session and exits, or cancels. Without an active
    session, closing main exits cleanly.
- Events emitted to all windows: `"subtitle-settings"` (full persisted settings after change),
  `"overlay-state"` (visible, click-through, effective click-through, editing, geometry,
  display mode, always-on-top), `"navigate-page"` (overlay "settings" opens main Settings).
- Geometry persistence: overlay `Moved`/`Resized` events update in-memory state and go through a
  debounced (≈300 ms) worker that writes `overlayX`/`overlayY` (physical) and logical
  width/height into `SubtitleSettings` using the shared settings lock/store. Applying settings
  from Rust guards against feedback loops by comparing values before persisting.
- Click-through: Tauri `set_ignore_cursor_events(bool)` (Windows WS_EX_TRANSPARENT path). Saved
  `clickThrough` in settings; main window always exposes an obvious toggle/status ("Click-through
  ON — restore interaction") so the overlay cannot become inaccessible. Settings page sets
  `editing=true` temporarily disabling click-through while editing overlay controls; leaving
  restores it.
- Multi-monitor: pure `resolve_overlay_position(saved, window_px, monitors, primary)` uses
  actual monitor rectangles (including negative origins), validates a saved position has enough
  visible intersection with any current monitor, otherwise resets to the primary monitor's
  work-area bottom-center/center. `reset_overlay_position` command re-applies default.
  Disconnected monitors therefore fall back safely.

### 3. Settings extension (backward-compatible, no DB migration)

Extend `SubtitleSettings` with `serde(default)` fields and sanitize clamps:

- Typography: `font_weight` (100–900, default 600), `text_align` (`left|center|right`, default
  center), `line_height` (0.9–2.5, default 1.35).
- Background/layout: `padding` (0–64, default 16), `border_radius` (0–48, default 16),
  `vertical_align` (`top|center|bottom`, default bottom for captions), `max_lines` (1–12,
  default 4).
- Behavior: `display_mode` (`captions|transcript`, default captions), `show_previous` (bool,
  default true), `always_on_top` (bool, default true), `auto_scroll` (bool, default true),
  `follow_latest` (bool, default true), `content_h_align`/horizontal alignment reuse
  `text_align` + block alignment maybe `content_align`? Use `text_align` for horizontal text and
  vertical_align for vertical placement; `padding`, `border_radius`, `max_lines`.
- Geometry: `overlay_x: Option<i32>`, `overlay_y: Option<i32>` physical screen coordinates.
- Keep existing fields and width/height sanitize ranges (min applied at window level 360×96).
- Optional background blur: not implemented because transparent WebView2 does not reliably
  composite desktop backdrop blur; documented as a limitation rather than faking it.

### 4. Overlay frontend (`src/overlay/`, `src/styles/phase5.css`)

- `useOverlayTranscript` listens to `"transcript-event"`, `"capture-status"`, `"session-event"`
  via Tauri events; keeps latest finals/partial using Rust segment IDs/revisions (dedupe by
  segmentId/revision, no timestamp/state recomputation), bounded recent finals list; resets on
  new session; no database polling/persistence.
- `OverlayApp`:
  - Live Captions mode: previous confirmed (optional), latest confirmed, current partial; line
    clamping via `maxLines`.
  - Live Transcript mode: recent confirmed sentences chronological + partial in scrollable
    container; auto-scroll when enabled.
  - `followLatest=false` freezes the displayed snapshot with a subtle "Paused" indicator until
    re-enabled.
  - Applies all appearance settings inline (font family/size/weight/color/alignment/line-height,
    rgba background from color+opacity, window CSS opacity, padding, radius, vertical alignment,
    max lines, transparent body).
  - Hover-only subtle toolbar (keyboard accessible, focus-visible, reduced-motion respected):
    drag handle (`data-tauri-drag-region`), mode toggle, previous/auto-scroll/follow toggles,
    click-through toggle, open main app, open overlay settings, hide overlay, resize grip
    (bottom-right, calls Rust start_resize_dragging).
  - Status placeholder when no live transcript ("Waiting for speech…" / "Start live
    transcription in Voxen").
  - Listen for `"subtitle-settings"` and `"overlay-state"` so changes from main Settings/quick
    controls apply immediately.
- Main UI integration:
  - Shared frontend overlay hook (`useOverlayState`) listens to `"overlay-state"` and
    `"subtitle-settings"`, listens `"exit-requested"`, `"navigate-page"` in App/AppShell.
  - Live Transcript page: overlay controls card/strip (Show/Hide overlay, status, display mode,
    click-through status + restore button, always-on-top/follow toggles, quick font size and
    opacity sliders; all use backend commands without interrupting capture).
  - Settings page: replace placeholder preview text with a real overlay-appearance preview using
    the same styling function; add typography/background/layout/behavior controls; call
    `set_overlay_editing(true/false)` while mounted; reset overlay position button; click-through
    status/restore.
  - AppShell sidebar/footer: explicit "Exit Voxen" action + exit confirmation modal handling
    `"exit-requested"` and active-session state; `"navigate-page"` support for overlay settings.
  - Update `AppInfo.phase` to "Phase 5 — Floating Subtitle Window".

### 5. Testing & validation

- Rust unit tests: settings extension defaults/sanitize/serialization/backward compatibility;
  pure overlay position resolution (negative monitor coordinates, disconnected monitor fallback,
  partially off-screen rejection, primary fallback, no monitors); click-through effective state
  (saved vs editing); overlay control state/patch application (mode switching, follow/auto
  scroll/always-on-top/patch validation); display state reducer for transcript events (partial
  update, final stability, duplicate suppression, session reset, follow pause snapshot, bounded
  finals) — implement overlay transcript presentation logic in a pure Rust or TS testable module?
  Frontend has no test runner; put display-selection/event-handling tests in Rust where possible
  (e.g., `OverlayDisplayState` pure struct updated from TranscriptEvent) and/or add a small
  Node test? Better implement a shared Rust helper for overlay transcript state? Overlay still
  listens to event; we can add a pure Rust `OverlayDisplayState` in overlay module with same
  rules and unit tests, used for reasoning; frontend hook mirrors it. Also frontend TypeScript
  pure helper tests not runnable currently. Rust tests cover event/revision/partial-final/
  dedupe/mode/limits/follow pause.
- Manual Windows release validation with screenshots/logs in `validation/phase5/`: Chrome local
  audio capture, open overlay, minimize main, verify live partial/final captions continue, move
  and resize overlay, change font size/opacity/alignment/mode, click-through enable/restore,
  hide/show, close overlay keeps capture, restart app verifies saved geometry/settings,
  exit confirmation while recording, history persistence still works, simultaneous performance
  comparison overlay enabled vs disabled (CPU/memory/dropped frames/audio backlog).
- Deliverables: `docs/development/PHASE_5_REPORT.md`, `validation/phase5/README.md`, updated README/notices;
  stop before Phase 6.

## Non-goals

macOS windows, translation, LLM, diarization, cloud sync, video-player integration, automatic
editing. No modifications to ASR inference, capture pipeline, VAD, persistence worker, history or
export behavior except phase label/integration hooks.
