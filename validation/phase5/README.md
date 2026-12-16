# Validation Evidence — Phase 5 (Floating Subtitle Window & Live Caption Experience)

Date: 2026-12-16
Machine: Windows 11 10.0.26300, Intel Core i5-13400F, 32 GB RAM, NVIDIA GeForce RTX 4060 Ti 8 GB
(driver 616.92, compute 8.9). Build: `src-tauri/target/release/voxen.exe` (`--no-bundle`).
Runtime: NeMo-Speech.cpp 0.3.1 CUDA + Nemotron Streaming EN 0.6B Q8_0, Silero VAD v5 ONNX,
WASAPI process loopback. Playback source: Chrome local page `validation/phase3/player_a.html`
looping LibriSpeech 1089-134691-0001.wav.

All artifacts below are from the real release application driven through WebView2 DevTools Protocol
(DOM interaction/state) plus PowerShell screen capture and Win32 window inspection. No caption or
metric is simulated.

## Raw artifacts

| File | Contents |
|---|---|
| `00-live-overlay-controls.png` | Live Transcript page in the release app with capture active and the floating subtitle overlay shown. |
| `01-overlay-main-minimized.png` | Desktop capture with main Voxen window minimized: independent transparent, rounded, always-on-top overlay over the desktop showing previous confirmed line (ellipsis), latest confirmed sentence, and current partial hypothesis. |
| `02-settings-overlay.png` | Settings page showing the real overlay-style preview and new typography/layout/behavior controls. |
| `03-overlay-restyled.png` | Restyled overlay after immediate Settings changes (font 38 px / weight 500, left aligned, 1.45 line height, background opacity 0.42, window opacity 0.9, padding 22, radius 24). |
| `04-overlay-transcript.png` | Live Transcript display mode in the overlay: multiple recent confirmed sentences in scrollable chronological order plus current partial caret. |
| `05-clickthrough-banner.png` | Main-window Live Transcript screenshot while overlay click-through is active: persistent banner with "Restore overlay interaction" control. |
| `06-live-overlay-controls.png` | Live Transcript overlay control card (status, display mode, always-on-top, click-through, position/size, show/hide, mode switch, reset position, quick font/opacity controls). |
| `07-exit-confirm.png` | Explicit Exit Voxen confirmation dialog while a recording session is active ("Stop & finalize, then exit" / "Cancel exit"). |
| `performance_raw.txt` | 15 s overlay-hidden vs overlay-visible process-tree CPU/memory and capture backlog/drop/latency measurements. |
| `manual_checks_raw.log` | Detailed observed values for window geometry/drag/resize, restart restoration, appearance updates, click-through native extended styles, hide/WM_CLOSE continuity, follow pause, exit flow, and SQLite session regression. |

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

Observed: typecheck/build pass; fmt and clippy `-D warnings` pass; Rust lib tests **123 passed,
0 failed, 13 ignored** (Phase 1–4 tests preserved); release executable built.

## Manual Windows test checklist

1. **Start Chrome audio capture** — Chrome 36252 playing local page (PID 25200 audio session);
   Live Transcript listed and captured it through process-tree loopback.
2. **Open overlay** — Live Transcript "Show overlay": window appeared at 510,724 · 900×260
   (primary work-area default), status changed to Overlay visible.
3. **Minimize main window** — Win32 minimize on main HWND; overlay remained visible on desktop.
4. **Continue English playback** — captions continued updating while main was minimized
   (screenshot `01-overlay-main-minimized.png`).
5. **Move overlay** — mouse drag on drag bar moved window from 510,724 to 310,622; persisted
   `overlayX=310`, `overlayY=622`.
6. **Resize overlay** — mouse drag on bottom-right handle grew window to 1008×346; persisted
   `width=1008`, `height=346`, position unchanged.
7. **Change font size and opacity** — Settings changed font size 30→38, background opacity
   0.72→0.42, window opacity 1→0.9, plus weight/alignment/line-height/padding/radius/max lines;
   overlay computed styles updated immediately, persisted to settings.json; verified after restart.
8. **Switch display modes** — overlay toolbar toggled Live Captions ↔ Live Transcript without
   restarting capture; transcript mode scrolled recent confirmed segments + partial; persisted.
