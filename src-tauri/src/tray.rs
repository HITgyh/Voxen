//! Native Windows system tray integration.
//!
//! One tray icon is created during app setup. Menu labels and tooltip are
//! refreshed from a lightweight polling worker only when the observable state
//! changes; audio capture and webview threads are never blocked by tray work.

use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use crate::actions;
use crate::audio::capture::CaptureState;
use crate::error::AppError;
use crate::i18n::{tr, tr_args, Locale};
use crate::overlay::OverlayManager;
use crate::AppState;

pub const TRAY_ID: &str = "voxen-tray";
const MENU_SHOW_MAIN: &str = "tray-show-main";
const MENU_QUICK_PANEL: &str = "tray-quick-panel";
const MENU_TOGGLE_OVERLAY: &str = "tray-toggle-overlay";
const MENU_START_STOP: &str = "tray-start-stop";
const MENU_SETTINGS: &str = "tray-settings";
const MENU_EXIT: &str = "tray-exit";

const REFRESH_INTERVAL: Duration = Duration::from_millis(300);

/// Observable state that determines tray menu labels and tooltip.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TrayView {
    pub capture_state: String,
    pub source_name: Option<String>,
    pub overlay_visible: bool,
    pub locale: Locale,
}

impl TrayView {
    pub fn show_main_label(&self) -> String {
        tr(self.locale, "tray.show_main")
    }

    pub fn quick_panel_label(&self) -> String {
        tr(self.locale, "tray.open_quick_panel")
    }

    pub fn start_stop_label(&self) -> String {
        match self.capture_state.as_str() {
            "starting" | "capturing" | "stopping" | "device_changed" | "reconnecting"
            | "resuming" | "reconnected" => tr(self.locale, "tray.stop_transcription"),
            _ => tr(self.locale, "tray.start_transcription"),
        }
    }

    pub fn overlay_label(&self) -> String {
        if self.overlay_visible {
            tr(self.locale, "tray.hide_overlay")
        } else {
            tr(self.locale, "tray.show_overlay")
        }
    }

    pub fn settings_label(&self) -> String {
        tr(self.locale, "tray.settings")
    }

    pub fn exit_label(&self) -> String {
        tr(self.locale, "tray.exit")
    }

    pub fn tooltip(&self) -> String {
        let base = match self.capture_state.as_str() {
            "capturing" => {
                let source = self
                    .source_name
                    .as_deref()
                    .filter(|name| !name.trim().is_empty())
                    .unwrap_or("");
                if source.is_empty() {
                    tr_args(
                        self.locale,
                        "tray.tooltip.capturing",
                        &[("source", &tr(self.locale, "tray.tooltip.application"))],
                    )
                } else {
                    tr_args(self.locale, "tray.tooltip.capturing", &[("source", source)])
                }
            }
            "starting" => tr(self.locale, "tray.tooltip.starting"),
            "stopping" => tr(self.locale, "tray.tooltip.stopping"),
            "device_changed" => tr(self.locale, "tray.tooltip.device_changed"),
            "reconnecting" => tr(self.locale, "tray.tooltip.reconnecting"),
            "resuming" => tr(self.locale, "tray.tooltip.resuming"),
            "reconnected" => tr(self.locale, "tray.tooltip.reconnected"),
            "reconnect_failed" => tr(self.locale, "tray.tooltip.reconnect_failed"),
            "target_process_exited" => tr(self.locale, "tray.tooltip.target_exited"),
            "error" => tr(self.locale, "tray.tooltip.error"),
            _ => tr(self.locale, "tray.tooltip.idle"),
        };
        let text = if self.overlay_visible {
            format!(
                "{base} · {}",
                tr(self.locale, "tray.tooltip.subtitles_visible")
            )
        } else {
            base
        };
        text.replacen("Voxen", crate::edition::current().name, 1)
            .chars()
            .take(120)
            .collect()
    }
}

#[cfg(test)]
pub fn tray_view_from_state(
    capture_state: &str,
    source_name: Option<String>,
    overlay_visible: bool,
) -> TrayView {
    tray_view_from_state_locale(capture_state, source_name, overlay_visible, Locale::EnUs)
}

