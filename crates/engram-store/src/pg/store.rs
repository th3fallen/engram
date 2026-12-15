//! `impl Store for PostgresStore`.

use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use chrono::Utc;
use deadpool_postgres::GenericClient;
use engram_types::{
    Bank, BankStats, Document, Entity, EntityGraph, Error, GraphEdge, GraphNode, HistoryEvent,
    Memory, MemoryFilter, MemoryKind, MemoryLink, MemoryPatch, MentalModel, NewMemory, Page,
    Result, ScoredId, Store,
};
use pgvector::Vector;
use uuid::Uuid;

use super::rows::*;
use super::{Params, PgResult, PostgresStore, TS_CONFIG, filter_sql, fts_refresh, ts_query};
use crate::codec::{lim, name_key, ts, ts_opt};

// ---------------------------------------------------------------------------
// helpers (generic over a pooled client or a transaction)
// ---------------------------------------------------------------------------

/// Fills `Memory.entities` with canonical names of linked entities (link order).
async fn attach_entities<C: GenericClient>(c: &C, mems: &mut [Memory]) -> Result<()> {
    if mems.is_empty() {
        return Ok(());
    }
    let ids: Vec<Uuid> = mems.iter().map(|m| m.id).collect();
    let rows = c
        .query(
            "SELECT me.memory_id, e.name FROM memory_entities me JOIN entities e ON e.id = me.entity_id \
             WHERE me.memory_id = ANY($1) ORDER BY me.memory_id, me.pos",
            &[&ids],
        )
        .await
        .db()?;
    let mut by_mem: HashMap<Uuid, Vec<String>> = HashMap::new();
    for r in rows {
        by_mem.entry(r.get(0)).or_default().push(r.get(1));
    }
    for m in mems.iter_mut() {
        if let Some(names) = by_mem.remove(&m.id) {
            m.entities = names;
        }
    }
    Ok(())
}

/// `SELECT … FROM memories m WHERE {where_sql} {tail}` with entities attached.
async fn load_memories<C: GenericClient>(c: &C, where_sql: &str, p: &Params, tail: &str) -> Result<Vec<Memory>> {
    let sql = format!("SELECT {MEM_COLS} FROM memories m WHERE {where_sql} {tail}");
    let rows = c.query(&sql, &p.refs()).await.db()?;
    let mut mems = rows.iter().map(memory_row).collect::<Result<Vec<_>>>()?;
    attach_entities(c, &mut mems).await?;
    Ok(mems)
}

async fn load_memory<C: GenericClient>(c: &C, bank: &str, id: Uuid) -> Result<Option<Memory>> {
    let mut p = Params::default();
    let w = format!("m.bank_id = {} AND m.id = {}", p.bind(bank.to_string()), p.bind(id));
    Ok(load_memories(c, &w, &p, "").await?.pop())
}

/// Links `entity_ids` (deduplicated, order kept) to a memory. Entities not in `already` get
/// their mention_count / last_seen bumped. Errors if an entity does not exist in the bank.
async fn link_entities<C: GenericClient>(
    c: &C,
    bank: &str,
    memory_id: Uuid,
    entity_ids: &[Uuid],
    seen_at: &str,
    already: &HashSet<Uuid>,
) -> Result<()> {
    let ins = c
        .prepare_cached(
            "INSERT INTO memory_entities (memory_id, entity_id, pos) \
             SELECT $1::uuid, id, $2::int4 FROM entities WHERE id = $3 AND bank_id = $4",
        )
        .await
        .db()?;
    let bump = c
        .prepare_cached(
            "UPDATE entities SET mention_count = mention_count + 1, last_seen = GREATEST(last_seen, $1) WHERE id = $2",
        )
        .await
        .db()?;
    let mut done = HashSet::new();
    for eid in entity_ids {
        if !done.insert(*eid) {
            continue;
        }
        let pos = done.len() as i32;
        let n = c.execute(&ins, &[&memory_id, &pos, eid, &bank]).await.db()?;
        if n == 0 {
            return Err(Error::Invalid(format!("entity {eid} does not exist in bank {bank:?}")));
        }
        if !already.contains(eid) {
            c.execute(&bump, &[&seen_at, eid]).await.db()?;
        }
    }
    Ok(())
}

async fn upsert_embedding<C: GenericClient>(c: &C, bank: &str, id: Uuid, v: &[f32]) -> Result<()> {
    c.execute(
        "INSERT INTO memory_embeddings (memory_id, bank_id, dim, vector) VALUES ($1, $2, $3, $4) \
         ON CONFLICT (memory_id) DO UPDATE SET dim = EXCLUDED.dim, vector = EXCLUDED.vector",
        &[&id, &bank, &(v.len() as i32), &Vector::from(v.to_vec())],
    )
    .await
    .db()?;
    Ok(())
}

