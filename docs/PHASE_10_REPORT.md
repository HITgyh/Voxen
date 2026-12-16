# Phase 10 Report — Multilingual ASR Integration (v0.2.0)

> **Superseded by the manual-language refinement (v0.2.0):** Voxen now supports explicit manual recognition-language selection only. Automatic language detection was removed from the product, UI, settings, transcript metadata export and documentation. This Phase 10 document is retained as historical implementation/audit context; see [PHASE_10_MANUAL_LANGUAGE_REFINEMENT_REPORT.md](PHASE_10_MANUAL_LANGUAGE_REFINEMENT_REPORT.md) for the current product behavior.

Date: 2026-12-16
Target version: **v0.2.0** (synced through `scripts/version-sync.mjs`; not published)
Runtime: NeMo-Speech.cpp **v0.3.1** (unchanged)

## 1. Outcome

Voxen now supports eight recognition languages plus Auto Detect without changing
its local-first architecture:

- **Manual English** (`en`, default) → existing **Nemotron Speech Streaming EN
  0.6B** model (preserved behavior/CUDA path).
- **Auto Detect** (`auto`) and manual **Simplified Chinese (`zh-CN`), Japanese
  (`ja`), German (`de`), Portuguese (`pt`), French (`fr`), Spanish (`es`),
  Korean (`ko`)** → **Nemotron 3.5 ASR Streaming 0.6B** (Q8_0 GGUF, separately
  downloaded after explicit license acceptance).
- Recognition output stays in the spoken language. There is **no translation**
  feature or translation pipeline.

The Phase 10A audit (`docs/PHASE_10A_RUNTIME_AUDIT.md`) confirmed that the
existing v0.3.1 runtime already supports the model, native language-ID
prompting, Auto Detect, result language metadata and CUDA; no runtime upgrade
or model conversion was needed. Only two additive Rust FFI bindings were added
for the existing C ABI language result accessors.

## 2. Implemented Changes

### 2.1 Model registry and Model Manager

- Added `nemotron-3.5-asr-streaming-0.6b-q8_0` to `src-tauri/src/models/mod.rs`
  with pinned metadata: 741,548,352 bytes, SHA-256
  `a5c435f294eea8f88ce68dd27b8c3bfea7f777cb2fbba04fcd30eaa555f429ae`,
  filename `nemotron-3.5-asr-streaming-0.6b.q8_0.gguf`, license
  `NVIDIA Open Model License (OpenMDW 1.1)`, languages `en`, `zh-CN`, `ja`,
  `de`, `pt`, `fr`, `es`, `ko`, streaming, NeMo-Speech.cpp v0.3.1.
- Sources: pinned Hugging Face URL and pinned HF mirror (`hf-mirror.com`) at
  revision `1c8deaecc64b91f034d73e08dd8b64625eb3395d`. ModelScope does not host
  this GGUF, so it is not listed.
- `model_supports_inference` allows the primary English and multilingual
  models; Parakeet remains registered/downloadable only.
- Model Manager reuses the existing license acceptance, download progress,
  cancel/retry, SHA-256 verify, remove and load/unload infrastructure. It now
  shows the routed model's **Active** state, localized language names,
  compatibility and license metadata. Load now switches safely through the
  single ASR worker while idle instead of requiring unload first; identical
  loaded model/backend is reused without reload. Loaded/in-use/active-download
  removal protection remains.
- No startup auto-download; no model weights bundled.

### 2.2 Recognition language and routing

- New `src-tauri/src/language.rs`: supported values
  `auto`, `en`, `zh-CN`, `ja`, `de`, `pt`, `fr`, `es`, `ko`; default `en`
  (preserves existing English setups); model routing; runtime prompt mapping
  (`auto`, `en-US`, `zh-CN`, `ja-JP`, `de-DE`, `pt-BR`, `fr-FR`, `es-ES`,
  `ko-KR`); runtime-detected locale normalization.
- `AppSettings.recognition_language` (`recognitionLanguage` JSON) is independent
  from UI `language` (`en-US` / `zh-CN`). Unknown values sanitize to `en`.
- `save_settings` rejects language changes during active capture with
  `language_change_while_capturing`; the current session is preserved and the
  UI disables the selector. Reset has the same guard.
- `selected_model_spec` routes by recognition language unless an explicit model
  id is requested (Model Manager Load). Missing model returns clear
  `model_not_installed` pointing to Model Manager; missing license returns
  `license_not_accepted`; no silent fallback.

### 2.3 ASR layer

- `nemo_sys.rs`: added `nemo_speech_asr_result_language_count` and
  `nemo_speech_asr_result_language_code`; no C struct layout changes.
- `nemo.rs`: `NemoResult.language_codes`; `start_stream` accepts an optional
  language prompt, kept alive during `streaming_recognize`. English model still
  receives `None`; multilingual model receives exact locale prompt keys.
