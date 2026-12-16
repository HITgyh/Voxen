# Floating Subtitle Window UI Simplification

Date: 2026-12-16
Scope: focused overlay UX change delivered alongside Phase 8. The window is now a clean, minimal
subtitle display surface. No new AI capabilities, capture changes or transcript pipeline changes
were introduced, and no new overlay state manager or polling loop was added.

## Result

The floating subtitle window (`label="overlay"`, `overlay.html`, `Voxen Subtitles`) now contains:

1. **A small close/hide button** — top-right `×` (`overlay-close-btn`), visible on hover/focus,
   localized `aria-label`/tooltip (`Hide floating subtitles` / `隐藏浮动字幕`). It calls the
   existing `hideOverlay` command; it hides the overlay only and never stops capture, ASR or the
   active recording session.
2. **Window dragging** — an unobtrusive slim drag strip at the very top (`overlay-drag-bar`,
   `data-tauri-drag-region`, 16 px high, ends 32 px before the close button). It does not cover the
   transcript text area, which starts below an 18 px top padding.
3. **Native window resizing** — the existing bottom-right resize grip
   (`overlay-resize-handle`, `startResizeDragging("SouthEast")`, keyboard accessible) remains,
   hidden until hover/focus, with a subtle corner indicator.
4. **Transcript display** — final and partial lines, wrapping, line spacing, maximum lines,
   adaptive line budget, Live Captions / Live Transcript modes, and automatic follow-latest/auto-
   scroll defaults all remain driven by the existing Rust transcript event pipeline and settings.
   Transcript lines are now `user-select: text`, so dragging over text selects it without moving
   the window.

### Removed from the overlay

All previous toolbar controls and badges were removed from `OverlayApp.tsx`:

- display mode switch,
- previous sentence button,
- auto-scroll toggle,
- follow toggle,
- always-on-top toggle,
- click-through toggle,
- open main window (Voxen) button,
- Settings button,
- Hide button (replaced by the minimal close `×`),
- hover toolbar container, paused/locked badges, status line, size hint, and separate overlay
  settings entry.

### Moved / retained in Settings → Subtitles

All advanced overlay configuration remains accessible in **Settings → Subtitles** (unchanged
controls, preview and persistence): display mode (Live Captions / Live Transcript), show previous
confirmed sentence, always-on-top, auto-scroll transcript, follow latest transcript, click-through
mode, font family/weight/size, line spacing, alignment, colors, background/window opacity, window
width/height, padding, corner radius, maximum lines, overlay preview, Show/Hide overlay, Reset
position. The existing `SubtitleSettings` model, defaults (`followLatest=true`, `autoScroll=true`,
`displayMode=transcript`, `alwaysOnTop=true`, `clickThrough=false`), settings persistence, and
`subtitle-settings` event synchronization are preserved. The overlay still fetches its initial
settings with `get_settings`, applies the interface language/theme, and listens to
`subtitle-settings` and `app-language`; changes in Settings apply to the overlay immediately as
before.

## Files changed

| File | Change |
|---|---|
| `src/overlay/OverlayApp.tsx` | Rewritten to minimal content + close button + drag strip + resize grip. Keeps existing `get_settings`, `hideOverlay`, `subtitle-settings` / `app-language` listeners, waiting states (including recovery states), adaptive sizing, transcript/captions rendering and `followLatest=false` snapshot behavior. Removed toolbar/badges/advanced control handlers/imports. |
| `src/styles/phase8.css` | Added minimal overlay styles: close button hover/focus, slim drag strip clearance, content top padding, selectable transcript text. Overlay overrides use `body.overlay-body` specificity because the production build emits the shared `phase8.css` chunk before `phase5.css` in `overlay.html`. |
| `src/overlay/main.tsx` | Imports `phase8.css` after existing styles. |
| `src/i18n/locales/en-US.json`, `zh-CN.json` | Added `overlay.close` (`Hide floating subtitles` / `隐藏浮动字幕`). Existing overlay state keys remain available. |

Not modified: Rust overlay window management, transcript event pipeline, `showOverlay`/`hideOverlay`
commands, geometry persistence, monitor-aware restoration, click-through Win32 implementation,
tray/main/Quick Panel overlay toggles, main-window overlay controls/banner, Settings → Subtitles
section.

## Preserved behavior

