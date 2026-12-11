//! Row <-> domain conversions.

use engram_types::{
    Bank, Document, Entity, Error, HistoryAction, HistoryEvent, LinkKind, Memory, MemoryKind,
    MemoryLink, MentalModel, Result,
};
use rusqlite::Row;

use crate::codec::{from_json, parse_ts, parse_ts_opt, parse_uuid};

/// Converts a domain error into a rusqlite error so it can be raised inside row closures.
pub fn conv<T>(r: Result<T>) -> rusqlite::Result<T> {
    r.map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Null, Box::new(e))
    })
}

fn u32_of(v: i64) -> u32 {
    v.clamp(0, u32::MAX as i64) as u32
}

pub const MEM_COLS: &str = "m.id, m.bank_id, m.kind, m.text, m.context, m.user_id, m.agent_id, m.run_id, \
    m.document_id, m.occurred_start, m.occurred_end, m.mentioned_at, m.confidence, m.proof_count, m.evidence, \
    m.tags, m.metadata, m.consolidated, m.created_at, m.updated_at";

pub fn memory_row(r: &Row<'_>) -> rusqlite::Result<Memory> {
    let kind: String = r.get(2)?;
    let kind = conv(
        MemoryKind::parse(&kind)
            .ok_or_else(|| Error::Storage(format!("unknown memory kind {kind:?}"))),
    )?;
    Ok(Memory {
        id: conv(parse_uuid(&r.get::<_, String>(0)?))?,
        bank_id: r.get(1)?,
        kind,
        text: r.get(3)?,
        context: r.get(4)?,
        user_id: r.get(5)?,
        agent_id: r.get(6)?,
        run_id: r.get(7)?,
        document_id: r.get(8)?,
        occurred_start: conv(parse_ts_opt(r.get(9)?))?,
        occurred_end: conv(parse_ts_opt(r.get(10)?))?,
        mentioned_at: conv(parse_ts(&r.get::<_, String>(11)?))?,
        confidence: r.get::<_, Option<f64>>(12)?.map(|c| c as f32),
        proof_count: u32_of(r.get(13)?),
        evidence: conv(from_json(&r.get::<_, String>(14)?))?,
        entities: Vec::new(),
        tags: conv(from_json(&r.get::<_, String>(15)?))?,
        metadata: conv(from_json(&r.get::<_, String>(16)?))?,
        consolidated: r.get::<_, i64>(17)? != 0,
        created_at: conv(parse_ts(&r.get::<_, String>(18)?))?,
        updated_at: conv(parse_ts(&r.get::<_, String>(19)?))?,
    })
}

pub const ENTITY_COLS: &str = "e.id, e.bank_id, e.name, e.entity_type, e.aliases, e.mention_count, e.first_seen, e.last_seen, e.metadata";

pub fn entity_row(r: &Row<'_>) -> rusqlite::Result<Entity> {
    Ok(Entity {
        id: conv(parse_uuid(&r.get::<_, String>(0)?))?,
        bank_id: r.get(1)?,
        name: r.get(2)?,
        entity_type: r.get(3)?,
        aliases: conv(from_json(&r.get::<_, String>(4)?))?,
        mention_count: u32_of(r.get(5)?),
        first_seen: conv(parse_ts(&r.get::<_, String>(6)?))?,
        last_seen: conv(parse_ts(&r.get::<_, String>(7)?))?,
        metadata: conv(from_json(&r.get::<_, String>(8)?))?,
    })
}

pub const BANK_COLS: &str = "id, name, background, disposition, metadata, created_at, updated_at";

pub fn bank_row(r: &Row<'_>) -> rusqlite::Result<Bank> {
    Ok(Bank {
        id: r.get(0)?,
        name: r.get(1)?,
        background: r.get(2)?,
        disposition: conv(from_json(&r.get::<_, String>(3)?))?,
        metadata: conv(from_json(&r.get::<_, String>(4)?))?,
        created_at: conv(parse_ts(&r.get::<_, String>(5)?))?,
        updated_at: conv(parse_ts(&r.get::<_, String>(6)?))?,
    })
}

pub const DOC_COLS: &str = "id, bank_id, content, context, metadata, created_at, updated_at";

pub fn document_row(r: &Row<'_>) -> rusqlite::Result<Document> {
    Ok(Document {
        id: r.get(0)?,
        bank_id: r.get(1)?,
        content: r.get(2)?,
        context: r.get(3)?,
        metadata: conv(from_json(&r.get::<_, String>(4)?))?,
        created_at: conv(parse_ts(&r.get::<_, String>(5)?))?,
        updated_at: conv(parse_ts(&r.get::<_, String>(6)?))?,
    })
}

pub const MM_COLS: &str = "id, bank_id, name, question, content, source_ids, auto_refresh, stale, filter, \
    last_refreshed_at, created_at, updated_at";

pub fn mental_model_row(r: &Row<'_>) -> rusqlite::Result<MentalModel> {
    Ok(MentalModel {
        id: conv(parse_uuid(&r.get::<_, String>(0)?))?,
        bank_id: r.get(1)?,
        name: r.get(2)?,
        question: r.get(3)?,
        content: r.get(4)?,
        source_ids: conv(from_json(&r.get::<_, String>(5)?))?,
        auto_refresh: r.get::<_, i64>(6)? != 0,
        stale: r.get::<_, i64>(7)? != 0,
        filter: conv(from_json(&r.get::<_, String>(8)?))?,
        last_refreshed_at: conv(parse_ts_opt(r.get(9)?))?,
        created_at: conv(parse_ts(&r.get::<_, String>(10)?))?,
        updated_at: conv(parse_ts(&r.get::<_, String>(11)?))?,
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

pub const HISTORY_COLS: &str =
    "id, bank_id, memory_id, action, old_text, new_text, actor, created_at";

pub fn history_row(r: &Row<'_>) -> rusqlite::Result<HistoryEvent> {
    Ok(HistoryEvent {
        id: conv(parse_uuid(&r.get::<_, String>(0)?))?,
        bank_id: r.get(1)?,
        memory_id: conv(parse_uuid(&r.get::<_, String>(2)?))?,
        action: conv(parse_action(&r.get::<_, String>(3)?))?,
        old_text: r.get(4)?,
        new_text: r.get(5)?,
        actor: r.get(6)?,
        created_at: conv(parse_ts(&r.get::<_, String>(7)?))?,
    })
}

pub fn link_row(r: &Row<'_>) -> rusqlite::Result<MemoryLink> {
    let kind: String = r.get(2)?;
    Ok(MemoryLink {
        src: conv(parse_uuid(&r.get::<_, String>(0)?))?,
        dst: conv(parse_uuid(&r.get::<_, String>(1)?))?,
        kind: conv(
            LinkKind::parse(&kind)
                .ok_or_else(|| Error::Storage(format!("unknown link kind {kind:?}"))),
        )?,
        weight: r.get::<_, f64>(3)? as f32,
    })
}
