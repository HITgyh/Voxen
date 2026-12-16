# Benchmark Results Summary (generated from raw JSON)

All numbers below are **actual measurements** on the machine in `../README.md` (Windows 11, RTX 4060 Ti 8 GB, i5-13400F, 32 GB RAM) unless explicitly marked NOT TESTED. WER uses the official Whisper English normalizer; simple-normalizer WER is in parentheses where it differs materially.

```json
{
  "date_utc": "2026-12-15T10:22:58Z",
  "platform": "Windows-11-10.0.26300-SP0",
  "python": "3.14.6",
  "processor": "Intel64 Family 6 Model 191 Stepping 2, GenuineIntel",
  "cpu_count_logical": 16,
  "ram_total_gib": 31.84,
  "gpu": "NVIDIA GeForce RTX 4060 Ti, 616.92, 8188, 3535"
}
```

## Throughput and accuracy

| Benchmark | Audio (min) | WER % (Whisper norm) | WER % (simple) | RTF | ×RT | Peak RSS MB | Peak GPU MB (total) |
|---|---:|---:|---:|---:|---:|---:|---:|
| Whisper large-v3-turbo \| faster-whisper FP16 CUDA \| LibriSpeech 200 | 24.3 | 1.88 | 2.23 | 0.0427 | 23.4 | 2200 | 3660 |
| Whisper large-v3-turbo \| faster-whisper INT8 (int8_float16) CUDA \| LibriSpeech 200 | 24.3 | 2.00 | 2.40 | 0.0397 | 25.2 | 2209 | 2657 |
| Whisper small.en \| faster-whisper FP16 CUDA \| LibriSpeech 200 | 24.3 | 3.10 | 3.36 | 0.0328 | 30.5 | 1196 | 2084 |
| Whisper large-v3-turbo \| faster-whisper FP16 CUDA \| Earnings22 full files | 115.0 | 8.01 | 11.44 | 0.0179 | 55.9 | 2316 | 3661 |
| Nemotron Streaming EN 0.6B \| NeMo-Speech.cpp Q8_0 CUDA --stream (160 ms) \| LibriSpeech 200 | 24.3 | 2.63 | 2.73 | 0.0407 | 24.6 | 690 | 2452 |
| Nemotron Streaming EN 0.6B \| NeMo-Speech.cpp Q8_0 CUDA --stream (160 ms) \| Earnings22 full files | 115.0 | 10.19 | 19.36 | 0.0574 | 17.4 | 1530 | 7698 |
| Nemotron Streaming EN 0.6B \| NeMo-Speech.cpp Q8_0 CUDA --stream (160 ms) \| 34.5 min continuous | 34.5 | 13.76 | 24.42 | 0.0269 | 37.2 | 687 | 2307 |
| Parakeet TDT 0.6B v3 \| NeMo-Speech.cpp Q8_0 CUDA offline \| LibriSpeech 200 | 24.3 | 1.93 | 2.05 | 0.0041 | 242.9 | 916 | 4702 |
| Parakeet TDT 0.6B v3 \| NeMo-Speech.cpp Q8_0 CUDA offline \| Earnings22 full files (negative control) | 115.0 | 14.87 | 15.86 | 0.0097 | 103.2 | 1403 | 5847 |
| Parakeet TDT 0.6B v3 \| NeMo-Speech.cpp Q8_0 CUDA offline \| Earnings22 300 s chunks (negative control) | 115.0 | 15.15 | 16.12 | 0.0077 | 129.2 | 930 | 7406 |
| Parakeet TDT 0.6B v3 \| NeMo-Speech.cpp Q8_0 CUDA offline \| Earnings22 60 s chunks (negative control) | 115.0 | 10.69 | 12.64 | 0.0029 | 343.0 | 722 | 3642 |
| Parakeet TDT 0.6B v3 \| NeMo-Speech.cpp Q8_0 CUDA offline \| Earnings22 VAD segments ≤25 s | 112.6 | 7.15 | 11.69 | 0.0027 | 370.2 | 1058 | 2665 |
| Parakeet TDT 0.6B v3 \| sherpa-onnx int8 ONNX CPU (6 threads) \| LibriSpeech 200 | 24.3 | 1.88 | 1.97 | 0.0628 | 15.9 | 1221 | 2781 |
| Zipformer Kroko 65.7M \| sherpa-onnx online CPU throughput \| LibriSpeech 200 | 24.3 | 4.41 | 4.58 | 0.0257 | 38.9 | 211 | 1483 |
| Zipformer Kroko 65.7M \| sherpa-onnx online CPU realtime \| LibriSpeech 30 utts | 4.8 | 4.80 | 5.51 | 1.1059 | 0.9 | 206 | 2497 |
| Zipformer Kroko 65.7M \| sherpa-onnx online CPU throughput \| Earnings22 full files | 115.0 | 15.33 | 24.44 | 0.0347 | 28.8 | 434 | 2499 |
| Qwen3-ASR 0.6B \| qwen-asr Transformers bf16 CUDA offline \| LibriSpeech 50 utts | 8.2 | 2.26 | 2.72 | 0.1202 | 8.3 | 2721 | 3788 |

