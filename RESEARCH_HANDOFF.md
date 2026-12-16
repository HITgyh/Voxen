# Voxen 研究阶段交接文档（RESEARCH_HANDOFF.md）

- 交接日期：2026-12-15
- 阶段状态：第一轮 ASR 技术研究完成；**暂停所有开发与代码修改**，等待下一阶段启动决定
- 本项目当前唯一新增交付物：本文件（根目录 `RESEARCH_HANDOFF.md`）；所有研究产物位于 `research/`
- 原始工作区状态：研究开始前工作区为空（无源码、无配置、无 `.git`），因此不存在被修改的原有项目代码
- 追溯原则：本文所有数字均来自 `research/benchmark/results/` 下的实验 JSON，或来自官方模型卡/论文/许可文本/第三方资料，并明确标注类别；未执行的项目明确写为 **未测试（NOT TESTED）**

---

## 0. 交接摘要（先看这里）

1. **推荐主引擎（Windows）**：NeMo-Speech.cpp v0.3.1 CUDA + **Nemotron Speech Streaming EN 0.6B Q8_0**（原生 cache-aware 流式，160 ms chunk）。
2. **推荐精度/收尾引擎（Windows 兼跨平台回退）**：**Parakeet TDT 0.6B v3 Q8_0 GGUF**（NeMo-Speech.cpp，VAD ≤25 s 分段）或 **Parakeet TDT 0.6B v3 int8 ONNX**（sherpa-onnx，CPU）。
3. **macOS（无硬件，全部为待验证方案）**：先用 **sherpa-onnx CPU + Parakeet TDT 0.6B v3 int8 + VAD** 做稳定基线；在基础款 M1 16 GB 上通过验证门后，升级为 **NeMo-Speech.cpp Metal + Nemotron Streaming EN 0.6B Q8_0**；待验证的替代方案是 **Parakeet Unified EN 0.6B int8 streaming**。
4. **Whisper large-v3-turbo 不作为默认实时引擎**：它精度最好之一，但只有离线模型，实时使用需要模拟流式（LocalAgreement/滚动窗口），计算量放大、延迟与文本修订复杂，且在基础款 Apple Silicon 上风险高。作为可选的高精度/导出/回退引擎保留。
5. **Qwen3-ASR 不作为 v1 引擎**：0.6B 离线实测精度很好（50 条 LibriSpeech 2.26% WER），但 RTF 0.1202（8.3×）、RSS 2.72 GB、GPU 3,788 MB，流式官方仅支持 Linux/CUDA 的 vLLM；1.7B 与 vLLM 流式未测试。
6. **重要实测发现**：Parakeet TDT 0.6B v3 经 NeMo-Speech.cpp 在 8 GB GPU 上处理长音频会静默截断尾部（整段 Earnings22 WER 14.87%，300 s 分块 15.15%，60 s 分块 10.69%，≤25 s VAD 分段 7.15%）。离线模型必须按静音切分（建议 ≤25 s），不能直接喂长文件。
7. **关键实测数字（RTX 4060 Ti 8 GB，非目标 RTX 4060）**：
   - Nemotron 流式 WebSocket 实时：TTFT P50 **0.887 s** / P90 **1.143 s**；处理滞后 P50 **0.076 s**；最终事件 P50 **1.038 s** / P90 **1.052 s**；0 迟到 chunk。
   - 34.5 分钟连续流式（非实时节拍 CLI）：RTF **0.0269**（37.2×），RSS 687 MB，GPU 总量 2,307 MB，WER 13.76%。
   - 实时 34.5 分钟 WebSocket 长测**已启动但未完成，不计入结果**；60 分钟实时长测未执行。
8. **所有 macOS 性能、目标 RTX 4060（非 Ti）性能、采集/VAD/UI 端到端延迟、60 分钟实时稳定性均为未测试项**（详见 §8）。

---

## 1. 本次研究实际创建的所有文件及路径

> 说明：`research/benchmark/.venv/` 与 `research/benchmark/.venv-qwen/` 是隔离虚拟环境（约 16,369 个文件），`research/benchmark/tools/` 与 `research/benchmark/models/` 内包含解压后的第三方二进制/ONNX/共享库；这些不逐个列出。以下是**本阶段编写/生成的交付文件、脚本、结果、配置、数据集清单和模型资产**。完整磁盘清单可在只读条件下运行 `find research -type f` 获得。
>
> 文件计数（本次只读核对）：`research/` 下排除 `.venv*` 共 **924** 个文件；其中 datasets 661、results 47、logs 50、models 37、tools 88；虚拟环境额外 16,369 个文件。

### 1.1 文档与交付物

| 文件路径 | 说明 |
|---|---|
| `RESEARCH_HANDOFF.md` | 本交接文档（根目录，本轮唯一新增文件） |
| `research/README.md` | 研究目录索引与摘要 |
| `research/ASR_MODEL_EVALUATION.md` | 主研究报告（15 个章节 + Sources） |
| `research/architecture/ASR_ENGINE_DESIGN.md` | ASR 引擎、音频管道、转录状态、线程、错误恢复、性能监控设计 |
| `research/architecture/COMPATIBILITY_MATRIX.md` | 模型 × 引擎 × 平台兼容矩阵，明确不支持/实验性组合 |
| `research/benchmark/README.md` | Benchmark 复现指南（环境、数据/模型下载、命令、注意事项） |
| `research/benchmark/results/SUMMARY.md` | 自动生成的全部实测结果汇总 |

### 1.2 脚本（`research/benchmark/scripts/`）

| 文件路径 | 用途 |
|---|---|
| `research/benchmark/scripts/common.py` | 文本归一化、WER/编辑统计、资源采样、环境信息、结果写出 |
| `research/benchmark/scripts/prepare_datasets.py` | LibriSpeech 200 条抽样 + Earnings22 WAV + 34.5 分钟连续测试集 |
| `research/benchmark/scripts/make_earnings_chunks.py` | Earnings22 固定 300 s 分块 |
| `research/benchmark/scripts/make_vad_segments.py` | 能量 VAD 分段（≤25 s，250 ms padding，296 段） |
| `research/benchmark/scripts/bench_faster_whisper.py` | faster-whisper 离线 CUDA/CPU 基准 |
| `research/benchmark/scripts/bench_nemo_cli.py` | NeMo-Speech.cpp CLI 离线/流式基准 |
| `research/benchmark/scripts/bench_nemo_ws.py` | NeMo-Speech.cpp `serve` WebSocket 实时延迟基准 |
| `research/benchmark/scripts/bench_sherpa_offline.py` | sherpa-onnx 离线 transducer（Parakeet int8） |
| `research/benchmark/scripts/bench_sherpa_streaming.py` | sherpa-onnx OnlineRecognizer（Zipformer 流式） |
| `research/benchmark/scripts/bench_qwen_asr.py` | Qwen3-ASR Transformers 后端离线基准 |
| `research/benchmark/scripts/recompute_wer.py` | 用官方 Whisper English normalizer 重算全部 WER |
| `research/benchmark/scripts/make_summary.py` | 由 JSON 生成 `results/SUMMARY.md` |
| `research/benchmark/scripts/ws_probe.py` | WebSocket 协议探测小工具（开发期冒烟） |
| `research/benchmark/scripts/__pycache__/` | Python 编译缓存（自动生成，不属于源代码） |

另注：Earnings22 的 60 s 分块数据集由一次性内联脚本生成（未单独保留脚本文件），已保留 `research/benchmark/datasets/earnings22_chunks60/` 及其 manifest；复现时可基于 `make_earnings_chunks.py` 将 `CHUNK_SEC` 改为 60、输出目录改为 `earnings22_chunks60`（并保留 `chunk_count`/`full_ref` 字段）。

### 1.3 结果文件（`research/benchmark/results/`）

**实验 JSON（20 个运行结果 + 1 个 WER 汇总）：**

