# Voxen Multilingual Model Guide

Version: Voxen v0.2.0 (Windows x64; manual recognition-language selection)
Runtime: NeMo-Speech.cpp **v0.3.1** (unchanged)
Recognition languages: English, Simplified Chinese, Japanese, German, Portuguese,
French, Spanish, Korean — **manual selection only**

Voxen transcribes speech in the manually selected language and does **not**
perform automatic language detection. It does not use cloud ASR, a general-purpose LLM,
online translation, diarization, or automatic video playback control. Optional local
translation to Simplified Chinese is independent of ASR, disabled by default, and
documented below and in [releases/v0.3.0.md](releases/v0.3.0.md).

## 1. Models

| Model | Registry ID | Shipped weights | Size | Used for | License |
|---|---|---|---|---|---|
| Nemotron Speech Streaming EN 0.6B | `nemotron-streaming-en-0.6b-q8_0` | No — downloaded by user | 699,872,960 bytes (~667 MiB) | English (default) | NVIDIA Open Model License |
| Nemotron 3.5 ASR Streaming 0.6B | `nemotron-3.5-asr-streaming-0.6b-q8_0` | No — downloaded by user | 741,548,352 bytes (~707 MiB) | Simplified Chinese, Japanese, German, Portuguese, French, Spanish, Korean | NVIDIA Open Model License (OpenMDW 1.1) |
| Parakeet TDT 0.6B v3 | `parakeet-tdt-0.6b-v3-q8_0` | No | 713,975,456 bytes | Registered for metadata/download only; inference not implemented in this build | CC-BY-4.0 |

Both supported models run on the NeMo-Speech.cpp v0.3.1 runtime already bundled
with Voxen. No runtime upgrade or model conversion is required.

### Nemotron 3.5 artifact

- Upstream repository: `nvidia/nemotron-3.5-asr-streaming-0.6b`
- Pinned revision: `1c8deaecc64b91f034d73e08dd8b64625eb3395d`
- File: `nemotron-3.5-asr-streaming-0.6b.q8_0.gguf`
- Size: 741,548,352 bytes
- SHA-256: `a5c435f294eea8f88ce68dd27b8c3bfea7f777cb2fbba04fcd30eaa555f429ae`
- Voxen Model Manager sources: the pinned Hugging Face URL and the pinned
  Hugging Face mirror (`hf-mirror.com`). ModelScope hosts the `.nemo`
  checkpoint but not this Q8_0 GGUF, so it is not listed as a GGUF source.

Weights are never bundled in the installer and are never downloaded
automatically. You must explicitly accept the model's license in Model Manager
before downloading.

English-only users do **not** need to download the multilingual model.

### Optional OPUS-MT translation models

The optional local translation feature uses six Apache-2.0 Helsinki-NLP OPUS-MT models,
converted to CTranslate2 INT8 and registered separately in the same Model Manager
(downloaded individually, verified per file with SHA-256, never bundled):

| Model ID | Route / use |
|---|---|
| `opus-mt-en-zh` | English → Simplified Chinese; shared stage 2 for all pivot routes |
| `opus-mt-de-ZH` | German → Simplified Chinese |
| `opus-tatoeba-es-zh` | Spanish → Simplified Chinese |
| `opus-mt-ja-en` | Japanese → English stage 1 |
| `opus-mt-ROMANCE-en` | Portuguese → English stage 1 |
| `opus-mt-fr-en` | French → English stage 1 |

Korean translation is not available. Simplified Chinese source text bypasses translation
without loading a model. Models are stored under `%LOCALAPPDATA%\VoxenTranslationModels`
(or `VOXEN_TRANSLATION_MODELS_DIR` in development) and existing verified files are never
overwritten.

## 2. Recognition language and model routing

Recognition language is a manually selected setting, separate from the
interface language (`en-US` / `zh-CN`). Setting the UI to Chinese does not change
the language Voxen listens for, and changing the recognition language does not
translate or rewrite transcript text; optional local translation is a separate
off-by-default setting.

