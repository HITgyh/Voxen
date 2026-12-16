# Voxen — ASR Model / Inference Backend Compatibility Matrix

Status: Research deliverable · 2026-12-15
Evidence labels:

| Label | Meaning |
|---|---|
| **✓ Verified** | Actually executed in this study on the recorded machine/version (see `../benchmark/results/`) |
| **○ Documented** | Officially documented by the project/model card; not executed here |
| **△ Experimental / partial** | Works only with caveats, community builds, extra conversion, or known slow paths |
| **✗ Unsupported** | Not available or contradicted by primary documentation |
| **N/T** | Not tested in this study (no hardware or out of scope) |

Test machine for ✓: Windows 11 10.0.26300, Intel Core i5-13400F (10 cores / 16 threads), 32 GB RAM, NVIDIA GeForce RTX 4060 Ti 8 GB (compute 8.9), driver 616.92. No macOS hardware was available; every macOS entry is ○ / △ / N/T and must be validated on the target Apple Silicon 16 GB machine.

---

## 1. Model × runtime support

Legend for cells: **first token = streaming capability** (`N` native, `S` simulated/adapter, `—` offline only); **second = verification** (✓/○/△/✗/N/T).

### 1.1 Whisper family

| Model | whisper.cpp | faster-whisper / CTranslate2 | NeMo | ONNX Runtime / sherpa-onnx | vLLM | Core ML (WhisperKit) | MLX | License (code / weights) |
|---|---|---|---|---|---|---|---|---|
| **Whisper large-v3-turbo** (809 M, 99 langs) | S ○ (GGML; Metal, Core ML encoder, CUDA, Vulkan; `whisper-stream` rolling window) | S ✓ (CUDA FP16/INT8 verified on RTX 4060 Ti; CPU ○; **no Metal/MPS**) | ✗ (not a NeMo native model) | S ○ (sherpa-onnx offline Whisper ONNX; not tested) | ✗ | S ○ (WhisperKit Core ML; ANE/GPU; community M1 numbers ~9.6–10.4× RT) | S ○ (mlx-whisper; GPU via Metal) | MIT (code + weights; HF card MIT) |
| **Whisper small.en** (244 M, English) | S ○ (GGML, Core ML encoder, Metal/CUDA/Vulkan) | S ✓ (CUDA FP16 verified; INT8 ○; CPU ○) | ✗ | S ○ (sherpa-onnx offline Whisper small.en) | ✗ | S ○ (WhisperKit) | S ○ | MIT per OpenAI repo; HF card metadata says Apache-2.0 (permissive discrepancy) |
| **Distil-Whisper large-v3** (optional, 756 M, English) | S ○ | S ○ (README supported) | ✗ | S ○ (sherpa tarball exists) | ✗ | S ○ | S ○ | MIT (verify checkpoint) |

### 1.2 NVIDIA Parakeet / Nemotron family

