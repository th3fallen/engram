//! Rerankers: hosted (Cohere, Jina, Voyage), self-hosted (TEI, Infinity, vLLM), LLM-scored, local.

use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use engram_types::{Error, Llm, LlmRequest, Reranker, RerankerConfig, Result};
use serde_json::{Value, json};

use crate::http::{Http, Kind, join, truncate};
use crate::util::{non_empty, resolve_key, squash_scores};

const RERANK_RETRIES: u32 = 3;

pub(crate) const NAMES: &[&str] = &["local", "cohere", "jina", "voyage", "tei", "infinity", "vllm", "llm", "none"];

/// Request body / response shape of a reranking API.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Style {
    /// `{model, query, documents, top_n}` → `{results: [{index, relevance_score}]}`
    Cohere,
    /// `{model, query, documents, top_k}` → `{data: [{index, relevance_score}]}`
    Voyage,
    /// `{query, texts}` → `[{index, score}]`
    Tei,
}

struct RerankPreset {
    name: &'static str,
    style: Style,
    base_url: &'static str,
    /// Path appended to the base URL (skipped if the base already ends with it).
    path: &'static str,
    key_env: &'static [&'static str],
    key_required: bool,
    default_model: &'static str,
}

static PRESETS: &[RerankPreset] = &[
    RerankPreset {
        name: "cohere",
        style: Style::Cohere,
        base_url: "https://api.cohere.com",
        path: "v2/rerank",
        key_env: &["COHERE_API_KEY", "CO_API_KEY"],
        key_required: true,
        default_model: "rerank-v3.5",
    },
    RerankPreset {
        name: "jina",
        style: Style::Cohere,
        base_url: "https://api.jina.ai",
        path: "v1/rerank",
        key_env: &["JINA_API_KEY"],
        key_required: true,
        default_model: "jina-reranker-v2-base-multilingual",
    },
    RerankPreset {
        name: "voyage",
        style: Style::Voyage,
        base_url: "https://api.voyageai.com",
        path: "v1/rerank",
        key_env: &["VOYAGE_API_KEY"],
        key_required: true,
        default_model: "rerank-2.5",
    },
    RerankPreset {
        name: "tei",
        style: Style::Tei,
        base_url: "http://localhost:8080",
        path: "rerank",
        key_env: &["TEI_API_KEY"],
        key_required: false,
        default_model: "",
    },
    RerankPreset {
        name: "infinity",
        style: Style::Cohere,
        base_url: "http://localhost:7997",
        path: "rerank",
        key_env: &["INFINITY_API_KEY"],
        key_required: false,
        default_model: "",
    },
    RerankPreset {
        name: "vllm",
        style: Style::Cohere,
        base_url: "http://localhost:8000",
        path: "rerank",
        key_env: &["VLLM_API_KEY"],
        key_required: false,
        default_model: "",
    },
];

const LOCAL_DEFAULT_MODEL: &str = "jinaai/jina-reranker-v1-turbo-en";

pub(crate) fn build(cfg: &RerankerConfig, models_dir: &Path, llm: Option<Arc<dyn Llm>>) -> Result<Option<Arc<dyn Reranker>>> {
    let provider = cfg.provider.trim().to_lowercase().replace('-', "_");
    match provider.as_str() {
        "none" | "" | "off" | "disabled" => return Ok(None),
        "local" | "fastembed" => return build_local(cfg, models_dir),
        "llm" => {
            let llm = llm.ok_or_else(|| Error::Config("reranker provider `llm` needs an LLM, but none was supplied".into()))?;
            return Ok(Some(Arc::new(LlmReranker::new(llm))));
        }
        _ => {}
    }
    let provider = if provider == "voyageai" { "voyage".to_string() } else { provider };
    let Some(preset) = PRESETS.iter().find(|p| p.name == provider) else {
        return Err(Error::Config(format!(
            "unknown reranker provider `{}`; valid providers: {}",
            cfg.provider,
            NAMES.join(", ")
        )));
    };
    let base = non_empty(&cfg.base_url).unwrap_or_else(|| preset.base_url.to_string());
    let base = base.trim_end_matches('/');
    let url = if base.ends_with(preset.path) || base.ends_with("/rerank") { base.to_string() } else { join(base, preset.path) };
    let model = match non_empty(&Some(cfg.model.clone())) {
        Some(m) if m != LOCAL_DEFAULT_MODEL || preset.default_model.is_empty() => m,
        _ => preset.default_model.to_string(),
    };
    let key = resolve_key("reranker", preset.name, &cfg.api_key, &cfg.api_key_env, preset.key_env, preset.key_required)?;
    Ok(Some(Arc::new(HttpReranker {
        provider: preset.name.to_string(),
        style: preset.style,
        model,
        url,
        key,
        http: Http::new(cfg.timeout_secs, RERANK_RETRIES)?,
    })))
}

