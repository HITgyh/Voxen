# Voxen — Phase 1 Report (Project Foundation)

Date: 2026-12-15
Scope: Windows 11 only. No macOS-specific implementation.
Status: **Phase 1 complete** — builds, unit-tested, release executable launched and smoke-tested.

---

## 1. Summary

Phase 1 established a maintainable Tauri 2 desktop foundation for Voxen:

- React 19 + TypeScript 7 + Vite 8 frontend with a custom design system (light/dark/system themes),
  sidebar navigation, and four real pages (Dashboard, Live Transcript, History, Settings).
- Rust backend with isolated, testable core modules: versioned settings store, SQLite (WAL) storage
  with schema migration v1, embedded model registry with availability detection, platform probe
  boundary + Windows implementation, structured `AppError`, and thin Tauri commands.
- Windows build configuration (Tauri config, capabilities, icons, CSP, CI workflow, local check
  script) and license notices.
- 23 Rust unit tests pass; TypeScript typecheck, Vite production build, `cargo fmt`, Clippy
  (`-D warnings`), and `tauri build -- --no-bundle` all pass.
- Release executable `src-tauri/target/release/voxen.exe` (11 MB) was launched and manually
  smoke-tested: it created settings/SQLite/model directories, rendered live backend data, persisted
  a UI theme change to disk, reset defaults, and closed cleanly. Screenshots are in `validation/`.

---

## 2. Audit findings / environment notes

- Repository before Phase 1 contained only `research/` and `RESEARCH_HANDOFF.md`; no application
  code existed.
- **No Git repository exists** in `<repo-root>` (`git status` → not a git repository; no
  `.git`, no `master` branch metadata, no `origin` remote). Phase 1 added `.gitignore` but did not
  initialize Git, fabricate a remote, or create commits. The owner must attach/initialize the real
  GitHub repository.
- Available machine: Windows 11 10.0.26300, Intel i5-13400F (10C/16T), **32 GB RAM**, **NVIDIA
  GeForce RTX 4060 Ti 8 GB** (driver 616.92, CC 8.9). The brief specifies RTX 4060 8 GB / 16 GB RAM;
  this mismatch is recorded and no RTX 4060 performance claims are made.
- Toolchain: Node 24.11.1, npm 11.13.0, Rust/Cargo 1.99.1 (`x86_64-pc-windows-msvc`), VS Build Tools
  18 / MSVC 14.51, Windows SDK 10.0.26100.0, WebView2 158.x. Tauri CLI installed as project
  devDependency (`@tauri-apps/cli` 2.13.1).
- NeMo-Speech.cpp v0.3.1 C header, DLL, and import library were inspected from
  `research/benchmark/tools/nemo-speech/nemo-speech-0.3.1-windows-x86_64-cuda/`. No FFI integration
  was added in Phase 1 (Phase 2).

---

## 3. Files created

### Root / configuration / docs / CI

| File | Purpose |
|---|---|
| `package.json`, `package-lock.json` | Frontend + Tauri CLI dependencies and scripts |
| `vite.config.ts`, `tsconfig.json`, `index.html` | Vite/TypeScript/React entry configuration |
| `.gitignore` | Ignores build output, env/secrets, recordings, model weights, large research assets |
| `README.md` | Product overview, current capabilities, setup, commands, structure, roadmap |
| `THIRD_PARTY_NOTICES.md` | Model/runtime/dependency license notices and NVIDIA attribution text |
| `licenses/NVIDIA-Open-Model-License.html` | Snapshot of the NVIDIA Open Model License |
| `docs/development/PHASE_1_PLAN.md` | Detailed Phase 1 plan + Phase 3 audio-capture blocker analysis |
| `docs/development/PHASE_1_REPORT.md` | This report |
| `scripts/check.ps1` | Local quality gate mirroring CI |
| `.github/workflows/ci.yml` | Windows CI: typecheck, build, fmt, clippy, tests, Tauri build |
| `validation/README.md` + 5 PNG screenshots | Smoke-test evidence and explicit not-tested list |

### Rust backend (`src-tauri/`)

