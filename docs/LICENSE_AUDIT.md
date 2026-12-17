# Voxen License Audit

Date: 2026-12-16
Version audited: v0.1.1
Scope: project license status, distributed native/runtime components, models, Rust crates, npm
packages, and required third-party notices. This is an engineering/license-metadata audit, not legal
advice; final legal decisions require the project owner or qualified counsel.

## 1. Project license status — audit result

| Check | Result |
|---|---|
| Root `LICENSE` / `COPYING` file | **None present** |
| `LICENSE` declaration in `package.json` | **Absent** (also `"private": true`) |
| `license` metadata in `src-tauri/Cargo.toml` | **Absent** |
| SPDX/license headers in `src/` / `src-tauri/src/` | None found |
| Other root license files | Only `licenses/NVIDIA-Open-Model-License.html` (third-party model license snapshot) and bundled third-party license texts under `src-tauri/resources/` |

**Conclusion:** Voxen's own source code has **no declared project license**. In the absence of a
license, default copyright law applies (all rights reserved by the copyright owner); the public
repository is **not** automatically open source and others do not receive implied rights to use,
modify, or redistribute Voxen's own code. No `LICENSE` file was created by this audit; the choice
belongs to the project owner. Third-party components remain governed by their own licenses
regardless of Voxen's project license.

## 2. Project license options comparison

| License | Commercial use | Modification | Redistribution | Derivative works | Patent rights | Source disclosure obligations | Practical fit for Voxen |
|---|---|---|---|---|---|---|---|
| **MIT** | Allowed | Allowed | Allowed (retain copyright + permission notice) | Allowed (permissive) | No express patent grant | None beyond preserving notice | Simple, widely used, maximally permissive; attractive if goal is broad adoption/integration. Does not include an explicit patent grant. |
| **Apache-2.0** | Allowed | Allowed | Allowed (include license, notices, attribution; state changes) | Allowed (permissive) | **Express patent license grant** with termination terms | Preserve license/NOTICE/attribution; provide source for modified files as required by terms? No general copyleft source disclosure for your own combined work; modified Apache-licensed files must retain notices and state changes | Strong permissive choice for a desktop app with patent-sensitive ML/audio code; more formal notice requirements than MIT. Compatible with many third-party dependencies, but not with pure GPL-2.0-only if combining in ways courts treat as derivative. |
| **GPL-3.0** | Allowed | Allowed | Allowed under GPL terms | Derivative works must be distributed under GPL-compatible terms | Includes patent provisions | **Strong copyleft:** distributing binaries requires providing corresponding source under GPL to recipients; no additional restrictions (anti-tivoization) | Ensures user freedom to modify/redistribute; discourages closed-source proprietary forks. More obligations for anyone distributing Voxen binaries; third-party components with permissive licenses are compatible; NVIDIA model/CUDA remain separate. |
| **Proprietary / All Rights Reserved** | Only as owner permits | Only as owner permits | Only as owner permits (e.g., EULA) | Only as owner permits | As owner chooses | None unless owner publishes source/offers terms | Keeps source exclusive/closed; public GitHub repo can still be visible under all-rights-reserved or a custom license but grants no OSS rights. Compatible with distributing third-party binaries only if their licenses permit inclusion in proprietary products (most permissive dependencies do; CUDA/EULA and model licenses separate). |

**Recommendation (decision left to the project owner):** If the goal is a widely adopted,
community-friendly open-source Windows app, **Apache-2.0** (patent grant + permissive commercial
compatibility) or **MIT** (simplest) are the lowest-friction choices. If the goal is to guarantee
that distributed Voxen and modifications remain open, **GPL-3.0** is the strong-copyleft option.
If the owner intends to keep Voxen proprietary/commercial closed-source, retain all rights reserved
or adopt a proprietary EULA instead of an OSS license. This repository takes **no license
decision** in Phase 9 and creates no `LICENSE` file.

## 3. Third-party components — distributed application

Legend:
- **Runtime required**: needed by the installed application at runtime (vs build/dev only).
- **Bundled**: present in the NSIS installer (vs downloaded on demand).
- **Redistribution permitted**: `Verified` = license text/permission located and consistent with
  bundling; `Restricted` = conditions/third-party terms require confirmation; `Unknown` = cannot
  verify. Audit status `Verified` means metadata/license file checked; `Pending` means legal/owner
  confirmation or clean-machine check remains.

### 3.1 Native runtime, models, and OS components