| Recognition language setting | UI example (en-US / zh-CN) | Runtime prompt | Routed model |
|---|---|---|---|
| `en` (default) | English / 英语 | `en-US` (multilingual model only; English model receives none) | Nemotron Speech Streaming EN 0.6B |
| `zh-CN` | 简体中文 / 简体中文 | `zh-CN` | Nemotron 3.5 ASR Streaming 0.6B |
| `ja` | 日本語 / 日语 | `ja-JP` | Nemotron 3.5 ASR Streaming 0.6B |
| `de` | Deutsch / 德语 | `de-DE` | Nemotron 3.5 ASR Streaming 0.6B |
| `pt` | Português / 葡萄牙语 | `pt-BR` | Nemotron 3.5 ASR Streaming 0.6B |
| `fr` | Français / 法语 | `fr-FR` | Nemotron 3.5 ASR Streaming 0.6B |
| `es` | Español / 西班牙语 | `es-ES` | Nemotron 3.5 ASR Streaming 0.6B |
| `ko` | 한국어 / 韩语 | `ko-KR` | Nemotron 3.5 ASR Streaming 0.6B |

The default is English. English keeps using the original English-only model;
the other seven languages use Nemotron 3.5 with the exact locale prompt above.
Unknown, missing, or legacy values (including the removed `auto` value) safely
fall back to English. Voxen never sends the runtime's automatic-detection
prompt.

### Selection and switching rules

- The recognition-language selector is available in **Live Transcript** (header),
  **Quick Panel** (footer) and **Settings → Recognition**. All use the same
  authoritative persisted setting.
- English is selected by default. The selection is persisted immediately and
  applies to the next transcription session.
- While transcription is active, the selector is disabled and the backend
  rejects recognition-language changes with `language_change_while_capturing`.
  The current session keeps its language/model and its transcript is preserved.
  Stop listening first, then change the language.
- Model loading/switching goes through the single existing ASR worker and
  manager. If the routed model is already loaded on a compatible backend it is
  reused without reloading; otherwise the loaded recognizer is replaced safely
  while idle. There are no duplicate workers or model instances.
- If the required model is missing or its license is not accepted, Voxen shows a
  localized message and an Open Model Manager action. It never silently falls
  back to English or another language.

## 3. No automatic language detection

Automatic language detection is not a Voxen feature:

- There is no automatic language-detection option in Live Transcript, Quick Panel, Settings, or
  anywhere else.
- Voxen always passes an explicit manual language prompt (or the English-only
  model's default) to the runtime; it never requests automatic detection.
- Voxen does not display detected/unknown-language status and does not populate
  or export detected-language metadata for new sessions.
- If you are unsure which language is spoken, choose it manually; ASR output
  remains in the spoken language. Optional local translation is off by default.

## 4. Downloading and managing models

1. Open **Settings → Models (Model Manager)**.
2. Find the required model: **Nemotron Speech Streaming EN 0.6B** for English, or
   **Nemotron 3.5 ASR Streaming 0.6B** for the other seven languages (languages,
   size ~707 MiB, SHA-256, runtime compatibility, and license are shown on the
   card).
3. Click **View license** / **Accept license** to accept the model's license.
4. Click **Download**. Progress, speed, and source are shown; **Cancel** stops
   and removes the partial file. A failed/cancelled download can be retried.
5. After completion Voxen verifies the exact size and SHA-256 before atomically
   installing the file into the local model directory.
6. Use **Verify SHA-256** to re-check an installed file, **Load model** to
   preload it, **Unload** to release it, or **Remove…** to delete it. A loaded
   model, an active download, or an active capture session protects the file
   from removal.

The **Active** pill marks the model routed by the current recognition language;
**Loaded** marks the model currently in the ASR engine. The multilingual model
is downloaded only when the user chooses to use one of the seven non-English
languages.

## 5. Transcript and export metadata

Each new session stores:

- `model_id`: the model actually used (`nemotron-streaming-en-0.6b-q8_0` or
  `nemotron-3.5-asr-streaming-0.6b-q8_0`)
- `recognition_language` (`recognitionLanguage` in JSON): the manually selected
  language (`en`, `zh-CN`, `ja`, `de`, `pt`, `fr`, `es`, or `ko`)

The SQLite schema is v5: Phase 10 added the manual recognition-language columns
(Phase 10 validation ran on schema v4), and Phase T2 adds an additive nullable
`translated_text` column on `transcript_segments` keyed to the existing segment
id. The legacy nullable `detected_language` database column is preserved for
backward compatibility with historical rows, but Voxen no longer populates it for
new sessions, does not display it, and does not export it. Existing historical
sessions remain intact and readable. TXT exports include a `Recognition language`
metadata line; JSON exports include `recognitionLanguage` and `modelId` under
`session`; SRT/VTT remain Unicode-safe. When optional translation is disabled,
exports are unchanged and contain no translation fields; when enabled, translated
text is added without replacing original text.

## 6. Quality and performance

### NVIDIA published reference numbers (model card, FLEURS, 160 ms chunks)

These are **NVIDIA's** published figures from the Nemotron 3.5 model card for
explicit language-ID prompting, not Voxen measurements. Percent error;
Japanese/Korean/Mandarin are CER, others WER.

| Language | Language-ID prompt error rate |
|---|---:|
| Spanish | 4.64 |
| Portuguese | 6.10 |
| Korean (CER) | 7.70 |
| English | 8.88 |
| German | 9.21 |
| French | 10.60 |
| Japanese (CER) | 12.90 |
| Simplified Chinese (CER) | 20.22 |

NVIDIA tiers Simplified Chinese (`zh-CN`) as **broad-coverage** rather than
transcription-ready; expect lower accuracy than the other seven exposed
languages. English uses the dedicated English model, which is NVIDIA's
recommendation for English-only use.

### Voxen validation on the reference machine

Voxen's own measurements use FLEURS `dev` recordings (three per language;
public dataset human transcripts, not manually re-verified by Voxen), 16 kHz
mono, manual language selection, on the reference i5-13400F / RTX 4060 Ti 8 GB
/ 32 GB / Windows 11 machine with real-time pacing. Full per-language
WER/CER, latency, RTF, partial-event, memory, word-timestamp, history/export
and CPU probe results are recorded in
[`validation/phase10/README.md`](../validation/phase10/README.md). No scores are
fabricated; if a mode/language was not measured it is marked NOT TESTED.

