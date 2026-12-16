# Voxen — ASR Research & Technical Evaluation (Research Phase)

Isolated research output for Voxen (*Listen locally. Transcribe instantly.*). No product application code was started and no files outside `research/` were modified.

## Deliverables

| File | Contents |
|---|---|
| [`ASR_MODEL_EVALUATION.md`](ASR_MODEL_EVALUATION.md) | Full report: executive summary, model overview, English accuracy, native vs simulated streaming, engine compatibility, Windows RTX 4060 (tested on 4060 Ti) and Apple Silicon 16 GB analysis, quantization, end-to-end latency, memory, licenses, actual benchmark results, unverified assumptions, recommendations, roadmap |
| [`architecture/ASR_ENGINE_DESIGN.md`](architecture/ASR_ENGINE_DESIGN.md) | Unified Rust `AsrEngine` interface, adapters, audio pipeline (WASAPI loopback / ScreenCaptureKit), transcript event model, threading, error recovery, performance monitoring |
| [`architecture/COMPATIBILITY_MATRIX.md`](architecture/COMPATIBILITY_MATRIX.md) | Verified/documented/experimental/unsupported model × backend × platform combinations and explicit incompatibilities |
| [`benchmark/README.md`](benchmark/README.md) | Reproducible benchmark suite, environment, dataset/model downloads, commands, caveats |
| [`benchmark/scripts/`](benchmark/scripts/) | Datasets preparation, faster-whisper, NeMo-Speech.cpp (CLI + WebSocket), sherpa-onnx (offline + streaming), Qwen3-ASR, WER recomputation, summary generation |
| [`benchmark/results/`](benchmark/results/) | Raw JSON per run, logs, model cards, `SUMMARY.md` |
| [`benchmark/results/SUMMARY.md`](benchmark/results/SUMMARY.md) | Generated tables of all measured results |

## Headline measured results (Windows 11, RTX 4060 Ti 8 GB — target RTX 4060 and all macOS NOT TESTED)

| Configuration | LibriSpeech 200 WER | Earnings22 WER | RTF | Peak RSS | Peak GPU (total) |
|---|---:|---:|---:|---:|---:|
| Nemotron Streaming EN 0.6B Q8_0 · NeMo-Speech.cpp CUDA (native 160 ms) | 2.63 % | 10.19 % | 0.0407 (24.6×); 0.0269 continuous | 690 MB | 2,452 MB |
| Parakeet TDT 0.6B v3 Q8_0 · NeMo-Speech.cpp CUDA offline, VAD ≤25 s | 1.93 % | 7.15 % | 0.0027 (370×) | 1,058 MB | 2,665 MB |
| Parakeet TDT 0.6B v3 int8 · sherpa-onnx CPU (6 threads) | 1.88 % | not run | 0.0628 (15.9×) | 1,221 MB | CPU only |
| Whisper large-v3-turbo FP16 · faster-whisper CUDA | 1.88 % | 8.01 % | 0.0427 (23.4×) | 2,200 MB | 3,660 MB |
| Whisper large-v3-turbo INT8 · faster-whisper CUDA | 2.00 % | not run | 0.0397 (25.2×) | 2,209 MB | 2,657 MB |
| Whisper small.en FP16 · faster-whisper CUDA | 3.10 % | not run | 0.0328 (30.5×) | 1,196 MB | 2,084 MB |
| Zipformer Kroko 65.7 M · sherpa-onnx CPU native streaming | 4.41 % | 15.33 % | 0.0257 (38.9×) | 211 MB | CPU only |
| Qwen3-ASR 0.6B · qwen-asr Transformers bf16 CUDA (50 LS utts) | 2.26 % (50-utt subset) | not run | 0.1202 (8.3×) | 2,721 MB | 3,788 MB |

**Real-time latency** (Nemotron Streaming EN 0.6B, NeMo-Speech.cpp WebSocket, 30 LibriSpeech utterances, 80 ms chunks paced to real time, 800 ms endpoint):
TTFT **P50 0.887 s / P90 1.143 s**; inference lag **P50 0.076 s / P90 0.077 s**; final event after audio end **P50 1.038 s / P90 1.052 s**; WER 2.78 %; 0 late audio chunks.

**Long-form finding:** Parakeet TDT v3 via NeMo-Speech.cpp silently truncated tails of long chunks on the 8 GB GPU (whole Earnings22 files 14.87 % WER; 300 s chunks 15.15 %; 60 s chunks 10.69 %; ≤25 s VAD segments **7.15 %**). Offline models must be segmented at silences.

## Three recommendations (details in report §13)

* **A — Windows:** NeMo-Speech.cpp CUDA + **Nemotron Streaming EN 0.6B Q8_0** for live captions; **Parakeet TDT 0.6B v3 Q8_0** over VAD segments (≤25 s) for accuracy/export; optional Whisper large-v3-turbo via faster-whisper for offline/export.
* **B — macOS:** **sherpa-onnx CPU + Parakeet TDT 0.6B v3 int8 + VAD** as the stable baseline (components verified on Windows CPU; macOS build documented); upgrade to **NeMo-Speech.cpp Metal + Nemotron** if base-M1 validation passes; **Parakeet Unified 560/240 ms streaming** and **WhisperKit Core ML** as validation/offline candidates. All macOS performance is **NOT TESTED**.
* **C — Cross-platform:** one primary engine/model (NeMo-Speech.cpp + Nemotron Q8_0) with platform backends CUDA/Metal behind the Rust `AsrEngine` trait, and sherpa-onnx + Parakeet v3 int8 as the mandatory portable fallback. Do not make Whisper large-v3-turbo the live default; do not target Qwen3-ASR as the v1 engine (0.6B offline measured 8.3× RT / 2.7 GB RSS; streaming only via vLLM).

## Explicitly NOT TESTED

* All macOS / Apple Silicon measurements (no hardware).
* Exact RTX 4060 (tested on RTX 4060 Ti 8 GB).
* Qwen3-ASR 1.7B and Qwen3-ASR streaming (vLLM). 0.6B offline Transformers was measured on 50 LibriSpeech utterances: 2.26 % WER, RTF 0.1202, 2.72 GB RSS, 3,788 MB GPU total.
* whisper.cpp, NeMo Python, ONNX Runtime CUDA/Core ML EPs, vLLM, WhisperKit, FluidAudio, MLX.
* Parakeet TDT v2/1.1B, Parakeet Unified, Nemotron 3.5, Whisper small.en Earnings22, Q5/Q4 quantizations.
* Capture→VAD→UI end-to-end latency, audio-loss behavior in the capture path, and a 60-minute soak (design and benchmark plan provided).
