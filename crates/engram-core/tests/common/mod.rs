//! Shared test fixtures: in-memory store, mock LLM routed by `TASK:` tag, helpers.
#![allow(dead_code)]

use std::sync::Arc;

use chrono::TimeZone;
use engram_core::{Engine, EngineDeps};
use engram_store::SqliteStore;
use engram_types::testing::{HashEmbedder, MockLlm, OverlapReranker};
use engram_types::*;

/// First line of the system prompt, e.g. "TASK: extract_facts".
pub fn task(req: &LlmRequest) -> String {
    req.system.as_deref().unwrap_or("").lines().next().unwrap_or("").trim().to_string()
}

/// Concatenated user messages.
pub fn user_text(req: &LlmRequest) -> String {
    req.messages
        .iter()
        .filter(|m| m.role == Role::User)
        .map(|m| m.content.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

pub type Rule = Box<dyn Fn(&LlmRequest) -> Option<String> + Send + Sync>;

/// A rule answering requests whose task matches and whose user text contains `needle`.
pub fn rule(task_tag: &str, needle: &str, response: impl Into<String>) -> Rule {
    let t = format!("TASK: {task_tag}");
    let needle = needle.to_string();
    let response = response.into();
    Box::new(move |req| (task(req) == t && user_text(req).contains(&needle)).then(|| response.clone()))
}

/// MockLlm trying `rules` in order (fallback `{}`).
pub fn mock(rules: Vec<Rule>) -> Arc<MockLlm> {
    Arc::new(MockLlm::with_handler(move |req| rules.iter().find_map(|r| r(req))))
}

pub fn test_config() -> Config {
    let mut c = Config::default();
    c.mental_models.min_refresh_interval_secs = 0;
    c
}

pub fn engine(llm: Arc<dyn Llm>) -> Arc<Engine> {
    engine_with(llm, test_config(), false)
}

pub fn engine_with(llm: Arc<dyn Llm>, config: Config, rerank: bool) -> Arc<Engine> {
    let store = SqliteStore::in_memory().expect("in-memory store");
    let deps = EngineDeps {
        store: Arc::new(store),
        llm,
        embedder: Arc::new(HashEmbedder::default()),
        reranker: if rerank { Some(Arc::new(OverlapReranker) as Arc<dyn Reranker>) } else { None },
    };
    Arc::new(Engine::new(deps, config))
}

pub fn ts(y: i32, m: u32, d: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(y, m, d, 10, 0, 0).unwrap()
}

pub fn content(text: &str) -> RetainRequest {
    RetainRequest { content: Some(text.to_string()), ..Default::default() }
}

/// Facts JSON as an extraction LLM would return it.
pub fn facts_json(facts: &[serde_json::Value]) -> String {
    serde_json::json!({ "facts": facts }).to_string()
}

pub fn fact(text: &str, kind: &str, start: Option<&str>, entities: &[(&str, &str)], causes: &[usize]) -> serde_json::Value {
    serde_json::json!({
        "text": text,
        "kind": kind,
        "occurred_start": start,
        "occurred_end": null,
        "entities": entities.iter().map(|(n, t)| serde_json::json!({"name": n, "type": t})).collect::<Vec<_>>(),
        "causes": causes,
    })
}

/// Options for inserting a memory directly into the store (bypassing extraction).
#[derive(Default, Clone)]
pub struct Seed<'a> {
    pub kind: Option<MemoryKind>,
    pub occurred: Option<DateTime<Utc>>,
    pub entities: &'a [(&'a str, &'a str)],
    pub user_id: Option<&'a str>,
    pub consolidated: Option<bool>,
}

/// Insert a memory directly (creating entities as needed). Returns its id.
pub async fn seed(engine: &Engine, bank: &str, text: &str, opts: Seed<'_>) -> Uuid {
    engine.ensure_bank(bank).await.unwrap();
    let store = &engine.deps.store;
    let emb = HashEmbedder::default().embed_text(text);
    let mut ids = Vec::new();
    for (name, ty) in opts.entities {
        let e = match store.find_entity(bank, name).await.unwrap() {
            Some(e) => e,
            None => {
                let e = Entity::new(bank, *name, *ty);
                let ne = HashEmbedder::default().embed_text(name);
                store.upsert_entity(&e, Some(&ne)).await.unwrap();
                e
            }
        };
        ids.push(e.id);
    }
    let mut m = Memory::new(bank, opts.kind.unwrap_or(MemoryKind::World), text);
    m.occurred_start = opts.occurred;
    m.occurred_end = opts.occurred;
    m.user_id = opts.user_id.map(String::from);
    if let Some(c) = opts.consolidated {
        m.consolidated = c;
    }
    let id = m.id;
    store.insert_memories(&[NewMemory { memory: m, embedding: emb, entity_ids: ids }]).await.unwrap();
    id
}

pub async fn neighbors(engine: &Engine, bank: &str, id: Uuid) -> Vec<MemoryLink> {
    engine.deps.store.neighbors(bank, &[id], 100).await.unwrap()
}
