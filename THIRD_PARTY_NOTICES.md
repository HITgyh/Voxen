# Third-Party Notices

Voxen's own source code does not bundle the ASR or translation model weights in the application
installer. Models are downloaded separately after explicit user action (and license acceptance
where required) and remain subject to their own licenses. The lightweight Silero VAD ONNX model and
ONNX Runtime DLL are bundled as resources for local voice activity detection. Release installers
also bundle the NeMo-Speech.cpp v0.3.1 Windows x64 CUDA runtime DLLs (including redistributable
CUDA/cuBLAS and MSVC runtime DLLs included in the official upstream archive) together with the
upstream license/notice files and NVIDIA CUDA EULA, plus the CPU-only native translation runtime
(CTranslate2/SentencePiece). Large model weights remain outside the installer. The
NeMo-Speech.cpp and translation runtimes are staged from SHA-256-verified pinned artifacts and are
not committed to Git.

This file records the third-party components and model licenses known to the project as of
2026-12-16. It is not legal advice; review notices before distributing binaries. Voxen's own
application source license has not yet been selected (see README).

## Models

### Nemotron Speech Streaming EN 0.6B (Q8_0 GGUF)

- Upstream: NVIDIA — `https://huggingface.co/nvidia/nemotron-speech-streaming-en-0.6b`
- License: **NVIDIA Open Model License Agreement** (Last Modified 2025-10-24)
- License text snapshot: [`licenses/NVIDIA-Open-Model-License.html`](licenses/NVIDIA-Open-Model-License.html)
- Upstream license URL: https://www.nvidia.com/en-us/agreements/enterprise-software/nvidia-open-model-license/
- Required redistribution notice when the model is redistributed:
  > Licensed by NVIDIA Corporation under the NVIDIA Open Model License
- When Voxen downloads or redistributes this model it must include a copy of the agreement and the
  notice above, and comply with the agreement's conditions (including acceptable-use terms and not
  bypassing safety guardrails). The application's Phase 2 model download flow requires the user to
  acknowledge this notice before downloading.

### Nemotron 3.5 ASR Streaming 0.6B (Q8_0 GGUF, multilingual)

- Upstream: NVIDIA — `https://huggingface.co/nvidia/nemotron-3.5-asr-streaming-0.6b`
- Pinned upstream revision: `1c8deaecc64b91f034d73e08dd8b64625eb3395d`
- File: `nemotron-3.5-asr-streaming-0.6b.q8_0.gguf` — 741,548,352 bytes,
  SHA-256 `a5c435f294eea8f88ce68dd27b8c3bfea7f777cb2fbba04fcd30eaa555f429ae`
- License: **NVIDIA Open Model License (OpenMDW 1.1)**, as recorded in the
  official NeMo-Speech.cpp v0.3.1 `models/index.json` entry and the model card.
- License reference: https://openmdw.ai/license/1-1/ (also linked from the
  model card and the Voxen Model Manager license link).
- The model weights are **not bundled** in Voxen installers. Model Manager
  requires explicit user acceptance of this license before the user-initiated
  download from the pinned Hugging Face URL or its HF mirror.
- If these weights are redistributed, include the license/notice terms required
  by OpenMDW 1.1 and comply with its conditions. This notice is not legal
  advice; review the current upstream license text before redistribution.

### Parakeet TDT 0.6B v3 (Q8_0 GGUF, optional accuracy companion)

- Upstream: NVIDIA — `https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3`
- License: **Creative Commons Attribution 4.0 International (CC-BY-4.0)**
- License URL: https://creativecommons.org/licenses/by/4.0/legalcode.en
- Attribution: Parakeet TDT 0.6B v3 by NVIDIA. The GGUF conversion used for local inference is
  derived from NVIDIA's released checkpoint; NVIDIA does not endorse Voxen.

## Inference runtime and native libraries

