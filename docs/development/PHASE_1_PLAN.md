# Voxen — Phase 1 Implementation Plan (Windows Foundation)

Date: 2026-12-15
Phase: **Phase 1 — Project Foundation** (Windows-first; no macOS-specific implementation)
Status at plan creation: repository audit complete; implementation starting.

---

## 1. Repository and environment audit

| Check | Finding |
|---|---|
| Working tree before Phase 1 | Only `research/` (research deliverables + benchmark assets) and `RESEARCH_HANDOFF.md`. No application source, package manifest, Cargo manifest, or product config. |
| Git | `git status` → `fatal: not a git repository`; no `.git`, no `master` branch data, no `origin` remote. The handoff requirement describes GitHub/`master`/`origin`, but the actual directory has no Git metadata. **Do not fabricate a remote or rewrite history.** Phase 1 creates `.gitignore`; Git initialization/remote association is left for the owner (or can be initialized locally on `master` without a remote if requested). |
| Research docs reviewed | `research/ASR_MODEL_EVALUATION.md`, `research/architecture/ASR_ENGINE_DESIGN.md`, `research/architecture/COMPATIBILITY_MATRIX.md`, `RESEARCH_HANDOFF.md`, `research/benchmark/README.md` (all present; not modified). |
| Actual OS/CPU/RAM | Windows 11 Education 10.0.26300; Intel Core i5-13400F (10 cores / 16 threads); ~31.8 GiB visible RAM. **Target brief says 16 GB RAM; actual machine has 32 GB.** Recorded as an environment mismatch. |
| Actual GPU | NVIDIA GeForce RTX 4060 **Ti**, 8,188 MiB, driver 616.92, compute capability 8.9. **Not the target RTX 4060.** RTX 4060-specific benchmarks remain unmeasured; model/runtime conclusions are not claimed as RTX 4060 measurements. |
| Rust/MSVC | rustc/cargo 1.99.1 (`x86_64-pc-windows-msvc`); VS Build Tools 18 with MSVC 14.51; Windows SDK 10.0.26100.0. |
| Node | Node v24.11.1; npm 11.13.0; registry set to npmmirror; `pnpm` also installed. |
| Tauri CLI | Not installed globally (`cargo tauri` unavailable). Will be added as a project devDependency (`@tauri-apps/cli` 2.13.x). |
| NeMo-Speech.cpp | `research/benchmark/tools/nemo-speech/nemo-speech-0.3.1-windows-x86_64-cuda/` contains `include/nemo_speech/asr.h`, `bin/nemo_speech_asr_c.dll`, `bin/nemo_speech_asr.dll`, and `lib/nemo_speech_asr_c.lib`. Header inspected directly (opaque handles, `nemo_speech_asr_create`, streaming push/next/finish/close, result accessors, status enum, `nemo_speech_asr_last_error`). |
| Model assets | `research/benchmark/models/gguf/nemotron-speech-streaming-en-0.6b.q8_0.gguf` (699,872,960 bytes; SHA-256 `d9a01898d2a611c8764e23a1c2f45e70bbd5a425dc4de93692ac951dd603812d`) and Parakeet TDT 0.6B v3 Q8_0 GGUF exist in research. They are **not** bundled into the app installer. |

### Environment/handoff discrepancies to carry forward

1. **No Git repository or remote** exists despite the handoff's GitHub/`master`/`origin` statement. Phase 1 will add `.gitignore` and will not invent an `origin` URL.
2. **Hardware mismatch**: research and this machine are RTX 4060 Ti 8 GB / 32 GB RAM; the product brief asks for RTX 4060 8 GB / 16 GB RAM. Phase 1 detects and records the actual environment; RTX 4060 benchmarks remain a **blocker for claiming hardware targets** (must be re-run on the real target).
3. **Phase 3 audio-capture dependency**: Windows process-loopback is not implemented in Phase 1; its API constraints are analyzed in §7.

---

## 2. Phase 1 objectives and non-goals

### Objectives (acceptance from brief §16 Phase 1)

