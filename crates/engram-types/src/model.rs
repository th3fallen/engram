//! Core persisted domain model.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

pub type Metadata = Map<String, Value>;

// ---------------------------------------------------------------------------
// Banks
// ---------------------------------------------------------------------------

/// Personality traits that shape `reflect` (1 = low, 5 = high).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Disposition {
    /// How strongly the bank doubts claims without corroborating evidence.
    pub skepticism: u8,
    /// How literally the bank interprets statements (vs. reading intent / subtext).
    pub literalism: u8,
    /// How much the bank weighs feelings and the user's perspective.
    pub empathy: u8,
}

impl Default for Disposition {
    fn default() -> Self {
        Self { skepticism: 3, literalism: 3, empathy: 3 }
    }
}

impl Disposition {
    pub fn clamped(self) -> Self {
        Self {
            skepticism: self.skepticism.clamp(1, 5),
            literalism: self.literalism.clamp(1, 5),
            empathy: self.empathy.clamp(1, 5),
        }
    }
}

/// An isolated memory space (one per agent / user / project).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bank {
    /// Caller-chosen slug, e.g. `"default"`, `"user-42"`. `[A-Za-z0-9_.:-]{1,128}`.
    pub id: String,
    pub name: String,
    /// Free-text mission / persona / background used as context in reflect.
    #[serde(default)]
    pub background: String,
    #[serde(default)]
    pub disposition: Disposition,
    #[serde(default)]
    pub metadata: Metadata,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Bank {
    pub fn new(id: impl Into<String>) -> Self {
        let id = id.into();
        let now = Utc::now();
        Self {
            name: id.clone(),
            id,
            background: String::new(),
            disposition: Disposition::default(),
            metadata: Metadata::new(),
            created_at: now,
            updated_at: now,
        }
    }

    pub fn valid_id(id: &str) -> bool {
        !id.is_empty()
            && id.len() <= 128
            && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | ':' | '-'))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BankStats {
    /// Count per memory kind (`world`, `experience`, `observation`, `opinion`).
    pub memories_by_kind: std::collections::BTreeMap<String, u64>,
    pub total_memories: u64,
    pub entities: u64,
    pub documents: u64,
    pub links: u64,
    pub mental_models: u64,
    /// World/experience memories not yet processed by consolidation.
    pub unconsolidated: u64,
}

// ---------------------------------------------------------------------------
// Memories
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryKind {
    /// Objective facts about the world / the user / other people.
    World,
    /// Things the agent itself did, said, or experienced.
    Experience,
    /// Consolidated, deduplicated belief synthesised from many facts (with evidence).
    Observation,
    /// Subjective judgement formed during reflect, with a confidence score.
    Opinion,
}

impl MemoryKind {
    pub const ALL: [MemoryKind; 4] =
        [MemoryKind::World, MemoryKind::Experience, MemoryKind::Observation, MemoryKind::Opinion];

    pub fn as_str(&self) -> &'static str {
        match self {
            MemoryKind::World => "world",
            MemoryKind::Experience => "experience",
            MemoryKind::Observation => "observation",
            MemoryKind::Opinion => "opinion",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "world" | "fact" | "world_fact" => Some(MemoryKind::World),
            "experience" | "agent" => Some(MemoryKind::Experience),
            "observation" => Some(MemoryKind::Observation),
            "opinion" => Some(MemoryKind::Opinion),
            _ => None,
        }
    }
}

impl std::fmt::Display for MemoryKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A quote from a source memory that supports an observation / opinion.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Evidence {
    pub memory_id: Uuid,
    pub quote: String,
}

/// One unit of memory.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Memory {
    pub id: Uuid,
    pub bank_id: String,
    pub kind: MemoryKind,
    /// Self-contained natural-language statement.
    pub text: String,
    /// Free-text context supplied at retain time (e.g. "slack #eng channel").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document_id: Option<String>,
    /// When the described event happened (start). `None` = timeless / unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurred_start: Option<DateTime<Utc>>,
    /// When the described event ended (same as start for instants).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurred_end: Option<DateTime<Utc>>,
    /// When the information was received (retain timestamp).
    pub mentioned_at: DateTime<Utc>,
    /// 0..1, for opinions (and optionally observations).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<f32>,
    /// Number of supporting facts (observations); 1 for plain facts.
    #[serde(default = "one")]
    pub proof_count: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<Evidence>,
    /// Canonical names of linked entities (filled by the store on read; ignored on write).
    #[serde(default)]
    pub entities: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub metadata: Metadata,
    /// Whether background consolidation has processed this memory.
    #[serde(default)]
    pub consolidated: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

