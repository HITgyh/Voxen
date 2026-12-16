# Voxen Hardware and Software Requirements

Date: 2026-12-16
Applies to: Voxen v0.1.1, Windows x64 release.

This document separates **verified** measurements from **estimated** guidance and **unverified**
configurations. Only the verified reference configuration below has been tested with CUDA,
WASAPI process-loopback audio, and real transcription in Phase 9. Do not treat unverified
configurations as officially supported.

## 1. Support status summary

| Item | Minimum | Recommended | Verified reference configuration |
|---|---|---|---|
| Operating system | Minimum configuration under validation; Windows 11 x64 is the supported target. Windows 10 build 20348+ is expected by API requirements but **NOT TESTED**. | Windows 11 x64 with Microsoft Edge WebView2 Runtime (included in Windows 11) | Windows 11 (OS build 10.0.26300), x64, WebView2 installed |
| CPU | **Minimum configuration under validation** | Modern x64 desktop/laptop CPU; exact class not established | Intel Core i5-13400F (10 cores / 16 threads) |
| RAM | **Minimum configuration under validation** | 16 GB or more *(estimated, not verified on a 16 GB machine)* | 32 GB (34,191,036,416 bytes) |
| GPU | NVIDIA CUDA-capable GPU; minimum model/VRAM **under validation**. CPU fallback is available. | NVIDIA CUDA GPU of the RTX 4060 Ti 8 GB class or newer *(only RTX 4060 Ti 8 GB verified)* | NVIDIA GeForce RTX 4060 Ti, 8 GB VRAM, compute capability 8.9 |
| NVIDIA driver | Driver compatible with bundled CUDA 13 runtime; exact minimum version **NOT TESTED** | Current NVIDIA Windows driver | Driver 616.92 (CUDA UMD 13.4) |
| Storage | ~1.4 GB free for app+runtime+model plus transcripts/WebView data; minimum free space under validation | SSD with 3 GB+ free *(estimated)* | Installed app ~666 MiB + model ~668 MiB; app data/WebView small |

**Officially supported baseline established by Phase 9 testing:** Windows 11 x64 on the verified
reference hardware (i5-13400F, 32 GB RAM, RTX 4060 Ti 8 GB, driver 616.92) in both CUDA and CPU
modes, with NVIDIA GPU recommended for real-time use. Other CPU/GPU/RAM/Windows 10/VM
configurations remain unverified until tested.

## 2. Operating system and runtime prerequisites

- **OS:** Windows 11 x64 (Windows 10 version 20348 or later is required by WASAPI process loopback
  APIs; the application has not been tested on Windows 10 or Windows Server in Phase 9).
- **Architecture:** x86_64 (`x86_64-pc-windows-msvc` only). ARM64/32-bit are not supported.
- **WebView2:** Microsoft Edge WebView2 Runtime is required by Tauri; Windows 11 includes it.
  Tauri's installer may bootstrap WebView2 on systems missing it (requires internet during install
  if bootstrap is needed); this path was not tested on a clean VM.
- **No separate installs required on the verified machine:** Rust, Node.js, Python, Visual Studio
  IDE, and CUDA Toolkit are not required to run the bundled v0.1.1 runtime on the verified
  configuration. The installer bundles the NeMo-Speech.cpp/CUDA runtime DLLs, Solid Silero VAD,
  and ONNX Runtime; see caveats in `DEPENDENCY_MANIFEST.md` (MSVC runtime redistribution and
  clean-VM validation remain pending).

## 3. CPU and memory measurements (Phase 9)

Measured on the reference machine:

- **CUDA end-to-end worker test (real 7.4 s speech WAV, real-time paced):**
  `activeBackend=cuda`, `runtimeVersion=nemo-speech-asr 0.3.1`, model load (native create) 116 ms
  (plus model verification 11,296 ms), compute RTF **0.0802**, first-text latency **490 ms**,
  finalization latency **12 ms**, process RSS **568.7 MB**, GPU memory used reported by
  `nvidia-smi` **2,056 MB total** (includes Windows desktop baseline of ~1,007 MiB on this machine;
  incremental GPU usage ~1 GB).
- **CPU end-to-end worker test (same WAV):** `activeBackend=cpu`, compute RTF **0.2775** (about
  3.6× real time on this fixture), first-text latency **520 ms**, finalization **115 ms**, process
  RSS **1,082.3 MB**, GPU used ~1,004 MB system baseline.
- **Chrome live capture/transcription test:** captured 14.05 s, processed 14.08 s, zero dropped
  frames/backlog, capture→process average 0.0014 ms (max 1 ms), live ASR total RTF 0.0567,
  first-text 605 ms, finalization 12 ms.
- **Installed app 30-minute soak:** see `HARDWARE_VALIDATION_REPORT.md` for live process working
  set, GPU utilisation/memory, dropped/backlog metrics, CPU time over duration.
- **CPU fallback limitations:** CPU mode works but is significantly slower than CUDA (measured RTF
  0.2775 vs 0.0802 on the reference fixture, with larger process RSS); long-session real-time CPU
  performance on weaker CPUs is **not tested**.

