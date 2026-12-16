//! Compact Quick Panel window lifecycle and remembered position.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::Mutex;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow};

use crate::error::AppError;
use crate::overlay::{collect_monitors, intersection_visible, MonitorRect, PositionDecision};
use crate::AppState;

pub const QUICK_PANEL_LABEL: &str = "quick-panel";
const POSITION_DEBOUNCE_MS: u64 = 300;
const DEFAULT_MARGIN: i64 = 24;

/// Choose a physical top-left position for the Quick Panel. A saved position
/// on a currently connected monitor is preserved; otherwise the panel is placed
/// near the top-right of the primary work area (clamped to the work area).
pub fn resolve_quick_panel_position(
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
    let (area_x, area_y, area_w, area_h) = if use_work_area {
        (
            monitor.work_x as i64,
            monitor.work_y as i64,
            monitor.work_width as i64,
            monitor.work_height as i64,
        )
    } else {
        (
            monitor.x as i64,
            monitor.y as i64,
            monitor.width as i64,
            monitor.height as i64,
        )
    };
    let w = window_w as i64;
    let h = window_h as i64;
    let preferred_x = area_x + area_w - w - DEFAULT_MARGIN;
    let x = preferred_x.clamp(area_x, (area_x + area_w - w).max(area_x));
    let preferred_y = area_y + DEFAULT_MARGIN;
    let y = preferred_y.clamp(area_y, (area_y + area_h - h).max(area_y));
    PositionDecision {
        x: x as i32,
        y: y as i32,
        reset: true,
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct PositionUpdate {
    x: Option<i32>,
    y: Option<i32>,
}

pub struct QuickPanelManager {
    app: AppHandle,
    position_tx: Mutex<Option<SyncSender<PositionUpdate>>>,
    worker: Mutex<Option<JoinHandle<()>>>,
    applying: AtomicBool,
}

impl QuickPanelManager {
    pub fn new(app: AppHandle) -> Result<Self, AppError> {
        let window = app.get_webview_window(QUICK_PANEL_LABEL).ok_or_else(|| {
            AppError::new("quick_panel_missing", "Quick Panel window was not created.")
        })?;
        let _ = window.set_skip_taskbar(true);
        let (position_tx, position_rx) = mpsc::sync_channel::<PositionUpdate>(32);
        let worker_app = app.clone();
        let worker = thread::Builder::new()
            .name("voxen-quick-panel-geometry".to_string())
            .spawn(move || quick_panel_geometry_worker(worker_app, position_rx))
            .map_err(|error| AppError::io("Failed to spawn Quick Panel geometry worker", error))?;
        let manager = Self {
            app,
            position_tx: Mutex::new(Some(position_tx)),
            worker: Mutex::new(Some(worker)),
            applying: AtomicBool::new(false),
        };
        if let Err(error) = manager.apply_saved_position() {
            eprintln!("[voxen] could not position Quick Panel: {error}");
        }
        let _ = window.hide();
        Ok(manager)
    }

    fn window(&self) -> Result<WebviewWindow, AppError> {
        self.app
            .get_webview_window(QUICK_PANEL_LABEL)
            .ok_or_else(|| {
                AppError::new(
                    "quick_panel_missing",
                    "Quick Panel window is not available.",
                )
            })
    }

    fn apply_saved_position(&self) -> Result<(), AppError> {
        let window = self.window()?;
        let scale = window.scale_factor().unwrap_or(1.0).max(0.5);
        let size = window
            .inner_size()
            .map(|size| {
                (
                    ((size.width as f64) / scale).round().max(1.0) as u32,
                    ((size.height as f64) / scale).round().max(1.0) as u32,
                )
            })
            .unwrap_or((340, 260));
        let physical_w = ((size.0 as f64) * scale).round().max(1.0) as u32;
        let physical_h = ((size.1 as f64) * scale).round().max(1.0) as u32;
        let monitors = collect_monitors(&window);
        let saved_window = self.app.state::<AppState>().settings_snapshot().window;
        let saved = saved_window.quick_x.zip(saved_window.quick_y);
        let decision = resolve_quick_panel_position(saved, physical_w, physical_h, &monitors);
        let current = window.outer_position().ok();
        self.applying.store(true, Ordering::SeqCst);
        let result = if current
            .map(|position| position.x != decision.x || position.y != decision.y)
            .unwrap_or(true)
        {
            window
                .set_position(PhysicalPosition::new(decision.x, decision.y))
                .map_err(|error| {
                    AppError::new(
                        "quick_panel_error",
                        format!("Could not position Quick Panel: {error}"),
                    )
                })
        } else {
            Ok(())
        };
        self.applying.store(false, Ordering::SeqCst);
        result?;
        if decision.reset {
            let app_state = self.app.state::<AppState>();
            match app_state.modify_settings(|settings| {
                settings.window.quick_x = Some(decision.x);
                settings.window.quick_y = Some(decision.y);
            }) {
                Ok(saved) => {
                    let _ = self.app.emit("window-settings", &saved.window);
                }
                Err(error) => eprintln!("[voxen] failed to persist Quick Panel position: {error}"),
            }
        }
        Ok(())
    }

    pub fn show(&self) -> Result<(), AppError> {
        let window = self.window()?;
        self.apply_saved_position()?;
        let _ = window.unminimize();
        window.show().map_err(|error| {
            AppError::new(
                "quick_panel_error",
                format!("Could not show Quick Panel: {error}"),
            )
        })?;
        window.set_focus().map_err(|error| {
            AppError::new(
                "quick_panel_error",
                format!("Could not focus Quick Panel: {error}"),
            )
        })?;
        Ok(())
    }

    pub fn hide(&self) -> Result<(), AppError> {
        let window = self.window()?;
        window.hide().map_err(|error| {
            AppError::new(
                "quick_panel_error",
                format!("Could not hide Quick Panel: {error}"),
            )
        })
    }

    pub fn on_moved(&self, position: PhysicalPosition<i32>) {
        if self.applying.load(Ordering::SeqCst) {
            return;
        }
        if position.x <= -30_000 || position.y <= -30_000 {
            return;
        }
        let update = PositionUpdate {
            x: Some(position.x),
            y: Some(position.y),
        };
        if let Some(sender) = self
            .position_tx
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            let _ = sender.try_send(update);
        }
    }
}

impl Drop for QuickPanelManager {
    fn drop(&mut self) {
        if let Ok(mut sender) = self.position_tx.lock() {
            sender.take();
        }
        if let Ok(mut guard) = self.worker.lock() {
            if let Some(worker) = guard.take() {
                let _ = worker.join();
            }
        }
    }
}

fn quick_panel_geometry_worker(app: AppHandle, rx: Receiver<PositionUpdate>) {
    while let Ok(mut update) = rx.recv() {
        loop {
            match rx.recv_timeout(Duration::from_millis(POSITION_DEBOUNCE_MS)) {
                Ok(next) => {
                    if let Some(x) = next.x {
                        update.x = Some(x);
                    }
                    if let Some(y) = next.y {
                        update.y = Some(y);
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => break,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    persist_position(&app, update);
                    return;
                }
            }
        }
        persist_position(&app, update);
    }
}

fn persist_position(app: &AppHandle, update: PositionUpdate) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let current = state.settings_snapshot().window;
    if update.x.is_some_and(|x| current.quick_x == Some(x))
        && update.y.is_some_and(|y| current.quick_y == Some(y))
    {
        return;
    }
    match state.modify_settings(|settings| {
        if let Some(x) = update.x {
            settings.window.quick_x = Some(x);
        }
        if let Some(y) = update.y {
            settings.window.quick_y = Some(y);
        }
    }) {
        Ok(saved) => {
            let _ = app.emit("window-settings", &saved.window);
        }
        Err(error) => eprintln!("[voxen] failed to persist Quick Panel position: {error}"),
    }
}

pub fn show_quick_panel(app: &AppHandle) -> Result<(), AppError> {
    let manager = app
        .try_state::<QuickPanelManager>()
        .ok_or_else(|| AppError::new("quick_panel_unavailable", "Quick Panel is not available."))?;
    manager.show()
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn quick_panel_position_preserves_valid_saved_and_falls_back_top_right() {
        let monitors = vec![
            monitor("primary", 0, 0, 1920, 1080, true),
            monitor("left", -2560, -200, 2560, 1440, false),
        ];
        let saved = resolve_quick_panel_position(Some((-1800, 100)), 340, 260, &monitors);
        assert_eq!(
            saved,
            PositionDecision {
                x: -1800,
                y: 100,
                reset: false
            }
        );

        let fallback = resolve_quick_panel_position(Some((5000, 100)), 340, 260, &monitors);
        assert!(fallback.reset);
        assert_eq!(fallback.x, 1920 - 340 - 24);
        assert_eq!(fallback.y, 24);

        let no_monitor = resolve_quick_panel_position(None, 340, 260, &[]);
        assert_eq!(
            no_monitor,
            PositionDecision {
                x: 100,
                y: 100,
                reset: true
            }
        );
    }
}