- Tauri 2 project with React + TypeScript + Vite frontend and Rust backend.
- Application navigation and a polished design system (dark/light themes, system-font-first, offline-friendly).
- Basic **real** settings persistence (JSON file, atomic write) through Rust commands.
- **SQLite initialization** (bundled SQLite via `rusqlite`, WAL mode, schema migration v1 for sessions / transcript_segments / transcript_words).
- Model registry foundation with model availability detection (no model download/loading yet).
- Platform/environment probe (Windows host, CPU/RAM, CUDA GPU detection through `nvidia-smi` with graceful fallback) with a platform-independent trait/module boundary.
- Windows build configuration (`tauri.conf.json`, capabilities, icons, bundle metadata).
- Unit tests for Phase 1 core: settings round-trip, database operations, model registry, error serialization.
- Frontend typecheck/build; Rust fmt/clippy/test; Windows CI workflow.
- Documentation (README, Phase 1 report, third-party/license notices).

### Non-goals for Phase 1 (explicitly deferred)

- No NeMo-Speech.cpp FFI/streaming, model download, CUDA runtime initialization (Phase 2).
- No WASAPI capture, process enumeration, Silero VAD, audio buffering (Phase 3).
- No live transcript reconciliation or session recording UI wiring beyond the shell (Phase 4).
- No floating subtitle window (Phase 5); settings schema reserves overlay preferences.
- No history export/delete/search wiring beyond real storage listing foundation (Phase 6).
- No macOS code, ScreenCaptureKit, Metal, Core ML, or macOS packaging.
- No LLM/translation/cloud features.

---

## 3. Architecture for Phase 1

```
Voxen root
├── package.json, vite.config.ts, tsconfig*.json, index.html
├── src/                              # React + TS
│   ├── app/App.tsx, AppShell.tsx, routes.ts
│   ├── components/                   # Button, Card, Select, Toggle, StatusPill, Icon, EmptyState, ...
│   ├── features/
│   │   ├── dashboard/DashboardPage.tsx
│   │   ├── transcription/LivePage.tsx
│   │   ├── history/HistoryPage.tsx
│   │   ├── settings/SettingsPage.tsx
│   │   └── overlay/                  # Phase 5 placeholder only if needed; no empty module -> skip now
│   ├── hooks/useSettings.ts, useBackendStatus.ts, useTheme.ts
│   ├── stores/AppStore.tsx           # settings + env + db status state
│   ├── services/tauri.ts             # typed invoke wrappers matching Rust commands
│   ├── styles/                       # tokens.css, global.css, components.css
│   └── main.tsx
├── src-tauri/
│   ├── Cargo.toml, build.rs, tauri.conf.json
│   ├── capabilities/default.json
│   ├── icons/
│   └── src/
│       ├── main.rs
│       ├── lib.rs                    # Tauri builder, state initialization, command registration
│       ├── error.rs                  # AppError + Serialize + code
│       ├── settings/
│       │   ├── mod.rs                # AppSettings schema, defaults, validation
│       │   └── store.rs              # atomic JSON persistence + unit tests
│       ├── storage/
│       │   ├── mod.rs                # Database::open, migrations, WAL, session queries
│       │   └── models.rs             # SessionSummary / StorageInfo DTOs
│       ├── models/
│       │   └── mod.rs                # ModelRegistry descriptors, availability/size checks, auto-select
│       ├── platform/
│       │   ├── mod.rs                # trait EnvironmentProbe + common DTOs
│       │   └── windows.rs            # Windows implementation (sysinfo + nvidia-smi probe)
│       └── commands/
│           ├── mod.rs
│           ├── app.rs                # get_app_info, get_environment, get_backend_status
│           ├── settings.rs           # get_settings, save_settings, reset_settings, open_data_dir
│           ├── storage.rs            # get_storage_info, list_sessions
│           └── models.rs             # list_models, get_model_status
├── docs/development/PHASE_1_PLAN.md, docs/development/PHASE_1_REPORT.md
├── validation/                       # scripts/notes for later hardware validation (no fake results)
├── scripts/                          # helper scripts (e.g. check.ps1)
├── licenses/                         # NVIDIA Open Model License snapshot + notices
├── THIRD_PARTY_NOTICES.md
├── README.md, .gitignore
└── .github/workflows/ci.yml
```

