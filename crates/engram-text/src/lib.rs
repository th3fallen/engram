//! Pure text utilities used by the engine. No I/O, no models.
//!
//! PUBLIC API CONTRACT: `engram-core` calls exactly these functions/types. Implement the
//! bodies; do not change signatures.

use chrono::{DateTime, Utc};
use engram_types::{ChatMessage, RedactionConfig, RedactionHit, RedactionMode, Result, TimeRange};

mod annotate;
mod chunk;
mod llm;
mod names;
mod redact;
mod time;

#[cfg(test)]
mod tests;

// ---------------------------------------------------------------------------
// Memory defense: secret / PII redaction
// ---------------------------------------------------------------------------

/// Compiled set of detection patterns.
///
/// Always-on secret patterns (≈35): AWS access key id / secret key, GitHub tokens (ghp_, gho_, ghu_,
/// ghs_, ghr_, github_pat_), GitLab PAT, OpenAI (`sk-…`, `sk-proj-…`), Anthropic (`sk-ant-…`),
/// Google API key (`AIza…`), Google OAuth client secret, Slack tokens (`xox[abprs]-…`) and webhooks,
/// Stripe live/test secret & restricted keys, Twilio, SendGrid, Mailgun, npm tokens, PyPI tokens,
/// Hugging Face tokens (`hf_…`), Discord bot tokens & webhooks, Telegram bot tokens, Azure storage
/// connection strings / account keys, DigitalOcean tokens, Shopify tokens, Square, Heroku API keys,
/// JWTs, PEM private key blocks (RSA/EC/OPENSSH/PGP/generic), passwords in URLs
/// (`scheme://user:pass@host`), generic `password=` / `secret=` / `api_key=` / `token=` assignments
/// with a non-trivial value, database connection strings with credentials, bearer tokens in
/// `Authorization:` headers.
///
/// PII patterns (only when `cfg.pii`): email, phone numbers (E.164 / NANP-ish), US SSN,
/// credit card numbers (13–19 digits with separators, Luhn-validated), IBAN, IPv4 addresses.
///
/// `cfg.custom_patterns` are compiled too and reported as kind `"custom"`.
pub struct Redactor {
    patterns: Vec<redact::Pattern>,
}

impl Redactor {
    /// Errors with `Error::Config` if a custom pattern does not compile.
    pub fn new(cfg: &RedactionConfig) -> Result<Self> {
        Ok(Redactor { patterns: redact::build(cfg)? })
    }

    /// Count matches per kind without modifying the text.
    pub fn scan(&self, text: &str) -> Vec<RedactionHit> {
        redact::hits(&redact::find_spans(&self.patterns, text))
    }

    /// Replace every match with `[REDACTED:<kind>]`. Returns new text and hits (kind, count).
    pub fn redact(&self, text: &str) -> (String, Vec<RedactionHit>) {
        redact::redact(&self.patterns, text)
    }

