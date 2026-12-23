# Privacy and Data Policy

Voxen is designed as a local-first Windows application. This document describes what data the
application processes and stores, and what network operations exist.

## Summary

- **No accounts, telemetry, analytics, crash upload, or cloud transcription.**
- Audio is processed locally in memory and is not written to disk by Voxen.
- Transcripts, settings, vocabulary, and downloaded models are stored locally on the user's PC.
- The only runtime network operations are user-initiated model downloads (and the optional
  WebView2 runtime bootstrap during installer setup if WebView2 is missing).
- Interface language is independent of speech recognition. Optional local Chinese translation is off by default.

## Audio handling

- Application mode uses WASAPI process-tree loopback for one application and its children. This is the only source on stable builds and the default in Beta. There is no microphone fallback.
- Standard Beta and Lite Beta can enumerate Windows capture endpoints after Microphone is selected. No audio starts until you confirm the device and start a test or transcription. A selected input can pick up nearby voices. Obtain permission before transcribing others.
- The level test displays peak levels for up to five seconds. It creates no transcript or recording. Live microphone sessions use one device at a time. A changed default does not redirect the session. Stop explicitly before closing to the tray if you do not want background capture.
- Standard Beta stores the microphone display name with local session history and can include it in exported metadata. Review files before sharing. Lite uses an in-memory database. The endpoint ID and microphone consent are not saved as startup preferences.
- Captured audio passes through an in-memory bounded ring buffer (30 s capacity), is resampled to
  16 kHz mono float32, segmented by Silero VAD, and streamed to the local NeMo-Speech.cpp ASR
  engine. Audio is not written to disk by the live capture path.
- The legacy WAV test harness in Dashboard diagnostics reads a local WAV file explicitly chosen by
  the user for engine diagnostics; it does not copy or modify the source file.
- Protected/DRM audio may be silent or unavailable through process loopback; Voxen does not
  attempt to bypass protection.

## Data stored locally

Default location: `%APPDATA%\com.voxen.desktop\` (Windows roaming app data). Paths can be inspected
in Settings → About.

| Data | Default location | Purpose |
|---|---|---|
| Settings | `settings.json` | UI theme/language, audio/VAD/inference/subtitle/shortcut/storage/vocabulary/window/onboarding preferences. |
| Transcript database | `voxen.db` (+ WAL/SHM files) | SQLite library: sessions, transcript segments and words, FTS5 search index, session tags, transcript edits, vocabulary entries. |
| Downloaded models | `models\` (or `VOXEN_MODELS_DIR`) | Nemotron model GGUF and any optional model downloaded by the user. |
| NeMo runtime copy (optional dev/manual install) | `runtime\nemo-speech\` | Per-user copy installed by `scripts/install-nemo-runtime.ps1` if used. |

WebView/browser cache data is managed by Microsoft Edge WebView2 under the standard Windows user
profile location.

## Network operations

- Interactive setup can download Intel OpenMP from files.pythonhosted.org after user selection. Setup verifies both the package and DLL hashes and requests license acceptance. Silent installations skip this download.

- **Model downloads:** When the user accepts a required model license and starts a download in
  Model Manager, Voxen fetches the model from configured public URLs (ModelScope mirror / Hugging
  Face for ASR models; pinned Voxen translation-model package URLs for optional OPUS-MT models)
  using HTTPS (`reqwest` with rustls). Downloads use `.partial` temporary files and are verified
  by size and SHA-256 before installation. Optional translation runs locally on CPU and sends no
  transcript text to any service. The user can cancel downloads at any time.
- **No background network traffic:** Voxen does not send transcripts, audio, diagnostics, or
  identifiers anywhere. There is no auto-update check in this version.
- **Installer dependencies:** The NSIS installer bundles the required NeMo-Speech.cpp/ONNX/VAD
  runtime resources; if Microsoft Edge WebView2 is missing on older Windows versions, Tauri's
  standard WebView2 bootstrap behavior may retrieve it from Microsoft. Windows 11 includes WebView2.
- **License links:** opening model license/source URLs from Model Manager uses the system browser.

## User controls and deletion

- Delete individual sessions (and their segments/words/search entries) from History with inline
  confirmation. Active recording sessions must be stopped first.
- Remove downloaded models from Settings → Models (in-use models are protected); remove local data
  by deleting files under the app data directory.
- Uninstalling Voxen through Windows removes the application; local app data is left in place so
  users can decide whether to delete it manually.
- Details of every export (TXT/SRT/VTT/JSON) and manual segment edit remain entirely local on disk
  in the location chosen by the user.

## Diagnostics

Dashboard diagnostics display real local backend values (ASR runtime/model state, audio formats,
VAD/backlog/drop metrics, device recovery events, storage info, system/GPU info). Technical error
details are shown locally and can be copied by the user; they are not uploaded automatically.
Transcripts and local logs may contain sensitive content—share them only intentionally.

## Third-party components

Third-party libraries and models have their own licenses and privacy terms (notably NVIDIA model
license terms for Nemotron/Parakeet and CUDA runtime terms). See
[`THIRD_PARTY_NOTICES.md`](../THIRD_PARTY_NOTICES.md) and
[Dependency Manifest](DEPENDENCY_MANIFEST.md).