### 3.1 Rust core state

- `AppPaths`: `config_dir`, `data_dir`, `settings_path`, `database_path`, `models_dir` (resolved from Tauri path resolver in production; explicit paths in unit tests).
- `AppState` managed by Tauri: `RwLock<AppSettings>`, `Mutex<Database>`, `ModelRegistry`, cached `EnvironmentInfo`.
- Commands are thin wrappers; core modules (`settings::store`, `storage`, `models`, `platform`) are plain Rust and unit-testable without a Tauri runtime.
- Error model: `AppError { code: &'static str/String, message: String }` implements `serde::Serialize` so frontend receives structured errors `{ code, message }`.

### 3.2 Settings schema (`camelCase` JSON, versioned)

- `version: u32` (1)
- `theme`: `system | dark | light`
- `language`: `"en"` (only `en` selectable in v1; validated)
- `audio`: `mode: application | device | system`, `deviceId`, `applicationId`, `applicationName` (persisted now; capture in Phase 3)
- `model`: `selection: auto | <model_id>`, `preferredModelId`
- `inference`: `backend: auto | cuda | cpu`, `deviceIndex: 0`
- `subtitle`: `fontFamily`, `fontSize`, `fontColor`, `backgroundColor`, `backgroundOpacity`, `windowOpacity`, `width`, `height`, `clickThrough`
- `storage`: `persistSessions: true`, `historyLimit` (stored; retention policy wired in Phase 6)
- `startup`: `startMinimized: false` (persisted; OS autostart wiring deferred and clearly labelled in UI until implemented)
- `onboarding`: `modelNoticeAccepted: false`

Validation clamps ranges (font size 12–96, opacity 0–1, width/height bounds, language `en`, model id must exist in registry or `auto`). Unknown JSON fields ignored; missing fields filled by defaults (`#[serde(default)]`). Writes use temp file + rename in the same directory (Windows-safe replace via `fs::rename` after removing/backup if needed), creating parent dirs.

### 3.3 SQLite schema (migration v1)

```sql
PRAGMA journal_mode=WAL;
PRAGMA foreign_keys=ON;
PRAGMA synchronous=NORMAL;
PRAGMA busy_timeout=5000;

CREATE TABLE IF NOT EXISTS schema_migrations (version INTEGER PRIMARY KEY, applied_at INTEGER NOT NULL);

CREATE TABLE IF NOT EXISTS sessions (
  id TEXT PRIMARY KEY,
  title TEXT NOT NULL,
  source_application TEXT,
  started_at INTEGER NOT NULL,
  ended_at INTEGER,
  duration_ms INTEGER,
  model_id TEXT,
  created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS transcript_segments (
  id TEXT PRIMARY KEY,
  session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
  segment_index INTEGER NOT NULL,
  text TEXT NOT NULL,
  start_ms INTEGER,
  end_ms INTEGER,
  created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS transcript_words (
  id TEXT PRIMARY KEY,
  segment_id TEXT NOT NULL REFERENCES transcript_segments(id) ON DELETE CASCADE,
  word_index INTEGER NOT NULL,
  text TEXT NOT NULL,
  start_ms INTEGER,
  end_ms INTEGER,
  confidence REAL
);
CREATE INDEX IF NOT EXISTS idx_sessions_started_at ON sessions(started_at DESC);
CREATE INDEX IF NOT EXISTS idx_segments_session ON transcript_segments(session_id, segment_index);
CREATE INDEX IF NOT EXISTS idx_words_segment ON transcript_words(segment_id, word_index);
```

Phase 1 implements `open`/`migrate`/`storage_info`/`list_sessions` and tests with in-memory and temp-file databases. Insert/export operations are added when transcript persistence is wired in Phase 4/6, with schema tests already covering foreign keys/cascade.

