//! Configuration: TOML file + `ENGRAM_*` environment overrides.
//!
//! Resolution order (later wins): defaults → config file → environment.
//! Config file: explicit path, else `$ENGRAM_CONFIG`, else `./engram.toml`, else `<data_dir>/engram.toml`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::api::RedactionMode;
use crate::error::{Error, Result};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Where the SQLite database and downloaded local models live (default `~/.engram`).
    pub data_dir: PathBuf,
    pub storage: StorageConfig,
    pub server: ServerConfig,
    pub llm: LlmConfig,
    pub embedding: EmbeddingConfig,
    pub reranker: RerankerConfig,
    pub retain: RetainConfig,
    pub recall: RecallConfig,
    pub reflect: ReflectConfig,
    pub consolidation: ConsolidationConfig,
    pub mental_models: MentalModelConfig,
    pub redaction: RedactionConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            data_dir: dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")).join(".engram"),
            storage: StorageConfig::default(),
            server: ServerConfig::default(),
            llm: LlmConfig::default(),
            embedding: EmbeddingConfig::default(),
            reranker: RerankerConfig::default(),
            retain: RetainConfig::default(),
            recall: RecallConfig::default(),
            reflect: ReflectConfig::default(),
            consolidation: ConsolidationConfig::default(),
            mental_models: MentalModelConfig::default(),
            redaction: RedactionConfig::default(),
        }
    }
}

/// Database backend. With no `url`, a SQLite file at `<data_dir>/engram.db`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StorageConfig {
    /// `postgres://user:pass@host:5432/db` for PostgreSQL (needs the pgvector extension), or a
    /// SQLite file path (`sqlite:` prefix optional). Env: `ENGRAM_DATABASE_URL`.
    pub url: Option<String>,
    /// PostgreSQL schema for engram's tables (created if missing). Env: `ENGRAM_DATABASE_SCHEMA`.
    pub schema: String,
    /// PostgreSQL connection pool size.
    pub max_connections: usize,
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self { url: None, schema: "engram".into(), max_connections: 10 }
    }
}

/// Replaces the password of a `scheme://user:password@host` URL with `***`.
pub fn mask_url_password(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_string();
    };
    let auth_end = rest.find(['/', '?']).unwrap_or(rest.len());
    let Some(at) = rest[..auth_end].rfind('@') else {
        return url.to_string();
    };
    match rest[..at].split_once(':') {
        Some((user, _)) => format!("{scheme}://{user}:***{}", &rest[at..]),
        None => url.to_string(),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerConfig {
    pub host: String,
    pub port: u16,
    /// When set, every request (except `/health` and the UI's static assets) needs
    /// `Authorization: Bearer <key>` or `X-API-Key: <key>`.
    pub api_key: Option<String>,
    /// Serve the web UI at `/`.
    pub ui: bool,
    /// Background worker tick (consolidation + mental model refresh). 0 disables.
    pub worker_interval_secs: u64,
    /// Bank used by the mem0-compatible routes when none is given.
    pub default_bank: String,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".into(),
            port: 8888,
            api_key: None,
            ui: true,
            worker_interval_secs: 20,
            default_bank: "default".into(),
        }
    }
}

/// LLM provider.
///
/// `provider` is one of: `openai`, `anthropic`, `gemini`, `ollama`, `lmstudio`, `vllm`, `groq`,
/// `openrouter`, `together`, `fireworks`, `deepseek`, `mistral`, `xai`, `perplexity`, `cerebras`,
/// `sambanova`, `deepinfra`, `nebius`, `hyperbolic`, `novita`, `moonshot`, `zhipu`, `qwen`
/// (dashscope), `azure`, `litellm`, `openai_compatible` (requires `base_url`), `mock`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LlmConfig {
    pub provider: String,
    pub model: String,
    /// Override the provider's default endpoint.
    pub base_url: Option<String>,
    /// Explicit key. If unset, read from `api_key_env` or the provider's conventional env var
    /// (e.g. `OPENAI_API_KEY`, `ANTHROPIC_API_KEY`).
    pub api_key: Option<String>,
    pub api_key_env: Option<String>,
    pub temperature: f32,
    pub max_tokens: u32,
    pub timeout_secs: u64,
    /// Max concurrent in-flight requests to the provider.
    pub concurrency: usize,
    /// Retries on 429/5xx with exponential backoff.
    pub max_retries: u32,
    /// Azure only.
    pub api_version: Option<String>,
    /// Disable "thinking" for reasoning models where the provider supports it (e.g. qwen3 on Ollama).
    pub disable_thinking: bool,
}