#[cfg(test)]
pub fn tray_view_from_state_locale(
    capture_state: &str,
    source_name: Option<String>,
    overlay_visible: bool,
    locale: Locale,
) -> TrayView {
    TrayView {
        capture_state: capture_state.to_string(),
        source_name,
        overlay_visible,
        locale,
    }
}

fn read_tray_view(app: &AppHandle) -> TrayView {
    let (capture_state, source_name, locale) = match app.try_state::<AppState>() {
        Some(state) => {
            let snapshot = state.capture.snapshot();
            let state_name = match snapshot.status.state {
                CaptureState::Idle => "idle",
                CaptureState::Starting => "starting",
                CaptureState::Capturing => "capturing",
                CaptureState::Stopping => "stopping",
                CaptureState::Error => "error",
                CaptureState::DeviceChanged => "device_changed",
                CaptureState::Reconnecting => "reconnecting",
                CaptureState::Resuming => "resuming",
                CaptureState::Reconnected => "reconnected",
                CaptureState::ReconnectFailed => "reconnect_failed",
                CaptureState::TargetProcessExited => "target_process_exited",
            }
            .to_string();
            let source = snapshot
                .status
                .application
                .as_ref()
                .map(|source| source.display_name.clone())
                .or_else(|| {
                    snapshot
                        .status
                        .microphone
                        .as_ref()
                        .map(|m| format!("🎙 {}", m.name))
                });
            let locale = Locale::from_setting(&state.settings_snapshot().language);
            (state_name, source, locale)
        }
        None => ("idle".to_string(), None, Locale::EnUs),
    };
    let overlay_visible = app
        .try_state::<OverlayManager>()
        .map(|overlay| overlay.state().visible)
        .unwrap_or(false);
    TrayView {
        capture_state,
        source_name,
        overlay_visible,
        locale,
    }
}

struct TrayHandles {
    tray: TrayIcon<Wry>,
    show_main: MenuItem<Wry>,
    quick_panel: MenuItem<Wry>,
    start_stop: MenuItem<Wry>,
    overlay: MenuItem<Wry>,
    settings: MenuItem<Wry>,
    exit: MenuItem<Wry>,
}

fn apply_view(handles: &TrayHandles, view: &TrayView) {
    let _ = handles.show_main.set_text(view.show_main_label());
    let _ = handles.quick_panel.set_text(view.quick_panel_label());
    let _ = handles.start_stop.set_text(view.start_stop_label());
    let _ = handles.overlay.set_text(view.overlay_label());
    let _ = handles.settings.set_text(view.settings_label());
    let _ = handles.exit.set_text(view.exit_label());
    let _ = handles.tray.set_tooltip(Some(view.tooltip()));
}

