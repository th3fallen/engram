//! Shared HTTP plumbing: client construction, retries with backoff + jitter, error mapping.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use engram_types::{Error, Result};
use reqwest::header::HeaderMap;
use serde_json::Value;

/// Which `engram_types::Error` variant failures map to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Llm,
    Embedding,
    Rerank,
}

impl Kind {
    pub(crate) fn err(self, msg: impl Into<String>) -> Error {
        let msg = msg.into();
        match self {
            Kind::Llm => Error::Llm(msg),
            Kind::Embedding => Error::Embedding(msg),
            Kind::Rerank => Error::Rerank(msg),
        }
    }
}

/// A failed HTTP exchange (after retries).
#[derive(Debug, Clone)]
pub(crate) struct HttpFailure {
    /// HTTP status if the server answered.
    pub status: Option<u16>,
    /// Response body (may be empty).
    pub body: String,
    /// Human-readable description (transport error, decode error, ...).
    pub message: String,
}

impl HttpFailure {
    pub(crate) fn into_error(self, kind: Kind, label: &str) -> Error {
        let msg = match self.status {
            Some(s) => format!("{label}: HTTP {s}: {}", truncate(&self.body, 500)),
            None => format!("{label}: {}", self.message),
        };
        kind.err(msg)
    }

    /// Lower-cased body, for matching provider error messages.
    pub(crate) fn body_lc(&self) -> String {
        self.body.to_lowercase()
    }

    pub(crate) fn is_bad_request(&self) -> bool {
        matches!(self.status, Some(400 | 422))
    }
}

/// Truncate to at most `max` chars (on a char boundary), adding an ellipsis.
pub(crate) fn truncate(s: &str, max: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max).collect();
        out.push('…');
        out
    }
}

#[derive(Clone)]
pub(crate) struct Http {
    client: reqwest::Client,
    timeout: Duration,
    max_retries: u32,
    /// Base delay for exponential backoff (when no `Retry-After` is given).
    pub(crate) backoff_base: Duration,
}

impl Http {
    pub(crate) fn new(timeout_secs: u64, max_retries: u32) -> Result<Self> {
        let timeout = Duration::from_secs(if timeout_secs == 0 { 120 } else { timeout_secs });
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15).min(timeout))
            .user_agent(concat!("engram/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| Error::Config(format!("building HTTP client: {e}")))?;
        Ok(Self { client, timeout, max_retries, backoff_base: Duration::from_millis(500) })
    }

    /// Send a request (rebuilt by `make` on every attempt) and parse a JSON body.
    /// Retries on 408/425/429/5xx/52x, timeouts and connection errors.
    pub(crate) async fn send_json<F>(&self, make: F) -> std::result::Result<Value, HttpFailure>
    where
        F: Fn(&reqwest::Client) -> reqwest::RequestBuilder,
    {
        let mut attempt: u32 = 0;
        loop {
            let res = make(&self.client).timeout(self.timeout).send().await;
            let (failure, retry_after) = match res {
                Ok(resp) => {
                    let status = resp.status();
                    let retry_after = parse_retry_after(resp.headers());
                    match resp.text().await {
                        Ok(body) if status.is_success() => {
                            return serde_json::from_str::<Value>(&body).map_err(|e| HttpFailure {
                                status: None,
                                body: body.clone(),
                                message: format!("invalid JSON response ({e}): {}", truncate(&body, 300)),
                            });
                        }
                        Ok(body) => {
                            let f = HttpFailure {
                                status: Some(status.as_u16()),
                                message: format!("HTTP {}", status.as_u16()),
                                body,
                            };
                            if !retryable_status(status.as_u16()) {
                                return Err(f);
                            }
                            (f, retry_after)
                        }
                        Err(e) => (
                            HttpFailure {
                                status: None,
                                body: String::new(),
                                message: format!("reading response body: {e}"),
                            },
                            None,
                        ),
                    }
                }
                Err(e) => {
                    let f = HttpFailure { status: None, body: String::new(), message: describe(&e) };
                    if !(e.is_timeout() || e.is_connect() || e.is_request() || e.is_body()) {
                        return Err(f);
                    }
                    (f, None)
                }
            };
            if attempt >= self.max_retries {
                return Err(failure);
            }
            let delay = backoff(self.backoff_base, attempt, retry_after);
            tracing::debug!(attempt, ?delay, error = %failure.message, "retrying request");
            tokio::time::sleep(delay).await;
            attempt += 1;
        }
    }
}

