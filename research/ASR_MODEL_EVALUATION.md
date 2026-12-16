# Voxen — ASR Model Evaluation & Technical Research Report

**Product:** Voxen — *Listen locally. Transcribe instantly.*
**Research date:** 2026-12-15
**Scope:** Local-first real-time English ASR for Windows 11 (RTX 4060 8 GB) and macOS 15+ (Apple Silicon, 16 GB unified memory)
**Deliverables in this directory:** this report · [`architecture/ASR_ENGINE_DESIGN.md`](architecture/ASR_ENGINE_DESIGN.md) · [`architecture/COMPATIBILITY_MATRIX.md`](architecture/COMPATIBILITY_MATRIX.md) · [`benchmark/`](benchmark/README.md)

> **Evidence rule used throughout:** numbers marked **Measured** were produced by the reproducible scripts in `benchmark/` on the machine recorded below. Numbers marked **Published** come from official model cards/papers. Numbers marked **Third-party** come from cited community benchmarks and are not Voxen measurements. No measurement on macOS, on a base Apple Silicon 16 GB machine, or on a non-Ti RTX 4060 was possible; those are explicitly marked **NOT TESTED**.

---

## Executive summary

1. **Voxen should be built around native streaming ASR, not around simulated streaming of Whisper.**
   The best measured balance for live English captions is **NVIDIA NeMo-Speech.cpp (CUDA) + Nemotron Speech Streaming EN 0.6B Q8_0** on Windows. On an RTX 4060 Ti 8 GB it achieved **2.63 % WER** on 200 LibriSpeech test-clean utterances and **10.19 % WER** on the full 115-minute Earnings22-Cleaned-AA set (Whisper normalizer), with **TTFT P50 0.887 s / P90 1.143 s**, **inference lag P50 0.076 s**, **finalization P50 1.038 s / P90 1.052 s**, **626 MB peak RSS**, and **0 late audio chunks** in a real-time WebSocket test. A 34.5-minute continuous stream ran at **RTF 0.0269 (37× real time)** with no crash and bounded memory.
2. **Parakeet TDT 0.6B is the strongest accuracy/latency companion.** Parakeet TDT 0.6B v3 Q8_0 via NeMo-Speech.cpp reached **1.93 % WER** on LibriSpeech and **7.15 % WER** on Earnings22 when segmented into ≤25 s silence-aware VAD chunks, at **RTF 0.0027 (370× real time)** on the GPU. The same model exported to **sherpa-onnx int8 ONNX** ran on CPU (6 threads) at **1.88 % WER** and **RTF 0.0628 (15.9× real time)**, making it the most practical cross-platform fallback and the current best macOS baseline.
3. **Whisper large-v3-turbo is accurate but is the wrong default for live captions.** faster-whisper FP16 CUDA achieved **1.88 % WER on LibriSpeech** and **8.01 % WER on Earnings22**, the best measured Earnings22 score, at RTF 0.0427. But Whisper is offline-only: real-time use requires rolling-window/LocalAgreement simulation with repeated inference (≈5–15× compute), complex reconciliation, higher latency, and a poor fit for base Apple Silicon where offline turbo is only ~10× real time. Keep it as an optional accuracy/export engine, not the live default.
4. **Qwen3-ASR is accurate but not suitable as the initial desktop engine.** Published accuracy is excellent (1.63/3.38 % LibriSpeech clean/other for 1.7B; 2.11/4.55 % for 0.6B) and it is Apache-2.0. Measured here on 50 LibriSpeech utterances (0.6B, Transformers bf16, RTX 4060 Ti): **2.26 % WER** at **RTF 0.1202 (8.3×)**, **2.72 GB RSS** and **3,788 MB GPU total** — accurate but far slower and heavier than Nemotron/Parakeet, and official streaming still requires the Linux/CUDA-first **vLLM** backend (none in this desktop stack). 1.7B and streaming were NOT TESTED. Revisit if a lightweight cross-platform runtime/ONNX export matures.
5. **Zipformer streaming is fast and tiny but not accuracy-competitive.** Zipformer Kroko (65.7 M, int8 ONNX, 70–72 MB) ran natively on CPU at RTF 0.026 with **4.41 % WER** on LibriSpeech and **15.33 %** on Earnings22, and outputs no punctuation/capitalization; it also carries a **CC-BY-SA** weight license. Use only as an ultra-light fallback or low-end mode, never as the default for an accuracy-first product.
6. **A critical long-audio reliability finding:** Parakeet TDT 0.6B v3 via NeMo-Speech.cpp silently truncated the tails of long chunks on the 8 GB GPU (e.g., last word at 219.5 s of a 300 s chunk; whole 14–22 min files lost up to 32 % of words). Fixed 300 s/60 s chunks gave 15.15 %/10.69 % WER; **≤25 s VAD-segmented chunks gave 7.15 %**. Voxen must always segment offline models at silences; never send long files directly to Parakeet-class offline models.
7. **Recommended cross-platform architecture:** a Rust core with a pluggable `AsrEngine` trait, **NeMo-Speech.cpp C ABI** as the primary native runtime, **Nemotron Streaming EN 0.6B Q8_0** as the primary model on Windows CUDA and (after Apple Silicon validation) macOS Metal, **sherpa-onnx + Parakeet TDT 0.6B v3 int8** as the verified portable fallback/accuracy mode, and an honest adapter layer that never calls simulated streaming “native.” The same engine/model is preferred on both platforms; only the backend (CUDA vs Metal) changes.

### Measured headline (RTX 4060 Ti 8 GB · Windows 11 · 2026-12-15)

| Configuration | LibriSpeech 200 WER | Earnings22 WER | RTF (×RT) | Peak RSS | Peak GPU (total) |
|---|---:|---:|---:|---:|---:|
| Nemotron Streaming EN 0.6B Q8_0 · NeMo-Speech.cpp CUDA (160 ms native) | 2.63 % | 10.19 % | 0.0407 (24.6×) / 0.0269 continuous | 690 MB | 2,452 MB |
| Parakeet TDT 0.6B v3 Q8_0 · NeMo-Speech.cpp CUDA offline, VAD ≤25 s | 1.93 % | **7.15 %** | **0.0027 (370×)** | 1,058 MB | 2,665 MB |
| Parakeet TDT 0.6B v3 int8 · sherpa-onnx CPU (6 threads) | **1.88 %** | not run | 0.0628 (15.9×) | 1,221 MB | CPU only |
| Whisper large-v3-turbo FP16 · faster-whisper CUDA | 1.88 % | **8.01 %** | 0.0427 (23.4×) | 2,200 MB | 3,660 MB |
| Whisper large-v3-turbo INT8 · faster-whisper CUDA | 2.00 % | not run | 0.0397 (25.2×) | 2,209 MB | 2,657 MB |
| Whisper small.en FP16 · faster-whisper CUDA | 3.10 % | not run | 0.0328 (30.5×) | 1,196 MB | 2,084 MB |
| Zipformer Kroko 65.7 M · sherpa-onnx CPU native streaming | 4.41 % | 15.33 % | 0.0257 (38.9×) | 211 MB | CPU only |
| Qwen3-ASR 0.6B · qwen-asr Transformers bf16 CUDA (50 LS utts) | 2.26 % (50-utt subset) | not run | 0.1202 (8.3×) | 2,721 MB | 3,788 MB |

(WER uses the official Whisper English normalizer. GPU “total” includes the ~1.3 GB Windows desktop baseline. All native macOS and exact-RTX-4060 figures are NOT TESTED — see §13.)

---

## 1. Candidate model overview

### 1.1 Required candidates