impl Default for LlmConfig {
    fn default() -> Self {
        Self {
            provider: "openai".into(),
            model: "gpt-5-mini".into(),
            base_url: None,
            api_key: None,
            api_key_env: None,
            temperature: 0.1,
            max_tokens: 4096,
            timeout_secs: 180,
            concurrency: 4,
            max_retries: 3,
            api_version: None,
            disable_thinking: true,
        }
    }
}

/// Embedding provider: `local` (in-process ONNX via fastembed), `openai`, `ollama`, `gemini`,
/// `mistral`, `together`, `deepinfra`, `voyage`, `jina`, `cohere`, `openai_compatible`, `hash`
/// (deterministic test embedder, no model needed).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EmbeddingConfig {
    pub provider: String,
    /// For `local`: a fastembed model code like `BAAI/bge-small-en-v1.5` (default, 384-dim).
    pub model: String,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
    pub api_key_env: Option<String>,
    /// Request reduced dimensions where the API supports it.
    pub dimensions: Option<usize>,
    pub batch_size: usize,
    pub timeout_secs: u64,
}

impl Default for EmbeddingConfig {
    fn default() -> Self {
        Self {
            provider: "local".into(),
            model: "BAAI/bge-small-en-v1.5".into(),
            base_url: None,
            api_key: None,
            api_key_env: None,
            dimensions: None,
            batch_size: 64,
            timeout_secs: 60,
        }
    }
}

/// Reranker: `local` (in-process cross-encoder via fastembed), `cohere`, `jina`, `voyage`,
/// `tei` / `infinity` / `vllm` (self-hosted `/rerank`), `llm` (LLM-scored), `none`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RerankerConfig {
    pub provider: String,
    /// For `local`: fastembed reranker code, default `BAAI/bge-reranker-base` (best quality/latency in the eval; `jinaai/jina-reranker-v1-turbo-en` is ~3× faster but weaker, `BAAI/bge-reranker-v2-m3` slightly better but ~2.7× slower).
    pub model: String,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
    pub api_key_env: Option<String>,
    pub timeout_secs: u64,
}

