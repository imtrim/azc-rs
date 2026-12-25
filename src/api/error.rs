use std::{
    collections::HashMap,
    fmt,
    sync::{OnceLock, RwLock},
};

use serde_json::Value;

use super::de;
use crate::util;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApiError {
    Network(String),
    Api { status: u16, code: String, message: String },
    Decode(String),
    InvalidKey,
    Local(String),
}

pub type Result<T> = std::result::Result<T, ApiError>;

type Texts = HashMap<String, String>;

static ERROR_TEXTS: OnceLock<RwLock<Texts>> = OnceLock::new();

fn error_texts() -> &'static RwLock<Texts> {
    ERROR_TEXTS.get_or_init(|| RwLock::new(HashMap::new()))
}

pub fn set_error_texts(v: &Value) {
    let Some(obj) = v.as_object() else { return };
    let texts = obj
        .iter()
        .map(|(code, t)| (code.clone(), t.get("en").map(de::value_to_string).unwrap_or_default()))
        .filter(|(_, text)| !text.is_empty());
    if let Ok(mut w) = error_texts().write() {
        w.extend(texts);
    }
}

fn localized(code: &str) -> Option<String> {
    let map = error_texts().read().ok()?;
    map.get(code).map(|t| t.replace("%entity%", "object"))
}

impl ApiError {
    pub fn from_body(status: u16, body: &str) -> Self {
        let Ok(v @ Value::Object(_)) = serde_json::from_str::<Value>(body) else {
            return Self::Api { status, code: String::new(), message: summarize_non_json(body) };
        };
        let code = v.get("error").map(de::value_to_string).unwrap_or_default();
        let message = match v.get("message") {
            Some(Value::Array(a)) => a.iter().map(de::value_to_string).collect::<Vec<_>>().join("; "),
            Some(m) => de::value_to_string(m),
            None => String::new(),
        };
        Self::Api { status, code, message }
    }

    pub fn from_reqwest(e: &reqwest::Error) -> Self {
        let mut text = e.to_string();
        let mut src = std::error::Error::source(e);
        while let Some(s) = src {
            text.push_str(": ");
            text.push_str(&s.to_string());
            src = s.source();
        }
        Self::Network(text)
    }

    pub const fn is_uncertain(&self) -> bool {
        matches!(self, Self::Network(_) | Self::Decode(_) | Self::Api { status: 500.., .. })
    }

    pub const fn is_transient(&self) -> bool {
        matches!(self, Self::Network(_) | Self::Api { status: 429 | 502 | 503 | 504, .. })
    }
}

fn summarize_non_json(body: &str) -> String {
    let lower = body.to_ascii_lowercase();
    for (open, close) in [("<title>", "</title>"), ("<h1>", "</h1>")] {
        let found = lower.find(open).and_then(|i| {
            let start = i + open.len();
            lower[start..].find(close).map(|len| util::strip_html(&body[start..start + len]))
        });
        if let Some(t) = found.filter(|t| !t.is_empty()) {
            return t;
        }
    }
    let text = util::strip_html(body);
    util::trunc(text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default(), 120)
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Network(e) => write!(f, "network error: {e}"),
            Self::Decode(e) => write!(f, "unexpected API response: {e}"),
            Self::Local(e) => f.write_str(e),
            Self::InvalidKey => f.write_str("API key has characters that can't be sent: check the keyboard layout"),
            Self::Api { status: 401, .. } => f.write_str("API key rejected (401): check the key"),
            Self::Api { status, code, message } if code.is_empty() => {
                let starts_with_status = message.starts_with(&status.to_string());
                if *status >= 500 {
                    let what = "Aéza API is temporarily unavailable";
                    match (starts_with_status, message.is_empty()) {
                        (true, _) => write!(f, "{what} ({message})"),
                        (_, true) => write!(f, "{what} (HTTP {status})"),
                        _ => write!(f, "{what} (HTTP {status}: {message})"),
                    }
                } else if starts_with_status {
                    f.write_str(message)
                } else if message.is_empty() {
                    write!(f, "HTTP {status}")
                } else {
                    write!(f, "{message} (HTTP {status})")
                }
            }
            Self::Api { status, code, message } => {
                let text =
                    localized(code).unwrap_or_else(|| if message.is_empty() { code.clone() } else { message.clone() });
                write!(f, "{text} (HTTP {status})")
            }
        }
    }
}

