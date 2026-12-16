# Voxen Architecture

This document summarizes the implemented architecture after Phases 1–8 and the Dashboard/audio
source UI refinement. Detailed historical design and validation records are in
[`docs/development/`](development/) and [`research/architecture/`](../research/architecture/).

## High-level shape

```text
React 19 + TypeScript + Vite frontend (three entries)
  ├── main window      (Dashboard, Live Transcript, History, Settings)
  ├── overlay window   (minimal floating subtitles: transcript + close/drag/resize)
  └── quick-panel      (320×220 minimal source/start-stop/overlay/language panel)
          │  Tauri IPC commands + events
          ▼
Rust Tauri 2 backend (src-tauri/src)
  ├── AppState: settings, database, model registry, environment, ASR manager,
  │             capture manager, session manager, download manager, vocabulary runtime
  ├── ASR: NeMo-Speech.cpp v0.3.1 C ABI dynamic FFI (libloading), worker thread, cached runtime
  ├── VAD: Silero VAD v5 ONNX via ONNX Runtime dynamic load
  ├── Audio: WASAPI process-tree loopback + bounded ring + format conversion/resampler
  ├── Capture recovery supervisor: IMMNotificationClient, probe grace, bounded retries
  ├── Persistence: SQLite WAL + FTS5 + dedicated persistence worker
  ├── Export: TXT / SRT / WebVTT / JSON renderers + native save dialog
  ├── Windows integration: tray, global shortcuts, startup Run key, single-instance guard
  └── Localization backend strings (en-US / zh-CN) for tray/notifications/errors
```

## Frontend

- **Tauri windows:** declarative windows in `src-tauri/tauri.conf.json`:
  - `main` — standard decorated resizable window (min 1024×680).
  - `overlay` — transparent, undecorated, always-on-top, skip-taskbar, resizable
    (min 360×96, max 1600×600), hidden by default.
  - `quick-panel` — undecorated, skip-taskbar, resizable 320×220 logical default
    (min 300×190, max 420×360), hidden by default.
- **State:** `src/stores/AppStore.tsx` owns main-window settings/backend/environment/sessions/overlay
  state and listens to `app-settings`, `app-language`, `subtitle-settings`, `window-settings`,
  `overlay-state`, and `session-event`. Settings changes saved by Quick Panel synchronize to main.
- **Services:** typed wrappers in `src/services/tauri.ts`; pure helpers for friendly application
  names (`applicationNames.ts`), source selection rules (`applicationSelection.ts`), formatting,
  subtitle style, and error localization (`src/i18n/errors.ts`).
- **Fonts/assets:** no external runtime fonts or CDN assets; design tokens and CSS live under
  `src/styles/`.
- **Localization:** i18next + react-i18next with bundled `en-US.json` / `zh-CN.json` (1171 matching
  keys); placeholders configured with single-brace `{name}` syntax.

## Rust backend modules

| Module | Responsibility |
|---|---|
| `src/lib.rs`, `main.rs`, `actions.rs` | App setup, window event handling, shared actions (start/stop capture, show/hide overlay, exit finalization) and Tauri handlers. |
| `commands/` | Typed Tauri commands for app/environment, settings, capture, ASR/models, library/history/export, overlay/Quick Panel navigation, storage, vocabulary. |
| `asr/nemo_sys.rs`, `nemo.rs` | Dynamic loading of `nemo_speech_asr_c.dll`; RAII recognizer/stream wrappers; result copying/destruction; runtime library kept mapped for process lifetime. |
| `asr/runtime.rs` | NeMo runtime discovery (`VOXEN_NEMO_RUNTIME_DIR` → app data → bundled resources → dev workspace) and required DLL/CUDA DLL checks. |
| `asr/worker.rs`, `commands/asr.rs` | Dedicated ASR worker thread, model load/unload, streaming chunks, partial/final transcript events, metrics, WAV test harness. |
| `models/` | Model registry (Nemotron primary; Parakeet downloadable but not inferable), license acceptance, resumable atomic download, SHA-256 verification, load/unload lifecycle, removal. |
| `audio/windows.rs` | WASAPI process-tree loopback via `ActivateAudioInterfaceAsync`; session enumeration; `IMMNotificationClient` callback registration; endpoint change notifications; probe decision. |
| `audio/capture.rs` | Capture state machine, metrics/error mapping, recovery diagnostics DTOs, target identity/process validation. |
| `audio/live.rs` | Live capture supervisor: ring/converter/VAD/processor pipeline, bounded queues, recovery rebuild (fresh VAD/processor/ring per attempt), timeline gap accounting, session/ASR preservation. |
| `audio/format.rs`, `ring.rs`, `vad.rs`, `wav.rs` | Downmix/resample to 16 kHz mono float32, bounded 30 s ring buffer, Silero VAD/resource resolution/segmenter, WAV parser for diagnostics. |
| `transcript/` | Rust-authoritative transcript state, monotonic timeline, immutable finals, partial revisions. |
| `sessions/` | Session lifecycle (`Created → Recording → Stopping → Completed/Failed/Interrupted`), persistence worker, startup recovery, finalization. |
| `storage/` | SQLite WAL + schema migrations (v3), FTS5 triggers/search, settings/segments/words/tags/vocabulary/edits, storage info including real SQLite version. |
| `export/` | Pure renderers for TXT/SRT/VTT/JSON and safe file writing. |
| `vocabulary/` | Vocabulary CRUD runtime and conservative whole-word correction applied to final text while preserving raw ASR. |
| `overlay/`, `quick_panel.rs`, `tray.rs`, `shortcuts.rs`, `startup.rs` | Overlay manager/events/click-through, Quick Panel position memory/show-hide, tray menu/tooltip, Win32 hotkeys, HKCU Run registration. |
| `settings/`, `i18n.rs`, `platform/`, `paths.rs`, `error.rs` | Validated persisted settings, backend localization, OS/CPU/RAM/NVIDIA probe, app paths, structured error DTOs. |

