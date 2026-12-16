# Phase 10 — Manual Multilingual ASR Validation

Date: 2026-12-16
Voxen version under test: v0.2.0 (manual recognition-language refinement; not published)
Runtime: NeMo-Speech.cpp v0.3.1 (unchanged), `nemo-speech-asr 0.3.1`
Recognition modes tested: **manual selection only** (no automatic language detection)

Models:
- English: Nemotron Speech Streaming EN 0.6B Q8_0
  (`nemotron-speech-streaming-en-0.6b.q8_0.gguf`, 699,872,960 bytes)
- Simplified Chinese, Japanese, German, Portuguese, French, Spanish, Korean:
  Nemotron 3.5 ASR Streaming 0.6B Q8_0
  (`nemotron-3.5-asr-streaming-0.6b.q8_0.gguf`, 741,548,352 bytes, SHA-256
  `a5c435f294eea8f88ce68dd27b8c3bfea7f777cb2fbba04fcd30eaa555f429ae`)

Reference machine:
- Windows 11 build 10.0.26300 x64
- Intel Core i5-13400F (10C/16T), 32 GB RAM
- NVIDIA GeForce RTX 4060 Ti 8 GB (compute 8.9), driver 616.92 / CUDA UMD 13.4

## 1. Test recordings and references

Public dataset: **Google FLEURS** (`google/fleurs`), `dev` split, downloaded
through the Hugging Face mirror (`hf-mirror.com`) at `main` on 2026-12-16. Each
language uses three distinct transcriptions selected from the language's
`dev.tsv`; the corresponding float32 16 kHz mono WAV clips were extracted from
`data/<locale>/audio/dev.tar.gz`.

- References are FLEURS public human-provided transcriptions. They were **not
  manually re-listened/re-verified by Voxen**; only the text normalization
  described below was applied before scoring.
- No audio clips, model weights or report JSON are committed to Git (see
  `.gitignore`); only this procedure and summarized results are recorded.

| Voxen code | FLEURS locale | Selected FLEURS file IDs (`.wav` in archive `dev/`) |
|---|---|---|
| `en` | `en_us` | `15158676295442294624`, `16131823300806444840`, `4175831345558885921` |
| `zh-CN` | `cmn_hans_cn` | `15119654797764315030`, `6229499241916815991`, `6873735086472854552` |
| `ja` | `ja_jp` | `11946010384058816161`, `10411584430488337925`, `3032699500128816119` |
| `de` | `de_de` | `2451196745503996684`, `7146016300570749740`, `13898887876143205589` |
| `pt` | `pt_br` | `7377029495898915434`, `11868703931408793172`, `14884580071509395321` |
| `fr` | `fr_fr` | `14203199903136889342`, `580324696948961796`, `9932118623900859329` |
| `es` | `es_419` | `809628312584936889`, `9132359738133842351`, `12309249212943067327` |
| `ko` | `ko_kr` | `4623500911663812220`, `7368932782625977247`, `14612788104958866255` |

Total audio: 24 clips / 257.1 s per pass.

## 2. Method and commands

Implemented ignored integration test:
`asr::worker::tests::manual_multilingual_real_audio_matrix` in
`src-tauri/src/asr/worker.rs`.

It loads the production `AsrManager`/single worker, runs each WAV through the
real `start_wav` path with an explicit manual `recognition_language`, records
emitted transcript events and real `AsrMetrics`, then persists final events to a
temporary SQLite v4 database and verifies SQLite history plus TXT/SRT/VTT/JSON
exports (Unicode text, `recognitionLanguage`, `modelId`, word timings; JSON/TXT
must not contain detected-language metadata). It asserts that every case
produces final text, that `sessions.detected_language` remains NULL for new
sessions, and that history/export verification passes.

Manifest: 24 manual cases (3 clips per language), `recognition_language` set to
each manual code; routed models: `en` → English model, the other seven →
Nemotron 3.5. Real-time paced (`realtime_paced=true`). The pass starts with the
three English cases (loads EN model), then switches once through the same
worker to Nemotron 3.5 for Chinese and reuses that engine for the remaining
languages.

Example command shape (environment variables are local paths, not committed):

