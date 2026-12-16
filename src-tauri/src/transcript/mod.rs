use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub const ENGINE_NAME: &str = "nemo-speech";
pub const EVENT_SOURCE_NATIVE: &str = "native";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptWord {
    pub text: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub confidence: Option<f32>,
}

/// Unified transcript event emitted by Rust (authoritative state) to the frontend.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptEvent {
    pub seq: u64,
    pub session_id: String,
    pub stream_id: String,
    pub segment_id: String,
    pub segment_index: u32,
    pub revision: u64,
    pub is_final: bool,
    pub text: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub words: Option<Vec<TranscriptWord>>,
    pub confidence: Option<f32>,
    pub engine: String,
    pub model_id: String,
    /// Manually selected recognition language active for this session
    /// (`en`, `zh-CN`, …).
    #[serde(default)]
    pub recognition_language: Option<String>,
    pub source: String,
    pub emitted_at_ms: u64,
}

#[derive(Debug, Clone)]
struct OpenSegment {
    segment_id: String,
    segment_index: u32,
    revision: u64,
    text: String,
    start_ms: u64,
    end_ms: u64,
}

/// Rust-owned transcript state for one test transcription session.
///
/// Native Nemotron streaming results are cumulative for the current stream: partial
/// results carry the full provisional hypothesis, and the final result carries the
/// confirmed transcript plus word timings. The frontend only renders the events;
/// segment identity, revisions, provisional/confirmed separation, deduplication, and
/// timestamp assignment all happen here.
pub struct TranscriptSession {
    pub session_id: String,
    pub stream_id: String,
    pub model_id: String,
    pub engine: String,
    recognition_language: String,
    seq: u64,
    next_segment_index: u32,
    committed_end_ms: u64,
    open: Option<OpenSegment>,
    finals: Vec<TranscriptEvent>,
}

impl TranscriptSession {
    #[cfg(test)]
    pub fn new(
        session_id: impl Into<String>,
        stream_id: impl Into<String>,
        model_id: impl Into<String>,
    ) -> Self {
        Self::with_recognition_language(
            session_id,
            stream_id,
            model_id,
            crate::language::DEFAULT_RECOGNITION_LANGUAGE,
        )
    }

    pub fn with_recognition_language(
        session_id: impl Into<String>,
        stream_id: impl Into<String>,
        model_id: impl Into<String>,
        recognition_language: impl Into<String>,
    ) -> Self {
        let language: String = recognition_language.into();
        Self {
            session_id: session_id.into(),
            stream_id: stream_id.into(),
            model_id: model_id.into(),
            engine: ENGINE_NAME.to_string(),
            recognition_language: crate::language::sanitize_recognition_language(&language),
            seq: 0,
            next_segment_index: 0,
            committed_end_ms: 0,
            open: None,
            finals: Vec::new(),
        }
    }

    #[cfg(test)]
    pub fn finals(&self) -> &[TranscriptEvent] {
        &self.finals
    }

    #[cfg(test)]
    pub fn provisional_text(&self) -> Option<&str> {
        self.open.as_ref().map(|segment| segment.text.as_str())
    }

    fn next_seq(&mut self) -> u64 {
        self.seq += 1;
        self.seq
    }

    /// Advance the session timeline to the start of a new utterance/stream.
    /// Used by the live pipeline so provisional segments start at the global
    /// utterance offset instead of immediately after the previous final.
    pub fn advance_timeline_to(&mut self, ms: u64) {
        if self.open.is_none() {
            self.committed_end_ms = self.committed_end_ms.max(ms);
        }
    }

