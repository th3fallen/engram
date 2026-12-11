//! Embedding providers: OpenAI-compatible `/embeddings`, Cohere v2, local fastembed, hash.

use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use engram_types::testing::HashEmbedder;
use engram_types::{Embedder, EmbeddingConfig, Error, Result, normalize};
use serde_json::{Map, Value, json};

use crate::http::{Http, Kind, join, truncate};
use crate::util::{non_empty, resolve_key};

/// Embedding requests are retried this many times on 429/5xx/timeouts.
const EMBED_RETRIES: u32 = 3;

#[derive(Clone, Copy, PartialEq, Eq)]
enum EmbedProtocol {
    OpenAi,
    Cohere,
}

struct EmbedPreset {
    name: &'static str,
    protocol: EmbedProtocol,
    base_url: Option<&'static str>,
    key_env: &'static [&'static str],
    key_required: bool,
    default_model: &'static str,
    /// JSON field used to request reduced dimensions (None = unsupported).
    dim_param: Option<&'static str>,
    /// Max inputs per request accepted by the API.
    max_batch: usize,
}

const fn e(
    name: &'static str,
    base_url: &'static str,
    key_env: &'static [&'static str],
    default_model: &'static str,
    dim_param: Option<&'static str>,
    max_batch: usize,
) -> EmbedPreset {
    EmbedPreset {
        name,
        protocol: EmbedProtocol::OpenAi,
        base_url: Some(base_url),
        key_env,
        key_required: true,
        default_model,
        dim_param,
        max_batch,
    }
}

static PRESETS: &[EmbedPreset] = &[
    e("openai", "https://api.openai.com/v1", &["OPENAI_API_KEY"], "text-embedding-3-small", Some("dimensions"), 2048),
    EmbedPreset {
        name: "ollama",
        protocol: EmbedProtocol::OpenAi,
        base_url: Some("http://localhost:11434"),
        key_env: &["OLLAMA_API_KEY"],
        key_required: false,
        default_model: "nomic-embed-text",
        dim_param: Some("dimensions"),
        max_batch: 512,
    },
    e("mistral", "https://api.mistral.ai/v1", &["MISTRAL_API_KEY"], "mistral-embed", Some("output_dimension"), 128),
    e("together", "https://api.together.xyz/v1", &["TOGETHER_API_KEY", "TOGETHERAI_API_KEY"], "BAAI/bge-base-en-v1.5", None, 512),
    e("deepinfra", "https://api.deepinfra.com/v1/openai", &["DEEPINFRA_API_KEY", "DEEPINFRA_TOKEN"], "BAAI/bge-base-en-v1.5", Some("dimensions"), 512),
    e(
        "gemini",
        "https://generativelanguage.googleapis.com/v1beta/openai",
        &["GEMINI_API_KEY", "GOOGLE_API_KEY"],
        "gemini-embedding-001",
        Some("dimensions"),
        100,
    ),
    e("jina", "https://api.jina.ai/v1", &["JINA_API_KEY"], "jina-embeddings-v3", Some("dimensions"), 512),
    e("voyage", "https://api.voyageai.com/v1", &["VOYAGE_API_KEY"], "voyage-3.5", Some("output_dimension"), 128),
    e("nebius", "https://api.studio.nebius.com/v1", &["NEBIUS_API_KEY"], "BAAI/bge-en-icl", None, 512),
    EmbedPreset {
        name: "lmstudio",
        protocol: EmbedProtocol::OpenAi,
        base_url: Some("http://localhost:1234/v1"),
        key_env: &["LMSTUDIO_API_KEY"],
        key_required: false,
        default_model: "text-embedding-nomic-embed-text-v1.5",
        dim_param: None,
        max_batch: 512,
    },
    EmbedPreset {
        name: "openai_compatible",
        protocol: EmbedProtocol::OpenAi,
        base_url: None,
        key_env: &[],
        key_required: false,
        default_model: "",
        dim_param: Some("dimensions"),
        max_batch: 2048,
    },
    EmbedPreset {
        name: "cohere",
        protocol: EmbedProtocol::Cohere,
        base_url: Some("https://api.cohere.com"),
        key_env: &["COHERE_API_KEY", "CO_API_KEY"],
        key_required: true,
        default_model: "embed-v4.0",
        dim_param: Some("output_dimension"),
        max_batch: 96,
    },
];

pub(crate) const NAMES: &[&str] = &[
    "local",
    "openai",
    "ollama",
    "gemini",
    "mistral",
    "together",
    "deepinfra",
    "voyage",
    "jina",
    "nebius",
    "lmstudio",
    "cohere",
    "openai_compatible",
    "hash",
];