| Model | NeMo (Python) | NeMo-Speech.cpp (C++/ggml, C API) | sherpa-onnx (ONNX) | Transformers | Core ML / MLX | License (weights) |
|---|---|---|---|---|---|---|
| **Parakeet TDT 0.6B v3** (600 M, 25 European langs, PnC, timestamps) | — ○ (CUDA; offline) | — ✓ (Windows CUDA, Q8_0 GGUF; **offline only**, verified) | — ✓ (int8 ONNX, CPU 6 threads; offline only) | — ○ (library_name: transformers) | — △ (community CoreML/FluidAudio; Parakeet family supported by FluidAudio) | **CC-BY-4.0** |
| **Parakeet TDT 0.6B v2** (600 M, English, PnC, timestamps) | — ○ | — △ (not in the v0.3.1 supported list; same TDT architecture but unsupported — do not assume) | — ○ (int8 tarball exists; stronger English per sherpa FLEURS comparison) | — ○ | — △ | **CC-BY-4.0** |
| **Parakeet TDT 1.1B** (1.1 B, English, lower-case, no PnC) | — ○ (CUDA; original runtime) | — ✗ (v0.3.1 supports **Parakeet CTC 1.1B**, not TDT 1.1B) | — ✗/△ (no official export found) | — ○ | — △ | **CC-BY-4.0** |
| **Parakeet Unified EN 0.6B** (offline + buffered streaming 160–2080 ms, English, PnC) | N ○ (streaming via buffered RNN-T script; 160 ms min latency) | ✗ (not in v0.3.1 supported list) | N ○ (int8 ONNX variants for 560/240/1120 ms streaming + non-streaming; download not completed here) | N ○ | N △ (community Core ML package exists; not verified) | **NVIDIA Open Model License** |
| **Nemotron Speech Streaming EN 0.6B** (cache-aware FastConformer-RNNT, English, PnC, 80/160/560/1120 ms) | N ○ (cache-aware streaming script) | **N ✓** (Windows CUDA, Q8_0 GGUF; verified CLI --stream, 34.5-min continuous, WebSocket realtime; macOS Metal build ○, not tested) | ✗ (no official export found) | N ○ (Transformers ≥ 5.13) | N △ (MLX/CoreML community only) | **NVIDIA Open Model License** (distribution notice required) |
| **Nemotron 3.5 ASR Streaming 0.6B** (40 languages, streaming, PnC) | N ○ | N ○ (CLI default model; index lists it; not downloaded/benchmarked here) | ✗ | N ○ | N △ | **NVIDIA Open Model License** |
| **Parakeet CTC 1.1B** (English) | — ○ | — ○ (listed supported in NeMo-Speech.cpp) | — ○ | — ○ | — △ | CC-BY-4.0 (verify card) |

### 1.3 Zipformer (icefall / k2-fsa)

| Model | icefall / sherpa-onnx online | sherpa-onnx offline | NeMo | CUDA | Core ML / ANE | License |
|---|---|---|---|---|---|---|
| **Zipformer / Zipformer2 streaming transducers** (e.g., `streaming-zipformer-en-2023-06-26`, 20M variants, Kroko 2025 65.7 M) | **N ✓** (sherpa-onnx 2.0.4 Python/C++/Rust; verified Kroko on CPU: 4.41% WER LS-clean, RTF 0.026 throughput; real-time tested) | — ✓/○ (offline Zipformer transducers/CTC exist) | ✗ | △ (ONNX Runtime CUDA builds possible; not verified; upstream sherpa examples target CPU) | ✗ native; △ ONNX Runtime CoreML EP (community reports slower and higher memory for Parakeet; not verified for Zipformer) | Code Apache-2.0; icefall English models Apache-2.0 (verify each checkpoint); **Kroko community models CC-BY-SA 4.0** (attribution "Speech recognition by Kroko"; commercial models separate) |

### 1.4 Qwen3-ASR

| Model | qwen-asr Transformers backend | vLLM backend (streaming) | sherpa-onnx offline | ONNX/GGUF community | Core ML / MLX | License |
|---|---|---|---|---|---|---|
| **Qwen3-ASR 0.6B** (52 langs/dialects) | — ○ (CUDA/CPU; official; package pinned transformers 4.57.6; N/T GPU run here) | **N ○** (Linux/CUDA; official streaming only here; no batch/timestamps in streaming; Windows native not official, WSL2) | — ○ (`OfflineRecognizer.from_qwen3_asr` exists in sherpa-onnx 2.0.4; ONNX export not verified/obtained) | — △ (community GGUF/MLX; not official desktop runtime) | — △ (MLX community; batch only) | **Apache-2.0** |
| **Qwen3-ASR 1.7B** (52 langs/dialects) | — ○ | N ○ | — ○ | — △ | — △ | **Apache-2.0** |

