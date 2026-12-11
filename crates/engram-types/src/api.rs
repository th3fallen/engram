//! Request / response shapes for the engine and the REST API.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::model::*;

// ---------------------------------------------------------------------------
// Chat messages (shared by LLM providers and mem0-style `messages` input)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
    /// Accepted on input (e.g. tool output in a transcript); providers map it to `user`.
    Tool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: Role,
    pub content: String,
    /// Optional speaker name (e.g. "Alice") used when formatting transcripts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Optional per-message timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<DateTime<Utc>>,
}

impl ChatMessage {
    pub fn system(c: impl Into<String>) -> Self {
        Self { role: Role::System, content: c.into(), name: None, timestamp: None }
    }
    pub fn user(c: impl Into<String>) -> Self {
        Self { role: Role::User, content: c.into(), name: None, timestamp: None }
    }
    pub fn assistant(c: impl Into<String>) -> Self {
        Self { role: Role::Assistant, content: c.into(), name: None, timestamp: None }
    }
}

// ---------------------------------------------------------------------------
// Banks
// ---------------------------------------------------------------------------

/// Create-or-update body for a bank. Missing fields keep current values (or defaults on create).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BankUpsert {
    /// Required on `POST /v1/banks`; ignored when the id comes from the path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disposition: Option<Disposition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Metadata>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BankWithStats {
    pub bank: Bank,
    pub stats: BankStats,
}

// ---------------------------------------------------------------------------
// Retain
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RedactionMode {
    /// Store as-is.
    Off,
    /// Replace matches with `[REDACTED:<kind>]` and continue.
    #[default]
    Redact,
    /// Refuse the whole retain with `Error::Blocked`.
    Block,
}

/// Input to `retain`. Provide `content` (free text) or `messages` (a chat transcript), or both.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RetainRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub messages: Option<Vec<ChatMessage>>,
    /// Where/why this content came from; stored on every derived memory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    /// When the content was produced (defaults to now). Anchors relative dates ("yesterday").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<DateTime<Utc>>,
    /// Stable source id. Re-retaining the same document id replaces its previous memories.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    #[serde(default)]
    pub metadata: Metadata,
    #[serde(default)]
    pub tags: Vec<String>,
    /// `true` (default): LLM extracts facts. `false`: store the content verbatim as one memory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub infer: Option<bool>,
    /// Kind used when `infer == false` (default `world`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<MemoryKind>,
    /// Override the configured memory-defense mode for this call.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redaction: Option<RedactionMode>,
}

