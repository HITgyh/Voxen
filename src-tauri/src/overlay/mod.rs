//! Floating subtitle overlay: window lifecycle, persisted appearance/behavior
//! settings, multi-monitor position restoration, click-through, and exit flow.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::Mutex;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, PhysicalSize, WebviewWindow,
};

use crate::error::AppError;
use crate::settings::{
    AppSettings, SubtitleDisplayMode, SubtitleSettings, SubtitleTextAlign, SubtitleVerticalAlign,
    WindowSettings,
};
#[cfg(test)]
use crate::transcript::TranscriptEvent;
use crate::AppState;

pub const OVERLAY_LABEL: &str = "overlay";
pub const MAIN_LABEL: &str = "main";
pub const OVERLAY_MIN_WIDTH: u32 = 360;
pub const OVERLAY_MIN_HEIGHT: u32 = 96;
const GEOMETRY_DEBOUNCE_MS: u64 = 300;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonitorRect {
    pub name: Option<String>,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub work_x: i32,
    pub work_y: i32,
    pub work_width: u32,
    pub work_height: u32,
    pub is_primary: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PositionDecision {
    pub x: i32,
    pub y: i32,
    pub reset: bool,
}

pub(crate) fn intersection_visible(
    window_x: i32,
    window_y: i32,
    window_w: u32,
    window_h: u32,
    monitor: &MonitorRect,
) -> bool {
    let left = window_x as i64;
    let top = window_y as i64;
    let right = left + window_w as i64;
    let bottom = top + window_h as i64;
    let m_left = monitor.x as i64;
    let m_top = monitor.y as i64;
    let m_right = m_left + monitor.width as i64;
    let m_bottom = m_top + monitor.height as i64;
    let overlap_w = (right.min(m_right) - left.max(m_left)).max(0);
    let overlap_h = (bottom.min(m_bottom) - top.max(m_top)).max(0);
    overlap_w >= (window_w as i64).min(120) && overlap_h >= (window_h as i64).min(48)
}

/// Choose a physical top-left position for the overlay from persisted
/// coordinates using the actual monitor geometry supplied by the OS.
/// Returns `reset=true` when the saved position was missing, off all screens,
/// or monitors are unavailable.
pub fn resolve_overlay_position(
    saved: Option<(i32, i32)>,
    window_w: u32,
    window_h: u32,
    monitors: &[MonitorRect],
) -> PositionDecision {
    if let Some((x, y)) = saved {
        if monitors
            .iter()
            .any(|monitor| intersection_visible(x, y, window_w, window_h, monitor))
        {
            return PositionDecision { x, y, reset: false };
        }
    }

    let default_monitor = monitors
        .iter()
        .find(|monitor| monitor.is_primary)
        .or_else(|| monitors.first());
    let Some(monitor) = default_monitor else {
        return PositionDecision {
            x: 100,
            y: 100,
            reset: true,
        };
    };
    let use_work_area = monitor.work_width > 0 && monitor.work_height > 0;
    let area_x = if use_work_area {
        monitor.work_x
    } else {
        monitor.x
    };
    let area_y = if use_work_area {
        monitor.work_y
    } else {
        monitor.y
    };
    let area_w = if use_work_area {
        monitor.work_width
    } else {
        monitor.width
    };
    let area_h = if use_work_area {
        monitor.work_height
    } else {
        monitor.height
    };
    let area_x = area_x as i64;
    let area_y = area_y as i64;
    let area_w = area_w as i64;
    let area_h = area_h as i64;
    let w = window_w as i64;
    let h = window_h as i64;

    let centered_x = area_x + (area_w - w) / 2;
    let x = centered_x.clamp(area_x, (area_x + area_w - w).max(area_x));
    let preferred_bottom = area_y + area_h - h - 48;
    let y = preferred_bottom
        .max(area_y)
        .min((area_y + area_h - h).max(area_y));
    PositionDecision {
        x: x as i32,
        y: y as i32,
        reset: true,
    }
}

/// Effective window size in logical pixels, enforcing the native minimum.
pub fn effective_overlay_size(settings: &SubtitleSettings) -> (u32, u32) {
    (
        settings.width.clamp(OVERLAY_MIN_WIDTH, 1600),
        settings.height.clamp(OVERLAY_MIN_HEIGHT, 600),
    )
}

/// Click-through is suspended while the user is editing overlay settings so
/// the overlay cannot become permanently inaccessible.
pub fn effective_click_through(saved_click_through: bool, editing: bool) -> bool {
    saved_click_through && !editing
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SubtitlePatch {
    pub font_family: Option<String>,
    pub font_size: Option<u32>,
    pub hide_after_seconds: Option<u32>,
    pub font_weight: Option<u32>,
    pub font_color: Option<String>,
    pub text_align: Option<SubtitleTextAlign>,
    pub line_height: Option<f32>,
    pub background_color: Option<String>,
    pub background_opacity: Option<f32>,
    pub window_opacity: Option<f32>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub padding: Option<u32>,
    pub border_radius: Option<u32>,
    pub vertical_align: Option<SubtitleVerticalAlign>,
    pub max_lines: Option<u32>,
    pub display_mode: Option<SubtitleDisplayMode>,
    pub show_previous: Option<bool>,
    pub always_on_top: Option<bool>,
    pub auto_scroll: Option<bool>,
    pub follow_latest: Option<bool>,
    pub click_through: Option<bool>,
}

/// Apply a partial settings patch (only `Some` fields are changed).
pub fn apply_subtitle_patch(settings: &mut SubtitleSettings, patch: SubtitlePatch) {
    if let Some(value) = patch.font_family {
        settings.font_family = value;
    }
    if let Some(value) = patch.hide_after_seconds {
        settings.hide_after_seconds = value;
    }
    if let Some(value) = patch.font_size {
        settings.font_size = value;
    }
    if let Some(value) = patch.font_weight {
        settings.font_weight = value;
    }
    if let Some(value) = patch.font_color {
        settings.font_color = value;
    }
    if let Some(value) = patch.text_align {
        settings.text_align = value;
    }
    if let Some(value) = patch.line_height {
        settings.line_height = value;
    }
    if let Some(value) = patch.background_color {
        settings.background_color = value;
    }
    if let Some(value) = patch.background_opacity {
        settings.background_opacity = value;
    }
    if let Some(value) = patch.window_opacity {
        settings.window_opacity = value;
    }
    if let Some(value) = patch.width {
        settings.width = value;
    }
    if let Some(value) = patch.height {
        settings.height = value;
    }
    if let Some(value) = patch.padding {
        settings.padding = value;
    }
    if let Some(value) = patch.border_radius {
        settings.border_radius = value;
    }
    if let Some(value) = patch.vertical_align {
        settings.vertical_align = value;
    }
    if let Some(value) = patch.max_lines {
        settings.max_lines = value;
    }
    if let Some(value) = patch.display_mode {
        settings.display_mode = value;
    }
    if let Some(value) = patch.show_previous {
        settings.show_previous = value;
    }
    if let Some(value) = patch.always_on_top {
        settings.always_on_top = value;
    }
    if let Some(value) = patch.auto_scroll {
        settings.auto_scroll = value;
    }
    if let Some(value) = patch.follow_latest {
        settings.follow_latest = value;
    }
    if let Some(value) = patch.click_through {
        settings.click_through = value;
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OverlayState {
    pub visible: bool,
    /// Persisted click-through preference.
    pub click_through: bool,
    /// Whether the overlay currently ignores cursor events (temporarily false while editing).
    pub effective_click_through: bool,
    pub editing: bool,
    pub always_on_top: bool,
    pub display_mode: SubtitleDisplayMode,
    pub width: u32,
    pub height: u32,
    pub x: Option<i32>,
    pub y: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExitRequestedPayload {
    pub active_session: bool,
}

/// Main-window/overlay close request helper: an active session is never
/// terminated silently. Without an active session the app exits cleanly.
pub fn request_exit(app: &AppHandle) {
    let active = app
        .try_state::<AppState>()
        .map(|state| {
            state.capture.is_active()
                || state.sessions.get_active_session().is_some()
                || state.asr.is_busy()
        })
        .unwrap_or(false);
    // Even after capture stops there can be outstanding final translations.
    let _ = crate::actions::show_main_window(app);
    let _ = app.emit_to(
        MAIN_LABEL,
        "exit-requested",
        ExitRequestedPayload {
            active_session: active,
        },
    );
}

/// Called after settings are persisted from the main window or overlay
/// controls: apply to the native window and broadcast to all webviews.
pub fn notify_settings_changed(app: &AppHandle, settings: &AppSettings) {
    if let Some(manager) = app.try_state::<OverlayManager>() {
        if let Err(error) = manager.apply_settings(&settings.subtitle) {
            eprintln!("[voxen] failed to apply overlay settings: {error}");
        }
    }
    let _ = app.emit("subtitle-settings", &settings.subtitle);
}

#[derive(Debug, Clone, Copy, Default)]
struct GeometryUpdate {
    x: Option<i32>,
    y: Option<i32>,
    width: Option<u32>,
    height: Option<u32>,
}

impl GeometryUpdate {
    fn merge(&mut self, next: GeometryUpdate) {
        if let Some(value) = next.x {
            self.x = Some(value);
        }
        if let Some(value) = next.y {
            self.y = Some(value);
        }
        if let Some(value) = next.width {
            self.width = Some(value);
        }
        if let Some(value) = next.height {
            self.height = Some(value);
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct MainGeometryUpdate {
    x: Option<i32>,
    y: Option<i32>,
    width: Option<u32>,
    height: Option<u32>,
}

impl MainGeometryUpdate {
    fn merge(&mut self, next: MainGeometryUpdate) {
        if let Some(value) = next.x {
            self.x = Some(value);
        }
        if let Some(value) = next.y {
            self.y = Some(value);
        }
        if let Some(value) = next.width {
            self.width = Some(value);
        }
        if let Some(value) = next.height {
            self.height = Some(value);
        }
    }
}

/// Decide the main window's restored size/position. Sizes are logical pixels;
/// positions are physical screen coordinates validated against real monitors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MainWindowDecision {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub x: Option<i32>,
    pub y: Option<i32>,
}

pub fn resolve_main_window(
    saved: &WindowSettings,
    scale: f64,
    monitors: &[MonitorRect],
) -> MainWindowDecision {
    let scale = if scale.is_finite() && scale > 0.1 {
        scale
    } else {
        1.0
    };
    let width = saved.main_width.map(|w| w.clamp(1024, 7680));
    let height = saved.main_height.map(|h| h.clamp(680, 4320));
    let logical_w = width.unwrap_or(1280);
    let logical_h = height.unwrap_or(820);
    let physical_w = ((logical_w as f64) * scale).round().max(1.0) as u32;
    let physical_h = ((logical_h as f64) * scale).round().max(1.0) as u32;
    let position = match (saved.main_x, saved.main_y) {
        (Some(x), Some(y))
            if monitors
                .iter()
                .any(|monitor| intersection_visible(x, y, physical_w, physical_h, monitor)) =>
        {
            Some((x, y))
        }
        _ => None,
    };
    MainWindowDecision {
        width,
        height,
        x: position.map(|p| p.0),
        y: position.map(|p| p.1),
    }
}

#[derive(Debug, Clone)]
struct RuntimeState {
    visible: bool,
    editing: bool,
    x: Option<i32>,
    y: Option<i32>,
    width: u32,
    height: u32,
}

pub struct OverlayManager {
    app: AppHandle,
    state: Mutex<RuntimeState>,
    geometry_tx: Mutex<Option<SyncSender<GeometryUpdate>>>,
    worker: Mutex<Option<JoinHandle<()>>>,
    main_geometry_tx: Mutex<Option<SyncSender<MainGeometryUpdate>>>,
    main_worker: Mutex<Option<JoinHandle<()>>>,
    applying: AtomicBool,
    applying_main: AtomicBool,
}

impl OverlayManager {
    pub fn new(app: AppHandle) -> Result<Self, AppError> {
        let window = app.get_webview_window(OVERLAY_LABEL).ok_or_else(|| {
            AppError::new("overlay_window_missing", "Overlay window was not created.")
        })?;
        let _ = window.set_skip_taskbar(true);
        let (geometry_tx, geometry_rx) = mpsc::sync_channel::<GeometryUpdate>(64);
        let worker_app = app.clone();
        let worker = thread::Builder::new()
            .name("voxen-overlay-geometry".to_string())
            .spawn(move || geometry_worker(worker_app, geometry_rx))
            .map_err(|error| AppError::io("Failed to spawn overlay geometry worker", error))?;
        let (main_geometry_tx, main_geometry_rx) = mpsc::sync_channel::<MainGeometryUpdate>(64);
        let main_worker_app = app.clone();
        let main_worker = thread::Builder::new()
            .name("voxen-main-window-geometry".to_string())
            .spawn(move || main_geometry_worker(main_worker_app, main_geometry_rx))
            .map_err(|error| AppError::io("Failed to spawn main window geometry worker", error))?;
        let manager = Self {
            app,
            state: Mutex::new(RuntimeState {
                visible: false,
                editing: false,
                x: None,
                y: None,
                width: 900,
                height: 180,
            }),
            geometry_tx: Mutex::new(Some(geometry_tx)),
            worker: Mutex::new(Some(worker)),
            main_geometry_tx: Mutex::new(Some(main_geometry_tx)),
            main_worker: Mutex::new(Some(main_worker)),
            applying: AtomicBool::new(false),
            applying_main: AtomicBool::new(false),
        };
        let settings_snapshot = manager.app.state::<AppState>().settings_snapshot();
        let settings = settings_snapshot.subtitle;
        if let Err(error) = manager.apply_settings_internal(&settings, true) {
            eprintln!("[voxen] failed to initialize overlay window: {error}");
        }
        let _ = window.hide();
        {
            let mut state = manager.state.lock().unwrap_or_else(|e| e.into_inner());
            state.visible = false;
        }
        manager.emit_state();
        Ok(manager)
    }

    /// Restore saved main-window geometry after the main window exists (windows
    /// are created programmatically in setup after managed state is ready).
    pub fn restore_main_window(&self) -> Result<(), AppError> {
        let window_settings = self.app.state::<AppState>().settings_snapshot().window;
        if self.app.config().identifier == "com.voxen.lite" {
            // Full-edition restoration enforces a 1024 x 680 minimum.
            return Ok(());
        }
        restore_main_window_geometry(&self.app, &window_settings, Some(&self.applying_main))
    }

    fn window(&self) -> Result<WebviewWindow, AppError> {
        self.app.get_webview_window(OVERLAY_LABEL).ok_or_else(|| {
            AppError::new("overlay_window_missing", "Overlay window is not available.")
        })
    }

    pub fn apply_settings(&self, subtitle: &SubtitleSettings) -> Result<(), AppError> {
        self.apply_settings_internal(subtitle, false)
    }

    fn apply_settings_internal(
        &self,
        subtitle: &SubtitleSettings,
        initializing: bool,
    ) -> Result<(), AppError> {
        let window = self.window()?;
        let (width, height) = effective_overlay_size(subtitle);
        let scale = window.scale_factor().unwrap_or(1.0).max(0.5);
        let physical_w = ((width as f64) * scale).round().max(1.0) as u32;
        let physical_h = ((height as f64) * scale).round().max(1.0) as u32;
        let monitors = collect_monitors(&window);
        let saved = subtitle.overlay_x.zip(subtitle.overlay_y);
        let current_position = window.outer_position().ok();
        let editing = self.state.lock().unwrap_or_else(|e| e.into_inner()).editing;

        let mut persist_position = false;
        let desired = if let Some(position) = saved {
            let decision =
                resolve_overlay_position(Some(position), physical_w, physical_h, &monitors);
            if decision.reset {
                persist_position = true;
            }
            Some((decision.x, decision.y))
        } else if initializing {
            let decision = resolve_overlay_position(None, physical_w, physical_h, &monitors);
            persist_position = true;
            Some((decision.x, decision.y))
        } else if let Some(position) = current_position {
            let decision = resolve_overlay_position(
                Some((position.x, position.y)),
                physical_w,
                physical_h,
                &monitors,
            );
            if decision.reset {
                let fallback = resolve_overlay_position(None, physical_w, physical_h, &monitors);
                Some((fallback.x, fallback.y))
            } else {
                Some((position.x, position.y))
            }
        } else {
            let decision = resolve_overlay_position(None, physical_w, physical_h, &monitors);
            Some((decision.x, decision.y))
        };

        self.applying.store(true, Ordering::SeqCst);
        let result = (|| -> Result<(), AppError> {
            window
                .set_size(LogicalSize::new(width as f64, height as f64))
                .map_err(|error| {
                    AppError::new(
                        "overlay_window_error",
                        format!("Could not size overlay: {error}"),
                    )
                })?;
            if let Some((x, y)) = desired {
                let needs_move = current_position
                    .map(|position| position.x != x || position.y != y)
                    .unwrap_or(true);
                if needs_move {
                    window
                        .set_position(PhysicalPosition::new(x, y))
                        .map_err(|error| {
                            AppError::new(
                                "overlay_window_error",
                                format!("Could not position overlay: {error}"),
                            )
                        })?;
                }
                let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
                state.x = Some(x);
                state.y = Some(y);
            }
            window
                .set_always_on_top(subtitle.always_on_top)
                .map_err(|error| {
                    AppError::new(
                        "overlay_window_error",
                        format!("Could not update always-on-top: {error}"),
                    )
                })?;
            let effective_click = effective_click_through(subtitle.click_through, editing);
            window
                .set_ignore_cursor_events(effective_click)
                .map_err(|error| {
                    AppError::new(
                        "overlay_window_error",
                        format!("Could not update click-through: {error}"),
                    )
                })?;
            {
                let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
                state.width = width;
                state.height = height;
            }
            Ok(())
        })();
        self.applying.store(false, Ordering::SeqCst);
        result?;
        if persist_position {
            if let Some((x, y)) = desired {
                let app_state = self.app.state::<AppState>();
                match app_state.modify_settings(|settings| {
                    settings.subtitle.overlay_x = Some(x);
                    settings.subtitle.overlay_y = Some(y);
                }) {
                    Ok(saved) => {
                        let _ = self.app.emit("subtitle-settings", &saved.subtitle);
                    }
                    Err(error) => {
                        eprintln!("[voxen] failed to persist resolved overlay position: {error}");
                    }
                }
            }
        }
        self.emit_state();
        Ok(())
    }

    pub fn show(&self) -> Result<OverlayState, AppError> {
        let subtitle = self.app.state::<AppState>().settings_snapshot().subtitle;
        self.apply_settings_internal(&subtitle, false)?;
        let window = self.window()?;
        window.show().map_err(|error| {
            AppError::new(
                "overlay_window_error",
                format!("Could not show overlay: {error}"),
            )
        })?;
        // Do not call set_focus: showing the overlay must not steal focus from
        // the video/application the user is watching.
        if subtitle.always_on_top {
            let _ = window.set_always_on_top(true);
        }
        let editing = self.state.lock().unwrap_or_else(|e| e.into_inner()).editing;
        let effective_click = effective_click_through(subtitle.click_through, editing);
        let _ = window.set_ignore_cursor_events(effective_click);
        {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            state.visible = true;
        }
        self.emit_state();
        Ok(self.state())
    }

    pub fn set_silent(&self, silent: bool) -> Result<(), AppError> {
        let state = self.state();
        if !state.visible {
            return Ok(());
        }
        let window = self.window()?;
        let result = if silent && !state.editing {
            window.hide()
        } else {
            window.show()
        };
        result.map_err(|e| AppError::new("overlay_window_error", e.to_string()))
    }

    pub fn hide(&self) -> Result<OverlayState, AppError> {
        let window = self.window()?;
        window.hide().map_err(|error| {
            AppError::new(
                "overlay_window_error",
                format!("Could not hide overlay: {error}"),
            )
        })?;
        {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            state.visible = false;
        }
        self.emit_state();
        Ok(self.state())
    }

    pub fn set_editing(&self, editing: bool) -> Result<OverlayState, AppError> {
        {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            state.editing = editing;
        }
        let subtitle = self.app.state::<AppState>().settings_snapshot().subtitle;
        let window = self.window()?;
        let effective = effective_click_through(subtitle.click_through, editing);
        window
            .set_ignore_cursor_events(effective)
            .map_err(|error| {
                AppError::new(
                    "overlay_window_error",
                    format!("Could not update click-through: {error}"),
                )
            })?;
        self.emit_state();
        Ok(self.state())
    }

    pub fn reset_position(&self) -> Result<OverlayState, AppError> {
        let window = self.window()?;
        let subtitle = self.app.state::<AppState>().settings_snapshot().subtitle;
        let (width, height) = effective_overlay_size(&subtitle);
        let scale = window.scale_factor().unwrap_or(1.0).max(0.5);
        let physical_w = ((width as f64) * scale).round().max(1.0) as u32;
        let physical_h = ((height as f64) * scale).round().max(1.0) as u32;
        let monitors = collect_monitors(&window);
        let decision = resolve_overlay_position(None, physical_w, physical_h, &monitors);
        window
            .set_position(PhysicalPosition::new(decision.x, decision.y))
            .map_err(|error| {
                AppError::new(
                    "overlay_window_error",
                    format!("Could not reset overlay position: {error}"),
                )
            })?;
        {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            state.x = Some(decision.x);
            state.y = Some(decision.y);
        }
        let app_state = self.app.state::<AppState>();
        let saved = app_state.modify_settings(|settings| {
            settings.subtitle.overlay_x = Some(decision.x);
            settings.subtitle.overlay_y = Some(decision.y);
        })?;
        let _ = self.app.emit("subtitle-settings", &saved.subtitle);
        self.emit_state();
        Ok(self.state())
    }

    pub fn apply_preferences_patch(&self, patch: SubtitlePatch) -> Result<OverlayState, AppError> {
        let app_state = self.app.state::<AppState>();
        let saved = app_state.modify_settings(|settings| {
            apply_subtitle_patch(&mut settings.subtitle, patch);
        })?;
        let _ = self.apply_settings(&saved.subtitle);
        let _ = self.app.emit("subtitle-settings", &saved.subtitle);
        self.emit_state();
        Ok(self.state())
    }

    pub fn state(&self) -> OverlayState {
        let subtitle = self.app.state::<AppState>().settings_snapshot().subtitle;
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        OverlayState {
            visible: state.visible,
            click_through: subtitle.click_through,
            effective_click_through: effective_click_through(subtitle.click_through, state.editing),
            editing: state.editing,
            always_on_top: subtitle.always_on_top,
            display_mode: subtitle.display_mode,
            width: state.width,
            height: state.height,
            x: state.x,
            y: state.y,
        }
    }

    pub fn emit_state(&self) {
        let snapshot = self.state();
        let _ = self.app.emit("overlay-state", &snapshot);
    }

    pub fn on_moved(&self, position: PhysicalPosition<i32>) {
        if self.applying.load(Ordering::SeqCst) {
            return;
        }
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.x == Some(position.x) && state.y == Some(position.y) {
            return;
        }
        state.x = Some(position.x);
        state.y = Some(position.y);
        drop(state);
        let update = GeometryUpdate {
            x: Some(position.x),
            y: Some(position.y),
            ..Default::default()
        };
        if let Some(sender) = self
            .geometry_tx
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            let _ = sender.try_send(update);
        }
    }

    pub fn on_resized(&self, size: PhysicalSize<u32>) {
        if self.applying.load(Ordering::SeqCst) {
            return;
        }
        let scale = self
            .window()
            .and_then(|window| {
                window
                    .scale_factor()
                    .map_err(|error| AppError::internal(error.to_string()))
            })
            .unwrap_or(1.0)
            .max(0.5);
        let logical_w = ((size.width as f64) / scale).round().max(1.0) as u32;
        let logical_h = ((size.height as f64) / scale).round().max(1.0) as u32;
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.width == logical_w && state.height == logical_h {
            return;
        }
        state.width = logical_w;
        state.height = logical_h;
        drop(state);
        let update = GeometryUpdate {
            width: Some(logical_w),
            height: Some(logical_h),
            ..Default::default()
        };
        if let Some(sender) = self
            .geometry_tx
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            let _ = sender.try_send(update);
        }
    }

    fn main_geometry_ignored(&self) -> bool {
        match self.app.get_webview_window(MAIN_LABEL) {
            Some(window) => {
                window.is_minimized().unwrap_or(false) || window.is_maximized().unwrap_or(false)
            }
            None => true,
        }
    }

    pub fn on_main_moved(&self, position: PhysicalPosition<i32>) {
        if self.applying_main.load(Ordering::SeqCst) || self.main_geometry_ignored() {
            return;
        }
        // Windows reports minimized windows at (-32000, -32000); never persist
        // that sentinel as a remembered user position.
        if position.x <= -30_000 || position.y <= -30_000 {
            return;
        }
        let update = MainGeometryUpdate {
            x: Some(position.x),
            y: Some(position.y),
            ..Default::default()
        };
        if let Some(sender) = self
            .main_geometry_tx
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            let _ = sender.try_send(update);
        }
    }

    pub fn on_main_resized(&self, size: PhysicalSize<u32>) {
        if self.applying_main.load(Ordering::SeqCst) || self.main_geometry_ignored() {
            return;
        }
        if size.width == 0 || size.height == 0 {
            return;
        }
        let scale = self
            .app
            .get_webview_window(MAIN_LABEL)
            .and_then(|window| window.scale_factor().ok())
            .unwrap_or(1.0)
            .max(0.5);
        let logical_w = ((size.width as f64) / scale).round().max(1.0) as u32;
        let logical_h = ((size.height as f64) / scale).round().max(1.0) as u32;
        let update = MainGeometryUpdate {
            width: Some(logical_w),
            height: Some(logical_h),
            ..Default::default()
        };
        if let Some(sender) = self
            .main_geometry_tx
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            let _ = sender.try_send(update);
        }
    }
}

impl Drop for OverlayManager {
    fn drop(&mut self) {
        // Drop the sender first so the worker's recv loop ends (`Disconnected`),
        // then wait for it to finish any final geometry write.
        if let Ok(mut sender) = self.geometry_tx.lock() {
            sender.take();
        }
        if let Ok(mut guard) = self.worker.lock() {
            if let Some(worker) = guard.take() {
                let _ = worker.join();
            }
        }
        if let Ok(mut sender) = self.main_geometry_tx.lock() {
            sender.take();
        }
        if let Ok(mut guard) = self.main_worker.lock() {
            if let Some(worker) = guard.take() {
                let _ = worker.join();
            }
        }
    }
}

fn restore_main_window_geometry(
    app: &AppHandle,
    saved: &WindowSettings,
    applying: Option<&AtomicBool>,
) -> Result<(), AppError> {
    let Some(window) = app.get_webview_window(MAIN_LABEL) else {
        return Err(AppError::new(
            "main_window_missing",
            "Main window is not available.",
        ));
    };
    if saved.main_width.is_none()
        && saved.main_height.is_none()
        && saved.main_x.is_none()
        && saved.main_y.is_none()
    {
        return Ok(());
    }
    let scale = window.scale_factor().unwrap_or(1.0).max(0.5);
    let monitors = collect_monitors(&window);
    let decision = resolve_main_window(saved, scale, &monitors);
    if let Some(flag) = applying {
        flag.store(true, Ordering::SeqCst);
    } else if let Some(manager) = app.try_state::<OverlayManager>() {
        manager.applying_main.store(true, Ordering::SeqCst);
    }
    let result = (|| -> Result<(), AppError> {
        if let (Some(width), Some(height)) = (decision.width, decision.height) {
            window
                .set_size(LogicalSize::new(width as f64, height as f64))
                .map_err(|error| {
                    AppError::new(
                        "main_window_error",
                        format!("Could not restore main window size: {error}"),
                    )
                })?;
        }
        if let (Some(x), Some(y)) = (decision.x, decision.y) {
            window
                .set_position(PhysicalPosition::new(x, y))
                .map_err(|error| {
                    AppError::new(
                        "main_window_error",
                        format!("Could not restore main window position: {error}"),
                    )
                })?;
        }
        Ok(())
    })();
    if let Some(flag) = applying {
        flag.store(false, Ordering::SeqCst);
    } else if let Some(manager) = app.try_state::<OverlayManager>() {
        manager.applying_main.store(false, Ordering::SeqCst);
    }
    result
}

fn main_geometry_worker(app: AppHandle, rx: Receiver<MainGeometryUpdate>) {
    while let Ok(mut update) = rx.recv() {
        loop {
            match rx.recv_timeout(Duration::from_millis(GEOMETRY_DEBOUNCE_MS)) {
                Ok(next) => update.merge(next),
                Err(mpsc::RecvTimeoutError::Timeout) => break,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    persist_main_geometry(&app, update);
                    return;
                }
            }
        }
        persist_main_geometry(&app, update);
    }
}

fn persist_main_geometry(app: &AppHandle, update: MainGeometryUpdate) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let mut changed = false;
    let current = state.settings_snapshot().window;
    if update.x.is_some_and(|x| current.main_x != Some(x))
        || update.y.is_some_and(|y| current.main_y != Some(y))
        || update.width.is_some_and(|w| current.main_width != Some(w))
        || update
            .height
            .is_some_and(|h| current.main_height != Some(h))
    {
        changed = true;
    }
    if !changed {
        return;
    }
    match state.modify_settings(|settings| {
        if let Some(x) = update.x {
            settings.window.main_x = Some(x);
        }
        if let Some(y) = update.y {
            settings.window.main_y = Some(y);
        }
        if let Some(width) = update.width {
            settings.window.main_width = Some(width);
        }
        if let Some(height) = update.height {
            settings.window.main_height = Some(height);
        }
    }) {
        Ok(saved) => {
            let _ = app.emit("window-settings", &saved.window);
        }
        Err(error) => {
            eprintln!("[voxen] failed to persist main window geometry: {error}");
        }
    }
}

fn geometry_worker(app: AppHandle, rx: Receiver<GeometryUpdate>) {
    while let Ok(mut update) = rx.recv() {
        loop {
            match rx.recv_timeout(Duration::from_millis(GEOMETRY_DEBOUNCE_MS)) {
                Ok(next) => update.merge(next),
                Err(mpsc::RecvTimeoutError::Timeout) => break,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    persist_geometry(&app, update);
                    return;
                }
            }
        }
        persist_geometry(&app, update);
    }
}

