# Voxen Phase 1 技术审查包（Project Foundation）

- 日期：2026-12-15
- 审查对象：Phase 1（Windows 基础工程）已实现内容
- 当前分支/构建：本地工作区，v0.1.0；`src-tauri/target/release/voxen.exe`
- 相关文档：[PHASE_1_PLAN.md](PHASE_1_PLAN.md) · [PHASE_1_REPORT.md](PHASE_1_REPORT.md) · [README.md](../../README.md) · [RESEARCH_HANDOFF.md](../../RESEARCH_HANDOFF.md)

---

## 0. 先回答两个关键问题

### 0.1 “我播放了但是没有生成字幕” — 原因

**这是预期行为，不是 bug。** 当前交付的是 **Phase 1 — Project Foundation（项目基础）**，只完成桌面外壳、设置、SQLite、模型注册表和构建/测试体系。以下关键能力**尚未实现**：

- 没有接入 NeMo-Speech.cpp，也没有加载 Nemotron 模型（属于 Phase 2）；
- 没有 Windows 音频捕获（WASAPI / 应用级进程回环），也没有 Silero VAD（属于 Phase 3）；
- 没有实时 partial/final 转录事件管道（属于 Phase 4）；
- 没有悬浮字幕窗口（属于 Phase 5）。

因此，现在无论播放什么音频，应用都不会采集声音、不会调用 ASR，也不会生成字幕。Live Transcript 页面显示的是明确的 **Idle · capture offline** 占位/待机状态，页面文案也写明了 “Native streaming recognition connects in Phase 2 and application audio capture in Phase 3”。应用当前不会偷偷录制、上传或模拟字幕。

### 0.2 “怎么添加捕获应用、怎么使用” — 当前与后续

- **当前（Phase 1）**：Settings → Audio source preference 里只能选择捕获模式偏好（Application / Output device / System output），并把它保存到 `settings.json`；**还没有应用枚举和应用选择器**，因为 Windows 应用级音频捕获本身将在 Phase 3 实现。目前在 Settings 里会看到 “Selected application: None selected yet”。
- **Phase 3 计划中的使用流程**（尚未实现）：Settings → Audio source → Application → 应用列表（来自正在运行的、有音频会话的 Windows 进程）→ 选择一个应用 → 回到 Live Transcript 点击开始 → 通过 Windows 进程回环（process loopback）只捕获该应用进程树的音频 → 送入 ASR 显示字幕。
- **限制说明**：Windows 没有公开的单浏览器标签页音频捕获 API。选择 Chrome/Edge 时，进程回环捕获的是该浏览器进程树的全部音频（所有标签页/窗口），不是单个标签页；UI 必须明确显示捕获范围，并且**不会**在应用级捕获失败时静默切换成系统全量或麦克风。

---

## 1. 当前如何启动和使用

### 1.1 启动方式

```powershell
# 进入仓库根目录
cd <repo-root>

# 开发模式（Vite + Tauri）
npm install
npm run tauri dev

# 或直接运行已构建的 release 可执行文件
.\src-tauri\target\release\voxen.exe
```

> 说明：`voxen.exe` 已在当前机器构建并冒烟启动过；安装包（NSIS）尚未打包，使用 `tauri build -- --no-bundle` 验证。

### 1.2 当前可以体验的功能

| 页面 | 当前可用行为 |
|---|---|
| **Dashboard** | 显示实际检测到的系统/CPU/内存/GPU（当前机器：RTX 4060 Ti 8 GB，CUDA detected）、模型状态（Not downloaded）、当前音频源偏好、SQLite 状态、最近会话（来自真实数据库，当前为空）、Phase 路线图 |
| **Live Transcript** | 实时字幕工作区外壳；显示当前选择的音频源/模型/后端、诊断栏、真实的空状态；**不会生成字幕**，没有模拟数据 |
| **History** | 从 SQLite 读取真实会话列表（当前为空）；有搜索框和空状态；导出/删除将在 Phase 6 加入 |
| **Settings** | 真实的持久化设置：主题（System/Dark/Light，立即生效）、语言（English）、模型选择（自动/手动）、推理后端偏好（Auto/CUDA/CPU）、音频源偏好、悬浮字幕外观预览、本地数据路径、打开数据文件夹、历史数量、启动偏好、恢复默认值 |

### 1.3 当前设置持久化在哪里

在 Windows 上实际路径为：

