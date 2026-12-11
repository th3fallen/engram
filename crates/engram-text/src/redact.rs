//! Secret / PII detection patterns and the span-resolution engine behind [`crate::Redactor`].
//!
//! Patterns are evaluated in priority order (most specific first). A later pattern's match is
//! dropped when it overlaps a span already claimed by an earlier one, so e.g. `sk-ant-…` is reported
//! as `anthropic_api_key` and never also as `openai_api_key`, and the value of `api_key=AKIA…` is
//! reported once as `aws_access_key`.
//!
//! Patterns may carry a validator that rejects matches (Luhn for cards, mod-97 for IBANs,
//! placeholder detection for `password=` assignments, …) or narrows the redacted span. When a
//! pattern has a named group `s`, only that group is redacted (e.g. just the password inside
//! `scheme://user:pass@host`).

use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

use engram_types::{Error, RedactionConfig, RedactionHit, Result};
use regex::{Captures, Regex};

/// Returns the byte span to redact, or `None` to reject the match.
type Validator = fn(&Captures<'_>, &str) -> Option<(usize, usize)>;

#[derive(Clone)]
pub(crate) struct Pattern {
    kind: &'static str,
    re: Regex,
    validate: Option<Validator>,
}

/// Compile a built-in pattern. `\b` is rewritten to an ASCII word boundary, which keeps the
/// regex engine on its fast paths for non-ASCII haystacks and is what we want for token syntax.
fn compile(pat: &str) -> Regex {
    let p = pat.replace(r"\b", r"(?-u:\b)");
    Regex::new(&p).unwrap_or_else(|e| panic!("built-in redaction pattern failed to compile: {e}"))
}

fn pat(kind: &'static str, re: &str, validate: Option<Validator>) -> Pattern {
    Pattern { kind, re: compile(re), validate }
}

/// Default span: the `s` group if present, else the whole match.
fn default_span(c: &Captures<'_>) -> Option<(usize, usize)> {
    let m = c.name("s").or_else(|| c.get(0))?;
    Some((m.start(), m.end()))
}

fn span_text<'h>(c: &Captures<'h>) -> &'h str {
    c.name("s").or_else(|| c.get(0)).map(|m| m.as_str()).unwrap_or("")
}

// ---------------------------------------------------------------------------
// Validators
// ---------------------------------------------------------------------------

/// Longest run of ASCII alphanumerics.
fn longest_alnum_run(s: &str) -> usize {
    let mut best = 0;
    let mut cur = 0;
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() {
            cur += 1;
            best = best.max(cur);
        } else {
            cur = 0;
        }
    }
    best
}

fn has_digit(s: &str) -> bool {
    s.bytes().any(|b| b.is_ascii_digit())
}

fn has_alpha(s: &str) -> bool {
    s.bytes().any(|b| b.is_ascii_alphabetic())
}

/// API-key-like token: contains a long unbroken alphanumeric run with both digits and letters.
/// Rejects hyphenated slugs such as `sk-learn-tutorial-for-beginners-2024`.
fn v_key_like(c: &Captures<'_>, _hay: &str) -> Option<(usize, usize)> {
    let t = span_text(c);
    (longest_alnum_run(t) >= 16 && has_digit(t) && has_alpha(t)).then(|| default_span(c)).flatten()
}

fn v_has_digit(c: &Captures<'_>, _hay: &str) -> Option<(usize, usize)> {
    has_digit(span_text(c)).then(|| default_span(c)).flatten()
}

const PLACEHOLDER_WORDS: &[&str] = &[
    "null", "none", "nil", "true", "false", "undefined", "required", "optional", "example", "sample",
    "placeholder", "string", "password", "passwd", "secret", "token", "apikey", "api_key", "api-key",
    "redacted", "hidden", "masked", "changeme", "your_password", "yourpassword", "your-password",
    "your_token", "your_api_key", "your-api-key", "your_secret", "notset", "not_set", "empty",
];