- Closing the overlay hides the window only; capture, ASR, session and recording continue.
- Overlay can be reopened from main Live Transcript (Show Floating Subtitles / status toggle),
  Quick Panel (Show Floating Subtitles), tray (`Show/Hide Floating Subtitles`), main Settings →
  Subtitles (Show overlay) and the main-window overlay controls/banner; all use the existing
  commands/state.
- Transparent, undecorated, always-on-top, skip-taskbar window and click-through support are
  preserved (`tauri.conf.json` overlay config and Rust overlay manager unchanged).
- Multi-monitor geometry restoration and remembered position/size (`overlayX/Y`, width/height,
  300 ms debounce in the existing manager) are unchanged.
- Closing/minimizing/hiding the main window does not stop capture or hide/break the overlay.
- Localization (en-US / zh-CN) continues to update overlay waiting states, captions labels and the
  close button label live via `app-language`, and recognized English transcripts remain unchanged.

## Verification (real release build)

Evidence screenshots: `validation/phase8/02-overlay-minimal.png`,
`validation/phase8/07-overlay-hover-close.png`; raw values in
`validation/phase8/manual_checks_raw.log`; summary in `validation/phase8/README.md`.

Observed on the real release app (`src-tauri/target/release/voxen.exe`, Windows 11, RTX 4060 Ti
CUDA, Nemotron Streaming EN 0.6B Q8_0, Chrome audio playback):

- **Minimal DOM**: exactly one button (`overlay-close-btn`), one drag bar, one resize handle; zero
  selects, zero toolbar, zero badges, no status/size hint.
- **Close hides without stopping capture**: during active Chrome capture session
  `0269a6fa-...` (ASR streaming CUDA, 3 segments), close produced `overlay.visible=false` while
  capture stayed `capturing`, ASR `streaming`, same session, backlog 0 ms, dropped frames 0.
  Actual mouse click on the hovered close button also hid the overlay.
- **Hover reveal**: close button opacity 0 at rest and 1 on hover (screenshot 07).
- **Dragging**: top drag strip moved window from rect `(319,838)–(1141,1030)` to
  `(20,693)–(842,885)`; `get_overlay_state` persisted `x=20, y=693`.
- **Native resize**: bottom-right grip resized window from `822×192` to `882×222` at `(20,693)`;
  persisted across restart. (Very corner pixels outside the 16 px border radius are clipped; the
  visible 22×22 grip area works.)
- **Text selection**: real mouse drag across a transcript line selected `"could wait no long…"`
  while the window rect stayed unchanged at `(20,693)–(902,915)`; computed `user-select: text`.
- **Drag strip non-interference**: drag strip occupies the top 16 px and ends 32 px before the
  close button; content has 18 px top padding.
- **Settings preserved**: Settings → Subtitles still shows all advanced controls; preview showed
  effective overlay size `882×222` and mode Live Transcript. Toggling click-through on and saving
  set `settings.subtitle.clickThrough=true`; overlay state reported `clickThrough=true`,
  `effectiveClickThrough=false` while editing Subtitles, then `effectiveClickThrough=true` on
  Dashboard; restored to `false` afterwards. `alwaysOnTop=true`, `followLatest=true`,
  `autoScroll=true` remained persisted.
- **Main window**: hiding main to tray (`WM_CLOSE` → main hidden) and minimizing main
  (`SW_MINIMIZE` → iconic) both left the overlay visible.
- **Persistence across restart**: overlay size `882×222`, position `(20,693)`, mode, defaults and
  `clickThrough=false` restored; overlay hidden on launch as configured.
- **Localization**: overlay close label switched immediately between `Hide floating subtitles`
  (en-US) and `隐藏浮动字幕` (zh-CN) with interface language.

## Limitations / not re-tested in this pass

- Multi-monitor placement, mixed-DPI scaling, and touch input on the minimal overlay were not
  re-run; single-monitor 1920×1080 geometry/drag/resize/restart were verified and the existing
  monitor/geometry code is unchanged.
- `followLatest=false` freeze/snapshot behavior was not re-triggered in this pass (defaults
  `true` verified; freeze logic kept from Phase 5/7).
- Physical mouse pass-through in click-through mode was not re-clicked end-to-end; the persisted
  setting and effective suspension/application state were verified, and the Win32
  `WS_EX_TRANSPARENT` implementation is unchanged.
- Live transcription of audio while selecting text: selection was validated after stopping capture
  to avoid React re-renders replacing nodes; during active streaming, React updates may refresh
  the selected transcript text as usual. The drag strip itself does not overlap the text area and
  continuous streaming was not blocked by the minimal overlay controls.
