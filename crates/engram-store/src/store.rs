//! `impl Store for SqliteStore`.

use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use chrono::Utc;
use engram_types::{
    Bank, BankStats, Document, Entity, EntityGraph, Error, GraphEdge, GraphNode, HistoryEvent,
    Memory, MemoryFilter, MemoryKind, MemoryLink, MemoryPatch, MentalModel, NewMemory, Page,
    Result, ScoredId, Store,
};
use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, params, params_from_iter};
use uuid::Uuid;

use crate::codec::{
    DbResult, blob_to_vec, lim, name_key, parse_uuid, to_json, ts, ts_opt, vec_to_blob,
};
use crate::filter::filter_sql;
use crate::fts::fts_query;
use crate::rows::*;
use crate::vector::{FilterFields, dot};
use crate::{CacheOp, SqliteStore};

// ---------------------------------------------------------------------------
// helpers (all take a plain connection; a `Transaction` derefs to one)
// ---------------------------------------------------------------------------

fn ids_json(ids: &[Uuid]) -> Result<String> {
    let v: Vec<String> = ids.iter().map(|i| i.to_string()).collect();
    to_json(&v)
}

/// Fills `Memory.entities` with canonical names of linked entities (link order).
fn attach_entities(conn: &Connection, mems: &mut [Memory]) -> Result<()> {
    if mems.is_empty() {
        return Ok(());
    }
    let ids: Vec<Uuid> = mems.iter().map(|m| m.id).collect();
    let mut stmt = conn
        .prepare_cached(
            "SELECT me.memory_id, e.name FROM memory_entities me JOIN entities e ON e.id = me.entity_id \
             WHERE me.memory_id IN (SELECT value FROM json_each(?)) ORDER BY me.memory_id, me.pos",
        )
        .db()?;
    let mut by_mem: HashMap<String, Vec<String>> = HashMap::new();
    let mut rows = stmt.query([ids_json(&ids)?]).db()?;
    while let Some(r) = rows.next().db()? {
        by_mem
            .entry(r.get(0).db()?)
            .or_default()
            .push(r.get(1).db()?);
    }
    if by_mem.is_empty() {
        return Ok(());
    }
    for m in mems.iter_mut() {
        if let Some(names) = by_mem.get(&m.id.to_string()) {
            m.entities = names.clone();
        }
    }
    Ok(())
}

/// `SELECT … FROM memories m WHERE {where_sql} {tail}` with entities attached.
fn load_memories(
    conn: &Connection,
    where_sql: &str,
    params: Vec<Value>,
    tail: &str,
) -> Result<Vec<Memory>> {
    let sql = format!("SELECT {MEM_COLS} FROM memories m WHERE {where_sql} {tail}");
    let mut stmt = conn.prepare(&sql).db()?;
    let mut mems = stmt
        .query_map(params_from_iter(params), memory_row)
        .db()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .db()?;
    attach_entities(conn, &mut mems)?;
    Ok(mems)
}

fn load_memory(conn: &Connection, bank: &str, id: Uuid) -> Result<Option<Memory>> {
    let mut v = load_memories(
        conn,
        "m.bank_id = ? AND m.id = ?",
        vec![Value::Text(bank.into()), Value::Text(id.to_string())],
        "",
    )?;
    Ok(v.pop())
}

fn memory_pk(conn: &Connection, bank: &str, id: Uuid) -> Result<Option<i64>> {
    conn.query_row(
        "SELECT pk FROM memories WHERE bank_id = ? AND id = ?",
        params![bank, id.to_string()],
        |r| r.get(0),
    )
    .optional()
    .db()
}

/// Rewrites the FTS row of a memory (text, context, entity names).
fn fts_refresh(conn: &Connection, pk: i64) -> Result<()> {
    conn.prepare_cached("DELETE FROM memories_fts WHERE rowid = ?")
        .db()?
        .execute([pk])
        .db()?;
    conn.prepare_cached(
        "INSERT INTO memories_fts (rowid, text, context, entities) \
         SELECT m.pk, m.text, COALESCE(m.context, ''), \
           COALESCE((SELECT group_concat(e.name, ' ') FROM memory_entities me JOIN entities e ON e.id = me.entity_id \
                     WHERE me.memory_id = m.id), '') \
         FROM memories m WHERE m.pk = ?",
    )
    .db()?
    .execute([pk])
    .db()?;
    Ok(())
}

/// Links `entity_ids` (deduplicated, order kept) to a memory. Entities not in `already` get
/// their mention_count / last_seen bumped. Errors if an entity does not exist in the bank.
fn link_entities(
    conn: &Connection,
    bank: &str,
    memory_id: Uuid,
    entity_ids: &[Uuid],
    seen_at: &str,
    already: &HashSet<Uuid>,
) -> Result<()> {
    let mut ins = conn
        .prepare_cached(
            "INSERT INTO memory_entities (memory_id, entity_id, pos) \
             SELECT ?1, id, ?2 FROM entities WHERE id = ?3 AND bank_id = ?4",
        )
        .db()?;
    let mut bump = conn
        .prepare_cached(
            "UPDATE entities SET mention_count = mention_count + 1, last_seen = MAX(last_seen, ?1) WHERE id = ?2",
        )
        .db()?;
    let mut done = HashSet::new();
    for eid in entity_ids {
        if !done.insert(*eid) {
            continue;
        }
        let es = eid.to_string();
        let n = ins
            .execute(params![memory_id.to_string(), done.len() as i64, es, bank])
            .db()?;
        if n == 0 {
            return Err(Error::Invalid(format!(
                "entity {eid} does not exist in bank {bank:?}"
            )));
        }
        if !already.contains(eid) {
            bump.execute(params![seen_at, es]).db()?;
        }
    }
    Ok(())
}

