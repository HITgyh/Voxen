# UI Refinement Report — Dashboard Layout & Audio Source Selector

Date: 2026-12-16
Scope: incremental UI refinement in the existing Voxen Windows application. No ASR, audio
capture, device-recovery, session persistence, or backend enumeration architecture was rewritten.

## 1. Dashboard overflow fixes

### Root causes found

- Status pills (`.pill`) used a fixed `height: 24px` and `white-space: nowrap`. The Selected Source
  card placed the full long unavailable-source warning sentence inside a pill, which could exceed
  the card width.
- Status card top rows did not constrain flex children with `min-width: 0` / wrapping pills.
- Session list rows and diagnostic values could grow past their containers on long application
  names, paths, identifiers or error messages.
- Dashboard had no dedicated expandable place to preserve a complete technical error message.

### Changes

- [phase8.css](../../src/styles/phase8.css):
  - Dashboard cards keep `min-width: 0`, `max-width: 100%` and `height: auto`; grid rows stretch
    so cards in the same row remain aligned while growing vertically for long content.
  - Status card top rows and children get `min-width: 0` / `max-width: 100%`; labels, values and
    metadata use `white-space: normal`, `overflow-wrap: anywhere`, `word-break: break-word`
    (and `hyphens: auto` where appropriate).
  - Dashboard status pills override the fixed height/nowrap rule (`.dashboard-v2 .pill`) to allow
    multi-line wrapping with natural height, so long status labels never escape the card.
  - Recent session rows wrap safely; session metadata and titles stay inside the card.
  - Diagnostic rows, labels, values, hints, WAV transcript lines and subsection inputs/paths wrap
    paths/identifiers without clipping; no fixed heights clip dynamic errors.
  - Narrow-width behavior: status grid drops to 2 columns below 1180 px and 1 column below 720 px;
    overview actions/hints wrap.
  - Added compact expandable error details styles (`.dashboard-error-details`,
    `.dashboard-error-detail__message`) with selectable, pre-wrapped text.
- [DashboardPage.tsx](../../src/features/dashboard/DashboardPage.tsx):
  - Selected Source card now shows a short localized `Unavailable` pill and puts the full existing
    `sourceUnavailable` warning in wrapping metadata instead of inside the pill.
  - Source availability now refreshes after capture state transitions (`idle`, `error`,
    `reconnect_failed`, `target_process_exited`, recovery/device changes) and treats saved source
    validity independently from a stale `captureStatus.application` after target exit.
  - Added a compact expandable **Technical error details** section in the overview whenever the ASR
    engine or capture backend reports an error. It preserves the full original backend error
    message and structured error code in selectable wrapping `<pre>` / `<code>` blocks for
    diagnostics and copying; no message is hidden or deleted.
  - All existing Dashboard cards and diagnostics remain: ASR Engine, Model, GPU backend, Audio
    Capture, Selected Source, Current Session, Local Storage, recent sessions, ASR/Audio/Device
    Recovery/Storage/System diagnostics, Load/Unload model, Open Model Manager and WAV harness.

## 2. Audio source selector replacement

Replaced the full-width dropdown on Live Transcript with a visual two-column application picker
in [LivePage.tsx](../../src/features/transcription/LivePage.tsx) and
[phase8.css](../../src/styles/phase8.css):

- **Left column — Available applications**
  - Lists the applications returned by the existing `list_capture_sources` command
    (`captureSupported` sources; same backend enumeration, no new service).
  - Each item is a clickable button (`role="option"`, `aria-selected`) with a local app badge
    (monogram fallback because the Windows session enumeration API does not expose icon bitmaps),
    concise friendly display name, full-name wrapping, and a check indicator for the selected item.
  - Selected state has a clear accent border (`var(--accent)`), subtle accent background, inset
    accent bar and check icon.
  - Native button focus with visible `:focus-visible` outline, plus ArrowUp/ArrowDown/Home/End
    keyboard navigation between enabled items.
  - Items are disabled while capture is active or a source action is pending; no automatic source
    switching occurs during recording.
  - Empty state: concise localized title/message (“No applications available” / “Start playback in
    an application to discover audio sources.”) with a refresh button — no empty dropdown.
  - No PID, executable path, process creation timestamp, process-tree details or internal
    application IDs are shown in the normal selector; technical identity remains in Dashboard
    diagnostics.
- **Right column — Selected source**
  - Shows the selected application's friendly name, concise availability status (`Ready` /
    `Unavailable`), a labeled Refresh action (re-enumerates via existing backend), compact capture
    status pill and the existing process-tree-only scope hint.
  - When a previously saved source is unavailable, shows the existing unavailable-source warning
    with the saved application name, `Unavailable` status and the full localized explanation; no
    other application is silently selected.
  - When no source is selected, shows the muted no-source status and concise guidance.
- Layout uses a two-column grid at normal widths (`minmax(0, 1.05fr) minmax(0, 0.95fr)`) and
  stacks to one column below 1100 px viewport width. Long names/status text wrap inside panels.