Notes:
- Qwen3-ASR official docs: streaming inference is **only available with the vLLM backend** and does not support batch inference or timestamps. Transformers backend is offline only. Do not label Transformers-based Qwen3-ASR as streaming.
- Session/streaming models from NVIDIA (Nemotron, Parakeet Unified) use **NVIDIA Open Model License** (commercial use allowed; redistribution must include a copy of the agreement and the notice “Licensed by NVIDIA Corporation under the NVIDIA Open Model License”). Parakeet TDT 0.6B v2/v3 are CC-BY-4.0 instead.

---

## 2. Model × engine × platform matrix (desktop focus)

Columns: **Win CUDA** (Windows + NVIDIA GPU), **Win CPU**, **macOS Metal/ANE**, **macOS CPU**, **Native streaming**, **Quantizations available**, **Rust/FFI path**.

| Model | Win CUDA | Win CPU | macOS Metal / ANE | macOS CPU | Native streaming | Quantizations | Rust/FFI integration |
|---|---|---|---|---|---|---|---|
| Whisper large-v3-turbo | ✓ faster-whisper FP16/INT8; ○ whisper.cpp CUDA build | ○ faster-whisper INT8; ○ whisper.cpp | ○ WhisperKit Core ML (ANE/GPU), whisper.cpp Metal, MLX; △ faster-whisper (no Metal) | ○ faster-whisper (slow), whisper.cpp | ✗ (S via rolling window/LocalAgreement) | FP16, INT8 (CT2); Q5/Q8 GGML; Core ML palettized (WhisperKit) | whisper.cpp C API / `whisper-rs`; faster-whisper Python sidecar (no official Rust binding); WhisperKit Swift |
| Whisper small.en | ✓ faster-whisper FP16 | ○ INT8 | ○ WhisperKit/whisper.cpp/MLX | ○ | ✗ (S) | same as above | same |
| Parakeet TDT 0.6B v3 | ✓ NeMo-Speech.cpp Q8_0 CUDA | ✓ NeMo-Speech.cpp CPU (○); ✓ sherpa-onnx int8 CPU | ○ NeMo-Speech.cpp Metal (untested); △ FluidAudio Core ML (not tested) | ✓-class sherpa-onnx int8 CPU (tested on Windows CPU; Mac N/T) | ✗ (offline; S via VAD segments) | GGUF Q8_0 (official); ONNX int8/fp32; NeMo FP32/BF16 | **NeMo-Speech.cpp C ABI (`nemo_speech_asr_c`) — bindgen-able**; sherpa-onnx C API / `sherpa-rs` |
| Parakeet TDT 0.6B v2 | △ NeMo-Speech.cpp (not listed); ○ NeMo PyTorch | ○ sherpa-onnx int8 | ○ NeMo-Speech.cpp Metal (not listed for v2) | ○ sherpa-onnx int8 | ✗ | same | same |
| Parakeet TDT 1.1B | ○ NeMo PyTorch only | △ NeMo CPU | ✗ (no Metal runtime) | △ NeMo CPU | ✗ | FP32/BF16 | Python only (heavy) |
| Parakeet Unified EN 0.6B | ○ NeMo (streaming); ○ sherpa-onnx ONNX | ○ sherpa-onnx int8 streaming | △ CoreML community; ○ NeMo Metal? (NeMo no Metal) | ○ sherpa-onnx int8 | **N** (160 ms buffered min; 560/240/1120 ms ONNX variants) | ONNX int8; NeMo FP32/BF16 | sherpa-onnx C API / `sherpa-rs`; NeMo Python |
| Nemotron Speech Streaming EN 0.6B | **✓ NeMo-Speech.cpp Q8_0 CUDA** (160 ms; measured) | ○ NeMo-Speech.cpp CPU (vendor benchmark 6× RT on desktop CPU) | ○ NeMo-Speech.cpp Metal build (official archive; N/T) | ○ NeMo-Speech.cpp CPU; NeMo Python CPU | **N** (cache-aware; 80/160/560/1120 ms) | GGUF Q8_0 official; Q4_K community mirror; NeMo FP32/BF16 | **NeMo-Speech.cpp C ABI** (stream push/next/finish, word times, confidence, language) |
| Nemotron 3.5 ASR Streaming 0.6B | ○ NeMo-Speech.cpp CUDA (listed default; N/T) | ○ NeMo-Speech.cpp CPU | ○ NeMo-Speech.cpp Metal (N/T) | ○ | **N** (40 langs) | GGUF Q8_0 etc | NeMo-Speech.cpp C ABI |
| Zipformer streaming (Kroko / icefall) | △ ORT CUDA not tested; CPU ✓ verified | **✓ sherpa-onnx CPU** (Kroko: 4.41% LS-clean; RTF 0.026) | ✗ native; △ ORT CoreML EP | ✓ sherpa-onnx CPU | **N** (online transducer) | ONNX int8/fp32 | sherpa-onnx C API / `sherpa-rs` |
| Qwen3-ASR 0.6B / 1.7B | ○ qwen-asr Transformers (offline; N/T); ○ vLLM (offline+stream) via WSL2 | △ Transformers CPU (slow) | △ MLX community (offline); ✗ official Core ML/Metal PyTorch path | △ Transformers CPU | **N only via vLLM** (Linux/CUDA); otherwise ✗ | BF16 safetensors; community GGUF/MLX/INT4 | No lightweight Rust binding; Python sidecar or sherpa-onnx offline ONNX (untested) |

