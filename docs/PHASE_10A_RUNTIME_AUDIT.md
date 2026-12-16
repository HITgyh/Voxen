# Phase 10A — NeMo-Speech.cpp v0.3.1 Runtime Compatibility Audit

> **Superseded by the manual-language refinement (v0.2.0):** Voxen now supports explicit manual recognition-language selection only. Automatic language detection was removed from the product, UI, settings, transcript metadata export and documentation. This Phase 10 document is retained as historical implementation/audit context; see [PHASE_10_MANUAL_LANGUAGE_REFINEMENT_REPORT.md](PHASE_10_MANUAL_LANGUAGE_REFINEMENT_REPORT.md) for the current product behavior.

Date: 2026-12-16
Audited runtime: NeMo-Speech.cpp **v0.3.1** (bundled by Voxen v0.1.1, unchanged)
Target model: **Nemotron 3.5 ASR Streaming 0.6B** (`nvidia/nemotron-3.5-asr-streaming-0.6b`)

## 1. Conclusion

**Compatible. No NeMo-Speech.cpp runtime upgrade or model conversion is required.**

The exact v0.3.1 release already supports every capability Phase 10 needs:

| Capability | v0.3.1 support | Evidence |
|---|---|---|
| Nemotron 3.5 ASR Streaming 0.6B | Yes — indexed as the default ASR model | `models/index.json`, `docs/asr/models.md`, `README.md` at tag `v0.3.1` |
| GGUF artifact and tokenizer | Yes — official Q8_0 GGUF, 741,548,352 bytes | `models/index.json` entry for repo revision `1c8deaecc64b91f034d73e08dd8b64625eb3395d` |
| Cache-aware streaming | Yes — 80/160/320/560/1120 ms chunks | Model card and `docs/asr/models.md` |
| Manual language selection | Yes — per-request `language_code` selects the language-ID prompt | C ABI `nemo_speech_asr_recognition_options.language_code`; `Recognizer::streaming_recognize` → `prompt_index_for_lang()` |
| Automatic language detection | Yes — model-native, no separate detector | `--language auto` / `language_code=auto`; prompt dictionary key `auto` |
| Language metadata with results | Yes — per-result language code list | `nemo_speech_asr_result_language_count` / `nemo_speech_asr_result_language_code` (C ABI v0.3.1) |
| Existing Rust FFI integration | Yes, with additive bindings | Existing struct layouts unchanged (88/72 bytes); the two language result accessors were simply not yet declared in `nemo_sys.rs` |
| CUDA inference | Yes — existing Windows x64 CUDA runtime path | Same runtime release, same `BackendConfig`/`ModelConfig` creation path; validated on the reference RTX 4060 Ti in Phase 10E |

A fundamental incompatibility was **not** found, so Phase 10B–10E proceed without a runtime migration.

## 2. Official Sources Inspected (tag `v0.3.1`, not `main`)

All files below were fetched from the immutable `v0.3.1` tag of
`NVIDIA/NeMo-Speech.cpp` (release published 2026-12-02):

- `include/nemo_speech/asr.h` (15,084 bytes)
- `docs/asr/models.md`, `docs/asr/configuration.md`, `docs/api.md`, `docs/cli.md`
- `README.md`
- `models/index.json`
- `src/asr/model.cpp`, `src/asr/runner.cpp`, `src/asr/recognizer.cpp`, `src/asr/c_api.cpp`, `src/asr/types.h`
- GitHub release metadata for `v0.3.1`

Because `huggingface.co` was not reachable directly from the audit network, the
Nemotron 3.5 model card was read from NVIDIA's ModelScope mirror
(`nv-community/nemotron-3.5-asr-streaming-0.6b`, `README.md`, 47,451 bytes). The
GGUF artifact itself was verified against the hash and size published in the
official v0.3.1 `models/index.json` (see §5).

## 3. Model Index Entry (v0.3.1)

From `models/index.json` at tag `v0.3.1`:

- Repository: `nvidia/nemotron-3.5-asr-streaming-0.6b`
- Aliases: `nemotron-3.5`, `nemotron-asr`
- Pinned revision: `1c8deaecc64b91f034d73e08dd8b64625eb3395d`
- Artifact: `nemotron-3.5-asr-streaming-0.6b.q8_0.gguf`
- Size: **741,548,352 bytes** (~707.2 MiB)
- SHA-256: **`a5c435f294eea8f88ce68dd27b8c3bfea7f777cb2fbba04fcd30eaa555f429ae`**
- License in index: `NVIDIA Open Model License (OpenMDW 1.1)`
- Index default ASR model in v0.3.1: this model (`defaults.asr`)