#[cfg(feature = "local")]
fn build_local(cfg: &RerankerConfig, models_dir: &Path) -> Result<Option<Arc<dyn Reranker>>> {
    Ok(Some(Arc::new(crate::local::LocalReranker::new(&cfg.model, models_dir)?)))
}

#[cfg(not(feature = "local"))]
fn build_local(_cfg: &RerankerConfig, _models_dir: &Path) -> Result<Option<Arc<dyn Reranker>>> {
    Err(Error::Config(
        "reranker provider `local` is not available: engram-providers was built without the `local` feature".into(),
    ))
}

// ---------------------------------------------------------------------------
// HTTP rerankers
// ---------------------------------------------------------------------------

pub(crate) struct HttpReranker {
    provider: String,
    style: Style,
    model: String,
    url: String,
    key: Option<String>,
    http: Http,
}

/// Extract `(index, score)` pairs from the common rerank response shapes.
fn parse_rerank(v: &Value) -> Option<Vec<(usize, f32)>> {
    let arr = v
        .as_array()
        .or_else(|| v.get("results").and_then(Value::as_array))
        .or_else(|| v.get("data").and_then(Value::as_array))?;
    arr.iter()
        .map(|item| {
            let idx = item.get("index").and_then(Value::as_u64)? as usize;
            let score = item.get("relevance_score").or_else(|| item.get("score")).and_then(Value::as_f64)? as f32;
            Some((idx, score))
        })
        .collect()
}

#[async_trait]
impl Reranker for HttpReranker {
    async fn rerank(&self, query: &str, docs: &[String]) -> Result<Vec<f32>> {
        if docs.is_empty() {
            return Ok(Vec::new());
        }
        let mut body = match self.style {
            Style::Cohere => json!({"query": query, "documents": docs, "top_n": docs.len()}),
            Style::Voyage => json!({"query": query, "documents": docs, "top_k": docs.len()}),
            Style::Tei => json!({"query": query, "texts": docs, "raw_scores": false, "truncate": true}),
        };
        if !self.model.is_empty() && self.style != Style::Tei {
            body["model"] = json!(self.model);
        }
        if self.provider == "jina" {
            body["return_documents"] = json!(false);
        }
        let v = self
            .http
            .send_json(|cl| {
                let rb = cl.post(&self.url).json(&body);
                match &self.key {
                    Some(k) => rb.bearer_auth(k),
                    None => rb,
                }
            })
            .await
            .map_err(|f| f.into_error(Kind::Rerank, &self.name()))?;
        let pairs = parse_rerank(&v).ok_or_else(|| {
            Error::Rerank(format!("{}: unexpected rerank response: {}", self.name(), truncate(&v.to_string(), 300)))
        })?;
        let mut scores = vec![f32::NAN; docs.len()];
        for (i, s) in pairs {
            if let Some(slot) = scores.get_mut(i) {
                *slot = s;
            }
        }
        // Normalise the returned scores, then give unscored docs the minimum.
        let mut present: Vec<f32> = scores.iter().copied().filter(|s| !s.is_nan()).collect();
        squash_scores(&mut present);
        let mut it = present.into_iter();
        for s in scores.iter_mut() {
            *s = if s.is_nan() { 0.0 } else { it.next().unwrap_or(0.0) };
        }
        Ok(scores)
    }

    fn name(&self) -> String {
        if self.model.is_empty() { self.provider.clone() } else { format!("{}/{}", self.provider, self.model) }
    }
}

// ---------------------------------------------------------------------------
// LLM-scored reranker
// ---------------------------------------------------------------------------

/// Max characters of each document shown to the LLM.
const LLM_DOC_CHARS: usize = 600;
/// Documents per LLM call.
const LLM_BATCH: usize = 40;

pub(crate) struct LlmReranker {
    llm: Arc<dyn Llm>,
}

impl LlmReranker {
    pub(crate) fn new(llm: Arc<dyn Llm>) -> Self {
        Self { llm }
    }