9. **Enable click-through** — overlay toolbar/main control enabled it; native overlay HWND
   extended style contained `WS_EX_TRANSPARENT` (0x20) + `WS_EX_TOPMOST` (0x8); main banner
   displayed restore control; overlay showed lock badge and removed toolbar.
10. **Restore overlay interaction** — main banner button cleared `WS_EX_TRANSPARENT`, overlay
    toolbar returned, banner disappeared. While Settings page was open, click-through was
    temporarily suspended (editing=true) and re-applied when leaving.
11. **Stop transcription** — Stop capture finalized session
    `chrome — 2026-12-16 00:20` (completed, 27 segments, 455 words, 147,495 ms) in SQLite.
12. **Reopen main window** — overlay toolbar "Voxen" restored/unminimized/focused main window;
    overlay toolbar "Settings" navigated main window to Settings.
13. **Restart Voxen** — geometry (310,622 · 1008×346), display mode, font size/weight/alignment,
    background/window opacity, padding, radius, line height and max lines were restored.
14. **Off-screen fallback** — setting overlayX/Y=99999 then relaunching reset to primary work area
    (456,638) and persisted the resolved coordinates.
15. **Hide / close overlay** — toolbar Hide and WM_CLOSE both hid the overlay; window object stayed
    alive; capture continued saving; Show overlay reused the same window (no duplicate).
16. **Exit during recording** — Exit Voxen and main-window WM_CLOSE both showed confirmation; Cancel
    kept capture active; Stop & finalize, then exit finalized session
    `chrome — 2026-12-16 00:14` (completed, 33 segments, 560 words, 180,640 ms) and exited cleanly.
    Exit with no active session exited immediately. No hidden background process remains.
17. **Follow/pause** — turning Follow off showed Paused badge and froze displayed lines while
    events continued; turning it back on resumed live updates.

## Performance comparison (`performance_raw.txt`)

Same active capture session on Chrome loop, 15 s windows, process tree = voxen.exe + its
msedgewebview2 children (overlay window exists hidden in both conditions):

| Metric (15 s) | Overlay hidden | Overlay visible (Live Transcript updating) |
|---|---|---|
| Process tree entries | 8 | 8 |
| CPU time / % of one core | 4.344 s / 28.96% | 4.078 s / 27.19% |
| Working set | 1106.8 MB | 1111.9 MB (+5.1 MB) |
| Dropped frames | 0 | 0 |
| Ring backlog (after) / peak | 0 ms / 960 frames (~20 ms) | 0 ms / 960 frames (~20 ms) |
| Capture→processing latency avg / max | 0.020 ms / 3 ms | 0.020 ms / 3 ms |
| Packets processed in window | 1587 | 1580 |
| Processed duration delta | 15,872 ms | 15,776 ms |

The overlay did not create audio backlog, dropped frames, or a measurable capture/ASR regression;
CPU difference is within run-to-run measurement noise and memory increased by ~5 MB working set.

## NOT TESTED / limitations

- Only one physical monitor was present during hardware validation. Multi-monitor restoral,
  negative monitor origins, disconnected-monitor fallback and primary fallback are covered by pure
  Rust unit tests over actual monitor rectangles, plus the simulated off-screen fallback test.
- Exclusive-fullscreen / DirectX exclusive-mode games can cover always-on-top windows; Windows
  topmost behavior does not guarantee visibility over exclusive fullscreen. Not bypassed.
- Optional background blur is not implemented; transparent WebView2 surfaces do not reliably
  composite Windows desktop backdrop blur. Background color/opacity and window opacity are
  supported.
- No system tray icon was added; the main window taskbar entry and the overlay's "Voxen" button are
  used to reopen the main window, and the main window always shows click-through status/restore.
- Overlay click-through uses the documented Tauri/Windows `set_ignore_cursor_events` path
  (`WS_EX_TRANSPARENT`); it ignores mouse input, and the main window is the reliable way to turn it
  off. Keyboard focus/controls are unavailable while click-through is active by design.
- Background audio session disappeared once during an early run when the Windows default endpoint
  changed mid-session (target_process_exited); validation was repeated on the current endpoint with
  a fresh Chrome playback session. This is existing Phase 3 capture error handling, not a Phase 5
  overlay regression.
- No NSIS installer bundle was built (`--no-bundle`); no macOS support (out of scope).
