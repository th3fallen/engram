//! Token-budgeted chunking and transcript formatting.

use std::sync::LazyLock;

use chrono::SecondsFormat;
use engram_types::{ChatMessage, Role, estimate_tokens};
use regex::Regex;

static PARA_SPLIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\n[ \t]*\r?\n\s*").expect("valid regex"));
/// End of a sentence: terminal punctuation, optional closing quotes/brackets, then whitespace.
static SENTENCE_END: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"[.!?。！？…]+["'”’)\]]*\s+"#).expect("valid regex"));

/// Tokens for a piece of `chars` characters (same formula as `estimate_tokens`).
fn tokens_for_chars(chars: usize) -> usize {
    if chars == 0 { 0 } else { chars.div_ceil(4).max(1) }
}

struct Packer {
    max: usize,
    sep: &'static str,
    out: Vec<String>,
    cur: String,
    cur_chars: usize,
}

impl Packer {
    fn new(max: usize, sep: &'static str) -> Self {
        Packer { max, sep, out: Vec::new(), cur: String::new(), cur_chars: 0 }
    }

    /// Add a piece that is known to fit on its own.
    fn push(&mut self, piece: &str) {
        let pc = piece.chars().count();
        if pc == 0 {
            return;
        }
        if self.cur.is_empty() {
            self.cur.push_str(piece);
            self.cur_chars = pc;
            return;
        }
        let joined = self.cur_chars + self.sep.chars().count() + pc;
        if tokens_for_chars(joined) <= self.max {
            self.cur.push_str(self.sep);
            self.cur.push_str(piece);
            self.cur_chars = joined;
        } else {
            self.flush();
            self.cur.push_str(piece);
            self.cur_chars = pc;
        }
    }

    /// Add already-final chunks (from splitting an oversized piece) without merging.
    fn push_final(&mut self, chunks: Vec<String>) {
        self.flush();
        self.out.extend(chunks);
    }

    fn flush(&mut self) {
        if !self.cur.is_empty() {
            self.out.push(std::mem::take(&mut self.cur));
            self.cur_chars = 0;
        }
    }

    fn finish(mut self) -> Vec<String> {
        self.flush();
        self.out
    }
}

fn split_hard(word: &str, max: usize) -> Vec<String> {
    let max_chars = max.saturating_mul(4).max(1);
    let chars: Vec<char> = word.chars().collect();
    chars.chunks(max_chars).map(|c| c.iter().collect()).collect()
}

fn split_words(text: &str, max: usize) -> Vec<String> {
    let mut p = Packer::new(max, " ");
    for w in text.split_whitespace() {
        if estimate_tokens(w) <= max {
            p.push(w);
        } else {
            p.push_final(split_hard(w, max));
        }
    }
    p.finish()
}

fn sentences(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut last = 0;
    for m in SENTENCE_END.find_iter(text) {
        out.push(text[last..m.end()].trim());
        last = m.end();
    }
    out.push(text[last..].trim());
    out.retain(|s| !s.is_empty());
    out
}

fn split_sentences(text: &str, max: usize) -> Vec<String> {
    let mut p = Packer::new(max, " ");
    for s in sentences(text) {
        if estimate_tokens(s) <= max {
            p.push(s);
        } else {
            p.push_final(split_words(s, max));
        }
    }
    p.finish()
}

pub(crate) fn chunk_text(text: &str, max_tokens: usize) -> Vec<String> {
    if text.trim().is_empty() {
        return Vec::new();
    }
    let max = max_tokens.max(1);
    if estimate_tokens(text) <= max {
        return vec![text.to_string()];
    }
    let mut p = Packer::new(max, "\n\n");
    for para in PARA_SPLIT.split(text) {
        let para = para.trim();
        if para.is_empty() {
            continue;
        }
        if estimate_tokens(para) <= max {
            p.push(para);
        } else {
            p.push_final(split_sentences(para, max));
        }
    }
    p.finish()
}

fn role_name(r: Role) -> &'static str {
    match r {
        Role::System => "system",
        Role::User => "user",
        Role::Assistant => "assistant",
        Role::Tool => "tool",
    }
}

pub(crate) fn format_transcript(messages: &[ChatMessage]) -> String {
    let mut lines = Vec::with_capacity(messages.len());
    for m in messages {
        let speaker = m
            .name
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| role_name(m.role));
        // One message per line: fold internal newlines.
        let content = m.content.split_whitespace().collect::<Vec<_>>().join(" ");
        let line = match m.timestamp {
            Some(ts) => format!("[{}] {speaker}: {content}", ts.to_rfc3339_opts(SecondsFormat::Secs, true)),
            None => format!("{speaker}: {content}"),
        };
        lines.push(line);
    }
    lines.join("\n")
}
