//! WASAPI capture endpoints only. Never resolve a default endpoint after selection.
use super::*;
use crate::audio::capture::Microphone;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::{
    eCapture, IMMDevice, DEVICE_STATEMASK_ALL, DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::{
    StructuredStorage::{PropVariantClear, PropVariantToStringAlloc},
    STGM_READ,
};

fn name(device: &IMMDevice) -> windows::core::Result<String> {
    unsafe {
        let mut value = device
            .OpenPropertyStore(STGM_READ)?
            .GetValue(&PKEY_Device_FriendlyName)?;
        let text = PropVariantToStringAlloc(&value);
        let _ = PropVariantClear(&mut value);
        Ok(take_pwstr_free(text?))
    }
}

fn devices() -> windows::core::Result<Vec<(Microphone, IMMDevice)>> {
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let default = e
            .GetDefaultAudioEndpoint(eCapture, eConsole)
            .and_then(|d| d.GetId())
            .ok()
            .map(take_pwstr_free);
        let list = e.EnumAudioEndpoints(eCapture, DEVICE_STATE(DEVICE_STATEMASK_ALL))?;
        let mut devices = Vec::new();
        for i in 0..list.GetCount()? {
            let Ok(device) = list.Item(i) else { continue };
            let Ok(raw) = device.GetId() else { continue };
            let id = take_pwstr_free(raw);
            let available = device.GetState().is_ok_and(|s| s == DEVICE_STATE_ACTIVE);
            let label = name(&device).unwrap_or_else(|_| format!("Input {}", i + 1));
            devices.push((
                Microphone {
                    is_default: default.as_ref() == Some(&id),
                    id,
                    name: label,
                    available,
                },
                device,
            ));
        }
        Ok(devices)
    }
}

pub fn list() -> Result<Vec<Microphone>, AppError> {
    crate::edition::require_microphone()?;
    let _com = ComGuard::init_mta()?;
    devices()
        .map(|v| v.into_iter().map(|(m, _)| m).collect())
        .map_err(|e| windows_err(e, "Listing microphone inputs"))
}

fn failure(code: u32) -> CaptureErrorInfo {
    let (key,message)=match code{
        0x80070005 | 0x800704EC => ("mic_denied","Allow desktop apps to access the microphone in Windows Privacy settings, then retry."),
        0x8889000A | 0x8889000E => ("mic_busy","Close apps holding exclusive access to this microphone and retry."),
        0x88890008 => ("mic_format","Select a supported shared audio format in Windows Sound settings."),
        _ => ("mic_unavailable","Check the microphone connection and Windows Sound settings, refresh inputs and select it again."),
    };
    CaptureErrorInfo::new(
        key,
        format!("{message} (0x{code:08X})"),
        Some(message),
        false,
    )
}
fn audio_error(error: windows::core::Error) -> CaptureErrorInfo {
    failure(error.code().0 as u32)
}

struct Stream(IAudioClient);
impl Drop for Stream {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.Stop();
        }
    }
}

