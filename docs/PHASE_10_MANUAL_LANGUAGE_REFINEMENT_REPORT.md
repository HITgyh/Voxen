# Phase 10 Manual Language Refinement Report (v0.2.0)

Date: 2026-12-16
Version: **v0.2.0** (version unchanged; manifests remain synchronized)
Runtime: NeMo-Speech.cpp **v0.3.1** (unchanged)

## 1. Final Product Decision

Voxen supports **manual recognition-language selection only**. Automatic language
detection was removed from the product, UI, settings contract, transcript
metadata behavior, exports and active documentation.

Supported languages (exactly eight, manual selection):

| Recognition language | Setting value | Routed model | Runtime prompt |
|---|---|---|---|
| English (default) | `en` | Nemotron Speech Streaming EN 0.6B | none (English-only model default) |
| Simplified Chinese | `zh-CN` | Nemotron 3.5 ASR Streaming 0.6B | `zh-CN` |
| Japanese | `ja` | Nemotron 3.5 ASR Streaming 0.6B | `ja-JP` |
| German | `de` | Nemotron 3.5 ASR Streaming 0.6B | `de-DE` |
| Portuguese | `pt` | Nemotron 3.5 ASR Streaming 0.6B | `pt-BR` |
| French | `fr` | Nemotron 3.5 ASR Streaming 0.6B | `fr-FR` |
| Spanish | `es` | Nemotron 3.5 ASR Streaming 0.6B | `es-ES` |
| Korean | `ko` | Nemotron 3.5 ASR Streaming 0.6B | `ko-KR` |

Recognition output stays in the spoken language. Translation is out of scope and
does not exist in the product. The audio capture pipeline, model architecture
and Model Manager design were not rebuilt.

## 2. Backend Changes

### 2.1 Language settings

- `src-tauri/src/language.rs`: supported values are now exactly the eight
  manual values (`en`, `zh-CN`, `ja`, `de`, `pt`, `fr`, `es`, `ko`); `auto` is
  removed from the supported list and no longer has a constant.
- Default remains `en`. Missing legacy settings default to English.
- `sanitize_recognition_language` falls back to `en` for unknown/invalid values
  and for persisted legacy Phase 10 `"auto"` values, so existing installations
  are repaired safely on settings load. Recognition language remains independent
  of the interface locale (`en-US` / `zh-CN`).
- `save_settings` retains the active-recording guard
  (`language_change_while_capturing`); the recording session keeps its language
  and model, and the new selection applies to a later session.
- Settings persistence and safe repair are covered by unit tests.

### 2.2 Model routing and prompts

- `model_id_for_recognition_language`: `en` → existing Nemotron EN 0.6B model;
  `zh-CN`/`ja`/`de`/`pt`/`fr`/`es`/`ko` → Nemotron 3.5. Invalid/legacy values
  fall back to the English route. English is never routed through Nemotron 3.5.
- `runtime_language_prompt` maps the seven non-English languages to their exact
  locale prompts and `en` to `en-US` for the multilingual model; the English-only
  model still receives no prompt. It **never** returns `auto`; even a legacy or
  unknown input maps to an explicit manual locale.
- `selected_model_spec` preserves Per-model license acceptance and missing-model
  behavior: missing required model returns localized `model_not_installed` with
  Model Manager instructions; missing license returns `license_not_accepted`; no
  silent fallback to English/another language. English-only users do not need
  the multilingual model.
- Single ASR worker/manager model reuse/switch behavior is preserved.

### 2.3 Removal of automatic detection behavior

- Removed `auto` from accepted language values and prompt mapping.
- Removed runtime result-language extraction from Rust:
  - `nemo_sys.rs` no longer resolves or exposes the two result-language C ABI
    accessors; the NeMo-Speech.cpp runtime DLL/header is untouched.
  - `nemo.rs` no longer copies `language_codes` into `NemoResult`.
  - `worker.rs` no longer observes runtime language codes or produces
    detection metadata; manual prompts are still passed on every stream.
- `TranscriptEvent` no longer contains `detectedLanguage`; the unified partial/
  final event pipeline, segment IDs, revisions, timestamps, word timings,
  confidence, persistence, history and exports are unchanged.
- `TranscriptSession` no longer tracks detected language; it stores the
  sanitized manual `recognitionLanguage` only.
- New sessions never populate detected-language metadata.

## 3. SQLite and Export Compatibility

- SQLite schema remains **v4**; no destructive migration or table recreation.
- The legacy nullable `sessions.detected_language` column is retained so
  historical rows remain readable. Historical values are preserved internally,
  but Voxen no longer writes detection metadata for new sessions, no longer
  updates it from transcript events, and does not display or export it.
- `NewSessionRecord` no longer accepts a detected-language value; session
  creation omits that column (NULL default) and final segment persistence only
  backfills `recognition_language` with `COALESCE`.
- Manual sessions store the selected `recognition_language` and the actual routed
  `model_id`.