fn persist_geometry(app: &AppHandle, update: GeometryUpdate) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    match state.modify_settings(|settings| {
        if let Some(x) = update.x {
            settings.subtitle.overlay_x = Some(x);
        }
        if let Some(y) = update.y {
            settings.subtitle.overlay_y = Some(y);
        }
        if let Some(width) = update.width {
            settings.subtitle.width = width;
        }
        if let Some(height) = update.height {
            settings.subtitle.height = height;
        }
    }) {
        Ok(saved) => {
            let _ = app.emit("subtitle-settings", &saved.subtitle);
            if let Some(manager) = app.try_state::<OverlayManager>() {
                manager.emit_state();
            }
        }
        Err(error) => {
            eprintln!("[voxen] failed to persist overlay geometry: {error}");
        }
    }
}

pub(crate) fn collect_monitors(window: &WebviewWindow) -> Vec<MonitorRect> {
    let primary = window.primary_monitor().ok().flatten();
    let mut monitors: Vec<MonitorRect> = window
        .available_monitors()
        .unwrap_or_default()
        .into_iter()
        .map(|monitor| {
            let is_primary = primary
                .as_ref()
                .map(|p| p.position() == monitor.position() && p.size() == monitor.size())
                .unwrap_or(false);
            let work = monitor.work_area();
            MonitorRect {
                name: monitor.name().cloned(),
                x: monitor.position().x,
                y: monitor.position().y,
                width: monitor.size().width,
                height: monitor.size().height,
                work_x: work.position.x,
                work_y: work.position.y,
                work_width: work.size.width,
                work_height: work.size.height,
                is_primary,
            }
        })
        .collect();
    if !monitors.iter().any(|monitor| monitor.is_primary) {
        if let Some(primary) = primary {
            let work = primary.work_area();
            if !monitors
                .iter()
                .any(|m| m.x == primary.position().x && m.y == primary.position().y)
            {
                monitors.push(MonitorRect {
                    name: primary.name().cloned(),
                    x: primary.position().x,
                    y: primary.position().y,
                    width: primary.size().width,
                    height: primary.size().height,
                    work_x: work.position.x,
                    work_y: work.position.y,
                    work_width: work.size.width,
                    work_height: work.size.height,
                    is_primary: true,
                });
            }
        }
    }
    monitors
}