/// Obvious placeholders / references to other variables, which are not secrets themselves.
fn is_placeholder(v: &str) -> bool {
    let lower = v.to_ascii_lowercase();
    if lower.is_empty() {
        return true;
    }
    if lower.starts_with('$')
        || lower.starts_with('%')
        || lower.starts_with('<')
        || lower.starts_with('{')
        || lower.starts_with("[redacted")
        || lower.starts_with("your")
        || lower.ends_with("_here")
        || lower.ends_with("-here")
        || lower.contains("example")
        || lower.contains("process.env")
        || lower.contains("os.environ")
        || lower.contains("getenv")
        || lower.contains("env::var")
        || lower.contains("secrets.")
    {
        return true;
    }
    if PLACEHOLDER_WORDS.contains(&lower.as_str()) {
        return true;
    }
    let mut chars = lower.chars();
    let first = chars.next().unwrap_or(' ');
    if lower.chars().all(|c| c == first) {
        return true;
    }
    lower.chars().all(|c| "*x•.#-_?".contains(c))
}

fn v_not_placeholder(c: &Captures<'_>, _hay: &str) -> Option<(usize, usize)> {
    (!is_placeholder(span_text(c))).then(|| default_span(c)).flatten()
}

/// `password=…` / `api_key: …` style assignments.
fn v_generic(c: &Captures<'_>, _hay: &str) -> Option<(usize, usize)> {
    let s = c.name("s")?;
    let whole = c.get(0)?;
    // Trim sentence punctuation that the value class allows.
    let raw = s.as_str();
    let trimmed = raw.trim_end_matches(['.', '!', '?', ')', ':']);
    let end = s.start() + trimmed.len();
    let v = trimmed;
    if v.chars().count() < 6 || is_placeholder(v) {
        return None;
    }
    let sep = c.name("sep").map(|m| m.as_str()).unwrap_or("=");
    if sep == ":" {
        // Colon separators also occur in prose ("Secret: always be kind"), so require the value
        // to look like a credential: a digit, a symbol, or mixed case.
        let key = whole.as_str()[..s.start().saturating_sub(whole.start())].to_ascii_lowercase();
        let key = key.trim_end_matches(|ch: char| ch == ':' || ch == '"' || ch == '\'' || ch.is_whitespace());
        if key.ends_with("pwd") {
            return None; // `pwd: /home/user` is a shell thing, not a password
        }
        let symbol = v.chars().any(|ch| !ch.is_alphanumeric());
        let upper = v.chars().any(|ch| ch.is_uppercase());
        let lower = v.chars().any(|ch| ch.is_lowercase());
        if !(has_digit(v) || symbol || (upper && lower)) {
            return None;
        }
    }
    Some((s.start(), end))
}

fn v_email(c: &Captures<'_>, _hay: &str) -> Option<(usize, usize)> {
    let t = span_text(c);
    let (local, domain) = t.rsplit_once('@')?;
    let tld = domain.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    const FILE_EXT: &[&str] = &[
        "png", "jpg", "jpeg", "gif", "svg", "webp", "bmp", "ico", "js", "ts", "css", "json", "txt",
        "pdf", "html", "md",
    ];
    if FILE_EXT.contains(&tld.as_str()) {
        return None; // icon@2x.png and friends
    }
    if local.eq_ignore_ascii_case("git") {
        return None; // git@github.com:org/repo SSH remotes
    }
    default_span(c)
}

pub(crate) fn luhn(digits: &[u32]) -> bool {
    let mut sum = 0u32;
    for (i, d) in digits.iter().rev().enumerate() {
        let mut x = *d;
        if i % 2 == 1 {
            x *= 2;
            if x > 9 {
                x -= 9;
            }
        }
        sum += x;
    }
    sum.is_multiple_of(10)
}