| Model | Architecture | Params | Languages | Streaming | Quantization support | Model size | License (weights) | Maintenance / status |
|---|---|---:|---|---|---|---|---|---|
| **Whisper large-v3-turbo** | Encoder–decoder Transformer on 128-bin log-Mel; 32-layer encoder, **4-layer decoder** (pruned from large-v3's 32), 30 s windows | ~809 M | 99 languages (multilingual; English included) | None native; simulated via rolling window/LocalAgreement | CT2 FP16/INT8; GGML Q4/Q5/Q6/Q8/F16; Core ML palettized | CT2 `model.bin` 1,618 MB (FP16); GGML Q5 ~0.6 GB (not verified here) | MIT (code + weights) | Active (OpenAI repo; whisper.cpp/faster-whisper/WhisperKit actively maintained) |
| **Whisper small.en** | Same encoder–decoder family, 80-bin log-Mel; English-only checkpoint | ~244 M | English | None native; simulated | Same as above | CT2 `model.bin` 484 MB | MIT upstream (HF card metadata says Apache-2.0 — permissive discrepancy) | Active (older generation) |
| **NVIDIA Parakeet TDT 0.6B v3** | FastConformer encoder + Token-and-Duration Transducer (TDT) decoder | ~600 M | 25 European languages (incl. English; auto language ID) | None (offline); simulated via VAD segmentation | NeMo FP32/BF16; ONNX int8/fp32; **GGUF Q8_0** | GGUF Q8_0 714 MB; ONNX int8 642 MB extracted | **CC-BY-4.0** | Released 2025-08-14; active; NeMo-Speech.cpp & sherpa-onnx support |
| **NVIDIA Parakeet TDT 1.1B** | XXL FastConformer + TDT; lower-case output, no PnC | ~1.1 B | English | None | NeMo FP32/BF16 (no lightweight runtime export verified) | `.nemo` ~2.5 GB class (FP32) | **CC-BY-4.0** | Older (2024); published numbers weaker than v2/v3 on meetings/earnings; not supported by NeMo-Speech.cpp |
| **Zipformer series** (icefall / sherpa-onnx, e.g., English 2023-06-26, Kroko 2025-08-06) | Zipformer/Zipformer2 encoder + stateless transducer (RNN-T) or CTC; chunked streaming | 20 M–80 M (Kroko **65.7 M**) | English and other languages (model-specific) | **Native** online streaming | ONNX int8/fp32 | Kroko ONNX ~72 MB (70 MB encoder + 2 MB decoder/joiner) | icefall models Apache-2.0 (verify each); **Kroko community models CC-BY-SA 4.0**, commercial models separate | Active; sherpa-onnx 2.0.4 |
| **Qwen3-ASR 0.6B** | Audio encoder (AuT) + projector + Qwen3 LLM backbone (built on Qwen3-Omni) | ~0.6 B | 52 languages/dialects (30 languages + 22 Chinese dialects); English accents | Offline + streaming **only via vLLM** | BF16 safetensors; community GGUF/INT8/MLX (unofficial) | 1,876 MB safetensors | **Apache-2.0** | Released 2026-01-29; very active; native Transformers support 2026-06-26 |
| **Qwen3-ASR 1.7B** | Same family | ~1.7 B | Same | Same | Same | 4,698 MB safetensors | **Apache-2.0** | Same |

### 1.2 Additional models worth considering (introduced during research)

| Model | Why it matters | Architecture / params | Streaming | License | Verdict |
|---|---|---|---|---|---|
| **NVIDIA Parakeet TDT 0.6B v2** | English-only predecessor of v3; NVIDIA card reports **better English average WER (6.05 % vs 6.34 % v3)** and better LS clean (1.69 vs 1.93), other (3.19 vs 3.59), Earnings22 (11.15 vs 11.42), SPGI (2.17 vs 3.97) and clearer noise tables; sherpa-onnx publishes an int8 export and reports v2 English FLEURS 6.48 vs v3 11.16 in its own harness | FastConformer + TDT, 600 M, English, PnC, timestamps | None (offline) | **CC-BY-4.0** | **Strong English-first alternative to v3 — validate in Phase 2** (not tested here; NeMo-Speech.cpp v0.3.1 does not list v2) |
| **NVIDIA Nemotron Speech Streaming EN 0.6B** | Native cache-aware streaming English model with PnC, 80/160/560/1120 ms chunks, ~250 k h US English; **measured best real-time result in this study**; official GGUF Q8_0 + NeMo-Speech.cpp CUDA/Metal/CPU | Cache-Aware FastConformer-RNNT, 24 encoder layers, 600 M | **Native** (80/160/560/1120 ms) | **NVIDIA Open Model License** (commercial allowed, notice required) | **Recommended primary live engine** |
| **NVIDIA Parakeet Unified EN 0.6B** | One model for offline + buffered streaming 160–2080 ms, English, PnC; strong published WER (offline avg 5.91 % across 8 English sets; 1.12 s streaming avg 6.29 %); int8 ONNX streaming variants exist (560/240/1120 ms) | Unified FastConformer (24 layers) + RNNT, 600 M | **Native** buffered streaming (min 160 ms) | **NVIDIA Open Model License** | Best candidate for **macOS native streaming via sherpa-onnx**; download/test did not complete here → NOT TESTED |
| **NVIDIA Nemotron 3.5 ASR Streaming 0.6B** | Multilingual successor (40 language-locales), controllable latency 80 ms–1 s, PnC; default model of NeMo-Speech.cpp | Cache-aware FastConformer-based, 0.6 B | **Native** | **NVIDIA Open Model License** | Optional multilingual upgrade; English-only Voxen does not need it in v1 (NOT TESTED) |
| **Distil-Whisper large-v3 / v3.5** | Faster English-only Whisper variants, compatible with faster-whisper/whisper.cpp/sherpa-onnx | Transformer encoder–decoder, ~756 M | None (simulated) | MIT (verify each checkpoint) | Optional offline/balanced mode; not evaluated here |

### 1.3 Model size / memory summary

* **Whisper large-v3-turbo**: 1.62 GB FP16 weights; measured RSS ~2.2 GB + ~2.3 GB incremental VRAM (FP16) or ~1.3 GB incremental VRAM (INT8).
* **Whisper small.en**: 484 MB FP16; RSS ~1.2 GB; ~0.75 GB incremental VRAM.
* **Parakeet TDT 0.6B v3**: 714 MB Q8_0 GGUF / 642 MB int8 ONNX extracted; RSS 0.9–1.2 GB; incremental VRAM ~1.3 GB CUDA.
* **Nemotron Streaming EN 0.6B**: 700 MB Q8_0 GGUF; RSS ~0.63–0.69 GB; incremental VRAM ~1.1–1.4 GB.
* **Zipformer Kroko**: ~72 MB ONNX; RSS ~0.21 GB; CPU only.
* **Qwen3-ASR**: 1.88 GB (0.6B) and 4.70 GB (1.7B) BF16 safetensors before runtime/PyTorch overhead; memory not measured here.

---

## 2. English recognition accuracy

### 2.1 Protocol discipline

WER numbers are only comparable when the test set, text normalization, decoding method, and reference transcript agree. This report therefore keeps three groups separate:

1. **Voxen measurements (this study)** — identical prepared 16 kHz WAVs for every engine, greedy/beam defaults documented per script, WER recomputed with the official **Whisper English normalizer** (numbers, fillers, contractions, British/American spellings; the Open ASR Leaderboard normalizer).
2. **Official published numbers** — quoted with their dataset and decoding conditions (usually greedy, no external LM, Open ASR Leaderboard normalization).
3. **Third-party numbers** — labelled as such (e.g., WhisperKit on M1 Pro, Kroko community WER).

Do **not** compare a published LibriSpeech number with our Earnings22 number or across different normalizers. Our raw runs also include a simpler normalizer result in each JSON so the effect of numeric ITN is visible.

### 2.2 Published English WER (official model cards; greedy TDT/transformer decoding, Open ASR Leaderboard protocol)

| Dataset | Parakeet TDT 0.6B v2 | Parakeet TDT 0.6B v3 | Parakeet TDT 1.1B | Parakeet Unified EN 0.6B (offline / 1.12 s stream) | Nemotron Streaming EN 0.6B (1.12 s frame) | Qwen3-ASR 0.6B | Qwen3-ASR 1.7B | Whisper large-v3 (reference in Qwen card) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| LibriSpeech test-clean | 1.69 | 1.93 | **1.39** | 1.63 / 1.78 | 2.32 | 2.11 | 1.63 | 1.51 |
| LibriSpeech test-other | 3.19 | 3.59 | **2.62** | 3.11 / 3.54 | 4.84 | 4.55 | 3.38 | 3.97 |
| GigaSpeech | 9.74 | 9.59 | 9.55 | 10.05 / 10.39 | 9.66 | 8.88 | **8.45** | 9.76 |
| TED-LIUM v3 | 3.38 | 2.75 | 3.56 | 3.39 / 3.63 | 3.50 | 3.85 | 4.50 | 6.84 |
| AMI (meetings, IHM) | 11.16 | 11.31 | 15.90 | 10.14 / 10.67 | 11.73 | — | — | — |
| Earnings-22 | 11.15 | 11.42 | 14.65 | 11.16 / 11.69 | 12.52 | — | — | — |
| SPGI Speech | 2.17 | 3.97 | 3.42 | 2.04 / 2.32 | 2.97 | — | — | — |
| VoxPopuli (en) | 5.95 | 6.14 | 5.48 | 5.77 / 6.26 | 7.97 | — | — | — |
| Common Voice en | — | — | 5.97 | — | — | 9.92 | **7.39** | 9.90 |
| FLEURS en | — | 4.85 | — | — | — | 4.39 | **3.35** | 4.08 |
| MLS en | — | — | — | — | — | 6.00 | **4.58** | 4.87 |
| **8-set English average** | **6.05** | **6.34** | — | **5.91 / 6.29** | **6.94** | — | — | — |

Sources: Parakeet v2/v3/1.1B cards and Nemotron/Unified cards (see §Sources). The Qwen card reports Whisper large-v3 as its baseline; those are Qwen-vendor evaluation numbers. `—` means not reported in that card. Averages are simple means of the displayed 8 English sets for the four NVIDIA models.

Additional Qwen3-ASR published English/robustness data:
* LibriSpeech offline → streaming WER degradation: **1.7B**: 1.63/3.38 → 1.95/4.51; FLEURS-en 3.35 → 4.02; average 2.69 → 3.33. **0.6B**: 2.11/4.55 → 2.54/6.27; FLEURS-en 4.39 → 5.38; average 3.48 → 4.40.
* Internal accented-English dialogue: 0.6B **16.62**, 1.7B **16.07** (vs Whisper-large-v3 21.30, GPT-4o-Transcribe 28.56).
* Songs with background music (EntireSongs-en): Qwen3-ASR **14.60**; GPT-4o-Transcribe 30.71; Gemini-2.5-Pro 12.18; Whisper-large-v3 N/A.
* Parakeet v2 noise robustness (MUSAN music/noise, official card): average WER 6.05 clean → 6.95 at SNR 10 dB → 8.23 at 5 dB → 11.88 at 0 dB → 20.26 at −5 dB; Earnings-22 11.15 → 12.04 → 13.82 → 18.59 → 28.06. This is the only candidate with a published per-SNR noise table.

### 2.3 Voxen measurements (actual runs, identical audio, Whisper normalizer)

| Engine / model | Dataset | Reference words | WER | S | D | I | Notes |
|---|---|---:|---:|---:|---:|---:|---|
| Whisper large-v3-turbo · faster-whisper FP16 CUDA | LibriSpeech 200 (24.3 min) | 3,955 | **1.88 %** | 65 | 7 | 6 | beam 5, language=en, no VAD filter |
| Whisper large-v3-turbo · faster-whisper INT8 CUDA | LibriSpeech 200 | 3,955 | 2.00 % | 71 | 7 | 6 | `int8_float16`; +0.12 pp vs FP16 |
| Whisper small.en · faster-whisper FP16 CUDA | LibriSpeech 200 | 3,955 | 3.10 % | 103 | 12 | 10 | consistent with card's 3.05 % |
| Parakeet TDT 0.6B v3 · NeMo-Speech.cpp Q8_0 CUDA offline | LibriSpeech 200 | 3,955 | 1.93 % | 68 | 6 | 7 | utterances are short; no long-tail issue |
| Parakeet TDT 0.6B v3 · sherpa-onnx int8 ONNX CPU (6 thr) | LibriSpeech 200 | 3,955 | **1.88 %** | 65 | 6 | 7 | RTF 0.0628; 1.2 GB RSS |
| Nemotron Streaming EN 0.6B · NeMo-Speech.cpp Q8_0 CUDA `--stream` (160 ms) | LibriSpeech 200 | 3,955 | 2.63 % | 84 | 11 | 13 | native streaming; CLI processes faster than real time |
| Nemotron Streaming EN 0.6B · WebSocket realtime, 30 utts | LibriSpeech 30 (285 s) | 781 | 2.78 % | 17 | 2 | 3 | real-time paced; same model, different subset |
| Zipformer Kroko 65.7 M · sherpa-onnx online CPU | LibriSpeech 200 | 3,955 | 4.41 % | 138 | 29 | 14 | lower-case, no punctuation; throughput mode |
| Zipformer Kroko 65.7 M · realtime 30 utts | LibriSpeech 30 | 781 | 4.80 % | 34 | 6 | 3 | final text, real-time paced |
| Qwen3-ASR 0.6B · qwen-asr Transformers bf16 CUDA (50 utts) | LibriSpeech 50 (8.2 min) | 1,361 | 2.26 % | 29 | 4 | 4 | offline; RTF 0.1202; RSS 2.72 GB; GPU 3,788 MB |
| Whisper large-v3-turbo · faster-whisper FP16 CUDA | Earnings22 full files (115 min) | 16,082 | **8.01 %** | — | — | — | per-file WER 3.08–19.26 (simple norm) |
| Parakeet TDT 0.6B v3 · NeMo-Speech.cpp Q8_0 offline, **VAD segments ≤25 s** | Earnings22 (112.6 min segmented) | 16,082 | **7.15 %** | 1,015 | 290 | 575 | best measured Earnings22; 296 segments |
| Parakeet TDT 0.6B v3 · NeMo-Speech.cpp Q8_0 offline, full files | Earnings22 | 16,082 | 14.87 % | — | — | — | tail truncation on 8 GB GPU |
| Parakeet TDT 0.6B v3 · NeMo-Speech.cpp Q8_0 offline, 300 s chunks | Earnings22 | 16,082 | 15.15 % | — | — | — | negative control: 300 s chunks still truncate |
| Parakeet TDT 0.6B v3 · NeMo-Speech.cpp Q8_0 offline, 60 s chunks | Earnings22 | 16,082 | 10.69 % | — | — | — | stress test: 15.6 % of chunks had tail truncation (>1 s missing) |
| Nemotron Streaming EN 0.6B · NeMo-Speech.cpp `--stream` | Earnings22 full files | 16,082 | 10.19 % | — | — | — | raw simple-normalizer WER 19.36 % due to spelled numbers (no ITN on Windows) |
| Nemotron Streaming EN 0.6B · `--stream` | 34.5-min continuous (2 calls) | 4,635 | 13.76 % | — | — | — | continuous stream; WER higher on this subset than full-set average |
| Zipformer Kroko 65.7 M · sherpa-onnx online CPU | Earnings22 full files | 16,082 | 15.33 % | — | — | — | no PnC, streaming decoder drift on long calls |

Exact per-run JSON, including reference and hypothesis text for every utterance/file, is in `benchmark/results/`. S/D/I counts for Earnings22 full-run rows are omitted here where the aggregate JSON only retained totals after concatenation/re-aggregation; the WER values are computed from the saved transcripts by `recompute_wer.py`.

### 2.4 Accuracy by scenario

| Voxen scenario | Best available evidence | Interpretation |
|---|---|---|
| Standard American English (read/clean) | LibriSpeech test-clean: Parakeet v2 1.69 / v3 1.93 / Unified 1.63 (Published); measured turbo 1.88, Parakeet v3 1.88–1.93, Nemotron 2.63 | All top models are within ~1 pp; clean read speech does not differentiate them enough to justify Whisper's offline-only architecture. |
| British English | No dedicated public benchmark in the evaluated cards; Voxel/TED-LIUM/VoxPopuli contain British/European speakers; Whisper is trained on broad accents; Parakeet v2/v3 trained on largely US English (Granary/ASRSet), Qwen explicitly claims multi-region English accents | Risk: NVIDIA English models may be weaker on strong British/Commonwealth accents than Whisper/Qwen. Must add a British-accented internal test set before final model lock; VoxPopuli en (5.95–6.14 NVIDIA; 5.48 1.1B) is the closest published proxy. |
| Non-native English accents | Earnings22-Cleaned-AA (global companies, non-native speakers): measured Parakeet v3 VAD **7.15 %**, Whisper turbo **8.01 %**, Nemotron stream **10.19 %**; Qwen internal accented dialogue: 1.7B 16.07 vs Whisper-lg-v3 21.30 (Published) | Parakeet v3 and Whisper turbo are strong; Nemotron streaming is ~2–3 pp behind offline models but still far below word-error levels that break readability; Qwen is robust on accented speech but runtime-heavy. |
| Fast conversational English | AMI meetings (multi-speaker, spontaneous, overlapping): Parakeet Unified 10.14, v2 11.16, v3 11.31, Nemotron 11.73, 1.1B 15.90 (Published). No Voxen measurement (no AMI download) | v3/v2/Unified are the best published meeting models; 1.1B regresses badly on spontaneous speech; streaming Nemotron trades ~0.5 pp for native low latency. |
| Academic lectures | TED-LIUM v3: Parakeet v3 2.75, Nemotron 3.50, Parakeet v2 3.38, Unified 3.39, Qwen 0.6B 3.85 / 1.7B 4.50, Whisper v3 6.84 (Published) | NVIDIA models lead; lecture-style clear speech is easy for all candidates. |
| Technical presentations / CS & AI lectures | GigaSpeech (YouTube technical/varied): Qwen 1.7B 8.45, Qwen 0.6B 8.88, Parakeet v3 9.59, Nemotron 9.66, Parakeet v2 9.74, Unified 10.05 (Published) | All are in the 8–10 % range; proper-noun/terminology accuracy depends heavily on context biasing (see §2.6). |
| Physics/scientific discussions | No dedicated physics/scientific WER benchmark evaluated; GigaSpeech/TED-LIUM are closest proxies; technical vocabulary is the weak point for all general ASR models | Add a domain vocabulary/biasing feature and internal science-lecture test set; Qwen's LLM backbone may help rare terms but cannot be verified locally. |
| Background music & environmental noise | Parakeet v2 MUSAN SNR table (Published, §2.2); Qwen EntireSongs-en BGM 14.60 (Published); Whisper is known robust to noise but hallucinates on non-speech/music; no measured noisy benchmark | Do not assume clean-speech rankings hold under BGM. Qwen is strongest on singing/BGM on paper; Parakeet v2 has a published SNR degradation curve. Voxen must add a ≤15 dB SNR + BGM test set. |
| Multiple speakers | AMI (Published) + Earnings22 measured (multiple speakers, earnings calls) | Earnings22 includes management + analyst Q&A; Parakeet VAD 7.15 / Whisper 8.01 / Nemotron 10.19. Speaker diarization is not required for accurate captioning but speaker labels are a future option (Nemotron card lists diarization support outside the ASR path). |

### 2.5 Punctuation, capitalization, proper nouns, technical terms, numbers, sentence boundaries

* **Whisper (large-v3-turbo / small.en)** — native mixed-case punctuation and sentence casing learned from weakly supervised data; strong at recovering sentence boundaries in long audio; known to occasionally hallucinate fluent text on silence/music and to normalize disfluencies inconsistently. Numbers are usually rendered as digits in English. Word/sentence timestamps are available via cross-attention/DTW or segment timestamps.
* **Parakeet TDT v3 / Unified / Nemotron** — native punctuation and capitalization. Parakeet v2/v3 also provide word- and segment-level timestamps. NVIDIA models do **not** perform inverse text normalization (ITN) in the NeMo-Speech.cpp Windows build (documented: text normalization unsupported on Windows): Nemotron output on Earnings22 wrote “two thousand twenty one”, “Q and A”, “dot Uk”, “form twenty F” while references used “2021”, “Q&A”, “.uk”, “20-F”. With the Whisper normalizer these reconcile (10.19 % WER) but user-facing text needs a Voxen ITN post-processor (numbers, currency, acronyms, URLs) or the final transcript looks unnatural. Parakeet v3 Groq/NeMo-Speech CLI output was closer to written form (“20F”, “QA”, “Arkit.uk”) on the same call.
* **Parakeet TDT 1.1B** — lower-case output without punctuation by design (card states lower-case English alphabet); unsuitable without an external PnC model.
* **Zipformer (Kroko/icefall)** — no punctuation/capitalization in the evaluated Kroko package; needs a separate punctuation/casing model (e.g., NeMo PnC or a lightweight sequence tagger). Sentence boundaries are not emitted; partials revise frequently.
* **Qwen3-ASR** — LLM-style output with punctuation/capitalization; may normalize numbers/formatting via its language-model decoder, but official docs warn streaming output has no timestamps, and output formatting is less deterministic than CTC/TDT models.
* **Proper nouns / technical terminology** — none of the evaluated models expose prompt-based hotword biasing in the tested runtimes except NeMo-Speech.cpp (`--speech-context PHRASE` / word boosting) for its supported models; Qwen3-ASR supports context biasing in its API/LLM interface. Voxen should implement user glossary/hotword boosting as an engine capability where available, and never bake domain terms into WER claims without a domain test set.

### 2.6 Published vs measured — explicit separation

* **Measured**: all rows in §2.3 and the headline table; all latency/memory figures in §6, §7, §9, §10.
* **Published**: all numbers in §2.2 (except when a measured value is explicitly repeated), all FLEURS/multilingual/noise numbers, Qwen streaming degradation, Parakeet Unified/Nemotron card WER, model parameter counts/licences.
* **Third-party (not Voxen measurements)**: WhisperKit large-v3-turbo on M1 Pro 32 GB ≈ 10.4× real time (ANE); M1 Mac mini quantized turbo ≈ 9.6× (community/DictionLabs); Zipformer Kroko community 3.94 % LS clean / 9.17 % other; FluidAudio Parakeet Core ML claims (~40 ms for 2.5 s, M4). These informed the Apple Silicon analysis in §7 but must be re-measured on Voxen's target machine.

---

## 3. Streaming ASR capability

### 3.1 Definitions

* **Native streaming** — the model consumes audio incrementally and produces growing text from internal state/caches (online transducer, cache-aware FastConformer, unified chunked model). No repeated re-encoding of past audio; revisions are limited and token emission is causal. Examples verified here: Nemotron Speech Streaming EN (cache-aware FastConformer-RNNT, 160 ms), Zipformer Kroko (online transducer).
* **Simulated streaming** — an offline model is made to look live by external orchestration: rolling windows with overlap, repeated full inference, LocalAgreement-2 commit logic, VAD segmentation, and text reconciliation. The model has no streaming state; every window is a fresh offline decode. Examples: Whisper in faster-whisper/whisper.cpp/WhisperKit; Parakeet TDT offline behind a VAD-chunk adapter.

### 3.2 Per-model streaming findings

| Model / runtime | Type | Incremental decoding | Partial / final | Typical latency | Word timestamps | Text revision behavior | Required backend |
|---|---|---|---|---|---|---|---|
| **Nemotron Streaming EN 0.6B (NeMo-Speech.cpp)** | **Native** cache-aware FastConformer-RNNT | Yes; only new chunks encoded, cached attention/conv state | Deltas (`conversation.item.input_audio_transcription.delta`) + completed utterance | **Measured**: TTFT P50 0.887 s; inference lag 0.076 s; final P50 1.038 s after audio end (800 ms endpoint + lag) | Yes (word text/start/end/confidence via C API/JSON) | Append-only deltas; empty delta events observed (no retractions/text rewrite in probe); final transcript matches concatenated deltas | NeMo-Speech.cpp (CUDA verified; Metal/CPU builds exist); NeMo Python or Transformers ≥5.13 |
| **Zipformer Kroko 65.7 M (sherpa-onnx)** | **Native** online transducer | Yes (chunked encoder; 80 ms chunk feed tested) | Partial + endpoint final | **Measured**: TTFT P50 1.476 s, P90 1.526 s; last-change P50 0.474 s after audio end; final P50 1.002 s | Token timestamps available; word timestamps not natively formatted | Partial text grows/revises; 974 revisions across 200 utterances (~4.9/utt) in throughput run; no punctuation/casing | sherpa-onnx OnlineRecognizer (CPU verified; Rust/C API) |
| **Parakeet Unified EN 0.6B** | **Native** buffered streaming (chunk + right context; left context recomputed) | Yes; buffered (not cache-aware), 160–2080 ms selectable | Partials + finals per docs | Not tested; min 160 ms algorithmic latency (vendor) | Card does not emphasize word timestamps in streaming; verify | Likely stable text per chunk; not measured | NeMo Python or sherpa-onnx int8 ONNX (560/240/1120 ms) |
| **Nemotron 3.5 ASR Streaming 0.6B** | Native cache-aware | Yes; 80 ms–1 s configurable | Partials + finals | Not tested; vendor claims 80 ms–1 s controllable latency | Vendor docs imply PnC; verify | Not measured | NeMo-Speech.cpp (CUDA/Metal/CPU), NeMo Python |
| **Whisper large-v3-turbo / small.en** | **Simulated only** | No (30 s window offline model) | Synthetic partials via LocalAgreement; endpoint final | **Not measured live**. Estimate with 8–10 s window / 0.8–1.0 s step on RTX 4060 Ti: first text ≈ 1.0–2.0 s, stable text ≈ 2–4 s; base M1 at ~0.10 offline RTF × 5–10× compute is at/above RTF 1.0 | Word timestamps available in faster-whisper/whisper.cpp? faster-whisper supports `word_timestamps=True`; whisper.cpp has token-level timestamps (DTW) | Whole partial can be rewritten; LocalAgreement commits a common prefix across two hypotheses; duplicates/stutters require reconciliation; hallucinations more likely on silence | faster-whisper CUDA (Win), whisper.cpp/WhisperKit/MLX (Mac) |
| **Parakeet TDT 0.6B v3 / v2** | **Simulated only** (offline) | No | VAD-chunk final; optional draft partial by running overlapping short windows | With VAD endpoint 0.4–0.8 s + inference: near-real-time final after pause; TTFT depends on first pause (typically 1–3 s in continuous speech, not a fixed 1.5 s guarantee) | Yes (word timestamps, PnC) | VAD final is authoritative; no partial unless adapter adds drafts | NeMo-Speech.cpp / NeMo (v3, v2 with NeMo), sherpa-onnx int8 (v2/v3) |
| **Parakeet TDT 1.1B** | Offline only | No | Final via VAD adapter | Not tested; larger model and Python-only runtime | Word/segment timestamps in NeMo | — | NeMo Python |
| **Qwen3-ASR 0.6B/1.7B** | **Native streaming only via vLLM**; Transformers offline only | Yes with vLLM dynamic flash-attention window (1–8 s) | Streaming API; **no timestamps and no batching in streaming** | Published: vLLM TTFT ~92 ms / RTF 0.064 at concurrency 128 (0.6B; vendor A100-class setup). Measured offline Transformers 0.6B RTF 0.1202 (8.3×) on RTX 4060 Ti; streaming NOT TESTED | Offline: ForcedAligner 0.6B; streaming: **not supported** | LLM autoregressive tokens; text can revise in streaming; no timestamps to anchor merge | vLLM on Linux/CUDA (Windows via WSL2/community; no macOS) |

### 3.3 Native vs simulated — trade-offs (engineering conclusions)

| Dimension | Native streaming (Nemotron, Zipformer, Parakeet Unified) | Simulated streaming (Whisper LocalAgreement, VAD-chunked Parakeet) |
|---|---|---|
| Compute | One pass over audio; RTF constant with session length | Rolling window of W seconds every H seconds ⇒ effective compute multiplier ≈ W/H (Whisper 8–15×; VAD chunking ≈1×) |
| Latency guarantee | Fixed by chunk size + lookahead + inference (measured 0.89 s TTFT) | Depends on when a pause occurs (VAD) or window/step (LocalAgreement); hard to guarantee P50/P90 on unbroken speech |
| Accuracy | Slightly below offline full-context models (e.g., Nemotron 2.63 vs Parakeet offline 1.93 on LS clean; 10.19 vs 7.15 Earnings22) | Highest offline accuracy when finalized; partial text accuracy lower; boundary effects at chunk cuts |
| Text behavior | Monotonic append (Nemotron) or limited revisions (transducer); simple UI reducer | Rewrites/partial instability; LocalAgreement-2 commits prefix after 2 hypotheses; dedup/reconciliation complexity |
| Long sessions | Cache-aware state; bounded memory; verified 34.5 min continuous at 37× RT | Whisper: 30 s internal windows; stable but repeated work; VAD-chunk Parakeet: stateless, must trim silence and avoid long chunks |
| Failure modes | Model/runtime bugs, chunk-boundary accuracy, Metal backend maturity | Hallucination on silence/music, duplicate/missing words at overlaps, latency spikes when GPU is busy, compute starvation on base M1 |
| Complexity | Low in Voxen (engine callbacks → events) | High (adapter, VAD, prompts, LCP commit, audio trimming, timestamp merge, dedup, QA) |

**Conclusion:** Voxen's critical path should be native streaming. Simulated streaming should exist only as an adapter for optional engines (Whisper/Parakeet offline accuracy mode) and must be labelled as simulated in capabilities, events, metrics, and documentation.

---

## 4. Inference engine compatibility

A complete model × engine × platform matrix is in [`architecture/COMPATIBILITY_MATRIX.md`](architecture/COMPATIBILITY_MATRIX.md). Key verified facts:

* **NeMo-Speech.cpp v0.3.1** (Apache-2.0 code) is the only engine that gave us **native streaming + CUDA + C ABI + low memory** in one package. Windows x86_64 CUDA/CPU/Vulkan archives and macOS aarch64 Metal/CPU archives are published. Supported ASR models (v0.3.1): Nemotron 3.5 ASR Streaming 0.6B, Nemotron Speech Streaming EN 0.6B, Parakeet TDT 0.6B v3, Parakeet CTC 1.1B. It does **not** list Parakeet TDT 1.1B, Parakeet TDT v2, or Parakeet Unified. The C API (`include/nemo_speech/asr.h`) exposes streaming push/next/finish, final flag, audio_processed, transcript, confidence, word start/end/confidence, language codes, VAD/endpointing config, batching, and last_error — a direct fit for the Rust engine trait.
* **sherpa-onnx 2.0.4** (Apache-2.0) supports online transducers (Zipformer), offline Parakeet TDT v2/v3 int8/fp32, Whisper offline, and exposes `OfflineRecognizer.from_qwen3_asr` (ONNX export not verified). It has C API, Python, and Rust bindings, and prebuilt Windows/macOS/Linux/Android/iOS libraries. In our tests: Zipformer online CPU and Parakeet v3 int8 CPU both worked as documented. Core ML execution provider is experimental/discouraged for these models.
* **faster-whisper 1.2.1 / CTranslate2 4.8.1** (MIT) is excellent on NVIDIA CUDA (verified FP16/INT8) but has **no Metal/MPS backend**; macOS is CPU-only. It is offline-only; streaming requires an external LocalAgreement wrapper (e.g., `ufal/whisper_streaming`). On Windows, CUDA 12 cuBLAS + cuDNN 9 DLLs must be on PATH; a clean machine without them fails at first encode (`cublas64_12.dll is not found`).
* **whisper.cpp v1.9.6** (MIT) supports macOS Metal, Core ML encoder (ANE), CUDA, Vulkan, CPU and GGML quantization. `whisper-stream` is a rolling-window pseudo-streaming demo, not native streaming. Not executed here.
* **NVIDIA NeMo Python toolkit** (Apache-2.0) is the reference implementation for Parakeet/Canary/streaming models, but it is a PyTorch/Python stack, CUDA-centric, and not appropriate to embed in a lightweight Tauri desktop app. Use it for offline evaluation/fine-tuning, not runtime.
* **ONNX Runtime 1.29.0** (MIT) has CPU/CUDA/CoreML/DirectML EPs; in Voxen it is used through sherpa-onnx. Core ML EP for Parakeet is reported slower and several times more memory than CPU in community testing — not tested here.
* **vLLM 0.14.0** (Apache-2.0) is the only official streaming backend for Qwen3-ASR; it is a Linux/CUDA server-class dependency (Windows via WSL2/community, no macOS GPU). **Core ML** native pipelines (WhisperKit, FluidAudio) are Apple-only and not integrated with Rust here; **MLX** is Metal-based Python (batch-oriented). **CUDA** and **Metal** are hardware backends, not model runtimes: CUDA is verified via faster-whisper and NeMo-Speech.cpp; Metal is supported by whisper.cpp/MLX and NeMo-Speech.cpp macOS builds (unverified).
* **Not assumed**: Parakeet TDT v2 on NeMo-Speech.cpp; Parakeet Unified on NeMo-Speech.cpp; faster-whisper on Metal; Qwen3-ASR streaming on Transformers/Windows; vLLM on macOS; NeMo Python on macOS GPU. Each is marked unsupported or unverified in the compatibility matrix.

---

## 5. Windows RTX 4060 evaluation

**Hardware note:** the test GPU is an **RTX 4060 Ti 8 GB** (compute 8.9, 8,188 MiB), not the target RTX 4060 8 GB. Both have 8 GB VRAM, but the 4060 Ti has more SMs and memory bandwidth (~1.2–1.4× faster in practice). The RTX 4060 should still be far faster than real time for the recommended models (Nemotron RTF 0.03–0.06 and Parakeet RTF 0.003–0.005 on the 4060 Ti imply large headroom), but **every latency/RTF number must be re-measured on the exact 4060** with `benchmark/scripts/`.

### 5.1 Verified Windows results

* **CUDA works** for CTranslate2/faster-whisper (CUDA 12 + cuDNN 9 DLLs needed) and NeMo-Speech.cpp (bundled CUDA 13 user-space libraries; driver 616.92).
* **FP16 performance**: Whisper turbo 23.4× RT, small.en 30.5× RT; Parakeet Q8_0 243× RT offline; Nemotron Q8_0 24.6× RT native streaming.
* **INT8 performance**: Whisper turbo `int8_float16` 25.2× RT (slightly faster than FP16 on this GPU, VRAM total 2,657 vs 3,660 MB, WER +0.12 pp). Parakeet/ Nemotron int8/Q8_0 are the default shipped formats and performed excellently.
* **Quantized inference**: GGUF Q8_0 (NeMo-Speech.cpp) and ONNX int8 (sherpa-onnx) verified. Q4/Q5 not tested.
* **CPU fallback**: sherpa-onnx Parakeet v3 int8 on CPU (6 threads) achieved 1.88 % WER on LibriSpeech at 15.9× RT and 1.22 GB RSS — a credible CPU fallback; Zipformer Kroko achieved 39× RT and 211 MB RSS at 4.41 % WER. NeMo-Speech.cpp CPU build exists (vendor reports 6× RT for Nemotron on desktop CPU; not tested here).
* **GPU memory**: measured whole-GPU peaks: Whisper turbo FP16 3,660 MB (≈2.3 GB incremental), INT8 2,657 MB (≈1.3 GB); Parakeet VAD 2,665 MB (≈1.3 GB); Nemotron WS 2,709 MB (≈1.4 GB); Nemotron 34.5-min CLI 2,307 MB (≈1.0 GB). All fit comfortably in 8 GB alongside desktop use.
* **GPU utilization / throughput**: NeMo-Speech.cpp vendor benchmark on RTX 4090 reports 2.3 ms per 160 ms chunk (67× RT) and Q8_0 WER 2.66 % on LibriSpeech test-clean; our 4060 Ti achieved 24.6× RT on a full batch stream and 37× RT CLI continuous; real-time use consumed a fraction of the GPU.
* **Qwen3-ASR 0.6B offline check**: qwen-asr 0.0.6 Transformers backend (bf16, `language=English`) on 50 LibriSpeech utterances (8.2 min): 2.26 % WER, RTF 0.1202 (8.3× real time), 1.81 s load, 2,721 MB RSS, 3,788 MB GPU total. Functional, but ~2–3× slower and much heavier than faster-whisper turbo and ~30× slower than Nemotron streaming; streaming (vLLM) untested.
* **Long-duration stability**: 34.5-minute continuous Nemotron CLI stream at RTF 0.0269 with 687 MB RSS and 2,307 MB GPU total; no crash/backlog. Real-time 34.5-minute WebSocket soak was launched but not completed within the research session (it was stopped before finishing; no real-time continuous result is claimed). The unpaced 34.5-minute continuous stream above and the 30-utterance real-time latency test are the verified long/realtime measurements. A 60-minute real-time soak is required before release.
* **Failure found**: Parakeet TDT v3 offline via NeMo-Speech.cpp truncated tails on 8 GB GPU for long chunks; use VAD segmentation ≤25 s (see §12).

### 5.2 Windows configuration target

Use **NeMo-Speech.cpp v0.3.1 + CUDA** with **Nemotron Speech Streaming EN 0.6B Q8_0** as the live engine (Q8_0 GGUF, 160 ms chunk), plus **Parakeet TDT 0.6B v3 Q8_0 via the same runtime** for VAD-segmented finalization/export or as an accuracy mode. Ship the C ABI bindings in Rust; keep the `nemo-speech serve` sidecar only for development/diagnostics. Optional `faster-whisper` engine (Whisper large-v3-turbo FP16) for users who explicitly choose Whisper accuracy/export; not default.

---

## 6. Apple Silicon 16 GB evaluation

**No macOS hardware was available. Everything in this section is analysis of published/third-party data plus extrapolation from Windows CPU measurements; macOS is NOT TESTED.**

### 6.1 Constraints of the target

* Base Apple Silicon (M1/M2/M3/M4 base, 7–10 GPU cores) with 16 GB unified memory shared by CPU, GPU, ANE, and macOS. Metal's default recommended working set on 16 GB is well below 16 GB; Voxen should budget **≤3 GB total** for app + model + audio buffers, leaving headroom for the app being transcribed (Zoom/Meet/browser) and the OS. All candidate models fit: Nemotron Q8_0 700 MB weights + caches ≈ 1–2 GB; Parakeet int8 ONNX ≈ 1.2 GB RSS; Whisper turbo Q5/quantized Core ML ≈ 0.6–0.9 GB.
* Unified memory bandwidth (approx.): M1 68 GB/s, M2/M3 100 GB/s, M4 120 GB/s. Base M1 is the slowest target and must be the validation floor.
* Apple Neural Engine is reachable only through Core ML; Metal via whisper.cpp/MLX/ggml Metal (NeMo-Speech.cpp); CPU via sherpa-onnx/ONNX Runtime.

### 6.2 Documented / third-party evidence (not measured by Voxen)

* **WhisperKit (Core ML, ANE)** — large-v3-turbo: third-party benchmarks report ~9.6× real time on an M1 Mac mini (quantized q6/q8) and ~10.4× on an M1 Pro 32 GB (ANE) for 15-min audio; whisper.cpp Metal ~6×; CPU ~1× or slower. Quantized turbo ~0.7 GB vs 1.6 GB FP16, WER +0.18 pp in Voxen's reading of the community comparison (11.14 % vs 10.96 % on VoxPopuli clips). Offline turbo on a base M1 is comfortable; **simulated streaming multiplies compute by 5–10×**, so Whisper live captions on base M1 are risky for RTF <1 and latency targets.
* **NeMo-Speech.cpp macOS-aarch64-metal**: official archive exists (7.3 MB compressed, 0.3.1), installer auto-selects Metal on Apple Silicon, supported models include Nemotron streaming and Parakeet TDT v3. The project publishes no Apple Silicon benchmark numbers in `BENCHMARK.md` (only RTX 4090 and x86 CPU). Vendor CPU result on a desktop i7 is 6× RT for Nemotron at 160 ms; Metal on M1 should be faster, but **latency, memory, thermal throttling, and stability are unverified**.
* **sherpa-onnx CPU**: our Windows i5-13400F measurement for Parakeet v3 int8 (6 threads) is RTF 0.0628; a base M1 has 4 performance + 4 efficiency cores and lower per-core throughput, so expect roughly 2–3× slower (RTF ≈0.12–0.20, still 5–8× real time) — an estimate, **not measured**. Parakeet v3 is CC-BY-4.0, 642 MB ONNX, 1.2 GB RSS class; it is the lowest-risk cross-platform inference path for macOS.
* **Parakeet Unified EN 0.6B streaming int8 ONNX** (560/240/1120 ms) via sherpa-onnx: architecturally the best macOS fit (native streaming, English, PnC, CPU, same Rust engine as offline Parakeet), but the model download/test did not complete here → **NOT TESTED**; must be the first macOS validation experiment.
* **FluidAudio / Core ML**: Apache-2.0 Swift package providing Core ML Parakeet/Whisper-class pipelines; community claims ~40 ms for 2.5 s audio on M4. Not integrated with Rust/Tauri in this study; would require a Swift bridge/sidecar. Worth evaluating only if NeMo-Speech Metal and sherpa-onnx fail latency targets.
* **Zipformer Kroko on CPU**: 211 MB RSS, 40× RT on desktop CPU; on base M1 probably still real-time, and native streaming, but its accuracy (4.41 % LS / 15.33 % Earnings22), missing PnC, and CC-BY-SA license make it a fallback only.
* **Qwen3-ASR on macOS**: community MLX 8-bit builds exist (batch only); official streaming needs vLLM (no macOS GPU); Transformers CPU is too heavy. Not recommended for v1.

### 6.3 macOS recommendation (phased, evidence-gated)

1. **Immediate practical macOS configuration:** **sherpa-onnx (CPU, Rust `sherpa-rs`) + Parakeet TDT 0.6B v3 int8 ONNX with VAD segmentation (≤25 s, endpoint 400–800 ms)**. It has verified components on Windows CPU, a portable macOS arm64 build, 1.2 GB-class memory, CC-BY-4.0 weights, and no GPU-driver dependency. It is the stable baseline; expect solid accuracy (1.88 % LS measured on a stronger CPU) and finalization latency ≈ endpoint silence + 0.2–0.6 s inference on base M1. Add overlapping short-window drafts if TTFT on continuous speech exceeds target.
2. **Primary upgrade to validate on base M1 (preferred if it passes):** **NeMo-Speech.cpp `macos-aarch64-metal` + Nemotron Speech Streaming EN 0.6B Q8_0** — same engine/model as Windows, native 160 ms streaming, measured on CUDA at 0.89 s TTFT. Gate: 60-min soak, TTFT P50 ≤1.5 s / P90 finalization ≤4 s, RSS/VRAM ≤3 GB, no thermal throttling, no Metal crashes on sleep/wake and screen/audio device changes.
3. **Native-streaming alternative to test in parallel:** **sherpa-onnx + Parakeet Unified EN 0.6B int8 streaming (560 ms/240 ms)**. If it achieves ≤0.5 RTF on base M1 with acceptable WER (≥ Parakeet v3 VAD), it unifies the Rust/ONNX stack across platforms without Metal risk.
4. **Offline/high-accuracy mode:** **WhisperKit Core ML large-v3-turbo (quantized)** for 10×-plus offline batch/export and noisy/accented material; not the live default on base M1.

---

## 7. Quantization analysis

| Precision | WER impact (evidence) | Inference latency | RAM / VRAM | Load time | Hardware compatibility | Voxen recommendation |
|---|---|---|---|---|---|---|
| **FP16 / BF16** | Reference quality. Whisper turbo FP16 LS 1.88 %. | Whisper turbo RT 0.0427 (23.4×) on 4060 Ti; Parakeet/ Nemotron Q8_0 already near-lossless at 0.0027–0.041 | Whisper turbo ~2.2 GB RSS / ~2.3 GB incremental VRAM; small.en ~1.2 GB / ~0.75 GB | turbo 1.63 s, small.en 0.59 s | CUDA (all), Metal (WhisperKit/NeMo/ggml), CPU slower | Use FP16 for Whisper on Windows if VRAM headroom; not needed for Parakeet/Nemotron Q8_0. |
| **INT8** (CT2 `int8_float16`, ONNX int8) | Whisper turbo INT8 LS **2.00 %** (+0.12 pp), simple norm +0.17 pp. Parakeet v3 ONNX int8 LS 1.88 % (same as FP16-class). ONNX int8 in sherpa README notes int8 is default and close to fp32; v3 English int8 varies from fp32 in some clips. | Whisper turbo 0.0397 (25.2×) — slightly faster than FP16 here; sherpa Parakeet CPU RTF 0.0628. | Whisper turbo GPU total 2,657 MB (≈1.3 GB incremental vs 2.3 GB FP16); RSS similar 2.2 GB. Parakeet ONNX extracted 642 MB, RSS 1.2 GB. | 2.77 s Whisper turbo (cold); Parakeet ONNX load 1.61 s | CUDA/CPU; no Metal for CT2; ONNX CPU cross-platform | **Good default where memory matters** (Parakeet/ Nemotron Q8_0/ONNX int8). For Whisper on 8 GB, INT8 is a sound choice if VRAM is contested. |
| **Q8 / Q8_0** (GGUF) | Parakeet v3 Q8_0 LS 1.93 % (NeMo-Speech) and 1.88 % (ONNX int8) — virtually FP16-level. Nemotron Q8_0 streaming LS 2.63 %, Earnings22 10.19 %. Vendor NeMo-Speech benchmark Q8_0 WER 2.66 % at 160 ms chunk. | Nemotron 0.0407 batch stream / 0.0269 continuous; Parakeet 0.0041 / 0.0027 | GGUF 700–714 MB; RSS 0.63–0.92 GB; incremental VRAM ~1.0–1.4 GB | Included in process start/load; sub-second class | ggml/NeMo-Speech (CUDA/Metal/Vulkan/CPU) | **Recommended default for Nemotron and Parakeet.** Quality is excellent and memory is low. |
| **Q5 / Q5_0 / Q5_1** (GGML) | Not measured. whisper.cpp supports Q5_0/Q5_1; typically small WER degradation on Whisper compared with Q8/F16 (verify per model). | Not measured; fewer bytes per weight can help CPU/bandwidth-bound cases. | Smaller than Q8 (~0.6×) | Not measured | whisper.cpp (all backends), CPU/Metal/CUDA | Optional low-memory Whisper mode on 16 GB Macs / CPU-only systems; do not make accuracy-first default without measuring. |
| **Q4 / Q4_K** | Not measured; expected largest accuracy loss (especially proper nouns/numbers). Q4_K community Nemotron mirror exists; not official. | Not measured. | Smallest (~0.5× Q8). | Not measured | ggml/llama.cpp-class; official support varies | **Not recommended for default**; only explicit low-resource/CPU fallback after evaluation. |

**Platform recommendations**

* **Windows RTX 4060 8 GB:** Nemotron Streaming EN 0.6B **Q8_0 GGUF** (NeMo-Speech.cpp CUDA); Parakeet TDT v3 **Q8_0 GGUF** for VAD-segmented accuracy mode; if Whisper is enabled, **FP16** when VRAM is free else **`int8_float16`** (≈0.12 pp WER cost, ≈1 GB VRAM saved). Avoid Q4 for the primary path.
* **macOS Apple Silicon 16 GB:** Parakeet TDT v3 **int8 ONNX** (sherpa-onnx CPU) or Parakeet Unified **int8 ONNX streaming**; Nemotron **Q8_0 GGUF** if NeMo-Speech Metal validates. WhisperKit quantized (q6/q8 Core ML) for offline Whisper mode; avoid Q4 unless memory-constrained.

---

## 8. End-to-end latency analysis

### 8.1 Pipeline budget (design targets for Voxen)

| Stage | Budget / expected contribution | Measured? | Notes |
|---|---:|---|---|
| 1. Audio capture (WASAPI loopback / ScreenCaptureKit) | 20–60 ms | No | Event-driven WASAPI buffer; SCK sample buffer delivery; no capture-side DSP |
| 2. Ring buffer + resample/downmix to 16 kHz mono | 5–20 ms | No | 20 ms frames; polyphase resampler; no accumulation lag |
| 3. VAD / endpointing (Silero VAD) | 32 ms frame + 400–800 ms trailing silence for finalization | No | Native streaming text does not wait for VAD; VAD only finalizes utterances. For native models, text latency excludes endpoint silence. |
| 4. Chunking/segmentation | 0 ms (native 160 ms chunks) or window/step for simulated | Partially (chunk sizes tested) | Native Nemotron uses 160 ms streaming step; Parakeet VAD uses ≤25 s segments |
| 5. ASR inference | 2–8 ms per 160 ms chunk (GPU, measured processing lag 76–78 ms end-to-end including IPC) | **Yes** | Real-time WS: TTFT 0.887 s includes initial 720 ms chunk + clip leading silence; inference lag P50 0.076 s |
| 6. Text reconciliation | < 2 ms per event | No (design) | Native append-only path is O(tokens); LocalAgreement path heavier (not measured) |
| 7. UI rendering (Tauri IPC + React) | 16–33 ms (one frame) | No | Coalesce partials to ≤30 Hz; final events immediate |

### 8.2 Measured end-to-end latency (Windows, RTX 4060 Ti)

**Nemotron Streaming EN 0.6B via NeMo-Speech.cpp `serve` WebSocket, 30 LibriSpeech utterances, 80 ms PCM chunks paced to real time, endpointing 800 ms:**

| Metric | P50 | P90 | Max |
|---|---:|---:|---:|
| Time to First Text (wall from stream start, includes leading silence + 720 ms initial chunk) | **0.887 s** | **1.143 s** | 1.448 s |
| TTFT inference lag (event wall − audio_processed at first delta) | 0.076 s | 0.078 s | 0.088 s |
| Inference lag across all deltas | 0.076 s | 0.077 s | 0.078 s |
| Last text delta after original clip end (text stability relative to speech end) | −0.078 s | 0.122 s | 0.183 s |
| `Final` event after original clip end (includes 800 ms endpoint wait) | **1.038 s** | **1.052 s** | 1.063 s |
| Send-side lag max / late chunks >200 ms | 0.000 s / 0 | — | — |
| WER on 30-utt subset | 2.78 % | — | — |

Interpretation: speech-to-text is effectively real-time (≈80 ms behind ingested audio); “stable text” arrives essentially as each word is spoken (last delta ≈ speech end + ~0.1 s P90), while the explicit `Final` event lags by the chosen 800 ms endpoint silence + ~0.08 s inference. Even under the stricter “final event” definition, P50 1.04 s and P90 1.05 s are well inside the 2.5 s / 4 s targets.

**Zipformer Kroko via sherpa-onnx (in-process), 30 LibriSpeech utterances, 80 ms chunks paced to real time, 0.8 s endpoint trigger + 1 s appended silence:**

| Metric | P50 | P90 |
|---|---:|---:|
| Time to First Text (wall from stream start) | 1.476 s | 1.526 s |
| Last text change after original clip end | 0.474 s | 0.970 s |
| `Final`/endpoint after original clip end | 1.002 s | 1.008 s |

The first partial takes ~1.5 s from stream start because the online transducer needs ~1.5 s of context before emitting its first text; it is just inside the 1.5 s TTFT target at P50 and slightly over at P90 (1.53 s), a risk for the acceptance gate. WER 4.80 % on the subset.

**Continuous 34.5-minute CLI stream (Nemotron, unpaced):** RTF 0.0269 (37.2×), wall 55.6 s for 2,067.7 s audio, RSS 687 MB, GPU total 2,307 MB, WER 13.76 % (this two-call subset is harder than the full Earnings22 average).

**Simulated streaming (not measured live):** with faster-whisper turbo FP16 RTF 0.0427 on this GPU and a 10 s window stepped every 1 s, effective compute is ≈10× → ≈0.43 RTF (feasible on RTX 4060; TTFT ≈ step + inference + window minimum ≈ 1–2 s; stable text ≈ 2–3 s with LocalAgreement-2). On base M1 with offline WhisperKit ~0.10 RTF, a 5–10× simulation approaches/exceeds RTF 1.0 → not recommended as the live primary.

### 8.3 Performance target scorecard (tested Windows configuration, RTX 4060 Ti — exact RTX 4060 pending)

| Target | Result | Status |
|---|---|---|
| Time to First Text P50 ≤ 1.5 s | **0.887 s** (Nemotron WS; includes 0.72 s initial chunk + clip leading silence) | **PASS on tested GPU**; re-measure on RTX 4060 |
| Time to Stable Text P50 ≤ 2.5 s | Text stable ≈ speech end + 0.08 s; explicit Final P50 **1.038 s** after clip end | **PASS** |
| Stable Text Latency P90 ≤ 4 s | Last delta P90 0.122 s after speech end; Final P90 **1.052 s** | **PASS** |
| Real-Time Factor < 1.0 | 0.0269 continuous streaming; 0.0027 Parakeet VAD; 0.0427 Whisper | **PASS** with large margin |
| Audio Loss = 0 | 0 late chunks / 0 send lag in WS test; capture/VAD/ring not yet implemented | **Partial** — model layer passes; capture pipeline must be validated in implementation |
| Continuous Operation 60 min | 34.5 min unpaced continuous CLI stream verified (no crash, bounded memory); real-time 34.5-min WebSocket soak started but stopped before completion; 60 min not yet run | **Partial / pending real-time 60-min soak** |

If the exact RTX 4060 or macOS base M1 misses TTFT on VAD-chunked Parakeet, the corrective options are (in order): lower Nemotron chunk to 80 ms where supported, reduce VAD endpoint silence to 400–500 ms, use native streaming (Nemotron/Parakeet Unified) instead of VAD-segmented offline models, or reduce capture buffer size. Do not silently label simulated streaming as native to claim the target.

---

## 9. Memory and GPU usage

### 9.1 Measured resource usage (RTX 4060 Ti 8 GB; GPU total includes ~1.3 GB desktop baseline)

| Run | Peak process-tree RSS | Peak GPU total | Approx. incremental GPU | Load time |
|---|---:|---:|---:|---:|
| Whisper large-v3-turbo FP16 · faster-whisper CUDA (LibriSpeech 200) | 2,200 MB | 3,660 MB | ≈2.3 GB | 1.63 s |
| Whisper large-v3-turbo INT8 · faster-whisper CUDA (LibriSpeech 200) | 2,209 MB | 2,657 MB | ≈1.3 GB | 2.77 s |
| Whisper small.en FP16 · faster-whisper CUDA (LibriSpeech 200) | 1,196 MB | 2,084 MB | ≈0.75 GB | 0.59 s |
| Whisper large-v3-turbo FP16 · Earnings22 full files | 2,316 MB | 3,661 MB | ≈2.3 GB | — |
| Parakeet TDT 0.6B v3 Q8_0 · NeMo-Speech.cpp CUDA, LibriSpeech | 916 MB | 4,702 MB | ≈3.4 GB | (in 6.0 s wall incl. load) |
| Parakeet TDT 0.6B v3 Q8_0 · NeMo-Speech.cpp CUDA, Earnings22 VAD segments | 1,058 MB | 2,665 MB | ≈1.3 GB | — |
| Parakeet TDT 0.6B v3 Q8_0 · Earnings22 full files (truncation run) | 1,403 MB | 5,847 MB | ≈4.5 GB | — |
| Nemotron Streaming EN 0.6B Q8_0 · NeMo-Speech.cpp CUDA `--stream`, LibriSpeech | 690 MB | 2,452 MB | ≈1.1 GB | — |
| Nemotron Streaming EN 0.6B Q8_0 · 34.5-min CLI continuous | 687 MB | 2,307 MB | ≈1.0 GB | — |
| Nemotron Streaming EN 0.6B Q8_0 · WebSocket realtime 30 utts | 626 MB | 2,709 MB | ≈1.4 GB | server start |
| Parakeet TDT 0.6B v3 int8 · sherpa-onnx CPU 6 threads | 1,221 MB | CPU only (desktop baseline ~1.5–2.8 GB noise) | 0 | 1.61 s |
| Zipformer Kroko 65.7 M · sherpa-onnx CPU online | 211 MB (throughput) / 206 MB (realtime) | CPU only | 0 | (load ~instant) |
| Qwen3-ASR 0.6B · qwen-asr Transformers bf16 CUDA (50 utts) | 2,721 MB | 3,788 MB | ≈2.5 GB | 1.81 s |

Notes: RSS for Python/CLI processes includes Python runtime and libraries; a Rust-linked NeMo-Speech.cpp process should be smaller (the C++ server process itself measured low hundreds of MB class; see `nemo_nemotron_ws` resources for the NeMo server process tree: 626 MB with Python WebSocket client included in separate tree? The sampler monitored the server PID tree, so RSS is the server process). GPU peak in the Parakeet LibriSpeech run (4,702 MB) and full-file Earnings22 (5,847 MB) reflects transient attention/allocator peaks on long inputs; chunking reduces memory (VAD run 2,665 MB). Always leave ≥1–1.5 GB VRAM headroom on 8 GB cards for display/browser compositing.

### 9.2 16 GB unified memory budgeting (macOS, estimates — not measured)

| Component | Estimate |
|---|---:|
| macOS + background apps (Zoom/browser) | 4–7 GB (out of Voxen's control) |
| Tauri/React UI + Rust core + audio buffers/spool | 0.3–0.6 GB |
| Parakeet TDT v3 int8 ONNX (sherpa-onnx CPU) | 1.2–1.6 GB RSS |
| Nemotron Streaming EN 0.6B Q8_0 (NeMo-Speech Metal/CPU) | 0.7–1.5 GB (weights + Metal buffers) |
| Whisper large-v3-turbo quantized Core ML (offline mode only) | 0.7–1.5 GB |
| **Recommended Voxen budget cap** | **≤3 GB** with one model loaded; unload unused models |

All recommended single-model configurations fit in 16 GB; the risk is loading multiple large models at once (Whisper + Parakeet + Qwen) or running simulated Whisper streaming with large rolling buffers. Enforce one active model per engine and lazy-load optional engines.

---

## 10. License and distribution analysis

> Not legal advice. Verify current license texts and consult counsel before commercial distribution, especially for NVIDIA Open Model License obligations and CC-BY-SA weights.

| Asset | Code license | Weight/model license | Commercial use | Redistribution / key obligations |
|---|---|---|---|---|
| **Whisper** (OpenAI) | MIT | MIT (OpenAI repo states “code and model weights are released under the MIT License”; `openai/whisper-small.en` HF card metadata says Apache-2.0 — permissive inconsistency) | Yes | Include copyright + MIT license text; attribution customary. Preserve MIT notice for whisper.cpp-derived code. |
| **whisper.cpp** | MIT | N/A | Yes | Include MIT notice. |
| **faster-whisper** | MIT | N/A (uses Whisper weights) | Yes | Include MIT notice; CTranslate2 MIT notice. |
| **CTranslate2** | MIT | N/A | Yes | Include MIT notice. |
| **Parakeet TDT 0.6B v2 / v3 / 1.1B** | NeMo Apache-2.0 | **CC-BY-4.0** | Yes | Attribution to NVIDIA (and Suno for 1.1B where applicable), license link, indicate changes (e.g., ONNX/GGUF conversion: “NVIDIA does not endorse this package”). No share-alike. |
| **Parakeet Unified EN 0.6B / Nemotron Streaming EN 0.6B / Nemotron 3.5** | NeMo-Speech.cpp Apache-2.0 (runtime) | **NVIDIA Open Model License** (Last Modified 2025-10-24) | Yes — agreement explicitly permits commercial use and derivative models | Distribute a copy of the agreement; include notice **“Licensed by NVIDIA Corporation under the NVIDIA Open Model License”**; comply with Sections 2–3 (acceptable use/safety conditions, no bypassing guardrails); patent-litigation termination clause; NVIDIA does not claim outputs. Not OSI-approved open source. |
| **Qwen3-ASR 0.6B / 1.7B** | Apache-2.0 (qwen-asr repo/package) | Apache-2.0 (ModelScope cards) | Yes | Include Apache-2.0 notices/license; patent grant; preserve NOTICE if present. |
| **Zipformer / icefall English models** | Apache-2.0 | Apache-2.0 for icefall training/recipes and most released English checkpoints (verify each specific checkpoint card) | Yes | Include Apache-2.0 notices; check each checkpoint provenance. |
| **Kroko-ASR community models** (Zipformer Kroko 2025-08-06) | Apache-2.0 engine (Banafo) | **CC-BY-SA** (community models); commercial/OEM models separately licensed | Community models: yes with share-alike + attribution; commercial models require Banafo license | Attribute **“Speech recognition by Kroko”**; adaptations/derivatives must be CC-BY-SA-compatible; some third-party mirrors mislabel it Apache-2.0 — do **not** rely on that. Avoid bundling in Voxen commercial builds unless license review approves or a commercial model is licensed. |
| **NeMo-Speech.cpp** | Apache-2.0 (ggml MIT etc.) | Runtime code only | Yes | Include Apache-2.0/MIT third-party notices. |
| **sherpa-onnx** | Apache-2.0 | N/A | Yes | Include Apache-2.0 notice; model packages carry their own licenses (Parakeet v3 CC-BY-4.0 as documented in package README). |
| **NVIDIA NeMo toolkit** | Apache-2.0 | N/A (checkpoints separately licensed) | Yes | Include Apache-2.0 notice. |
| **ONNX Runtime** | MIT | N/A | Yes | Include MIT notice. |
| **vLLM** | Apache-2.0 | N/A | Yes | Apache-2.0 notice. |
| **WhisperKit** | MIT (`argmaxinc/argmax-oss-swift`, formerly `argmaxinc/WhisperKit`) | N/A | Yes | MIT notice. |
| **FluidAudio** | Apache-2.0 | N/A | Yes | Apache-2.0 notice. |
| **MLX / mlx-whisper** | MIT (MLX); check each package | N/A | Yes | MIT notices. |
| **Silero VAD** | MIT | MIT | Yes | MIT notice. |
| **Tauri 2 / React / TypeScript** | MIT/Apache-2.0 (Tauri); MIT (React) | N/A | Yes | Standard notices. |

**Distribution guidance**

* Prefer **MIT/Apache-2.0** code and **MIT/Apache-2.0/CC-BY-4.0** weights for a future commercial desktop app. The recommended Windows stack (NeMo-Speech.cpp Apache-2.0 + Nemotron NVIDIA Open Model License) and fallback (sherpa-onnx Apache-2.0 + Parakeet v3 CC-BY-4.0) are commercially usable with notice obligations; the NVIDIA license is not OSI open source and must be shipped with the weights.
* Create a `THIRD_PARTY_NOTICES` screen/file listing every model, engine, license text, and attribution (NVIDIA, OpenAI, k2-fsa, Banafo if used, Apple if Core ML packages used). Include the NVIDIA Open Model License text and attribution notice in the app About/Licenses and in model download packages.
* Offer models as **separate downloads** from the app binary where practical (smaller installer, clear license acceptance at download, avoids redistributing model weights under incompatible terms, easier updates). Do not gate core functionality on network downloads — ship a small default model or pre-seed cache.
* Avoid Kroko CC-BY-SA weights in the default commercial build unless legal approves share-alike compliance; prefer Apache-2.0 icefall Zipformers or Parakeet v3 (CC-BY-4.0) for any Zipformer-class fallback.
* Do not assume “open-source code” implies unrestricted weights: Whisper code MIT vs small.en card metadata Apache-2.0; NeMo Apache-2.0 vs Nemotron model weights under NVIDIA Open Model License; Banafo engine Apache-2.0 vs community models CC-BY-SA are the concrete traps found.

---

## 11. Actual benchmark results

### 11.1 Method

* **Datasets**: 200-utterance deterministic LibriSpeech test-clean sample (24.3 min, 3,955 words); Earnings22-Cleaned-AA all 6 calls (115.0 min, 16,082 words); a 34.5-min continuous concatenation of two complete calls; 25 s VAD segments of Earnings22; fixed 60 s/300 s chunks as negative controls. Prepared as 16 kHz mono PCM16 WAV. Details in `benchmark/README.md`.
* **Decoding**: faster-whisper beam size 5, `language="en"`, `vad_filter=False`, `condition_on_previous_text=False`; NeMo-Speech.cpp CLI defaults with greedy TDT/RNN-T, `--stream` 160 ms for Nemotron, offline full-context for Parakeet; sherpa-onnx greedy search; Zipformer online greedy with 80 ms chunks and 0.8 s endpoint rule; real-time WebSocket uses 80 ms PCM chunks paced to wall clock, `endpointing_ms=800`.
* **Metrics**: Whisper English normalizer WER (primary), simple normalizer WER (secondary), RTF = processing seconds / audio seconds, ×RT, peak process-tree RSS (psutil sampling 4 Hz), peak whole-GPU memory (`nvidia-smi`), latency percentiles from per-event timestamps.
* **Environment**: recorded in each result JSON; summarized in `benchmark/results/SUMMARY.md`.

### 11.2 Full result index

All raw JSON files and logs are under `benchmark/results/`. Consolidation: [`benchmark/results/SUMMARY.md`](benchmark/results/SUMMARY.md). Key runs:

| Result file | What it measures | Headline |
|---|---|---|
| `fw_turbo_libri_fp16.json` | Whisper large-v3-turbo FP16 CUDA, LibriSpeech 200 | 1.88 % WER, RTF 0.0427, RSS 2.2 GB, GPU 3,660 MB |
| `fw_turbo_libri_int8.json` | Same, INT8 | 2.00 % WER, RTF 0.0397, GPU 2,657 MB |
| `fw_small_en_libri_fp16.json` | Whisper small.en FP16, LibriSpeech 200 | 3.10 % WER, RTF 0.0328, RSS 1.2 GB |
| `fw_turbo_earnings22_fp16.json` | Whisper turbo FP16, Earnings22 full | 8.01 % WER, RTF 0.0179, 123.5 s for 115 min |
| `nemo_nemotron_stream_q8_libri.json` | Nemotron streaming Q8_0, LibriSpeech 200 | 2.63 % WER, RTF 0.0407, 0.69 GB RSS |
| `nemo_nemotron_stream_q8_earnings22.json` | Nemotron streaming Q8_0, Earnings22 full | 10.19 % WER (Whisper norm), 19.36 % simple |
| `nemo_nemotron_stream_q8_continuous34.json` | Nemotron streaming Q8_0, 34.5-min continuous | 13.76 % WER, RTF 0.0269, RSS 687 MB, GPU 2,307 MB |
| `nemo_nemotron_ws_libri30.json` | Real-time WebSocket latency, 30 utts | TTFT P50 0.887 s; lag 0.076 s; final P50 1.038 s; WER 2.78 %; 0 late chunks |
| `nemo_parakeet_v3_q8_libri.json` | Parakeet v3 Q8_0 CUDA offline, LibriSpeech 200 | 1.93 % WER, RTF 0.0041 (242.9×), 6.0 s total |
| `nemo_parakeet_v3_q8_earnings22_vad.json` | Parakeet v3 Q8_0 CUDA offline, VAD ≤25 s | 7.15 % WER, RTF 0.0027 (370×), RSS 1.06 GB |
| `nemo_parakeet_v3_q8_earnings22*.json` (full/chunk60/300) | Long-context failure documentation | 14.87 % / 10.69 % / 15.15 % WER with tail truncation |
| `sherpa_parakeet_v3_int8_libri_cpu.json` | Parakeet v3 int8 ONNX CPU 6 threads | 1.88 % WER, RTF 0.0628 (15.9×), RSS 1.22 GB |
| `sherpa_zipformer_kroko_libri_throughput.json` | Zipformer Kroko online CPU throughput | 4.41 % WER, RTF 0.0257 (38.9×), RSS 211 MB |
| `sherpa_zipformer_kroko_libri_realtime30.json` | Zipformer real-time latency 30 utts | TTFT P50 1.476 s; final P50 1.002 s; WER 4.80 % |
| `sherpa_zipformer_kroko_earnings22_throughput.json` | Zipformer Kroko Earnings22 full | 15.33 % WER (Whisper norm), RTF 0.0347 |
| `qwen3_asr_06b_libri50.json` | Qwen3-ASR 0.6B Transformers bf16 CUDA, 50 LibriSpeech utts | 2.26 % WER, RTF 0.1202 (8.3×), RSS 2.72 GB, GPU 3,788 MB |

### 11.3 Negative / diagnostic results worth keeping

1. **Parakeet tail truncation** — on 8 GB GPU, full-context Parakeet TDT 0.6B v3 via NeMo-Speech.cpp dropped tails of long chunks (worst 300 s chunk ended at 219.5 s of audio; whole files lost 25–32 % of words). 60 s chunks fixed most but still truncated 15.6 % of chunks; VAD ≤25 s segments removed the failure and improved Earnings22 WER to 7.15 %. This is a runtime/GPU-memory/model-behavior interaction to respect in the architecture (VAD segmentation for offline models; never raw long files).
2. **Nemotron ITN on Windows** — raw WER 19.36 % vs 10.19 % after Whisper normalization on Earnings22 because numbers/URLs/acronyms are output as spoken words and Windows lacks ITN in v0.3.1. A Voxen ITN layer is required for readable captions, not just for WER.
3. **Zipformer TTFT just misses P90 target** — measured P50 1.476 s / P90 1.526 s from stream start on LibriSpeech; its 1.5 s initial context requirement makes it borderline for the 1.5 s TTFT target, besides its WER and PnC deficits.
4. **Whisper long-form variance** — on Earnings22, faster-whisper turbo per-file WER ranged 3.08 %–19.26 % (simple norm; one file had 455 deletions), showing long-form hallucination/omission risk even for the strongest offline model. VAD/chunking and hallucination guards matter for export mode too.
5. **Concurrent GPU jobs distort resource peaks** — peak GPU total for one Nemotron run showed 7,698 MB because a Parakeet job overlapped briefly; RTF and memory should be read from clean runs (`SUMMARY.md` notes). WER is unaffected by timing contention.

### 11.4 What was NOT tested

* macOS (all models/engines): no Apple Silicon hardware.
* RTX 4060 (non-Ti): benchmarked on RTX 4060 Ti 8 GB.
* whisper.cpp, NeMo Python toolkit, ONNX Runtime CUDA/CoreML EPs, vLLM, WhisperKit, FluidAudio, MLX, NeMo-Speech.cpp macOS Metal/CPU, NeMo-Speech.cpp Vulkan/CPU builds on Windows.
* Qwen3-ASR 1.7B and Qwen3-ASR vLLM streaming (0.6B offline Transformers was measured — see §2.3 and §9 — but 1.7B and streaming remain NOT TESTED; published streaming numbers come from the vendor's vLLM setup).
* Parakeet TDT 0.6B v2, Parakeet TDT 1.1B, Parakeet Unified EN 0.6B, Nemotron 3.5 ASR Streaming, Distil-Whisper.
* Whisper small.en on Earnings22; Q5/Q4 quantizations; Word-level quality metrics besides WER (proper nouns, punctuation, sentence boundary accuracy, hallucinations were inspected qualitatively, not scored).
* End-to-end capture→VAD→UI latency (WASAPI loopback, ScreenCaptureKit, Silero VAD, Tauri/React rendering); audio loss in the capture path; 60-minute real-time soak; thermal throttling; macOS sleep/wake.

### 11.5 Long-session result (34.5 min continuous)

* **Nemotron CLI `--stream` continuous 34.5-min**: wall 55.6 s (RTF 0.0269, 37.2×), 687 MB RSS, 2,307 MB GPU total, WER 13.76 % (Whisper norm; 24.42 % simple norm), no crash; audio tail complete.
* **Real-time WebSocket 34.5-min**: launched with 80 ms chunks paced to wall clock over the full file, but stopped before completion in this research session; **NOT TESTED / no result claimed**. Run `bench_nemo_ws.py --single-wav ...` for the full 34.5 min during the implementation validation gate. The verified continuous result is the unpaced CLI streaming run above; the 60-minute real-time acceptance soak remains to be run.
* **Parakeet VAD segmented full Earnings22 (115 min)** processed in 18.25 s total + 1.06 GB RSS with no failures across 296 segments, demonstrating stateless long-session stability when properly segmented.

---

## 12. Unverified assumptions and unresolved risks

1. **Hardware extrapolation** — all Windows results are on RTX 4060 Ti 8 GB (32 GB RAM), not RTX 4060 8 GB (16 GB RAM). RTX 4060 performance is projected, not measured; memory footprint fits 16 GB system RAM easily (<2.3 GB peak process RSS), but exact latency targets must be re-run.
2. **macOS is entirely unmeasured** — every macOS claim relies on official build availability, published third-party benchmarks, or CPU extrapolation. Base M1 16 GB is the validation floor. Specific unknowns: NeMo-Speech.cpp Metal stability/quality, sherpa-onnx CPU RTF on M1, ScreenCaptureKit audio latency/permission behavior, thermal throttling over 60 min, unified-memory pressure with Zoom/Meet/browser.
3. **Audio capture + VAD + UI latency** are design budgets, not measurements. The 0.887 s TTFT measurement starts at the WebSocket stream, not at WASAPI/ScreenCaptureKit capture or React paint. End-to-end acceptance requires implementing and measuring the full pipeline.
4. **VAD segmentation performance** — energy-VAD segments were generated offline from files; a live Silero VAD may produce different boundaries, latency, and WER. The measured 7.15 % Parakeet Earnings22 result is a strong indicator, not a live result.
5. **Simulated streaming quality/latency** for Whisper LocalAgreement was not implemented/measured here; estimates use measured offline RTF and window/step ratios. Partial-text accuracy and hallucination behavior need a dedicated benchmark before offering Whisper as live mode.
6. **Parakeet TDT v3 vs v2 for English** — NVIDIA's card and sherpa-onnx's FLEURS comparison suggest v2 may be better for English-only; we did not run v2. If v2 wins in Voxen's own test, the primary English model could change (CC-BY-4.0, smaller runtime support via sherpa-onnx; NeMo-Speech.cpp support unverified).
7. **Parakeet Unified EN 0.6B streaming** — architecture looks ideal for cross-platform native streaming, but the ONNX model download did not finish; no Voxen measurement exists. High-priority validation item.
8. **Qwen3-ASR** — 0.6B offline was measured only on 50 LibriSpeech utterances (2.26 % WER, RTF 0.1202, 2.72 GB RSS); 1.7B, Earnings22, long audio, and streaming (vLLM, Linux/CUDA-only) were NOT TESTED. Published vendor streaming numbers use vLLM on data-center GPUs and do not demonstrate a lightweight desktop streaming path.
9. **Noise/music/BGM, British accents, physics/CS terminology, proper nouns, punctuation/casing and sentence boundary accuracy** were not scored; only clean LibriSpeech and Earnings22 were measured. Published noise tables exist only for Parakeet v2 (and Qwen's BGM claims).
10. **60-minute continuous operation** — tested 34.5 min continuous; 60-min soak, memory drift, spool replay, device changes, and sleep/wake not yet tested.
11. **Licenses** — summaries reflect texts fetched on 2026-12-15; NVIDIA Open Model License has conditions (Sections 2–3) requiring legal review; Whisper small.en card metadata mismatch, Kroko CC-BY-SA, and third-party GGUF/ONNX conversions should be reviewed before distribution. Some mirrors/GGUFs are community conversions; prefer official/known mirrors and record hashes.
12. **Benchmark environment quirks** — ModelScope mirrors were used because huggingface.co was unreachable; CUDA 12 DLLs for CTranslate2 came from a local app directory; NeMo-Speech.cpp Windows lacks ITN; Energy VAD is a simple stand-in for Silero VAD; one Earnings22 RTF run overlapped another job; peak GPU readings include desktop baseline. All are documented in `benchmark/README.md`.
13. **Version drift** — model/framework versions checked 2026-12-15 (NeMo-Speech.cpp v0.3.1, sherpa-onnx 2.0.4, whisper.cpp 1.9.6, faster-whisper 1.2.1, Qwen3-ASR 0.0.6). Re-run benchmarks after upgrading.

---

## 13. Recommended models and configuration

### 13.1 Required comparison table

WER column = **LibriSpeech test-clean WER** unless marked otherwise; “M” = measured this study (200-utterance sample, Whisper normalizer), “P” = official published card value. Memory = model file / peak RSS measured or published; Latency = measured native streaming or expected adapter behavior; N/A = no data.

| Model | Streaming | WER | Windows CUDA | Mac Metal | Memory | Latency | License |
|---|---|---|---|---|---|---|---|
| **Whisper Large-v3-Turbo** | None native; Simulated (rolling window/LocalAgreement) | **1.88 % M** (LS clean); **8.01 % M** Earnings22 | ✓ faster-whisper FP16/INT8 verified; ○ whisper.cpp CUDA build | ○ WhisperKit Core ML (ANE) ~9.6–10.4× RT third-party; whisper.cpp Metal; ✗ faster-whisper | CT2 1.62 GB; RSS 2.2 GB; GPU ≈2.3 GB FP16 / ≈1.3 GB INT8 | Offline RTF 0.043; simulated TTFT ≈1–2 s, stable ≈2–4 s (estimate, not measured live) | MIT |
| **Whisper Small.en** | None native; Simulated | 3.10 % M; 3.05 % P | ✓ faster-whisper FP16 verified | ○ WhisperKit/whisper.cpp/MLX | 484 MB; RSS 1.2 GB; GPU ≈0.75 GB | Offline RTF 0.033; simulated only | MIT (HF card metadata Apache-2.0) |
| **Parakeet TDT 0.6B v3** | None (offline); Simulated via VAD segments | **1.93 % M** NeMo-Speech Q8; **1.88 % M** sherpa int8 CPU; P: 1.93 clean / 3.59 other / 11.42 Earnings22 | ✓ NeMo-Speech.cpp CUDA Q8_0 verified; ✓ sherpa-onnx CPU int8 verified | ○ NeMo-Speech.cpp Metal (N/T); △ FluidAudio Core ML (N/T) | 642–714 MB; RSS 0.9–1.2 GB; GPU ≈1.3 GB | Offline RTF 0.0027 (370×) CUDA VAD; 0.063 CPU; finalization ≈ endpoint (0.4–0.8 s) + inference | CC-BY-4.0 |
| **Parakeet TDT 1.1B** | None (offline) | 1.39 % P clean / 2.62 % other; AMI 15.90 / Earnings22 14.65 P | ○ NeMo Python only; ✗ NeMo-Speech.cpp (TDT not supported) | ✗ (no Metal runtime) | ~1.1 B weights; not measured | Not tested; heavy Python runtime | CC-BY-4.0 |
| **Parakeet TDT 0.6B v2** (additional) | None (offline); Simulated VAD | 1.69 % P clean / 3.19 % other; Earnings22 11.15 P; avg 6.05 P | ○ sherpa-onnx int8 (export exists; N/T); △ NeMo-Speech.cpp not listed | ○ sherpa-onnx CPU (N/T); △ Core ML community | ONNX int8 tarball ~482 MB; RSS not measured | Expected same class as v3 (RTF ~0.003–0.06); N/T | CC-BY-4.0 |
| **Zipformer series** (Kroko 65.7 M / icefall) | **Native** online streaming | 4.41 % M clean (Kroko); 15.33 % M Earnings22; 3.94 % test-clean / 9.17 % other third-party | ✓ sherpa-onnx CPU verified; △ ORT CUDA not tested | ✗ native; △ CoreML EP | 72 MB ONNX; RSS 211 MB | TTFT P50 1.476 s / P90 1.526 s M; final P50 1.002 s; RTF 0.026 CPU | Apache-2.0 (icefall/code); **Kroko CC-BY-SA 4.0** |
| **Qwen3-ASR 0.6B** | Offline; **Native streaming only via vLLM** | 2.11 % P clean / 4.55 % other; **2.26 % M** (50 LS utts); FLEURS-en 4.39 P; streaming 2.54/6.27 P | ✓ Transformers bf16 CUDA verified (offline); ○ vLLM via WSL2; ✗ lightweight desktop streaming | ✗ official; △ MLX community offline | 1.88 GB safetensors; RSS 2.72 GB; GPU ≈2.5 GB | **Measured offline RTF 0.1202 (8.3×)** on RTX 4060 Ti; streaming only vLLM (N/T) | Apache-2.0 |
| **Qwen3-ASR 1.7B** | Same | **1.63 % P** clean / 3.38 % other; Earnings not reported; streaming 1.95/4.51 P | ○ Transformers CUDA (N/T); ○ vLLM via WSL2 | ✗ official; △ MLX community | 4.70 GB safetensors + overhead | Not tested; expected heavier than 0.6B | Apache-2.0 |
| **Parakeet Unified EN 0.6B** (additional) | **Native** buffered streaming 160–2080 ms | 1.63 % P clean; 5.91 % avg offline / 6.29 % avg at 1.12 s | ○ NeMo/sherpa-onnx ONNX (N/T) | ○ sherpa CPU / △ CoreML community (N/T) | ~501 MB int8 tar; not measured | Algorithmic 160 ms min (vendor); N/T | NVIDIA Open Model License |
| **Nemotron Speech Streaming EN 0.6B** (additional) | **Native** cache-aware 80/160/560/1120 ms | **2.63 % M** clean; **10.19 % M** Earnings22; 2.32 % P clean at 1.12 s | ✓ NeMo-Speech.cpp CUDA Q8_0 verified | ○ NeMo-Speech.cpp Metal archive (N/T) | 700 MB; RSS 0.63–0.69 GB; GPU ≈1.0–1.4 GB | **TTFT P50 0.887 s / P90 1.143 s M**; lag 0.076 s; final P50 1.038 s | NVIDIA Open Model License |
| **Nemotron 3.5 ASR Streaming 0.6B** (additional) | **Native** 80 ms–1 s, 40 langs | English WER not tabulated in card; N/T | ○ NeMo-Speech.cpp CUDA (default model; N/T) | ○ NeMo-Speech.cpp Metal (N/T) | Similar 0.6B GGUF class | Controllable 80 ms–1 s (vendor); N/T | NVIDIA Open Model License |

Legend: `N/T` and `—` indicate **N/A** (not tested or unavailable data) for this study; `M` = measured here, `P` = official published, `○` = documented but not executed, `✓` = executed in this study, `✗` = unsupported, `△` = experimental/partial. WER is LibriSpeech test-clean unless another metric is shown in the cell.

### 13.2 Three explicit recommendations

#### Recommendation A — Best Windows Configuration (RTX 4060 8 GB)

* **Live engine:** `NeMoSpeechEngine` (Rust FFI to **NeMo-Speech.cpp v0.3.1 C ABI**, CUDA backend) + **Nemotron Speech Streaming EN 0.6B Q8_0 GGUF**, 160 ms chunks, endpointing 800 ms (configurable 400–800 ms), VAD used for endpointing/silence gating (not decoding).
* **Accuracy/export companion:** same runtime + **Parakeet TDT 0.6B v3 Q8_0 GGUF**, run only on **VAD-segmented utterances ≤25 s** (measured 7.15 % Earnings22, 1.93 % LibriSpeech, RTF 0.0027). Use it for batch transcripts, “finalize with best accuracy”, and as fallback if Nemotron fails. Validate **Parakeet TDT 0.6B v2** (CC-BY-4.0, better published English WER) via sherpa-onnx int8 as an English-first upgrade candidate in Phase 2.
* **Optional third engine:** faster-whisper **Whisper large-v3-turbo FP16** (or INT8 if VRAM is shared) for users who want Whisper export/fallback; never advertise it as native streaming.
* **Quantization:** Q8_0 for Nemotron/Parakeet; FP16/INT8 for Whisper. No Q4 default.
* **Why:** best measured mix of accuracy, native low latency, memory, and Rust/C++ integration; no Python on the critical path.

#### Recommendation B — Best macOS Configuration (Apple Silicon 16 GB)

* **Ship-first stable configuration:** **sherpa-onnx (CPU, Rust `sherpa-rs`) + Parakeet TDT 0.6B v3 int8 ONNX with VAD segmentation** (≤25 s, endpoint 400–800 ms; optional short overlapping drafts). Components are verified on Windows CPU (1.88 % WER, RTF 0.063 on a desktop i5, 1.2 GB RSS) and sherpa-onnx publishes macOS arm64 builds; memory fits 16 GB with large headroom; weights are CC-BY-4.0.
* **Preferred upgrade to unify with Windows (validate on base M1 first):** **NeMo-Speech.cpp `macos-aarch64-metal` + Nemotron Speech Streaming EN 0.6B Q8_0** — official Metal build, same model/engine/C ABI as Windows; gate on base M1 16 GB: TTFT P50 ≤1.5 s, final P90 ≤4 s, RSS/GPU ≤3 GB, 60-min soak, no sleep/wake or device-change crashes. If it passes, make it the macOS default.
* **Native-streaming alternate to test in the same gate:** **sherpa-onnx + Parakeet Unified EN 0.6B int8 streaming (560 ms/240 ms)** — English, PnC, native streaming, same Rust/ONNX stack; model download not completed here (NOT TESTED).
* **Offline/high-accuracy mode only:** **WhisperKit Core ML large-v3-turbo (quantized, ANE)** for batch/export and possibly simulated captions on higher-end Macs; not the base-M1 live default.

#### Recommendation C — Best Cross-Platform Architecture

* **Use one common model/engine family with platform-specific backends, not different default models per platform.** Primary target: **NeMo-Speech.cpp C ABI in Rust** on both platforms with **Nemotron Streaming EN 0.6B Q8_0**, CUDA on Windows and Metal on macOS; the only platform difference is the compiled backend archive. This gives identical event semantics, identical model artifacts, one set of benchmarks to maintain, and a single C API to bind.
* **Mandatory fallback behind the same `AsrEngine` trait:** **sherpa-onnx + Parakeet TDT 0.6B v3 int8** (CPU/ONNX, verified components, low risk on macOS). The registry selects it automatically if Metal validation fails or at runtime on backend errors.
* **Do not** adopt one-model-per-platform as the default strategy (e.g., Nemotron only on Windows, Whisper only on Mac): it doubles model validation, event reconciliation, and QA surface for no accuracy benefit. Keep per-platform *backends* and fallbacks, not per-platform product semantics.

### 13.3 Direct answers to the seven questions

1. **Should Whisper Large-v3-Turbo be the initial default?**
   **No.** It is the best measured Earnings22 model (8.01 %) and ties Parakeet on LibriSpeech (1.88 %), but it is offline-only. Making it live requires simulated streaming with repeated inference, higher latency, reconciliation complexity, and a poor fit for base Apple Silicon. Ship **Nemotron Streaming EN** as the Windows live default (and macOS if Metal validates); offer Whisper turbo as an optional accuracy/export engine.

2. **Is native streaming ASR necessary?**
   **Yes for Voxen's primary live path.** Native streaming is the only way found to hit TTFT ≤1.5 s P50 and stable-text targets with low, bounded compute on both target classes (measured 0.887 s TTFT, 0.076 s inference lag, 0.027 continuous RTF for Nemotron). Simulated streaming is acceptable for optional offline engines or fallback, but must be labelled and budgeted (5–15× compute for Whisper; VAD pause-dependent latency for Parakeet).

3. **Is Parakeet a good low-latency alternative?**
   **Yes, with a precise distinction.** Parakeet TDT 0.6B (v3 Q8_0 or int8 ONNX) is outstanding as a fast, accurate *offline/VAD-chunked* engine (7.15 % Earnings22, 1.88–1.93 % LibriSpeech, RTF 0.0027–0.063) and is the best cross-platform fallback. For native low latency, use **Parakeet Unified EN 0.6B streaming** (not tested) or **Nemotron Streaming EN** (tested, Parakeet-family cache-aware FastConformer-RNNT). Parakeet TDT 1.1B is not a practical low-latency alternative due to runtime/compatibility limits and worse conversational WER.

4. **Is Qwen3-ASR suitable for the target hardware?**
   **Not for v1 as the default.** Accuracy/robustness and Apache-2.0 licensing are attractive, and 0.6B offline measured 2.26 % WER on 50 LibriSpeech utterances — but at RTF 0.1202 (8.3×), 2.72 GB RSS and 3,788 MB GPU total via a PyTorch/Transformers stack, and official streaming still requires Linux/CUDA vLLM. Model files are 1.9–4.7 GB; no lightweight Windows/macOS desktop runtime exists yet. Revisit in Phase 4 if sherpa-onnx Qwen3-ASR ONNX export or another C++/Rust runtime matures; 0.6B is more plausible than 1.7B on 8 GB VRAM/16 GB unified memory.

5. **Should Voxen support multiple ASR engines?**
   **Yes — via the pluggable `AsrEngine` abstraction — but ship only two in the first release** (NeMo-Speech/Nemotron primary + sherpa-onnx/Parakeet fallback/accuracy) and optionally Whisper as a third later. Supporting many engines immediately multiplies packaging, licensing, and QA cost without improving the core product; the architecture must make adding engines cheap, not force every engine into v1.

6. **Which architecture is easiest to maintain?**
   **A single native C++/ggml runtime with a C ABI (NeMo-Speech.cpp) bound directly from Rust, one model event schema, and no Python sidecars in the default path** is easiest to maintain and package. If macOS Metal does not pass validation, **sherpa-onnx + Parakeet int8** is the simplest fully cross-platform Rust/ONNX stack (one runtime on both OSes, CPU-only, no CUDA/Metal packaging). Avoid maintaining Python + vLLM + Qwen/Whisper sidecars as the primary path, and avoid complex LocalAgreement reconciliation unless an exact-accuracy Whisper mode is demanded.

7. **Which approach offers the best balance of accuracy, latency, and reliability?**
   **Windows:** NeMo-Speech.cpp CUDA + **Nemotron Streaming EN 0.6B Q8_0** for live captions, with Parakeet TDT v3 Q8_0 VAD-segmented as the accuracy/finalization companion (and optional Whisper turbo for export). **macOS:** sherpa-onnx CPU + Parakeet v3 int8 as the verified baseline, upgraded to NeMo-Speech.cpp Metal + Nemotron if base-M1 validation passes, plus WhisperKit offline. This combination maximizes measured accuracy (Parakeet/Whisper ~1.9 % LS; Parakeet 7.15 % Earnings22), measured latency (Nemotron 0.89 s TTFT), measured resource use (<1.2 GB RSS; ≤1.4 GB incremental VRAM), and reliability (VAD segmentation, no long-file truncation, one active engine).

---

## 14. Development roadmap

| Phase | Weeks | Deliverables | Exit criteria |
|---|---|---|---|
| **0 — Validation gates** | 1–2 | (a) Rust FFI spike to `nemo_speech_asr_c` on Windows CUDA; (b) WASAPI loopback capture prototype + Silero VAD + injectable timeline; (c) macOS base-M1 gate: NeMo-Speech.cpp Metal + Nemotron Q8_0 vs sherpa-onnx + Parakeet v3 int8 vs Parakeet Unified 560 ms; (d) ScreenCaptureKit audio prototype; (e) 60-min real-time soak harness; (f) re-run benchmarks on exact RTX 4060 | Windows: TTFT P50 ≤1.5 s, final P90 ≤4 s, 0 dropped frames, 60-min stable, RSS/VRAM within budget. macOS: one of Metal-Nemotron / sherpa-Parakeet / sherpa-Unified meets targets on base M1 16 GB and survives 60 min + sleep/wake. |
| **1 — Windows MVP** | 3–6 | `voxen-core` Rust: capture → ring → resample → VAD → scheduler → `NemoSpeechEngine` → reconciler → events/SQLite; Tauri commands and transcript UI; model registry/downloader with checksums and licenses; WASAPI loopback source picker; diagnostics/metrics panel | Real-time captioning of system audio for 60 min with 0 audio loss; native partials/finals rendered; settings persist; no Python dependency; crash-free device-change test |
| **2 — macOS parity** | 7–10 | ScreenCaptureKit capture + permission onboarding; `SherpaOnnxEngine` (Rust `sherpa-rs` or C FFI) + Parakeet v3 int8 VAD adapter; optionally `NemoSpeechEngine` Metal if gate passed; signed/notarized universal build; unified memory/thermal monitoring | macOS base M1 16 GB runs live captions ≥30 min (target 60), meets TTFT/finalization targets, ≤3 GB Voxen memory, permission denial/regrant handled |
| **3 — Accuracy companion & polish** | 11–14 | Parakeet VAD-segmented finalize/export mode; Word timestamps UI; ITN/number formatting post-processor; glossary/hotword boosting (`speech_contexts`); optional Whisper engine adapter (faster-whisper Windows / WhisperKit offline Mac); transcript export (TXT/SRT/VTT/JSON); dedup/revision hardening; battery/thermal tuning | Export WER verified on internal domain sets; no confirmed-text rewrites; P90 targets hold under load; license notices complete |
| **4 — Extensibility & future** | 15+ | Evaluate Parakeet TDT v2 English, Parakeet Unified, Nemotron 3.5, sherpa-onnx Qwen3-ASR ONNX; benchmark CI (re-run on hardware matrix); optional translation asynchronously consuming finals; diarization/speaker labels; plugin SDK for engines | Model swap without app update; CI benchmarks reproducible; new engine added via trait without UI changes |

**Top risks to retire early:** (1) macOS Metal runtime maturity; (2) base M1 CPU/thermal headroom; (3) WASAPI loopback silence/device-change edge cases; (4) long-session memory/backlog leaks; (5) NVIDIA Open Model License compliance; (6) Whisper simulated-streaming QA burden if enabled.

---

## 15. Sources

Primary sources consulted directly (2026-12-15). Hugging Face was unreachable from the benchmark network; model cards were read through ModelScope mirrors of the official repositories and cross-checked against official GitHub/PDF where noted.

**Models & model cards**
* Whisper repository, model card and LICENSE (MIT): https://github.com/openai/whisper · https://github.com/openai/whisper/blob/main/model-card.md
* Whisper large-v3-turbo model card (MIT; 809 M, 4 decoder layers): https://huggingface.co/openai/whisper-large-v3-turbo (mirror read: https://www.modelscope.cn/models/openai-mirror/whisper-large-v3-turbo)
* Whisper small.en model card (3.05 % LibriSpeech test-clean; Apache-2.0 metadata): https://huggingface.co/openai/whisper-small.en (mirror: https://www.modelscope.cn/models/openai-mirror/whisper-small.en)
* Parakeet TDT 0.6B v3 card (CC-BY-4.0, WER table, 25 languages): https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3 (mirror: https://www.modelscope.cn/models/nv-community/parakeet-tdt-0.6b-v3) · paper https://arxiv.org/abs/2509.14128
* Parakeet TDT 0.6B v2 card (CC-BY-4.0, English WER + noise tables): https://huggingface.co/nvidia/parakeet-tdt-0.6b-v2 (mirror: https://www.modelscope.cn/models/nv-community/parakeet-tdt-0.6b-v2)
* Parakeet TDT 1.1B card (CC-BY-4.0): https://huggingface.co/nvidia/parakeet-tdt-1.1b (mirror: https://www.modelscope.cn/models/nv-community/parakeet-tdt-1.1b)
* Parakeet Unified EN 0.6B card (NVIDIA Open Model License, 160–2080 ms): https://huggingface.co/nvidia/parakeet-unified-en-0.6b (mirror: https://www.modelscope.cn/models/nv-community/parakeet-unified-en-0.6b)
* Nemotron Speech Streaming EN 0.6B card (NVIDIA Open Model License, 80/160/560/1120 ms): https://huggingface.co/nvidia/nemotron-speech-streaming-en-0.6b (mirror: https://www.modelscope.cn/models/nv-community/nemotron-speech-streaming-en-0.6b)
* Nemotron 3.5 ASR Streaming 0.6B card: https://huggingface.co/nvidia/nemotron-3.5-asr-streaming-0.6b (mirror: https://www.modelscope.cn/models/nv-community/nemotron-3.5-asr-streaming-0.6b)
* Qwen3-ASR repository, README, streaming/eval tables: https://github.com/QwenLM/Qwen3-ASR · technical report https://arxiv.org/abs/2601.21337 · models https://www.modelscope.cn/models/Qwen/Qwen3-ASR-0.6B and `.../Qwen3-ASR-1.7B`
* Kroko-ASR community model card (CC-BY-SA community models; commercial models separate): https://www.modelscope.cn/models/Banafo/Kroko-ASR · sherpa-onnx package: https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06.tar.bz2
* sherpa-onnx Parakeet TDT 0.6B v3 package README (int8/fp32, long-audio limitation, FLEURS comparison): https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2

**Inference engines & documentation**
* NeMo-Speech.cpp repository, C API header, install/CLI/API/BENCHMARK docs: https://github.com/NVIDIA/NeMo-Speech.cpp · https://github.com/NVIDIA/NeMo-Speech.cpp/blob/main/docs/api.md · https://github.com/NVIDIA/NeMo-Speech.cpp/blob/main/include/nemo_speech/asr.h · https://github.com/NVIDIA/NeMo-Speech.cpp/blob/main/BENCHMARK.md
* NeMo Speech repository (NeMo 3.0, streaming models): https://github.com/NVIDIA-NeMo/Speech
* sherpa-onnx repository and docs: https://github.com/k2-fsa/sherpa-onnx · Zipformer transducer docs: https://k2-fsa.github.io/sherpa/onnx/pretrained_models/online-transducer/zipformer-transducer-models.html
* faster-whisper repository (CTranslate2, CUDA 12/cuDNN 9, VAD, batched): https://github.com/SYSTRAN/faster-whisper
* CTranslate2 documentation: https://opennmt.net/CTranslate2/
* whisper.cpp repository (Metal, Core ML, CUDA, Vulkan, quantization, stream example): https://github.com/ggml-org/whisper.cpp
* ONNX Runtime execution providers: https://onnxruntime.ai/docs/execution-providers/
* vLLM (Qwen3-ASR day-0 support; Linux/CUDA): https://docs.vllm.ai/
* WhisperKit repository (MIT; moved to argmax-oss-swift): https://github.com/argmaxinc/argmax-oss-swift · FluidAudio: https://github.com/FluidInference/FluidAudio (Apache-2.0) · MLX: https://github.com/ml-explore/mlx

**Licenses**
* NVIDIA Open Model License Agreement (Last Modified 2025-10-24): https://www.nvidia.com/en-us/agreements/enterprise-software/nvidia-open-model-license/
* CC-BY-4.0: https://creativecommons.org/licenses/by/4.0/legalcode.en · CC-BY-SA-4.0: https://creativecommons.org/licenses/by-sa/4.0/legalcode.en
* Apache-2.0: https://www.apache.org/licenses/LICENSE-2.0 · MIT: https://opensource.org/license/mit
* OpenAI Whisper LICENSE: https://github.com/openai/whisper/blob/main/LICENSE

**Datasets & benchmarks**
* LibriSpeech (OpenSLR 12; CC-BY-4.0): https://www.openslr.org/12 · ModelScope mirror https://www.modelscope.cn/datasets/openslr/librispeech_asr
* Earnings22-Cleaned-AA (Artificial Analysis AA-WER v2; cleaned subset of Earnings-22/ESB): https://www.modelscope.cn/datasets/ArtificialAnalysis/Earnings22-Cleaned-AA
* Open ASR Leaderboard protocol/normalizer context: https://github.com/huggingface/open_asr_leaderboard · Whisper English normalizer source: https://github.com/openai/whisper/tree/main/whisper/normalizers
* Silero VAD: https://github.com/snakers4/silero-vad

**Third-party / community performance references (not Voxen measurements)**
* WhisperKit large-v3-turbo on M1 Pro 32 GB (~10.4× RT ANE; whisper.cpp Metal ~6×): Dmitriev, “Choosing the Compute Unit for On-Device Speech Recognition,” Zenodo preprint https://zenodo.org/records/21440910
* Quantized WhisperKit turbo on M1 Mac mini (~9.6× RT): https://huggingface.co/DictionLabs/whisperkit-coreml
* Kroko English streaming WER community numbers (3.94 % test-clean / 9.17 % other): ESP32-P4 streaming transducer paper/community reports (search-result summary; treat as third-party, not Voxen measurement)

---

*End of report. Raw measurements: `benchmark/results/`. Architecture: `architecture/ASR_ENGINE_DESIGN.md`. Compatibility: `architecture/COMPATIBILITY_MATRIX.md`.*
