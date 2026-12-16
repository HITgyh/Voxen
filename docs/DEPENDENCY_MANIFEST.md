# Voxen Dependency Manifest & Third-Party Audit

Date: 2026-12-16
Scope: audited dependencies and runtime assets for the Windows x64 application and its GitHub
release pipeline. This is an engineering audit, not legal advice; review license obligations before
public distribution.

## 1. Distribution summary

| Component | Required at runtime? | Bundled in NSIS installer? | Committed to Git? | License | Acquisition |
|---|---|---|---|---|---|
| NeMo-Speech.cpp v0.3.1 Windows x64 CUDA runtime (20 DLLs) | Yes (ASR engine) | **Yes** (`resources/nemo-speech/bin/`) | **No** (staged, ignored) | Apache-2.0 + third-party notices; CUDA runtime libraries under NVIDIA CUDA EULA | Official GitHub release archive; SHA-256 verified by `scripts/stage-nemo-runtime.ps1` |
| CUDA runtime/cuBLAS DLLs (`ggml-cuda.dll`, `cublas64_13.dll`, `cublasLt64_13.dll`, part of NeMo archive) | Yes for CUDA backend | **Yes** | No | Included in NeMo release under NVIDIA CUDA Toolkit EULA (Attachment A redistributables) | Same verified NeMo archive |
| MSVC runtime DLLs (`msvcp140*.dll`, `vcruntime140*.dll`, `concrt140.dll`, `vcomp140.dll`) | Yes | **Yes** | No | Microsoft Visual C++ redistributable terms (as packaged by upstream NeMo release) | Same verified NeMo archive |
| Silero VAD v5 ONNX model (`silero_vad.onnx`, 2,204,103 bytes) | Yes (VAD) | **Yes** (`resources/vad/`) | **Yes** (explicit `.gitignore` exception) | MIT | Bundled upstream model file; license copy in `src-tauri/resources/vad/SILERO_VAD_LICENSE.txt` |
| ONNX Runtime 1.28.2 (`onnxruntime.dll`, 17,799,168 bytes) | Yes (VAD inference) | **Yes** (`resources/onnxruntime/`) | **Yes** | MIT | Bundled official Windows x64 DLL; license copy in `src-tauri/resources/onnxruntime/ONNXRUNTIME_LICENSE.txt` |
| Nemotron Speech Streaming EN 0.6B Q8_0 GGUF (~699.9 MB) | Yes (ASR model) | **No** (download on demand) | **No** | NVIDIA Open Model License | Model Manager after explicit license acceptance; size + SHA-256 verified |
| Parakeet TDT 0.6B v3 Q8_0 GGUF (~714 MB) | Optional; inference not implemented | **No** | **No** | CC-BY-4.0 | Registered/downloadable only |
| Microsoft Edge WebView2 Runtime | Yes (UI host) | No (OS component; included with Windows 11) | No | Microsoft distribution terms | Windows 11 / Tauri WebView2 bootstrap if missing |
| NVIDIA GPU driver | Yes for CUDA | No | No | NVIDIA driver license | User-installed; required for CUDA execution (CPU fallback exists) |
| Windows WASAPI / Win32 / COM APIs | Yes | OS-provided | No | Windows OS terms | Built into Windows 10 build 20348+ / Windows 11 |

No Nemotron/Parakeet model weights or audio recordings are committed to Git or included in the
installer. Staged NeMo binaries under `src-tauri/resources/nemo-speech/{bin,share}` are git-ignored
except the placeholder `README.md`.

## 2. NeMo-Speech.cpp v0.3.1 runtime (bundled at release time)

- **Upstream:** NVIDIA NeMo-Speech.cpp, tag `v0.3.1`
  (`https://github.com/NVIDIA/NeMo-Speech.cpp/releases/tag/v0.3.1`).
- **Archive:** `nemo-speech-0.3.1-windows-x86_64-cuda.zip`
  - Size: 508,634,333 bytes
  - SHA-256: `bb10ec6dc4bbc0b385a3a8c104ec85e64453a66b55ed1b7634fb978ea3844279`
  - URL: `https://github.com/NVIDIA/NeMo-Speech.cpp/releases/download/v0.3.1/nemo-speech-0.3.1-windows-x86_64-cuda.zip`
  - Extracted directory: `nemo-speech-0.3.1-windows-x86_64-cuda/`