fn one() -> u32 {
    1
}

impl Memory {
    /// Convenience constructor with sensible defaults.
    pub fn new(bank_id: impl Into<String>, kind: MemoryKind, text: impl Into<String>) -> Self {
        let now = Utc::now();
        Self {
            id: crate::new_id(),
            bank_id: bank_id.into(),
            kind,
            text: text.into(),
            context: None,
            user_id: None,
            agent_id: None,
            run_id: None,
            document_id: None,
            occurred_start: None,
            occurred_end: None,
            mentioned_at: now,
            confidence: None,
            proof_count: 1,
            evidence: Vec::new(),
            entities: Vec::new(),
            tags: Vec::new(),
            metadata: Metadata::new(),
            consolidated: matches!(kind, MemoryKind::Observation | MemoryKind::Opinion),
            created_at: now,
            updated_at: now,
        }
    }

    /// The time used for temporal reasoning: occurred_start, else mentioned_at.
    pub fn effective_time(&self) -> DateTime<Utc> {
        self.occurred_start.unwrap_or(self.mentioned_at)
    }
}

/// Memory plus everything the store needs to index it.
#[derive(Debug, Clone)]
pub struct NewMemory {
    pub memory: Memory,
    /// L2-normalised embedding of `memory.text`.
    pub embedding: Vec<f32>,
    /// Entities to link (must already exist via `Store::upsert_entity`).
    pub entity_ids: Vec<Uuid>,
}

/// Partial update. `None` = leave unchanged.
#[derive(Debug, Clone, Default)]
pub struct MemoryPatch {
    pub text: Option<String>,
    /// Must be provided whenever `text` changes.
    pub embedding: Option<Vec<f32>>,
    pub kind: Option<MemoryKind>,
    pub context: Option<Option<String>>,
    pub occurred_start: Option<Option<DateTime<Utc>>>,
    pub occurred_end: Option<Option<DateTime<Utc>>>,
    /// When the information was (last) stated; consolidation moves it forward when newer facts
    /// update an observation, so "latest wins" reasoning sees the update's date.
    pub mentioned_at: Option<DateTime<Utc>>,
    pub confidence: Option<Option<f32>>,
    pub proof_count: Option<u32>,
    pub evidence: Option<Vec<Evidence>>,
    pub tags: Option<Vec<String>>,
    pub metadata: Option<Metadata>,
    pub consolidated: Option<bool>,
    /// Replace entity links.
    pub entity_ids: Option<Vec<Uuid>>,
}

/// mem0-style audit trail entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum HistoryAction {
    Add,
    Update,
    Delete,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoryEvent {
    pub id: Uuid,
    pub bank_id: String,
    pub memory_id: Uuid,
    pub action: HistoryAction,
    #[serde(default)]
    pub old_text: Option<String>,
    #[serde(default)]
    pub new_text: Option<String>,
    /// Who/what caused the change: "retain", "consolidation", "api", "reflect", ...
    #[serde(default)]
    pub actor: Option<String>,
    pub created_at: DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// Entities & graph
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entity {
    pub id: Uuid,
    pub bank_id: String,
    /// Canonical display name (original language/script preserved).
    pub name: String,
    /// person | organization | place | product | event | concept | other
    pub entity_type: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    pub mention_count: u32,
    pub first_seen: DateTime<Utc>,
    pub last_seen: DateTime<Utc>,
    #[serde(default)]
    pub metadata: Metadata,
}

impl Entity {
    pub fn new(bank_id: impl Into<String>, name: impl Into<String>, entity_type: impl Into<String>) -> Self {
        let now = Utc::now();
        Self {
            id: crate::new_id(),
            bank_id: bank_id.into(),
            name: name.into(),
            entity_type: entity_type.into(),
            aliases: Vec::new(),
            mention_count: 0,
            first_seen: now,
            last_seen: now,
            metadata: Metadata::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    /// Close in time / adjacent in the same source.
    Temporal,
    /// High embedding similarity.
    Semantic,
    /// `src` caused / led to `dst`.
    Causal,
    /// Share one or more entities (usually derived, but may be stored explicitly).
    Entity,
    /// Observation/opinion `src` is supported by fact `dst`.
    Evidence,
}

impl LinkKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            LinkKind::Temporal => "temporal",
            LinkKind::Semantic => "semantic",
            LinkKind::Causal => "causal",
            LinkKind::Entity => "entity",
            LinkKind::Evidence => "evidence",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "temporal" => Some(LinkKind::Temporal),
            "semantic" => Some(LinkKind::Semantic),
            "causal" => Some(LinkKind::Causal),
            "entity" => Some(LinkKind::Entity),
            "evidence" => Some(LinkKind::Evidence),
            _ => None,
        }
    }
}