async fn insert_memory<C: GenericClient>(c: &C, item: &NewMemory) -> Result<()> {
    let m = &item.memory;
    if m.bank_id.is_empty() {
        return Err(Error::Invalid("memory.bank_id is empty".into()));
    }
    c.execute(
        "INSERT INTO memories (id, bank_id, kind, text, context, user_id, agent_id, run_id, document_id, \
         occurred_start, occurred_end, mentioned_at, confidence, proof_count, evidence, tags, metadata, consolidated, \
         created_at, updated_at) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20)",
        &[
            &m.id,
            &m.bank_id,
            &m.kind.as_str(),
            &m.text,
            &m.context,
            &m.user_id,
            &m.agent_id,
            &m.run_id,
            &m.document_id,
            &ts_opt(&m.occurred_start),
            &ts_opt(&m.occurred_end),
            &ts(&m.mentioned_at),
            &m.confidence.map(|c| c as f64),
            &(m.proof_count as i64),
            &to_jsonb(&m.evidence)?,
            &to_jsonb(&m.tags)?,
            &to_jsonb(&m.metadata)?,
            &m.consolidated,
            &ts(&m.created_at),
            &ts(&m.updated_at),
        ],
    )
    .await
    .map_err(|e| match super::pg_err(e) {
        Error::Conflict(_) => Error::Conflict(format!("memory {} already exists", m.id)),
        other => other,
    })?;
    if !item.embedding.is_empty() {
        upsert_embedding(c, &m.bank_id, m.id, &item.embedding).await?;
    }
    link_entities(c, &m.bank_id, m.id, &item.entity_ids, &ts(&m.mentioned_at), &HashSet::new()).await?;
    fts_refresh(c, m.id).await
}

/// Deletes all memories of `bank` matching `where_sql` (embeddings, entity links and memory
/// links cascade); returns how many.
async fn delete_where<C: GenericClient>(c: &C, bank: &str, where_sql: &str, mut p: Params) -> Result<u64> {
    let b = p.bind(bank.to_string());
    let sql = format!("DELETE FROM memories m WHERE m.bank_id = {b} AND ({where_sql})");
    c.execute(&sql, &p.refs()).await.db()
}

async fn count<C: GenericClient>(c: &C, sql: &str, bank: &str) -> Result<u64> {
    let n: i64 = c.query_one(sql, &[&bank]).await.db()?.get(0);
    Ok(n.max(0) as u64)
}

/// Cosine distance expression against `$q`, or a constant when the query has zero norm (the
/// SQLite backend scores every candidate 0 in that case).
fn cosine_dist(col: &str, q: &[f32], p: &mut Params) -> String {
    let norm: f32 = q.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 0.0 && norm.is_finite() {
        format!("({col} <=> {})", p.bind(Vector::from(q.to_vec())))
    } else {
        "1::float8".into()
    }
}

fn similarity(d: f64) -> f32 {
    let s = (1.0 - d) as f32;
    if s.is_nan() { 0.0 } else { s }
}

// ---------------------------------------------------------------------------

#[async_trait]
impl Store for PostgresStore {
    // -- meta --------------------------------------------------------------

    async fn get_meta(&self, key: &str) -> Result<Option<String>> {
        let c = self.client().await?;
        Ok(c.query_opt("SELECT value FROM meta WHERE key = $1", &[&key]).await.db()?.map(|r| r.get(0)))
    }