### 3.4 Model registry (Phase 1 metadata only)

Embedded descriptors (no 700 MB weights in the repo/installer):

| id | display | role | quantization | runtime | license | expected bytes | SHA-256 |
|---|---|---|---|---|---:|---|
| `nemotron-streaming-en-0.6b-q8_0` | Nemotron Speech Streaming EN 0.6B | primary live engine | Q8_0 | NeMo-Speech.cpp v0.3.1 (CUDA/Metal/CPU builds) | NVIDIA Open Model License | 699,872,960 | `d9a01898…603812d` |
| `parakeet-tdt-0.6b-v3-q8_0` | Parakeet TDT 0.6B v3 | optional accuracy/companion | Q8_0 | NeMo-Speech.cpp v0.3.1 (offline only) | CC-BY-4.0 | 713,975,456 | `e3880d0a…7f4d32e` |

- Descriptor includes source URLs (official NVIDIA Hugging Face + ModelScope mirror for regions where HF is unreachable), license name/URL, streaming flag, languages, notes.
- Availability check in `<data_dir>/models/` (or `VOXEN_MODELS_DIR` override for development): exists + byte size; missing/size mismatch reported. Full SHA-256 verification occurs on download/import in Phase 2 (the app does not read a 700 MB file at startup just to status-check).
- Automatic model selection returns the primary Nemotron model; manual selection is validated against the registry; Phase 2 will actually load it.

### 3.5 Frontend design system and pages

- Design language: dark-first neutral surfaces, warm amber/cyan accent (single accent), system font stack (`Segoe UI Variable`, `Segoe UI`, sans-serif), monospace for timestamps/IDs, 8 px spacing grid, subtle borders, toast/status pills, reduced-motion support, responsive sidebar collapsing with window width.
- CSS custom properties for light/dark themes; theme applied via `data-theme` on `<html>` with `system` following `prefers-color-scheme`.
- Pages (navigation via simple state router; no extra router dependency needed for 4 pages):
  - **Dashboard**: app identity/tagline; live status hero (not capturing; Phase 3 indicator), selected audio source (from settings), selected model + availability badge, backend status (CUDA detected/CPU fallback; actual GPU name from probe), storage status (SQLite path/schema version), recent sessions from SQLite (empty state if none), quick links.
  - **Live Transcription**: polished transcript workspace shell with session header (source, model, status "Idle"), transcript panel empty state explaining capture begins in Phase 3 (honest, no fake transcript/metrics), right-side session/diagnostics rail showing real environment + model status and `—` for not-yet-measured latency/RTF. No simulated stream data.
  - **History**: real `list_sessions` query; empty state; table layout ready; search input filters loaded sessions client-side (no fake rows); export/delete actions deferred to Phase 6 with disabled affordances? Better show only implemented actions; avoid dead buttons. Display "Session history will populate after live transcription sessions are saved (Phase 4/6)."
  - **Settings**: real forms bound to persisted settings — Appearance (theme), Language (en), Audio source preference placeholder fields reflecting Phase 3 options (saved only, labelled), Model selection (auto/manual registry list), Inference backend (auto/CUDA/CPU), Subtitle defaults (font size, colors, opacity — saved for Phase 5), Startup/start-minimized preference labelled as applying when startup wiring lands, Storage path + open-folder command, Reset to defaults. Save is explicit with validation/error handling and success feedback.
- All backend calls typed in `src/services/tauri.ts`; React context store loads settings/environment/db/status on start, handles backend-unavailable errors gracefully in browser-only dev.

### 3.6 Tauri configuration

- `productName: Voxen`, `identifier: com.voxen.desktop`, `version: 0.1.0`.
- Main window 1280×820, min 1024×680, title "Voxen", centered, custom app background color matching theme; Phase 5 overlay window not created yet.
- `frontendDist: ../dist`, `devUrl: http://localhost:1420`, `beforeDevCommand: npm run dev`, `beforeBuildCommand: npm run build`.
- Capabilities: `core:default` only for Phase 1 (plus `dialog`/`opener` only if added; avoid unnecessary permissions). File paths are resolved in Rust; frontend never gets arbitrary filesystem access.
- Bundle target Windows (nsis/msi optional; `--no-bundle` build verified locally if installer tooling needs network); icons generated from a local Voxen SVG mark.