fn describe(e: &reqwest::Error) -> String {
    let mut s = if e.is_timeout() {
        "request timed out".to_string()
    } else if e.is_connect() {
        "connection failed".to_string()
    } else {
        "request failed".to_string()
    };
    if let Some(url) = e.url() {
        s.push_str(&format!(" ({})", url.as_str().split('?').next().unwrap_or("")));
    }
    s.push_str(&format!(": {e}"));
    let mut src = std::error::Error::source(e);
    while let Some(inner) = src {
        s.push_str(&format!(": {inner}"));
        src = inner.source();
    }
    s
}

fn retryable_status(s: u16) -> bool {
    matches!(s, 408 | 425 | 429 | 500 | 502 | 503 | 504 | 520..=529)
}

fn parse_retry_after(h: &HeaderMap) -> Option<Duration> {
    let v = h.get("retry-after-ms").and_then(|v| v.to_str().ok()).and_then(|v| v.trim().parse::<f64>().ok());
    if let Some(ms) = v
        && ms.is_finite()
        && ms >= 0.0
    {
        return Some(Duration::from_secs_f64(ms / 1000.0));
    }
    let v = h.get(reqwest::header::RETRY_AFTER)?.to_str().ok()?.trim().parse::<f64>().ok()?;
    if v.is_finite() && v >= 0.0 { Some(Duration::from_secs_f64(v)) } else { None }
}

fn jitter_fraction() -> f64 {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
    // xorshift-style scramble of the nanos so consecutive calls differ.
    let mut x = (nanos as u64) ^ 0x9E37_79B9_7F4A_7C15;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    (x % 1000) as f64 / 1000.0
}

fn backoff(base: Duration, attempt: u32, retry_after: Option<Duration>) -> Duration {
    const MAX: Duration = Duration::from_secs(60);
    if let Some(ra) = retry_after {
        return ra.min(MAX);
    }
    let exp = base.saturating_mul(1u32 << attempt.min(10)).min(Duration::from_secs(20));
    let jitter = exp.mul_f64(0.5 * jitter_fraction());
    (exp + jitter).min(MAX)
}

/// Join a base URL and a path with exactly one slash.
pub(crate) fn join(base: &str, path: &str) -> String {
    format!("{}/{}", base.trim_end_matches('/'), path.trim_start_matches('/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_grows_and_honours_retry_after() {
        let b = Duration::from_millis(100);
        assert!(backoff(b, 0, None) >= Duration::from_millis(100));
        assert!(backoff(b, 0, None) <= Duration::from_millis(150));
        assert!(backoff(b, 3, None) >= Duration::from_millis(800));
        assert_eq!(backoff(b, 3, Some(Duration::from_secs(2))), Duration::from_secs(2));
        assert_eq!(backoff(b, 0, Some(Duration::from_secs(600))), Duration::from_secs(60));
    }

    #[test]
    fn truncation() {
        assert_eq!(truncate("abc", 5), "abc");
        assert_eq!(truncate("abcdef", 3), "abc…");
        assert_eq!(truncate("ééééé", 2), "éé…");
    }

    #[test]
    fn joins() {
        assert_eq!(join("http://x/v1/", "/chat"), "http://x/v1/chat");
        assert_eq!(join("http://x/v1", "chat"), "http://x/v1/chat");
    }
}
