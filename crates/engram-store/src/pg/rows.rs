//! Postgres row <-> domain conversions. Column lists match the SQLite backend's.

use engram_types::{
    Bank, Document, Entity, Error, HistoryAction, HistoryEvent, LinkKind, Memory, MemoryKind,
    MemoryLink, MentalModel, Result,
};
use serde::de::DeserializeOwned;
use tokio_postgres::Row;
use tokio_postgres::types::{FromSql, Json};

use crate::codec::{parse_ts, parse_ts_opt};

fn get<'a, T: FromSql<'a>>(r: &'a Row, i: usize) -> Result<T> {
    r.try_get(i).map_err(|e| Error::Storage(format!("postgres row: {e}")))
}

fn json<T: DeserializeOwned>(r: &Row, i: usize) -> Result<T> {
    let v: serde_json::Value = get(r, i)?;
    serde_json::from_value(v).map_err(|e| Error::Storage(format!("json decode: {e}")))
}

fn u32_of(v: i64) -> u32 {
    v.clamp(0, u32::MAX as i64) as u32
}

/// Encodes a value for a JSONB parameter.
pub fn to_jsonb<T: serde::Serialize + ?Sized>(v: &T) -> Result<Json<serde_json::Value>> {
    serde_json::to_value(v).map(Json).map_err(|e| Error::Storage(format!("json encode: {e}")))
}

pub const MEM_COLS: &str = "m.id, m.bank_id, m.kind, m.text, m.context, m.user_id, m.agent_id, m.run_id, \
    m.document_id, m.occurred_start, m.occurred_end, m.mentioned_at, m.confidence, m.proof_count, m.evidence, \
    m.tags, m.metadata, m.consolidated, m.created_at, m.updated_at";

pub fn memory_row(r: &Row) -> Result<Memory> {
    let kind: String = get(r, 2)?;
    let kind = MemoryKind::parse(&kind).ok_or_else(|| Error::Storage(format!("unknown memory kind {kind:?}")))?;
    Ok(Memory {
        id: get(r, 0)?,
        bank_id: get(r, 1)?,
        kind,
        text: get(r, 3)?,
        context: get(r, 4)?,
        user_id: get(r, 5)?,
        agent_id: get(r, 6)?,
        run_id: get(r, 7)?,
        document_id: get(r, 8)?,
        occurred_start: parse_ts_opt(get(r, 9)?)?,
        occurred_end: parse_ts_opt(get(r, 10)?)?,
        mentioned_at: parse_ts(get(r, 11)?)?,
        confidence: get::<Option<f64>>(r, 12)?.map(|c| c as f32),
        proof_count: u32_of(get(r, 13)?),
        evidence: json(r, 14)?,
        entities: Vec::new(),
        tags: json(r, 15)?,
        metadata: json(r, 16)?,
        consolidated: get(r, 17)?,
        created_at: parse_ts(get(r, 18)?)?,
        updated_at: parse_ts(get(r, 19)?)?,
    })
}

pub const ENTITY_COLS: &str =
    "e.id, e.bank_id, e.name, e.entity_type, e.aliases, e.mention_count, e.first_seen, e.last_seen, e.metadata";

pub fn entity_row(r: &Row) -> Result<Entity> {
    Ok(Entity {
        id: get(r, 0)?,
        bank_id: get(r, 1)?,
        name: get(r, 2)?,
        entity_type: get(r, 3)?,
        aliases: json(r, 4)?,
        mention_count: u32_of(get(r, 5)?),
        first_seen: parse_ts(get(r, 6)?)?,
        last_seen: parse_ts(get(r, 7)?)?,
        metadata: json(r, 8)?,
    })
}

pub const BANK_COLS: &str = "id, name, background, disposition, metadata, created_at, updated_at";

pub fn bank_row(r: &Row) -> Result<Bank> {
    Ok(Bank {
        id: get(r, 0)?,
        name: get(r, 1)?,
        background: get(r, 2)?,
        disposition: json(r, 3)?,
        metadata: json(r, 4)?,
        created_at: parse_ts(get(r, 5)?)?,
        updated_at: parse_ts(get(r, 6)?)?,
    })
}

pub const DOC_COLS: &str = "id, bank_id, content, context, metadata, created_at, updated_at";

pub fn document_row(r: &Row) -> Result<Document> {
    Ok(Document {
        id: get(r, 0)?,
        bank_id: get(r, 1)?,
        content: get(r, 2)?,
        context: get(r, 3)?,
        metadata: json(r, 4)?,
        created_at: parse_ts(get(r, 5)?)?,
        updated_at: parse_ts(get(r, 6)?)?,
    })
}

pub const MM_COLS: &str = "id, bank_id, name, question, content, source_ids, auto_refresh, stale, \"filter\", \
    last_refreshed_at, created_at, updated_at";

pub fn mental_model_row(r: &Row) -> Result<MentalModel> {
    Ok(MentalModel {
        id: get(r, 0)?,
        bank_id: get(r, 1)?,
        name: get(r, 2)?,
        question: get(r, 3)?,
        content: get(r, 4)?,
        source_ids: json(r, 5)?,
        auto_refresh: get(r, 6)?,
        stale: get(r, 7)?,
        filter: json(r, 8)?,
        last_refreshed_at: parse_ts_opt(get(r, 9)?)?,
        created_at: parse_ts(get(r, 10)?)?,
        updated_at: parse_ts(get(r, 11)?)?,
    })
}

pub fn action_str(a: HistoryAction) -> &'static str {
    match a {
        HistoryAction::Add => "ADD",
        HistoryAction::Update => "UPDATE",
        HistoryAction::Delete => "DELETE",
    }
}

fn parse_action(s: &str) -> Result<HistoryAction> {
    match s {
        "ADD" => Ok(HistoryAction::Add),
        "UPDATE" => Ok(HistoryAction::Update),
        "DELETE" => Ok(HistoryAction::Delete),
        _ => Err(Error::Storage(format!("unknown history action {s:?}"))),
    }
}

pub const HISTORY_COLS: &str = "id, bank_id, memory_id, action, old_text, new_text, actor, created_at";

pub fn history_row(r: &Row) -> Result<HistoryEvent> {
    Ok(HistoryEvent {
        id: get(r, 0)?,
        bank_id: get(r, 1)?,
        memory_id: get(r, 2)?,
        action: parse_action(get(r, 3)?)?,
        old_text: get(r, 4)?,
        new_text: get(r, 5)?,
        actor: get(r, 6)?,
        created_at: parse_ts(get(r, 7)?)?,
    })
}

pub fn link_row(r: &Row) -> Result<MemoryLink> {
    let kind: String = get(r, 2)?;
    Ok(MemoryLink {
        src: get(r, 0)?,
        dst: get(r, 1)?,
        kind: LinkKind::parse(&kind).ok_or_else(|| Error::Storage(format!("unknown link kind {kind:?}")))?,
        weight: get::<f64>(r, 3)? as f32,
    })
}
