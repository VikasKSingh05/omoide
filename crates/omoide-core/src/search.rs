use regex::Regex;
use std::sync::OnceLock;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Query {
    pub text: String,
    pub apps: Vec<String>,
    pub kinds: Vec<String>,
    pub since_days: Option<i64>,
    pub pinned_only: bool,
    pub terms: Vec<String>,
}

pub fn parse_query(raw: &str) -> Query {
    static FILTER: OnceLock<Regex> = OnceLock::new();
    static TERM: OnceLock<Regex> = OnceLock::new();
    let filter = FILTER.get_or_init(|| {
        Regex::new(r"(?i)\b(app|since|kind|pin):([^\s]+)").expect("valid filter regex")
    });
    let term_re = TERM.get_or_init(|| Regex::new(r"[\w\p{Han}]{2,}").expect("valid term regex"));

    let mut apps = Vec::new();
    let mut kinds = Vec::new();
    let mut since_days = None;
    let mut pinned_only = false;
    let without_filters = filter.replace_all(raw, |caps: &regex::Captures| {
        let name = caps[1].to_ascii_lowercase();
        let value = caps[2].trim();
        match name.as_str() {
            "app" if !value.is_empty() => apps.push(value.to_ascii_lowercase()),
            "kind"
                if matches!(
                    value.to_ascii_lowercase().as_str(),
                    "text" | "image" | "html"
                ) =>
            {
                kinds.push(value.to_ascii_lowercase())
            }
            "since" => {
                let digits: String = value.chars().take_while(|c| c.is_ascii_digit()).collect();
                let suffix: String = value[digits.len()..].to_ascii_lowercase();
                if !digits.is_empty() && matches!(suffix.as_str(), "" | "d" | "day" | "days") {
                    since_days = digits.parse::<i64>().ok();
                }
            }
            "pin" if matches!(value.to_ascii_lowercase().as_str(), "1" | "true" | "yes") => {
                pinned_only = true
            }
            _ => {}
        }
        " "
    });

    let text = without_filters
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let mut terms = Vec::new();
    for caps in term_re.captures_iter(&text.to_lowercase()) {
        let term = caps[0].to_owned();
        if !terms.contains(&term) {
            terms.push(term);
        }
    }

    Query {
        text,
        apps,
        kinds,
        since_days,
        pinned_only,
        terms,
    }
}

pub fn build_fts_expression(text: &str) -> Option<String> {
    let parts: Vec<String> = text
        .split_whitespace()
        .map(|word| word.replace('"', "").trim().to_owned())
        .filter(|word| !word.is_empty())
        .map(|word| format!("\"{word}\"*"))
        .collect();
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" AND "))
    }
}

pub fn escape_like(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

pub fn highlight_positions(text: &str, terms: &[String], width: usize) -> Vec<(usize, usize)> {
    let chars: Vec<char> = text.chars().collect();
    let lower: Vec<char> = text.to_lowercase().chars().collect();
    let mut ranges: Vec<(usize, usize)> = Vec::new();

    for term in terms.iter().take(32) {
        if term.chars().count() < 2 {
            continue;
        }
        let needle: Vec<char> = term.to_lowercase().chars().collect();
        if needle.is_empty() || needle.len() > lower.len() {
            continue;
        }
        let mut start = 0;
        while start + needle.len() <= lower.len() {
            if lower[start..start + needle.len()] == needle[..] {
                let end = start + needle.len();
                if !ranges.iter().any(|&(s, e)| start < e && s < end) {
                    ranges.push((start, end));
                }
                start = end;
            } else {
                start += 1;
            }
        }
    }

    ranges.sort_unstable();
    let mut bounded = Vec::new();
    for (start, end) in ranges {
        if start >= chars.len() {
            continue;
        }
        bounded.push((start.min(chars.len()), end.min(chars.len())));
    }
    bounded.truncate(width);
    bounded
}

pub fn char_slice(text: &str, start: usize, end: usize) -> String {
    text.chars()
        .skip(start)
        .take(end.saturating_sub(start))
        .collect()
}

pub fn make_snippet(text: &str, terms: &[String], width: usize) -> String {
    if text.is_empty() {
        return String::new();
    }
    let length = text.chars().count();
    if length <= width {
        return text.to_owned();
    }
    let positions = highlight_positions(text, terms, 1);
    let start = positions
        .first()
        .map_or(0, |(start, _)| start.saturating_sub(width / 3))
        .min(length.saturating_sub(width));
    let end = (start + width).min(length);
    let prefix = if start > 0 { "…" } else { "" };
    let suffix = if end < length { "…" } else { "" };
    format!("{prefix}{}{suffix}", char_slice(text, start, end))
}
