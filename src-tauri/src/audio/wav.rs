use std::fs;
use std::path::Path;

use crate::error::AppError;

/// Required audio contract for the Phase 2 ASR engine.
pub const REQUIRED_SAMPLE_RATE: u32 = 16_000;
pub const REQUIRED_CHANNELS: u16 = 1;

#[derive(Debug, Clone, PartialEq)]
pub struct PcmAudio {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
}

impl PcmAudio {
    pub fn duration_ms(&self) -> u64 {
        if self.sample_rate == 0 {
            return 0;
        }
        (self.samples.len() as u64 * 1000) / self.sample_rate as u64
    }
}

pub fn read_mono_16k_wav(path: &Path) -> Result<PcmAudio, AppError> {
    let bytes = fs::read(path).map_err(|e| AppError::io("Failed to read WAV file", e))?;
    parse_wav(&bytes)
}

/// Parse a RIFF/WAVE file into mono 16 kHz float32 samples.
/// Supports PCM16 and IEEE float32 (the formats produced/used by the research
/// datasets and most desktop tools); other formats return a clear error.
pub fn parse_wav(bytes: &[u8]) -> Result<PcmAudio, AppError> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(AppError::new("invalid_audio", "Not a RIFF/WAVE file."));
    }

    let mut offset = 12usize;
    let mut fmt: Option<FormatChunk> = None;
    let mut data: Option<&[u8]> = None;

    while offset + 8 <= bytes.len() {
        let id = &bytes[offset..offset + 4];
        let size = u32::from_le_bytes([
            bytes[offset + 4],
            bytes[offset + 5],
            bytes[offset + 6],
            bytes[offset + 7],
        ]) as usize;
        let body_start = offset + 8;
        let body_end = body_start.saturating_add(size);
        if body_end > bytes.len() {
            return Err(AppError::new(
                "invalid_audio",
                format!(
                    "WAV chunk '{}' claims {} bytes but file ends early.",
                    String::from_utf8_lossy(id),
                    size
                ),
            ));
        }
        let body = &bytes[body_start..body_end];
        match id {
            b"fmt " => fmt = Some(parse_fmt(body)?),
            b"data" => data = Some(body),
            _ => {}
        }
        // Chunks are word-aligned; odd-sized chunks include one pad byte.
        offset = body_end + (size & 1);
    }

    let fmt = fmt.ok_or_else(|| AppError::new("invalid_audio", "WAV file has no fmt chunk."))?;
    let data = data.ok_or_else(|| AppError::new("invalid_audio", "WAV file has no data chunk."))?;

    if fmt.channels != REQUIRED_CHANNELS {
        return Err(AppError::new(
            "unsupported_audio_format",
            format!(
                "WAV must be mono ({} channel); found {} channels. Convert the file to 16 kHz mono.",
                REQUIRED_CHANNELS, fmt.channels
            ),
        ));
    }
    if fmt.sample_rate != REQUIRED_SAMPLE_RATE {
        return Err(AppError::new(
            "unsupported_audio_format",
            format!(
                "WAV must be {} Hz; found {} Hz. Convert the file to 16 kHz mono.",
                REQUIRED_SAMPLE_RATE, fmt.sample_rate
            ),
        ));
    }

    let samples = match (fmt.audio_format, fmt.bits_per_sample) {
        (1, 16) => {
            if data.len() % 2 != 0 {
                return Err(AppError::new(
                    "invalid_audio",
                    "PCM16 data chunk has an odd byte length.",
                ));
            }
            let (chunks, _) = data.as_chunks::<2>();
            chunks
                .iter()
                .map(|pair| i16::from_le_bytes(*pair) as f32 / 32768.0)
                .collect::<Vec<f32>>()
        }
        (3, 32) => {
            if data.len() % 4 != 0 {
                return Err(AppError::new(
                    "invalid_audio",
                    "Float32 data chunk length is not a multiple of 4 bytes.",
                ));
            }
            let (chunks, _) = data.as_chunks::<4>();
            chunks
                .iter()
                .map(|quad| f32::from_le_bytes(*quad))
                .collect::<Vec<f32>>()
        }
        (format, bits) => {
            return Err(AppError::new(
                "unsupported_audio_format",
                format!(
                    "Unsupported WAV encoding (format tag {format}, {bits}-bit). Use 16 kHz mono PCM16 or float32."
                ),
            ));
        }
    };

    if samples.is_empty() {
        return Err(AppError::new(
            "invalid_audio",
            "WAV data chunk contains no audio.",
        ));
    }

    Ok(PcmAudio {
        samples,
        sample_rate: fmt.sample_rate,
    })
}

struct FormatChunk {
    audio_format: u16,
    channels: u16,
    sample_rate: u32,
    bits_per_sample: u16,
}

