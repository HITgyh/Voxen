# Voxen Phase 9 Report — Release Readiness, Dependency Compliance & Bilingual Documentation

Date: 2026-12-16
Version audited: **v0.1.1** (no version change made in Phase 9; no GitHub Release published).

## 1. Executive summary

Voxen's core functionality is implemented and the v0.1.1 NSIS installer was locally built, verified,
installed, and exercised on the reference Windows 11 machine with NVIDIA RTX 4060 Ti CUDA and
WASAPI process-loopback audio. All 13 previously `#[ignore]`d hardware tests were executed
individually with real CUDA/CPU/audio/VAD code and **passed** (using locally generated 16 kHz TTS
speech fixtures because original LibriSpeech research recordings had been removed to save disk
space; see `HARDWARE_VALIDATION_REPORT.md`). The 20-cycle start/stop + overlay/Quick Panel stress
passed, and the 30-minute continuous soak **passed** (1,801 s, 241-segment session completed, 0 backlog/dropped frames/packets/ASR queue drops, stable memory/VRAM; see §7).

Release readiness is **conditional / not yet complete for broad public beta** because:

1. The project has **no selected source license / LICENSE file** (owner decision).
2. **Clean Windows VM installation** (without existing app data/VC++ runtime) has **not been tested**.
3. **NVIDIA CUDA EULA redistribution** and **MSVC runtime DLL redistribution** require owner/legal
   confirmation (engineering evidence and notices are present; no legal approval is fabricated).
4. **Code signing** is absent: SmartScreen warnings and possible Smart App Control block are
   expected for unsigned v0.1.1; signing is recommended before broad public promotion but may be
   deferred for a limited, clearly disclosed early beta.
5. Some audio scenarios remain **NOT TESTED** (VLC process loopback, default output
   switching/wired/Bluetooth/format changes, forced invalidation recovery, 60-minute soak); Microsoft
   Edge process loopback/isolation passed in Phase 9.

## 2. Deliverables created/updated

- `README.md` — updated complete English README (language link to `README.zh-CN.md`, product
  positioning, features, screenshots, support status, hardware table, software dependencies,
  installation/SHA-256/SmartScreen, first-run, model download, usage, audio capture, bilingual UI,
  privacy, CUDA/CPU, limitations, troubleshooting, license, third-party notices, Releases link).
- `README.zh-CN.md` — complete Simplified Chinese counterpart with the same sections/limitations.
- `docs/HARDWARE_REQUIREMENTS.md` — verified vs estimated vs unverified requirements, measurements,
  storage/network/audio details.
- `docs/HARDWARE_VALIDATION_REPORT.md` — ignored-test inventory/results, CUDA/CPU/audio metrics,
  20-cycle stress, 30-minute soak, explicit unverified list.
- `docs/DEPENDENCY_MANIFEST.md` — updated runtime dependency/DLL table (filenames, versions,
  architecture, source, runtime requirement, redistribution permission, installer destination),
  CUDA/MSVC audit, staging/bundling/lookup strategy, pending items.
- `docs/LICENSE_AUDIT.md` — project license status/options comparison and full third-party license
  audit (native DLLs/models, models, Rust/npm direct + transitive summaries, notices).
- `docs/CODE_SIGNING_AND_SMARTSCREEN.md` — verified signature status, SmartScreen/Smart App Control
  distinctions, user verification guidance, signing options comparison/recommendation.
- `THIRD_PARTY_NOTICES.md` — appended Phase 9 bundle notes (project license pending, unsigned
  artifacts, MSVC runtime DLLs, CUDA DLLs/EULA, ONNX/VAD, Rust/npm summary).
- `docs/README.md` — indexing updated for Phase 9 docs and bilingual README links.
- No `LICENSE` file created (owner decision pending); application version remains `0.1.1`; no new
  product features or ASR/audio architecture changes were made in Phase 9.

## 3. Audit results by area

### A. SmartScreen and code signing — VERIFIED ASSESSMENT

- **Verified:** v0.1.1 NSIS installer, `voxen.exe`, `uninstall.exe`, NeMo/ggml/llama DLLs, and
  `onnxruntime.dll` are **NotSigned** (`Get-AuthenticodeSignature`). NVIDIA `cublas64_13.dll` /
  `cublasLt64_13.dll` are Valid-signed by NVIDIA; bundled MSVC runtime DLLs (14.44.35211.0) are
  Valid-signed by Microsoft.
