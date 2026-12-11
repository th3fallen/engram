//! Schema migrations, applied in order and tracked with `PRAGMA user_version`.

use engram_types::Result;
use rusqlite::Connection;

use crate::codec::DbResult;

/// Migration `i` brings the schema from version `i` to `i + 1`.
const MIGRATIONS: &[&str] = &[
    // v1: initial schema
    r#"
CREATE TABLE meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE banks (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    background  TEXT NOT NULL,
    disposition TEXT NOT NULL,
    metadata    TEXT NOT NULL,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

CREATE TABLE documents (
    bank_id    TEXT NOT NULL,
    id         TEXT NOT NULL,
    content    TEXT NOT NULL,
    context    TEXT,
    metadata   TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (bank_id, id)
);
CREATE INDEX documents_created ON documents(bank_id, created_at);

CREATE TABLE memories (
    pk             INTEGER PRIMARY KEY,
    id             TEXT NOT NULL UNIQUE,
    bank_id        TEXT NOT NULL,
    kind           TEXT NOT NULL,
    text           TEXT NOT NULL,
    context        TEXT,
    user_id        TEXT,
    agent_id       TEXT,
    run_id         TEXT,
    document_id    TEXT,
    occurred_start TEXT,
    occurred_end   TEXT,
    mentioned_at   TEXT NOT NULL,
    confidence     REAL,
    proof_count    INTEGER NOT NULL,
    evidence       TEXT NOT NULL,
    tags           TEXT NOT NULL,
    metadata       TEXT NOT NULL,
    consolidated   INTEGER NOT NULL,
    created_at     TEXT NOT NULL,
    updated_at     TEXT NOT NULL
);
CREATE INDEX memories_bank_time   ON memories(bank_id, mentioned_at, created_at);
CREATE INDEX memories_bank_doc    ON memories(bank_id, document_id);
CREATE INDEX memories_bank_user   ON memories(bank_id, user_id);
CREATE INDEX memories_bank_agent  ON memories(bank_id, agent_id);
CREATE INDEX memories_bank_run    ON memories(bank_id, run_id);
CREATE INDEX memories_bank_kind   ON memories(bank_id, kind, consolidated);
CREATE INDEX memories_bank_cons   ON memories(bank_id, consolidated);
CREATE INDEX memories_bank_occ    ON memories(bank_id, occurred_start, occurred_end);

CREATE TABLE memory_embeddings (
    memory_id TEXT PRIMARY KEY REFERENCES memories(id) ON DELETE CASCADE,
    dim       INTEGER NOT NULL,
    vector    BLOB NOT NULL
);

CREATE VIRTUAL TABLE memories_fts USING fts5(
    text, context, entities,
    tokenize = 'porter unicode61'
);

CREATE TABLE entities (
    id            TEXT PRIMARY KEY,
    bank_id       TEXT NOT NULL,
    name          TEXT NOT NULL,
    entity_type   TEXT NOT NULL,
    aliases       TEXT NOT NULL,
    mention_count INTEGER NOT NULL,
    first_seen    TEXT NOT NULL,
    last_seen     TEXT NOT NULL,
    metadata      TEXT NOT NULL,
    embedding     BLOB
);
CREATE INDEX entities_bank_mentions ON entities(bank_id, mention_count);

-- lower-cased name + aliases, for case-insensitive lookup
CREATE TABLE entity_names (
    entity_id  TEXT NOT NULL REFERENCES entities(id) ON DELETE CASCADE,
    bank_id    TEXT NOT NULL,
    name_lower TEXT NOT NULL,
    is_alias   INTEGER NOT NULL,
    PRIMARY KEY (entity_id, name_lower)
);
CREATE INDEX entity_names_lookup ON entity_names(bank_id, name_lower);

CREATE TABLE memory_entities (
    memory_id TEXT NOT NULL REFERENCES memories(id) ON DELETE CASCADE,
    entity_id TEXT NOT NULL REFERENCES entities(id) ON DELETE CASCADE,
    pos       INTEGER NOT NULL,
    PRIMARY KEY (memory_id, entity_id)
);
CREATE INDEX memory_entities_entity ON memory_entities(entity_id, memory_id);

CREATE TABLE memory_links (
    bank_id TEXT NOT NULL,
    src     TEXT NOT NULL REFERENCES memories(id) ON DELETE CASCADE,
    dst     TEXT NOT NULL REFERENCES memories(id) ON DELETE CASCADE,
    kind    TEXT NOT NULL,
    weight  REAL NOT NULL,
    PRIMARY KEY (src, dst, kind)
);
CREATE INDEX memory_links_dst  ON memory_links(dst);
CREATE INDEX memory_links_bank ON memory_links(bank_id);

CREATE TABLE history (
    seq        INTEGER PRIMARY KEY,
    id         TEXT NOT NULL UNIQUE,
    bank_id    TEXT NOT NULL,
    memory_id  TEXT NOT NULL,
    action     TEXT NOT NULL,
    old_text   TEXT,
    new_text   TEXT,
    actor      TEXT,
    created_at TEXT NOT NULL
);
CREATE INDEX history_memory ON history(bank_id, memory_id, created_at);

CREATE TABLE mental_models (
    id                TEXT PRIMARY KEY,
    bank_id           TEXT NOT NULL,
    name              TEXT NOT NULL,
    question          TEXT NOT NULL,
    content           TEXT NOT NULL,
    source_ids        TEXT NOT NULL,
    auto_refresh      INTEGER NOT NULL,
    stale             INTEGER NOT NULL,
    filter            TEXT NOT NULL,
    last_refreshed_at TEXT,
    created_at        TEXT NOT NULL,
    updated_at        TEXT NOT NULL
);
CREATE INDEX mental_models_bank ON mental_models(bank_id, created_at);
"#,
];

pub const SCHEMA_VERSION: i64 = MIGRATIONS.len() as i64;

pub fn migrate(conn: &mut Connection) -> Result<()> {
    loop {
        // Re-read the version inside the write lock so concurrent openers never double-apply.
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .db()?;
        let current: i64 = tx.query_row("PRAGMA user_version", [], |r| r.get(0)).db()?;
        if current > SCHEMA_VERSION {
            return Err(engram_types::Error::Storage(format!(
                "database schema version {current} is newer than supported version {SCHEMA_VERSION}"
            )));
        }
        if current == SCHEMA_VERSION {
            tx.commit().db()?;
            return Ok(());
        }
        tx.execute_batch(MIGRATIONS[current as usize]).db()?;
        tx.pragma_update(None, "user_version", current + 1).db()?;
        tx.commit().db()?;
    }
}