    pub fn apply_partial(
        &mut self,
        text: &str,
        audio_processed_ms: u64,
    ) -> Option<TranscriptEvent> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }

        if let Some(open) = self.open.as_mut() {
            // Skip identical partials to avoid event spam.
            if open.text == text {
                open.end_ms = open.end_ms.max(audio_processed_ms);
                return None;
            }
            open.text = text.to_string();
            open.revision += 1;
            open.end_ms = open.end_ms.max(audio_processed_ms);
            let snapshot = open.clone();
            return Some(self.event_from_open(&snapshot, None, None));
        }

        // A final with the exact same text as a duplicate partial that arrives after it
        // is ignored (guards against duplicate flush paths).
        if self
            .finals
            .last()
            .map(|last| last.text == text)
            .unwrap_or(false)
        {
            return None;
        }

        let segment = OpenSegment {
            segment_id: uuid::Uuid::new_v4().to_string(),
            segment_index: self.next_segment_index,
            revision: 1,
            text: text.to_string(),
            start_ms: self.committed_end_ms,
            end_ms: audio_processed_ms.max(self.committed_end_ms),
        };
        self.next_segment_index += 1;
        let event = self.event_from_open(&segment, None, None);
        self.open = Some(segment);
        Some(event)
    }

    pub fn apply_final(
        &mut self,
        text: &str,
        audio_processed_ms: u64,
        words: Vec<TranscriptWord>,
        confidence: Option<f32>,
    ) -> Option<TranscriptEvent> {
        let text = text.trim();
        let open = self.open.take();

        // Duplicate final without an open partial (e.g. finish called twice): ignore.
        if open.is_none()
            && self
                .finals
                .last()
                .map(|last| last.text == text)
                .unwrap_or(false)
        {
            return None;
        }

        let final_text = if text.is_empty() {
            match open.as_ref() {
                Some(segment) if !segment.text.is_empty() => segment.text.clone(),
                _ => return None,
            }
        } else {
            text.to_string()
        };

        let (segment_id, segment_index, revision, default_start) = match open {
            Some(segment) => (
                segment.segment_id,
                segment.segment_index,
                segment.revision + 1,
                segment.start_ms,
            ),
            None => {
                let index = self.next_segment_index;
                self.next_segment_index += 1;
                (
                    uuid::Uuid::new_v4().to_string(),
                    index,
                    1,
                    self.committed_end_ms,
                )
            }
        };

        let word_start = words.first().map(|w| w.start_ms);
        let word_end = words.last().map(|w| w.end_ms);
        let start_ms = word_start
            .unwrap_or(default_start)
            .max(default_start.min(word_start.unwrap_or(default_start)));
        let end_ms = word_end
            .unwrap_or_else(|| audio_processed_ms.max(start_ms))
            .max(start_ms);

        let event = TranscriptEvent {
            seq: self.next_seq(),
            session_id: self.session_id.clone(),
            stream_id: self.stream_id.clone(),
            segment_id,
            segment_index,
            revision,
            is_final: true,
            text: final_text.clone(),
            start_ms,
            end_ms,
            words: if words.is_empty() { None } else { Some(words) },
            confidence: normalize_confidence(confidence),
            engine: self.engine.clone(),
            model_id: self.model_id.clone(),
            recognition_language: Some(self.recognition_language.clone()),
            source: EVENT_SOURCE_NATIVE.to_string(),
            emitted_at_ms: now_ms(),
        };

        self.committed_end_ms = self.committed_end_ms.max(end_ms);
        self.finals.push(event.clone());
        Some(event)
    }

    fn event_from_open(
        &mut self,
        segment: &OpenSegment,
        words: Option<Vec<TranscriptWord>>,
        confidence: Option<f32>,
    ) -> TranscriptEvent {
        TranscriptEvent {
            seq: self.next_seq(),
            session_id: self.session_id.clone(),
            stream_id: self.stream_id.clone(),
            segment_id: segment.segment_id.clone(),
            segment_index: segment.segment_index,
            revision: segment.revision,
            is_final: false,
            text: segment.text.clone(),
            start_ms: segment.start_ms,
            end_ms: segment.end_ms.max(segment.start_ms),
            words,
            confidence: normalize_confidence(confidence),
            engine: self.engine.clone(),
            model_id: self.model_id.clone(),
            recognition_language: Some(self.recognition_language.clone()),
            source: EVENT_SOURCE_NATIVE.to_string(),
            emitted_at_ms: now_ms(),
        }
    }
}