- `worker.rs`: `WavJob`/`LiveJob` carry recognition language; stream creation
  passes the mapped prompt; model acceptance uses `model_supports_inference`;
  existing `load_engine` single-worker reuse/switch logic preserved.
- Live capture and WAV test paths store `recognition_language` and routed
  `model_id` on sessions.

### 2.4 Transcript metadata, SQLite v4, exports

- `TranscriptEvent` gains additive optional fields
  `recognitionLanguage` and `detectedLanguage`; existing partial/final/
  segment/revision/timestamp/word/confidence semantics and single pipeline are
  unchanged.
- Auto Detect locks the first runtime-returned normalized language for the
  session; later changes do not churn session metadata. Manual sessions ignore
  runtime codes, so detection never overrides manual selection. Missing runtime
  codes stay null (unknown/not detected); no confidence is fabricated.
- SQLite schema v4 adds nullable `sessions.recognition_language` and
  `sessions.detected_language` via additive migrations; existing sessions keep
  all data and gain null language metadata. Session events/summaries/details
  expose the fields; final segment persistence backfills metadata with
  `COALESCE`.
- TXT metadata includes Recognition language/Detected language; JSON export
  `session` includes `recognitionLanguage`, `detectedLanguage`, `modelId`;
  SRT/VTT stay Unicode-safe. No translation.

### 2.5 UI and localization

- Live Transcript: compact recognition-language selector in the transcript
  header (9 options, persisted immediately, disabled while recording),
  detected-language status in Auto Detect (or unknown/not detected), missing
  model/license notice with Open Model Manager action. Source selector and
  start/stop flow are unchanged.
- Quick Panel: compact selector in the footer using the same authoritative
  `recognitionLanguage` setting, disabled during capture.
- Settings → Recognition: active recognition-language selector; routed model
  readout; auto-detect/download note; interface-language hint updated.
- History/Transcript viewer shows recognition and detected language metadata.
- Dashboard/Quick Panel/Live model availability checks now use routed model and
  per-model license acceptance (legacy English notice flag no longer unlocks
  newer models).
- English and Simplified Chinese resources updated with parity checked by
  `scripts/recognition-language.test.mjs`.

## 3. Tests and Quality Gates

Executed from the repository root on the reference Windows 11 machine:

| Check | Command | Result |
|---|---|---|
| Script tests | `npm run test:scripts` | PASS — 23 passed, 0 failed (includes new recognition-language/i18n parity tests) |
| TypeScript | `npm run typecheck` | PASS |
| Frontend build | `npm run build` | PASS |
| Rust format | `cargo fmt --all -- --check` | PASS |
| Rust clippy | `cargo clippy --all-targets -- -D warnings` | PASS |
| Rust tests | `cargo test` | PASS — **167 passed, 0 failed, 14 ignored** (13 existing hardware tests + new Phase 10 matrix test) |
| Version sync | `npm run version:check` | PASS — all manifests 0.2.0 |

Additional Rust coverage added:
- language mapping/routing/normalization unit tests;
- model registry metadata for English + multilingual + companion;
- settings default/sanitize/round-trip/independence and per-model license gate;
- transcript stable auto detection + manual override protection + event keys;
- selected-model routing/license/missing-model/explicit-load command test;
- settings language-change-while-capturing guard test;
- SQLite v4 metadata persistence and v3→v4 / v1→v4 / v2→v4 migrations;
- export language metadata and Unicode text across all 8 languages (TXT/SRT/VTT/JSON);
- existing English/hardware ignored tests preserved (13 existing + 1 new
  Phase 10 multilingual matrix test).

The new ignored test
`asr::worker::tests::phase10_multilingual_real_audio_matrix` was run on the
reference machine against real FLEURS recordings for all eight languages
(manual, Auto Detect, and CPU probe). It also persists final events to SQLite
and verifies TXT/SRT/VTT/JSON exports. Full results and limitations are in
[`validation/phase10/README.md`](../validation/phase10/README.md).

The Auto Detect pass revealed a runtime/model behavior that is documented as a
limitation: language tags were returned for only 8/24 single-utterance FLEURS
clips (all 8 correct when returned). Voxen exposes missing tags as unknown/not
detected rather than fabricating detection. Auto Detect still transcribed every
clip correctly; this does not block the multilingual integration but is a
caveat for users expecting a language label on every utterance.

## 4. Hardware and Language Validation Summary

Environment: Intel i5-13400F, 32 GB RAM, NVIDIA GeForce RTX 4060 Ti 8 GB
(driver 616.92 / CUDA UMD 13.4), Windows 11 build 10.0.26300 x64.
Fixtures: Google FLEURS `dev`, 3 clips per language (24 clips, 257.1 s per
pass); public human-provided references, not manually re-listened/re-verified.

