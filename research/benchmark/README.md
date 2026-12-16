# Voxen ASR Benchmark Suite

Reproducible benchmark harness used for the Voxen research report (`../ASR_MODEL_EVALUATION.md`). Everything here lives under `research/`; no product code is modified.

## Layout

```
research/benchmark/
├── README.md                 # this file
├── scripts/
│   ├── common.py                  # normalization, WER, resource sampler, result writer
│   ├── prepare_datasets.py        # LibriSpeech + Earnings22 → 16 kHz mono WAV + manifests
│   ├── make_earnings_chunks.py    # fixed 300 s chunks (negative control)
│   ├── make_vad_segments.py       # energy-VAD segments ≤25 s with 250 ms pad
│   ├── bench_faster_whisper.py    # CTranslate2 CUDA/CPU offline
│   ├── bench_nemo_cli.py          # NeMo-Speech.cpp CLI offline/stream
│   ├── bench_nemo_ws.py           # NeMo-Speech.cpp realtime WebSocket latency
│   ├── bench_sherpa_offline.py    # sherpa-onnx offline transducer (Parakeet int8)
│   ├── bench_sherpa_streaming.py  # sherpa-onnx OnlineRecognizer (Zipformer)
│   ├── bench_qwen_asr.py          # Qwen3-ASR (qwen-asr Transformers backend)
│   ├── recompute_wer.py           # recompute all WER with official Whisper normalizer
│   └── make_summary.py            # build results/SUMMARY.md from raw JSON
├── results/                  # raw JSON + logs (one JSON per run) + SUMMARY.md
├── datasets/                 # downloaded data, manifests, prepared WAVs
├── models/                   # downloaded model weights (excluded from version control if large)
├── tools/                    # NeMo-Speech.cpp release archive, qwen-asr wheel
├── third_party/              # Whisper English normalizer (MIT) + librosa stub for qwen-asr
└── logs/                     # download logs, service logs
```

## Recorded environment (all ✓ measurements)

| Item | Value |
|---|---|
| OS | Windows 11 10.0.26300 (target is Windows 11) |
| CPU | Intel Core i5-13400F, 10 cores / 16 logical threads |
| RAM | 32 GB (target machine is 16 GB) |
| GPU | NVIDIA GeForce RTX 4060 Ti 8 GB, compute capability 8.9 (**not** the target RTX 4060; both have 8 GB but 4060 Ti has more SMs/bandwidth) |
| NVIDIA driver | 616.92 |
| Python | 3.12.16 (isolated venv), 3.14.6 (faster-whisper / qwen envs) |
| faster-whisper / CTranslate2 | 1.2.1 / 4.8.1 |
| sherpa-onnx | 2.0.4 |
| ONNX Runtime | 1.29.0 |
| NeMo-Speech.cpp | v0.3.1 Windows x86_64 CUDA (official release archive) |
| Qwen3-ASR package | 0.0.6, transformers 4.57.6 |
| macOS | **No macOS hardware available — every macOS result is NOT TESTED** |

GPU memory reported by `nvidia-smi` is **whole-GPU used memory**, including the Windows desktop and other apps (~1.3 GB baseline on this machine). Incremental model working set ≈ reported peak − 1.3 GB. RSS is the benchmark process tree peak.

## Datasets

All inputs are public; downloads were done from ModelScope mirrors because `huggingface.co` was unreachable from the benchmark network.

### LibriSpeech test-clean (clean read American English)

* Source mirror: `openslr/librispeech_asr` on ModelScope, file `all/test.clean/0000.parquet` (350 MB, 2620 utterances).
* Deterministic sample: `prepare_datasets.py` seeds `random.Random(20261215)`, selects 200 utterances across the corpus, writes 16 kHz mono PCM16 WAVs and `datasets/librispeech_subset/manifest.json` (24.3 min, 3,955 reference words).

### Earnings22-Cleaned-AA (real-world corporate earnings calls; non-native accents, numbers, multi-speaker, finance/tech terminology)

* Dataset card: https://www.modelscope.cn/datasets/ArtificialAnalysis/Earnings22-Cleaned-AA (mirror of the Artificial Analysis AA-WER v2 cleaned subset of Earnings-22 from ESB).
* 6 MP3 calls (14–22 min each, 115.0 min total, 16,082 reference words) + `earnings22_cleaned_aa_v1.jsonl` references.
* `prepare_datasets.py` decodes to 16 kHz mono WAV and builds:
  * `datasets/earnings22/manifest.json` — full files;
  * `datasets/continuous_30min/continuous_34min.wav` — concatenation of calls `4474955` + `4483046` (2,067.7 s = 34.5 min) with full reference transcript.

### VAD segments

* `make_vad_segments.py` uses an adaptive energy threshold (20 ms frames, speech = RMS > max(floor+12 dB, −45 dBFS), 160 ms gap closure, 80 ms blip removal), cuts at pauses to segments ≤25 s, adds 250 ms padding, and emits `datasets/earnings22_vad/` (296 segments, average 22.8 s). This mimics Voxen's VAD-segmented offline path and avoids mid-word cuts.
* `make_earnings_chunks.py` produces fixed 300 s and 60 s chunks used to expose long-context truncation.