Minimum CPU/RAM are intentionally not invented: the reference machine is a mid/high desktop
(i5-13400F, 32 GB) and no low-spec hardware was tested. Treat "Minimum configuration under
validation" as unresolved.

## 4. GPU, CUDA, and driver requirements

- **CUDA mode:** Requires an NVIDIA GPU with a driver compatible with the bundled CUDA 13 runtime
  (cuBLAS/cuBLASLt product 13.0.0). Verified on NVIDIA GeForce RTX 4060 Ti 8 GB, compute capability
  8.9, driver 616.92 (CUDA UMD 13.4). Other NVIDIA GPUs (including RTX 4060 non-Ti, laptops, older
  architectures) are **NOT TESTED**; do not claim all NVIDIA GPUs are supported.
- **VRAM:** minimum VRAM not established. The reference test reported ~2,056 MB total GPU memory
  used during inference including desktop baseline; 8 GB VRAM was sufficient on the reference
  machine. Lower-VRAM GPUs are not verified.
- **Driver:** no separate CUDA Toolkit installation is needed for the bundled runtime on the
  verified configuration; a compatible NVIDIA graphics driver is required. Exact minimum driver
  version is not established.
- **CPU mode:** explicit fallback is available (Recognition backend = CPU); CUDA initialization is
  not attempted/claimed in CPU mode. Real-time speed will vary by CPU; low-end CPU performance is
  unverified.

## 5. Storage requirements

Measured v0.1.1 artifacts on the reference machine:

| Item | Measured/estimated size | Notes |
|---|---|---|
| NSIS installer (`Voxen_0.1.1_x64-setup.exe`) | **469.98 MiB** (492,804,690 bytes) | Download size; SHA-256 in `SHA256SUMS.txt` |
| Installed application directory (`D:\app\Voxen`) | **~666 MiB** | Includes NeMo/CUDA runtime ~631 MiB, ONNX Runtime 17 MiB, Silero VAD 2.2 MiB, `voxen.exe` 16.9 MiB, uninstaller/licenses |
| Nemotron Streaming EN 0.6B Q8_0 model | **699,872,960 bytes (~667.5 MiB)** | Downloaded separately via Model Manager after license acceptance; not in installer |
| Silero VAD ONNX model | 2,204,103 bytes (~2.1 MiB) | Bundled |
| Local app data baseline (`%APPDATA%\com.voxen.desktop`) | ~4.1 MiB observed (1.5 MiB SQLite DB + 668 MiB model separately) | Database grows with sessions/segments; no audio is stored |
| WebView2 local cache/data (`%LOCALAPPDATA%\com.voxen.desktop`) | ~44 MiB observed | Managed by WebView2 |
| Minimum free disk for install + model | **~1.4 GB** measured components; plus headroom for transcripts/WebView/temp downloads | Model download uses a temporary `.partial` file, so allow temporary headroom (~700 MB) during first download; 3 GB+ free recommended *(estimate)* |

No audio spooling to disk occurs in live capture (bounded 30 s in-memory ring buffer).

## 6. Network requirements

- **Initial model download:** Internet access is required once to download the ~700 MB Nemotron
  model through Model Manager (configured ModelScope mirror / Hugging Face sources; HTTPS). The
  download is user-initiated and SHA-256 verified; a `.partial` file is used until complete.
- **Speech recognition:** Runs entirely locally after model installation. Audio and transcripts
  are not uploaded by the ASR pipeline; no cloud ASR/accounts/telemetry.
- **Updates:** No automatic update checker/installer is implemented in v0.1.1; checking GitHub
  Releases for newer versions may require internet manually. Model license links open in the
  system browser.
- **Installer:** WebView2 bootstrap (if WebView2 missing on older Windows) may need internet;
  Windows 11 normally already has WebView2.

## 7. Audio capture requirements and behavior

- **Technology:** Windows WASAPI Process Loopback (`ActivateAudioInterfaceAsync`,
  `AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK`, `PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE`)
  capturing the selected application and its child processes. It never falls back to system-wide
  audio, microphone, virtual audio device, or another application.
- **Verified in Phase 9:** Google Chrome (process-loopback capture, live transcription, isolation
  from a simultaneous PowerShell WAV player, silent-period handling, target exit/restart, target
  exit session failure/finalization, persistence/export) and Microsoft Edge (installed-app capture
  of `msedge.exe` PID 29704 while Chrome played a different fixture; Edge transcript isolated, no
  errors, CUDA streaming, 0 drops/backlog). Default endpoint during tests:
  `MCHOSE V9 PRO` (`{dd0eec0c-0a37-48f0-b4ef-53149781e04d}`); both Realtek High Definition Audio
  and MCHOSE V9 PRO endpoints were present on the reference machine (48 kHz, 8-channel float32 mix
  format reported by Windows).
