# Voxen

**English** | [简体中文](README.zh-CN.md)

<p align="center">
  <img src="src-tauri/icons/128x128.png" alt="Voxen logo" width="96" height="96" />
</p>

<p align="center"><strong>Listen locally. Transcribe instantly.</strong></p>

Voxen is a local-first Windows desktop application for real-time English speech recognition. It
captures audio from one user-selected Windows application, transcribes English speech on-device
with NVIDIA CUDA acceleration (or CPU fallback), and displays low-latency live captions and a
floating subtitle window — without cloud ASR, accounts, telemetry, or a general-purpose LLM.

> **Current status:** v0.1.1 (Windows x64 release candidate). Windows 11 x64 is the supported
> target and the only platform verified on hardware. macOS is **not supported**. See
> [Hardware requirements](#hardware-requirements) and
> [docs/HARDWARE_VALIDATION_REPORT.md](docs/HARDWARE_VALIDATION_REPORT.md) for verified vs
> unverified configurations.

## Product positioning

Voxen is a privacy-focused, offline-first alternative for reading live English captions from a
single application (for example a browser playing a lecture, meeting, or video) without routing
audio through a cloud service or capturing the whole desktop. It is an early-stage local desktop
app: unsigned installers may trigger Windows SmartScreen/Smart App Control warnings, and some
hardware/audio configurations remain under validation (documented below).

## Key features

- **Local real-time English transcription** — NeMo-Speech.cpp v0.3.1 C ABI via Rust FFI with
  Nemotron Streaming EN 0.6B Q8_0; CUDA acceleration (verified on RTX 4060 Ti 8 GB) and explicit
  CPU fallback.
- **Application-specific audio capture** — Windows WASAPI Process Loopback captures only the
  selected application and its child processes. Voxen **never** falls back to system-wide audio,
  microphone, virtual audio devices, or another application.
- **Audio-device change monitoring/recovery** — native `IMMNotificationClient` detection,
  probe-only Process Loopback validation/rebuild, bounded retries, explicit recovery states, and
  audio-gap accounting while preserving the session and loaded ASR runtime.
- **Partial + final transcripts** — Silero VAD v5 (ONNX Runtime, CPU) speech segmentation with
  pre-roll/post-roll and endpoint silence; provisional text updates in place; confirmed finals are
  immutable.
- **Local library** — SQLite WAL persistence (schema v3), FTS5 full-text search, session
  rename/description/tags, segment display-text editing preserving original ASR text, and
  TXT/SRT/WebVTT/JSON export.
- **Minimal floating subtitles** — transparent, always-on-top, resizable overlay with only a small
  hide button, top drag strip, native resize grip, and selectable text. Appearance/behavior options
  live in Settings → Subtitles.
- **Quick Panel** — compact three-function panel: source selection, Start/Stop Transcription,
  Show/Hide Floating Subtitles, plus small Settings/language access.
- **Windows integration** — system tray, configurable global shortcuts, startup registration,
  single-instance guard, minimize-to-tray behavior, remembered main/Quick Panel/overlay geometry.
- **English / Simplified Chinese UI** — interface localization (`en-US` default, `zh-CN`)
  synchronized across main window, Quick Panel, overlay, tray, notifications, and dialogs. Speech
  recognition itself is English-only; recognized English text is never translated.
- **Custom vocabulary** — manual terms, six subject categories, CSV/JSON import/export, optional
  conservative whole-word correction on final transcript text while preserving raw ASR output.
- **Model Manager** — explicit NVIDIA Open Model License acceptance, download progress/cancel,
  SHA-256 verification, load/unload lifecycle, corrupt-model recovery. Model weights are not
  bundled; they are downloaded on demand.
- **Privacy by default** — no Voxen accounts, telemetry, analytics, cloud transcription, or runtime
  network calls except the user-initiated model download.

## Screenshots

| Dashboard | Live Transcript |
| --- | --- |
| ![Voxen Dashboard](docs/images/dashboard.png) | ![Voxen Live Transcript](docs/images/live-transcript.png) |

| Quick Panel | Floating subtitles |
| --- | --- |
| ![Voxen Quick Panel](docs/images/quick-panel.png) | ![Voxen floating subtitles](docs/images/floating-subtitles.png) |

More: [expanded diagnostics](docs/images/diagnostics.png).

## Windows support status

- **Supported target:** Windows 11 x64 (`x86_64-pc-windows-msvc`).
- **Not supported:** macOS, Linux, Windows ARM64, 32-bit Windows.
- Windows 10 build 20348+ is expected to provide WASAPI process-loopback APIs, but Windows 10 has
  **not been tested** in Phase 9 and is not an officially verified configuration.
- **Installed release verification:** v0.1.1 NSIS installer built, verified (payload/hash), and
  installed/tested on the Windows 11 reference machine. **Clean Windows VM installation**
  (without existing app data or preinstalled VC++ runtime) has **not** been tested; do not assume
  clean-machine portability yet.

## Hardware requirements

Only the configuration marked **Verified** has been tested with real CUDA, WASAPI process
loopback, and transcription. Values marked *Estimated* are guidance, not validated minimums. See
[docs/HARDWARE_REQUIREMENTS.md](docs/HARDWARE_REQUIREMENTS.md) for details and measurements.

| Component | Minimum | Recommended | Verified reference configuration |
|---|---|---|---|
| OS | Minimum configuration under validation; Windows 11 x64 supported target (Windows 10 build 20348+ expected, NOT TESTED) | Windows 11 x64 with WebView2 Runtime | Windows 11 build 10.0.26300 x64 |
| CPU | Minimum configuration under validation | Modern x64 desktop/laptop CPU *(estimated)* | Intel Core i5-13400F, 10C/16T |
| RAM | Minimum configuration under validation | 16 GB+ *(estimated, not tested on 16 GB)* | 32 GB |
| GPU | NVIDIA CUDA-capable GPU; minimum VRAM under validation (CPU fallback available) | NVIDIA CUDA GPU of RTX 4060 Ti 8 GB class or newer *(other models untested)* | NVIDIA GeForce RTX 4060 Ti 8 GB (compute 8.9) |
| VRAM | Minimum configuration under validation | 8 GB verified sufficient | 8 GB |
| NVIDIA driver | Driver compatible with bundled CUDA 13 runtime; exact minimum NOT TESTED | Current NVIDIA Windows driver | 616.92 (CUDA UMD 13.4) |
| Storage | ~1.4 GB for app+runtime+model plus data; free-space minimum under validation | 3 GB+ free SSD *(estimated)* | Installed app ~666 MiB; model ~668 MiB |

- **Memory measurements (Phase 9):** CUDA worker test process RSS ~569 MB; CPU worker test ~1,082 MB;
  installed app live capture process working set ~627 MB at soak start (see hardware validation
  report). GPU memory used during CUDA test ~2,056 MB total including desktop baseline (~1,007 MiB);
  incremental usage ~1 GB on the 8 GB reference GPU.
- **CPU fallback:** available and verified on the reference machine (RTF 0.278 vs 0.080 CUDA on
  the same fixture), but slower; performance on low-end CPUs is not tested.
- **Not verified:** all NVIDIA GPUs other than RTX 4060 Ti 8 GB, RTX 4060 non-Ti, <8 GB VRAM GPUs,
  8/16 GB RAM machines, low-core CPUs, Windows 10.

## Software dependencies

- **Required at runtime:** Microsoft Edge WebView2 Runtime (included with Windows 11); a compatible
  NVIDIA graphics driver for CUDA mode (CPU mode does not require an NVIDIA GPU); Windows
  WASAPI/COM APIs.
- **Bundled in the v0.1.1 release installer:** NeMo-Speech.cpp v0.3.1 Windows x64 CUDA runtime
  DLLs (including redistributable CUDA 13 cuBLAS/cuBLASLt and Microsoft-signed MSVC runtime DLLs
  from the official upstream archive), Silero VAD v5 ONNX model, ONNX Runtime 1.28.2 DLL, and
  upstream license/notice/CUDA EULA files. No model weights are bundled.
- **Downloaded after first launch:** Nemotron Streaming EN 0.6B Q8_0 GGUF (~700 MB) via Model
  Manager after explicit NVIDIA Open Model License acceptance.
- **Not required on end-user machines on the verified configuration:** Rust, Node.js, Python,
  Visual Studio IDE, CUDA Toolkit. See the clean-machine/VC++ caveats in
  [docs/DEPENDENCY_MANIFEST.md](docs/DEPENDENCY_MANIFEST.md) — clean-VM validation is pending and
  the project owner should confirm the MSVC runtime deployment strategy.

## Installation

### Download from GitHub Releases

Download Voxen **only** from the official repository Releases page:
**https://github.com/HITgyh/Voxen/releases**

1. Download the Windows installer for the desired version (for example
   `Voxen_0.1.1_x64-setup.exe`) and `SHA256SUMS.txt`.
2. Verify SHA-256 in PowerShell:

   ```powershell
   Get-FileHash .\Voxen_0.1.1_x64-setup.exe -Algorithm SHA256
   Get-Content .\SHA256SUMS.txt
   ```

   The lowercase hash must match the installer file.

3. Run the NSIS installer. It installs per-user (`installMode: currentUser`), so administrator
   rights are normally not required.
4. **SmartScreen / Smart App Control notice:** v0.1.1 release artifacts are currently
   **unsigned**. Windows SmartScreen may show an “Unknown publisher” / “Windows protected your PC”
   warning, and Smart App Control on a clean enforcement-mode Windows 11 device may block unknown
   unsigned apps. Voxen does not ask users to disable Windows security protections. Verify the
   checksum and download only from the official Releases page. See
   [docs/CODE_SIGNING_AND_SMARTSCREEN.md](docs/CODE_SIGNING_AND_SMARTSCREEN.md).
5. **Clean-machine validation:** local installer payload/hash and install-over-existing validation
   passed, but installation on a fresh clean Windows VM is still pending. Treat v0.1.x as early
   beta software.

### Installer integrity / size (v0.1.1 local build)

- Installer: `Voxen_0.1.1_x64-setup.exe` — 492,804,690 bytes (469.98 MiB)
- SHA-256: `9a0da913d16974185843e6363b644f8532e853a09377db6a67c93ca79d3b66b4`
- Bundled runtime includes NeMo/CUDA DLLs, licenses/CUDA EULA, Silero VAD, ONNX Runtime; no GGUF
  model weights.

## First-run setup

1. Launch **Voxen** from the Start menu.
2. Open **Settings → Models** (or Dashboard → **Open Model Manager**).
3. Review and accept the **NVIDIA Open Model License** for **Nemotron Speech Streaming EN 0.6B**.
4. Download the Q8_0 model (~700 MB). Voxen writes a temporary `.partial` file, verifies size and
   SHA-256, and atomically installs it (default `%APPDATA%\com.voxen.desktop\models`, or
   `VOXEN_MODELS_DIR`).
5. Open **Live Transcript**, start audio playback in the app you want to transcribe, select the
   application, press **Start Listening**, and optionally **Show Floating Subtitles**.

## Nemotron model download

- **Model:** `nemotron-speech-streaming-en-0.6b.q8_0.gguf`
- **Size / SHA-256:** 699,872,960 bytes /
  `d9a01898d2a611c8764e23a1c2f45e70bbd5a425dc4de93692ac951dd603812d`
- **License:** NVIDIA Open Model License (snapshot:
  [`licenses/NVIDIA-Open-Model-License.html`](licenses/NVIDIA-Open-Model-License.html)); the app
  requires explicit license acceptance before download.
- **Sources:** ModelScope mirror (`nv-community/nemotron-speech-streaming-en-0.6b`) and Hugging Face
  (`nvidia/nemotron-speech-streaming-en-0.6b`), configured in the app registry.
- **Not bundled** in Git or the installer; partial downloads are never loaded.
- Parakeet TDT 0.6B v3 Q8_0 is registered/downloadable under CC-BY-4.0 but inference is not
  implemented in this build.

## Basic usage

1. Start audio playback in the target application.
2. Open **Live Transcript**. Available applications appear as a clickable list with friendly names.
   - Clicking an application immediately selects and saves it (no confirm button).
   - With no previously saved source, the first available application is automatically selected
     and persisted.
   - A valid saved source is preserved across restarts.
   - An unavailable saved source shows a warning and is never silently replaced; pick a replacement.
   - Source changes are blocked while recording; stop first. If the selected app exits, capture
     stops with `target_process_exited` and the session is finalized as failed with committed
     segments preserved.
3. Press **Start Listening** (one primary context-aware action; becomes **Stop Listening** while
   capturing).
4. Press **Show Floating Subtitles** to open/hide the overlay. Drag the slim top strip to move it,
   use the bottom-right grip to resize, and use the small `×` to hide it (capture continues).
5. Manage overlay appearance/behavior in **Settings → Subtitles** (display mode, show previous,
   follow latest, auto-scroll, always-on-top, click-through, typography, colors, opacity,
   geometry/preview).
6. Use the **Quick Panel** (sidebar button or tray **Open Quick Panel**) for compact source
   selection, Start/Stop Transcription, Show/Hide Floating Subtitles, Settings, and language.
7. Open **History** to search/filter sessions, view transcripts, edit display text while preserving
   original ASR text, copy, and export TXT/SRT/VTT/JSON.
8. Add custom vocabulary terms in Settings → Vocabulary (conservative whole-word correction on
   final text only; raw ASR text/word timestamps preserved).

## Audio capture explanation

Voxen captures audio only from the selected application process tree through Windows WASAPI
Process Loopback (`ActivateAudioInterfaceAsync` + `AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK`
+ `PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE`). It requests 48 kHz stereo PCM16 via
`AUTOCONVERTPCM`, reports the endpoint mix format for diagnostics, and never uses microphone,
system-wide/default-device loopback, virtual audio cables, or automatic source fallback. The
selected process is identified by executable path, PID, and creation timestamp to avoid PID-reuse
mistakes. Protected/DRM audio may be silent/unavailable; Voxen reports diagnostics rather than
bypassing protection. Captured audio stays in memory (bounded 30 s ring buffer, no audio spooling
to disk) and is processed locally by Silero VAD and NeMo-Speech.cpp.

## English / Simplified Chinese UI support

- Interface languages: English (`en-US`, default) and Simplified Chinese (`zh-CN`), selectable in
  Settings → General or Quick Panel; applies immediately and persists.
- Main window, Quick Panel, floating subtitles, tray menu/tooltips, notifications, dialogs, and
  error messages follow the selected UI language.
- Speech recognition remains **English only**; recognized English transcripts are stored/displayed
  unchanged and are never translated by localization.

## Local processing and privacy

- No Voxen accounts, telemetry, analytics, crash upload, cloud ASR, or automatic upload.
- Audio is processed locally in memory and is not written to disk by live capture.
- Local data (default `%APPDATA%\com.voxen.desktop\`): settings, SQLite transcript/session/vocabulary
  database, downloaded models, optional per-user runtime copy. See
  [docs/PRIVACY_AND_DATA_POLICY.md](docs/PRIVACY_AND_DATA_POLICY.md).
- Network use: user-initiated model downloads (HTTPS via configured public model hosts) and
  license/source links opened in the browser; WebView2 bootstrap by the installer if WebView2 is
  missing. There is no automatic updater in v0.1.1.
- Exports (TXT/SRT/VTT/JSON) and database edits remain local on the user's machine.

## CUDA and CPU modes

- **Auto / CUDA:** default automatic selection uses CUDA when a compatible NVIDIA GPU/driver is
  detected; CUDA initialization is reported truthfully only after native NeMo-Speech.cpp CUDA
  initialization succeeds. Verified on RTX 4060 Ti 8 GB / driver 616.92 with compute RTF 0.0802,
  first-text 490 ms, finalization 12 ms, RSS ~569 MB on the Phase 9 fixture.
- **CPU:** explicit CPU fallback works without an NVIDIA GPU (verified on reference machine:
  compute RTF 0.2775, first-text 520 ms, finalization 115 ms, RSS ~1,082 MB). CPU mode is slower;
  low-end CPU performance is not tested.
- Backend can be selected in Settings → Recognition (Auto / CUDA / CPU); CUDA mode requires a
  compatible NVIDIA driver.

## Known limitations

- **Windows-only; Windows 11 x64 verified.** macOS/Linux/ARM64 not supported; Windows 10 untested.
- **English ASR only** — interface localization to zh-CN does not translate speech/transcripts.
- **No microphone / system-wide capture / fallback** — only selected application process tree.
- **No audio disk spooling** — bounded in-memory ring buffer; overflow is reported.
- **Parakeet inference not implemented** — registered/downloadable only.
- **No native vocabulary biasing** — conservative final-text post-processing only.
- **No speaker diarization, summaries, online translation, subtitle translation, or automatic
  video playback control.**
- **Overlay background blur not implemented** — transparent WebView2 does not reliably composite
  desktop backdrop blur; use background/window opacity.
- **Protected/DRM audio** may be silent/unavailable via process loopback.
- **Browser process-tree scope:** multiple tabs/apps sharing the same browser process tree may be
  captured together; single-tab isolation within one browser process tree is not possible.
- **Unsigned installer:** SmartScreen warnings and possible Smart App Control block; clean Windows
  VM installation not validated; MSVC runtime redistribution confirmation pending; CUDA EULA legal
  review recommended. See `docs/CODE_SIGNING_AND_SMARTSCREEN.md`, `docs/DEPENDENCY_MANIFEST.md`,
  `docs/LICENSE_AUDIT.md`.
- **Phase 9 hardware validation:** all 13 ignored hardware tests passed on the reference machine
  (with locally synthesized TTS speech fixtures) plus a Microsoft Edge capture/isolation check;
  20 start/stop + overlay/Quick Panel cycles passed; a 30-minute continuous soak passed (1,801 s,
  241-segment session completed, 0 backlog/dropped frames/packets/ASR queue drops, stable working
  set ~627–629 MB) — see [docs/HARDWARE_VALIDATION_REPORT.md](docs/HARDWARE_VALIDATION_REPORT.md).
  **Not tested in Phase 9:** VLC process-loopback, default-device/wired-headphone/Bluetooth
  switching, alternate audio formats, 60-minute soak, clean Windows VM, low-spec GPUs/CPUs/RAM.
- Hardware-dependent integration tests are `#[ignore]`d in normal CI and require NVIDIA/audio
  hardware; hosted GitHub CI does not run them.

## Troubleshooting

- **“NeMo-Speech.cpp runtime not found” / missing DLLs:** ensure the installer was built/staged
  with the runtime (`scripts/stage-nemo-runtime.ps1`), or
  for development set `VOXEN_NEMO_RUNTIME_DIR` / run `scripts/install-nemo-runtime.ps1`. Check
  Dashboard diagnostics for searched paths and missing DLLs.
- **Model missing/corrupt:** Settings → Models / Model Manager → accept license, download or
  Verify SHA-256, remove corrupt model and re-download.
- **No applications listed:** start playback in the target app; Windows audio session must be
  active; press Refresh. Protected/DRM or non-standard audio apps may not expose capturable
  sessions.
- **Saved source unavailable:** Voxen deliberately does not auto-switch; select a replacement in
  Live Transcript/Quick Panel or restart the app.
- **Floating subtitles:** if the overlay reports an initialization error, click **Retry** or hide
  and reopen it from Live Transcript/Quick Panel/tray. Capture is not stopped by an overlay error.
- **SmartScreen / Smart App Control blocks installer:** verify SHA-256 and official Releases source;
  do not disable Windows security globally; see `docs/CODE_SIGNING_AND_SMARTSCREEN.md`.
- **CUDA not initialized:** update/install a compatible NVIDIA driver; check Dashboard diagnostics;
  use Recognition → CPU as a fallback.
- **High CPU/slow CPU mode:** CPU inference is slower than CUDA; use a CUDA-capable GPU for
  real-time use.

## License information

- **Voxen application source license:** **no license has been selected and no `LICENSE` file is
  present.** All rights are reserved by default; do not assume the repository is open source. The
  owner must choose a license (for example MIT, Apache-2.0, GPL-3.0, or proprietary); see
  [docs/LICENSE_AUDIT.md](docs/LICENSE_AUDIT.md) for a comparison. No license was chosen or created
  automatically.
- **Third-party components/models** are governed by their own licenses and notices — see
  [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) and
  [docs/DEPENDENCY_MANIFEST.md](docs/DEPENDENCY_MANIFEST.md). Bundled runtime license texts are in
  the installer under `nemo-speech/share/licenses/nemo-speech/`, `vad/`, and `onnxruntime/`.
- Project license status, CUDA EULA/MSVC redistribution, and clean-machine validation are open
  release-readiness items documented in `docs/LICENSE_AUDIT.md`,
  `docs/DEPENDENCY_MANIFEST.md`, and `docs/PHASE_9_REPORT.md`.

## Third-party notices

See [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) for Nemotron/Parakeet model licenses,
NeMo-Speech.cpp/CUDA/EULA notices, Silero VAD, ONNX Runtime, Tauri/React/i18next/Rust crates, and
other dependency attributions. Full audit tables and transitive dependency inventory are in
[`docs/LICENSE_AUDIT.md`](docs/LICENSE_AUDIT.md) and
[`docs/DEPENDENCY_MANIFEST.md`](docs/DEPENDENCY_MANIFEST.md).

## GitHub Releases download

Official downloads and SHA-256 checksums are published only on the repository Releases page:

**https://github.com/HITgyh/Voxen/releases**

Each release is produced by the tag-triggered Windows GitHub Actions workflow for the exact tagged
commit (NSIS x64 installer + `SHA256SUMS.txt`). No model weights are included in release assets.

## Documentation

- [Documentation index](docs/README.md)
- [Installation Guide](docs/INSTALLATION_GUIDE.md)
- [User Guide](docs/USER_GUIDE.md)
- [Architecture](docs/ARCHITECTURE.md)
- [Hardware Requirements](docs/HARDWARE_REQUIREMENTS.md)
- [Hardware Validation Report](docs/HARDWARE_VALIDATION_REPORT.md)
- [Dependency Manifest](docs/DEPENDENCY_MANIFEST.md)
- [License Audit](docs/LICENSE_AUDIT.md)
- [Code Signing and SmartScreen](docs/CODE_SIGNING_AND_SMARTSCREEN.md)
- [Privacy and Data Policy](docs/PRIVACY_AND_DATA_POLICY.md)
- [Release Guide](docs/RELEASE_GUIDE.md)
- [GitHub Setup](docs/GITHUB_SETUP.md)
- [CI/CD Architecture](docs/CI_CD_ARCHITECTURE.md)
- [Phase 9 Report](docs/PHASE_9_REPORT.md)