impl Default for RerankerConfig {
    fn default() -> Self {
        Self {
            provider: "local".into(),
            model: "BAAI/bge-reranker-base".into(),
            base_url: None,
            api_key: None,
            api_key_env: None,
            timeout_secs: 60,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RetainMode {
    /// mem0 v2 style: single-pass, ADD-only extraction; near-duplicates are skipped (NONE).
    #[default]
    Append,
    /// Classic mem0 style: LLM reconciles each new fact against similar existing memories
    /// and chooses ADD / UPDATE / DELETE / NONE.
    Reconcile,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RetainConfig {
    pub mode: RetainMode,
    /// Cosine ≥ this to an existing memory of the same kind ⇒ duplicate (NONE).
    pub dedup_threshold: f32,
    /// Cosine ≥ this ⇒ create a semantic link between memories.
    pub semantic_link_threshold: f32,
    /// Max semantic links created per new memory.
    pub max_semantic_links: usize,
    /// Cosine of entity-name embeddings ≥ this (and same type) ⇒ same entity.
    pub entity_merge_threshold: f32,
    /// Split long inputs into chunks of roughly this many tokens for extraction.
    pub chunk_tokens: usize,
}

impl Default for RetainConfig {
    fn default() -> Self {
        Self {
            mode: RetainMode::Append,
            dedup_threshold: 0.95,
            semantic_link_threshold: 0.75,
            max_semantic_links: 5,
            entity_merge_threshold: 0.88,
            chunk_tokens: 3000,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecallConfig {
    /// Reciprocal-rank-fusion constant.
    pub rrf_k: f32,
    /// Candidates fetched per strategy at `mid` budget (low = ½, high = 2×).
    pub candidates_per_strategy: usize,
    /// How many fused candidates go to the reranker.
    pub rerank_top_n: usize,
    pub default_top_k: usize,
    pub default_max_tokens: usize,
    /// Graph spreading-activation hops at `mid` budget (low = 1, high = 3).
    pub graph_hops: usize,
    /// Weight applied to the reranker score vs. normalised RRF when blending (1.0 = reranker only).
    /// 0.3 measured best: the cross-encoder breaks ties among good candidates without letting it
    /// bury memories that several retrieval strategies agree on.
    pub rerank_weight: f32,
}

impl Default for RecallConfig {
    fn default() -> Self {
        Self {
            rrf_k: 60.0,
            candidates_per_strategy: 50,
            rerank_top_n: 30,
            default_top_k: 20,
            default_max_tokens: 4096,
            graph_hops: 2,
            rerank_weight: 0.3,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReflectConfig {
    pub max_iterations: usize,
    pub max_tokens: usize,
    pub save_opinions: bool,
}

impl Default for ReflectConfig {
    fn default() -> Self {
        Self { max_iterations: 3, max_tokens: 6000, save_opinions: true }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConsolidationConfig {
    pub enabled: bool,
    /// Facts processed per LLM call.
    pub batch_size: usize,
    /// Max facts processed per bank per worker tick.
    pub max_per_tick: usize,
    /// Existing observations shown to the LLM per batch.
    pub related_observations: usize,
}

impl Default for ConsolidationConfig {
    fn default() -> Self {
        Self { enabled: true, batch_size: 12, max_per_tick: 96, related_observations: 12 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MentalModelConfig {
    pub auto_refresh: bool,
    /// Don't refresh a model more often than this.
    pub min_refresh_interval_secs: u64,
}

impl Default for MentalModelConfig {
    fn default() -> Self {
        Self { auto_refresh: true, min_refresh_interval_secs: 60 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RedactionConfig {
    pub mode: RedactionMode,
    /// Also treat PII (emails, phone numbers, SSNs, card numbers, IBANs, IPs) as sensitive.
    /// Secrets (API keys, tokens, private keys, passwords) are always covered.
    pub pii: bool,
    /// Extra regexes; matches are reported as kind `custom`.
    pub custom_patterns: Vec<String>,
}

impl Default for RedactionConfig {
    fn default() -> Self {
        Self { mode: RedactionMode::Redact, pii: false, custom_patterns: Vec::new() }
    }
}

impl Config {
    /// Load: defaults → file → env. `path` overrides config-file discovery.
    pub fn load(path: Option<&Path>) -> Result<Config> {
        let mut cfg = Config::default();
        if let Ok(dd) = std::env::var("ENGRAM_DATA_DIR") {
            cfg.data_dir = PathBuf::from(dd);
        }
        let candidate = match path {
            Some(p) => Some(p.to_path_buf()),
            None => std::env::var("ENGRAM_CONFIG")
                .ok()
                .map(PathBuf::from)
                .or_else(|| Some(PathBuf::from("engram.toml")).filter(|p| p.exists()))
                .or_else(|| Some(cfg.data_dir.join("engram.toml")).filter(|p| p.exists())),
        };
        if let Some(p) = candidate {
            let text = std::fs::read_to_string(&p)
                .map_err(|e| Error::Config(format!("reading {}: {e}", p.display())))?;
            cfg = Self::from_toml(&text)?;
            if let Ok(dd) = std::env::var("ENGRAM_DATA_DIR") {
                cfg.data_dir = PathBuf::from(dd);
            }
        }
        cfg.apply_env();
        Ok(cfg)
    }

    pub fn from_toml(text: &str) -> Result<Config> {
        toml::from_str(text).map_err(|e| Error::Config(format!("invalid config: {e}")))
    }

    pub fn to_toml(&self) -> String {
        toml::to_string_pretty(self).unwrap_or_default()
    }

    /// Path of the SQLite database.
    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join("engram.db")
    }

    /// Cache dir for local ONNX models.
    pub fn models_dir(&self) -> PathBuf {
        self.data_dir.join("models")
    }

    /// Apply `ENGRAM_*` environment overrides.
    pub fn apply_env(&mut self) {
        fn s(k: &str) -> Option<String> {
            std::env::var(k).ok().filter(|v| !v.is_empty())
        }
        fn p<T: std::str::FromStr>(k: &str) -> Option<T> {
            s(k).and_then(|v| v.parse().ok())
        }
        if let Some(v) = s("ENGRAM_DATA_DIR") { self.data_dir = v.into(); }
        if let Some(v) = s("ENGRAM_DATABASE_URL") { self.storage.url = Some(v); }
        if let Some(v) = s("ENGRAM_DATABASE_SCHEMA") { self.storage.schema = v; }
        if let Some(v) = s("ENGRAM_HOST") { self.server.host = v; }
        if let Some(v) = p("ENGRAM_PORT") { self.server.port = v; }
        if let Some(v) = s("ENGRAM_API_KEY") { self.server.api_key = Some(v); }
        if let Some(v) = p("ENGRAM_UI") { self.server.ui = v; }
        if let Some(v) = p("ENGRAM_WORKER_INTERVAL_SECS") { self.server.worker_interval_secs = v; }
        if let Some(v) = s("ENGRAM_DEFAULT_BANK") { self.server.default_bank = v; }

        if let Some(v) = s("ENGRAM_LLM_PROVIDER") { self.llm.provider = v; }
        if let Some(v) = s("ENGRAM_LLM_MODEL") { self.llm.model = v; }
        if let Some(v) = s("ENGRAM_LLM_BASE_URL") { self.llm.base_url = Some(v); }
        if let Some(v) = s("ENGRAM_LLM_API_KEY") { self.llm.api_key = Some(v); }
        if let Some(v) = p("ENGRAM_LLM_TEMPERATURE") { self.llm.temperature = v; }
        if let Some(v) = p("ENGRAM_LLM_MAX_TOKENS") { self.llm.max_tokens = v; }
        if let Some(v) = p("ENGRAM_LLM_TIMEOUT_SECS") { self.llm.timeout_secs = v; }
        if let Some(v) = p("ENGRAM_LLM_CONCURRENCY") { self.llm.concurrency = v; }
        if let Some(v) = p("ENGRAM_LLM_DISABLE_THINKING") { self.llm.disable_thinking = v; }

        if let Some(v) = s("ENGRAM_EMBEDDING_PROVIDER") { self.embedding.provider = v; }
        if let Some(v) = s("ENGRAM_EMBEDDING_MODEL") { self.embedding.model = v; }
        if let Some(v) = s("ENGRAM_EMBEDDING_BASE_URL") { self.embedding.base_url = Some(v); }
        if let Some(v) = s("ENGRAM_EMBEDDING_API_KEY") { self.embedding.api_key = Some(v); }
        if let Some(v) = p("ENGRAM_EMBEDDING_DIMENSIONS") { self.embedding.dimensions = Some(v); }

        if let Some(v) = s("ENGRAM_RERANKER_PROVIDER") { self.reranker.provider = v; }
        if let Some(v) = s("ENGRAM_RERANKER_MODEL") { self.reranker.model = v; }
        if let Some(v) = s("ENGRAM_RERANKER_BASE_URL") { self.reranker.base_url = Some(v); }
        if let Some(v) = s("ENGRAM_RERANKER_API_KEY") { self.reranker.api_key = Some(v); }

        if let Some(v) = s("ENGRAM_RETAIN_MODE") {
            match v.as_str() {
                "append" => self.retain.mode = RetainMode::Append,
                "reconcile" => self.retain.mode = RetainMode::Reconcile,
                _ => {}
            }
        }
        if let Some(v) = p("ENGRAM_CONSOLIDATION_ENABLED") { self.consolidation.enabled = v; }
        if let Some(v) = s("ENGRAM_REDACTION") {
            match v.as_str() {
                "off" => self.redaction.mode = RedactionMode::Off,
                "redact" => self.redaction.mode = RedactionMode::Redact,
                "block" => self.redaction.mode = RedactionMode::Block,
                _ => {}
            }
        }
        if let Some(v) = p("ENGRAM_REDACTION_PII") { self.redaction.pii = v; }
    }

    /// Copy safe to show to users (secrets masked).
    pub fn redacted(&self) -> Config {
        let mut c = self.clone();
        let mask = |o: &mut Option<String>| {
            if o.is_some() {
                *o = Some("***".into());
            }
        };
        mask(&mut c.server.api_key);
        mask(&mut c.llm.api_key);
        mask(&mut c.embedding.api_key);
        mask(&mut c.reranker.api_key);
        c.storage.url = c.storage.url.as_deref().map(mask_url_password);
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_database_password() {
        assert_eq!(mask_url_password("postgres://u:secret@h:5432/db?x=1"), "postgres://u:***@h:5432/db?x=1");
        assert_eq!(mask_url_password("postgres://u@h/db"), "postgres://u@h/db");
        assert_eq!(mask_url_password("postgres://h/db?a=b@c"), "postgres://h/db?a=b@c");
        assert_eq!(mask_url_password("/tmp/engram.db"), "/tmp/engram.db");
        let mut c = Config::default();
        c.storage.url = Some("postgres://u:p@w@h/db".into());
        assert_eq!(c.redacted().storage.url.as_deref(), Some("postgres://u:***@h/db"));
    }

    #[test]
    fn roundtrip_toml() {
        let c = Config::default();
        let t = c.to_toml();
        let back = Config::from_toml(&t).unwrap();
        assert_eq!(c, back);
    }

    #[test]
    fn partial_toml() {
        let c = Config::from_toml("[llm]\nprovider = \"ollama\"\nmodel = \"qwen3:8b\"\n").unwrap();
        assert_eq!(c.llm.provider, "ollama");
        assert_eq!(c.server.port, 8888);
    }
}
