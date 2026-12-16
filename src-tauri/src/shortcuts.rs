//! Configurable global keyboard shortcuts.
//!
//! The global-shortcut Tauri plugin is not vendored in this offline workspace,
//! so Voxen uses the native Win32 `RegisterHotKey` API on a dedicated message
//! thread. This gives explicit conflict errors, `MOD_NOREPEAT` key-repeat
//! suppression, a per-action debounce, clean unregistration on reload/shutdown,
//! and no dependency on a browser/global hook.

use std::collections::HashSet;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::error::AppError;
use crate::settings::ShortcutSettings;

pub const SHORTCUT_DEBOUNCE_MS: u64 = 250;
const MOD_ALT: u32 = 0x0001;
const MOD_CONTROL: u32 = 0x0002;
const MOD_SHIFT: u32 = 0x0004;
const MOD_WIN: u32 = 0x0008;
const MOD_NOREPEAT: u32 = 0x4000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ShortcutAction {
    StartStop,
    ToggleOverlay,
    ShowMain,
    ToggleFollow,
}

impl ShortcutAction {
    pub const ALL: [ShortcutAction; 4] = [
        ShortcutAction::StartStop,
        ShortcutAction::ToggleOverlay,
        ShortcutAction::ShowMain,
        ShortcutAction::ToggleFollow,
    ];

    pub fn id(self) -> i32 {
        match self {
            ShortcutAction::StartStop => 1,
            ShortcutAction::ToggleOverlay => 2,
            ShortcutAction::ShowMain => 3,
            ShortcutAction::ToggleFollow => 4,
        }
    }

    pub fn from_id(id: i32) -> Option<Self> {
        match id {
            1 => Some(ShortcutAction::StartStop),
            2 => Some(ShortcutAction::ToggleOverlay),
            3 => Some(ShortcutAction::ShowMain),
            4 => Some(ShortcutAction::ToggleFollow),
            _ => None,
        }
    }

    pub fn index(self) -> usize {
        (self.id() - 1) as usize
    }