fn v_card(c: &Captures<'_>, _hay: &str) -> Option<(usize, usize)> {
    let t = span_text(c);
    let digits: Vec<u32> = t.chars().filter_map(|ch| ch.to_digit(10)).collect();
    if !(13..=19).contains(&digits.len()) {
        return None;
    }
    // Separators must be consistent (all spaces or all dashes).
    let has_space = t.contains(' ');
    let has_dash = t.contains('-');
    if has_space && has_dash {
        return None;
    }
    if digits.iter().all(|d| *d == digits[0]) {
        return None;
    }
    luhn(&digits).then(|| default_span(c)).flatten()
}

fn v_ssn(c: &Captures<'_>, hay: &str) -> Option<(usize, usize)> {
    let whole = c.get(0)?;
    let area: u32 = c.name("a")?.as_str().parse().ok()?;
    let group: u32 = c.name("g")?.as_str().parse().ok()?;
    let serial: u32 = c.name("n")?.as_str().parse().ok()?;
    if area == 0 || area == 666 || area >= 900 || group == 0 || serial == 0 {
        return None;
    }
    // Not part of a longer dashed number sequence.
    let before = &hay[..whole.start()];
    let after = &hay[whole.end()..];
    if before.ends_with('-') || (after.starts_with('-') && after[1..].starts_with(|ch: char| ch.is_ascii_digit())) {
        return None;
    }
    Some((whole.start(), whole.end()))
}

fn iban_mod97(compact: &[u8]) -> bool {
    if compact.len() < 15 || compact.len() > 34 {
        return false;
    }
    let rearranged = compact[4..].iter().chain(compact[..4].iter());
    let mut rem: u64 = 0;
    for &b in rearranged {
        let v = match b {
            b'0'..=b'9' => (b - b'0') as u64,
            b'A'..=b'Z' => (b - b'A') as u64 + 10,
            _ => return false,
        };
        rem = if v >= 10 { (rem * 100 + v) % 97 } else { (rem * 10 + v) % 97 };
    }
    rem == 1
}

/// The IBAN regex is greedy and may swallow a following uppercase word; pick the longest prefix
/// (ending at a token boundary) that passes the mod-97 check.
fn v_iban(c: &Captures<'_>, hay: &str) -> Option<(usize, usize)> {
    let whole = c.get(0)?;
    let text = whole.as_str();
    let mut chars: Vec<(u8, usize)> = Vec::new(); // (byte, end offset)
    for (i, b) in text.bytes().enumerate() {
        if b.is_ascii_alphanumeric() {
            chars.push((b, i + 1));
        }
    }
    let max = chars.len().min(34);
    for len in (15..=max).rev() {
        let end = whole.start() + chars[len - 1].1;
        let next_is_alnum = hay[end..].bytes().next().is_some_and(|b| b.is_ascii_alphanumeric());
        if next_is_alnum {
            continue;
        }
        let compact: Vec<u8> = chars[..len].iter().map(|(b, _)| *b).collect();
        if iban_mod97(&compact) {
            return Some((whole.start(), end));
        }
    }
    None
}

fn v_phone(c: &Captures<'_>, hay: &str) -> Option<(usize, usize)> {
    let whole = c.get(0)?;
    let t = whole.as_str();
    let n = t.bytes().filter(|b| b.is_ascii_digit()).count();
    if !(8..=15).contains(&n) {
        return None;
    }
    if t.contains("..") || t.contains("--") || t.contains("  ") {
        return None;
    }
    let opens = t.matches('(').count();
    let closes = t.matches(')').count();
    if opens != closes {
        return None;
    }
    // Avoid eating into a longer number ("+1 2.3.4.5.6.7.8.9.0.1").
    if hay[whole.end()..].starts_with(['.', '-'])
        && hay[whole.end() + 1..].starts_with(|ch: char| ch.is_ascii_digit())
    {
        return None;
    }
    Some((whole.start(), whole.end()))
}

