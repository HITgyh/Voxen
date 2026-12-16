//! Backend-generated localized strings for native UI surfaces (tray menu,
//! tray tooltips, and notification banners). Frontend UI strings live in
//! `src/i18n/locales`. Recognition language is always English and independent
//! of the interface locale.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Locale {
    #[default]
    EnUs,
    ZhCn,
}

impl Locale {
    pub const EN_US: &'static str = "en-US";
    pub const ZH_CN: &'static str = "zh-CN";

    pub fn from_setting(value: &str) -> Self {
        match value.trim() {
            "zh-CN" | "zh_CN" | "zh" => Locale::ZhCn,
            _ => Locale::EnUs,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Locale::EnUs => Self::EN_US,
            Locale::ZhCn => Self::ZH_CN,
        }
    }
}

fn lookup(locale: Locale, key: &str) -> Option<&'static str> {
    let en = matches!(locale, Locale::EnUs);
    Some(match key {
        // System tray
        "tray.show_main" => {
            if en {
                "Show Voxen"
            } else {
                "显示 Voxen"
            }
        }
        "tray.open_quick_panel" => {
            if en {
                "Open Quick Panel"
            } else {
                "打开快捷面板"
            }
        }
        "tray.show_overlay" => {
            if en {
                "Show Floating Subtitles"
            } else {
                "显示浮动字幕"
            }
        }
        "tray.hide_overlay" => {
            if en {
                "Hide Floating Subtitles"
            } else {
                "隐藏浮动字幕"
            }
        }
        "tray.start_transcription" => {
            if en {
                "Start Transcription"
            } else {
                "开始转录"
            }
        }
        "tray.stop_transcription" => {
            if en {
                "Stop Transcription"
            } else {
                "停止转录"
            }
        }
        "tray.settings" => {
            if en {
                "Settings…"
            } else {
                "设置…"
            }
        }
        "tray.exit" => {
            if en {
                "Exit Voxen"
            } else {
                "退出 Voxen"
            }
        }
        "tray.tooltip.idle" => {
            if en {
                "Voxen — Idle"
            } else {
                "Voxen — 空闲"
            }
        }
        "tray.tooltip.capturing" => {
            if en {
                "Voxen — Capturing {source}"
            } else {
                "Voxen — 正在捕获 {source}"
            }
        }
        "tray.tooltip.application" => {
            if en {
                "application"
            } else {
                "所选应用"
            }
        }
        "tray.tooltip.starting" => {
            if en {
                "Voxen — Starting transcription…"
            } else {
                "Voxen — 正在开始转录…"
            }
        }
        "tray.tooltip.stopping" => {
            if en {
                "Voxen — Stopping and finalizing…"
            } else {
                "Voxen — 正在停止并保存…"
            }
        }
        "tray.tooltip.error" => {
            if en {
                "Voxen — Capture error (open Voxen)"
            } else {
                "Voxen — 捕获出错（请打开 Voxen）"
            }
        }
        "tray.tooltip.device_changed" => {
            if en {
                "Voxen — Audio output device changed"
            } else {
                "Voxen — 检测到音频输出设备变化"
            }
        }
        "tray.tooltip.reconnecting" => {
            if en {
                "Voxen — Reconnecting to selected application…"
            } else {
                "Voxen — 正在重新连接所选应用……"
            }
        }
        "tray.tooltip.resuming" => {
            if en {
                "Voxen — Waiting for audio after reconnect…"
            } else {
                "Voxen — 已重连，正在等待音频…"
            }
        }
        "tray.tooltip.reconnected" => {
            if en {
                "Voxen — Audio capture restored"
            } else {
                "Voxen — 音频捕获已恢复"
            }
        }
        "tray.tooltip.reconnect_failed" => {
            if en {
                "Voxen — Could not restore audio capture"
            } else {
                "Voxen — 无法恢复音频捕获"
            }
        }
        "tray.tooltip.target_exited" => {
            if en {
                "Voxen — Selected application exited"
            } else {
                "Voxen — 所选应用已退出"
            }
        }
        "tray.tooltip.subtitles_visible" => {
            if en {
                "Subtitles visible"
            } else {
                "字幕可见"
            }
        }
        // Action notifications
        "actions.starting" => {
            if en {
                "Stopping transcription and finalizing the session…"
            } else {
                "正在停止转录并保存会话……"
            }
        }
        "actions.stop_failed" => {
            if en {
                "Could not stop transcription. Open Voxen Diagnostics for details."
            } else {
                "无法停止转录。请打开 Voxen 诊断信息查看详情。"
            }
        }
        "actions.started" => {
            if en {
                "Transcription started from the confirmed source."
            } else {
                "已从已确认的音源开始转录。"
            }
        }
        "actions.start_failed" => {
            if en {
                "Could not start transcription: {detail}"
            } else {
                "无法开始转录：{detail}"
            }
        }
        "actions.start_task_failed" => {
            if en {
                "Could not start transcription task: {detail}"
            } else {
                "无法启动转录任务：{detail}"
            }
        }
        "actions.overlay_failed" => {
            if en {
                "Overlay shortcut failed: {detail}"
            } else {
                "浮动字幕快捷键操作失败：{detail}"
            }
        }
        "actions.follow_resumed" => {
            if en {
                "Floating subtitles follow-latest resumed."
            } else {
                "浮动字幕已恢复跟随最新内容。"
            }
        }
        "actions.follow_paused" => {
            if en {
                "Floating subtitles follow-latest paused."
            } else {
                "浮动字幕已暂停跟随最新内容。"
            }
        }
        "actions.follow_failed" => {
            if en {
                "Follow-latest shortcut failed: {detail}"
            } else {
                "跟随最新内容快捷键操作失败：{detail}"
            }
        }
        "actions.quick_panel_failed" => {
            if en {
                "Could not open Quick Panel: {detail}"
            } else {
                "无法打开快捷面板：{detail}"
            }
        }
        _ => return None,
    })
}