## ASR pipeline and runtime

- NeMo-Speech.cpp v0.3.1 Windows x64 CUDA runtime exposes a C ABI (`nemo_speech_asr_*`). Rust binds
  it dynamically with `libloading`; the runtime library is cached to avoid ggml reload aborts
  across unload/load.
- One dedicated ASR worker thread owns native recognizer/stream calls. Live capture uses 160 ms
  streaming chunks; partial/final results carry word timestamps and segment revisions.
- CUDA initialization is reported truthfully (`cudaInitialized` true only after native create with
  `gpu=0` succeeds); explicit CPU fallback is supported.
- The Nemotron Streaming EN 0.6B Q8_0 GGUF model is downloaded by Model Manager after license
  acceptance and verified by size and SHA-256 before use. No weights are bundled.

## Audio capture and recovery

1. **Enumeration:** default render endpoint's audio sessions grouped by PID with process name, path,
   creation time, session state/count, and capture support.
2. **Capture:** WASAPI Process Loopback with `INCLUDE_TARGET_PROCESS_TREE`, 48 kHz stereo PCM16 via
   `AUTOCONVERTPCM`; no system/mic/virtual-device fallback.
3. **Pipeline:** capture thread pushes into bounded ring; processor downmixes/resamples to 16 kHz
   mono float32, runs Silero VAD, emits speech segments to bounded ASR queue; persistence worker
   writes committed finals transactionally.
4. **Device-change recovery:** `IMMNotificationClient` events trigger a probe decision (800 ms
   grace). If packets keep flowing, capture continues without rebuild; otherwise supervisor enters
   explicit states (`device_changed`, `reconnecting`, `resuming`, `reconnected`, `reconnect_failed`)
   with bounded retry delays (0/1/2/4 s, max 4 attempts), fresh ring/converter/VAD per attempt,
   monotonic timeline/audio-gap accounting, and the same session/loaded ASR model preserved.
5. **Target exit:** explicit `target_process_exited` error; session finalized as failed with
   committed segments preserved; no attach to reused PID or silent source switch.

## Persistence and search

- SQLite via bundled `rusqlite`: WAL mode, foreign keys, additive schema migrations up to v3,
  tables for sessions, transcript segments/words, FTS5 search with triggers, session tags, and
  vocabulary entries.
- Final segments and word timestamps are persisted automatically; partial revisions never reach
  disk. Confirmed segments are immutable; user edits create separate display text while original
  ASR text and words remain intact.
- Startup recovery marks unfinished sessions `Interrupted` and preserves committed segments.

## Windows integration

- Tray menu updates labels/tooltips from live capture/overlay/locale state; single-instance guard;
  left-click restore.
- Closing main hides to tray; explicit exit with an active session requires stop/finalize
  confirmation.
- Global shortcuts use Win32 `RegisterHotKey` with `MOD_NOREPEAT`, debounce, duplicate/reserved
  validation, per-action registration status, and clean unregister on exit.
- Startup registration uses HKCU Run; recording never auto-starts.

## Localization and error mapping

- Backend locale helpers (`i18n.rs`) localize tray menu/tooltips and notification messages; frontend
  bundles en-US/zh-CN key sets and `localizeBackendError(code, technicalMessage)` maps structured
  error codes to localized text while retaining diagnostic details.
- Recognized English transcript text is never translated.

## Release and packaging architecture

- Tauri bundler target: Windows **NSIS**, per-user install mode (`currentUser`).
- Base resources: Silero VAD ONNX + license, ONNX Runtime DLL + license.
- NeMo-Speech.cpp runtime: staged at release time from the official SHA-256-verified archive into
  `src-tauri/resources/nemo-speech/` and bundled to `resources/nemo-speech/` including upstream
  license/notice/CUDA EULA files. The directory is git-ignored except a placeholder README.
- No model weights are committed or bundled. Version strings are synchronized via
  `scripts/version-sync.mjs`; release tags are validated and drive installer naming
  (`Voxen_<version>_x64-setup.exe`), release metadata, and checksums.
- CI builds without installer on normal pushes/PRs; tag-triggered release workflow stages runtime,
  builds NSIS, verifies payload/architecture/checksums, creates a draft release, uploads assets,
  verifies, and publishes.