---

## 3. Inference engine matrix (desktop properties)

| Engine | Version checked | License (code) | Windows | macOS | Accelerators | Native streaming | Strengths for Voxen | Known limitations |
|---|---|---|---|---|---|---|---|---|
| **NeMo-Speech.cpp** | v0.3.1 (2026-12-02); nightly 2026-12-12 | Apache-2.0 | ✓ CUDA verified; CPU/Vulkan builds | ○ Metal/CPU official archives (N/T) | CUDA, Metal, Vulkan, CPU | ✓ (Nemotron, Nemotron 3.5); offline Parakeet TDT v3 / CTC | C ABI, ggml, single binary, low memory, 160 ms streaming, Q8_0 GGUF, word timestamps, endpointing | Young project (~294 stars), macOS unverified here, limited model list, Windows lacks text normalization/ITN in v0.3.1, C API no official Rust crate yet |
| **sherpa-onnx** | 2.0.4 (2026-12-09) | Apache-2.0 | ✓ CPU verified; CUDA builds ○ | ○ CPU; Core ML EP △ | CPU, optional CUDA; ORT EPs | ✓ online transducer; offline Parakeet | Mature cross-platform, Rust bindings, int8 ONNX, tiny memory, many models incl. Zipformer/Parakeet/Whisper/Qwen3-ASR offline | Zipformer accuracy/PnC weak; Parakeet offline only; Core ML EP not recommended; Qwen3-ASR export unverified |
| **faster-whisper / CTranslate2** | faster-whisper 1.2.1; CT2 4.8.1 | MIT | ✓ CUDA FP16/INT8 verified; CPU ○ | CPU only; **no Metal/MPS** ✗ | CUDA, CPU | ✗ (S via external LocalAgreement) | Best Whisper speed on NVIDIA; simple API; Silero VAD; batched; INT8 near-lossless | Python/sidecar stack; CUDA 12 + cuDNN 9 DLLs required on Windows; no Apple GPU; not streaming |
| **whisper.cpp** | v1.9.6 (2026-11-23) | MIT | ○ CUDA/Vulkan/CPU builds | ○ Metal, Core ML encoder, CPU | Metal, Core ML, CUDA, Vulkan, CPU | ✗ (`whisper-stream` is rolling-window pseudo-streaming) | Self-contained C/C++, quantized GGML, strong Apple support, Rust bindings | No native streaming; hallucination on silence without VAD; CUDA build needs toolkit; performance not measured here |
| **NVIDIA NeMo toolkit** | 3.x (repo split 2026) | Apache-2.0 | ○ CUDA | CPU only ✗ GPU | CUDA, CPU | ✓ for cache-aware models; scripts required | Reference implementation, fine-tuning, latest models, timestamps/PnC | Heavy Python/PyTorch stack; not suitable for lightweight Tauri runtime; Windows/macOS packaging pain |
| **ONNX Runtime** | 1.29.0 | MIT | ✓ CPU via sherpa; CUDA EP ○ | CPU ✓-class; CoreML EP △ | CPU, CUDA, CoreML, DirectML, TensorRT | Model-dependent | Portable, quantized, embedded via sherpa-onnx | Model export required; Core ML EP slow/high-memory in community reports; no streaming semantics itself |
| **vLLM** | 0.14.0 (Qwen docs) | Apache-2.0 | △ WSL2/community; not official native Windows | ✗ (no CUDA/Metal) | CUDA Linux | ✓ Qwen3-ASR streaming | Only official Qwen3-ASR streaming path; high throughput | Server-class dependency, GPU memory reservation, Linux-first, not lightweight desktop |
| **Core ML / WhisperKit / FluidAudio** | WhisperKit ○; FluidAudio ○ | WhisperKit MIT (`argmaxinc/argmax-oss-swift`, formerly `argmaxinc/WhisperKit`); FluidAudio Apache-2.0 | ✗ (Apple only) | ○ ANE/GPU/CPU | ANE, Metal GPU, CPU | ✗ for Whisper; FluidAudio Parakeet streaming state depends on model (N/T) | Excellent Apple Silicon efficiency; WhisperKit proven on M1 ANE (~9.6–10.4× RT for turbo) | macOS/iOS only; separate Swift stack from Rust; conversion/packaging; not verified here |
| **MLX / mlx-whisper / parakeet-mlx** | community | MIT (MLX) | ✗ | ○ Metal GPU | Metal | ✗ generally (batch; community streaming not official) | Fast on Apple Silicon; easy Python use | Python dependency; not lightweight; no official Qwen/Parakeet streaming |
| **CUDA** | 12.x for CT2; 13.x for Torch/NeMo-Speech | proprietary | ✓ | ✗ | NVIDIA GPU | — | Mature on target RTX 4060 | DLL/runtime management; VRAM headroom on 8 GB; no macOS |