| 文件路径 | 类型 |
|---|---|
| `research/benchmark/results/fw_turbo_libri_fp16.json` | Whisper large-v3-turbo FP16 CUDA，LibriSpeech 200 |
| `research/benchmark/results/fw_turbo_libri_int8.json` | Whisper large-v3-turbo INT8 CUDA，LibriSpeech 200 |
| `research/benchmark/results/fw_small_en_libri_fp16.json` | Whisper small.en FP16 CUDA，LibriSpeech 200 |
| `research/benchmark/results/fw_turbo_earnings22_fp16.json` | Whisper large-v3-turbo FP16 CUDA，Earnings22 全量 |
| `research/benchmark/results/nemo_nemotron_stream_q8_libri.json` | Nemotron Streaming EN Q8_0，LibriSpeech 200 |
| `research/benchmark/results/nemo_nemotron_stream_q8_earnings22.json` | Nemotron Streaming EN Q8_0，Earnings22 全量 |
| `research/benchmark/results/nemo_nemotron_stream_q8_continuous34.json` | Nemotron Streaming EN Q8_0，34.5 分钟连续（CLI 非实时节拍） |
| `research/benchmark/results/nemo_nemotron_ws_libri30.json` | Nemotron WebSocket 实时延迟，30 条 |
| `research/benchmark/results/nemo_nemotron_ws_libri_test5.json` | 协议冒烟测试（5 条，非正式结果） |
| `research/benchmark/results/nemo_parakeet_v3_q8_libri.json` | Parakeet TDT v3 Q8_0 CUDA 离线，LibriSpeech 200 |
| `research/benchmark/results/nemo_parakeet_v3_q8_earnings22.json` | Parakeet v3 Q8_0 整文件（长音频截断反例） |
| `research/benchmark/results/nemo_parakeet_v3_q8_earnings22_chunk300.json` | Parakeet v3 Q8_0，300 s 分块（反例） |
| `research/benchmark/results/nemo_parakeet_v3_q8_earnings22_chunk60.json` | Parakeet v3 Q8_0，60 s 分块（反例/压力） |
| `research/benchmark/results/nemo_parakeet_v3_q8_earnings22_vad.json` | Parakeet v3 Q8_0，VAD ≤25 s 分段（正式推荐口径） |
| `research/benchmark/results/nemo_parakeet_v3_q8_4475604_chunk60.json` | 单文件 4475604 的 60 s 分段诊断 |
| `research/benchmark/results/sherpa_parakeet_v3_int8_libri_cpu.json` | Parakeet v3 int8 ONNX，sherpa-onnx CPU 6 线程 |
| `research/benchmark/results/sherpa_zipformer_kroko_libri_throughput.json` | Zipformer Kroko 在线 CPU 吞吐，LibriSpeech 200 |
| `research/benchmark/results/sherpa_zipformer_kroko_libri_realtime30.json` | Zipformer Kroko 实时节拍延迟，30 条 |
| `research/benchmark/results/sherpa_zipformer_kroko_earnings22_throughput.json` | Zipformer Kroko 在线 CPU 吞吐，Earnings22 全量 |
| `research/benchmark/results/qwen3_asr_06b_libri50.json` | Qwen3-ASR 0.6B Transformers bf16 CUDA，LibriSpeech 50 条 |
| `research/benchmark/results/summary_wer.json` | 全部结果按 Whisper normalizer 的 WER/RTF 汇总索引 |

**配置、摘要与配置辅助文件：**

| 文件路径 | 说明 |
|---|---|
| `research/benchmark/results/SUMMARY.md` | 自动生成的汇总表（吞吐/精度/延迟/未测试列表） |
| `research/benchmark/results/configs/environment.json` | 硬件、软件、数据集、归一化、注意事项快照 |
| `research/benchmark/results/configs/software_versions.json` | 版本、模型来源与文件大小记录 |
| `research/benchmark/results/configs/model_checksums.txt` | 7 个主要模型权重文件的 SHA-256 与字节数 |
| `research/benchmark/results/fw_small_en_config.json` | faster-whisper small.en 下载的模型 config（参考输入，不是运行结果） |
| `research/benchmark/results/fw_readme.md` | faster-whisper README 快照 |
| `research/benchmark/results/whisper_cpp_readme.md` | whisper.cpp README 快照 |
| `research/benchmark/results/whisper_turbo.md` | Whisper large-v3-turbo 模型卡快照（ModelScope 镜像） |
| `research/benchmark/results/whisper_small_en.md` | Whisper small.en 模型卡快照 |
| `research/benchmark/results/parakeet_v3.md` / `parakeet_v2.md` / `parakeet_1_1b.md` / `parakeet_unified.md` | NVIDIA Parakeet 模型卡快照 |
| `research/benchmark/results/nemotron_streaming.md` / `nemotron_35_streaming.md` | NVIDIA Nemotron 流式模型卡快照 |
| `research/benchmark/results/kroko_readme.md` | Banafo Kroko-ASR 模型卡快照 |
| `research/benchmark/results/sherpa_pre_model_doc.html` | sherpa-onnx Zipformer 文档快照 |

### 1.4 数据集与清单（`research/benchmark/datasets/`）

| 路径 | 文件数 | 内容 |
|---|---:|---|
| `research/benchmark/datasets/librispeech_test_clean.parquet` | 1 | 下载的 LibriSpeech test-clean 原始 parquet（350 MB） |
| `research/benchmark/datasets/librispeech_subset/` | 201 | 200 个 16 kHz 单声道 WAV + `manifest.json`（24.3 min，3,955 词） |
| `research/benchmark/datasets/earnings22/audio/`、`wav/` | 12 + 1 | 6 个原始 MP3 + 6 个 16 kHz WAV + `earnings22_cleaned_aa_v1.jsonl` + `manifest.json` |
| `research/benchmark/datasets/earnings22_chunks/` | 27 | 300 s 分块 WAV + `manifest.json`（26 chunks） |
| `research/benchmark/datasets/earnings22_chunks60/` | 118 | 60 s 分块 WAV + `manifest.json`（117 chunks） |
| `research/benchmark/datasets/earnings22_vad/` | 297 | 能量 VAD 分段 WAV + `manifest.json`（296 segments，≤25 s，250 ms padding） |
| `research/benchmark/datasets/continuous_30min/` | 3 | `continuous_34min.wav`（34.5 min）、`transcript.txt`、`manifest.json`（Earnings22 文件 `4474955` + `4483046` 拼接） |

清单路径汇总：`datasets/librispeech_subset/manifest.json`、`datasets/earnings22/manifest.json`、`datasets/earnings22_chunks/manifest.json`、`datasets/earnings22_chunks60/manifest.json`、`datasets/earnings22_vad/manifest.json`、`datasets/continuous_30min/manifest.json`、`datasets/continuous_30min/transcript.txt`。

### 1.5 模型资产（`research/benchmark/models/`，共 37 个文件）

| 路径 | 说明 |
|---|---|
| `research/benchmark/models/fw-turbo/` | faster-whisper large-v3-turbo：`config.json`、`model.bin`（1,617,884,929 B）、`preprocessor_config.json`、`tokenizer.json`、`vocabulary.json` |
| `research/benchmark/models/fw-small-en/` | faster-whisper small.en：`config.json`、`model.bin`（483,545,366 B）、`tokenizer.json`、`vocabulary.txt` |
| `research/benchmark/models/gguf/parakeet-tdt-0.6b-v3.q8_0.gguf` | Parakeet TDT 0.6B v3 Q8_0（713,975,456 B） |
| `research/benchmark/models/gguf/nemotron-speech-streaming-en-0.6b.q8_0.gguf` | Nemotron Streaming EN 0.6B Q8_0（699,872,960 B） |
| `research/benchmark/models/qwen3-asr-0.6b/` | Qwen3-ASR 0.6B：`model.safetensors`（1,876,091,704 B）、`config.json`、`generation_config.json`、`preprocessor_config.json`、`tokenizer_config.json`、`vocab.json`、`merges.txt`、`chat_template.json` |
| `research/benchmark/models/sherpa/parakeet-v3-int8.tar.bz2` | 原始下载包（488,251,891 B） |
| `research/benchmark/models/sherpa/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/` | 解压后 ONNX int8 包（`encoder.int8.onnx` 653,312,901 B、`decoder.int8.onnx`、`joiner.int8.onnx`、`tokens.txt`、`bpe.vocab`、`README.md`、4 个 test_wavs） |
| `research/benchmark/models/sherpa/zipformer-kroko.tar.bz2` | 原始下载包（57,267,600 B） |
| `research/benchmark/models/sherpa/sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06/` | 解压后流式模型（`encoder.onnx` 70,092,599 B、`decoder.onnx`、`joiner.onnx`、`tokens.txt`、`README.md`、`test_wavs/0.wav`） |