/// Pure transcript display state for the overlay. Rust remains authoritative
/// for segment IDs, revisions, ordering, and timestamps; this reducer only
/// applies already-authoritative events for display and is mirrored by the
/// overlay frontend hook.
#[cfg(test)]
#[derive(Debug, Default, Clone)]
pub struct OverlayDisplayState {
    pub session_id: Option<String>,
    pub finals: Vec<TranscriptEvent>,
    pub partial: Option<TranscriptEvent>,
    pub last_seq: u64,
    max_finals: usize,
}

#[cfg(test)]
impl OverlayDisplayState {
    pub fn new(max_finals: usize) -> Self {
        Self {
            max_finals: max_finals.max(1),
            ..Default::default()
        }
    }

    pub fn apply_event(&mut self, event: &TranscriptEvent) {
        if self.session_id.as_deref() != Some(event.session_id.as_str()) {
            self.session_id = Some(event.session_id.clone());
            self.finals.clear();
            self.partial = None;
            self.last_seq = 0;
        }
        if event.seq > 0 && event.seq < self.last_seq {
            return;
        }
        if event.seq > 0 {
            self.last_seq = self.last_seq.max(event.seq);
        }
        if event.is_final {
            if self
                .finals
                .iter()
                .any(|item| item.segment_id == event.segment_id)
            {
                return;
            }
            if self
                .partial
                .as_ref()
                .is_some_and(|partial| partial.segment_id == event.segment_id)
            {
                self.partial = None;
            }
            self.finals.push(event.clone());
            self.finals.sort_by_key(|item| item.segment_index);
            if self.finals.len() > self.max_finals {
                let excess = self.finals.len() - self.max_finals;
                self.finals.drain(0..excess);
            }
        } else {
            if self
                .finals
                .iter()
                .any(|item| item.segment_id == event.segment_id)
            {
                return;
            }
            if let Some(existing) = self.partial.as_ref() {
                if existing.segment_id == event.segment_id && event.revision <= existing.revision {
                    return;
                }
            }
            self.partial = Some(event.clone());
        }
    }