    pub fn label(self) -> &'static str {
        match self {
            ShortcutAction::StartStop => "Start / Stop transcription",
            ShortcutAction::ToggleOverlay => "Show / Hide floating subtitles",
            ShortcutAction::ShowMain => "Show main window",
            ShortcutAction::ToggleFollow => "Pause / Resume follow-latest",
        }
    }

    pub fn setting_value(settings: &ShortcutSettings, action: ShortcutAction) -> String {
        match action {
            ShortcutAction::StartStop => settings.start_stop.clone(),
            ShortcutAction::ToggleOverlay => settings.toggle_overlay.clone(),
            ShortcutAction::ShowMain => settings.show_main.clone(),
            ShortcutAction::ToggleFollow => settings.toggle_follow.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ParsedShortcut {
    pub modifiers: u32,
    pub vk: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutStatus {
    pub action: ShortcutAction,
    pub label: String,
    pub shortcut: String,
    pub enabled: bool,
    pub registered: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutStatusResponse {
    pub shortcuts: Vec<ShortcutStatus>,
    pub backend: String,
}

fn parse_key(token: &str) -> Result<u32, String> {
    let upper = token.trim().to_ascii_uppercase();
    if upper.is_empty() {
        return Err("missing key".to_string());
    }
    if upper.len() == 1 {
        let ch = upper.chars().next().unwrap_or('A');
        if ch.is_ascii_uppercase() || ch.is_ascii_digit() {
            return Ok(ch as u32);
        }
    }
    if let Some(rest) = upper.strip_prefix('F') {
        if let Ok(number) = rest.parse::<u32>() {
            if (1..=24).contains(&number) {
                return Ok(0x70 + (number - 1));
            }
            return Err("function keys must be F1–F24".to_string());
        }
    }
    let vk = match upper.as_str() {
        "SPACE" => 0x20,
        "TAB" => 0x09,
        "ENTER" | "RETURN" => 0x0D,
        "ESC" | "ESCAPE" => 0x1B,
        "BACKSPACE" | "BACK" => 0x08,
        "INSERT" | "INS" => 0x2D,
        "DELETE" | "DEL" => 0x2E,
        "HOME" => 0x24,
        "END" => 0x23,
        "PAGEUP" | "PGUP" => 0x21,
        "PAGEDOWN" | "PGDN" => 0x22,
        "LEFT" => 0x25,
        "UP" => 0x26,
        "RIGHT" => 0x27,
        "DOWN" => 0x28,
        _ => {
            return Err(format!(
                "unsupported key '{token}'. Use a letter, digit, F1–F24, Space, Tab, Enter, Esc, Backspace, Insert, Delete, Home, End, PageUp, PageDown, or arrow keys"
            ));
        }
    };
    Ok(vk)
}

fn is_reserved(modifiers: u32, vk: u32) -> bool {
    let ctrl = modifiers & MOD_CONTROL != 0;
    let alt = modifiers & MOD_ALT != 0;
    let shift = modifiers & MOD_SHIFT != 0;
    let win = modifiers & MOD_WIN != 0;
    match vk {
        0x09 => (alt && !ctrl && !win && shift) || win, // Alt+Shift+Tab / Win+Tab
        0x1B => alt && !ctrl && !win && !shift,         // Alt+Esc
        0x73 => alt && !ctrl && !win && !shift,         // Alt+F4
        0x20 => alt && !ctrl && !win && !shift,         // Alt+Space (system menu)
        0x2E => ctrl && alt && !win && !shift,          // Ctrl+Alt+Delete (also SAS)
        0x4C => win && !ctrl && !alt && !shift,         // Win+L lock
        0x44 => win && !ctrl && !alt && !shift,         // Win+D show desktop
        0x45 => win && !ctrl && !alt && !shift,         // Win+E Explorer
        0x52 => win && !ctrl && !alt && !shift,         // Win+R Run
        _ => false,
    }
}

/// Parse a shortcut string like `Ctrl+Shift+R`. Empty input is valid and means
/// "disabled" (returns Ok(None) at the settings level, not here).
pub fn parse_shortcut(input: &str) -> Result<ParsedShortcut, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("shortcut is empty".to_string());
    }
    let tokens: Vec<&str> = trimmed.split('+').map(str::trim).collect();
    if tokens.iter().any(|token| token.is_empty()) {
        return Err("shortcut contains an empty key or modifier".to_string());
    }
    let mut modifiers = 0u32;
    let mut key_token: Option<&str> = None;
    for token in tokens {
        let lower = token.to_ascii_lowercase();
        let modifier = match lower.as_str() {
            "ctrl" | "control" => Some(MOD_CONTROL),
            "shift" => Some(MOD_SHIFT),
            "alt" | "option" => Some(MOD_ALT),
            "win" | "windows" | "super" | "meta" => Some(MOD_WIN),
            _ => None,
        };
        match modifier {
            Some(bit) => {
                if modifiers & bit != 0 {
                    return Err(format!("modifier '{}' is repeated", token.trim()));
                }
                modifiers |= bit;
            }
            None => {
                if key_token.is_some() {
                    return Err("shortcut must contain exactly one non-modifier key".to_string());
                }
                key_token = Some(token);
            }
        }
    }
    if modifiers & (MOD_CONTROL | MOD_ALT | MOD_WIN) == 0 {
        return Err("shortcut must include Ctrl, Alt, or Win (Shift alone is too easy to trigger while typing)".to_string());
    }
    let Some(key_token) = key_token else {
        return Err("shortcut is missing a key".to_string());
    };
    let vk = parse_key(key_token)?;
    if is_reserved(modifiers, vk) {
        return Err("that combination is reserved by Windows".to_string());
    }
    Ok(ParsedShortcut { modifiers, vk })
}

fn format_parsed(parsed: ParsedShortcut) -> String {
    let mut parts: Vec<&str> = Vec::new();
    if parsed.modifiers & MOD_CONTROL != 0 {
        parts.push("Ctrl");
    }
    if parsed.modifiers & MOD_ALT != 0 {
        parts.push("Alt");
    }
    if parsed.modifiers & MOD_SHIFT != 0 {
        parts.push("Shift");
    }
    if parsed.modifiers & MOD_WIN != 0 {
        parts.push("Win");
    }
    let key = match parsed.vk {
        0x20 => "Space".to_string(),
        0x09 => "Tab".to_string(),
        0x0D => "Enter".to_string(),
        0x1B => "Esc".to_string(),
        0x08 => "Backspace".to_string(),
        0x2D => "Insert".to_string(),
        0x2E => "Delete".to_string(),
        0x24 => "Home".to_string(),
        0x23 => "End".to_string(),
        0x21 => "PageUp".to_string(),
        0x22 => "PageDown".to_string(),
        0x25 => "Left".to_string(),
        0x26 => "Up".to_string(),
        0x27 => "Right".to_string(),
        0x28 => "Down".to_string(),
        0x70..=0x87 => format!("F{}", parsed.vk - 0x70 + 1),
        value => char::from_u32(value)
            .map(|c| c.to_string())
            .unwrap_or_else(|| format!("0x{value:02X}")),
    };
    parts.push(&key);
    parts.join("+")
}

/// Validate syntax, reserved combinations, and duplicates across Voxen actions.
/// Empty strings disable an action and are allowed.
pub fn validate_shortcut_settings(settings: &ShortcutSettings) -> Result<(), AppError> {
    let mut seen: Vec<(ShortcutAction, ParsedShortcut, String)> = Vec::new();
    for action in ShortcutAction::ALL {
        let raw = ShortcutAction::setting_value(settings, action);
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parsed = parse_shortcut(trimmed).map_err(|message| {
            AppError::new(
                "shortcut_invalid",
                format!(
                    "{} shortcut '{}' is invalid: {message}.",
                    action.label(),
                    trimmed
                ),
            )
        })?;
        if let Some((other_action, _, other_raw)) =
            seen.iter().find(|(_, other, _)| *other == parsed)
        {
            return Err(AppError::new(
                "shortcut_conflict",
                format!(
                    "{} shortcut '{}' conflicts with {} shortcut '{}'. Each action needs a unique combination.",
                    action.label(),
                    format_parsed(parsed),
                    other_action.label(),
                    other_raw
                ),
            ));
        }
        seen.push((action, parsed, trimmed.to_string()));
    }
    Ok(())
}

fn debounce_allows(elapsed: Option<Duration>) -> bool {
    elapsed
        .map(|duration| duration >= Duration::from_millis(SHORTCUT_DEBOUNCE_MS))
        .unwrap_or(true)
}

pub struct ShortcutManager {
    tx: Mutex<Option<Sender<WorkerCommand>>>,
    worker: Mutex<Option<JoinHandle<()>>>,
    status: Arc<Mutex<Vec<ShortcutStatus>>>,
    thread_id: u32,
}

enum WorkerCommand {
    Start {
        settings: ShortcutSettings,
        ack: Sender<Vec<ShortcutStatus>>,
    },
    Reload {
        settings: ShortcutSettings,
        ack: Sender<Vec<ShortcutStatus>>,
    },
    Shutdown {
        ack: Sender<()>,
    },
}

impl ShortcutManager {
    pub fn new(app: AppHandle) -> Result<Self, AppError> {
        let settings = app
            .try_state::<crate::AppState>()
            .map(|state| state.settings_snapshot().shortcuts)
            .unwrap_or_default();
        let status = Arc::new(Mutex::new(initial_statuses(&settings)));
        let (tx, rx) = mpsc::channel::<WorkerCommand>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<u32, String>>();
        let thread_status = Arc::clone(&status);
        let worker_app = app.clone();
        let worker = thread::Builder::new()
            .name("voxen-global-shortcuts".to_string())
            .spawn(move || worker_main(worker_app, rx, ready_tx, thread_status))
            .map_err(|error| AppError::io("Failed to spawn global shortcut worker", error))?;
        let thread_id = match ready_rx.recv_timeout(Duration::from_secs(3)) {
            Ok(Ok(id)) => id,
            Ok(Err(error)) => {
                let _ = worker.join();
                return Err(AppError::internal(error));
            }
            Err(_) => {
                let _ = worker.join();
                return Err(AppError::internal(
                    "Global shortcut worker did not start in time.",
                ));
            }
        };
        let manager = Self {
            tx: Mutex::new(Some(tx)),
            worker: Mutex::new(Some(worker)),
            status,
            thread_id,
        };
        let result_status = manager.send_and_wait(|ack| WorkerCommand::Start {
            settings: settings.clone(),
            ack,
        })?;
        *manager.status.lock().unwrap_or_else(|e| e.into_inner()) = result_status;
        manager.emit_status(&app);
        Ok(manager)
    }

    fn send_and_wait<T>(
        &self,
        build: impl FnOnce(Sender<T>) -> WorkerCommand,
    ) -> Result<T, AppError> {
        let sender = self
            .tx
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .ok_or_else(|| AppError::internal("Global shortcut manager is shut down."))?;
        let (ack_tx, ack_rx) = mpsc::channel::<T>();
        sender
            .send(build(ack_tx))
            .map_err(|_| AppError::internal("Global shortcut worker is not running."))?;
        post_wake(self.thread_id)?;
        ack_rx
            .recv_timeout(Duration::from_secs(4))
            .map_err(|_| AppError::internal("Global shortcut worker did not respond in time."))
    }

    /// Validate and re-register the shortcuts from saved settings. The caller
    /// persists settings only after validation succeeds.
    pub fn apply(
        &self,
        app: &AppHandle,
        settings: &ShortcutSettings,
    ) -> Result<Vec<ShortcutStatus>, AppError> {
        validate_shortcut_settings(settings)?;
        let statuses = self.send_and_wait(|ack| WorkerCommand::Reload {
            settings: settings.clone(),
            ack,
        })?;
        *self.status.lock().unwrap_or_else(|e| e.into_inner()) = statuses.clone();
        self.emit_status(app);
        Ok(statuses)
    }

    pub fn status(&self) -> Vec<ShortcutStatus> {
        self.status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn emit_status(&self, app: &AppHandle) {
        let response = ShortcutStatusResponse {
            shortcuts: self.status(),
            backend: "Win32 RegisterHotKey (MOD_NOREPEAT)".to_string(),
        };
        let _ = app.emit("shortcut-status", response);
    }

    /// Unregister every global hotkey and join the message-loop thread.
    /// Idempotent; called on application exit and from Drop.
    pub fn shutdown(&self) {
        let sender = self.tx.lock().ok().and_then(|mut guard| guard.take());
        if let Some(sender) = sender {
            let (ack_tx, ack_rx) = mpsc::channel::<()>();
            if sender.send(WorkerCommand::Shutdown { ack: ack_tx }).is_ok() {
                let _ = post_wake(self.thread_id);
                let _ = ack_rx.recv_timeout(Duration::from_secs(2));
            }
        }
        if let Ok(mut guard) = self.worker.lock() {
            if let Some(worker) = guard.take() {
                let _ = worker.join();
            }
        }
    }
}

impl Drop for ShortcutManager {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn post_wake(thread_id: u32) -> Result<(), AppError> {
    #[cfg(target_os = "windows")]
    unsafe {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_APP};
        PostThreadMessageW(thread_id, WM_APP, WPARAM(0), LPARAM(0)).map_err(|error| {
            AppError::internal(format!("Could not wake global shortcut worker: {error}"))
        })
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = thread_id;
        Err(AppError::unsupported(
            "Global shortcuts are only implemented on Windows.",
        ))
    }
}

fn initial_statuses(settings: &ShortcutSettings) -> Vec<ShortcutStatus> {
    ShortcutAction::ALL
        .into_iter()
        .map(|action| {
            let shortcut = ShortcutAction::setting_value(settings, action);
            let enabled = !shortcut.trim().is_empty();
            ShortcutStatus {
                action,
                label: action.label().to_string(),
                shortcut,
                enabled,
                registered: false,
                error: None,
            }
        })
        .collect()
}

fn worker_main(
    app: AppHandle,
    rx: Receiver<WorkerCommand>,
    ready_tx: Sender<Result<u32, String>>,
    status: Arc<Mutex<Vec<ShortcutStatus>>>,
) {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::UI::WindowsAndMessaging::{
            GetMessageW, PeekMessageW, MSG, PM_NOREMOVE,
        };

        let thread_id = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
        // Force creation of this thread's message queue before advertising the
        // thread id, so PostThreadMessageW from the manager cannot race it.
        let mut init_msg = MSG::default();
        unsafe {
            let _ = PeekMessageW(&mut init_msg, None, 0, 0, PM_NOREMOVE);
        }
        if ready_tx.send(Ok(thread_id)).is_err() {
            return;
        }
        let mut registered: Vec<i32> = Vec::new();
        let mut last_trigger: [Option<Instant>; 4] = [None; 4];
        let mut shutdown = false;
        let mut msg = MSG::default();
        while !shutdown {
            let ret = unsafe { GetMessageW(&mut msg, None, 0, 0) };
            if ret.0 == 0 || ret.0 == -1 {
                break;
            }
            if msg.message == windows::Win32::UI::WindowsAndMessaging::WM_HOTKEY {
                if let Some(action) = ShortcutAction::from_id(msg.wParam.0 as i32) {
                    let index = action.index();
                    let now = Instant::now();
                    if debounce_allows(last_trigger[index].map(|last| now.duration_since(last))) {
                        last_trigger[index] = Some(now);
                        crate::actions::dispatch_shortcut(&app, action);
                    }
                }
                continue;
            }
            if msg.message == windows::Win32::UI::WindowsAndMessaging::WM_APP {
                while let Ok(command) = rx.try_recv() {
                    match command {
                        WorkerCommand::Start { settings, ack }
                        | WorkerCommand::Reload { settings, ack } => {
                            let result = register_all(&settings, &mut registered);
                            *status.lock().unwrap_or_else(|e| e.into_inner()) = result.clone();
                            let _ = ack.send(result);
                        }
                        WorkerCommand::Shutdown { ack } => {
                            unregister_all(&mut registered);
                            let _ = ack.send(());
                            shutdown = true;
                            break;
                        }
                    }
                }
                if shutdown {
                    break;
                }
            }
        }
        unregister_all(&mut registered);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (app, rx, ready_tx, status);
    }
}

#[cfg(target_os = "windows")]
fn unregister_all(registered: &mut Vec<i32>) {
    use windows::Win32::UI::Input::KeyboardAndMouse::UnregisterHotKey;
    for id in registered.drain(..) {
        unsafe {
            let _ = UnregisterHotKey(None, id);
        }
    }
}

#[cfg(target_os = "windows")]
fn register_all(settings: &ShortcutSettings, registered: &mut Vec<i32>) -> Vec<ShortcutStatus> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, HOT_KEY_MODIFIERS};
    unregister_all(registered);
    let mut statuses = initial_statuses(settings);
    let mut seen: HashSet<ParsedShortcut> = HashSet::new();
    for (index, action) in ShortcutAction::ALL.into_iter().enumerate() {
        let raw = ShortcutAction::setting_value(settings, action);
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            statuses[index].error = None;
            continue;
        }
        let parsed = match parse_shortcut(trimmed) {
            Ok(parsed) => parsed,
            Err(message) => {
                statuses[index].error = Some(format!("Invalid shortcut: {message}."));
                continue;
            }
        };
        if !seen.insert(parsed) {
            statuses[index].error = Some(
                "Conflicts with another Voxen shortcut. Choose a unique combination.".to_string(),
            );
            continue;
        }
        let result = unsafe {
            RegisterHotKey(
                None,
                action.id(),
                HOT_KEY_MODIFIERS(parsed.modifiers | MOD_NOREPEAT),
                parsed.vk,
            )
        };
        match result {
            Ok(()) => {
                registered.push(action.id());
                statuses[index].registered = true;
                statuses[index].error = None;
            }
            Err(error) => {
                statuses[index].error = Some(format!(
                    "Could not register {} (it may already be in use by another application or reserved by Windows): {error}",
                    format_parsed(parsed)
                ));
            }
        }
    }
    statuses
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_shortcuts_parse_and_validate() {
        let settings = ShortcutSettings::default();
        validate_shortcut_settings(&settings).expect("defaults valid");
        let parsed = parse_shortcut("Ctrl+Shift+R").expect("parse");
        assert_eq!(parsed.modifiers, MOD_CONTROL | MOD_SHIFT);
        assert_eq!(parsed.vk, 'R' as u32);
        assert_eq!(
            parse_shortcut("ctrl + shift + o").expect("spaces").vk,
            'O' as u32
        );
        assert!(parse_shortcut("Alt+F4").is_err());
        assert_eq!(parse_shortcut("Ctrl+F12").expect("f12").vk, 0x7B);
        assert_eq!(parse_shortcut("Win+Alt+Space").expect("space").vk, 0x20);
    }

    #[test]
    fn shortcut_validation_rejects_invalid_reserved_and_duplicate_bindings() {
        let settings = ShortcutSettings {
            show_main: "Ctrl+Shift+R".to_string(),
            ..Default::default()
        };
        let conflict = validate_shortcut_settings(&settings).expect_err("duplicate");
        assert_eq!(conflict.code, "shortcut_conflict");
        assert!(conflict.message.contains("Show main window"));
        assert!(conflict.message.contains("Start / Stop transcription"));

        let mut invalid = ShortcutSettings {
            start_stop: "R".to_string(),
            ..Default::default()
        };
        assert_eq!(
            validate_shortcut_settings(&invalid)
                .expect_err("no modifier")
                .code,
            "shortcut_invalid"
        );
        invalid.start_stop = "Ctrl+Shift+Nope".to_string();
        assert_eq!(
            validate_shortcut_settings(&invalid)
                .expect_err("bad key")
                .code,
            "shortcut_invalid"
        );
        invalid.start_stop = "Ctrl+Alt+Delete".to_string();
        assert!(validate_shortcut_settings(&invalid)
            .expect_err("reserved")
            .message
            .contains("reserved"));
        invalid.start_stop = "Shift+R".to_string();
        assert_eq!(
            validate_shortcut_settings(&invalid)
                .expect_err("shift only")
                .code,
            "shortcut_invalid"
        );

        // Empty disables an action and does not conflict.
        let disabled = ShortcutSettings {
            toggle_overlay: "   ".to_string(),
            ..Default::default()
        };
        validate_shortcut_settings(&disabled).expect("disabled allowed");
    }

    #[test]
    fn key_repeat_debounce_allows_first_trigger_and_throttles_rapid_repeats() {
        assert!(debounce_allows(None));
        assert!(!debounce_allows(Some(Duration::from_millis(0))));
        assert!(!debounce_allows(Some(Duration::from_millis(100))));
        assert!(!debounce_allows(Some(Duration::from_millis(249))));
        assert!(debounce_allows(Some(Duration::from_millis(250))));
        assert!(debounce_allows(Some(Duration::from_millis(1000))));
    }

    #[test]
    fn status_serialization_uses_camel_case_actions() {
        let statuses = initial_statuses(&ShortcutSettings::default());
        let response = ShortcutStatusResponse {
            shortcuts: statuses,
            backend: "test".to_string(),
        };
        let value = serde_json::to_value(&response).expect("serialize");
        assert_eq!(value["shortcuts"][0]["action"], "startStop");
        assert_eq!(value["shortcuts"][0]["shortcut"], "Ctrl+Shift+R");
        assert_eq!(value["shortcuts"][3]["action"], "toggleFollow");
    }
}