    async fn score_batch(&self, query: &str, docs: &[String]) -> Result<Vec<f32>> {
        let mut prompt = format!("Query: {query}\n\nDocuments:\n");
        for (i, d) in docs.iter().enumerate() {
            let d = truncate(&d.replace('\n', " "), LLM_DOC_CHARS);
            prompt.push_str(&format!("[{}] {d}\n", i + 1));
        }
        prompt.push_str(&format!(
            "\nRate how relevant each of the {} documents is to the query on a scale from 0 (irrelevant) to 10 \
             (directly answers it). Return JSON {{\"scores\": [...]}} with exactly {} numbers, in document order.",
            docs.len(),
            docs.len()
        ));
        let schema = json!({
            "type": "object",
            "properties": {"scores": {"type": "array", "items": {"type": "number"}}},
            "required": ["scores"],
        });
        let req = LlmRequest::new(
            "You are a precise relevance judge for a search engine. You only output JSON.",
            prompt,
        )
        .with_schema(schema)
        .temperature(0.0);
        let resp = self.llm.complete(&req).await.map_err(|e| Error::Rerank(format!("llm reranker: {e}")))?;
        Ok(parse_llm_scores(&resp.text, docs.len()))
    }
}

/// Parse `{"scores": [...]}` (or a bare array) into `n` scores in 0..1; neutral 0.5 on failure.
pub(crate) fn parse_llm_scores(text: &str, n: usize) -> Vec<f32> {
    let neutral = vec![0.5; n];
    let text = crate::util::strip_json_fence(text);
    let v: Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(_) => {
            // Try the outermost {...} span.
            match (text.find('{'), text.rfind('}')) {
                (Some(a), Some(b)) if b > a => match serde_json::from_str(&text[a..=b]) {
                    Ok(v) => v,
                    Err(_) => return neutral,
                },
                _ => return neutral,
            }
        }
    };
    let arr = v.get("scores").and_then(Value::as_array).or_else(|| v.as_array());
    let Some(arr) = arr else { return neutral };
    let raw: Vec<Option<f64>> = arr
        .iter()
        .map(|x| x.as_f64().or_else(|| x.as_str().and_then(|s| s.trim().parse().ok())))
        .collect();
    if raw.iter().all(Option::is_none) {
        return neutral;
    }
    // Scale: 0..10 normally; tolerate 0..1 and 0..100 answers.
    let max = raw.iter().flatten().cloned().fold(0.0f64, f64::max);
    let scale = if max <= 1.0 { 1.0 } else if max <= 10.0 { 10.0 } else { 100.0 };
    (0..n)
        .map(|i| match raw.get(i).copied().flatten() {
            Some(x) if x.is_finite() => ((x / scale) as f32).clamp(0.0, 1.0),
            _ => 0.5,
        })
        .collect()
}

#[async_trait]
impl Reranker for LlmReranker {
    async fn rerank(&self, query: &str, docs: &[String]) -> Result<Vec<f32>> {
        if docs.is_empty() {
            return Ok(Vec::new());
        }
        let futs = docs.chunks(LLM_BATCH).map(|chunk| self.score_batch(query, chunk));
        let parts = futures::future::try_join_all(futs).await?;
        Ok(parts.into_iter().flatten().collect())
    }

    fn name(&self) -> String {
        format!("llm/{}", self.llm.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn llm_score_parsing() {
        assert_eq!(parse_llm_scores("{\"scores\": [10, 0, 5]}", 3), vec![1.0, 0.0, 0.5]);
        assert_eq!(parse_llm_scores("```json\n{\"scores\":[8,2]}\n```", 2), vec![0.8, 0.2]);
        assert_eq!(parse_llm_scores("not json", 2), vec![0.5, 0.5]);
        assert_eq!(parse_llm_scores("{\"scores\":[10]}", 2), vec![1.0, 0.5]);
        assert_eq!(parse_llm_scores("{\"scores\":[0.9, 0.1]}", 2), vec![0.9, 0.1]);
        assert_eq!(parse_llm_scores("Sure! {\"scores\":[\"7\", 3]} hope that helps", 2), vec![0.7, 0.3]);
    }

    #[test]
    fn rerank_shapes() {
        let v = json!({"results": [{"index": 1, "relevance_score": 0.9}, {"index": 0, "relevance_score": 0.1}]});
        assert_eq!(parse_rerank(&v).unwrap(), vec![(1, 0.9), (0, 0.1)]);
        let v = json!([{"index": 0, "score": 2.5}]);
        assert_eq!(parse_rerank(&v).unwrap(), vec![(0, 2.5)]);
        let v = json!({"data": [{"index": 0, "relevance_score": 0.3}]});
        assert_eq!(parse_rerank(&v).unwrap(), vec![(0, 0.3)]);
    }
}
