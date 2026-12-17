//! Marian/Moses punctuation normalization used before SentencePiece encoding.
//!
//! The Python MarianTokenizer pipeline applies `sacremoses.MosesPunctNormalizer`
//! to source text. The native PoC deliberately omitted it; production translation
//! applies the same deterministic rules before every native tokenization step.
//! This is a focused port of the substitutions used by sacremoses for the
//! OPUS-MT models (including `de`/`fr` quote-and-comma and number rules).

fn replace_all(text: &str, from: &str, to: &str) -> String {
    if from.is_empty() {
        return text.to_string();
    }
    text.replace(from, to)
}

/// Collapse runs of ASCII spaces to one space (`" +"` in the Perl/Python rules).
fn collapse_ascii_spaces(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut previous_space = false;
    for ch in text.chars() {
        if ch == ' ' {
            if !previous_space {
                out.push(' ');
            }
            previous_space = true;
        } else {
            out.push(ch);
            previous_space = false;
        }
    }
    out
}

/// `\) ([.!:?;,])` -> `)<punct>`.
fn normalize_paren_punctuation(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == ')' && i + 2 < chars.len() && chars[i + 1] == ' ' {
            let next = chars[i + 2];
            if matches!(next, '.' | '!' | ':' | '?' | ';' | ',') {
                out.push(')');
                out.push(next);
                i += 3;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// `(\d) %` -> `$1%`.
fn normalize_digit_space_percent(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit()
            && i + 2 < chars.len()
            && chars[i + 1] == ' '
            && chars[i + 2] == '%'
        {
            out.push(chars[i]);
            out.push('%');
            i += 3;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn normalize_generic_whitespace(text: &str) -> String {
    let mut text = text.replace('\r', "");
    text = replace_all(&text, "(", " (");
    text = replace_all(&text, ")", ") ");
    text = collapse_ascii_spaces(&text);
    text = normalize_paren_punctuation(&text);
    text = replace_all(&text, "( ", "(");
    text = replace_all(&text, " )", ")");
    text = normalize_digit_space_percent(&text);
    text = replace_all(&text, " :", ":");
    text = replace_all(&text, " ;", ";");
    text
}

fn normalize_unicode_punctuation(text: &str) -> String {
    let mut text = text.to_string();
    // NORMALIZE_UNICODE_IF_NOT_PENN (penn=True in sacremoses defaults).
    text = replace_all(&text, "`", "'");
    text = replace_all(&text, "''", " \" ");

    for (from, to) in [
        ("„", "\""),
        ("“", "\""),
        ("”", "\""),
        ("–", "-"),
        ("—", " - "),
    ] {
        text = replace_all(&text, from, to);
    }
    text = collapse_ascii_spaces(&text);
    text = replace_all(&text, "´", "'");
    // ([a-zA-Z])‘([a-zA-Z]) / ([a-zA-Z])’([a-zA-Z]) and standalone replacements
    // all reduce to replacing the curly apostrophes with ASCII apostrophes.
    for (from, to) in [("‘", "'"), ("‚", "'"), ("’", "'")] {
        text = replace_all(&text, from, to);
    }
    text = replace_all(&text, "''", "\"");
    text = replace_all(&text, "´´", "\"");
    text = replace_all(&text, "…", "...");

    // FRENCH_QUOTES
    text = replace_all(&text, "\u{00A0}«\u{00A0}", "\"");
    text = replace_all(&text, "«\u{00A0}", "\"");
    text = replace_all(&text, "«", "\"");
    text = replace_all(&text, "\u{00A0}»\u{00A0}", "\"");
    text = replace_all(&text, "\u{00A0}»", "\"");
    text = replace_all(&text, "»", "\"");

    // HANDLE_PSEUDO_SPACES
    text = replace_all(&text, "\u{00A0}%", "%");
    text = replace_all(&text, "nº\u{00A0}", "nº ");
    text = replace_all(&text, "\u{00A0}:", ":");
    text = replace_all(&text, "\u{00A0}ºC", " ºC");
    text = replace_all(&text, "\u{00A0}cm", " cm");
    text = replace_all(&text, "\u{00A0}?", "?");
    text = replace_all(&text, "\u{00A0}!", "!");
    text = replace_all(&text, "\u{00A0};", ";");
    text = replace_all(&text, ",\u{00A0}", ", ");
    collapse_ascii_spaces(&text)
}

/// English rule: `"([,.]+)` -> `$1"`.
fn normalize_english_quote_commas(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '"' && i + 1 < chars.len() && matches!(chars[i + 1], ',' | '.') {
            let mut j = i + 1;
            while j < chars.len() && matches!(chars[j], ',' | '.') {
                j += 1;
            }
            for ch in &chars[i + 1..j] {
                out.push(*ch);
            }
            out.push('"');
            i = j;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// German/Spanish/French rules: `,"` -> `",` and `(\.+)"(\s*[^<])` -> `"$1$2`.
fn normalize_quote_commas(text: &str) -> String {
    let mut text = replace_all(text, ",\"", "\",");
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '.' {
            let mut j = i;
            while j < chars.len() && chars[j] == '.' {
                j += 1;
            }
            if j < chars.len() && chars[j] == '"' {
                let mut k = j + 1;
                while k < chars.len() && chars[k].is_whitespace() {
                    k += 1;
                }
                if k < chars.len() && chars[k] != '<' {
                    out.push('"');
                    for ch in &chars[i..j] {
                        out.push(*ch);
                    }
                    // The whitespace/next character naturally follows in the
                    // remaining input (the quote is the only moved character).
                    i = j + 1;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    text = out;
    text
}

/// Number normalization: digit NBSP digit becomes `digit,digit` for de/es/cz/cs/fr
/// and `digit.digit` otherwise.
fn normalize_number_nbsp(text: &str, comma: bool) -> String {
    let chars: Vec<char> = text.chars().collect();
    let separator = if comma { ',' } else { '.' };
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit()
            && i + 2 < chars.len()
            && chars[i + 1] == '\u{00A0}'
            && chars[i + 2].is_ascii_digit()
        {
            out.push(chars[i]);
            out.push(separator);
            out.push(chars[i + 2]);
            i += 3;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Apply the equivalent of `MosesPunctNormalizer(source_lang).normalize(text)`
/// and trim outer whitespace, matching `MarianTokenizer.normalize`.
pub fn normalize_source_text(text: &str, source_lang: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let mut result = normalize_generic_whitespace(text);
    result = normalize_unicode_punctuation(&result);

    let lang = source_lang.trim();
    if lang == "en" {
        result = normalize_english_quote_commas(&result);
    } else if lang == "de" || lang == "es" || lang == "fr" {
        result = normalize_quote_commas(&result);
    }
    let comma_numbers = matches!(lang, "de" | "es" | "cz" | "cs" | "fr");
    result = normalize_number_nbsp(&result, comma_numbers);
    result.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_sacremoses_examples_for_supported_models() {
        let cases = [
            (
                "Hello, world! “Smart quotes” — dash… 50% & $10.",
                "Hello, world! \"Smart quotes\" - dash... 50% & $10.",
            ),
            ("Café déjà vu — 日本語 100 %", "Café déjà vu - 日本語 100%"),
            (
                "Don't stop! Can't you see? It's 1,000.50.",
                "Don't stop! Can't you see? It's 1,000.50.",
            ),
            (
                "Hello\u{00A0}world\u{2003}test",
                "Hello\u{00A0}world\u{2003}test",
            ),
            (
                "«Bonjour» — l’élève; 3:30 p.m.!",
                "\"Bonjour\" - l'élève; 3:30 p.m.!",
            ),
            ("A  B\tC\nD", "A B\tC\nD"),
            (
                "“Quoted” ‘single’ – em—dash",
                "\"Quoted\" 'single' - em - dash",
            ),
            ("Price: 12 € / £5 / ¥100", "Price: 12 € / £5 / ¥100"),
        ];
        for (input, expected) in cases {
            assert_eq!(normalize_source_text(input, "eng"), expected, "{input}");
            assert_eq!(normalize_source_text(input, "de"), expected, "{input}");
            assert_eq!(normalize_source_text(input, "spa"), expected, "{input}");
            assert_eq!(normalize_source_text(input, "ja"), expected, "{input}");
            assert_eq!(normalize_source_text(input, "fr"), expected, "{input}");
        }
    }

    #[test]
    fn quote_and_number_rules_follow_source_language() {
        // en/eng normalization uses the comma-after-quote rule only for exact "en".
        assert_eq!(
            normalize_source_text("He said \"Hello\", then left.", "eng"),
            "He said \"Hello\", then left."
        );
        assert_eq!(
            normalize_source_text("He said \"Hello\", then left.", "en"),
            "He said \"Hello,\" then left."
        );
        // de/fr move commas inside quotes and trailing periods before quotes.
        for lang in ["de", "fr"] {
            assert_eq!(
                normalize_source_text("He said \"Hello\", then left.", lang),
                "He said \"Hello\", then left."
            );
            assert_eq!(
                normalize_source_text("He said ,\"Hello\".", lang),
                "He said \",Hello\"."
            );
            assert_eq!(
                normalize_source_text("He said \"Hello.\" Then left.", lang),
                "He said \"Hello\". Then left."
            );
            assert_eq!(normalize_source_text("End. Next", lang), "End. Next");
        }
        // Number NBSP rules.
        assert_eq!(normalize_source_text("1\u{00A0}000", "eng"), "1.000");
        assert_eq!(normalize_source_text("1\u{00A0}000", "de"), "1,000");
        assert_eq!(normalize_source_text("1\u{00A0}000", "fr"), "1,000");
        assert_eq!(normalize_source_text("1\u{00A0}000", "spa"), "1.000");
        // Whitespace trimming and empty handling.
        assert_eq!(normalize_source_text("  hello  ", "eng"), "hello");
        assert_eq!(normalize_source_text("", "eng"), "");
    }
}