- **NeMo-Speech.cpp** (v0.3.1 Windows x86_64 CUDA runtime): Apache-2.0 —
  https://github.com/NVIDIA/NeMo-Speech.cpp. Official release archive
  `nemo-speech-0.3.1-windows-x86_64-cuda.zip` (508,634,333 bytes, SHA-256
  `bb10ec6dc4bbc0b385a3a8c104ec85e64453a66b55ed1b7634fb978ea3844279`) is downloaded/verified by
  `scripts/stage-nemo-runtime.ps1` for release installer bundling. The release installer includes
  the upstream `LICENSE`, `NOTICE`, `THIRD_PARTY_NOTICES.md`, third-party sub-licenses, and
  `nvidia/cuda-runtime/EULA.txt` under `resources/nemo-speech/share/licenses/nemo-speech/`.
- **ggml / llama.cpp / miniaudio / SentencePiece / cpp-httplib / protobuf / abseil and other
  components** included in the NeMo-Speech.cpp runtime: see the bundled upstream
  `THIRD_PARTY_NOTICES.md` and license texts under
  `resources/nemo-speech/share/licenses/nemo-speech/third_party/` (MIT, Apache-2.0, BSD, and
  other upstream terms).
- **CUDA runtime libraries** (`cublas64_13.dll`, `cublasLt64_13.dll`, etc. redistributed in the
  NeMo-Speech.cpp build): subject to NVIDIA's CUDA Toolkit End User License Agreement and
  redistribution terms; the EULA text is included in the archive and bundled with the release.
  Include them only as permitted by NVIDIA.
- **MSVC runtime DLLs** (`msvcp140*.dll`, `vcruntime140*.dll`, `concrt140.dll`, `vcomp140.dll`)
  included in the upstream NeMo-Speech.cpp archive are bundled unmodified for runtime loading.
- **Optional local translation runtime** (Phase T2): bundled under
  `resources/translation/` as `voxen_translation_bridge.dll` (Voxen C ABI bridge),
  `ctranslate2.dll` (**CTranslate2 4.9.3**, MIT), plus separately downloaded `libiomp5md.dll` (**Intel(R) OpenMP Runtime**,
  Intel oneAPI runtime terms; attribution in `INTEL_OPENMP_NOTICE.txt`), and statically linked
  **SentencePiece 0.1.99** (Apache-2.0). License/notice texts are included in
  `CTRANSLATE2_LICENSE.txt`, `SENTENCEPIECE_LICENSE.txt`, `INTEL_OPENMP_NOTICE.txt`, and
  `THIRD_PARTY_NOTICES.md` under `src-tauri/resources/translation/`. No Python runtime or CUDA
  translation DLLs are included.
- **OPUS-MT translation models** (optional, not bundled): six Helsinki-NLP models
  (`opus-mt-en-zh`, `opus-mt-de-ZH`, `opus-tatoeba-es-zh`, `opus-mt-ja-en`,
  `opus-mt-ROMANCE-en`, `opus-mt-fr-en`) declared Apache-2.0 in their model cards/metadata.
  Model Manager downloads them individually after user action and verifies pinned per-file
  SHA-256 values; each model directory retains its upstream README, Apache-2.0 license text,
  modification notice, and checksum manifest. See `docs/TRANSLATION_T2_REPORT.md` and
  `docs/TRANSLATION_NATIVE_POC_REPORT.md`.

## Application framework and libraries

- **Tauri 2** (`tauri`, `tauri-build`, `@tauri-apps/cli`, `@tauri-apps/api`): Apache-2.0 OR MIT
- **React** / **React DOM**: MIT
- **i18next** / **react-i18next**: MIT
- **Vite**: MIT
- **TypeScript**: Apache-2.0
- **serde / serde_json**: Apache-2.0 OR MIT
- **rusqlite** (bundled SQLite): MIT; SQLite is public domain
- **sysinfo**: MIT
- **tempfile** (dev dependency): Apache-2.0 OR MIT

Exact dependency versions are recorded in `package-lock.json` and `src-tauri/Cargo.lock`. License
texts for bundled Rust/npm dependencies can be generated from the lockfiles before a release.

## Research-derived assets

The `research/` directory contains third-party model cards, documentation snapshots, benchmark
datasets, model weights, and isolated Python environments used during the research phase. Those
files are not part of the Voxen application and are excluded from product distribution. Refer to
`research/ASR_MODEL_EVALUATION.md` §10 and each model card for details.

