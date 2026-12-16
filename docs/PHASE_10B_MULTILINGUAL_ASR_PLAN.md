# Phase 10B — Multilingual ASR Integration Plan

> **Superseded by the manual-language refinement (v0.2.0):** Voxen now supports explicit manual recognition-language selection only. Automatic language detection was removed from the product, UI, settings, transcript metadata export and documentation. This Phase 10 document is retained as historical implementation/audit context; see [PHASE_10_MANUAL_LANGUAGE_REFINEMENT_REPORT.md](PHASE_10_MANUAL_LANGUAGE_REFINEMENT_REPORT.md) for the current product behavior.

Runtime decision: NeMo-Speech.cpp v0.3.1 unchanged (see
`docs/PHASE_10A_RUNTIME_AUDIT.md`).

## 1. Goals and Non-Goals

Goals:

- Add Nemotron 3.5 ASR Streaming 0.6B (Q8_0 GGUF) alongside the existing
  Nemotron Speech Streaming EN 0.6B model.
- Expose eight recognition languages: English, Simplified Chinese, Japanese,
  German, Portuguese, French, Spanish, Korean.
- Provide **Auto Detect** and **Manual** recognition modes with no translation:
  output stays in the spoken language.
- Route manual English to the existing English model; route Auto Detect and
  all other manual languages to Nemotron 3.5.
- Persist recognition language, detected language and model id with sessions;
  include language metadata in JSON export without changing transcript event
  semantics or adding a second pipeline.
- Preserve the existing capture architecture, overlay, History, search and
  TXT/SRT/VTT/JSON export behavior.

Non-goals (explicitly excluded): translation, Chinese subtitle translation,
LLM summarization, diarization, cloud ASR, browser extension/Chrome Tab
Capture, macOS/ScreenCaptureKit, new capture architecture, Model Manager or
overlay redesign, startup auto-download, bundled model weights.

## 2. Language Model and Routing

New shared Rust module `src-tauri/src/language.rs`:

- `SUPPORTED_RECOGNITION_LANGUAGES = ["auto", "en", "zh-CN", "ja", "de", "pt", "fr", "es", "ko"]`.
- Default recognition language: `"en"` (preserves existing English behavior and
  routing for existing settings files; users opt into Auto Detect or another
  language).
- `model_id_for_recognition_language(lang)`:
  - `"en"` → `nemotron-streaming-en-0.6b-q8_0` (existing primary model)
  - everything else (`auto`, `zh-CN`, `ja`, `de`, `pt`, `fr`, `es`, `ko`) →
    `nemotron-3.5-asr-streaming-0.6b-q8_0`
- `runtime_language_prompt(model_id, lang)`:
  - English model → `None` (current behavior, language code null)
  - Nemotron 3.5 → exact GGUF prompt keys:
    `auto`→`auto`, `en`→`en-US`, `zh-CN`→`zh-CN`, `ja`→`ja-JP`,
    `de`→`de-DE`, `pt`→`pt-BR`, `fr`→`fr-FR`, `es`→`es-ES`, `ko`→`ko-KR`.
- `normalize_detected_language(raw)` maps known runtime locales
  (`en-US`/`en-GB`→`en`, `ja-JP`→`ja`, `de-DE`→`de`, `pt-BR`/`pt-PT`→`pt`,
  `fr-FR`→`fr`, `es-ES`/`es-US`→`es`, `ko-KR`→`ko`, `zh-CN`→`zh-CN`) and
  preserves any other runtime code verbatim.

Settings: add top-level `recognition_language` (`recognitionLanguage` in JSON),
independent from UI `language` (`en-US`/`zh-CN`). Sanitization rejects unknown
values back to `"en"`. Saving a changed recognition language while capture is
active is rejected with `language_change_while_capturing`; the active session
keeps its language/model and is preserved, and the selector is disabled while
recording.

## 3. Model Registry and Download

Add `MULTILINGUAL_MODEL_ID = "nemotron-3.5-asr-streaming-0.6b-q8_0"` to the
builtin registry:

- Name: Nemotron 3.5 ASR Streaming 0.6B
- Architecture: Cache-Aware FastConformer-RNNT (multilingual, LangID prompt)
- Quantization: Q8_0; streaming: true; runtime: NeMo-Speech.cpp v0.3.1
- Languages: `en`, `zh-CN`, `ja`, `de`, `pt`, `fr`, `es`, `ko` (model supports
  40 locales; Voxen exposes these 8)
- License: `NVIDIA Open Model License (OpenMDW 1.1)`; license URL OpenMDW 1.1
- Size: 741,548,352 bytes
- SHA-256: `a5c435f294eea8f88ce68dd27b8c3bfea7f777cb2fbba04fcd30eaa555f429ae`
- Filename: `nemotron-3.5-asr-streaming-0.6b.q8_0.gguf`
- Sources: HF mirror pinned to revision
  `1c8deaecc64b91f034d73e08dd8b64625eb3395d`, official Hugging Face pinned
  to the same revision.
- Inference supported for primary + multilingual; Parakeet remains registered
  but unsupported for inference.

Model Manager reuses existing download/verify/cancel/retry/remove/license
paths. Add an "Active" indicator for the model routed by the current
recognition language; loaded model protection and busy-download/active-session
protection remain. Manual Load in Model Manager goes through the existing ASR
manager (single worker), reuses an already-loaded identical model, and switches
by replacing the loaded recognizer when idle.

