//! mem0-compatible routes (`/memories`, `/search`, `/reset`).

use axum::Json;
use axum::extract::State;
use md5::{Digest, Md5};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use engram_types::*;

use crate::AppState;
use crate::error::{ApiError, ApiJson, ApiPath, ApiQuery, ApiResult, parse_uuid};
use crate::routes::parse_usize;

/// Stable hex digest of a memory text (md5, like mem0).
pub fn text_hash(text: &str) -> String {
    let digest = Md5::digest(text.as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn bank_or_default(s: &AppState, bank: &Option<String>) -> ApiResult<String> {
    let bank = bank
        .as_ref()
        .map(|b| b.trim().to_string())
        .filter(|b| !b.is_empty())
        .unwrap_or_else(|| s.config.server.default_bank.clone());
    if !Bank::valid_id(&bank) {
        return Err(ApiError::invalid(format!("invalid bank id '{bank}'")));
    }
    Ok(bank)
}

async fn bank_exists(s: &AppState, bank: &str) -> ApiResult<bool> {
    Ok(s.engine.deps.store.get_bank(bank).await?.is_some())
}

/// mem0's memory shape.
pub fn mem0_memory(m: &Memory, score: Option<f32>) -> Value {
    let mut o = Map::new();
    o.insert("id".into(), json!(m.id));
    o.insert("memory".into(), json!(m.text));
    o.insert("hash".into(), json!(text_hash(&m.text)));
    o.insert("metadata".into(), Value::Object(m.metadata.clone()));
    if let Some(v) = &m.user_id {
        o.insert("user_id".into(), json!(v));
    }
    if let Some(v) = &m.agent_id {
        o.insert("agent_id".into(), json!(v));
    }
    if let Some(v) = &m.run_id {
        o.insert("run_id".into(), json!(v));
    }
    o.insert("created_at".into(), json!(m.created_at));
    o.insert("updated_at".into(), json!(m.updated_at));
    if let Some(score) = score {
        o.insert("score".into(), json!(score));
    }
    Value::Object(o)
}

fn non_empty(s: &Option<String>) -> Option<String> {
    s.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

// ------------------------------------------------------------------- add

/// `messages` may be a list of chat messages or a plain string.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum Mem0Messages {
    Text(String),
    List(Vec<ChatMessage>),
}

#[derive(Debug, Deserialize)]
pub struct Mem0Add {
    #[serde(default)]
    pub messages: Option<Mem0Messages>,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub user_id: Option<String>,
    #[serde(default)]
    pub agent_id: Option<String>,
    #[serde(default)]
    pub run_id: Option<String>,
    #[serde(default)]
    pub metadata: Option<Metadata>,
    #[serde(default)]
    pub infer: Option<bool>,
    #[serde(default)]
    pub bank_id: Option<String>,
}

pub async fn add(State(s): State<AppState>, ApiJson(body): ApiJson<Mem0Add>) -> ApiResult<Json<Value>> {
    let bank = bank_or_default(&s, &body.bank_id)?;
    let (mut content, messages) = match body.messages {
        Some(Mem0Messages::Text(t)) => (Some(t), None),
        Some(Mem0Messages::List(l)) => (None, Some(l).filter(|l| !l.is_empty())),
        None => (None, None),
    };
    if let Some(c) = non_empty(&body.content) {
        content = Some(match content {
            Some(prev) => format!("{prev}\n{c}"),
            None => c,
        });
    }
    if content.as_deref().is_none_or(|c| c.trim().is_empty()) && messages.is_none() {
        return Err(ApiError::invalid("`messages` (or `content`) is required"));
    }
    let req = RetainRequest {
        content,
        messages,
        user_id: non_empty(&body.user_id),
        agent_id: non_empty(&body.agent_id),
        run_id: non_empty(&body.run_id),
        metadata: body.metadata.unwrap_or_default(),
        infer: body.infer,
        ..Default::default()
    };
    let resp = crate::retain_send(s.engine.clone(), bank, req).await?;
    let results: Vec<Value> = resp
        .memories
        .iter()
        .map(|m| {
            let mut v = json!({ "id": m.id, "memory": m.text, "event": m.event });
            if let Some(prev) = &m.previous_text {
                v["previous_memory"] = json!(prev);
            }
            v
        })
        .collect();
    Ok(Json(json!({ "results": results })))
}

// ------------------------------------------------------------- get / list

#[derive(Debug, Default, Deserialize)]
pub struct Mem0Query {
    pub user_id: Option<String>,
    pub agent_id: Option<String>,
    pub run_id: Option<String>,
    pub limit: Option<String>,
    pub bank_id: Option<String>,
}

impl Mem0Query {
    fn filter(&self) -> MemoryFilter {
        MemoryFilter {
            user_id: non_empty(&self.user_id),
            agent_id: non_empty(&self.agent_id),
            run_id: non_empty(&self.run_id),
            ..Default::default()
        }
    }
}

pub async fn get_all(State(s): State<AppState>, ApiQuery(q): ApiQuery<Mem0Query>) -> ApiResult<Json<Value>> {
    let bank = bank_or_default(&s, &q.bank_id)?;
    if !bank_exists(&s, &bank).await? {
        return Ok(Json(json!({ "results": [] })));
    }
    let limit = parse_usize(&q.limit, "limit")?.unwrap_or(100).clamp(1, 10_000);
    let list = s.engine.list_memories(&bank, q.filter(), None, Page::new(limit, 0)).await?;
    let results: Vec<Value> = list.memories.iter().map(|m| mem0_memory(m, None)).collect();
    Ok(Json(json!({ "results": results })))
}

#[derive(Debug, Default, Deserialize)]
pub struct BankQuery {
    pub bank_id: Option<String>,
}

pub async fn get_one(
    State(s): State<AppState>,
    ApiPath(id): ApiPath<String>,
    ApiQuery(q): ApiQuery<BankQuery>,
) -> ApiResult<Json<Value>> {
    let bank = bank_or_default(&s, &q.bank_id)?;
    let id = parse_uuid(&id, "memory")?;
    let m = s.engine.get_memory(&bank, id).await?;
    Ok(Json(mem0_memory(&m, None)))
}

// ------------------------------------------------------------------ update

#[derive(Debug, Deserialize)]
pub struct Mem0Update {
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub data: Option<String>,
    #[serde(default)]
    pub memory: Option<String>,
    #[serde(default)]
    pub metadata: Option<Metadata>,
    #[serde(default)]
    pub bank_id: Option<String>,
}

pub async fn update(
    State(s): State<AppState>,
    ApiPath(id): ApiPath<String>,
    ApiQuery(q): ApiQuery<BankQuery>,
    ApiJson(body): ApiJson<Mem0Update>,
) -> ApiResult<Json<Value>> {
    let bank = bank_or_default(&s, &body.bank_id.clone().or(q.bank_id))?;
    let id = parse_uuid(&id, "memory")?;
    let text = non_empty(&body.text).or_else(|| non_empty(&body.data)).or_else(|| non_empty(&body.memory));
    if text.is_none() && body.metadata.is_none() {
        return Err(ApiError::invalid("`text` (or `data` / `memory`) is required"));
    }
    let upd = MemoryUpdate { text, metadata: body.metadata, ..Default::default() };
    s.engine.update_memory(&bank, id, upd).await?;
    Ok(Json(json!({ "message": "Memory updated successfully!" })))
}

// ------------------------------------------------------------------ delete

pub async fn delete_one(
    State(s): State<AppState>,
    ApiPath(id): ApiPath<String>,
    ApiQuery(q): ApiQuery<BankQuery>,
) -> ApiResult<Json<Value>> {
    let bank = bank_or_default(&s, &q.bank_id)?;
    let id = parse_uuid(&id, "memory")?;
    if !s.engine.delete_memory(&bank, id).await? {
        return Err(ApiError::not_found(format!("memory {id} not found")));
    }
    Ok(Json(json!({ "message": "Memory deleted successfully" })))
}

pub async fn delete_all(State(s): State<AppState>, ApiQuery(q): ApiQuery<Mem0Query>) -> ApiResult<Json<Value>> {
    let bank = bank_or_default(&s, &q.bank_id)?;
    let filter = q.filter();
    if filter.is_empty() {
        return Err(ApiError::invalid("at least one of user_id, agent_id, run_id is required"));
    }
    if bank_exists(&s, &bank).await? {
        s.engine.delete_memories(&bank, filter, false).await?;
    }
    Ok(Json(json!({ "message": "All relevant memories deleted" })))
}

// ----------------------------------------------------------------- history

pub async fn history(
    State(s): State<AppState>,
    ApiPath(id): ApiPath<String>,
    ApiQuery(q): ApiQuery<BankQuery>,
) -> ApiResult<Json<Value>> {
    let bank = bank_or_default(&s, &q.bank_id)?;
    let id = parse_uuid(&id, "memory")?;
    let events = s.engine.memory_history(&bank, id).await?;
    let out: Vec<Value> = events
        .iter()
        .map(|e| {
            json!({
                "id": e.id,
                "memory_id": e.memory_id,
                "old_memory": e.old_text,
                "new_memory": e.new_text,
                "event": e.action,
                "created_at": e.created_at,
            })
        })
        .collect();
    Ok(Json(Value::Array(out)))
}

// ------------------------------------------------------------------ search

#[derive(Debug, Deserialize)]
pub struct Mem0Search {
    pub query: String,
    #[serde(default)]
    pub user_id: Option<String>,
    #[serde(default)]
    pub agent_id: Option<String>,
    #[serde(default)]
    pub run_id: Option<String>,
    #[serde(default)]
    pub filters: Option<Map<String, Value>>,
    #[serde(default)]
    pub limit: Option<usize>,
    #[serde(default)]
    pub top_k: Option<usize>,
    #[serde(default)]
    pub bank_id: Option<String>,
}

pub async fn search(State(s): State<AppState>, ApiJson(body): ApiJson<Mem0Search>) -> ApiResult<Json<Value>> {
    let bank = bank_or_default(&s, &body.bank_id)?;
    if body.query.trim().is_empty() {
        return Err(ApiError::invalid("`query` is required"));
    }
    if !bank_exists(&s, &bank).await? {
        return Ok(Json(json!({ "results": [] })));
    }
    let mut filter = MemoryFilter {
        user_id: non_empty(&body.user_id),
        agent_id: non_empty(&body.agent_id),
        run_id: non_empty(&body.run_id),
        ..Default::default()
    };
    // mem0 `filters`: id fields map onto the filter, other scalar keys are metadata equality.
    let mut md = Metadata::new();
    for (k, v) in body.filters.unwrap_or_default() {
        let as_str = v.as_str().map(String::from);
        match k.as_str() {
            "user_id" if as_str.is_some() => filter.user_id = as_str,
            "agent_id" if as_str.is_some() => filter.agent_id = as_str,
            "run_id" if as_str.is_some() => filter.run_id = as_str,
            "AND" | "OR" | "NOT" => {}
            _ if !(v.is_object() || v.is_array()) => {
                md.insert(k, v);
            }
            _ => {}
        }
    }
    if !md.is_empty() {
        filter.metadata = Some(md);
    }
    let req = RecallRequest { query: body.query, top_k: body.limit.or(body.top_k), filter, ..Default::default() };
    let resp = s.engine.recall(&bank, req).await?;
    let results: Vec<Value> = resp.results.iter().map(|h| mem0_memory(&h.memory, Some(h.score))).collect();
    Ok(Json(json!({ "results": results })))
}

// ------------------------------------------------------------------- reset

pub async fn reset(State(s): State<AppState>, ApiQuery(q): ApiQuery<BankQuery>) -> ApiResult<Json<Value>> {
    let bank = bank_or_default(&s, &q.bank_id)?;
    if bank_exists(&s, &bank).await? {
        loop {
            let docs = s.engine.list_documents(&bank, Page::new(500, 0)).await?;
            if docs.is_empty() {
                break;
            }
            let mut progress = false;
            for d in docs {
                progress |= s.engine.delete_document(&bank, &d.id).await?;
            }
            if !progress {
                break;
            }
        }
        s.engine.delete_memories(&bank, MemoryFilter::default(), true).await?;
    }
    Ok(Json(json!({ "message": "All memories reset" })))
}
