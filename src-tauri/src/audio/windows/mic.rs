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
                    power_epoch: mic_power::epoch(),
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

const UNSUPPORTED: u32 = 0x88890008;

// Some drivers reject shared-mode channel/rate conversion. Keep the selected
// endpoint and normalize its mix format to the ring's existing PCM16 contract.
struct NativeInput {
    format: AudioFormat,
    resampler: crate::audio::format::StreamingResampler,
}

impl NativeInput {
    fn new(format: AudioFormat) -> Result<Self, CaptureErrorInfo> {
        if !(1..=2).contains(&format.channels) || !(8000..=192000).contains(&format.sample_rate) {
            return Err(failure(UNSUPPORTED));
        }
        let resampler =
            crate::audio::format::StreamingResampler::new(format.sample_rate, CAPTURE_SAMPLE_RATE)
                .map_err(|_| failure(UNSUPPORTED))?;
        Ok(Self { format, resampler })
    }
    fn convert(&mut self, bytes: &[u8]) -> Result<Vec<u8>, CaptureErrorInfo> {
        let mono = crate::audio::format::decode_to_mono_f32(self.format, bytes)
            .map_err(|_| failure(UNSUPPORTED))?;
        Ok(Self::stereo(self.resampler.process(&mono)))
    }
    fn stereo(samples: Vec<f32>) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(samples.len() * CAPTURE_FRAME_BYTES);
        for sample in samples {
            let [lo, hi] = ((sample * 32768.).round() as i16).to_le_bytes();
            bytes.extend_from_slice(&[lo, hi, lo, hi]);
        }
        bytes
    }
}