- **Not tested in Phase 9:** VLC Media Player process-loopback (VLC not installed), default output
  device switching during capture, wired-headphone hot-plug, Bluetooth endpoint changes (no
  Bluetooth endpoint present on the validation machine), alternate audio sample rates/channel
  formats, and forced device-invalidation rebuild recovery. Phase 7 had observed Process Loopback
  continuing across a Realtek↔MCHOSE default switch without rebuild, but that is not a new Phase 9
  measurement; see `HARDWARE_VALIDATION_REPORT.md`.
- **Browser/process-tree behavior:** capture scope is the chosen process tree. A browser's audio
  for multiple tabs/windows in the same process tree may be captured together; Voxen cannot
  isolate a single tab within the same browser process tree. The selected app must have an active
  Windows audio session to appear in the source list.
- **Known restrictions:** Protected/DRM audio may be silent or unavailable through process
  loopback (reported via diagnostics, never bypassed); apps that bypass standard Windows audio
  sessions may not be capturable; exclusive-mode applications may behave differently; format
  changes/devices not listed above are unverified.

## 8. Verified reference configuration (used for all Phase 9 hardware tests)

- OS: Windows 11 build 10.0.26300, x64 (`Get-ComputerInfo` reports Windows 10 Education branding on
  this build; `nvidia-smi`/build is Windows 11 10.0.26300 as used throughout Voxen validation).
- CPU: Intel Core i5-13400F, 10 cores / 16 threads.
- RAM: 32 GB (34,191,036,416 bytes).
- GPU: NVIDIA GeForce RTX 4060 Ti 8 GB, compute capability 8.9, driver 616.92 (CUDA UMD 13.4).
- Audio endpoints: Realtek High Definition Audio and MCHOSE V9 PRO headset; default during tests:
  MCHOSE V9 PRO, 48 kHz 8-ch float32 mix format; process loopback input requested 48 kHz stereo
  PCM16 via `AUTOCONVERTPCM`.
- Runtime: NeMo-Speech.cpp v0.3.1 Windows x64 CUDA runtime + Nemotron Streaming EN 0.6B Q8_0
  (SHA-256 verified), Silero VAD v5 + ONNX Runtime 1.28.2 bundled.

## 9. Unsupported / unverified configurations (explicit)

- **Not supported:** macOS, Linux, Windows ARM64, 32-bit Windows.
- **Unverified:** Windows 10, Windows Server, Windows 11 N editions without WebView2, non-NVIDIA
  GPUs (CPU fallback may work but untested on such hardware), NVIDIA GPUs other than the reference
  RTX 4060 Ti 8 GB, 8 GB/16 GB RAM machines, low-core-count CPUs, Bluetooth audio, >2 channel /
  non-48 kHz endpoint configurations, clean Windows VM with no preinstalled Visual C++ runtime.
- **Clean-machine installer validation:** **NOT TESTED**; installer was validated by local install
  over an existing per-user installation on the reference machine.

## 10. Phase 10 multilingual addendum (v0.2.0)

Validated on the same reference machine (i5-13400F / 32 GB / RTX 4060 Ti 8 GB / Windows 11):

- **Models (manual selection only):** English uses Nemotron Streaming EN 0.6B Q8_0 (Phase 9
  requirements unchanged). Simplified Chinese, Japanese, German, Portuguese, French, Spanish and
  Korean require Nemotron 3.5 ASR Streaming 0.6B Q8_0 (~707 MiB download; ~1.35 GiB total if both
  models are installed) and its NVIDIA Open Model License (OpenMDW 1.1) acceptance. There is no
  automatic language detection.
- **VRAM / desktop baseline:** during manual Nemotron 3.5 CUDA inference, total `nvidia-smi` GPU
  memory used was ~7.3–7.5 GiB (peak 7,486 MiB) on the 8 GB reference card. The desktop/background
  GPU baseline with no Voxen GPU process was ~6.27–6.48 GiB across checks, so observed Voxen
  incremental usage was roughly 1.0–1.2 GiB, leaving ~0.7 GiB free in that environment. Headroom
  depends on other GPU applications; 8 GB completed validation, <8 GB VRAM was NOT TESTED, and
  minimum VRAM for the multilingual model is not established. Close GPU-heavy background apps if
  CUDA allocation fails on an 8 GB card.
- **System RAM:** process RSS during manual CUDA validation peaked ~606.5 MB; historical CPU probe
  ~1.07 GB. 8/16 GB system RAM machines remain untested.
- **CPU:** explicit CPU mode was probed on Nemotron 3.5 on the reference CPU (compute RTF
  ~0.36–0.39, RSS ~1.07 GB in historical probe cases). CPU is not a release requirement; low-end
  CPU performance is untested.
- **Audio capture:** Phase 10 FLEURS language/hardware validation used the offline WAV test
  harness; live WASAPI process-loopback architecture is unchanged from Phase 9. Per-language live
  WASAPI capture was not rerun in Phase 10.
- Details/measurements: `validation/phase10/README.md` and `docs/MULTILINGUAL_MODEL_GUIDE.md`.