| Component | Version | Source | License | Runtime required | Bundled | Redistribution permitted | Required notices | Audit status |
|---|---|---|---|---|---|---|---|---|
| **NeMo-Speech.cpp runtime (ASR C ABI + ggml/llama DLLs)** | v0.3.1 Windows x64 CUDA archive SHA-256 `bb10ec6d...84279` | Official `NVIDIA/NeMo-Speech.cpp` GitHub release | Apache-2.0 + upstream third-party notices (ggml/llama MIT, cpp-httplib MIT, SentencePiece/Apache-2.0, protobuf/BSD, abseil/Apache-2.0, miniaudio MIT/Unlicense, etc.) | Yes (ASR engine) | **Yes** — `nemo-speech/bin/` (20 DLLs) | **Verified** for Apache-2.0 files (installer includes upstream `LICENSE`, `NOTICE`, `THIRD_PARTY_NOTICES.md` + sub-license tree); downstream sublicensing of combined bundle remains subject to Apache notice terms; `nemo-speech` binaries are unsigned | Apache-2.0 license text, NOTICE, THIRD_PARTY_NOTICES.md and upstream third-party license files | Verified upstream files present; compliance review pending for public binary bundle |
| **Nemotron Speech Streaming EN 0.6B Q8_0 GGUF** | `nemotron-speech-streaming-en-0.6b.q8_0.gguf`, 699,872,960 bytes, SHA-256 `d9a01898...03812d` | ModelScope `nv-community/nemotron-speech-streaming-en-0.6b`; Hugging Face `nvidia/nemotron-speech-streaming-en-0.6b` | **NVIDIA Open Model License** (snapshot at `licenses/NVIDIA-Open-Model-License.html`) | Yes (ASR model) | **No** — user-initiated download after explicit license acceptance | **Restricted**: redistribution requires NVIDIA Open Model License terms/notice; not redistributed by Voxen | NVIDIA license notice/agreement copy (app requires acceptance; license snapshot in repo) | Verified license snapshot/metadata; not bundled |
| **Parakeet TDT 0.6B v3 Q8_0 GGUF** | `parakeet-tdt-0.6b-v3.q8_0.gguf`, 713,975,456 bytes, SHA-256 `e3880d0a...f4d32e` | ModelScope `nv-community/parakeet-tdt-0.6b-v3`; Hugging Face `nvidia/parakeet-tdt-0.6b-v3` | **CC-BY-4.0** | No (registered/downloadable; inference not implemented) | No | Permitted with attribution/notice if redistributed; Voxen does not bundle/redistribute weights | Attribution: Parakeet TDT 0.6B v3 by NVIDIA; CC-BY-4.0 terms | Verified registry metadata; not bundled |
| **NVIDIA CUDA/cuBLAS runtime libraries** (`cublas64_13.dll`, `cublasLt64_13.dll`) | cuBLAS 13.0.0; file/product version `6.14.11.1300`; NVIDIA Authenticode Valid | Packaged inside official NeMo-Speech.cpp v0.3.1 Windows CUDA archive (CUDA Toolkit redistributables) | **NVIDIA CUDA Toolkit EULA** (`share/licenses/nemo-speech/nvidia/cuda-runtime/EULA.txt`, last updated 2025-01-12); CUDA 13 EULA Attachment A lists CUDA BLAS redistributables including version-suffixed variants | Yes for CUDA backend | **Yes** — `nemo-speech/bin/` | **Restricted → engineering-verified**: EULA Attachment A lists redistributable CUDA BLAS libraries (`cublas.dll`/`cublasLt.dll` and version-specific variants); EULA text is bundled; confirm final legal compliance for public binaries | Include NVIDIA CUDA EULA and upstream notices (bundled) | Verified redistributable listing + EULA bundled; **legal/license-owner confirmation recommended** |
| **MSVC C/C++ runtime DLLs** (`msvcp140*.dll`, `vcruntime140*.dll`, `concrt140.dll`, `vcomp140.dll`) | 14.44.35211.0 x64; Microsoft Authenticode Valid | Packaged inside official NeMo-Speech.cpp archive | Microsoft Visual C++ Redistributable / Visual Studio license terms (Microsoft docs: distribution limited to licensed Visual Studio users, subject to Microsoft Software License Terms) | Yes (NeMo/ggml DLL dependencies) | **Yes** — app-local `nemo-speech/bin/` | **Restricted / Pending confirmation**: individual MSVC DLL redistribution is limited to licensed VS users and subject to Microsoft terms; upstream NeMo archive includes them unmodified | Microsoft license terms/notice obligations per Visual Studio license; not individually bundled as a notice file in the NeMo archive | **Pending legal/license-owner confirmation**; see DEPENDENCY_MANIFEST recommendation for official VC++ Redistributable prerequisite |
| **ONNX Runtime** (`onnxruntime.dll`) | 1.28.2 x64; SHA-256 `7f66f939...7d8a25`; unsigned | Microsoft ONNX Runtime (`github.com/microsoft/onnxruntime`) | **MIT** (license file bundled) | Yes (Silero VAD inference) | **Yes** — `onnxruntime/` | **Verified** MIT: include copyright + permission notice; unmodified binary | `ONNXRUNTIME_LICENSE.txt` (bundled) | Verified |
| **Silero VAD v5 ONNX model** (`silero_vad.onnx`) | 2,204,103 bytes; SHA-256 `f6f4407b...8e09b31` | `github.com/snakers4/silero-vad` (`src/silero_vad/data/silero_vad.onnx`) | **MIT** (license file bundled) | Yes (speech segmentation) | **Yes** — `vad/` | **Verified** MIT: include copyright + permission notice; model unmodified | `SILERO_VAD_LICENSE.txt` (bundled) | Verified |
| **Microsoft Edge WebView2 Runtime** | OS-provided (Windows 11 includes) | Microsoft | Microsoft WebView2 distribution terms | Yes (UI webview host) | No (OS component; Tauri WebView2 bootstrap if missing) | Not redistributed by Voxen | Microsoft terms | Verified runtime prerequisite; clean-VM bootstrap not tested |
| **NVIDIA GPU driver** | Reference driver 616.92, CUDA UMD 13.4 | User-installed NVIDIA driver | NVIDIA driver license | Yes for CUDA | No | Not redistributed | NVIDIA terms | Verified on reference machine; minimum driver version not established |
| **Windows OS components** (WASAPI/COM/Win32, UCRT API sets) | Windows 11 build 26300 (Windows 10 build 20348+ for process loopback expected) | Microsoft Windows | Windows OS license | Yes | OS-provided | Not redistributed | n/a | Verified on Windows 11; Windows 10 not tested |