/// Directed weighted edge between two memories of the same bank.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryLink {
    pub src: Uuid,
    pub dst: Uuid,
    pub kind: LinkKind,
    /// 0..1
    pub weight: f32,
}

// ---------------------------------------------------------------------------
// Documents (raw retained sources)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub id: String,
    pub bank_id: String,
    /// Raw (post-redaction) content as retained.
    pub content: String,
    #[serde(default)]
    pub context: Option<String>,
    #[serde(default)]
    pub metadata: Metadata,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// Mental models ("pages"): standing answers kept fresh in the background
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MentalModel {
    pub id: Uuid,
    pub bank_id: String,
    pub name: String,
    /// The standing question this model answers, e.g. "What are the user's food preferences?"
    pub question: String,
    /// Current synthesised answer (markdown).
    #[serde(default)]
    pub content: String,
    /// Memories the current content was derived from.
    #[serde(default)]
    pub source_ids: Vec<Uuid>,
    /// Refresh automatically in the background when new memories arrive.
    pub auto_refresh: bool,
    /// New memories arrived since the last refresh.
    pub stale: bool,
    /// Optional scope restriction applied when gathering memories.
    #[serde(default)]
    pub filter: MemoryFilter,
    #[serde(default)]
    pub last_refreshed_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// Filters & paging
// ---------------------------------------------------------------------------

/// Conjunctive filter over memories. Every `Some` field must match.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MemoryFilter {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kinds: Option<Vec<MemoryKind>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document_id: Option<String>,
    /// Matches if the memory has ANY of these tags.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    /// Top-level metadata equality (`metadata[k] == v` for every pair).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Metadata>,
    /// Memory's time span [occurred_start|mentioned_at, occurred_end|occurred_start|mentioned_at]
    /// must overlap [time_start, time_end] (either bound optional).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_start: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_end: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consolidated: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ids: Option<Vec<Uuid>>,
}

impl MemoryFilter {
    pub fn kinds(kinds: &[MemoryKind]) -> Self {
        Self { kinds: Some(kinds.to_vec()), ..Default::default() }
    }

    /// True when no field is set.
    pub fn is_empty(&self) -> bool {
        *self == MemoryFilter::default()
    }

    /// Pure in-memory evaluation (reference semantics for store implementations).
    pub fn matches(&self, m: &Memory) -> bool {
        if let Some(k) = &self.kinds
            && !k.contains(&m.kind) {
                return false;
            }
        fn eq(f: &Option<String>, v: &Option<String>) -> bool {
            f.as_ref().is_none_or(|f| v.as_deref() == Some(f.as_str()))
        }
        if !eq(&self.user_id, &m.user_id)
            || !eq(&self.agent_id, &m.agent_id)
            || !eq(&self.run_id, &m.run_id)
            || !eq(&self.document_id, &m.document_id)
        {
            return false;
        }
        if let Some(tags) = &self.tags
            && !tags.is_empty() && !tags.iter().any(|t| m.tags.contains(t)) {
                return false;
            }
        if let Some(md) = &self.metadata
            && !md.iter().all(|(k, v)| m.metadata.get(k) == Some(v)) {
                return false;
            }
        if self.time_start.is_some() || self.time_end.is_some() {
            let start = m.occurred_start.unwrap_or(m.mentioned_at);
            let end = m.occurred_end.or(m.occurred_start).unwrap_or(m.mentioned_at);
            if let Some(ts) = self.time_start
                && end < ts {
                    return false;
                }
            if let Some(te) = self.time_end
                && start > te {
                    return false;
                }
        }
        if let Some(c) = self.consolidated
            && m.consolidated != c {
                return false;
            }
        if let Some(ids) = &self.ids
            && !ids.contains(&m.id) {
                return false;
            }
        true
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Page {
    pub limit: usize,
    pub offset: usize,
}

impl Default for Page {
    fn default() -> Self {
        Self { limit: 100, offset: 0 }
    }
}

impl Page {
    pub fn new(limit: usize, offset: usize) -> Self {
        Self { limit, offset }
    }
    pub fn all() -> Self {
        Self { limit: usize::MAX / 2, offset: 0 }
    }
}

/// Search result from a store index. Higher score = better.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ScoredId {
    pub id: Uuid,
    pub score: f32,
}