The existing English model remains in the same index with its current filename,
size and SHA-256, unchanged.

## 4. v0.3.1 Contract Details

### 4.1 Language selection

`nemo_speech_asr_recognition_options` (72 bytes on x86_64, layout unchanged):

```c
const char* language_code;  // prompt selection; NULL/"" = auto/default
```

Source behavior (`src/asr/recognizer.cpp`, `src/asr/model.cpp`):

- `streaming_recognize()` passes the request's `language_code` into
  `set_prompt_index(model_->prompt_index_for_lang(language_code))` when the
  model has a language-ID prompt (Nemotron 3.5 does; the English model does not).
- `prompt_index_for_lang()` performs an **exact key lookup** in the GGUF's
  `asr.rnnt.prompt_dictionary`. If the key is not found (or is empty) it falls
  back to the `auto` prompt.
- Therefore Voxen must pass the model's exact locale keys rather than arbitrary
  BCP-47 tags. Mapping chosen for Voxen's eight recognition languages:

| Voxen setting value | Model prompt key | Notes |
|---|---|---|
| `auto` | `auto` | Native model language detection |
| `en` | `en-US` (only if multilingual model is explicitly loaded) | Normal Voxen routing sends manual English to the existing English-only model, which ignores language prompts |
| `zh-CN` | `zh-CN` | Mandarin (broad-coverage tier) |
| `ja` | `ja-JP` | Japanese |
| `de` | `de-DE` | German |
| `pt` | `pt-BR` | Portuguese; `pt-PT` is also a model locale |
| `fr` | `fr-FR` | French |
| `es` | `es-ES` | Spanish |
| `ko` | `ko-KR` | Korean |

Because an unknown key silently degrades to `auto`, Voxen validates language
codes in its own settings layer and uses only tested mappings.

### 4.2 Automatic language detection and result metadata

From the v0.3.1 model card and source:

- Passing `auto` uses the model's own language-ID prompt path; there is no
  separate detector component.
- In auto mode the model emits a language tag such as `<en-US>` or `<ja-JP>`
  after the transcript. The v0.3.1 runner (`src/asr/runner.cpp`) extracts these
  tags into `detected_languages_` and strips them from the transcript text.
  Word-timing entries for the tag token are also removed, so the language code
  does not leak into transcript text or word timestamps.
- The C ABI exposes that metadata on each result/alternative via:
  - `size_t nemo_speech_asr_result_language_count(const result*, size_t alt)`
  - `const char* nemo_speech_asr_result_language_code(const result*, size_t alt, size_t i)`
- `RecognitionStream::build_result_()` copies `detected_languages()` onto every
  alternative. Interim results include language codes when word timestamps are
  requested (Voxen already requests them); final results always include them.
- There is **no detection confidence score** in the C ABI. Voxen must not invent
  one; it exposes only the code returned by the runtime (or unknown/none).
- Detected codes are locale-formatted (e.g. `en-US`, `ja-JP`). Voxen normalizes
  known variants to its recognition-language codes for display/metadata, while
  preserving unknown runtime codes verbatim.

### 4.3 Model card facts relevant to Voxen's target languages

- 40 language-locales are supported by the model. Voxen exposes the eight
  requested languages and does not surface the remaining locales in UI.
- Tiers:
  - Transcription-ready: English (en-US/en-GB), Spanish (es-US/es-ES),
    French (fr-FR/fr-CA), Portuguese (pt-BR/pt-PT), German (de-DE),
    Japanese (ja-JP), Korean (ko-KR), among others.
  - Broad-coverage: Mandarin (`zh-CN`) — production ASR but lower accuracy than
    the transcription-ready tier.
- Model emits punctuation/capitalization; Japanese/Korean/Chinese use
  character error rate (CER) in NVIDIA's FLEURS tables, other languages WER.
