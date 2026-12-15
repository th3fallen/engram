//! SQLite storage backend for engram.
//!
//! * One writer connection (behind a mutex) serialises all writes; a small pool of reader
//!   connections serves reads concurrently (WAL mode). In-memory stores use a single connection.
//! * All SQLite work runs on `tokio::task::spawn_blocking`.
//! * Vector search is an exact brute-force scan over an in-memory per-bank cache that also holds
//!   the fields needed to evaluate `MemoryFilter`, so filtered top-k is always exact.
//! * Keyword search uses FTS5 (`porter unicode61`) over text, context and entity names; BM25.

mod codec;
mod filter;
mod fts;
mod rows;
mod schema;
mod store;
mod vector;

#[cfg(feature = "postgres")]
mod pg;
#[cfg(feature = "postgres")]
pub use crate::pg::{PgOptions, PostgresStore};

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::Duration;

use engram_types::{Error, MemoryKind, Result};
use rusqlite::{Connection, OpenFlags, Transaction, TransactionBehavior};
use uuid::Uuid;

use crate::codec::{DbResult, blob_to_vec, from_json, parse_ts, parse_ts_opt, parse_uuid};
use crate::vector::{BankVectors, FilterFields};

pub use crate::fts::fts_query;
pub use crate::schema::SCHEMA_VERSION;

/// True for `postgres://` and `postgresql://` URLs.
pub fn is_postgres_url(url: &str) -> bool {
    let u = url.trim_start().to_ascii_lowercase();
    u.starts_with("postgres://") || u.starts_with("postgresql://")
}

/// Opens the configured store: PostgreSQL for a `postgres://` URL, otherwise SQLite at the
/// given path (`sqlite:` prefix optional), or at `default_path` when no URL is set.
pub async fn open_store(
    storage: &engram_types::StorageConfig,
    default_path: &Path,
) -> Result<Arc<dyn engram_types::Store>> {
    match storage.url.as_deref().map(str::trim).filter(|u| !u.is_empty()) {
        Some(url) if is_postgres_url(url) => open_postgres(url, storage).await,
        other => {
            let path = match other {
                Some(u) => PathBuf::from(u.strip_prefix("sqlite://").or_else(|| u.strip_prefix("sqlite:")).unwrap_or(u)),
                None => default_path.to_path_buf(),
            };
            let store = tokio::task::spawn_blocking(move || SqliteStore::open(&path))
                .await
                .map_err(|e| Error::Storage(format!("opening sqlite failed: {e}")))??;
            Ok(Arc::new(store))
        }
    }
}

#[cfg(feature = "postgres")]
async fn open_postgres(url: &str, storage: &engram_types::StorageConfig) -> Result<Arc<dyn engram_types::Store>> {
    let opts = PgOptions { url: url.to_string(), schema: storage.schema.clone(), max_connections: storage.max_connections };
    Ok(Arc::new(PostgresStore::connect(&opts).await?))
}

#[cfg(not(feature = "postgres"))]
async fn open_postgres(_url: &str, _storage: &engram_types::StorageConfig) -> Result<Arc<dyn engram_types::Store>> {
    Err(Error::Config("this build of engram has no PostgreSQL support (enable the `postgres` feature)".into()))
}

const BUSY_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_IDLE_READERS: usize = 8;

/// SQLite-backed [`engram_types::Store`]. Cheap to clone (shared state behind an `Arc`).
#[derive(Clone)]
pub struct SqliteStore {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for SqliteStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SqliteStore")
            .field("path", &self.inner.readers.as_ref().map(|r| &r.path))
            .finish()
    }
}

type BankCache = Arc<RwLock<BankVectors>>;

pub(crate) struct Inner {
    writer: Mutex<Connection>,
    /// `None` for in-memory databases (reads go through the writer connection).
    readers: Option<ReaderPool>,
    /// Lazily loaded per-bank vector caches. Only mutated while holding `writer`.
    vectors: RwLock<HashMap<String, BankCache>>,
}

struct ReaderPool {
    path: PathBuf,
    idle: Mutex<Vec<Connection>>,
}