---

## 4. Implementation sequence and milestones

1. **M1 — Scaffold**: create `package.json`, Vite/TS config, React entry, Tauri Cargo project, `tauri.conf.json`, capabilities, icons, `.gitignore`; verify `npm install`, `npm run build`, `cargo check`.
2. **M2 — Rust core**: `error`, `settings`, `storage` (SQLite), `models`, `platform` modules + unit tests; Tauri state setup and commands.
3. **M3 — Frontend**: design tokens/styles, app shell/sidebar/topbar, Dashboard/Live/History/Settings pages, typed Tauri service, store/hooks; wire real commands; build/typecheck.
4. **M4 — Integration & QA**: `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`, `npm run typecheck`, `npm run build`, `npm run tauri build -- --no-bundle`; launch app smoke check; add CI workflow and docs (`README.md`, `docs/development/PHASE_1_REPORT.md`, `THIRD_PARTY_NOTICES.md`, `licenses/`).
5. **M5 — Report**: list files, architecture, dependencies, commands, tests, limitations, Phase 2 plan.

---

## 5. Test plan (Phase 1)

### Rust unit tests
- Settings: defaults; JSON round-trip; invalid values clamped/rejected; atomic save/reload; missing file → defaults; reset.
- Storage: open creates file + parent dir; WAL mode active; migration v1 applied exactly once; schema tables/indexes exist; foreign key cascade works; `storage_info` counts; `list_sessions` ordering/empty.
- Models: registry contains primary Nemotron; auto-select; availability missing / size mismatch / installed (temp dir with small fake file? Size check would fail for fake file; test the classifier function with custom expected size or status helper); unknown model id rejected.
- Error: serialization shape `{ code, message }`.
- Platform: DTO serialization; probe does not panic when nvidia-smi missing (injectable command runner for test).

### Frontend
- `tsc --noEmit` typecheck; Vite production build.
- No JS unit-test framework required for Phase 1 unless a test runner is added; if added, use Vitest for settings formatters/validators. Keep dependency count minimal; TypeScript strict mode + build is baseline.

### Integration/smoke
- `cargo test` (no GPU required); `cargo clippy --all-targets -- -D warnings`.
- Build release executable via Tauri (`--no-bundle` if installer tooling unavailable); launch executable briefly and confirm process stays alive and creates app data dir/settings/DB (can inspect `%APPDATA%`/`%LOCALAPPDATA%` paths).
- Hardware-dependent ASR/GPU inference tests are **not** part of Phase 1 and will not be reported as passed.

### CI (`.github/workflows/ci.yml`)
Windows runner: checkout; setup Node 24 + Rust stable; `npm ci`; `npm run typecheck`; `npm run build`; `cargo fmt --all -- --check`; `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`; `cargo test --manifest-path src-tauri/Cargo.toml`; `npm run tauri build -- --no-bundle`. GPU tests excluded by design and documented.

---

## 6. Phase 1 acceptance mapping

| Brief acceptance | Implementation evidence |
|---|---|
| Application starts and builds on Windows | Release build (`tauri build -- --no-bundle`), smoke launch, unit tests/clippy/typecheck outputs recorded in Phase 1 report. |
| Tauri 2 + React + TS + Vite | Versions recorded in `package.json` / `Cargo.toml` / lockfiles. |
| Navigation | Dashboard / Live / History / Settings reachable via sidebar. |
| Design system | Tokens, components, light/dark, empty/status states. |
| Basic settings persistence | Rust JSON store + `get_settings`/`save_settings`/`reset_settings` commands + tests + UI forms. |
| SQLite initialization | rusqlite bundled, WAL, migration v1, storage info + tests. |
| Windows build configuration | `tauri.conf.json`, capabilities, icons, `.gitignore`, CI workflow. |
| Research preserved | No edits to `research/` or `RESEARCH_HANDOFF.md`. |