/// Model names that are the defaults for the local provider: when another provider is chosen
/// with one of these, the provider's own default model is used instead.
const LOCAL_DEFAULT_MODEL: &str = "BAAI/bge-small-en-v1.5";

pub(crate) fn build(cfg: &EmbeddingConfig, models_dir: &Path) -> Result<Arc<dyn Embedder>> {
    let provider = cfg.provider.trim().to_lowercase().replace('-', "_");
    match provider.as_str() {
        "hash" | "mock" => return Ok(Arc::new(HashEmbedder::new(cfg.dimensions.filter(|d| *d > 0).unwrap_or(256)))),
        "local" | "fastembed" => return build_local(cfg, models_dir),
        _ => {}
    }
    let provider = match provider.as_str() {
        "openai_compat" | "compatible" | "custom" => "openai_compatible",
        "google" => "gemini",
        "voyageai" => "voyage",
        "lm_studio" => "lmstudio",
        p => p,
    };
    let Some(preset) = PRESETS.iter().find(|p| p.name == provider) else {
        return Err(Error::Config(format!(
            "unknown embedding provider `{}`; valid providers: {}",
            cfg.provider,
            NAMES.join(", ")
        )));
    };
    let base_url = match non_empty(&cfg.base_url).or(preset.base_url.map(String::from)) {
        Some(b) => b.trim_end_matches('/').to_string(),
        None => {
            return Err(Error::Config(format!(
                "embedding provider `{}` requires `base_url` (ENGRAM_EMBEDDING_BASE_URL)",
                preset.name
            )));
        }
    };
    let model = match non_empty(&Some(cfg.model.clone())) {
        Some(m) if m != LOCAL_DEFAULT_MODEL || preset.default_model.is_empty() => m,
        _ => preset.default_model.to_string(),
    };
    if model.is_empty() {
        return Err(Error::Config(format!("embedding provider `{}` requires `model`", preset.name)));
    }
    let key = resolve_key("embedding", preset.name, &cfg.api_key, &cfg.api_key_env, preset.key_env, preset.key_required)?;
    let http = Http::new(cfg.timeout_secs, EMBED_RETRIES)?;
    let batch_size = cfg.batch_size.max(1).min(preset.max_batch);
    let dims = cfg.dimensions.filter(|d| *d > 0);
    Ok(match preset.protocol {
        EmbedProtocol::OpenAi => {
            let base = if preset.name == "ollama" && !base_url.ends_with("/v1") {
                join(&crate::llm::ollama_root(&base_url), "v1")
            } else {
                base_url
            };
            let url = if base.ends_with("/embeddings") { base } else { join(&base, "embeddings") };
            Arc::new(OpenAiEmbedder {
                provider: preset.name.to_string(),
                model,
                url,
                key,
                http,
                dims,
                dim_param: preset.dim_param,
                batch_size,
            })
        }
        EmbedProtocol::Cohere => {
            let url = if base_url.ends_with("/v2") { join(&base_url, "embed") } else { join(&base_url, "v2/embed") };
            Arc::new(CohereEmbedder { model, url, key: key.unwrap_or_default(), http, dims, batch_size })
        }
    })
}

#[cfg(feature = "local")]
fn build_local(cfg: &EmbeddingConfig, models_dir: &Path) -> Result<Arc<dyn Embedder>> {
    Ok(Arc::new(crate::local::LocalEmbedder::new(&cfg.model, models_dir, cfg.batch_size)?))
}

#[cfg(not(feature = "local"))]
fn build_local(_cfg: &EmbeddingConfig, _models_dir: &Path) -> Result<Arc<dyn Embedder>> {
    Err(Error::Config(
        "embedding provider `local` is not available: engram-providers was built without the `local` feature".into(),
    ))
}

/// Check one vector per input and a consistent dimension; normalise. Truncates (Matryoshka-style)
/// when the server ignored a reduced-dimension request.
pub(crate) fn finish_vectors(label: &str, mut vecs: Vec<Vec<f32>>, expected: usize, dims: Option<usize>) -> Result<Vec<Vec<f32>>> {
    if vecs.len() != expected {
        return Err(Error::Embedding(format!("{label}: expected {expected} embeddings, got {}", vecs.len())));
    }
    if let Some(d) = dims {
        for v in vecs.iter_mut() {
            if v.len() > d {
                v.truncate(d);
            }
        }
    }
    if let Some(first) = vecs.first() {
        let d = first.len();
        if d == 0 || vecs.iter().any(|v| v.len() != d) {
            return Err(Error::Embedding(format!("{label}: inconsistent or empty embedding dimensions")));
        }
    }
    vecs.iter_mut().for_each(|v| normalize(v));
    Ok(vecs)
}