### Shared selection helpers

Added [applicationSelection.ts](../../src/services/applicationSelection.ts) with pure helpers reused
by Live Transcript and Quick Panel:

- `selectableApplicationSources` — filters capturable sources from existing enumeration.
- `findApplicationSource` — lookup by saved identity.
- `isSavedApplicationValid` — validity check.
- `firstAvailableApplication` — rule for the no-saved-source default only.
- `applicationBadgeText` — local monogram fallback for the application badge.

No duplicate source-selection backend/state service was created: persisted settings remain the
single shared source of truth, and existing `save_settings` / `app-settings` events synchronize
windows.

## 3. Default selection semantics

Implemented in [useLiveCapture.ts](../../src/hooks/useLiveCapture.ts) (Live Transcript) and
[QuickPanelApp.tsx](../../src/quick-panel/QuickPanelApp.tsx) (Quick Panel):

1. **Valid saved source preserved** — when `settings.audio.applicationId` matches a currently
   available, capturable source, it stays selected through refreshes and restarts (highlighted in
   the list; Quick Panel select keeps the same identity).
2. **No saved source + available applications** — the first available application is selected
   automatically and persisted through the existing `save_settings` path, so it appears selected by
   default in both Live Transcript and Quick Panel and can be used directly by Start Listening /
   Start Transcription. This also works when sources appear later after an empty state.
3. **Saved source unavailable** — no automatic replacement occurs. The saved identity remains in
   settings, the selector shows no highlight, the unavailable-source warning is displayed in both
   Live Transcript and Quick Panel, and the primary action asks the user to select a source. A
   refresh that makes the saved source available again restores its selection; if it remains
   missing, the warning remains.
4. **User click** — clicking any available application immediately highlights it optimistically,
   persists it as the confirmed source via existing `save_settings`, and updates the shared
   settings event. No confirmation button is added. Start Listening / Start Transcription uses the
   currently selected source directly.
5. **During active capture** — source changes are blocked (disabled list/select plus existing
   backend `source_change_while_capturing` guard). If the selected source exits, existing
   `target_process_exited` behavior is preserved: capture stops with the localized error and no
   source switch.
6. **Refresh** — reuses `list_capture_sources`; valid selection is preserved, stale/unavailable
   saved identities remain unavailable without silent replacement, and a stale local selection is
   never written during capture.

### Quick Panel consistency

- Quick Panel remains compact and keeps only the application name in its source `<select>`
  (friendly names only; no PID/path/grid/hints).
- It reuses the same selection helpers, validity rules, immediate persistence, unavailable-source
  warning and no-saved auto-default-first rule, and stays synchronized with Live Transcript through
  existing `app-settings` events. It was not turned into a second Dashboard.
- All simplified Live Transcript workflow elements remain: select a source, Start Listening,
  Show/Hide Floating Subtitles; no source confirm button, PID/process details, advanced subtitle
  settings or ASR diagnostic panels were reintroduced.

## 4. Localization changes

Added matching English and Simplified Chinese keys (en-US / zh-CN key parity verified: 1171 keys
each):

- `live.simple.availableApplications` — Available applications / 可用应用
- `live.simple.selectedSource` — Selected source / 已选音源
- `live.simple.ready` — Ready / 就绪
- `live.simple.unavailable` — Unavailable / 不可用
- `live.simple.refresh` — Refresh / 刷新
- `live.simple.noApplicationsAvailable` — No applications available / 没有可用应用
- `live.simple.startPlaybackToDiscover` — Start playback in an application to discover audio
  sources. / 请在应用中开始播放以发现音频源。
- `live.simple.previouslySelectedUnavailable` — Previously selected application unavailable /
  之前选择的应用不可用
- `dashboard.v2.errorDetails` — Technical error details / 技术错误详情
- `dashboard.v2.errorOriginAsr` — ASR engine / ASR 引擎
- `dashboard.v2.errorOriginCapture` — Audio capture / 音频捕获

Existing keys (`live.simple.sourceUnavailable`, `live.simple.noSources`,
`quickPanel.v2.unavailable`, etc.) are reused for the detailed warnings. Both layouts were checked
in English and Simplified Chinese.

## 5. Tests performed (real release build, Windows 11, RTX 4060 Ti CUDA)

Evidence screenshots are in `validation/ui_refinement/` (`01-live-source-list.png`,
`02-unavailable-source-warning.png`, `03-dashboard-long-text-stress.png`,
`04-dashboard-long-text-narrow.png`, `05-live-selector-narrow.png`, `06-live-empty-state.png`,
`07-dashboard-unavailable-cards.png`, `08-live-selector-zh.png`).

1. **Dashboard long error/overflow stress** — injected very long executable paths, long
   application/device names and a multi-line 600+ character technical error into every status-card
   value/meta/pill and the error details `<pre>` via DevTools while measuring layout. Result:
   0 child overflow issues, 0 card-to-card overlaps, `card.scrollWidth <= clientWidth` for every
   card, document scroll width equal to viewport width; all seven cards in a row grew to equal
   height without overlap. Repeated at minimum window width (1024×680; inner 1008×641) with 0
   issues; status grid became two columns with wrapping content inside each card.