    pub fn reset(&mut self) {
        self.session_id = None;
        self.finals.clear();
        self.partial = None;
        self.last_seq = 0;
    }

    /// Live Captions mode: optional previous confirmed, latest confirmed, partial.
    pub fn captions_segments(&self, show_previous: bool) -> Vec<&TranscriptEvent> {
        let mut items = Vec::new();
        if show_previous && self.finals.len() >= 2 {
            items.push(&self.finals[self.finals.len() - 2]);
        }
        if let Some(latest) = self.finals.last() {
            items.push(latest);
        }
        items
    }

    /// Live Transcript mode: up to `limit` recent confirmed segments in order.
    pub fn recent_segments(&self, limit: usize) -> Vec<&TranscriptEvent> {
        let limit = limit.max(1);
        let start = self.finals.len().saturating_sub(limit);
        self.finals[start..].iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcript::TranscriptEvent;

    fn monitor(name: &str, x: i32, y: i32, w: u32, h: u32, primary: bool) -> MonitorRect {
        MonitorRect {
            name: Some(name.to_string()),
            x,
            y,
            width: w,
            height: h,
            work_x: x,
            work_y: y,
            work_width: w,
            work_height: h - 40,
            is_primary: primary,
        }
    }

    fn display_event(
        session: &str,
        segment_id: &str,
        index: u32,
        revision: u64,
        seq: u64,
        is_final: bool,
        text: &str,
    ) -> TranscriptEvent {
        TranscriptEvent {
            seq,
            session_id: session.to_string(),
            stream_id: "stream".to_string(),
            segment_id: segment_id.to_string(),
            segment_index: index,
            revision,
            is_final,
            text: text.to_string(),
            start_ms: index as u64 * 1000,
            end_ms: index as u64 * 1000 + 800,
            words: None,
            confidence: None,
            engine: "nemo-speech".to_string(),
            model_id: "nemotron".to_string(),
            recognition_language: Some("en".to_string()),
            source: "native".to_string(),
            emitted_at_ms: 1_700_000_000_000 + seq,
        }
    }

    #[test]
    fn position_restores_valid_saved_monitor_including_negative_coordinates() {
        let monitors = vec![
            monitor("primary", 0, 0, 1920, 1080, true),
            monitor("left", -2560, -200, 2560, 1440, false),
        ];
        let decision = resolve_overlay_position(Some((-1800, 100)), 900, 180, &monitors);
        assert_eq!(
            decision,
            PositionDecision {
                x: -1800,
                y: 100,
                reset: false
            }
        );
    }

    #[test]
    fn position_resets_when_saved_monitor_is_disconnected_or_offscreen() {
        let monitors = vec![
            monitor("primary", 0, 0, 1920, 1080, true),
            monitor("right", 1920, 0, 1920, 1080, false),
        ];
        // Saved on a monitor that is no longer present.
        let disconnected = resolve_overlay_position(Some((4000, 100)), 900, 180, &monitors);
        assert!(disconnected.reset);
        // Default uses primary work area, horizontally centered, near bottom.
        assert_eq!(disconnected.x, (1920 - 900) / 2);
        assert_eq!(disconnected.y, (1080 - 40) - 180 - 48);

        // Completely outside every current monitor: reset to primary default.
        let offscreen = resolve_overlay_position(Some((3900, 1000)), 900, 180, &monitors);
        assert!(offscreen.reset);
        assert_eq!(offscreen, disconnected);

        // Mostly off-screen on a single monitor: only 70px visible (< 120px requirement).
        let single = vec![monitor("primary", 0, 0, 1920, 1080, true)];
        let mostly_off = resolve_overlay_position(Some((1850, 1000)), 900, 180, &single);
        assert!(mostly_off.reset);

        // Enough of the window overlaps a monitor: preserved.
        let partial = resolve_overlay_position(Some((1760, 100)), 900, 180, &monitors);
        assert!(!partial.reset);
        assert_eq!((partial.x, partial.y), (1760, 100));

        // No monitors at all: deterministic safe fallback.
        let none = resolve_overlay_position(Some((10, 10)), 900, 180, &[]);
        assert_eq!(
            none,
            PositionDecision {
                x: 100,
                y: 100,
                reset: true
            }
        );
    }

    #[test]
    fn position_default_falls_back_to_first_monitor_without_primary_and_clamps() {
        let monitors = vec![monitor("only", 320, 180, 1280, 720, false)];
        let decision = resolve_overlay_position(None, 900, 180, &monitors);
        assert!(decision.reset);
        assert_eq!(decision.x, 320 + (1280 - 900) / 2);
        assert_eq!(decision.y, 180 + 720 - 40 - 180 - 48);

        // Window wider than monitor clamps to monitor origin instead of overshooting.
        let wide = resolve_overlay_position(None, 2000, 180, &monitors);
        assert_eq!(wide.x, 320);
    }

    #[test]
    fn effective_size_enforces_minimums_and_click_through_editing_suspends_it() {
        let mut settings = SubtitleSettings {
            width: 240,
            height: 64,
            ..Default::default()
        };
        assert_eq!(effective_overlay_size(&settings), (360, 96));
        settings.width = 5000;
        settings.height = 5000;
        assert_eq!(effective_overlay_size(&settings), (1600, 600));

        assert!(!effective_click_through(false, false));
        assert!(effective_click_through(true, false));
        assert!(
            !effective_click_through(true, true),
            "editing overlay settings must temporarily disable click-through"
        );
        assert!(!effective_click_through(false, true));
    }

    #[test]
    fn subtitle_patch_updates_only_specified_fields_and_sanitizes() {
        let mut settings = SubtitleSettings::default();
        let patch = SubtitlePatch {
            display_mode: Some(SubtitleDisplayMode::Transcript),
            font_size: Some(40),
            always_on_top: Some(false),
            click_through: Some(true),
            max_lines: Some(99),
            ..Default::default()
        };
        apply_subtitle_patch(&mut settings, patch);
        assert_eq!(settings.display_mode, SubtitleDisplayMode::Transcript);
        assert_eq!(settings.font_size, 40);
        assert!(!settings.always_on_top);
        assert!(settings.click_through);
        assert_eq!(settings.max_lines, 99);
        // Sanitization via full settings clamps the patch result.
        let mut app = AppSettings {
            subtitle: settings,
            ..Default::default()
        };
        app.sanitize();
        assert_eq!(app.subtitle.max_lines, 12);

        let mode_json = serde_json::to_value(SubtitleDisplayMode::Transcript).unwrap();
        assert_eq!(mode_json, "transcript");
        let overlay_state = OverlayState {
            visible: true,
            click_through: true,
            effective_click_through: false,
            editing: true,
            always_on_top: false,
            display_mode: SubtitleDisplayMode::Captions,
            width: 900,
            height: 180,
            x: Some(-1200),
            y: Some(100),
        };
        let value = serde_json::to_value(&overlay_state).unwrap();
        assert_eq!(value["effectiveClickThrough"], false);
        assert_eq!(value["editing"], true);
        assert_eq!(value["x"], -1200);
    }

    #[test]
    fn display_state_handles_partials_finals_duplicates_and_session_reset() {
        let mut state = OverlayDisplayState::new(10);
        state.apply_event(&display_event("s1", "p0", 0, 1, 1, false, "Hel"));
        state.apply_event(&display_event("s1", "p0", 0, 2, 2, false, "Hello wor"));
        state.apply_event(&display_event("s1", "p0", 0, 1, 3, false, "stale revision"));
        assert_eq!(state.partial.as_ref().unwrap().text, "Hello wor");
        // The final result for an utterance reuses the partial's segment id.
        state.apply_event(&display_event("s1", "p0", 0, 3, 4, true, "Hello world."));
        assert!(state.partial.is_none());
        assert_eq!(state.finals.len(), 1);
        assert_eq!(state.finals[0].text, "Hello world.");

        // Duplicate final and late partial for a confirmed segment are ignored.
        state.apply_event(&display_event("s1", "p0", 0, 4, 5, true, "Rewritten?"));
        state.apply_event(&display_event("s1", "p0", 0, 5, 6, false, "late partial"));
        assert_eq!(state.finals.len(), 1);
        assert_eq!(state.finals[0].text, "Hello world.");
        assert!(state.partial.is_none());

        // A second utterance with partial + final keeps both confirmed segments.
        state.apply_event(&display_event("s1", "p1", 1, 1, 7, false, "Second"));
        state.apply_event(&display_event("s1", "p1", 1, 2, 8, true, "Second line."));
        assert_eq!(state.finals.len(), 2);

        // New session resets display state.
        state.apply_event(&display_event("s2", "p0", 0, 1, 1, false, "Other"));
        assert_eq!(state.session_id.as_deref(), Some("s2"));
        assert!(state.finals.is_empty());
        assert_eq!(state.partial.as_ref().unwrap().text, "Other");
    }

    #[test]
    fn display_modes_select_previous_latest_partial_and_bounded_recent_segments() {
        let mut state = OverlayDisplayState::new(3);
        for index in 0..5u32 {
            state.apply_event(&display_event(
                "s1",
                &format!("f{index}"),
                index,
                index as u64 + 1,
                index as u64 + 1,
                true,
                &format!("final {index}"),
            ));
        }
        state.apply_event(&display_event("s1", "p5", 5, 1, 6, false, "partial 5"));
        // Only the newest 3 finals are retained; oldest is dropped from memory too.
        let texts: Vec<_> = state.finals.iter().map(|e| e.text.as_str()).collect();
        assert_eq!(texts, vec!["final 2", "final 3", "final 4"]);

        let captions = state.captions_segments(true);
        let captions_texts: Vec<_> = captions.iter().map(|e| e.text.as_str()).collect();
        assert_eq!(captions_texts, vec!["final 3", "final 4"]);
        let latest_only = state.captions_segments(false);
        assert_eq!(latest_only.len(), 1);
        assert_eq!(latest_only[0].text, "final 4");
        assert_eq!(state.partial.as_ref().unwrap().text, "partial 5");

        let recent = state.recent_segments(2);
        let recent_texts: Vec<_> = recent.iter().map(|e| e.text.as_str()).collect();
        assert_eq!(recent_texts, vec!["final 3", "final 4"]);
        let all = state.recent_segments(10);
        assert_eq!(all.len(), 3);

        state.reset();
        assert!(state.finals.is_empty());
        assert!(state.partial.is_none());
        assert!(state.session_id.is_none());
    }

    #[test]
    fn main_window_geometry_restores_valid_position_clamps_size_and_rejects_offscreen() {
        let monitors = vec![
            monitor("primary", 0, 0, 1920, 1080, true),
            monitor("left", -2560, -200, 2560, 1440, false),
        ];
        let saved = WindowSettings {
            main_x: Some(-1800),
            main_y: Some(100),
            main_width: Some(1400),
            main_height: Some(400),
            ..WindowSettings::default()
        };
        let decision = resolve_main_window(&saved, 1.0, &monitors);
        assert_eq!(decision.width, Some(1400));
        assert_eq!(
            decision.height,
            Some(680),
            "height clamped to native minimum"
        );
        assert_eq!((decision.x, decision.y), (Some(-1800), Some(100)));

        let offscreen = WindowSettings {
            main_x: Some(5000),
            main_y: Some(200),
            main_width: None,
            main_height: None,
            ..WindowSettings::default()
        };
        let decision = resolve_main_window(&offscreen, 1.0, &monitors);
        assert_eq!(decision.width, None);
        assert_eq!(decision.height, None);
        assert_eq!((decision.x, decision.y), (None, None));

        // 150% scaling: saved physical position validated against scaled size.
        let scaled = WindowSettings {
            main_x: Some(0),
            main_y: Some(0),
            main_width: Some(5000),
            main_height: Some(5000),
            ..WindowSettings::default()
        };
        let decision = resolve_main_window(&scaled, 1.5, &monitors);
        assert_eq!(decision.width, Some(5000));
        assert_eq!(decision.height, Some(4320));
        assert_eq!((decision.x, decision.y), (Some(0), Some(0)));
    }
}