- **Architecture:** Windows x86_64, CUDA build.
- **Redistribution license:** Apache License 2.0 (`share/licenses/nemo-speech/LICENSE`), NOTICE,
  and `THIRD_PARTY_NOTICES.md` (ggml/llama.cpp MIT, miniaudio, cpp-httplib, SentencePiece/Apache-2.0,
  protobuf/BSD, abseil/Apache-2.0, and others as listed upstream). NVIDIA CUDA redistributable
  libraries are governed by the CUDA Toolkit EULA bundled at
  `share/licenses/nemo-speech/nvidia/cuda-runtime/EULA.txt`; Attachment A lists redistributable
  CUDA runtime/cuBLAS libraries with architecture/version-specific filename variants.
- **Required DLLs staged (20, ~630.1 MB):**
  `nemo_speech_asr_c.dll`, `nemo_speech_asr.dll`, `nemo_speech_speechlm.dll`, `ggml.dll`,
  `ggml-base.dll`, `ggml-cpu.dll`, `ggml-cuda.dll`, `llama.dll`, `llama-common.dll`,
  `cublas64_13.dll`, `cublasLt64_13.dll`, `vcomp140.dll`, `concrt140.dll`, `msvcp140.dll`,
  `msvcp140_1.dll`, `msvcp140_2.dll`, `msvcp140_atomic_wait.dll`, `msvcp140_codecvt_ids.dll`,
  `vcruntime140.dll`, `vcruntime140_1.dll`.
- **Not staged:** CLI/NMT/TTS binaries (`nemo-speech.exe`, `nemo_speech_nmt*.dll`,
  `nemo_speech_tts.dll`), import libs, headers, optional ITN/TN config archives.
- **Bundled license/notice files:** the entire upstream
  `share/licenses/nemo-speech/` tree is copied into `resources/nemo-speech/share/licenses/nemo-speech/`
  including `LICENSE`, `NOTICE`, `THIRD_PARTY_NOTICES.md`, third-party sub-licenses, and
  `nvidia/cuda-runtime/EULA.txt`. `share/doc/nemo-speech/README.md` and a generated
  `runtime-info.json` manifest are also staged.
- **Reproducible acquisition:** `scripts/stage-nemo-runtime.ps1` downloads the official archive if
  no local verified archive/cache exists, checks the SHA-256 above, extracts to a temporary
  directory, copies required DLLs + licenses, validates required license/notice files, writes
  `runtime-info.json`, and fails on any missing/corrupt file. In CI the official archive is
  downloaded per release build (no binaries committed).
- **Runtime lookup:** `src-tauri/src/asr/runtime.rs` resolves in order:
  `VOXEN_NEMO_RUNTIME_DIR`, app-data runtime, bundled `resource_dir/nemo-speech`, development
  workspace fallback. The installer places the runtime at `resources/nemo-speech/bin/`.
- **Verification:** local NSIS build generated `Voxen_0.1.0_x64-setup.exe` (492,786,814 bytes,
  469.96 MiB) and the generated NSIS script included all required runtime DLLs and license files.
  `scripts/verify-release.ps1` fails if any required DLL/license, Silero VAD or ONNX Runtime is
  missing, if model weights appear, or if the installer/app architecture/version/hash is wrong.
- **Redistribution notes / open compliance item:** NeMo-Speech.cpp's own license is Apache-2.0 and
  the archive ships the CUDA EULA/third-party notices for redistribution with applications. The
  project bundles those texts unmodified. A final legal/compliance review of NVIDIA CUDA runtime
  and Microsoft VC++ runtime redistribution obligations is recommended before broad public binary
  distribution. If the project cannot accept those conditions, the fallback is to ship without the
  NeMo runtime and require `scripts/install-nemo-runtime.ps1`/manual installation; that would be a
  functional release blocker for ASR and must be resolved before publishing.

## 3. Silero VAD v5 ONNX (required small runtime asset)