### 3.2 Rust dependencies (Cargo.lock / cargo metadata)

Direct dependencies in `src-tauri/Cargo.toml` (versions resolved in `src-tauri/Cargo.lock`):

| Component | Version | Source | License | Runtime required | Bundled | Redistribution permitted | Required notices | Audit status |
|---|---|---|---|---|---|---|---|---|
| `tauri` / `tauri-build` | 2.13.1 / 2.8.1 | github.com/tauri-apps/tauri | Apache-2.0 OR MIT | `tauri` yes; `tauri-build` build only | linked into `voxen.exe` | Verified (choose Apache-2.0 or MIT; preserve notices) | Tauri license/notice if required | Verified metadata |
| `serde` / `serde_json` | 1.0.230 / 1.0.157 | serde-rs | MIT OR Apache-2.0 | Yes | linked | Verified | notices | Verified metadata |
| `rusqlite` (bundled SQLite) | 0.44.0 | github.com/rusqlite/rusqlite | MIT; SQLite public domain | Yes | statically bundled in exe | Verified | MIT notice | Verified metadata |
| `sysinfo` | 0.40.5 | github.com/GuillaumeGomez/sysinfo | MIT | Yes | linked | Verified | notice | Verified metadata |
| `libloading` | 0.9.1 | github.com/nagisa/rust_libloading | ISC | Yes (dynamic NeMo DLL load) | linked | Verified | ISC notice | Verified metadata |
| `sha2` | 0.11.3 | RustCrypto/hashes | MIT OR Apache-2.0 | Yes (model/archive hashing) | linked | Verified | notices | Verified metadata |
| `hex` | 0.4.3 | github.com/KokaKiwi/rust-hex | MIT OR Apache-2.0 | Yes | linked | Verified | notices | Verified metadata |
| `reqwest` (rustls-tls) | 0.12.28 | github.com/seanmonstar/reqwest | MIT OR Apache-2.0 | Yes (model downloads) | linked | Verified | notices | Verified metadata |
| `rfd` | 0.18.0 | github.com/PolyMeilex/rfd | MIT | Yes (native file dialogs) | linked | Verified | notice | Verified metadata |
| `uuid` | 1.29.3 | github.com/uuid-rs/uuid | Apache-2.0 OR MIT | Yes | linked | Verified | notices | Verified metadata |
| `tokio` (sync) | 1.54.2 | github.com/tokio-rs/tokio | MIT | Yes | linked | Verified | notice | Verified metadata |
| `ort` (dynamic loading) | 2.0.0-rc.15 (pinned `=`) | github.com/pykeio/ort | MIT OR Apache-2.0 | Yes (ONNX Runtime loader) | linked | Verified | notices | Verified metadata |
| `windows` / `windows-core` | 0.101.0 | github.com/microsoft/windows-rs | MIT OR Apache-2.0 | Yes (Win32/WASAPI) | linked | Verified | notices | Verified metadata |
| `tempfile` (dev only) | 3.27.0 | github.com/Stebalien/tempfile | MIT OR Apache-2.0 | No (tests only) | No | Verified (build/test time) | notice | Verified metadata |

