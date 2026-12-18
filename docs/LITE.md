# Voxen Lite

[English](#english) · [下载发行版](https://github.com/HITgyh/Voxen/releases) · [标准版说明](../README.zh-CN.md)

## 第一次使用

1. 选择带有 `Voxen-Lite_` 前缀的 Windows x64 安装包。使用 PowerShell 的 `Get-FileHash` 核对同一发行版中 `SHA256SUMS.txt` 对应的文件名和哈希值。
2. 需要中文翻译时，在安装向导选择 **Yes**，按提示审阅 Intel OpenMP 许可。静默安装会跳过下载。如需补装，请重新运行交互式安装。
3. 播放视频，在 Lite 中选择正在发声的应用和对白语言。只捕获所选应用及其子进程的音频。
4. 点击 **模型管理**，确认相应模型许可并下载缺少的模型。同一 Windows 用户默认共享两版的识别和翻译模型。Lite 读取标准版已明确确认的模型 ID，界面偏好和音源选择独立保存。
5. 按需开启中文翻译，选择原文、双语或译文，再开始转录。模型就绪后可离线使用。

## 如何控制字幕

| 操作 | 结果 |
| --- | --- |
| 开始转录 | 显示浮动字幕 |
| 停止转录 | 会话结束时隐藏字幕 |
| 隐藏字幕 | 只隐藏浮窗，继续转录 |
| 点击主窗口 × | 隐藏到系统托盘，可从托盘恢复 |
| 点击页面或托盘的退出 | 退出进程，转录中会要求确认 |

Lite 不保存转录历史。需要导出文件时，请在开始前选择标准版。两版使用相同的默认全局快捷键，建议一次只运行一个版本。

## English

Download the Windows x64 installer beginning with `Voxen-Lite_`. Check its filename and SHA-256 against the same release’s checksum file. For Chinese translation, choose **Yes** during interactive setup and review the Intel OpenMP license. Silent installation skips this download.

Play audio, select the application and spoken language, then open **Models** to review licenses and install missing models. Lite shares the default model folders with Standard under the same Windows account. Preferences are separate. Enable translation if desired and start transcription.

Starting shows the captions. Stopping hides them when the session ends. Hiding captions alone keeps recognition running. **×** hides the window to the tray. **Exit** quits the application. Use Standard for saved transcripts and exports. Run one edition at a time to avoid global shortcut conflicts.

## Local development

With the [build prerequisites](RELEASE_GUIDE.md) installed, use `npm run lite:dev` for development or `npm run lite:build` for a local installer. The default output is `src-tauri/target/lite/release/bundle/nsis/`. The release pipeline replaces the space in the Lite installer name with a hyphen.