- Reference FLEURS numbers in the card at 160 ms chunks (model card, not Voxen
  measurements):
  - LangID prompt mode: es 4.64, pt 6.10, ko 7.70, en 8.88, de 9.21, fr 10.60,
    ja 12.90, zh 20.22 (means err %; ja/ko/zh are CER).
  - Auto-detect mode: es 4.82, pt 6.19, ko 8.18, en 9.34, de 9.37, fr 10.60,
    ja 13.85, zh 21.07.
  These are NVIDIA's published FLEURS figures, **not** Voxen validation results;
  Voxen reports its own measurements in `validation/phase10/README.md`.

### 4.4 Existing Rust FFI delta

`src-tauri/src/asr/nemo_sys.rs` targets v0.3.1 and already pins the correct
struct layouts (`RecognizerConfig` = 88 bytes, `RecognitionOptions` = 72 bytes).
It already binds `RecognitionOptions::language_code` but did not bind the two
result-language accessors. Phase 10B adds only these two function symbols and a
`language_codes: Vec<String>` field on the Rust-side `NemoResult`; no C struct
changes, no runtime upgrade, and existing English behavior (null language code)
is preserved.

The bundled `nemo_speech_asr_c.dll` (hash
`6b3d1fc6660149d68d0e0bdda81a6401a25e9298e58128f8513c392040b18d62`) was
probed with `LoadLibraryExW` + `GetProcAddress`: it exports both
`nemo_speech_asr_result_language_count` and
`nemo_speech_asr_result_language_code` (alongside version and options-default
symbols).

### 4.5 CUDA / CPU

- The model is a cache-aware streaming FastConformer-RNNT and uses the same
  `nemo_speech_asr_create` path (`BackendConfig.gpu` / `ModelConfig.path`) as
  the existing English model. No new backend code path is needed.
- The v0.3.1 CUDA runtime already bundled in Voxen supports the model; Phase
  10E validates CUDA loading/inference on the reference RTX 4060 Ti and probes
  CPU fallback with the same model. Results are recorded in
  `validation/phase10/README.md`.

## 5. Artifact Verification

Downloaded via HF mirror pinned to the official revision:

`https://hf-mirror.com/nvidia/nemotron-3.5-asr-streaming-0.6b/resolve/1c8deaecc64b91f034d73e08dd8b64625eb3395d/nemotron-3.5-asr-streaming-0.6b.q8_0.gguf`

Verified locally:

- Size: `741548352` bytes (matches `models/index.json`)
- SHA-256: `a5c435f294eea8f88ce68dd27b8c3bfea7f777cb2fbba04fcd30eaa555f429ae`
  (matches `models/index.json`)

The ModelScope `nv-community/nemotron-3.5-asr-streaming-0.6b` repository hosts
the `.nemo` checkpoint and model card but **not** the Q8_0 GGUF; Model Manager
therefore lists the official Hugging Face URL and the HF mirror URL (pinned to
the same revision) as download sources, not a ModelScope GGUF URL.

## 6. Risks and Constraints Carried into Implementation

1. Prompt keys must match the GGUF dictionary exactly; Voxen maps settings
   values to tested locale keys and passes `auto` only for Auto Detect.
2. Runtime returns no detection confidence; Voxen displays only returned codes
   or an unknown/not-detected state.
3. Detection is per streaming result; Voxen locks the first non-empty detected
   code for the session (stable session-level metadata) and never overrides a
   manual selection.
4. The existing English model stays registered, downloadable and routed for
   manual English; Nemotron 3.5 is used for Auto Detect and all non-English
   manual selections.
5. Model weights are not bundled; the multilingual model requires explicit
   license acceptance and a separate ~707 MiB download.
6. `zh-CN` is broad-coverage (lower benchmark accuracy than transcription-ready
   locales) and must be described honestly in docs/UI.

## 7. Decision

Proceed with Phase 10B–10E on NeMo-Speech.cpp **v0.3.1** unchanged. The only
runtime-interface change is the additive Rust binding for the two result
language accessors plus passing the validated `language_code` per stream.

**Post-implementation validation confirmation (Phase 10E):** the unchanged
v0.3.1 runtime loaded Nemotron 3.5 on CUDA and CPU on the reference RTX 4060 Ti
machine, returned result language codes when the model emitted language tags
(8/24 FLEURS dev clips; all returned tags matched the expected language), and
transcribed all eight target languages. Missing tags were exposed as
unknown/not detected rather than fabricated. Full results/limitations:
`validation/phase10/README.md`. This confirms compatibility without runtime
migration; the partial tag-emission behavior is recorded as a model/runtime
limitation.