- **Documented:** Authenticode validity vs publisher identity vs SmartScreen reputation vs file-hash
  reputation vs Smart App Control; unsigned SmartScreen warning and possible SAC enforcement block;
  user SHA-256/offical-release verification; options (unsigned beta, OV, Microsoft Artifact Signing,
  EV, Microsoft Store MSIX/MSI-EXE, self-signed dev-only) and recommendation.
- **Decision pending:** sign now vs limited unsigned beta; certificate/Artifact Signing budget,
  identity eligibility, and publisher identity are owner decisions; no keys/certs committed.

### B. License audit — COMPLETE, PROJECT DECISION PENDING

- **Verified:** no root `LICENSE`/`COPYING`; no `license` field in `package.json` or
  `src-tauri/Cargo.toml`; no SPDX headers in project source. Public repo currently has **no declared
  project license** (all rights reserved default).
- **Documented:** MIT vs Apache-2.0 vs GPL-3.0 vs Proprietary/All Rights Reserved comparison across
  commercial use, modification, redistribution, derivatives, patents, source disclosure; recommendation
  left to owner.
- **Third-party audit:** native components/models/native DLLs table with required fields; Rust direct
  deps and 465-package metadata graph; npm 90-package metadata inventory; no missing license metadata
  except project itself; MPL-2.0 transitive items flagged; model/CUDA notices documented. No
  fabricated approvals; pending items listed in `LICENSE_AUDIT.md` §5.
- **PENDING USER DECISION / BLOCKER for open-source clarity:** choose and add LICENSE (not created
  by Phase 9).

### C. CUDA and MSVC runtime redistribution — TECHNICALLY VERIFIED, LEGAL CONFIRMATION PENDING