校验值记录于 `research/benchmark/results/configs/model_checksums.txt`。

### 1.6 工具、第三方代码、日志与虚拟环境

| 路径 | 内容 |
|---|---|
| `research/benchmark/tools/nemo-speech-win-cuda.zip`（508,634,333 B） | NeMo-Speech.cpp v0.3.1 Windows CUDA 发布包 |
| `research/benchmark/tools/nemo-speech/nemo-speech-0.3.1-windows-x86_64-cuda/` | 解压后的可执行文件、DLL、`lib/nemo_speech_asr_c.lib`、`include` 相关头文件（完整目录共 88 个 tools 文件） |
| `research/benchmark/tools/qwen_asr-0.0.6-py3-none-any.whl` | qwen-asr 0.0.6 wheel（直接从 PyPI 下载） |
| `research/benchmark/third_party/whisper_normalizer/__init__.py`、`basic.py`、`english.py`、`english.json` | OpenAI Whisper 官方英文 normalizer 副本（MIT；用于统一 WER 口径） |
| `research/benchmark/third_party/qwen_stubs/librosa.py` | 仅实现 `load`/`resample` 的最小 librosa stub（为 Python 3.14 无 numba wheel 的 qwen-asr 环境） |
| `research/benchmark/logs/` | 50 个日志/抓取文件：基准运行日志、下载日志与 `.done` 标记、NeMo serve 日志（`nemo_serve_8093.log`、`nemo_serve_8094.log`、`nemo_serve_8095.log` 来自已停止的测试）、API 树快照（`nemo_tree.json`、`sherpa_rel.json`、`e22_audio_tree.json` 等）、`nemo_asr.h`、`nvidia_open_model_license.html`、`open_asr_leaderboard.md`、`qwen_asr_pypi.json` 等 |
| `research/benchmark/.venv/`、`research/benchmark/.venv-qwen/` | 隔离的 Python 3.12 主环境与 Python 3.14 Qwen 环境（约 16,369 个文件，供复现使用；不属于产品代码） |

**未保留为仓库产物或已清理的临时物：** NeMo-Speech CLI 在系统 `%TEMP%/voxen_nemo_*` 生成的临时输入/输出目录（基准运行期间创建，不属于项目）；`benchmark/models/sherpa/parakeet-unified-streaming560.tar.bz2` 下载不完整，已验证并删除（它从未完成或用于测试，因此 Parakeet Unified 为 NOT TESTED）。另实验日志 `research/benchmark/logs/nemo_nemotron_ws_libri30.out` 保留；实时 34.5 分钟 WebSocket 测试的输出/结果未完成，不作为结果文件存在。

---

## 2. `ASR_MODEL_EVALUATION.md` 最终结论

来源：`research/ASR_MODEL_EVALUATION.md`（执行摘要、§11–§14）与 `research/benchmark/results/SUMMARY.md`。

1. **核心路线**：Voxen 的实时路径应基于**原生流式 ASR**，而不是把 Whisper 离线模型模拟成流式。
   - 最佳平衡（Windows）：**NeMo-Speech.cpp CUDA + Nemotron Streaming EN 0.6B Q8_0**。实测 LibriSpeech 200 WER **2.63%**，Earnings22 全量 WER **10.19%**（Whisper normalizer），RTF 0.0407（24.6×），实时 WebSocket TTFT **P50 0.887 s / P90 1.143 s**，推理滞后 **P50 0.076 s**，最终事件 **P50 1.038 s / P90 1.052 s**，RSS 约 626–690 MB，0 迟到 chunk。
   - 34.5 分钟连续非实时节拍流式：RTF **0.0269（37.2×）**，RSS 687 MB，GPU 总量 2,307 MB，WER 13.76%，无崩溃。
2. **Parakeet TDT 0.6B 是最佳精度/速度伴随引擎**：
   - Parakeet TDT 0.6B v3 Q8_0（NeMo-Speech.cpp CUDA，VAD ≤25 s）：LibriSpeech WER **1.93%**，Earnings22 WER **7.15%**，RTF **0.0027（370×）**，GPU 总量 2,665 MB，RSS 1,058 MB。
   - 同一模型 int8 ONNX（sherpa-onnx CPU 6 线程）：LibriSpeech WER **1.88%**，RTF 0.0628（15.9×），RSS 1,221 MB；是当前最实用的跨平台回退与 macOS 基线。
3. **Whisper large-v3-turbo 是精度备选，不是实时默认**：faster-whisper FP16 CUDA 在 LibriSpeech WER 1.88%、Earnings22 WER 8.01%、RTF 0.0427，但离线模型实时使用需滚动窗口/LocalAgreement 模拟（计算量约 5–15×），带来重写/去重/幻觉与延迟问题，且基础款 Apple Silicon 上离线 Whisper 仅约 8–10× 实时，模拟流式容易超过 RTF 1。建议只作为可选的高精度/导出/回退引擎。
4. **Qwen3-ASR 不适合作为 v1 引擎**：0.6B 离线实测（50 条 LibriSpeech，Transformers bf16）WER **2.26%**，但 RTF **0.1202（8.3×）**、RSS **2.72 GB**、GPU 总量 **3,788 MB**；流式官方仅 vLLM（Linux/CUDA 优先），桌面端没有轻量运行时。1.7B 与 vLLM 流式未测试；待未来出现轻量 ONNX/C++/Rust 运行时再评估。
5. **Zipformer 流式速度快、体量小，但精度与 PnC 不足**：Zipformer Kroko 65.7 M（int8 ONNX，约 72 MB）CPU 吞吐 RTF 0.0257，LibriSpeech WER 4.41%、Earnings22 15.33%；实测实时 TTFT P50 1.476 s / P90 1.526 s（略超 1.5 s 目标）；输出无标点/大小写；Kroko 社区权重为 **CC-BY-SA**，不应作为商业默认权重。仅作低端/超轻量回退。
6. **长音频可靠性发现**：Parakeet TDT 0.6B v3 Q8_0 经 NeMo-Speech.cpp 在 8 GB GPU 上出现长块尾部截断（整文件 14.87%、300 s 分块 15.15%、60 s 分块 10.69%、≤25 s VAD 分段 7.15%）。Voxen 对离线模型必须做静音切分（≤25 s），不得直接输入长文件。
7. **跨平台策略**：以同一主引擎/模型（NeMo-Speech.cpp + Nemotron Q8_0，Windows CUDA / macOS Metal）为首选；以 sherpa-onnx + Parakeet v3 int8 为强制回退；通过 Rust `AsrEngine` trait 暴露统一接口；不采用“每个平台默认不同产品模型”的路线。
8. **许可结论**：Whisper/whisper.cpp/faster-whisper/CTranslate2 为 MIT（small.en 的 HF 卡元数据写 Apache-2.0，属宽松不一致）；Parakeet v2/v3/1.1B 为 CC-BY-4.0；Nemotron 流式与 Parakeet Unified 为 **NVIDIA Open Model License**（允许商业使用，但分发需附协议副本与 “Licensed by NVIDIA Corporation under the NVIDIA Open Model License” 声明，且含使用条件条款，非 OSI 开源）；Qwen3-ASR Apache-2.0；Kroko 社区模型 CC-BY-SA；NeMo-Speech.cpp/sherpa-onnx 代码 Apache-2.0。以上为研究摘要，不构成法律意见（详见报告 §10）。

---

## 3. Windows RTX 4060 与 Apple Silicon 16 GB 推荐配置

### 3.1 Windows RTX 4060 8 GB（推荐 A）

