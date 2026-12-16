# Phase 7C Report — Quick Panel

## Architecture

- New declarative Tauri window `label="quick-panel"` (`quick-panel.html`, entry
  `src/quick-panel/main.tsx` / `QuickPanelApp.tsx`): 340×360 logical default, min 320×240,
  max 520×640, undecorated, `skipTaskbar`, hidden at startup, custom draggable header
  (`data-tauri-drag-region`), custom close button that hides the window. `CloseRequested` for the
  panel calls `prevent_close` and hides it; capture/ASR continue. The single declarative window is
  reused; `show_quick_panel` only shows/unminimizes/focuses it.
- `src-tauri/src/quick_panel.rs` (`QuickPanelManager`) applies a monitor-aware remembered position
  (`settings.window.quick_x/quick_y`, `resolve_quick_panel_position` top-right work-area default,
  off-screen fallback), persists moves with a 300 ms debounce, and joins its worker on drop.
- **No duplicate services**: the Quick Panel is a frontend shell over the existing backend
  `AppState` / commands / shared actions (`CaptureManager`, `AsrManager`, `SessionManager`,
  `OverlayManager`, `ModelRegistry`, `ShortcutManager`, etc.). It does not create state, workers,
  capture sessions, or load models separately. It subscribes to existing `capture-status`,
  `asr-status`, `overlay-state`, `app-language`, `app-settings` events and reads initial state
  once on mount (no DB polling).
- **Tray & main access**: tray menu now includes localized `Open Quick Panel` / `打开快捷面板`
  (shared `actions::open_quick_panel`), preserving Show Voxen, Show/Hide Floating Subtitles,
  Start/Stop Transcription, Settings…, Exit Voxen. Main sidebar has a Quick Panel button.
  Backend commands: `show_quick_panel`, `hide_quick_panel`, `open_quick_panel_dashboard`,
  `open_quick_panel_settings(section)`, `open_quick_panel_page(page)`.
- **UI**:
  - Header: Voxen wave logo, localized app status (`Ready`, `Capturing chrome`, `Reconnecting…`,
    `Capture stopped`), settings shortcut, hide/close button, drag region.
  - Audio source: confirmed/unconfirmed chip, compact source selector, refresh button, explicit
    `Confirm source` button when a different source is selected, clear stale/unavailable warning,
    process-tree-only scope hint; source selector disabled while capturing; no automatic
    replacement or fallback.
  - ASR status grid: model name, CUDA/CPU/AUTO backend, model readiness (Ready/Loaded/Not installed/
    License not accepted/ASR error/Loading), capture/reconnection state.
  - Primary context-aware action: `Reconnecting…` disabled while reconnecting/device_changed/
    resuming; `Stop Transcription` while capturing; `Select Audio Source` when no valid source or
    after target exit; `Open Model Manager` when model not installed/license missing/inference
    unsupported; `Retry / Open Diagnostics` for ASR/capture errors; `Start Transcription` when
    ready. Secondary button toggles `Show / Hide Floating Subtitles`.
  - Footer: Open Dashboard, Open Settings, compact language selector (English / 简体中文) reusing
    the Phase 7A i18n resources and syncing with main/overlay/tray via `app-settings`/
    `app-language` events.

## Real validation (release build)

- Opened Quick Panel from main sidebar and from tray menu `打开快捷面板` (Chinese UI).
- With stale saved Chrome PID: panel showed warning, primary `选择音频源`; selected the live
  Chrome source, clicked `确认音源` (settings updated), primary changed to `开始转录`.
- Started transcription from Quick Panel: capture `capturing`, ASR streaming CUDA, one session
  `55928d88-…`; Show Floating Subtitles → overlay visible and button label changed to Hide.
- Closed Quick Panel (X) during capture: capture stayed `capturing` on the same session, overlay
  stayed visible; reopened from tray during capture confirmed `正在捕获 chrome`.
- Open Dashboard and Open Settings: Quick Panel hid itself, main window navigated to Dashboard /
  Settings (General tab).
- Stop from Quick Panel: capture became `idle`, session finalized `completed` with 14 segments,
  overlay remained visible.
- Language synchronization: changing language in Quick Panel updated main nav/title, overlay
  toolbar and Quick Panel immediately (both zh-CN → en-US and back).
- Position memory: moved Quick Panel to outer 200,140; `settings.window.quickX/Y` persisted;
  after restart and reopening, window position restored at 200,140. Off-screen fallback covered by
  unit test.
- Performance (15 s active capture, overlay hidden, filtered 9-process Voxen+WebView2 tree):

| Metric | Quick Panel hidden | Quick Panel visible |
|---|---|---|
| Processes | 9 | 9 |
| CPU / % one core | 1.062 s / 7.08% | 1.188 s / 7.92% |
| Working set | 1177.8 MB | 1177.8 MB |
| Dropped / backlog / peak | 0 / 0 ms / 1440 frames | 0 / 0 ms / 1440 frames |
| Capture→process avg / max | 0.0271 ms / 4 ms | 0.0277 ms / 4 ms |
| Session | `a6d08439-…` (single) | same session |

No duplicate workers/sessions, no repeated model load, no capture backlog or dropped frames
introduced by the Quick Panel.

## Tests / docs

- Unit test `quick_panel_position_preserves_valid_saved_and_falls_back_top_right`.
- Rust lib tests final: 152 passed, 0 failed, 13 ignored; typecheck/build/fmt/clippy pass.
- Evidence: `validation/phase7/10-quick-panel-zh.png`, `11-quick-panel-capturing.png`,
  `12-tray-zh-quick-item.png`, `13-quick-panel-from-tray.png`, `quick_perf_*`,
  `manual_checks_raw.log`.

## Limitations

- Quick Panel uses an undecorated custom window; system snap/resize edges are not provided beyond
  the configured resizable bounds/min/max constraints.
- Primary actions for model-not-installed / ASR-error branches are implemented but not all were
  hardware-exercised with model files removed; source/start/stop/overlay/diagnostics branches were.
- Workspace Git: local repo on `master` with no commits and no remote; no commits/pushes made.
  `.gitignore` updated for generated dependencies/build outputs/caches/logs/temp artifacts.
