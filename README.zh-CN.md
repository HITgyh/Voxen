# Voxen

[稳定版 v0.4.1](https://github.com/HITgyh/Voxen/releases/tag/v0.4.1) · [测试版 v0.5.0-beta.1](https://github.com/HITgyh/Voxen/releases/tag/v0.5.0-beta.1) · [麦克风使用指南](https://github.com/HITgyh/Voxen/wiki/Microphone-Beta)

标准版和 Lite 的 Beta 均可选择麦克风输入，默认使用应用音频。请为每个版本和渠道保留独立安装目录。

[English](README.md) | **简体中文**

<p align="center">
  <img src="src-tauri/icons/128x128.png" alt="Voxen 标志" width="96" height="96" />
</p>

<p align="center"><strong>Listen locally. Transcribe instantly.（本地聆听，即时转录。）</strong></p>

Voxen 是一款本地优先的 Windows 桌面应用，用于实时多语言语音识别。它默认捕获用户选定的单个 Windows 应用的音频，在设备本地使用 NVIDIA CUDA 加速（或 CPU 回退）完成语音识别，并显示低延迟的实时字幕和浮动字幕窗口——不依赖云端 ASR、账号、遥测或通用大语言模型。

支持的识别语言（仅手动选择）：**英语（默认）、简体中文、日语、德语、葡萄牙语、法语、西班牙语、韩语**。不提供自动语言检测。可选本地翻译（默认关闭，CPU INT8，不联网）可将临时和已确认片段翻译为简体中文，支持双语或仅译文显示，并始终保留原始转录文本：

| 源语言 | 翻译路线 |
|---|---|
| 英语 | en → zh |
| 德语 | de → zh |
| 西班牙语 | es → zh |
| 日语 | ja → en → zh |
| 葡萄牙语 | pt → en → zh |
| 法语 | fr → en → zh |
| 简体中文 | 直通（不加载模型） |
| 韩语 | 不可用 |

翻译模型权重不随安装包分发，需在模型管理器中按需单独下载；`%LOCALAPPDATA%\VoxenTranslationModels` 中已有且校验通过的模型会被复用而不会覆盖。

> **当前状态：** v0.3.1 开发版（Windows x64）。Windows 11 x64 是受支持的目标平台，也是唯一完成实机验证的平台。**不支持 macOS**。已验证与未验证的配置请参见[硬件要求](#硬件要求)、[docs/HARDWARE_VALIDATION_REPORT.md](docs/HARDWARE_VALIDATION_REPORT.md)（Phase 9）以及 [validation/phase10/README.md](validation/phase10/README.md)（Phase 10 多语言验证）。

## 选择版本

| 版本 | 适合场景 | Windows x64 安装包 |
| --- | --- | --- |
| Voxen 标准版 | 实时转录、历史查询、字幕导出 | `Voxen_<版本>_x64-setup.exe` |
| Voxen Lite | 看视频、直播时只需要浮动字幕，不保存转录历史 | `Voxen-Lite_<版本>_x64-setup.exe` |

在[发行页](https://github.com/HITgyh/Voxen/releases)选择同一版本下的一个安装包，按文件名核对 `SHA256SUMS.txt` 中对应的一行。早期版本可能只提供标准版。
两版使用相同的本地识别和翻译引擎。Lite 精简了操作界面，硬件要求相同。[Lite 使用指南](docs/LITE.md)

## 产品定位

Voxen 面向注重隐私、偏好离线处理的用户：从单个应用（例如正在播放课程、会议或视频的浏览器）读取支持语言的实时字幕，无需把音频发送到云端，也不会捕获整个桌面的声音。它仍处于早期阶段：未签名的安装包可能触发 Windows SmartScreen / Smart App Control 警告，部分硬件/音频配置以及多语言性能/内存表现仍在验证中（见下文）。

## 主要功能

- **本地实时多语言转录（手动选择语言）**：通过 Rust FFI 调用 NeMo-Speech.cpp v0.3.1 C ABI：英语使用 Nemotron Streaming EN 0.6B Q8_0；简体中文、日语、德语、葡萄牙语、法语、西班牙语、韩语使用 Nemotron 3.5 ASR Streaming 0.6B Q8_0，并传入显式的语言专用提示。不提供自动语言检测。支持 CUDA 加速（已在 RTX 4060 Ti 8 GB 上验证）和显式 CPU 回退。详见 [docs/MULTILINGUAL_MODEL_GUIDE.md](docs/MULTILINGUAL_MODEL_GUIDE.md)。
- **可选本地翻译**：默认关闭。通过已验证的 C ABI 桥接调用原生 CTranslate2 4.9.3 CPU INT8（4 线程），使用独立的有界 FIFO 翻译工作线程，ASR 永不等待翻译。临时译文约每 300 毫秒原位更新，仅保存最终译文；中文原样直通且不加载模型；不提供韩语翻译。可在实时转录或“设置 → 翻译”中启用；显示模式包括原文、双语（启用时默认）和译文。详见 [docs/releases/v0.3.1.md](docs/releases/v0.3.1.md)。
- **按应用捕获音频**：基于 Windows WASAPI Process Loopback，仅捕获所选应用及其子进程。Voxen **绝不**回退到系统全局音频、麦克风、虚拟音频设备或其他应用。
- **音频设备变化监测与恢复**：使用原生 `IMMNotificationClient` 检测设备变化，对 Process Loopback 进行探测验证和必要重建，采用有限重试、明确恢复状态和音频缺口统计，同时保留会话与已加载的 ASR 运行时。
- **临时与最终转录**：使用 Silero VAD v5（ONNX Runtime，CPU）进行语音分段（含前后缓冲和端点静音）；临时文本原地更新，已确认的最终片段不可变。
- **本地转写库**：SQLite WAL 持久化（schema v5；通过增量迁移为现有片段添加 `translated_text`，并按片段 ID 关联翻译文本，同时保留会话识别语言与模型元数据）、FTS5 全文搜索、会话重命名/描述/标签、保留原始 ASR 文本的显示文本编辑，以及 TXT / SRT / WebVTT / JSON 导出（可独立选择原文、双语或译文，缺译时保留原文）。
- **极简浮动字幕**：透明、置顶、可缩放的独立字幕窗口，只保留小型隐藏按钮、顶部拖动条、原生缩放手柄和可选择文本。外观与行为设置位于“设置 → 字幕”。
- **快捷面板（Quick Panel）**：紧凑的三功能面板——选择音频源、开始/停止转录、显示/隐藏浮动字幕，另有紧凑的识别语言、界面语言与设置入口。
- **Windows 系统集成**：系统托盘、可配置全局快捷键、开机启动注册、单实例保护、最小化到托盘、记住主窗口/快捷面板/字幕窗口位置与尺寸。
- **英文 / 简体中文界面**：支持 `en-US`（默认）和 `zh-CN`，在主窗口、快捷面板、浮动字幕、托盘、通知和对话框间实时同步。识别语言是独立的手动设置（`en`、`zh-CN`、`ja`、`de`、`pt`、`fr`、`es`、`ko`）；界面语言不会改变 ASR 语言。翻译是独立的可选设置，默认关闭。
- **自定义词汇表**：支持手动词条、六类主题、CSV/JSON 导入导出，可选的保守整词纠正在最终转录文本上应用，同时保留原始 ASR 输出。
- **模型管理**：列出 ASR Nemotron/Parakeet 模型以及六个 Apache-2.0 OPUS-MT 翻译模型及语言、大小、SHA-256、运行时兼容性、已加载/当前使用状态和许可门槛；必需时显式接受许可、用户主动发起的下载进度/取消/重试、逐文件 SHA-256 校验、翻译模型标记就绪前进行原生分词器/模型初始化、通过唯一 ASR 工作线程加载/卸载切换、删除保护与损坏模型恢复。模型权重不随安装包分发，也绝不会自动下载。
- **默认本地隐私**：没有 Voxen 账号、遥测、分析、云端转录或后台联网；唯一的运行时网络操作是用户主动发起的模型下载。

## 界面截图

| 仪表盘 | 实时转录 |
| --- | --- |
| ![Voxen 仪表盘](docs/images/dashboard.png) | ![Voxen 实时转录](docs/images/live-transcript.png) |

| 快捷面板 | 浮动字幕 |
| --- | --- |
| ![Voxen 快捷面板](docs/images/quick-panel.png) | ![Voxen 浮动字幕](docs/images/floating-subtitles.png) |

更多：[展开的诊断信息](docs/images/diagnostics.png)。

*截图为 v0.1.1 界面；v0.2.0 在实时转录/快捷面板增加紧凑的识别语言选择器，并在模型管理中增加多语言模型卡片。*

## Windows 支持状态

- **支持目标：** Windows 11 x64（`x86_64-pc-windows-msvc`）。
- **不支持：** macOS、Linux、Windows ARM64、32 位 Windows。
- Windows 10 build 20348+ 预计提供 WASAPI process-loopback API，但 Phase 9 **未在 Windows 10 上测试**，不属于已验证的官方支持配置。
- **已安装版本验证：** v0.1.1 NSIS 安装包已在本机 Windows 11 参考机器上构建、校验（负载与哈希）、安装并验证。**全新 Windows 虚拟机/干净系统安装**（无已有应用数据和预装 VC++ 运行时）**尚未测试**，因此目前不能声称可在任意干净 Windows 环境直接运行。下方安装包验证记录仅针对早期本地构建。

## 硬件要求

只有标为**已验证**的配置完成了真实 CUDA、WASAPI process loopback 和转录测试。标为*估算*的内容仅作参考，不是已验证的最低要求。详细测量值见 [docs/HARDWARE_REQUIREMENTS.md](docs/HARDWARE_REQUIREMENTS.md)。

| 组件 | 最低配置 | 推荐配置 | 已验证的参考配置 |
|---|---|---|---|
| 操作系统 | 最低配置验证中；支持目标为 Windows 11 x64（Windows 10 build 20348+ 为预期支持，未测试） | Windows 11 x64，带 WebView2 Runtime | Windows 11 build 10.0.26300 x64 |
| CPU | 最低配置验证中 | 现代 x64 桌面/笔记本处理器（*估算*） | Intel Core i5-13400F，10 核/16 线程 |
| 内存 | 最低配置验证中 | 16 GB 以上（*估算，未在 16 GB 机器验证*） | 32 GB |
| GPU | 支持 CUDA 的 NVIDIA GPU；最低显存要求验证中（可使用 CPU 回退） | RTX 4060 Ti 8 GB 级别或更新的 NVIDIA CUDA GPU（其他型号未验证） | NVIDIA GeForce RTX 4060 Ti 8 GB（计算能力 8.9） |
| 显存 | 最低配置验证中 | 8 GB 已验证（余量取决于其他 GPU 应用；有更多显存时建议使用） | 8 GB |
| NVIDIA 驱动 | 需兼容内置 CUDA 13 运行时；确切最低版本未测试 | 最新 NVIDIA Windows 驱动 | 616.92（CUDA UMD 13.4） |
| 存储 | 应用+运行时+一个模型约 1.4 GB，另加数据；最低可用空间验证中 | 3 GB 以上可用 SSD 空间（*估算*） | 已安装应用约 666 MiB；英语模型约 668 MiB；多语言模型约 707 MiB；两者约 1.35 GiB，另需下载 `.partial` 临时空间 |

- **内存测量（Phase 9，英语模型）：** CUDA 工作线程测试进程 RSS 约 569 MB；CPU 工作线程测试约 1,082 MB；已安装应用长时间捕获开始时进程工作集约 627 MB（详见硬件验证报告）。CUDA 测试期间 GPU 显存占用约 2,056 MB 总量（包含桌面基线约 1,007 MiB），增量为 8 GB 参考显卡上约 1 GB。
- **多语言模型资源（Phase 10 手动验证）：** Nemotron 3.5 CUDA 推理期间，RTX 4060 Ti 8 GB 上 `nvidia-smi` 总显存占用约 7.3–7.5 GiB（峰值 7,486 MiB）。无 Voxen GPU 进程时桌面/后台基线约 6.27–6.48 GiB，因此观测到的 Voxen 增量约 **1.0–1.2 GiB**，该环境下剩余约 0.7 GiB。余量取决于其他 GPU 应用；8 GB 完成了验证，8 GB 以下未测试，最低显存未确定。CUDA 测试进程 RSS 峰值约 606.5 MB（历史 CPU 探针约 1.07 GB）。见 [validation/phase10/README.md](validation/phase10/README.md)。
- **CPU 回退：** 英语模型已在参考机器验证可用（同一 Phase 9 测试音频 RTF 0.278，CUDA 为 0.080）；Nemotron 3.5 CPU 探针计算 RTF 0.36–0.39（比 CUDA 慢，仅 2 个用例），RSS 约 1.07 GB。CPU 不是发布必需项，低端 CPU 未测试。
- **未验证：** RTX 4060 Ti 8 GB 以外的 NVIDIA GPU（包括 RTX 4060 非 Ti）、显存低于 8 GB 的显卡、8/16 GB 内存机器、低核心数 CPU、Windows 10。

## 软件依赖

- **运行时必需：** Microsoft Edge WebView2 Runtime（Windows 11 已包含）；CUDA 模式需要兼容的 NVIDIA 显卡驱动（CPU 模式不需要 NVIDIA GPU）；Windows WASAPI/COM API。
- **安装包内置：** NeMo-Speech.cpp v0.3.1 Windows x64 CUDA 运行时 DLL（包含官方上游包中可再分发的 CUDA 13 cuBLAS/cuBLASLt 以及微软签名的 MSVC 运行时 DLL）、Silero VAD v5 ONNX 模型、ONNX Runtime 1.28.2 DLL、原生翻译运行时（`voxen_translation_bridge.dll`、CTranslate2 4.9.3 `ctranslate2.dll`；不包含 CUDA 翻译 DLL），以及上游许可证/声明文件。**不包含模型权重。**
- **首次启动后下载（按模型由用户主动发起）：** 英语所需的 Nemotron Streaming EN 0.6B Q8_0 GGUF（约 667 MiB），以及简体中文/日语/德语/葡萄牙语/法语/西班牙语/韩语所需的 Nemotron 3.5 ASR Streaming 0.6B Q8_0 GGUF（约 707 MiB）；均在模型管理器中显式接受许可后下载，可同时安装；仅使用英语的用户不需要下载多语言模型。可选 OPUS-MT 翻译模型（Apache-2.0，每个模型目录约 77–84 MB，共享的 `opus-mt-en-zh` 只下载一次）在模型管理器中单独下载并逐文件校验；`%LOCALAPPDATA%\VoxenTranslationModels` 中已有且校验通过的模型会被复用而不会覆盖。
- **在已验证配置上，终端用户不需要安装：** Rust、Node.js、Python、Visual Studio IDE、CUDA Toolkit。关于干净系统/VC++ 运行时注意事项，请见 [docs/DEPENDENCY_MANIFEST.md](docs/DEPENDENCY_MANIFEST.md)——干净虚拟机验证尚未完成，项目所有者仍需确认 MSVC 运行时部署策略。

## 安装

### 从 GitHub Releases 下载

请仅从官方仓库 Releases 页面下载 Voxen：
**https://github.com/HITgyh/Voxen/releases**

> [下载 Windows 安装包与校验文件](https://github.com/HITgyh/Voxen/releases/latest)。需要翻译时在安装向导选择 **Yes**，从 PyPI 下载 Intel OpenMP。向导会校验 SHA-256，显示许可供确认后安装。静默安装会跳过该步骤。断网或跳过后可重新运行安装程序。语言模型需在模型管理器单独下载。自行构建请克隆仓库以获取 ONNX Runtime，并参考[发布指南](docs/RELEASE_GUIDE.md)。

1. 下载对应版本的 Windows 安装包（例如 `Voxen_0.1.1_x64-setup.exe`）以及 `SHA256SUMS.txt`。
2. 在 PowerShell 中校验 SHA-256：

   ```powershell
   Get-FileHash .\Voxen_0.1.1_x64-setup.exe -Algorithm SHA256
   Get-Content .\SHA256SUMS.txt
   ```

   计算出的哈希（小写）必须与安装包匹配。

3. 运行 NSIS 安装程序。它按当前用户安装（`installMode: currentUser`），通常不需要管理员权限。
4. **SmartScreen / Smart App Control 提示：** v0.1.1 发布文件目前**未签名**。Windows SmartScreen 可能显示“未知发布者”/“Windows 已保护你的电脑”警告；在干净安装且启用强制模式的 Windows 11 上，Smart App Control 可能阻止未知的未签名应用。Voxen 不会要求用户关闭 Windows 安全保护。请校验哈希并只从官方 Releases 页面下载。详见 [docs/CODE_SIGNING_AND_SMARTSCREEN.md](docs/CODE_SIGNING_AND_SMARTSCREEN.md)。
5. **干净机器验证：** 本地安装包负载/哈希和覆盖安装验证已通过，但在全新 Windows 虚拟机上的安装仍未完成。请将早期 v0.x 版本视为测试版。

### 安装包完整性 / 大小（本地构建）

- **v0.1.1（已发布）：** `Voxen_0.1.1_x64-setup.exe` — 492,804,690 字节（469.98 MiB）；
  SHA-256 `9a0da913d16974185843e6363b644f8532e853a09377db6a67c93ca79d3b66b4`。
- **v0.2.0（包含可选原生翻译集成的本地构建，未发布）：** `Voxen_0.2.0_x64-setup.exe` —
  506,124,999 字节（482.68 MiB）；SHA-256
  `2cfe816ef586d454d3b2414cb0432a72706f1563843754517f6295034559f943`。
  已由 `scripts/verify-release.ps1 -Tag v0.2.0` 验证（版本元数据、x64 负载、内置 NeMo/CUDA
  运行时与许可证、原生翻译 CPU 运行时与声明、无 GGUF/OPUS-MT 模型权重；生成 SHA256SUMS）。

- 内置运行时包含 NeMo/CUDA DLL、许可证/CUDA EULA、Silero VAD、ONNX Runtime，以及 CPU 翻译运行时（桥接 DLL、CTranslate2 4.9.3；不包含 CUDA 翻译 DLL）；不包含 GGUF/OPUS-MT 模型权重。

## 首次运行设置

1. 从开始菜单启动 **Voxen**。
2. 打开“设置 → 模型”（或仪表盘中的“打开模型管理”）。
3. 阅读并接受所需模型的许可协议：
   - 英语（默认识别语言）使用 **Nemotron Speech Streaming EN 0.6B**；或
   - 简体中文、日语、德语、葡萄牙语、法语、西班牙语、韩语使用 **Nemotron 3.5 ASR Streaming 0.6B**。
4. 下载所选 Q8_0 模型。Voxen 会先写入临时 `.partial` 文件，校验大小和 SHA-256，然后原子安装（默认 `%APPDATA%\com.voxen.desktop\models`，或 `VOXEN_MODELS_DIR`）。启动时或未经用户操作时绝不会下载模型。
5. 打开“实时转录”，在紧凑选择器中选择识别语言（默认英语），在要转录的应用中开始播放音频，选择该应用，点击“开始监听”，需要时点击“显示浮动字幕”。
6. 可选翻译：在**设置 → 模型**中下载所需的 OPUS-MT 模型（或复用 `%LOCALAPPDATA%\VoxenTranslationModels` 中已验证的模型），然后在**实时转录**或**设置 → 翻译**中启用翻译。所需模型缺失时开关会被禁用，并提供指向对应模型条目的下载链接。翻译默认关闭；启用后默认字幕模式为双语（原文 / 双语 / 译文）。中文为直通；不提供韩语翻译。

## Nemotron 模型

| 用途 | 模型 / 文件 | 大小 | SHA-256 | 许可协议 |
|---|---|---|---|---|
| 手动英语 | Nemotron Speech Streaming EN 0.6B — `nemotron-speech-streaming-en-0.6b.q8_0.gguf` | 699,872,960 字节（约 667 MiB） | `d9a01898d2a611c8764e23a1c2f45e70bbd5a425dc4de93692ac951dd603812d` | NVIDIA Open Model License（快照：[`licenses/NVIDIA-Open-Model-License.html`](licenses/NVIDIA-Open-Model-License.html)） |
| 手动 zh-CN、ja、de、pt、fr、es、ko | Nemotron 3.5 ASR Streaming 0.6B — `nemotron-3.5-asr-streaming-0.6b.q8_0.gguf` | 741,548,352 字节（约 707 MiB） | `a5c435f294eea8f88ce68dd27b8c3bfea7f777cb2fbba04fcd30eaa555f429ae` | NVIDIA Open Model License（OpenMDW 1.1）；模型管理提供 OpenMDW 1.1 链接 |

- **仅手动选择：** 用户从八种语言中选择一种；Voxen 绝不会自动检测、猜测或切换语言。
- **路由规则：** 英语 → 现有 Nemotron EN 0.6B；简体中文、日语、德语、葡萄牙语、法语、西班牙语、韩语 → Nemotron 3.5。路由模型显示在“设置 → 识别”中，并在模型管理标记为**当前使用**。
- **模型切换：** 通过唯一现有 ASR 工作线程/管理器完成；已加载且兼容的模型不会重复加载。录制期间禁止更改识别语言，需先停止转录；当前会话保持其语言/模型。
- **模型缺失：** Voxen 显示明确提示并打开模型管理，绝不会静默回退到另一个模型。
- **来源：** 英语模型——ModelScope 镜像（`nv-community/nemotron-speech-streaming-en-0.6b`）与 Hugging Face（`nvidia/nemotron-speech-streaming-en-0.6b`）；Nemotron 3.5——固定修订 `1c8deaecc64b91f034d73e08dd8b64625eb3395d` 的 Hugging Face URL 和 HF 镜像（`hf-mirror.com`）。
- **不随 Git 或安装包分发**；未下载完整的 `.partial` 文件不会被加载。每个模型下载前都需要显式接受许可协议。
- Parakeet TDT 0.6B v3 Q8_0 以 CC-BY-4.0 注册并可下载，但当前版本未实现其推理。
- 提示键、质量参考、限制与验证结果详见 [docs/MULTILINGUAL_MODEL_GUIDE.md](docs/MULTILINGUAL_MODEL_GUIDE.md)。

## 基本使用

1. 在目标应用中开始播放音频。
2. 打开“实时转录”。在标题栏的紧凑选择器中选择识别语言（English、简体中文、日本語、Deutsch、Português、Français、Español、한국어）。默认英语；选择会立即持久化，并从下一次转录会话开始生效。录制期间该选择器被禁用；请先停止再更改语言，当前会话会被保留。可用应用会以友好名称显示在可点击列表中。
   - 点击应用会立即选择并保存为当前音源（没有单独的确认按钮）。
   - 若之前没有保存的音源，会自动选择并持久化第一个可用应用。
   - 已保存的有效音源在重启后保持不变。
   - 已保存的音源不可用时会显示警告，且绝不会静默替换；请手动选择替换音源。
   - 录制期间禁止切换音源，请先停止。若所选应用退出，捕获会以 `target_process_exited` 停止，会话标记为失败并保留已确认片段。
3. 点击“开始监听”（唯一的上下文主操作；捕获中变为“停止监听”）。
4. 点击“显示浮动字幕”打开/隐藏浮动字幕窗口。拖动顶部细条移动窗口，使用右下角手柄缩放，点击小 `×` 隐藏（捕获继续运行）。
5. 在“设置 → 字幕”中管理字幕外观和行为（显示模式、显示上一句、跟随最新、自动滚动、始终置顶、鼠标穿透、字体/颜色/透明度/尺寸/预览等）。
6. 使用**快捷面板**（侧边栏按钮或托盘“打开快捷面板”）：选择音源、识别语言、开始/停止转录、显示/隐藏浮动字幕、设置和界面语言。
7. 打开“历史记录”搜索/筛选会话、查看转录、编辑显示文本（保留原始 ASR 文本）、复制并导出 TXT/SRT/VTT/JSON。
8. 在“设置 → 词汇”中添加自定义词汇（仅在最终文本上进行保守的整词纠正，保留原始 ASR 文本和时间戳）。
9. 启用翻译后，可在实时转录或“设置 → 翻译”中切换原文 / 双语 / 译文；该模式作用于实时转录和浮动字幕，历史导出可单独选择内容。翻译永远不会阻塞或延迟语音识别。

## 音频捕获说明

**麦克风输入（仅限标准版 Beta 和 Lite Beta）**

默认仍选应用音频。在主窗口切换到「麦克风 · Beta」，确认设备名称，勾选授权后可先测试音量。测试最多 5 秒，可随时停止，不转录、不保存音频。另行点击「开始麦克风转录」才能识别。转录中可使用原有字幕和中文翻译。标准版历史包含输入设备名称，Lite 不保留历史。切换来源前先停止。设备断开后请重新连接、刷新并重新选择。关闭到托盘可能继续采集，请点击停止释放设备。

**应用音频（稳定版和 Beta）**

在应用音频模式下，Voxen 仅通过 Windows WASAPI Process Loopback（`ActivateAudioInterfaceAsync` + `AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK` + `PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE`）捕获所选应用的进程树音频。它通过 `AUTOCONVERTPCM` 请求 48 kHz 立体声 PCM16，并在诊断中报告端点混音格式；绝不使用麦克风、系统全局/默认设备回环、虚拟音频线或自动回退到其他音源。所选进程通过可执行文件路径、PID 和进程创建时间共同识别，避免 PID 复用误判。受保护/DRM 音频可能静音或无法捕获，Voxen 会如实报告诊断而不绕过保护。捕获音频仅保存在内存中（有界 30 秒环形缓冲，不写磁盘音频），由 Silero VAD 和 NeMo-Speech.cpp 在本地处理。

## 英文 / 简体中文界面支持

- 界面语言：英语（`en-US`，默认）和简体中文（`zh-CN`），可在“设置 → 通用”或快捷面板中选择，立即生效并持久化。
- 主窗口、快捷面板、浮动字幕、托盘菜单/提示、通知、对话框和错误信息均跟随所选界面语言。
- 界面语言与识别语言相互独立。界面本地化不会改变 ASR 语言；可选本地翻译由“设置 → 翻译”独立控制，默认关闭。

## 本地处理与隐私

- 没有 Voxen 账号、遥测、分析、崩溃上传、云端 ASR 或自动上传。
- 音频在本地内存中处理，实时捕获不会将音频写入磁盘。
- 本地数据默认位于 `%APPDATA%\com.voxen.desktop\`：设置、SQLite 会话/转录/词汇数据库、已下载模型、可选用户目录运行时副本。见 [docs/PRIVACY_AND_DATA_POLICY.md](docs/PRIVACY_AND_DATA_POLICY.md)。
- 网络使用：用户主动发起的模型下载（通过已配置的公共模型站点 HTTPS）、许可证/来源链接在系统浏览器中打开；安装时若缺少 WebView2 可能由安装程序引导安装。v0.2.0 没有自动更新器。
- 导出文件（TXT/SRT/VTT/JSON）和数据库编辑均只保存在本机。

## CUDA 与 CPU 模式

- **自动 / CUDA：** 默认自动模式在检测到兼容的 NVIDIA GPU/驱动时使用 CUDA；只有原生 NeMo-Speech.cpp CUDA 初始化成功才会报告 CUDA 就绪。已在 RTX 4060 Ti 8 GB / 驱动 616.92 上验证：计算 RTF 0.0802，首字延迟 490 ms，收尾延迟 12 ms，Phase 9 测试音频下 RSS 约 569 MB。
- **CPU：** 显式 CPU 回退无需 NVIDIA GPU（在参考机器上验证：计算 RTF 0.2775，首字延迟 520 ms，收尾延迟 115 ms，RSS 约 1,082 MB）。CPU 模式较慢，低端 CPU 性能未测试。
- 可在“设置 → 识别”中选择后端（自动 / CUDA / CPU）；CUDA 模式需要兼容的 NVIDIA 驱动。

## Phase 10 手动语言验证（参考机器）

参考机器（i5-13400F / RTX 4060 Ti 8 GB / 32 GB）上的小样本集成验证使用 **Google FLEURS `dev`**
录音（每种语言 3 段，共 24 段 / 257.1 秒；公共人工参考转写，未经 Voxen 人工重新听写核对）。
所有八种语言均为手动选择（不提供自动语言检测）。逐条转录、归一化规则、词时间戳、SQLite v4
历史记录与 TXT/SRT/VTT/JSON 导出校验、测试文件 ID、模型加载/切换观测及限制详见
[`validation/phase10/README.md`](validation/phase10/README.md)。这些小型 FLEURS dev 样本不能替代
NVIDIA 完整 FLEURS 基准表。

CUDA、实时节拍（英语 → Nemotron EN 0.6B；其余七种 → Nemotron 3.5）：

| 语言 | 指标 | 错误率（3 段） | 平均 RTF | P95 RTF |
|---|---|---:|---:|---:|
| 英语 | WER | 1.41% | 0.1157 | 0.1760 |
| 简体中文 | CER | 11.83% | 0.1550 | 0.2805 |
| 日语 | CER | 20.16% | 0.1290 | 0.1753 |
| 德语 | WER | 6.98% | 0.1195 | 0.1266 |
| 葡萄牙语 | WER | 1.47% | 0.1506 | 0.2162 |
| 法语 | WER | 5.00% | 0.1074 | 0.1386 |
| 西班牙语 | WER | 0.00% | 0.1159 | 0.1466 |
| 韩语 | CER | 19.08% | 0.1088 | 0.1128 |

- 手动测试整体计算 RTF：平均 **0.1252**，P95 **0.2162**，最大 **0.2805**（全部 < 1.0，参考 GPU
  上可持续实时计算）。
- 收尾延迟：平均 **38.0 ms**，P95 **74 ms**；仅计算首字延迟平均 **348.0 ms**（含前导静音的
  WAV 流起始到首字延迟：平均 2,170.6 ms / P95 5,138 ms）；每个最终片段的临时修订平均 **30.7**
  次（单条最多 49 次 partial 事件）；进程 RSS 峰值 **606.5 MB**。
- 运行时加载后原生模型创建耗时 **61–233 ms**；debug 测试构建下 SHA-256 校验耗时 16.2–18.5 s
  （不是发布版基准）。
- 全部 24 个用例均通过 SQLite v4 持久化与 TXT/SRT/VTT/JSON 导出校验（Unicode 文本、识别语言
  元数据、词时间戳）；不写入或显示任何检测语言元数据。
- CPU 回退仍然可用，但不是发布必需项；低端 CPU 性能未测试。

## 已知限制

- **仅支持 Windows；已验证 Windows 11 x64。** 不支持 macOS/Linux/ARM64；Windows 10 未测试。
- **可选翻译限制**——仅支持 CPU INT8（不提供 CUDA 翻译），支持英语、德语、西班牙语、日语、葡萄牙语和法语翻译为简体中文，以及中文直通；**不提供韩语翻译**。临时和已确认片段均可翻译，且永不阻塞 ASR。模型权重不随安装包分发，每个所需 OPUS-MT 模型目录需在模型管理器中下载（每个约 80 MB；中间路线复用共享的 `opus-mt-en-zh`）。模型缺失、损坏或无法初始化时翻译开关被禁用，并提供直接的模型管理链接。
- **多语言限制**——仅支持手动选择语言，不提供自动语言检测。英语（默认）使用英语专用模型；简体中文、日语、德语、葡萄牙语、法语、西班牙语和韩语需要单独下载 Nemotron 3.5 模型（约 707 MiB）并接受许可协议。模型缺失时绝不会静默回退到英语或其他语言。简体中文（`zh-CN`）属于广覆盖质量档位，在小样本中的人名/生僻词表现低于欧洲语言；日语/韩语小样本 CER 也相对较高。可选本地翻译独立于 ASR 质量。已验证质量/性能及未验证项见 [docs/MULTILINGUAL_MODEL_GUIDE.md](docs/MULTILINGUAL_MODEL_GUIDE.md) 与 [validation/phase10/README.md](validation/phase10/README.md)。
- **Phase 10 手动语言验证：** 在参考机器上通过 ASR 工作线程与 SQLite/导出链路测试了真实 FLEURS `dev` 录音（每种语言 3 段）的全部八种手动选择语言；所有用例均通过历史/导出检查（Unicode 文本、识别语言元数据、词时间戳）。原有 13 个 ignored 英语/音频硬件测试保留；逐语言实时 WASAPI 捕获、完整 FLEURS、8 GB 以下显存和低配硬件**未测试**。
- **稳定版**仅捕获所选应用进程树。Beta 额外支持手动选择输入设备。两种来源不能混采，也不会自动切换。
- **无音频磁盘缓冲**——使用有界内存环形缓冲，溢出会被报告。
- **未实现 Parakeet 推理**——仅注册/可下载。
- **无原生词汇偏置**——仅对最终文本进行保守后处理。
- **不支持说话人分离、摘要、在线翻译或自动视频播放控制。**
- **字幕窗口未实现背景模糊**——透明 WebView2 无法可靠合成桌面背景模糊；请使用背景/窗口透明度。
- **受保护/DRM 音频**可能通过 process loopback 静音或不可用。
- **浏览器进程树范围：** 同一浏览器进程树下的多个标签页/窗口音频可能被一起捕获；无法在同一浏览器进程树内隔离单个标签页。
- **未签名安装包：** 可能出现 SmartScreen 警告及 Smart App Control 阻止；干净 Windows 虚拟机未验证；MSVC 运行时分发确认待完成；CUDA EULA 建议法律复核。详见 `docs/CODE_SIGNING_AND_SMARTSCREEN.md`、`docs/DEPENDENCY_MANIFEST.md`、`docs/LICENSE_AUDIT.md`。
- **Phase 9 硬件验证：** 参考机器上全部 13 个 ignored 硬件测试通过（使用本地合成的 TTS 语音测试音频），并额外通过 Microsoft Edge 捕获/隔离检查；20 次启动/停止及 Overlay/快捷面板开关循环通过，30 分钟连续长稳测试通过（1,801 秒、241 段会话正常完成、backlog/丢帧/丢包/队列丢弃均为 0，工作集约 627–629 MB 稳定）——详见 [docs/HARDWARE_VALIDATION_REPORT.md](docs/HARDWARE_VALIDATION_REPORT.md)。**Phase 9 未测试：** VLC process loopback、默认设备/有线耳机/蓝牙切换、不同音频格式、60 分钟长稳、干净 Windows 虚拟机、低配 GPU/CPU/内存。
- 依赖硬件的集成测试在普通 CI 中标记为 `#[ignore]`，需要 NVIDIA/音频硬件；托管 GitHub CI 不会运行它们。

## 故障排查

- **“找不到 NeMo-Speech.cpp 运行时”/缺少 DLL：** 确认安装包已通过 `scripts/stage-nemo-runtime.ps1` 正确暂存运行时；开发环境可设置 `VOXEN_NEMO_RUNTIME_DIR` 或运行 `scripts/install-nemo-runtime.ps1`。在仪表盘诊断中查看搜索路径和缺少的 DLL。
- **模型缺失/损坏：** 设置 → 模型 / 模型管理 → 接受许可证、下载或校验 SHA-256；删除损坏模型后重新下载。七种非英语语言请确认 **Nemotron 3.5 ASR Streaming 0.6B** 已安装且许可已接受；Voxen 不会回退到英语模型或其他语言。
- **翻译开关禁用/翻译缺失：** 翻译提示中点击对应模型条目（模型管理）下载并验证所需 OPUS-MT 模型（Apache-2.0，不随安装包分发）。不提供韩语翻译；中文直通无需模型。如提示缺少翻译运行时，请确认安装包包含 `resources/translation/`（开发构建使用 `scripts/stage-translation-runtime.ps1`）。
- **监听时无法更改识别语言：** 请先停止转录。当前会话保持其语言与模型；新选择应用于下一次会话。
- **没有列出应用：** 先在目标应用中开始播放；Windows 音频会话必须处于活动状态；点击刷新。受保护/DRM 或非标准音频应用可能不会暴露可捕获会话。
- **已保存音源不可用：** Voxen 有意不自动切换；请在实时转录/快捷面板选择替换音源或重启应用。
- **浮动字幕：** 若字幕窗口显示初始化错误，点击“重试”，或从实时转录/快捷面板/托盘隐藏后重新打开。字幕错误不会停止捕获。
- **SmartScreen / Smart App Control 阻止安装包：** 校验 SHA-256 和官方 Releases 来源；不要全局关闭 Windows 安全保护；详见 `docs/CODE_SIGNING_AND_SMARTSCREEN.md`。
- **CUDA 未初始化：** 更新/安装兼容的 NVIDIA 驱动；查看仪表盘诊断；可在“识别”中选择 CPU 回退。
- **CPU 占用高/CPU 模式慢：** CPU 推理比 CUDA 慢；实时使用建议 CUDA 显卡。

## 许可证信息

- **Voxen 应用源码许可证：** **尚未选择许可证，仓库中没有 `LICENSE` 文件。** 默认保留所有权利；请勿假定本仓库是开源的。项目所有者需要选择许可证（例如 MIT、Apache-2.0、GPL-3.0 或专有许可）；对比说明见 [docs/LICENSE_AUDIT.md](docs/LICENSE_AUDIT.md)。本阶段未自动选择或创建许可证文件。
- **第三方组件/模型** 受其各自许可证和声明约束——见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) 和 [docs/DEPENDENCY_MANIFEST.md](docs/DEPENDENCY_MANIFEST.md)。安装包中内置运行时许可证文本位于 `nemo-speech/share/licenses/nemo-speech/`、`vad/` 和 `onnxruntime/`。
- 项目许可证状态、CUDA EULA/MSVC 再分发和干净机器验证是尚未完成的发布就绪项，详见 `docs/LICENSE_AUDIT.md`、`docs/DEPENDENCY_MANIFEST.md` 和 `docs/PHASE_9_REPORT.md`。

## 第三方声明

Nemotron/Parakeet 模型许可证、NeMo-Speech.cpp/CUDA/EULA 声明、Silero VAD、ONNX Runtime、Tauri/React/i18next/Rust crate 及其他依赖归属见 [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md)。完整审计表和传递依赖清单见 [`docs/LICENSE_AUDIT.md`](docs/LICENSE_AUDIT.md) 和 [`docs/DEPENDENCY_MANIFEST.md`](docs/DEPENDENCY_MANIFEST.md)。

## GitHub Releases 下载

官方下载和 SHA-256 校验文件仅在仓库 Releases 页面发布：

**https://github.com/HITgyh/Voxen/releases**

每个版本由标签触发的 Windows GitHub Actions 工作流针对精确标签提交构建（NSIS x64 安装包 + `SHA256SUMS.txt`）。发布资产不包含模型权重。

## 文档

- [文档索引](docs/README.md)
- [安装指南](docs/INSTALLATION_GUIDE.md)
- [用户指南](docs/USER_GUIDE.md)
- [架构说明](docs/ARCHITECTURE.md)
- [硬件要求](docs/HARDWARE_REQUIREMENTS.md)
- [硬件验证报告](docs/HARDWARE_VALIDATION_REPORT.md)
- [依赖清单](docs/DEPENDENCY_MANIFEST.md)
- [许可证审计](docs/LICENSE_AUDIT.md)
- [代码签名与 SmartScreen](docs/CODE_SIGNING_AND_SMARTSCREEN.md)
- [隐私与数据政策](docs/PRIVACY_AND_DATA_POLICY.md)
- [发布指南](docs/RELEASE_GUIDE.md)
- [GitHub 设置指南](docs/GITHUB_SETUP.md)
- [CI/CD 架构](docs/CI_CD_ARCHITECTURE.md)
- [Phase 9 报告](docs/PHASE_9_REPORT.md)
- [多语言模型指南](docs/MULTILINGUAL_MODEL_GUIDE.md)
- [Phase 10 报告](docs/PHASE_10_REPORT.md)
- [Phase 10A 运行时审计](docs/PHASE_10A_RUNTIME_AUDIT.md)
- [Phase 10B 多语言方案](docs/PHASE_10B_MULTILINGUAL_ASR_PLAN.md)
- [Phase 10 硬件与语言验证](validation/phase10/README.md)