---

## 4. Quantization compatibility

| Scheme | Whisper (faster-whisper/CT2) | Whisper (whisper.cpp) | Parakeet v3 / Nemotron (NeMo-Speech.cpp) | Parakeet v3 (sherpa-onnx) | Qwen3-ASR | Zipformer (sherpa-onnx) | Verified in this study |
|---|---|---|---|---|---|---|---|
| **FP32** | `float32` (CPU) | F32 GGML | NeMo FP32 (not C++ GGUF) | fp32 ONNX package | BF16 safetensors | fp32 ONNX | ○ (not primary) |
| **FP16 / BF16** | `float16` (CUDA) ✓ | F16 GGML ○ | NeMo BF16 (not GGUF) | — | BF16 ✓-class (model format) | — | ✓ Whisper turbo/small.en FP16 on CUDA |
| **INT8** | `int8_float16` ✓ / `int8` CPU ○ | — (uses Q8) | — | int8 ONNX ✓ | community INT8/FP8 ○ | int8 ONNX ✓ | ✓ faster-whisper INT8 (LS: +0.12 pp vs FP16); ✓ sherpa Parakeet int8; ✓ zipformer int8 |
| **Q8_0** | — | Q8_0 ○ | **Q8_0 GGUF official ✓** | — | community GGUF △ | — | ✓ Parakeet v3 Q8_0, Nemotron Q8_0 (CUDA) |
| **Q5 / Q5_0 / Q5_1** | — | Q5_0/Q5_1 ○ | not provided officially | — | community △ | — | N/T |
| **Q4 / Q4_K** | — | Q4_0/Q4_1 ○ | Q4_K community mirror for Nemotron △ | — | community △ | — | N/T (not recommended for accuracy-first default) |