See [`validation/phase10/README.md`](../validation/phase10/README.md) for full
data. Key measured results:

- **Manual CUDA (real-time paced):** all 24 clips and 8 languages passed with
  zero runtime errors. Small-sample corpus error rates: en WER 1.41%, zh-CN CER
  11.83%, ja CER 20.16%, de WER 6.98%, pt WER 1.47%, fr WER 5.00%, es WER 0.00%,
  ko CER 19.08%. Compute RTF average 0.0912 / P95 0.1425 / max 0.2787 (all <1.0);
  finalization avg 26.4 ms / P95 40 ms; avg 30.7 partials/final; peak RSS
  601.2 MB. Engine switch EN→3.5 occurred once through the single worker; later
  multilingual clips reused the loaded engine. Native model create 79–250 ms;
  debug-harness SHA-256 verify 13.7–22.8 s.
- **Auto Detect CUDA (real-time paced):** all 24 clips produced transcripts,
  passed SQLite v4 persistence and TXT/SRT/VTT/JSON export checks, and had word
  timing entries (24/24 finals with words; 354 entries). Small-sample error
  rates: en WER 8.45%, zh-CN CER 11.83%, ja 20.16%, de WER 6.98%, pt 1.47%,
  fr 5.00%, es 0.00%, ko 19.08%. Compute RTF avg 0.0912 / P95 0.1090 / max
  0.1490; finalization avg 30.4 ms / P95 52 ms; peak RSS 628.1 MB.
- **Auto Detect tag availability limitation:** the v0.3.1 runtime returned a
  language code for only **8 of 24** clips (33%). All 8 returned codes matched
  the expected language (8/8); the other 16 (including all zh-CN/pt/fr/es clips)
  were stored/displayed as unknown/not detected with no invented detection.
  Transcripts still succeeded. Short punctuation-free English TTS similarly
  produced correct text without a tag; longer punctuated English returned `en`.
- **CPU probe (2 unpaced cases):** Nemotron 3.5 ran on CPU at compute RTF 0.388
  (zh-CN manual) / 0.357 (auto Japanese), first-text 747/835 ms, finalization
  124/105 ms, RSS ~1.07 GB, history/export verified. CPU is not a release
  requirement; the Japanese auto probe returned no tag.
- **GPU memory:** total `nvidia-smi` used during Nemotron 3.5 inference was
  7.3–7.5 GiB on the 8 GB reference card, while the machine's desktop/background
  baseline with no Voxen GPU process was ~6.48 GiB (~1.46 GiB free); observed
  Voxen incremental usage was roughly 0.9–1.0 GiB, leaving ~0.7 GiB free.
  Headroom depends on other GPU apps; 8 GB completed validation, <8 GB VRAM and
  minimum VRAM were NOT TESTED.
- **Not tested:** mixed per-sentence language switching, per-language live
  WASAPI capture (Phase 10 used the WAV harness through the same ASR worker and
  persistence/export pipeline), full FLEURS splits, other GPUs, <8 GB VRAM,
  low-spec hardware, clean VM, 60-minute multilingual soak.

## 5. Documentation

- `docs/PHASE_10A_RUNTIME_AUDIT.md` — v0.3.1 official-source/ABI audit.
- `docs/PHASE_10B_MULTILINGUAL_ASR_PLAN.md` — implementation plan.
- `docs/MULTILINGUAL_MODEL_GUIDE.md` — user/technical model guide.
- `validation/phase10/README.md` — reproducible validation procedure/results.
- `README.md` and `README.zh-CN.md` — updated features, supported languages,
  model selection/Auto Detect, sizes/runtime, tested quality/performance,
  limitations.
- `THIRD_PARTY_NOTICES.md` — added Nemotron 3.5 license/artifact notice.
- `docs/USER_GUIDE.md` — recognition-language behavior.

## 6. Release / Git Status

- Version manifests synced to **0.2.0** with `npm run version:set -- 0.2.0`
  (single source script; manifests not hand-edited).
- Local v0.2.0 NSIS installer built: `Voxen_0.2.0_x64-setup.exe`, 492,800,141
  bytes (469.97 MiB), SHA-256
  `dd825ab223420d3558797c5e34b1c3807903b15f27c9dc41771de3ac66de86fc`.
  Verified with `scripts/verify-release.ps1 -Tag v0.2.0` (manifests, x64
  executable metadata, bundled runtime/license files, no GGUF weights,
  SHA256SUMS). It was not installed over the existing v0.1.1 reference install.
- No model weights, recordings, validation JSON/logs, or secrets are committed
  (ignored by `.gitignore`).
- **Not published and not pushed automatically.** No GitHub Release or tag was
  created in Phase 10; the user must explicitly authorize any commit/push/tag/
  release. Changes remain in the working tree.