- 设置：`%APPDATA%\com.voxen.desktop\settings.json`
- 数据库：`%APPDATA%\com.voxen.desktop\voxen.db`（SQLite WAL，另有 `-wal` / `-shm`）
- 模型目录：`%APPDATA%\com.voxen.desktop\models\`（当前为空，模型未下载）

### 1.4 当前如何使用（建议步骤）

1. 启动 `voxen.exe` 或 `npm run tauri dev`。
2. 在 Dashboard 查看实际检测到的 GPU/模型/存储状态。
3. 进入 Settings：
   - 切换主题并点击 **Save changes**，刷新页面/重启应用后设置仍然保留；
   - 可以保存模型选择、推理后端偏好、音频源偏好和字幕外观；
   - 字幕外观区域是 Phase 5 悬浮窗的样式预览，当前不会创建独立悬浮窗口。
4. 进入 Live Transcript 可以看到当前为 “Idle · capture offline”。**当前无法通过播放音频生成字幕**，因为 Phase 2/3 尚未实现。
5. 可以点击 **Open data folder** 打开本地数据目录。

---

## 2. 已实现内容概述（Phase 1）

### 2.1 技术栈

- 桌面：Tauri 2（`tauri` 2.13.1，`tauri-build` 2.8.1）
- 前端：React 19.3.1 + TypeScript 7.0.2 + Vite 8.4.4
- 后端：Rust 2021（rustc 1.99.1），`serde`/`serde_json`，`rusqlite` 0.44.0 bundled，`sysinfo` 0.40.5
- 构建产物：`src-tauri/target/release/voxen.exe`（约 11 MB）

### 2.2 目录与模块

```
src/                               # React + TS 前端
├── app/                           # App.tsx（启动/加载/错误状态）、AppShell、routes
├── components/                    # Button / Icon / Logo / SectionCard /
│                                  # SegmentedControl / StatusPill / Toggle
├── features/
│   ├── dashboard/DashboardPage    # 仪表盘
│   ├── transcription/LivePage     # 实时转录外壳
│   ├── history/HistoryPage        # 历史记录
│   └── settings/SettingsPage      # 设置
├── hooks/useTheme.ts              # system/dark/light 解析
├── stores/AppStore.tsx            # 后端数据加载与状态管理
├── services/tauri.ts, format.ts   # 类型化 IPC 封装与格式化
└── styles/                        # tokens/global/components/pages CSS