- **Verified runtime set:** 20 NeMo/CUDA/MSVC DLLs in `$INSTDIR\nemo-speech\bin\`, plus
  `onnxruntime.dll` 1.28.2 and `silero_vad.onnx` v5; all x64 PE (0x8664). PE import scan confirmed
  `nemo_speech_asr_c.dll` → `nemo_speech_speechlm.dll`/`nemo_speech_asr.dll` → ggml/llama/CUDA/
  MSVC dependencies; `ggml-cuda.dll` → `cublas64_13.dll` → `cublasLt64_13.dll`.
- **CUDA:** cuBLAS/cuBLASLt product 13.0.0 (file 6.14.11.1300, NVIDIA-signed). Local bundled EULA
  Attachment A + CUDA 13 EULA docs list CUDA BLAS redistributables including version-suffixed
  variants; EULA and upstream notices are bundled. **Engineering verified; legal/license-owner
  confirmation recommended (PENDING).**
- **MSVC runtime:** Microsoft-signed 14.44.35211.0 DLLs (`msvcp140*`, `vcruntime140*`, `concrt140`,
  `vcomp140`) are bundled unmodified from the official NeMo archive app-local; NSIS does not run
  official `vc_redist.x64.exe`; `voxen.exe`/`onnxruntime.dll` import no MSVC runtime DLLs directly.
  Microsoft docs: latest v14 redistributable covers VS 2017–2026, installed runtime must be at least
  as recent as build tools, distribution limited to licensed VS users/subject to Microsoft terms.
  **Current app-local approach is technically functional on reference machine; MSVC redistribution
  compliance and switching to official VC++ x64 Redistributable prerequisite are PENDING
  owner/legal + clean-VM decision.**
- **Deployment:** `scripts/stage-nemo-runtime.ps1` verifies official archive SHA-256 and stages DLLs
  + full license tree; `tauri.conf.json` resources map to `$INSTDIR`; runtime lookup order and
  `LOAD_WITH_ALTERED_SEARCH_PATH` documented in `DEPENDENCY_MANIFEST.md`. No CUDA Toolkit/Rust/Node/
  Python/VS required on verified target; model weights not bundled.

### D. Real hardware validation — PASSED for executed tests; list gaps explicit

See `docs/HARDWARE_VALIDATION_REPORT.md` for full results/metrics and fixture disclosure:

- **All 13 ignored hardware tests executed and PASSED**:
  `real_wav_probe`, `real_wav_cuda_end_to_end`, `real_wav_cpu_end_to_end`,
  `real_silero_vad_inference_on_speech_and_silence`, `real_enumerate_audio_sessions`,
  `real_process_loopback_capture_receives_audio`,
  `real_process_loopback_rejects_missing_target_process`,
  `real_live_capture_chrome_transcribes_and_reports_metrics`,
  `real_live_capture_isolates_selected_chrome_from_second_app`,
  `real_live_capture_stops_on_target_exit_and_restart_requires_new_identity`,
  `real_live_capture_handles_silent_period_without_fake_speech`,
  `real_live_capture_persists_final_segments_for_history_and_export`,
  `real_live_capture_target_exit_finalizes_session_failed_and_preserves_segments`.
- **CUDA metrics:** RTX 4060 Ti 8 GB, driver 616.92/CUDA UMD 13.4; CUDA init + streaming verified;
  runtime load 55 ms, model verify 11,296 ms, native model load 116 ms, RTF 0.0802, first-text
  490 ms, finalization 12 ms, partials 17, finals 1 exact expected phrase, RSS 568.7 MB, GPU total
  2,056 MB (baseline ~1,007 MiB, incremental ~1 GB).
- **CPU fallback:** RTF 0.2775, first-text 520 ms, finalization 115 ms, RSS 1,082.3 MB, same final
  phrase.
- **VAD:** 242 frames, max_prob 1.000, avg 0.100 ms, silence max 0.033, 1 speech event/ended.
- **Audio:** Chrome process loopback live transcription passed (14.05 s, 0 drops/backlog, RTF
  0.0567); Chrome vs PowerShell isolation passed; silent-period test passed (2 utterances, 0
  spurious); target exit/restart passed; failed-session finalization preserved 2 segments/3 words;
  persistence/export passed (Completed 16.565 s, 2 segments/5 words, TXT/SRT/VTT/JSON);
  default endpoint MCHOSE V9 PRO 48 kHz 8-ch float32; loopback 120,000 frames/0 silent packets.
- **Microsoft Edge (Phase 9 additional installed-app test):** captured `msedge.exe` PID 29704 while
  Chrome simultaneously played a different fixture; state capturing, CUDA streaming, 0 drops/0
  backlog, overlay opened/no error and received only Edge fixture text (`Hello`, `This is a
  separate test application speaking`) — Edge process-loopback + isolation PASSED.
- **20 cycles:** 20 start/stop cycles passed, sessions +20, all capturing/CUDA streaming, start avg
  61 ms/max 653 ms, 0 errors; overlay and Quick Panel shown/hidden 20 times each.
- **30-minute continuous transcription:** **PASSED** — 1,801 s continuous capture, session `69502209-...` completed with 241 segments, 0 backlog/dropped frames/dropped packets/ASR queue drops, CUDA streaming throughout; RSS 627→628 MB, GPU total 2,144–2,218 MiB, CPU ~97.2 s (~5.4% of one logical core).
- **60-minute continuous transcription:** **NOT TESTED** (not practical in this validation session;
  not claimed).
- **NOT TESTED in Phase 9:** VLC process loopback (VLC not installed), default output device
  switching during capture, wired headphone hot-plug, Bluetooth changes (no Bluetooth endpoint),
  different audio formats, forced device-invalidation rebuild, clean Windows VM installation,
  non-reference GPU/CPU/RAM, hardware model unload/load benchmark. (Microsoft Edge process loopback
  and isolation passed in Phase 9.)

### E. Hardware/software requirements — DOCUMENTED

`docs/HARDWARE_REQUIREMENTS.md` and bilingual README tables separate verified reference config
(Windows 11 build 26300 x64, i5-13400F, 32 GB, RTX 4060 Ti 8 GB, driver 616.92), estimated
recommended guidance, "Minimum configuration under validation" placeholders where no minimum was
tested, and explicitly unsupported/unverified configurations. Storage measurements: installer
469.98 MiB, installed app ~666 MiB, model ~667.5 MiB (699,872,960 bytes), VAD 2.1 MiB, app data DB
~1.5 MiB baseline, WebView data ~44 MiB observed; ~1.4 GB components + headroom. Network/privacy
and audio restrictions documented.

### F. Bilingual README — COMPLETE

- `README.md` (English) and `README.zh-CN.md` (Simplified Chinese) contain the same sections,
  hardware table/dependencies/installation/privacy/limitations/license/third-party notices/Releases
  links, with top language links verified. No macOS support claimed; no "all NVIDIA GPUs" claim;
  clean-machine/VC++ caveats disclosed.

## 4. Classification summary

| Item | Classification |
|---|---|
| Installer/exe/DLL signing status inspected | **VERIFIED** (unsigned Voxen artifacts; vendor DLL signatures recorded) |
| SmartScreen/SAC user guidance & signing options documented | **VERIFIED** |
| Project source license metadata audit | **VERIFIED — none declared** |
| Project license selected and LICENSE added | **PENDING USER DECISION / BLOCKER** (for public open-source distribution; no LICENSE created) |
| Third-party license/native/npm/Rust audit | **VERIFIED** metadata/license files (MPL/CUDA/MSVC legal notes pending) |
| CUDA runtime redistribution engineering audit | **VERIFIED** listed redistributables + EULA bundled; **legal confirmation PENDING** |
| MSVC runtime audit + deployment recommendation | **VERIFIED** imports/signatures/current bundle; **PENDING legal/clean-VM confirmation** |
| Runtime staging/bundling/checksum scripts | **VERIFIED / PASSED** (v0.1.1 NSIS built 492,804,690 bytes, SHA-256 `9a0da913...7d3b66b4`; `verify-release.ps1` passed) |
| Installed v0.1.1 local install | **PASSED** (`DisplayVersion=0.1.1`, runtime/licenses present) |
| Clean Windows VM installation | **NOT TESTED / PENDING** (and **BLOCKER** for clean-machine portability claim) |
| CUDA hardware tests (real WAV + live Chrome) | **PASSED** on RTX 4060 Ti 8 GB / driver 616.92 |
| CPU fallback hardware test | **PASSED** |
| Silero VAD hardware test | **PASSED** |
| WASAPI enumeration/loopback/missing-target tests | **PASSED** |
| Chrome process loopback/isolation/silence/target-exit/persistence tests | **PASSED** |
| Edge Process Loopback/isolation | **PASSED** (installed v0.1.1, Edge PID 29704 isolated from Chrome) |
| VLC/default-device/wired/BT/format-change tests | **NOT TESTED** |
| 20 start/stop + overlay/Quick Panel cycles | **PASSED** |
| 30-minute continuous transcription | **PASSED** — 30 min continuous (1,801 s; 0 drops/backlog) |
| 60-minute continuous transcription | **NOT TESTED** |
| English + Simplified Chinese README | **VERIFIED / COMPLETE** |
| Code signing enabled | **NOT DONE / PENDING USER DECISION** (can defer for limited unsigned beta with disclosure; recommended before broad public promotion) |
| GitHub Release published | **NOT DONE / PENDING USER APPROVAL** (stopped as instructed) |

## 5. Release readiness checklist

- [x] Source build/frontend/Rust tests pass (`scripts/check.ps1`; 154 Rust tests passed, 13
      hardware tests ignored by default and executed separately in Phase 9; Node script tests pass).
- [x] v0.1.1 version manifests consistent (`package.json`, `package-lock.json`, `tauri.conf.json`,
      `Cargo.toml`, `Cargo.lock`).
- [x] NSIS installer built/verified locally (`Voxen_0.1.1_x64-setup.exe`, 469.98 MiB, SHA-256
      verified; runtime/licenses bundled; no model weights).
- [x] Installed v0.1.1 local validation passed.
- [x] Hardware tests 13/13 executed and passed (with TTS fixture disclosure).
- [x] 20-cycle lifecycle stress passed.
- [x] 30-minute soak completed: **PASSED** — 1,801 s, session completed 241 segments, 0 drops/backlog, stable RSS/VRAM
- [ ] Clean Windows VM install/run validation — **NOT DONE**.
- [ ] Project license selected and `LICENSE` added — **PENDING USER DECISION**.
- [ ] CUDA EULA / MSVC runtime redistribution legal-owner confirmation — **PENDING**.
- [ ] Official VC++ Redistributable prerequisite decision/implementation (recommended) — **PENDING**.
- [ ] Code signing option decided/implemented — **PENDING USER DECISION** (deferred option
      available only for limited unsigned beta).
- [ ] Optional remaining audio tests (VLC/default-device/wired/BT/formats/60-min soak) —
      **NOT TESTED** (Edge passed).
- [ ] GitHub Release v0.1.1 publication — **WAITING FOR USER APPROVAL** (no push/release performed).

## 6. Explicit answers to release-readiness questions

1. **Can the installer run on a clean Windows machine?** **NOT TESTED.** Local install over an
   existing per-user installation and payload verification passed; fresh clean VM validation
   (including no preinstalled VC++ runtime/WebView2) is pending and is a blocker before claiming
   clean-machine portability.
2. **Are CUDA dependencies legally and technically ready?** **Technically verified/tested** on
   RTX 4060 Ti 8 GB with bundled CUDA 13 cuBLAS/cuBLASLt/EULA/notices; **legal/license-owner
   confirmation pending** for redistribution — not claimed as legal approval.
3. **Is MSVC runtime deployment correct?** Current installer bundles Microsoft-signed 14.44.35211.0
   DLLs app-local from upstream NeMo without a system VC++ redist prerequisite; app-local loading is
   technically functional on the reference machine; redistribution confirmation and clean-VM
   behavior are pending; recommended cleaner model is official `vc_redist.x64.exe` prerequisite
   (owner decision/implementation pending).
4. **Is the project license selected?** **No.** No LICENSE file/label exists; owner must choose
   (MIT/Apache-2.0/GPL-3.0/Proprietary); left pending explicitly.
5. **Is SmartScreen signing needed now or can it be deferred?** Can be deferred only for a limited,
   explicitly unsigned early beta with SHA-256 verification and warning/SAC disclosure; recommended
   to adopt Microsoft Artifact Signing (if eligible) or OV before broader public/beta promotion.
6. **Which hardware tests passed?** All 13 ignored tests (CUDA WAV e2e, CPU fallback, direct NeMo
   probe, Silero VAD, WASAPI enumeration/loopback/missing target, Chrome live capture, isolation,
   silent period, target exit/restart, persistence/export, failed-session finalization), 20
   start/stop+overlay/Quick Panel cycles, 30-minute soak (PASSED; 0 drops/backlog).
7. **Which remain ignored/untested?** Ignored tests remain `#[ignore]` in default CI (by design);
   Phase 9 left NOT TESTED: clean VM, VLC process loopback, default-device/wired/BT/format
   switching, forced invalidation recovery, 60-min soak, model unload/load benchmark, non-reference
   hardware.