---

## 7. Blockers and technical risks

### Phase 1 blockers
- **No Git repository/remote**: cannot check out `master`/`origin` or follow branch workflow as written. Proceeding without history rewrite; `.gitignore` added; owner must initialize/attach the real remote.
- **Tauri CLI/installer tooling**: CLI is not installed; install as devDependency. Windows NSIS/MSI bundling may download tooling; `--no-bundle` build avoids network/bundler blockers while still verifying compilation. If bundle is required, permit tool downloads.
- **Hardware mismatch**: RTX 4060 Ti 8 GB / 32 GB RAM vs requested RTX 4060 8 GB / 16 GB. Phase 1 detects actual hardware; performance acceptance targets cannot be claimed until validation on the exact RTX 4060 machine.
- **Crate/npm network**: npm uses npmmirror; Cargo index reachable. If a crate/package fails to fetch, document and pin an alternative version/mirror.

### Windows application-level audio capture blockers (Phase 3 pre-analysis)
1. **Process-loopback API is Windows 10 20348+/Windows 11 only** (target Windows 11 26300 qualifies). It requires `ActivateAudioInterfaceAsync` with `AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK`, `AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS` (`TargetProcessId`, include/exclude process tree), and the virtual device ID `VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK` from `audioclient.h`/`mmdeviceapi.h`. It is **not** the same as endpoint loopback (`AUDCLNT_STREAMFLAGS_LOOPBACK`), which captures all audio mixed to a render endpoint. Must be implemented as a separate, explicitly labelled source mode.
2. **What "application capture" means for browser processes**: process loopback targets a process tree (e.g., `chrome.exe`/`msedge.exe`), so it captures audio from all tabs/windows of that browser process tree, not a single tab. True per-tab capture has no public Windows API; Closest reliable behavior is selecting the browser process (or a dedicated app process) and clearly showing "Capturing: <process name> (all audio in this app, including other tabs)". This must be documented in UI and help.
3. **Process discovery/activation limits**: enumerating "apps producing audio" needs audio session enumeration (`IAudioSessionManager2`/`IAudioSessionControl2` → PID, display name) over render devices; some apps create sessions only when playing, some use child processes, and UWP/packaged apps have process trees. The user-visible list must refresh and handle process exit/restart/PID changes; if a selected app stops, capture must show a clear interrupted state (and optionally reattach to a same-named new process only with explicit user consent).
4. **Audio formats and resampling**: process loopback has format constraints (commonly 48 kHz; specific channel layouts/bit depth allowed); 16 kHz mono f32 for ASR requires downmix/resampling (Phase 3). VAD/endpointing (Silero ONNX) and the 160 ms model chunk are distinct timing concerns.
5. **Silent periods and stream timing**: loopback may deliver no packets when the app is silent; Voxen must synthesize silence/advance timestamps so endpointing and 20 ms frames remain correct.
6. **Protected/exclusive audio**: DRM/protected content, exclusive-mode output, and some games may not be capturable by loopback; must surface a clear error/status instead of silent fallback.
7. **No silent fallback**: if process-specific capture activation fails, the app must not silently switch to system-wide loopback or microphone; it must show the failure and let the user explicitly choose another source. Device/system loopback will be offered as separately labelled options.
8. **Phase 1 limitation**: none of the above is implemented yet; Phase 1 only persists the user's audio-source preference and displays capture state as not active.

---

## 8. Phase 2 preview (not started in Phase 1)

- Rust FFI bindings to the actual installed `asr.h` (`nemo_speech_asr_create`, streaming push/next/finish/close, result accessors, last_error), loaded from bundled/installed runtime DLLs; dedicated worker thread; CUDA detection via backend config `gpu: 0` vs `-1`.
- Model download with explicit user consent, progress events, SHA-256 verification, storage under app data dir; load/unload lifecycle; stream event bridge into Rust transcript state; file-based streaming acceptance test.
- No Python inference service, no general-purpose LLM.
