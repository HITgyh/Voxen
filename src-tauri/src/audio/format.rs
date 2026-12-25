//! Audio format inspection, PCM conversion, stereo-to-mono downmix and
//! high-quality streaming resampling to the ASR/VAD input format
//! (16 kHz mono float32).

use serde::{Deserialize, Serialize};

use crate::error::AppError;

pub const TARGET_SAMPLE_RATE: u32 = 16_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SampleFormat {
    Pcm16,
    Float32,
}

impl SampleFormat {
    pub fn bytes_per_sample(self) -> usize {
        match self {
            SampleFormat::Pcm16 => 2,
            SampleFormat::Float32 => 4,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SampleFormat::Pcm16 => "pcm16",
            SampleFormat::Float32 => "float32",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioFormat {
    pub sample_rate: u32,
    pub channels: u16,
    pub sample_format: SampleFormat,
}

impl AudioFormat {
    pub const fn new(sample_rate: u32, channels: u16, sample_format: SampleFormat) -> Self {
        Self {
            sample_rate,
            channels,
            sample_format,
        }
    }

    pub fn bytes_per_frame(&self) -> usize {
        self.channels as usize * self.sample_format.bytes_per_sample()
    }

    pub fn validate(&self) -> Result<(), AppError> {
        if self.sample_rate == 0 {
            return Err(AppError::invalid_input(
                "Audio format has a zero sample rate.",
            ));
        }
        if self.channels == 0 || self.channels > 8 {
            return Err(AppError::invalid_input(format!(
                "Unsupported channel count {} in audio format.",
                self.channels
            )));
        }
        Ok(())
    }

    pub fn frame_count(&self, byte_len: usize) -> Result<usize, AppError> {
        self.validate()?;
        let frame_bytes = self.bytes_per_frame();
        if !byte_len.is_multiple_of(frame_bytes) {
            return Err(AppError::new(
                "invalid_audio_buffer",
                format!(
                    "Audio buffer of {byte_len} bytes is not a whole number of {frame_bytes}-byte frames ({} Hz, {} ch, {}).",
                    self.sample_rate,
                    self.channels,
                    self.sample_format.label()
                ),
            ));
        }
        Ok(byte_len / frame_bytes)
    }

    pub fn duration_ms_for_frames(&self, frames: u64) -> u64 {
        if self.sample_rate == 0 {
            return 0;
        }
        frames.saturating_mul(1000) / self.sample_rate as u64
    }
}

/// Convert an interleaved buffer of any supported format/channel count to
/// mono float32 at the source sample rate.
pub fn decode_to_mono_f32(format: AudioFormat, bytes: &[u8]) -> Result<Vec<f32>, AppError> {
    let frames = format.frame_count(bytes.len())?;
    let channels = format.channels as usize;
    let mut mono = Vec::with_capacity(frames);
    let frame_bytes = format.bytes_per_frame();
    match format.sample_format {
        SampleFormat::Pcm16 => {
            for frame in 0..frames {
                let start = frame * frame_bytes;
                let mut sum = 0.0f32;
                for ch in 0..channels {
                    let offset = start + ch * 2;
                    let value = i16::from_le_bytes([bytes[offset], bytes[offset + 1]]);
                    sum += value as f32 / 32768.0;
                }
                mono.push((sum / channels as f32).clamp(-1.0, 1.0));
            }
        }
        SampleFormat::Float32 => {
            for frame in 0..frames {
                let start = frame * frame_bytes;
                let mut sum = 0.0f32;
                for ch in 0..channels {
                    let offset = start + ch * 4;
                    let value = f32::from_le_bytes([
                        bytes[offset],
                        bytes[offset + 1],
                        bytes[offset + 2],
                        bytes[offset + 3],
                    ]);
                    sum += if value.is_finite() {
                        value.clamp(-1.0, 1.0)
                    } else {
                        0.0
                    };
                }
                mono.push((sum / channels as f32).clamp(-1.0, 1.0));
            }
        }
    }
    Ok(mono)
}

/// Downmix already-decoded interleaved float32 samples to mono.
#[cfg(test)]
pub fn downmix_interleaved_f32(samples: &[f32], channels: u16) -> Result<Vec<f32>, AppError> {
    if channels == 0 {
        return Err(AppError::invalid_input(
            "Channel count must be greater than zero.",
        ));
    }
    let channels = channels as usize;
    if !samples.len().is_multiple_of(channels) {
        return Err(AppError::new(
            "invalid_audio_buffer",
            format!(
                "Interleaved float buffer of {} samples is not a multiple of {} channels.",
                samples.len(),
                channels
            ),
        ));
    }
    let mut out = Vec::with_capacity(samples.len() / channels);
    for frame in samples.chunks_exact(channels) {
        let sum: f32 = frame
            .iter()
            .map(|v| {
                if v.is_finite() {
                    v.clamp(-1.0, 1.0)
                } else {
                    0.0
                }
            })
            .sum();
        out.push((sum / channels as f32).clamp(-1.0, 1.0));
    }
    Ok(out)
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-12 {
        1.0
    } else {
        let px = std::f64::consts::PI * x;
        px.sin() / px
    }
}

/// Streaming windowed-sinc resampler. Keeps bounded input history and produces
/// continuous output across chunks without clicks at chunk boundaries.
pub struct StreamingResampler {
    input_rate: u32,
    output_rate: u32,
    ratio: f64,
    half_taps: i64,
    cutoff: f64,
    fixed_weights: Option<Box<[f64]>>,
    buffer: Vec<f32>,
    buffer_start: i64,
    total_input: i64,
    next_input_abs: i64,
    next_output: u64,
    finished: bool,
}

impl StreamingResampler {
    pub const DEFAULT_HALF_TAPS: i64 = 16;

    pub fn new(input_rate: u32, output_rate: u32) -> Result<Self, AppError> {
        if input_rate == 0 || output_rate == 0 {
            return Err(AppError::invalid_input(
                "Resampler input and output rates must be greater than zero.",
            ));
        }
        let ratio = input_rate as f64 / output_rate as f64;
        let cutoff = (output_rate as f64 / input_rate as f64).min(1.0) * 0.92;
        let mut result = Self {
            fixed_weights: None,
            input_rate,
            output_rate,
            ratio,
            half_taps: Self::DEFAULT_HALF_TAPS,
            cutoff,
            buffer: Vec::new(),
            buffer_start: 0,
            total_input: 0,
            next_input_abs: 0,
            next_output: 0,
            finished: false,
        };
        // Integer decimation (notably 48 kHz to 16 kHz) always uses the same
        // fractional phase. Keep the original tap order and normalization.
        if input_rate > output_rate && input_rate.is_multiple_of(output_rate) {
            result.fixed_weights = Some(
                (1 - result.half_taps..=result.half_taps)
                    .map(|index| result.weight_at(index, 0.0))
                    .collect(),
            );
        }
        Ok(result)
    }

    fn passthrough(&self) -> bool {
        self.input_rate == self.output_rate
    }

    fn weight_at(&self, input_index: i64, center: f64) -> f64 {
        let d = input_index as f64 - center;
        if d.abs() >= self.half_taps as f64 {
            return 0.0;
        }
        let window = 0.5 * (1.0 + (std::f64::consts::PI * d / self.half_taps as f64).cos());
        sinc(d * self.cutoff) * window
    }

    fn sample_at(&self, abs_index: i64) -> f32 {
        if abs_index < self.buffer_start {
            return 0.0;
        }
        let offset = (abs_index - self.buffer_start) as usize;
        self.buffer.get(offset).copied().unwrap_or(0.0)
    }

    fn emit_available(&mut self, flushing: bool, out: &mut Vec<f32>) {
        if self.passthrough() {
            let available = self.buffer.len();
            if available > 0 {
                out.extend_from_slice(&self.buffer);
                self.next_output += available as u64;
                self.buffer.clear();
                self.buffer_start = self.next_input_abs;
            }
            return;
        }

        loop {
            let center = self.next_output as f64 * self.ratio;
            if flushing {
                if center >= self.total_input as f64 {
                    break;
                }
            } else {
                // Need input samples covering [base - H + 1, base + H].
                // Only an integral center has a zero coefficient at base + H.
                let last_needed = center.ceil() as i64 + self.half_taps - 1;
                if last_needed >= self.next_input_abs {
                    break;
                }
            }
            let base = center.floor() as i64;
            let first = base - self.half_taps + 1;
            let last = base + self.half_taps;
            let mut sum = 0.0f64;
            let mut weight_sum = 0.0f64;
            for idx in first..=last {
                let w = match &self.fixed_weights {
                    Some(weights) => weights[(idx - first) as usize],
                    None => self.weight_at(idx, center),
                };
                if w == 0.0 {
                    continue;
                }
                weight_sum += w;
                if idx >= 0 && idx < self.total_input {
                    sum += self.sample_at(idx) as f64 * w;
                }
            }
            let value = if weight_sum.abs() > 1e-12 {
                (sum / weight_sum) as f32
            } else {
                0.0
            };
            out.push(value.clamp(-1.0, 1.0));
            self.next_output += 1;
        }

        if !self.passthrough() {
            let next_center = self.next_output as f64 * self.ratio;
            let keep_from = (next_center.floor() as i64) - self.half_taps + 1;
            let drop = (keep_from - self.buffer_start).clamp(0, self.buffer.len() as i64) as usize;
            if drop > 0 {
                self.buffer.drain(0..drop);
                self.buffer_start += drop as i64;
            }
        }
    }

    /// Feed interleaved-mono source-rate samples. Returns any 16 kHz output
    /// samples that are now fully determined.
    pub fn process(&mut self, input: &[f32]) -> Vec<f32> {
        if self.finished || input.is_empty() {
            return Vec::new();
        }
        if self.buffer.is_empty() {
            self.buffer_start = self.next_input_abs;
        }
        let base_offset = self.next_input_abs;
        let _ = base_offset;
        // `buffer` always starts at `buffer_start`; after trimming, new samples
        // append at next_input_abs = buffer_start + buffer.len().
        debug_assert_eq!(
            self.buffer_start + self.buffer.len() as i64,
            self.next_input_abs
        );
        self.buffer.extend_from_slice(input);
        self.next_input_abs += input.len() as i64;
        self.total_input = self.next_input_abs;
        let mut out = Vec::new();
        self.emit_available(false, &mut out);
        out
    }

    /// Flush the resampler at end of stream; remaining output samples are
    /// produced using zero padding for the tail.
    pub fn flush(&mut self) -> Vec<f32> {
        if self.finished {
            return Vec::new();
        }
        self.finished = true;
        let mut out = Vec::new();
        self.emit_available(true, &mut out);
        self.buffer.clear();
        out
    }
}

/// Streaming converter from a concrete capture format to 16 kHz mono float32.
pub struct AudioConverter {
    format: AudioFormat,
    resampler: StreamingResampler,
}

impl AudioConverter {
    pub fn new(format: AudioFormat) -> Result<Self, AppError> {
        format.validate()?;
        Ok(Self {
            format,
            resampler: StreamingResampler::new(format.sample_rate, TARGET_SAMPLE_RATE)?,
        })
    }

    /// Consume raw interleaved bytes in the source format.
    pub fn process(&mut self, bytes: &[u8]) -> Result<Vec<f32>, AppError> {
        let mono = decode_to_mono_f32(self.format, bytes)?;
        Ok(self.resampler.process(&mono))
    }

    pub fn flush(&mut self) -> Vec<f32> {
        self.resampler.flush()
    }
}

/// One-shot conversion (tests and offline validation).
#[cfg(test)]
pub fn convert_offline(format: AudioFormat, bytes: &[u8]) -> Result<Vec<f32>, AppError> {
    let mut converter = AudioConverter::new(format)?;
    let mut out = converter.process(bytes)?;
    out.extend(converter.flush());
    Ok(out)
}

/// Normalize a sample index at 16 kHz to integer milliseconds.
pub fn sample_to_ms_16k(sample: u64) -> u64 {
    sample.saturating_mul(1000) / TARGET_SAMPLE_RATE as u64
}

/// Convert milliseconds to the nearest 16 kHz sample index (round half up).
#[cfg(test)]
pub fn ms_to_sample_16k(ms: u64) -> u64 {
    (ms.saturating_mul(TARGET_SAMPLE_RATE as u64) + 500) / 1000
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_f32(samples: &[f32]) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(samples.len() * 4);
        for value in samples {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes
    }

    fn encode_i16(samples: &[i16]) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(samples.len() * 2);
        for value in samples {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes
    }

    fn sine(freq: f64, rate: u32, seconds: f64, channels: u16, format: SampleFormat) -> Vec<u8> {
        let frames = (rate as f64 * seconds).round() as usize;
        let mut interleaved = Vec::with_capacity(frames * channels as usize);
        for n in 0..frames {
            let value =
                (2.0 * std::f64::consts::PI * freq * n as f64 / rate as f64).sin() as f32 * 0.5;
            for _ in 0..channels {
                interleaved.push(value);
            }
        }
        match format {
            SampleFormat::Float32 => encode_f32(&interleaved),
            SampleFormat::Pcm16 => {
                let pcm: Vec<i16> = interleaved
                    .iter()
                    .map(|v| (v.clamp(-1.0, 1.0) * 32767.0).round() as i16)
                    .collect();
                encode_i16(&pcm)
            }
        }
    }

    fn rms(samples: &[f32]) -> f32 {
        if samples.is_empty() {
            return 0.0;
        }
        (samples
            .iter()
            .map(|v| (*v as f64) * (*v as f64))
            .sum::<f64>()
            / samples.len() as f64)
            .sqrt() as f32
    }

    /// Estimate signal-to-noise ratio of a pure sine after conversion by
    /// comparing against an ideal sine at the same frequency/phase.
    fn sine_snr_db(output: &[f32], freq: f64, rate: u32) -> f64 {
        // Skip edges affected by filter startup/flush.
        let skip = (rate as f64 * 0.02) as usize;
        let body = &output[skip..output.len() - skip];
        let mut best_err = f64::INFINITY;
        let mut best_sig = 0.0f64;
        let len = body.len() as f64;
        for phase_idx in 0..16 {
            let phase = phase_idx as f64 * std::f64::consts::PI / 2.0 / 16.0;
            let mut sig = 0.0f64;
            let mut err = 0.0f64;
            for (i, y) in body.iter().enumerate() {
                let t = i as f64 + skip as f64;
                let ideal =
                    (2.0 * std::f64::consts::PI * freq * t / rate as f64 + phase).sin() * 0.5;
                sig += ideal * ideal;
                let d = *y as f64 - ideal;
                err += d * d;
            }
            if sig > 0.0 {
                let candidate = 10.0 * (sig / err.max(1e-18)).log10();
                if candidate > best_err || best_err.is_infinite() {
                    best_err = candidate;
                    best_sig = sig;
                }
            }
        }
        let _ = (len, best_sig);
        best_err
    }

    #[test]
    fn rejects_malformed_buffers_and_formats() {
        let fmt = AudioFormat::new(48000, 2, SampleFormat::Pcm16);
        let err = decode_to_mono_f32(fmt, &[0u8; 7]).expect_err("partial frame");
        assert_eq!(err.code, "invalid_audio_buffer");
        assert_eq!(fmt.frame_count(8).unwrap(), 2);
        assert!(AudioFormat::new(0, 2, SampleFormat::Pcm16)
            .validate()
            .is_err());
        assert!(AudioFormat::new(48000, 0, SampleFormat::Pcm16)
            .validate()
            .is_err());
        assert!(AudioFormat::new(48000, 9, SampleFormat::Float32)
            .validate()
            .is_err());
        assert!(downmix_interleaved_f32(&[0.1, 0.2, 0.3], 2).is_err());
    }

    #[test]
    fn pcm16_stereo_downmix_averages_channels() {
        let fmt = AudioFormat::new(48000, 2, SampleFormat::Pcm16);
        let bytes = encode_i16(&[16384, -16384, 32767, 32767, -32768, -32768]);
        let mono = decode_to_mono_f32(fmt, &bytes).expect("decode");
        assert_eq!(mono.len(), 3);
        assert!((mono[0] - 0.0).abs() < 1e-6);
        assert!((mono[1] - (32767.0 / 32768.0)).abs() < 1e-6);
        assert!((mono[2] + 1.0).abs() < 1e-6);
    }

    #[test]
    fn float32_stereo_downmix_averages_and_sanitizes() {
        let fmt = AudioFormat::new(48000, 2, SampleFormat::Float32);
        let bytes = encode_f32(&[0.5, -0.5, 1.0, 0.25, f32::NAN, 0.0]);
        let mono = decode_to_mono_f32(fmt, &bytes).expect("decode");
        assert_eq!(mono.len(), 3);
        assert!((mono[0] - 0.0).abs() < 1e-6);
        assert!((mono[1] - 0.625).abs() < 1e-6);
        assert!((mono[2] - 0.0).abs() < 1e-6);
    }

    #[test]
    fn float32_mono_and_pcm16_passthrough_at_16k() {
        let fmt_f32 = AudioFormat::new(16000, 1, SampleFormat::Float32);
        let samples = vec![0.0f32, 0.25, -0.25, 0.5];
        let out = convert_offline(fmt_f32, &encode_f32(&samples)).expect("convert");
        assert_eq!(out, samples);
        let fmt_pcm = AudioFormat::new(16000, 1, SampleFormat::Pcm16);
        let out =
            convert_offline(fmt_pcm, &encode_i16(&[0, 16384, -16384, 32767])).expect("convert");
        assert_eq!(out.len(), 4);
        assert!((out[1] - 0.5).abs() < 1e-6);
        assert!((out[2] + 0.5).abs() < 1e-6);
    }

    #[test]
    fn converts_48k_stereo_pcm16_to_16k_mono_with_expected_length() {
        let fmt = AudioFormat::new(48000, 2, SampleFormat::Pcm16);
        let bytes = sine(1000.0, 48000, 0.5, 2, SampleFormat::Pcm16);
        let out = convert_offline(fmt, &bytes).expect("convert");
        assert_eq!(out.len(), 8000);
        // Signal survives conversion (RMS near 0.5/sqrt(2) = 0.3535).
        let level = rms(&out[800..7200]);
        assert!((level - 0.3535).abs() < 0.03, "rms={level}");
        let snr = sine_snr_db(&out, 1000.0, 16000);
        assert!(snr > 45.0, "SNR too low: {snr} dB");
    }

    #[test]
    fn converts_48k_mono_float32_to_16k() {
        let fmt = AudioFormat::new(48000, 1, SampleFormat::Float32);
        let bytes = sine(440.0, 48000, 0.5, 1, SampleFormat::Float32);
        let out = convert_offline(fmt, &bytes).expect("convert");
        assert_eq!(out.len(), 8000);
        let snr = sine_snr_db(&out, 440.0, 16000);
        assert!(snr > 45.0, "SNR too low: {snr} dB");
    }

    #[test]
    fn converts_44k1_stereo_pcm16_to_16k_with_expected_length_and_quality() {
        let fmt = AudioFormat::new(44100, 2, SampleFormat::Pcm16);
        let bytes = sine(1000.0, 44100, 0.5, 2, SampleFormat::Pcm16);
        let out = convert_offline(fmt, &bytes).expect("convert");
        assert_eq!(out.len(), 8000);
        let snr = sine_snr_db(&out, 1000.0, 16000);
        assert!(snr > 45.0, "SNR too low: {snr} dB");
    }

    #[test]
    fn converts_44k1_stereo_float32_to_16k() {
        let fmt = AudioFormat::new(44100, 2, SampleFormat::Float32);
        let bytes = sine(800.0, 44100, 0.4, 2, SampleFormat::Float32);
        let out = convert_offline(fmt, &bytes).expect("convert");
        assert_eq!(out.len(), 6400);
        let snr = sine_snr_db(&out, 800.0, 16000);
        assert!(snr > 45.0, "SNR too low: {snr} dB");
    }

    #[test]
    fn streaming_chunk_boundaries_match_offline_output() {
        let fmt = AudioFormat::new(48000, 2, SampleFormat::Pcm16);
        let bytes = sine(700.0, 48000, 0.3, 2, SampleFormat::Pcm16);
        let offline = convert_offline(fmt, &bytes).expect("offline");

        let mut converter = AudioConverter::new(fmt).expect("converter");
        let mut streamed = Vec::new();
        // Odd chunk size that splits a stereo 16-bit frame? 1002 bytes = 250.5 frames
        // is invalid; use frame-aligned odd chunks of 4*333 bytes.
        for chunk in bytes.chunks(4 * 333) {
            streamed.extend(converter.process(chunk).expect("process"));
        }
        streamed.extend(converter.flush());
        assert_eq!(streamed.len(), offline.len());
        let max_diff = streamed
            .iter()
            .zip(offline.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(max_diff < 1e-6, "chunked output differs: {max_diff}");
    }

    #[test]
    fn cached_decimation_matches_uncached_reference_exactly() {
        let mut reference = StreamingResampler::new(48000, 16000).unwrap();
        let mut cached = StreamingResampler::new(48000, 16000).unwrap();
        assert!(cached.fixed_weights.is_some());
        reference.fixed_weights = None;
        let samples: Vec<_> = (0..12349)
            .map(|i| ((i * 47 % 257) - 128) as f32 / 128.)
            .collect();
        for block in samples.chunks(137) {
            assert_eq!(cached.process(block), reference.process(block));
        }
        assert_eq!(cached.flush(), reference.flush());
    }

    #[test]
    fn fractional_resampling_is_independent_of_packet_boundaries() {
        let samples: Vec<_> = (0..4410)
            .map(|i| ((i * 47 % 257) - 128) as f32 / 128.)
            .collect();
        for rate in [16000, 48000] {
            let mut whole = StreamingResampler::new(44100, rate).unwrap();
            let mut expected = whole.process(&samples);
            expected.extend(whole.flush());
            for chunk in [1, 17, 441] {
                let mut streaming = StreamingResampler::new(44100, rate).unwrap();
                let mut output = Vec::new();
                for block in samples.chunks(chunk) {
                    output.extend(streaming.process(block));
                }
                output.extend(streaming.flush());
                assert_eq!(output.len(), expected.len());
                assert!(output.iter().eq(&expected), "rate={rate} chunk={chunk}");
            }
        }
    }

    #[test]
    #[ignore = "Accelerated one-hour synthetic audio test; run with optimizations"]
    fn hour_of_streaming_audio_is_bounded() {
        use crate::audio::ring::{default_ring, PopResult, RawAudioPacket};
        use std::time::{Duration, Instant};
        let (producer, consumer) = default_ring(48000);
        let mut converter =
            AudioConverter::new(AudioFormat::new(48000, 2, SampleFormat::Pcm16)).unwrap();
        let input = sine(700., 48000, 0.01, 2, SampleFormat::Pcm16);
        let mut histogram = [0u32; 4096];
        let mut frames = 0u64;
        let mut hash = 0u64;
        let mut capacity = 0;
        let start = Instant::now();
        for i in 0..360000u64 {
            let tick = Instant::now();
            producer.try_push(RawAudioPacket {
                sequence: i + 1,
                start_frame: i * 480,
                frames: 480,
                received_at_ms: i * 10,
                data: input.clone(),
                silent: false,
                discontinuity: false,
            });
            let PopResult::Packet(packet) = consumer.pop_timeout(Duration::ZERO) else {
                panic!("missing packet")
            };
            let output = converter.process(&packet.data).unwrap();
            histogram[((tick.elapsed().as_nanos() / 100) as usize).min(4095)] += 1;
            frames += output.len() as u64;
            for sample in output {
                hash = hash.wrapping_mul(31).wrapping_add(sample.to_bits() as u64);
            }
            if i == 100 {
                capacity = converter.resampler.buffer.capacity();
            }
            if i > 100 {
                assert_eq!(capacity, converter.resampler.buffer.capacity());
            }
            assert!(converter.resampler.buffer.len() <= 32);
        }
        let tail = converter.flush();
        frames += tail.len() as u64;
        for sample in tail {
            hash = hash.wrapping_mul(31).wrapping_add(sample.to_bits() as u64);
        }
        let elapsed = start.elapsed();
        let stats = consumer.stats();
        assert_eq!(frames, 3600 * 16000);
        assert_eq!(stats.dropped_frames, 0);
        assert_eq!(stats.buffered_frames, 0);
        assert_eq!(stats.peak_buffered_frames, 480);
        let percentile = |target| {
            let mut count = 0;
            histogram
                .iter()
                .position(|n| {
                    count += n;
                    count >= target
                })
                .unwrap() as f64
                / 10.
        };
        println!("elapsed={elapsed:?} P50={}us P95={}us frames={frames} hash={hash:x} capacity={capacity}",percentile(180000),percentile(342000));
    }

    #[test]
    fn timestamp_helpers_round_trip_16k_samples() {
        assert_eq!(sample_to_ms_16k(16_000), 1000);
        assert_eq!(sample_to_ms_16k(512), 32);
        assert_eq!(ms_to_sample_16k(32), 512);
        assert_eq!(ms_to_sample_16k(250), 4000);
        assert_eq!(sample_to_ms_16k(ms_to_sample_16k(700)), 700);
    }
}
