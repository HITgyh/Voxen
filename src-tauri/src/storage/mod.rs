use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::transcript::TranscriptEvent;
use crate::vocabulary::{
    apply_corrections, sanitize_term, VocabularyCategory, VocabularyCategoryInfo, VocabularyEntry,
    VocabularyImportSummary, VocabularyInput, VocabularyListResult, VocabularyQuery,
};

pub const SCHEMA_VERSION: u32 = 5;
pub const DEFAULT_ENGINE_ID: &str = "nemo-speech";

const V1_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS schema_migrations (
    version INTEGER PRIMARY KEY,
    applied_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS sessions (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    source_application TEXT,
    started_at INTEGER NOT NULL,
    ended_at INTEGER,
    duration_ms INTEGER,
    model_id TEXT,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS transcript_segments (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    segment_index INTEGER NOT NULL,
    text TEXT NOT NULL,
    start_ms INTEGER,
    end_ms INTEGER,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS transcript_words (
    id TEXT PRIMARY KEY,
    segment_id TEXT NOT NULL REFERENCES transcript_segments(id) ON DELETE CASCADE,
    word_index INTEGER NOT NULL,
    text TEXT NOT NULL,
    start_ms INTEGER,
    end_ms INTEGER,
    confidence REAL
);

CREATE INDEX IF NOT EXISTS idx_sessions_started_at ON sessions(started_at DESC);
CREATE INDEX IF NOT EXISTS idx_segments_session ON transcript_segments(session_id, segment_index);
CREATE INDEX IF NOT EXISTS idx_words_segment ON transcript_words(segment_id, word_index);
"#;

const V2_SCHEMA: &str = r#"
ALTER TABLE sessions ADD COLUMN source_process_id INTEGER;
ALTER TABLE sessions ADD COLUMN source_executable TEXT;
ALTER TABLE sessions ADD COLUMN engine_id TEXT;
ALTER TABLE sessions ADD COLUMN status TEXT NOT NULL DEFAULT 'completed';
ALTER TABLE sessions ADD COLUMN segment_count INTEGER NOT NULL DEFAULT 0;
ALTER TABLE sessions ADD COLUMN word_count INTEGER NOT NULL DEFAULT 0;
ALTER TABLE sessions ADD COLUMN updated_at INTEGER NOT NULL DEFAULT 0;

CREATE INDEX IF NOT EXISTS idx_sessions_source ON sessions(source_application);
CREATE INDEX IF NOT EXISTS idx_sessions_status_started ON sessions(status, started_at DESC);
"#;

const V2_BACKFILL: &str = r#"
UPDATE sessions
SET
    engine_id = COALESCE(engine_id, 'nemo-speech'),
    updated_at = CASE
        WHEN updated_at = 0 THEN COALESCE(ended_at, created_at, started_at)
        ELSE updated_at
    END,
    status = CASE
        WHEN status = 'completed' AND ended_at IS NULL THEN 'interrupted'
        ELSE status
    END;

UPDATE sessions
SET
    segment_count = (SELECT COUNT(*) FROM transcript_segments ts WHERE ts.session_id = sessions.id),
    word_count = (
        SELECT COUNT(*) FROM transcript_words tw
        JOIN transcript_segments ts ON tw.segment_id = ts.id
        WHERE ts.session_id = sessions.id
    );
"#;

const FTS_SCHEMA: &str = r#"
CREATE VIRTUAL TABLE transcript_search USING fts5(
    segment_id UNINDEXED,
    session_id UNINDEXED,
    text,
    tokenize='unicode61'
);
CREATE TRIGGER transcript_segments_fts_ai AFTER INSERT ON transcript_segments BEGIN
    INSERT INTO transcript_search(segment_id, session_id, text)
    VALUES (new.id, new.session_id, new.text);
END;
CREATE TRIGGER transcript_segments_fts_au AFTER UPDATE OF text ON transcript_segments BEGIN
    DELETE FROM transcript_search WHERE segment_id = old.id;
    INSERT INTO transcript_search(segment_id, session_id, text)
    VALUES (new.id, new.session_id, new.text);
END;
CREATE TRIGGER transcript_segments_fts_ad AFTER DELETE ON transcript_segments BEGIN
    DELETE FROM transcript_search WHERE segment_id = old.id;
END;
INSERT INTO transcript_search(segment_id, session_id, text)
SELECT id, session_id, text FROM transcript_segments;
"#;

const V3_SCHEMA: &str = r#"
ALTER TABLE sessions ADD COLUMN description TEXT;

CREATE TABLE IF NOT EXISTS session_tags (
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    tag TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (session_id, tag)
);
CREATE INDEX IF NOT EXISTS idx_session_tags_tag ON session_tags(tag);

ALTER TABLE transcript_segments ADD COLUMN corrected_text TEXT;
ALTER TABLE transcript_segments ADD COLUMN edited_text TEXT;
ALTER TABLE transcript_segments ADD COLUMN is_edited INTEGER NOT NULL DEFAULT 0;

CREATE TABLE IF NOT EXISTS vocabulary_entries (
    id TEXT PRIMARY KEY,
    term TEXT NOT NULL,
    category TEXT NOT NULL DEFAULT 'general_academic',
    enabled INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_vocabulary_term_nocase
    ON vocabulary_entries(lower(term));
CREATE INDEX IF NOT EXISTS idx_vocabulary_category ON vocabulary_entries(category);
"#;

/// Rebuild the FTS index/triggers so search covers raw, corrected and manually
/// edited text. Existing rows keep their raw text and gain no invented edits.
/// Additive Phase 10 migration: session-level recognition metadata. Existing
/// sessions keep every row and gain NULL language columns until new sessions
/// are recorded.
const V4_SCHEMA: &str = r#"
ALTER TABLE sessions ADD COLUMN recognition_language TEXT;
ALTER TABLE sessions ADD COLUMN detected_language TEXT;
"#;

/// Additive Phase T2 migration: optional translation text associated with an
/// existing transcript segment id. Original `text`, corrected text, edits and
/// word timings remain untouched; existing sessions stay readable with NULL.
const V5_SCHEMA: &str = r#"
ALTER TABLE transcript_segments ADD COLUMN translated_text TEXT;
"#;

const V3_FTS: &str = r#"
DROP TRIGGER IF EXISTS transcript_segments_fts_ai;
DROP TRIGGER IF EXISTS transcript_segments_fts_au;
DROP TRIGGER IF EXISTS transcript_segments_fts_ad;
CREATE TRIGGER transcript_segments_fts_ai AFTER INSERT ON transcript_segments BEGIN
    INSERT INTO transcript_search(segment_id, session_id, text)
    VALUES (
        new.id,
        new.session_id,
        new.text || ' ' || COALESCE(new.corrected_text, '') || ' ' || COALESCE(new.edited_text, '')
    );
END;
CREATE TRIGGER transcript_segments_fts_au AFTER UPDATE OF text, corrected_text, edited_text ON transcript_segments BEGIN
    DELETE FROM transcript_search WHERE segment_id = old.id;
    INSERT INTO transcript_search(segment_id, session_id, text)
    VALUES (
        new.id,
        new.session_id,
        new.text || ' ' || COALESCE(new.corrected_text, '') || ' ' || COALESCE(new.edited_text, '')
    );
END;
CREATE TRIGGER transcript_segments_fts_ad AFTER DELETE ON transcript_segments BEGIN
    DELETE FROM transcript_search WHERE segment_id = old.id;
END;
DELETE FROM transcript_search;
INSERT INTO transcript_search(segment_id, session_id, text)
SELECT
    id,
    session_id,
    text || ' ' || COALESCE(corrected_text, '') || ' ' || COALESCE(edited_text, '')
FROM transcript_segments;
"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionStatus {
    Created,
    Recording,
    Stopping,
    Completed,
    Interrupted,
    Failed,
}

impl SessionStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            SessionStatus::Created => "created",
            SessionStatus::Recording => "recording",
            SessionStatus::Stopping => "stopping",
            SessionStatus::Completed => "completed",
            SessionStatus::Interrupted => "interrupted",
            SessionStatus::Failed => "failed",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "created" => SessionStatus::Created,
            "recording" => SessionStatus::Recording,
            "stopping" => SessionStatus::Stopping,
            "completed" => SessionStatus::Completed,
            "interrupted" => SessionStatus::Interrupted,
            "failed" => SessionStatus::Failed,
            _ => SessionStatus::Interrupted,
        }
    }

    pub fn is_active(self) -> bool {
        matches!(
            self,
            SessionStatus::Created | SessionStatus::Recording | SessionStatus::Stopping
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StorageInfo {
    pub database_path: String,
    pub file_size_bytes: u64,
    pub journal_mode: String,
    pub sqlite_version: String,
    pub schema_version: u32,
    pub session_count: u64,
    pub segment_count: u64,
    pub word_count: u64,
    pub fts_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SessionSummary {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub source_application: Option<String>,
    pub source_process_id: Option<i64>,
    pub source_microphone: Option<String>,
    pub source_executable: Option<String>,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    pub duration_ms: Option<i64>,
    pub model_id: Option<String>,
    /// Manually selected recognition language used for the session (`en`, `zh-CN`, …).
    pub recognition_language: Option<String>,
    /// Legacy nullable v4 column preserved for backward compatibility. New
    /// manual-recognition sessions never populate it.
    pub detected_language: Option<String>,
    pub engine_id: Option<String>,
    pub status: SessionStatus,
    pub segment_count: i64,
    pub word_count: i64,
    pub preview: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptWordRecord {
    pub id: String,
    pub word_index: i64,
    pub text: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub confidence: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptSegmentRecord {
    pub id: String,
    pub segment_index: i64,
    /// Effective text selected for display/export: edited, corrected, or raw.
    pub text: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub created_at: i64,
    /// Original ASR output; never overwritten by corrections or manual edits.
    pub raw_text: String,
    /// Conservative vocabulary post-processing result recorded at persistence.
    pub corrected_text: Option<String>,
    /// Manual user edit; `None` unless `is_edited` is true.
    pub edited_text: Option<String>,
    pub is_edited: bool,
    /// "original", "corrected" or "edited".
    pub text_source: String,
    /// Optional translated text associated with this segment id. Original text
    /// fields above are never replaced by translation.
    pub translated_text: Option<String>,
    pub words: Vec<TranscriptWordRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SessionDetail {
    pub session: SessionSummary,
    pub segments: Vec<TranscriptSegmentRecord>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum HistorySort {
    #[default]
    Newest,
    Oldest,
    DurationDesc,
    DurationAsc,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct HistoryQuery {
    pub search: Option<String>,
    pub application: Option<String>,
    pub tag: Option<String>,
    pub model: Option<String>,
    pub date_from_ms: Option<i64>,
    pub date_to_ms: Option<i64>,
    pub sort: HistorySort,
    pub limit: u32,
    pub offset: u32,
}

impl Default for HistoryQuery {
    fn default() -> Self {
        Self {
            search: None,
            application: None,
            tag: None,
            model: None,
            date_from_ms: None,
            date_to_ms: None,
            sort: HistorySort::Newest,
            limit: 20,
            offset: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPageResult {
    pub sessions: Vec<SessionSummary>,
    pub total: u64,
    pub limit: u32,
    pub offset: u32,
    pub applications: Vec<String>,
    pub tags: Vec<String>,
    pub models: Vec<String>,
    pub search_engine: String,
}

#[derive(Debug, Clone)]
pub struct NewSessionRecord {
    pub id: String,
    pub title: String,
    pub source_application: Option<String>,
    pub source_process_id: Option<i64>,
    pub source_microphone: Option<String>,
    pub source_executable: Option<String>,
    pub model_id: Option<String>,
    pub recognition_language: Option<String>,
    pub engine_id: String,
    pub started_at: i64,
}

pub struct Database {
    conn: Connection,
    path: PathBuf,
    fts_enabled: bool,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self, AppError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| AppError::io("Failed to create database directory", e))?;
        }
        let mut conn = Connection::open(path)
            .map_err(|e| AppError::database("Failed to open SQLite database", e))?;
        configure_connection(&conn)?;
        // WAL is persistent for file databases; in-memory test databases report "memory".
        let _mode: String = conn
            .query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))
            .map_err(|e| AppError::database("Failed to enable WAL mode", e))?;
        let fts_enabled = migrate(&mut conn, true)?;
        Ok(Self {
            conn,
            path: path.to_path_buf(),
            fts_enabled,
        })
    }

    #[cfg(test)]
    fn open_in_memory() -> Result<Self, AppError> {
        Self::open_in_memory_with_fts(true)
    }

    #[cfg(test)]
    fn open_in_memory_with_fts(allow_fts: bool) -> Result<Self, AppError> {
        let mut conn = Connection::open_in_memory()
            .map_err(|e| AppError::database("Failed to open in-memory database", e))?;
        configure_connection(&conn)?;
        let fts_enabled = migrate(&mut conn, allow_fts)?;
        Ok(Self {
            conn,
            path: PathBuf::from(":memory:"),
            fts_enabled,
        })
    }

    pub fn fts_enabled(&self) -> bool {
        self.fts_enabled
    }

    pub fn storage_info(&self) -> Result<StorageInfo, AppError> {
        let journal_mode: String = self
            .conn
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))?;
        let sqlite_version: String = self
            .conn
            .query_row("SELECT sqlite_version()", [], |row| row.get(0))?;
        let schema_version: u32 = self
            .conn
            .query_row(
                "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
                [],
                |row| row.get::<_, i64>(0),
            )
            .map(|v| v as u32)?;
        let count = |sql: &str| -> Result<u64, AppError> {
            let value: i64 = self.conn.query_row(sql, [], |row| row.get(0))?;
            Ok(value.max(0) as u64)
        };
        let file_size_bytes = if self.path.to_string_lossy() == ":memory:" {
            0
        } else {
            fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0)
        };
        Ok(StorageInfo {
            database_path: self.path.to_string_lossy().to_string(),
            file_size_bytes,
            journal_mode,
            sqlite_version,
            schema_version,
            session_count: count("SELECT COUNT(*) FROM sessions")?,
            segment_count: count("SELECT COUNT(*) FROM transcript_segments")?,
            word_count: count("SELECT COUNT(*) FROM transcript_words")?,
            fts_enabled: self.fts_enabled,
        })
    }

    /// Backwards-compatible session list used by the dashboard.
    pub fn list_sessions(&self, limit: u32) -> Result<Vec<SessionSummary>, AppError> {
        let page = self.list_sessions_filtered(HistoryQuery {
            limit,
            ..HistoryQuery::default()
        })?;
        Ok(page.sessions)
    }

    pub fn list_sessions_filtered(
        &self,
        query: HistoryQuery,
    ) -> Result<HistoryPageResult, AppError> {
        let limit = query.limit.clamp(1, 200);
        let offset = query.offset;
        let raw_search = query
            .search
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let application = query
            .application
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let tag = query
            .tag
            .as_deref()
            .map(normalize_tag)
            .filter(|s| !s.is_empty());
        let model = query
            .model
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        let fts_query = raw_search.as_deref().and_then(fts_query_from_search);
        let use_fts = self.fts_enabled && fts_query.is_some();

        let mut conditions: Vec<String> = Vec::new();
        let mut params_vec: Vec<rusqlite::types::Value> = Vec::new();

        if let Some(search) = raw_search.as_ref() {
            let title_pattern = format!("%{}%", escape_like(search));
            let mut title_clause = "(s.title LIKE ? ESCAPE '\\'".to_string();
            params_vec.push(title_pattern.clone().into());
            let content_clause = if use_fts {
                let fts = fts_query.clone().unwrap_or_default();
                params_vec.push(fts.into());
                " OR s.id IN (SELECT session_id FROM transcript_search WHERE transcript_search MATCH ?)".to_string()
            } else {
                let pattern = format!("%{}%", escape_like(search));
                params_vec.push(pattern.into());
                " OR EXISTS (SELECT 1 FROM transcript_segments ts WHERE ts.session_id = s.id AND ts.text LIKE ? ESCAPE '\\')".to_string()
            };
            title_clause.push_str(&content_clause);
            title_clause.push(')');
            conditions.push(title_clause);
        }
        if let Some(app) = application.as_ref() {
            conditions.push("s.source_application = ?".to_string());
            params_vec.push(app.clone().into());
        }
        if let Some(tag) = tag.as_ref() {
            conditions.push(
                "EXISTS (SELECT 1 FROM session_tags st WHERE st.session_id = s.id AND st.tag = ?)"
                    .to_string(),
            );
            params_vec.push(tag.clone().into());
        }
        if let Some(model) = model.as_ref() {
            conditions.push("s.model_id = ?".to_string());
            params_vec.push(model.clone().into());
        }
        if let Some(from) = query.date_from_ms {
            conditions.push("s.started_at >= ?".to_string());
            params_vec.push(from.into());
        }
        if let Some(to) = query.date_to_ms {
            conditions.push("s.started_at <= ?".to_string());
            params_vec.push(to.into());
        }
        let where_sql = if conditions.is_empty() {
            String::new()
        } else {
            format!(" WHERE {}", conditions.join(" AND "))
        };

        let total: i64 = self.conn.query_row(
            &format!("SELECT COUNT(*) FROM sessions s{where_sql}"),
            rusqlite::params_from_iter(params_vec.iter()),
            |row| row.get(0),
        )?;

        let order_sql = match query.sort {
            HistorySort::Newest => "s.started_at DESC, s.created_at DESC, s.id DESC",
            HistorySort::Oldest => "s.started_at ASC, s.created_at ASC, s.id ASC",
            HistorySort::DurationDesc => "COALESCE(s.duration_ms, 0) DESC, s.started_at DESC",
            HistorySort::DurationAsc => "COALESCE(s.duration_ms, 0) ASC, s.started_at DESC",
        };
        let sql = format!(
            "{} {where_sql} ORDER BY {order_sql} LIMIT ? OFFSET ?",
            session_select_sql()
        );
        let mut select_params = params_vec.clone();
        select_params.push((limit as i64).into());
        select_params.push((offset as i64).into());
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(
            rusqlite::params_from_iter(select_params.iter()),
            map_session_summary,
        )?;
        let mut sessions = Vec::new();
        for row in rows {
            sessions.push(row?);
        }
        for session in &mut sessions {
            self.attach_microphone(session)?;
            session.tags = tags_for_session(&self.conn, &session.id)?;
        }

        let mut app_stmt = self.conn.prepare(
            "SELECT DISTINCT source_application FROM sessions
             WHERE source_application IS NOT NULL AND TRIM(source_application) <> ''
             ORDER BY source_application COLLATE NOCASE ASC",
        )?;
        let applications = app_stmt
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        let mut tag_stmt = self
            .conn
            .prepare("SELECT DISTINCT tag FROM session_tags ORDER BY tag COLLATE NOCASE ASC")?;
        let tags = tag_stmt
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        let mut model_stmt = self.conn.prepare(
            "SELECT DISTINCT model_id FROM sessions
             WHERE model_id IS NOT NULL AND TRIM(model_id) <> ''
             ORDER BY model_id COLLATE NOCASE ASC",
        )?;
        let models = model_stmt
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(HistoryPageResult {
            sessions,
            total: total.max(0) as u64,
            limit,
            offset,
            applications,
            tags,
            models,
            search_engine: if self.fts_enabled { "fts5" } else { "like" }.to_string(),
        })
    }

    pub fn get_session_summary(&self, id: &str) -> Result<Option<SessionSummary>, AppError> {
        let sql = format!("{} WHERE s.id = ?1", session_select_sql());
        let mut summary: Option<SessionSummary> = self
            .conn
            .query_row(&sql, [id], map_session_summary)
            .optional()?;
        if let Some(session) = summary.as_mut() {
            self.attach_microphone(session)?;
            session.tags = tags_for_session(&self.conn, id)?;
        }
        Ok(summary)
    }

    pub fn get_session_detail(&self, id: &str) -> Result<SessionDetail, AppError> {
        self.get_session_detail_with_options(id, true, false)
    }

    /// Build a transcript detail view with explicit text selection:
    /// `use_original` always returns the raw ASR text; otherwise manual edits
    /// win, then vocabulary-corrected text when `correction_enabled`, then raw.
    pub fn get_session_detail_with_options(
        &self,
        id: &str,
        correction_enabled: bool,
        use_original: bool,
    ) -> Result<SessionDetail, AppError> {
        let session = self.get_session_summary(id)?.ok_or_else(|| {
            AppError::new("session_not_found", "The requested session was not found.")
        })?;
        let mut seg_stmt = self.conn.prepare(
            "SELECT id, segment_index, text, COALESCE(start_ms, 0), COALESCE(end_ms, 0), created_at,
                    corrected_text, edited_text, is_edited, translated_text
             FROM transcript_segments
             WHERE session_id = ?1
             ORDER BY segment_index ASC, start_ms ASC, created_at ASC, id ASC",
        )?;
        let mut segments: Vec<TranscriptSegmentRecord> = seg_stmt
            .query_map([id], |row| {
                let raw_text: String = row.get(2)?;
                let corrected_text: Option<String> = row.get(6)?;
                let raw_edited: Option<String> = row.get(7)?;
                let is_edited: i64 = row.get(8)?;
                let translated_text: Option<String> = row.get(9)?;
                let edited_text = if is_edited != 0 {
                    raw_edited.filter(|text| !text.is_empty())
                } else {
                    None
                };
                let (text, text_source) = if use_original {
                    (raw_text.clone(), "original".to_string())
                } else if let Some(edited) = edited_text.as_ref() {
                    (edited.clone(), "edited".to_string())
                } else if correction_enabled {
                    match corrected_text.as_ref() {
                        Some(corrected) if corrected != &raw_text => {
                            (corrected.clone(), "corrected".to_string())
                        }
                        _ => (raw_text.clone(), "original".to_string()),
                    }
                } else {
                    (raw_text.clone(), "original".to_string())
                };
                Ok(TranscriptSegmentRecord {
                    id: row.get(0)?,
                    segment_index: row.get(1)?,
                    text,
                    start_ms: row.get(3)?,
                    end_ms: row.get(4)?,
                    created_at: row.get(5)?,
                    raw_text,
                    corrected_text,
                    edited_text,
                    is_edited: is_edited != 0,
                    text_source,
                    translated_text,
                    words: Vec::new(),
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut index_by_id = std::collections::HashMap::new();
        for (index, segment) in segments.iter().enumerate() {
            index_by_id.insert(segment.id.clone(), index);
        }
        let mut word_stmt = self.conn.prepare(
            "SELECT tw.id, tw.segment_id, tw.word_index, tw.text,
                    COALESCE(tw.start_ms, 0), COALESCE(tw.end_ms, 0), tw.confidence
             FROM transcript_words tw
             JOIN transcript_segments ts ON tw.segment_id = ts.id
             WHERE ts.session_id = ?1
             ORDER BY ts.segment_index ASC, tw.word_index ASC, tw.id ASC",
        )?;
        let word_rows = word_stmt.query_map([id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                TranscriptWordRecord {
                    id: row.get(0)?,
                    word_index: row.get(2)?,
                    text: row.get(3)?,
                    start_ms: row.get(4)?,
                    end_ms: row.get(5)?,
                    confidence: row.get(6)?,
                },
            ))
        })?;
        for row in word_rows {
            let (_, segment_id, word) = row?;
            if let Some(index) = index_by_id.get(&segment_id) {
                segments[*index].words.push(word);
            }
        }
        Ok(SessionDetail { session, segments })
    }

    fn attach_microphone(&self, session: &mut SessionSummary) -> Result<(), AppError> {
        if session.source_application.is_none()
            && self.conn.table_exists(None, "microphone_sources")?
        {
            session.source_microphone = self
                .conn
                .query_row(
                    "SELECT device FROM microphone_sources WHERE session_id=?1",
                    [&session.id],
                    |row| row.get(0),
                )
                .optional()?;
        }
        Ok(())
    }

    pub fn create_session(&self, record: &NewSessionRecord) -> Result<SessionSummary, AppError> {
        let existing: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM sessions WHERE id = ?1",
            [&record.id],
            |row| row.get(0),
        )?;
        if existing > 0 {
            return Err(AppError::new(
                "session_exists",
                format!("A session with id {} already exists.", record.id),
            ));
        }
        let now = now_ms();
        let created_at = if record.started_at > 0 {
            record.started_at
        } else {
            now
        };
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO sessions (
                id, title, source_application, source_process_id, source_executable,
                started_at, ended_at, duration_ms, model_id, recognition_language,
                engine_id, status, segment_count, word_count, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, NULL, ?7, ?8, ?9, 'created', 0, 0, ?10, ?10)",
            params![
                record.id,
                record.title,
                record.source_application,
                record.source_process_id,
                record.source_executable,
                record.started_at,
                record.model_id,
                record.recognition_language,
                record.engine_id,
                created_at,
            ],
        )?;
        if let Some(device) = &record.source_microphone {
            tx.execute_batch("CREATE TABLE IF NOT EXISTS microphone_sources(session_id TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE, device TEXT NOT NULL)")?;
            tx.execute(
                "INSERT INTO microphone_sources(session_id, device) VALUES (?1,?2)",
                params![record.id, device],
            )?;
        }
        tx.commit()?;
        self.get_session_summary(&record.id)?
            .ok_or_else(|| AppError::internal("Session was inserted but could not be read back."))
    }

    pub fn set_session_status(
        &self,
        id: &str,
        status: SessionStatus,
    ) -> Result<SessionSummary, AppError> {
        let changed = self.conn.execute(
            "UPDATE sessions SET status = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, status.as_str(), now_ms()],
        )?;
        if changed == 0 {
            return Err(AppError::new(
                "session_not_found",
                "The requested session was not found.",
            ));
        }
        self.get_session_summary(id)?.ok_or_else(|| {
            AppError::new("session_not_found", "The requested session was not found.")
        })
    }

    pub fn finalize_session(
        &self,
        id: &str,
        status: SessionStatus,
        ended_at: i64,
    ) -> Result<SessionSummary, AppError> {
        let tx = self.conn.unchecked_transaction()?;
        let row: Option<(i64, Option<i64>)> = tx
            .query_row(
                "SELECT started_at, (SELECT MAX(COALESCE(end_ms, 0)) FROM transcript_segments WHERE session_id = sessions.id)
                 FROM sessions WHERE id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((started_at, max_end_ms)) = row else {
            return Err(AppError::new(
                "session_not_found",
                "The requested session was not found.",
            ));
        };
        let duration_from_wall = ended_at.saturating_sub(started_at).max(0);
        let duration_ms = duration_from_wall.max(max_end_ms.unwrap_or(0).max(0));
        let effective_end = ended_at.max(started_at + duration_ms);
        let now = now_ms();
        tx.execute(
            "UPDATE sessions
             SET status = ?2,
                 ended_at = ?3,
                 duration_ms = ?4,
                 segment_count = (SELECT COUNT(*) FROM transcript_segments ts WHERE ts.session_id = sessions.id),
                 word_count = (
                     SELECT COUNT(*) FROM transcript_words tw
                     JOIN transcript_segments ts ON tw.segment_id = ts.id
                     WHERE ts.session_id = sessions.id
                 ),
                 updated_at = ?5
             WHERE id = ?1",
            params![id, status.as_str(), effective_end, duration_ms, now],
        )?;
        let summary = tx
            .query_row(
                &format!("{} WHERE s.id = ?1", session_select_sql()),
                [id],
                map_session_summary,
            )
            .optional()?;
        tx.commit()?;
        let _ = self.conn.execute_batch("PRAGMA wal_checkpoint(PASSIVE);");
        summary.ok_or_else(|| {
            AppError::new("session_not_found", "The requested session was not found.")
        })
    }

    /// Persist one final transcript event. Partial revisions must never be passed here.
    /// Returns `Ok(None)` for idempotent duplicates or non-final events.
    pub fn insert_final_segment(
        &self,
        event: &TranscriptEvent,
    ) -> Result<Option<SessionSummary>, AppError> {
        if !event.is_final {
            return Ok(None);
        }
        let tx = self.conn.unchecked_transaction()?;
        let exists: i64 = tx.query_row(
            "SELECT COUNT(*) FROM sessions WHERE id = ?1",
            [&event.session_id],
            |row| row.get(0),
        )?;
        if exists == 0 {
            return Err(AppError::new(
                "session_not_found",
                format!(
                    "Cannot persist a segment for unknown session {}.",
                    event.session_id
                ),
            ));
        }
        let created_at = if event.emitted_at_ms > 0 {
            event.emitted_at_ms as i64
        } else {
            now_ms()
        };
        // Conservative vocabulary post-processing is recorded separately from
        // the immutable raw ASR text. The UI setting decides whether corrected
        // text is displayed/exported; raw text is always available.
        let enabled_terms: Vec<String> = {
            let mut stmt = tx.prepare(
                "SELECT term FROM vocabulary_entries WHERE enabled = 1 ORDER BY term COLLATE NOCASE ASC",
            )?;
            let rows = stmt
                .query_map([], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?;
            rows
        };
        let corrected_text = apply_corrections(&event.text, &enabled_terms);
        let inserted = tx.execute(
            "INSERT OR IGNORE INTO transcript_segments
                (id, session_id, segment_index, text, start_ms, end_ms, created_at, corrected_text)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                event.segment_id,
                event.session_id,
                event.segment_index as i64,
                event.text,
                event.start_ms as i64,
                event.end_ms as i64,
                created_at,
                if corrected_text == event.text {
                    None
                } else {
                    Some(corrected_text)
                },
            ],
        )?;
        if inserted == 0 {
            // Duplicate final event for an already persisted immutable segment.
            return Ok(None);
        }
        if let Some(words) = event.words.as_ref() {
            let mut word_stmt = tx.prepare_cached(
                "INSERT OR IGNORE INTO transcript_words
                    (id, segment_id, word_index, text, start_ms, end_ms, confidence)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?;
            for (index, word) in words.iter().enumerate() {
                let word_id = format!("{}:{}", event.segment_id, index);
                word_stmt.execute(params![
                    word_id,
                    event.segment_id,
                    index as i64,
                    word.text,
                    word.start_ms as i64,
                    word.end_ms as i64,
                    word.confidence.map(|c| c as f64),
                ])?;
            }
        }
        tx.execute(
            "UPDATE sessions
             SET segment_count = (SELECT COUNT(*) FROM transcript_segments ts WHERE ts.session_id = sessions.id),
                 word_count = (
                     SELECT COUNT(*) FROM transcript_words tw
                     JOIN transcript_segments ts ON tw.segment_id = ts.id
                     WHERE ts.session_id = sessions.id
                 ),
                 recognition_language = COALESCE(recognition_language, ?3),
                 updated_at = ?2
             WHERE id = ?1",
            params![event.session_id, now_ms(), event.recognition_language],
        )?;
        let summary = tx
            .query_row(
                &format!("{} WHERE s.id = ?1", session_select_sql()),
                [&event.session_id],
                map_session_summary,
            )
            .optional()?;
        tx.commit()?;
        Ok(summary)
    }

    /// Mark sessions left active by a crash/shutdown as interrupted without inventing text.
    pub fn recover_interrupted_sessions(&self) -> Result<Vec<SessionSummary>, AppError> {
        let tx = self.conn.unchecked_transaction()?;
        let ids: Vec<String> = {
            let mut stmt = tx.prepare(
                "SELECT id FROM sessions WHERE status IN ('created', 'recording', 'stopping') ORDER BY started_at ASC",
            )?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let now = now_ms();
        for id in &ids {
            let (started_at, updated_at, max_end_ms): (i64, i64, i64) = tx.query_row(
                "SELECT started_at, updated_at,
                        COALESCE((SELECT MAX(COALESCE(end_ms, 0)) FROM transcript_segments WHERE session_id = sessions.id), 0)
                 FROM sessions WHERE id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )?;
            let last_activity = updated_at.max(started_at);
            let ended_at = last_activity.max(started_at + max_end_ms);
            let duration_ms = ended_at.saturating_sub(started_at).max(max_end_ms);
            tx.execute(
                "UPDATE sessions
                 SET status = 'interrupted',
                     ended_at = ?2,
                     duration_ms = ?3,
                     segment_count = (SELECT COUNT(*) FROM transcript_segments ts WHERE ts.session_id = sessions.id),
                     word_count = (
                         SELECT COUNT(*) FROM transcript_words tw
                         JOIN transcript_segments ts ON tw.segment_id = ts.id
                         WHERE ts.session_id = sessions.id
                     ),
                     updated_at = ?4
                 WHERE id = ?1",
                params![id, ended_at, duration_ms, now],
            )?;
        }
        let mut recovered = Vec::new();
        for id in &ids {
            if let Some(summary) = tx
                .query_row(
                    &format!("{} WHERE s.id = ?1", session_select_sql()),
                    [id],
                    map_session_summary,
                )
                .optional()?
            {
                recovered.push(summary);
            }
        }
        tx.commit()?;
        Ok(recovered)
    }

    pub fn delete_session(&self, id: &str) -> Result<bool, AppError> {
        let tx = self.conn.unchecked_transaction()?;
        if self.fts_enabled {
            tx.execute(
                "DELETE FROM transcript_search
                 WHERE session_id = ?1
                    OR segment_id IN (SELECT id FROM transcript_segments WHERE session_id = ?1)",
                [id],
            )?;
        }
        let changed = tx.execute("DELETE FROM sessions WHERE id = ?1", [id])?;
        tx.commit()?;
        Ok(changed > 0)
    }

    /// Update user-facing session metadata without touching original capture
    /// metadata (started/ended/duration/source/model) or any transcript rows.
    pub fn update_session_details(
        &self,
        id: &str,
        title: &str,
        description: Option<&str>,
    ) -> Result<SessionSummary, AppError> {
        let title = title.trim();
        if title.is_empty() {
            return Err(AppError::invalid_input("Session title must not be empty."));
        }
        if title.chars().count() > 160 {
            return Err(AppError::invalid_input(
                "Session title must be at most 160 characters.",
            ));
        }
        let description = description
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| value.chars().take(2000).collect::<String>());
        let changed = self.conn.execute(
            "UPDATE sessions SET title = ?2, description = ?3, updated_at = ?4 WHERE id = ?1",
            params![id, title, description, now_ms()],
        )?;
        if changed == 0 {
            return Err(AppError::new(
                "session_not_found",
                "The requested session was not found.",
            ));
        }
        self.get_session_summary(id)?.ok_or_else(|| {
            AppError::new("session_not_found", "The requested session was not found.")
        })
    }

    /// Associate optional translated text with an existing transcript segment.
    /// The original raw/corrected/edited text and word timings are untouched.
    pub fn update_segment_translation(
        &self,
        session_id: &str,
        segment_id: &str,
        translated_text: &str,
    ) -> Result<bool, AppError> {
        let text = translated_text.trim();
        if text.is_empty() {
            return Ok(false);
        }
        let changed = self.conn.execute(
            "UPDATE transcript_segments
             SET translated_text = ?3
             WHERE id = ?1 AND session_id = ?2",
            params![segment_id, session_id, text],
        )?;
        if changed > 0 {
            let _ = self.conn.execute(
                "UPDATE sessions SET updated_at = ?2 WHERE id = ?1",
                params![session_id, now_ms()],
            );
        }
        Ok(changed > 0)
    }

    fn ensure_session_exists(&self, id: &str) -> Result<(), AppError> {
        let exists: i64 =
            self.conn
                .query_row("SELECT COUNT(*) FROM sessions WHERE id = ?1", [id], |row| {
                    row.get(0)
                })?;
        if exists == 0 {
            return Err(AppError::new(
                "session_not_found",
                "The requested session was not found.",
            ));
        }
        Ok(())
    }

    pub fn add_session_tag(&self, id: &str, tag: &str) -> Result<SessionSummary, AppError> {
        self.ensure_session_exists(id)?;
        let tag = normalize_tag(tag);
        if tag.is_empty() {
            return Err(AppError::invalid_input(
                "Tag must not be empty (use letters, digits, or short words).",
            ));
        }
        let now = now_ms();
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "INSERT OR IGNORE INTO session_tags (session_id, tag, created_at) VALUES (?1, ?2, ?3)",
            params![id, tag, now],
        )?;
        tx.execute(
            "UPDATE sessions SET updated_at = ?2 WHERE id = ?1",
            params![id, now],
        )?;
        tx.commit()?;
        self.get_session_summary(id)?.ok_or_else(|| {
            AppError::new("session_not_found", "The requested session was not found.")
        })
    }

    pub fn remove_session_tag(&self, id: &str, tag: &str) -> Result<SessionSummary, AppError> {
        self.ensure_session_exists(id)?;
        let tag = normalize_tag(tag);
        let now = now_ms();
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "DELETE FROM session_tags WHERE session_id = ?1 AND tag = ?2",
            params![id, tag],
        )?;
        tx.execute(
            "UPDATE sessions SET updated_at = ?2 WHERE id = ?1",
            params![id, now],
        )?;
        tx.commit()?;
        self.get_session_summary(id)?.ok_or_else(|| {
            AppError::new("session_not_found", "The requested session was not found.")
        })
    }

    /// Store or clear a manual segment edit. `None`/blank restores the
    /// original transcript view. Raw text, corrected text, word rows and word
    /// timestamps are never modified by this operation.
    pub fn set_segment_edited_text(
        &self,
        segment_id: &str,
        edited_text: Option<&str>,
    ) -> Result<String, AppError> {
        let session_id: Option<String> = self
            .conn
            .query_row(
                "SELECT session_id FROM transcript_segments WHERE id = ?1",
                [segment_id],
                |row| row.get(0),
            )
            .optional()?;
        let Some(session_id) = session_id else {
            return Err(AppError::new(
                "segment_not_found",
                "The requested transcript segment was not found.",
            ));
        };
        let cleaned = edited_text
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| value.to_string());
        if let Some(text) = cleaned.as_ref() {
            if text.chars().count() > 20_000 {
                return Err(AppError::invalid_input(
                    "Edited segment text must be at most 20,000 characters.",
                ));
            }
        }
        let is_edited = if cleaned.is_some() { 1 } else { 0 };
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "UPDATE transcript_segments SET edited_text = ?2, is_edited = ?3 WHERE id = ?1",
            params![segment_id, cleaned, is_edited],
        )?;
        tx.execute(
            "UPDATE sessions SET updated_at = ?2 WHERE id = ?1",
            params![session_id, now_ms()],
        )?;
        tx.commit()?;
        Ok(session_id)
    }

    fn map_vocabulary_entry(row: &Row<'_>) -> rusqlite::Result<VocabularyEntry> {
        let category_raw: String = row.get(2)?;
        let enabled: i64 = row.get(3)?;
        Ok(VocabularyEntry {
            id: row.get(0)?,
            term: row.get(1)?,
            category: VocabularyCategory::parse(&category_raw)
                .unwrap_or(VocabularyCategory::GeneralAcademic),
            enabled: enabled != 0,
            created_at: row.get(4)?,
            updated_at: row.get(5)?,
        })
    }

    pub fn get_vocabulary_entry(&self, id: &str) -> Result<VocabularyEntry, AppError> {
        self.conn
            .query_row(
                "SELECT id, term, category, enabled, created_at, updated_at
                 FROM vocabulary_entries WHERE id = ?1",
                [id],
                Self::map_vocabulary_entry,
            )
            .optional()?
            .ok_or_else(|| {
                AppError::new(
                    "vocabulary_not_found",
                    "The requested vocabulary entry was not found.",
                )
            })
    }

    pub fn list_vocabulary(
        &self,
        query: VocabularyQuery,
    ) -> Result<VocabularyListResult, AppError> {
        let search = query
            .search
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        let mut conditions: Vec<String> = Vec::new();
        let mut params_vec: Vec<rusqlite::types::Value> = Vec::new();
        if let Some(search) = search {
            conditions.push("term LIKE ? ESCAPE '\\' COLLATE NOCASE".to_string());
            params_vec.push(format!("%{}%", escape_like(&search)).into());
        }
        if let Some(category) = query.category {
            conditions.push("category = ?".to_string());
            params_vec.push(category.id().to_string().into());
        }
        if let Some(enabled) = query.enabled {
            conditions.push("enabled = ?".to_string());
            params_vec.push((if enabled { 1i64 } else { 0i64 }).into());
        }
        let where_sql = if conditions.is_empty() {
            String::new()
        } else {
            format!(" WHERE {}", conditions.join(" AND "))
        };
        let total: i64 = self.conn.query_row(
            &format!("SELECT COUNT(*) FROM vocabulary_entries{where_sql}"),
            rusqlite::params_from_iter(params_vec.iter()),
            |row| row.get(0),
        )?;
        let mut stmt = self.conn.prepare(&format!(
            "SELECT id, term, category, enabled, created_at, updated_at
             FROM vocabulary_entries{where_sql}
             ORDER BY category ASC, term COLLATE NOCASE ASC"
        ))?;
        let entries = stmt
            .query_map(
                rusqlite::params_from_iter(params_vec.iter()),
                Self::map_vocabulary_entry,
            )?
            .collect::<Result<Vec<_>, _>>()?;

        let mut counts = std::collections::HashMap::new();
        {
            let mut count_stmt = self
                .conn
                .prepare("SELECT category, COUNT(*) FROM vocabulary_entries GROUP BY category")?;
            let rows = count_stmt.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
            })?;
            for row in rows {
                let (category, count) = row?;
                counts.insert(category, count.max(0) as u64);
            }
        }
        let categories = VocabularyCategory::ALL
            .iter()
            .map(|category| VocabularyCategoryInfo {
                id: *category,
                label: category.label().to_string(),
                count: counts.get(category.id()).copied().unwrap_or(0),
            })
            .collect();

        Ok(VocabularyListResult {
            entries,
            total: total.max(0) as u64,
            categories,
        })
    }

    pub fn all_vocabulary_entries(&self) -> Result<Vec<VocabularyEntry>, AppError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, term, category, enabled, created_at, updated_at
             FROM vocabulary_entries
             ORDER BY category ASC, term COLLATE NOCASE ASC",
        )?;
        let entries = stmt
            .query_map([], Self::map_vocabulary_entry)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(entries)
    }

    pub fn enabled_vocabulary_terms(&self) -> Result<Vec<String>, AppError> {
        let mut stmt = self.conn.prepare(
            "SELECT term FROM vocabulary_entries WHERE enabled = 1 ORDER BY term COLLATE NOCASE ASC",
        )?;
        let terms = stmt
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(terms)
    }

    fn vocabulary_term_exists(
        &self,
        term: &str,
        exclude_id: Option<&str>,
    ) -> Result<bool, AppError> {
        let count: i64 = match exclude_id {
            Some(id) => self.conn.query_row(
                "SELECT COUNT(*) FROM vocabulary_entries WHERE lower(term) = lower(?1) AND id <> ?2",
                params![term, id],
                |row| row.get(0),
            )?,
            None => self.conn.query_row(
                "SELECT COUNT(*) FROM vocabulary_entries WHERE lower(term) = lower(?1)",
                [term],
                |row| row.get(0),
            )?,
        };
        Ok(count > 0)
    }

    pub fn create_vocabulary_entry(
        &self,
        input: VocabularyInput,
    ) -> Result<VocabularyEntry, AppError> {
        let term = sanitize_term(&input.term)?;
        if self.vocabulary_term_exists(&term, None)? {
            return Err(AppError::new(
                "vocabulary_conflict",
                format!("A vocabulary entry for \"{term}\" already exists."),
            ));
        }
        let id = uuid::Uuid::new_v4().to_string();
        let now = now_ms();
        self.conn.execute(
            "INSERT INTO vocabulary_entries (id, term, category, enabled, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
            params![
                id,
                term,
                input.category.id(),
                if input.enabled { 1 } else { 0 },
                now
            ],
        )?;
        self.get_vocabulary_entry(&id)
    }

    pub fn update_vocabulary_entry(
        &self,
        id: &str,
        input: VocabularyInput,
    ) -> Result<VocabularyEntry, AppError> {
        let term = sanitize_term(&input.term)?;
        let _existing = self.get_vocabulary_entry(id)?;
        if self.vocabulary_term_exists(&term, Some(id))? {
            return Err(AppError::new(
                "vocabulary_conflict",
                format!("A vocabulary entry for \"{term}\" already exists."),
            ));
        }
        let changed = self.conn.execute(
            "UPDATE vocabulary_entries
             SET term = ?2, category = ?3, enabled = ?4, updated_at = ?5
             WHERE id = ?1",
            params![
                id,
                term,
                input.category.id(),
                if input.enabled { 1 } else { 0 },
                now_ms()
            ],
        )?;
        if changed == 0 {
            return Err(AppError::new(
                "vocabulary_not_found",
                "The requested vocabulary entry was not found.",
            ));
        }
        self.get_vocabulary_entry(id)
    }

    pub fn set_vocabulary_enabled(
        &self,
        id: &str,
        enabled: bool,
    ) -> Result<VocabularyEntry, AppError> {
        let changed = self.conn.execute(
            "UPDATE vocabulary_entries SET enabled = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, if enabled { 1 } else { 0 }, now_ms()],
        )?;
        if changed == 0 {
            return Err(AppError::new(
                "vocabulary_not_found",
                "The requested vocabulary entry was not found.",
            ));
        }
        self.get_vocabulary_entry(id)
    }

    pub fn delete_vocabulary_entry(&self, id: &str) -> Result<bool, AppError> {
        let changed = self
            .conn
            .execute("DELETE FROM vocabulary_entries WHERE id = ?1", [id])?;
        Ok(changed > 0)
    }

    pub fn import_vocabulary(
        &self,
        inputs: Vec<VocabularyInput>,
    ) -> Result<VocabularyImportSummary, AppError> {
        let total = inputs.len();
        let mut added = 0usize;
        let mut updated = 0usize;
        let mut skipped = 0usize;
        let mut warnings: Vec<String> = Vec::new();
        let tx = self.conn.unchecked_transaction()?;
        for (index, input) in inputs.into_iter().enumerate() {
            let term = match sanitize_term(&input.term) {
                Ok(term) => term,
                Err(error) => {
                    skipped += 1;
                    warnings.push(format!("Row {}: {}", index + 1, error.message));
                    continue;
                }
            };
            let existing: Option<(String, String, i64)> = tx
                .query_row(
                    "SELECT id, category, enabled FROM vocabulary_entries WHERE lower(term) = lower(?1)",
                    [&term],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .optional()?;
            let now = now_ms();
            match existing {
                Some((id, category, enabled)) => {
                    let next_enabled = if input.enabled { 1 } else { 0 };
                    if category != input.category.id()
                        || enabled != next_enabled
                        || term != input.term.trim()
                    {
                        tx.execute(
                            "UPDATE vocabulary_entries
                             SET term = ?2, category = ?3, enabled = ?4, updated_at = ?5
                             WHERE id = ?1",
                            params![id, term, input.category.id(), next_enabled, now],
                        )?;
                        updated += 1;
                    } else {
                        skipped += 1;
                    }
                }
                None => {
                    let id = uuid::Uuid::new_v4().to_string();
                    tx.execute(
                        "INSERT INTO vocabulary_entries (id, term, category, enabled, created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
                        params![
                            id,
                            term,
                            input.category.id(),
                            if input.enabled { 1 } else { 0 },
                            now
                        ],
                    )?;
                    added += 1;
                }
            }
        }
        tx.commit()?;
        Ok(VocabularyImportSummary {
            added,
            updated,
            skipped,
            total,
            warnings,
        })
    }

    /// Lightweight counter helper used by tests and maintenance.
    #[cfg(test)]
    pub fn count_sessions(&self) -> Result<u64, AppError> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM sessions", [], |row| row.get(0))?;
        Ok(count as u64)
    }
}