**Full transitive Rust inventory:** cargo metadata (`--locked`) resolves **465 packages** including
build/dev/target-specific dependencies; runtime/build graph excluding dev-only has 464 entries.
License metadata was present for every package except the project itself (`voxen`, absent project
license). Observed license expressions include MIT, Apache-2.0, MIT OR Apache-2.0,
Zlib OR Apache-2.0 OR MIT, Unicode-3.0, Apache-2.0 WITH LLVM-exception, BSD-3-Clause, ISC,
Unlicense/MIT, CC0-1.0/MIT-0/Apache-2.0, CDLA-Permissive-2.0, MPL-2.0, and
`MIT OR Apache-2.0 OR LGPL-2.1-or-later` (dual/triple-licensed `r-efi`; permissive options exist).
Five transitive crates declare **MPL-2.0** (`cssparser`, `cssparser-macros`, `dtoa-short`,
`option-ext`, `selectors`); MPL-2.0 is file-level copyleft — unmodified use is permitted with
source availability/notice obligations for MPL files, and legal review should confirm whether they
are linked into the Windows binary and how notices are provided. No `UNKNOWN` license metadata was
found other than the project itself; exact resolved versions are in `src-tauri/Cargo.lock`.

### 3.3 npm / frontend dependencies (package-lock.json + installed package metadata)

| Component | Version | Source | License | Runtime required | Bundled | Redistribution permitted | Required notices | Audit status |
|---|---|---|---|---|---|---|---|---|
| `@tauri-apps/api` | 2.13.0 | tauri-apps/tauri | Apache-2.0 OR MIT | Yes (frontend runtime bridge) | Bundled in compiled JS | Verified | notices | Verified metadata |
| `i18next` | 25.10.10 | i18next/i18next | MIT | Yes | Bundled | Verified | MIT notice | Verified metadata |
| `react` / `react-dom` | 19.3.1 | react/react | MIT | Yes | Bundled | Verified | MIT notice | Verified metadata |
| `react-i18next` | 16.6.6 | i18next/react-i18next | MIT | Yes | Bundled | Verified | MIT notice | Verified metadata |
| `@tauri-apps/cli` | 2.13.1 | tauri-apps/tauri | Apache-2.0 OR MIT | No (build/dev only) | No | Verified | notice | Verified metadata |
| `typescript` | 7.0.2 | microsoft/TypeScript | Apache-2.0 | No (build only) | No | Verified | notice | Verified metadata |
| `vite` / `@vitejs/plugin-react` | 8.4.4 / 6.0.1 | vitejs | MIT | No (build/dev only) | No | Verified | notice | Verified metadata |
| `@types/react` / `@types/react-dom` | 19.2.14 / 19.2.3 | DefinitelyTyped | MIT | No (dev only) | No | Verified | notice | Verified metadata |

**Full npm inventory:** `package-lock.json` resolved **90 packages** (including optional
platform-specific packages). Installed metadata check: MIT 41, Apache-2.0 22,
Apache-2.0 OR MIT 13, **MPL-2.0 12** (`lightningcss` and its platform optional packages), ISC 1,
BSD-3-Clause 1; **0 missing license metadata**. `lightningcss` is a build-time CSS tool dependency,
not application UI runtime code; MPL-2.0 file-level obligations apply if its code/files are
distributed. Production frontend output is compiled by Vite into `dist/assets/*` and installed
inside the Tauri executable/resources; development dependencies and `node_modules` are not shipped.

## 4. Required notices and repository status

