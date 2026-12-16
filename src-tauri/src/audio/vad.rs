//! Silero VAD (ONNX Runtime) and a hardware-independent speech segmenter.
//!
//! VAD operates on 16 kHz mono float32 frames of 512 samples (32 ms). The
//! segmenter is a pure state machine so transitions, pre-roll/post-roll and
//! utterance boundaries can be unit-tested without a model or audio hardware.
//! The neural model is invoked by the streaming processor; its output speech
//! probability is fed into the segmenter.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

use crate::audio::format::{sample_to_ms_16k, TARGET_SAMPLE_RATE};
use crate::error::AppError;
use crate::paths::AppPaths;

pub const VAD_FRAME_MS: u32 = 32;
pub const VAD_FRAME_SAMPLES: usize = 512;
pub const VAD_SAMPLE_RATE: i64 = TARGET_SAMPLE_RATE as i64;
pub const SILERO_STATE_SHAPE: [usize; 3] = [2, 1, 128];
pub const SILERO_STATE_LEN: usize = 2 * 128;
pub const SILERO_CONTEXT_LEN: usize = 64;
pub const SILERO_INPUT_LEN: usize = VAD_FRAME_SAMPLES + SILERO_CONTEXT_LEN;

fn default_frame_ms() -> u32 {
    VAD_FRAME_MS
}
fn default_threshold() -> f32 {
    0.5
}
fn default_min_speech_ms() -> u32 {
    200
}
fn default_endpoint_silence_ms() -> u32 {
    700
}
fn default_pre_roll_ms() -> u32 {
    250
}
fn default_post_roll_ms() -> u32 {
    250
}
fn default_max_speech_ms() -> u32 {
    25_000
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct VadConfig {
    pub frame_ms: u32,
    pub threshold: f32,
    pub min_speech_ms: u32,
    pub endpoint_silence_ms: u32,
    pub pre_roll_ms: u32,
    pub post_roll_ms: u32,
    pub max_speech_ms: u32,
}

impl Default for VadConfig {
    fn default() -> Self {
        Self {
            frame_ms: default_frame_ms(),
            threshold: default_threshold(),
            min_speech_ms: default_min_speech_ms(),
            endpoint_silence_ms: default_endpoint_silence_ms(),
            pre_roll_ms: default_pre_roll_ms(),
            post_roll_ms: default_post_roll_ms(),
            max_speech_ms: default_max_speech_ms(),
        }
    }
}

impl VadConfig {
    /// Clamp values into safe ranges; the frame size is fixed at 32 ms by the
    /// Silero v5 model contract.
    pub fn sanitized(mut self) -> Self {
        self.frame_ms = VAD_FRAME_MS;
        if !self.threshold.is_finite() {
            self.threshold = default_threshold();
        }
        self.threshold = self.threshold.clamp(0.05, 0.95);
        self.min_speech_ms = self.min_speech_ms.clamp(32, 2_000);
        self.endpoint_silence_ms = self.endpoint_silence_ms.clamp(128, 3_000);
        self.pre_roll_ms = self.pre_roll_ms.clamp(0, 2_000);
        self.post_roll_ms = self.post_roll_ms.clamp(0, 2_000);
        self.max_speech_ms = self.max_speech_ms.clamp(1_000, 60_000);
        self
    }

    pub fn pre_roll_frames(&self) -> usize {
        frames_for_ms(self.pre_roll_ms)
    }
    pub fn post_roll_frames(&self) -> usize {
        frames_for_ms(self.post_roll_ms)
    }
    pub fn min_speech_frames(&self) -> usize {
        frames_for_ms(self.min_speech_ms).max(1)
    }
    pub fn endpoint_silence_frames(&self) -> usize {
        frames_for_ms(self.endpoint_silence_ms).max(1)
    }
    pub fn max_speech_samples(&self) -> u64 {
        self.max_speech_ms as u64 * VAD_SAMPLE_RATE as u64 / 1000
    }
}

pub fn frames_for_ms(ms: u32) -> usize {
    (ms as usize).div_ceil(VAD_FRAME_MS as usize)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UtteranceEndReason {
    EndpointSilence,
    MaxLength,
    Stopped,
    AudioOverflow,
    /// Capture was interrupted (e.g. output device change) and the utterance
    /// was flushed for finalization before reconnecting.
    Interrupted,
}

impl UtteranceEndReason {
    pub fn label(self) -> &'static str {
        match self {
            UtteranceEndReason::EndpointSilence => "endpoint_silence",
            UtteranceEndReason::MaxLength => "max_length",
            UtteranceEndReason::Stopped => "stopped",
            UtteranceEndReason::AudioOverflow => "audio_overflow",
            UtteranceEndReason::Interrupted => "capture_interrupted",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum SegmenterEvent {
    SpeechStarted {
        utterance_index: u64,
        /// Global 16 kHz sample index of the first pre-roll sample.
        start_sample: u64,
        start_ms: u64,
        /// Timestamp of the first speech-above-threshold frame (excludes pre-roll).
        speech_onset_ms: u64,
        /// Pre-roll frames followed by the buffered speech onset frames.
        samples: Vec<f32>,
        speech_ms: u32,
    },
    SpeechFrame {
        utterance_index: u64,
        start_sample: u64,
        samples: Vec<f32>,
    },
    SpeechEnded {
        utterance_index: u64,
        end_sample: u64,
        end_ms: u64,
        reason: UtteranceEndReason,
        speech_ms: u32,
        frames_sent: u64,
        /// Post-roll (or final pending) samples to append before finishing the stream.
        tail_start_sample: Option<u64>,
        tail_samples: Vec<f32>,
    },
    CandidateDiscarded {
        speech_ms: u32,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VadStatus {
    pub model_loaded: bool,
    pub model_path: Option<String>,
    pub frame_ms: u32,
    pub threshold: f32,
    pub min_speech_ms: u32,
    pub endpoint_silence_ms: u32,
    pub pre_roll_ms: u32,
    pub post_roll_ms: u32,
    pub max_speech_ms: u32,
    pub speech_probability: f32,
    pub speech_active: bool,
    pub speech_onset_ms: Option<u64>,
    pub frames_processed: u64,
    pub speech_frames: u64,
    pub utterances_started: u64,
    pub utterances_ended: u64,
    pub discarded_candidates: u64,
    pub max_length_cuts: u64,
    pub current_utterance_ms: u64,
    pub last_speech_start_ms: Option<u64>,
    pub last_speech_end_ms: Option<u64>,
    pub last_utterance_duration_ms: Option<u64>,
    pub last_end_reason: Option<String>,
    pub inference_frames: u64,
    pub inference_total_ms: f64,
    pub inference_avg_ms: f64,
    pub last_error: Option<String>,
}

impl VadStatus {
    pub fn empty(config: &VadConfig) -> Self {
        Self {
            model_loaded: false,
            model_path: None,
            frame_ms: config.frame_ms,
            threshold: config.threshold,
            min_speech_ms: config.min_speech_ms,
            endpoint_silence_ms: config.endpoint_silence_ms,
            pre_roll_ms: config.pre_roll_ms,
            post_roll_ms: config.post_roll_ms,
            max_speech_ms: config.max_speech_ms,
            speech_probability: 0.0,
            speech_active: false,
            speech_onset_ms: None,
            frames_processed: 0,
            speech_frames: 0,
            utterances_started: 0,
            utterances_ended: 0,
            discarded_candidates: 0,
            max_length_cuts: 0,
            current_utterance_ms: 0,
            last_speech_start_ms: None,
            last_speech_end_ms: None,
            last_utterance_duration_ms: None,
            last_end_reason: None,
            inference_frames: 0,
            inference_total_ms: 0.0,
            inference_avg_ms: 0.0,
            last_error: None,
        }
    }

    fn apply_config(&mut self, config: &VadConfig) {
        self.frame_ms = config.frame_ms;
        self.threshold = config.threshold;
        self.min_speech_ms = config.min_speech_ms;
        self.endpoint_silence_ms = config.endpoint_silence_ms;
        self.pre_roll_ms = config.pre_roll_ms;
        self.post_roll_ms = config.post_roll_ms;
        self.max_speech_ms = config.max_speech_ms;
    }
}

#[derive(Clone)]
struct Frame {
    start_sample: u64,
    samples: Vec<f32>,
}

impl Frame {
    fn end_sample(&self) -> u64 {
        self.start_sample + self.samples.len() as u64
    }
}

enum State {
    Idle,
    Candidate {
        frames: Vec<Frame>,
        speech_frames: usize,
        silence_run: usize,
        speech_onset_sample: u64,
    },
    Active {
        utterance_index: u64,
        speech_onset_sample: u64,
        speech_frames: usize,
        frames_sent: u64,
        last_emitted_end_sample: u64,
        pending_silence: Vec<Frame>,
        silence_run: usize,
    },
}

pub struct SpeechSegmenter {
    config: VadConfig,
    history: VecDeque<Frame>,
    state: State,
    next_utterance_index: u64,
    last_probability: f32,
    last_frame_end_sample: u64,
    counters: SegmenterCounters,
}

#[derive(Default)]
struct SegmenterCounters {
    frames_processed: u64,
    speech_frames: u64,
    utterances_started: u64,
    utterances_ended: u64,
    discarded_candidates: u64,
    max_length_cuts: u64,
    last_speech_start_ms: Option<u64>,
    last_speech_end_ms: Option<u64>,
    last_utterance_duration_ms: Option<u64>,
    last_end_reason: Option<UtteranceEndReason>,
}

impl SpeechSegmenter {
    pub fn new(config: VadConfig) -> Self {
        let config = config.sanitized();
        Self {
            config,
            history: VecDeque::new(),
            state: State::Idle,
            next_utterance_index: 0,
            last_probability: 0.0,
            last_frame_end_sample: 0,
            counters: SegmenterCounters::default(),
        }
    }

    #[cfg(test)]
    pub fn config(&self) -> &VadConfig {
        &self.config
    }

    #[cfg(test)]
    pub fn is_speech_active(&self) -> bool {
        matches!(self.state, State::Active { .. })
    }

    #[cfg(test)]
    pub fn is_candidate(&self) -> bool {
        matches!(self.state, State::Candidate { .. })
    }

    pub fn reset_history(&mut self) {
        self.history.clear();
    }

    /// Continue global utterance numbering across a recovery attempt while
    /// keeping the segmenter's VAD history/state fresh.
    pub fn set_next_utterance_index(&mut self, index: u64) {
        self.next_utterance_index = index;
    }

    pub fn next_utterance_index(&self) -> u64 {
        self.next_utterance_index
    }

    fn remember(&mut self, frame: &Frame) {
        let limit = self.config.pre_roll_frames();
        if limit == 0 {
            self.history.clear();
            return;
        }
        self.history.push_back(frame.clone());
        while self.history.len() > limit {
            self.history.pop_front();
        }
    }

    fn concat_frames(frames: &[Frame]) -> Vec<f32> {
        let total: usize = frames.iter().map(|f| f.samples.len()).sum();
        let mut out = Vec::with_capacity(total);
        for frame in frames {
            out.extend_from_slice(&frame.samples);
        }
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn end_active(
        &mut self,
        utterance_index: u64,
        speech_onset_sample: u64,
        speech_frames: usize,
        mut frames_sent: u64,
        mut last_emitted_end_sample: u64,
        pending_silence: Vec<Frame>,
        reason: UtteranceEndReason,
        events: &mut Vec<SegmenterEvent>,
    ) {
        let post_roll = self.config.post_roll_frames();
        let mut tail_frames: Vec<Frame> = Vec::new();
        if post_roll > 0 && !pending_silence.is_empty() {
            let take = post_roll.min(pending_silence.len());
            tail_frames.extend(pending_silence.into_iter().take(take));
        }
        let tail_start_sample = tail_frames.first().map(|f| f.start_sample);
        if let Some(last) = tail_frames.last() {
            last_emitted_end_sample = last.end_sample();
        }
        frames_sent += tail_frames.len() as u64;
        let tail_samples = Self::concat_frames(&tail_frames);
        let end_sample = last_emitted_end_sample;
        let end_ms = sample_to_ms_16k(end_sample);
        let speech_ms = (speech_frames as u32).saturating_mul(VAD_FRAME_MS);
        let duration_ms = sample_to_ms_16k(end_sample.saturating_sub(speech_onset_sample));

        self.counters.utterances_ended += 1;
        self.counters.last_utterance_duration_ms = Some(duration_ms);
        self.counters.last_speech_end_ms = Some(end_ms);
        self.counters.last_end_reason = Some(reason);
        if reason == UtteranceEndReason::MaxLength {
            self.counters.max_length_cuts += 1;
        }

        events.push(SegmenterEvent::SpeechEnded {
            utterance_index,
            end_sample,
            end_ms,
            reason,
            speech_ms,
            frames_sent,
            tail_start_sample,
            tail_samples,
        });
    }

    /// Feed one 512-sample frame with its global 16 kHz start sample index and
    /// Silero speech probability.
    pub fn push_frame(
        &mut self,
        samples: &[f32],
        start_sample: u64,
        probability: f32,
    ) -> Vec<SegmenterEvent> {
        assert_eq!(
            samples.len(),
            VAD_FRAME_SAMPLES,
            "VAD frames must contain exactly {VAD_FRAME_SAMPLES} samples"
        );
        let probability = if probability.is_finite() {
            probability.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.last_probability = probability;
        self.counters.frames_processed += 1;
        let frame_end = start_sample + samples.len() as u64;
        self.last_frame_end_sample = frame_end;
        let current = Frame {
            start_sample,
            samples: samples.to_vec(),
        };
        let is_speech = probability >= self.config.threshold;
        if is_speech {
            self.counters.speech_frames += 1;
        }

        let mut events = Vec::new();
        let mut reset_history = false;
        let state = std::mem::replace(&mut self.state, State::Idle);
        let max_samples = self.config.max_speech_samples();
        let min_speech_frames = self.config.min_speech_frames();
        let endpoint_frames = self.config.endpoint_silence_frames();

        match state {
            State::Idle => {
                if is_speech {
                    let mut frames: Vec<Frame> = self.history.iter().cloned().collect();
                    frames.push(current.clone());
                    let speech_onset_sample = start_sample;
                    if 1 >= min_speech_frames {
                        self.start_active(frames, 1, speech_onset_sample, &mut events);
                    } else {
                        self.state = State::Candidate {
                            frames,
                            speech_frames: 1,
                            silence_run: 0,
                            speech_onset_sample,
                        };
                    }
                }
            }
            State::Candidate {
                mut frames,
                mut speech_frames,
                mut silence_run,
                speech_onset_sample,
            } => {
                frames.push(current.clone());
                if is_speech {
                    speech_frames += 1;
                    silence_run = 0;
                } else {
                    silence_run += 1;
                }
                if speech_frames >= min_speech_frames {
                    self.start_active(frames, speech_frames, speech_onset_sample, &mut events);
                } else if silence_run >= endpoint_frames
                    || frame_end.saturating_sub(speech_onset_sample) >= max_samples
                {
                    self.counters.discarded_candidates += 1;
                    events.push(SegmenterEvent::CandidateDiscarded {
                        speech_ms: (speech_frames as u32).saturating_mul(VAD_FRAME_MS),
                    });
                } else {
                    self.state = State::Candidate {
                        frames,
                        speech_frames,
                        silence_run,
                        speech_onset_sample,
                    };
                }
            }
            State::Active {
                utterance_index,
                speech_onset_sample,
                mut speech_frames,
                mut frames_sent,
                mut last_emitted_end_sample,
                mut pending_silence,
                mut silence_run,
            } => {
                if is_speech {
                    if !pending_silence.is_empty() {
                        let pending = std::mem::take(&mut pending_silence);
                        let flush_start = pending.first().map(|f| f.start_sample);
                        frames_sent += pending.len() as u64;
                        events.push(SegmenterEvent::SpeechFrame {
                            utterance_index,
                            start_sample: flush_start.unwrap_or(start_sample),
                            samples: Self::concat_frames(&pending),
                        });
                    }
                    events.push(SegmenterEvent::SpeechFrame {
                        utterance_index,
                        start_sample,
                        samples: samples.to_vec(),
                    });
                    frames_sent += 1;
                    last_emitted_end_sample = frame_end;
                    speech_frames += 1;
                    silence_run = 0;

                    if frame_end.saturating_sub(speech_onset_sample) >= max_samples {
                        self.end_active(
                            utterance_index,
                            speech_onset_sample,
                            speech_frames,
                            frames_sent,
                            last_emitted_end_sample,
                            Vec::new(),
                            UtteranceEndReason::MaxLength,
                            &mut events,
                        );
                        reset_history = true;
                    } else {
                        self.state = State::Active {
                            utterance_index,
                            speech_onset_sample,
                            speech_frames,
                            frames_sent,
                            last_emitted_end_sample,
                            pending_silence,
                            silence_run,
                        };
                    }
                } else {
                    pending_silence.push(current.clone());
                    silence_run += 1;
                    if frame_end.saturating_sub(speech_onset_sample) >= max_samples {
                        self.end_active(
                            utterance_index,
                            speech_onset_sample,
                            speech_frames,
                            frames_sent,
                            last_emitted_end_sample,
                            pending_silence,
                            UtteranceEndReason::MaxLength,
                            &mut events,
                        );
                        reset_history = true;
                    } else if silence_run >= endpoint_frames {
                        self.end_active(
                            utterance_index,
                            speech_onset_sample,
                            speech_frames,
                            frames_sent,
                            last_emitted_end_sample,
                            pending_silence,
                            UtteranceEndReason::EndpointSilence,
                            &mut events,
                        );
                    } else {
                        self.state = State::Active {
                            utterance_index,
                            speech_onset_sample,
                            speech_frames,
                            frames_sent,
                            last_emitted_end_sample,
                            pending_silence,
                            silence_run,
                        };
                    }
                }
            }
        }

        if reset_history {
            self.history.clear();
        } else {
            self.remember(&current);
        }
        events
    }

    fn start_active(
        &mut self,
        frames: Vec<Frame>,
        speech_frames: usize,
        speech_onset_sample: u64,
        events: &mut Vec<SegmenterEvent>,
    ) {
        let utterance_index = self.next_utterance_index;
        self.next_utterance_index += 1;
        let start_sample = frames
            .first()
            .map(|f| f.start_sample)
            .unwrap_or(speech_onset_sample);
        let last_emitted_end_sample = frames
            .last()
            .map(|f| f.end_sample())
            .unwrap_or(start_sample);
        let frames_sent = frames.len() as u64;
        let speech_ms = (speech_frames as u32).saturating_mul(VAD_FRAME_MS);
        let samples = Self::concat_frames(&frames);
        self.counters.utterances_started += 1;
        let onset_ms = sample_to_ms_16k(speech_onset_sample);
        self.counters.last_speech_start_ms = Some(onset_ms);
        events.push(SegmenterEvent::SpeechStarted {
            utterance_index,
            start_sample,
            start_ms: sample_to_ms_16k(start_sample),
            speech_onset_ms: onset_ms,
            samples,
            speech_ms,
        });
        self.state = State::Active {
            utterance_index,
            speech_onset_sample,
            speech_frames,
            frames_sent,
            last_emitted_end_sample,
            pending_silence: Vec::new(),
            silence_run: 0,
        };
    }

    /// End the current utterance (stop, overflow, error). A pending candidate
    /// shorter than the minimum speech duration is discarded.
    pub fn flush(&mut self, reason: UtteranceEndReason) -> Vec<SegmenterEvent> {
        let mut events = Vec::new();
        let state = std::mem::replace(&mut self.state, State::Idle);
        match state {
            State::Idle => {}
            State::Candidate { speech_frames, .. } => {
                self.counters.discarded_candidates += 1;
                events.push(SegmenterEvent::CandidateDiscarded {
                    speech_ms: (speech_frames as u32).saturating_mul(VAD_FRAME_MS),
                });
            }
            State::Active {
                utterance_index,
                speech_onset_sample,
                speech_frames,
                frames_sent,
                last_emitted_end_sample,
                pending_silence,
                ..
            } => {
                self.end_active(
                    utterance_index,
                    speech_onset_sample,
                    speech_frames,
                    frames_sent,
                    last_emitted_end_sample,
                    pending_silence,
                    reason,
                    &mut events,
                );
            }
        }
        events
    }

    pub fn snapshot(&self, template: &VadStatus) -> VadStatus {
        let mut status = template.clone();
        status.apply_config(&self.config);
        status.speech_probability = self.last_probability;
        status.speech_active = matches!(self.state, State::Active { .. });
        status.frames_processed = self.counters.frames_processed;
        status.speech_frames = self.counters.speech_frames;
        status.utterances_started = self.counters.utterances_started;
        status.utterances_ended = self.counters.utterances_ended;
        status.discarded_candidates = self.counters.discarded_candidates;
        status.max_length_cuts = self.counters.max_length_cuts;
        status.last_speech_start_ms = self.counters.last_speech_start_ms;
        status.last_speech_end_ms = self.counters.last_speech_end_ms;
        status.last_utterance_duration_ms = self.counters.last_utterance_duration_ms;
        status.last_end_reason = self.counters.last_end_reason.map(|r| r.label().to_string());
        let (onset, current_ms) = match &self.state {
            State::Idle => (None, 0),
            State::Candidate {
                speech_onset_sample,
                ..
            } => (
                Some(sample_to_ms_16k(*speech_onset_sample)),
                self.last_frame_end_sample
                    .saturating_sub(*speech_onset_sample)
                    .saturating_mul(1000)
                    / VAD_SAMPLE_RATE as u64,
            ),
            State::Active {
                speech_onset_sample,
                ..
            } => (
                Some(sample_to_ms_16k(*speech_onset_sample)),
                self.last_frame_end_sample
                    .saturating_sub(*speech_onset_sample)
                    .saturating_mul(1000)
                    / VAD_SAMPLE_RATE as u64,
            ),
        };
        status.current_utterance_ms = current_ms;
        status.speech_onset_ms = if status.speech_active { onset } else { None };
        status
    }
}

/// Locate the bundled/installed Silero ONNX model and ONNX Runtime DLL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VadRuntimePaths {
    pub model_path: PathBuf,
    pub onnxruntime_dll: PathBuf,
    pub source: String,
}

fn env_existing(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| path.is_file())
}

fn first_existing(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates.iter().find(|path| path.is_file()).cloned()
}

pub fn locate_vad_runtime(paths: &AppPaths) -> Result<VadRuntimePaths, AppError> {
    let dev_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources");
    let mut model_candidates = Vec::new();
    let mut ort_candidates = Vec::new();
    if let Some(value) = env_existing("VOXEN_VAD_MODEL_PATH") {
        model_candidates.push(value);
    }
    if let Some(value) = env_existing("VOXEN_ORT_DLL_PATH") {
        ort_candidates.push(value);
    }
    if let Some(resource) = paths.resource_dir.as_ref() {
        model_candidates.push(resource.join("vad").join("silero_vad.onnx"));
        model_candidates.push(
            resource
                .join("resources")
                .join("vad")
                .join("silero_vad.onnx"),
        );
        ort_candidates.push(resource.join("onnxruntime").join("onnxruntime.dll"));
        ort_candidates.push(
            resource
                .join("resources")
                .join("onnxruntime")
                .join("onnxruntime.dll"),
        );
    }
    model_candidates.push(
        paths
            .data_dir
            .join("runtime")
            .join("vad")
            .join("silero_vad.onnx"),
    );
    ort_candidates.push(
        paths
            .data_dir
            .join("runtime")
            .join("onnxruntime")
            .join("onnxruntime.dll"),
    );
    model_candidates.push(dev_dir.join("vad").join("silero_vad.onnx"));
    ort_candidates.push(dev_dir.join("onnxruntime").join("onnxruntime.dll"));

    let model_path = first_existing(&model_candidates).ok_or_else(|| {
        AppError::new(
            "vad_model_not_found",
            format!(
                "Silero VAD model was not found. Expected it at {} (or set VOXEN_VAD_MODEL_PATH).",
                dev_dir.join("vad").join("silero_vad.onnx").display()
            ),
        )
    })?;
    let onnxruntime_dll =
        first_existing(&ort_candidates).ok_or_else(|| {
            AppError::new(
                "ort_dll_not_found",
                format!(
                "ONNX Runtime DLL was not found. Expected it at {} (or set VOXEN_ORT_DLL_PATH).",
                dev_dir.join("onnxruntime").join("onnxruntime.dll").display()
            ),
            )
        })?;
    Ok(VadRuntimePaths {
        model_path,
        onnxruntime_dll,
        source: "local_resources".to_string(),
    })
}

static ORT_ENVIRONMENT: OnceLock<Mutex<Option<ort::environment::Environment>>> = OnceLock::new();

fn shared_environment(
    ort_dll: &Path,
    model_path: &Path,
) -> Result<ort::environment::Environment, AppError> {
    let cell = ORT_ENVIRONMENT.get_or_init(|| Mutex::new(None));
    let mut guard = cell.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(env) = guard.as_ref() {
        return Ok(env.clone());
    }
    let builder = ort::init_from(ort_dll).map_err(|error| {
        AppError::new(
            "vad_runtime_load_failed",
            format!(
                "Failed to load ONNX Runtime from {} for VAD model {}: {error}",
                ort_dll.display(),
                model_path.display()
            ),
        )
    })?;
    let env = builder.build().map_err(|error| {
        AppError::new(
            "vad_runtime_load_failed",
            format!("Failed to initialize ONNX Runtime environment: {error}"),
        )
    })?;
    *guard = Some(env.clone());
    Ok(env)
}

/// Silero VAD v5 ONNX session with recurrent state.
pub struct SileroVad {
    session: ort::session::Session,
    state: Vec<f32>,
    context: Vec<f32>,
    #[cfg(test)]
    frames: u64,
    #[cfg(test)]
    total_inference_ms: f64,
}

impl SileroVad {
    pub fn load(model_path: &Path, onnxruntime_dll: &Path) -> Result<Self, AppError> {
        if !model_path.is_file() {
            return Err(AppError::new(
                "vad_model_not_found",
                format!("Silero VAD model not found at {}.", model_path.display()),
            ));
        }
        if !onnxruntime_dll.is_file() {
            return Err(AppError::new(
                "ort_dll_not_found",
                format!(
                    "ONNX Runtime DLL not found at {}.",
                    onnxruntime_dll.display()
                ),
            ));
        }
        let env = shared_environment(onnxruntime_dll, model_path)?;
        let mut builder = ort::session::Session::builder(&env).map_err(ort_error)?;
        builder = builder
            .with_intra_threads(1)
            .map_err(ort_error)?
            .with_inter_threads(1)
            .map_err(ort_error)?
            .with_parallel_execution(false)
            .map_err(ort_error)?
            .with_optimization_level(ort::session::builder::GraphOptimizationLevel::Level1)
            .map_err(ort_error)?;
        let session = builder.commit_from_file(model_path).map_err(|error| {
            AppError::new(
                "vad_model_load_failed",
                format!(
                    "Failed to load Silero VAD model {}: {error}",
                    model_path.display()
                ),
            )
        })?;
        Ok(Self {
            session,
            state: vec![0.0; SILERO_STATE_LEN],
            context: vec![0.0; SILERO_CONTEXT_LEN],
            #[cfg(test)]
            frames: 0,
            #[cfg(test)]
            total_inference_ms: 0.0,
        })
    }

    pub fn reset(&mut self) {
        self.state.fill(0.0);
        self.context.fill(0.0);
        #[cfg(test)]
        {
            self.frames = 0;
            self.total_inference_ms = 0.0;
        }
    }

    /// Run one 512-sample (32 ms) 16 kHz mono frame through Silero VAD.
    pub fn infer(&mut self, frame: &[f32]) -> Result<f32, AppError> {
        if frame.len() != VAD_FRAME_SAMPLES {
            return Err(AppError::invalid_input(format!(
                "Silero VAD expects {VAD_FRAME_SAMPLES} samples per frame (32 ms), got {}.",
                frame.len()
            )));
        }
        let started = std::time::Instant::now();
        // Silero v5 prepends the previous 64 samples as context (576 samples total).
        let mut combined = Vec::with_capacity(SILERO_INPUT_LEN);
        combined.extend_from_slice(&self.context);
        combined.extend_from_slice(frame);
        let input = ort::value::Tensor::from_array((
            [1usize, SILERO_INPUT_LEN],
            combined.into_boxed_slice(),
        ))
        .map_err(ort_error)?;
        let state = ort::value::Tensor::from_array((
            SILERO_STATE_SHAPE,
            self.state.clone().into_boxed_slice(),
        ))
        .map_err(ort_error)?;
        let sr = ort::value::Tensor::from_array(((), vec![VAD_SAMPLE_RATE])).map_err(ort_error)?;
        let outputs = self
            .session
            .run(ort::inputs! {
                "input" => input,
                "state" => state,
                "sr" => sr
            })
            .map_err(ort_error)?;
        let probability = {
            let (_, data) = outputs["output"]
                .try_extract_tensor::<f32>()
                .map_err(ort_error)?;
            data.first().copied().unwrap_or(0.0)
        };
        let next_state = {
            let (_, data) = outputs["stateN"]
                .try_extract_tensor::<f32>()
                .map_err(ort_error)?;
            if data.len() != SILERO_STATE_LEN {
                return Err(AppError::new(
                    "vad_error",
                    format!(
                        "Silero VAD returned a state tensor with {} values; expected {SILERO_STATE_LEN}.",
                        data.len()
                    ),
                ));
            }
            data.to_vec()
        };
        self.state = next_state;
        self.context
            .copy_from_slice(&frame[VAD_FRAME_SAMPLES - SILERO_CONTEXT_LEN..]);
        #[cfg(test)]
        {
            self.frames += 1;
            self.total_inference_ms += started.elapsed().as_secs_f64() * 1000.0;
        }
        let _ = started;
        Ok(if probability.is_finite() {
            probability.clamp(0.0, 1.0)
        } else {
            0.0
        })
    }

    #[cfg(test)]
    pub fn frames(&self) -> u64 {
        self.frames
    }

    #[cfg(test)]
    pub fn total_inference_ms(&self) -> f64 {
        self.total_inference_ms
    }
}

fn ort_error(error: impl std::fmt::Display) -> AppError {
    AppError::new("vad_error", format!("Silero VAD inference error: {error}"))
}

/// Convenience: fill a partial final frame with zeros and run inference.
#[cfg(test)]
pub fn pad_frame_to_vad(frame: &[f32]) -> Vec<f32> {
    let mut padded = vec![0.0f32; VAD_FRAME_SAMPLES];
    let take = frame.len().min(VAD_FRAME_SAMPLES);
    padded[..take].copy_from_slice(&frame[..take]);
    padded
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::format::ms_to_sample_16k;

    const FRAME: usize = VAD_FRAME_SAMPLES;

    fn frame_with_marker(marker: f32) -> Vec<f32> {
        let mut v = vec![0.0f32; FRAME];
        v[0] = marker;
        v[FRAME - 1] = marker;
        v
    }

    fn feed(
        seg: &mut SpeechSegmenter,
        frames: &mut Vec<(f32, f32)>, // (prob, marker)
        start_frame: &mut u64,
    ) -> Vec<SegmenterEvent> {
        let mut all = Vec::new();
        for (prob, marker) in frames.drain(..) {
            let start = *start_frame * FRAME as u64;
            *start_frame += 1;
            all.extend(seg.push_frame(&frame_with_marker(marker), start, prob));
        }
        all
    }

    fn collect_started_and_frames(events: &[SegmenterEvent]) -> (Vec<u64>, Vec<usize>) {
        let mut started = Vec::new();
        let mut frame_counts = Vec::new();
        for event in events {
            match event {
                SegmenterEvent::SpeechStarted {
                    utterance_index,
                    samples,
                    ..
                } => {
                    started.push(*utterance_index);
                    frame_counts.push(samples.len() / FRAME);
                }
                SegmenterEvent::SpeechFrame { samples, .. } => {
                    frame_counts.push(samples.len() / FRAME);
                }
                _ => {}
            }
        }
        (started, frame_counts)
    }

    #[test]
    fn config_defaults_match_phase3_requirements() {
        let config = VadConfig::default();
        assert_eq!(config.frame_ms, 32);
        assert_eq!(config.frame_ms, VAD_FRAME_MS);
        assert_eq!(config.endpoint_silence_ms, 700);
        assert_eq!(config.pre_roll_ms, 250);
        assert_eq!(config.post_roll_ms, 250);
        assert_eq!(config.min_speech_ms, 200);
        assert_eq!(config.max_speech_ms, 25_000);
        // 250 ms / 32 ms quantizes to 8 frames = 256 ms.
        assert_eq!(config.pre_roll_frames(), 8);
        assert_eq!(config.post_roll_frames(), 8);
        assert_eq!(config.endpoint_silence_frames(), 22);
        assert_eq!(config.min_speech_frames(), 7);
        let clamped = VadConfig {
            frame_ms: 10,
            threshold: 4.0,
            min_speech_ms: 0,
            endpoint_silence_ms: 1,
            pre_roll_ms: 999_999,
            post_roll_ms: 999_999,
            max_speech_ms: 10,
        }
        .sanitized();
        assert_eq!(clamped.frame_ms, 32);
        assert_eq!(clamped.threshold, 0.95);
        assert!(clamped.min_speech_ms >= 32);
        assert_eq!(clamped.pre_roll_ms, 2_000);
        assert_eq!(clamped.max_speech_ms, 1_000);
    }

    #[test]
    fn silence_never_starts_an_utterance() {
        let mut seg = SpeechSegmenter::new(VadConfig::default());
        let mut next = 0u64;
        let events = feed(&mut seg, &mut vec![(0.05, 0.0); 100], &mut next);
        assert!(events.is_empty());
        assert!(!seg.is_speech_active());
        let status = seg.snapshot(&VadStatus::empty(seg.config()));
        assert_eq!(status.frames_processed, 100);
        assert_eq!(status.utterances_started, 0);
        assert_eq!(status.speech_probability, 0.05);
    }

    #[test]
    fn minimum_speech_delay_preserves_pre_roll_and_first_phoneme() {
        let mut seg = SpeechSegmenter::new(VadConfig::default());
        let mut next = 0u64;
        // 12 silence frames (markers 1..12), then 7 speech frames (markers 101..107).
        let mut input: Vec<(f32, f32)> = (1..=12).map(|i| (0.05, i as f32)).collect();
        input.extend((101..=107).map(|i| (0.9, i as f32)));
        let events = feed(&mut seg, &mut input, &mut next);
        let started: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                SegmenterEvent::SpeechStarted {
                    utterance_index,
                    start_sample,
                    start_ms,
                    samples,
                    speech_ms,
                    ..
                } => Some((
                    *utterance_index,
                    *start_sample,
                    *start_ms,
                    samples.clone(),
                    *speech_ms,
                )),
                _ => None,
            })
            .collect();
        assert_eq!(started.len(), 1);
        let (index, start_sample, start_ms, samples, speech_ms) = &started[0];
        assert_eq!(*index, 0);
        // Speech onset is frame 12; pre-roll is the 8 preceding frames 4..11.
        assert_eq!(*start_sample, 4 * FRAME as u64);
        assert_eq!(*start_ms, 128); // 4 frames * 32 ms
                                    // 8 pre-roll + 7 speech frames.
        assert_eq!(samples.len(), 15 * FRAME);
        assert_eq!(*speech_ms, 7 * 32);
        let first = samples[0];
        assert_eq!(first, 5.0, "pre-roll begins at frame 4 (marker 5)");
        // Speech onset sample (frame 12, marker 103) is at offset 8 frames.
        assert_eq!(samples[8 * FRAME], 101.0, "first speech frame preserved");
        assert_eq!(samples[14 * FRAME], 107.0, "latest speech frame included");
        // No partial candidate events were emitted before min speech confirmation.
        assert!(events
            .iter()
            .all(|e| matches!(e, SegmenterEvent::SpeechStarted { .. })));
    }

    #[test]
    fn candidate_shorter_than_min_speech_is_discarded() {
        let mut seg = SpeechSegmenter::new(VadConfig::default());
        let mut next = 0u64;
        let mut input: Vec<(f32, f32)> = (0..5).map(|i| (0.8, i as f32)).collect();
        input.extend((0..25).map(|i| (0.1, 100.0 + i as f32)));
        let events = feed(&mut seg, &mut input, &mut next);
        assert!(events
            .iter()
            .any(|e| matches!(e, SegmenterEvent::CandidateDiscarded { speech_ms } if *speech_ms == 5 * 32)));
        assert!(events
            .iter()
            .all(|e| !matches!(e, SegmenterEvent::SpeechStarted { .. })));
        let status = seg.snapshot(&VadStatus::empty(seg.config()));
        assert_eq!(status.discarded_candidates, 1);
        assert_eq!(status.utterances_started, 0);
    }

    #[test]
    fn short_silence_is_held_then_flushed_when_speech_resumes() {
        let mut seg = SpeechSegmenter::new(VadConfig::default());
        let mut next = 0u64;
        let mut input: Vec<(f32, f32)> = (0..7).map(|i| (0.9, 10.0 + i as f32)).collect();
        // 10 silent frames (< endpoint 22), then speech again.
        input.extend((0..10).map(|i| (0.1, 200.0 + i as f32)));
        input.push((0.9, 300.0));
        let events = feed(&mut seg, &mut input, &mut next);
        assert!(seg.is_speech_active());
        let (started, frames) = collect_started_and_frames(&events);
        assert_eq!(started, vec![0]);
        // Started: 7 speech frames + 8 pre-roll? No silence history before first frame,
        // so initial 7. Then 10 held silence frames flushed together + 1 speech frame.
        assert_eq!(frames, vec![7, 10, 1]);
        assert!(events
            .iter()
            .all(|e| !matches!(e, SegmenterEvent::SpeechEnded { .. })));
        // Flush at stop should end the utterance cleanly.
        let flush_events = seg.flush(UtteranceEndReason::Stopped);
        assert!(matches!(
            flush_events.as_slice(),
            [SegmenterEvent::SpeechEnded {
                reason: UtteranceEndReason::Stopped,
                ..
            }]
        ));
    }

    #[test]
    fn endpoint_silence_ends_utterance_and_trims_to_post_roll() {
        let mut seg = SpeechSegmenter::new(VadConfig::default());
        let mut next = 0u64;
        let mut input: Vec<(f32, f32)> = (0..8).map(|i| (0.9, i as f32)).collect();
        input.extend((0..30).map(|i| (0.05, 500.0 + i as f32)));
        let events = feed(&mut seg, &mut input, &mut next);
        let ended: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                SegmenterEvent::SpeechEnded {
                    utterance_index,
                    end_sample,
                    end_ms,
                    reason,
                    speech_ms,
                    frames_sent,
                    tail_start_sample,
                    tail_samples,
                } => Some((
                    *utterance_index,
                    *end_sample,
                    *end_ms,
                    *reason,
                    *speech_ms,
                    *frames_sent,
                    *tail_start_sample,
                    tail_samples.len(),
                )),
                _ => None,
            })
            .collect();
        assert_eq!(ended.len(), 1);
        let (index, end_sample, end_ms, reason, speech_ms, frames_sent, tail_start, tail_len) =
            ended[0];
        assert_eq!(index, 0);
        assert_eq!(reason, UtteranceEndReason::EndpointSilence);
        assert_eq!(speech_ms, 8 * 32);
        // 8 speech frames + 8 post-roll tail = 16 frames sent; the remaining 14 of
        // 22 silence frames are discarded after the post-roll window.
        assert_eq!(frames_sent, 16);
        assert_eq!(tail_len, 8 * FRAME);
        assert_eq!(tail_start, Some(8 * FRAME as u64));
        // 8 speech + 8 post-roll frames = 16 frames total.
        assert_eq!(end_sample, 16 * FRAME as u64);
        assert_eq!(end_ms, 16 * 32);
        // Utterance ended at the 22nd silence frame (frame index 29), before
        // the remaining 8 silence frames. Those trailing frames produced nothing.
        let tail_events = &events[events
            .iter()
            .position(|e| matches!(e, SegmenterEvent::SpeechEnded { .. }))
            .unwrap()
            + 1..];
        assert!(tail_events.is_empty());
        let status = seg.snapshot(&VadStatus::empty(seg.config()));
        assert_eq!(status.utterances_ended, 1);
        assert_eq!(status.last_speech_end_ms, Some(16 * 32));
        assert!(!status.speech_active);
        assert_eq!(status.last_end_reason.as_deref(), Some("endpoint_silence"));
    }

    #[test]
    fn max_length_forces_cut_and_next_speech_starts_new_utterance() {
        let config = VadConfig {
            max_speech_ms: 1_000,
            ..VadConfig::default()
        };
        let mut seg = SpeechSegmenter::new(config);
        let mut next = 0u64;
        // Continuous speech for 70 frames (2240 ms) with max 1000 ms (31.25 frames).
        let events = feed(&mut seg, &mut vec![(0.9, 1.0); 70], &mut next);
        let started: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                SegmenterEvent::SpeechStarted {
                    utterance_index,
                    start_sample,
                    ..
                } => Some((*utterance_index, *start_sample)),
                _ => None,
            })
            .collect();
        let ended: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                SegmenterEvent::SpeechEnded {
                    utterance_index,
                    end_sample,
                    reason,
                    ..
                } => Some((*utterance_index, *end_sample, *reason)),
                _ => None,
            })
            .collect();
        assert!(
            ended.len() >= 2,
            "expected repeated max-length cuts: {ended:?}"
        );
        assert_eq!(ended[0].2, UtteranceEndReason::MaxLength);
        assert!(ended[0].1 - started[0].1 >= ms_to_sample_16k(1_000));
        // 31.25 frames -> cut at 32 frames (1024 ms) from speech onset.
        assert_eq!(ended[0].1, 32 * FRAME as u64);
        assert_eq!(started[1].0, 1);
        // After a max-length cut the history is cleared so the previous tail is not duplicated.
        assert_eq!(started[1].1, ended[0].1);
        let status = seg.snapshot(&VadStatus::empty(seg.config()));
        assert!(status.max_length_cuts >= 2);
    }

    #[test]
    fn flush_discards_candidate_but_ends_active_and_produces_end_ms() {
        let mut seg = SpeechSegmenter::new(VadConfig::default());
        let mut next = 0u64;
        feed(&mut seg, &mut vec![(0.9, 1.0); 4], &mut next);
        assert!(seg.is_candidate());
        let events = seg.flush(UtteranceEndReason::Stopped);
        assert!(matches!(
            events.as_slice(),
            [SegmenterEvent::CandidateDiscarded { .. }]
        ));
        assert!(!seg.is_candidate());

        let mut next = 0u64;
        feed(&mut seg, &mut vec![(0.9, 1.0); 8], &mut next);
        assert!(seg.is_speech_active());
        let events = seg.flush(UtteranceEndReason::AudioOverflow);
        assert!(matches!(
            events.as_slice(),
            [SegmenterEvent::SpeechEnded {
                reason: UtteranceEndReason::AudioOverflow,
                ..
            }]
        ));
        let status = seg.snapshot(&VadStatus::empty(seg.config()));
        assert_eq!(status.last_end_reason.as_deref(), Some("audio_overflow"));
        assert!(status.last_speech_end_ms.is_some());
    }

    #[test]
    fn non_contiguous_sample_offsets_are_preserved() {
        let mut seg = SpeechSegmenter::new(VadConfig::default());
        let mut events = Vec::new();
        // Start after a gap: first frame at sample 480000 (30 s into timeline).
        for i in 0..8u64 {
            events.extend(seg.push_frame(
                &frame_with_marker(i as f32),
                480_000 + i * FRAME as u64,
                0.9,
            ));
        }
        let start = events.iter().find_map(|e| match e {
            SegmenterEvent::SpeechStarted {
                start_sample,
                start_ms,
                ..
            } => Some((*start_sample, *start_ms)),
            _ => None,
        });
        assert_eq!(start, Some((480_000, 30_000)));
        let mut next_events = seg.flush(UtteranceEndReason::Stopped);
        let end_ms = next_events.iter().find_map(|e| match e {
            SegmenterEvent::SpeechEnded { end_ms, .. } => Some(*end_ms),
            _ => None,
        });
        assert_eq!(end_ms, Some(30_000 + 8 * 32));
        events.clear();
        next_events.clear();
    }

    #[test]
    fn serializes_vad_status_and_events_for_frontend() {
        let status = VadStatus::empty(&VadConfig::default());
        let value = serde_json::to_value(&status).expect("json");
        assert_eq!(value["frameMs"], 32);
        assert_eq!(value["endpointSilenceMs"], 700);
        assert_eq!(value["speechActive"], false);
        let reason = serde_json::to_value(UtteranceEndReason::EndpointSilence).unwrap();
        assert_eq!(reason, "endpoint_silence");
        let config: VadConfig =
            serde_json::from_str(r#"{"threshold":0.6,"endpointSilenceMs":800}"#).expect("parse");
        assert_eq!(config.threshold, 0.6);
        assert_eq!(config.endpoint_silence_ms, 800);
        assert_eq!(config.pre_roll_ms, 250);
    }

    #[test]
    #[ignore = "requires bundled Silero VAD ONNX model + ONNX Runtime DLL and research WAV"]
    fn real_silero_vad_inference_on_speech_and_silence() {
        use crate::audio::wav::read_mono_16k_wav;

        let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("repo root")
            .to_path_buf();
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let model = manifest.join("resources/vad/silero_vad.onnx");
        let ort_dll = manifest.join("resources/onnxruntime/onnxruntime.dll");
        let wav = repo.join("research/benchmark/datasets/librispeech_subset/1089-134691-0001.wav");
        let audio = read_mono_16k_wav(&wav).expect("wav");
        let mut vad = SileroVad::load(&model, &ort_dll).expect("load vad");
        // Lead-in silence of 10 frames should score low.
        let zeros = vec![0.0f32; VAD_FRAME_SAMPLES];
        let mut silence_max = 0.0f32;
        for _ in 0..10 {
            silence_max = silence_max.max(vad.infer(&zeros).expect("infer silence"));
        }
        assert!(silence_max < 0.2, "silence max prob {silence_max}");

        let mut seg = SpeechSegmenter::new(VadConfig::default());
        let mut events = Vec::new();
        let mut max_prob = 0.0f32;
        let mut probs = Vec::new();
        for (i, frame) in audio.samples.chunks(VAD_FRAME_SAMPLES).enumerate() {
            let frame = pad_frame_to_vad(frame);
            let prob = vad.infer(&frame).expect("infer");
            max_prob = max_prob.max(prob);
            let _ = (i, &probs);
            if i < 400 {
                probs.push(prob);
            }
            events.extend(seg.push_frame(&frame, i as u64 * VAD_FRAME_SAMPLES as u64, prob));
        }
        let started_count = events
            .iter()
            .filter(|e| matches!(e, SegmenterEvent::SpeechStarted { .. }))
            .count();
        let ended_count = events
            .iter()
            .filter(|e| matches!(e, SegmenterEvent::SpeechEnded { .. }))
            .count();
        let discarded_count = events
            .iter()
            .filter(|e| matches!(e, SegmenterEvent::CandidateDiscarded { .. }))
            .count();
        eprintln!("VAD EVENT COUNTS: started={started_count} ended={ended_count} discarded={discarded_count}");
        eprintln!(
            "SILERO frames={} max_prob={max_prob:.3} avg_infer_ms={:.3} silence_max={silence_max:.3}",
            vad.frames(),
            vad.total_inference_ms() / vad.frames() as f64
        );
        assert!(max_prob > 0.7, "speech probabilities too low: {max_prob}");
        assert!(
            events
                .iter()
                .any(|e| matches!(e, SegmenterEvent::SpeechStarted { .. })),
            "expected at least one speech start"
        );
        let final_events = seg.flush(UtteranceEndReason::Stopped);
        let flush_started = final_events
            .iter()
            .filter(|e| matches!(e, SegmenterEvent::SpeechStarted { .. }))
            .count();
        let flush_ended = final_events
            .iter()
            .filter(|e| matches!(e, SegmenterEvent::SpeechEnded { .. }))
            .count();
        eprintln!("VAD FLUSH COUNTS: started={flush_started} ended={flush_ended}");
        assert!(events
            .iter()
            .chain(final_events.iter())
            .any(|e| matches!(e, SegmenterEvent::SpeechEnded { .. })));
        assert!(
            vad.total_inference_ms() / (vad.frames() as f64) < 30.0,
            "VAD inference too slow for real-time"
        );
    }
}
