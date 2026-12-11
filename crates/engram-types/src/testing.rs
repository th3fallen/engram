//! Deterministic test doubles usable by any crate (no network, no models).

use std::collections::VecDeque;
use std::sync::Mutex;

use async_trait::async_trait;

use crate::error::{Error, Result};
use crate::traits::*;

type Handler = Box<dyn Fn(&LlmRequest) -> Option<String> + Send + Sync>;

/// Scripted LLM. Responses come from (in order of precedence):
/// 1. a queue of canned responses pushed with [`MockLlm::push`],
/// 2. the handler closure (return `None` to fall through),
/// 3. the fallback string (default `"{}"`).
///
/// Every request is recorded for inspection.
pub struct MockLlm {
    queue: Mutex<VecDeque<String>>,
    handler: Option<Handler>,
    fallback: String,
    pub requests: Mutex<Vec<LlmRequest>>,
}

impl Default for MockLlm {
    fn default() -> Self {
        Self::new()
    }
}

impl MockLlm {
    pub fn new() -> Self {
        Self { queue: Mutex::new(VecDeque::new()), handler: None, fallback: "{}".into(), requests: Mutex::new(Vec::new()) }
    }

    pub fn with_handler(f: impl Fn(&LlmRequest) -> Option<String> + Send + Sync + 'static) -> Self {
        Self { handler: Some(Box::new(f)), ..Self::new() }
    }

    pub fn with_fallback(mut self, s: impl Into<String>) -> Self {
        self.fallback = s.into();
        self
    }

    pub fn push(&self, response: impl Into<String>) {
        self.queue.lock().unwrap().push_back(response.into());
    }

    pub fn request_count(&self) -> usize {
        self.requests.lock().unwrap().len()
    }
}

#[async_trait]
impl Llm for MockLlm {
    async fn complete(&self, req: &LlmRequest) -> Result<LlmResponse> {
        self.requests.lock().unwrap().push(req.clone());
        let text = if let Some(q) = self.queue.lock().unwrap().pop_front() {
            q
        } else if let Some(h) = self.handler.as_ref().and_then(|h| h(req)) {
            h
        } else {
            self.fallback.clone()
        };
        Ok(LlmResponse { text, input_tokens: None, output_tokens: None })
    }

    fn name(&self) -> String {
        "mock".into()
    }
}

/// Deterministic "semantic-ish" embedder: hashed bag of lower-cased word unigrams + bigrams
/// (+ crude suffix stemming), signed feature hashing, L2-normalised. Texts sharing words get
/// high cosine similarity. Good enough for tests and offline demos.
pub struct HashEmbedder {
    pub dim: usize,
}

impl Default for HashEmbedder {
    fn default() -> Self {
        Self { dim: 256 }
    }
}

impl HashEmbedder {
    pub fn new(dim: usize) -> Self {
        Self { dim }
    }

    fn fnv(s: &str) -> u64 {
        let mut h: u64 = 0xcbf29ce484222325;
        for b in s.as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        h
    }

    fn stem(w: &str) -> String {
        for suf in ["ing", "ed", "es", "s"] {
            if w.len() > suf.len() + 2 && w.ends_with(suf) {
                return w[..w.len() - suf.len()].to_string();
            }
        }
        w.to_string()
    }

    pub fn embed_text(&self, text: &str) -> Vec<f32> {
        const STOP: &[&str] = &[
            "the", "a", "an", "is", "are", "was", "were", "to", "of", "and", "in", "on", "at", "for",
            "with", "what", "who", "does", "do", "did", "has", "have", "had", "it", "be", "that", "this",
        ];
        let words: Vec<String> = text
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty() && !STOP.contains(w))
            .map(Self::stem)
            .collect();
        let mut v = vec![0f32; self.dim];
        let mut add = |feat: &str, w: f32| {
            let h = Self::fnv(feat);
            let idx = (h % self.dim as u64) as usize;
            let sign = if (h >> 63) & 1 == 1 { -1.0 } else { 1.0 };
            v[idx] += sign * w;
        };
        for w in &words {
            add(w, 1.0);
        }
        for pair in words.windows(2) {
            add(&format!("{} {}", pair[0], pair[1]), 0.5);
        }
        if words.is_empty() {
            add("<empty>", 1.0);
        }
        normalize(&mut v);
        v
    }
}

#[async_trait]
impl Embedder for HashEmbedder {
    async fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>> {
        Ok(texts.iter().map(|t| self.embed_text(t)).collect())
    }
    fn name(&self) -> String {
        format!("hash-{}", self.dim)
    }
}

/// Reranker scoring by word overlap with the query (0..1). Deterministic, for tests.
pub struct OverlapReranker;

#[async_trait]
impl Reranker for OverlapReranker {
    async fn rerank(&self, query: &str, docs: &[String]) -> Result<Vec<f32>> {
        let q: std::collections::HashSet<String> =
            query.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 2).map(String::from).collect();
        if q.is_empty() {
            return Ok(vec![0.0; docs.len()]);
        }
        Ok(docs
            .iter()
            .map(|d| {
                let d: std::collections::HashSet<String> =
                    d.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 2).map(String::from).collect();
                q.intersection(&d).count() as f32 / q.len() as f32
            })
            .collect())
    }
    fn name(&self) -> String {
        "overlap".into()
    }
}

/// An LLM that always fails (for error-path tests).
pub struct FailingLlm;

#[async_trait]
impl Llm for FailingLlm {
    async fn complete(&self, _req: &LlmRequest) -> Result<LlmResponse> {
        Err(Error::Llm("failing llm".into()))
    }
    fn name(&self) -> String {
        "failing".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_embedder_similarity() {
        let e = HashEmbedder::default();
        let a = e.embed_text("Alice loves hiking in the mountains");
        let b = e.embed_text("Alice enjoys hiking mountains");
        let c = e.embed_text("The quarterly revenue report is due");
        assert!(cosine(&a, &b) > cosine(&a, &c));
        assert!((cosine(&a, &a) - 1.0).abs() < 1e-5);
    }
}
