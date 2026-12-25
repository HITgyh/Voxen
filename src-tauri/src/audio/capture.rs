//! Application audio capture data model shared by the Windows backend, the
//! event sink and the frontend. Everything in this module is hardware-independent
//! and unit-testable.

use serde::{Deserialize, Serialize};

use crate::audio::format::{AudioFormat, SampleFormat};
use crate::audio::vad::VadStatus;

pub const CAPTURE_SCOPE: &str = "application_process_tree";
pub const CAPTURE_BACKEND: &str = "wasapi_process_loopback";
pub const CAPTURE_SAMPLE_RATE: u32 = 48_000;
pub const CAPTURE_CHANNELS: u16 = 2;
pub const CAPTURE_SAMPLE_FORMAT: SampleFormat = SampleFormat::Pcm16;
pub const CAPTURE_FRAME_BYTES: usize = 4;

pub const fn capture_format() -> AudioFormat {
    AudioFormat::new(CAPTURE_SAMPLE_RATE, CAPTURE_CHANNELS, CAPTURE_SAMPLE_FORMAT)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureState {
    Idle,
    Starting,
    Capturing,
    Stopping,
    Error,
    /// Audio output device changed; deciding whether capture must be rebuilt.
    DeviceChanged,
    /// Rebuilding Process Loopback capture while preserving session/ASR.
    Reconnecting,
    /// New capture client started; waiting for real audio packets.
    Resuming,
    /// First audio packets arrived after recovery; capturing resumed.
    Reconnected,
    /// All bounded automatic recovery attempts failed.
    ReconnectFailed,
    /// Selected process exited or was replaced; automatic recovery stopped.
    TargetProcessExited,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CaptureErrorInfo {
    pub code: String,
    pub message: String,
    pub user_action: Option<String>,
    pub notify_user: bool,
    pub recoverable: bool,
    pub at_ms: u64,
}

impl CaptureErrorInfo {
    pub fn new(
        code: impl Into<String>,
        message: impl Into<String>,
        user_action: Option<&str>,
        recoverable: bool,
    ) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            user_action: user_action.map(str::to_string),
            notify_user: true,
            recoverable,
            at_ms: crate::platform::now_ms(),
        }
    }
}

/// Serializable application audio source discovered from Windows audio sessions.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ApplicationSource {
    /// Stable within one process lifetime: executable path (or name), PID and
    /// creation time. A restarted process or reused PID yields a different id.
    pub application_id: String,
    pub process_id: u32,
    pub process_name: String,
    pub executable_path: Option<String>,
    pub process_created_at_ms: Option<u64>,
    pub display_name: String,
    /// "active" when at least one session is actively rendering audio; otherwise "inactive".
    pub session_state: String,
    pub is_audio_active: bool,
    pub session_count: usize,
    pub capture_supported: bool,
    pub capture_support_reason: Option<String>,
    pub capture_scope: String,
    pub session_display_name: Option<String>,
}

impl ApplicationSource {
    pub fn is_supported(&self) -> bool {
        self.capture_supported
    }
}

/// Identity helper (pure): path/name + pid + process creation time.
pub fn build_application_id(
    executable_path: Option<&str>,
    process_name: &str,
    process_id: u32,
    process_created_at_ms: Option<u64>,
) -> String {
    let origin = executable_path
        .map(|p| p.replace('/', "\\").to_ascii_lowercase())
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| process_name.to_ascii_lowercase());
    let created = process_created_at_ms
        .map(|v| v.to_string())
        .unwrap_or_else(|| "unknown".to_string());
    format!("{origin}|{process_id}|{created}")
}