fn delete_memory_row(conn: &Connection, pk: i64) -> Result<()> {
    conn.prepare_cached("DELETE FROM memories_fts WHERE rowid = ?")
        .db()?
        .execute([pk])
        .db()?;
    conn.prepare_cached("DELETE FROM memories WHERE pk = ?")
        .db()?
        .execute([pk])
        .db()?;
    Ok(())
}

/// Deletes all memories of `bank` matching `where_sql`; returns how many.
fn delete_where(
    conn: &Connection,
    bank: &str,
    where_sql: &str,
    mut p: Vec<Value>,
    ops: &mut Vec<CacheOp>,
) -> Result<u64> {
    let mut all = vec![Value::Text(bank.into())];
    all.append(&mut p);
    let sql = format!("SELECT m.pk, m.id FROM memories m WHERE m.bank_id = ? AND ({where_sql})");
    let victims: Vec<(i64, String)> = conn
        .prepare(&sql)
        .db()?
        .query_map(params_from_iter(all), |r| Ok((r.get(0)?, r.get(1)?)))
        .db()?
        .collect::<rusqlite::Result<_>>()
        .db()?;
    for (pk, id) in &victims {
        delete_memory_row(conn, *pk)?;
        ops.push(CacheOp::Remove {
            bank: bank.into(),
            id: parse_uuid(id)?,
        });
    }
    Ok(victims.len() as u64)
}

fn insert_memory(conn: &Connection, item: &NewMemory, ops: &mut Vec<CacheOp>) -> Result<()> {
    let m = &item.memory;
    if m.bank_id.is_empty() {
        return Err(Error::Invalid("memory.bank_id is empty".into()));
    }
    conn.prepare_cached(
        "INSERT INTO memories (id, bank_id, kind, text, context, user_id, agent_id, run_id, document_id, \
         occurred_start, occurred_end, mentioned_at, confidence, proof_count, evidence, tags, metadata, consolidated, \
         created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
    )
    .db()?
    .execute(params![
        m.id.to_string(),
        m.bank_id,
        m.kind.as_str(),
        m.text,
        m.context,
        m.user_id,
        m.agent_id,
        m.run_id,
        m.document_id,
        ts_opt(&m.occurred_start),
        ts_opt(&m.occurred_end),
        ts(&m.mentioned_at),
        m.confidence.map(|c| c as f64),
        m.proof_count as i64,
        to_json(&m.evidence)?,
        to_json(&m.tags)?,
        to_json(&m.metadata)?,
        m.consolidated as i64,
        ts(&m.created_at),
        ts(&m.updated_at),
    ])
    .map_err(|e| match crate::codec::db_err(e) {
        Error::Conflict(_) => Error::Conflict(format!("memory {} already exists", m.id)),
        other => other,
    })?;
    let pk = conn.last_insert_rowid();
    if !item.embedding.is_empty() {
        conn.prepare_cached(
            "INSERT INTO memory_embeddings (memory_id, dim, vector) VALUES (?, ?, ?)",
        )
        .db()?
        .execute(params![
            m.id.to_string(),
            item.embedding.len() as i64,
            vec_to_blob(&item.embedding)
        ])
        .db()?;
    }
    link_entities(
        conn,
        &m.bank_id,
        m.id,
        &item.entity_ids,
        &ts(&m.mentioned_at),
        &HashSet::new(),
    )?;
    fts_refresh(conn, pk)?;
    ops.push(CacheOp::Upsert {
        bank: m.bank_id.clone(),
        id: m.id,
        vec: if item.embedding.is_empty() {
            None
        } else {
            Some(item.embedding.clone())
        },
        fields: FilterFields::from_memory(m),
    });
    Ok(())
}

fn load_entities(conn: &Connection, bank: &str, ids: &[Uuid]) -> Result<HashMap<Uuid, Entity>> {
    let sql = format!(
        "SELECT {ENTITY_COLS} FROM entities e WHERE e.bank_id = ? AND e.id IN (SELECT value FROM json_each(?))"
    );
    let v = conn
        .prepare(&sql)
        .db()?
        .query_map(params![bank, ids_json(ids)?], entity_row)
        .db()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .db()?;
    Ok(v.into_iter().map(|e| (e.id, e)).collect())
}

fn count(conn: &Connection, sql: &str, bank: &str) -> Result<u64> {
    let n: i64 = conn.query_row(sql, [bank], |r| r.get(0)).db()?;
    Ok(n.max(0) as u64)
}