| 角色 | 模型 / 量化 | 引擎 | 关键设置 | 依据 |
|---|---|---|---|---|
| **实时字幕主引擎** | **Nemotron Speech Streaming EN 0.6B Q8_0 GGUF**（700 MB） | **NeMo-Speech.cpp v0.3.1 CUDA**（Rust 通过 C ABI / C API 绑定） | 原生 160 ms chunk；标点/大小写开启；endpointing 默认 800 ms（可调 400–800 ms）；VAD 仅用于 endpoint/静音门控 | `nemo_nemotron_ws_libri30.json`（WER 2.78%、TTFT P50 0.887 s、0 迟到 chunk）；`nemo_nemotron_stream_q8_libri.json`（2.63%）；`nemo_nemotron_stream_q8_earnings22.json`（10.19%）；`nemo_nemotron_stream_q8_continuous34.json`（RTF 0.0269） |
| **精度/导出/收尾伴随** | **Parakeet TDT 0.6B v3 Q8_0 GGUF**（714 MB） | NeMo-Speech.cpp CUDA | **只在 VAD/静音切分的 ≤25 s 段上运行**（250 ms padding）；作为深度转写、导出、最终校正 | `nemo_parakeet_v3_q8_earnings22_vad.json`（7.15%，RTF 0.0027）；`nemo_parakeet_v3_q8_libri.json`（1.93%）；长文件截断反例见同类 JSON |
| **可选回退/离线精度** | Whisper large-v3-turbo（CT2 1.62 GB）；FP16 或 `int8_float16`（INT8 在 8 GB 上省约 1 GB 显存） | faster-whisper 1.2.1 / CTranslate2 4.8.1 CUDA（需要 CUDA 12 cuBLAS + cuDNN 9 DLL） | 仅离线/导出/用户手动选择；不是原生流式；FP16 与 INT8 的 LibriSpeech WER 分别为 1.88%/2.00%（`fw_turbo_libri_fp16.json` / `fw_turbo_libri_int8.json`） | 同上；实时模拟流式未实现/未测试 |
| **候选升级（未测试）** | Parakeet TDT 0.6B v2（英文专用，官方卡英文均值 6.05% 优于 v3 6.34%） | sherpa-onnx int8 ONNX（NeMo-Speech.cpp 未列出 v2） | Phase 2 验证英文收益 | `results/parakeet_v2.md`；尚未下载/运行 |
| **不建议** | Parakeet TDT 1.1B（仅 NeMo Python、无轻量运行时，会议/财报 WER 更差）；Zipformer 默认（4.41%/15.33%、无 PnC、Kroko CC-BY-SA）；Qwen3-ASR 默认（桌面流式不可用/过重） | — | — | 报告 §1、§3、§13 |

> **重要限定**：上述 Windows 数字是在 **RTX 4060 Ti 8 GB** 测得，不是目标 RTX 4060 8 GB。两者显存同为 8 GB，4060 Ti 计算资源更多；在目标 4060 上需用 `research/benchmark/scripts/` 重测所有延迟/RTF 指标。

### 3.2 Apple Silicon 16 GB（推荐 B，全部待验证 — 无 macOS 硬件）

| 阶段/角色 | 方案 | 配置与理由 | 证据状态 |
|---|---|---|---|
| **近期稳定基线（先实现）** | **sherpa-onnx CPU（Rust `sherpa-rs` 或 C API）+ Parakeet TDT 0.6B v3 int8 ONNX + VAD 分段** | ≤25 s VAD 段、endpoint 400–800 ms；1.2 GB 级 RSS；组件已在 Windows CPU 验证（1.88% WER、RTF 0.0628、1.22 GB RSS）；macOS arm64 预编译有官方支持；权重 CC-BY-4.0；不依赖 Metal/GPU 驱动 | 模型/引擎组件实测于 Windows CPU；**macOS RTF、热稳定、屏幕录制权限行为均 NOT TESTED**（基础 M1 预估 RTF≈0.12–0.20 仅为估算） |
| **首选升级路径（若通过 M1 16 GB 验证）** | **NeMo-Speech.cpp `macos-aarch64-metal` + Nemotron Streaming EN 0.6B Q8_0** | 与 Windows 同 C ABI/同模型/同流式语义；官方 macOS Metal 压缩包存在；原生 160 ms 流式，延迟预算与 Windows 一致 | 官方构建存在；**Apple Silicon 无任何实测数据（NOT TESTED）**；需验证稳定性、内存、热降频、睡眠唤醒、设备切换 |
| **并行验证替代（原生流式 CPU）** | **sherpa-onnx + Parakeet Unified EN 0.6B int8 streaming（560/240/1120 ms）** | 英文、原生缓冲流式、带 PnC、ONNX int8、与离线 Parakeet 同一 Rust/ONNX 栈；如果 M1 CPU RTF 与 WER 达标，可免 Metal 风险 | 模型下载未完成，**NOT TESTED**；官方卡已公布 WER（离线均值 5.91%，1.12 s 流式均值 6.29%） |
| **离线/高精度模式** | **WhisperKit Core ML large-v3-turbo（量化，ANE）** | 第三方 M1 数据约 9.6–10.4× 实时；16 GB 可容纳；MIT（`argmaxinc/argmax-oss-swift`）；用于批量/导出，不作为基础 M1 实时默认 | 第三方数据，**Voxen 未测试** |
| **不推荐** | Qwen3-ASR（无官方 macOS 流式/桌面轻量运行时）；Whisper 模拟流式作为基础 M1 实时默认（模拟计算量 5–10×，RTF 风险）；Zipformer Kroko 作为默认（精度/PnC/CC-BY-SA） | — | 报告 §6、§13 |

**macOS 验证门（通过后才允许替换默认引擎）**：在基础款 M1 16 GB 上完成 60 分钟实时长测；TTFT P50 ≤1.5 s、最终事件 P90 ≤4 s、RSS/GPU 预算 ≤3 GB；0 丢帧；睡眠/唤醒、屏幕/音频设备变化、权限拒绝与重新授权均无崩溃；通过后方可将 NeMo-Speech.cpp Metal + Nemotron 设为 macOS 默认；否则继续使用 sherpa-onnx + Parakeet v3 int8。

---

## 4. 数据来源分级：实测 / 官方公布 / 第三方 / 理论估算

### 4.1 实际硬件测试（本次研究，仅 Windows RTX 4060 Ti 8 GB）

- 机器：Windows 11 10.0.26300；Intel Core i5-13400F（10 核 16 线程）；32 GB RAM；**NVIDIA GeForce RTX 4060 Ti 8 GB**（非目标 RTX 4060）；驱动 616.92。记录于 `research/benchmark/results/configs/environment.json` 及每个结果 JSON 的 `environment` 字段。
- 以下全部是实测（`research/benchmark/results/`）：
  - faster-whisper 1.2.1 / CTranslate2 4.8.1 CUDA：Whisper large-v3-turbo FP16、INT8，Whisper small.en FP16（LibriSpeech 200）；Whisper turbo FP16（Earnings22 全量）。
  - NeMo-Speech.cpp v0.3.1 CUDA：Nemotron Streaming EN 0.6B Q8_0（CLI `--stream`：LibriSpeech 200、Earnings22 全量、34.5 min 连续；WebSocket 实时：30 条 LibriSpeech 实时延迟；5 条冒烟）；Parakeet TDT 0.6B v3 Q8_0（LibriSpeech 200；Earnings22 整文件/300 s/60 s/VAD；单文件 60 s 诊断）。
  - sherpa-onnx 2.0.4 CPU：Parakeet TDT 0.6B v3 int8（LibriSpeech 200，6 线程）；Zipformer Kroko 在线（LibriSpeech 200 吞吐、30 条实时、Earnings22 全量吞吐）。
  - qwen-asr 0.0.6 Transformers bf16 CUDA：Qwen3-ASR 0.6B（LibriSpeech 50 条）。
- 实测口径：WER 使用官方 Whisper English normalizer（`third_party/whisper_normalizer`，每个 JSON 同时保留 `wer_simple_normalizer` 作为对照）；GPU 内存为整卡 `nvidia-smi` 峰值（包含约 1.3 GB Windows 桌面基线）；RSS 为进程树峰值。

### 4.2 官方公布数据（未由 Voxen 实测）

来自官方模型卡/论文/许可文本，保存在 `research/benchmark/results/*.md`、`logs/` 或报告 §Sources：

- 模型参数、架构、语言列表、许可：`parakeet_v3.md`、`parakeet_v2.md`、`parakeet_1_1b.md`、`parakeet_unified.md`、`nemotron_streaming.md`、`nemotron_35_streaming.md`、`whisper_turbo.md`、`whisper_small_en.md`、`kroko_readme.md`、Qwen3-ASR README（官方 GitHub）与 ModelScope 模型卡。
- 官方 WER 表：Parakeet v2/v3/1.1B/Unified、Nemotron Streaming（1.12 s frame）、Qwen3-ASR 0.6B/1.7B（vLLM 数据）、Whisper small.en 3.05% LibriSpeech test-clean。
- NeMo-Speech.cpp 厂商基准（RTX 4090、桌面 CPU）来自 `docs/BENCHMARK.md`（保存在 `logs` 抓取与报告引用）。
- NVIDIA Open Model License 文本来自 `research/benchmark/logs/nvidia_open_model_license.html`。
- 官方工具版本/发布说明来自 GitHub API（`nemo_rel.json`、`sherpa_rel.json`、`nemo_tree.json` 等）。

