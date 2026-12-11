//! Handling of raw LLM output: reasoning-block removal and robust JSON extraction.

use std::sync::LazyLock;

use engram_types::{Error, Result};
use regex::Regex;
use serde_json::Value;

static THINK_BLOCK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<(?:think|thinking)(?:\s[^>]*)?>.*?</(?:think|thinking)\s*>").expect("valid regex")
});
static THINK_OPEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^\s*<(?:think|thinking)(?:\s[^>]*)?>").expect("valid regex"));
static THINK_CLOSE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)</(?:think|thinking)\s*>").expect("valid regex"));
static FENCE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)```(?P<lang>[A-Za-z0-9_+\-]*)[ \t]*\r?\n?(?P<body>.*?)```").expect("valid regex")
});
static FENCE_MARK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"```[A-Za-z0-9_+\-]*").expect("valid regex"));

pub(crate) fn strip_reasoning(text: &str) -> String {
    let mut s = THINK_BLOCK.replace_all(text, "").into_owned();
    // A closing tag without an opening one: the opening tag was part of the prompt/prefill, so
    // everything before the (last) closing tag is reasoning.
    if let Some(m) = THINK_CLOSE.find_iter(&s).last() {
        s = s[m.end()..].to_string();
    }
    // An unterminated leading block: the model never finished thinking; nothing usable remains.
    if THINK_OPEN.is_match(&s) {
        return String::new();
    }
    s.trim().to_string()
}

/// String-aware light repair: drop trailing commas before `}`/`]` and map Python literals
/// (`True`/`False`/`None`) outside strings to JSON.
fn repair(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut in_str = false;
    let mut esc = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if in_str {
            out.push(c);
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        match c {
            '"' => {
                in_str = true;
                out.push(c);
            }
            ',' => {
                let mut j = i + 1;
                while j < chars.len() && chars[j].is_whitespace() {
                    j += 1;
                }
                if !(j < chars.len() && (chars[j] == '}' || chars[j] == ']')) {
                    out.push(c);
                }
            }
            c if c.is_ascii_alphabetic() => {
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                let word: String = chars[start..i].iter().collect();
                out.push_str(match word.as_str() {
                    "True" => "true",
                    "False" => "false",
                    "None" => "null",
                    w => w,
                });
                continue;
            }
            _ => out.push(c),
        }
        i += 1;
    }
    out
}

fn parse_lenient(s: &str) -> Option<Value> {
    serde_json::from_str(s).ok().or_else(|| serde_json::from_str(&repair(s)).ok())
}

/// Index of the bracket closing the one at `start`, string- and escape-aware. `None` if the
/// brackets are mismatched or never closed.
fn balanced_end(b: &[u8], start: usize) -> Option<usize> {
    let mut stack: Vec<u8> = Vec::new();
    let mut in_str = false;
    let mut esc = false;
    for (j, &c) in b.iter().enumerate().skip(start) {
        if in_str {
            if esc {
                esc = false;
            } else if c == b'\\' {
                esc = true;
            } else if c == b'"' {
                in_str = false;
            }
            continue;
        }
        match c {
            b'"' => in_str = true,
            b'{' => stack.push(b'}'),
            b'[' => stack.push(b']'),
            b'}' | b']' => {
                if stack.pop() != Some(c) {
                    return None;
                }
                if stack.is_empty() {
                    return Some(j);
                }
            }
            _ => {}
        }
    }
    None
}

/// First balanced `{…}` / `[…]` that parses (bounded number of attempts).
fn scan_balanced(s: &str) -> Option<Value> {
    let b = s.as_bytes();
    let mut attempts = 0;
    for i in 0..b.len() {
        if b[i] != b'{' && b[i] != b'[' {
            continue;
        }
        attempts += 1;
        if attempts > 64 {
            break;
        }
        if let Some(end) = balanced_end(b, i) {
            // Both ends are ASCII bytes, hence char boundaries.
            if let Some(v) = parse_lenient(&s[i..=end]) {
                return Some(v);
            }
        }
    }
    None
}

fn try_candidate(s: &str) -> Option<Value> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    parse_lenient(t).or_else(|| scan_balanced(t))
}

/// Recover the complete objects of the first JSON array in a reply that was cut off (e.g. a model
/// that hit its output-token limit mid-way through `{"facts": [{…}, {…}, {"text": "…`).
/// Items before the cut are returned; an incomplete trailing item is dropped.
pub(crate) fn salvage_array_items(text: &str) -> Vec<Value> {
    let cleaned = strip_reasoning(text);
    let s = cleaned.as_str();
    let b = s.as_bytes();
    let Some(open) = s.find('[') else { return Vec::new() };
    let mut out = Vec::new();
    let mut i = open + 1;
    loop {
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b',') {
            i += 1;
        }
        if i >= b.len() || b[i] != b'{' {
            break;
        }
        let Some(end) = balanced_end(b, i) else { break };
        if let Some(v) = parse_lenient(&s[i..=end]) {
            out.push(v);
        }
        i = end + 1;
    }
    out
}

pub(crate) fn extract_json(text: &str) -> Result<Value> {
    let cleaned = strip_reasoning(text);

    let mut json_fences: Vec<String> = Vec::new();
    let mut other_fences: Vec<String> = Vec::new();
    for caps in FENCE.captures_iter(&cleaned) {
        let lang = caps.name("lang").map(|m| m.as_str().to_ascii_lowercase()).unwrap_or_default();
        let body = caps.name("body").map(|m| m.as_str().to_string()).unwrap_or_default();
        if lang.is_empty() || lang.starts_with("json") {
            json_fences.push(body);
        } else {
            other_fences.push(body);
        }
    }
    let unfenced = FENCE_MARK.replace_all(&cleaned, "").into_owned();

    let candidates = json_fences.iter().map(String::as_str).chain(std::iter::once(unfenced.as_str()));
    for c in candidates.chain(other_fences.iter().map(String::as_str)) {
        if let Some(v) = try_candidate(c) {
            return Ok(v);
        }
    }
    Err(Error::Llm(format!("no valid JSON found in model output: {:?}", preview(text, 200))))
}

fn preview(s: &str, max_chars: usize) -> String {
    let mut out: String = s.chars().take(max_chars).collect();
    if s.chars().nth(max_chars).is_some() {
        out.push('…');
    }
    out
}