- **File:** `src-tauri/resources/vad/silero_vad.onnx`
- **Size:** 2,204,103 bytes
- **SHA-256:** `f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31`
- **Source:** Silero VAD (`https://github.com/snakers4/silero-vad`, `src/silero_vad/data/silero_vad.onnx`), v5.
- **License:** MIT; license text at `src-tauri/resources/vad/SILERO_VAD_LICENSE.txt`
  (SHA-256 `2e63e9a38b6e8fc0c7bc37ce174caca1862870856c6daf5697cfb785e925520b`).
- **Bundling:** Required at runtime; small enough to commit; bundled to installer `resources/vad/`.
  `.gitignore` excludes `*.onnx` but explicitly un-ignores this required runtime file. All other
  ONNX files in `research/` are downloadable/temporary benchmark models and remain ignored.
- **Architecture:** ONNX model is architecture-independent bytes; executes through ONNX Runtime on
  CPU. Reproducible from upstream; checked hash recorded here.

## 4. ONNX Runtime 1.28.2 (required small runtime asset)

- **File:** `src-tauri/resources/onnxruntime/onnxruntime.dll`
- **Size:** 17,799,168 bytes
- **SHA-256:** `7f66f939a881baf4f46a2216496798edf4a1429878b646d12674aa62f27d8a25`
- **Version metadata:** FileVersion/ProductVersion `1.28.2`; description ONNX Runtime, Microsoft Corporation.
- **Architecture:** Windows x64 DLL (loaded dynamically by the `ort` crate).
- **License:** MIT; license text at `src-tauri/resources/onnxruntime/ONNXRUNTIME_LICENSE.txt`
  (SHA-256 `d25deed12d803f6c973597348627b1939e2d19bbc28fda83c93ea0cde44702da`).
- **Source:** Microsoft ONNX Runtime (`https://github.com/microsoft/onnxruntime`), release 1.28.2.
- **Bundling:** Required at runtime; tracked (17.8 MB) and bundled to `resources/onnxruntime/`.
  Could alternatively be fetched reproducibly during CI from the official release, but the pinned
  DLL + license is currently kept in-repo per project requirement not to delete required runtime
  DLLs merely to reduce repository size.

## 5. Downloadable ASR models (not bundled, not committed)

| Model | Registry ID / filename | Size (bytes) | SHA-256 | License | Sources |
|---|---|---:|---|---|---|
| Nemotron Speech Streaming EN 0.6B Q8_0 | `nemotron-streaming-en-0.6b-q8_0` / `nemotron-speech-streaming-en-0.6b.q8_0.gguf` | 699,872,960 | `d9a01898d2a611c8764e23a1c2f45e70bbd5a425dc4de93692ac951dd603812d` | NVIDIA Open Model License (snapshot: `licenses/NVIDIA-Open-Model-License.html`) | ModelScope `nv-community/nemotron-speech-streaming-en-0.6b`; Hugging Face `nvidia/nemotron-speech-streaming-en-0.6b` |
| Parakeet TDT 0.6B v3 Q8_0 | `parakeet-tdt-0.6b-v3-q8_0` / `parakeet-tdt-0.6b-v3.q8_0.gguf` | 713,975,456 | `e3880d0aaaaf2c308ea2c35016b2b895c423eb3fda924c1b463d1c19b7f4d32e` | CC-BY-4.0 | ModelScope `nv-community/parakeet-tdt-0.6b-v3`; Hugging Face `nvidia/parakeet-tdt-0.6b-v3` |

Only the Nemotron model is usable for inference in this build; Parakeet is registered/downloadable
for roadmap/compatibility transparency but its inference path is explicitly not implemented.
Downloads require explicit license acceptance and are verified before installation. Neither model
is included in Git or the installer. See `THIRD_PARTY_NOTICES.md` and
`licenses/NVIDIA-Open-Model-License.html`.

## 6. Application framework and Rust/npm libraries

Exact resolved versions are pinned in `package-lock.json` and `src-tauri/Cargo.lock`; both lockfiles
are committed. Direct dependencies:

### Frontend (`package.json`)