src-tauri/src/                     # Rust 后端
├── commands/                      # app/settings/storage/models 命令
├── models/mod.rs                  # 模型注册表（元数据、可用性）
├── platform/mod.rs, windows.rs    # 平台无关接口 + Windows 探测
├── settings/mod.rs, store.rs      # 设置 schema + 原子 JSON 存储
├── storage/mod.rs                 # SQLite WAL、迁移、查询
├── paths.rs, error.rs, lib.rs, main.rs
```

### 2.3 Rust 命令（IPC）

| 命令 | 功能 | 当前阶段是否真实可用 |
|---|---|---|
| `get_app_info` | 应用版本、阶段、目录路径 | ✅ |
| `get_environment` | OS、CPU、内存、GPU 探测结果 | ✅ |
| `get_backend_status` | 推理后端偏好/有效后端/CUDA 是否检测到；明确 `engineReady: false` | ✅ |
| `open_data_directory` | 用资源管理器打开数据目录 | ✅ |
| `get_settings` / `save_settings` / `reset_settings` | 读取/校验/保存/重置设置 | ✅ |
| `get_storage_info` | SQLite 路径、大小、WAL、schema 版本、计数 | ✅ |
| `list_sessions` | 查询 sessions 列表（含片段数和预览） | ✅ |
| `list_models` | 返回模型注册表、默认模型、安装状态 | ✅ |

**不存在**任何 capture / ASR / streaming / overlay 相关命令或事件；这是字幕不会出现的原因。

### 2.4 设置（`settings.json`，version 1）

字段（均为 camelCase）：

- `version`、`theme`（system/dark/light）、`language`（固定校验为 `en`）
- `audio`: `mode`（application/device/system），以及 `deviceId`/`deviceName`/`applicationId`/`applicationName`（预留，Phase 3 使用）
- `model`: `selection`（`auto` 或注册表中的模型 id）
- `inference`: `backend`（auto/cuda/cpu）、`deviceIndex`
- `subtitle`: `fontFamily`、`fontSize`、`fontColor`、`backgroundColor`、`backgroundOpacity`、`windowOpacity`、`width`、`height`、`clickThrough`
- `storage`: `persistSessions`、`historyLimit`
- `startup`: `startMinimized`
- `onboarding`: `modelNoticeAccepted`

校验/健壮性：Rust 端 `sanitize()` 会裁剪字号 12–96、透明度 0–1、窗口尺寸范围、修复非法颜色、限制历史数量等；保存前通过模型注册表校验手选模型 id；损坏的设置文件会备份为 `settings.json.corrupt-<timestamp>` 并回退默认值，保证应用能启动；写入采用临时文件 + rename。

### 2.5 SQLite（WAL，schema v1）

初始化于 `Database::open`：启用 `foreign_keys=ON`、`synchronous=NORMAL`、`busy_timeout=5000`、`journal_mode=WAL`，并通过 `schema_migrations` 做一次性迁移。

表结构：

- `sessions(id, title, source_application, started_at, ended_at, duration_ms, model_id, created_at)`
- `transcript_segments(id, session_id, segment_index, text, start_ms, end_ms, created_at)`，外键级联删除
- `transcript_words(id, segment_id, word_index, text, start_ms, end_ms, confidence)`，外键级联删除
- 索引：`idx_sessions_started_at`、`idx_segments_session`、`idx_words_segment`

Phase 1 只实现了建库、查询会话列表和存储信息；不会写入任何转录数据（因为没有转录）。

### 2.6 模型注册表

| 字段 | Nemotron Streaming EN 0.6B | Parakeet TDT 0.6B v3 |
|---|---|---|
| id | `nemotron-streaming-en-0.6b-q8_0` | `parakeet-tdt-0.6b-v3-q8_0` |
| 角色 | Primary live engine | Accuracy companion (offline) |
| 架构 | Cache-Aware FastConformer-RNNT | FastConformer-TDT |
| 量化 | Q8_0 | Q8_0 |
| 运行时 | NeMo-Speech.cpp v0.3.1 | NeMo-Speech.cpp v0.3.1 |
| 流式 | 是 | 否（离线） |
| 许可 | NVIDIA Open Model License | CC-BY-4.0 |
| 字节数 | 699,872,960 | 713,975,456 |
| SHA-256 | `d9a01898…603812d` | `e3880d0a…7f4d32e` |
| 当前状态 | Not downloaded | Not downloaded |

- 权重**没有**随应用打包，也没有下载；Phase 2 才实现显式用户确认后的下载、进度、SHA-256 校验、许可确认和加载。
- 启动时仅根据文件是否存在及字节数判断 Missing / SizeMismatch / Installed；完整 SHA-256 校验留给下载/导入流程。
- 内容不包含任何实际 ASR 推理逻辑。

### 2.7 平台探测与架构扩展点

- `platform/mod.rs` 定义平台无关的 `EnvironmentInfo`、`CpuInfo`、`GpuInfo` 和 `EnvironmentProbe` trait。
- `platform/windows.rs`（仅 `#[cfg(target_os = "windows")]` 编译）：
  - `sysinfo` 获取 OS、CPU 型号/核心数、总内存；
  - 调用 `nvidia-smi --query-gpu=name,memory.total,driver_version,compute_cap --format=csv,noheader,nounits`（无窗口）探测 GPU；
  - 失败时降级为 CPU 候选并写入说明性 note；
  - 对 CSV 解析有单元测试。
- 未来 macOS 只需实现同一 platform 边界和音频/推理后端模块；本阶段**没有**实现 ScreenCaptureKit、Metal、Core ML 或 macOS 打包。

### 2.8 前端设计系统与页面状态

- 设计令牌：深色/浅色主题 CSS 变量，使用系统字体（离线友好），响应式侧栏/卡片布局，减少动效支持。
- 视觉特征：暖琥珀色主强调色 + 青色辅助色、波形品牌图形、卡片玻璃质感、清晰状态 pill。
- 页面诚实状态：
  - Dashboard 展示真实探测到的硬件、模型注册表状态与空会话库；
  - Live Transcript 明确标注 “Idle · capture offline”，不显示伪造字幕和性能数字；
  - History 查询真实 SQLite（空态）；
  - Settings 的字幕预览是样式预览，并注明悬浮窗口在 Phase 5 才实现。

---

## 3. 验证结果（可复现）

验证机器：Windows 11 10.0.26300，Intel Core i5-13400F（10C/16T），32 GB RAM，NVIDIA GeForce RTX 4060 Ti 8 GB（驱动 616.92）。

