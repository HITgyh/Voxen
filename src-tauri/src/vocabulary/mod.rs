//! Local custom vocabulary: categories, conservative post-processing
//! correction rules, and CSV/JSON import/export.
//!
//! Native NeMo-Speech.cpp v0.3.1 does not expose documented hotword/biasing
//! parameters through the C ABI used by Voxen, so vocabulary support is
//! explicitly post-processing over finalized ASR text. The original ASR text is
//! always preserved by the storage layer.

use serde::{Deserialize, Serialize};

use crate::error::AppError;

pub const MAX_TERM_CHARS: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum VocabularyCategory {
    ArtificialIntelligence,
    ComputerScience,
    Mathematics,
    Physics,
    Chemistry,
    #[default]
    GeneralAcademic,
}

impl VocabularyCategory {
    pub const ALL: [VocabularyCategory; 6] = [
        VocabularyCategory::ArtificialIntelligence,
        VocabularyCategory::ComputerScience,
        VocabularyCategory::Mathematics,
        VocabularyCategory::Physics,
        VocabularyCategory::Chemistry,
        VocabularyCategory::GeneralAcademic,
    ];

    pub fn id(self) -> &'static str {
        match self {
            VocabularyCategory::ArtificialIntelligence => "artificial_intelligence",
            VocabularyCategory::ComputerScience => "computer_science",
            VocabularyCategory::Mathematics => "mathematics",
            VocabularyCategory::Physics => "physics",
            VocabularyCategory::Chemistry => "chemistry",
            VocabularyCategory::GeneralAcademic => "general_academic",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            VocabularyCategory::ArtificialIntelligence => "Artificial Intelligence",
            VocabularyCategory::ComputerScience => "Computer Science",
            VocabularyCategory::Mathematics => "Mathematics",
            VocabularyCategory::Physics => "Physics",
            VocabularyCategory::Chemistry => "Chemistry",
            VocabularyCategory::GeneralAcademic => "General Academic English",
        }
    }

    /// Lenient parser for imported CSV/JSON values.
    pub fn parse(value: &str) -> Option<Self> {
        let normalized = value.trim().to_ascii_lowercase().replace([' ', '-'], "_");
        match normalized.as_str() {
            "artificial_intelligence" | "ai" => Some(VocabularyCategory::ArtificialIntelligence),
            "computer_science" | "cs" => Some(VocabularyCategory::ComputerScience),
            "mathematics" | "math" | "maths" => Some(VocabularyCategory::Mathematics),
            "physics" => Some(VocabularyCategory::Physics),
            "chemistry" => Some(VocabularyCategory::Chemistry),
            "general_academic" | "general_academic_english" | "general" | "academic" | "" => {
                Some(VocabularyCategory::GeneralAcademic)
            }
            _ => None,
        }
    }
}

/// Snapshot used by the live event pipeline to emit corrected final transcript
/// events to the UI while the raw event continues to persistence untouched.
#[derive(Debug, Clone, Default)]
pub struct VocabularyRuntime {
    pub terms: Vec<String>,
    pub correction_enabled: bool,
}