| File | Purpose |
|---|---|
| `Cargo.toml`, `Cargo.lock`, `build.rs` | Crate manifest and Tauri build script |
| `tauri.conf.json` | Product metadata, window, CSP, bundle config, icons |
| `capabilities/default.json` | `core:default` capability for the main window only |
| `icons/*` | Icons generated from `icons/voxen.svg` |
| `src/main.rs` | Windows subsystem entry point calling `voxen_lib::run()` |
| `src/lib.rs` | AppState initialization, Tauri setup/command registration, startup test |
| `src/error.rs` | Serializable `AppError { code, message }` + constructors + tests |
| `src/paths.rs` | App config/data/db/models path resolution and directory creation |
| `src/settings/mod.rs` | Versioned `AppSettings` schema, defaults, sanitization, tests |
| `src/settings/store.rs` | Atomic JSON persistence, corrupt-file backup fallback, tests |
| `src/storage/mod.rs` | SQLite open/WAL/migration v1, session queries, storage info, tests |
| `src/models/mod.rs` | Model descriptors (Nemotron + Parakeet v3), availability classification, tests |
| `src/platform/mod.rs` | Platform-independent env DTOs + probe boundary + open-folder dispatch |
| `src/platform/windows.rs` | Windows CPU/RAM/OS probe + `nvidia-smi` GPU detection + tests |
| `src/commands/mod.rs` | Command module exports |
| `src/commands/app.rs` | `get_app_info`, `get_environment`, `get_backend_status`, `open_data_directory` |
| `src/commands/settings.rs` | `get_settings`, `save_settings`, `reset_settings` |
| `src/commands/storage.rs` | `get_storage_info`, `list_sessions` |
| `src/commands/models.rs` | `list_models` |

### Frontend (`src/`)

| File | Purpose |
|---|---|
| `main.tsx`, `vite-env.d.ts` | React entry, style imports, Vite/CSS type declarations |
| `app/App.tsx`, `app/AppShell.tsx`, `app/routes.ts` | Boot/loading/error states, sidebar/topbar shell, page metadata |
| `components/Button.tsx`, `Icon.tsx`, `Logo.tsx`, `SectionCard.tsx`, `SegmentedControl.tsx`, `StatusPill.tsx`, `Toggle.tsx` | Design-system primitives |
| `features/dashboard/DashboardPage.tsx` | Hero, status cards, roadmap readiness, recent sessions, hardware strip |
| `features/transcription/LivePage.tsx` | Idle live-transcript workspace + real environment/diagnostics rail |
| `features/history/HistoryPage.tsx` | Real SQLite session listing/search/empty states |
| `features/settings/SettingsPage.tsx` | Persisted settings forms incl. theme, model, backend, audio preference, subtitle preview, storage, startup |
| `hooks/useTheme.ts` | System/dark/light resolution and DOM application |
| `stores/AppStore.tsx` | Backend data loading, settings save/reset, sessions refresh, page state |
| `services/tauri.ts` | Typed invoke wrappers and DTO/error types |
| `services/format.ts` | Byte/duration/date/label formatting |
| `styles/tokens.css`, `global.css`, `components.css`, `pages.css` | Design tokens, shell/components, page layouts, responsive/light/dark styles |

No files in `research/` or `RESEARCH_HANDOFF.md` were modified.

---

## 4. Architecture implemented

- **Process boundary:** React never touches files/SQLite/GPU; all access goes through typed Tauri
  commands. The frontend receives structured errors (`{ code, message }`).
- **State:** managed `AppState` in Rust holds resolved paths, `RwLock<AppSettings>`,
  `Mutex<Database>`, `ModelRegistry`, and cached `EnvironmentInfo`. Settings are loaded, sanitized,
  and written on startup; corrupt/partial JSON is backed up and replaced with defaults so startup
  succeeds.
- **Settings:** versioned `AppSettings` (`camelCase` JSON) with defaults for theme, language (`en`),
  audio preference, model selection (`auto` or registry id), inference backend preference, subtitle
  appearance, storage, startup, and onboarding. Backend validates manual model ids against the
  registry before writing. Atomic temp-file rename persistence.
- **Storage:** SQLite opened with `rusqlite` bundled, foreign keys on, `synchronous=NORMAL`,
  `busy_timeout=5000`, WAL mode, and a `schema_migrations` table. Migration v1 creates `sessions`,
  `transcript_segments`, `transcript_words` and indexes. `list_sessions` joins segment counts and
  first-segment preview; cascade deletes verified by tests.
