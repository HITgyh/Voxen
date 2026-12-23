//! Local transcript export renderers (TXT, SRT, VTT, JSON) and safe file writing.
//!
//! Recognized segment text is preserved verbatim (only whitespace around
//! segments and format-specific escaping are handled by each renderer).

use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::platform::now_ms;
use crate::storage::SessionDetail;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    Txt,
    Srt,
    Vtt,
    Json,
}

impl ExportFormat {
    pub fn extension(self) -> &'static str {
        match self {
            ExportFormat::Txt => "txt",
            ExportFormat::Srt => "srt",
            ExportFormat::Vtt => "vtt",
            ExportFormat::Json => "json",
        }
    }

    pub fn dialog_filter(self) -> &'static str {
        match self {
            ExportFormat::Txt => "Plain text transcript",
            ExportFormat::Srt => "SubRip subtitles",
            ExportFormat::Vtt => "WebVTT subtitles",
            ExportFormat::Json => "JSON transcript",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct ExportOptions {
    pub include_metadata: bool,
    pub include_timestamps: bool,
    /// When translation is enabled, append associated translated text without
    /// replacing original transcript text.
    #[serde(default)]
    pub include_translation: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            include_metadata: true,
            include_timestamps: true,
            include_translation: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExportReceipt {
    pub path: String,
    pub format: ExportFormat,
    pub bytes_written: u64,
}

/// Project a disposable database snapshot, never the stored transcript.
/// Missing translations keep their original cue, including timestamps.
pub fn select_export_content(
    detail: &mut SessionDetail,
    mode: crate::settings::TranslationDisplayMode,
) -> bool {
    use crate::settings::TranslationDisplayMode::*;
    for segment in &mut detail.segments {
        let Some(text) = segment
            .translated_text
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
        else {
            continue;
        };
        match mode {
            Translation => {
                segment.text = text.to_owned();
                segment.raw_text = segment.text.clone();
                segment.edited_text = None;
                segment.corrected_text = None;
                segment.words.clear();
                segment.is_edited = false;
                segment.text_source = "translation".to_owned();
            }
            Bilingual if text == segment.text.trim() => segment.translated_text = None,
            _ => {}
        }
    }
    mode == Bilingual
}

/// Render a transcript into the requested text format.
pub fn render_export(
    detail: &SessionDetail,
    format: ExportFormat,
    options: &ExportOptions,
) -> String {
    match format {
        ExportFormat::Txt => render_txt_with_translation(detail, options),
        ExportFormat::Srt => render_srt_with_translation(detail, options.include_translation),
        ExportFormat::Vtt => render_vtt_with_translation(detail, options.include_translation),
        ExportFormat::Json => {
            render_json_with_translation(detail, now_ms() as i64, options.include_translation)
        }
    }
}

pub fn format_srt_timestamp(ms: i64) -> String {
    let millis = ms.max(0);
    let hours = millis / 3_600_000;
    let minutes = (millis % 3_600_000) / 60_000;
    let seconds = (millis % 60_000) / 1000;
    let remainder = millis % 1000;
    format!("{hours:02}:{minutes:02}:{seconds:02},{remainder:03}")
}

pub fn format_vtt_timestamp(ms: i64) -> String {
    let millis = ms.max(0);
    let hours = millis / 3_600_000;
    let minutes = (millis % 3_600_000) / 60_000;
    let seconds = (millis % 60_000) / 1000;
    let remainder = millis % 1000;
    format!("{hours:02}:{minutes:02}:{seconds:02}.{remainder:03}")
}

pub fn format_clock_ms(ms: i64) -> String {
    let millis = ms.max(0);
    let hours = millis / 3_600_000;
    let minutes = (millis % 3_600_000) / 60_000;
    let seconds = (millis % 60_000) / 1000;
    let remainder = millis % 1000;
    format!("{hours:02}:{minutes:02}:{seconds:02}.{remainder:03}")
}

/// Format epoch milliseconds as an ISO-8601 UTC timestamp with milliseconds.
pub fn format_iso_utc(epoch_ms: i64) -> String {
    let ms = epoch_ms.max(0);
    let total_seconds = ms / 1000;
    let millis = ms % 1000;
    let days = total_seconds / 86_400;
    let seconds_of_day = total_seconds % 86_400;
    let hour = seconds_of_day / 3600;
    let minute = (seconds_of_day % 3600) / 60;
    let second = seconds_of_day % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { year + 1 } else { year };
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}

fn status_label(status: crate::storage::SessionStatus) -> &'static str {
    match status {
        crate::storage::SessionStatus::Created => "created",
        crate::storage::SessionStatus::Recording => "recording",
        crate::storage::SessionStatus::Stopping => "stopping",
        crate::storage::SessionStatus::Completed => "completed",
        crate::storage::SessionStatus::Interrupted => "interrupted",
        crate::storage::SessionStatus::Failed => "failed",
    }
}

#[cfg(test)]
pub fn render_txt(detail: &SessionDetail, options: &ExportOptions) -> String {
    render_txt_with_translation(
        detail,
        &ExportOptions {
            include_translation: false,
            ..options.clone()
        },
    )
}

pub fn render_txt_with_translation(detail: &SessionDetail, options: &ExportOptions) -> String {
    let mut out = String::new();
    if options.include_metadata {
        let session = &detail.session;
        out.push_str("Voxen Transcript\n");
        out.push_str(&format!("Title: {}\n", session.title));
        if let Some(description) = session.description.as_deref() {
            out.push_str(&format!("Description: {description}\n"));
        }
        if !session.tags.is_empty() {
            out.push_str(&format!("Tags: {}\n", session.tags.join(", ")));
        }
        if let Some(device) = &session.source_microphone {
            out.push_str(&format!("Microphone: {device}\n"));
        }
        if let Some(source) = session.source_application.as_deref() {
            out.push_str(&format!("Source application: {source}\n"));
        }
        if let Some(pid) = session.source_process_id {
            out.push_str(&format!("Source process id: {pid}\n"));
        }
        if let Some(executable) = session.source_executable.as_deref() {
            out.push_str(&format!("Source executable: {executable}\n"));
        }
        if let Some(model) = session.model_id.as_deref() {
            out.push_str(&format!("Model: {model}\n"));
        }
        if let Some(language) = session.recognition_language.as_deref() {
            out.push_str(&format!("Recognition language: {language}\n"));
        }
        if let Some(engine) = session.engine_id.as_deref() {
            out.push_str(&format!("Engine: {engine}\n"));
        }
        out.push_str(&format!(
            "Started: {}\n",
            format_iso_utc(session.started_at)
        ));
        if let Some(ended) = session.ended_at {
            out.push_str(&format!("Ended: {}\n", format_iso_utc(ended)));
        }
        if let Some(duration) = session.duration_ms {
            out.push_str(&format!("Duration: {}\n", format_clock_ms(duration)));
        }
        out.push_str(&format!("Status: {}\n", status_label(session.status)));
        out.push_str(&format!("Segments: {}\n", detail.segments.len()));
        out.push_str(&format!("Words: {}\n", session.word_count));
        out.push('\n');
    }
    let mut blocks: Vec<String> = Vec::new();
    for segment in &detail.segments {
        let mut block = if options.include_timestamps {
            format!(
                "[{} - {}] {}",
                format_clock_ms(segment.start_ms),
                format_clock_ms(segment.end_ms),
                segment.text
            )
        } else {
            segment.text.clone()
        };
        if options.include_translation {
            if let Some(translated) = segment
                .translated_text
                .as_deref()
                .map(str::trim)
                .filter(|text| !text.is_empty())
            {
                block.push_str("\nTranslation: ");
                block.push_str(translated);
            }
        }
        blocks.push(block);
    }
    if !blocks.is_empty() {
        out.push_str(&blocks.join("\n\n"));
        out.push('\n');
    } else if options.include_metadata {
        // Metadata-only export keeps the trailing newline already present.
    }
    out
}

#[cfg(test)]
pub fn render_srt(detail: &SessionDetail) -> String {
    render_srt_with_translation(detail, false)
}

pub fn render_srt_with_translation(detail: &SessionDetail, include_translation: bool) -> String {
    let mut out = String::new();
    for (index, segment) in detail.segments.iter().enumerate() {
        out.push_str(&format!("{}\n", index + 1));
        out.push_str(&format!(
            "{} --> {}\n",
            format_srt_timestamp(segment.start_ms),
            format_srt_timestamp(segment.end_ms)
        ));
        out.push_str(&segment.text);
        if include_translation {
            if let Some(translated) = segment
                .translated_text
                .as_deref()
                .map(str::trim)
                .filter(|text| !text.is_empty())
            {
                out.push('\n');
                out.push_str(translated);
            }
        }
        out.push_str("\n\n");
    }
    out
}

fn escape_vtt_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
pub fn render_vtt(detail: &SessionDetail) -> String {
    render_vtt_with_translation(detail, false)
}

pub fn render_vtt_with_translation(detail: &SessionDetail, include_translation: bool) -> String {
    let mut out = String::from("WEBVTT\n\n");
    for (index, segment) in detail.segments.iter().enumerate() {
        out.push_str(&format!("{}\n", index + 1));
        out.push_str(&format!(
            "{} --> {}\n",
            format_vtt_timestamp(segment.start_ms),
            format_vtt_timestamp(segment.end_ms)
        ));
        out.push_str(&escape_vtt_text(&segment.text));
        if include_translation {
            if let Some(translated) = segment
                .translated_text
                .as_deref()
                .map(str::trim)
                .filter(|text| !text.is_empty())
            {
                out.push('\n');
                out.push_str(&escape_vtt_text(translated));
            }
        }
        out.push_str("\n\n");
    }
    out
}

#[cfg(test)]
pub fn render_json(detail: &SessionDetail, exported_at_ms: i64) -> String {
    render_json_with_translation(detail, exported_at_ms, false)
}

pub fn render_json_with_translation(
    detail: &SessionDetail,
    exported_at_ms: i64,
    include_translation: bool,
) -> String {
    let session = &detail.session;
    let segments: Vec<serde_json::Value> = detail
        .segments
        .iter()
        .map(|segment| {
            let mut value = serde_json::json!({
                "id": segment.id,
                "segmentIndex": segment.segment_index,
                "text": segment.text,
                "rawText": segment.raw_text,
                "correctedText": segment.corrected_text,
                "editedText": segment.edited_text,
                "isEdited": segment.is_edited,
                "textSource": segment.text_source,
                "startMs": segment.start_ms,
                "endMs": segment.end_ms,
                "createdAt": segment.created_at,
                "words": segment.words.iter().map(|word| {
                    serde_json::json!({
                        "id": word.id,
                        "wordIndex": word.word_index,
                        "text": word.text,
                        "startMs": word.start_ms,
                        "endMs": word.end_ms,
                        "confidence": word.confidence,
                    })
                }).collect::<Vec<_>>(),
            });
            if include_translation {
                if let Some(translated) = segment
                    .translated_text
                    .as_deref()
                    .map(str::trim)
                    .filter(|text| !text.is_empty())
                {
                    value["translatedText"] = serde_json::Value::String(translated.to_string());
                }
            }
            value
        })
        .collect();
    let document = serde_json::json!({
        "schemaVersion": 1,
        "exportedAtMs": exported_at_ms,
        "exportedAtIso": format_iso_utc(exported_at_ms),
        "session": {
            "id": session.id,
            "title": session.title,
            "description": session.description,
            "tags": session.tags,
            "sourceApplication": session.source_application,
            "sourceMicrophone":session.source_microphone,
            "sourceProcessId": session.source_process_id,
            "sourceExecutable": session.source_executable,
            "modelId": session.model_id,
            "recognitionLanguage": session.recognition_language,
            "engineId": session.engine_id,
            "startedAt": session.started_at,
            "startedAtIso": format_iso_utc(session.started_at),
            "endedAt": session.ended_at,
            "durationMs": session.duration_ms,
            "status": session.status,
            "segmentCount": session.segment_count,
            "wordCount": session.word_count,
            "createdAt": session.created_at,
            "updatedAt": session.updated_at,
        },
        "segments": segments,
    });
    serde_json::to_string_pretty(&document).unwrap_or_else(|_| "{}".to_string())
}

pub fn sanitize_filename_component(input: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in input.chars() {
        if ch.is_alphanumeric() || ch == '_' {
            out.push(ch);
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "session".to_string()
    } else {
        trimmed
            .chars()
            .take(60)
            .collect::<String>()
            .trim_matches('-')
            .to_string()
    }
}

pub fn suggested_filename(detail: &SessionDetail, format: ExportFormat) -> String {
    let title = sanitize_filename_component(&detail.session.title);
    let stamp = format_iso_utc(detail.session.started_at)
        .get(0..16)
        .unwrap_or("session")
        .replace([':', '-'], "")
        .replace('T', "-");
    format!("voxen-{title}-{stamp}.{}", format.extension())
}

/// Write UTF-8 content to a new file without ever overwriting an existing one.
pub fn write_export_file(path: &Path, content: &str) -> Result<u64, AppError> {
    let mut file = match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            return Err(AppError::new(
                "export_destination_exists",
                format!(
                    "The destination {} already exists. Choose a different file name; existing files are never overwritten.",
                    path.display()
                ),
            ));
        }
        Err(error) => return Err(AppError::io("Failed to create export file", error)),
    };
    let bytes = content.as_bytes();
    if let Err(error) = file.write_all(bytes).and_then(|_| file.flush()) {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(AppError::io("Failed to write export file", error));
    }
    Ok(bytes.len() as u64)
}