/// Runs a `(id TEXT, score REAL)` query and maps to `ScoredId`.
fn scored(conn: &Connection, sql: &str, p: Vec<Value>, neg: bool) -> Result<Vec<ScoredId>> {
    let rows: Vec<(String, f64)> = conn
        .prepare(sql)
        .db()?
        .query_map(params_from_iter(p), |r| Ok((r.get(0)?, r.get(1)?)))
        .db()?
        .collect::<rusqlite::Result<_>>()
        .db()?;
    rows.into_iter()
        .map(|(id, s)| {
            Ok(ScoredId {
                id: parse_uuid(&id)?,
                score: if neg { -s as f32 } else { s as f32 },
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------

#[async_trait]
impl Store for SqliteStore {
    // -- meta --------------------------------------------------------------

    async fn get_meta(&self, key: &str) -> Result<Option<String>> {
        let key = key.to_string();
        self.read(move |c| {
            c.query_row("SELECT value FROM meta WHERE key = ?", [key], |r| r.get(0))
                .optional()
                .db()
        })
        .await
    }

    async fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        let (key, value) = (key.to_string(), value.to_string());
        self.write(move |tx, _| {
            tx.execute(
                "INSERT INTO meta (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                [key, value],
            )
            .db()?;
            Ok(())
        })
        .await
    }

    // -- banks -------------------------------------------------------------

    async fn upsert_bank(&self, bank: &Bank) -> Result<()> {
        if !Bank::valid_id(&bank.id) {
            return Err(Error::Invalid(format!("invalid bank id {:?}", bank.id)));
        }
        let b = bank.clone();
        self.write(move |tx, _| {
            tx.execute(
                "INSERT INTO banks (id, name, background, disposition, metadata, created_at, updated_at) \
                 VALUES (?, ?, ?, ?, ?, ?, ?) ON CONFLICT(id) DO UPDATE SET name = excluded.name, \
                 background = excluded.background, disposition = excluded.disposition, \
                 metadata = excluded.metadata, updated_at = excluded.updated_at",
                params![
                    b.id,
                    b.name,
                    b.background,
                    to_json(&b.disposition)?,
                    to_json(&b.metadata)?,
                    ts(&b.created_at),
                    ts(&b.updated_at)
                ],
            )
            .db()?;
            Ok(())
        })
        .await
    }

    async fn get_bank(&self, id: &str) -> Result<Option<Bank>> {
        let id = id.to_string();
        self.read(move |c| {
            c.query_row(
                &format!("SELECT {BANK_COLS} FROM banks WHERE id = ?"),
                [id],
                bank_row,
            )
            .optional()
            .db()
        })
        .await
    }

    async fn list_banks(&self) -> Result<Vec<Bank>> {
        self.read(|c| {
            c.prepare(&format!(
                "SELECT {BANK_COLS} FROM banks ORDER BY created_at, id"
            ))
            .db()?
            .query_map([], bank_row)
            .db()?
            .collect::<rusqlite::Result<_>>()
            .db()
        })
        .await
    }

    async fn delete_bank(&self, id: &str) -> Result<bool> {
        let id = id.to_string();
        self.write(move |tx, ops| {
            let mut n = 0usize;
            tx.execute("DELETE FROM memories_fts WHERE rowid IN (SELECT pk FROM memories WHERE bank_id = ?)", [&id])
                .db()?;
            n += tx.execute("DELETE FROM memory_links WHERE bank_id = ?", [&id]).db()?;
            for sql in [
                "DELETE FROM memory_embeddings WHERE memory_id IN (SELECT id FROM memories WHERE bank_id = ?)",
                "DELETE FROM memory_entities WHERE memory_id IN (SELECT id FROM memories WHERE bank_id = ?)",
                "DELETE FROM memories WHERE bank_id = ?",
                "DELETE FROM entity_names WHERE bank_id = ?",
                "DELETE FROM entities WHERE bank_id = ?",
                "DELETE FROM documents WHERE bank_id = ?",
                "DELETE FROM history WHERE bank_id = ?",
                "DELETE FROM mental_models WHERE bank_id = ?",
                "DELETE FROM banks WHERE id = ?",
            ] {
                n += tx.execute(sql, [&id]).db()?;
            }
            ops.push(CacheOp::DropBank(id));
            Ok(n > 0)
        })
        .await
    }

    async fn bank_stats(&self, id: &str) -> Result<BankStats> {
        let id = id.to_string();
        self.read(move |c| {
            let mut s = BankStats::default();
            for k in MemoryKind::ALL {
                s.memories_by_kind.insert(k.as_str().to_string(), 0);
            }
            let mut stmt = c.prepare("SELECT kind, COUNT(*) FROM memories WHERE bank_id = ? GROUP BY kind").db()?;
            let mut rows = stmt.query([&id]).db()?;
            while let Some(r) = rows.next().db()? {
                let k: String = r.get(0).db()?;
                let n: i64 = r.get(1).db()?;
                s.memories_by_kind.insert(k, n.max(0) as u64);
                s.total_memories += n.max(0) as u64;
            }
            s.entities = count(c, "SELECT COUNT(*) FROM entities WHERE bank_id = ?", &id)?;
            s.documents = count(c, "SELECT COUNT(*) FROM documents WHERE bank_id = ?", &id)?;
            s.links = count(c, "SELECT COUNT(*) FROM memory_links WHERE bank_id = ?", &id)?;
            s.mental_models = count(c, "SELECT COUNT(*) FROM mental_models WHERE bank_id = ?", &id)?;
            s.unconsolidated = count(
                c,
                "SELECT COUNT(*) FROM memories WHERE bank_id = ? AND consolidated = 0 AND kind IN ('world', 'experience')",
                &id,
            )?;
            Ok(s)
        })
        .await
    }

    // -- documents ---------------------------------------------------------

    async fn upsert_document(&self, doc: &Document) -> Result<()> {
        let d = doc.clone();
        self.write(move |tx, _| {
            tx.execute(
                "INSERT INTO documents (bank_id, id, content, context, metadata, created_at, updated_at) \
                 VALUES (?, ?, ?, ?, ?, ?, ?) ON CONFLICT(bank_id, id) DO UPDATE SET content = excluded.content, \
                 context = excluded.context, metadata = excluded.metadata, updated_at = excluded.updated_at",
                params![d.bank_id, d.id, d.content, d.context, to_json(&d.metadata)?, ts(&d.created_at), ts(&d.updated_at)],
            )
            .db()?;
            Ok(())
        })
        .await
    }

    async fn get_document(&self, bank: &str, id: &str) -> Result<Option<Document>> {
        let (bank, id) = (bank.to_string(), id.to_string());
        self.read(move |c| {
            c.query_row(
                &format!("SELECT {DOC_COLS} FROM documents WHERE bank_id = ? AND id = ?"),
                [bank, id],
                document_row,
            )
            .optional()
            .db()
        })
        .await
    }

    async fn list_documents(&self, bank: &str, page: Page) -> Result<Vec<Document>> {
        let bank = bank.to_string();
        self.read(move |c| {
            c.prepare(&format!(
                "SELECT {DOC_COLS} FROM documents WHERE bank_id = ? ORDER BY created_at DESC, id LIMIT ? OFFSET ?"
            ))
            .db()?
            .query_map(params![bank, lim(page.limit), lim(page.offset)], document_row)
            .db()?
            .collect::<rusqlite::Result<_>>()
            .db()
        })
        .await
    }

    async fn delete_document(&self, bank: &str, id: &str) -> Result<bool> {
        let (bank, id) = (bank.to_string(), id.to_string());
        self.write(move |tx, ops| {
            let n = delete_where(
                tx,
                &bank,
                "m.document_id = ?",
                vec![Value::Text(id.clone())],
                ops,
            )?;
            let d = tx
                .execute(
                    "DELETE FROM documents WHERE bank_id = ? AND id = ?",
                    [&bank, &id],
                )
                .db()?;
            Ok(d > 0 || n > 0)
        })
        .await
    }

    // -- memories ----------------------------------------------------------

    async fn insert_memories(&self, items: &[NewMemory]) -> Result<()> {
        if items.is_empty() {
            return Ok(());
        }
        let items = items.to_vec();
        self.write(move |tx, ops| {
            for item in &items {
                insert_memory(tx, item, ops)?;
            }
            Ok(())
        })
        .await
    }

    async fn get_memory(&self, bank: &str, id: Uuid) -> Result<Option<Memory>> {
        let bank = bank.to_string();
        self.read(move |c| load_memory(c, &bank, id)).await
    }

    async fn get_memories(&self, bank: &str, ids: &[Uuid]) -> Result<Vec<Memory>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let bank = bank.to_string();
        let ids = ids.to_vec();
        self.read(move |c| {
            let found = load_memories(
                c,
                "m.bank_id = ? AND m.id IN (SELECT value FROM json_each(?))",
                vec![Value::Text(bank), Value::Text(ids_json(&ids)?)],
                "",
            )?;
            let by_id: HashMap<Uuid, Memory> = found.into_iter().map(|m| (m.id, m)).collect();
            Ok(ids.iter().filter_map(|id| by_id.get(id).cloned()).collect())
        })
        .await
    }

    async fn update_memory(&self, bank: &str, id: Uuid, patch: &MemoryPatch) -> Result<Memory> {
        let bank = bank.to_string();
        let patch = patch.clone();
        self.write(move |tx, ops| {
            let pk = memory_pk(tx, &bank, id)?.ok_or_else(|| Error::NotFound(format!("memory {id}")))?;
            let mut m = load_memory(tx, &bank, id)?.ok_or_else(|| Error::NotFound(format!("memory {id}")))?;
            if let Some(v) = patch.text {
                m.text = v;
            }
            if let Some(v) = patch.kind {
                m.kind = v;
            }
            if let Some(v) = patch.context {
                m.context = v;
            }
            if let Some(v) = patch.occurred_start {
                m.occurred_start = v;
            }
            if let Some(v) = patch.occurred_end {
                m.occurred_end = v;
            }
            if let Some(v) = patch.mentioned_at {
                m.mentioned_at = v;
            }
            if let Some(v) = patch.confidence {
                m.confidence = v;
            }
            if let Some(v) = patch.proof_count {
                m.proof_count = v;
            }
            if let Some(v) = patch.evidence {
                m.evidence = v;
            }
            if let Some(v) = patch.tags {
                m.tags = v;
            }
            if let Some(v) = patch.metadata {
                m.metadata = v;
            }
            if let Some(v) = patch.consolidated {
                m.consolidated = v;
            }
            let now = Utc::now();
            m.updated_at = if now > m.updated_at { now } else { m.updated_at + chrono::Duration::nanoseconds(1) };
            tx.execute(
                "UPDATE memories SET kind = ?, text = ?, context = ?, occurred_start = ?, occurred_end = ?, \
                 mentioned_at = ?, confidence = ?, proof_count = ?, evidence = ?, tags = ?, metadata = ?, consolidated = ?, \
                 updated_at = ? WHERE pk = ?",
                params![
                    m.kind.as_str(),
                    m.text,
                    m.context,
                    ts_opt(&m.occurred_start),
                    ts_opt(&m.occurred_end),
                    ts(&m.mentioned_at),
                    m.confidence.map(|c| c as f64),
                    m.proof_count as i64,
                    to_json(&m.evidence)?,
                    to_json(&m.tags)?,
                    to_json(&m.metadata)?,
                    m.consolidated as i64,
                    ts(&m.updated_at),
                    pk
                ],
            )
            .db()?;
            if let Some(e) = &patch.embedding {
                if e.is_empty() {
                    tx.execute("DELETE FROM memory_embeddings WHERE memory_id = ?", [id.to_string()]).db()?;
                } else {
                    tx.execute(
                        "INSERT INTO memory_embeddings (memory_id, dim, vector) VALUES (?, ?, ?) \
                         ON CONFLICT(memory_id) DO UPDATE SET dim = excluded.dim, vector = excluded.vector",
                        params![id.to_string(), e.len() as i64, vec_to_blob(e)],
                    )
                    .db()?;
                }
            }
            if let Some(eids) = &patch.entity_ids {
                let old: HashSet<Uuid> = tx
                    .prepare("SELECT entity_id FROM memory_entities WHERE memory_id = ?")
                    .db()?
                    .query_map([id.to_string()], |r| r.get::<_, String>(0))
                    .db()?
                    .collect::<rusqlite::Result<Vec<_>>>()
                    .db()?
                    .iter()
                    .map(|s| parse_uuid(s))
                    .collect::<Result<_>>()?;
                tx.execute("DELETE FROM memory_entities WHERE memory_id = ?", [id.to_string()]).db()?;
                link_entities(tx, &bank, id, eids, &ts(&m.mentioned_at), &old)?;
            }
            fts_refresh(tx, pk)?;
            let out = load_memory(tx, &bank, id)?.ok_or_else(|| Error::NotFound(format!("memory {id}")))?;
            ops.push(CacheOp::Upsert {
                bank: bank.clone(),
                id,
                vec: patch.embedding.clone(),
                fields: FilterFields::from_memory(&out),
            });
            Ok(out)
        })
        .await
    }

    async fn delete_memory(&self, bank: &str, id: Uuid) -> Result<bool> {
        let bank = bank.to_string();
        self.write(move |tx, ops| {
            let Some(pk) = memory_pk(tx, &bank, id)? else {
                return Ok(false);
            };
            delete_memory_row(tx, pk)?;
            ops.push(CacheOp::Remove { bank, id });
            Ok(true)
        })
        .await
    }

    async fn delete_memories(&self, bank: &str, filter: &MemoryFilter) -> Result<u64> {
        let bank = bank.to_string();
        let filter = filter.clone();
        self.write(move |tx, ops| {
            let mut p = Vec::new();
            let w = filter_sql(&filter, "m", &mut p)?;
            delete_where(tx, &bank, &w, p, ops)
        })
        .await
    }

    async fn list_memories(
        &self,
        bank: &str,
        filter: &MemoryFilter,
        page: Page,
    ) -> Result<Vec<Memory>> {
        let bank = bank.to_string();
        let filter = filter.clone();
        self.read(move |c| {
            let mut p = vec![Value::Text(bank)];
            let w = filter_sql(&filter, "m", &mut p)?;
            p.push(Value::Integer(lim(page.limit)));
            p.push(Value::Integer(lim(page.offset)));
            load_memories(
                c,
                &format!("m.bank_id = ? AND {w}"),
                p,
                "ORDER BY m.mentioned_at DESC, m.created_at DESC, m.id DESC LIMIT ? OFFSET ?",
            )
        })
        .await
    }

    async fn count_memories(&self, bank: &str, filter: &MemoryFilter) -> Result<u64> {
        let bank = bank.to_string();
        let filter = filter.clone();
        self.read(move |c| {
            let mut p = vec![Value::Text(bank)];
            let w = filter_sql(&filter, "m", &mut p)?;
            let n: i64 = c
                .query_row(
                    &format!("SELECT COUNT(*) FROM memories m WHERE m.bank_id = ? AND {w}"),
                    params_from_iter(p),
                    |r| r.get(0),
                )
                .db()?;
            Ok(n.max(0) as u64)
        })
        .await
    }

    async fn get_embedding(&self, bank: &str, id: Uuid) -> Result<Option<Vec<f32>>> {
        let bank = bank.to_string();
        self.read(move |c| {
            let b: Option<Vec<u8>> = c
                .query_row(
                    "SELECT e.vector FROM memory_embeddings e JOIN memories m ON m.id = e.memory_id \
                     WHERE m.bank_id = ? AND m.id = ?",
                    params![bank, id.to_string()],
                    |r| r.get(0),
                )
                .optional()
                .db()?;
            Ok(b.map(|b| blob_to_vec(&b)))
        })
        .await
    }

    // -- search ------------------------------------------------------------

    async fn vector_search(
        &self,
        bank: &str,
        query: &[f32],
        filter: &MemoryFilter,
        k: usize,
    ) -> Result<Vec<ScoredId>> {
        if k == 0 || query.is_empty() {
            return Ok(Vec::new());
        }
        let bank = bank.to_string();
        let query = query.to_vec();
        let filter = filter.clone();
        self.blocking(move |inner| {
            let cache = inner.bank_vectors(&bank)?;
            let guard = cache.read().unwrap_or_else(|e| e.into_inner());
            Ok(guard.search(&query, &filter, k))
        })
        .await
    }

    async fn keyword_search(
        &self,
        bank: &str,
        query: &str,
        filter: &MemoryFilter,
        k: usize,
    ) -> Result<Vec<ScoredId>> {
        let Some(q) = fts_query(query) else {
            return Ok(Vec::new());
        };
        if k == 0 {
            return Ok(Vec::new());
        }
        let bank = bank.to_string();
        let filter = filter.clone();
        self.read(move |c| {
            let mut p = vec![Value::Text(q), Value::Text(bank)];
            let w = filter_sql(&filter, "m", &mut p)?;
            p.push(Value::Integer(lim(k)));
            let sql = format!(
                "SELECT m.id, bm25(memories_fts, 1.0, 0.4, 0.6) AS r FROM memories_fts \
                 JOIN memories m ON m.pk = memories_fts.rowid \
                 WHERE memories_fts MATCH ? AND m.bank_id = ? AND {w} ORDER BY r ASC, m.id LIMIT ?"
            );
            scored(c, &sql, p, true)
        })
        .await
    }

    // -- entities ----------------------------------------------------------

    async fn upsert_entity(&self, entity: &Entity, embedding: Option<&[f32]>) -> Result<()> {
        let e = entity.clone();
        let emb = embedding.map(vec_to_blob);
        self.write(move |tx, _| {
            let prev: Option<(String, String)> = tx
                .query_row("SELECT bank_id, name FROM entities WHERE id = ?", [e.id.to_string()], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })
                .optional()
                .db()?;
            if let Some((pb, _)) = &prev
                && *pb != e.bank_id {
                    return Err(Error::Conflict(format!("entity {} belongs to bank {pb:?}", e.id)));
                }
            tx.execute(
                "INSERT INTO entities (id, bank_id, name, entity_type, aliases, mention_count, first_seen, last_seen, \
                 metadata, embedding) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT(id) DO UPDATE SET \
                 name = excluded.name, entity_type = excluded.entity_type, aliases = excluded.aliases, \
                 mention_count = excluded.mention_count, first_seen = excluded.first_seen, \
                 last_seen = excluded.last_seen, metadata = excluded.metadata, \
                 embedding = COALESCE(excluded.embedding, entities.embedding)",
                params![
                    e.id.to_string(),
                    e.bank_id,
                    e.name,
                    e.entity_type,
                    to_json(&e.aliases)?,
                    e.mention_count as i64,
                    ts(&e.first_seen),
                    ts(&e.last_seen),
                    to_json(&e.metadata)?,
                    emb
                ],
            )
            .db()?;
            tx.execute("DELETE FROM entity_names WHERE entity_id = ?", [e.id.to_string()]).db()?;
            {
                let mut ins = tx
                    .prepare_cached(
                        "INSERT OR IGNORE INTO entity_names (entity_id, bank_id, name_lower, is_alias) VALUES (?, ?, ?, ?)",
                    )
                    .db()?;
                let names = std::iter::once((&e.name, 0i64)).chain(e.aliases.iter().map(|a| (a, 1i64)));
                for (n, is_alias) in names {
                    let key = name_key(n);
                    if !key.is_empty() {
                        ins.execute(params![e.id.to_string(), e.bank_id, key, is_alias]).db()?;
                    }
                }
            }
            if let Some((_, old_name)) = prev
                && old_name != e.name {
                    let pks: Vec<i64> = tx
                        .prepare("SELECT m.pk FROM memories m JOIN memory_entities me ON me.memory_id = m.id WHERE me.entity_id = ?")
                        .db()?
                        .query_map([e.id.to_string()], |r| r.get(0))
                        .db()?
                        .collect::<rusqlite::Result<_>>()
                        .db()?;
                    for pk in pks {
                        fts_refresh(tx, pk)?;
                    }
                }
            Ok(())
        })
        .await
    }

    async fn get_entity(&self, bank: &str, id: Uuid) -> Result<Option<Entity>> {
        let bank = bank.to_string();
        self.read(move |c| {
            c.query_row(
                &format!("SELECT {ENTITY_COLS} FROM entities e WHERE e.bank_id = ? AND e.id = ?"),
                params![bank, id.to_string()],
                entity_row,
            )
            .optional()
            .db()
        })
        .await
    }

    async fn find_entity(&self, bank: &str, name: &str) -> Result<Option<Entity>> {
        let key = name_key(name);
        if key.is_empty() {
            return Ok(None);
        }
        let bank = bank.to_string();
        self.read(move |c| {
            c.query_row(
                &format!(
                    "SELECT {ENTITY_COLS} FROM entity_names n JOIN entities e ON e.id = n.entity_id \
                     WHERE n.bank_id = ? AND n.name_lower = ? \
                     ORDER BY n.is_alias ASC, e.mention_count DESC, e.id LIMIT 1"
                ),
                params![bank, key],
                entity_row,
            )
            .optional()
            .db()
        })
        .await
    }

    async fn search_entities(
        &self,
        bank: &str,
        query: &[f32],
        k: usize,
    ) -> Result<Vec<(Entity, f32)>> {
        if k == 0 || query.is_empty() {
            return Ok(Vec::new());
        }
        let bank = bank.to_string();
        let mut q = query.to_vec();
        engram_types::normalize(&mut q);
        self.read(move |c| {
            let mut scored: Vec<(Uuid, f32)> = Vec::new();
            {
                let mut stmt = c
                    .prepare("SELECT id, embedding FROM entities WHERE bank_id = ? AND embedding IS NOT NULL")
                    .db()?;
                let mut rows = stmt.query([&bank]).db()?;
                while let Some(r) = rows.next().db()? {
                    let mut v = blob_to_vec(&r.get::<_, Vec<u8>>(1).db()?);
                    if v.len() != q.len() {
                        continue;
                    }
                    engram_types::normalize(&mut v);
                    scored.push((parse_uuid(&r.get::<_, String>(0).db()?)?, dot(&v, &q)));
                }
            }
            scored.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            scored.truncate(k);
            let ids: Vec<Uuid> = scored.iter().map(|s| s.0).collect();
            let mut ents = load_entities(c, &bank, &ids)?;
            Ok(scored.into_iter().filter_map(|(id, s)| ents.remove(&id).map(|e| (e, s))).collect())
        })
        .await
    }

    async fn list_entities(
        &self,
        bank: &str,
        query: Option<&str>,
        page: Page,
    ) -> Result<Vec<Entity>> {
        let bank = bank.to_string();
        let q = query.map(name_key).filter(|q| !q.is_empty());
        self.read(move |c| {
            let mut p = vec![Value::Text(bank.clone())];
            let cond = match q {
                Some(q) => {
                    p.push(Value::Text(q));
                    "AND EXISTS (SELECT 1 FROM entity_names n WHERE n.entity_id = e.id AND instr(n.name_lower, ?) > 0)"
                }
                None => "",
            };
            p.push(Value::Integer(lim(page.limit)));
            p.push(Value::Integer(lim(page.offset)));
            c.prepare(&format!(
                "SELECT {ENTITY_COLS} FROM entities e WHERE e.bank_id = ? {cond} \
                 ORDER BY e.mention_count DESC, e.name, e.id LIMIT ? OFFSET ?"
            ))
            .db()?
            .query_map(params_from_iter(p), entity_row)
            .db()?
            .collect::<rusqlite::Result<_>>()
            .db()
        })
        .await
    }

    async fn memories_for_entities(
        &self,
        bank: &str,
        entity_ids: &[Uuid],
        filter: &MemoryFilter,
        k: usize,
    ) -> Result<Vec<ScoredId>> {
        if entity_ids.is_empty() || k == 0 {
            return Ok(Vec::new());
        }
        let bank = bank.to_string();
        let filter = filter.clone();
        let ids = ids_json(entity_ids)?;
        self.read(move |c| {
            let mut p = vec![Value::Text(bank), Value::Text(ids)];
            let w = filter_sql(&filter, "m", &mut p)?;
            p.push(Value::Integer(lim(k)));
            let sql = format!(
                "SELECT m.id, COUNT(*) AS c FROM memory_entities me JOIN memories m ON m.id = me.memory_id \
                 WHERE m.bank_id = ? AND me.entity_id IN (SELECT DISTINCT value FROM json_each(?)) AND {w} \
                 GROUP BY m.id ORDER BY c DESC, m.mentioned_at DESC, m.id LIMIT ?"
            );
            scored(c, &sql, p, false)
        })
        .await
    }

    async fn related_entities(
        &self,
        bank: &str,
        entity_id: Uuid,
        k: usize,
    ) -> Result<Vec<(Entity, u32)>> {
        if k == 0 {
            return Ok(Vec::new());
        }
        let bank = bank.to_string();
        self.read(move |c| {
            let sql = format!(
                "SELECT {ENTITY_COLS}, COUNT(*) AS c FROM memory_entities a \
                 JOIN memory_entities b ON b.memory_id = a.memory_id AND b.entity_id <> a.entity_id \
                 JOIN entities e ON e.id = b.entity_id \
                 WHERE a.entity_id = ? AND e.bank_id = ? \
                 GROUP BY e.id ORDER BY c DESC, e.mention_count DESC, e.name, e.id LIMIT ?"
            );
            c.prepare(&sql)
                .db()?
                .query_map(params![entity_id.to_string(), bank, lim(k)], |r| {
                    Ok((entity_row(r)?, r.get::<_, i64>(9)?.clamp(0, u32::MAX as i64) as u32))
                })
                .db()?
                .collect::<rusqlite::Result<_>>()
                .db()
        })
        .await
    }

    async fn entity_graph(&self, bank: &str, limit: usize) -> Result<EntityGraph> {
        if limit == 0 {
            return Ok(EntityGraph::default());
        }
        let bank = bank.to_string();
        self.read(move |c| {
            let ents: Vec<Entity> = c
                .prepare(&format!(
                    "SELECT {ENTITY_COLS} FROM entities e WHERE e.bank_id = ? \
                     ORDER BY e.mention_count DESC, e.name, e.id LIMIT ?"
                ))
                .db()?
                .query_map(params![bank, lim(limit)], entity_row)
                .db()?
                .collect::<rusqlite::Result<_>>()
                .db()?;
            let ids: Vec<Uuid> = ents.iter().map(|e| e.id).collect();
            let j = ids_json(&ids)?;
            let raw: Vec<(String, String, i64)> = c
                .prepare(
                    "SELECT a.entity_id, b.entity_id, COUNT(*) FROM memory_entities a \
                     JOIN memory_entities b ON b.memory_id = a.memory_id AND a.entity_id < b.entity_id \
                     WHERE a.entity_id IN (SELECT value FROM json_each(?1)) \
                       AND b.entity_id IN (SELECT value FROM json_each(?1)) \
                     GROUP BY a.entity_id, b.entity_id ORDER BY COUNT(*) DESC, a.entity_id, b.entity_id",
                )
                .db()?
                .query_map([j], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .db()?
                .collect::<rusqlite::Result<_>>()
                .db()?;
            let edges = raw
                .into_iter()
                .map(|(a, b, n)| {
                    Ok(GraphEdge { source: parse_uuid(&a)?, target: parse_uuid(&b)?, weight: n.clamp(0, u32::MAX as i64) as u32 })
                })
                .collect::<Result<Vec<_>>>()?;
            let nodes = ents
                .into_iter()
                .map(|e| GraphNode { id: e.id, label: e.name, entity_type: e.entity_type, count: e.mention_count })
                .collect();
            Ok(EntityGraph { nodes, edges })
        })
        .await
    }

    // -- links -------------------------------------------------------------

    async fn add_links(&self, bank: &str, links: &[MemoryLink]) -> Result<()> {
        if links.is_empty() {
            return Ok(());
        }
        let bank = bank.to_string();
        let links = links.to_vec();
        self.write(move |tx, _| {
            let mut stmt = tx
                .prepare_cached(
                    "INSERT INTO memory_links (bank_id, src, dst, kind, weight) \
                     SELECT ?1, ?2, ?3, ?4, ?5 \
                     WHERE EXISTS (SELECT 1 FROM memories WHERE id = ?2 AND bank_id = ?1) \
                       AND EXISTS (SELECT 1 FROM memories WHERE id = ?3 AND bank_id = ?1) \
                     ON CONFLICT(src, dst, kind) DO UPDATE SET weight = MAX(weight, excluded.weight)",
                )
                .db()?;
            for l in &links {
                if l.src == l.dst || l.weight.is_nan() {
                    continue;
                }
                stmt.execute(params![bank, l.src.to_string(), l.dst.to_string(), l.kind.as_str(), l.weight as f64]).db()?;
            }
            Ok(())
        })
        .await
    }

    async fn neighbors(&self, bank: &str, ids: &[Uuid], k: usize) -> Result<Vec<MemoryLink>> {
        if ids.is_empty() || k == 0 {
            return Ok(Vec::new());
        }
        let bank = bank.to_string();
        let j = ids_json(ids)?;
        self.read(move |c| {
            c.prepare(
                "SELECT src, dst, kind, weight FROM memory_links WHERE bank_id = ?1 \
                 AND (src IN (SELECT value FROM json_each(?2)) OR dst IN (SELECT value FROM json_each(?2))) \
                 ORDER BY weight DESC, src, dst, kind LIMIT ?3",
            )
            .db()?
            .query_map(params![bank, j, lim(k)], link_row)
            .db()?
            .collect::<rusqlite::Result<_>>()
            .db()
        })
        .await
    }

    // -- history -----------------------------------------------------------

    async fn add_history(&self, event: &HistoryEvent) -> Result<()> {
        let h = event.clone();
        self.write(move |tx, _| {
            tx.execute(
                "INSERT INTO history (id, bank_id, memory_id, action, old_text, new_text, actor, created_at) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    h.id.to_string(),
                    h.bank_id,
                    h.memory_id.to_string(),
                    action_str(h.action),
                    h.old_text,
                    h.new_text,
                    h.actor,
                    ts(&h.created_at)
                ],
            )
            .db()?;
            Ok(())
        })
        .await
    }

    async fn history(&self, bank: &str, memory_id: Uuid) -> Result<Vec<HistoryEvent>> {
        let bank = bank.to_string();
        self.read(move |c| {
            c.prepare(&format!(
                "SELECT {HISTORY_COLS} FROM history WHERE bank_id = ? AND memory_id = ? ORDER BY created_at, seq"
            ))
            .db()?
            .query_map(params![bank, memory_id.to_string()], history_row)
            .db()?
            .collect::<rusqlite::Result<_>>()
            .db()
        })
        .await
    }

    // -- mental models -----------------------------------------------------

    async fn upsert_mental_model(&self, model: &MentalModel) -> Result<()> {
        let mm = model.clone();
        self.write(move |tx, _| {
            let prev: Option<String> = tx
                .query_row("SELECT bank_id FROM mental_models WHERE id = ?", [mm.id.to_string()], |r| r.get(0))
                .optional()
                .db()?;
            if let Some(pb) = prev
                && pb != mm.bank_id {
                    return Err(Error::Conflict(format!("mental model {} belongs to bank {pb:?}", mm.id)));
                }
            tx.execute(
                "INSERT INTO mental_models (id, bank_id, name, question, content, source_ids, auto_refresh, stale, \
                 filter, last_refreshed_at, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
                 ON CONFLICT(id) DO UPDATE SET name = excluded.name, question = excluded.question, \
                 content = excluded.content, source_ids = excluded.source_ids, auto_refresh = excluded.auto_refresh, \
                 stale = excluded.stale, filter = excluded.filter, last_refreshed_at = excluded.last_refreshed_at, \
                 created_at = excluded.created_at, updated_at = excluded.updated_at",
                params![
                    mm.id.to_string(),
                    mm.bank_id,
                    mm.name,
                    mm.question,
                    mm.content,
                    to_json(&mm.source_ids)?,
                    mm.auto_refresh as i64,
                    mm.stale as i64,
                    to_json(&mm.filter)?,
                    ts_opt(&mm.last_refreshed_at),
                    ts(&mm.created_at),
                    ts(&mm.updated_at)
                ],
            )
            .db()?;
            Ok(())
        })
        .await
    }

    async fn get_mental_model(&self, bank: &str, id: Uuid) -> Result<Option<MentalModel>> {
        let bank = bank.to_string();
        self.read(move |c| {
            c.query_row(
                &format!("SELECT {MM_COLS} FROM mental_models WHERE bank_id = ? AND id = ?"),
                params![bank, id.to_string()],
                mental_model_row,
            )
            .optional()
            .db()
        })
        .await
    }

    async fn list_mental_models(&self, bank: &str) -> Result<Vec<MentalModel>> {
        let bank = bank.to_string();
        self.read(move |c| {
            c.prepare(&format!(
                "SELECT {MM_COLS} FROM mental_models WHERE bank_id = ? ORDER BY created_at, id"
            ))
            .db()?
            .query_map([bank], mental_model_row)
            .db()?
            .collect::<rusqlite::Result<_>>()
            .db()
        })
        .await
    }

    async fn delete_mental_model(&self, bank: &str, id: Uuid) -> Result<bool> {
        let bank = bank.to_string();
        self.write(move |tx, _| {
            Ok(tx
                .execute(
                    "DELETE FROM mental_models WHERE bank_id = ? AND id = ?",
                    params![bank, id.to_string()],
                )
                .db()?
                > 0)
        })
        .await
    }

    async fn mark_mental_models_stale(&self, bank: &str) -> Result<()> {
        let bank = bank.to_string();
        self.write(move |tx, _| {
            tx.execute(
                "UPDATE mental_models SET stale = 1 WHERE bank_id = ? AND auto_refresh = 1",
                [bank],
            )
            .db()?;
            Ok(())
        })
        .await
    }
}