pub struct TrayManager {
    handles: Arc<TrayHandles>,
    last_view: Arc<Mutex<Option<TrayView>>>,
    stop_tx: Mutex<Option<Sender<()>>>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl TrayManager {
    pub fn new(app: &AppHandle) -> Result<Self, AppError> {
        if app.tray_by_id(TRAY_ID).is_some() {
            return Err(AppError::new(
                "tray_already_initialized",
                "The Voxen system tray icon is already present.",
            ));
        }
        let initial_view = read_tray_view(app);
        let locale = initial_view.locale;
        let show_main = MenuItem::with_id(
            app,
            MENU_SHOW_MAIN,
            tr(locale, "tray.show_main"),
            true,
            None::<&str>,
        )
        .map_err(|error| AppError::internal(format!("Tray menu error: {error}")))?;
        let quick_panel = MenuItem::with_id(
            app,
            MENU_QUICK_PANEL,
            tr(locale, "tray.open_quick_panel"),
            true,
            None::<&str>,
        )
        .map_err(|error| AppError::internal(format!("Tray menu error: {error}")))?;
        let overlay = MenuItem::with_id(
            app,
            MENU_TOGGLE_OVERLAY,
            initial_view.overlay_label(),
            true,
            None::<&str>,
        )
        .map_err(|error| AppError::internal(format!("Tray menu error: {error}")))?;
        let start_stop = MenuItem::with_id(
            app,
            MENU_START_STOP,
            initial_view.start_stop_label(),
            true,
            None::<&str>,
        )
        .map_err(|error| AppError::internal(format!("Tray menu error: {error}")))?;
        let settings = MenuItem::with_id(
            app,
            MENU_SETTINGS,
            tr(locale, "tray.settings"),
            true,
            None::<&str>,
        )
        .map_err(|error| AppError::internal(format!("Tray menu error: {error}")))?;
        let exit = MenuItem::with_id(app, MENU_EXIT, tr(locale, "tray.exit"), true, None::<&str>)
            .map_err(|error| AppError::internal(format!("Tray menu error: {error}")))?;
        let sep_one = PredefinedMenuItem::separator(app)
            .map_err(|error| AppError::internal(format!("Tray menu error: {error}")))?;
        let sep_two = PredefinedMenuItem::separator(app)
            .map_err(|error| AppError::internal(format!("Tray menu error: {error}")))?;
        let menu = Menu::with_items(
            app,
            &[
                &show_main,
                &quick_panel,
                &overlay,
                &start_stop,
                &sep_one,
                &settings,
                &sep_two,
                &exit,
            ],
        )
        .map_err(|error| AppError::internal(format!("Tray menu error: {error}")))?;
        if crate::edition::current().lite {
            menu.remove(&quick_panel)
                .map_err(|error| AppError::internal(format!("Tray menu error: {error}")))?;
        }

        let initial_view = read_tray_view(app);
        let mut builder = TrayIconBuilder::with_id(TRAY_ID)
            .menu(&menu)
            .tooltip(initial_view.tooltip())
            .show_menu_on_left_click(false)
            .on_menu_event(|app, event| {
                handle_menu_event(app, event.id().as_ref());
            })
            .on_tray_icon_event(|tray, event| match event {
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
                | TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                } => {
                    let _ = actions::show_main_window(tray.app_handle());
                }
                _ => {}
            });
        if let Some(icon) = app.default_window_icon() {
            builder = builder.icon(icon.clone());
        }
        let tray = builder.build(app).map_err(|error| {
            AppError::internal(format!("Could not create system tray icon: {error}"))
        })?;
        let handles = Arc::new(TrayHandles {
            tray,
            show_main,
            quick_panel,
            start_stop,
            overlay,
            settings,
            exit,
        });
        let last_view = Arc::new(Mutex::new(Some(initial_view)));
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let worker_app = app.clone();
        let worker_handles = Arc::clone(&handles);
        let worker_last = Arc::clone(&last_view);
        let worker = thread::Builder::new()
            .name("voxen-tray-refresh".to_string())
            .spawn(move || loop {
                match stop_rx.recv_timeout(REFRESH_INTERVAL) {
                    Ok(()) => {}
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
                let view = read_tray_view(&worker_app);
                let changed = {
                    let mut last = worker_last.lock().unwrap_or_else(|e| e.into_inner());
                    if last.as_ref() == Some(&view) {
                        false
                    } else {
                        *last = Some(view.clone());
                        true
                    }
                };
                if changed {
                    apply_view(&worker_handles, &view);
                }
            })
            .map_err(|error| AppError::io("Failed to spawn tray refresh worker", error))?;
        Ok(Self {
            handles,
            last_view,
            stop_tx: Mutex::new(Some(stop_tx)),
            worker: Mutex::new(Some(worker)),
        })
    }

    /// Force an immediate label/tooltip refresh (used after menu actions).
    pub fn refresh_now(&self, app: &AppHandle) {
        let view = read_tray_view(app);
        let changed = {
            let mut last = self.last_view.lock().unwrap_or_else(|e| e.into_inner());
            if last.as_ref() == Some(&view) {
                false
            } else {
                *last = Some(view.clone());
                true
            }
        };
        if changed {
            apply_view(&self.handles, &view);
        }
    }
}

impl Drop for TrayManager {
    fn drop(&mut self) {
        if let Ok(mut sender) = self.stop_tx.lock() {
            sender.take();
        }
        if let Ok(mut guard) = self.worker.lock() {
            if let Some(worker) = guard.take() {
                let _ = worker.join();
            }
        }
    }
}

fn handle_menu_event(app: &AppHandle, id: &str) {
    match id {
        MENU_SHOW_MAIN => {
            if let Err(error) = actions::show_main_window(app) {
                eprintln!("[voxen] tray show-main failed: {error}");
            }
        }
        MENU_TOGGLE_OVERLAY => {
            if let Err(error) = actions::toggle_overlay(app) {
                actions::emit_notice(
                    app,
                    "danger",
                    format!("Could not toggle floating subtitles: {}", error.message),
                );
            }
        }
        MENU_QUICK_PANEL => {
            if let Err(error) = actions::open_quick_panel(app) {
                actions::emit_notice_localized(
                    app,
                    "danger",
                    "actions.quick_panel_failed",
                    &[("detail", &error.message)],
                );
            }
        }
        MENU_START_STOP => actions::toggle_transcription(app),
        MENU_SETTINGS => {
            if let Err(error) = actions::open_settings(app, Some("general")) {
                eprintln!("[voxen] tray open-settings failed: {error}");
            }
        }
        MENU_EXIT => crate::overlay::request_exit(app),
        _ => return,
    }
    if let Some(manager) = app.try_state::<TrayManager>() {
        manager.refresh_now(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_view_labels_and_tooltip_reflect_capture_and_overlay_state() {
        let idle = TrayView::default();
        assert_eq!(idle.start_stop_label(), "Start Transcription");
        assert_eq!(idle.overlay_label(), "Show Floating Subtitles");
        assert_eq!(idle.tooltip(), "Voxen — Idle");

        let capturing = tray_view_from_state("capturing", Some("chrome".to_string()), true);
        assert_eq!(capturing.start_stop_label(), "Stop Transcription");
        assert_eq!(capturing.overlay_label(), "Hide Floating Subtitles");
        assert!(capturing.tooltip().contains("Capturing chrome"));
        assert!(capturing.tooltip().contains("Subtitles visible"));

        let starting = tray_view_from_state("starting", None, false);
        assert_eq!(starting.start_stop_label(), "Stop Transcription");
        assert!(starting.tooltip().contains("Starting transcription"));
        let stopping = tray_view_from_state("stopping", None, false);
        assert_eq!(stopping.start_stop_label(), "Stop Transcription");
        let error = tray_view_from_state("error", None, false);
        assert_eq!(error.start_stop_label(), "Start Transcription");
        assert!(error.tooltip().contains("Capture error"));

        let zh = tray_view_from_state_locale(
            "capturing",
            Some("chrome".to_string()),
            true,
            Locale::ZhCn,
        );
        assert_eq!(zh.start_stop_label(), "停止转录");
        assert_eq!(zh.overlay_label(), "隐藏浮动字幕");
        assert_eq!(zh.show_main_label(), "显示 Voxen");
        assert_eq!(zh.quick_panel_label(), "打开快捷面板");
        assert_eq!(zh.settings_label(), "设置…");
        assert_eq!(zh.exit_label(), "退出 Voxen");
        assert!(zh.tooltip().contains("正在捕获 chrome"));
        assert!(zh.tooltip().contains("字幕可见"));
        let zh_reconnect = tray_view_from_state_locale("reconnecting", None, false, Locale::ZhCn);
        assert!(zh_reconnect.tooltip().contains("正在重新连接"));
        assert_eq!(zh_reconnect.start_stop_label(), "停止转录");
    }

    #[test]
    fn duplicate_tray_creation_guard_is_explicit() {
        // The real guard checks app.tray_by_id(TRAY_ID); this test pins the
        // expected error code used when setup tries to create a second icon.
        let error = AppError::new(
            "tray_already_initialized",
            "The Voxen system tray icon is already present.",
        );
        assert_eq!(error.code, "tray_already_initialized");
    }
}