### Silero VAD v5 (ONNX) — bundled for local speech segmentation

- Upstream: `https://github.com/snakers4/silero-vad` (`src/silero_vad/data/silero_vad.onnx`)
- License: **MIT**
- Local files: `src-tauri/resources/vad/silero_vad.onnx`, license copy in
  `src-tauri/resources/vad/SILERO_VAD_LICENSE.txt`
- Used locally on CPU via ONNX Runtime for 32 ms speech-probability frames. No audio leaves the device.

## Phase 3 runtime and libraries

- **ONNX Runtime** (`onnxruntime.dll`, file version 1.28.2, 17,799,168 bytes, SHA-256
  `7f66f939a881baf4f46a2216496798edf4a1429878b646d12674aa62f27d8a25`): MIT — Microsoft,
  https://github.com/microsoft/onnxruntime. Bundled at
  `src-tauri/resources/onnxruntime/onnxruntime.dll`; license copy in
  `src-tauri/resources/onnxruntime/ONNXRUNTIME_LICENSE.txt`.
- **Silero VAD v5 ONNX model** (`silero_vad.onnx`, 2,204,103 bytes, SHA-256
  `f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31`): MIT — Snakers4/Silero;
  bundled at `src-tauri/resources/vad/silero_vad.onnx`; license copy in
  `src-tauri/resources/vad/SILERO_VAD_LICENSE.txt`.
- **`ort` crate** (2.0.0-rc.15, dynamic-loading mode): MIT OR Apache-2.0 — https://github.com/pykeio/ort
- **`windows` / `windows-core` crates** (0.101.0): MIT OR Apache-2.0 — https://github.com/microsoft/windows-rs
- Windows WASAPI process-loopback APIs are provided by the operating system; no additional
  third-party capture library is linked.

## Release bundle notes (Phase 9 audit — 2026-12-16)

- **Voxen project license:** no license has been selected for Voxen's own source code and no
  `LICENSE` file is present; the project owner's license decision is pending. Third-party licenses
  below apply independently. See `docs/LICENSE_AUDIT.md`.
- **Windows code signing:** the Voxen v0.1.1 installer and executables are currently unsigned;
  SmartScreen/Smart App Control behavior and user verification guidance are documented in
  `docs/CODE_SIGNING_AND_SMARTSCREEN.md`.
- **MSVC runtime DLLs:** `msvcp140*.dll`, `vcruntime140*.dll`, `concrt140.dll`, and `vcomp140.dll`
  (Microsoft-signed, file version 14.44.35211.0) are bundled unmodified in the app-local
  `nemo-speech\bin` runtime directory as shipped in the official NeMo-Speech.cpp v0.3.1 archive.
  They are Microsoft Visual C++ Redistributable files; redistribution is subject to Microsoft
  Visual Studio license terms and requires license-owner confirmation. An alternative deployment
  using the official Microsoft `vc_redist.x64.exe` prerequisite is recommended for review in
  `docs/DEPENDENCY_MANIFEST.md`.
- **NVIDIA CUDA/cuBLAS DLLs:** `cublas64_13.dll` and `cublasLt64_13.dll` (CUDA 13, NVIDIA-signed)
  are bundled from the official NeMo archive with the NVIDIA CUDA EULA text
  (`nemo-speech\share\licenses\nemo-speech\nvidia\cuda-runtime\EULA.txt`) and upstream notices.
  See `docs/DEPENDENCY_MANIFEST.md` and `docs/LICENSE_AUDIT.md` for the verified redistributable
  listing and pending legal review note.
- **ONNX Runtime** (`onnxruntime.dll` 1.28.2, MIT) and **Silero VAD v5** (`silero_vad.onnx`, MIT)
  remain bundled with their license texts under `onnxruntime/` and `vad/`.
- **Rust/npm dependencies:** exact versions are in `src-tauri/Cargo.lock` and `package-lock.json`;
  the Phase 9 audit found permissive licenses for the direct dependencies, with transitive
  MPL-2.0 components noted in `docs/LICENSE_AUDIT.md` for notice/source-obligation review.