## 4. ASR Layer

1. `nemo_sys.rs`: bind `nemo_speech_asr_result_language_count` and
   `nemo_speech_asr_result_language_code`; keep ABI layout tests unchanged.
2. `nemo.rs`:
   - `NemoResult.language_codes: Vec<String>` populated from the C ABI.
   - `NemoRecognizer::start_stream(word_timestamps, language_code: Option<&str>)`
     sets `RecognitionOptions.language_code` for that stream only.
3. `worker.rs`:
   - `WavJob`/`LiveJob` carry `recognition_language`.
   - Opening a stream passes the mapped runtime prompt.
   - New `load_model`/`start_wav`/`start_live` accept any inference-supported
     model id; Parakeet remains rejected.
   - Existing `load_engine` reuses the loaded recognizer when model id and
     backend match (no reload); otherwise replaces it through the single worker.
4. Commands:
   - `selected_model_spec(state, explicit_model_id)` uses explicit id when
     provided (Model Manager Load), otherwise routes by the persisted
     recognition language. Missing model returns clear `model_not_installed`
     error pointing to Model Manager; no silent fallback.
   - Live capture passes recognition language into `LiveSessionConfig` and
     stores `recognition_language`, `detected_language`, `model_id` on the
     session record.
   - Test WAV transcription uses the same language routing.

## 5. Transcript Metadata

Add additive fields to `TranscriptEvent`:
`recognition_language: Option<String>`, `detected_language: Option<String>`
(existing seq/session/segment/revision/partial/final/text/timestamps/words/
confidence/engine/model/source semantics unchanged).

`TranscriptSession` holds the session recognition language and stable detected
language:

- Auto mode: first runtime language code reported on a result is normalized and
  locked for the rest of the session; later per-utterance changes do not
  override session-level language. If no code is returned, metadata stays
  null and UI displays unknown/not detected.
- Manual mode: runtime codes are ignored for metadata and never override the
  manual selection; `detected_language` stays null.
- Partial and final events carry the current metadata in the existing event
  stream (no second pipeline).

SQLite schema v4 (additive migration):
`ALTER TABLE sessions ADD COLUMN recognition_language TEXT;`
`ALTER TABLE sessions ADD COLUMN detected_language TEXT;`
Existing rows keep all data and get NULL for the new columns. Session summary,
detail, `SessionEvent`, and `NewSessionRecord` carry the fields; final segment
persistence backfills `COALESCE` language metadata on the session row.

Exports:

- TXT metadata: Recognition language / Detected language lines.
- JSON `session`: `recognitionLanguage`, `detectedLanguage` (alongside
  `modelId`).
- SRT/VTT: text unchanged, Unicode-safe.
- No translation anywhere.

## 6. UI

- Live Transcript: compact recognition-language `<select>` persisted
  immediately, disabled while capture is active, localized options in en-US and
  zh-CN. Displays selected language and, in Auto Detect, the detected language
  (or unknown/not detected until runtime returns a code). Routed model
  availability drives the existing model action; missing model/license shows a
  clear notice and the Open Model Manager action. Source selector and
  start/stop are unchanged.
- Quick Panel: compact selector bound to the same `recognitionLanguage` setting.
- Settings → Recognition: language selector replaces the disabled English-only
  select; routed model shown read-only; backend selector unchanged.
- Model Manager: lists three models with languages, size, SHA-256, license,
  progress, verify, install/load/unload/remove, compatibility, loaded and active
  status.
- History/Transcript viewer: show recognition and detected language metadata
  when present.
- i18n: all new strings in `en-US.json` and `zh-CN.json`; language option labels
  localized per UI locale while language names stay recognizable.

## 7. Tests and Validation

- Rust unit tests: language mapping/normalization, registry metadata/routing,
  settings sanitize/persistence/independence, transcript stable detection and
  manual override protection, schema v4 migration preserving old sessions,
  session persistence/backfill, exports with language metadata and Unicode
  across all 8 languages, worker model acceptance/rejection and language
  prompt selection.
- Ignored hardware tests: runtime language accessor availability, multilingual
  model load/inference on CUDA, per-language audio matrix, Auto Detect matrix,
  CPU probe. Existing 13 ignored English/hardware tests preserved.
- Scripts/UI: `npm run test:scripts` (add i18n/language option parity test),
  typecheck, build, cargo fmt/clippy/test.
- Reference hardware validation (i5-13400F / RTX 4060 Ti 8GB / 32GB / Windows
  11): per-language real recordings, WER/CER, first-text latency, finalization,
  RTF, partial revision count, model load time, RAM/VRAM, backlog/drops, Auto
  Detect accuracy, CPU probe. Results in `validation/phase10/README.md`; no
  fabricated scores.

## 8. Documentation and Release

Deliver `docs/PHASE_10A_RUNTIME_AUDIT.md` (done),
`docs/PHASE_10B_MULTILINGUAL_ASR_PLAN.md`,
`docs/PHASE_10_REPORT.md`, `docs/MULTILINGUAL_MODEL_GUIDE.md`,
`validation/phase10/README.md`, and bilingual README updates. Bump version to
`0.2.0` only via `scripts/version-sync.mjs` after validation. Do not publish or
push automatically.