- TXT metadata includes `Recognition language` only (the old `Detected language`
  line was removed). JSON export `session` includes `recognitionLanguage` and
  `modelId`; the `detectedLanguage` field was removed. SRT/VTT/TXT/JSON remain
  Unicode-safe and untranslated.

## 4. UI and Localization Changes

- **Live Transcript:** compact selector shows the eight manual languages
  (English default), persists immediately through existing settings, displays
  the selected language, updates routed-model UI, disables selection during
  active recording, and explains that the selection applies to the next
  transcription session. Detection status/badge ("Detecting…", detected language,
  unknown/not detected) is removed.
- **Quick Panel:** existing compact selector retained; same eight languages and
  authoritative `recognitionLanguage` setting; disabled during recording; title
  explains next-session behavior; no duplicate state or technical diagnostics.
- **Settings → Recognition:** eight manual options only, routed model readout,
  updated hints and multilingual-model download note. The former auto-detection
  note key was replaced with `multilingualModelNote`.
- **History/Transcript viewer:** shows recognition language; detected-language
  field removed.
- **Model Manager:** unchanged architecture/controls; multilingual entry notes
  and compatibility text now describe explicit manual language prompts only.
- **Localization (en-US / zh-CN):** removed auto/detected labels, detection
  status, unknown/not-detected strings and detection help text; added
  next-session explanation and manual-only notes. Key parity and absence of
  automatic-detection UI are covered by script tests.

## 5. Documentation Changes

Updated for manual-only behavior:
- `README.md`, `README.zh-CN.md`
- `docs/USER_GUIDE.md`
- `docs/MULTILINGUAL_MODEL_GUIDE.md`
- `docs/HARDWARE_REQUIREMENTS.md`
- `docs/README.md` (index + link to this report)
- `validation/phase10/README.md` (manual-only validation procedure/results)

Historical Phase 10 documents (`docs/PHASE_10A_RUNTIME_AUDIT.md`,
`docs/PHASE_10B_MULTILINGUAL_ASR_PLAN.md`, `docs/PHASE_10_REPORT.md`) carry a
"Superseded by the manual-language refinement" banner and are retained as
historical development context.

## 6. Tests and Quality Gates

Executed from the repository root on the reference Windows 11 machine (all passed):

| Check | Command | Result |
|---|---|---|
| Script tests | `npm run test:scripts` | PASS — **24 passed, 0 failed** (includes 8-value language contract, routing, i18n parity, absence of automatic-detection UI/labels) |
| TypeScript | `npm run typecheck` | PASS |
| Frontend build | `npm run build` | PASS |
| Rust format | `cargo fmt --all -- --check` | PASS |
| Rust clippy | `cargo clippy --all-targets -- -D warnings` | PASS |
| Rust tests | `cargo test` | PASS — **167 passed, 0 failed, 14 ignored** (13 existing hardware tests + refined manual matrix test) |
| Version sync | `npm run version:check` | PASS — all manifests 0.2.0 |
| Manual CUDA matrix (ignored, run manually) | `cargo test manual_multilingual_real_audio_matrix -- --ignored --nocapture` | PASS — 24/24 FLEURS dev clips, all 8 manual languages |

Coverage added/updated:
- **Language configuration:** default English; all eight supported values and
  exact supported list; invalid fallback; legacy persisted `auto` repairs to
  `en` on load; settings store persistence; independence from interface
  locale; language-change guard during recording.
- **Model routing:** English → Nemotron EN; Simplified Chinese, Japanese,
  German, Portuguese, French, Spanish, Korean → Nemotron 3.5; unknown/legacy
  falls back to English routing; runtime prompts never return `auto`.
- **Regression:** existing English recognition/audio/overlay/vocabulary/session
  tests preserved; multilingual worker acceptance/loading tests; SQLite v4
  migrations (v1/v2/v3 → v4) preserve historical sessions; history/export tests
  for TXT/SRT/VTT/JSON and all eight languages' Unicode text; CUDA real-audio
  inference, partial/final events, timestamps/word timings, persistence/history
  and export verified by the manual hardware matrix.
- **No automatic detection:** validation asserts no `detected_language` field is
  emitted/persisted for new sessions and exports omit detected-language
  metadata; script tests assert no Auto Detect/detected-language UI strings or
  labels in locales/UI source; the validation manifest contains no `auto`
  cases; runtime language-result accessors are no longer used.

Ignored hardware tests are **not** counted as passed in `cargo test`; the manual
matrix was run separately on the reference machine as described in §7 and
`validation/phase10/README.md`.

## 7. Hardware Validation (Reference Machine)

Environment: Windows 11 build 10.0.26300 x64, Intel Core i5-13400F (10C/16T),
32 GB RAM, NVIDIA GeForce RTX 4060 Ti 8 GB (compute 8.9), driver 616.92 / CUDA
UMD 13.4. Runtime NeMo-Speech.cpp v0.3.1 unchanged. Fixtures: Google FLEURS
`dev`, 3 clips per language (24 clips, 257.1 s total; public human references,
not manually re-listened). CUDA inference, real-time paced, manual selection
only; English routed to EN 0.6B, other seven routed to Nemotron 3.5 (single
worker switch EN → 3.5 at zh-CN, then reused).

