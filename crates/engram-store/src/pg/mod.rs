//! PostgreSQL backend (`PostgresStore`), with pgvector for embeddings and a weighted `tsvector`
//! for keyword search.
//!
//! * Same semantics as the SQLite backend; both run the shared conformance suite
//!   (`tests/common/suite.rs`).
//! * Timestamps use the SQLite backend's exact text encoding (`codec::ts`): nanosecond
//!   precision and the full chrono range, where `timestamptz` would keep only microseconds.
//! * Vector search is exact (`ORDER BY vector <=> $q`), so filtered top-k is always correct.
//! * Keyword search: `english` text search config over text (weight A), entity names (B) and
//!   context (C). Diacritics are folded in Rust on both sides, so no `unaccent` extension is needed.
//! * All tables live in one schema (default `engram`), put first on each connection's
//!   `search_path`. Needs a session (not transaction-pooled) connection.

mod rows;
mod store;

use std::str::FromStr;
use std::sync::Arc;

use deadpool_postgres::{GenericClient, Hook, HookError, Manager, ManagerConfig, Pool, RecyclingMethod};
use engram_types::{Error, MemoryFilter, Result};
use tokio_postgres::types::ToSql;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::codec::ts;

/// Connection settings for [`PostgresStore::connect`].
#[derive(Debug, Clone)]
pub struct PgOptions {
    /// `postgres://user:pass@host:5432/db?sslmode=require`. Besides the usual libpq keys it
    /// accepts `sslrootcert=/path/ca.pem` (extra trusted CA, e.g. for Amazon RDS).
    pub url: String,
    /// Schema holding engram's tables (created if missing). Letters, digits and `_`.
    pub schema: String,
    pub max_connections: usize,
}

impl PgOptions {
    pub fn new(url: impl Into<String>) -> Self {
        Self { url: url.into(), schema: "engram".into(), max_connections: 10 }
    }
}

/// PostgreSQL-backed [`engram_types::Store`]. Cheap to clone (the pool is shared).
#[derive(Clone)]
pub struct PostgresStore {
    pool: Pool,
    schema: Arc<str>,
}

impl std::fmt::Debug for PostgresStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PostgresStore").field("schema", &self.schema).finish()
    }
}

fn valid_schema(s: &str) -> bool {
    let mut c = s.chars();
    matches!(c.next(), Some(ch) if ch.is_ascii_alphabetic() || ch == '_')
        && c.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
        && s.len() <= 63
}

/// Splits the URL's query string into the parts tokio-postgres understands and the TLS keys
/// handled here (`sslmode` verify-* values and `sslrootcert`).
fn split_url(url: &str) -> (String, Option<String>, Option<String>) {
    let Some((base, query)) = url.split_once('?') else {
        return (url.to_string(), None, None);
    };
    let (mut mode, mut root) = (None, None);
    let mut keep = Vec::new();
    for kv in query.split('&').filter(|s| !s.is_empty()) {
        let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
        match k {
            "sslmode" => mode = Some(v.to_string()),
            "sslrootcert" => root = Some(v.replace("%2F", "/").replace("%2f", "/")),
            _ => keep.push(kv),
        }
    }
    let url = if keep.is_empty() { base.to_string() } else { format!("{base}?{}", keep.join("&")) };
    (url, mode, root)
}

fn tls_config(root_cert: Option<&str>) -> Result<rustls::ClientConfig> {
    use rustls::pki_types::CertificateDer;
    use rustls::pki_types::pem::PemObject;
    let mut roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    if let Some(path) = root_cert {
        let certs = CertificateDer::pem_file_iter(path)
            .map_err(|e| Error::Config(format!("sslrootcert {path}: {e}")))?;
        for c in certs {
            let c = c.map_err(|e| Error::Config(format!("sslrootcert {path}: {e}")))?;
            roots.add(c).map_err(|e| Error::Config(format!("sslrootcert {path}: {e}")))?;
        }
    }
    // ring (no C toolchain or cmake needed); post-quantum key exchange is not required here.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    Ok(rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| Error::Config(format!("tls: {e}")))?
        .with_root_certificates(roots)
        .with_no_client_auth())
}