fn v_ipv4(c: &Captures<'_>, hay: &str) -> Option<(usize, usize)> {
    let whole = c.get(0)?;
    let before = &hay[..whole.start()];
    let after = &hay[whole.end()..];
    if before.ends_with('.') {
        return None;
    }
    if after.starts_with('.') && after[1..].starts_with(|ch: char| ch.is_ascii_digit()) {
        return None; // 1.2.3.4.5
    }
    // Version strings: "version 1.2.3.4", "v 1.2.3.4".
    let prev = before
        .trim_end()
        .rsplit(|ch: char| !ch.is_ascii_alphanumeric())
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if matches!(prev.as_str(), "version" | "ver" | "v" | "release" | "build") {
        return None;
    }
    Some((whole.start(), whole.end()))
}

// ---------------------------------------------------------------------------
// Pattern tables
// ---------------------------------------------------------------------------

static SECRET_PATTERNS: LazyLock<Vec<Pattern>> = LazyLock::new(|| {
    vec![
        pat(
            "private_key",
            r"(?s)-----BEGIN[A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?-----.*?(?:-----END[A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?-----|\z)",
            None,
        ),
        pat("anthropic_api_key", r"\bsk-ant-[A-Za-z0-9_\-]{20,}", Some(v_key_like)),
        pat(
            "openai_api_key",
            r"\bsk-(?:proj-|svcacct-|admin-|None-)?[A-Za-z0-9_\-]{20,}",
            Some(v_key_like),
        ),
        pat(
            "github_token",
            r"\b(?:gh[pousr]_[A-Za-z0-9]{36,255}|github_pat_[A-Za-z0-9_]{22,255})\b",
            None,
        ),
        pat("gitlab_token", r"\bglpat-[A-Za-z0-9_\-]{20,}", None),
        pat(
            "slack_webhook",
            r"https://hooks\.slack\.com/(?:services|workflows|triggers)/[A-Za-z0-9_/\-]{10,}",
            None,
        ),
        pat("slack_token", r"\b(?:xox[abposr]-[A-Za-z0-9\-]{10,}|xapp-[0-9]-[A-Za-z0-9\-]{10,})", None),
        pat(
            "discord_webhook",
            r"https://(?:ptb\.|canary\.)?discord(?:app)?\.com/api/webhooks/[0-9]+/[A-Za-z0-9_\-]+",
            None,
        ),
        pat("stripe_key", r"\b(?:(?:sk|rk)_(?:live|test)_[A-Za-z0-9]{16,}|whsec_[A-Za-z0-9]{24,})\b", None),
        pat("aws_access_key", r"\b(?:AKIA|ASIA|ABIA|ACCA|A3T[A-Z0-9])[A-Z0-9]{16}\b", None),
        pat(
            "aws_secret_key",
            r#"(?i)\baws_?secret(?:_?access)?_?key\b["']?\s*(?:=|:|=>)\s*["']?(?P<s>[A-Za-z0-9/+]{40})(?:[^A-Za-z0-9/+=]|$)"#,
            None,
        ),
        pat("google_api_key", r"\bAIza[0-9A-Za-z_\-]{35}", None),
        pat("google_oauth_secret", r"\bGOCSPX-[A-Za-z0-9_\-]{28}", None),
        pat("sendgrid_api_key", r"\bSG\.[A-Za-z0-9_\-]{22}\.[A-Za-z0-9_\-]{43}", None),
        pat("twilio_api_key", r"\bSK[0-9a-fA-F]{32}\b", None),
        pat("mailgun_api_key", r"\bkey-[0-9a-zA-Z]{32}\b", None),
        pat("npm_token", r"\bnpm_[A-Za-z0-9]{36}\b", None),
        pat("pypi_token", r"\bpypi-AgEIcHlwaS5vcmc[A-Za-z0-9_\-]{50,}", None),
        pat("huggingface_token", r"\bhf_[A-Za-z0-9]{34,}\b", None),
        pat("telegram_bot_token", r"\b[0-9]{8,10}:AA[A-Za-z0-9_\-]{33}", None),
        pat(
            "discord_bot_token",
            r"\b[MNO][A-Za-z0-9_\-]{23,25}\.[A-Za-z0-9_\-]{6}\.[A-Za-z0-9_\-]{27,38}\b",
            Some(v_has_digit),
        ),
        pat(
            "azure_connection_string",
            r#"(?i)DefaultEndpointsProtocol=https?;AccountName=[^;\s]+;AccountKey=[A-Za-z0-9+/=]{20,}(?:;[^\s"']*)?"#,
            None,
        ),
        pat("azure_storage_key", r"(?i)\bAccountKey\s*=\s*(?P<s>[A-Za-z0-9+/]{86}==)", None),
        pat("digitalocean_token", r"\bdo[por]_v1_[a-f0-9]{64}\b", None),
        pat("shopify_token", r"\bshp(?:at|ca|pa|ss)_[a-fA-F0-9]{32}\b", None),
        pat("square_token", r"\b(?:sq0atp|sq0csp)-[A-Za-z0-9_\-]{22,43}", None),
        pat(
            "heroku_api_key",
            r"(?i)(?:\bheroku[a-z_\-]*\b[^\n]{0,30}?\b(?P<s>[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})\b|\bHRKU-[A-Za-z0-9_\-]{60})",
            None,
        ),
        pat("jwt", r"\beyJ[A-Za-z0-9_\-]{8,}\.eyJ[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9_\-]{8,}", None),
        pat(
            "bearer_token",
            r#"(?i)\bauthorization\b["']?\s*[:=]\s*["']?(?:bearer|token|basic|digest)\s+(?P<s>[A-Za-z0-9\-._~+/]{8,}=*)"#,
            None,
        ),
        pat("bearer_token", r"(?i)\bbearer\s+(?P<s>[A-Za-z0-9\-._~+/]{20,}=*)", Some(v_has_digit)),
        pat(
            "database_url",
            r"(?i)\b(?:jdbc:)?(?:postgres(?:ql)?|mysql|mariadb|mongodb(?:\+srv)?|rediss?|amqps?|mssql|sqlserver|clickhouse|cockroachdb|couchdb|neo4j(?:\+s)?)://[^\s:/@]+:(?P<s>[^\s/@]+)@[^\s/@]",
            Some(v_url_password),
        ),
        pat(
            "password_in_url",
            r"(?i)\b[a-z][a-z0-9+.\-]{1,20}://[^\s:/@]+:(?P<s>[^\s/@]+)@[^\s/@]",
            Some(v_url_password),
        ),
        pat(
            "generic_secret",
            r#"(?i)\b[a-z0-9_.\-]*?(?:password|passwd|passphrase|pwd|secret|api[_\-]?key|apikey|access[_\-]?key|access[_\-]?token|auth[_\-]?token|refresh[_\-]?token|private[_\-]?key|client[_\-]?secret|token)["']?\s*(?P<sep>:=|=>|=|:)\s*["']?(?P<s>[^\s"'`,;<>(){}\[\]]{6,})"#,
            Some(v_generic),
        ),
    ]
});