```powershell
$env:VOXEN_NEMO_RUNTIME_DIR = "D:\app\Voxen\nemo-speech"
$env:VOXEN_PHASE10_MODEL = "<local>\nemotron-3.5-asr-streaming-0.6b.q8_0.gguf"
$env:VOXEN_PHASE10_EN_MODEL = "<local>\nemotron-speech-streaming-en-0.6b.q8_0.gguf"
$env:VOXEN_PHASE10_MANIFEST = "<local>\manifest_manual.json"
$env:VOXEN_PHASE10_REPORT_OUT = "<local>\report_manual.json"
cargo test --manifest-path src-tauri/Cargo.toml manual_multilingual_real_audio_matrix -- --ignored --nocapture
```

Scoring script normalization (local, not committed):
- NFKC, lowercase, punctuation/symbols converted to spaces, combining marks kept.
- WER for `en`, `de`, `pt`, `fr`, `es`: edit distance over whitespace-delimited
  words; corpus error rate = total errors / total reference words.
- CER for `zh-CN`, `ja`, `ko`: whitespace removed; edit distance over Unicode
  code points; corpus error rate = total errors / total reference characters.
- These are small 3-clip-per-language FLEURS dev samples for integration
  verification, **not** a replacement for full FLEURS benchmark evaluation.

Validation test runs used the debug `cargo test` build with the production
native NeMo-Speech.cpp v0.3.1 release DLLs. Native inference runs in the
prebuilt DLL, but Rust-side work in the debug test harness (notably full-file
SHA-256 verification on model load) is slower than a release app build. All 24
cases had zero runtime errors.

## 3. Results — manual selection, CUDA, real-time paced

| Language | Route model | Metric | Corpus error rate | Avg RTF | P95 RTF | Avg compute-first-text ms | Avg stream-start→first-text ms | Avg finalization ms | Avg partials/final | Peak RSS MB | Peak total GPU MB |
|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| English (`en`) | EN 0.6B | WER | 1.41% (1/71) | 0.1157 | 0.1760 | 463.3 | 1132.7 | 32.0 | 27.0 | 573.4 | 7486 |
| Simplified Chinese (`zh-CN`) | Nemotron 3.5 | CER | 11.83% (11/93) | 0.1550 | 0.2805 | 545.7 | 2578.0 | 32.3 | 29.0 | 603.3 | 7352 |
| Japanese (`ja`) | Nemotron 3.5 | CER | 20.16% (26/129) | 0.1290 | 0.1753 | 341.0 | 3432.7 | 55.0 | 32.3 | 603.7 | 7382 |
| German (`de`) | Nemotron 3.5 | WER | 6.98% (3/43) | 0.1195 | 0.1266 | 371.3 | 2527.3 | 42.3 | 22.3 | 602.7 | 7428 |
| Portuguese (`pt`) | Nemotron 3.5 | WER | 1.47% (1/68) | 0.1506 | 0.2162 | 247.3 | 1833.3 | 48.7 | 36.3 | 602.7 | 7397 |
| French (`fr`) | Nemotron 3.5 | WER | 5.00% (3/60) | 0.1074 | 0.1386 | 296.7 | 1992.3 | 22.3 | 31.7 | 602.7 | 7393 |
| Spanish (`es`) | Nemotron 3.5 | WER | 0.00% (0/52) | 0.1159 | 0.1466 | 256.0 | 1935.3 | 32.3 | 26.0 | 603.7 | 7328 |
| Korean (`ko`) | Nemotron 3.5 | CER | 19.08% (33/173) | 0.1088 | 0.1128 | 262.7 | 1933.3 | 39.0 | 41.0 | 606.5 | 7372 |

Overall manual pass (24 clips, 257.14 s audio, 0 runtime errors):
- Compute RTF: average **0.1252**, P95 **0.2162**, max **0.2805** (all < 1.0;
  sustained real-time compute on the reference GPU).
- Finalization latency: average **38.0 ms**, P95 **74 ms**.
- Compute-only first-text latency: average **348.0 ms**. Wall first-text latency
  measured from WAV stream start (including each clip's leading silence under
  real-time pacing): average **2170.6 ms**, P95 **5138 ms**.
- Partial revisions: average **30.71 partials per final**, max **49 partial
  events** in one clip.
- Process RSS: peak **606.5 MB**.
- Transcript events / persistence / export: 24/24 cases produced final text and
  word-timing entries (355 word entries total; CJK entries follow the runtime's
  character-level granularity); all 24 passed SQLite v4 persistence and
  TXT/SRT/VTT/JSON export checks. No `detected_language` value was populated;
  JSON/TXT exports contained no detected-language field/line; reports excluded
  the removed `detected_language` field.
