//! Windows WASAPI implementation: audio-session enumeration and process-tree
//! loopback capture via `ActivateAudioInterfaceAsync` and
//! `AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK`.
//!
//! Capture endpoints are explicit inputs, never a fallback for process loopback.

#![cfg(target_os = "windows")]

pub mod mic;
pub(crate) mod mic_power;
use crate::audio::capture::LiveSource;
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::mem::ManuallyDrop;
use std::slice;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows::core::{implement, Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, FILETIME, HANDLE, S_OK, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows::Win32::Media::Audio::{
    eConsole, eRender, ActivateAudioInterfaceAsync, AudioSessionStateActive, EDataFlow, ERole,
    IActivateAudioInterfaceAsyncOperation, IActivateAudioInterfaceCompletionHandler,
    IActivateAudioInterfaceCompletionHandler_Impl, IAudioCaptureClient, IAudioClient,
    IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, IMMNotificationClient,
    IMMNotificationClient_Impl, MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY,
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AUDIOCLIENT_ACTIVATION_PARAMS,
    AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK, AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS,
    DEVICE_STATE, PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
    VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, WAVEFORMATEX,
};
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PROPVARIANT_0_0};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, BLOB, CLSCTX_ALL,
    COINIT_MULTITHREADED,
};
use windows::Win32::System::Threading::{
    CreateEventW, GetCurrentProcessId, GetProcessTimes, OpenProcess, QueryFullProcessImageNameW,
    WaitForSingleObject, PROCESS_ACCESS_RIGHTS, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::System::Variant::VT_BLOB;

use crate::audio::capture::{
    build_application_id, capture_format, map_hresult, ApplicationSource, CaptureErrorInfo,
    CaptureSourcesResponse, CAPTURE_CHANNELS, CAPTURE_FRAME_BYTES, CAPTURE_SAMPLE_RATE,
    CAPTURE_SCOPE,
};
use crate::audio::format::{AudioFormat, SampleFormat};
use crate::audio::ring::{AudioRingProducer, RawAudioPacket};
use crate::error::AppError;
use crate::platform::now_ms;

const PROCESS_SYNCHRONIZE: u32 = 0x0010_0000;
const PROCESS_QUERY: PROCESS_ACCESS_RIGHTS =
    PROCESS_ACCESS_RIGHTS(PROCESS_QUERY_LIMITED_INFORMATION.0 | PROCESS_SYNCHRONIZE);
const ACTIVATION_TIMEOUT: Duration = Duration::from_secs(10);
/// After a device notification, keep capturing for this long and only rebuild
/// Process Loopback if the client fails or stops delivering packets.
pub const DEVICE_PROBE_GRACE: Duration = Duration::from_millis(800);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceNotificationEvent {
    pub kind: &'static str,
    pub device_id: String,
    pub state: Option<u32>,
    pub at_ms: u64,
}

#[derive(Debug, Clone)]
pub struct DeviceNotificationSummary {
    pub last_kind: String,
    pub previous_endpoint_id: Option<String>,
    pub new_endpoint_id: Option<String>,
    pub notification_at_ms: Option<u64>,
    pub capture_continued: bool,
    pub notification_mode: String,
}

#[implement(IMMNotificationClient)]
struct DeviceNotificationClient {
    tx: Mutex<mpsc::Sender<DeviceNotificationEvent>>,
}

impl DeviceNotificationClient_Impl {
    fn send(&self, event: DeviceNotificationEvent) {
        if let Ok(tx) = self.tx.lock() {
            let _ = tx.send(event);
        }
    }
}

impl IMMNotificationClient_Impl for DeviceNotificationClient_Impl {
    fn OnDeviceStateChanged(
        &self,
        pwstrdeviceid: &PCWSTR,
        dwnewstate: DEVICE_STATE,
    ) -> windows::core::Result<()> {
        let id = unsafe { pwstrdeviceid.to_string() }.unwrap_or_default();
        self.send(DeviceNotificationEvent {
            kind: "device_state_changed",
            device_id: id,
            state: Some(dwnewstate.0),
            at_ms: now_ms(),
        });
        Ok(())
    }

    fn OnDeviceAdded(&self, _pwstrdeviceid: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }

    fn OnDeviceRemoved(&self, pwstrdeviceid: &PCWSTR) -> windows::core::Result<()> {
        let id = unsafe { pwstrdeviceid.to_string() }.unwrap_or_default();
        self.send(DeviceNotificationEvent {
            kind: "device_removed",
            device_id: id,
            state: None,
            at_ms: now_ms(),
        });
        Ok(())
    }

    fn OnDefaultDeviceChanged(
        &self,
        flow: EDataFlow,
        role: ERole,
        pwstrdefaultdeviceid: &PCWSTR,
    ) -> windows::core::Result<()> {
        if flow == eRender && role == eConsole {
            let id = unsafe { pwstrdefaultdeviceid.to_string() }.unwrap_or_default();
            self.send(DeviceNotificationEvent {
                kind: "default_render_changed",
                device_id: id,
                state: None,
                at_ms: now_ms(),
            });
        }
        Ok(())
    }

    fn OnPropertyValueChanged(
        &self,
        _pwstrdeviceid: &PCWSTR,
        _key: &windows::Win32::Foundation::PROPERTYKEY,
    ) -> windows::core::Result<()> {
        Ok(())
    }
}

struct DeviceNotificationRegistration {
    enumerator: IMMDeviceEnumerator,
    client: IMMNotificationClient,
}

impl Drop for DeviceNotificationRegistration {
    fn drop(&mut self) {
        unsafe {
            let _ = self
                .enumerator
                .UnregisterEndpointNotificationCallback(&self.client);
        }
    }
}

fn register_device_notifications() -> Result<
    (
        DeviceNotificationRegistration,
        mpsc::Receiver<DeviceNotificationEvent>,
    ),
    String,
> {
    let (tx, rx) = mpsc::channel();
    let enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
            .map_err(|error| format!("IMMDeviceEnumerator: {error}"))?;
    let client: IMMNotificationClient =
        windows::core::ComObject::new(DeviceNotificationClient { tx: Mutex::new(tx) })
            .into_interface();
    unsafe { enumerator.RegisterEndpointNotificationCallback(&client) }
        .map_err(|error| format!("RegisterEndpointNotificationCallback: {error}"))?;
    Ok((DeviceNotificationRegistration { enumerator, client }, rx))
}

/// Pure helper: decide whether a device notification is relevant to the
/// currently active default render endpoint.
pub fn notification_relevant(
    event: &DeviceNotificationEvent,
    current_endpoint_id: Option<&str>,
) -> bool {
    match event.kind {
        "default_render_changed" => {
            !event.device_id.is_empty() && current_endpoint_id != Some(event.device_id.as_str())
        }
        "device_removed" | "device_state_changed" => {
            let affects_current = current_endpoint_id != Some("")
                && current_endpoint_id == Some(event.device_id.as_str());
            let not_active = event
                .state
                .map(|state| state != 1) // DEVICE_STATE_ACTIVE == 1
                .unwrap_or(true);
            affects_current && not_active || event.kind == "device_removed" && affects_current
        }
        _ => false,
    }
}

/// Pure helper: after the grace window, continue capturing if packets arrived;
/// otherwise rebuild Process Loopback (or keep waiting while the grace runs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeDecision {
    Wait,
    ContinueCapturing,
    RebuildCapture,
}