/// Translate a backend key for the selected interface locale.
pub fn tr(locale: Locale, key: &str) -> String {
    lookup(locale, key).unwrap_or(key).to_string()
}

/// Translate and substitute `{name}` placeholders.
pub fn tr_args(locale: Locale, key: &str, args: &[(&str, &str)]) -> String {
    let mut text = tr(locale, key);
    for (name, value) in args {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_parsing_and_codes() {
        assert_eq!(Locale::from_setting("en-US"), Locale::EnUs);
        assert_eq!(Locale::from_setting("en"), Locale::EnUs);
        assert_eq!(Locale::from_setting("zh-CN"), Locale::ZhCn);
        assert_eq!(Locale::from_setting("  zh-CN "), Locale::ZhCn);
        assert_eq!(Locale::from_setting("fr-FR"), Locale::EnUs);
        assert_eq!(Locale::EnUs.code(), "en-US");
        assert_eq!(Locale::ZhCn.code(), "zh-CN");
    }

    #[test]
    fn tray_and_action_strings_are_localized() {
        assert_eq!(
            tr(Locale::EnUs, "tray.start_transcription"),
            "Start Transcription"
        );
        assert_eq!(tr(Locale::ZhCn, "tray.start_transcription"), "开始转录");
        assert_eq!(tr(Locale::ZhCn, "tray.stop_transcription"), "停止转录");
        assert_eq!(tr(Locale::ZhCn, "tray.show_overlay"), "显示浮动字幕");
        assert_eq!(tr(Locale::ZhCn, "tray.open_quick_panel"), "打开快捷面板");
        assert_eq!(
            tr_args(
                Locale::EnUs,
                "tray.tooltip.capturing",
                &[("source", "chrome")]
            ),
            "Voxen — Capturing chrome"
        );
        assert_eq!(
            tr_args(
                Locale::ZhCn,
                "tray.tooltip.capturing",
                &[("source", "chrome")]
            ),
            "Voxen — 正在捕获 chrome"
        );
        assert!(tr(Locale::ZhCn, "tray.tooltip.reconnecting").contains("正在重新连接"));
        assert_eq!(tr(Locale::ZhCn, "missing.key"), "missing.key");
    }
}