impl VocabularyRuntime {
    pub fn correct_final(&self, text: &str) -> Option<String> {
        if !self.correction_enabled || self.terms.is_empty() || text.is_empty() {
            return None;
        }
        let corrected = apply_corrections(text, &self.terms);
        if corrected == text {
            None
        } else {
            Some(corrected)
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VocabularyEntry {
    pub id: String,
    pub term: String,
    pub category: VocabularyCategory,
    pub enabled: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VocabularyInput {
    pub term: String,
    #[serde(default)]
    pub category: VocabularyCategory,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

fn default_enabled() -> bool {
    true
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct VocabularyQuery {
    pub search: Option<String>,
    pub category: Option<VocabularyCategory>,
    pub enabled: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VocabularyCategoryInfo {
    pub id: VocabularyCategory,
    pub label: String,
    pub count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VocabularyListResult {
    pub entries: Vec<VocabularyEntry>,
    pub total: u64,
    pub categories: Vec<VocabularyCategoryInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VocabularyImportSummary {
    pub added: usize,
    pub updated: usize,
    pub skipped: usize,
    pub total: usize,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct VocabularyTransferEntry {
    term: String,
    category: VocabularyCategory,
    enabled: bool,
}

/// Normalize and validate a vocabulary term. Whitespace is collapsed to single
/// spaces; the canonical spelling (including case) is what correction rules use.
pub fn sanitize_term(term: &str) -> Result<String, AppError> {
    if term.chars().any(|c| c.is_control()) {
        return Err(AppError::invalid_input(
            "Vocabulary term must not contain control characters.",
        ));
    }
    let collapsed = term.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return Err(AppError::invalid_input(
            "Vocabulary term must not be empty.",
        ));
    }
    if collapsed.chars().count() > MAX_TERM_CHARS {
        return Err(AppError::invalid_input(format!(
            "Vocabulary term must be at most {MAX_TERM_CHARS} characters."
        )));
    }
    if !collapsed.chars().any(|c| c.is_alphanumeric()) {
        return Err(AppError::invalid_input(
            "Vocabulary term must contain at least one letter or digit.",
        ));
    }
    Ok(collapsed)
}

#[inline]
fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn chars_eq_ci(a: char, b: char) -> bool {
    if a == b {
        return true;
    }
    if a.is_ascii() && b.is_ascii() {
        return a.eq_ignore_ascii_case(&b);
    }
    a.to_lowercase().eq(b.to_lowercase())
}

/// Return the byte offset just after a case-insensitive match of `pattern` at
/// `start` in `text`, or `None`.
fn match_at(text: &str, start: usize, pattern: &str) -> Option<usize> {
    let mut end = start;
    let mut text_iter = text[start..].char_indices();
    for pattern_char in pattern.chars() {
        let (offset, text_char) = text_iter.next()?;
        if !chars_eq_ci(text_char, pattern_char) {
            return None;
        }
        end = start + offset + text_char.len_utf8();
    }
    Some(end)
}

/// Conservative whole-word/phrase correction. Enabled vocabulary terms are
/// matched case-insensitively with strict word boundaries and replaced with
/// their canonical spelling (longest matches first). There is no fuzzy,
/// phonetic, stemming or substring matching; all unmatched text, punctuation
/// and whitespace stays byte-for-byte identical.
pub fn apply_corrections<S: AsRef<str>>(text: &str, terms: &[S]) -> String {
    if text.is_empty() {
        return String::new();
    }
    let mut patterns: Vec<(String, String)> = terms
        .iter()
        .filter_map(|raw| {
            let canonical = sanitize_term(raw.as_ref()).ok()?;
            // A term must begin and end with a word character; punctuation-only
            // edges are still matched literally by match_at and boundary check.
            let first = canonical.chars().next()?;
            if !is_word_char(first) {
                return None;
            }
            Some((canonical.to_lowercase(), canonical))
        })
        .collect();
    // Longest first so "Attention Mechanism" wins over "Attention".
    patterns.sort_by(|a, b| {
        b.1.chars()
            .count()
            .cmp(&a.1.chars().count())
            .then_with(|| a.1.cmp(&b.1))
    });
    patterns.dedup_by(|a, b| a.0 == b.0);
    if patterns.is_empty() {
        return text.to_string();
    }

    let mut starts = Vec::new();
    let mut prev_word = false;
    for (index, ch) in text.char_indices() {
        let word = is_word_char(ch);
        if word && !prev_word {
            starts.push(index);
        }
        prev_word = word;
    }

    let mut out = String::with_capacity(text.len());
    let mut cursor = 0usize;
    for start in starts {
        if start < cursor {
            continue;
        }
        let mut matched: Option<(usize, &str)> = None;
        for (lower, canonical) in &patterns {
            if let Some(end) = match_at(text, start, lower) {
                let boundary_ok = text[end..]
                    .chars()
                    .next()
                    .map(|next| !is_word_char(next))
                    .unwrap_or(true);
                // Any punctuation after the term is preserved. For a term that
                // ends with a word character, require a strict word boundary.
                if boundary_ok {
                    matched = Some((end, canonical.as_str()));
                    break;
                }
            }
        }
        if let Some((end, canonical)) = matched {
            out.push_str(&text[cursor..start]);
            out.push_str(canonical);
            cursor = end;
        }
    }
    out.push_str(&text[cursor..]);
    out
}

pub fn export_csv(entries: &[VocabularyEntry]) -> String {
    let mut out = String::from("term,category,enabled\r\n");
    for entry in entries {
        out.push_str(&csv_field(&entry.term));
        out.push(',');
        out.push_str(entry.category.id());
        out.push(',');
        out.push_str(if entry.enabled { "true" } else { "false" });
        out.push_str("\r\n");
    }
    out
}

pub fn export_json(entries: &[VocabularyEntry]) -> Result<String, AppError> {
    let transfer: Vec<VocabularyTransferEntry> = entries
        .iter()
        .map(|entry| VocabularyTransferEntry {
            term: entry.term.clone(),
            category: entry.category,
            enabled: entry.enabled,
        })
        .collect();
    serde_json::to_string_pretty(&transfer)
        .map_err(|error| AppError::internal(format!("Could not encode vocabulary JSON: {error}")))
}

fn csv_field(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

/// Parse RFC4180-style CSV (supports quoted fields, doubled quotes, CRLF/LF,
/// and an optional UTF-8 BOM).
pub fn parse_csv_records(input: &str) -> Result<Vec<Vec<String>>, AppError> {
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut records: Vec<Vec<String>> = Vec::new();
    let mut record: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
            continue;
        }
        match ch {
            '"' if field.is_empty() => in_quotes = true,
            ',' => {
                record.push(std::mem::take(&mut field));
            }
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                record.push(std::mem::take(&mut field));
                records.push(std::mem::take(&mut record));
            }
            '\n' => {
                record.push(std::mem::take(&mut field));
                records.push(std::mem::take(&mut record));
            }
            _ => field.push(ch),
        }
    }
    if in_quotes {
        return Err(AppError::new(
            "vocabulary_import_error",
            "CSV import failed: an opening quote is not closed.",
        ));
    }
    if !field.is_empty() || !record.is_empty() {
        record.push(field);
        records.push(record);
    }
    Ok(records)
}

pub fn parse_csv(input: &str) -> Result<Vec<VocabularyInput>, AppError> {
    let records = parse_csv_records(input)?;
    let mut rows = records
        .into_iter()
        .filter(|r| !r.iter().all(|f| f.trim().is_empty()));
    let mut entries = Vec::new();
    let Some(first) = rows.next() else {
        return Ok(entries);
    };
    let first_is_header = first
        .first()
        .map(|value| value.trim().eq_ignore_ascii_case("term"))
        .unwrap_or(false);
    let mut pending = Some(first);
    loop {
        let row = if let Some(row) = pending.take() {
            row
        } else if let Some(row) = rows.next() {
            row
        } else {
            break;
        };
        if first_is_header
            && row
                .first()
                .map(|v| v.trim().eq_ignore_ascii_case("term"))
                .unwrap_or(false)
        {
            continue;
        }
        parse_csv_row(&row, &mut entries)?;
    }
    Ok(entries)
}

fn parse_csv_row(row: &[String], out: &mut Vec<VocabularyInput>) -> Result<(), AppError> {
    let raw_term = row.first().map(String::as_str).unwrap_or("");
    let term = sanitize_term(raw_term)?;
    let category = row
        .get(1)
        .and_then(|value| VocabularyCategory::parse(value))
        .unwrap_or(VocabularyCategory::GeneralAcademic);
    let enabled = match row
        .get(2)
        .map(|value| value.trim().to_ascii_lowercase())
        .as_deref()
    {
        None | Some("") | Some("true") | Some("1") | Some("yes") | Some("on") => true,
        Some("false") | Some("0") | Some("no") | Some("off") => false,
        Some(_) => true,
    };
    out.push(VocabularyInput {
        term,
        category,
        enabled,
    });
    Ok(())
}

pub fn parse_json(input: &str) -> Result<Vec<VocabularyInput>, AppError> {
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    let value: serde_json::Value = serde_json::from_str(input).map_err(|error| {
        AppError::new(
            "vocabulary_import_error",
            format!("JSON import failed: {error}"),
        )
    })?;
    let array = match &value {
        serde_json::Value::Array(items) => items.clone(),
        serde_json::Value::Object(map) => map
            .get("entries")
            .and_then(|entries| entries.as_array())
            .cloned()
            .ok_or_else(|| {
                AppError::new(
                    "vocabulary_import_error",
                    "JSON import failed: expected an array of entries or an object with an 'entries' array.",
                )
            })?,
        _ => {
            return Err(AppError::new(
                "vocabulary_import_error",
                "JSON import failed: expected an array of vocabulary entries.",
            ));
        }
    };
    let mut entries = Vec::new();
    for (index, item) in array.iter().enumerate() {
        let Some(object) = item.as_object() else {
            return Err(AppError::new(
                "vocabulary_import_error",
                format!("JSON import failed: entry {} is not an object.", index + 1),
            ));
        };
        let raw_term = object
            .get("term")
            .and_then(|value| value.as_str())
            .ok_or_else(|| {
                AppError::new(
                    "vocabulary_import_error",
                    format!(
                        "JSON import failed: entry {} is missing a string 'term'.",
                        index + 1
                    ),
                )
            })?;
        let term = sanitize_term(raw_term)?;
        let category = object
            .get("category")
            .and_then(|value| value.as_str())
            .and_then(VocabularyCategory::parse)
            .unwrap_or(VocabularyCategory::GeneralAcademic);
        let enabled = object
            .get("enabled")
            .and_then(|value| value.as_bool())
            .unwrap_or(true);
        entries.push(VocabularyInput {
            term,
            category,
            enabled,
        });
    }
    Ok(entries)
}

/// Parse import content by file extension ("csv" or "json").
pub fn parse_import(format: &str, content: &str) -> Result<Vec<VocabularyInput>, AppError> {
    match format.trim().to_ascii_lowercase().as_str() {
        "csv" => parse_csv(content),
        "json" => parse_json(content),
        other => Err(AppError::invalid_input(format!(
            "Unsupported vocabulary import format '{other}'. Use CSV or JSON."
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(term: &str, category: VocabularyCategory, enabled: bool) -> VocabularyEntry {
        VocabularyEntry {
            id: format!("id-{term}"),
            term: term.to_string(),
            category,
            enabled,
            created_at: 1,
            updated_at: 1,
        }
    }

    #[test]
    fn correction_is_conservative_whole_word_case_insensitive_and_canonical() {
        let terms = vec![
            "Transformer".to_string(),
            "Gradient Descent".to_string(),
            "Softmax".to_string(),
            "C++".to_string(),
            "Attention Mechanism".to_string(),
            "Attention".to_string(),
        ];
        let raw = "the transformer uses gradient descent, softmax & c++ with attention mechanism; transformers, softmaxes and eigenvalue stay unchanged.";
        let corrected = apply_corrections(raw, &terms);
        assert_eq!(
            corrected,
            "the Transformer uses Gradient Descent, Softmax & C++ with Attention Mechanism; transformers, softmaxes and eigenvalue stay unchanged."
        );
        // No fuzzy matching: a typo is untouched.
        assert_eq!(
            apply_corrections("transfomer modle", &terms),
            "transfomer modle"
        );
        // Punctuation and whitespace outside matched terms are preserved exactly.
        let spaced = "  (transformer)\t\nsoftmax.  ";
        assert_eq!(
            apply_corrections(spaced, &terms),
            "  (Transformer)\t\nSoftmax.  "
        );
    }

    #[test]
    fn correction_respects_word_boundaries_and_disabled_terms_are_excluded() {
        let enabled = vec!["PyTorch".to_string(), "LLM".to_string()];
        assert_eq!(
            apply_corrections("pytorch pytorch2 mypytorch pytorch's llm llms", &enabled),
            "PyTorch pytorch2 mypytorch PyTorch's LLM llms"
        );
        // Disabled terms are simply not part of the rules list.
        assert_eq!(
            apply_corrections("pytorch llm", &["PyTorch".to_string()]),
            "PyTorch llm"
        );
        // A term where one is a substring of another: longest wins.
        let terms = vec!["Neural Network".to_string(), "Neural".to_string()];
        assert_eq!(
            apply_corrections("neural network and neural nets", &terms),
            "Neural Network and Neural nets"
        );
        // Multi-word patterns do not match across punctuation or line breaks.
        assert_eq!(
            apply_corrections(
                "gradient, descent and gradient\ndescent",
                &["Gradient Descent".to_string()]
            ),
            "gradient, descent and gradient\ndescent"
        );
        // Empty input and empty term lists are safe.
        assert_eq!(apply_corrections("", &["Anything".to_string()]), "");
        assert_eq!(
            apply_corrections("unchanged text", &Vec::<String>::new()),
            "unchanged text"
        );
    }

    #[test]
    fn term_sanitization_rejects_empty_long_and_control_values() {
        assert_eq!(
            sanitize_term("  Gradient   Descent ").unwrap(),
            "Gradient Descent"
        );
        assert!(sanitize_term("   ").is_err());
        assert!(sanitize_term("+++").is_err());
        assert!(sanitize_term(&"a".repeat(MAX_TERM_CHARS + 1)).is_err());
        assert!(sanitize_term("bad\nterm").is_err());
        assert!(
            VocabularyCategory::parse("Computer-Science")
                == Some(VocabularyCategory::ComputerScience)
        );
        assert_eq!(VocabularyCategory::parse("unknown"), None);
    }

    #[test]
    fn csv_and_json_export_import_round_trip_with_quoting_and_categories() {
        let entries = vec![
            entry(
                "Transformer",
                VocabularyCategory::ArtificialIntelligence,
                true,
            ),
            entry("Gradient Descent", VocabularyCategory::Mathematics, false),
            entry(
                "Quoted, \"Term\"",
                VocabularyCategory::GeneralAcademic,
                true,
            ),
        ];
        let csv = export_csv(&entries);
        let parsed_csv = parse_csv(&csv).expect("parse csv");
        assert_eq!(parsed_csv.len(), 3);
        assert_eq!(parsed_csv[0].term, "Transformer");
        assert_eq!(
            parsed_csv[0].category,
            VocabularyCategory::ArtificialIntelligence
        );
        assert!(!parsed_csv[1].enabled);
        assert_eq!(parsed_csv[2].term, "Quoted, \"Term\"");

        let json = export_json(&entries).expect("json export");
        let parsed_json = parse_json(&json).expect("parse json");
        assert_eq!(parsed_json.len(), 3);
        assert_eq!(parsed_json[1].term, "Gradient Descent");
        assert_eq!(parsed_json[1].category, VocabularyCategory::Mathematics);
        assert!(!parsed_json[1].enabled);

        // Headerless CSV, BOM, CRLF, flexible category labels, default enabled.
        let simple = "\u{feff}Eigenvalue,Physics\r\nsoftmax,Computer Science,false\r\n";
        let parsed = parse_csv(simple).expect("simple csv");
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].category, VocabularyCategory::Physics);
        assert!(parsed[0].enabled);
        assert_eq!(parsed[1].category, VocabularyCategory::ComputerScience);
        assert!(!parsed[1].enabled);
    }

    #[test]
    fn import_parsing_rejects_malformed_input_with_clear_errors() {
        assert!(parse_csv("\"unterminated,Physics,true").is_err());
        assert!(parse_json("not json").is_err());
        assert!(parse_json(r#"{"wrong": []}"#).is_err());
        assert!(parse_json(r#"[{"category":"Physics"}]"#).is_err());
        assert!(parse_import("txt", "x").is_err());
        // Lenient JSON: wrapper object and missing optional fields.
        let parsed = parse_json(
            r#"{"entries":[{"term":"CUDA"},{"term":"Tensor","category":"AI","enabled":false}]}"#,
        )
        .expect("wrapper json");
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].category, VocabularyCategory::GeneralAcademic);
        assert!(parsed[0].enabled);
        assert_eq!(
            parsed[1].category,
            VocabularyCategory::ArtificialIntelligence
        );
        assert!(!parsed[1].enabled);
    }

    #[test]
    fn runtime_snapshot_emits_only_changed_final_text_and_respects_disable() {
        let runtime = VocabularyRuntime {
            terms: vec!["Transformer".to_string()],
            correction_enabled: true,
        };
        assert_eq!(
            runtime.correct_final("the transformer works"),
            Some("the Transformer works".to_string())
        );
        assert_eq!(runtime.correct_final("unchanged words"), None);
        assert_eq!(runtime.correct_final(""), None);
        let disabled = VocabularyRuntime {
            terms: runtime.terms.clone(),
            correction_enabled: false,
        };
        assert_eq!(disabled.correct_final("the transformer works"), None);
    }
}
