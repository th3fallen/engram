//! In-process ONNX embeddings and cross-encoder reranking via fastembed (feature `local`).
//!
//! Models are downloaded from Hugging Face into `models_dir` on first use. Loading and inference
//! run on the blocking thread pool.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use engram_types::{Embedder, Error, Reranker, Result, normalize};
use fastembed::{
    EmbeddingModel, RerankInitOptions, RerankerModel, TextEmbedding, TextInitOptions, TextRerank,
};
use tokio::sync::OnceCell;

use crate::util::sigmoid;

/// HF-style aliases for fastembed embedding models (original repo names, which differ from the
/// ONNX export repos fastembed downloads from).
const EMBED_ALIASES: &[(&str, EmbeddingModel)] = &[
    ("BAAI/bge-small-en-v1.5", EmbeddingModel::BGESmallENV15),
    ("BAAI/bge-base-en-v1.5", EmbeddingModel::BGEBaseENV15),
    ("BAAI/bge-large-en-v1.5", EmbeddingModel::BGELargeENV15),
    ("BAAI/bge-small-zh-v1.5", EmbeddingModel::BGESmallZHV15),
    ("BAAI/bge-large-zh-v1.5", EmbeddingModel::BGELargeZHV15),
    ("BAAI/bge-m3", EmbeddingModel::BGEM3),
    ("nomic-ai/nomic-embed-text-v1", EmbeddingModel::NomicEmbedTextV1),
    ("nomic-ai/nomic-embed-text-v1.5", EmbeddingModel::NomicEmbedTextV15),
    ("sentence-transformers/all-MiniLM-L6-v2", EmbeddingModel::AllMiniLML6V2),
    ("sentence-transformers/all-MiniLM-L12-v2", EmbeddingModel::AllMiniLML12V2),
    ("sentence-transformers/all-mpnet-base-v2", EmbeddingModel::AllMpnetBaseV2),
    ("sentence-transformers/paraphrase-multilingual-MiniLM-L12-v2", EmbeddingModel::ParaphraseMLMiniLML12V2),
    ("sentence-transformers/paraphrase-multilingual-mpnet-base-v2", EmbeddingModel::ParaphraseMLMpnetBaseV2),
    ("intfloat/multilingual-e5-small", EmbeddingModel::MultilingualE5Small),
    ("intfloat/multilingual-e5-base", EmbeddingModel::MultilingualE5Base),
    ("intfloat/multilingual-e5-large", EmbeddingModel::MultilingualE5Large),
    ("mixedbread-ai/mxbai-embed-large-v1", EmbeddingModel::MxbaiEmbedLargeV1),
    ("Alibaba-NLP/gte-base-en-v1.5", EmbeddingModel::GTEBaseENV15),
    ("Alibaba-NLP/gte-large-en-v1.5", EmbeddingModel::GTELargeENV15),
    ("lightonai/modernbert-embed-large", EmbeddingModel::ModernBertEmbedLarge),
    ("jinaai/jina-embeddings-v2-base-en", EmbeddingModel::JinaEmbeddingsV2BaseEN),
    ("jinaai/jina-embeddings-v2-base-code", EmbeddingModel::JinaEmbeddingsV2BaseCode),
    ("google/embeddinggemma-300m", EmbeddingModel::EmbeddingGemma300M),
    ("Snowflake/snowflake-arctic-embed-xs", EmbeddingModel::SnowflakeArcticEmbedXS),
    ("Snowflake/snowflake-arctic-embed-s", EmbeddingModel::SnowflakeArcticEmbedS),
    ("Snowflake/snowflake-arctic-embed-m", EmbeddingModel::SnowflakeArcticEmbedM),
    ("Snowflake/snowflake-arctic-embed-m-long", EmbeddingModel::SnowflakeArcticEmbedMLong),
    ("Snowflake/snowflake-arctic-embed-l", EmbeddingModel::SnowflakeArcticEmbedL),
];

fn short_name(code: &str) -> &str {
    code.rsplit('/').next().unwrap_or(code)
}