    async fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        let c = self.client().await?;
        c.execute(
            "INSERT INTO meta (key, value) VALUES ($1, $2) ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value",
            &[&key, &value],
        )
        .await
        .db()?;
        Ok(())
    }

    // -- banks -------------------------------------------------------------

    async fn upsert_bank(&self, b: &Bank) -> Result<()> {
        if !Bank::valid_id(&b.id) {
            return Err(Error::Invalid(format!("invalid bank id {:?}", b.id)));
        }
        let c = self.client().await?;
        c.execute(
            "INSERT INTO banks (id, name, background, disposition, metadata, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (id) DO UPDATE SET name = EXCLUDED.name, \
             background = EXCLUDED.background, disposition = EXCLUDED.disposition, \
             metadata = EXCLUDED.metadata, updated_at = EXCLUDED.updated_at",
            &[
                &b.id,
                &b.name,
                &b.background,
                &to_jsonb(&b.disposition)?,
                &to_jsonb(&b.metadata)?,
                &ts(&b.created_at),
                &ts(&b.updated_at),
            ],
        )
        .await
        .db()?;
        Ok(())
    }

    async fn get_bank(&self, id: &str) -> Result<Option<Bank>> {
        let c = self.client().await?;
        let sql = format!("SELECT {BANK_COLS} FROM banks WHERE id = $1");
        c.query_opt(&sql, &[&id]).await.db()?.as_ref().map(bank_row).transpose()
    }

    async fn list_banks(&self) -> Result<Vec<Bank>> {
        let c = self.client().await?;
        let sql = format!("SELECT {BANK_COLS} FROM banks ORDER BY created_at, id");
        c.query(&sql, &[]).await.db()?.iter().map(bank_row).collect()
    }

    async fn delete_bank(&self, id: &str) -> Result<bool> {
        let mut c = self.client().await?;
        let tx = c.transaction().await.db()?;
        let mut n = 0u64;
        for sql in [
            "DELETE FROM memory_links WHERE bank_id = $1",
            "DELETE FROM memories WHERE bank_id = $1",
            "DELETE FROM entity_names WHERE bank_id = $1",
            "DELETE FROM entities WHERE bank_id = $1",
            "DELETE FROM documents WHERE bank_id = $1",
            "DELETE FROM history WHERE bank_id = $1",
            "DELETE FROM mental_models WHERE bank_id = $1",
            "DELETE FROM banks WHERE id = $1",
        ] {
            n += tx.execute(sql, &[&id]).await.db()?;
        }
        tx.commit().await.db()?;
        Ok(n > 0)
    }

    async fn bank_stats(&self, id: &str) -> Result<BankStats> {
        let c = self.client().await?;
        let mut s = BankStats::default();
        for k in MemoryKind::ALL {
            s.memories_by_kind.insert(k.as_str().to_string(), 0);
        }
        for r in c
            .query("SELECT kind, COUNT(*) FROM memories WHERE bank_id = $1 GROUP BY kind", &[&id])
            .await
            .db()?
        {
            let k: String = r.get(0);
            let n = r.get::<_, i64>(1).max(0) as u64;
            s.memories_by_kind.insert(k, n);
            s.total_memories += n;
        }
        s.entities = count(&c, "SELECT COUNT(*) FROM entities WHERE bank_id = $1", id).await?;
        s.documents = count(&c, "SELECT COUNT(*) FROM documents WHERE bank_id = $1", id).await?;
        s.links = count(&c, "SELECT COUNT(*) FROM memory_links WHERE bank_id = $1", id).await?;
        s.mental_models = count(&c, "SELECT COUNT(*) FROM mental_models WHERE bank_id = $1", id).await?;
        s.unconsolidated = count(
            &c,
            "SELECT COUNT(*) FROM memories WHERE bank_id = $1 AND NOT consolidated AND kind IN ('world', 'experience')",
            id,
        )
        .await?;
        Ok(s)
    }

    // -- documents ---------------------------------------------------------

    async fn upsert_document(&self, d: &Document) -> Result<()> {
        let c = self.client().await?;
        c.execute(
            "INSERT INTO documents (bank_id, id, content, context, metadata, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (bank_id, id) DO UPDATE SET content = EXCLUDED.content, \
             context = EXCLUDED.context, metadata = EXCLUDED.metadata, updated_at = EXCLUDED.updated_at",
            &[
                &d.bank_id,
                &d.id,
                &d.content,
                &d.context,
                &to_jsonb(&d.metadata)?,
                &ts(&d.created_at),
                &ts(&d.updated_at),
            ],
        )
        .await
        .db()?;
        Ok(())
    }

    async fn get_document(&self, bank: &str, id: &str) -> Result<Option<Document>> {
        let c = self.client().await?;
        let sql = format!("SELECT {DOC_COLS} FROM documents WHERE bank_id = $1 AND id = $2");
        c.query_opt(&sql, &[&bank, &id]).await.db()?.as_ref().map(document_row).transpose()
    }

    async fn list_documents(&self, bank: &str, page: Page) -> Result<Vec<Document>> {
        let c = self.client().await?;
        let sql = format!(
            "SELECT {DOC_COLS} FROM documents WHERE bank_id = $1 ORDER BY created_at DESC, id LIMIT $2 OFFSET $3"
        );
        c.query(&sql, &[&bank, &lim(page.limit), &lim(page.offset)])
            .await
            .db()?
            .iter()
            .map(document_row)
            .collect()
    }

    async fn delete_document(&self, bank: &str, id: &str) -> Result<bool> {
        let mut c = self.client().await?;
        let tx = c.transaction().await.db()?;
        let mut p = Params::default();
        let w = format!("m.document_id = {}", p.bind(id.to_string()));
        let n = delete_where(&tx, bank, &w, p).await?;
        let d = tx.execute("DELETE FROM documents WHERE bank_id = $1 AND id = $2", &[&bank, &id]).await.db()?;
        tx.commit().await.db()?;
        Ok(d > 0 || n > 0)
    }

    // -- memories ----------------------------------------------------------

    async fn insert_memories(&self, items: &[NewMemory]) -> Result<()> {
        if items.is_empty() {
            return Ok(());
        }
        let mut c = self.client().await?;
        let tx = c.transaction().await.db()?;
        for item in items {
            insert_memory(&tx, item).await?;
        }
        tx.commit().await.db()?;
        Ok(())
    }

    async fn get_memory(&self, bank: &str, id: Uuid) -> Result<Option<Memory>> {
        let c = self.client().await?;
        load_memory(&c, bank, id).await
    }

    async fn get_memories(&self, bank: &str, ids: &[Uuid]) -> Result<Vec<Memory>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let c = self.client().await?;
        let mut p = Params::default();
        let w = format!("m.bank_id = {} AND m.id = ANY({})", p.bind(bank.to_string()), p.bind(ids.to_vec()));
        let found = load_memories(&c, &w, &p, "").await?;
        let by_id: HashMap<Uuid, Memory> = found.into_iter().map(|m| (m.id, m)).collect();
        Ok(ids.iter().filter_map(|id| by_id.get(id).cloned()).collect())
    }

    async fn update_memory(&self, bank: &str, id: Uuid, patch: &MemoryPatch) -> Result<Memory> {
        let mut c = self.client().await?;
        let tx = c.transaction().await.db()?;
        let locked = tx
            .query_opt("SELECT 1 FROM memories WHERE bank_id = $1 AND id = $2 FOR UPDATE", &[&bank, &id])
            .await
            .db()?;
        if locked.is_none() {
            return Err(Error::NotFound(format!("memory {id}")));
        }
        let mut m = load_memory(&tx, bank, id).await?.ok_or_else(|| Error::NotFound(format!("memory {id}")))?;
        let patch = patch.clone();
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
            "UPDATE memories SET kind = $1, text = $2, context = $3, occurred_start = $4, occurred_end = $5, \
             mentioned_at = $6, confidence = $7, proof_count = $8, evidence = $9, tags = $10, metadata = $11, \
             consolidated = $12, updated_at = $13 WHERE id = $14",
            &[
                &m.kind.as_str(),
                &m.text,
                &m.context,
                &ts_opt(&m.occurred_start),
                &ts_opt(&m.occurred_end),
                &ts(&m.mentioned_at),
                &m.confidence.map(|c| c as f64),
                &(m.proof_count as i64),
                &to_jsonb(&m.evidence)?,
                &to_jsonb(&m.tags)?,
                &to_jsonb(&m.metadata)?,
                &m.consolidated,
                &ts(&m.updated_at),
                &id,
            ],
        )
        .await
        .db()?;
        if let Some(e) = &patch.embedding {
            if e.is_empty() {
                tx.execute("DELETE FROM memory_embeddings WHERE memory_id = $1", &[&id]).await.db()?;
            } else {
                upsert_embedding(&tx, bank, id, e).await?;
            }
        }
        if let Some(eids) = &patch.entity_ids {
            let old: HashSet<Uuid> = tx
                .query("SELECT entity_id FROM memory_entities WHERE memory_id = $1", &[&id])
                .await
                .db()?
                .iter()
                .map(|r| r.get(0))
                .collect();
            tx.execute("DELETE FROM memory_entities WHERE memory_id = $1", &[&id]).await.db()?;
            link_entities(&tx, bank, id, eids, &ts(&m.mentioned_at), &old).await?;
        }
        fts_refresh(&tx, id).await?;
        let out = load_memory(&tx, bank, id).await?.ok_or_else(|| Error::NotFound(format!("memory {id}")))?;
        tx.commit().await.db()?;
        Ok(out)
    }

    async fn delete_memory(&self, bank: &str, id: Uuid) -> Result<bool> {
        let c = self.client().await?;
        Ok(c.execute("DELETE FROM memories WHERE bank_id = $1 AND id = $2", &[&bank, &id]).await.db()? > 0)
    }

    async fn delete_memories(&self, bank: &str, filter: &MemoryFilter) -> Result<u64> {
        let c = self.client().await?;
        let mut p = Params::default();
        let w = filter_sql(filter, &mut p)?;
        delete_where(&c, bank, &w, p).await
    }

    async fn list_memories(&self, bank: &str, filter: &MemoryFilter, page: Page) -> Result<Vec<Memory>> {
        let c = self.client().await?;
        let mut p = Params::default();
        let b = p.bind(bank.to_string());
        let w = filter_sql(filter, &mut p)?;
        let tail = format!(
            "ORDER BY m.mentioned_at DESC, m.created_at DESC, m.id DESC LIMIT {} OFFSET {}",
            p.bind(lim(page.limit)),
            p.bind(lim(page.offset))
        );
        load_memories(&c, &format!("m.bank_id = {b} AND {w}"), &p, &tail).await
    }

    async fn count_memories(&self, bank: &str, filter: &MemoryFilter) -> Result<u64> {
        let c = self.client().await?;
        let mut p = Params::default();
        let b = p.bind(bank.to_string());
        let w = filter_sql(filter, &mut p)?;
        let sql = format!("SELECT COUNT(*) FROM memories m WHERE m.bank_id = {b} AND {w}");
        let n: i64 = c.query_one(&sql, &p.refs()).await.db()?.get(0);
        Ok(n.max(0) as u64)
    }

    async fn get_embedding(&self, bank: &str, id: Uuid) -> Result<Option<Vec<f32>>> {
        let c = self.client().await?;
        let row = c
            .query_opt(
                "SELECT e.vector FROM memory_embeddings e JOIN memories m ON m.id = e.memory_id \
                 WHERE m.bank_id = $1 AND m.id = $2",
                &[&bank, &id],
            )
            .await
            .db()?;
        Ok(row.map(|r| r.get::<_, Vector>(0).to_vec()))
    }

    // -- search ------------------------------------------------------------

    async fn vector_search(&self, bank: &str, query: &[f32], filter: &MemoryFilter, k: usize) -> Result<Vec<ScoredId>> {
        if k == 0 || query.is_empty() {
            return Ok(Vec::new());
        }
        let c = self.client().await?;
        let mut p = Params::default();
        let d = cosine_dist("e.vector", query, &mut p);
        let b = p.bind(bank.to_string());
        let dim = p.bind(query.len() as i32);
        let w = filter_sql(filter, &mut p)?;
        let k = p.bind(lim(k));
        // The dimension check comes first so `<=>` never sees mismatched vectors.
        let sql = format!(
            "SELECT m.id, {d} AS d FROM memory_embeddings e JOIN memories m ON m.id = e.memory_id \
             WHERE e.bank_id = {b} AND e.dim = {dim} AND m.bank_id = {b} AND {w} ORDER BY d, m.id LIMIT {k}"
        );
        let rows = c.query(&sql, &p.refs()).await.db()?;
        Ok(rows.iter().map(|r| ScoredId { id: r.get(0), score: similarity(r.get(1)) }).collect())
    }

    async fn keyword_search(&self, bank: &str, query: &str, filter: &MemoryFilter, k: usize) -> Result<Vec<ScoredId>> {
        let Some(q) = ts_query(query) else {
            return Ok(Vec::new());
        };
        if k == 0 {
            return Ok(Vec::new());
        }
        let c = self.client().await?;
        let mut p = Params::default();
        let qp = p.bind(q);
        let b = p.bind(bank.to_string());
        let w = filter_sql(filter, &mut p)?;
        let k = p.bind(lim(k));
        // Weights {D, C, B, A}: text (A) 1.0, entity names (B) 0.6, context (C) 0.4.
        let sql = format!(
            "SELECT m.id, ts_rank('{{0.1, 0.4, 0.6, 1.0}}'::float4[], m.fts, q) AS r \
             FROM memories m, to_tsquery('{TS_CONFIG}', {qp}) q \
             WHERE m.bank_id = {b} AND m.fts @@ q AND {w} ORDER BY r DESC, m.id LIMIT {k}"
        );
        let rows = c.query(&sql, &p.refs()).await.db()?;
        Ok(rows.iter().map(|r| ScoredId { id: r.get(0), score: r.get::<_, f32>(1) }).collect())
    }

    // -- entities ----------------------------------------------------------

    async fn upsert_entity(&self, e: &Entity, embedding: Option<&[f32]>) -> Result<()> {
        let emb = embedding.filter(|v| !v.is_empty()).map(|v| Vector::from(v.to_vec()));
        let mut c = self.client().await?;
        let tx = c.transaction().await.db()?;
        let prev: Option<(String, String)> = tx
            .query_opt("SELECT bank_id, name FROM entities WHERE id = $1 FOR UPDATE", &[&e.id])
            .await
            .db()?
            .map(|r| (r.get(0), r.get(1)));
        if let Some((pb, _)) = &prev
            && *pb != e.bank_id
        {
            return Err(Error::Conflict(format!("entity {} belongs to bank {pb:?}", e.id)));
        }
        tx.execute(
            "INSERT INTO entities (id, bank_id, name, entity_type, aliases, mention_count, first_seen, last_seen, \
             metadata, embedding) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) ON CONFLICT (id) DO UPDATE SET \
             name = EXCLUDED.name, entity_type = EXCLUDED.entity_type, aliases = EXCLUDED.aliases, \
             mention_count = EXCLUDED.mention_count, first_seen = EXCLUDED.first_seen, \
             last_seen = EXCLUDED.last_seen, metadata = EXCLUDED.metadata, \
             embedding = COALESCE(EXCLUDED.embedding, entities.embedding)",
            &[
                &e.id,
                &e.bank_id,
                &e.name,
                &e.entity_type,
                &to_jsonb(&e.aliases)?,
                &(e.mention_count as i64),
                &ts(&e.first_seen),
                &ts(&e.last_seen),
                &to_jsonb(&e.metadata)?,
                &emb,
            ],
        )
        .await
        .db()?;
        tx.execute("DELETE FROM entity_names WHERE entity_id = $1", &[&e.id]).await.db()?;
        let ins = tx
            .prepare_cached(
                "INSERT INTO entity_names (entity_id, bank_id, name_lower, is_alias) VALUES ($1, $2, $3, $4) \
                 ON CONFLICT DO NOTHING",
            )
            .await
            .db()?;
        let names = std::iter::once((&e.name, false)).chain(e.aliases.iter().map(|a| (a, true)));
        for (n, is_alias) in names {
            let key = name_key(n);
            if !key.is_empty() {
                tx.execute(&ins, &[&e.id, &e.bank_id, &key, &is_alias]).await.db()?;
            }
        }
        if let Some((_, old_name)) = prev
            && old_name != e.name
        {
            let ids: Vec<Uuid> = tx
                .query("SELECT memory_id FROM memory_entities WHERE entity_id = $1", &[&e.id])
                .await
                .db()?
                .iter()
                .map(|r| r.get(0))
                .collect();
            for id in ids {
                fts_refresh(&tx, id).await?;
            }
        }
        tx.commit().await.db()?;
        Ok(())
    }

    async fn get_entity(&self, bank: &str, id: Uuid) -> Result<Option<Entity>> {
        let c = self.client().await?;
        let sql = format!("SELECT {ENTITY_COLS} FROM entities e WHERE e.bank_id = $1 AND e.id = $2");
        c.query_opt(&sql, &[&bank, &id]).await.db()?.as_ref().map(entity_row).transpose()
    }

    async fn find_entity(&self, bank: &str, name: &str) -> Result<Option<Entity>> {
        let key = name_key(name);
        if key.is_empty() {
            return Ok(None);
        }
        let c = self.client().await?;
        let sql = format!(
            "SELECT {ENTITY_COLS} FROM entity_names n JOIN entities e ON e.id = n.entity_id \
             WHERE n.bank_id = $1 AND n.name_lower = $2 \
             ORDER BY n.is_alias ASC, e.mention_count DESC, e.id LIMIT 1"
        );
        c.query_opt(&sql, &[&bank, &key]).await.db()?.as_ref().map(entity_row).transpose()
    }

    async fn search_entities(&self, bank: &str, query: &[f32], k: usize) -> Result<Vec<(Entity, f32)>> {
        if k == 0 || query.is_empty() {
            return Ok(Vec::new());
        }
        let c = self.client().await?;
        let mut p = Params::default();
        let d = cosine_dist("e.embedding", query, &mut p);
        let sql = format!(
            "SELECT {ENTITY_COLS}, {d} AS d FROM entities e \
             WHERE e.bank_id = {} AND e.embedding IS NOT NULL AND vector_dims(e.embedding) = {} \
             ORDER BY d, e.id LIMIT {}",
            p.bind(bank.to_string()),
            p.bind(query.len() as i32),
            p.bind(lim(k))
        );
        let rows = c.query(&sql, &p.refs()).await.db()?;
        rows.iter().map(|r| Ok((entity_row(r)?, similarity(r.get(9))))).collect()
    }

    async fn list_entities(&self, bank: &str, query: Option<&str>, page: Page) -> Result<Vec<Entity>> {
        let q = query.map(name_key).filter(|q| !q.is_empty());
        let c = self.client().await?;
        let mut p = Params::default();
        let b = p.bind(bank.to_string());
        let cond = match q {
            Some(q) => format!(
                "AND EXISTS (SELECT 1 FROM entity_names n WHERE n.entity_id = e.id AND strpos(n.name_lower, {}) > 0)",
                p.bind(q)
            ),
            None => String::new(),
        };
        let sql = format!(
            "SELECT {ENTITY_COLS} FROM entities e WHERE e.bank_id = {b} {cond} \
             ORDER BY e.mention_count DESC, e.name, e.id LIMIT {} OFFSET {}",
            p.bind(lim(page.limit)),
            p.bind(lim(page.offset))
        );
        c.query(&sql, &p.refs()).await.db()?.iter().map(entity_row).collect()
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
        let c = self.client().await?;
        let mut p = Params::default();
        let b = p.bind(bank.to_string());
        let ids = p.bind(entity_ids.to_vec());
        let w = filter_sql(filter, &mut p)?;
        let sql = format!(
            "SELECT m.id, COUNT(*) AS c FROM memory_entities me JOIN memories m ON m.id = me.memory_id \
             WHERE m.bank_id = {b} AND me.entity_id = ANY({ids}) AND {w} \
             GROUP BY m.id ORDER BY c DESC, m.mentioned_at DESC, m.id LIMIT {}",
            p.bind(lim(k))
        );
        let rows = c.query(&sql, &p.refs()).await.db()?;
        Ok(rows.iter().map(|r| ScoredId { id: r.get(0), score: r.get::<_, i64>(1) as f32 }).collect())
    }

    async fn related_entities(&self, bank: &str, entity_id: Uuid, k: usize) -> Result<Vec<(Entity, u32)>> {
        if k == 0 {
            return Ok(Vec::new());
        }
        let c = self.client().await?;
        let sql = format!(
            "SELECT {ENTITY_COLS}, COUNT(*) AS c FROM memory_entities a \
             JOIN memory_entities b ON b.memory_id = a.memory_id AND b.entity_id <> a.entity_id \
             JOIN entities e ON e.id = b.entity_id \
             WHERE a.entity_id = $1 AND e.bank_id = $2 \
             GROUP BY e.id ORDER BY c DESC, e.mention_count DESC, e.name, e.id LIMIT $3"
        );
        let rows = c.query(&sql, &[&entity_id, &bank, &lim(k)]).await.db()?;
        rows.iter()
            .map(|r| Ok((entity_row(r)?, r.get::<_, i64>(9).clamp(0, u32::MAX as i64) as u32)))
            .collect()
    }

    async fn entity_graph(&self, bank: &str, limit: usize) -> Result<EntityGraph> {
        if limit == 0 {
            return Ok(EntityGraph::default());
        }
        let c = self.client().await?;
        let sql = format!(
            "SELECT {ENTITY_COLS} FROM entities e WHERE e.bank_id = $1 ORDER BY e.mention_count DESC, e.name, e.id LIMIT $2"
        );
        let ents = c
            .query(&sql, &[&bank, &lim(limit)])
            .await
            .db()?
            .iter()
            .map(entity_row)
            .collect::<Result<Vec<_>>>()?;
        let ids: Vec<Uuid> = ents.iter().map(|e| e.id).collect();
        let edges = c
            .query(
                "SELECT a.entity_id, b.entity_id, COUNT(*) FROM memory_entities a \
                 JOIN memory_entities b ON b.memory_id = a.memory_id AND a.entity_id < b.entity_id \
                 WHERE a.entity_id = ANY($1) AND b.entity_id = ANY($1) \
                 GROUP BY a.entity_id, b.entity_id ORDER BY COUNT(*) DESC, a.entity_id, b.entity_id",
                &[&ids],
            )
            .await
            .db()?
            .iter()
            .map(|r| GraphEdge {
                source: r.get(0),
                target: r.get(1),
                weight: r.get::<_, i64>(2).clamp(0, u32::MAX as i64) as u32,
            })
            .collect();
        let nodes = ents
            .into_iter()
            .map(|e| GraphNode { id: e.id, label: e.name, entity_type: e.entity_type, count: e.mention_count })
            .collect();
        Ok(EntityGraph { nodes, edges })
    }

    // -- links -------------------------------------------------------------

    async fn add_links(&self, bank: &str, links: &[MemoryLink]) -> Result<()> {
        if links.is_empty() {
            return Ok(());
        }
        let mut c = self.client().await?;
        let tx = c.transaction().await.db()?;
        let stmt = tx
            .prepare_cached(
                "INSERT INTO memory_links (bank_id, src, dst, kind, weight) \
                 SELECT $1::text, $2::uuid, $3::uuid, $4::text, $5::float8 \
                 WHERE EXISTS (SELECT 1 FROM memories WHERE id = $2 AND bank_id = $1) \
                   AND EXISTS (SELECT 1 FROM memories WHERE id = $3 AND bank_id = $1) \
                 ON CONFLICT (src, dst, kind) DO UPDATE SET weight = GREATEST(memory_links.weight, EXCLUDED.weight)",
            )
            .await
            .db()?;
        for l in links {
            if l.src == l.dst || l.weight.is_nan() {
                continue;
            }
            tx.execute(&stmt, &[&bank, &l.src, &l.dst, &l.kind.as_str(), &(l.weight as f64)]).await.db()?;
        }
        tx.commit().await.db()?;
        Ok(())
    }

    async fn neighbors(&self, bank: &str, ids: &[Uuid], k: usize) -> Result<Vec<MemoryLink>> {
        if ids.is_empty() || k == 0 {
            return Ok(Vec::new());
        }
        let c = self.client().await?;
        c.query(
            "SELECT src, dst, kind, weight FROM memory_links WHERE bank_id = $1 \
             AND (src = ANY($2) OR dst = ANY($2)) ORDER BY weight DESC, src, dst, kind LIMIT $3",
            &[&bank, &ids, &lim(k)],
        )
        .await
        .db()?
        .iter()
        .map(link_row)
        .collect()
    }

    // -- history -----------------------------------------------------------

    async fn add_history(&self, h: &HistoryEvent) -> Result<()> {
        let c = self.client().await?;
        c.execute(
            "INSERT INTO history (id, bank_id, memory_id, action, old_text, new_text, actor, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            &[
                &h.id,
                &h.bank_id,
                &h.memory_id,
                &action_str(h.action),
                &h.old_text,
                &h.new_text,
                &h.actor,
                &ts(&h.created_at),
            ],
        )
        .await
        .db()?;
        Ok(())
    }

    async fn history(&self, bank: &str, memory_id: Uuid) -> Result<Vec<HistoryEvent>> {
        let c = self.client().await?;
        let sql = format!(
            "SELECT {HISTORY_COLS} FROM history WHERE bank_id = $1 AND memory_id = $2 ORDER BY created_at, seq"
        );
        c.query(&sql, &[&bank, &memory_id]).await.db()?.iter().map(history_row).collect()
    }

    // -- mental models -----------------------------------------------------

    async fn upsert_mental_model(&self, mm: &MentalModel) -> Result<()> {
        let mut c = self.client().await?;
        let tx = c.transaction().await.db()?;
        let prev: Option<String> = tx
            .query_opt("SELECT bank_id FROM mental_models WHERE id = $1 FOR UPDATE", &[&mm.id])
            .await
            .db()?
            .map(|r| r.get(0));
        if let Some(pb) = prev
            && pb != mm.bank_id
        {
            return Err(Error::Conflict(format!("mental model {} belongs to bank {pb:?}", mm.id)));
        }
        tx.execute(
            "INSERT INTO mental_models (id, bank_id, name, question, content, source_ids, auto_refresh, stale, \
             \"filter\", last_refreshed_at, created_at, updated_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12) \
             ON CONFLICT (id) DO UPDATE SET name = EXCLUDED.name, question = EXCLUDED.question, \
             content = EXCLUDED.content, source_ids = EXCLUDED.source_ids, auto_refresh = EXCLUDED.auto_refresh, \
             stale = EXCLUDED.stale, \"filter\" = EXCLUDED.\"filter\", last_refreshed_at = EXCLUDED.last_refreshed_at, \
             created_at = EXCLUDED.created_at, updated_at = EXCLUDED.updated_at",
            &[
                &mm.id,
                &mm.bank_id,
                &mm.name,
                &mm.question,
                &mm.content,
                &to_jsonb(&mm.source_ids)?,
                &mm.auto_refresh,
                &mm.stale,
                &to_jsonb(&mm.filter)?,
                &ts_opt(&mm.last_refreshed_at),
                &ts(&mm.created_at),
                &ts(&mm.updated_at),
            ],
        )
        .await
        .db()?;
        tx.commit().await.db()?;
        Ok(())
    }

    async fn get_mental_model(&self, bank: &str, id: Uuid) -> Result<Option<MentalModel>> {
        let c = self.client().await?;
        let sql = format!("SELECT {MM_COLS} FROM mental_models WHERE bank_id = $1 AND id = $2");
        c.query_opt(&sql, &[&bank, &id]).await.db()?.as_ref().map(mental_model_row).transpose()
    }

    async fn list_mental_models(&self, bank: &str) -> Result<Vec<MentalModel>> {
        let c = self.client().await?;
        let sql = format!("SELECT {MM_COLS} FROM mental_models WHERE bank_id = $1 ORDER BY created_at, id");
        c.query(&sql, &[&bank]).await.db()?.iter().map(mental_model_row).collect()
    }

    async fn delete_mental_model(&self, bank: &str, id: Uuid) -> Result<bool> {
        let c = self.client().await?;
        Ok(c.execute("DELETE FROM mental_models WHERE bank_id = $1 AND id = $2", &[&bank, &id]).await.db()? > 0)
    }

    async fn mark_mental_models_stale(&self, bank: &str) -> Result<()> {
        let c = self.client().await?;
        c.execute("UPDATE mental_models SET stale = TRUE WHERE bank_id = $1 AND auto_refresh", &[&bank])
            .await
            .db()?;
        Ok(())
    }
}