impl std::error::Error for ApiError {}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn api(status: u16, code: &str, message: &str) -> ApiError {
        ApiError::Api { status, code: code.into(), message: message.into() }
    }

    #[test]
    fn json_errors() {
        assert_eq!(
            ApiError::from_body(
                400,
                r#"{"statusCode":400,"message":["name too long","bad ttl"],"error":"validation"}"#
            ),
            api(400, "validation", "name too long; bad ttl")
        );
        assert_eq!(ApiError::from_body(404, r#"{"error":"not_found"}"#), api(404, "not_found", ""));
        assert_eq!(ApiError::from_body(409, r#"{"message":"busy"}"#), api(409, "", "busy"));
    }

    #[test]
    fn html_and_text_errors() {
        let body = "<html><head><title>504 Gateway Time-out</title></head><body><h1>504</h1></body></html>";
        assert_eq!(ApiError::from_body(504, body), api(504, "", "504 Gateway Time-out"));
        assert_eq!(
            ApiError::from_body(502, "<html><body><h1>Bad gateway</h1></body></html>"),
            api(502, "", "Bad gateway")
        );
        assert_eq!(ApiError::from_body(502, "\n  Bad gateway\nupstream died"), api(502, "", "Bad gateway"));
        assert_eq!(ApiError::from_body(500, ""), api(500, "", ""));
        assert_eq!(ApiError::from_body(500, "[1,2]"), api(500, "", "[1,2]"));
    }

    #[test]
    fn transient_detection() {
        assert!(ApiError::Network("x".into()).is_transient());
        for s in [429, 502, 503, 504] {
            assert!(api(s, "", "").is_transient(), "{s}");
        }
        for s in [400, 401, 404, 500] {
            assert!(!api(s, "", "").is_transient(), "{s}");
        }
        assert!(!ApiError::Decode("x".into()).is_transient());
    }

    #[test]
    fn display_texts() {
        assert_eq!(ApiError::Network("timeout".into()).to_string(), "network error: timeout");
        assert_eq!(ApiError::Decode("eof".into()).to_string(), "unexpected API response: eof");
        assert!(api(401, "not_auth", "").to_string().starts_with("API key rejected"));
        assert_eq!(
            api(504, "", "504 Gateway Time-out").to_string(),
            "Aéza API is temporarily unavailable (504 Gateway Time-out)"
        );
        assert_eq!(api(503, "", "").to_string(), "Aéza API is temporarily unavailable (HTTP 503)");
        assert_eq!(api(500, "", "boom").to_string(), "Aéza API is temporarily unavailable (HTTP 500: boom)");
        assert_eq!(api(404, "", "404 Not Found").to_string(), "404 Not Found");
        assert_eq!(api(418, "", "").to_string(), "HTTP 418");
        assert_eq!(api(400, "", "bad").to_string(), "bad (HTTP 400)");
        assert_eq!(api(400, "weird_code", "").to_string(), "weird_code (HTTP 400)");
        assert_eq!(api(400, "weird_code", "details").to_string(), "details (HTTP 400)");
    }

    #[test]
    fn error_dictionary() {
        set_error_texts(&json!({
            "zz_test_exists": {"en": "%entity% already exists"},
            "zz_test_no_en": {"other": "x"}
        }));
        assert_eq!(api(409, "zz_test_exists", "").to_string(), "object already exists (HTTP 409)");
        assert_eq!(api(409, "zz_test_no_en", "").to_string(), "zz_test_no_en (HTTP 409)");
        set_error_texts(&json!("not an object"));
    }
}