Notes:
- RTF for real-time paced runs is ~1.0 by construction; throughput figures are unpaced compute RTF.
- Nemotron Earnings22 full-files RTF is slightly pessimistic because a short Parakeet chunk job overlapped part of the run; WER is unaffected. The clean 34.5-min run is RTF 0.0269.
- Peak GPU total includes ~1.3 GB Windows desktop baseline.
- Parakeet full-file/60 s/300 s rows are negative controls documenting long-context tail truncation in this runtime/GPU; use the VAD row for accuracy.
- Zipformer outputs are lower-case without punctuation/capitalization; WER normalization strips punctuation/case, so this table does not penalize its missing PnC. In the product it requires a punctuation/casing post-processor.

## Latency (real-time paced)

| Run | Mode | TTFT p50 / p90 (s) | Inference lag p50 / p90 (s) | Text complete after speech end p50 / p90 (s) | Final event after audio end p50 / p90 (s) | Send lag max (s) | Dropped/late chunks |
|---|---|---:|---:|---:|---:|---:|---:|
| Nemotron Streaming EN 0.6B, NeMo-Speech.cpp WS | native 160 ms | 0.887 / 1.143 | 0.076 / 0.077 | -0.078 / 0.122 | 1.038 / 1.052 | 0.000 | 0 |
| Zipformer Kroko, sherpa-onnx CPU | native streaming, 80 ms chunks, 0.8 s endpoint | 1.476 / 1.526 | — | 0.474 / 0.970 | 1.002 / 1.008 | n/a (in-process) | 0 |

Definitions: **TTFT** is wall time from stream start to first non-empty delta (includes the model's initial ~0.72 s chunk and leading clip silence). **Inference lag** is event wall time minus `audio_processed` (processing delay beyond real time). **Text complete after speech end** is the last non-empty delta minus original clip duration (negative = text finished before the file's trailing silence ended). **Final event after audio end** includes the configured endpoint silence (800 ms) plus inference lag.

## Not tested / unmeasured

- macOS / Apple Silicon base M1–M4 16 GB: **NOT TESTED** (no hardware); all macOS figures are published or third-party and labelled as such in the evaluation report.
- RTX 4060 (non-Ti): **NOT TESTED**; this report used RTX 4060 Ti 8 GB.
- whisper.cpp, NVIDIA NeMo Python, ONNX Runtime CUDA/CoreML EPs, vLLM, WhisperKit, FluidAudio, MLX: **NOT TESTED** here.
- Qwen3-ASR 1.7B and vLLM streaming: **NOT TESTED**; Qwen3-ASR 0.6B offline Transformers was measured on 50 LibriSpeech utterances (see table).
- Parakeet TDT 0.6B v2, Parakeet TDT 1.1B, Parakeet Unified EN 0.6B, Nemotron 3.5 ASR Streaming, Whisper small.en Earnings22, Q5/Q4 quantizations: **NOT TESTED**.
- WASAPI loopback capture latency, ScreenCaptureKit capture latency, Silero VAD latency, Tauri/React render latency, 60-minute soak: **NOT TESTED** (pipeline still to be implemented; design budgets in the architecture document).