impl ReaderPool {
    fn get(&self) -> Result<Connection> {
        if let Some(c) = lock(&self.idle).pop() {
            return Ok(c);
        }
        open_reader(&self.path)
    }
    fn put(&self, c: Connection) {
        let mut idle = lock(&self.idle);
        if idle.len() < MAX_IDLE_READERS {
            idle.push(c);
        }
    }
}

/// Cache maintenance performed after a write transaction commits (still under the writer lock).
pub(crate) enum CacheOp {
    /// Insert or update. `vec: None` only refreshes the filter fields of an existing entry.
    Upsert {
        bank: String,
        id: Uuid,
        vec: Option<Vec<f32>>,
        fields: FilterFields,
    },
    Remove {
        bank: String,
        id: Uuid,
    },
    DropBank(String),
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
fn rlock<T>(m: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    m.read().unwrap_or_else(|e| e.into_inner())
}
fn wlock<T>(m: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    m.write().unwrap_or_else(|e| e.into_inner())
}

fn configure(conn: &Connection) -> Result<()> {
    conn.busy_timeout(BUSY_TIMEOUT).db()?;
    conn.pragma_update(None, "foreign_keys", true).db()?;
    conn.pragma_update(None, "synchronous", "NORMAL").db()?;
    filter::register_functions(conn)?;
    Ok(())
}

fn open_reader(path: &Path) -> Result<Connection> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .db()?;
    configure(&conn)?;
    conn.pragma_update(None, "query_only", true).db()?;
    Ok(conn)
}

impl SqliteStore {
    /// Opens (creating if needed, including parent directories) a database file.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|e| Error::Storage(format!("cannot create {}: {e}", parent.display())))?;
        }
        let mut conn = Connection::open(path).db()?;
        conn.busy_timeout(BUSY_TIMEOUT).db()?;
        let mode: String = conn
            .query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))
            .db()?;
        if !mode.eq_ignore_ascii_case("wal") {
            return Err(Error::Storage(format!(
                "could not enable WAL mode (got {mode})"
            )));
        }
        configure(&conn)?;
        schema::migrate(&mut conn)?;
        Ok(Self::from_parts(
            conn,
            Some(ReaderPool {
                path: path.to_path_buf(),
                idle: Mutex::new(Vec::new()),
            }),
        ))
    }

    /// Private in-memory database (one shared connection; safe for concurrent callers).
    pub fn in_memory() -> Result<Self> {
        let mut conn = Connection::open_in_memory().db()?;
        configure(&conn)?;
        schema::migrate(&mut conn)?;
        Ok(Self::from_parts(conn, None))
    }

    fn from_parts(conn: Connection, readers: Option<ReaderPool>) -> Self {
        Self {
            inner: Arc::new(Inner {
                writer: Mutex::new(conn),
                readers,
                vectors: RwLock::new(HashMap::new()),
            }),
        }
    }

    async fn blocking<T, F>(&self, f: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&Inner) -> Result<T> + Send + 'static,
    {
        let inner = self.inner.clone();
        tokio::task::spawn_blocking(move || f(&inner))
            .await
            .map_err(|e| Error::Storage(format!("storage task failed: {e}")))?
    }

    async fn read<T, F>(&self, f: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&Connection) -> Result<T> + Send + 'static,
    {
        self.blocking(move |i| i.with_reader(f)).await
    }

    async fn write<T, F>(&self, f: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&Transaction<'_>, &mut Vec<CacheOp>) -> Result<T> + Send + 'static,
    {
        self.blocking(move |i| i.write_tx(f)).await
    }
}