### 4.3 第三方数据（非 Voxen 实测，仅作背景）

- WhisperKit large-v3-turbo 在 M1 Pro 32 GB 约 10.4× 实时（ANE）、M1 Mac mini 量化约 9.6× 实时：Zenodo 预印本与 DictionLabs 社区模型卡（报告 §6.2/§Sources）。
- whisper.cpp Metal 约 6× 实时、CPU 约 1× 或更低（同上第三方来源）。
- Kroko 社区 WER（约 3.94% LibriSpeech test-clean / 9.17% test-other）来自第三方 ESP32 论文/社区报告，**并非 Voxen 实测**。
- FluidAudio 等 Core ML 社区性能数字。

### 4.4 理论估算 / 设计预算（未实测）

- 基础 M1 16 GB 上 sherpa-onnx Parakeet v3 int8 CPU 的 RTF≈0.12–0.20（由 Windows i5 实测 RTF 0.0628 按核心/主频差估算）。
- Whisper 模拟流式（LocalAgreement/滚动窗口）延迟与算力倍数（窗口 W/步长 H ≈ 5–15×；RTX 4060 Ti 上约 0.43 RTF 估算；基础 M1 上接近或超过 1.0 RTF）——**未实现、未测试**。
- 端到端各阶段延迟预算：WASAPI/ScreenCaptureKit 采集 20–60 ms、重采样 5–20 ms、VAD 32 ms 帧 + 400–800 ms endpoint、reconciliation <2 ms、UI 16–33 ms——这些都是设计预算，**未测量**。
- RTX 4060（非 Ti）性能预计比 4060 Ti 低但仍有大量余量——**未测试**。
- 16 GB 统一内存下的 Voxen ≤3 GB 预算分配——估算，未在 macOS 验证。

---

## 5. 已执行的 Benchmark 与尚未执行的测试

### 5.1 已执行（结果文件见 §1.3 与 `research/benchmark/results/SUMMARY.md`）

| # | Benchmark | 模型 / 引擎 / 模式 | 数据 | 关键结果（Whisper normalizer WER；RTF） | 结果文件 |
|---:|---|---|---|---|---|
| 1 | Whisper turbo FP16 CUDA | faster-whisper 1.2.1 / CT2 4.8.1 | LibriSpeech 200 | 1.88%；RTF 0.0427；RSS 2.20 GB；GPU 3,660 MB | `fw_turbo_libri_fp16.json` |
| 2 | Whisper turbo INT8 CUDA | faster-whisper `int8_float16` | LibriSpeech 200 | 2.00%；RTF 0.0397；RSS 2.21 GB；GPU 2,657 MB | `fw_turbo_libri_int8.json` |
| 3 | Whisper small.en FP16 CUDA | faster-whisper | LibriSpeech 200 | 3.10%；RTF 0.0328；RSS 1.20 GB；GPU 2,084 MB | `fw_small_en_libri_fp16.json` |
| 4 | Whisper turbo FP16 CUDA | faster-whisper | Earnings22 全量 115 min | 8.01%（simple 11.44%）；RTF 0.0179；RSS 2.32 GB；GPU 3,661 MB | `fw_turbo_earnings22_fp16.json` |
| 5 | Nemotron 流式 Q8 CUDA | NeMo-Speech.cpp `--stream` 160 ms | LibriSpeech 200 | 2.63%；RTF 0.0407（24.6×）；RSS 690 MB；GPU 2,452 MB | `nemo_nemotron_stream_q8_libri.json` |
| 6 | Nemotron 流式 Q8 CUDA | NeMo-Speech.cpp `--stream` | Earnings22 全量 | 10.19%（simple 19.36%，因 Windows 无 ITN）；RTF 0.0574（部分运行有重叠，仅供参考） | `nemo_nemotron_stream_q8_earnings22.json` |
| 7 | Nemotron 流式 Q8 CUDA 连续 | NeMo-Speech.cpp `--stream` | 34.5 min 连续（2 个完整财报电话） | 13.76%（simple 24.42%）；RTF 0.0269（37.2×）；RSS 687 MB；GPU 2,307 MB；无崩溃 | `nemo_nemotron_stream_q8_continuous34.json` |
| 8 | Nemotron 实时 WebSocket | NeMo-Speech.cpp `serve`；80 ms PCM 实时节拍 | LibriSpeech 30 条（285 s） | WER 2.78%；TTFT P50 0.887 s / P90 1.143 s；滞后 P50 0.076 s；final P50 1.038 s / P90 1.052 s；0 迟到 chunk | `nemo_nemotron_ws_libri30.json` |
| 9 | Nemotron WebSocket 冒烟 | 同上 | LibriSpeech 5 条 | WER 0.83%；非正式结果 | `nemo_nemotron_ws_libri_test5.json` |
| 10 | Parakeet v3 Q8 CUDA 离线 | NeMo-Speech.cpp | LibriSpeech 200 | 1.93%；RTF 0.0041（242.9×）；RSS 916 MB；GPU 4,702 MB | `nemo_parakeet_v3_q8_libri.json` |
| 11 | Parakeet v3 Q8 CUDA 离线（整文件反例） | NeMo-Speech.cpp | Earnings22 全量（14–22 min 文件） | 14.87%（simple 15.86%）；长音频尾部截断 | `nemo_parakeet_v3_q8_earnings22.json` |
| 12 | Parakeet v3 Q8 CUDA（300 s 反例） | NeMo-Speech.cpp | Earnings22 26 个 300 s chunks | 15.15%（simple 16.12%）；仍有截断 | `nemo_parakeet_v3_q8_earnings22_chunk300.json` |
| 13 | Parakeet v3 Q8 CUDA（60 s 压力） | NeMo-Speech.cpp | Earnings22 117 个 60 s chunks | 10.69%（simple 12.64%）；15.6% chunk 有 >1 s 尾部截断 | `nemo_parakeet_v3_q8_earnings22_chunk60.json` |
| 14 | Parakeet v3 Q8 CUDA（VAD 正式口径） | NeMo-Speech.cpp | Earnings22 VAD ≤25 s，296 段（112.6 min） | **7.15%**（simple 11.69%）；RTF 0.0027（370×）；RSS 1,058 MB；GPU 2,665 MB | `nemo_parakeet_v3_q8_earnings22_vad.json` |
| 15 | Parakeet v3 单文件 60 s 诊断 | NeMo-Speech.cpp | 文件 `4475604` 60 s 分块 | 7.88%（simple 9.10%）；证明 60 s 优于 300 s | `nemo_parakeet_v3_q8_4475604_chunk60.json` |
| 16 | Parakeet v3 int8 ONNX CPU | sherpa-onnx 2.0.4，6 线程 | LibriSpeech 200 | 1.88%；RTF 0.0628（15.9×）；RSS 1,221 MB；加载 1.61 s | `sherpa_parakeet_v3_int8_libri_cpu.json` |
| 17 | Zipformer Kroko 在线 CPU 吞吐 | sherpa-onnx OnlineRecognizer | LibriSpeech 200 | 4.41%；RTF 0.0257（38.9×）；RSS 211 MB | `sherpa_zipformer_kroko_libri_throughput.json` |
| 18 | Zipformer Kroko 实时节拍 | sherpa-onnx OnlineRecognizer，80 ms chunk，0.8 s endpoint | LibriSpeech 30 条 | WER 4.80%；TTFT P50 1.476 s / P90 1.526 s；final P50 1.002 s / P90 1.008 s | `sherpa_zipformer_kroko_libri_realtime30.json` |
| 19 | Zipformer Kroko 在线 CPU 吞吐 | sherpa-onnx OnlineRecognizer | Earnings22 全量 | 15.33%（simple 24.44%）；RTF 0.0347（28.8×）；RSS 434 MB | `sherpa_zipformer_kroko_earnings22_throughput.json` |
| 20 | Qwen3-ASR 0.6B 离线 | qwen-asr 0.0.6 Transformers bf16 CUDA | LibriSpeech 50 条（8.2 min） | 2.26%（simple 2.72%）；RTF 0.1202（8.3×）；RSS 2.72 GB；GPU 3,788 MB；加载约 1.8 s | `qwen3_asr_06b_libri50.json` |