2. **Real unavailable source warning** — stale saved Chrome/Edge identity: Dashboard Selected
   Source card showed short `Unavailable` pill + full wrapped warning; Live Transcript showed
   `Previously selected application unavailable` with no item selected and primary `Select Audio
   Source`. After killing a currently captured Edge process, state became `target_process_exited`,
   localized error appeared, saved source stayed `msedge`, and after sources refreshed only Chrome
   remained listed with Edge still shown as unavailable (not silently replaced). Dashboard
   Technical error details displayed the full raw backend message/code, selectable and wrapped.
3. **Application list display** — with Chrome and Edge audio playback active, left column listed
   `Google Chrome` and `Microsoft Edge` with badges; no PID/path/process details present.
4. **Click highlight + persistence** — clicking `Microsoft Edge` immediately persisted
   `audio.applicationName=msedge` and matching applicationId; item got accent border
   `rgb(242, 164, 58)` and accent background `rgba(242, 164, 58, 0.14)` while Chrome kept the
   default border; detail panel showed Microsoft Edge / Ready; primary changed to Start Listening.
5. **First available default selection** — cleared saved source while no apps were playing (empty
   state shown, no selection); started Chrome and Edge playback and waited for the existing
   refresh interval without clicking anything: Chrome (first available) was auto-selected,
   highlighted, persisted (`applicationName=chrome`), detail Ready, primary Start Listening. Also
   verified clearing saved source while sources were already available immediately auto-selected
   and persisted the first item.
6. **Valid saved source preserved** — saved Chrome remained selected/highlighted after manual
   Refresh; clicking Refresh did not change saved settings or selection.
7. **Unavailable saved source not replaced** — setting a fake missing application identity left it
   saved, showed no highlighted item, displayed warning in Live Transcript and Quick Panel, and
   kept primary `Select Audio Source`; no auto-replacement after waiting/refresh. Clicking Edge as
   replacement persisted immediately.
8. **Refresh preserves valid selection** — detail-panel Refresh preserved Chrome selection and
   settings; empty-state Refresh re-enumerated without errors.
9. **Start Listening uses selected source directly** — with Chrome selected, clicking Start
   Listening created capture state `capturing`, application `chrome`, ASR `streaming` on CUDA;
   primary switched to Stop Listening; list items disabled during capture. Stop returned to idle.
10. **Quick Panel synchronization** — selecting Edge in Live updated Quick Panel select to
    Microsoft Edge; selecting Chrome in Quick Panel immediately updated Live list highlight/detail
    and saved settings; Quick Panel showed only application names; unavailable warning shown in
    Quick Panel for stale saved identity.
11. **English / Simplified Chinese** — both Live selector and Quick Panel rendered localized keys
    in zh-CN and en-US; parity script confirmed 1171 identical keys; screenshots 01/08 checked.
12. **Keyboard & responsive** — ArrowDown/Home/End/ArrowUp moved focus between list buttons and
    native focus remained; two-column layout at 1280-wide window (column widths ~469/425 px) and
    stacked single-column layout at 1024×680 with no horizontal overflow.
13. **No capture/ASR regression** — capture started/stopped normally on selected app, ASR
    streaming on CUDA; target-process-exit path preserved; no changes to Rust capture/ASR/device
    recovery/persistence code.

### Commands run

```
npm run typecheck                         pass
npm run build                             pass
cargo fmt --all -- --check                pass
cargo clippy --all-targets -- -D warnings pass
cargo test                                153 passed; 0 failed; 13 ignored
powershell -File scripts/check.ps1        All Phase 8 checks passed.
npm run tauri build -- --no-bundle        release voxen.exe rebuilt
```

## 6. Remaining limitations

- **Application icons**: the existing Windows audio-session enumeration (`ApplicationSource`)
  exposes display name/process/session metadata but no icon bitmap or icon path. The selector
  therefore shows a compact deterministic monogram badge (`GC`, `ME`, …) as the icon fallback
  instead of extracting icons or adding a new backend service. Real icon extraction would require
  a future backend capability.
- **Active audio filter**: the list reuses the existing enumeration output filtered by
  `captureSupported`, preserving prior behavior for paused/inactive sessions; the backend still
  sorts active audio sessions first.
- **Dashboard long-text test method**: extreme long-path/long-error stress was performed by
  injecting long strings into live DOM elements and measuring geometry, in addition to the real
  `target_process_exited` error path; a single real backend error with an arbitrarily long message
  was not manufactured.
- **Physical device/audio hot-switch and multi-monitor**: not part of this UI task and not re-run;
  existing recovery/geometry logic is unchanged.
- **Local test state**: local settings were restored to interface language `en-US` and capture
  idle; test browser profiles/processes were removed. Workspace remains a local Git repository
  (`master`, no commits, no remote); no commits or pushes were made.