/// Verify a previously selected source still refers to the same live process.
/// A different executable, PID or creation time means the app restarted or the
/// PID was reused, and capture must not silently attach to the new process.
#[cfg(test)]
pub fn source_still_matches(expected: &ApplicationSource, current: &ApplicationSource) -> bool {
    expected.application_id == current.application_id
        && expected.process_id == current.process_id
        && expected.executable_path == current.executable_path
        && expected.process_created_at_ms == current.process_created_at_ms
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CaptureSourcesResponse {
    pub sources: Vec<ApplicationSource>,
    pub default_endpoint_id: Option<String>,
    pub platform_supported: bool,
    pub enumerated_at_ms: u64,
    pub notes: Vec<String>,
}

/// Diagnostics recorded during Windows output-device change recovery.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CaptureRecoveryDiagnostics {
    pub previous_endpoint_id: Option<String>,
    pub new_endpoint_id: Option<String>,
    pub notification_timestamp_ms: Option<u64>,
    pub attempt_count: u32,
    pub max_attempts: u32,
    pub reconnect_started_at_ms: Option<u64>,
    pub reconnect_duration_ms: Option<u64>,
    pub selected_process_identity: Option<String>,
    pub audio_format_before: Option<AudioFormat>,
    pub audio_format_after: Option<AudioFormat>,
    pub activation_result: Option<String>,
    pub first_packet_after_recovery_ms: Option<u64>,
    pub first_nonsilent_packet_after_recovery_ms: Option<u64>,
    pub audio_gap_ms: u64,
    pub gap_frames: u64,
    pub dropped_frames: u64,
    pub asr_state: Option<String>,
    pub session_id: Option<String>,
    pub last_notification: Option<String>,
    pub rebuild_required: Option<bool>,
    pub endpoint_change_observed_capture_continued: bool,
    pub notification_mode: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CaptureStatus {
    pub state: CaptureState,
    pub session_id: Option<String>,
    pub stream_id: Option<String>,
    pub application: Option<ApplicationSource>,
    pub microphone: Option<Microphone>,
    pub scope: String,
    pub backend: String,
    pub capture_format: AudioFormat,
    pub system_mix_format: Option<AudioFormat>,
    pub system_mix_format_note: Option<String>,
    pub started_at_ms: Option<u64>,
    pub finished_at_ms: Option<u64>,
    pub stop_reason: Option<String>,
    pub last_error: Option<CaptureErrorInfo>,
    pub recovery: Option<CaptureRecoveryDiagnostics>,
    pub updated_at_ms: u64,
}

impl CaptureStatus {
    pub fn idle() -> Self {
        Self {
            state: CaptureState::Idle,
            session_id: None,
            stream_id: None,
            application: None,
            microphone: None,
            scope: CAPTURE_SCOPE.to_string(),
            backend: CAPTURE_BACKEND.to_string(),
            capture_format: capture_format(),
            system_mix_format: None,
            system_mix_format_note: None,
            started_at_ms: None,
            finished_at_ms: None,
            stop_reason: None,
            last_error: None,
            recovery: None,
            updated_at_ms: crate::platform::now_ms(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CaptureMetrics {
    pub stream_id: Option<String>,
    pub session_id: Option<String>,
    /// Frames captured at 48 kHz stereo (source frames).
    pub captured_frames: u64,
    pub captured_duration_ms: u64,
    /// 16 kHz mono samples produced after downmix/resampling.
    pub processed_samples: u64,
    pub processed_duration_ms: u64,
    pub ring_capacity_frames: u64,
    pub buffered_frames: u64,
    pub backlog_ms: u64,
    pub peak_buffered_frames: u64,
    pub dropped_frames: u64,
    pub dropped_ms: u64,
    pub overflow_events: u64,
    pub dropped_packets: u64,
    pub contention_drops: u64,
    pub packets_pushed: u64,
    pub packets_popped: u64,
    pub silent_packets: u64,
    pub discontinuity_packets: u64,
    pub sequence_gaps: u64,
    pub gap_frames: u64,
    pub last_sequence: u64,
    /// VAD/resampler resets caused by detected audio gaps/overflows.
    pub vad_model_resets: u64,
    /// Wall time from capture packet reception to processing-thread consumption.
    pub capture_to_process_ms_avg: f64,
    pub capture_to_process_ms_max: f64,
    /// RMS and peak of the latest processed 16 kHz mono audio block (linear, 0..1).
    pub rms_level: f32,
    pub peak_level: f32,
    /// Bounded channel between processing and ASR worker.
    pub asr_queue_capacity: usize,
    pub asr_queue_depth: usize,
    pub asr_queue_dropped_chunks: u64,
    pub vad: VadStatus,
    pub updated_at_ms: u64,
}

impl CaptureMetrics {
    pub fn empty(vad: VadStatus) -> Self {
        Self {
            stream_id: None,
            session_id: None,
            captured_frames: 0,
            captured_duration_ms: 0,
            processed_samples: 0,
            processed_duration_ms: 0,
            ring_capacity_frames: 0,
            buffered_frames: 0,
            backlog_ms: 0,
            peak_buffered_frames: 0,
            dropped_frames: 0,
            dropped_ms: 0,
            overflow_events: 0,
            dropped_packets: 0,
            contention_drops: 0,
            packets_pushed: 0,
            packets_popped: 0,
            silent_packets: 0,
            discontinuity_packets: 0,
            sequence_gaps: 0,
            gap_frames: 0,
            last_sequence: 0,
            vad_model_resets: 0,
            capture_to_process_ms_avg: 0.0,
            capture_to_process_ms_max: 0.0,
            rms_level: 0.0,
            peak_level: 0.0,
            asr_queue_capacity: 0,
            asr_queue_depth: 0,
            asr_queue_dropped_chunks: 0,
            vad,
            updated_at_ms: crate::platform::now_ms(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CaptureSnapshot {
    pub status: CaptureStatus,
    pub metrics: CaptureMetrics,
}

/// Map a Windows HRESULT (raw i32) into a stable, user-facing capture error.
/// Pure function so every documented failure class can be unit-tested.
pub fn map_hresult(raw: i32, context: &str) -> CaptureErrorInfo {
    let unsigned = raw as u32;
    let (code, detail, action) = match unsigned {
        0x8889_0004 => (
            "device_changed",
            "The default audio endpoint changed or was removed (AUDCLNT_E_DEVICE_INVALIDATED).",
            "Check the Windows playback device, then select and confirm the source again.",
        ),
        0x8889_0008 => (
            "unsupported_format",
            "Windows rejected the requested capture format (AUDCLNT_E_UNSUPPORTED_FORMAT).",
            "Check the playback device format in Windows Sound settings.",
        ),
        0x8889_0010 => (
            "audio_service_unavailable",
            "The Windows audio service is not running (AUDCLNT_E_SERVICE_NOT_RUNNING).",
            "Start the Windows Audio service (Audiosrv) and retry.",
        ),
        0x8889_000a => (
            "device_in_use",
            "The audio endpoint is in exclusive use by another application (AUDCLNT_E_DEVICE_IN_USE).",
            "Close the exclusive-mode application or use a different output device.",
        ),
        0x8889_000f => (
            "audio_activation_failed",
            "Windows could not activate the process-loopback audio client (AUDCLNT_E_ENDPOINT_CREATE_FAILED).",
            "Verify the app is still running and playing audio, then retry.",
        ),
        0x8889_0018 => (
            "buffer_error",
            "The audio capture buffer could not be read (AUDCLNT_E_BUFFER_ERROR).",
            "Retry capture.",
        ),
        0x8889_0003 => (
            "invalid_endpoint_type",
            "The endpoint does not support capture (AUDCLNT_E_WRONG_ENDPOINT_TYPE).",
            "Process loopback requires Windows 10 build 20348 or later (Windows 11 supported).",
        ),
        0x8007_0005 => (
            "access_denied",
            "Access was denied while activating process loopback for the selected application.",
            "Make sure the application is running in your Windows session and is not protected.",
        ),
        0x8007_0057 => (
            "invalid_audio_parameters",
            "Windows rejected the audio activation parameters (E_INVALIDARG).",
            "Select the source again and retry.",
        ),
        0x8000_4002 => (
            "interface_not_supported",
            "The requested WASAPI interface is not available (E_NOINTERFACE).",
            "Process loopback is supported on Windows 10 build 20348+ and Windows 11.",
        ),
        0x8000_4005 => (
            "audio_capture_failed",
            "Windows reported a generic audio capture failure (E_FAIL).",
            "Retry capture; if it persists, re-select the application.",
        ),
        0x8004_01F0 => (
            "com_not_initialized",
            "The audio capture thread did not initialize COM (CO_E_NOTINITIALIZED).",
            "Restart capture.",
        ),
        0x8007_0006 => (
            "handle_invalid",
            "The audio capture handle became invalid.",
            "Retry capture.",
        ),
        _ => (
            "wasapi_error",
            "Windows audio capture failed with an unexpected error.",
            "Retry capture and check the selected application.",
        ),
    };
    let recoverable = is_recoverable_capture_code(code);
    CaptureErrorInfo::new(
        code,
        format!("{context}: {detail} (HRESULT 0x{unsigned:08X})"),
        Some(action),
        recoverable,
    )
}

/// Recovery is attempted only for failures that can be resolved by rebuilding the
/// native Process Loopback client. Target exit and format/permission failures are
/// explicit terminal errors.
pub fn is_recoverable_capture_code(code: &str) -> bool {
    matches!(
        code,
        "device_changed"
            | "buffer_error"
            | "wasapi_error"
            | "audio_activation_failed"
            | "audio_service_unavailable"
            | "application_session_missing"
    )
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureErrorClass {
    TargetExited,
    SessionLost,
    DeviceChanged,
    ActivationFailed,
    FormatRejected,
    AccessDenied,
    BufferError,
    Stopped,
    Other,
}

/// Classify a mapped error code for tests and recovery messaging.
#[cfg(test)]
pub fn classify_capture_error(code: &str) -> CaptureErrorClass {
    match code {
        "target_process_exited" => CaptureErrorClass::TargetExited,
        "application_session_missing" | "application_unavailable" => CaptureErrorClass::SessionLost,
        "device_changed" => CaptureErrorClass::DeviceChanged,
        "audio_activation_failed" | "wasapi_error" | "interface_not_supported" => {
            CaptureErrorClass::ActivationFailed
        }
        "unsupported_format" | "invalid_audio_parameters" => CaptureErrorClass::FormatRejected,
        "access_denied" => CaptureErrorClass::AccessDenied,
        "buffer_error" => CaptureErrorClass::BufferError,
        "capture_stopped" => CaptureErrorClass::Stopped,
        _ => CaptureErrorClass::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(pid: u32, path: &str, created: u64) -> ApplicationSource {
        ApplicationSource {
            application_id: build_application_id(Some(path), "app.exe", pid, Some(created)),
            process_id: pid,
            process_name: "app.exe".into(),
            executable_path: Some(path.into()),
            process_created_at_ms: Some(created),
            display_name: "app".into(),
            session_state: "active".into(),
            is_audio_active: true,
            session_count: 1,
            capture_supported: true,
            capture_support_reason: None,
            capture_scope: CAPTURE_SCOPE.into(),
            session_display_name: None,
        }
    }

    #[test]
    fn application_id_is_stable_for_same_process_and_changes_on_restart_or_reuse() {
        let a = build_application_id(
            Some("C:\\Program Files\\App\\App.exe"),
            "app.exe",
            42,
            Some(1000),
        );
        let b = build_application_id(
            Some("c:/program files/app/app.exe"),
            "app.exe",
            42,
            Some(1000),
        );
        assert_eq!(a, b, "path casing/slashes normalize to the same id");
        let reused_pid = build_application_id(
            Some("C:\\Program Files\\App\\App.exe"),
            "app.exe",
            42,
            Some(2000),
        );
        let restarted = build_application_id(
            Some("C:\\Program Files\\App\\App.exe"),
            "app.exe",
            43,
            Some(2000),
        );
        assert_ne!(a, reused_pid);
        assert_ne!(a, restarted);
        let fallback = build_application_id(None, "App.exe", 7, None);
        assert_eq!(fallback, "app.exe|7|unknown");
    }

    #[test]
    fn source_identity_does_not_match_restarted_process_or_pid_reuse() {
        let original = source(100, "C:\\Apps\\Player.exe", 1000);
        assert!(source_still_matches(&original, &original.clone()));
        let new_creation = source(100, "C:\\Apps\\Player.exe", 2000);
        assert!(!source_still_matches(&original, &new_creation));
        let new_path = source(100, "C:\\Other\\Player.exe", 1000);
        assert!(!source_still_matches(&original, &new_path));
        let new_pid = source(101, "C:\\Apps\\Player.exe", 1000);
        assert!(!source_still_matches(&original, &new_pid));
    }

    #[test]
    fn maps_documented_windows_failures_to_stable_codes() {
        let cases = [
            (0x8889_0004u32, "device_changed"),
            (0x8889_0008, "unsupported_format"),
            (0x8889_0010, "audio_service_unavailable"),
            (0x8889_000A, "device_in_use"),
            (0x8889_000F, "audio_activation_failed"),
            (0x8007_0005, "access_denied"),
            (0x8000_4002, "interface_not_supported"),
            (0x8000_4005, "audio_capture_failed"),
            (0x1234_5678, "wasapi_error"),
        ];
        for (raw, code) in cases {
            let info = map_hresult(raw as i32, "Test context");
            assert_eq!(info.code, code, "0x{raw:08X}");
            assert!(info.notify_user);
            assert_eq!(
                info.recoverable,
                is_recoverable_capture_code(code),
                "recoverable classification for {code}"
            );
            assert!(info.message.contains("Test context"));
            assert!(info.message.contains(&format!("0x{raw:08X}")));
            assert!(info.user_action.is_some());
        }
        assert!(map_hresult(0x8889_0004u32 as i32, "ctx").recoverable);
        assert!(!map_hresult(0x8889_0008u32 as i32, "ctx").recoverable);
        assert!(!map_hresult(0x8007_0005u32 as i32, "ctx").recoverable);
    }

    #[test]
    fn classifies_error_codes_for_recovery_handling() {
        assert_eq!(
            classify_capture_error("target_process_exited"),
            CaptureErrorClass::TargetExited
        );
        assert_eq!(
            classify_capture_error("device_changed"),
            CaptureErrorClass::DeviceChanged
        );
        assert_eq!(
            classify_capture_error("unsupported_format"),
            CaptureErrorClass::FormatRejected
        );
        assert_eq!(
            classify_capture_error("access_denied"),
            CaptureErrorClass::AccessDenied
        );
        assert_eq!(
            classify_capture_error("something_new"),
            CaptureErrorClass::Other
        );
    }

    #[test]
    fn capture_format_and_status_serialize_for_the_frontend() {
        assert_eq!(capture_format().sample_rate, 48_000);
        assert_eq!(capture_format().channels, 2);
        assert_eq!(capture_format().bytes_per_frame(), CAPTURE_FRAME_BYTES);
        let status = CaptureStatus::idle();
        let value = serde_json::to_value(&status).expect("json");
        assert_eq!(value["state"], "idle");
        assert_eq!(value["scope"], "application_process_tree");
        assert_eq!(value["backend"], "wasapi_process_loopback");
        assert_eq!(value["captureFormat"]["sampleRate"], 48000);
        assert_eq!(value["captureFormat"]["sampleFormat"], "pcm16");
        let mut metrics = CaptureMetrics::empty(VadStatus::empty(&Default::default()));
        metrics.stream_id = Some("level-test".into());
        let value = serde_json::to_value(&metrics).expect("json");
        assert_eq!(value["streamId"], "level-test");
        assert!(value["sessionId"].is_null());
        assert_eq!(value["droppedFrames"], 0);
        assert!(value.get("captureToProcessMsAvg").is_some());
        assert!(value.get("vad").is_some());
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[derive(PartialEq)]
pub struct Microphone {
    #[serde(default)]
    pub power_epoch: u32,
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub available: bool,
}
#[derive(Debug, Clone)]
pub enum LiveSource {
    Application(ApplicationSource),
    Microphone(Microphone),
}
impl LiveSource {
    pub fn app(&self) -> Option<&ApplicationSource> {
        match self {
            Self::Application(a) => Some(a),
            _ => None,
        }
    }
    pub fn name(&self) -> &str {
        match self {
            Self::Application(a) => &a.display_name,
            Self::Microphone(m) => &m.name,
        }
    }
}
