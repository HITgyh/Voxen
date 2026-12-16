# Phase 7C Plan — Quick Panel

## Goal

Provide a compact, always-available Quick Panel window for daily operations without opening the
full Dashboard: view/change the confirmed audio source, inspect ASR/capture/recovery readiness,
start/stop transcription, show/hide the floating subtitles, open Dashboard/Settings, and switch
interface language. Reuse all existing backend services/state with no duplicate workers, capture
supervisors, sessions or model loads.

## Architecture

- Add declarative Tauri window `label="quick-panel"` (`quick-panel.html`, Vite multi-page entry,
  `src/quick-panel/`), 340×360 logical default (min 320×240, max 520×640), undecorated,
  skipTaskbar, hidden initially, custom drag header, resizable, focus on show.
- `src-tauri/src/quick_panel.rs` (`QuickPanelManager`): single reused window; show/hide;
  `CloseRequested` → prevent_close + hide so capture/ASR continue; remembered position
  `settings.window.quickX/quickY` with 300 ms debounce, monitor-aware resolution/off-screen
  fallback to primary work area top-right; clean worker shutdown.
- Tray adds localized `Open Quick Panel` using shared `actions::open_quick_panel`; main sidebar
  adds a Quick Panel button.
- Commands: `show_quick_panel`, `hide_quick_panel`, `open_quick_panel_dashboard`,
  `open_quick_panel_settings(section)`, `open_quick_panel_page(page)`; backend emits `app-settings`
  on save/reset in addition to existing events so all windows stay synchronized.

## UI behavior

- Header: brand mark, live capture/ready/reconnecting/error status, compact Settings and close.
- Audio source: confirmed indicator, source dropdown, refresh, explicit `Confirm source` for a
  replacement selection (never auto-select/switch), unavailable-saved-source warning,
  process-tree-only scope hint; disabled while capturing.
- ASR grid: model name, CUDA/CPU/AUTO backend, model readiness, capture/recovery status.
- Context-aware primary action: Reconnecting (disabled) while reconnecting; Stop while capturing;
  Select Audio Source when no valid source / target exited; Open Model Manager when model not
  installed/licensed/unsupported; Retry/Open Diagnostics on ASR/capture errors; Start when ready.
- Secondary: Show/Hide Floating Subtitles. Footer: Dashboard, Settings, language selector
  (English / 简体中文) using Phase 7A i18n and synchronized events.

## Validation plan

- Unit test Quick Panel position resolution (saved valid, off-screen fallback, no-monitor fallback).
- Real release validation: open from main and tray, stale-source handling, select/confirm source,
  start/stop with one session, overlay toggle, close panel while capturing, Dashboard/Settings
  navigation, language sync with main/overlay, remembered position across restart, and 15 s
  performance comparison hidden vs visible (no duplicate workers/backlog/dropped frames).
- Quality gates: typecheck, build, fmt, clippy, tests; release build.