Notes:
- INT8 in CTranslate2 (`int8_float16`), ONNX int8 (sherpa-onnx), Q8_0 GGUF (ggml/NeMo-Speech.cpp), and Q8_0 GGUF for LLM-style Qwen are **different quantizers**; do not transfer WER deltas between them.
- Our measured INT8 delta for Whisper large-v3-turbo on 200 LibriSpeech utterances was +0.12 percentage points WER (1.88% → 2.00% with Whisper normalizer) with a large VRAM reduction; this is small but measurable. Accuracy-first default remains FP16 where VRAM allows, or Q8_0/INT8 where memory/bandwidth demands it (Parakeet/Nemotron 0.6B Q8_0 performed well).
- Long-context/offline caveat: Parakeet TDT 0.6B v3 Q8_0 via NeMo-Speech.cpp truncated tails on long chunks on the 8 GB GPU (see evaluation §12); chunking at pauses is mandatory regardless of quantization.

---

## 5. Explicitly unsupported or experimental combinations

| Combination | Status | Evidence / consequence |
|---|---|---|
| faster-whisper / CTranslate2 on Apple Metal/MPS | **✗ Unsupported** | CTranslate2 supports CUDA and CPU only; macOS runs CPU (slow). Use whisper.cpp, WhisperKit, or MLX instead. |
| vLLM on native Windows / macOS | **✗ Unsupported** (Windows via WSL2/community only; no macOS GPU) | Qwen3-ASR streaming requires vLLM; therefore Qwen3-ASR has no lightweight native streaming path on Windows/macOS desktops today. |
| Qwen3-ASR Transformers backend streaming | **✗ Unsupported** | Official docs: streaming inference only with vLLM backend; also no batch/timestamps in streaming. |
| NeMo Python toolkit GPU on macOS | **✗ Unsupported** | No CUDA/Metal acceleration path for NeMo in this desktop context; CPU only and heavy. |
| Parakeet TDT 1.1B on NeMo-Speech.cpp | **✗ Unsupported** | v0.3.1 supports Parakeet **CTC** 1.1B, not TDT 1.1B. |
| Parakeet Unified EN 0.6B on NeMo-Speech.cpp v0.3.1 | **✗ Not listed** | Supported list: Nemotron 3.5, Nemotron Speech Streaming EN, Parakeet TDT 0.6B v3, Parakeet CTC 1.1B. Use NeMo or sherpa-onnx ONNX for Unified. |
| Parakeet TDT 0.6B v2 on NeMo-Speech.cpp v0.3.1 | **△ Unverified** | Not in supported list; do not assume same runtime despite similar architecture. Verify or use sherpa-onnx/NeMo. |
| Parakeet TDT 0.6B v3 on macOS NeMo-Speech.cpp Metal | **△ Experimental (N/T)** | Official `macos-aarch64-metal` archive exists; model is listed supported; no Apple Silicon numbers published in repo. Must test on 16 GB base M1 before shipping. |
| sherpa-onnx Core ML execution provider for Parakeet | **△ Experimental / discouraged** | Community reports Core ML EP slower and several times more memory than CPU; default CPU. Not tested here. |
| Qwen3-ASR 0.6B/1.7B via sherpa-onnx `from_qwen3_asr` | **△ Documented API, unverified export** | API exists in sherpa-onnx 2.0.4 Python surface; ONNX model export not located/tested in this study. |
| Whisper small.en HF card license vs OpenAI repo | **△ Metadata discrepancy** | OpenAI repo states code and weights are MIT; HF `openai/whisper-small.en` card metadata says Apache-2.0. Both permissive; record MIT (upstream) and note discrepancy in notices. |
| Zipformer Kroko weights as Apache-2.0 | **✗ Mislabel risk** | Banafo card states community models are **CC-BY-SA** (attribution “Speech recognition by Kroko”), commercial/OEM separate; some third-party mirrors incorrectly say Apache-2.0. |
| NVIDIA GGUF conversion outside NeMo-Speech.cpp | **△ Not portable** | GGUF Q8_0 files are runtime-specific; do not assume `parakeet-tdt-0.6b-v3.q8_0.gguf` works in llama.cpp or another runtime. |
| ONNX Parakeet long audio | **✗ Do not feed whole long files** | sherpa-onnx model README: whole-clip 184.6 s stress test reached 66.5% WER; split at silences into 15–20 s chunks (14.91%). |
| Numeric ITN on NeMo-Speech.cpp Windows | **✗ Not supported (v0.3.1)** | Install docs: “Text normalization is not supported on Windows.” Nemotron outputs spelled numbers (“two thousand twenty one”, “Q and A”, “dot Uk”), inflating naive WER; apply Voxen-side number formatting or evaluate with a normalizer. |

