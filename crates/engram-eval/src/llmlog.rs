//! LLM decorator that appends every call (task, latency, prompt, raw reply) to a JSONL file.

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use async_trait::async_trait;
use engram_types::{Llm, LlmRequest, LlmResponse, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// Counters over `TASK: extract_facts` calls.
#[derive(Debug, Default)]
pub struct ExtractCounters {
    calls: AtomicU64,
    truncated: AtomicU64,
    retried: AtomicU64,
    ms: AtomicU64,
}

/// Snapshot / delta of [`ExtractCounters`].
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExtractStats {
    /// Extraction LLM calls (including retries).
    pub calls: u64,
    /// Replies that hit `max_tokens` (output_tokens >= max_tokens): truncated JSON.
    pub truncated: u64,
    /// Calls made at a raised temperature, i.e. the core's fresh retry of a bad chunk.
    pub retried: u64,
    pub ms: u64,
}

impl ExtractStats {
    pub fn minus(self, before: ExtractStats) -> ExtractStats {
        ExtractStats {
            calls: self.calls - before.calls,
            truncated: self.truncated - before.truncated,
            retried: self.retried - before.retried,
            ms: self.ms - before.ms,
        }
    }
    pub fn add(&mut self, o: &ExtractStats) {
        self.calls += o.calls;
        self.truncated += o.truncated;
        self.retried += o.retried;
        self.ms += o.ms;
    }
}

impl ExtractCounters {
    pub fn snapshot(&self) -> ExtractStats {
        ExtractStats {
            calls: self.calls.load(Ordering::Relaxed),
            truncated: self.truncated.load(Ordering::Relaxed),
            retried: self.retried.load(Ordering::Relaxed),
            ms: self.ms.load(Ordering::Relaxed),
        }
    }
}

/// Decorator: counts extraction calls / truncations / retries, and optionally appends every
/// call to a JSONL log.
pub struct LoggingLlm {
    inner: Arc<dyn Llm>,
    file: Option<Mutex<std::fs::File>>,
    counters: Arc<ExtractCounters>,
    base_temperature: f32,
    default_max_tokens: u32,
}

impl LoggingLlm {
    pub fn wrap(
        inner: Arc<dyn Llm>,
        path: Option<PathBuf>,
        base_temperature: f32,
        default_max_tokens: u32,
    ) -> std::io::Result<(Arc<dyn Llm>, Arc<ExtractCounters>)> {
        let file = match path {
            Some(p) => Some(Mutex::new(std::fs::OpenOptions::new().create(true).append(true).open(p)?)),
            None => None,
        };
        let counters = Arc::new(ExtractCounters::default());
        Ok((Arc::new(Self { inner, file, counters: counters.clone(), base_temperature, default_max_tokens }), counters))
    }
}

#[async_trait]
impl Llm for LoggingLlm {
    async fn complete(&self, req: &LlmRequest) -> Result<LlmResponse> {
        let t = Instant::now();
        let r = self.inner.complete(req).await;
        let task = req
            .system
            .as_deref()
            .and_then(|s| s.lines().next())
            .filter(|l| l.starts_with("TASK:"))
            .unwrap_or("other")
            .to_string();
        let ms = t.elapsed().as_millis() as u64;
        let output_tokens = r.as_ref().ok().and_then(|x| x.output_tokens);
        if task == "TASK: extract_facts" {
            let c = &self.counters;
            c.calls.fetch_add(1, Ordering::Relaxed);
            c.ms.fetch_add(ms, Ordering::Relaxed);
            if output_tokens.is_some_and(|o| o >= req.max_tokens.unwrap_or(self.default_max_tokens)) {
                c.truncated.fetch_add(1, Ordering::Relaxed);
            }
            if req.temperature.is_some_and(|x| x > self.base_temperature + 0.05) {
                c.retried.fetch_add(1, Ordering::Relaxed);
            }
        }
        let Some(file) = &self.file else { return r };
        let line = json!({
            "task": task,
            "ms": ms,
            "temperature": req.temperature,
            "max_tokens": req.max_tokens,
            "system": req.system,
            "messages": req.messages,
            "reply": r.as_ref().map(|x| x.text.clone()).ok(),
            "error": r.as_ref().err().map(|e| e.to_string()),
            "output_tokens": output_tokens,
        });
        if let Ok(mut f) = file.lock() {
            let _ = writeln!(f, "{line}");
        }
        r
    }

    fn name(&self) -> String {
        self.inner.name()
    }
}