/// Resolve a user-supplied model name to a fastembed embedding model.
pub(crate) fn resolve_embedding_model(name: &str) -> Result<(EmbeddingModel, String)> {
    let n = name.trim();
    if n.is_empty() {
        return Ok((EmbeddingModel::BGESmallENV15, "BAAI/bge-small-en-v1.5".into()));
    }
    // 1. HF-style alias (full or short name).
    if let Some((code, m)) = EMBED_ALIASES
        .iter()
        .find(|(code, _)| code.eq_ignore_ascii_case(n) || short_name(code).eq_ignore_ascii_case(n))
    {
        return Ok((m.clone(), code.to_string()));
    }
    // 2. fastembed enum variant name (e.g. "BGESmallENV15Q").
    if let Ok(m) = n.parse::<EmbeddingModel>() {
        let code = TextEmbedding::get_model_info(&m).map(|i| i.model_code.clone()).unwrap_or_else(|_| n.to_string());
        return Ok((m, code));
    }
    // 3. fastembed's own model code (ONNX export repo); prefer the non-quantized variant.
    let models = TextEmbedding::list_supported_models();
    let mut matches: Vec<_> = models
        .iter()
        .filter(|i| i.model_code.eq_ignore_ascii_case(n) || short_name(&i.model_code).eq_ignore_ascii_case(n))
        .collect();
    matches.sort_by_key(|i| format!("{:?}", i.model).ends_with('Q'));
    if let Some(i) = matches.first() {
        return Ok((i.model.clone(), i.model_code.clone()));
    }
    let mut supported: Vec<String> = EMBED_ALIASES.iter().map(|(c, _)| c.to_string()).collect();
    for i in &models {
        if !supported.iter().any(|s| s.eq_ignore_ascii_case(&i.model_code)) {
            supported.push(i.model_code.clone());
        }
    }
    Err(Error::Config(format!(
        "unknown local embedding model `{name}`; supported: {}",
        supported.join(", ")
    )))
}

/// Resolve a user-supplied model name to a fastembed reranker model.
pub(crate) fn resolve_reranker_model(name: &str) -> Result<(RerankerModel, String)> {
    let n = name.trim();
    let models = TextRerank::list_supported_models();
    if n.is_empty() {
        return Ok((RerankerModel::BGERerankerBase, "BAAI/bge-reranker-base".into()));
    }
    let alias = match n.to_lowercase().as_str() {
        "baai/bge-reranker-v2-m3" | "bge-reranker-v2-m3" => Some(RerankerModel::BGERerankerV2M3),
        _ => None,
    };
    if let Some(m) = alias {
        return Ok((m, n.to_string()));
    }
    if let Some(i) = models.iter().find(|i| {
        i.model_code.eq_ignore_ascii_case(n)
            || short_name(&i.model_code).eq_ignore_ascii_case(n)
            || format!("{:?}", i.model).eq_ignore_ascii_case(n)
    }) {
        return Ok((i.model.clone(), i.model_code.clone()));
    }
    let supported: Vec<String> = models.iter().map(|i| i.model_code.clone()).collect();
    Err(Error::Config(format!(
        "unknown local reranker model `{name}`; supported: {}",
        supported.join(", ")
    )))
}

fn fe_err(kind: fn(String) -> Error, what: &str, e: impl std::fmt::Display) -> Error {
    kind(format!("{what}: {e}"))
}

fn join_err(kind: fn(String) -> Error, e: tokio::task::JoinError) -> Error {
    kind(format!("local model task failed: {e}"))
}

// ---------------------------------------------------------------------------
// Embedder
// ---------------------------------------------------------------------------

pub(crate) struct LocalEmbedder {
    model: EmbeddingModel,
    code: String,
    cache_dir: PathBuf,
    batch_size: usize,
    inner: OnceCell<Arc<Mutex<TextEmbedding>>>,
}

impl LocalEmbedder {
    pub(crate) fn new(model: &str, models_dir: &Path, batch_size: usize) -> Result<Self> {
        let (model, code) = resolve_embedding_model(model)?;
        Ok(Self {
            model,
            code,
            cache_dir: models_dir.to_path_buf(),
            batch_size: batch_size.clamp(1, 256),
            inner: OnceCell::new(),
        })
    }

    async fn get(&self) -> Result<Arc<Mutex<TextEmbedding>>> {
        self.inner
            .get_or_try_init(|| async {
                let model = self.model.clone();
                let dir = self.cache_dir.clone();
                let code = self.code.clone();
                tracing::info!(model = %code, dir = %dir.display(), "loading local embedding model");
                tokio::task::spawn_blocking(move || {
                    std::fs::create_dir_all(&dir)
                        .map_err(|e| Error::Embedding(format!("creating models dir {}: {e}", dir.display())))?;
                    let opts = TextInitOptions::new(model).with_cache_dir(dir).with_show_download_progress(false);
                    TextEmbedding::try_new(opts)
                        .map(|m| Arc::new(Mutex::new(m)))
                        .map_err(|e| fe_err(Error::Embedding, &format!("loading local embedding model {code}"), e))
                })
                .await
                .map_err(|e| join_err(Error::Embedding, e))?
            })
            .await
            .cloned()
    }
}

#[async_trait]
impl Embedder for LocalEmbedder {
    async fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        let model = self.get().await?;
        let texts = texts.to_vec();
        let batch = self.batch_size;
        let n = texts.len();
        let mut vecs = tokio::task::spawn_blocking(move || {
            let mut m = model.lock().unwrap_or_else(PoisonError::into_inner);
            m.embed(&texts, Some(batch)).map_err(|e| fe_err(Error::Embedding, "local embedding failed", e))
        })
        .await
        .map_err(|e| join_err(Error::Embedding, e))??;
        if vecs.len() != n {
            return Err(Error::Embedding(format!("local embedder returned {} vectors for {n} inputs", vecs.len())));
        }
        vecs.iter_mut().for_each(|v| normalize(v));
        Ok(vecs)
    }

    fn name(&self) -> String {
        format!("local/{}", short_name(&self.code))
    }
}