    /// `Off` → unchanged, no hits. `Redact` → `redact`. `Block` → `Err(Error::Blocked(..))` naming
    /// the kinds found if anything matched, else unchanged.
    pub fn apply(&self, text: &str, mode: RedactionMode) -> Result<(String, Vec<RedactionHit>)> {
        match mode {
            RedactionMode::Off => Ok((text.to_string(), Vec::new())),
            RedactionMode::Redact => Ok(self.redact(text)),
            RedactionMode::Block => {
                let hits = self.scan(text);
                if hits.is_empty() {
                    Ok((text.to_string(), hits))
                } else {
                    let kinds: Vec<String> =
                        hits.iter().map(|h| format!("{} ({})", h.kind, h.count)).collect();
                    Err(engram_types::Error::Blocked(format!(
                        "content contains sensitive data: {}",
                        kinds.join(", ")
                    )))
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Time
// ---------------------------------------------------------------------------

/// Detect a time expression in a natural-language query and resolve it to a UTC range relative to
/// `reference` ("now"). Returns `None` if the query has no temporal constraint.
///
/// Must handle (case-insensitive, anywhere in the sentence), at minimum:
/// today, yesterday, tomorrow, tonight, this morning; this/last/next week|month|year|weekend;
/// "N days/weeks/months/years ago" (digits and words one..twelve; "a couple of", "a few" ≈ 2/3);
/// "in the last/past N days|weeks|months|years"; "recently"/"lately" (last 30 days);
/// weekday names ("on Monday", "last Friday" → most recent such day before reference);
/// month names with optional year ("in March", "March 2024", "March 5th", "5 March 2024")
/// — a bare month resolves to the most recent occurrence not after `reference`;
/// bare years ("in 2023"); ISO dates ("2024-03-05", "2024-03"); "since <X>" (start=X, end=reference);
/// "before <X>" (end=X); "between X and Y"; seasons ("last summer"); "earlier this year".
/// Ranges are inclusive [start of first day 00:00:00, end of last day 23:59:59.999].
/// `expression` is the matched substring.
///
/// Bare years / month names / seasons ("2023", "May", "fall") need temporal context (a preceding
/// "in", "during", "since", … or a query that is only about time); see the `time` module docs for
/// the full rule set and conventions.
pub fn parse_time_range(query: &str, reference: DateTime<Utc>) -> Option<TimeRange> {
    time::parse_time_range(query, reference)
}

/// Parse a date/time string as typically emitted by an LLM: RFC 3339, `YYYY-MM-DD`,
/// `YYYY-MM-DDTHH:MM[:SS]`, `YYYY-MM`, `YYYY`, "March 5, 2024", "5 March 2024", "March 2024".
/// Returns `(start, end)` covering the stated precision (a day, month or year); for instants
/// start == end. `None` if unparseable or the literal strings "null", "unknown", "".
pub fn parse_date_loose(s: &str) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
    time::parse_date_loose(s)
}

// ---------------------------------------------------------------------------
// LLM output handling
// ---------------------------------------------------------------------------

/// Remove reasoning blocks (`<think>…</think>`, `<thinking>…</thinking>`, also an unterminated
/// leading `<think>` block) and trim.
pub fn strip_reasoning(text: &str) -> String {
    llm::strip_reasoning(text)
}

/// Robustly extract the first JSON value from LLM output: strips reasoning blocks and markdown
/// code fences, then parses the whole text, else the first balanced `{…}` or `[…]` (string- and
/// escape-aware scan). Tolerates trailing commas before `}`/`]`. `Error::Llm` if nothing parses.
pub fn extract_json(text: &str) -> Result<serde_json::Value> {
    llm::extract_json(text)
}

pub use annotate::annotate_relative_dates;

/// The complete `{…}` items of the first JSON array in a truncated reply (see
/// `extract_json` for the untruncated case). Empty if there are none.
pub fn salvage_json_array_items(text: &str) -> Vec<serde_json::Value> {
    llm::salvage_array_items(text)
}

// ---------------------------------------------------------------------------
// Chunking / formatting
// ---------------------------------------------------------------------------

/// Split text into chunks of at most ~`max_tokens` (use `engram_types::estimate_tokens`), preferring
/// paragraph, then sentence, then whitespace boundaries. Never splits inside a word unless a single
/// word exceeds the limit. Returns `[]` for blank input, `[text]` if it fits.
pub fn chunk_text(text: &str, max_tokens: usize) -> Vec<String> {
    chunk::chunk_text(text, max_tokens)
}

/// Render a chat transcript for extraction prompts, one message per line:
/// `[<timestamp RFC3339 if any>] <name or role>: <content>`.
pub fn format_transcript(messages: &[ChatMessage]) -> String {
    chunk::format_transcript(messages)
}

// ---------------------------------------------------------------------------
// Entity names
// ---------------------------------------------------------------------------

/// Canonical comparison key: Unicode-lowercase, trim, collapse internal whitespace, strip leading
/// articles ("the ") and surrounding punctuation/quotes. Preserves non-Latin scripts.
pub fn normalize_name(name: &str) -> String {
    names::normalize_name(name)
}

/// 0..1 string similarity of two names after `normalize_name` (Jaro–Winkler). 1.0 for equal keys.
pub fn name_similarity(a: &str, b: &str) -> f32 {
    names::name_similarity(a, b)
}