- **Models:** embedded descriptors for Nemotron Streaming EN 0.6B (primary, Q8_0, SHA-256
  `d9a01898…603812d`, size 699,872,960 B, NVIDIA Open Model License) and Parakeet TDT 0.6B v3
  (companion, Q8_0, SHA-256 `e3880d0a…7f4d32e`, size 713,975,456 B, CC-BY-4.0). Availability is
  checked by file presence/byte size in `data_dir/models` (or `VOXEN_MODELS_DIR`); full SHA-256
  verification is deferred to the Phase 2 download flow.
- **Platform boundary:** `EnvironmentProbe` trait + DTOs are platform-independent; Windows
  implementation uses `sysinfo` for OS/CPU/RAM and `nvidia-smi` (no console window) for GPUs,
  returning `cuda`/`cpu` candidates or CPU-only with an explanatory note. Future platforms implement
  the same boundary.
- **UI:** custom design system with dark/light tokens, responsive shell, status pills, forms,
  segmented controls, subtitle style preview, honest idle/empty states (no simulated transcript or
  metrics), and explicit wording for capabilities that land in later phases.

---

## 5. Dependencies added

### npm (lockfile-pinned)
- Runtime: `react` 19.3.1, `react-dom` 19.3.1, `@tauri-apps/api` 2.13.0
- Dev: `@tauri-apps/cli` 2.13.1, `@vitejs/plugin-react` 6.0.1, `vite` 8.4.4, `typescript` 7.0.2,
  `@types/react` 19.2.14, `@types/react-dom` 19.2.3

### Cargo (lockfile-pinned, resolved versions)
- `tauri` 2.13.1, `tauri-build` 2.8.1
- `serde` 1.0.230, `serde_json` 1.0.157
- `rusqlite` 0.44.0 (`bundled` SQLite)
- `sysinfo` 0.40.5
- Dev: `tempfile` 3.27.0

No ASR, audio, CUDA, or LLM dependencies were added in Phase 1.

---

## 6. Build commands and results

Executed from repository root on the validation machine:

| Command | Result |
|---|---|
| `npm install` | Pass — 29 packages installed |
| `npm run typecheck` | Pass — 0 TypeScript errors |
| `npm run build` | Pass — Vite 8.4.4 production build: 38 modules, `dist/assets` JS 266.46 kB (80.01 kB gzip), CSS 31.08 kB (6.64 kB gzip) |
| `cargo check --manifest-path src-tauri/Cargo.toml` | Pass |
| `cargo test --manifest-path src-tauri/Cargo.toml` | Pass — **23 passed, 0 failed** (0.64 s) |
| `cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check` | Pass |
| `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | Pass — 0 warnings |
| `npm run tauri build -- --no-bundle` | Pass — release build in 1m 45s; `src-tauri/target/release/voxen.exe` (11 MB) |

### Smoke test

- Launched `voxen.exe`; process stayed alive; created `%APPDATA%\com.voxen.desktop\{settings.json, voxen.db, voxen.db-wal, voxen.db-shm, models\}` and WebView2 data under `%LOCALAPPDATA%\com.voxen.desktop\EBWebView`.
- Verified all four pages via screenshots (see `validation/`): Dashboard shows detected RTX 4060 Ti 8 GB / CUDA detected / model not downloaded / 0 sessions / SQLite WAL schema v1; Live and History show honest idle/empty states; Settings renders persisted controls.
- Changed theme to Light and clicked Save; UI switched theme, success notice displayed, and `settings.json` contained `"theme": "light"`.
- Clicked Reset defaults; `settings.json` returned to `"theme": "system"`.
- Closed the app cleanly and confirmed process exit.

### Test coverage in Phase 1

- Settings: defaults, JSON round-trip, missing-field defaults, sanitize/clamp/repair invalid values, missing-file load, save/reload, overwrite, corrupt-file backup fallback.
- Storage: WAL + schema v1 initialization, idempotent migration, required tables/indexes, session ordering/preview, cascade delete, file size/path info.
- Models: registry metadata, default/auto/companion/unknown selection, install-state classification (missing/size mismatch/installed), missing directory handling.
- Platform: GPU CSV parsing (single/multiple/invalid), non-panicking probe, backend candidates.
- Error: serialization shape and codes.
- AppState: isolated-dir initialization creates settings/DB/models and reports schema/WAL.

---

## 7. Known limitations / open issues

1. **No Git repository/remote** exists despite the brief's `master`/`origin` statement. No commit was created; `.gitignore` is ready. The owner must connect the real GitHub repository before CI/branch workflow applies.
2. **Hardware mismatch:** validation machine is RTX 4060 Ti 8 GB / 32 GB RAM, not RTX 4060 8 GB / 16 GB. Phase 1 does not claim GPU inference performance; exact RTX 4060 validation is still required (Phase 2/7).
3. **No ASR/audio functionality yet:** transcription, capture, VAD, floating window, export/search/delete are later phases. UI currently shows settings-backed preferences and honest idle states.
4. **Settings for later phases are persisted, not yet enforced:** audio source selection/enumeration, model download/load, overlay window application, automatic transcript persistence, history limit application, and "start minimized" OS startup registration are saved now and will be wired in their phases. UI text states this explicitly.
5. **Model weights are not bundled/downloaded:** registry reports `Not downloaded`; Phase 2 implements consented download, progress, SHA-256 verification, and loading.
6. **Installer bundle not tested:** build used `tauri build -- --no-bundle`; NSIS bundling/tooling still needs a pass.
7. **No live GPU/audio integration tests in CI:** CI covers compilation/unit tests only; GPU/audio tests must run on the target machine.
8. **No project LICENSE file:** product license is an owner decision; third-party notices are present.
9. **App data written during smoke test:** local `%APPDATA%\com.voxen.desktop` contains default settings/SQLite from validation; harmless and user-local.

---

## 8. Blockers / pre-analysis for Phase 3 (application audio capture)

- Windows process-loopback requires `ActivateAudioInterfaceAsync` with `AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK`, `AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS` (target PID + include/exclude process tree), and `VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK`; it is distinct from endpoint loopback. Windows 11 26300 qualifies.
- Browser process capture covers all audio in that browser process tree (all tabs/windows), not a single tab; no public per-tab API exists. UI must display the exact scope.
- Need session enumeration (`IAudioSessionManager2`/`IAudioSessionControl2`) for discoverable app sources, PID restart/re-attach handling, device-change handling, silence synthesis/clocking, format conversion/resampling, and explicit failure states with **no silent fallback** to system loopback or microphone.
- Protected/DRM/exclusive-mode audio may be uncapturable; must surface an error.
These are detailed in `docs/development/PHASE_1_PLAN.md` §7 and will drive Phase 3 design.

---

## 9. Next phase plan (Phase 2 — Native ASR Engine)

1. **FFI spike against the installed header** (`include/nemo_speech/asr.h`): bindgen or hand-written `extern "C"` definitions for `nemo_speech_asr_create/destroy`, `streaming_recognize`, `stream_push_f32`, `stream_next`, `stream_finish`, `stream_close`, result accessors (`is_final`, `audio_processed`, transcript, confidence, words, languages), `recognition_options_default`, `last_error`, `version`. No invented symbols.
2. **Runtime packaging/loading:** decide how the NeMo-Speech.cpp Windows CUDA runtime (DLLs + `nemo_speech_asr_c.dll` + ggml/CUDA DLLs) is distributed/loaded; verify DLL search path, CUDA initialization errors, and CPU fallback configuration (`backend.gpu = -1` vs `0`).
3. **Dedicated inference worker thread:** build `AsrEngine` interface (Phase 1 design doc) skeleton with `NemoSpeechEngine`; push audio from bounded channel, pull results via `stream_next`, emit partial/final events with `is_final`/word timestamps; cancellation and clean shutdown (avoid double free/use-after-free).
4. **Model management:** explicit user-confirmed download of Nemotron Q8_0 GGUF with progress events, resumable/atomic write, SHA-256 verification against registry, license acceptance (`onboarding.modelNoticeAccepted`), load/unload state, errors; never bundle weights in installer.
5. **Acceptance test:** stream a local 16 kHz mono test WAV through the native engine and verify correct partial/final transcript events on the target GPU; run on exact RTX 4060 if available, otherwise record hardware mismatch. No Python inference service.
6. Add Rust integration tests for FFI-safe wrappers/error mapping and model download/checksum logic where hardware-independent.