| 检查 | 命令 | 结果 |
|---|---|---|
| 前端类型检查 | `npm run typecheck` | 通过（0 错误） |
| 前端生产构建 | `npm run build` | 通过（38 modules） |
| Rust 格式 | `cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check` | 通过 |
| Clippy | `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | 通过（0 warning） |
| Rust 单元测试 | `cargo test --manifest-path src-tauri/Cargo.toml` | **23 passed; 0 failed** |
| Tauri release 构建 | `npm run tauri build -- --no-bundle` | 通过，生成 `src-tauri/target/release/voxen.exe`（11 MB） |
| 本地质量门脚本 | `powershell -ExecutionPolicy Bypass -File scripts/check.ps1` | 全部通过 |

### 3.1 手动冒烟验证

- 启动 release `voxen.exe`：进程存活，无崩溃；
- 自动创建 `%APPDATA%\com.voxen.desktop\{settings.json, voxen.db, voxen.db-wal, voxen.db-shm, models\}`；
- 截图验证 Dashboard / Live Transcript / History / Settings 四个页面；
- 在 Settings 中将主题切换为 Light 并点击 Save changes：界面切到浅色主题、出现成功提示，`settings.json` 中 `"theme": "light"`；
- 点击 Reset defaults：`"theme": "system"` 恢复；
- 关闭窗口后进程干净退出。

截图位于：

- `validation/phase1-dashboard.png`
- `validation/phase1-live.png`
- `validation/phase1-history.png`
- `validation/phase1-settings.png`
- `validation/phase1-settings-saved.png`

### 3.2 单元测试覆盖（23 项）

- 设置：默认值、JSON 往返、缺省字段补全、裁剪/修复非法值、缺失文件默认值、保存/重载、覆盖保存、损坏文件备份回退；
- SQLite：建库 + WAL + schema v1、迁移幂等、表/索引存在、会话排序与预览、级联删除、文件大小/路径信息；
- 模型注册表：元数据、auto/手动/未知模型解析、Missing/SizeMismatch/Installed 分类、目录不存在场景；
- 平台：nvidia-smi CSV 单/多 GPU 解析、异常行忽略、probe 不 panic；
- 错误：序列化结构与错误码；
- 启动初始化：隔离目录下创建 settings/DB/models，schema/WAL 正确。

---

## 4. 当前目录与文件清单（审查入口）

### 4.1 配置与文档

| 文件 | 说明 |
|---|---|
| `package.json` / `package-lock.json` | 前端与 Tauri CLI 依赖、脚本 |
| `vite.config.ts` / `tsconfig.json` / `index.html` | 前端构建与入口配置 |
| `src-tauri/Cargo.toml` / `Cargo.lock` / `build.rs` | Rust 依赖与 Tauri 构建脚本 |
| `src-tauri/tauri.conf.json` | 产品名、窗口、CSP、bundle 配置 |
| `src-tauri/capabilities/default.json` | 仅 `core:default` 权限 |
| `README.md` | 项目介绍、启动、结构、限制、路线图 |
| `THIRD_PARTY_NOTICES.md` | 模型/运行时/依赖许可声明 |
| `licenses/NVIDIA-Open-Model-License.html` | NVIDIA 开放模型许可快照 |
| `docs/development/PHASE_1_PLAN.md` | Phase 1 详细计划 + Phase 3 音频捕获阻塞点分析 |
| `docs/development/PHASE_1_REPORT.md` | Phase 1 完成报告（英文详细版） |
| `docs/development/PHASE_1_REVIEW_PACKAGE.md` | 本审查包 |
| `.github/workflows/ci.yml` | Windows CI：typecheck/build/fmt/clippy/test/tauri build |
| `scripts/check.ps1` | 本地同等质量门 |
| `validation/README.md` + 5 张截图 | 冒烟验证证据 |

### 4.2 源码入口

- 前端起点：`src/main.tsx` → `src/app/App.tsx` → `src/app/AppShell.tsx`
- 后端起点：`src-tauri/src/main.rs` → `src-tauri/src/lib.rs`
- 命令注册：`src-tauri/src/lib.rs` 中 `generate_handler![]`
- 设置 schema/存储：`src-tauri/src/settings/mod.rs`、`src-tauri/src/settings/store.rs`
- 数据库：`src-tauri/src/storage/mod.rs`
- 模型注册表：`src-tauri/src/models/mod.rs`
- Windows 探测：`src-tauri/src/platform/windows.rs`
- 前端 IPC 类型：`src/services/tauri.ts`

---

## 5. 已知限制与未解决事项（审查重点）

1. **没有捕获与识别能力**：字幕不生成是 Phase 1 范围外；不要将当前构建当作可用的转写应用。
2. **没有 Git 仓库/remote**：当前目录没有 `.git`、没有 `master`/`origin`（与开发规范描述不一致）；本阶段没有初始化仓库或提交，`.gitignore` 已准备好。需要将真实 GitHub 仓库接入后，CI 和分支流程才能生效。
3. **硬件不匹配**：验证机为 RTX 4060 Ti 8 GB / 32 GB RAM；任务目标为 RTX 4060 8 GB / 16 GB。Phase 2/7 需要在真实目标机重新验证 GPU 推理与长稳。
4. **未运行安装包 bundler**：仅用 `tauri build -- --no-bundle` 验证可执行文件；NSIS/MSI 打包尚未验证。
5. **模型未下载/未加载**：注册表仅元数据；未实现下载进度、SHA-256 校验、许可接受弹窗、加载/卸载。
6. **后期设置只持久化未生效**：音频源选择、字幕外观、历史数量、自动保存会话、启动最小化等已保存并展示，但对应行为分别在 Phase 3/4/5/6/7 接入；UI 已明确标注。
7. **GPU/音频/CI 硬件测试缺失**：CI 只做编译和单元测试，不包含 GPU/音频硬件测试；当前也没有任何性能数据（TTFT、RTF 等）。
8. **产物中无项目级 LICENSE**：产品代码许可待所有者决定；第三方/模型 notice 已准备。
9. **Phase 3 的关键前置风险**：Windows 进程回环 API 需要 `ActivateAudioInterfaceAsync` + `AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK` + `VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK`；浏览器按进程捕获全部标签页音频，无法单标签页；需要处理应用退出/重启/PID 变化、静音期、设备变化、DRM/独占音频不可捕获，且不得静默 fallback。

---

## 6. 下一阶段（Phase 2）工作包

目标：让 Voxen 能真正通过本地 NeMo-Speech.cpp 做流式英文识别（仍不包含应用音频捕获）。

1. **真实 C ABI FFI**：以 `src-tauri` 绑定的 `include/nemo_speech/asr.h` 为准（`nemo_speech_asr_create` / `destroy`、`streaming_recognize`、`stream_push_f32`、`stream_next`、`stream_finish`、`stream_close`、result accessors、`last_error`、`version`）。不发明不存在的函数。
2. **运行时与 DLL 加载**：打包/定位 NeMo-Speech.cpp v0.3.1 Windows CUDA 运行时（`nemo_speech_asr_c.dll` 及依赖 DLL），处理加载路径、CUDA 初始化失败、CPU fallback（`backend.gpu = -1`）。
3. **专用推理线程**：独立 worker 线程；有界队列 push 16 kHz mono f32 音频；从 `stream_next` 拉取结果；映射为 Rust 的 partial/final 事件与词级时间戳；处理取消与安全释放，避免 double free / dangling pointer。
4. **模型管理**：实现 Nemotron Q8_0 GGUF 的显式用户确认下载（官方/镜像 URL）、进度事件、临时文件原子写入、SHA-256 校验、许可接受（`onboarding.modelNoticeAccepted`）、加载/卸载与错误状态。
5. **流式验收**：用本地 16 kHz mono 测试 WAV 走原生引擎，验证 partial/final 事件正确；在真实目标机（RTX 4060 8 GB）记录实际测量结果，不用编译通过冒充 GPU 测试通过。
6. **测试**：硬件无关的 FFI 封装/错误映射/校验和测试加入 CI；硬件相关测试单独记录在 `validation/`。

---

## 7. 建议审查清单

- [ ] 确认产品节奏：是否接受先完成 Phase 2（ASR 引擎）和 Phase 3（应用级捕获）后才生成字幕；当前版本仅为 Phase 1 基础工程。
- [ ] 审查 `docs/development/PHASE_1_PLAN.md` §7 中 Phase 3 应用级捕获方案与浏览器多标签页限制的说明是否符合产品预期。
- [ ] 审查设置 schema（`src-tauri/src/settings/mod.rs`）与 SQLite schema（`src-tauri/src/storage/mod.rs`）是否满足后续转录/历史需求。
- [ ] 审查模型许可与下载策略（`THIRD_PARTY_NOTICES.md`、`src-tauri/src/models/mod.rs`）。
- [ ] 确认 Git 仓库/remote 信息，并为项目补充正式代码许可。
- [ ] 在真实 RTX 4060 8 GB / 16 GB RAM 机器上安排 Phase 2 验收。