8. **Is the bilingual README complete?** **Yes** — English README and complete Simplified Chinese
   `README.zh-CN.md` with mirrored sections and language links.
9. **Is Voxen ready for a public beta release?** **Not fully ready for broad public beta at this
   time.** Technically it is functional and validated on the reference machine, so a *limited,
   clearly labeled unsigned early beta* is possible if the owner accepts and discloses the pending
   items (license decision, clean-VM validation, MSVC/CUDA legal confirmation, SmartScreen/SAC
   warnings). For a broader public beta, resolve the blockers first: select project license,
   validate clean Windows VM install/runtime prerequisites, confirm CUDA/MSVC redistribution
   compliance, and decide code signing (recommended).

## 7. Long-duration soak detail

### 30-minute continuous transcription (PASSED)

- Executed on installed v0.1.1 (`D:\app\Voxen\voxen.exe`) with Chrome playing the generated
  speech fixture loop on the reference RTX 4060 Ti CUDA configuration; one continuous session
  (`69502209-9868-4741-ba6b-e28f0eb9725d`), 30 samples at 60 s intervals, elapsed **1,801 s**.
- Throughout: capture state `capturing`, ASR `streaming`, backend `cuda`, 0 errors; **backlogMs 0,
  bufferedFrames 0, droppedFrames 0, droppedPackets 0, asrQueueDrops 0** at every sample.