fn parse_fmt(body: &[u8]) -> Result<FormatChunk, AppError> {
    if body.len() < 16 {
        return Err(AppError::new(
            "invalid_audio",
            "WAV fmt chunk is too short.",
        ));
    }
    let audio_format = u16::from_le_bytes([body[0], body[1]]);
    let channels = u16::from_le_bytes([body[2], body[3]]);
    let sample_rate = u32::from_le_bytes([body[4], body[5], body[6], body[7]]);
    let bits_per_sample = u16::from_le_bytes([body[14], body[15]]);
    Ok(FormatChunk {
        audio_format,
        channels,
        sample_rate,
        bits_per_sample,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav_bytes(format: u16, channels: u16, sample_rate: u32, bits: u16, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        let riff_size = 36 + data.len() as u32;
        out.extend_from_slice(&riff_size.to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&format.to_le_bytes());
        out.extend_from_slice(&channels.to_le_bytes());
        out.extend_from_slice(&sample_rate.to_le_bytes());
        let byte_rate = sample_rate * channels as u32 * (bits as u32 / 8);
        out.extend_from_slice(&byte_rate.to_le_bytes());
        let block_align = channels * (bits / 8);
        out.extend_from_slice(&block_align.to_le_bytes());
        out.extend_from_slice(&bits.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        if data.len() % 2 == 1 {
            out.push(0);
        }
        out
    }

    #[test]
    fn parses_pcm16_mono_16k() {
        let data: Vec<u8> = [0i16, 16384, -16384, 32767]
            .into_iter()
            .flat_map(|s| s.to_le_bytes())
            .collect();
        let audio = parse_wav(&wav_bytes(1, 1, 16000, 16, &data)).expect("parse");
        assert_eq!(audio.sample_rate, 16000);
        assert_eq!(audio.samples.len(), 4);
        assert!((audio.samples[0] - 0.0).abs() < 1e-6);
        assert!((audio.samples[1] - 0.5).abs() < 1e-6);
        assert!((audio.samples[2] + 0.5).abs() < 1e-6);
        assert!((audio.samples[3] - 32767.0 / 32768.0).abs() < 1e-6);
    }

    #[test]
    fn parses_float32_mono_16k() {
        let data: Vec<u8> = [0.0f32, 0.25, -0.75]
            .into_iter()
            .flat_map(|s| s.to_le_bytes())
            .collect();
        let audio = parse_wav(&wav_bytes(3, 1, 16000, 32, &data)).expect("parse");
        assert_eq!(audio.samples, vec![0.0, 0.25, -0.75]);
        assert_eq!(audio.duration_ms(), 0);
    }

    #[test]
    fn skips_extra_chunks_and_handles_odd_padding() {
        // Build a WAV with a LIST chunk (odd payload + pad) before data.
        let mut bytes = wav_bytes(1, 1, 16000, 16, &[0u8, 0, 0, 64]);
        // Insert LIST chunk after the fmt chunk (at byte 36).
        let mut list = Vec::new();
        list.extend_from_slice(b"LIST");
        list.extend_from_slice(&3u32.to_le_bytes());
        list.extend_from_slice(b"abc");
        list.push(0);
        bytes.splice(36..36, list);
        let audio = parse_wav(&bytes).expect("parse");
        assert_eq!(audio.samples.len(), 2);
        assert!((audio.samples[1] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn rejects_non_mono_or_wrong_sample_rate() {
        let data = [0u8; 8];
        let stereo = parse_wav(&wav_bytes(1, 2, 16000, 16, &data)).expect_err("stereo");
        assert_eq!(stereo.code, "unsupported_audio_format");
        let rate = parse_wav(&wav_bytes(1, 1, 44100, 16, &data)).expect_err("rate");
        assert_eq!(rate.code, "unsupported_audio_format");
        assert!(rate.message.contains("16000"));
    }

    #[test]
    fn rejects_unsupported_bit_depth_and_bad_files() {
        let err = parse_wav(&wav_bytes(1, 1, 16000, 8, &[0u8; 4])).expect_err("8-bit");
        assert_eq!(err.code, "unsupported_audio_format");
        let err = parse_wav(b"not a wav file").expect_err("bad");
        assert_eq!(err.code, "invalid_audio");
        let mut truncated = wav_bytes(1, 1, 16000, 16, &[0u8; 4]);
        truncated.truncate(20);
        assert_eq!(
            parse_wav(&truncated).expect_err("truncated").code,
            "invalid_audio"
        );
    }

    #[test]
    fn reads_file_from_disk() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("test.wav");
        fs::write(&path, wav_bytes(1, 1, 16000, 16, &[0u8, 0, 0, 64])).expect("write");
        let audio = read_mono_16k_wav(&path).expect("read");
        assert_eq!(audio.samples.len(), 2);
    }
}