未跑完整的前置/准备性操作（不是正式结果）：WebSocket 5 条冒烟；Parakeet 4475604 单文件 60 s 诊断；`ws_probe.py` 单条探测；Parakeet sherpa 首次运行因缺少 `model_type="nemo_transducer"` 失败并修正后重跑（首次失败日志被后续成功运行覆盖，最终 `logs/sherpa_parakeet_v3_int8_libri_cpu.log` 记录成功结果）。

### 5.2 尚未执行的测试（NOT TESTED）

- **平台/硬件**：全部 macOS（Apple Silicon 基础款 M1/M2/M3/M4 16 GB）：NeMo-Speech.cpp Metal、sherpa-onnx CPU、WhisperKit/Core ML、FluidAudio、MLX、ScreenCaptureKit 音频采集与权限、睡眠/唤醒、热降频；**精确 RTX 4060（非 Ti）** 的全部复测。
- **引擎/模型组合**：whisper.cpp（任何平台）；NVIDIA NeMo Python 工具包；ONNX Runtime CUDA/CoreML EP；vLLM（含 Qwen3-ASR 流式）；WhisperKit；FluidAudio；MLX；NeMo-Speech.cpp 的 macOS/CPU/Vulkan 后端；sherpa-onnx CUDA。
- **模型**：Qwen3-ASR 1.7B；Qwen3-ASR Earnings22/长音频/vLLM 流式；Parakeet TDT 0.6B v2；Parakeet TDT 1.1B；Parakeet Unified EN 0.6B（流式 560/240 ms）；Nemotron 3.5 ASR Streaming 0.6B；Distil-Whisper；Whisper small.en 的 Earnings22。
- **量化**：Q5/Q5_0/Q5_1、Q4/Q4_K、Qwen INT8/INT4、Whisper Core ML 量化等未测；仅测了 Whisper FP16/INT8（CT2）、Parakeet Q8_0/int8、Nemotron Q8_0、Zipformer int8、Qwen 0.6B bf16。
- **流式模拟**：Whisper LocalAgreement/滚动窗口的 WER、TTFT、稳定文本延迟、计算开销与去重效果**未实现/未测**；Parakeet VAD 在线实时（带实时 Silero VAD）未测（当前仅离线文件 + 能量 VAD 分段）。
- **长时/稳定性**：实时 34.5 分钟 WebSocket 长测**启动后被中止，未完成/无结果**；60 分钟实时长测未执行；60 分钟内存漂移、磁盘 spool 回放、设备中断/切换、应用挂起恢复、推理超时、GPU 错误恢复未测。
- **音频采集/管道**：WASAPI loopback 与 ScreenCaptureKit 采集延迟、静音/设备切换、Silero VAD 延迟、环形缓冲/有界队列/背压、音频零丢失、重采样质量、Tauri IPC/React 渲染延迟——均未实现、未测。
- **质量维度**：标点/大小写准确率、专有名词、技术术语、数字（ITN）、句边界、英式英语、非母语重口音、噪声/背景音乐、多说话人 diarization、科学/物理讲座等领域数据未做定量评测；仅 LibriSpeech 200 与 Earnings22 全量/分段做了 WER。
- **其他**：Whisper small.en Earnings22；长会话下的多模型热切换；macOS 签名/公证/App Sandbox/Screen Recording 权限流程；NVIDIA Open Model License 的法律合规审查；模型镜像/GGUF/ONNX 转换的完整来源与许可复核（尤其第三方镜像）。

---

## 6. `ASR_ENGINE_DESIGN.md` 核心架构摘要

来源：`research/architecture/ASR_ENGINE_DESIGN.md`。

### 6.1 分层与数据流

```
WASAPI Loopback (Windows) / ScreenCaptureKit (macOS)
        │ 原生 48 kHz 立体声 f32（采集回调，零阻塞）
        ▼
无锁 SPSC Ring Buffer（60 s 容量）──► 可选磁盘 Spool（75% 占用时，PCM16，防丢音频）
        ▼
Downmix + 抗混叠重采样 → 16 kHz 单声道 f32，20 ms 帧
        ▼
Silero VAD（32 ms 帧，pre/post-roll，endpoint）+ Segmenter / Scheduler
        ├── 原生流式引擎：NeMoSpeechEngine（C ABI：Nemotron / Parakeet 离线）
        ├── 离线适配器：FasterWhisperEngine（CUDA/CPU，Python sidecar）、SherpaOnnxEngine（Rust/C API：Zipformer 在线 / Parakeet 离线）
        └── 可选：Qwen3AsrEngine（离线 sidecar）
        ▼
Reconciler（revision、去重、LocalAgreement、最终文本不可改写）
        ├── Tauri/React 事件（partial / final / state / metrics）
        └── SQLite（WAL：sessions / segments / words / metrics_samples）
```

### 6.2 统一接口（Rust `AsrEngine` trait，`voxen-core` 设计）

必需方法全部定义在 `ASR_ENGINE_DESIGN.md` §3：

- `initialize(&mut self, config)`：初始化后端/线程，不加载模型。
- `load_model(&mut self, spec)`：原子加载权重（失败保留旧模型或进入 Failed）。
- `unload_model(&mut self)`：取消流并释放显存/内存。
- `start_stream(&mut self, params) -> StreamHandle`。
- `push_audio(&self, stream, AudioFrame)`：异步背压只作用于调度器，绝不阻塞采集线程。
- `receive_partial(&self, stream, timeout) -> Option<PartialTranscript>`。
- `receive_final(&self, stream, timeout) -> Option<FinalTranscript>`。
- `stop_stream(&self, stream, StopMode::{Graceful|Immediate}) -> StreamSummary`。
- `get_metrics(&self) -> EngineMetrics`。
- 另有 `id()`、`capabilities()`。

关键数据结构：`AudioFrame`（16 kHz mono f32、20 ms、PTS、seq）、`StreamParams`（language/word_timestamps/max_segment_ms/endpoint_silence_ms/realtime）、`PartialTranscript`/`FinalTranscript`（segment_id、revision、text、stable_prefix_bytes、words、start/end ms、confidence、language、engine、source、reason）、`AsrError`（ModelLoadFailed、Unsupported、Backpressure、Timeout、Cancelled、DeviceLost、OutOfMemory、Protocol 等，带 retryable）、`EngineMetrics`（队列/backlog/丢帧/partial/final 计数、推理 p50/p90、RTF、RSS/GPU/利用率等）。

### 6.3 能力声明与适配器（不虚报能力）

- `EngineCapabilities` 明确区分：
  - `StreamingMode::Native { min_chunk_ms, recommended_chunk_ms, lookahead_ms }`（Nemotron / Zipformer / Parakeet Unified）；
  - `StreamingMode::Simulated { method: VadSegment | LocalAgreement }`（Whisper、离线 Parakeet 的 VAD 分段）；
  - `StreamingMode::None`（如 Qwen Transformers 离线）。
- `EventSource` 区分 `Native` / `AdapterVadSegment` / `AdapterLocalAgreement`；模拟流式永远不能标成 native。
- 各可选能力用 `SupportLevel::{Native, EmulatedByAdapter, Unavailable}` 表示（word timestamps、segment timestamps、confidence、language_id、punctuation、capitalization、cancellation）；不支持的能力返回 `AsrError::Unsupported` 或明确降级事件，不伪造置信度。
- 适配器：`VadSegmentAdapter`（静音切分 ≤25 s、250 ms padding，只产出 Final，或显式标记的 draft partial）；`LocalAgreementAdapter`（滚动窗口 + 两次假设最长公共前缀提交，按词级时间戳裁剪缓冲区，仅用于 Whisper）。

### 6.4 线程、并发与背压