- Model load/switch (`AsrMetrics`/status):
  - English model first load: runtime load 2,357 ms, model SHA-256 verify
    16,188 ms, native recognizer/model create 233 ms, status total load
    18,784 ms.
  - Switch to Nemotron 3.5: runtime already cached (0 ms), SHA-256 verify
    18,545 ms, native create 61 ms, status total 18,616 ms. Subsequent
    multilingual cases reused the loaded engine (no reload/duplicate worker).
  - Verification time above is debug-harness SHA-256; native model create is the
    runtime load component. Release-build verification will differ and is not
    claimed as a release benchmark.

Reference notes:
- Corpus error rates use only 3 clips per language (43–173 reference units)
  with the normalization above. They are small-sample integration checks, not a
  statistically robust WER/CER benchmark and not manually re-listened.
- Errors reflect real output (e.g. Japanese proper nouns/digits, Chinese
  homophone/proper-noun substitutions, Korean transcription variants). Raw
  transcripts were preserved in JSON reports; no text was corrected for scoring
  beyond normalization.
- GPU total values are `nvidia-smi` total used memory (the metric stored in
  `AsrMetrics.gpuMemoryUsedMb`), which includes desktop/background GPU usage on
  the shared reference machine; see the baseline/headroom section below.

## 4. GPU memory baseline and headroom

`AsrMetrics.gpuMemoryUsedMb` reports `nvidia-smi` **total** memory used on the
GPU, which includes desktop/background applications. On the reference machine
with the validation desktop running:

- **Baseline with no Voxen GPU process** measured after the run: ~6.27 GiB used
  of 8 GiB (~1.68 GiB free). Earlier checks on the same machine ranged around
  ~6.3–6.5 GiB baseline depending on open GPU-using desktop apps; Phase 9 had
  recorded a lower ~1.0 GiB baseline when fewer GPU apps were running. Baseline
  is environment-dependent.
- **During manual Nemotron 3.5 CUDA inference:** 7.3–7.5 GiB total used (peak
  7,486 MiB); with the ~6.27–6.48 GiB desktop baseline, observed Voxen
  incremental usage was roughly 1.0–1.2 GiB, leaving ~0.7 GiB free in that
  environment.

Conclusion: 8 GB VRAM completed all validation without CUDA OOM, but headroom
depends on other GPU applications; with a heavy desktop GPU baseline 8 GB can
become tight, and a clean/low-background system has more headroom. GPUs with
<8 GB VRAM were NOT TESTED; the minimum VRAM for Nemotron 3.5 is not
established. No claim is made that the model itself requires 7+ GB.

## 5. No automatic detection verification

- The validation test sends only explicit manual language values; there is no
  `auto` case and no automatic-detection prompt.
- Language-setting unit tests assert the supported values are exactly the eight
  manual values, legacy/unknown values (including `auto`) fall back to English,
  and `runtime_language_prompt` never returns `auto` (including defensive
  fallback).
- SQLite/export assertions verify new sessions leave `detected_language` NULL
  and do not emit detected-language metadata.
- Frontend script tests verify the UI locales and recognition-language selector
  components contain no automatic-detection option, detection status or
  detected-language labels; TypeScript typecheck/build pass.
- The historical Phase 10 automatic-detection runtime probe results are superseded and
  removed from active product validation; the underlying C ABI result-language
  accessors are no longer used by Voxen.

## 6. Explicitly NOT TESTED

- Automatic language detection (removed from product by decision).
- Mixed-language per-sentence switching (not a product feature).
- Live WASAPI process-loopback capture per language (this validation used the
  offline WAV test harness through the same ASR worker/transcript/SQLite/export
  code; Phase 9 live WASAPI English/Edge tests remain the live-capture evidence).
- Full FLEURS benchmark splits (only 3 dev clips/language), and manual
  re-listening of references.
- GPUs other than RTX 4060 Ti 8 GB, GPUs with <8 GB VRAM, low-RAM/low-core
  systems, Windows 10, clean VM, 60-minute multilingual soak.
- Release-profile SHA-256/model-load timings (validation test used debug test
  build; native inference DLL is release-built).
- CPU-only full matrix for this refinement (CPU fallback remains available from
  the earlier probe; it is not a release requirement).