fn normalize_confidence(value: Option<f32>) -> Option<f32> {
    value
        .filter(|v| v.is_finite() && *v > 0.0)
        .map(|v| v.clamp(0.0, 1.0))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> TranscriptSession {
        TranscriptSession::new("session-1", "stream-1", "nemotron")
    }

    #[test]
    fn partials_reuse_segment_and_increment_revision() {
        let mut s = session();
        let p1 = s.apply_partial("For a", 500).expect("p1");
        assert!(!p1.is_final);
        assert_eq!(p1.revision, 1);
        assert_eq!(p1.segment_index, 0);
        assert_eq!(p1.start_ms, 0);
        assert_eq!(p1.end_ms, 500);
        assert_eq!(p1.engine, "nemo-speech");
        assert_eq!(p1.model_id, "nemotron");
        assert_eq!(p1.source, "native");

        // Identical partial is suppressed, but end timestamp may advance internally.
        assert!(s.apply_partial("For a", 700).is_none());

        let p2 = s.apply_partial("For a full hour", 1200).expect("p2");
        assert_eq!(p2.segment_id, p1.segment_id);
        assert_eq!(p2.revision, 2);
        assert_eq!(p2.segment_index, 0);
        assert!(p2.seq > p1.seq);
    }

    #[test]
    fn final_is_immutable_and_duplicate_final_is_ignored() {
        let mut s = session();
        let p = s.apply_partial("For a full hour", 1000).expect("partial");
        let words = vec![
            TranscriptWord {
                text: "For".into(),
                start_ms: 240,
                end_ms: 400,
                confidence: Some(0.9),
            },
            TranscriptWord {
                text: "hour".into(),
                start_ms: 880,
                end_ms: 1100,
                confidence: None,
            },
        ];
        let f = s
            .apply_final("For a full hour.", 1100, words.clone(), Some(0.0))
            .expect("final");
        assert!(f.is_final);
        assert_eq!(f.segment_id, p.segment_id);
        assert_eq!(f.revision, 2);
        assert_eq!(f.start_ms, 240);
        assert_eq!(f.end_ms, 1100);
        assert_eq!(f.confidence, None); // zero confidence treated as unavailable
        assert_eq!(f.words.as_ref().map(Vec::len), Some(2));

        // Duplicate final (e.g. finish path repeated) produces no second event.
        assert!(s
            .apply_final("For a full hour.", 1100, words, None)
            .is_none());
        assert_eq!(s.finals().len(), 1);
        assert_eq!(s.finals()[0].text, "For a full hour.");
        assert!(s.provisional_text().is_none());
    }

    #[test]
    fn partial_after_final_starts_new_segment_with_offset() {
        let mut s = session();
        assert!(s.apply_partial("first utterance", 1000).is_some());
        let f1 = s
            .apply_final("first utterance.", 1100, vec![], None)
            .expect("f1");
        assert_eq!(f1.start_ms, 0);
        assert_eq!(f1.end_ms, 1100);
        let p2 = s.apply_partial("second utterance", 2500).expect("p2");
        assert_ne!(p2.segment_id, f1.segment_id);
        assert_eq!(p2.segment_index, 1);
        assert_eq!(p2.start_ms, 1100);
        assert_eq!(p2.revision, 1);
        let f2 = s
            .apply_final("second utterance.", 2600, vec![], None)
            .expect("f2");
        assert_eq!(f2.segment_index, 1);
        assert_eq!(s.finals().len(), 2);
        assert_eq!(s.finals()[0].text, "first utterance.");
    }

    #[test]
    fn final_without_partial_uses_words_or_audio_timestamps() {
        let mut s = session();
        let words = vec![TranscriptWord {
            text: "Hello".into(),
            start_ms: 100,
            end_ms: 350,
            confidence: None,
        }];
        let f = s
            .apply_final(" Hello ", 400, words, Some(0.95))
            .expect("final");
        assert_eq!(f.text, "Hello");
        assert_eq!(f.start_ms, 100);
        assert_eq!(f.end_ms, 350);
        assert_eq!(f.confidence, Some(0.95));
        assert!(s.apply_partial("   ", 500).is_none());
    }

    #[test]
    fn event_serialization_contains_required_fields() {
        let mut s = session();
        let p = s.apply_partial("For a", 500).expect("p");
        let value = serde_json::to_value(&p).expect("json");
        for key in [
            "sessionId",
            "streamId",
            "segmentId",
            "revision",
            "text",
            "startMs",
            "endMs",
            "isFinal",
            "engine",
            "modelId",
            "recognitionLanguage",
            "source",
        ] {
            assert!(value.get(key).is_some(), "missing {key}");
        }
        assert_eq!(value["isFinal"], false);
        assert_eq!(value["recognitionLanguage"], "en");
        assert!(value.get("detectedLanguage").is_none());
        let decoded: TranscriptEvent = serde_json::from_value(value).expect("decode");
        assert_eq!(decoded, p);
    }

    #[test]
    fn manual_recognition_language_is_recorded_and_legacy_auto_falls_back_to_english() {
        let mut manual = TranscriptSession::with_recognition_language(
            "s-manual",
            "stream",
            "nemotron-3.5-asr-streaming-0.6b-q8_0",
            "zh-CN",
        );
        let partial = manual.apply_partial("你好", 400).expect("manual partial");
        assert_eq!(partial.recognition_language.as_deref(), Some("zh-CN"));
        let final_event = manual
            .apply_final("你好。", 800, vec![], None)
            .expect("manual final");
        assert_eq!(final_event.recognition_language.as_deref(), Some("zh-CN"));
        let value = serde_json::to_value(&final_event).expect("json");
        assert!(value.get("detectedLanguage").is_none());

        // A legacy/removed value is sanitized to the English default and never stored.
        let mut legacy = TranscriptSession::with_recognition_language(
            "s-legacy",
            "stream",
            "nemotron-streaming-en-0.6b-q8_0",
            "auto",
        );
        let event = legacy.apply_partial("Hello", 400).expect("legacy partial");
        assert_eq!(event.recognition_language.as_deref(), Some("en"));
    }

    #[test]
    fn advance_timeline_offsets_next_utterance_partials_and_preserves_global_time() {
        let mut s = session();
        s.advance_timeline_to(300);
        let p1 = s.apply_partial("first", 700).expect("p1");
        assert_eq!(p1.start_ms, 300);
        let f1 = s.apply_final("first.", 800, vec![], None).expect("f1");
        assert_eq!(f1.end_ms, 800);
        s.advance_timeline_to(2_400);
        let p2 = s.apply_partial("second", 2_800).expect("p2");
        assert_eq!(p2.start_ms, 2_400);
        assert_eq!(p2.segment_index, 1);
        let words = vec![TranscriptWord {
            text: "second".into(),
            start_ms: 2_480,
            end_ms: 2_720,
            confidence: Some(1.0),
        }];
        let f2 = s.apply_final("second.", 2_800, words, None).expect("f2");
        assert_eq!(f2.start_ms, 2_480);
        assert_eq!(f2.end_ms, 2_720);
    }
}