pub fn export_to_path(
    detail: &SessionDetail,
    format: ExportFormat,
    options: &ExportOptions,
    path: &Path,
) -> Result<ExportReceipt, AppError> {
    let content = render_export(detail, format, options);
    let bytes_written = write_export_file(path, &content)?;
    Ok(ExportReceipt {
        path: path.to_string_lossy().to_string(),
        format,
        bytes_written,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{
        SessionStatus, SessionSummary, TranscriptSegmentRecord, TranscriptWordRecord,
    };

    fn sample_detail() -> SessionDetail {
        SessionDetail {
            session: SessionSummary {
                id: "sess-1".to_string(),
                title: "Chrome — 测试 & \"quotes\"".to_string(),
                description: Some("Recorded lecture notes".to_string()),
                tags: vec!["lecture".to_string(), "ai".to_string()],
                source_application: Some("chrome".to_string()),
                source_process_id: Some(4242),
                source_microphone: None,
                source_executable: Some("C:\\Program Files\\Chrome\\chrome.exe".to_string()),
                started_at: 1_700_000_000_000,
                ended_at: Some(1_700_000_012_500),
                duration_ms: Some(12_500),
                model_id: Some("nemotron-streaming-en-0.6b-q8_0".to_string()),
                recognition_language: Some("ja".to_string()),
                // Legacy v4 column value kept for historical rows; not exported.
                detected_language: Some("ja".to_string()),
                engine_id: Some("nemo-speech".to_string()),
                status: SessionStatus::Completed,
                segment_count: 2,
                word_count: 3,
                preview: "Hello world".to_string(),
                created_at: 1_700_000_000_000,
                updated_at: 1_700_000_013_000,
            },
            segments: vec![
                TranscriptSegmentRecord {
                    id: "seg-1".to_string(),
                    segment_index: 0,
                    text: "Hello world & <friends>".to_string(),
                    start_ms: 200,
                    end_ms: 1_500,
                    created_at: 1_700_000_001_000,
                    raw_text: "Hello world & <friends>".to_string(),
                    corrected_text: None,
                    edited_text: None,
                    is_edited: false,
                    text_source: "original".to_string(),
                    translated_text: None,
                    words: vec![
                        TranscriptWordRecord {
                            id: "seg-1:0".to_string(),
                            word_index: 0,
                            text: "Hello".to_string(),
                            start_ms: 200,
                            end_ms: 700,
                            confidence: Some(0.98),
                        },
                        TranscriptWordRecord {
                            id: "seg-1:1".to_string(),
                            word_index: 1,
                            text: "world".to_string(),
                            start_ms: 800,
                            end_ms: 1_500,
                            confidence: None,
                        },
                    ],
                },
                TranscriptSegmentRecord {
                    id: "seg-2".to_string(),
                    segment_index: 1,
                    text: "Café déjà vu — 日本語".to_string(),
                    start_ms: 3_599_999,
                    end_ms: 3_600_001,
                    created_at: 1_700_000_002_000,
                    raw_text: "Café déjà vu — 日本語".to_string(),
                    corrected_text: None,
                    edited_text: None,
                    is_edited: false,
                    text_source: "original".to_string(),
                    translated_text: None,
                    words: vec![TranscriptWordRecord {
                        id: "seg-2:0".to_string(),
                        word_index: 0,
                        text: "Café".to_string(),
                        start_ms: 3_599_999,
                        end_ms: 3_600_001,
                        confidence: Some(0.5),
                    }],
                },
            ],
        }
    }

    #[test]
    fn timestamp_formatting_boundaries() {
        assert_eq!(format_srt_timestamp(0), "00:00:00,000");
        assert_eq!(format_srt_timestamp(999), "00:00:00,999");
        assert_eq!(format_srt_timestamp(1_000), "00:00:01,000");
        assert_eq!(format_srt_timestamp(59_999), "00:00:59,999");
        assert_eq!(format_srt_timestamp(60_000), "00:01:00,000");
        assert_eq!(format_srt_timestamp(3_599_999), "00:59:59,999");
        assert_eq!(format_srt_timestamp(3_600_000), "01:00:00,000");
        assert_eq!(format_srt_timestamp(86_400_000), "24:00:00,000");
        assert_eq!(format_srt_timestamp(-5), "00:00:00,000");
        assert_eq!(format_vtt_timestamp(1_200), "00:00:01.200");
        assert_eq!(format_vtt_timestamp(3_600_001), "01:00:00.001");
        assert_eq!(format_clock_ms(65_432), "00:01:05.432");
        assert_eq!(format_iso_utc(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(
            format_iso_utc(1_700_000_000_000),
            "2023-11-14T22:13:20.000Z"
        );
        assert_eq!(
            format_iso_utc(1_700_000_000_999),
            "2023-11-14T22:13:20.999Z"
        );
        // Leap day boundary.
        assert_eq!(
            format_iso_utc(1_709_164_800_000),
            "2024-02-29T00:00:00.000Z"
        );
    }

    #[test]
    fn txt_export_includes_metadata_timestamps_and_preserves_text() {
        let detail = sample_detail();
        let with_all = render_txt(&detail, &ExportOptions::default());
        assert!(with_all.starts_with("Voxen Transcript\n"));
        assert!(with_all.contains("Title: Chrome — 测试 & \"quotes\"\n"));
        assert!(with_all.contains("Source application: chrome\n"));
        assert!(with_all.contains("Source process id: 4242\n"));
        assert!(with_all.contains("Model: nemotron-streaming-en-0.6b-q8_0\n"));
        assert!(with_all.contains("Recognition language: ja\n"));
        assert!(!with_all.contains("Detected language"));
        assert!(with_all.contains("Engine: nemo-speech\n"));
        assert!(with_all.contains("Duration: 00:00:12.500\n"));
        assert!(with_all.contains("Status: completed\n"));
        assert!(with_all.contains("Segments: 2\n"));
        assert!(with_all.contains("Words: 3\n"));
        assert!(with_all.contains("[00:00:00.200 - 00:00:01.500] Hello world & <friends>\n"));
        assert!(with_all.contains("[00:59:59.999 - 01:00:00.001] Café déjà vu — 日本語\n"));
        assert!(with_all.ends_with('\n'));

        let plain = render_txt(
            &detail,
            &ExportOptions {
                include_metadata: false,
                include_timestamps: false,
                ..ExportOptions::default()
            },
        );
        assert_eq!(plain, "Hello world & <friends>\n\nCafé déjà vu — 日本語\n");
        assert!(!plain.contains("Title:"));

        let meta_only = render_txt(
            &detail,
            &ExportOptions {
                include_metadata: true,
                include_timestamps: false,
                ..ExportOptions::default()
            },
        );
        assert!(meta_only.contains("Title:"));
        assert!(meta_only.contains("Hello world & <friends>"));
        assert!(!meta_only.contains("[00:00:00.200"));
    }

    #[test]
    fn srt_export_has_standard_cues_and_unicode() {
        let srt = render_srt(&sample_detail());
        let expected = "1\n00:00:00,200 --> 00:00:01,500\nHello world & <friends>\n\n2\n00:59:59,999 --> 01:00:00,001\nCafé déjà vu — 日本語\n\n";
        assert_eq!(srt, expected);
        assert_eq!(
            render_srt(&SessionDetail {
                session: sample_detail().session,
                segments: vec![],
            }),
            ""
        );
    }

    #[test]
    fn vtt_export_has_header_cues_and_escaped_text() {
        let vtt = render_vtt(&sample_detail());
        assert!(vtt.starts_with("WEBVTT\n\n"));
        assert!(
            vtt.contains("1\n00:00:00.200 --> 00:00:01.500\nHello world &amp; &lt;friends&gt;\n")
        );
        assert!(vtt.contains("2\n00:59:59.999 --> 01:00:00.001\nCafé déjà vu — 日本語\n"));
        let empty = render_vtt(&SessionDetail {
            session: sample_detail().session,
            segments: vec![],
        });
        assert_eq!(empty, "WEBVTT\n\n");
    }

    #[test]
    fn json_export_contains_metadata_segments_words_and_unicode() {
        let detail = sample_detail();
        let json = render_json(&detail, 1_700_000_100_000);
        let value: serde_json::Value = serde_json::from_str(&json).expect("valid json");
        assert_eq!(value["schemaVersion"], 1);
        assert_eq!(value["exportedAtMs"], 1_700_000_100_000i64);
        assert_eq!(value["exportedAtIso"], "2023-11-14T22:15:00.000Z");
        assert_eq!(value["session"]["id"], "sess-1");
        assert_eq!(value["session"]["title"], "Chrome — 测试 & \"quotes\"");
        assert_eq!(value["session"]["sourceApplication"], "chrome");
        assert_eq!(value["session"]["sourceProcessId"], 4242);
        assert_eq!(
            value["session"]["modelId"],
            "nemotron-streaming-en-0.6b-q8_0"
        );
        assert_eq!(value["session"]["recognitionLanguage"], "ja");
        assert!(value["session"].get("detectedLanguage").is_none());
        assert_eq!(value["session"]["engineId"], "nemo-speech");
        assert_eq!(value["session"]["durationMs"], 12_500);
        assert_eq!(value["session"]["status"], "completed");
        assert_eq!(value["segments"][0]["text"], "Hello world & <friends>");
        assert_eq!(value["segments"][0]["startMs"], 200);
        assert_eq!(value["segments"][0]["words"][0]["text"], "Hello");
        assert_eq!(value["segments"][0]["words"][0]["startMs"], 200);
        assert_eq!(value["segments"][0]["words"][0]["confidence"], 0.98);
        assert!(value["segments"][0]["words"][1]["confidence"].is_null());
        assert_eq!(value["segments"][1]["text"], "Café déjà vu — 日本語");
    }

    #[test]
    fn exports_preserve_unicode_for_all_supported_recognition_languages_and_metadata() {
        let mut detail = sample_detail();
        detail.session.recognition_language = Some("zh-CN".to_string());
        detail.session.detected_language = Some("ja".to_string());
        detail.session.model_id = Some("nemotron-3.5-asr-streaming-0.6b-q8_0".to_string());
        let samples = [
            "Hello, world.",
            "你好，世界。",
            "こんにちは、世界。",
            "Hallo, Welt. Grüße aus Köln.",
            "Olá, mundo. São Paulo.",
            "Bonjour, le monde. Élève français.",
            "¡Hola, mundo! Español.",
            "안녕하세요, 세계.",
        ];
        detail.segments = samples
            .iter()
            .enumerate()
            .map(|(index, text)| TranscriptSegmentRecord {
                id: format!("seg-lang-{index}"),
                segment_index: index as i64,
                text: (*text).to_string(),
                start_ms: index as i64 * 1000,
                end_ms: index as i64 * 1000 + 800,
                created_at: 1_700_000_000_000,
                raw_text: (*text).to_string(),
                corrected_text: None,
                edited_text: None,
                is_edited: false,
                text_source: "original".to_string(),
                translated_text: None,
                words: vec![],
            })
            .collect();

        let txt = render_txt(&detail, &ExportOptions::default());
        for sample in samples {
            assert!(txt.contains(sample), "TXT missing {sample}");
        }
        assert!(txt.contains("Recognition language: zh-CN\n"));
        assert!(!txt.contains("Detected language"));

        let srt = render_srt(&detail);
        let vtt = render_vtt(&detail);
        for sample in samples {
            assert!(srt.contains(sample), "SRT missing {sample}");
            assert!(vtt.contains(sample), "VTT missing {sample}");
        }
        // VTT escaping still applies to ASCII markup characters while Unicode stays intact.
        assert!(vtt.starts_with("WEBVTT\n\n"));

        let json = render_json(&detail, 1_700_000_100_000);
        assert!(json.contains("한국어") || json.contains("안녕하세요, 세계."));
        let value: serde_json::Value = serde_json::from_str(&json).expect("json");
        assert_eq!(
            value["session"]["modelId"],
            "nemotron-3.5-asr-streaming-0.6b-q8_0"
        );
        assert_eq!(value["session"]["recognitionLanguage"], "zh-CN");
        assert!(value["session"].get("detectedLanguage").is_none());
        for (index, sample) in samples.iter().enumerate() {
            assert_eq!(value["segments"][index]["text"], *sample);
        }
    }

    #[test]
    fn write_export_file_never_overwrites_and_writes_utf8() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("transcript.txt");
        let detail = sample_detail();
        let receipt = export_to_path(&detail, ExportFormat::Txt, &ExportOptions::default(), &path)
            .expect("write");
        assert_eq!(receipt.path, path.to_string_lossy());
        assert_eq!(receipt.format, ExportFormat::Txt);
        let content = std::fs::read_to_string(&path).expect("utf8");
        assert!(content.contains("Café déjà vu — 日本語"));
        assert_eq!(receipt.bytes_written, content.len() as u64);

        let original = content.clone();
        let error = write_export_file(&path, "replacement").expect_err("must not overwrite");
        assert_eq!(error.code, "export_destination_exists");
        assert!(error.message.contains("never overwritten"));
        assert_eq!(std::fs::read_to_string(&path).expect("unchanged"), original);

        let json_path = dir.path().join("transcript.json");
        export_to_path(
            &detail,
            ExportFormat::Json,
            &ExportOptions::default(),
            &json_path,
        )
        .expect("json write");
        let raw = std::fs::read(&json_path).expect("bytes");
        // Valid UTF-8 with escaped control/quote characters.
        let parsed: serde_json::Value = serde_json::from_slice(&raw).expect("valid utf8 json");
        assert_eq!(parsed["segments"][1]["words"][0]["text"], "Café");
    }

    #[test]
    fn suggested_filename_is_sanitized_and_has_format_extension() {
        let detail = sample_detail();
        let name = suggested_filename(&detail, ExportFormat::Srt);
        assert!(name.starts_with("voxen-"));
        assert!(name.ends_with(".srt"));
        assert!(!name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']));
        assert!(name.contains("20231114-2213"));
        assert_eq!(sanitize_filename_component("  ???  "), "session");
        assert_eq!(sanitize_filename_component("A/B:C_D"), "A-B-C_D");
    }

    #[test]
    fn export_uses_selected_text_and_json_records_raw_corrected_and_edited_versions() {
        let mut detail = sample_detail();
        detail.segments[0].raw_text = "the transformer".to_string();
        detail.segments[0].corrected_text = Some("the Transformer".to_string());
        detail.segments[0].text = "the Transformer".to_string();
        detail.segments[0].text_source = "corrected".to_string();
        detail.segments[1].edited_text = Some("Edited segment".to_string());
        detail.segments[1].is_edited = true;
        detail.segments[1].text = "Edited segment".to_string();
        detail.segments[1].text_source = "edited".to_string();

        let txt = render_txt(&detail, &ExportOptions::default());
        assert!(txt.contains("the Transformer\n"));
        assert!(txt.contains("Edited segment\n"));
        assert!(txt.contains("Description: Recorded lecture notes\n"));
        assert!(txt.contains("Tags: lecture, ai\n"));
        let srt = render_srt(&detail);
        assert!(srt.contains("the Transformer\n"));
        let json = render_json(&detail, 1_700_000_000_000);
        let value: serde_json::Value = serde_json::from_str(&json).expect("json");
        assert_eq!(value["session"]["description"], "Recorded lecture notes");
        assert_eq!(value["session"]["tags"][0], "lecture");
        assert_eq!(value["segments"][0]["text"], "the Transformer");
        assert_eq!(value["segments"][0]["rawText"], "the transformer");
        assert_eq!(value["segments"][0]["correctedText"], "the Transformer");
        assert_eq!(value["segments"][0]["textSource"], "corrected");
        assert_eq!(value["segments"][1]["text"], "Edited segment");
        assert_eq!(value["segments"][1]["editedText"], "Edited segment");
        assert_eq!(value["segments"][1]["isEdited"], true);
        assert_eq!(value["segments"][1]["textSource"], "edited");

        // Selecting "Original ASR" rewrites effective text/timestamps metadata
        // through the storage layer; renderers simply use `text`.
        detail.segments[0].text = detail.segments[0].raw_text.clone();
        detail.segments[0].text_source = "original".to_string();
        detail.segments[1].text = detail.segments[1].raw_text.clone();
        detail.segments[1].text_source = "original".to_string();
        let original_txt = render_txt(
            &detail,
            &ExportOptions {
                include_metadata: false,
                include_timestamps: false,
                ..ExportOptions::default()
            },
        );
        assert!(original_txt.contains("the transformer"));
        assert!(!original_txt.contains("Edited segment"));
    }

    #[test]
    fn language_selection_preserves_cues_and_falls_back_for_missing_translations() {
        use crate::settings::TranslationDisplayMode::*;
        for mode in [Original, Bilingual, Translation] {
            let mut detail = sample_detail();
            detail.segments[0].text = "source-probe".into();
            detail.segments[0].raw_text = "source-probe".into();
            detail.segments[0].translated_text = Some("第一行\n第二行".into());
            detail.segments[1].text = "fallback-probe".into();
            let start = detail.segments[0].start_ms;
            let options = ExportOptions {
                include_translation: select_export_content(&mut detail, mode),
                ..Default::default()
            };
            assert_eq!(detail.segments[0].start_ms, start);
            for format in [
                ExportFormat::Txt,
                ExportFormat::Srt,
                ExportFormat::Vtt,
                ExportFormat::Json,
            ] {
                let output = render_export(&detail, format, &options);
                assert!(output.contains("fallback-probe"));
                assert_eq!(output.contains("source-probe"), mode != Translation);
                assert_eq!(output.contains("第二行"), mode != Original);
            }
        }
        let mut detail = sample_detail();
        detail.segments[0].text = "中文".into();
        detail.segments[0].translated_text = Some("中文".into());
        select_export_content(&mut detail, Bilingual);
        assert!(detail.segments[0].translated_text.is_none());
    }

    #[test]
    fn translation_export_is_opt_in_and_never_replaces_original_text() {
        let mut detail = sample_detail();
        detail.segments[0].translated_text = Some("你好，世界！".to_string());
        detail.segments[1].translated_text = Some("第二行".to_string());

        // Default/disabled behavior stays byte-identical to previous output.
        let default_options = ExportOptions::default();
        assert!(!default_options.include_translation);
        let txt_off = render_export(&detail, ExportFormat::Txt, &default_options);
        let srt_off = render_export(&detail, ExportFormat::Srt, &default_options);
        let vtt_off = render_export(&detail, ExportFormat::Vtt, &default_options);
        let json_off = render_export(&detail, ExportFormat::Json, &default_options);
        assert!(!txt_off.contains("Translation:"));
        assert!(!srt_off.contains("你好"));
        assert!(!vtt_off.contains("你好"));
        assert!(!json_off.contains("translatedText"));
        assert!(txt_off.contains("Hello world & <friends>"));
        assert!(srt_off.contains("Hello world & <friends>"));

        let options = ExportOptions {
            include_translation: true,
            ..ExportOptions::default()
        };
        let txt = render_export(&detail, ExportFormat::Txt, &options);
        assert!(txt.contains("Hello world & <friends>\nTranslation: 你好，世界！"));
        assert!(txt.contains("Café déjà vu — 日本語"));
        assert!(txt.contains("Translation: 第二行"));

        let srt = render_export(&detail, ExportFormat::Srt, &options);
        assert!(srt.contains("Hello world & <friends>\n你好，世界！\n\n"));
        assert!(srt.contains("Café déjà vu — 日本語\n第二行\n\n"));

        let vtt = render_export(&detail, ExportFormat::Vtt, &options);
        assert!(vtt.contains("Hello world &amp; &lt;friends&gt;\n你好，世界！\n\n"));

        let json = render_export(&detail, ExportFormat::Json, &options);
        let value: serde_json::Value = serde_json::from_str(&json).expect("json");
        assert_eq!(value["segments"][0]["text"], "Hello world & <friends>");
        assert_eq!(value["segments"][0]["rawText"], "Hello world & <friends>");
        assert_eq!(value["segments"][0]["translatedText"], "你好，世界！");
        assert_eq!(value["segments"][1]["text"], "Café déjà vu — 日本語");
        assert_eq!(value["segments"][1]["translatedText"], "第二行");

        // Original-text selection still keeps original text; translation is additive.
        let original_only = render_txt(
            &detail,
            &ExportOptions {
                include_metadata: false,
                include_timestamps: false,
                include_translation: false,
            },
        );
        assert!(!original_only.contains("Translation:"));
        assert!(original_only.contains("Hello world & <friends>"));
    }
}