---

## 6. Platform-specific integration checklist

### Windows 11 / RTX 4060 (8 GB)

- [x] CUDA 12 + cuDNN 9 runtime DLLs available for CTranslate2 (faster-whisper); missing by default on clean systems — either install CUDA runtime or ship the required redistributables with the app.
- [x] NeMo-Speech.cpp Windows CUDA archive bundles CUDA user-space DLLs (`cublas64_13.dll` etc.); requires compatible NVIDIA driver (tested 616.92).
- [x] WASAPI loopback capture requires no extra runtime, but needs COM initialization per thread and device-change handling.
- [x] RTX 4060 8 GB vs tested 4060 Ti 8 GB: both have 8 GB; re-run the benchmark scripts on exact 4060 (see `../benchmark/README.md`).
- [ ] Long-session 60-min real-time soak on exact 4060 (we ran 34.5 min).

### macOS 15+ / Apple Silicon 16 GB

- [ ] ScreenCaptureKit permission + audio output configuration; no system audio capture without Screen Recording permission.
- [ ] NeMo-Speech.cpp `macos-aarch64-metal` validation (Nemotron streaming + Parakeet v3 Q8_0): latency, memory, thermal throttling on base M1/M2/M3/M4.
- [ ] sherpa-onnx CPU validation (Rust `sherpa-rs`) with Parakeet TDT v3 int8 / Unified streaming; measure RTF on base M1.
- [ ] WhisperKit/Core ML validation (large-v3-turbo, quantized) as offline/high-accuracy fallback and simulated-streaming feasibility.
- [ ] Unified memory budget: 16 GB total; default Metal working-set limit is below 16 GB; target engine RSS + VRAM ≤ 3 GB, leaving room for OS, browser/Tauri UI, and the app being transcribed.
- [ ] App Sandbox / hardened runtime: model files and ScreenCaptureKit entitlement; distribution notarization.

---

## 7. Version record (checked 2026-12-15)

| Component | Version |
|---|---|
| whisper.cpp | v1.9.6 (2026-11-23) |
| faster-whisper | 1.2.1 (latest release 2025-10-31) |
| CTranslate2 | 4.8.1 (as installed in benchmark env) |
| sherpa-onnx | 2.0.4 (2026-12-09) |
| NeMo-Speech.cpp | v0.3.1 (2026-12-02); nightly 2026-12-12 |
| NVIDIA NeMo Speech | 3.0.x (repo split from NeMo 2.7.3) |
| ONNX Runtime | 1.29.0 |
| Qwen3-ASR package | 0.0.6 (requires transformers 4.57.6) |
| Qwen3-ASR models | released 2026-01-29; native Transformers support 2026-06-26 |
| Whisper large-v3-turbo | released 2024-09 (model card mirror) |
| Parakeet TDT 0.6B v3 | released 2025-08-14 |
| Nemotron Speech Streaming EN 0.6B | updated 2026-03-12 |
| Parakeet Unified EN 0.6B | released 2026-04-07 |
| Nemotron 3.5 ASR Streaming 0.6B | announced 2026-06-04 |
| vLLM (Qwen docs) | 0.14.0 (nightly recommended) |