- Captured 1,801,720 ms / processed 1,801,696 ms; utterances started 241 / ended 240; session
  finalized `completed` with **241 segments**, duration **1,801,857 ms**; peak buffered frames
  5,280 (~110 ms) with no growth.
- Process working set **627 MB → 628 MB** (min 627 / max 629 MB); GPU total memory used
  **2,144–2,218 MiB** (including ~1 GiB desktop baseline); GPU utilisation 0–7%; CPU time 97.2 s
  (~5.4% of one logical core average).
- Main WebView IPC remained responsive to metric queries throughout. Overlay and Quick Panel were
  hidden during this continuous soak (their repeated show/hide was validated separately in the
  20-cycle stress test); full UI interaction *during* the soak was not measured.
- **60-minute continuous transcription: NOT TESTED** (not practical within this validation session;
  not claimed).

## 8. Git status / recommended next steps

- Phase 9 made no application code/version changes; it adds/updates documentation (and validation
  artifacts local, ignored from Git).
- Existing Git history/tags/branch preserved; **no push, no tag modification, no GitHub Release
  published**. The repository working tree changes are documentation-only and can be reviewed and
  committed by the user if desired.
- Required owner decisions before publishing v0.1.1 release:
  1. Choose project license (or explicitly keep proprietary/all rights reserved) and add `LICENSE`.
  2. Decide CUDA EULA / MSVC runtime redistribution confirmation; optionally implement official
     VC++ x64 redistributable prerequisite in NSIS.
  3. Perform clean Windows VM installation validation (with/without NVIDIA GPU; without existing
     VC++ runtime/WebView2).
  4. Decide code signing (defer for limited unsigned beta vs set up Microsoft Artifact Signing/OV).
  5. If desired, complete remaining audio scenarios (VLC/default-device/wired/BT/formats) and
     60-minute soak before broader beta claims.
- After approval, push docs/commits and release tag through the existing manual GitHub workflow; do
  not overwrite an existing published release.
