# Voxen

[Stable v0.4.1](https://github.com/HITgyh/Voxen/releases/tag/v0.4.1) · [v0.5.0-beta.1 for Windows x64](https://github.com/HITgyh/Voxen/releases/tag/v0.5.0-beta.1) · [Microphone guide](https://github.com/HITgyh/Voxen/wiki/Microphone-Beta)

Standard and Lite offer optional microphone input in Beta. Use separate installation folders for each edition and channel. Both start with application audio.

**English** | [简体中文](README.zh-CN.md)

<p align="center">
  <img src="src-tauri/icons/128x128.png" alt="Voxen logo" width="96" height="96" />
</p>

<p align="center"><strong>Listen locally. Transcribe instantly.</strong></p>

Voxen is a local-first Windows desktop application for real-time multilingual speech recognition. It
captures audio from one user-selected Windows application, transcribes speech on-device with
NVIDIA CUDA acceleration (or CPU fallback), and displays low-latency live captions and a floating
subtitle window — without cloud ASR, accounts, telemetry, or a general-purpose LLM.

Supported recognition languages (manual selection only): **English (default), Simplified Chinese,
Japanese, German, Portuguese, French, Spanish, Korean**. Automatic language detection is not
provided. Optional local translation (off by default, CPU INT8, no cloud) can show translated
Simplified Chinese alongside or instead of the live transcript:

| Source | Route |
|---|---|
| English | en → zh |
| German | de → zh |
| Spanish | es → zh |
| Japanese | ja → en → zh |
| Portuguese | pt → en → zh |
| French | fr → en → zh |
| Simplified Chinese | Passthrough (no model) |
| Korean | Not available |

Translation model weights are downloaded separately from Model Manager, except that already
installed models under `%LOCALAPPDATA%\VoxenTranslationModels` are verified and reused. Original
transcript text is always preserved.

> **Current status:** v0.3.1 development (Windows x64). Windows
> 11 x64 is the supported target and the only platform verified on hardware. macOS is **not
> supported**. See [Hardware requirements](#hardware-requirements),
> [docs/HARDWARE_VALIDATION_REPORT.md](docs/HARDWARE_VALIDATION_REPORT.md) (Phase 9) and
> [validation/phase10/README.md](validation/phase10/README.md) (Phase 10 multilingual validation)
> for verified vs unverified configurations.

## Choose an edition

| Edition | Best for | Windows x64 installer |
| --- | --- | --- |
| Voxen Standard | Live transcript, searchable history and subtitle export | `Voxen_<version>_x64-setup.exe` |
| Voxen Lite | Floating captions for videos and streams, without saved transcripts | `Voxen-Lite_<version>_x64-setup.exe` |

Choose one installer from [Releases](https://github.com/HITgyh/Voxen/releases) and verify the matching filename in that release’s `SHA256SUMS.txt`. Older releases may only offer Standard.
Both editions use the same local engines and have the same hardware requirements. [Lite quick start](docs/LITE.md#english)

## Product positioning

Voxen is a privacy-focused, offline-first alternative for reading live captions in supported
languages from a single application (for example a browser playing a lecture, meeting, or video)
without routing audio through a cloud service or capturing the whole desktop. It is an early-stage
local desktop app: unsigned installers may trigger Windows SmartScreen/Smart App Control warnings,
and some hardware/audio configurations and multilingual performance/memory profiles remain under
validation (documented below).

## Key features

- **Local real-time multilingual transcription (manual language selection)** — NeMo-Speech.cpp
  v0.3.1 C ABI via Rust FFI: English uses Nemotron Streaming EN 0.6B Q8_0; Simplified Chinese,
  Japanese, German, Portuguese, French, Spanish and Korean use Nemotron 3.5 ASR Streaming 0.6B
  Q8_0 with explicit language-specific prompts. No automatic language detection. CUDA acceleration
  (verified on RTX 4060 Ti 8 GB) and explicit CPU fallback. See
  [docs/MULTILINGUAL_MODEL_GUIDE.md](docs/MULTILINGUAL_MODEL_GUIDE.md).
- **Optional local translation** — off by default. Native CTranslate2 4.9.3 CPU INT8 (4 threads)
  via the validated C ABI bridge, with an independent bounded FIFO translation worker so ASR never
  waits for translation. Partial translations update in place at roughly 300 ms intervals. Only finals are saved. Chinese passthrough needs no model; Korean
  translation is unavailable. Enable it on Live Transcript or in Settings → Translation; display
  modes are Original, Bilingual (default when enabled), and Translation. See
  [docs/releases/v0.3.1.md](docs/releases/v0.3.1.md).
- **Application-specific audio capture** — Windows WASAPI Process Loopback captures only the
  selected application and its child processes. Voxen **never** falls back to system-wide audio,
  microphone, virtual audio devices, or another application.
- **Audio-device change monitoring/recovery** — native `IMMNotificationClient` detection,
  probe-only Process Loopback validation/rebuild, bounded retries, explicit recovery states, and
  audio-gap accounting while preserving the session and loaded ASR runtime.
- **Partial + final transcripts** — Silero VAD v5 (ONNX Runtime, CPU) speech segmentation with
  pre-roll/post-roll and endpoint silence; provisional text updates in place; confirmed finals are
  immutable.
- **Local library** — SQLite WAL persistence (schema v5; additive `translated_text` column keyed
  to the existing segment id, plus session recognition language and model metadata), FTS5
  full-text search, session rename/description/tags, segment display-text editing preserving
  original ASR text, and TXT/SRT/WebVTT/JSON export (original, bilingual or translation, independent of the live toggle. Missing translations keep the source cue).
- **Minimal floating subtitles** — transparent, always-on-top, resizable overlay with only a small
  hide button, top drag strip, native resize grip, and selectable text. Appearance/behavior options
  live in Settings → Subtitles.
- **Quick Panel** — compact three-function panel: source selection, Start/Stop Transcription,
  Show/Hide Floating Subtitles, plus compact recognition-language, interface-language and
  Settings access.
- **Windows integration** — system tray, configurable global shortcuts, startup registration,
  single-instance guard, minimize-to-tray behavior, remembered main/Quick Panel/overlay geometry.
- **English / Simplified Chinese UI** — interface localization (`en-US` default, `zh-CN`)
  synchronized across main window, Quick Panel, overlay, tray, notifications, and dialogs. The
  recognition language is a separate manual setting (`en`, `zh-CN`, `ja`, `de`, `pt`, `fr`, `es`,
  `ko`); the interface locale never changes ASR language. Translation is an independent optional
  setting.
- **Custom vocabulary** — manual terms, six subject categories, CSV/JSON import/export, optional
  conservative whole-word correction on final transcript text while preserving raw ASR output.
- **Model Manager** — lists the ASR Nemotron/Parakeet models and the six Apache-2.0 OPUS-MT
  translation models with languages, size, SHA-256, runtime compatibility, loaded/active status
  and license gates; explicit license acceptance where required, user-initiated download
  progress/cancel/retry, per-file SHA-256 verification, native tokenizer/model initialization
  before a translation model is marked ready, load/unload switching through the single ASR
  worker, removal protection and corrupt-model recovery. No model weights are bundled or
  downloaded automatically.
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

*Screenshots show the v0.1.1 UI; v0.2.0 adds the compact recognition-language selector to Live
Transcript/Quick Panel and the multilingual model card to Model Manager.*

## Windows support status

- **Supported target:** Windows 11 x64 (`x86_64-pc-windows-msvc`).
- **Not supported:** macOS, Linux, Windows ARM64, 32-bit Windows.
- Windows 10 build 20348+ is expected to provide WASAPI process-loopback APIs, but Windows 10 has
  **not been tested** in Phase 9 and is not an officially verified configuration.
- **Installed release verification:** v0.1.1 NSIS installer built, verified (payload/hash), and
  installed/tested on the Windows 11 reference machine. **Clean Windows VM installation**
  (without existing app data or preinstalled VC++ runtime) has **not** been tested; do not assume
  clean-machine portability yet. The following installer checks refer to earlier local builds.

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
| VRAM | Minimum configuration under validation | 8 GB verified (headroom depends on other GPU apps; more VRAM recommended when available) | 8 GB |
| NVIDIA driver | Driver compatible with bundled CUDA 13 runtime; exact minimum NOT TESTED | Current NVIDIA Windows driver | 616.92 (CUDA UMD 13.4) |
| Storage | ~1.4 GB for app+runtime+one model plus data; minimum free space under validation | 3 GB+ free SSD *(estimated)* | Installed app ~666 MiB; English model ~668 MiB; multilingual model ~707 MiB; both ~1.35 GiB plus download `.partial` headroom |

- **Memory measurements (Phase 9, English model):** CUDA worker test process RSS ~569 MB; CPU worker test ~1,082 MB;
  installed app live capture process working set ~627 MB at soak start (see hardware validation
  report). GPU memory used during CUDA test ~2,056 MB total including desktop baseline (~1,007 MiB);
  incremental usage ~1 GB on the 8 GB reference GPU.
- **Multilingual model resources (Phase 10 manual validation):** during Nemotron 3.5 CUDA
  inference, total `nvidia-smi` GPU memory used was ~7.3–7.5 GiB (peak 7,486 MiB) on the RTX 4060
  Ti 8 GB. The desktop/background baseline with no Voxen GPU process measured ~6.27–6.48 GiB across
  checks, so observed Voxen incremental usage was roughly **1.0–1.2 GiB**, leaving ~0.7 GiB free in
  that environment. Headroom depends on other GPU apps; 8 GB completed validation, <8 GB VRAM was
  NOT TESTED and the minimum VRAM is not established. Process RSS peaked ~606.5 MB in CUDA passes
  (~1.07 GB in the historical CPU probe). See
  [validation/phase10/README.md](validation/phase10/README.md).
- **CPU fallback:** available and verified on the reference machine for English (RTF 0.278 vs 0.080
  CUDA on the Phase 9 fixture); Nemotron 3.5 CPU probe measured compute RTF 0.36–0.39 (slower than
  CUDA; two cases only) with ~1.07 GB RSS. CPU is not a release requirement and low-end CPUs are
  not tested.
- **Not verified:** all NVIDIA GPUs other than RTX 4060 Ti 8 GB, RTX 4060 non-Ti, <8 GB VRAM GPUs,
  8/16 GB RAM machines, low-core CPUs, Windows 10.

## Software dependencies

- **Required at runtime:** Microsoft Edge WebView2 Runtime (included with Windows 11); a compatible
  NVIDIA graphics driver for CUDA mode (CPU mode does not require an NVIDIA GPU); Windows
  WASAPI/COM APIs.
- **Bundled in the installer:** NeMo-Speech.cpp v0.3.1 Windows x64 CUDA runtime DLLs (including
  redistributable CUDA 13 cuBLAS/cuBLASLt and Microsoft-signed MSVC runtime DLLs from the official
  upstream archive), Silero VAD v5 ONNX model, ONNX Runtime 1.28.2 DLL, native translation runtime
  (`voxen_translation_bridge.dll`, CTranslate2 4.9.3 `ctranslate2.dll`; Intel OpenMP is retrieved separately during setup), and upstream license/notice files. No model weights
  are bundled.
- **Downloaded after first launch (user-initiated, per model):** Nemotron Streaming EN 0.6B Q8_0
  GGUF (~667 MiB) for English, and/or Nemotron 3.5 ASR Streaming 0.6B Q8_0 GGUF (~707 MiB) for
  Simplified Chinese/Japanese/German/Portuguese/French/Spanish/Korean, each after explicit license
  acceptance in Model Manager. Optional OPUS-MT translation models (Apache-2.0, ~77–84 MB per model
  directory; shared `opus-mt-en-zh` downloaded once for direct English and all pivot routes) are
  downloaded individually in Model Manager and verified per file. Existing verified models under
  `%LOCALAPPDATA%\VoxenTranslationModels` are reused without overwriting.
- **Not required on end-user machines on the verified configuration:** Rust, Node.js, Python,
  Visual Studio IDE, CUDA Toolkit. See the clean-machine/VC++ caveats in
  [docs/DEPENDENCY_MANIFEST.md](docs/DEPENDENCY_MANIFEST.md) — clean-VM validation is pending and
  the project owner should confirm the MSVC runtime deployment strategy.

## Installation

### Download from GitHub Releases

Download Voxen **only** from the official repository Releases page:
**https://github.com/HITgyh/Voxen/releases**

> [Windows installer and SHA256SUMS](https://github.com/HITgyh/Voxen/releases/latest).
> For translation select **Yes** during interactive setup. Setup downloads Intel OpenMP from PyPI,
> verifies SHA-256 and displays the Intel license. Accept it to install the runtime. Silent setup
> skips this step. Rerun setup if skipped or offline. Download models in Model Manager.
> For local builds clone the repository to obtain ONNX Runtime and follow [the release guide](docs/RELEASE_GUIDE.md).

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
   passed, but installation on a fresh clean Windows VM is still pending. Treat early v0.x
   releases as beta software.

### Installer integrity / size (local builds)

- **v0.1.1 (published):** `Voxen_0.1.1_x64-setup.exe` — 492,804,690 bytes (469.98 MiB);
  SHA-256 `9a0da913d16974185843e6363b644f8532e853a09377db6a67c93ca79d3b66b4`.
- **v0.2.0 (local build with optional native translation integration, not published):**
  `Voxen_0.2.0_x64-setup.exe` — 506,124,999 bytes (482.68 MiB); SHA-256
  `2cfe816ef586d454d3b2414cb0432a72706f1563843754517f6295034559f943`.
  Verified by `scripts/verify-release.ps1 -Tag v0.2.0` (version metadata, x64 payload, bundled
  NeMo/CUDA runtime and licenses, native translation CPU runtime and notices, no GGUF/model
  weights; SHA256SUMS generated).
- Bundled runtime includes NeMo/CUDA DLLs, licenses/CUDA EULA, Silero VAD, ONNX Runtime, and the CPU
  translation runtime (bridge and CTranslate2 4.9.3; no CUDA translation DLLs); no
  GGUF/OPUS-MT model weights.

## First-run setup

1. Launch **Voxen** from the Start menu.
2. Open **Settings → Models** (or Dashboard → **Open Model Manager**).
3. Review and accept the model license:
   - **Nemotron Speech Streaming EN 0.6B** for English (default recognition language), or
   - **Nemotron 3.5 ASR Streaming 0.6B** for Simplified Chinese, Japanese, German, Portuguese,
     French, Spanish and Korean.
4. Download the chosen Q8_0 model. Voxen writes a temporary `.partial` file, verifies size and
   SHA-256, and atomically installs it (default `%APPDATA%\com.voxen.desktop\models`, or
   `VOXEN_MODELS_DIR`). Nothing is downloaded at startup or without user action.
5. Open **Live Transcript**, select the recognition language in the compact selector (default
   English), start audio playback in the app you want to transcribe, select the application, press
   **Start Listening**, and optionally **Show Floating Subtitles**.
6. Optional translation: download the required OPUS-MT model(s) in **Settings → Models** (or use
   existing verified models under `%LOCALAPPDATA%\VoxenTranslationModels`), then enable
   **Translation** in **Live Transcript** or **Settings → Translation**. If required models are
   missing, the toggle is disabled and links directly to the model entry. Translation is disabled
   by default; when enabled, Bilingual is the default display mode (Original / Bilingual /
   Translation). Chinese is passthrough; Korean translation is not available.

## Nemotron models

| Purpose | Model / file | Size | SHA-256 | License |
|---|---|---|---|---|
| Manual English | Nemotron Speech Streaming EN 0.6B — `nemotron-speech-streaming-en-0.6b.q8_0.gguf` | 699,872,960 bytes (~667 MiB) | `d9a01898d2a611c8764e23a1c2f45e70bbd5a425dc4de93692ac951dd603812d` | NVIDIA Open Model License (snapshot: [`licenses/NVIDIA-Open-Model-License.html`](licenses/NVIDIA-Open-Model-License.html)) |
| Manual zh-CN, ja, de, pt, fr, es, ko | Nemotron 3.5 ASR Streaming 0.6B — `nemotron-3.5-asr-streaming-0.6b.q8_0.gguf` | 741,548,352 bytes (~707 MiB) | `a5c435f294eea8f88ce68dd27b8c3bfea7f777cb2fbba04fcd30eaa555f429ae` | NVIDIA Open Model License (OpenMDW 1.1); OpenMDW 1.1 link in Model Manager |

- **Manual selection only:** the user chooses one of the eight languages; Voxen never detects,
  guesses or switches language automatically.
- **Routing:** English → existing Nemotron EN 0.6B; Simplified Chinese, Japanese, German,
  Portuguese, French, Spanish and Korean → Nemotron 3.5. The routed model is shown in Settings →
  Recognition and marked **Active** in Model Manager.
- **Model switching:** handled by the single existing ASR worker/manager; an already-loaded
  compatible model is reused without reloading. Changing the recognition language while recording
  is blocked until transcription stops; the current session keeps its language/model.
- **Missing model:** Voxen shows a clear message and opens Model Manager; it never silently falls
  back to the other model.
- **Sources:** English model — ModelScope mirror (`nv-community/nemotron-speech-streaming-en-0.6b`)
  and Hugging Face (`nvidia/nemotron-speech-streaming-en-0.6b`); Nemotron 3.5 — pinned Hugging
  Face URL and the pinned HF mirror (`hf-mirror.com`) at revision
  `1c8deaecc64b91f034d73e08dd8b64625eb3395d`.
- **Not bundled** in Git or the installer; partial downloads are never loaded. Explicit license
  acceptance is required per model before download.
- Parakeet TDT 0.6B v3 Q8_0 is registered/downloadable under CC-BY-4.0 but inference is not
  implemented in this build.
- Details, prompt keys, quality references, limitations and validation results:
  [docs/MULTILINGUAL_MODEL_GUIDE.md](docs/MULTILINGUAL_MODEL_GUIDE.md).

## Basic usage

1. Start audio playback in the target application.
2. Open **Live Transcript**. Pick the recognition language in the compact header selector
   (English, 简体中文, 日本語, Deutsch, Português, Français, Español, 한국어). English is the
   default. The selection persists immediately and applies to the next transcription session. The
   selector is disabled while recording; stop first to change language, and the current session is
   preserved. Available applications appear as a clickable list with friendly names.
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
   selection, recognition-language selection, Start/Stop Transcription, Show/Hide Floating
   Subtitles, Settings, and interface language.
7. Open **History** to search/filter sessions, view transcripts, edit display text while preserving
   original ASR text, copy, and export TXT/SRT/VTT/JSON.
8. Add custom vocabulary terms in Settings → Vocabulary (conservative whole-word correction on
   final text only; raw ASR text/word timestamps preserved).
9. Optional translation display can be switched between Original, Bilingual and Translation in
   Live Transcript (when enabled) or Settings → Translation; the choice applies to the Live
   Transcript and floating subtitles. History exports have their own language selection. Translation never blocks or delays
   speech recognition.

## Microphone input in Beta

Standard Beta and Lite Beta start in application audio mode. In the main window select **Microphone · Beta**, check the input device, then confirm access. **Test level** runs for up to five seconds without transcription. Start transcription separately. Stop before changing devices. If an input disappears, reconnect it, refresh and select it again. The tray icon shows microphone activity. Closing to the tray can leave a session running, so use **Stop** to release the input.

Stable builds only support application audio. See [installation](docs/INSTALLATION_GUIDE.md) and [privacy](docs/PRIVACY_AND_DATA_POLICY.md).

## Audio capture explanation

In application mode Voxen captures audio only from the selected application process tree through Windows WASAPI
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
- The interface language is independent from the recognition language. Interface localization
  never changes ASR language; optional local translation is a separate, off-by-default setting
  in Settings → Translation.

## Local processing and privacy

- No Voxen accounts, telemetry, analytics, crash upload, cloud ASR, or automatic upload.
- Audio is processed locally in memory and is not written to disk by live capture.
- Local data (default `%APPDATA%\com.voxen.desktop\`): settings, SQLite transcript/session/vocabulary
  database, downloaded models, optional per-user runtime copy. See
  [docs/PRIVACY_AND_DATA_POLICY.md](docs/PRIVACY_AND_DATA_POLICY.md).
- Network use: user-initiated model downloads (HTTPS via configured public model hosts) and
  license/source links opened in the browser; WebView2 bootstrap by the installer if WebView2 is
  missing. There is no automatic updater in v0.2.0.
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

## Phase 10 manual-language validation (reference machine)

Small-sample integration validation on the reference i5-13400F / RTX 4060 Ti 8 GB / 32 GB
machine uses **Google FLEURS `dev`** recordings (3 clips per language, 24 clips / 257.1 s total;
public human-provided references, not manually re-listened/re-verified by Voxen). All eight
languages were selected manually (no automatic language detection). Full per-clip transcripts,
normalization rules, word-timestamp, SQLite v4 history and TXT/SRT/VTT/JSON export checks, fixture
IDs, model-load/switch observations and limitations are in
[`validation/phase10/README.md`](validation/phase10/README.md). These small FLEURS dev samples are
not a substitute for NVIDIA's full FLEURS benchmark tables.

CUDA, real-time paced (English → Nemotron EN 0.6B; the other seven → Nemotron 3.5):

| Language | Metric | Error rate (3 clips) | Avg RTF | P95 RTF |
|---|---|---:|---:|---:|
| English | WER | 1.41% | 0.1157 | 0.1760 |
| Simplified Chinese | CER | 11.83% | 0.1550 | 0.2805 |
| Japanese | CER | 20.16% | 0.1290 | 0.1753 |
| German | WER | 6.98% | 0.1195 | 0.1266 |
| Portuguese | WER | 1.47% | 0.1506 | 0.2162 |
| French | WER | 5.00% | 0.1074 | 0.1386 |
| Spanish | WER | 0.00% | 0.1159 | 0.1466 |
| Korean | CER | 19.08% | 0.1088 | 0.1128 |

- Compute RTF across the manual pass: average **0.1252**, P95 **0.2162**, max **0.2805** (all < 1.0
  — sustained real-time compute on the reference GPU).
- Finalization latency: average **38.0 ms**, P95 **74 ms**; compute-only first-text latency average
  **348.0 ms** (stream-start-to-first-text including leading silence: average 2,170.6 ms / P95
  5,138 ms); partial revisions average **30.7** per final (max 49 partial events in one clip);
  process RSS peak **606.5 MB**.
- Native model create was **61–233 ms** after runtime load; debug-harness SHA-256 verification was
  16.2–18.5 s (debug test build; not a release benchmark).
- All 24 cases passed SQLite v4 persistence and TXT/SRT/VTT/JSON export checks (Unicode text,
  recognition-language metadata, word timings). No detected-language metadata was populated or
  displayed.
- CPU fallback remains available and is not a release requirement; performance on low-end CPUs is
  not tested.

## Known limitations

- **Windows-only; Windows 11 x64 verified.** macOS/Linux/ARM64 not supported; Windows 10 untested.
- **Optional translation limits** — local CPU INT8 only (no CUDA translation), supports English,
  German, Spanish, Japanese, Portuguese and French to Simplified Chinese, plus Chinese passthrough;
  **Korean translation is not available**. Translation follows partial and final segments and
  never blocks ASR. Model weights are not bundled; each required OPUS-MT model directory must be
  downloaded in Model Manager (total ~80 MB per model; pivot routes reuse the shared `opus-mt-en-zh`
  model). Missing/corrupt/uninitialized models disable the toggle and show a direct Model Manager
  link.
- **Multilingual limits** — manual language selection only; there is no automatic language
  detection. English (default) uses the English-only model; Simplified Chinese, Japanese, German,
  Portuguese, French, Spanish and Korean require the separately downloaded Nemotron 3.5 model
  (~707 MiB) with its license accepted. Missing models never silently fall back to English or
  another language. Simplified Chinese (`zh-CN`) is broad-coverage quality and scored lower than
  the European languages on names/rare words in the small sample; Japanese/Korean small-sample CER
  was also relatively high. Optional local translation (see above) is independent of ASR quality.
  See [docs/MULTILINGUAL_MODEL_GUIDE.md](docs/MULTILINGUAL_MODEL_GUIDE.md) and
  [validation/phase10/README.md](validation/phase10/README.md) for tested quality/performance and
  unverified items.
- **Phase 10 manual-language validation:** real FLEURS `dev` recordings (3 per language) were
  tested through the ASR worker and SQLite/export pipeline for all eight manually selected
  languages on the reference machine; all cases passed history/export checks (Unicode text,
  recognition-language metadata, word timings). Existing 13 ignored English/audio hardware tests
  remain; per-language live WASAPI capture, full FLEURS, <8 GB VRAM and low-spec hardware are
  **NOT TESTED**.
- **Stable builds** capture the selected application process tree. Beta also supports an explicitly selected input. No automatic fallback or mixing.
- **No audio disk spooling** — bounded in-memory ring buffer; overflow is reported.
- **Parakeet inference not implemented** — registered/downloadable only.
- **No native vocabulary biasing** — conservative final-text post-processing only.
- **No speaker diarization, summaries, online translation, or automatic video playback control.**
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
  Verify SHA-256, remove corrupt model and re-download. For the seven non-English languages, make
  sure **Nemotron 3.5 ASR Streaming 0.6B** is installed and its license accepted; Voxen does not
  fall back to the English model or another language.
- **Translation toggle disabled / translation missing:** Translation → open the model entry linked
  in the prompt (Model Manager) and download/verify its required OPUS-MT model(s); they are
  Apache-2.0 and never bundled. Korean translation is not available; Chinese passthrough needs no
  model. For a missing translation runtime, rerun interactive setup, select Yes and review the Intel license.
- **Cannot change recognition language while listening:** stop transcription first. The active
  session keeps its language and model; the new selection applies to the next session.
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
- [Multilingual Model Guide](docs/MULTILINGUAL_MODEL_GUIDE.md)
- [Phase 10 Report](docs/PHASE_10_REPORT.md)
- [Phase 10A Runtime Audit](docs/PHASE_10A_RUNTIME_AUDIT.md)
- [Phase 10B Multilingual Plan](docs/PHASE_10B_MULTILINGUAL_ASR_PLAN.md)
- [Phase 10 Hardware & Language Validation](validation/phase10/README.md)