fn v_url_password(c: &Captures<'_>, hay: &str) -> Option<(usize, usize)> {
    let t = span_text(c);
    // `http://host:8080@…` style oddities: a purely numeric "password" is almost always a port.
    if t.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    v_not_placeholder(c, hay)
}

static PII_PATTERNS: LazyLock<Vec<Pattern>> = LazyLock::new(|| {
    vec![
        pat(
            "email",
            r"\b[A-Za-z0-9._%+\-]+@[A-Za-z0-9](?:[A-Za-z0-9\-]*[A-Za-z0-9])?(?:\.[A-Za-z0-9](?:[A-Za-z0-9\-]*[A-Za-z0-9])?)*\.[A-Za-z]{2,24}\b",
            Some(v_email),
        ),
        pat("credit_card", r"\b[2-6][0-9](?:[ \-]?[0-9]){11,17}\b", Some(v_card)),
        pat("us_ssn", r"\b(?P<a>[0-9]{3})-(?P<g>[0-9]{2})-(?P<n>[0-9]{4})\b", Some(v_ssn)),
        pat("iban", r"\b[A-Z]{2}[0-9]{2}(?: ?[A-Z0-9]){11,30}\b", Some(v_iban)),
        pat("phone", r"\+[1-9][0-9 .\-()]{6,22}[0-9]", Some(v_phone)),
        pat(
            "phone",
            r"(?:\b1[ .\-]?)?(?:\([2-9][0-9]{2}\)[ .\-]?|\b[2-9][0-9]{2}[ .\-])[2-9][0-9]{2}[ .\-][0-9]{4}\b",
            Some(v_phone),
        ),
        pat(
            "ipv4",
            r"\b(?:(?:25[0-5]|2[0-4][0-9]|1[0-9]{2}|[1-9]?[0-9])\.){3}(?:25[0-5]|2[0-4][0-9]|1[0-9]{2}|[1-9]?[0-9])\b",
            Some(v_ipv4),
        ),
    ]
});