// ---------------------------------------------------------------------------
// Reranker
// ---------------------------------------------------------------------------

pub(crate) struct LocalReranker {
    model: RerankerModel,
    code: String,
    cache_dir: PathBuf,
    inner: OnceCell<Arc<Mutex<TextRerank>>>,
}

impl LocalReranker {
    pub(crate) fn new(model: &str, models_dir: &Path) -> Result<Self> {
        let (model, code) = resolve_reranker_model(model)?;
        Ok(Self { model, code, cache_dir: models_dir.to_path_buf(), inner: OnceCell::new() })
    }

    async fn get(&self) -> Result<Arc<Mutex<TextRerank>>> {
        self.inner
            .get_or_try_init(|| async {
                let model = self.model.clone();
                let dir = self.cache_dir.clone();
                let code = self.code.clone();
                tracing::info!(model = %code, dir = %dir.display(), "loading local reranker model");
                tokio::task::spawn_blocking(move || {
                    std::fs::create_dir_all(&dir)
                        .map_err(|e| Error::Rerank(format!("creating models dir {}: {e}", dir.display())))?;
                    let opts = RerankInitOptions::new(model).with_cache_dir(dir).with_show_download_progress(false);
                    TextRerank::try_new(opts)
                        .map(|m| Arc::new(Mutex::new(m)))
                        .map_err(|e| fe_err(Error::Rerank, &format!("loading local reranker {code}"), e))
                })
                .await
                .map_err(|e| join_err(Error::Rerank, e))?
            })
            .await
            .cloned()
    }
}

#[async_trait]
impl Reranker for LocalReranker {
    async fn rerank(&self, query: &str, docs: &[String]) -> Result<Vec<f32>> {
        if docs.is_empty() {
            return Ok(Vec::new());
        }
        let model = self.get().await?;
        let query = query.to_string();
        let docs = docs.to_vec();
        let n = docs.len();
        let results = tokio::task::spawn_blocking(move || {
            let mut m = model.lock().unwrap_or_else(PoisonError::into_inner);
            let refs: Vec<&str> = docs.iter().map(String::as_str).collect();
            m.rerank(query.as_str(), refs, false, Some(32)).map_err(|e| fe_err(Error::Rerank, "local rerank failed", e))
        })
        .await
        .map_err(|e| join_err(Error::Rerank, e))??;
        let mut scores = vec![0.0f32; n];
        for r in results {
            if let Some(s) = scores.get_mut(r.index) {
                *s = sigmoid(r.score);
            }
        }
        Ok(scores)
    }

    fn name(&self) -> String {
        format!("local/{}", short_name(&self.code))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_models() {
        assert_eq!(resolve_embedding_model("BAAI/bge-small-en-v1.5").unwrap().0, EmbeddingModel::BGESmallENV15);
        assert_eq!(resolve_embedding_model("bge-base-en-v1.5").unwrap().0, EmbeddingModel::BGEBaseENV15);
        assert_eq!(
            resolve_embedding_model("nomic-ai/nomic-embed-text-v1.5").unwrap().0,
            EmbeddingModel::NomicEmbedTextV15
        );
        assert_eq!(
            resolve_embedding_model("sentence-transformers/all-MiniLM-L6-v2").unwrap().0,
            EmbeddingModel::AllMiniLML6V2
        );
        assert_eq!(
            resolve_embedding_model("intfloat/multilingual-e5-small").unwrap().0,
            EmbeddingModel::MultilingualE5Small
        );
        assert_eq!(resolve_embedding_model("BGESmallENV15Q").unwrap().0, EmbeddingModel::BGESmallENV15Q);
        assert_eq!(resolve_embedding_model("Xenova/bge-small-en-v1.5").unwrap().0, EmbeddingModel::BGESmallENV15);
        match resolve_embedding_model("nope/not-a-model") {
            Err(Error::Config(m)) => assert!(m.contains("BAAI/bge-small-en-v1.5")),
            other => panic!("unexpected: {:?}", other.map(|(_, c)| c)),
        }
        assert_eq!(
            resolve_reranker_model("jinaai/jina-reranker-v1-turbo-en").unwrap().0,
            RerankerModel::JINARerankerV1TurboEn
        );
        assert_eq!(resolve_reranker_model("BAAI/bge-reranker-base").unwrap().0, RerankerModel::BGERerankerBase);
        assert_eq!(resolve_reranker_model("BAAI/bge-reranker-v2-m3").unwrap().0, RerankerModel::BGERerankerV2M3);
        assert!(matches!(resolve_reranker_model("x/y"), Err(Error::Config(_))));
    }
}