fn parse_vector(v: &Value) -> Option<Vec<f32>> {
    v.as_array()?.iter().map(|x| x.as_f64().map(|f| f as f32)).collect()
}

// ---------------------------------------------------------------------------
// OpenAI-compatible
// ---------------------------------------------------------------------------

pub(crate) struct OpenAiEmbedder {
    provider: String,
    model: String,
    url: String,
    key: Option<String>,
    http: Http,
    dims: Option<usize>,
    dim_param: Option<&'static str>,
    batch_size: usize,
}

impl OpenAiEmbedder {
    async fn embed_batch(&self, texts: &[String]) -> Result<Vec<Vec<f32>>> {
        let mut body = Map::new();
        body.insert("model".into(), json!(self.model));
        body.insert("input".into(), json!(texts));
        if let (Some(d), Some(param)) = (self.dims, self.dim_param) {
            body.insert(param.into(), json!(d));
        }
        let body = Value::Object(body);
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
            .map_err(|f| f.into_error(Kind::Embedding, &self.name()))?;
        let data = v.get("data").and_then(Value::as_array).ok_or_else(|| {
            Error::Embedding(format!("{}: response has no `data` array: {}", self.name(), truncate(&v.to_string(), 300)))
        })?;
        let mut items: Vec<(usize, Vec<f32>)> = Vec::with_capacity(data.len());
        for (pos, item) in data.iter().enumerate() {
            let idx = item.get("index").and_then(Value::as_u64).map(|i| i as usize).unwrap_or(pos);
            let vec = item
                .get("embedding")
                .and_then(parse_vector)
                .ok_or_else(|| Error::Embedding(format!("{}: item {pos} has no float `embedding`", self.name())))?;
            items.push((idx, vec));
        }
        items.sort_by_key(|(i, _)| *i);
        Ok(items.into_iter().map(|(_, v)| v).collect())
    }
}

#[async_trait]
impl Embedder for OpenAiEmbedder {
    async fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        let mut out = Vec::with_capacity(texts.len());
        for chunk in texts.chunks(self.batch_size) {
            // Some servers reject empty strings; embed a single space instead.
            let chunk: Vec<String> = chunk.iter().map(|t| if t.trim().is_empty() { " ".to_string() } else { t.clone() }).collect();
            let vecs = self.embed_batch(&chunk).await?;
            if vecs.len() != chunk.len() {
                return Err(Error::Embedding(format!(
                    "{}: expected {} embeddings, got {}",
                    self.name(),
                    chunk.len(),
                    vecs.len()
                )));
            }
            out.extend(vecs);
        }
        finish_vectors(&self.name(), out, texts.len(), self.dims)
    }

    fn name(&self) -> String {
        format!("{}/{}", self.provider, self.model)
    }
}

// ---------------------------------------------------------------------------
// Cohere v2
// ---------------------------------------------------------------------------

pub(crate) struct CohereEmbedder {
    model: String,
    url: String,
    key: String,
    http: Http,
    dims: Option<usize>,
    batch_size: usize,
}

#[async_trait]
impl Embedder for CohereEmbedder {
    async fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        let mut out = Vec::with_capacity(texts.len());
        for chunk in texts.chunks(self.batch_size) {
            let mut body = json!({
                "model": self.model,
                "texts": chunk,
                "input_type": "search_document",
                "embedding_types": ["float"],
            });
            if let Some(d) = self.dims {
                body["output_dimension"] = json!(d);
            }
            let v = self
                .http
                .send_json(|cl| cl.post(&self.url).bearer_auth(&self.key).json(&body))
                .await
                .map_err(|f| f.into_error(Kind::Embedding, &self.name()))?;
            let arr = v
                .pointer("/embeddings/float")
                .or_else(|| v.get("embeddings").filter(|e| e.is_array()))
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    Error::Embedding(format!("{}: response has no float embeddings: {}", self.name(), truncate(&v.to_string(), 300)))
                })?;
            for item in arr {
                out.push(parse_vector(item).ok_or_else(|| Error::Embedding(format!("{}: malformed embedding", self.name())))?);
            }
        }
        finish_vectors(&self.name(), out, texts.len(), self.dims)
    }

    fn name(&self) -> String {
        format!("cohere/{}", self.model)
    }
}