| Language | Metric | Error rate (3 clips) | Avg RTF | P95 RTF | Avg first-text compute ms | Avg stream-start→first-text ms | Avg finalization ms | Avg partials/final | Peak RSS MB | Peak total GPU MB |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| English | WER | 1.41% | 0.1157 | 0.1760 | 463.3 | 1132.7 | 32.0 | 27.0 | 573.4 | 7486 |
| Simplified Chinese | CER | 11.83% | 0.1550 | 0.2805 | 545.7 | 2578.0 | 32.3 | 29.0 | 603.3 | 7352 |
| Japanese | CER | 20.16% | 0.1290 | 0.1753 | 341.0 | 3432.7 | 55.0 | 32.3 | 603.7 | 7382 |
| German | WER | 6.98% | 0.1195 | 0.1266 | 371.3 | 2527.3 | 42.3 | 22.3 | 602.7 | 7428 |
| Portuguese | WER | 1.47% | 0.1506 | 0.2162 | 247.3 | 1833.3 | 48.7 | 36.3 | 602.7 | 7397 |
| French | WER | 5.00% | 0.1074 | 0.1386 | 296.7 | 1992.3 | 22.3 | 31.7 | 602.7 | 7393 |
| Spanish | WER | 0.00% | 0.1159 | 0.1466 | 256.0 | 1935.3 | 32.3 | 26.0 | 603.7 | 7328 |
| Korean | CER | 19.08% | 0.1088 | 0.1128 | 262.7 | 1933.3 | 39.0 | 41.0 | 606.5 | 7372 |

Overall: 24/24 cases, zero runtime errors; compute RTF average **0.1252** / P95
**0.2162** / max **0.2805** (all < 1.0); finalization average **38.0 ms** / P95
**74 ms**; average compute-first-text **348.0 ms** (stream-start wall including
leading silence: 2,170.6 ms / P95 5,138 ms); average **30.71 partials/final**
(max 49); RSS peak **606.5 MB**.

- **Model loading/switching:** English model first load: runtime load 2,357 ms,
  debug-harness SHA-256 verify 16,188 ms, native recognizer/model create 233 ms,
  status total 18,784 ms. Switch to Nemotron 3.5: runtime cached (0 ms), SHA-256
  verify 18,545 ms, native create 61 ms, status total 18,616 ms; subsequent
  multilingual cases reused the loaded engine (no duplicate worker/reload).
- **History/export:** all 24 cases passed SQLite v4 persistence and TXT/SRT/VTT/
  JSON export checks (24/24 with word-timing entries; 355 word entries total).
  No detected-language column value was populated; JSON/TXT contained no
  detected-language field/line.
- **VRAM / RAM:** total `nvidia-smi` memory during Nemotron 3.5 inference was
  7.3–7.5 GiB (peak 7,486 MiB); post-run desktop baseline with no Voxen GPU
  process was ~6.27 GiB (earlier ~6.48 GiB), giving roughly 1.0–1.2 GiB
  incremental usage and ~0.7 GiB free on the 8 GB card. Headroom depends on
  other GPU apps; 8 GB completed validation, <8 GB VRAM and other GPUs are NOT
  TESTED.
- **Not tested:** live WASAPI capture per language (used offline WAV harness
  through the same worker/persistence/export code), full FLEURS splits, clean
  VM, low-spec hardware, 60-minute soak. CPU fallback remains available from
  the earlier probe and is not a release requirement.

Full procedure/results: `validation/phase10/README.md`.

## 8. Limitations / Not Tested

- No automatic language detection; no translation.
- Hardware validation uses 3 FLEURS `dev` clips per language (small sample,
  public human references not manually re-listened); it is not a full FLEURS
  benchmark.
- Live WASAPI process-loopback capture was not rerun per language in this
  refinement (Phase 10 used the offline WAV harness through the same ASR worker
  and SQLite/export pipeline; Phase 9 live capture remains the WASAPI evidence).
- GPUs other than RTX 4060 Ti 8 GB, <8 GB VRAM, low-spec hardware, Windows 10,
  clean VM and long multilingual soak are NOT TESTED.

## 9. Version and Git Status

- Target version remains **0.2.0**; all manifests remain synchronized via
  `scripts/version-sync.mjs`. No new version was created.
- No model weights, audio recordings, validation JSON/logs, or secrets are
  committed.
- Local v0.2.0 NSIS installer rebuilt after the manual-only refinement:
  `Voxen_0.2.0_x64-setup.exe`, 492,786,192 bytes (469.96 MiB), SHA-256
  `e583bfcb4b892526412a7e1c6f8400c44a2b41708f196f64c6f0b2184f3a00f3`. Verified with
  `scripts/verify-release.ps1 -Tag v0.2.0` (manifests, x64 executable metadata, bundled
  runtime/license files, no GGUF weights, SHA256SUMS); not installed or published.
- No tag, push, or GitHub Release was created by this refinement; changes remain
  in the working tree unless explicitly committed/published by the user.