fn session_select_sql() -> &'static str {
    r#"
    SELECT
        s.id,
        s.title,
        s.source_application,
        s.source_process_id,
        s.source_executable,
        s.started_at,
        s.ended_at,
        s.duration_ms,
        s.model_id,
        s.engine_id,
        s.status,
        (SELECT COUNT(*) FROM transcript_segments ts WHERE ts.session_id = s.id),
        (
            SELECT COUNT(*) FROM transcript_words tw
            JOIN transcript_segments ts ON tw.segment_id = ts.id
            WHERE ts.session_id = s.id
        ),
        COALESCE((
            SELECT ts.text FROM transcript_segments ts
            WHERE ts.session_id = s.id
            ORDER BY ts.segment_index ASC, ts.created_at ASC
            LIMIT 1
        ), ''),
        s.created_at,
        s.updated_at,
        s.description,
        s.recognition_language,
        s.detected_language
    FROM sessions s
    "#
}

fn tags_for_session(conn: &Connection, session_id: &str) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT tag FROM session_tags WHERE session_id = ?1 ORDER BY tag COLLATE NOCASE ASC",
    )?;
    let rows = stmt
        .query_map([session_id], |row| row.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Tags are normalized to trimmed lowercase words/phrases without a leading '#'.
pub fn normalize_tag(raw: &str) -> String {
    let collapsed = raw
        .trim()
        .trim_start_matches('#')
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    collapsed.chars().take(32).collect()
}

fn map_session_summary(row: &Row<'_>) -> rusqlite::Result<SessionSummary> {
    let status: String = row.get(10)?;
    Ok(SessionSummary {
        id: row.get(0)?,
        title: row.get(1)?,
        description: row.get(16)?,
        tags: Vec::new(),
        source_application: row.get(2)?,
        source_process_id: row.get(3)?,
        source_microphone: None,
        source_executable: row.get(4)?,
        started_at: row.get(5)?,
        ended_at: row.get(6)?,
        duration_ms: row.get(7)?,
        model_id: row.get(8)?,
        recognition_language: row.get(17)?,
        detected_language: row.get(18)?,
        engine_id: row.get(9)?,
        status: SessionStatus::parse(&status),
        segment_count: row.get(11)?,
        word_count: row.get(12)?,
        preview: row.get(13)?,
        created_at: row.get(14)?,
        updated_at: row.get(15)?,
    })
}

fn escape_like(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '%' | '_' | '\\' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

/// Build a safe FTS5 prefix query from raw user text. Returns None when the
/// input has no alphanumeric tokens (caller falls back to LIKE).
pub fn fts_query_from_search(input: &str) -> Option<String> {
    let mut tokens: Vec<String> = Vec::new();
    let mut current = String::new();
    for ch in input.chars() {
        if ch.is_alphanumeric() {
            current.push(ch);
        } else if !current.is_empty() {
            tokens.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    if tokens.is_empty() {
        return None;
    }
    tokens.truncate(16);
    let terms: Vec<String> = tokens
        .into_iter()
        .map(|token| format!("\"{}\"*", token.replace('"', "")))
        .collect();
    Some(terms.join(" AND "))
}

fn configure_connection(conn: &Connection) -> Result<(), AppError> {
    conn.pragma_update(None, "foreign_keys", "ON")
        .map_err(|e| AppError::database("Failed to enable foreign keys", e))?;
    conn.pragma_update(None, "synchronous", "NORMAL")
        .map_err(|e| AppError::database("Failed to set synchronous mode", e))?;
    let _ = conn.execute_batch("PRAGMA wal_autocheckpoint = 1000;");
    conn.busy_timeout(Duration::from_millis(5000))
        .map_err(|e| AppError::database("Failed to set busy timeout", e))?;
    Ok(())
}

fn migrate(conn: &mut Connection, allow_fts: bool) -> Result<bool, AppError> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY,
            applied_at INTEGER NOT NULL
        );",
    )?;
    let mut current: i64 = conn.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
        [],
        |row| row.get(0),
    )?;
    if current < 1 {
        let tx = conn.transaction()?;
        tx.execute_batch(V1_SCHEMA)?;
        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (1, ?1)",
            [now_ms()],
        )?;
        tx.commit()?;
        current = 1;
    }
    let mut fts_enabled = false;
    if current < 2 {
        let tx = conn.transaction()?;
        tx.execute_batch(V2_SCHEMA)?;
        let fts_compiled: i64 = tx
            .query_row(
                "SELECT sqlite_compileoption_used('ENABLE_FTS5')",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);
        if allow_fts && fts_compiled == 1 {
            let setup =
                format!("SAVEPOINT voxen_fts_setup;\n{FTS_SCHEMA}\nRELEASE voxen_fts_setup;");
            match tx.execute_batch(&setup) {
                Ok(()) => fts_enabled = true,
                Err(_) => {
                    let _ =
                        tx.execute_batch("ROLLBACK TO voxen_fts_setup; RELEASE voxen_fts_setup;");
                }
            }
        }
        tx.execute_batch(V2_BACKFILL)?;
        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (2, ?1)",
            [now_ms()],
        )?;
        tx.commit()?;
        current = 2;
    }
    if current >= 2 {
        let has_fts: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'transcript_search'",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);
        fts_enabled = allow_fts && has_fts > 0;
    }
    if current < 3 {
        let tx = conn.transaction()?;
        tx.execute_batch(V3_SCHEMA)?;
        if fts_enabled {
            let setup = format!("SAVEPOINT voxen_fts_v3;\n{V3_FTS}\nRELEASE voxen_fts_v3;");
            match tx.execute_batch(&setup) {
                Ok(()) => {}
                Err(_) => {
                    let _ = tx.execute_batch("ROLLBACK TO voxen_fts_v3; RELEASE voxen_fts_v3;");
                }
            }
        }
        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (3, ?1)",
            [now_ms()],
        )?;
        tx.commit()?;
        current = 3;
    }
    if current >= 3 {
        let has_fts: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'transcript_search'",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);
        fts_enabled = allow_fts && has_fts > 0;
    }
    if current < 4 {
        let tx = conn.transaction()?;
        tx.execute_batch(V4_SCHEMA)?;
        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (4, ?1)",
            [now_ms()],
        )?;
        tx.commit()?;
        current = 4;
    }
    if current < 5 {
        let tx = conn.transaction()?;
        tx.execute_batch(V5_SCHEMA)?;
        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (5, ?1)",
            [now_ms()],
        )?;
        tx.commit()?;
        current = 5;
    }
    if current > SCHEMA_VERSION as i64 {
        return Err(AppError::database(
            "Database schema is newer than this application",
            format!("found version {current}, supported {SCHEMA_VERSION}"),
        ));
    }
    Ok(fts_enabled)
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcript::{TranscriptEvent, TranscriptWord};
    use tempfile::tempdir;

    fn seed_session(
        db: &Database,
        id: &str,
        title: &str,
        started_at: i64,
        segments: &[(&str, i64, &str)],
    ) {
        db.conn
            .execute(
                "INSERT INTO sessions (id, title, source_application, started_at, ended_at, duration_ms, model_id, created_at)
                 VALUES (?1, ?2, 'chrome.exe', ?3, ?4, 120000, 'nemotron-streaming-en-0.6b-q8_0', ?3)",
                rusqlite::params![id, title, started_at, started_at + 120000],
            )
            .expect("insert session");
        for (idx, (seg_id, seg_idx, text)) in segments.iter().enumerate() {
            db.conn
                .execute(
                    "INSERT INTO transcript_segments (id, session_id, segment_index, text, start_ms, end_ms, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    rusqlite::params![
                        seg_id,
                        id,
                        *seg_idx,
                        text,
                        *seg_idx * 1000,
                        *seg_idx * 1000 + 900,
                        started_at + idx as i64
                    ],
                )
                .expect("insert segment");
        }
    }

    fn final_event(session_id: &str, segment_id: &str, index: u32, text: &str) -> TranscriptEvent {
        TranscriptEvent {
            seq: index as u64 + 1,
            session_id: session_id.to_string(),
            stream_id: "stream".to_string(),
            segment_id: segment_id.to_string(),
            segment_index: index,
            revision: 2,
            is_final: true,
            text: text.to_string(),
            start_ms: index as u64 * 1000 + 200,
            end_ms: index as u64 * 1000 + 900,
            words: Some(vec![
                TranscriptWord {
                    text: "Hello".to_string(),
                    start_ms: index as u64 * 1000 + 200,
                    end_ms: index as u64 * 1000 + 500,
                    confidence: Some(0.98),
                },
                TranscriptWord {
                    text: text
                        .split_whitespace()
                        .last()
                        .unwrap_or("world")
                        .to_string(),
                    start_ms: index as u64 * 1000 + 600,
                    end_ms: index as u64 * 1000 + 900,
                    confidence: None,
                },
            ]),
            confidence: None,
            engine: "nemo-speech".to_string(),
            model_id: "nemotron".to_string(),
            recognition_language: Some("en".to_string()),
            source: "native".to_string(),
            emitted_at_ms: 1_700_000_000_000 + index as u64,
        }
    }

    #[test]
    fn microphone_history_has_no_fake_process_and_survives_reopen() {
        let tmp = tempdir().unwrap();
        let path = tmp.path().join("mic.db");
        let db = Database::open(&path).unwrap();
        let mut record = new_session_record("mic", "spoken", 100);
        record.source_application = None;
        record.source_executable = None;
        record.source_process_id = None;
        record.source_microphone = Some("USB input".into());
        db.create_session(&record).unwrap();
        drop(db);
        let db = Database::open(&path).unwrap();
        let s = db.get_session_summary("mic").unwrap().unwrap();
        assert_eq!(s.source_microphone.as_deref(), Some("USB input"));
        assert!(
            s.source_process_id.is_none()
                && s.source_application.is_none()
                && s.source_executable.is_none()
        );
    }

    fn new_session_record(id: &str, title: &str, started_at: i64) -> NewSessionRecord {
        NewSessionRecord {
            id: id.to_string(),
            title: title.to_string(),
            source_application: Some("chrome".to_string()),
            source_process_id: Some(4242),
            source_microphone: None,
            source_executable: Some("C:\\Program Files\\Chrome\\chrome.exe".to_string()),
            model_id: Some("nemotron-streaming-en-0.6b-q8_0".to_string()),
            recognition_language: Some("en".to_string()),
            engine_id: DEFAULT_ENGINE_ID.to_string(),
            started_at,
        }
    }

    #[test]
    fn manual_session_language_metadata_is_stored_without_detected_language() {
        let db = Database::open_in_memory().expect("open");
        let mut record = new_session_record("s-lang", "Manual session", 10_000);
        record.recognition_language = Some("ja".to_string());
        record.model_id = Some(crate::models::MULTILINGUAL_MODEL_ID.to_string());
        db.create_session(&record).expect("create");
        let summary = db
            .get_session_summary("s-lang")
            .expect("summary")
            .expect("exists");
        assert_eq!(summary.recognition_language.as_deref(), Some("ja"));
        assert_eq!(summary.detected_language, None);
        assert_eq!(
            summary.model_id.as_deref(),
            Some(crate::models::MULTILINGUAL_MODEL_ID)
        );

        let first = final_event("s-lang", "seg-lang-1", 0, "こんにちは。");
        db.insert_final_segment(&first)
            .expect("insert first")
            .expect("summary");
        let mut second = final_event("s-lang", "seg-lang-2", 1, "こんばんは。");
        second.recognition_language = Some("ja".to_string());
        db.insert_final_segment(&second)
            .expect("insert second")
            .expect("summary");

        let detail = db.get_session_detail("s-lang").expect("detail");
        assert_eq!(detail.session.recognition_language.as_deref(), Some("ja"));
        assert_eq!(detail.session.detected_language, None);
        assert_eq!(detail.segments.len(), 2);
        assert_eq!(detail.segments[0].text, "こんにちは。");
        assert_eq!(detail.segments[1].text, "こんばんは。");

        // Historical v4 rows that already contain detected_language remain readable.
        db.conn
            .execute(
                "UPDATE sessions SET detected_language = 'ja' WHERE id = 's-lang'",
                [],
            )
            .expect("simulate historical detected value");
        let historical = db.get_session_detail("s-lang").expect("detail");
        assert_eq!(historical.session.detected_language.as_deref(), Some("ja"));
        // A subsequent manual final must not overwrite or clear historical metadata.
        let third = final_event("s-lang", "seg-lang-3", 2, "おはよう。");
        db.insert_final_segment(&third).expect("insert third");
        let after = db.get_session_detail("s-lang").expect("detail");
        assert_eq!(after.session.detected_language.as_deref(), Some("ja"));
        assert_eq!(after.session.recognition_language.as_deref(), Some("ja"));
    }

    #[test]
    fn open_creates_schema_in_wal_mode_and_is_idempotent() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("data").join("voxen.db");
        let db = Database::open(&path).expect("open");
        let info = db.storage_info().expect("info");
        assert_eq!(info.schema_version, SCHEMA_VERSION);
        assert_eq!(info.schema_version, 5);
        assert_eq!(info.journal_mode.to_lowercase(), "wal");
        assert!(!info.sqlite_version.is_empty());
        assert!(path.exists());
        assert!(info.fts_enabled, "bundled SQLite should support FTS5");
        assert_eq!(info.session_count, 0);
        drop(db);

        let reopened = Database::open(&path).expect("reopen");
        let migrations: i64 = reopened
            .conn
            .query_row("SELECT COUNT(*) FROM schema_migrations", [], |r| r.get(0))
            .expect("count migrations");
        assert_eq!(migrations, 5);
        assert!(reopened.fts_enabled());
    }

    #[test]
    fn migration_v1_database_is_upgraded_without_losing_rows() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("v1.db");
        {
            let conn = Connection::open(&path).expect("open raw");
            conn.execute_batch(
                "CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, applied_at INTEGER NOT NULL);",
            )
            .expect("migrations table");
            conn.execute_batch(V1_SCHEMA).expect("v1 schema");
            conn.execute(
                "INSERT INTO schema_migrations (version, applied_at) VALUES (1, 1)",
                [],
            )
            .expect("v1 row");
            conn.execute(
                "INSERT INTO sessions (id, title, source_application, started_at, ended_at, duration_ms, model_id, created_at)
                 VALUES ('legacy', 'Legacy session', 'chrome.exe', 1000, 5000, 4000, 'nemotron', 1000)",
                [],
            )
            .expect("legacy session");
            conn.execute(
                "INSERT INTO transcript_segments (id, session_id, segment_index, text, start_ms, end_ms, created_at)
                 VALUES ('legacy-seg', 'legacy', 0, 'Legacy words here', 200, 900, 1200)",
                [],
            )
            .expect("legacy segment");
            conn.execute(
                "INSERT INTO transcript_words (id, segment_id, word_index, text, start_ms, end_ms, confidence)
                 VALUES ('legacy-w0', 'legacy-seg', 0, 'Legacy', 200, 400, 0.9)",
                [],
            )
            .expect("legacy word");
        }
        let db = Database::open(&path).expect("upgrade");
        assert_eq!(db.storage_info().expect("info").schema_version, 5);
        let detail = db.get_session_detail("legacy").expect("detail");
        assert_eq!(detail.session.recognition_language, None);
        assert_eq!(detail.session.detected_language, None);
        assert_eq!(detail.session.title, "Legacy session");
        assert_eq!(detail.session.status, SessionStatus::Completed);
        assert_eq!(detail.session.segment_count, 1);
        assert_eq!(detail.session.word_count, 1);
        assert_eq!(detail.session.engine_id.as_deref(), Some("nemo-speech"));
        assert_eq!(detail.session.updated_at, 5000);
        assert_eq!(detail.segments[0].text, "Legacy words here");
        assert_eq!(detail.segments[0].words.len(), 1);
        // Content search works over the migrated row via FTS5 triggers/backfill.
        let found = db
            .list_sessions_filtered(HistoryQuery {
                search: Some("legacy".to_string()),
                ..HistoryQuery::default()
            })
            .expect("search");
        assert_eq!(found.total, 1);
    }

    #[test]
    fn schema_contains_required_tables_and_indexes() {
        let db = Database::open_in_memory().expect("open memory");
        let tables: Vec<String> = db
            .conn
            .prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
            .expect("prepare")
            .query_map([], |row| row.get(0))
            .expect("query")
            .map(|r| r.expect("row"))
            .collect();
        for expected in [
            "schema_migrations",
            "sessions",
            "transcript_segments",
            "transcript_words",
            "transcript_search",
        ] {
            assert!(
                tables.iter().any(|t| t == expected),
                "missing table {expected}"
            );
        }
        let indexes: Vec<String> = db
            .conn
            .prepare("SELECT name FROM sqlite_master WHERE type='index'")
            .expect("prepare")
            .query_map([], |row| row.get(0))
            .expect("query")
            .map(|r| r.expect("row"))
            .collect();
        for expected in [
            "idx_sessions_started_at",
            "idx_sessions_source",
            "idx_sessions_status_started",
            "idx_segments_session",
            "idx_words_segment",
        ] {
            assert!(
                indexes.iter().any(|i| i == expected),
                "missing index {expected}"
            );
        }
    }

    #[test]
    fn list_sessions_orders_by_started_at_desc_and_builds_preview() {
        let db = Database::open_in_memory().expect("open memory");
        seed_session(
            &db,
            "older",
            "Older session",
            1_000,
            &[("seg-old-0", 0, "First older line")],
        );
        seed_session(
            &db,
            "newer",
            "Newer session",
            2_000,
            &[("seg-new-0", 0, "Newer first line")],
        );
        let sessions = db.list_sessions(10).expect("list");
        assert_eq!(sessions.len(), 2);
        assert_eq!(sessions[0].id, "newer");
        assert_eq!(sessions[0].preview, "Newer first line");
        assert_eq!(sessions[0].segment_count, 1);
        assert_eq!(sessions[0].status, SessionStatus::Completed);
        assert_eq!(sessions[1].id, "older");
        let limited = db.list_sessions(1).expect("list limited");
        assert_eq!(limited.len(), 1);
    }

    #[test]
    fn deleting_session_cascades_to_segments_and_words() {
        let db = Database::open_in_memory().expect("open memory");
        seed_session(&db, "s1", "Session", 1_000, &[("seg-0", 0, "Hello world")]);
        db.conn
            .execute(
                "INSERT INTO transcript_words (id, segment_id, word_index, text, start_ms, end_ms, confidence)
                 VALUES ('w0', 'seg-0', 0, 'Hello', 0, 400, 0.98)",
                [],
            )
            .expect("insert word");
        let info = db.storage_info().expect("info");
        assert_eq!(info.session_count, 1);
        assert_eq!(info.segment_count, 1);
        assert_eq!(info.word_count, 1);

        assert!(db.delete_session("s1").expect("delete session"));
        let info = db.storage_info().expect("info after delete");
        assert_eq!(info.session_count, 0);
        assert_eq!(info.segment_count, 0);
        assert_eq!(info.word_count, 0);
        // FTS rows are synchronized on delete.
        let fts_count: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM transcript_search", [], |r| r.get(0))
            .expect("count fts");
        assert_eq!(fts_count, 0);
        // Foreign key integrity: a segment for a missing session is rejected.
        let err = db
            .conn
            .execute(
                "INSERT INTO transcript_segments (id, session_id, segment_index, text, created_at)
                 VALUES ('orphan', 'missing', 0, 'x', 1)",
                [],
            )
            .expect_err("FK must reject orphan");
        assert!(err.to_string().to_lowercase().contains("foreign key"));
    }

    #[test]
    fn storage_info_reports_file_size_for_file_database() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("voxen.db");
        let db = Database::open(&path).expect("open");
        let info = db.storage_info().expect("info");
        assert!(info.file_size_bytes > 0);
        assert_eq!(info.database_path, path.to_string_lossy());
    }

    #[test]
    fn create_session_finalize_and_counts_work() {
        let db = Database::open_in_memory().expect("open");
        let created = db
            .create_session(&new_session_record("s1", "Chrome — test", 10_000))
            .expect("create");
        assert_eq!(created.status, SessionStatus::Created);
        assert_eq!(created.source_process_id, Some(4242));
        assert_eq!(created.segment_count, 0);

        let dup = db
            .create_session(&new_session_record("s1", "Duplicate", 10_000))
            .expect_err("duplicate id must fail");
        assert_eq!(dup.code, "session_exists");

        let recording = db
            .set_session_status("s1", SessionStatus::Recording)
            .expect("recording");
        assert_eq!(recording.status, SessionStatus::Recording);

        let event = final_event("s1", "seg-1", 0, "Hello world");
        let updated = db
            .insert_final_segment(&event)
            .expect("insert final")
            .expect("summary");
        assert_eq!(updated.segment_count, 1);
        assert_eq!(updated.word_count, 2);

        let duplicate = db
            .insert_final_segment(&event)
            .expect("duplicate insert is safe");
        assert!(duplicate.is_none());
        let detail = db.get_session_detail("s1").expect("detail");
        assert_eq!(detail.segments.len(), 1);
        assert_eq!(detail.segments[0].words.len(), 2);
        assert_eq!(detail.segments[0].words[0].text, "Hello");
        let confidence = detail.segments[0].words[0].confidence.expect("confidence");
        assert!((confidence - 0.98).abs() < 1e-6);
        assert_eq!(detail.segments[0].words[1].confidence, None);
        assert_eq!(detail.segments[0].start_ms, 200);
        assert_eq!(detail.segments[0].end_ms, 900);

        let finalized = db
            .finalize_session("s1", SessionStatus::Completed, 15_500)
            .expect("finalize");
        assert_eq!(finalized.status, SessionStatus::Completed);
        assert_eq!(finalized.ended_at, Some(15_500));
        assert_eq!(finalized.duration_ms, Some(5_500));
        assert_eq!(finalized.segment_count, 1);
        assert_eq!(finalized.word_count, 2);
    }

    #[test]
    fn partial_revisions_are_not_persisted() {
        let db = Database::open_in_memory().expect("open");
        db.create_session(&new_session_record("s1", "Test", 1_000))
            .expect("create");
        let mut partial = final_event("s1", "seg-partial", 0, "Hello");
        partial.is_final = false;
        assert!(db
            .insert_final_segment(&partial)
            .expect("partial ignored")
            .is_none());
        let info = db.storage_info().expect("info");
        assert_eq!(info.segment_count, 0);
        assert_eq!(info.word_count, 0);
    }

    #[test]
    fn insert_final_segment_rolls_back_on_injected_failure() {
        let db = Database::open_in_memory().expect("open");
        db.create_session(&new_session_record("s1", "Rollback", 1_000))
            .expect("create");
        db.conn
            .execute_batch(
                "CREATE TRIGGER fail_words BEFORE INSERT ON transcript_words
                 BEGIN SELECT RAISE(ABORT, 'injected word failure'); END;",
            )
            .expect("trigger");
        let event = final_event("s1", "seg-fail", 0, "Hello world");
        let error = db
            .insert_final_segment(&event)
            .expect_err("word failure must abort transaction");
        assert_eq!(error.code, "database_error");
        db.conn
            .execute_batch("DROP TRIGGER fail_words;")
            .expect("drop trigger");
        let detail = db.get_session_detail("s1").expect("detail");
        assert!(detail.segments.is_empty(), "segment insert must roll back");
        assert_eq!(detail.session.segment_count, 0);
        assert_eq!(detail.session.word_count, 0);
        // Unknown sessions are rejected without writing rows.
        let err = db
            .insert_final_segment(&final_event("missing", "seg-x", 0, "Hello"))
            .expect_err("unknown session");
        assert_eq!(err.code, "session_not_found");
        assert_eq!(db.storage_info().expect("info").segment_count, 0);
    }

    #[test]
    fn recovery_marks_active_sessions_interrupted_and_preserves_segments() {
        let db = Database::open_in_memory().expect("open");
        db.create_session(&new_session_record("s-rec", "Recording", 10_000))
            .expect("create");
        db.set_session_status("s-rec", SessionStatus::Recording)
            .expect("recording");
        db.insert_final_segment(&final_event("s-rec", "seg-a", 0, "First committed"))
            .expect("insert")
            .expect("summary");
        db.create_session(&new_session_record("s-stop", "Stopping", 20_000))
            .expect("create");
        db.set_session_status("s-stop", SessionStatus::Stopping)
            .expect("stopping");
        db.create_session(&new_session_record("s-done", "Done", 30_000))
            .expect("create");
        db.finalize_session("s-done", SessionStatus::Completed, 31_000)
            .expect("finalize");

        let recovered = db.recover_interrupted_sessions().expect("recover");
        assert_eq!(recovered.len(), 2);
        assert!(recovered
            .iter()
            .all(|session| session.status == SessionStatus::Interrupted));
        let rec = db.get_session_detail("s-rec").expect("detail");
        assert_eq!(rec.session.status, SessionStatus::Interrupted);
        assert_eq!(rec.session.segment_count, 1);
        assert_eq!(rec.session.word_count, 2);
        assert_eq!(rec.segments[0].text, "First committed");
        assert!(rec.session.ended_at.is_some());
        assert!(rec.session.duration_ms.unwrap() >= 900);
        let stop = db
            .get_session_summary("s-stop")
            .expect("summary")
            .expect("exists");
        assert_eq!(stop.status, SessionStatus::Interrupted);
        let done = db
            .get_session_summary("s-done")
            .expect("summary")
            .expect("exists");
        assert_eq!(done.status, SessionStatus::Completed);
        // Second recovery is a no-op.
        assert!(db.recover_interrupted_sessions().expect("again").is_empty());
    }

    #[test]
    fn history_search_filters_sorts_and_paginates() {
        let db = Database::open_in_memory().expect("open");
        db.create_session(&new_session_record("s1", "Chrome morning", 1_000))
            .expect("create");
        db.insert_final_segment(&final_event("s1", "seg1", 0, "For a full hour he waited"))
            .expect("insert");
        db.create_session(&NewSessionRecord {
            source_application: Some("powershell".to_string()),
            title: "PowerShell clip".to_string(),
            started_at: 2_000,
            ..new_session_record("s2", "PowerShell clip", 2_000)
        })
        .expect("create");
        db.insert_final_segment(&final_event(
            "s2",
            "seg2",
            0,
            "Hello Stephanos here comes the Dedalus",
        ))
        .expect("insert");
        db.finalize_session("s1", SessionStatus::Completed, 5_000)
            .expect("finish s1");
        db.finalize_session("s2", SessionStatus::Completed, 20_000)
            .expect("finish s2");

        // Title search.
        let by_title = db
            .list_sessions_filtered(HistoryQuery {
                search: Some("morning".to_string()),
                ..HistoryQuery::default()
            })
            .expect("title search");
        assert_eq!(by_title.total, 1);
        assert_eq!(by_title.sessions[0].id, "s1");
        assert_eq!(by_title.search_engine, "fts5");

        // Content search (FTS5 prefix match).
        let by_content = db
            .list_sessions_filtered(HistoryQuery {
                search: Some("dedal".to_string()),
                ..HistoryQuery::default()
            })
            .expect("content search");
        assert_eq!(by_content.total, 1);
        assert_eq!(by_content.sessions[0].id, "s2");

        // Application filter.
        let by_app = db
            .list_sessions_filtered(HistoryQuery {
                application: Some("powershell".to_string()),
                ..HistoryQuery::default()
            })
            .expect("app filter");
        assert_eq!(by_app.total, 1);
        assert_eq!(
            by_app.sessions[0].source_application.as_deref(),
            Some("powershell")
        );
        assert_eq!(by_app.applications, vec!["chrome", "powershell"]);

        // Date filtering (inclusive).
        let by_date = db
            .list_sessions_filtered(HistoryQuery {
                date_from_ms: Some(1_500),
                date_to_ms: Some(2_500),
                ..HistoryQuery::default()
            })
            .expect("date filter");
        assert_eq!(by_date.total, 1);
        assert_eq!(by_date.sessions[0].id, "s2");

        // Sorting.
        let oldest = db
            .list_sessions_filtered(HistoryQuery {
                sort: HistorySort::Oldest,
                ..HistoryQuery::default()
            })
            .expect("oldest");
        assert_eq!(oldest.sessions[0].id, "s1");
        let longest = db
            .list_sessions_filtered(HistoryQuery {
                sort: HistorySort::DurationDesc,
                ..HistoryQuery::default()
            })
            .expect("duration");
        assert_eq!(longest.sessions[0].id, "s2");
        let shortest = db
            .list_sessions_filtered(HistoryQuery {
                sort: HistorySort::DurationAsc,
                ..HistoryQuery::default()
            })
            .expect("duration asc");
        assert_eq!(shortest.sessions[0].id, "s1");

        // Pagination.
        let page1 = db
            .list_sessions_filtered(HistoryQuery {
                limit: 1,
                offset: 0,
                ..HistoryQuery::default()
            })
            .expect("page1");
        let page2 = db
            .list_sessions_filtered(HistoryQuery {
                limit: 1,
                offset: 1,
                ..HistoryQuery::default()
            })
            .expect("page2");
        assert_eq!(page1.total, 2);
        assert_eq!(page1.sessions.len(), 1);
        assert_eq!(page2.sessions.len(), 1);
        assert_ne!(page1.sessions[0].id, page2.sessions[0].id);

        // Empty searches.
        let none = db
            .list_sessions_filtered(HistoryQuery {
                search: Some("zzzznotfound".to_string()),
                ..HistoryQuery::default()
            })
            .expect("empty search");
        assert_eq!(none.total, 0);
        assert!(none.sessions.is_empty());
    }

    #[test]
    fn content_search_falls_back_to_like_without_fts_and_handles_wildcards() {
        let db = Database::open_in_memory_with_fts(false).expect("open without fts");
        assert!(!db.fts_enabled());
        db.create_session(&new_session_record("s1", "Fallback title", 1_000))
            .expect("create");
        db.insert_final_segment(&final_event(
            "s1",
            "seg1",
            0,
            "Waiting for 100% clarity_now",
        ))
        .expect("insert");
        let found = db
            .list_sessions_filtered(HistoryQuery {
                search: Some("clarity".to_string()),
                ..HistoryQuery::default()
            })
            .expect("fallback search");
        assert_eq!(found.total, 1);
        assert_eq!(found.search_engine, "like");
        // '%' and '_' in user search must be treated as literals in LIKE.
        let literal = db
            .list_sessions_filtered(HistoryQuery {
                search: Some("100%".to_string()),
                ..HistoryQuery::default()
            })
            .expect("literal search");
        assert_eq!(literal.total, 1);
        let wildcard_like = db
            .list_sessions_filtered(HistoryQuery {
                search: Some("%".to_string()),
                ..HistoryQuery::default()
            })
            .expect("percent search");
        assert_eq!(wildcard_like.total, 1);
        let underscore = db
            .list_sessions_filtered(HistoryQuery {
                search: Some("_".to_string()),
                ..HistoryQuery::default()
            })
            .expect("underscore search");
        assert_eq!(underscore.total, 1);
    }

    #[test]
    fn fts_stays_in_sync_on_segment_update_and_delete() {
        let db = Database::open_in_memory().expect("open");
        db.create_session(&new_session_record("s1", "Sync", 1_000))
            .expect("create");
        db.insert_final_segment(&final_event("s1", "seg1", 0, "alpha beta gamma"))
            .expect("insert");
        assert_eq!(
            db.list_sessions_filtered(HistoryQuery {
                search: Some("beta".to_string()),
                ..HistoryQuery::default()
            })
            .expect("search")
            .total,
            1
        );
        db.conn
            .execute(
                "UPDATE transcript_segments SET text = 'delta epsilon' WHERE id = 'seg1'",
                [],
            )
            .expect("update");
        assert_eq!(
            db.list_sessions_filtered(HistoryQuery {
                search: Some("beta".to_string()),
                ..HistoryQuery::default()
            })
            .expect("old term")
            .total,
            0
        );
        assert_eq!(
            db.list_sessions_filtered(HistoryQuery {
                search: Some("delta".to_string()),
                ..HistoryQuery::default()
            })
            .expect("new term")
            .total,
            1
        );
        db.conn
            .execute("DELETE FROM transcript_segments WHERE id = 'seg1'", [])
            .expect("delete segment");
        assert_eq!(
            db.list_sessions_filtered(HistoryQuery {
                search: Some("delta".to_string()),
                ..HistoryQuery::default()
            })
            .expect("after delete")
            .total,
            0
        );
    }

    #[test]
    fn fts_query_builder_is_safe_for_punctuation_and_quotes() {
        assert_eq!(
            fts_query_from_search("Hello, world!"),
            Some("\"Hello\"* AND \"world\"*".to_string())
        );
        assert_eq!(fts_query_from_search("   "), None);
        assert_eq!(fts_query_from_search("\"\"!!"), None);
        let built = fts_query_from_search("a\"b c").unwrap();
        assert!(built.contains("\"b\"*"));
    }

    #[test]
    fn history_queries_on_empty_database_return_empty_states() {
        let db = Database::open_in_memory().expect("open");
        let all = db
            .list_sessions_filtered(HistoryQuery::default())
            .expect("empty");
        assert_eq!(all.total, 0);
        assert!(all.sessions.is_empty());
        assert!(all.applications.is_empty());
        assert_eq!(all.search_engine, "fts5");
        let searched = db
            .list_sessions_filtered(HistoryQuery {
                search: Some("anything".to_string()),
                ..HistoryQuery::default()
            })
            .expect("empty search");
        assert_eq!(searched.total, 0);
        assert!(searched.sessions.is_empty());
        let missing = db
            .get_session_detail("does-not-exist")
            .expect_err("missing");
        assert_eq!(missing.code, "session_not_found");
    }

    #[test]
    fn long_session_with_many_segments_queries_and_exports_in_order() {
        let db = Database::open_in_memory().expect("open");
        db.create_session(&new_session_record("long", "Long transcript", 1_000))
            .expect("create");
        let segment_count = 1_500u32;
        let started = std::time::Instant::now();
        for index in 0..segment_count {
            let event = final_event(
                "long",
                &format!("seg-{index:05}"),
                index,
                &format!("word{index} tail"),
            );
            assert!(db.insert_final_segment(&event).expect("insert").is_some());
        }
        let insert_ms = started.elapsed().as_millis();
        let finalized = db
            .finalize_session(
                "long",
                SessionStatus::Completed,
                1_000 + segment_count as i64 * 1_000,
            )
            .expect("finalize");
        assert_eq!(finalized.segment_count, segment_count as i64);
        assert_eq!(finalized.word_count, segment_count as i64 * 2);
        let detail = db.get_session_detail("long").expect("detail");
        assert_eq!(detail.segments.len(), segment_count as usize);
        assert_eq!(detail.segments[0].segment_index, 0);
        assert_eq!(
            detail.segments.last().expect("last").segment_index,
            (segment_count - 1) as i64
        );
        assert_eq!(detail.segments[999].text, "word999 tail");
        let search_started = std::time::Instant::now();
        let found = db
            .list_sessions_filtered(HistoryQuery {
                search: Some("word1499".to_string()),
                ..HistoryQuery::default()
            })
            .expect("search");
        let search_ms = search_started.elapsed().as_millis();
        assert_eq!(found.total, 1);
        assert_eq!(found.sessions[0].id, "long");
        assert_eq!(found.search_engine, "fts5");
        eprintln!(
            "long session: {segment_count} segments inserted in {insert_ms} ms; FTS search {search_ms} ms"
        );
        assert!(insert_ms < 30_000, "persistence too slow: {insert_ms} ms");
        assert!(search_ms < 2_000, "search too slow: {search_ms} ms");
        // Export rendering preserves segment order for long transcripts.
        let srt = crate::export::render_srt(&detail);
        assert!(srt.contains("1500\n00:24:59,200 --> 00:24:59,900\nword1499 tail"));
        assert!(srt.find("word0 tail").unwrap() < srt.find("word1499 tail").unwrap());
    }

    #[test]
    fn migration_v3_database_gains_language_columns_without_losing_sessions() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("v3.db");
        {
            let conn = Connection::open(&path).expect("open raw");
            conn.execute_batch(
                "CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, applied_at INTEGER NOT NULL);",
            )
            .expect("migrations table");
            conn.execute_batch(V1_SCHEMA).expect("v1 schema");
            conn.execute_batch(V2_SCHEMA).expect("v2 schema");
            conn.execute_batch(V3_SCHEMA).expect("v3 schema");
            for version in 1..=3 {
                conn.execute(
                    "INSERT INTO schema_migrations (version, applied_at) VALUES (?1, 1)",
                    [version],
                )
                .expect("migration row");
            }
            conn.execute(
                "INSERT INTO sessions (id, title, source_application, started_at, ended_at,
                    duration_ms, model_id, engine_id, status, created_at, updated_at)
                 VALUES ('v3-session', 'Legacy v3', 'chrome', 1000, 5000, 4000,
                    'nemotron-streaming-en-0.6b-q8_0', 'nemo-speech', 'completed', 1000, 5000)",
                [],
            )
            .expect("v3 session");
            conn.execute(
                "INSERT INTO transcript_segments (id, session_id, segment_index, text, start_ms, end_ms, created_at)
                 VALUES ('v3-seg', 'v3-session', 0, 'Legacy v3 text', 200, 900, 1200)",
                [],
            )
            .expect("v3 segment");
        }
        let db = Database::open(&path).expect("upgrade v3");
        assert_eq!(db.storage_info().expect("info").schema_version, 5);
        let detail = db.get_session_detail("v3-session").expect("detail");
        assert_eq!(detail.session.title, "Legacy v3");
        assert_eq!(detail.session.engine_id.as_deref(), Some("nemo-speech"));
        assert_eq!(detail.session.recognition_language, None);
        assert_eq!(detail.session.detected_language, None);
        assert_eq!(detail.segments.len(), 1);
        assert_eq!(detail.segments[0].text, "Legacy v3 text");
    }

    #[test]
    fn migration_v2_database_is_upgraded_to_v3_preserving_rows_and_search() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("v2.db");
        {
            let conn = Connection::open(&path).expect("open raw");
            conn.execute_batch(
                "CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, applied_at INTEGER NOT NULL);",
            )
            .expect("migrations table");
            conn.execute_batch(V1_SCHEMA).expect("v1 schema");
            conn.execute(
                "INSERT INTO schema_migrations (version, applied_at) VALUES (1, 1)",
                [],
            )
            .expect("v1 row");
            conn.execute_batch(V2_SCHEMA).expect("v2 schema");
            conn.execute_batch(V2_BACKFILL).expect("v2 backfill");
            conn.execute(
                "INSERT INTO schema_migrations (version, applied_at) VALUES (2, 2)",
                [],
            )
            .expect("v2 row");
            conn.execute_batch(FTS_SCHEMA).expect("v2 fts");
            conn.execute(
                "INSERT INTO sessions (id, title, source_application, source_process_id, source_executable,
                    started_at, ended_at, duration_ms, model_id, engine_id, status, segment_count, word_count, created_at, updated_at)
                 VALUES ('v2-session', 'Legacy v2', 'chrome', 42, 'chrome.exe', 1000, 5000, 4000, 'nemotron', 'nemo-speech', 'completed', 1, 1, 1000, 5000)",
                [],
            )
            .expect("v2 session");
            conn.execute(
                "INSERT INTO transcript_segments (id, session_id, segment_index, text, start_ms, end_ms, created_at)
                 VALUES ('v2-seg', 'v2-session', 0, 'Legacy words here', 200, 900, 1200)",
                [],
            )
            .expect("v2 segment");
        }
        let db = Database::open(&path).expect("upgrade");
        let info = db.storage_info().expect("info");
        assert_eq!(info.schema_version, 5);
        let detail = db.get_session_detail("v2-session").expect("detail");
        assert_eq!(detail.session.recognition_language, None);
        assert_eq!(detail.session.detected_language, None);
        assert_eq!(detail.session.title, "Legacy v2");
        assert_eq!(detail.session.description, None);
        assert!(detail.session.tags.is_empty());
        assert_eq!(detail.segments.len(), 1);
        assert_eq!(detail.segments[0].raw_text, "Legacy words here");
        assert_eq!(detail.segments[0].text, "Legacy words here");
        assert_eq!(detail.segments[0].corrected_text, None);
        assert!(!detail.segments[0].is_edited);
        assert_eq!(detail.segments[0].text_source, "original");
        // New tables exist and work on the upgraded database.
        let vocab = db
            .create_vocabulary_entry(VocabularyInput {
                term: "Legacy".to_string(),
                category: VocabularyCategory::GeneralAcademic,
                enabled: true,
            })
            .expect("vocab on upgraded db");
        assert_eq!(vocab.term, "Legacy");
        let found = db
            .list_sessions_filtered(HistoryQuery {
                search: Some("Legacy".to_string()),
                ..HistoryQuery::default()
            })
            .expect("search");
        assert_eq!(found.total, 1);
        // Recreated FTS triggers index manual edits after the upgrade.
        db.set_segment_edited_text("v2-seg", Some("Replacement wording"))
            .expect("edit");
        let found_edit = db
            .list_sessions_filtered(HistoryQuery {
                search: Some("Replacement".to_string()),
                ..HistoryQuery::default()
            })
            .expect("search edited");
        assert_eq!(found_edit.total, 1);
    }

    #[test]
    fn session_metadata_tags_and_filters_preserve_capture_metadata() {
        let db = Database::open_in_memory().expect("open");
        let mut a = new_session_record("session-a", "Original title", 10_000);
        a.model_id = Some("nemotron-streaming-en-0.6b-q8_0".to_string());
        a.source_application = Some("chrome.exe".to_string());
        db.create_session(&a).expect("create a");
        db.create_session(&new_session_record("session-b", "Second title", 20_000))
            .expect("create b");
        db.finalize_session("session-a", SessionStatus::Completed, 15_000)
            .expect("finalize");
        let before = db
            .get_session_summary("session-a")
            .expect("summary")
            .unwrap();

        let updated = db
            .update_session_details("session-a", "  Renamed lecture  ", Some("  Week 3 notes  "))
            .expect("rename");
        assert_eq!(updated.title, "Renamed lecture");
        assert_eq!(updated.description.as_deref(), Some("Week 3 notes"));
        assert_eq!(updated.started_at, before.started_at);
        assert_eq!(updated.ended_at, before.ended_at);
        assert_eq!(updated.duration_ms, before.duration_ms);
        assert_eq!(updated.source_application, before.source_application);
        assert_eq!(updated.source_process_id, before.source_process_id);
        assert_eq!(updated.source_executable, before.source_executable);
        assert_eq!(updated.model_id, before.model_id);
        assert_eq!(updated.created_at, before.created_at);

        assert_eq!(
            db.update_session_details("session-a", "   ", None)
                .expect_err("empty title")
                .code,
            "invalid_input"
        );
        // Clearing description stores None.
        let cleared = db
            .update_session_details("session-a", "Renamed lecture", Some("   "))
            .expect("clear description");
        assert_eq!(cleared.description, None);

        let tagged = db
            .add_session_tag("session-a", "  #Lecture Notes ")
            .expect("tag");
        assert_eq!(tagged.tags, vec!["lecture notes".to_string()]);
        let tagged = db.add_session_tag("session-a", "AI").expect("second tag");
        assert_eq!(
            tagged.tags,
            vec!["ai".to_string(), "lecture notes".to_string()]
        );
        // Duplicate tag is idempotent; empty tag is rejected.
        let duplicate = db.add_session_tag("session-a", "ai").expect("dup");
        assert_eq!(duplicate.tags.len(), 2);
        assert_eq!(
            db.add_session_tag("session-a", "  ")
                .expect_err("empty")
                .code,
            "invalid_input"
        );

        let by_tag = db
            .list_sessions_filtered(HistoryQuery {
                tag: Some("AI".to_string()),
                ..HistoryQuery::default()
            })
            .expect("filter tag");
        assert_eq!(by_tag.total, 1);
        assert_eq!(by_tag.sessions[0].id, "session-a");
        assert_eq!(
            by_tag.sessions[0].tags,
            vec!["ai".to_string(), "lecture notes".to_string()]
        );
        assert_eq!(
            by_tag.tags,
            vec!["ai".to_string(), "lecture notes".to_string()]
        );
        assert!(by_tag
            .models
            .contains(&"nemotron-streaming-en-0.6b-q8_0".to_string()));

        let by_model = db
            .list_sessions_filtered(HistoryQuery {
                model: Some("nemotron-streaming-en-0.6b-q8_0".to_string()),
                ..HistoryQuery::default()
            })
            .expect("filter model");
        assert_eq!(by_model.total, 2);

        let removed = db
            .remove_session_tag("session-a", "lecture notes")
            .expect("remove");
        assert_eq!(removed.tags, vec!["ai".to_string()]);
        assert_eq!(
            db.remove_session_tag("missing-session", "ai")
                .expect_err("missing")
                .code,
            "session_not_found"
        );
        assert_eq!(
            db.update_session_details("missing-session", "x", None)
                .expect_err("missing")
                .code,
            "session_not_found"
        );
    }

    #[test]
    fn vocabulary_correction_segment_edit_restore_and_original_text_preservation() {
        let db = Database::open_in_memory().expect("open");
        db.create_session(&new_session_record("s1", "Lecture", 1_000))
            .expect("create");
        db.create_vocabulary_entry(VocabularyInput {
            term: "Transformer".to_string(),
            category: VocabularyCategory::ArtificialIntelligence,
            enabled: true,
        })
        .expect("add term");
        // Disabled terms must not be applied; second term stays untouched.
        let disabled = db
            .create_vocabulary_entry(VocabularyInput {
                term: "Softmax".to_string(),
                category: VocabularyCategory::ArtificialIntelligence,
                enabled: true,
            })
            .expect("add second");
        db.set_vocabulary_enabled(&disabled.id, false)
            .expect("disable");

        let raw_text = "the transformer uses softmax and attention";
        let event = final_event("s1", "seg-1", 0, raw_text);
        db.insert_final_segment(&event).expect("insert");

        let corrected = db
            .get_session_detail_with_options("s1", true, false)
            .expect("detail corrected");
        let seg = &corrected.segments[0];
        assert_eq!(seg.raw_text, raw_text);
        assert_eq!(
            seg.corrected_text.as_deref(),
            Some("the Transformer uses softmax and attention")
        );
        assert_eq!(seg.text, "the Transformer uses softmax and attention");
        assert_eq!(seg.text_source, "corrected");
        assert!(!seg.is_edited);
        assert_eq!(seg.words.len(), 2);
        let word_snapshot: Vec<(String, i64, i64)> = seg
            .words
            .iter()
            .map(|word| (word.text.clone(), word.start_ms, word.end_ms))
            .collect();

        // Correction disabled at read time falls back to raw text.
        let raw_detail = db
            .get_session_detail_with_options("s1", false, false)
            .expect("detail raw");
        assert_eq!(raw_detail.segments[0].text, raw_text);
        assert_eq!(raw_detail.segments[0].text_source, "original");
        assert_eq!(raw_detail.segments[0].raw_text, raw_text);

        // Manual edit wins over correction; original row/words stay intact.
        let edited = db
            .set_segment_edited_text("seg-1", Some("  Manual corrected segment.  "))
            .expect("edit");
        assert_eq!(edited, "s1");
        let detail = db
            .get_session_detail_with_options("s1", true, false)
            .expect("detail edited");
        let seg = &detail.segments[0];
        assert_eq!(seg.text, "Manual corrected segment.");
        assert_eq!(seg.text_source, "edited");
        assert_eq!(seg.raw_text, raw_text);
        assert_eq!(
            seg.corrected_text.as_deref(),
            Some("the Transformer uses softmax and attention")
        );
        assert_eq!(
            seg.edited_text.as_deref(),
            Some("Manual corrected segment.")
        );
        assert!(seg.is_edited);
        let words_after: Vec<(String, i64, i64)> = seg
            .words
            .iter()
            .map(|word| (word.text.clone(), word.start_ms, word.end_ms))
            .collect();
        assert_eq!(words_after, word_snapshot);
        let raw_row: String = db
            .conn
            .query_row(
                "SELECT text FROM transcript_segments WHERE id = 'seg-1'",
                [],
                |row| row.get(0),
            )
            .expect("raw row");
        assert_eq!(raw_row, raw_text);

        // "Original ASR" option always returns raw text even with an edit.
        let original_view = db
            .get_session_detail_with_options("s1", true, true)
            .expect("original view");
        assert_eq!(original_view.segments[0].text, raw_text);
        assert_eq!(original_view.segments[0].text_source, "original");
        assert!(original_view.segments[0].is_edited);
        assert_eq!(
            original_view.segments[0].edited_text.as_deref(),
            Some("Manual corrected segment.")
        );

        // FTS indexes manual edits as well as corrected/raw text.
        for term in ["Manual", "transformer"] {
            let found = db
                .list_sessions_filtered(HistoryQuery {
                    search: Some(term.to_string()),
                    ..HistoryQuery::default()
                })
                .expect("fts search");
            assert_eq!(found.total, 1, "expected search hit for {term}");
        }

        // Restore original clears the edit while keeping the raw ASR text.
        let session_id = db.set_segment_edited_text("seg-1", None).expect("restore");
        assert_eq!(session_id, "s1");
        let restored = db
            .get_session_detail_with_options("s1", true, false)
            .expect("restored");
        assert_eq!(
            restored.segments[0].text,
            "the Transformer uses softmax and attention"
        );
        assert_eq!(restored.segments[0].text_source, "corrected");
        assert!(!restored.segments[0].is_edited);
        assert_eq!(restored.segments[0].edited_text, None);
        assert_eq!(restored.segments[0].raw_text, raw_text);
        let found_manual = db
            .list_sessions_filtered(HistoryQuery {
                search: Some("Manual".to_string()),
                ..HistoryQuery::default()
            })
            .expect("search after restore");
        assert_eq!(found_manual.total, 0);
        assert_eq!(
            db.set_segment_edited_text("missing-seg", Some("x"))
                .expect_err("missing")
                .code,
            "segment_not_found"
        );
    }

    #[test]
    fn vocabulary_crud_filters_import_export_and_duplicate_rules() {
        let db = Database::open_in_memory().expect("open");
        let ai = db
            .create_vocabulary_entry(VocabularyInput {
                term: "  Transformer ".to_string(),
                category: VocabularyCategory::ArtificialIntelligence,
                enabled: true,
            })
            .expect("create");
        assert_eq!(ai.term, "Transformer");
        assert_eq!(ai.category, VocabularyCategory::ArtificialIntelligence);
        let conflict = db
            .create_vocabulary_entry(VocabularyInput {
                term: "transformer".to_string(),
                category: VocabularyCategory::GeneralAcademic,
                enabled: true,
            })
            .expect_err("duplicate case-insensitive");
        assert_eq!(conflict.code, "vocabulary_conflict");

        let _physics = db
            .create_vocabulary_entry(VocabularyInput {
                term: "Eigenvalue".to_string(),
                category: VocabularyCategory::Physics,
                enabled: true,
            })
            .expect("second");
        let math = db
            .create_vocabulary_entry(VocabularyInput {
                term: "Gradient Descent".to_string(),
                category: VocabularyCategory::Mathematics,
                enabled: true,
            })
            .expect("third");

        let all = db
            .list_vocabulary(VocabularyQuery::default())
            .expect("list");
        assert_eq!(all.total, 3);
        assert_eq!(all.categories.len(), 6);
        assert_eq!(
            all.categories
                .iter()
                .find(|c| c.id == VocabularyCategory::Physics)
                .map(|c| c.count),
            Some(1)
        );

        let physics_only = db
            .list_vocabulary(VocabularyQuery {
                category: Some(VocabularyCategory::Physics),
                ..Default::default()
            })
            .expect("category filter");
        assert_eq!(physics_only.total, 1);
        assert_eq!(physics_only.entries[0].term, "Eigenvalue");
        let search = db
            .list_vocabulary(VocabularyQuery {
                search: Some("grad".to_string()),
                ..Default::default()
            })
            .expect("search");
        assert_eq!(search.total, 1);
        assert_eq!(search.entries[0].id, math.id);

        let toggled = db.set_vocabulary_enabled(&math.id, false).expect("disable");
        assert!(!toggled.enabled);
        let disabled = db
            .list_vocabulary(VocabularyQuery {
                enabled: Some(false),
                ..Default::default()
            })
            .expect("enabled filter");
        assert_eq!(disabled.total, 1);
        assert_eq!(disabled.entries[0].id, math.id);
        let enabled_terms = db.enabled_vocabulary_terms().expect("enabled terms");
        assert_eq!(
            enabled_terms,
            vec!["Eigenvalue".to_string(), "Transformer".to_string()]
        );

        let renamed = db
            .update_vocabulary_entry(
                &ai.id,
                VocabularyInput {
                    term: "Attention Mechanism".to_string(),
                    category: VocabularyCategory::ComputerScience,
                    enabled: true,
                },
            )
            .expect("update");
        assert_eq!(renamed.term, "Attention Mechanism");
        assert_eq!(renamed.category, VocabularyCategory::ComputerScience);
        let update_conflict = db
            .update_vocabulary_entry(
                &ai.id,
                VocabularyInput {
                    term: "eigenvalue".to_string(),
                    category: VocabularyCategory::Physics,
                    enabled: true,
                },
            )
            .expect_err("update duplicate");
        assert_eq!(update_conflict.code, "vocabulary_conflict");

        let summary = db
            .import_vocabulary(vec![
                VocabularyInput {
                    term: "Eigenvalue".to_string(),
                    category: VocabularyCategory::Mathematics,
                    enabled: true,
                },
                VocabularyInput {
                    term: "CUDA Core".to_string(),
                    category: VocabularyCategory::ComputerScience,
                    enabled: true,
                },
                VocabularyInput {
                    term: "cuda core".to_string(),
                    category: VocabularyCategory::ComputerScience,
                    enabled: true,
                },
                VocabularyInput {
                    term: "   ".to_string(),
                    category: VocabularyCategory::GeneralAcademic,
                    enabled: true,
                },
            ])
            .expect("import");
        assert_eq!(summary.total, 4);
        assert_eq!(summary.added, 1);
        assert_eq!(summary.updated, 1);
        assert_eq!(summary.skipped, 2);
        assert_eq!(summary.warnings.len(), 1);
        let all_after = db.all_vocabulary_entries().expect("all");
        assert_eq!(all_after.len(), 4);
        let cuda = all_after
            .iter()
            .find(|entry| entry.term == "CUDA Core")
            .expect("cuda");
        assert_eq!(cuda.category, VocabularyCategory::ComputerScience);
        let eigenvalue = all_after
            .iter()
            .find(|entry| entry.term == "Eigenvalue")
            .expect("eigenvalue");
        assert_eq!(eigenvalue.category, VocabularyCategory::Mathematics);

        assert!(db.delete_vocabulary_entry(&math.id).expect("delete"));
        assert!(!db.delete_vocabulary_entry(&math.id).expect("delete again"));
        assert_eq!(
            db.set_vocabulary_enabled("missing", true)
                .expect_err("missing")
                .code,
            "vocabulary_not_found"
        );
    }

    #[test]
    fn migration_v4_database_gains_translation_column_without_losing_rows() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("v4.db");
        {
            let conn = Connection::open(&path).expect("open raw");
            conn.execute_batch(
                "CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, applied_at INTEGER NOT NULL);",
            )
            .expect("migrations table");
            conn.execute_batch(V1_SCHEMA).expect("v1");
            conn.execute(
                "INSERT INTO schema_migrations (version, applied_at) VALUES (1, 1)",
                [],
            )
            .unwrap();
            conn.execute_batch(V2_SCHEMA).expect("v2");
            conn.execute(
                "INSERT INTO schema_migrations (version, applied_at) VALUES (2, 1)",
                [],
            )
            .unwrap();
            conn.execute_batch(V3_SCHEMA).expect("v3");
            conn.execute(
                "INSERT INTO schema_migrations (version, applied_at) VALUES (3, 1)",
                [],
            )
            .unwrap();
            conn.execute_batch(V4_SCHEMA).expect("v4");
            conn.execute(
                "INSERT INTO schema_migrations (version, applied_at) VALUES (4, 1)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO sessions (id, title, source_application, started_at, ended_at,
                    duration_ms, model_id, engine_id, status, created_at, updated_at,
                    recognition_language)
                 VALUES ('v4-session', 'Legacy v4', 'chrome', 1000, 5000, 4000,
                    'nemotron-streaming-en-0.6b-q8_0', 'nemo-speech', 'completed', 1000, 5000, 'en')",
                [],
            )
            .expect("v4 session");
            conn.execute(
                "INSERT INTO transcript_segments
                    (id, session_id, segment_index, text, start_ms, end_ms, created_at, corrected_text)
                 VALUES ('v4-seg', 'v4-session', 0, 'Raw legacy text', 200, 900, 1200, 'Corrected legacy text')",
                [],
            )
            .expect("v4 segment");
        }
        let db = Database::open(&path).expect("upgrade v4 to v5");
        assert_eq!(db.storage_info().expect("info").schema_version, 5);
        let detail = db.get_session_detail("v4-session").expect("detail");
        assert_eq!(detail.segments.len(), 1);
        assert_eq!(detail.segments[0].raw_text, "Raw legacy text");
        assert_eq!(
            detail.segments[0].corrected_text.as_deref(),
            Some("Corrected legacy text")
        );
        assert_eq!(detail.segments[0].text, "Corrected legacy text");
        assert_eq!(detail.segments[0].translated_text, None);

        // Translation is associated by segment id and session id; original text
        // is never replaced.
        assert!(!db
            .update_segment_translation("wrong-session", "v4-seg", "译文")
            .expect("wrong session"));
        assert!(!db
            .update_segment_translation("v4-session", "missing-seg", "译文")
            .expect("missing segment"));
        assert!(db
            .update_segment_translation("v4-session", "v4-seg", "原始译文")
            .expect("update translation"));
        let updated = db.get_session_detail("v4-session").expect("detail");
        assert_eq!(updated.segments[0].text, "Corrected legacy text");
        assert_eq!(updated.segments[0].raw_text, "Raw legacy text");
        assert_eq!(
            updated.segments[0].translated_text.as_deref(),
            Some("原始译文")
        );
        // Updating again is safe/idempotent.
        assert!(db
            .update_segment_translation("v4-session", "v4-seg", "原始译文")
            .expect("repeat"));
        assert_eq!(
            db.get_session_detail("v4-session")
                .expect("detail")
                .segments[0]
                .translated_text
                .as_deref(),
            Some("原始译文")
        );
        // Blank translation is ignored.
        assert!(!db
            .update_segment_translation("v4-session", "v4-seg", "   ")
            .expect("blank"));
    }
}