impl PostgresStore {
    /// Connects, creates the schema / pgvector extension if needed and applies migrations.
    pub async fn connect(opts: &PgOptions) -> Result<Self> {
        if !valid_schema(&opts.schema) {
            return Err(Error::Config(format!(
                "invalid postgres schema name {:?} (letters, digits and _ only)",
                opts.schema
            )));
        }
        let (url, mode, root) = split_url(&opts.url);
        let mut pg = tokio_postgres::Config::from_str(&url)
            .map_err(|e| Error::Config(format!("invalid postgres url: {e}")))?;
        let mode = mode.unwrap_or_else(|| "prefer".into());
        pg.ssl_mode(match mode.as_str() {
            "disable" => tokio_postgres::config::SslMode::Disable,
            "allow" | "prefer" => tokio_postgres::config::SslMode::Prefer,
            "require" | "verify-ca" | "verify-full" => tokio_postgres::config::SslMode::Require,
            other => return Err(Error::Config(format!("unsupported sslmode {other:?}"))),
        });
        if pg.get_application_name().is_none() {
            pg.application_name("engram");
        }
        let mgr_cfg = ManagerConfig { recycling_method: RecyclingMethod::Fast };
        let mgr = if mode == "disable" {
            Manager::from_config(pg, tokio_postgres::NoTls, mgr_cfg)
        } else {
            let tls = tokio_postgres_rustls::MakeRustlsConnect::new(tls_config(root.as_deref())?);
            Manager::from_config(pg, tls, mgr_cfg)
        };
        let set_path = format!(
            "SELECT set_config('search_path', '\"{}\", ' || current_setting('search_path'), false)",
            opts.schema
        );
        let pool = Pool::builder(mgr)
            .max_size(opts.max_connections.max(1))
            .post_create(Hook::async_fn(move |client, _| {
                let sql = set_path.clone();
                Box::pin(async move {
                    client.simple_query(&sql).await.map_err(HookError::Backend)?;
                    Ok(())
                })
            }))
            .build()
            .map_err(|e| Error::Storage(format!("postgres pool: {e}")))?;
        let store = Self { pool, schema: opts.schema.clone().into() };
        store.migrate().await?;
        Ok(store)
    }

    /// Schema holding this store's tables.
    pub fn schema(&self) -> &str {
        &self.schema
    }

    pub(crate) async fn client(&self) -> Result<deadpool_postgres::Object> {
        self.pool.get().await.map_err(|e| Error::Storage(format!("postgres connection: {e}")))
    }

    async fn migrate(&self) -> Result<()> {
        let mut c = self.client().await?;
        let tx = c.transaction().await.db()?;
        // One database-wide lock: concurrent first connects (to any schema) must not race on
        // CREATE EXTENSION / CREATE SCHEMA.
        tx.batch_execute("SELECT pg_advisory_xact_lock(hashtext('engram-migrate'))").await.db()?;
        // Before the schema exists, so a fresh install puts pgvector in the usual place.
        if let Err(e) = tx.batch_execute("CREATE EXTENSION IF NOT EXISTS vector").await {
            return Err(Error::Storage(format!(
                "the pgvector extension is not installed in this database and could not be created \
                 ({e}); ask an administrator to run CREATE EXTENSION vector"
            )));
        }
        tx.batch_execute(&format!(
            "CREATE SCHEMA IF NOT EXISTS \"{0}\"; \
             CREATE TABLE IF NOT EXISTS \"{0}\".schema_version (version INTEGER NOT NULL)",
            self.schema
        ))
        .await
        .db()?;
        let current: i32 = match tx.query_opt("SELECT version FROM schema_version", &[]).await.db()? {
            Some(r) => r.get(0),
            None => {
                tx.execute("INSERT INTO schema_version (version) VALUES (0)", &[]).await.db()?;
                0
            }
        };
        let target = MIGRATIONS.len() as i32;
        if current > target {
            return Err(Error::Storage(format!(
                "postgres schema version {current} is newer than supported version {target}"
            )));
        }
        for (i, m) in MIGRATIONS.iter().enumerate().skip(current as usize) {
            tx.batch_execute(m).await.db()?;
            tx.execute("UPDATE schema_version SET version = $1", &[&(i as i32 + 1)]).await.db()?;
        }
        tx.commit().await.db()?;
        Ok(())
    }
}