pub fn probe_decision(packets_since_notice: u64, elapsed_ms: u64) -> ProbeDecision {
    if elapsed_ms < DEVICE_PROBE_GRACE.as_millis() as u64 {
        ProbeDecision::Wait
    } else if packets_since_notice > 0 {
        ProbeDecision::ContinueCapturing
    } else {
        ProbeDecision::RebuildCapture
    }
}

struct ComGuard;

impl ComGuard {
    fn init_mta() -> Result<Self, AppError> {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr.is_ok() {
            Ok(Self)
        } else {
            Err(AppError::new(
                "com_init_failed",
                format!("CoInitializeEx(MTA) failed: HRESULT 0x{:08X}", hr.0),
            ))
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

fn take_pwstr_free(value: PWSTR) -> String {
    if value.is_null() {
        return String::new();
    }
    let result = unsafe {
        value
            .to_string()
            .unwrap_or_else(|_| String::from_utf16_lossy(value.as_wide()))
    };
    unsafe { CoTaskMemFree(Some(value.0 as *const c_void)) };
    result
}

fn windows_err(error: windows::core::Error, context: &str) -> AppError {
    let info = map_hresult(error.code().0, context);
    AppError::new(info.code, info.message)
}

fn hresult_err(error: windows::core::Error, context: &str) -> CaptureErrorInfo {
    map_hresult(error.code().0, context)
}

#[derive(Debug, Clone)]
struct ProcessInfo {
    executable_path: String,
    process_created_at_ms: u64,
}

fn filetime_to_unix_ms(ft: FILETIME) -> u64 {
    let ticks = ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64;
    // 100 ns ticks since 1601-01-01 -> ms since Unix epoch.
    ticks
        .saturating_div(10_000)
        .saturating_sub(11_644_473_600_000)
}

fn file_name_from_path(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_string()
}

fn query_process_info(pid: u32) -> Result<ProcessInfo, windows::core::Error> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)?;
        struct HandleGuard(HANDLE);
        impl Drop for HandleGuard {
            fn drop(&mut self) {
                unsafe {
                    let _ = CloseHandle(self.0);
                }
            }
        }
        let _guard = HandleGuard(handle);
        let mut buffer = vec![0u16; 32_768];
        let mut len = buffer.len() as u32;
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        )?;
        let executable_path = String::from_utf16_lossy(&buffer[..len as usize]);

        let mut creation = FILETIME::default();
        let mut exit = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user)?;
        Ok(ProcessInfo {
            executable_path,
            process_created_at_ms: filetime_to_unix_ms(creation),
        })
    }
}

/// Check that a process still exists, is not signaled (exited), and has the
/// expected creation time (guards against PID reuse).
pub fn process_alive_with_identity(pid: u32, expected_created_at_ms: Option<u64>) -> bool {
    if pid == 0 {
        return false;
    }
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY, false, pid) else {
            return false;
        };
        let result = if WaitForSingleObject(handle, 0) == WAIT_OBJECT_0 {
            false
        } else if let Some(expected) = expected_created_at_ms {
            let mut creation = FILETIME::default();
            let mut exit = FILETIME::default();
            let mut kernel = FILETIME::default();
            let mut user = FILETIME::default();
            GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user).is_ok()
                && filetime_to_unix_ms(creation) == expected
        } else {
            true
        };
        let _ = CloseHandle(handle);
        result
    }
}

pub fn process_matches_source(source: &ApplicationSource) -> bool {
    if !process_alive_with_identity(source.process_id, source.process_created_at_ms) {
        return false;
    }
    match query_process_info(source.process_id) {
        Ok(info) => match source.executable_path.as_deref() {
            Some(expected) => info.executable_path.eq_ignore_ascii_case(expected),
            None => true,
        },
        Err(_) => source.executable_path.is_none(),
    }
}

fn source_from_process(
    pid: u32,
    active: bool,
    session_display_name: Option<String>,
) -> ApplicationSource {
    let current_pid = unsafe { GetCurrentProcessId() };
    let info = query_process_info(pid);
    let (process_name, executable_path, created) = match &info {
        Ok(info) => (
            file_name_from_path(&info.executable_path),
            Some(info.executable_path.clone()),
            Some(info.process_created_at_ms),
        ),
        Err(_) => (
            session_display_name
                .clone()
                .filter(|s| !s.starts_with('@'))
                .unwrap_or_else(|| format!("process-{pid}")),
            None,
            None,
        ),
    };
    let application_id =
        build_application_id(executable_path.as_deref(), &process_name, pid, created);
    let (capture_supported, capture_support_reason) = if pid == current_pid {
        (
            false,
            Some("Voxen cannot capture its own process audio.".to_string()),
        )
    } else if info.is_err() {
        (
            false,
            Some(
                "Process details could not be queried (protected or elevated process). Capture support was not verified."
                    .to_string(),
            ),
        )
    } else {
        (true, None)
    };
    let display_name = process_name
        .strip_suffix(".exe")
        .or_else(|| process_name.strip_suffix(".EXE"))
        .unwrap_or(&process_name)
        .to_string();
    ApplicationSource {
        application_id,
        process_id: pid,
        process_name,
        executable_path,
        process_created_at_ms: created,
        display_name: if display_name.is_empty() {
            format!("PID {pid}")
        } else {
            display_name
        },
        session_state: if active { "active" } else { "inactive" }.to_string(),
        is_audio_active: active,
        session_count: 0,
        capture_supported,
        capture_support_reason,
        capture_scope: CAPTURE_SCOPE.to_string(),
        session_display_name,
    }
}