- 独立 OS 线程：WASAPI/SCK 采集回调（不加锁/不 await/不大分配）→ DSP/VAD 线程 → 推理 worker（每引擎单 worker，保持 GPU 上下文线程亲和）。
- Tokio 任务：Scheduler、适配器定时器、Reconciler、1 Hz 指标采样、事件分发。
- 队列：`tokio::sync::mpsc` 有界通道；`watch` 传指标/状态；`broadcast`/Channel 发 UI 事件；`CancellationToken` 贯穿流生命周期。
- 背压：队列满时**只合并/丢弃过期 partial 窗口**，不丢弃尚未 final 的语音；未处理音频留在 ring buffer；ring 75% 时写磁盘 spool，恢复后回放；目标 `frames_dropped = 0`。
- 锁规则：不在持锁期间调用 FFI；所有 `nemo_speech_asr_*` 调用在同一专用线程；超时/挂起时 watchdog 标记失败并重建引擎或切换回退引擎。

### 6.5 转录事件与一致性

- 事件结构：`partial`/`final`/`state`/`metrics`/`error`，带 `seq`、`session_id`、`stream_id`、`segment_id`、`revision`、`source`、`engine/model`。
- 规则：`revision` 单调；React 幂等 reducer 忽略旧 `seq`/旧 `revision`；**Final 一旦确认不可改写**（用户手动编辑单独标记 `user_edited`）；重叠音频通过词级时间戳/后缀-前缀匹配去重；时间戳以流起点毫秒计并加偏移；partial 节流 ≤30 Hz。
- SQLite WAL 模式 schema：`sessions`、`segments`、`words`、`metrics_samples`；只持久化最终片段与词；partial 不逐版本落库。

### 6.6 错误恢复（设计要点）

| 故障 | 检测 | 恢复策略 |
|---|---|---|
| 模型缺失/损坏 | 加载前 SHA-256/大小校验；加载错误 | 重新下载（需用户允许）或回退 last-known-good/默认模型；音频继续缓冲 |
| 模型 OOM | 后端分配失败 | 卸载其他模型→降低量化重试一次→回退更小引擎；会话不丢已 spool 音频 |
| CUDA 设备丢失/驱动重置 | 后端错误/推理超时 | 销毁并重建 recognizer（同后端或 CPU），回放 spool 音频；提示恢复中 |
| Metal/Core ML 错误 | 后端错误 | 重建会话，回退 sherpa/CPU 引擎 |
| 推理超时 | 每任务 watchdog（约 2×p99 或 10 s） | 取消任务、保留音频、重试一次；重复超时切换引擎 |
| 音频设备拔出/默认设备变化 | WASAPI invalidation / SCK didStopWithError | 关闭并按 250 ms→2 s 退避重枚举；新 stream_id，继续 session，插入时间线缺口标记 |
| 应用休眠/唤醒 | 系统通知/回调丢失 | 暂停采集、丢弃旧设备句柄、唤醒后重建 stream，标记缺口 |
| 屏幕录制权限被撤销 | SCK 错误/权限 API | 停止采集并引导到系统设置；不偷偷切麦克风 |
| 内存压力 | RSS/GPU/系统压力阈值 | 降低缓冲/释放缓存/卸载非活动模型；绝不丢未 spool 的音频 |
| 磁盘满 | spool 写错误 | 关闭 spool、保留 ring、提示用户，尽快追赶处理 |

### 6.7 性能监控指标

TTFT（流/语音起点到首个非空 partial/final）；Time to Stable Text（文本稳定时刻相对语音结束）；Finalization Lag（endpoint 后 Final 事件延迟）；P50/P90（按 utterance/segment 而非帧）；RTF（处理秒/音频秒）；Audio backlog（`captured_ms - processed_ms`）；Dropped frames（目标 0）；Recognition throughput（×RT）；资源指标（RSS、GPU memory/util、CPU、队列深度、错误计数）。每会话保存摘要；诊断导出不包含音频/文本正文。

### 6.8 平台集成

- Windows：WASAPI loopback 共享模式事件回调、设备 mix format、静音时钟补帧、`IAudioSessionEvents`/`IMMNotificationClient` 设备变化处理；不默认采集麦克风。
- macOS：ScreenCaptureKit `capturesAudio=true`、`excludesCurrentProcessAudio=true`、Screen Recording 权限说明与引导；SCK 音频输出队列里只做拷贝，重采样/处理在 Rust；处理流停止/系统显示变化重连。
- NeMo-Speech.cpp 集成：优先直接绑定 `include/nemo_speech/asr.h` 的 C ABI（Windows `nemo_speech_asr_c.dll/.lib`；macOS 对应库），专用线程调用；`nemo-speech serve` 的 HTTP/WebSocket 仅作开发/诊断 sidecar（`docs/api.md` 的实时协议已在本次测试中使用）。
- 翻译/未来 LLM 仅异步消费 `FinalTranscript`，不进入识别关键路径；v1 不包含通用 LLM。

---

## 7. 当前项目中已有的代码、配置和文档

### 7.1 项目根目录现状

当前根目录 `<repo-root>` 只有：

```
Voxen/
├── research/          # 研究阶段全部产物（本文件写入前唯一目录）
└── RESEARCH_HANDOFF.md  # 本次交接新增（不修改 research/ 下任何文件）
```

- **没有** `src/`、`src-tauri/`、`package.json`、`Cargo.toml`、Tauri 配置、React 组件、数据库 schema、安装包配置或任何产品源码。
- **没有** `.git` 目录（`git status` 返回 `fatal: not a git repository`）；研究开始时 `ls -la` 仅显示 `.` 与 `..`，因此项目原本为空。
- 本轮研究中没有开始开发客户端，没有修改任何原有项目文件（原本也不存在）。

### 7.2 当前存在的代码（仅有研究/基准脚本，不是产品代码）

- `research/benchmark/scripts/*.py`：13 个 Python 基准/数据处理脚本（§1.2）；依赖运行在隔离虚拟环境 `research/benchmark/.venv`、`.venv-qwen` 中，不进入未来产品运行时。
- `research/benchmark/third_party/whisper_normalizer/*.py`：OpenAI Whisper normalizer 副本（MIT，仅评估用）。
- `research/benchmark/third_party/qwen_stubs/librosa.py`：Qwen 基准环境用的最小 librosa stub。
- `research/benchmark/tools/nemo-speech/nemo-speech-0.3.1-windows-x86_64-cuda/`：第三方编译产物（`nemo-speech.exe`、DLL、`nemo_speech_asr_c.lib` 等），不是本仓库源码。

### 7.3 当前存在的配置与数据

- 结果配置：`research/benchmark/results/configs/environment.json`、`software_versions.json`、`model_checksums.txt`。
- 评测清单：`research/benchmark/datasets/**/manifest.json` 等（§1.4）；各结果 JSON 的 `config` 字段包含每次运行的模型路径、设备、量化、manifest、参数等。
- 模型卡/许可/规格快照：`research/benchmark/results/*.md` 与 `sherpa_pre_model_doc.html`、`logs/nvidia_open_model_license.html` 等。
- 下载的模型权重与 ONNX/GGUF/CT2 文件位于 `research/benchmark/models/`（约 6.3 GB）；数据集约 1.3 GB；tools 约 1.2 GB；虚拟环境约 16k 文件。整个 `research/` 约 9.3 GB，可按需清理，但清理后需重新下载才能复现。

### 7.4 当前存在的文档

- 根目录：`RESEARCH_HANDOFF.md`（本文件）。
- 研究文档：`research/README.md`、`research/ASR_MODEL_EVALUATION.md`、`research/architecture/ASR_ENGINE_DESIGN.md`、`research/architecture/COMPATIBILITY_MATRIX.md`、`research/benchmark/README.md`、`research/benchmark/results/SUMMARY.md`。

---

## 8. 尚未解决的技术问题与风险

按优先级排列（均可追溯到报告 §12 或兼容矩阵）：

1. **macOS 全链路未验证（最高优先级风险）**：
   - NeMo-Speech.cpp `macos-aarch64-metal` + Nemotron Q8_0 在基础 M1 16 GB 上的稳定性、TTFT、内存、热降频、睡眠/唤醒、设备切换完全未知（官方构建存在但无 Apple 基准数据）。
   - sherpa-onnx CPU + Parakeet v3 int8 在 M1 上的实际 RTF 仅靠 Windows i5 外推（预计 0.12–0.20，未测）；是否能满足 TTFT 1.5 s 目标需验证（VAD 分段时 TTFT 依赖首个停顿）。
   - ScreenCaptureKit 音频采集延迟、系统录音权限 UX、被拒权限行为待实现与测试。
   - Parakeet Unified 560/240 ms 流式 ONNX 未下载完成/未测试，无法确认其能否成为统一 Rust/ONNX 的原生流式方案。
   - WhisperKit/Core ML 在本项目 Rust/Tauri 架构下的集成成本与量化 WER 未验证。
