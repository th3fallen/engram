//! LLM, embedding and reranker providers for engram.
//!
//! - LLMs: an OpenAI-compatible chat-completions client (OpenAI, Groq, OpenRouter, Together,
//!   Gemini, Azure, vLLM, LM Studio, LiteLLM, …), Ollama's native `/api/chat`, Anthropic's
//!   Messages API, and a mock.
//! - Embeddings: OpenAI-compatible `/embeddings`, Cohere v2, in-process ONNX via fastembed
//!   (feature `local`, on by default) and a deterministic hash embedder.
//! - Rerankers: Cohere / Jina / Voyage / TEI / Infinity / vLLM HTTP APIs, an LLM-scored reranker,
//!   and in-process cross-encoders via fastembed.
//!
//! All network failures are mapped to `engram_types::Error` variants; nothing here panics on
//! network or parse errors.

use std::path::Path;
use std::sync::Arc;

use engram_types::{Embedder, EmbeddingConfig, Llm, LlmConfig, Reranker, RerankerConfig, Result};

mod embed;
mod http;
mod llm;
#[cfg(feature = "local")]
mod local;
mod rerank;
mod util;

pub use util::{sigmoid, strip_json_fence, strip_reasoning};

/// Build an LLM client from config. Unknown provider → `Error::Config` listing valid names;
/// missing API key → `Error::Config` naming the environment variable.
pub fn build_llm(cfg: &LlmConfig) -> Result<Arc<dyn Llm>> {
    llm::build(cfg)
}

/// Build an embedder. `models_dir` is the cache directory for local ONNX models.
pub fn build_embedder(cfg: &EmbeddingConfig, models_dir: &Path) -> Result<Arc<dyn Embedder>> {
    embed::build(cfg, models_dir)
}

/// Build a reranker; `Ok(None)` for provider `none`. The `llm` provider requires `llm`.
pub fn build_reranker(
    cfg: &RerankerConfig,
    models_dir: &Path,
    llm: Option<Arc<dyn Llm>>,
) -> Result<Option<Arc<dyn Reranker>>> {
    rerank::build(cfg, models_dir, llm)
}

/// Valid LLM provider names (for CLI help / validation).
pub fn llm_provider_names() -> &'static [&'static str] {
    llm::provider_names()
}

/// Valid embedding provider names.
pub fn embedding_provider_names() -> &'static [&'static str] {
    embed::NAMES
}

/// Valid reranker provider names.
pub fn reranker_provider_names() -> &'static [&'static str] {
    rerank::NAMES
}

#[cfg(test)]
mod tests;