struct AggregatedSession {
    active: bool,
    session_count: usize,
    display_name: Option<String>,
}

/// Enumerate applications that currently own render audio sessions on the
/// default playback endpoint. Runs COM on a short-lived MTA thread.
pub fn enumerate_sources() -> Result<CaptureSourcesResponse, AppError> {
    let handle = thread::Builder::new()
        .name("voxen-audio-enum".to_string())
        .spawn(enumerate_sources_on_thread)
        .map_err(|error| AppError::io("Failed to spawn audio enumeration thread", error))?;
    handle
        .join()
        .map_err(|_| AppError::internal("Audio enumeration thread panicked."))?
}

fn enumerate_sources_on_thread() -> Result<CaptureSourcesResponse, AppError> {
    let _com = ComGuard::init_mta()?;
    let mut notes = Vec::new();
    let enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
            .map_err(|e| windows_err(e, "Creating MMDeviceEnumerator"))?;
    let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }.map_err(|e| {
        windows_err(
            e,
            "Getting the default playback endpoint (make sure an output device is enabled)",
        )
    })?;
    let endpoint_id = take_pwstr_free(
        unsafe { device.GetId() }.map_err(|e| windows_err(e, "Reading playback endpoint id"))?,
    );
    let session_manager: IAudioSessionManager2 = unsafe { device.Activate(CLSCTX_ALL, None) }
        .map_err(|e| windows_err(e, "Activating IAudioSessionManager2 on default endpoint"))?;
    let session_enum = unsafe { session_manager.GetSessionEnumerator() }
        .map_err(|e| windows_err(e, "Enumerating audio sessions"))?;
    let count = unsafe { session_enum.GetCount() }
        .map_err(|e| windows_err(e, "Counting audio sessions"))?;

    let mut grouped: BTreeMap<u32, AggregatedSession> = BTreeMap::new();
    for index in 0..count {
        let control = match unsafe { session_enum.GetSession(index) } {
            Ok(session) => session,
            Err(error) => {
                notes.push(format!(
                    "A session could not be read (HRESULT 0x{:08X}).",
                    error.code().0
                ));
                continue;
            }
        };
        let Ok(control2) = control.cast::<IAudioSessionControl2>() else {
            continue;
        };
        if unsafe { control2.IsSystemSoundsSession() } == S_OK {
            continue;
        }
        let Ok(pid) = (unsafe { control2.GetProcessId() }) else {
            continue;
        };
        if pid == 0 {
            continue;
        }
        let state = unsafe { control.GetState() }.map(|s| s.0).unwrap_or(-1);
        if state == 2 {
            // Expired session.
            continue;
        }
        let active = state == AudioSessionStateActive.0;
        let display_name = take_pwstr_free(unsafe { control.GetDisplayName() }.unwrap_or_default());
        let entry = grouped.entry(pid).or_insert_with(|| AggregatedSession {
            active: false,
            session_count: 0,
            display_name: None,
        });
        entry.active |= active;
        entry.session_count += 1;
        if entry.display_name.is_none()
            && !display_name.is_empty()
            && !display_name.starts_with('@')
            && display_name != "Unknown"
        {
            entry.display_name = Some(display_name);
        }
    }

    let mut sources: Vec<ApplicationSource> = grouped
        .into_iter()
        .map(|(pid, aggregate)| {
            let mut source = source_from_process(pid, aggregate.active, aggregate.display_name);
            source.session_count = aggregate.session_count;
            source
        })
        .collect();
    sources.sort_by(|a, b| {
        b.is_audio_active
            .cmp(&a.is_audio_active)
            .then_with(|| {
                a.display_name
                    .to_ascii_lowercase()
                    .cmp(&b.display_name.to_ascii_lowercase())
            })
            .then_with(|| a.process_id.cmp(&b.process_id))
    });

    if sources.is_empty() {
        notes.push(
            "No application audio sessions are currently present. Start playback in an application, then refresh."
                .to_string(),
        );
    }

    Ok(CaptureSourcesResponse {
        sources,
        default_endpoint_id: if endpoint_id.is_empty() {
            None
        } else {
            Some(endpoint_id)
        },
        platform_supported: true,
        enumerated_at_ms: now_ms(),
        notes,
    })
}

struct ActivationSlot {
    result: Mutex<Option<(i32, usize)>>,
    ready: Condvar,
}

impl ActivationSlot {
    fn new() -> Self {
        Self {
            result: Mutex::new(None),
            ready: Condvar::new(),
        }
    }

    fn complete(&self, hr: i32, raw_interface: usize) {
        let mut guard = self.result.lock().unwrap_or_else(|e| e.into_inner());
        *guard = Some((hr, raw_interface));
        self.ready.notify_all();
    }

    fn wait(&self, timeout: Duration) -> Option<(i32, usize)> {
        let guard = self.result.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_some() {
            return *guard;
        }
        let (guard, _) = self
            .ready
            .wait_timeout(guard, timeout)
            .unwrap_or_else(|e| e.into_inner());
        *guard
    }
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct ActivationHandler {
    slot: Arc<ActivationSlot>,
}

impl IActivateAudioInterfaceCompletionHandler_Impl for ActivationHandler_Impl {
    fn ActivateCompleted(
        &self,
        activateoperation: windows::core::Ref<IActivateAudioInterfaceAsyncOperation>,
    ) -> windows::core::Result<()> {
        let mut hr = windows::core::HRESULT(0);
        let mut unknown: Option<windows::core::IUnknown> = None;
        let result = match activateoperation.as_ref() {
            Some(operation) => unsafe { operation.GetActivateResult(&mut hr, &mut unknown) },
            None => Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                0x8000_4003u32 as i32, // E_POINTER
            ))),
        };
        let (code, raw) = match result {
            Ok(()) if hr.is_ok() => {
                let raw = unknown
                    .and_then(|value| value.cast::<IAudioClient>().ok())
                    .map(|client| client.into_raw() as usize)
                    .unwrap_or(0);
                (hr.0, raw)
            }
            Ok(()) => (hr.0, 0),
            Err(error) => (error.code().0, 0),
        };
        self.slot.complete(code, raw);
        Ok(())
    }
}