2. **精确 RTX 4060 未实测**：全部 Windows 结果来自 RTX 4060 Ti 8 GB（32 GB 系统内存），目标为 RTX 4060 8 GB（16 GB 系统内存）；需在真实目标机重跑 `research/benchmark/scripts/`，尤其验证 16 GB RAM 下峰值 RSS 与显存余量。
3. **Parakeet 长音频截断根因未定位**：在 8 GB GPU 上，NeMo-Speech.cpp 的 Parakeet full-context 对长输入出现尾部静默截断（60 s 块中仍有 15.6% 出现 >1 s 缺失）；需要在实现中强制 VAD ≤25 s 分段并加入尾部覆盖检测/校验；是否在 RTX 4060、macOS Metal 或其他 NeMo 运行时同样发生未知。不得直接喂长文件。
4. **实时长测未完成**：已完成的连续测试是 34.5 分钟非实时节拍 CLI 流式；实时 WebSocket 34.5 分钟长测被中止且无结果；60 分钟实时稳定性、内存漂移、spool 回放、背压与丢帧行为均未验证。
5. **音频采集/VAD/端到端延迟未实现**：WASAPI loopback 与 ScreenCaptureKit 尚未编码；ring buffer、有界队列、背压、磁盘 spool、Silero VAD 实时集成、Tauri/React 渲染延迟、音频零丢失均未测；当前 TTFT 0.887 s 从 WebSocket 流起点计数，不含采集与 UI。
6. **ITN 与可读性问题**：NeMo-Speech.cpp Windows 版 v0.3.1 不支持文本规范化/ITN，Nemotron 输出会将数字/缩写读成单词（“two thousand twenty one”“Q and A”“dot Uk”）；Voxen 需要自有 ITN/数字格式层，并且不能破坏 WER 评估口径。Zipformer 无标点/大小写，需要额外 PnC 模型。
7. **Parakeet 英文版本选择**：官方模型卡与 sherpa-onnx FLEURS 对比显示英文专用 **Parakeet TDT 0.6B v2**（英文平均 6.05% vs v3 6.34%）可能优于 v3；但 v2 未测试，且不在 NeMo-Speech.cpp v0.3.1 支持列表，需要通过 sherpa-onnx/NeMo 验证。
8. **NeMo-Speech.cpp 集成细节**：v0.3.1 是新项目（约 294 stars，2026-12 发布）；C ABI 尚无官方 Rust crate，需要 bindgen/FFI 封装；Windows DLL 打包与加载路径、macOS dylib/arm64 链接、版本锁定/升级策略、`stream_next` 超时与错误语义需在 FFI spike 中验证；C API 仅 greedy 1-best（N-best 未实现）。
9. **Qwen3-ASR 桌面可行性**：0.6B 仅测了 50 条 LibriSpeech 离线（2.26%、RTF 0.1202、2.72 GB RSS、3,788 MB GPU）；1.7B、Earnings22、长音频、vLLM 流式均未测；无官方 Windows/macOS 轻量运行时；sherpa-onnx 的 `from_qwen3_asr` API 存在但无 ONNX 导出/性能验证。
10. **Whisper 模拟流式未实现/未测量**：LocalAgreement-2 的窗口/步长/agreement N 参数、TTFT、稳定文本延迟、partial 准确率、去重/修订率、幻觉抑制与在基础 M1 上的算力预算都只是理论/估算；若作为可选实时模式，需要单独基准与验收。
11. **评测覆盖不足**：仅 LibriSpeech test-clean 200 与 Earnings22-Cleaned-AA 做了 WER；英式英语、强非母语口音、噪声/背景音乐/BGM、AMI 会议、TED-LIUM、GigaSpeech、物理/CS/AI 术语、专有名词、数字/标点/大小写/句边界、句级时间戳质量、多说话人 diarization 均未做本地定量评测。能量 VAD 不是 Silero VAD；未做真实实时 VAD 测试。
12. **许可与合规**：Nemotron / Parakeet Unified 的 NVIDIA Open Model License 需要按协议分发（附协议 + 指定声明）并完成法务审查；Kroko 社区模型为 CC-BY-SA（商业使用/衍生需注意，且部分镜像误标 Apache-2.0）；Whisper small.en HF 元数据与 OpenAI 仓库的 MIT 声明不一致；第三方镜像/GGUF/ONNX 转换的来源与许可需复核。以上不是法律意见。
13. **评估环境/统计瑕疵**：GPU 总显存包含约 1.3 GB 桌面基线；部分早期运行（Nemotron Earnings22 全量 CLI）与另一个短任务有 GPU 重叠，RTF 偏悲观（WER 不受影响）；硬件为 32 GB RAM；结果可能随驱动/库版本变化；全部数据/模型日期为 2026-12-15，版本升级后需重跑。

---

## 9. 本次研究是否修改了原有项目代码

**没有。**

- 研究开始时（2026-12-15 首次检查）`<repo-root>` 仅包含当前目录 `.` 与 `..`；项目为空，没有代码、配置、文档或 `.git` 仓库。
- 研究期间全部写入都限定在 `research/` 内：
  - 文档、脚本、结果、日志、下载的模型/数据/工具；
  - 两个隔离 Python 虚拟环境 `research/benchmark/.venv` 与 `.venv-qwen`；
  - 没有在根目录创建 Tauri/React/Rust 项目，没有修改任何已有产品文件（不存在可修改的文件）。
- 对既有系统环境：使用了机器上已有的 `D:/app/anaconda3/envs/dl` Python/CUDA 环境运行 faster-whisper（尝试向其安装 nvidia-cublas-cu12/cuDNN 的 pip 命令失败，没有成功改动该环境）；基准临时输出写入系统 `%TEMP%/voxen_nemo_*`（非项目文件）。所有代码/依赖变更都在 `research/` 下的隔离 venv 中。
- 本次交接仅**新增**根目录 `RESEARCH_HANDOFF.md`；`research/` 下所有已有文件保持只读、未修改。未开始客户端开发，未生成任何产品客户端代码。

---

## 10. 下一阶段启动前检查清单（建议，不代表已执行）

- [ ] 确认本交接文档与 `research/ASR_MODEL_EVALUATION.md`、`research/architecture/*.md` 为下一阶段唯一基线。
- [ ] 先执行 macOS 基础 M1 16 GB 验证门（NeMo-Speech.cpp Metal + Nemotron Q8_0 / sherpa-onnx + Parakeet v3 int8 / Parakeet Unified 560 ms），记录结果到新目录，不覆盖本轮结果。
- [ ] 在精确 RTX 4060 8 GB / 16 GB RAM 上重跑 `research/benchmark/README.md` 中命令，验证延迟/RTF/内存目标。
- [ ] 实现前先完成 C ABI FFI spike、WASAPI loopback / ScreenCaptureKit 采集原型、Silero VAD 与 ring/spool 背压原型，并把端到端延迟纳入验收。
- [ ] 完成 60 分钟实时长测、设备切换/睡眠唤醒、推理超时/GPU 错误恢复测试。
- [ ] 冻结默认模型与量化：Windows Nemotron Q8_0 + Parakeet v3 Q8_0（VAD ≤25 s）；macOS 按验证门结果选择，回退固定为 sherpa-onnx + Parakeet v3 int8。
- [ ] 法务/合规复核 NVIDIA Open Model License 通知义务、Whisper small.en 元数据差异、Kroko CC-BY-SA 与第三方转换模型许可；在产品中提供 `THIRD_PARTY_NOTICES`。
- [ ] 为本轮未覆盖的领域/场景补充内部评测集（英式/非母语口音、噪声/BGM、技术讲座、数字/标点/专有名词），再冻结质量指标。

---

**交接结束。** 研究证据索引：`research/benchmark/results/SUMMARY.md`（结果总表）、`research/benchmark/results/configs/`（环境/版本/校验）、`research/ASR_MODEL_EVALUATION.md` §11（实测结果）、§13（推荐）、§15（来源）。