### WER normalization

Two normalizers are computed for every result (`recompute_wer.py` rewrites the JSON files):

1. **Primary — official Whisper English normalizer** (`openai/whisper` `normalizers/english.py` + `english.json`, copied to `third_party/whisper_normalizer/`, MIT). It lowercases, strips punctuation, expands/standardizes numbers (e.g., “two thousand twenty one” → “2021”), removes fillers (“uh”, “um”), normalizes contractions and British/American spellings. This is the normalizer used by the Hugging Face Open ASR Leaderboard, making numbers broadly comparable to published WER where evaluation data match.
2. **Secondary — simple normalizer** in `common.py`: NFKC lowercase, punctuation removed, apostrophes removed, whitespace collapsed. Saved as `wer_simple_normalizer`. This deliberately does **not** reconcile number words vs digits, which is why Nemotron’s Windows build (no ITN) shows much higher simple-normalizer WER on Earnings22.

`edit_stats` uses `jiwer.process_words` (rapidfuzz Levenshtein with backtrace counts); corpus WER = (S+D+I)/N over all words.

## Environment setup

```bash
# 1) Main benchmark venv (sherpa-onnx, metrics, data prep)
python3.12 -m venv research/benchmark/.venv
research/benchmark/.venv/Scripts/python -m pip install -U \
  sherpa-onnx soundfile numpy scipy jiwer psutil pyarrow pandas websockets requests more-itertools regex

# 2) faster-whisper env (CUDA-enabled CTranslate2; on this machine an existing conda env "dl")
#    pip install faster-whisper psutil
# On Windows CTranslate2 also needs CUDA 12 cuBLAS + cuDNN 9 DLLs on PATH:
#   cublas64_12.dll, cublasLt64_12.dll, cudnn*64_9.dll
#   (this machine used the copy in D:/app/Davinci; alternatively install the NVIDIA redistributables)
# Workaround for duplicate OpenMP runtimes in the conda env: KMP_DUPLICATE_LIB_OK=TRUE

# 3) Qwen3-ASR env (Python 3.14 inheriting CUDA Torch from "dl"; 0.6B Transformers benchmark run; 1.7B/vLLM streaming NOT TESTED)
#    wheel from PyPI + transformers==4.57.6, accelerate, tokenizers==0.22.2, huggingface-hub<1.0,
#    librosa stub in third_party/qwen_stubs (no numba wheel for Python 3.14)
```

## Commands used

All commands start from the repository root (`<repo-root>`).

```bash
# Datasets
research/benchmark/.venv/Scripts/python research/benchmark/scripts/prepare_datasets.py
research/benchmark/.venv/Scripts/python research/benchmark/scripts/make_earnings_chunks.py
research/benchmark/.venv/Scripts/python research/benchmark/scripts/make_vad_segments.py

# faster-whisper (run with the CUDA env's python; add CUDA DLL dir to PATH)
PATH="/d/app/Davinci:$PATH" KMP_DUPLICATE_LIB_OK=TRUE <py> research/benchmark/scripts/bench_faster_whisper.py \
  --model research/benchmark/models/fw-turbo --device cuda --compute-type float16 \
  --manifest research/benchmark/datasets/librispeech_subset/manifest.json --key utterances \
  --out results/fw_turbo_libri_fp16.json
# variants: --model fw-small-en ; --compute-type int8_float16 ; --manifest datasets/earnings22/manifest.json --key files

# NeMo-Speech.cpp (BIN = research/benchmark/tools/nemo-speech/nemo-speech-0.3.1-windows-x86_64-cuda/bin/nemo-speech.exe)
python research/benchmark/scripts/bench_nemo_cli.py --exe "$BIN" \
  --model research/benchmark/models/gguf/parakeet-tdt-0.6b-v3.q8_0.gguf \
  --manifest research/benchmark/datasets/librispeech_subset/manifest.json --key utterances \
  --mode offline --device cuda:0 --out results/nemo_parakeet_v3_q8_libri.json
# Nemotron streaming: --model .../nemotron-speech-streaming-en-0.6b.q8_0.gguf --mode stream (manifests: libri, earnings22, vad, or --single-wav)
# Realtime WebSocket latency (starts its own `nemo-speech serve`):
python research/benchmark/scripts/bench_nemo_ws.py --exe "$BIN" --model ...q8_0.gguf --device cuda:0 \
  --manifest research/benchmark/datasets/librispeech_subset/manifest.json --key utterances --limit 30 \
  --port 8094 --out results/nemo_nemotron_ws_libri30.json
# Continuous real-time: add --single-wav datasets/continuous_30min/continuous_34min.wav --text-file .../transcript.txt

# sherpa-onnx Parakeet int8 offline (CPU)
python research/benchmark/scripts/bench_sherpa_offline.py \
  --model-dir research/benchmark/models/sherpa/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8 \
  --manifest research/benchmark/datasets/librispeech_subset/manifest.json --key utterances \
  --num-threads 6 --out results/sherpa_parakeet_v3_int8_libri_cpu.json

# sherpa-onnx Zipformer native streaming
python research/benchmark/scripts/bench_sherpa_streaming.py \
  --model-dir research/benchmark/models/sherpa/sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06 \
  --manifest research/benchmark/datasets/librispeech_subset/manifest.json --key utterances \
  --mode throughput --num-threads 4 --out results/sherpa_zipformer_kroko_libri_throughput.json
# real-time latency: --mode realtime --limit 30
# Earnings22: --manifest datasets/earnings22/manifest.json --key files --mode throughput

# Qwen3-ASR (needs the librosa stub on PYTHONPATH; run from the .venv-qwen interpreter)
PYTHONPATH=research/benchmark/third_party/qwen_stubs research/benchmark/.venv-qwen/Scripts/python.exe \
  research/benchmark/scripts/bench_qwen_asr.py --model-dir research/benchmark/models/qwen3-asr-0.6b \
  --manifest research/benchmark/datasets/librispeech_subset/manifest.json --key utterances --limit 50 \
  --device cuda:0 --dtype bfloat16 --out results/qwen3_asr_06b_libri50.json

# Recompute WER with the official Whisper normalizer and build the summary
python research/benchmark/scripts/recompute_wer.py
python research/benchmark/scripts/make_summary.py
```