#[allow(clippy::field_reassign_with_default)]
fn activate_process_loopback(pid: u32) -> Result<IAudioClient, CaptureErrorInfo> {
    let mut params = AUDIOCLIENT_ACTIVATION_PARAMS::default();
    params.ActivationType = AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK;
    params.Anonymous.ProcessLoopbackParams = AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
        TargetProcessId: pid,
        ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
    };
    let blob = BLOB {
        cbSize: std::mem::size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
        pBlobData: (&mut params as *mut AUDIOCLIENT_ACTIVATION_PARAMS).cast::<u8>(),
    };
    let mut inner = PROPVARIANT_0_0::default();
    inner.vt = VT_BLOB;
    inner.Anonymous.blob = blob;
    let mut prop = PROPVARIANT::default();
    prop.Anonymous.Anonymous = ManuallyDrop::new(inner);
    // `PROPVARIANT::drop` calls PropVariantClear, which would free pBlobData.
    // That pointer references the stack-allocated activation params, so the
    // PROPVARIANT must never be cleared.
    let prop = ManuallyDrop::new(prop);

    let slot = Arc::new(ActivationSlot::new());
    let handler: IActivateAudioInterfaceCompletionHandler =
        windows::core::ComObject::new(ActivationHandler {
            slot: Arc::clone(&slot),
        })
        .into_interface();

    let started = Instant::now();
    let operation = unsafe {
        ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&*prop),
            &handler,
        )
    }
    .map_err(|error| hresult_err(error, "Activating process-loopback audio client"))?;

    let outcome = slot.wait(ACTIVATION_TIMEOUT).ok_or_else(|| {
        CaptureErrorInfo::new(
            "activation_timeout",
            format!(
                "Windows did not complete process-loopback activation within {} ms.",
                ACTIVATION_TIMEOUT.as_millis()
            ),
            Some("Make sure the selected application is still running, then retry."),
            false,
        )
    })?;
    drop(operation);
    let (hr, raw) = outcome;
    if hr != 0 {
        return Err(map_hresult(hr, "Activating process-loopback audio client"));
    }
    if raw == 0 {
        return Err(CaptureErrorInfo::new(
            "audio_activation_failed",
            format!(
                "Windows reported success but returned no IAudioClient after {} ms of activation.",
                started.elapsed().as_millis()
            ),
            Some("Retry capture; if it persists, re-select the application."),
            false,
        ));
    }
    Ok(unsafe { IAudioClient::from_raw(raw as *mut c_void) })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MixFormatDescription {
    pub format: Option<AudioFormat>,
    pub description: String,
}

fn describe_mix_format(pointer: *const WAVEFORMATEX) -> Option<MixFormatDescription> {
    if pointer.is_null() {
        return None;
    }
    // SAFETY: the pointer comes from IAudioClient::GetMixFormat and is valid until freed.
    let base = unsafe { std::ptr::read_unaligned(pointer) };
    let tag = base.wFormatTag;
    let bits = base.wBitsPerSample;
    let channels = base.nChannels;
    let rate = base.nSamplesPerSec;
    // For WAVE_FORMAT_EXTENSIBLE the real format is the SubFormat GUID at
    // byte offset 24 (WAVEFORMATEX is 18 bytes + 2 sample bytes + 4 mask bytes).
    let effective_tag: u32 = if tag == 0xFFFE && base.cbSize >= 22 {
        let subformat = unsafe {
            std::ptr::read_unaligned(pointer.cast::<u8>().add(24).cast::<windows::core::GUID>())
        };
        if subformat.data1 == 1 {
            1
        } else if subformat.data1 == 3 {
            3
        } else {
            0
        }
    } else {
        tag as u32
    };
    let (format, tag_label) = if effective_tag == 1 && bits == 16 {
        (
            Some(AudioFormat::new(rate, channels, SampleFormat::Pcm16)),
            if tag == 0xFFFE {
                "WAVE_FORMAT_EXTENSIBLE PCM".to_string()
            } else {
                "PCM".to_string()
            },
        )
    } else if effective_tag == 3 && bits == 32 {
        (
            Some(AudioFormat::new(rate, channels, SampleFormat::Float32)),
            if tag == 0xFFFE {
                "WAVE_FORMAT_EXTENSIBLE IEEE float".to_string()
            } else {
                "IEEE float".to_string()
            },
        )
    } else if tag == 0xFFFE {
        (None, "WAVE_FORMAT_EXTENSIBLE".to_string())
    } else {
        (None, format!("format tag 0x{tag:04X}"))
    };
    let description = format!("{} Hz, {} ch, {} bit, {}", rate, channels, bits, tag_label);
    Some(MixFormatDescription {
        format,
        description,
    })
}

fn default_render_mix_format_inner() -> Result<MixFormatDescription, windows::core::Error> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let pointer = client.GetMixFormat()?;
        let description = describe_mix_format(pointer);
        CoTaskMemFree(Some(pointer as *const c_void));
        description.ok_or_else(|| {
            windows::core::Error::from_hresult(windows::core::HRESULT(0x8000_4005u32 as i32))
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureSetupInfo {
    pub requested_format: AudioFormat,
    pub system_mix_format: Option<AudioFormat>,
    pub system_mix_format_note: Option<String>,
    pub endpoint_id: Option<String>,
    pub activation_ms: u64,
    pub audio_buffer_frames: u32,
    pub event_driven: bool,
}

#[derive(Debug, Clone)]
pub struct CaptureThreadOutcome {
    pub total_frames_captured: u64,
    pub packets_pushed: u64,
    pub stop_requested: bool,
    pub error: Option<CaptureErrorInfo>,
    pub setup: Option<CaptureSetupInfo>,
    pub endpoint_id: Option<String>,
    pub device_notification: Option<DeviceNotificationSummary>,
}

pub(crate) fn default_render_endpoint_id_inner() -> Result<String, windows::core::Error> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let id = take_pwstr_free(device.GetId()?);
        Ok(id)
    }
}