- Existing [`THIRD_PARTY_NOTICES.md`](../THIRD_PARTY_NOTICES.md) documents Nemotron/Parakeet model
  licenses, NeMo-Speech.cpp + bundled runtime notices/CUDA EULA, Silero VAD, ONNX Runtime, and key
  framework/library licenses, and was updated in Phase 8/9 follow-ups to mention the bundled NeMo
  runtime and unsigned binary status. Inspect and update it before release if new components are
  added.
- Bundled runtime license tree in release installer:
  `nemo-speech/share/licenses/nemo-speech/` (`LICENSE`, `NOTICE`, `THIRD_PARTY_NOTICES.md`,
  `nvidia/cuda-runtime/EULA.txt`, third-party sub-licenses), `onnxruntime/ONNXRUNTIME_LICENSE.txt`,
  `vad/SILERO_VAD_LICENSE.txt`, and the optional CPU translation runtime notices under
  `translation/` (`CTRANSLATE2_LICENSE.txt`, `SENTENCEPIECE_LICENSE.txt`,
  `INTEL_OPENMP_NOTICE.txt`, `THIRD_PARTY_NOTICES.md`). OPUS-MT model directories downloaded by
  the user retain their Apache-2.0 license and modification notices; see
  `docs/releases/v0.3.0.md`.
- Model license snapshot: `licenses/NVIDIA-Open-Model-License.html`; app Model Manager requires
  explicit acceptance before downloading Nemotron.
- Missing/unfinished notices: full transitive Rust/npm license texts are not currently aggregated
  into one bundled notice file; most are permissive, but MPL-2.0 source/notice obligations and
  MSVC/CUDA/NVIDIA terms still require release-owner/legal confirmation. No fabricated legal
  approval is recorded here.

## 5. Items requiring owner/legal confirmation

1. **Voxen project license** — owner must choose (MIT / Apache-2.0 / GPL-3.0 / proprietary) and
   add `LICENSE` explicitly; none was created by this audit.
2. **NVIDIA CUDA runtime redistribution** — EULA and redistributable list verified locally; final
   legal confirmation recommended before public binary distribution.
3. **MSVC runtime DLL redistribution** — current installer bundles Microsoft-signed app-local DLLs
   from the upstream NeMo archive; Microsoft terms limit redistribution to licensed VS users and
   require license compliance. Confirm or switch to official `vc_redist.x64.exe` prerequisite as
   documented in `DEPENDENCY_MANIFEST.md`.
4. **Transitive MPL-2.0 crates / npm packages** — confirm notice/source-availability handling if
   distributed in binary/source form.
5. **Model redistribution** — Voxen does not bundle Nemotron/Parakeet weights; if that changes,
   NVIDIA Open Model License notice/agreement and CC-BY attribution obligations must be reviewed
   before redistribution.

## 6. Sources consulted

- Local license files in repository (`licenses/`, `src-tauri/resources/`, installed
  `nemo-speech/share/licenses/`), `THIRD_PARTY_NOTICES.md`, `package.json`,
  `package-lock.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `cargo metadata`, and
  installed package metadata.
- NVIDIA CUDA EULA bundled in the official NeMo-Speech.cpp archive and CUDA 13 EULA documentation:
  https://docs.nvidia.com/cuda/archive/13.0.2/eula/index.html.md
- Microsoft Learn — [Latest supported Visual C++ Redistributable downloads](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist?view=msvc-170)
- Microsoft Learn — [Redistribute Visual C++ files](https://learn.microsoft.com/en-us/cpp/windows/redistributing-visual-cpp-files?view=msvc-170)

## v0.3.0 and later Windows packages

The publisher confirmed applicable Visual Studio licensing and compliance with
[Microsoft redistribution conditions](https://learn.microsoft.com/en-us/cpp/windows/redistributing-visual-cpp-files).
The installer includes the app-local MSVC files from the NeMo distribution. The prior table records the earlier audit.

The Windows [Intel OpenMP 2025.3.0 package](https://pypi.org/project/intel-openmp/2025.3.0/)
contains the same libiomp5md.dll SHA-256 as the pinned CTranslate2 wheel.
Its August 2024 Developer Tools EULA sections 1.I, 2.1.D and 7.3 require checking
the applicable redistributable list and binding downstream restrictions and liability
terms. No approved agreement or matching redistributable list has been supplied.
Attribution alone does not establish clearance. Keep Intel OpenMP out of release assets. Interactive setup retrieves it from the upstream package and requests user acceptance.