impl Inner {
    fn with_reader<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        match &self.readers {
            None => {
                let conn = lock(&self.writer);
                f(&conn)
            }
            Some(pool) => {
                let conn = pool.get()?;
                let r = f(&conn);
                pool.put(conn);
                r
            }
        }
    }

    fn write_tx<T>(
        &self,
        f: impl FnOnce(&Transaction<'_>, &mut Vec<CacheOp>) -> Result<T>,
    ) -> Result<T> {
        let mut conn = lock(&self.writer);
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .db()?;
        let mut ops = Vec::new();
        let out = f(&tx, &mut ops)?; // dropping `tx` on error rolls back
        tx.commit().db()?;
        self.apply(ops);
        Ok(out)
    }

    fn apply(&self, ops: Vec<CacheOp>) {
        if ops.is_empty() {
            return;
        }
        for op in ops {
            match op {
                CacheOp::Upsert {
                    bank,
                    id,
                    vec,
                    fields,
                } => {
                    let cache = rlock(&self.vectors).get(&bank).cloned();
                    if let Some(c) = cache {
                        wlock(&c).upsert(id, vec, fields);
                    }
                }
                CacheOp::Remove { bank, id } => {
                    let cache = rlock(&self.vectors).get(&bank).cloned();
                    if let Some(c) = cache {
                        wlock(&c).remove(&id);
                    }
                }
                CacheOp::DropBank(bank) => {
                    wlock(&self.vectors).remove(&bank);
                }
            }
        }
    }

    /// Returns the bank's vector cache, loading it from the database on first use. Loading
    /// happens under the writer lock so no concurrent write can be missed.
    fn bank_vectors(&self, bank: &str) -> Result<BankCache> {
        if let Some(c) = rlock(&self.vectors).get(bank) {
            return Ok(c.clone());
        }
        let conn = lock(&self.writer);
        if let Some(c) = rlock(&self.vectors).get(bank) {
            return Ok(c.clone());
        }
        let loaded = Arc::new(RwLock::new(load_bank_vectors(&conn, bank)?));
        wlock(&self.vectors).insert(bank.to_string(), loaded.clone());
        Ok(loaded)
    }
}

fn load_bank_vectors(conn: &Connection, bank: &str) -> Result<BankVectors> {
    let mut stmt = conn
        .prepare(
            "SELECT m.id, m.kind, m.user_id, m.agent_id, m.run_id, m.document_id, m.tags, m.metadata, \
             m.occurred_start, m.occurred_end, m.mentioned_at, m.consolidated, e.vector \
             FROM memories m JOIN memory_embeddings e ON e.memory_id = m.id WHERE m.bank_id = ?",
        )
        .db()?;
    let mut rows = stmt.query([bank]).db()?;
    let mut bv = BankVectors::default();
    while let Some(r) = rows.next().db()? {
        let id = parse_uuid(&r.get::<_, String>(0).db()?)?;
        let kind: String = r.get(1).db()?;
        let kind = MemoryKind::parse(&kind)
            .ok_or_else(|| Error::Storage(format!("unknown memory kind {kind:?}")))?;
        let tags: Vec<String> = from_json(&r.get::<_, String>(6).db()?)?;
        let md_text: String = r.get(7).db()?;
        let metadata: Option<Box<engram_types::Metadata>> = if md_text == "{}" {
            None
        } else {
            let m: engram_types::Metadata = from_json(&md_text)?;
            if m.is_empty() {
                None
            } else {
                Some(Box::new(m))
            }
        };
        let os = parse_ts_opt(r.get(8).db()?)?;
        let oe = parse_ts_opt(r.get(9).db()?)?;
        let mentioned = parse_ts(&r.get::<_, String>(10).db()?)?;
        let fields = FilterFields {
            kind,
            user_id: r.get::<_, Option<String>>(2).db()?.map(Into::into),
            agent_id: r.get::<_, Option<String>>(3).db()?.map(Into::into),
            run_id: r.get::<_, Option<String>>(4).db()?.map(Into::into),
            document_id: r.get::<_, Option<String>>(5).db()?.map(Into::into),
            tags: tags.into_boxed_slice(),
            metadata,
            start: os.unwrap_or(mentioned),
            end: oe.or(os).unwrap_or(mentioned),
            consolidated: r.get::<_, i64>(11).db()? != 0,
        };
        let blob: Vec<u8> = r.get(12).db()?;
        bv.upsert(id, Some(blob_to_vec(&blob)), fields);
    }
    Ok(bv)
}
