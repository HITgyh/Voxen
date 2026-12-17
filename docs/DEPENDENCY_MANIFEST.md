# Voxen Dependency Manifest & Runtime Deployment Audit

Date: 2026-12-16
Version audited: v0.1.1 (Windows x64)
Scope: runtime dependencies, native DLLs, models, Rust/npm packages, licenses, and deployment
strategy for the installed Windows application. This is an engineering audit, not legal advice;
see `docs/LICENSE_AUDIT.md` for the license comparison and owner decisions.

## 1. Distribution summary

| Component | Required at runtime? | Bundled in NSIS installer? | Committed to Git? | License | Acquisition / verification |
|---|---|---|---|---|---|
| NeMo-Speech.cpp v0.3.1 Windows x64 CUDA runtime (20 DLLs) | Yes (ASR) | **Yes** (`$INSTDIR\nemo-speech\bin\`) | No (staged, ignored) | Apache-2.0 + upstream third-party notices; CUDA libs under NVIDIA CUDA EULA | Official `NVIDIA/NeMo-Speech.cpp` v0.3.1 release archive, SHA-256 `bb10ec6dc4bbc0b385a3a8c104ec85e64453a66b55ed1b7634fb978ea3844279`; `scripts/stage-nemo-runtime.ps1` |
| NVIDIA CUDA/cuBLAS DLLs (`cublas64_13.dll`, `cublasLt64_13.dll`) | Yes for CUDA backend | **Yes** (`nemo-speech\bin\`) | No | NVIDIA CUDA Toolkit EULA Attachment A redists | Included in official NeMo archive; EULA bundled |
| MSVC runtime DLLs (`msvcp140*.dll`, `vcruntime140*.dll`, `concrt140.dll`, `vcomp140.dll`) | Yes for NeMo native DLLs | **Yes app-local** (`nemo-speech\bin\`) | No | Microsoft Visual C++ Redistributable terms (Restricted; confirmation pending) | Included unmodified in official NeMo archive; see §4 |
| Silero VAD v5 ONNX (`silero_vad.onnx`) | Yes (VAD) | **Yes** (`$INSTDIR\vad\`) | **Yes** (`.gitignore` exception) | MIT | `src-tauri/resources/vad/`, 2,204,103 bytes, SHA-256 `f6f4407b...8e09b31` |
| ONNX Runtime 1.28.2 (`onnxruntime.dll`) | Yes (VAD CPU inference) | **Yes** (`$INSTDIR\onnxruntime\`) | **Yes** | MIT | `src-tauri/resources/onnxruntime/`, 17,799,168 bytes, SHA-256 `7f66f939...7d8a25` |
| Native translation runtime (`voxen_translation_bridge.dll`, CTranslate2 4.9.3 `ctranslate2.dll`, Intel OpenMP `libiomp5md.dll`) | Optional translation (CPU INT8) | Bridge and CTranslate2 only. Setup optionally retrieves Intel OpenMP from PyPI | No (DLLs staged/ignored; notices tracked) | CTranslate2 MIT; SentencePiece 0.1.99 Apache-2.0 (static); Intel OpenMP under Intel oneAPI terms (see `INTEL_OPENMP_NOTICE.txt`) | `scripts/stage-translation-runtime.ps1`, pinned SHA-256 values verified by `scripts/verify-release.ps1` |
| OPUS-MT translation models (six IDs; Apache-2.0) | Optional translation | **No** | No | Apache-2.0 (Helsinki-NLP model cards/metadata; notices preserved per model directory) | Model Manager user download to `%LOCALAPPDATA%\VoxenTranslationModels`, per-file SHA-256 verification |
| Nemotron Speech Streaming EN 0.6B Q8_0 GGUF | Yes (ASR model) | **No** | No | NVIDIA Open Model License | Model Manager user download after license acceptance; 699,872,960 bytes, SHA-256 `d9a01898...03812d` |
| Parakeet TDT 0.6B v3 Q8_0 GGUF | Optional; inference not implemented | No | No | CC-BY-4.0 | Registered/downloadable only; 713,975,456 bytes, SHA-256 `e3880d0a...f4d32e` |
| Microsoft Edge WebView2 Runtime | Yes (UI host) | No (Windows 11 includes; Tauri bootstrap if missing) | No | Microsoft terms | OS/WebView2 |
| NVIDIA GPU driver | Yes for CUDA | No | No | NVIDIA driver license | User-provided; reference driver 616.92, CUDA UMD 13.4 |
| Windows APIs (WASAPI/COM/Win32/UCRT API sets) | Yes | OS-provided | No | Windows OS license | Windows 11 verified; Windows 10 build 20348+ expected but untested |

No model weights, audio recordings, or staged NeMo/CUDA/MSVC binaries are committed to Git.
`src-tauri/resources/nemo-speech` contains only the tracked placeholder `README.md`; `bin/`,
`share/`, `runtime-info.json` are ignored and populated by `scripts/stage-nemo-runtime.ps1` at
release/staging time.

## 2. Native runtime DLL dependency table

All binaries below are Windows **x86_64** (`PE machine 0x8664`). Installed locations are relative to
the per-user install directory (`$INSTDIR`, verified at `D:\app\Voxen` on the validation machine;
the Tauri resource directory equals the install directory for these resources). Staging source
location is `src-tauri/resources/nemo-speech/bin/` (stage script) / `$INSTDIR/nemo-speech/bin/`
(installed).

| DLL filename | Component | Version | Arch | Source location | Runtime requirement | Redistribution permission | Installer destination |
|---|---|---|---|---|---|---|---|
| `nemo_speech_asr_c.dll` | NeMo-Speech.cpp ASR C ABI wrapper | NeMo-Speech.cpp v0.3.1 | x64 | Official NeMo archive `bin/` | **Required**; loaded directly by Voxen via `LoadLibraryExW(..., LOAD_WITH_ALTERED_SEARCH_PATH)` | Apache-2.0 verified (unsigned) | `nemo-speech/bin/` |
| `nemo_speech_asr.dll` | NeMo-Speech.cpp ASR core | v0.3.1 | x64 | Same archive | Required dependency of `nemo_speech_asr_c.dll` / `nemo_speech_speechlm.dll` | Apache-2.0 verified (unsigned) | `nemo-speech/bin/` |
| `nemo_speech_speechlm.dll` | NeMo-Speech.cpp speech language model runtime | v0.3.1 | x64 | Same archive | Required dependency of `nemo_speech_asr_c.dll` | Apache-2.0 verified (unsigned) | `nemo-speech/bin/` |
| `ggml.dll` | ggml core (llama.cpp-derived) | v0.3.1 archive build | x64 | Same archive | Required dependency of NeMo/llama DLLs | MIT (ggml/llama.cpp) verified via bundled notices (unsigned) | `nemo-speech/bin/` |
| `ggml-base.dll` | ggml base backend | v0.3.1 archive build | x64 | Same archive | Required dependency of ggml/Nemo DLLs | MIT verified via notices (unsigned) | `nemo-speech/bin/` |
| `ggml-cpu.dll` | ggml CPU backend | v0.3.1 archive build | x64 | Same archive | Required for CPU backend (and loaded by ggml) | MIT verified (unsigned) | `nemo-speech/bin/` |
| `ggml-cuda.dll` | ggml CUDA backend | v0.3.1 archive build | x64 | Same archive | Required for CUDA backend | MIT verified; uses CUDA runtime under NVIDIA EULA (unsigned) | `nemo-speech/bin/` |
| `llama.dll` | llama.cpp runtime | v0.3.1 archive build | x64 | Same archive | Required dependency of `llama-common.dll` / `nemo_speech_speechlm.dll` | MIT verified via bundled notices (unsigned) | `nemo-speech/bin/` |
| `llama-common.dll` | llama.cpp common helpers | v0.3.1 archive build | x64 | Same archive | Required dependency of `nemo_speech_speechlm.dll` | MIT verified via bundled notices (unsigned) | `nemo-speech/bin/` |
| `cublas64_13.dll` | NVIDIA CUDA BLAS (cuBLAS 13) | Product 13.0.0; file 6.14.11.1300 | x64 | Same archive (CUDA 13 redistributable) | Required for CUDA inference (`ggml-cuda.dll` imports it) | CUDA EULA Attachment A lists redistributable CUDA BLAS libraries incl. version-suffixed variants; EULA bundled. **Verified listing; legal review pending** (NVIDIA signed) | `nemo-speech/bin/` |
| `cublasLt64_13.dll` | NVIDIA CUDA BLAS Light (cuBLASLt 13) | Product 13.0.0; file 6.14.11.1300 | x64 | Same archive | Required dependency of `cublas64_13.dll` | Same CUDA EULA terms; legal review pending (NVIDIA signed) | `nemo-speech/bin/` |
| `vcomp140.dll` | Microsoft Visual C++ OpenMP runtime | 14.44.35211.0 | x64 | Same archive (MSVC redistributable files) | Required dependency of `ggml-base.dll` / `ggml-cpu.dll` | **Restricted/Pending**: Microsoft Visual C++ Redistributable terms; bundled unmodified from upstream archive (Microsoft signed) | `nemo-speech/bin/` |
| `msvcp140.dll` | Microsoft C++ standard library runtime | 14.44.35211.0 | x64 | Same archive | Required dependency of NeMo/ggml/llama DLLs | Same Microsoft terms; pending confirmation (Microsoft signed) | `nemo-speech/bin/` |
| `msvcp140_1.dll` | Microsoft C++ runtime component | 14.44.35211.0 | x64 | Same archive | Bundled upstream runtime component; dependency of `msvcp140_1` consumer | Same Microsoft terms; pending (Microsoft signed) | `nemo-speech/bin/` |
| `msvcp140_2.dll` | Microsoft C++ runtime component | 14.44.35211.0 | x64 | Same archive | Bundled upstream runtime component | Same Microsoft terms; pending (Microsoft signed) | `nemo-speech/bin/` |
| `msvcp140_atomic_wait.dll` | Microsoft C++ runtime component | 14.44.35211.0 | x64 | Same archive | Bundled upstream runtime component | Same Microsoft terms; pending (Microsoft signed) | `nemo-speech/bin/` |
| `msvcp140_codecvt_ids.dll` | Microsoft C++ runtime component | 14.44.35211.0 | x64 | Same archive | Bundled upstream runtime component | Same Microsoft terms; pending (Microsoft signed) | `nemo-speech/bin/` |
| `vcruntime140.dll` | Microsoft Visual C runtime | 14.44.35211.0 | x64 | Same archive | Required dependency of NeMo/ggml/llama/msvcp DLLs | Same Microsoft terms; pending (Microsoft signed) | `nemo-speech/bin/` |
| `vcruntime140_1.dll` | Microsoft Visual C runtime component | 14.44.35211.0 | x64 | Same archive | Required dependency of NeMo/ggml/llama DLLs | Same Microsoft terms; pending (Microsoft signed) | `nemo-speech/bin/` |
| `concrt140.dll` | Microsoft Concurrency Runtime | 14.44.35211.0 | x64 | Same archive | Bundled from upstream runtime set; not directly imported by the core ASR DLLs in the PE import scan (retained for upstream packaging compatibility) | Same Microsoft terms; pending (Microsoft signed) | `nemo-speech/bin/` |
| `onnxruntime.dll` | Microsoft ONNX Runtime | 1.28.2 | x64 | Bundled repo resource (`src-tauri/resources/onnxruntime/`) | **Required** for Silero VAD inference; dynamically loaded by `ort` | **Verified MIT** (unsigned binary) | `onnxruntime/` |
| `silero_vad.onnx` | Silero VAD v5 model data | v5 (2,204,103 bytes) | N/A | Bundled repo resource (`src-tauri/resources/vad/`) | **Required** for speech segmentation | **Verified MIT** | `vad/` |

### PE import/dependency findings (verified on installed v0.1.1 binaries)

- `nemo_speech_asr_c.dll` imports `nemo_speech_speechlm.dll`, `nemo_speech_asr.dll`, MSVC runtime
  (`MSVCP140`, `VCRUNTIME140`, `VCRUNTIME140_1`), UCRT API sets (`api-ms-win-crt-*`), `KERNEL32`.
- `ggml-cuda.dll` imports `ggml-base.dll` and `cublas64_13.dll`; `cublas64_13.dll` imports
  `cublasLt64_13.dll`.
- `ggml-base.dll`/`ggml-cpu.dll` import `VCOMP140.DLL`, `MSVCP140.dll`, `VCRUNTIME140*.dll` and UCRT
  API sets; `llama*`/`nemo_speech_speechlm.dll` import `ggml`, `llama`, `MSVCP140`,
  `VCRUNTIME140*`; `dbghelp.dll` is OS-provided.
- `onnxruntime.dll` imports only Windows system/API-set DLLs (`KERNEL32`, `ADVAPI32`, `SETUPAPI`,
  `dxgi`, `dbghelp`, `api-ms-win-core-path-l1-1-0`), no MSVC runtime DLL.
- `voxen.exe` itself imports Windows system/OLE/COM/GDI/network DLLs and UCRT API sets; it does
  **not** import `MSVCP140` or `VCRUNTIME140` (Rust executable statically links/uses OS APIs).
- `api-ms-win-crt-*` (Universal CRT) and `dbghelp.dll` are Windows 10/11 OS components; Voxen does
  not bundle the UCRT.

### CUDA version and driver compatibility

- Bundled CUDA user-mode libraries identify as **CUDA 13** cuBLAS/cuBLASLt: product version
  `13.0.0`, file version `6,14,11,1300`, signed by NVIDIA Corporation. `ggml-cuda.dll` is built
  from the NeMo-Speech.cpp v0.3.1 Windows x64 CUDA archive against this CUDA runtime.
- The validation machine reports NVIDIA driver **616.92**, CUDA UMD version **13.4**, GPU
  `NVIDIA GeForce RTX 4060 Ti` 8 GB (compute capability 8.9). CUDA inference and CUBLAS execution
  succeeded on this configuration during Phase 9 hardware tests.
- **Minimum NVIDIA driver version:** not independently established/tested; a driver compatible
  with the bundled CUDA 13 runtime is required. Do not assume arbitrary older drivers work until
  tested.
- No CUDA Toolkit, Rust, Node.js, Python, or Visual Studio IDE is required on an end-user machine
  for the bundled runtime on the verified configuration; clean-VM validation is still pending.

## 3. Deployment configuration audit

- **Staging:** `scripts/stage-nemo-runtime.ps1` downloads/reuses the official archive, verifies
  SHA-256 `bb10ec6dc4bbc0b385a3a8c104ec85e64453a66b55ed1b7634fb978ea3844279`, copies the 20 DLLs
  listed above to `src-tauri/resources/nemo-speech/bin/`, copies the full upstream
  `share/licenses/nemo-speech/` tree (including `LICENSE`, `NOTICE`, `THIRD_PARTY_NOTICES.md`,
  third-party licenses, and `nvidia/cuda-runtime/EULA.txt`) and doc README, and writes
  `runtime-info.json`. It fails on missing files or checksum mismatch.
- **Bundling:** `src-tauri/tauri.conf.json` maps `resources/nemo-speech/` → `nemo-speech/`,
  `resources/vad/...` → `vad/...`, `resources/onnxruntime/...` → `onnxruntime/...`. Generated NSIS
  installer places them at `$INSTDIR\nemo-speech\...`, `$INSTDIR\vad\...`, and
  `$INSTDIR\onnxruntime\...` (verified in generated `installer.nsi`).
- **Lookup:** `src-tauri/src/asr/runtime.rs` resolves in order: `VOXEN_NEMO_RUNTIME_DIR`,
  app-data `runtime\nemo-speech`, bundled `resource_dir\nemo-speech` (and
  `resource_dir\resources\nemo-speech`), development workspace fallback. Installed v0.1.1 loads the
  bundled runtime successfully; live tests with `VOXEN_NEMO_RUNTIME_DIR` pointed at the installed
  runtime passed.
- **DLL search:** `NemoLibrary::load` uses `LoadLibraryExW` with `LOAD_WITH_ALTERED_SEARCH_PATH`
  (`src-tauri/src/asr/nemo_sys.rs`), so dependencies in `nemo-speech\bin\` (ggml/llama/NVIDIA/MSVC)
  are resolved from the app-local runtime directory before standard search paths. This is why the
  application-local runtime works without system CUDA Toolkit.
- **Release safety:** `scripts/verify-release.ps1` checks required DLLs/licenses/model-weight
  exclusion, x64 executable, version metadata, deterministic installer name
  (`Voxen_<version>_x64-setup.exe`), generated NSIS entries, and SHA-256 output.

## 4. CUDA and MSVC runtime redistribution audit

### 4.1 CUDA runtime/cuBLAS

- Local evidence: upstream NeMo archive contains
  `share/licenses/nemo-speech/nvidia/cuda-runtime/EULA.txt` (NVIDIA Software License Agreement and
  CUDA Supplement, last updated 2025-01-12). Section 2.6 Attachment A says the listed CUDA Toolkit
  files may be distributed with applications, **including version/architecture-specific variations
  of those filenames** (example `cudart64_90.dll`); the CUDA BLAS entry lists Windows
  `cublas.dll`, `cublasLt.dll`. CUDA 13 EULA documentation at
  `https://docs.nvidia.com/cuda/archive/13.0.2/eula/index.html.md` has the same Attachment A
  structure.
- Engineering conclusion: `cublas64_13.dll` and `cublasLt64_13.dll` correspond to the listed
  CUDA BLAS redistributables under the version-variant clause; the EULA text is bundled in the
  installer. **Status:** Verified redistributable listing + EULA included; **legal/license-owner
  confirmation recommended before broad public binary distribution**. Do not copy the whole CUDA
  Toolkit; Voxen stages only the required runtime set from the official NeMo archive.

### 4.2 Microsoft Visual C++ runtime (MSVC)

- **What is required:** NeMo-Speech.cpp/ggml/llama/nemo DLLs depend on `MSVCP140.dll`,
  `VCRUNTIME140.dll`, `VCRUNTIME140_1.dll`, and `VCOMP140.DLL` (and upstream set also includes
  `MSVCP140_1/2/atomic_wait/codecvt_ids`, `CONCRT140`). `voxen.exe` and `onnxruntime.dll` do not
  directly import these MSVC DLLs. Required architecture is **x64**.
- **Current installer behavior:** bundles the Microsoft-signed version `14.44.35211.0` MSVC DLLs
  app-local in `$INSTDIR\nemo-speech\bin\` (as shipped in the official NeMo archive). It does
  **not** run the official Microsoft `vc_redist.x64.exe` prerequisite and does not install a
  system-wide VC++ redistributable. Because the loader uses altered search path for the NeMo DLLs,
  app-local copies are found first; if a system has a newer compatible VC++ runtime installed, the
  app-local 14.44.35211.0 files are still in the runtime folder and are used by the NeMo DLLs (the
  installer does not detect/replace them). Validation on this machine cannot prove a clean Windows
  machine lacks prerequisites; see clean-VM item below.
- **Microsoft documentation:** The latest supported v14 redistributable covers Visual Studio
  2017–2026; Microsoft recommends installing the latest redistributable; the installed package must
  be **at least as recent** as the build tools used to build the app, with matching architecture.
  Official x64 permalink: `https://aka.ms/vc14/vc_redist.x64.exe`. Microsoft's
  "Redistribute Visual C++ files" page states distribution of the Redistributable package, merge
  modules, and individual binaries is limited to licensed Visual Studio users and subject to
  Microsoft Software License Terms.
- **Recommended cleanest deployment model:**
  1. For an early beta with minimum installer changes, the current upstream app-local bundle is
     **technically functional** on the verified machine, but its MSVC DLL sublicensing should be
     confirmed and clean-VM install validated before claiming portability.
  2. Preferred long-term/compliance-friendly approach: add an NSIS prerequisite that runs the
     official Microsoft **Visual C++ Redistributable (x64) v14** installer (silent/quiet, with
     same-or-newer detection handled by Microsoft's installer), and stop shipping individual MSVC
     runtime DLLs app-local (remove them from the staged `nemo-speech\bin` list after confirming
     dependency resolution via system runtime). Do not arbitrarily copy individual MSVC DLLs from a
     local machine; use the official redistributable package.
  3. Keep NVIDIA GPU driver as a documented user prerequisite; keep large Nemotron model as a
     first-launch Model Manager download; keep Silero VAD/ONNX Runtime app-local under MIT.
- **Status:** MSVC runtime redistribution and official prerequisite packaging are **Pending
  user/legal decision & clean-VM validation**, not claimed complete.

## 5. Downloadable ASR models (not bundled, not committed)

| Model | Registry ID / filename | Size (bytes) | SHA-256 | License | Sources |
|---|---|---:|---|---|---|
| Nemotron Speech Streaming EN 0.6B Q8_0 | `nemotron-streaming-en-0.6b-q8_0` / `nemotron-speech-streaming-en-0.6b.q8_0.gguf` | 699,872,960 | `d9a01898d2a611c8764e23a1c2f45e70bbd5a425dc4de93692ac951dd603812d` | NVIDIA Open Model License (snapshot `licenses/NVIDIA-Open-Model-License.html`) | ModelScope `nv-community/nemotron-speech-streaming-en-0.6b`; Hugging Face `nvidia/nemotron-speech-streaming-en-0.6b` |
| Parakeet TDT 0.6B v3 Q8_0 | `parakeet-tdt-0.6b-v3-q8_0` / `parakeet-tdt-0.6b-v3.q8_0.gguf` | 713,975,456 | `e3880d0aaaaf2c308ea2c35016b2b895c423eb3fda924c1b463d1c19b7f4d32e` | CC-BY-4.0 | ModelScope `nv-community/parakeet-tdt-0.6b-v3`; Hugging Face `nvidia/parakeet-tdt-0.6b-v3` |

Only Nemotron is usable for inference in this build; Parakeet inference is explicitly not
implemented. Neither model is in Git or the installer.

## 6. Application framework and Rust/npm libraries

Exact resolved versions are in committed `package-lock.json` and `src-tauri/Cargo.lock`; full
license audit detail and tables are in `docs/LICENSE_AUDIT.md`.

- **Frontend direct dependencies:** `@tauri-apps/api` 2.13.0 (Apache-2.0 OR MIT), `i18next` 25.10.10
  (MIT), `react`/`react-dom` 19.3.1 (MIT), `react-i18next` 16.6.6 (MIT); dev/build:
  `@tauri-apps/cli` 2.13.1 (Apache-2.0 OR MIT), `typescript` 7.0.2 (Apache-2.0), `vite` 8.4.4
  (MIT), `@vitejs/plugin-react` 6.0.1 (MIT), `@types/react`/`@types/react-dom` (MIT).
- **Rust direct dependencies:** `tauri` 2.13.1 (Apache-2.0 OR MIT), `tauri-build` 2.8.1,
  `serde` 1.0.230 / `serde_json` 1.0.157, `rusqlite` 0.44.0 (bundled SQLite; MIT/public domain),
  `sysinfo` 0.40.5 (MIT), `libloading` 0.9.1 (ISC), `sha2` 0.11.3, `hex` 0.4.3, `reqwest` 0.12.28
  (rustls), `rfd` 0.18.0, `uuid` 1.29.3, `tokio` 1.54.2, `ort` 2.0.0-rc.15, `windows` /
  `windows-core` 0.101.0, dev-only `tempfile` 3.27.0.
- **Transitive audit result:** `cargo metadata` resolves 465 packages (all-target/build/dev graph;
  runtime+build excluding dev-only 464); all have license metadata except Voxen itself. npm
  resolves 90 packages with 0 missing license metadata. Five transitive Rust crates and 12 npm
  platform packages (`lightningcss*`, build-time) declare MPL-2.0; see `LICENSE_AUDIT.md` for
  obligations/pending review.

## 7. Repository and bundle hygiene

- Required tracked runtime resources: `src-tauri/resources/vad/silero_vad.onnx` + license,
  `src-tauri/resources/onnxruntime/onnxruntime.dll` + license; placeholder
  `src-tauri/resources/nemo-speech/README.md`.
- Ignored/staged only: `src-tauri/resources/nemo-speech/{bin,share,runtime-info.json}`, build
  outputs (`dist`, `src-tauri/target`), `node_modules`, `release-assets`, research datasets/models/
  tools/venvs/logs, validation local screenshots/logs/audio.
- No model weights, audio recordings, secrets, certificates, or signing keys are committed.

## 8. Pending / unresolved dependency & deployment items

1. **Project license** — no LICENSE/declared license; owner decision required.
2. **MSVC runtime redistribution & official prerequisite** — confirm current upstream app-local
   MSVC DLL bundling or switch installer to official VC++ x64 redistributable prerequisite; clean
   VM test required.
3. **CUDA EULA compliance** — redistributable list/engineering verification done; legal/license
   owner review recommended before broad public release.
4. **Clean-machine validation** — installer run on a fresh Windows 11 VM (with and without NVIDIA
   GPU; with/without VC++ 2022 runtime) not yet performed.
5. **MPL-2.0 transitive notice/source obligations** — confirm aggregation/notice handling if
   required.
6. **Minimum NVIDIA driver** — not established beyond the tested driver 616.92 / CUDA UMD 13.4.