// Test mode supplies a peak-only callback. Live mode pushes bounded packets to the existing processor.
pub fn run(
    mic: &Microphone,
    stopped: impl Fn() -> bool,
    setup: impl FnOnce(CaptureSetupInfo),
    mut packet: impl FnMut(RawAudioPacket),
    limit: Option<Duration>,
) -> Result<(), CaptureErrorInfo> {
    if stopped() {
        return Ok(());
    }
    let start = Instant::now();
    let _com = ComGuard::init_mta().map_err(|_| failure(0x80004005))?;
    let (_, device) = devices()
        .map_err(audio_error)?
        .into_iter()
        .find(|(m, _)| m.id == mic.id && m.available)
        .ok_or_else(|| failure(0x88890004))?;
    if stopped() {
        return Ok(());
    }
    let client: IAudioClient = unsafe { device.Activate(CLSCTX_ALL, None) }.map_err(audio_error)?;
    let mix = unsafe {
        let ptr = client.GetMixFormat().map_err(audio_error)?;
        let description = describe_mix_format(ptr);
        CoTaskMemFree(Some(ptr.cast()));
        description
    };
    // Audio Engine converts the device mix format; the processor receives its usual 48 kHz stereo PCM16.
    let request = WAVEFORMATEX {
        wFormatTag: 1,
        nChannels: CAPTURE_CHANNELS,
        nSamplesPerSec: CAPTURE_SAMPLE_RATE,
        nAvgBytesPerSec: CAPTURE_SAMPLE_RATE * CAPTURE_FRAME_BYTES as u32,
        nBlockAlign: CAPTURE_FRAME_BYTES as u16,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    let flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    unsafe {
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            flags,
            1_000_000,
            0,
            &request,
            None,
        )
    }
    .map_err(audio_error)?;
    let frames = unsafe { client.GetBufferSize() }.map_err(audio_error)?;
    let capture: IAudioCaptureClient = unsafe { client.GetService() }.map_err(audio_error)?;
    if stopped() {
        return Ok(());
    }
    unsafe { client.Start() }.map_err(audio_error)?;
    let _stream = Stream(client);
    setup(CaptureSetupInfo {
        requested_format: capture_format(),
        system_mix_format: mix.as_ref().and_then(|m| m.format),
        system_mix_format_note: mix.map(|m| m.description),
        endpoint_id: Some(mic.id.clone()),
        activation_ms: start.elapsed().as_millis() as u64,
        audio_buffer_frames: frames,
        event_driven: false,
    });
    let began = Instant::now();
    let mut last = began;
    let (mut sequence, mut start_frame) = (0, 0);
    while !stopped() && limit.is_none_or(|d| began.elapsed() < d) {
        if unsafe { capture.GetNextPacketSize() }.map_err(audio_error)? == 0 {
            if last.elapsed() > Duration::from_secs(3) {
                return Err(failure(0x88890004));
            }
            thread::sleep(Duration::from_millis(5));
            continue;
        }
        let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
        unsafe { capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None) }
            .map_err(audio_error)?;
        let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null();
        let len = frames as usize * CAPTURE_FRAME_BYTES;
        let bytes = if silent {
            vec![0; len]
        } else {
            unsafe { slice::from_raw_parts(data, len) }.to_vec()
        };
        unsafe { capture.ReleaseBuffer(frames) }.map_err(audio_error)?;
        if frames == 0 {
            continue;
        }
        last = Instant::now();
        sequence += 1;
        packet(RawAudioPacket {
            sequence,
            start_frame,
            frames,
            received_at_ms: now_ms(),
            data: bytes,
            silent,
            discontinuity: flags & AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0 as u32 != 0,
        });
        start_frame += frames as u64;
    }
    Ok(())
}

pub(super) fn live(
    mic: &Microphone,
    producer: &AudioRingProducer,
    stop: &AtomicBool,
    session_stop: &AtomicBool,
    tx: &mpsc::Sender<Result<CaptureSetupInfo, CaptureErrorInfo>>,
) -> CaptureThreadOutcome {
    let mut setup = None;
    let (mut frames, mut packets) = (0, 0);
    let result = run(
        mic,
        || stop.load(Ordering::Acquire) || session_stop.load(Ordering::Acquire),
        |info| {
            setup = Some(info.clone());
            let _ = tx.send(Ok(info));
        },
        |p| {
            frames += p.frames as u64;
            packets += 1;
            producer.try_push(p);
        },
        None,
    );
    if setup.is_none() {
        let _ = tx.send(Err(result
            .clone()
            .err()
            .unwrap_or_else(|| failure(0x88890004))));
    }
    CaptureThreadOutcome {
        setup,
        total_frames_captured: frames,
        packets_pushed: packets,
        stop_requested: stop.load(Ordering::Acquire),
        error: result.err(),
        endpoint_id: Some(mic.id.clone()),
        device_notification: None,
    }
}

#[test]
fn microphone_errors_require_manual_recovery() {
    for (code, key) in [
        (0x80070005, "mic_denied"),
        (0x8889000A, "mic_busy"),
        (0x88890004, "mic_unavailable"),
        (0x88890008, "mic_format"),
    ] {
        assert_eq!(failure(code).code, key);
        assert!(!failure(code).recoverable);
    }
}

#[test]
fn cancelled_before_activation_never_touches_an_endpoint() {
    let m = Microphone {
        id: "unavailable".into(),
        name: String::new(),
        available: false,
        is_default: false,
    };
    assert!(run(&m, || true, |_| panic!("setup"), |_| panic!("packet"), None).is_ok());
}

#[test]
#[ignore = "Windows audio service required; enumerates device metadata only"]
fn enumerate_capture_endpoints_without_activating_audio() {
    let _com = ComGuard::init_mta().unwrap();
    let entries = devices().unwrap();
    let mut ids = std::collections::HashSet::new();
    for (mic, _) in &entries {
        assert!(!mic.id.is_empty() && ids.insert(&mic.id));
    }
    assert!(entries.iter().filter(|(m, _)| m.is_default).count() <= 1);
    println!(
        "{} inputs, {} available",
        entries.len(),
        entries.iter().filter(|(m, _)| m.available).count()
    );
}
