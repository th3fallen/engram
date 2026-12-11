//! Pluggable backends: storage, LLM, embeddings, reranking.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::api::ChatMessage;
use crate::error::Result;
use crate::model::*;

// ---------------------------------------------------------------------------
// LLM
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LlmRequest {
    pub system: Option<String>,
    pub messages: Vec<ChatMessage>,
    pub temperature: Option<f32>,
    pub max_tokens: Option<u32>,
    /// Ask the provider for a JSON object response (json mode / structured output).
    pub json: bool,
    /// Optional JSON schema for structured output (providers that support it should enforce it;
    /// others fall back to plain json mode). Implies `json`.
    pub json_schema: Option<Value>,
}

impl LlmRequest {
    pub fn new(system: impl Into<String>, user: impl Into<String>) -> Self {
        Self {
            system: Some(system.into()),
            messages: vec![ChatMessage::user(user)],
            ..Default::default()
        }
    }
    pub fn json(mut self) -> Self {
        self.json = true;
        self
    }
    pub fn with_schema(mut self, schema: Value) -> Self {
        self.json = true;
        self.json_schema = Some(schema);
        self
    }
    pub fn temperature(mut self, t: f32) -> Self {
        self.temperature = Some(t);
        self
    }
    pub fn max_tokens(mut self, n: u32) -> Self {
        self.max_tokens = Some(n);
        self
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LlmResponse {
    /// Assistant text. Providers must strip reasoning blocks (e.g. `<think>…</think>`).
    pub text: String,
    pub input_tokens: Option<u32>,
    pub output_tokens: Option<u32>,
}

#[async_trait]
pub trait Llm: Send + Sync {
    async fn complete(&self, req: &LlmRequest) -> Result<LlmResponse>;
    /// e.g. "ollama/qwen3:8b"
    fn name(&self) -> String;
}

// ---------------------------------------------------------------------------
// Embeddings & reranking
// ---------------------------------------------------------------------------

#[async_trait]
pub trait Embedder: Send + Sync {
    /// Returns one L2-normalised vector per input, all of the same dimension.
    async fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>>;
    /// e.g. "local/bge-small-en-v1.5"
    fn name(&self) -> String;
}

#[async_trait]
pub trait Reranker: Send + Sync {
    /// Relevance score per document (same order as `docs`), higher = more relevant.
    /// Scores should be in 0..1 (apply a sigmoid to raw logits).
    async fn rerank(&self, query: &str, docs: &[String]) -> Result<Vec<f32>>;
    fn name(&self) -> String;
}

/// Embed a single text.
pub async fn embed_one(e: &dyn Embedder, text: &str) -> Result<Vec<f32>> {
    let mut v = e.embed(&[text.to_string()]).await?;
    v.pop().ok_or_else(|| crate::Error::Embedding("embedder returned no vectors".into()))
}

/// L2-normalise in place (no-op for zero vectors).
pub fn normalize(v: &mut [f32]) {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if n > 0.0 {
        v.iter_mut().for_each(|x| *x /= n);
    }
}

/// Cosine similarity of two (normalised) vectors; 0 on dimension mismatch.
pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

// ---------------------------------------------------------------------------
// Storage
// ---------------------------------------------------------------------------

/// Persistence + indexing. All methods are scoped to a bank; implementations must never
/// return data from another bank. Deleting a bank cascades to everything in it.
#[async_trait]
pub trait Store: Send + Sync {
    // -- key/value metadata (e.g. embedding model + dimension) --
    async fn get_meta(&self, key: &str) -> Result<Option<String>>;
    async fn set_meta(&self, key: &str, value: &str) -> Result<()>;

    // -- banks --
    async fn upsert_bank(&self, bank: &Bank) -> Result<()>;
    async fn get_bank(&self, id: &str) -> Result<Option<Bank>>;
    async fn list_banks(&self) -> Result<Vec<Bank>>;
    /// Cascades to memories, entities, links, documents, history, mental models.
    async fn delete_bank(&self, id: &str) -> Result<bool>;
    async fn bank_stats(&self, id: &str) -> Result<BankStats>;

    // -- documents --
    async fn upsert_document(&self, doc: &Document) -> Result<()>;
    async fn get_document(&self, bank: &str, id: &str) -> Result<Option<Document>>;
    async fn list_documents(&self, bank: &str, page: Page) -> Result<Vec<Document>>;
    /// Deletes the document AND all memories with that `document_id`. Returns false if absent.
    async fn delete_document(&self, bank: &str, id: &str) -> Result<bool>;

    // -- memories --
    /// Insert memories with their embeddings and entity links (atomic).
    /// Increments `mention_count` / updates `last_seen` of linked entities.
    async fn insert_memories(&self, items: &[NewMemory]) -> Result<()>;
    async fn get_memory(&self, bank: &str, id: Uuid) -> Result<Option<Memory>>;
    /// Returns found memories in the same order as `ids` (missing ids skipped).
    async fn get_memories(&self, bank: &str, ids: &[Uuid]) -> Result<Vec<Memory>>;
    /// Apply a patch; bumps `updated_at`; returns the updated memory. NotFound if absent.
    async fn update_memory(&self, bank: &str, id: Uuid, patch: &MemoryPatch) -> Result<Memory>;
    /// Deletes memory, its embedding, entity links and memory links.
    async fn delete_memory(&self, bank: &str, id: Uuid) -> Result<bool>;
    async fn delete_memories(&self, bank: &str, filter: &MemoryFilter) -> Result<u64>;
    /// Newest first (by `mentioned_at`, then `created_at`).
    async fn list_memories(&self, bank: &str, filter: &MemoryFilter, page: Page) -> Result<Vec<Memory>>;
    async fn count_memories(&self, bank: &str, filter: &MemoryFilter) -> Result<u64>;
    async fn get_embedding(&self, bank: &str, id: Uuid) -> Result<Option<Vec<f32>>>;

    // -- search indexes (all honour `filter`; scores: higher = better) --
    /// Cosine similarity, top `k`.
    async fn vector_search(&self, bank: &str, query: &[f32], filter: &MemoryFilter, k: usize) -> Result<Vec<ScoredId>>;
    /// BM25 full-text search (query is free text; implementation must escape it safely).
    async fn keyword_search(&self, bank: &str, query: &str, filter: &MemoryFilter, k: usize) -> Result<Vec<ScoredId>>;

    // -- entities --
    /// Insert or replace by `id`. `embedding` (of the name) replaces the stored one when Some.
    async fn upsert_entity(&self, entity: &Entity, embedding: Option<&[f32]>) -> Result<()>;
    async fn get_entity(&self, bank: &str, id: Uuid) -> Result<Option<Entity>>;
    /// Case-insensitive exact match against name or any alias.
    async fn find_entity(&self, bank: &str, name: &str) -> Result<Option<Entity>>;
    async fn search_entities(&self, bank: &str, query: &[f32], k: usize) -> Result<Vec<(Entity, f32)>>;
    /// Optional case-insensitive substring `query` on name/aliases. Ordered by mention_count desc.
    async fn list_entities(&self, bank: &str, query: Option<&str>, page: Page) -> Result<Vec<Entity>>;
    /// Memories linked to any of `entity_ids`; score = number of those entities linked. Top `k`.
    async fn memories_for_entities(&self, bank: &str, entity_ids: &[Uuid], filter: &MemoryFilter, k: usize) -> Result<Vec<ScoredId>>;
    /// Entities co-occurring with `entity_id` in memories, with co-occurrence counts, top `k`.
    async fn related_entities(&self, bank: &str, entity_id: Uuid, k: usize) -> Result<Vec<(Entity, u32)>>;
    /// Top `limit` entities by mention count plus co-occurrence edges among them.
    async fn entity_graph(&self, bank: &str, limit: usize) -> Result<crate::api::EntityGraph>;

    // -- memory links --
    async fn add_links(&self, bank: &str, links: &[MemoryLink]) -> Result<()>;
    /// Links touching any of `ids` (either direction), highest weight first, up to `k`.
    async fn neighbors(&self, bank: &str, ids: &[Uuid], k: usize) -> Result<Vec<MemoryLink>>;

    // -- history --
    async fn add_history(&self, event: &HistoryEvent) -> Result<()>;
    /// Oldest first.
    async fn history(&self, bank: &str, memory_id: Uuid) -> Result<Vec<HistoryEvent>>;

    // -- mental models --
    async fn upsert_mental_model(&self, model: &MentalModel) -> Result<()>;
    async fn get_mental_model(&self, bank: &str, id: Uuid) -> Result<Option<MentalModel>>;
    async fn list_mental_models(&self, bank: &str) -> Result<Vec<MentalModel>>;
    async fn delete_mental_model(&self, bank: &str, id: Uuid) -> Result<bool>;
    /// Set `stale = true` on every auto-refresh mental model of the bank.
    async fn mark_mental_models_stale(&self, bank: &str) -> Result<()>;
}