### Model downloads used

| Model | Source used | Size |
|---|---|---|
| faster-whisper large-v3-turbo (CT2) | ModelScope `pengzhendong/faster-whisper-large-v3-turbo` | 1,618 MB `model.bin` |
| faster-whisper small.en (CT2) | ModelScope `Systran/faster-whisper-small.en` | 484 MB `model.bin` |
| Parakeet TDT 0.6B v3 Q8_0 GGUF | ModelScope `nv-community/parakeet-tdt-0.6b-v3` (official mirror) | 714 MB |
| Nemotron Speech Streaming EN 0.6B Q8_0 GGUF | ModelScope `nv-community/nemotron-speech-streaming-en-0.6b` | 700 MB |
| NeMo-Speech.cpp v0.3.1 Windows CUDA | GitHub release `NVIDIA/NeMo-Speech.cpp` tag `v0.3.1` | 508.6 MB zip |
| sherpa-onnx Parakeet TDT 0.6B v3 int8 | GitHub release `k2-fsa/sherpa-onnx` tag `asr-models` | 488 MB tar.bz2 |
| sherpa-onnx streaming Zipformer EN Kroko 2025-08-06 | same release | 57 MB tar.bz2 |
| Qwen3-ASR 0.6B (BF16 safetensors) | ModelScope `Qwen/Qwen3-ASR-0.6B` | 1,876 MB |

The Parakeet Unified 560 ms streaming ONNX tarball download did not complete during the session; it is **NOT TESTED** (see evaluation report).

## Reproducibility notes and caveats

* **Hardware mismatch**: the target Windows GPU is an RTX 4060 8 GB; measurements here are from an RTX 4060 Ti 8 GB. Relative rankings and memory footprints transfer; absolute latency/RTF must be re-measured on the exact RTX 4060.
* **macOS**: no Apple Silicon machine was available. Do not treat macOS performance estimates from third-party blogs as Voxen measurements.
* **Timestamp of results**: all runs were executed on 2026-12-15 with the versions listed above.
* **Concurrency**: one benchmark (Nemotron streaming over Earnings22 full files) ran while a short-lived Parakeet chunk job overlapped for part of the run; its WER is unaffected, its RTF is slightly pessimistic and is superseded by the clean 34.5-minute CLI run for throughput. All latency runs (`bench_nemo_ws`, `bench_sherpa_streaming --mode realtime`) were executed without concurrent GPU/CPU benchmarks.
* **Resource sampling**: `nvidia-smi` polling at 4 Hz reports total GPU memory, not per-process VRAM; GPU total includes the ~1.3 GB Windows desktop baseline. RSS includes the Python/CLI process tree.
* **Long-form finding**: NeMo-Speech.cpp Parakeet TDT v3 on 8 GB GPU silently truncated tails of some 60–300 s chunks (e.g., last word at 219.5 s for a 300 s chunk). Results for Parakeet on Earnings22 are therefore reported both for full files/chunks (to document the failure) and for 25 s VAD segments (the recommended Voxen path).
* **Qwen3-ASR**: 0.6B offline inference was measured via the Transformers backend on 50 LibriSpeech utterances (`qwen3_asr_06b_libri50.json`: 2.26 % WER, RTF 0.1202, 2.72 GB RSS, 3,788 MB GPU total). Qwen3-ASR 1.7B and vLLM streaming were NOT TESTED; published Qwen streaming numbers are vendor figures.
* Raw per-item transcripts are stored in every result JSON (`records[].ref`, `records[].text`) so WER can be recomputed without re-running models.

See `results/SUMMARY.md` for the consolidated tables generated from the raw JSON.
