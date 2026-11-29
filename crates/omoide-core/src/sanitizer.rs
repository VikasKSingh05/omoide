use regex::Regex;
use std::sync::OnceLock;

const BLOCKED_APP_PARTS: &[&str] = &[
    "1password",
    "bitwarden",
    "keepass",
    "kwallet",
    "lastpass",
    "dashlane",
    "enpass",
    "authy",
    "authenticator",
    "credential",
    "vault",
    "passwords",
];

const SECRET_SOURCES: &[&str] = &[
    r"(?i)-----BEGIN [A-Z ]*PRIVATE KEY-----",
    r"(?i)\bAKIA[0-9A-Z]{16}\b",
    r"(?i)\bgh[pousr]_[A-Za-z0-9]{20,}\b",
    r"(?i)github_pat_[A-Za-z0-9_]{20,}",
    r"(?i)\bsk-[A-Za-z0-9_-]{20,}\b",
    r"(?i)\bsk_live_[A-Za-z0-9]{16,}\b",
    r"(?i)\bxox[baprs]-[A-Za-z0-9-]{10,}\b",
    r"(?i)\beyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\b",
    r##"(?i)(?:password|passwd|secret|token|api[_-]?key)\s*[:=]\s*["']?[A-Za-z0-9+/=_-]{16,}"##,
];

fn secret_patterns() -> &'static [Regex] {
    static PATTERNS: OnceLock<Vec<Regex>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        SECRET_SOURCES
            .iter()
            .map(|source| Regex::new(source).expect("valid secret pattern"))
            .collect()
    })
}

pub fn is_blocked_app(app_name: &str) -> bool {
    let lowered = app_name.to_ascii_lowercase();
    BLOCKED_APP_PARTS.iter().any(|part| lowered.contains(part))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Decision {
    pub allowed: bool,
    pub text: String,
    pub reason: String,
    pub blocked: bool,
}

impl Decision {
    fn allow(text: impl Into<String>) -> Self {
        Self {
            allowed: true,
            text: text.into(),
            reason: String::new(),
            blocked: false,
        }
    }

    fn deny(text: impl Into<String>, reason: impl Into<String>) -> Self {
        Self {
            allowed: false,
            text: text.into(),
            reason: reason.into(),
            blocked: true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Sanitizer {
    pub extra_blocked_apps: Vec<String>,
    pub redact_agent: bool,
}

impl Default for Sanitizer {
    fn default() -> Self {
        Self {
            extra_blocked_apps: Vec::new(),
            redact_agent: true,
        }
    }
}

impl Sanitizer {
    pub fn new(extra_blocked_apps: impl IntoIterator<Item = String>, redact_agent: bool) -> Self {
        Self {
            extra_blocked_apps: extra_blocked_apps
                .into_iter()
                .map(|value| value.to_ascii_lowercase())
                .collect(),
            redact_agent,
        }
    }

    pub fn check(&self, text: &str, source_app: &str) -> Decision {
        let lowered_app = source_app.to_ascii_lowercase();
        if is_blocked_app(source_app)
            || self
                .extra_blocked_apps
                .iter()
                .any(|part| !part.is_empty() && lowered_app.contains(part))
        {
            return Decision::deny("", "blocked source app");
        }
        if has_secret(text) {
            return Decision::deny("[blocked: possible credential]", "secret pattern");
        }
        Decision::allow(text)
    }

    pub fn redact(&self, text: &str) -> String {
        if !self.redact_agent {
            return text.to_owned();
        }
        let mut result = text.to_owned();
        for pattern in secret_patterns() {
            result = pattern.replace_all(&result, "[redacted]").into_owned();
        }
        result
    }
}

pub fn has_secret(text: &str) -> bool {
    secret_patterns()
        .iter()
        .any(|pattern| pattern.is_match(text))
}