/// Migration `i` brings the schema from version `i` to `i + 1`. Text columns that hold ids,
/// names or encoded timestamps use the "C" collation so ordering matches SQLite (bytewise).
const MIGRATIONS: &[&str] = &[r#"
CREATE TABLE meta (
    key   TEXT COLLATE "C" PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE banks (
    id          TEXT COLLATE "C" PRIMARY KEY,
    name        TEXT NOT NULL,
    background  TEXT NOT NULL,
    disposition JSONB NOT NULL,
    metadata    JSONB NOT NULL,
    created_at  TEXT COLLATE "C" NOT NULL,
    updated_at  TEXT COLLATE "C" NOT NULL
);

CREATE TABLE documents (
    bank_id    TEXT COLLATE "C" NOT NULL,
    id         TEXT COLLATE "C" NOT NULL,
    content    TEXT NOT NULL,
    context    TEXT,
    metadata   JSONB NOT NULL,
    created_at TEXT COLLATE "C" NOT NULL,
    updated_at TEXT COLLATE "C" NOT NULL,
    PRIMARY KEY (bank_id, id)
);
CREATE INDEX documents_created ON documents (bank_id, created_at);

CREATE TABLE memories (
    id             UUID PRIMARY KEY,
    bank_id        TEXT COLLATE "C" NOT NULL,
    kind           TEXT COLLATE "C" NOT NULL,
    text           TEXT NOT NULL,
    context        TEXT,
    user_id        TEXT COLLATE "C",
    agent_id       TEXT COLLATE "C",
    run_id         TEXT COLLATE "C",
    document_id    TEXT COLLATE "C",
    occurred_start TEXT COLLATE "C",
    occurred_end   TEXT COLLATE "C",
    mentioned_at   TEXT COLLATE "C" NOT NULL,
    confidence     DOUBLE PRECISION,
    proof_count    BIGINT NOT NULL,
    evidence       JSONB NOT NULL,
    tags           JSONB NOT NULL,
    metadata       JSONB NOT NULL,
    consolidated   BOOLEAN NOT NULL,
    created_at     TEXT COLLATE "C" NOT NULL,
    updated_at     TEXT COLLATE "C" NOT NULL,
    fts            TSVECTOR NOT NULL DEFAULT ''::tsvector
);
CREATE INDEX memories_bank_time  ON memories (bank_id, mentioned_at, created_at);
CREATE INDEX memories_bank_doc   ON memories (bank_id, document_id);
CREATE INDEX memories_bank_user  ON memories (bank_id, user_id);
CREATE INDEX memories_bank_agent ON memories (bank_id, agent_id);
CREATE INDEX memories_bank_run   ON memories (bank_id, run_id);
CREATE INDEX memories_bank_kind  ON memories (bank_id, kind, consolidated);
CREATE INDEX memories_bank_occ   ON memories (bank_id, occurred_start, occurred_end);
CREATE INDEX memories_fts        ON memories USING GIN (fts);

CREATE TABLE memory_embeddings (
    memory_id UUID PRIMARY KEY REFERENCES memories (id) ON DELETE CASCADE,
    bank_id   TEXT COLLATE "C" NOT NULL,
    dim       INTEGER NOT NULL,
    vector    vector NOT NULL
);
CREATE INDEX memory_embeddings_bank ON memory_embeddings (bank_id, dim);

CREATE TABLE entities (
    id            UUID PRIMARY KEY,
    bank_id       TEXT COLLATE "C" NOT NULL,
    name          TEXT COLLATE "C" NOT NULL,
    entity_type   TEXT NOT NULL,
    aliases       JSONB NOT NULL,
    mention_count BIGINT NOT NULL,
    first_seen    TEXT COLLATE "C" NOT NULL,
    last_seen     TEXT COLLATE "C" NOT NULL,
    metadata      JSONB NOT NULL,
    embedding     vector
);
CREATE INDEX entities_bank_mentions ON entities (bank_id, mention_count);

CREATE TABLE entity_names (
    entity_id  UUID NOT NULL REFERENCES entities (id) ON DELETE CASCADE,
    bank_id    TEXT COLLATE "C" NOT NULL,
    name_lower TEXT COLLATE "C" NOT NULL,
    is_alias   BOOLEAN NOT NULL,
    PRIMARY KEY (entity_id, name_lower)
);
CREATE INDEX entity_names_lookup ON entity_names (bank_id, name_lower);

CREATE TABLE memory_entities (
    memory_id UUID NOT NULL REFERENCES memories (id) ON DELETE CASCADE,
    entity_id UUID NOT NULL REFERENCES entities (id) ON DELETE CASCADE,
    pos       INTEGER NOT NULL,
    PRIMARY KEY (memory_id, entity_id)
);
CREATE INDEX memory_entities_entity ON memory_entities (entity_id, memory_id);

CREATE TABLE memory_links (
    bank_id TEXT COLLATE "C" NOT NULL,
    src     UUID NOT NULL REFERENCES memories (id) ON DELETE CASCADE,
    dst     UUID NOT NULL REFERENCES memories (id) ON DELETE CASCADE,
    kind    TEXT COLLATE "C" NOT NULL,
    weight  DOUBLE PRECISION NOT NULL,
    PRIMARY KEY (src, dst, kind)
);
CREATE INDEX memory_links_dst  ON memory_links (dst);
CREATE INDEX memory_links_bank ON memory_links (bank_id);

CREATE TABLE history (
    seq        BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    id         UUID NOT NULL UNIQUE,
    bank_id    TEXT COLLATE "C" NOT NULL,
    memory_id  UUID NOT NULL,
    action     TEXT NOT NULL,
    old_text   TEXT,
    new_text   TEXT,
    actor      TEXT,
    created_at TEXT COLLATE "C" NOT NULL
);
CREATE INDEX history_memory ON history (bank_id, memory_id, created_at);

CREATE TABLE mental_models (
    id                UUID PRIMARY KEY,
    bank_id           TEXT COLLATE "C" NOT NULL,
    name              TEXT NOT NULL,
    question          TEXT NOT NULL,
    content           TEXT NOT NULL,
    source_ids        JSONB NOT NULL,
    auto_refresh      BOOLEAN NOT NULL,
    stale             BOOLEAN NOT NULL,
    "filter"          JSONB NOT NULL,
    last_refreshed_at TEXT COLLATE "C",
    created_at        TEXT COLLATE "C" NOT NULL,
    updated_at        TEXT COLLATE "C" NOT NULL
);
CREATE INDEX mental_models_bank ON mental_models (bank_id, created_at);
"#];

// ---------------------------------------------------------------------------
// errors
// ---------------------------------------------------------------------------

pub(crate) fn pg_err(e: tokio_postgres::Error) -> Error {
    if let Some(db) = e.as_db_error() {
        // class 23 = integrity constraint violation (unique, foreign key, …)
        if db.code().code().starts_with("23") {
            return Error::Conflict(db.message().to_string());
        }
        return Error::Storage(format!("postgres: {}", db.message()));
    }
    Error::Storage(format!("postgres: {e}"))
}

pub(crate) trait PgResult<T> {
    fn db(self) -> Result<T>;
}

impl<T> PgResult<T> for std::result::Result<T, tokio_postgres::Error> {
    fn db(self) -> Result<T> {
        self.map_err(pg_err)
    }
}

// ---------------------------------------------------------------------------
// dynamic queries
// ---------------------------------------------------------------------------

pub(crate) type Param = Box<dyn ToSql + Sync + Send>;

/// Positional parameter list for dynamically built SQL.
#[derive(Default)]
pub(crate) struct Params(Vec<Param>);

impl Params {
    /// Adds a parameter and returns its placeholder (`$n`).
    pub fn bind<T: ToSql + Sync + Send + 'static>(&mut self, v: T) -> String {
        self.0.push(Box::new(v));
        format!("${}", self.0.len())
    }

    pub fn refs(&self) -> Vec<&(dyn ToSql + Sync)> {
        self.0.iter().map(|p| &**p as &(dyn ToSql + Sync)).collect()
    }
}

/// SQL boolean expression for `f` over the memories table aliased `m` (reference semantics:
/// `MemoryFilter::matches`). Returns `TRUE` for an empty filter.
pub(crate) fn filter_sql(f: &MemoryFilter, p: &mut Params) -> Result<String> {
    let mut c: Vec<String> = Vec::new();
    if let Some(kinds) = &f.kinds {
        let ks: Vec<String> = kinds.iter().map(|k| k.as_str().to_string()).collect();
        c.push(format!("m.kind = ANY({})", p.bind(ks)));
    }
    for (col, v) in [
        ("user_id", &f.user_id),
        ("agent_id", &f.agent_id),
        ("run_id", &f.run_id),
        ("document_id", &f.document_id),
    ] {
        if let Some(v) = v {
            c.push(format!("m.{col} = {}", p.bind(v.clone())));
        }
    }
    if let Some(tags) = &f.tags
        && !tags.is_empty()
    {
        c.push(format!("m.tags ?| {}", p.bind(tags.clone())));
    }
    if let Some(md) = &f.metadata {
        for (k, v) in md {
            // jsonb `=` treats 1 and 1.0 as equal; comparing the normalised text keeps the
            // exact equality of the reference filter.
            c.push(format!(
                "(m.metadata -> {}::text)::text = ({}::jsonb)::text",
                p.bind(k.clone()),
                p.bind(v.clone())
            ));
        }
    }
    if let Some(t) = &f.time_start {
        c.push(format!("COALESCE(m.occurred_end, m.occurred_start, m.mentioned_at) >= {}", p.bind(ts(t))));
    }
    if let Some(t) = &f.time_end {
        c.push(format!("COALESCE(m.occurred_start, m.mentioned_at) <= {}", p.bind(ts(t))));
    }
    if let Some(b) = f.consolidated {
        c.push(format!("m.consolidated = {}", p.bind(b)));
    }
    if let Some(ids) = &f.ids {
        c.push(format!("m.id = ANY({})", p.bind(ids.clone())));
    }
    Ok(if c.is_empty() { "TRUE".into() } else { c.join(" AND ") })
}

// ---------------------------------------------------------------------------
// full-text search
// ---------------------------------------------------------------------------

/// Text search configuration (Snowball English stemmer, like FTS5's porter tokenizer).
pub(crate) const TS_CONFIG: &str = "english";
const MAX_TERMS: usize = 64;
/// Longer words are never indexed by Postgres (2047-byte lexeme limit).
const MAX_TERM_BYTES: usize = 2000;

/// Strips diacritics (NFD, then drop combining marks) and NUL characters.
pub(crate) fn fold(s: &str) -> String {
    s.nfd().filter(|c| !is_combining_mark(*c) && *c != '\0').collect()
}

/// Turns arbitrary user text into a safe `to_tsquery` string: folded word tokens (Unicode
/// alphanumeric runs), lower-cased, de-duplicated, single-quoted and OR-ed together. `None`
/// when the text has no usable tokens.
pub(crate) fn ts_query(q: &str) -> Option<String> {
    let folded = fold(q);
    let mut seen = std::collections::HashSet::new();
    let mut terms = Vec::new();
    for w in folded.split(|c: char| !c.is_alphanumeric()) {
        if w.is_empty() || w.len() > MAX_TERM_BYTES {
            continue;
        }
        let w = w.to_lowercase();
        if seen.insert(w.clone()) {
            // Tokens are alphanumeric only; quote anyway so the tsquery parser sees one operand.
            terms.push(format!("'{}'", w.replace('\\', "").replace('\'', "''")));
            if terms.len() >= MAX_TERMS {
                break;
            }
        }
    }
    if terms.is_empty() { None } else { Some(terms.join(" | ")) }
}

/// Rewrites the `fts` column of one memory from its text, context and linked entity names.
pub(crate) async fn fts_refresh<C: GenericClient>(c: &C, id: uuid::Uuid) -> Result<()> {
    let row = c
        .query_opt(
            "SELECT m.text, m.context, \
               COALESCE((SELECT string_agg(e.name, ' ' ORDER BY me.pos) FROM memory_entities me \
                         JOIN entities e ON e.id = me.entity_id WHERE me.memory_id = m.id), '') \
             FROM memories m WHERE m.id = $1",
            &[&id],
        )
        .await
        .db()?;
    let Some(row) = row else { return Ok(()) };
    let text: String = row.get(0);
    let context: Option<String> = row.get(1);
    let ents: String = row.get(2);
    let sql = format!(
        "UPDATE memories SET fts = setweight(to_tsvector('{TS_CONFIG}', $2), 'A') \
           || setweight(to_tsvector('{TS_CONFIG}', $3), 'C') \
           || setweight(to_tsvector('{TS_CONFIG}', $4), 'B') WHERE id = $1"
    );
    c.execute(
        &sql,
        &[&id, &fold(&text), &fold(context.as_deref().unwrap_or("")), &fold(&ents)],
    )
    .await
    .db()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tsquery_sanitizes() {
        assert_eq!(ts_query(""), None);
        assert_eq!(ts_query("  \"\" ( ) * : 🎉 "), None);
        assert_eq!(ts_query("Alice AND bob*"), Some("'alice' | 'and' | 'bob'".into()));
        assert_eq!(ts_query("naïve CAFÉ café"), Some("'naive' | 'cafe'".into()));
        assert_eq!(ts_query("it's"), Some("'it' | 's'".into()));
    }

    #[test]
    fn url_split_and_schema_names() {
        let (u, m, r) = split_url("postgres://u:p@h/db?sslmode=verify-full&sslrootcert=%2Fca.pem&connect_timeout=5");
        assert_eq!(u, "postgres://u:p@h/db?connect_timeout=5");
        assert_eq!(m.as_deref(), Some("verify-full"));
        assert_eq!(r.as_deref(), Some("/ca.pem"));
        assert_eq!(split_url("postgres://h/db").0, "postgres://h/db");
        assert!(valid_schema("engram") && valid_schema("_x1"));
        assert!(!valid_schema("1x") && !valid_schema("a-b") && !valid_schema("a\"b") && !valid_schema(""));
        assert!(crate::is_postgres_url("postgresql://x") && crate::is_postgres_url("POSTGRES://x"));
        assert!(!crate::is_postgres_url("/tmp/engram.db"));
    }
}