/// What happened to a memory as a result of a write.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MemoryEvent {
    #[serde(rename = "ADD")]
    Add,
    #[serde(rename = "UPDATE")]
    Update,
    #[serde(rename = "DELETE")]
    Delete,
    /// Duplicate of an existing memory; nothing stored.
    #[serde(rename = "NONE")]
    Noop,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RetainedMemory {
    pub id: Uuid,
    pub text: String,
    pub kind: MemoryKind,
    pub event: MemoryEvent,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_text: Option<String>,
    #[serde(default)]
    pub entities: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurred_start: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurred_end: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RedactionHit {
    /// Pattern name, e.g. `aws_access_key`, `email`.
    pub kind: String,
    pub count: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RetainResponse {
    pub bank_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document_id: Option<String>,
    pub memories: Vec<RetainedMemory>,
    /// Canonical names of entities touched.
    pub entities: Vec<String>,
    #[serde(default)]
    pub redactions: Vec<RedactionHit>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RetainBatchRequest {
    pub items: Vec<RetainRequest>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RetainBatchResponse {
    pub results: Vec<RetainResponse>,
}

// ---------------------------------------------------------------------------
// Recall
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Strategy {
    /// Embedding similarity.
    Semantic,
    /// BM25 full-text.
    Keyword,
    /// Entity + link graph traversal (spreading activation).
    Graph,
    /// Time-range constrained retrieval (range parsed from the query).
    Temporal,
}

impl Strategy {
    pub const ALL: [Strategy; 4] = [Strategy::Semantic, Strategy::Keyword, Strategy::Graph, Strategy::Temporal];
}

/// Effort level: controls candidate pool sizes and graph depth.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Budget {
    Low,
    #[default]
    Mid,
    High,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RecallRequest {
    pub query: String,
    /// Max results after fusion/rerank (default from config, 20).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_k: Option<usize>,
    /// Token budget for returned memory texts (default from config, 4096).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<usize>,
    /// Shorthand for `filter.kinds`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kinds: Option<Vec<MemoryKind>>,
    #[serde(default)]
    pub filter: MemoryFilter,
    /// Subset of strategies to run (default: all four).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strategies: Option<Vec<Strategy>>,
    /// Apply the cross-encoder reranker (default true when one is configured).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rerank: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget: Option<Budget>,
    /// "Now" for resolving relative time expressions in the query (default: now).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_time: Option<DateTime<Utc>>,
    /// Include entity records for entities appearing in the results.
    #[serde(default)]
    pub include_entities: bool,
    /// Include per-stage diagnostics in `trace`.
    #[serde(default)]
    pub trace: bool,
}

impl RecallRequest {
    pub fn new(query: impl Into<String>) -> Self {
        Self { query: query.into(), ..Default::default() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StrategyHit {
    pub strategy: Strategy,
    /// 1-based rank within that strategy's list.
    pub rank: usize,
    /// Raw strategy score.
    pub score: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecallHit {
    pub memory: Memory,
    /// Final score (reranker score if reranked, else fused RRF score). Higher = better.
    pub score: f32,
    /// Which strategies found it.
    pub sources: Vec<StrategyHit>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TimeRange {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<DateTime<Utc>>,
    /// The query fragment that produced the range, e.g. "last week".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expression: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RecallResponse {
    pub results: Vec<RecallHit>,
    #[serde(default)]
    pub entities: Vec<Entity>,
    /// Time range detected in the query, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_range: Option<TimeRange>,
    /// Estimated tokens of all returned memory texts.
    pub total_tokens: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trace: Option<Value>,
}

// ---------------------------------------------------------------------------
// Reflect
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReflectRequest {
    pub query: String,
    /// Extra situational context for this question (not stored).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    #[serde(default)]
    pub filter: MemoryFilter,
    /// Token budget for memories placed in the prompt (default 6000).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<usize>,
    /// Max agentic search rounds (default 3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_iterations: Option<usize>,
    /// Persist opinions formed while answering (default true).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub save_opinions: Option<bool>,
    /// If set, the answer must also be returned as JSON matching this schema in `structured`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_schema: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget: Option<Budget>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_time: Option<DateTime<Utc>>,
}

impl ReflectRequest {
    pub fn new(query: impl Into<String>) -> Self {
        Self { query: query.into(), ..Default::default() }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReflectResponse {
    pub answer: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structured: Option<Value>,
    /// Memories the answer was based on.
    pub sources: Vec<Memory>,
    /// Opinions formed (and saved if `save_opinions`).
    #[serde(default)]
    pub opinions: Vec<Memory>,
    /// Mental models consulted.
    #[serde(default)]
    pub mental_models: Vec<Uuid>,
    /// Search queries issued during the agentic loop.
    #[serde(default)]
    pub queries: Vec<String>,
}

// ---------------------------------------------------------------------------
// Memory CRUD / mental models / maintenance
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MemoryUpdate {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Metadata>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurred_start: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurred_end: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MemoryList {
    pub memories: Vec<Memory>,
    pub total: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EntityDetail {
    pub entity: Entity,
    pub memories: Vec<Memory>,
    pub related: Vec<RelatedEntity>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RelatedEntity {
    pub entity: Entity,
    /// Number of memories mentioning both.
    pub count: u32,
}

/// Entity co-occurrence graph for visualisation.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EntityGraph {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphNode {
    pub id: Uuid,
    pub label: String,
    pub entity_type: String,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphEdge {
    pub source: Uuid,
    pub target: Uuid,
    pub weight: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocumentDetail {
    pub document: Document,
    pub memories: Vec<Memory>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MentalModelCreate {
    pub name: String,
    pub question: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_refresh: Option<bool>,
    #[serde(default)]
    pub filter: MemoryFilter,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ConsolidationReport {
    pub bank_id: String,
    /// Source memories processed.
    pub processed: usize,
    /// New observations created.
    pub created: usize,
    /// Existing observations refined.
    pub updated: usize,
    /// Facts that did not change any observation.
    pub unchanged: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BackgroundReport {
    pub consolidation: Vec<ConsolidationReport>,
    /// Mental models refreshed.
    pub refreshed_models: Vec<Uuid>,
}