| Package | Version | License |
|---|---|---|
| `@tauri-apps/api` | 2.13.0 | Apache-2.0 OR MIT |
| `i18next` / `react-i18next` | 25.10.10 / 16.6.6 | MIT |
| `react` / `react-dom` | 19.3.1 | MIT |
| `@tauri-apps/cli` | 2.13.1 | Apache-2.0 OR MIT |
| `@vitejs/plugin-react` | 6.0.1 | MIT |
| `typescript` | 7.0.2 | Apache-2.0 |
| `vite` | 8.4.4 | MIT |
| `@types/react` / `@types/react-dom` | 19.2.14 / 19.2.3 | MIT |

### Rust (`src-tauri/Cargo.toml`, `Cargo.lock`)

| Crate | Version | License (upstream) |
|---|---|---|
| `tauri` / `tauri-build` | 2.13.1 (major 2) | Apache-2.0 OR MIT |
| `serde` / `serde_json` | 1.0.230 / 1.x | Apache-2.0 OR MIT |
| `rusqlite` (bundled SQLite) | 0.44.0 | MIT; SQLite public domain |
| `sysinfo` | 0.40.5 | MIT |
| `libloading` | 0.9.1 (direct, 0.9 range) | ISC |
| `sha2` | 0.11.3 | MIT OR Apache-2.0 |
| `hex` | 0.4.x | MIT OR Apache-2.0 |
| `reqwest` (rustls) | 0.12.28 | MIT OR Apache-2.0 |
| `rfd` | 0.18.0 | MIT |
| `uuid` | 1.29.3 | Apache-2.0 OR MIT |
| `tokio` | 1.54.2 | MIT |
| `ort` (dynamic loading) | 2.0.0-rc.15 (pinned `=`) | MIT OR Apache-2.0 |
| `windows` / `windows-core` | 0.101.0 (direct) | MIT OR Apache-2.0 |
| `tempfile` (dev) | 3.27.0 | MIT OR Apache-2.0 |

Transitive crate licenses are recorded in their crate manifests and `Cargo.lock`; generate a full
license bundle (for example with `cargo-about`) before distributing source/binary notices if
required by your release process.

### OS / platform frameworks

- Windows WASAPI process-loopback, `IMMNotificationClient`, `RegisterHotKey`, Shell/Startup Run
  key, Win32 window APIs — provided by Windows OS; no extra capture DLLs or virtual audio drivers.
- Microsoft Edge WebView2 Runtime — OS/WebView2 component used by Tauri.

## 7. Repository hygiene decisions

- Required runtime resources tracked: `src-tauri/resources/vad/silero_vad.onnx` +
  `SILERO_VAD_LICENSE.txt`, `src-tauri/resources/onnxruntime/onnxruntime.dll` +
  `ONNXRUNTIME_LICENSE.txt`.
- Staged NeMo runtime (`src-tauri/resources/nemo-speech/bin`, `share`, `runtime-info.json`) ignored;
  only placeholder `README.md` tracked.
- Downloadable models/datasets/tools/venvs/logs under `research/benchmark/` ignored; small
  benchmark result JSON/Markdown docs and scripts preserved.
- Validation README procedures preserved; machine-specific screenshots/logs/JSON/CSV/raw audio
  under `validation/` ignored; curated public screenshots copied into `docs/images/`.
- Build outputs (`dist/`, `src-tauri/target/`, `target/`), dependencies (`node_modules/`), caches,
  crash dumps, local databases/audio, environment/secrets/signing material ignored.
- No credentials, API keys, certificates, private keys, model weights or recordings were found in
  tracked candidates during the audit.

## 8. Known unresolved dependency/compliance items

1. **Voxen application license:** no `LICENSE` selected/created yet; project owner decision required
   before public open-source distribution. This does not affect third-party licenses.
2. **CUDA/VC++ redistribution legal review:** engineering audit confirms upstream archive contains
   the CUDA EULA + third-party notices and attribution/restriction files are bundled; final legal
   confirmation of NVIDIA CUDA EULA / Microsoft VC++ runtime redistribution for public binaries is
   recommended before broad public release.
3. **Clean-machine installer validation:** install/run on a fresh Windows 11 VM (with and without
   an NVIDIA GPU) is pending; local NSIS build + payload checks passed.
4. **Hardware CI gap:** hosted `windows-latest` cannot run CUDA/WASAPI integration tests; those
   remain `#[ignore]`d and require manual/self-hosted NVIDIA hardware validation.
