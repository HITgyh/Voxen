<p align="center">
  <img src="src-tauri/icons/128x128.png" alt="Voxen logo" width="96" height="96" />
</p>

<h1 align="center">Voxen</h1>

<p align="center"><strong>Listen locally. Transcribe instantly.</strong></p>

<p align="center">
  Local-first, real-time English speech recognition for Windows. Capture one application's audio,
  transcribe it on-device, and read live captions without cloud ASR, accounts, or a general-purpose LLM.
</p>

> **Status:** Windows 11 x64 desktop application, Phases 1–8 and the Dashboard/audio-source UI
> refinement complete. The initial supported release target is **Windows 11 (x64)**. macOS is not
> supported; see [Known limitations](#known-limitations).

## Key features

- **Local real-time English transcription** — NeMo-Speech.cpp v0.3.1 C ABI via Rust FFI with
  NVIDIA CUDA acceleration (explicit CPU fallback is also available) and Nemotron Streaming EN
  0.6B Q8_0.
- **Application-specific audio capture** — Windows WASAPI process-tree loopback captures only the
  selected application and its child processes. It never falls back to system-wide audio or a
  microphone.
- **Audio device-change resilience** — native `IMMNotificationClient` monitoring, probe-only
  Process Loopback rebuild when actually invalidated, bounded retries, explicit recovery states,
  and audio-gap accounting while preserving the session and ASR model.
- **Partial + final transcripts** — Silero VAD v5 (ONNX Runtime, CPU) segments speech with
  pre-roll/post-roll and endpoint silence; provisional text updates in place and final segments are
  immutable.
- **Local library** — SQLite WAL persistence, schema migrations, FTS5 full-text search, session
  rename/description/tags, segment editing with original-ASR preservation, and TXT / SRT / WebVTT /
  JSON export.
- **Floating subtitles** — a separate transparent, always-on-top, resizable overlay with a minimal
  surface (small hide button, top drag strip, native resize grip, selectable text). All appearance
  and behavior options live in **Settings → Subtitles**.
- **Quick Panel** — a compact three-function desktop panel: source selection, Start/Stop
  Transcription, and Show/Hide Floating Subtitles.
- **Windows integration** — system tray, global shortcuts, startup registration, single-instance
  guard, minimize-to-tray behavior, and remembered window/overlay positions.
- **Localization** — English (`en-US`) and Simplified Chinese (`zh-CN`) interface, synchronized
  across main window, Quick Panel, overlay, tray, notifications, and dialogs. Speech recognition
  remains English.
- **Custom vocabulary** — manual entries, six subject categories, CSV/JSON import/export, and
  conservative whole-word post-processing on final transcript text without overwriting raw ASR
  output.
- **Model Manager** — explicit NVIDIA Open Model License acceptance, download progress/cancel,
  SHA-256 verification, load/unload lifecycle, and corrupt-model recovery. Model weights are
  downloaded on demand and are not bundled.
- **Privacy by default** — no telemetry, accounts, cloud transcription, or network dependency at
  runtime beyond explicit model downloads.

## Screenshots

| Dashboard & diagnostics | Live Transcript |
| --- | --- |
| ![Voxen Dashboard](docs/images/dashboard.png) | ![Voxen Live Transcript](docs/images/live-transcript.png) |

| Quick Panel | Floating subtitles |
| --- | --- |
| ![Voxen Quick Panel](docs/images/quick-panel.png) | ![Voxen floating subtitles](docs/images/floating-subtitles.png) |

More: [expanded diagnostics](docs/images/diagnostics.png).

## Supported platforms

- **Windows 11 x64** — initial supported release target (`x86_64-pc-windows-msvc`).
- Windows 10 build 20348+ is required by WASAPI process loopback for the capture path.
- **Not supported:** macOS, Linux, Windows ARM64. Parts of the architecture are platform-bounded,
  but no macOS build or support is provided.

## System requirements

- Windows 11 x64 (Windows 10 build 20348+ minimum for process loopback)
- Microsoft Edge WebView2 Runtime (included with Windows 11)
- NVIDIA GPU with a current NVIDIA driver for CUDA inference (CPU inference fallback is supported)
- ~1.5 GB free disk space (approximately 630 MB bundled native runtime + ~700 MB downloaded model,
  plus local transcripts)
- No separate CUDA Toolkit or Visual Studio installation is required to **run** the release
  installer: the release NSIS installer bundles the NeMo-Speech.cpp v0.3.1 Windows x64 CUDA
  runtime DLLs (including CUDA runtime/cuBLAS libraries redistributed under NVIDIA's CUDA EULA)
  and ONNX Runtime. A compatible NVIDIA GPU driver is still required for CUDA.

## Installation

### From GitHub Releases

1. Open **GitHub → Releases** and select a published version.
2. Download the Windows installer (for example `Voxen_0.1.0_x64-setup.exe`) and
   `SHA256SUMS.txt`.
3. Optionally verify the download in PowerShell:

   ```powershell
   Get-FileHash .\Voxen_0.1.0_x64-setup.exe -Algorithm SHA256
   Get-Content .\SHA256SUMS.txt
   ```

4. Run the NSIS installer. It installs per-user (`installMode: currentUser`).

> **Unsigned installer notice:** release builds are currently **not code-signed**. Windows
> SmartScreen may show an “Unknown publisher” warning; the project does not ask you to disable
> Windows security protections. Code signing is a future release-infrastructure task.
>
> **Clean-machine validation:** local NSIS build and payload verification are performed during
> release preparation, but installation on a fresh clean Windows VM is still pending first-release
> validation. Treat the first beta as early-access software.

## First-run setup

1. Launch **Voxen** from the Start menu.
2. Open **Settings → Models** (or the Dashboard’s **Open Model Manager**) and review the
   **NVIDIA Open Model License** for **Nemotron Speech Streaming EN 0.6B**. Accept the license,
   then download and verify the Q8_0 model (~700 MB). Model weights are never shipped inside the
   installer.
3. Open **Live Transcript**. Start audio playback in the application you want to transcribe
   (for example a browser playing a video). Voxen lists applications with Windows audio sessions.
4. Select an application (clicking it immediately saves it as the selected source), then press
   **Start Listening**.
5. Optionally press **Show Floating Subtitles** and minimize Voxen. Floating subtitles stay above
   normal windows; drag the slim top strip to move them, use the bottom-right grip to resize, and
   use the small close `×` to hide them (capture continues).

Model downloads are the only runtime network operation and are initiated explicitly by the user in
Model Manager. If the NeMo runtime was not found, for example in an un-staged development build,
see [Installation Guide](docs/INSTALLATION_GUIDE.md).

## Model download

- **Primary live engine:** `Nemotron Streaming EN 0.6B` Q8_0 GGUF
  (`699,872,960` bytes, SHA-256
  `d9a01898d2a611c8764e23a1c2f45e70bbd5a425dc4de93692ac951dd603812d`), distributed under the
  **NVIDIA Open Model License**. The license text snapshot is in
  [`licenses/NVIDIA-Open-Model-License.html`](licenses/NVIDIA-Open-Model-License.html).
  Download sources are configured in the app registry (ModelScope mirror / Hugging Face).
- **Optional companion:** `Parakeet TDT 0.6B v3` Q8_0 GGUF is registered and downloadable under
  CC-BY-4.0, but inference is explicitly **not implemented** for it in this build.
- Downloads go to a temporary `.partial` file, are verified for exact size and SHA-256, and are
  atomically installed. Partial downloads are never loaded.
- Model files are stored in the per-user application data directory
  (`%APPDATA%\com.voxen.desktop\models` by default, or `VOXEN_MODELS_DIR` if set).

## Basic usage

1. **Choose an app:** Live Transcript shows available applications in a clickable list with
   friendly names. The first available app is selected automatically only when no source has ever
   been saved; a valid saved source is preserved; an unavailable saved source shows a warning and
   is never silently replaced.
2. **Start/stop:** one primary **Start/Stop Listening** button controls capture. Changing the
   source while recording is blocked; stop first. If the selected app exits, capture stops with a
   visible error and Voxen does not switch sources.
3. **Floating subtitles:** toggle Show/Hide from Live Transcript, Quick Panel, or the tray. The
   overlay is controlled from **Settings → Subtitles** (display mode, previous sentence, follow
   latest, auto-scroll, always-on-top, click-through, typography, colors, opacity, size/layout).
4. **Quick Panel:** open from the sidebar or tray (`Open Quick Panel`) for a compact source
   selector, Start/Stop Transcription, Show/Hide Floating Subtitles, and Settings/language access.
   Hiding Quick Panel never stops capture.
5. **History:** sessions and confirmed segments are saved automatically. Search with FTS5, filter
   by app/model/date/tag/status, open the transcript viewer, edit display text while preserving the
   original ASR text, and export TXT / SRT / VTT / JSON.
6. **Vocabulary:** add terms in Settings → Vocabulary to apply conservative canonical spelling to
   final transcript text. Raw ASR text and word timestamps remain stored separately.

See the [User Guide](docs/USER_GUIDE.md) for detailed workflows and shortcuts.

## Audio capture explanation

Voxen captures a single selected application through Windows **WASAPI Process Loopback**
(`ActivateAudioInterfaceAsync` with `AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK` and
`PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE`). The scope is the selected process and its
child processes only. Voxen does **not** implement or fall back to:

- microphone capture,
- system-wide/default-device loopback,
- virtual audio cable capture,
- automatic switching to another application.

Applications are identified by executable path, PID, and process creation timestamp so PID reuse
is not mistaken for the original target. When Windows reports an output-device change, Voxen probes
whether current Process Loopback capture remains valid and rebuilds only when needed, with bounded
retries and explicit states. Protected/DRM audio may be silent or unavailable; Voxen reports
silence/diagnostics rather than bypassing protection.

Audio is processed locally: 48 kHz input is downmixed/resampled to 16 kHz mono float32, bounded in a
30 s in-memory ring buffer (no disk audio spooling), segmented by Silero VAD, and streamed in
160 ms chunks to the local ASR engine.

## Language support

- **Speech recognition language:** English only (Nemotron Streaming EN 0.6B).
- **Interface languages:** English (`en-US`, default) and Simplified Chinese (`zh-CN`), selectable
  in Settings → General or Quick Panel, persisted locally, and synchronized live across windows,
  tray tooltips/menus, notifications, and dialogs.
- Recognized English transcripts are never translated or rewritten by localization.

## Technical architecture

- **Desktop shell:** Tauri 2 with declarative `main`, `overlay`, and `quick-panel` windows.
- **Frontend:** React 19, TypeScript 7, Vite 8, i18next/react-i18next, hand-built design tokens and
  CSS (no external runtime assets).
- **Backend:** Rust with Tauri commands/events, SQLite (`rusqlite` bundled) WAL + FTS5, serde DTOs,
  and Windows APIs via the `windows` crate.
- **ASR:** Rust dynamic FFI (`libloading`) to NeMo-Speech.cpp v0.3.1 C ABI on a dedicated worker
  thread; cached runtime library prevents ggml reload crashes across unload/load.
- **VAD:** Silero VAD v5 ONNX on CPU through ONNX Runtime (`ort` dynamic loading); bundled small
  model + DLL resources.
- **Audio pipeline:** capture thread → bounded ring buffer → processing/VAD → bounded ASR queue;
  persistence runs on a dedicated worker so capture/ASR threads never block on database I/O.
- **Recovery:** capture supervisor preserves the ASR live job/session across device-change rebuilds;
  target exit and fatal errors finalize sessions explicitly.
- **Release packaging:** Tauri NSIS per-user installer; release workflow stages/verifies the
  NeMo-Speech.cpp runtime, Silero VAD and ONNX Runtime resources, and builds on `windows-latest`.

See [Architecture](docs/ARCHITECTURE.md) and the [Development reports](docs/development/).

## Privacy and local processing

Voxen is local-first:

- No Voxen account, telemetry, analytics, cloud ASR, or automatic upload.
- Audio is processed in memory and is not written to disk by Voxen.
- Transcripts, settings, vocabulary, and models are stored locally under the per-user app config
  and data directories (`%APPDATA%\com.voxen.desktop\` by default).
- Model downloads are explicit user actions from configured public model hosts; checksums are
  verified locally.
- Floating subtitle and Quick Panel windows read local backend state only.

Read the full [Privacy and Data Policy](docs/PRIVACY_AND_DATA_POLICY.md).

## Dependencies and licenses

Third-party components have their own licenses, independent of any license chosen for Voxen's own
source code:

- **NeMo-Speech.cpp v0.3.1** — Apache-2.0 (with bundled third-party notices); CUDA runtime/cuBLAS
  libraries included under NVIDIA's CUDA Toolkit EULA redistribution terms. The release installer
  includes the upstream `LICENSE`, `NOTICE`, `THIRD_PARTY_NOTICES.md`, and CUDA EULA texts.
- **Silero VAD v5 ONNX model** — MIT, bundled at `src-tauri/resources/vad/`.
- **ONNX Runtime 1.28.2** — MIT, bundled at `src-tauri/resources/onnxruntime/`.
- **Nemotron Speech Streaming EN 0.6B** — NVIDIA Open Model License, downloaded separately (not
  bundled).
- **Parakeet TDT 0.6B v3** — CC-BY-4.0, optional registered download (inference not implemented).
- **Tauri 2 / React / Vite / TypeScript / Rust crates** — permissive open-source licenses; exact
  versions in `package-lock.json` and `src-tauri/Cargo.lock`.

See [Dependency Manifest](docs/DEPENDENCY_MANIFEST.md) and
[`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) for sources, versions, hashes, redistribution
terms, and validation status.

### Project license status

**Voxen's own application source currently has no selected software license and no `LICENSE` file
has been created.** Do not assume the repository is open source until the project owner chooses and
commits a license. Common options include MIT, Apache-2.0, GPL-3.0, or a proprietary/all-rights-
reserved notice; the choice affects source redistribution obligations and patent terms but does not
override third-party licenses above. The decision is intentionally left to the project owner.

## Known limitations

- **Windows-only initial release** — macOS/Linux are not implemented or supported.
- **English ASR only** — the interface localizes to zh-CN, but recognition remains English.
- **No microphone/system-wide capture** — only a selected application process tree; no fallback.
- **No audio disk spooling** — a bounded in-memory ring buffer is used; overflow is reported.
- **Parakeet inference not implemented** — it is registered/downloadable only.
- **No native vocabulary biasing** — the NeMo-Speech.cpp v0.3.1 C ABI exposes no hotword API;
  vocabulary is conservative post-processing on final text only.
- **No speaker diarization, summaries, online translation, subtitle translation, or automatic
  video playback control.**
- **Overlay background blur not implemented** — transparent WebView2 windows do not reliably
  composite Windows desktop backdrop blur; use background/window opacity instead.
- **Protected/DRM audio** may be silent or unavailable through process loopback; reported through
  diagnostics rather than bypassed.
- **Unsigned installer / pending clean-machine validation** — see Installation notes.
- **Hardware-dependent CUDA/audio integration tests** are `#[ignore]`d and require an NVIDIA GPU
  plus Windows audio endpoints; hosted GitHub CI reports them as skipped, not passed.

## Development setup

Prerequisites:

- Windows 11 x64
- Node.js 24+ and npm
- Rust stable toolchain (`x86_64-pc-windows-msvc`, `rust-version = 1.92` in `src-tauri/Cargo.toml`)
- Visual Studio Build Tools with **Desktop development with C++** and Windows SDK
- Microsoft Edge WebView2 Runtime
- NVIDIA GPU driver for CUDA testing (optional for CPU/tests)

```powershell
# Install exact frontend dependencies from the lockfile
npm ci

# Run the desktop app in development (Vite + Tauri)
npm run tauri dev

# Local NeMo runtime for development:
#  - place the official v0.3.1 Windows x64 CUDA runtime in research/benchmark/tools/nemo-speech/...
#    (ignored by Git), or
#  - run scripts/install-nemo-runtime.ps1, or
#  - set VOXEN_NEMO_RUNTIME_DIR.
```

## Building from source

```powershell
# Quality checks
npm run test:scripts
npm run version:check
npm run typecheck
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
powershell -ExecutionPolicy Bypass -File scripts/check.ps1

# Release executable without installer (runtime not staged)
npm run tauri build -- --no-bundle
# Output: src-tauri\target\release\voxen.exe

# Full Windows NSIS installer build (run after staging the verified runtime)
pwsh -NoProfile -File scripts/stage-nemo-runtime.ps1
npm run tauri build -- --bundles nsis
pwsh -NoProfile -File scripts/verify-release.ps1 -Tag v0.1.0
```

The release workflow performs these exact steps when a version tag is pushed. See
[Release Guide](docs/RELEASE_GUIDE.md) and [CI/CD Architecture](docs/CI_CD_ARCHITECTURE.md).

## Roadmap

Completed development history is preserved in [docs/development/](docs/development/). Near-term
release-engineering and quality items:

- Clean Windows VM installation validation and signed Windows releases.
- Long-session/soak hardening and additional accessibility polish.
- Optional Parakeet inference support behind the existing model registry.
- Future platform exploration only after the Windows release is stable; macOS is not currently
  supported.

## Contributing

Contributions are welcome once the repository license is selected. Until then, please open an issue
to discuss changes before preparing a pull request. Follow these rules:

- Keep ASR/capture/persistence behavior truthful; no simulated transcripts, fake metrics, or silent
  source fallback.
- Run `scripts/check.ps1` (or the full command list above) before submitting.
- Never commit model weights, downloaded datasets, audio recordings, personal paths, secrets,
  certificates, or signing keys.
- Preserve existing phase reports, validation procedures, and license/third-party notices.
- Follow the release process in [docs/RELEASE_GUIDE.md](docs/RELEASE_GUIDE.md); do not create or
  force-move tags casually.

## License information

- **Voxen application source:** no license selected yet; no `LICENSE` file is present. All rights
  are reserved by default until the project owner chooses a license.
- **Third-party components and models:** governed by their respective licenses documented in
  [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) and
  [docs/DEPENDENCY_MANIFEST.md](docs/DEPENDENCY_MANIFEST.md).
- Bundled upstream license texts are retained under `src-tauri/resources/`, `licenses/`, and (in
  the release installer) `resources/nemo-speech/share/licenses/`.

## Documentation

- [Documentation index](docs/README.md)
- [Installation Guide](docs/INSTALLATION_GUIDE.md)
- [User Guide](docs/USER_GUIDE.md)
- [Architecture](docs/ARCHITECTURE.md)
- [Dependency Manifest](docs/DEPENDENCY_MANIFEST.md)
- [Privacy and Data Policy](docs/PRIVACY_AND_DATA_POLICY.md)
- [GitHub Setup](docs/GITHUB_SETUP.md)
- [Release Guide](docs/RELEASE_GUIDE.md)
- [CI/CD Architecture](docs/CI_CD_ARCHITECTURE.md)
- [GitHub Release Setup Report](docs/GITHUB_RELEASE_SETUP_REPORT.md)
- [Development reports](docs/development/)
