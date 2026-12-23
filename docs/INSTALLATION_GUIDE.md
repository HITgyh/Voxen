# Voxen Installation Guide

Voxen currently targets **Windows 11 x64**. Release builds are distributed as an NSIS per-user
installer plus a `SHA256SUMS.txt` file on GitHub Releases.

## Optional microphone input in Beta

For this feature use a Standard Beta or Lite Beta package. Keep its separate installation directory. Stable builds do not expose microphone access. Both channels share downloaded models, but have separate settings and histories.

1. In Windows Settings → Privacy & security → Microphone, allow microphone access and desktop app access. Check Settings → System → Sound → Input.
2. Select **Microphone · Beta** in the main window and confirm the device. The default is marked. Refresh after connecting a new device.
3. Confirm access and click **Test level**. Speak and check the meter. The test stops after five seconds. No speech model is needed for this test.
4. Install the recognition model for the selected language, then start transcription. Stop before switching inputs. If a device is busy, close the app holding exclusive access. If disconnected, reconnect and explicitly select it again.

## 1. System requirements

- Windows 11 x64 (Windows 10 build 20348+ minimum for WASAPI process loopback).
- Microsoft Edge WebView2 Runtime (included with Windows 11).
- NVIDIA GPU with a current driver for CUDA inference (CPU fallback is available if no CUDA GPU
  is detected).
- ~1.5 GB free disk space for the installed runtime (~630 MB NeMo/CUDA runtime resources) plus the
  separately downloaded Nemotron model (~700 MB) and transcript data.
- No separate CUDA Toolkit or Visual Studio installation is required to run the release installer.

## 2. Install from a GitHub Release

1. Open the repository's **Releases** page on GitHub.
2. Download the Windows installer asset, named deterministically as
   `Voxen_<version>_x64-setup.exe` (for example `Voxen_0.1.0_x64-setup.exe`).
3. Download `SHA256SUMS.txt` and verify the installer hash (optional but recommended):

   ```powershell
   Get-FileHash .\Voxen_0.1.0_x64-setup.exe -Algorithm SHA256
   Get-Content .\SHA256SUMS.txt
   ```

   The lowercase SHA-256 in `SHA256SUMS.txt` must match the installer file.

4. Run the installer. It uses Tauri's NSIS `currentUser` install mode, so no administrator rights
   are required.

### Unsigned installer / SmartScreen

Release builds are not currently code-signed. Windows SmartScreen may warn about an unknown
publisher. Voxen does not ask you to disable Windows security protections; code signing is tracked
as future release infrastructure work. Verify the checksum before running if you downloaded from a
mirror or are unsure.

### Clean-machine validation status

Local installer generation and payload/checksum verification are performed by
`scripts/verify-release.ps1`. Installation on a fresh, clean Windows VM is **not yet validated** and
is a first-release checklist item. Do not claim broad clean-machine portability until that
validation is complete.

## 3. First-run setup

1. Launch **Voxen**.
2. Open **Settings → Models** or click **Open Model Manager** on the Dashboard.
3. Review and accept the **NVIDIA Open Model License** for **Nemotron Speech Streaming EN 0.6B**.
4. Download the Q8_0 model (~700 MB). Voxen writes a `.partial` file, verifies size and SHA-256,
   and atomically installs the model into `%APPDATA%\com.voxen.desktop\models` (or
   `VOXEN_MODELS_DIR` if set).
5. Open **Live Transcript**, start playback in the app you want to transcribe, select the app from
   the available-application list, press **Start Listening**, and optionally **Show Floating
   Subtitles**.

## 4. Native runtime and model bundling

Release installers produced by the tag-triggered workflow include:

| Resource | Installer path | Source / verification |
|---|---|---|
| NeMo-Speech.cpp v0.3.1 Windows x64 CUDA runtime (required ASR/ggml/CUDA DLLs) | `resources/nemo-speech/bin/` | Official `NVIDIA/NeMo-Speech.cpp` v0.3.1 release archive, SHA-256 `bb10ec6d...84279`, staged by `scripts/stage-nemo-runtime.ps1` |
| NeMo upstream licenses/notices and CUDA EULA | `resources/nemo-speech/share/licenses/nemo-speech/` | Archived with the official runtime archive |
| Silero VAD v5 ONNX model | `resources/vad/silero_vad.onnx` | Bundled MIT resource |
| ONNX Runtime 1.28.2 DLL | `resources/onnxruntime/onnxruntime.dll` | Bundled MIT resource |

Not included in the installer:

- The **Nemotron Streaming EN 0.6B Q8_0 GGUF model** (~700 MB) — downloaded through Model Manager
  after explicit license acceptance.
- The optional Parakeet TDT Q8_0 model (registered/downloadable, inference not implemented).
- No model weights or audio recordings are committed to Git.

The application resolves the bundled runtime automatically from `resource_dir/nemo-speech`
(see `src-tauri/src/asr/runtime.rs`).

## 5. Development installation

### Prerequisites

- Windows 11 x64
- Node.js 24+ and npm
- Rust stable (`x86_64-pc-windows-msvc`; `src-tauri/Cargo.toml` declares `rust-version = 1.92`)
- Visual Studio Build Tools with Desktop development with C++ and Windows SDK
- Microsoft Edge WebView2 Runtime
- NVIDIA driver for CUDA development/testing (optional for CPU builds/tests)

```powershell
npm ci
npm run tauri dev
```

### Development NeMo runtime options

For development, `src-tauri/src/asr/runtime.rs` searches in this order:

1. `VOXEN_NEMO_RUNTIME_DIR` (runtime root containing `bin\` or the `bin` directory itself)
2. `%APPDATA%\com.voxen.desktop\runtime\nemo-speech\bin`
3. Tauri resource directory `resource_dir/nemo-speech` or `resource_dir/resources/nemo-speech`
4. Development workspace fallback at
   `research/benchmark/tools/nemo-speech/nemo-speech-0.3.1-windows-x86_64-cuda` (ignored by Git;
   must be acquired separately)

To install the runtime into the per-user app-data location from a local extracted runtime:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/install-nemo-runtime.ps1
```

To stage the verified runtime into `src-tauri/resources/nemo-speech` for a local NSIS build or
custom destination:

```powershell
pwsh -NoProfile -File scripts/stage-nemo-runtime.ps1
# or reuse an existing archive / destination:
pwsh -NoProfile -File scripts/stage-nemo-runtime.ps1 -ArchivePath .\nemo-speech-0.3.1-windows-x86_64-cuda.zip -Force
```

The script downloads the official upstream archive if needed, verifies its published SHA-256,
copies the 20 required DLLs plus upstream license/notice files, and refuses to continue on checksum
or missing-file errors.

## 6. Building from source

```powershell
npm ci
npm run test:scripts
npm run version:check
npm run typecheck
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml

# Executable only
npm run tauri build -- --no-bundle

# Full NSIS installer (requires staged runtime)
pwsh -NoProfile -File scripts/stage-nemo-runtime.ps1
npm run tauri build -- --bundles nsis
pwsh -NoProfile -File scripts/verify-release.ps1 -Tag v0.1.0
```

Generated outputs are ignored by Git:

- `dist/` — frontend build
- `src-tauri/target/` — Rust/Tauri build output, NSIS installer and `.nsis` working files
- `release-assets/` — installer copy + `SHA256SUMS.txt` prepared for upload
- `src-tauri/resources/nemo-speech/{bin,share}` — staged runtime binaries/licenses

## 7. Uninstalling and local data

Uninstall Voxen through Windows Settings → Apps (or the Start menu uninstaller). Local data under
`%APPDATA%\com.voxen.desktop\` (settings, SQLite database, downloaded models, runtime copy) is not
removed silently by the application; delete that directory manually if you want to remove all local
data. See [Privacy and Data Policy](PRIVACY_AND_DATA_POLICY.md).
