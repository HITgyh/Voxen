# Validation Evidence — Phase 1

Date: 2026-12-15
Machine: Windows 11 10.0.26300, Intel Core i5-13400F (10C/16T), 32 GB RAM,
NVIDIA GeForce RTX 4060 Ti 8 GB (driver 616.92).
Note: RTX 4060 Ti / 32 GB is the available validation machine, not the brief's RTX 4060 / 16 GB target.

## Automated checks

All commands were executed from the repository root and passed:

| Check | Command | Result |
|---|---|---|
| Frontend typecheck | `npm run typecheck` | Pass (0 errors) |
| Frontend production build | `npm run build` | Pass — `dist/` generated (38 modules, ~266 kB JS / ~31 kB CSS) |
| Rust format | `cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check` | Pass |
| Rust clippy | `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | Pass (0 warnings) |
| Rust unit tests | `cargo test --manifest-path src-tauri/Cargo.toml` | **23 passed; 0 failed** |
| Tauri release build | `npm run tauri build -- --no-bundle` | Pass — `src-tauri\target\release\voxen.exe` (11 MB) |

## Manual smoke test (release executable)

Command used (PowerShell): start `src-tauri\target\release\voxen.exe`, wait, capture screen, inspect
app data directory.

Observed:

- Process started and stayed alive (no immediate exit/crash).
- Created local data under `%APPDATA%\com.voxen.desktop\`:
  - `settings.json` (normalized defaults, version 1)
  - `voxen.db`, `voxen.db-wal`, `voxen.db-shm` (SQLite WAL mode initialized)
  - `models\` directory (empty; no model downloaded)
- Tauri WebView2 data created under `%LOCALAPPDATA%\com.voxen.desktop\EBWebView`.

### UI navigation and settings persistence

- Dashboard rendered real backend data: detected OS/CPU/RAM, `NVIDIA GeForce RTX 4060 Ti · 8 GB`,
  `CUDA detected`, model registry entry `Nemotron Speech Streaming EN 0.6B` with `Not downloaded`
  status, `0 sessions`, `SQLite · WAL · schema v1`.
- Settings page rendered persisted values; selecting **Light** theme and clicking **Save changes**
  switched the UI to the light theme, showed a success notice, and wrote `"theme": "light"` to
  `%APPDATA%\com.voxen.desktop\settings.json`.
- Clicking **Reset defaults** restored `"theme": "system"` in the settings file and returned the UI
  to the system theme.
- Live Transcript and History pages rendered their real empty/idle states (no fake transcript or
  metrics). History page queries SQLite and displays 0 sessions / 0 segments / schema v1.
- App process was closed cleanly (`CloseMainWindow`, exit confirmed).

### Screenshots

- `validation/phase1-dashboard.png` — Dashboard (dark theme, real detected hardware and model status)
- `validation/phase1-live.png` — Live Transcript shell (idle, no simulated captions)
- `validation/phase1-history.png` — History (real SQLite empty state)
- `validation/phase1-settings.png` — Settings (dark)
- `validation/phase1-settings-saved.png` — Settings after theme change + save (light theme, success notice)

Screenshots include the surrounding desktop/editor for capture; they are validation artifacts only.

## Not validated in Phase 1 (explicitly NOT TESTED)

- Native ASR / NeMo-Speech.cpp FFI / CUDA inference — Phase 2 (no GPU tests claimed).
- WASAPI loopback, process-loopback application capture, Silero VAD, audio pipeline — Phase 3.
- Live partial/final transcript reconciliation, session recording, floating subtitle window, export.
- Full NSIS installer bundle (`tauri build` without `--no-bundle`).
- RTX 4060 8 GB / 16 GB RAM target hardware; macOS.