// ---------------------------------------------------------------------------
// Engine
// ---------------------------------------------------------------------------

pub(crate) fn build(cfg: &RedactionConfig) -> Result<Vec<Pattern>> {
    let mut patterns: Vec<Pattern> = SECRET_PATTERNS.clone();
    if cfg.pii {
        patterns.extend(PII_PATTERNS.iter().cloned());
    }
    for p in &cfg.custom_patterns {
        let re = Regex::new(p)
            .map_err(|e| Error::Config(format!("invalid custom redaction pattern {p:?}: {e}")))?;
        patterns.push(Pattern { kind: "custom", re, validate: None });
    }
    Ok(patterns)
}

/// Non-overlapping spans `start -> (end, kind)` in text order.
pub(crate) fn find_spans(patterns: &[Pattern], text: &str) -> BTreeMap<usize, (usize, &'static str)> {
    let mut taken: BTreeMap<usize, (usize, &'static str)> = BTreeMap::new();
    if text.is_empty() {
        return taken;
    }
    for p in patterns {
        for caps in p.re.captures_iter(text) {
            let span = match p.validate {
                Some(v) => v(&caps, text),
                None => default_span(&caps),
            };
            let Some((s, e)) = span else { continue };
            if e <= s || e > text.len() {
                continue;
            }
            if let Some((_, &(prev_end, _))) = taken.range(..e).next_back()
                && prev_end > s
            {
                continue;
            }
            taken.insert(s, (e, p.kind));
        }
    }
    taken
}

pub(crate) fn hits(spans: &BTreeMap<usize, (usize, &'static str)>) -> Vec<RedactionHit> {
    let mut counts: HashMap<&'static str, usize> = HashMap::new();
    for (_, kind) in spans.values() {
        *counts.entry(kind).or_default() += 1;
    }
    let mut out: Vec<RedactionHit> =
        counts.into_iter().map(|(k, n)| RedactionHit { kind: k.to_string(), count: n }).collect();
    out.sort_by(|a, b| a.kind.cmp(&b.kind));
    out
}

pub(crate) fn redact(patterns: &[Pattern], text: &str) -> (String, Vec<RedactionHit>) {
    let spans = find_spans(patterns, text);
    if spans.is_empty() {
        return (text.to_string(), Vec::new());
    }
    let mut out = String::with_capacity(text.len());
    let mut pos = 0;
    for (&s, &(e, kind)) in &spans {
        out.push_str(&text[pos..s]);
        out.push_str("[REDACTED:");
        out.push_str(kind);
        out.push(']');
        pos = e;
    }
    out.push_str(&text[pos..]);
    (out, hits(&spans))
}

#[cfg(test)]
pub(crate) fn builtin_count() -> (usize, usize) {
    (SECRET_PATTERNS.len(), PII_PATTERNS.len())
}