Voxen measured manual-only results on the reference machine (CUDA, real-time
paced, 3 FLEURS `dev` clips per language, public human references not manually
re-verified; full latency/RTF/memory details in the validation report):

| Language | Metric | Error rate | Avg RTF | P95 RTF |
|---|---|---:|---:|---:|
| English (EN 0.6B) | WER | 1.41% | 0.1157 | 0.1760 |
| Simplified Chinese (Nemotron 3.5) | CER | 11.83% | 0.1550 | 0.2805 |
| Japanese (Nemotron 3.5) | CER | 20.16% | 0.1290 | 0.1753 |
| German (Nemotron 3.5) | WER | 6.98% | 0.1195 | 0.1266 |
| Portuguese (Nemotron 3.5) | WER | 1.47% | 0.1506 | 0.2162 |
| French (Nemotron 3.5) | WER | 5.00% | 0.1074 | 0.1386 |
| Spanish (Nemotron 3.5) | WER | 0.00% | 0.1159 | 0.1466 |
| Korean (Nemotron 3.5) | CER | 19.08% | 0.1088 | 0.1128 |

Across the 24-clip manual pass: compute RTF average 0.1252 / P95 0.2162 / max
0.2805 (all < 1.0), finalization average 38.0 ms / P95 74 ms, process RSS peak
606.5 MB, native model create 61–233 ms after runtime load (debug-harness SHA-256
verification 16.2–18.5 s). All 24 cases passed SQLite v4 persistence and
TXT/SRT/VTT/JSON export checks with word timings; no detected-language metadata
was populated or exported. These are small-sample integration checks, not a
substitute for NVIDIA's full FLEURS tables; some outputs contain real
recognition errors on names/rare words.

## 7. Limitations

- Optional local translation is CPU INT8 only, supports the six routes listed above
  plus Chinese passthrough, and does not support Korean; see
  [releases/v0.3.0.md](releases/v0.3.0.md).
- Manual language selection only; there is no automatic language detection.
- Voxen exposes eight languages from the model's 40-locale tokenizer support.
- Simplified Chinese is broad-coverage quality (lower benchmark accuracy).
- CPU inference works on the reference machine but is slower than CUDA and is
  not a release requirement.
- **VRAM / desktop baseline:** during Nemotron 3.5 CUDA inference on the
  reference RTX 4060 Ti 8 GB, total `nvidia-smi` GPU memory used included
  desktop/background usage and varied with what other GPU apps were running.
  The 8 GB reference card completed validation without CUDA OOM; GPUs with
  <8 GB VRAM were **NOT TESTED**, and minimum VRAM for the multilingual model is
  not established. Close GPU-heavy background apps if CUDA allocation fails on
  an 8 GB card.
- All GPUs other than the RTX 4060 Ti 8 GB reference (and other hardware not
  listed in the validation report) remain unverified.