fn pid_has_audio_session_inner(pid: u32) -> Result<bool, windows::core::Error> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
        let sessions = manager.GetSessionEnumerator()?;
        let count = sessions.GetCount()?;
        for index in 0..count {
            let Ok(control) = sessions.GetSession(index) else {
                continue;
            };
            let Ok(control2) = control.cast::<IAudioSessionControl2>() else {
                continue;
            };
            if control2.IsSystemSoundsSession() == S_OK {
                continue;
            }
            let Ok(session_pid) = control2.GetProcessId() else {
                continue;
            };
            if session_pid != pid {
                continue;
            }
            let state = control.GetState().map(|s| s.0).unwrap_or(-1);
            if state != 2 {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

pub struct LoopbackCaptureHandle {
    pub stop: Arc<AtomicBool>,
    pub setup_rx: mpsc::Receiver<Result<CaptureSetupInfo, CaptureErrorInfo>>,
    pub outcome_rx: mpsc::Receiver<CaptureThreadOutcome>,
    pub device_rx: mpsc::Receiver<DeviceNotificationSummary>,
    pub thread: JoinHandle<()>,
}

/// Start process-tree loopback capture on a dedicated thread. The capture
/// thread only reads WASAPI packets and pushes them into the bounded ring; it
/// never waits for resampling, VAD or ASR inference.
#[cfg(test)]
pub fn spawn_process_loopback_capture(
    source: ApplicationSource,
    producer: AudioRingProducer,
) -> Result<LoopbackCaptureHandle, AppError> {
    spawn_capture(
        LiveSource::Application(source),
        producer,
        Arc::new(AtomicBool::new(false)),
    )
}

pub fn spawn_capture(
    source: LiveSource,
    producer: AudioRingProducer,
    session_stop: Arc<AtomicBool>,
) -> Result<LoopbackCaptureHandle, AppError> {
    if matches!(source, LiveSource::Microphone(_)) {
        crate::edition::require_microphone()?;
    }
    let stop = Arc::new(AtomicBool::new(false));
    let thread_stop = Arc::clone(&stop);
    let (setup_tx, setup_rx) = mpsc::channel();
    let (outcome_tx, outcome_rx) = mpsc::channel();
    let (device_tx, device_rx) = mpsc::channel();
    let thread = thread::Builder::new()
        .name("voxen-capture".to_string())
        .spawn(move || {
            let outcome = match source {
                LiveSource::Application(source) => {
                    run_capture_thread(&source, &producer, thread_stop, &setup_tx, &device_tx)
                }
                LiveSource::Microphone(mic) => {
                    mic::live(&mic, &producer, &thread_stop, &session_stop, &setup_tx)
                }
            };
            producer.close();
            let _ = outcome_tx.send(outcome);
        })
        .map_err(|error| AppError::io("Failed to spawn capture thread", error))?;
    Ok(LoopbackCaptureHandle {
        stop,
        setup_rx,
        outcome_rx,
        device_rx,
        thread,
    })
}

fn run_capture_thread(
    source: &ApplicationSource,
    producer: &AudioRingProducer,
    stop: Arc<AtomicBool>,
    setup_tx: &mpsc::Sender<Result<CaptureSetupInfo, CaptureErrorInfo>>,
    device_tx: &mpsc::Sender<DeviceNotificationSummary>,
) -> CaptureThreadOutcome {
    let mut outcome = CaptureThreadOutcome {
        total_frames_captured: 0,
        packets_pushed: 0,
        stop_requested: false,
        error: None,
        setup: None,
        endpoint_id: None,
        device_notification: None,
    };
    let com = match ComGuard::init_mta() {
        Ok(guard) => guard,
        Err(error) => {
            let info = CaptureErrorInfo::new(
                "com_init_failed",
                error.message,
                Some("Restart Voxen and retry."),
                false,
            );
            let _ = setup_tx.send(Err(info.clone()));
            outcome.error = Some(info);
            return outcome;
        }
    };

    match run_capture_inner(source, producer, &stop, setup_tx, device_tx, &mut outcome) {
        Ok(()) => {}
        Err(info) => {
            if outcome.error.is_none() {
                outcome.error = Some(info.clone());
            }
            let _ = setup_tx.send(Err(info));
        }
    }
    outcome.stop_requested = stop.load(Ordering::SeqCst);
    drop(com);
    outcome
}

fn run_capture_inner(
    source: &ApplicationSource,
    producer: &AudioRingProducer,
    stop: &Arc<AtomicBool>,
    setup_tx: &mpsc::Sender<Result<CaptureSetupInfo, CaptureErrorInfo>>,
    device_tx: &mpsc::Sender<DeviceNotificationSummary>,
    outcome: &mut CaptureThreadOutcome,
) -> Result<(), CaptureErrorInfo> {
    if !process_matches_source(source) {
        return Err(CaptureErrorInfo::new(
            "target_process_exited",
            format!(
                "The selected application {} (PID {}) is no longer running or was replaced by another process.",
                source.display_name, source.process_id
            ),
            Some("Refresh the application list, select the running application, and start capture again."),
            false,
        ));
    }

    let activation_started = Instant::now();
    let client = activate_process_loopback(source.process_id)?;
    let activation_ms = activation_started.elapsed().as_millis() as u64;

    let mix_description = match unsafe { client.GetMixFormat() } {
        Ok(ptr) => {
            let parsed = describe_mix_format(ptr);
            unsafe { CoTaskMemFree(Some(ptr as *const c_void)) };
            parsed
        }
        Err(error) => {
            let process_note = if error.code().0 == 0x8000_4001u32 as i32 {
                "Process-loopback client does not expose GetMixFormat (E_NOTIMPL)".to_string()
            } else {
                format!(
                    "Process-loopback GetMixFormat failed (HRESULT 0x{:08X})",
                    error.code().0
                )
            };
            match default_render_mix_format_inner() {
                Ok(device_format) => Some(MixFormatDescription {
                    format: device_format.format,
                    description: format!(
                        "{process_note}; default endpoint mix format: {}. Capture requests 48 kHz stereo PCM16 with Windows AUTOCONVERTPCM.",
                        device_format.description
                    ),
                }),
                Err(device_error) => Some(MixFormatDescription {
                    format: None,
                    description: format!(
                        "{process_note}; default endpoint mix format unavailable (HRESULT 0x{:08X}). Capture requests 48 kHz stereo PCM16 with Windows AUTOCONVERTPCM.",
                        device_error.code().0
                    ),
                }),
            }
        }
    };

    let request = WAVEFORMATEX {
        wFormatTag: 1, // WAVE_FORMAT_PCM
        nChannels: CAPTURE_CHANNELS,
        nSamplesPerSec: CAPTURE_SAMPLE_RATE,
        nAvgBytesPerSec: CAPTURE_SAMPLE_RATE * CAPTURE_FRAME_BYTES as u32,
        nBlockAlign: CAPTURE_FRAME_BYTES as u16,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    let flags = AUDCLNT_STREAMFLAGS_LOOPBACK
        | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
        | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
        | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    unsafe {
        client
            .Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 0, 0, &request, None)
            .map_err(|error| {
                hresult_err(
                    error,
                    "Initializing shared process-loopback capture (48 kHz stereo PCM16)",
                )
            })?;
    }
    let buffer_frames = unsafe { client.GetBufferSize() }
        .map_err(|e| hresult_err(e, "Reading process-loopback capture buffer size"))?;
    let capture: IAudioCaptureClient = unsafe { client.GetService() }.map_err(|e| {
        hresult_err(
            e,
            "Getting IAudioCaptureClient from process-loopback client",
        )
    })?;
    let event = unsafe { CreateEventW(None, false, false, PCWSTR::null()) }
        .map_err(|e| hresult_err(e, "Creating capture wake-up event"))?;
    struct EventGuard(HANDLE);
    impl Drop for EventGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
    let _event_guard = EventGuard(event);
    unsafe { client.SetEventHandle(event) }
        .map_err(|e| hresult_err(e, "Binding capture event handle"))?;
    unsafe { client.Start() }.map_err(|e| hresult_err(e, "Starting process-loopback capture"))?;

    let initial_endpoint_id = default_render_endpoint_id_inner().ok();
    let mut current_endpoint_id = initial_endpoint_id.clone();
    outcome.endpoint_id = initial_endpoint_id.clone();
    let (device_registration, device_rx) = match register_device_notifications() {
        Ok((registration, receiver)) => (Some(registration), Some(receiver)),
        Err(error) => {
            eprintln!(
                "[voxen] IMMNotificationClient registration failed; using polling fallback: {error}"
            );
            (None, None)
        }
    };
    let notification_mode = if device_rx.is_some() {
        "imm_notification"
    } else {
        "polling_fallback"
    };

    let setup = CaptureSetupInfo {
        requested_format: capture_format(),
        system_mix_format: mix_description.as_ref().and_then(|m| m.format),
        system_mix_format_note: mix_description.as_ref().map(|m| m.description.clone()),
        endpoint_id: initial_endpoint_id.clone(),
        activation_ms,
        audio_buffer_frames: buffer_frames,
        event_driven: true,
    };
    outcome.setup = Some(setup.clone());
    if setup_tx.send(Ok(setup)).is_err() {
        let _ = unsafe { client.Stop() };
        return Ok(());
    }

    let mut total_frames: u64 = 0;
    let mut sequence: u64 = 0;
    let mut packets: u64 = 0;
    let mut capture_error: Option<CaptureErrorInfo> = None;
    let mut last_process_check = Instant::now() - Duration::from_secs(1);
    let mut last_health_check = Instant::now();
    let mut consecutive_missing_sessions = 0u32;
    // (probe start instant, notified endpoint id, notification timestamp ms)
    let mut pending_probe: Option<(Instant, String, u64)> = None;
    let mut packets_since_notice: u64 = 0;

    'capture: loop {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let now = Instant::now();

        // Native notifications are coalesced here; callbacks only enqueue events.
        if let Some(receiver) = device_rx.as_ref() {
            while let Ok(event) = receiver.try_recv() {
                if !notification_relevant(&event, current_endpoint_id.as_deref()) {
                    continue;
                }
                if pending_probe.is_none() {
                    pending_probe = Some((now, event.device_id.clone(), event.at_ms));
                    packets_since_notice = 0;
                } else if !event.device_id.is_empty() {
                    if let Some(probe) = pending_probe.as_mut() {
                        probe.1 = event.device_id.clone();
                    }
                }
            }
        }

        // A pending device notification has a short grace window. Capture
        // continues if packets keep arriving (Process Loopback stayed valid);
        // otherwise it is rebuilt.
        if let Some((started, new_id, at_ms)) = pending_probe.clone() {
            match probe_decision(packets_since_notice, started.elapsed().as_millis() as u64) {
                ProbeDecision::Wait => {}
                ProbeDecision::ContinueCapturing => {
                    let previous_endpoint_id = current_endpoint_id.clone();
                    current_endpoint_id = if new_id.is_empty() {
                        default_render_endpoint_id_inner().ok()
                    } else {
                        Some(new_id)
                    };
                    outcome.endpoint_id = current_endpoint_id.clone();
                    let summary = DeviceNotificationSummary {
                        last_kind: "default_render_changed".to_string(),
                        previous_endpoint_id,
                        new_endpoint_id: current_endpoint_id.clone(),
                        notification_at_ms: Some(at_ms),
                        capture_continued: true,
                        notification_mode: notification_mode.to_string(),
                    };
                    let _ = device_tx.send(summary.clone());
                    outcome.device_notification = Some(summary);
                    pending_probe = None;
                    packets_since_notice = 0;
                }
                ProbeDecision::RebuildCapture => {
                    outcome.device_notification = Some(DeviceNotificationSummary {
                        last_kind: "default_render_changed".to_string(),
                        previous_endpoint_id: current_endpoint_id.clone(),
                        new_endpoint_id: if new_id.is_empty() {
                            None
                        } else {
                            Some(new_id)
                        },
                        notification_at_ms: Some(at_ms),
                        capture_continued: false,
                        notification_mode: notification_mode.to_string(),
                    });
                    capture_error = Some(CaptureErrorInfo::new(
                        "device_changed",
                        "The audio output device changed and the Process Loopback client stopped delivering audio. Voxen will reconnect to the selected application.",
                        Some("Keep the application running; Voxen reconnects automatically."),
                        true,
                    ));
                    break;
                }
            }
        }

        if now.duration_since(last_process_check) >= Duration::from_millis(250) {
            last_process_check = now;
            if !process_matches_source(source) {
                capture_error = Some(CaptureErrorInfo::new(
                    "target_process_exited",
                    format!(
                        "The selected application {} (PID {}) exited or was replaced by another process, so capture stopped. Voxen did not switch to another source.",
                        source.display_name, source.process_id
                    ),
                    Some("Start the application again, refresh the source list, and confirm the source."),
                    false,
                ));
                break;
            }
        }
        if now.duration_since(last_health_check) >= Duration::from_secs(2) {
            last_health_check = now;
            // Safety poll: also serves as the documented fallback when native
            // notification registration is unavailable.
            if let Ok(current_id) = default_render_endpoint_id_inner() {
                if !current_id.is_empty()
                    && Some(current_id.as_str()) != current_endpoint_id.as_deref()
                    && pending_probe.is_none()
                {
                    pending_probe = Some((Instant::now(), current_id, now_ms()));
                    packets_since_notice = 0;
                }
            }
            match pid_has_audio_session_inner(source.process_id) {
                Ok(false) => {
                    consecutive_missing_sessions += 1;
                    if consecutive_missing_sessions >= 2 {
                        capture_error = Some(CaptureErrorInfo::new(
                            "application_session_missing",
                            format!(
                                "{} (PID {}) no longer has an audio session on the playback endpoint. Voxen will try to reconnect to the same application.",
                                source.display_name, source.process_id
                            ),
                            Some("Keep playback active in the application; Voxen reconnects automatically to the same process."),
                            true,
                        ));
                        break;
                    }
                }
                Ok(true) => consecutive_missing_sessions = 0,
                Err(_) => {}
            }
        }
        let wait = unsafe { WaitForSingleObject(event, 100) };
        if wait == WAIT_TIMEOUT {
            continue;
        }
        if wait != WAIT_OBJECT_0 {
            capture_error = Some(CaptureErrorInfo::new(
                "wait_failed",
                format!(
                    "Waiting for the audio capture event failed (WAIT result 0x{:08X}).",
                    wait.0
                ),
                Some("Stop capture and retry."),
                false,
            ));
            break;
        }

        loop {
            let next = match unsafe { capture.GetNextPacketSize() } {
                Ok(frames) => frames,
                Err(error) => {
                    capture_error =
                        Some(hresult_err(error, "Reading process-loopback packet size"));
                    break 'capture;
                }
            };
            if next == 0 {
                break;
            }
            let mut data: *mut u8 = std::ptr::null_mut();
            let mut frames: u32 = 0;
            let mut flags: u32 = 0;
            let mut device_pos: u64 = 0;
            let mut qpc_pos: u64 = 0;
            if let Err(error) = unsafe {
                capture.GetBuffer(
                    &mut data,
                    &mut frames,
                    &mut flags,
                    Some(&mut device_pos),
                    Some(&mut qpc_pos),
                )
            } {
                capture_error = Some(hresult_err(error, "Reading process-loopback packet"));
                break 'capture;
            }
            let _ = (device_pos, qpc_pos);
            let byte_len = frames as usize * CAPTURE_FRAME_BYTES;
            let silent = (flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0;
            let discontinuity = (flags & AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0 as u32) != 0;
            let bytes = if silent || data.is_null() {
                vec![0u8; byte_len]
            } else {
                unsafe { slice::from_raw_parts(data, byte_len).to_vec() }
            };
            if let Err(error) = unsafe { capture.ReleaseBuffer(frames) } {
                capture_error = Some(hresult_err(error, "Releasing process-loopback packet"));
                break 'capture;
            }
            if frames > 0 {
                sequence += 1;
                packets += 1;
                if pending_probe.is_some() {
                    packets_since_notice += 1;
                }
                let packet = RawAudioPacket {
                    sequence,
                    start_frame: total_frames,
                    frames,
                    received_at_ms: now_ms(),
                    data: bytes,
                    silent,
                    discontinuity,
                };
                producer.try_push(packet);
                total_frames += frames as u64;
            }
        }
    }
    drop(device_registration);
    if outcome.device_notification.is_none()
        && capture_error
            .as_ref()
            .is_some_and(|error| error.code == "device_changed")
    {
        let (kind, new_id, at_ms) = pending_probe
            .as_ref()
            .map(|(_, id, at)| {
                (
                    "default_render_changed".to_string(),
                    if id.is_empty() {
                        None
                    } else {
                        Some(id.clone())
                    },
                    Some(*at),
                )
            })
            .unwrap_or_else(|| {
                (
                    "default_render_changed".to_string(),
                    default_render_endpoint_id_inner().ok(),
                    Some(now_ms()),
                )
            });
        outcome.device_notification = Some(DeviceNotificationSummary {
            last_kind: kind,
            previous_endpoint_id: current_endpoint_id.clone(),
            new_endpoint_id: new_id,
            notification_at_ms: at_ms,
            capture_continued: false,
            notification_mode: notification_mode.to_string(),
        });
    }

    let _ = unsafe { client.Stop() };
    outcome.total_frames_captured = total_frames;
    outcome.packets_pushed = packets;
    outcome.error = capture_error.clone();
    if let Some(error) = capture_error {
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filetime_epoch_conversion_is_sane() {
        // 1970-01-01T00:00:00Z in FILETIME ticks.
        let unix_epoch_ft = FILETIME {
            dwLowDateTime: 0xD53E_8000,
            dwHighDateTime: 0x019D_B1DE,
        };
        assert_eq!(filetime_to_unix_ms(unix_epoch_ft), 0);
    }

    #[test]
    fn filename_helper_handles_windows_paths() {
        assert_eq!(
            file_name_from_path("C:\\Program Files\\App\\app.exe"),
            "app.exe"
        );
        assert_eq!(file_name_from_path("app.exe"), "app.exe");
    }

    #[test]
    #[ignore = "requires an active playback application on the default Windows audio endpoint"]
    fn real_process_loopback_capture_receives_audio() {
        let response = enumerate_sources().expect("enumerate");
        let source = response
            .sources
            .iter()
            .find(|s| s.is_audio_active && s.capture_supported)
            .cloned()
            .expect("no active capturable source; start playback first");
        eprintln!(
            "capturing source {} pid={} path={:?}",
            source.display_name, source.process_id, source.executable_path
        );
        let (producer, consumer) = crate::audio::ring::bounded_audio_ring(48_000, 30);
        let handle = spawn_process_loopback_capture(source.clone(), producer).expect("spawn");
        let setup = handle
            .setup_rx
            .recv_timeout(Duration::from_secs(8))
            .expect("setup timeout")
            .expect("setup failed");
        eprintln!("SETUP: {setup:?}");
        assert_eq!(setup.requested_format, capture_format());
        let deadline = Instant::now() + Duration::from_millis(2500);
        let mut frames = 0u64;
        let mut packets = 0u64;
        let mut silent_packets = 0u64;
        let mut nonzero_bytes = 0usize;
        let mut max_abs = 0i16;
        while Instant::now() < deadline {
            match consumer.pop_timeout(Duration::from_millis(100)) {
                crate::audio::ring::PopResult::Packet(packet) => {
                    frames += packet.frames as u64;
                    packets += 1;
                    if packet.silent {
                        silent_packets += 1;
                    }
                    for bytes in packet.data.as_chunks::<2>().0 {
                        let sample = i16::from_le_bytes(*bytes);
                        if sample != 0 {
                            nonzero_bytes += 1;
                            max_abs = max_abs.max(sample.saturating_abs());
                        }
                    }
                }
                crate::audio::ring::PopResult::Timeout => continue,
                crate::audio::ring::PopResult::Closed => break,
            }
        }
        handle.stop.store(true, Ordering::SeqCst);
        let outcome = handle
            .outcome_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("outcome timeout");
        let _ = handle.thread.join();
        eprintln!(
            "OUTCOME: frames={frames} packets={packets} silent_packets={silent_packets} nonzero={nonzero_bytes} max_abs={max_abs} outcome_frames={} packets_pushed={} stop_requested={} error={:?}",
            outcome.total_frames_captured, outcome.packets_pushed, outcome.stop_requested, outcome.error
        );
        assert!(packets > 0, "no capture packets received");
        assert!(
            frames > 48_000,
            "expected more than one second of captured audio"
        );
        assert!(
            outcome.error.is_none(),
            "capture error: {:?}",
            outcome.error
        );
        assert!(outcome.stop_requested);
        assert!(nonzero_bytes > 1000, "captured audio was silent");
        assert!(max_abs > 1000, "captured audio too quiet");
    }

    #[test]
    #[ignore = "requires an interactive Windows audio endpoint"]
    fn real_enumerate_audio_sessions() {
        let response = enumerate_sources().expect("enumerate");
        eprintln!(
            "endpoint={:?} sources={} notes={:?}",
            response.default_endpoint_id,
            response.sources.len(),
            response.notes
        );
        for source in &response.sources {
            eprintln!(
                "  {} pid={} name={} active={} sessions={} supported={} reason={:?} path={:?}",
                source.application_id,
                source.process_id,
                source.process_name,
                source.is_audio_active,
                source.session_count,
                source.capture_supported,
                source.capture_support_reason,
                source.executable_path
            );
        }
        assert!(response.platform_supported);
        assert!(response.default_endpoint_id.is_some());
    }

    #[test]
    #[ignore = "exercises Windows process-loopback capture thread validation error path"]
    fn real_process_loopback_rejects_missing_target_process() {
        let source = ApplicationSource {
            application_id: "c:\\missing.exe|4294967040|1".to_string(),
            process_id: 0xFFFF_FF00,
            process_name: "missing.exe".to_string(),
            executable_path: Some("C:\\missing.exe".to_string()),
            process_created_at_ms: Some(1),
            display_name: "missing".to_string(),
            session_state: "active".to_string(),
            is_audio_active: true,
            session_count: 1,
            capture_supported: true,
            capture_support_reason: None,
            capture_scope: CAPTURE_SCOPE.to_string(),
            session_display_name: None,
        };
        let (producer, _consumer) = crate::audio::ring::bounded_audio_ring(48_000, 1);
        let handle = spawn_process_loopback_capture(source, producer).expect("spawn");
        let error = handle
            .setup_rx
            .recv_timeout(Duration::from_secs(4))
            .expect("setup response")
            .expect_err("missing target must fail before activation");
        eprintln!("capture thread setup error: {error:?}");
        assert_eq!(error.code, "target_process_exited");
        assert!(error.notify_user);
        let outcome = handle
            .outcome_rx
            .recv_timeout(Duration::from_secs(4))
            .expect("outcome");
        assert!(outcome.error.is_some());
        let _ = handle.thread.join();
    }

    #[test]
    fn device_notification_relevance_and_probe_decisions_are_conservative() {
        let default_changed = DeviceNotificationEvent {
            kind: "default_render_changed",
            device_id: "new-endpoint".to_string(),
            state: None,
            at_ms: 1,
        };
        assert!(notification_relevant(
            &default_changed,
            Some("old-endpoint")
        ));
        assert!(!notification_relevant(
            &default_changed,
            Some("new-endpoint")
        ));
        // Unknown previous endpoint: conservatively treat a default change as relevant.
        assert!(notification_relevant(&default_changed, None));

        let removed = DeviceNotificationEvent {
            kind: "device_removed",
            device_id: "old-endpoint".to_string(),
            state: None,
            at_ms: 2,
        };
        assert!(notification_relevant(&removed, Some("old-endpoint")));
        assert!(!notification_relevant(&removed, Some("other-endpoint")));

        let inactive = DeviceNotificationEvent {
            kind: "device_state_changed",
            device_id: "old-endpoint".to_string(),
            state: Some(8), // UNPLUGGED
            at_ms: 3,
        };
        assert!(notification_relevant(&inactive, Some("old-endpoint")));
        let active = DeviceNotificationEvent {
            state: Some(1), // ACTIVE
            ..inactive.clone()
        };
        assert!(!notification_relevant(&active, Some("old-endpoint")));

        // Only rebuild after the grace window and only when no packets arrived.
        assert_eq!(probe_decision(0, 100), ProbeDecision::Wait);
        assert_eq!(probe_decision(3, 799), ProbeDecision::Wait);
        assert_eq!(probe_decision(0, 800), ProbeDecision::RebuildCapture);
        assert_eq!(probe_decision(1, 800), ProbeDecision::ContinueCapturing);
        assert_eq!(probe_decision(50, 5_000), ProbeDecision::ContinueCapturing);
    }
}