// Keep the exact driver-provided WAVEFORMATEXTENSIBLE alive through Initialize.
fn initialize_native(
    client: &IAudioClient,
) -> Result<(Option<MixFormatDescription>, NativeInput), CaptureErrorInfo> {
    let ptr = unsafe { client.GetMixFormat() }.map_err(audio_error)?;
    let mix = describe_mix_format(ptr);
    let input = mix
        .as_ref()
        .and_then(|m| m.format)
        .filter(|fmt| unsafe { (*ptr).nBlockAlign as usize } == fmt.bytes_per_frame())
        .ok_or_else(|| failure(UNSUPPORTED))
        .and_then(NativeInput::new);
    let initialized = input.and_then(|input| unsafe {
        client
            .Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 1_000_000, 0, ptr, None)
            .map_err(audio_error)
            .map(|_| input)
    });
    unsafe { CoTaskMemFree(Some(ptr.cast())) };

    Ok((mix, initialized?))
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
    mic_power::check(mic.power_epoch)?;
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
    let activate =
        || unsafe { device.Activate::<IAudioClient>(CLSCTX_ALL, None) }.map_err(audio_error);
    let mut client = activate()?;
    let mut mix = unsafe {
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
    let mut native = None;
    if let Err(err) = unsafe {
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            flags,
            1_000_000,
            0,
            &request,
            None,
        )
    } {
        if stopped() {
            return Ok(());
        }
        if err.code().0 as u32 != UNSUPPORTED {
            return Err(audio_error(err));
        }
        drop(client);
        client = activate()?;
        let (description, input) = initialize_native(&client)?;
        mix = description;
        native = Some(input);
    }
    let format = native
        .as_ref()
        .map_or_else(capture_format, |input| input.format);
    let frames = unsafe { client.GetBufferSize() }.map_err(audio_error)?;
    let capture: IAudioCaptureClient = unsafe { client.GetService() }.map_err(audio_error)?;
    if stopped() {
        return Ok(());
    }
    mic_power::check(mic.power_epoch)?;
    unsafe { client.Start() }.map_err(audio_error)?;
    let _stream = Stream(client);
    setup(CaptureSetupInfo {
        requested_format: format,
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
    let mut emit = |data: Vec<u8>, silent: bool, discontinuity: bool| {
        let frames = (data.len() / CAPTURE_FRAME_BYTES) as u32;
        if frames == 0 {
            return;
        }
        sequence += 1;
        packet(RawAudioPacket {
            sequence,
            start_frame,
            frames,
            received_at_ms: now_ms(),
            data,
            silent,
            discontinuity,
        });
        start_frame += frames as u64;
    };
    let mut checked = began;
    while !stopped() {
        mic_power::check(mic.power_epoch)?;
        if limit.is_some_and(|d| began.elapsed() >= d) {
            break;
        }
        if checked.elapsed() >= Duration::from_millis(500) {
            if unsafe { device.GetState() }.map_err(audio_error)? != DEVICE_STATE_ACTIVE {
                return Err(failure(0x88890004));
            }
            checked = Instant::now();
        }
        if last.elapsed() > Duration::from_secs(3) {
            return Err(failure(0x88890004));
        }
        if unsafe { capture.GetNextPacketSize() }.map_err(audio_error)? == 0 {
            thread::sleep(Duration::from_millis(5));
            continue;
        }
        let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
        unsafe { capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None) }
            .map_err(audio_error)?;
        let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null();
        let len = frames as usize * format.bytes_per_frame();
        let bytes = if silent {
            vec![0; len]
        } else {
            unsafe { slice::from_raw_parts(data, len) }.to_vec()
        };
        unsafe { capture.ReleaseBuffer(frames) }.map_err(audio_error)?;
        mic_power::check(mic.power_epoch)?;
        if frames == 0 {
            thread::sleep(Duration::from_millis(5));
            continue;
        }
        last = Instant::now();
        let discontinuity = flags & AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0 as u32 != 0;
        if let Some(input) = native.as_mut() {
            if discontinuity {
                emit(NativeInput::stereo(input.resampler.flush()), false, false);
                *input = NativeInput::new(format)?;
            }
            let data = input.convert(&bytes)?;
            let silent = silent && data.iter().all(|&byte| byte == 0);
            emit(data, silent, discontinuity);
        } else {
            emit(bytes, silent, discontinuity);
        }
    }
    mic_power::check(mic.power_epoch)?;
    if let Some(mut input) = native {
        emit(NativeInput::stereo(input.resampler.flush()), false, false);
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
fn native_input_preserves_packet_timing_and_level() {
    for rate in [16000, 44100, 48000] {
        for channels in [1, 2] {
            for kind in [SampleFormat::Pcm16, SampleFormat::Float32] {
                let fmt = AudioFormat::new(rate, channels, kind);
                let mut input = NativeInput::new(fmt).unwrap();
                let raw = match kind {
                    SampleFormat::Pcm16 => 8192i16.to_le_bytes().to_vec(),
                    SampleFormat::Float32 => 0.25f32.to_le_bytes().to_vec(),
                }
                .repeat((rate / 10) as usize * channels as usize);
                let mut bytes = Vec::new();
                for block in raw.chunks(137 * fmt.bytes_per_frame()) {
                    bytes.extend(input.convert(block).unwrap());
                }
                bytes.extend(NativeInput::stereo(input.resampler.flush()));
                assert_eq!(bytes.len(), 4800 * CAPTURE_FRAME_BYTES, "{fmt:?}");
                for frame in bytes.as_chunks::<4>().0.iter().skip(200).take(4400) {
                    assert_eq!(&frame[0..2], &frame[2..4]);
                    assert!((i16::from_le_bytes([frame[0], frame[1]]) - 8192).abs() < 32);
                }
            }
        }
    }
}
#[test]
fn native_input_rejects_bad_layout_and_truncated_frames() {
    for format in [
        AudioFormat::new(0, 1, SampleFormat::Pcm16),
        AudioFormat::new(48000, 8, SampleFormat::Float32),
    ] {
        assert!(NativeInput::new(format).is_err());
    }
    let mut input = NativeInput::new(capture_format()).unwrap();
    assert!(input.convert(&[1, 2, 3]).is_err());
    assert_eq!(input.convert(&[0; 40]).unwrap(), vec![0; 40]);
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
fn stale_power_consent_blocks_level_test_and_live_capture_before_activation() {
    let mic = Microphone {
        power_epoch: mic_power::epoch().wrapping_sub(1),
        id: "unavailable".into(),
        name: String::new(),
        available: true,
        is_default: false,
    };
    for limit in [None, Some(Duration::from_secs(5))] {
        let error = run(
            &mic,
            || false,
            |_| panic!("setup"),
            |_| panic!("packet"),
            limit,
        )
        .unwrap_err();
        assert_eq!(error.code, "mic_power_changed");
    }
}

#[test]
fn cancelled_before_activation_never_touches_an_endpoint() {
    let m = Microphone {
        power_epoch: 0,
        id: "unavailable".into(),
        name: String::new(),
        available: false,
        is_default: false,
    };
    assert!(run(&m, || true, |_| panic!("setup"), |_| panic!("packet"), None).is_ok());
}

#[test]
#[ignore = "Windows audio service required; reads mix format only, never starts a stream"]
fn active_input_formats_without_recording() {
    let _com = ComGuard::init_mta().unwrap();
    for (mic, device) in devices()
        .unwrap()
        .into_iter()
        .filter(|(mic, _)| mic.available)
    {
        let client: IAudioClient = unsafe { device.Activate(CLSCTX_ALL, None) }.unwrap();
        let ptr = unsafe { client.GetMixFormat() }.unwrap();
        let mix = describe_mix_format(ptr);
        unsafe { CoTaskMemFree(Some(ptr.cast())) };
        let mix = mix.unwrap();
        println!(
            "default={} format={} native fallback={}",
            mic.is_default,
            mix.description,
            mix.format.is_some_and(|fmt| NativeInput::new(fmt).is_ok())
        );
    }
}

#[test]
#[ignore = "Requires shared WASAPI inputs; repeatedly initializes clients without starting capture"]
fn reopen_native_clients_without_recording() {
    let _com = ComGuard::init_mta().unwrap();
    let active: Vec<_> = devices()
        .unwrap()
        .into_iter()
        .filter(|(m, _)| m.available)
        .collect();
    assert!(!active.is_empty());
    for _ in 0..50 {
        for (_, device) in &active {
            let client: IAudioClient = unsafe { device.Activate(CLSCTX_ALL, None) }.unwrap();
            let (_, input) = initialize_native(&client).unwrap();
            let buffer = unsafe { client.GetBufferSize() }.unwrap();
            assert!(buffer > 0 && input.format.sample_rate > 0);
            let _capture: IAudioCaptureClient = unsafe { client.GetService() }.unwrap();
        }
    }
    println!(
        "{} shared clients initialized and released without Start",
        active.len() * 50
    );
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
