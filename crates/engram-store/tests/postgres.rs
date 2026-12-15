//! PostgreSQL run of the shared store suite.
//!
//! Needs a server with the pgvector extension, e.g.
//! `docker run -d -p 5432:5432 -e POSTGRES_PASSWORD=engram pgvector/pgvector:pg17`, then
//! `ENGRAM_TEST_POSTGRES_URL=postgres://postgres:engram@localhost:5432/postgres cargo test -p engram-store --test postgres`.
//! Each test creates its own schema (`engram_test_<uuid>`) and leaves it behind, so point this at a
//! throwaway database.
//! Without the variable every test returns early.

#![cfg(feature = "postgres")]

use engram_store::{PgOptions, PostgresStore};

type S = PostgresStore;

/// A store in a fresh schema; `None` when `ENGRAM_TEST_POSTGRES_URL` is unset.
async fn pg_store() -> Option<PostgresStore> {
    let url = std::env::var("ENGRAM_TEST_POSTGRES_URL").ok().filter(|u| !u.is_empty())?;
    let opts = PgOptions {
        url,
        schema: format!("engram_test_{}", uuid::Uuid::new_v4().simple()),
        max_connections: 4,
    };
    Some(PostgresStore::connect(&opts).await.expect("connect to ENGRAM_TEST_POSTGRES_URL"))
}

macro_rules! fresh {
    () => {
        match pg_store().await {
            Some(s) => s,
            None => {
                eprintln!("ENGRAM_TEST_POSTGRES_URL not set; skipping");
                return;
            }
        }
    };
}

include!("common/suite.rs");

#[tokio::test]
async fn reconnect_keeps_data_and_schemas_are_isolated() {
    let Some(url) = std::env::var("ENGRAM_TEST_POSTGRES_URL").ok().filter(|u| !u.is_empty()) else {
        return;
    };
    let schema = format!("engram_test_{}", uuid::Uuid::new_v4().simple());
    let opts = PgOptions { url: url.clone(), schema: schema.clone(), max_connections: 2 };
    let m = mem(B, MemoryKind::World, "Alice adopted a golden retriever");
    {
        let s = PostgresStore::connect(&opts).await.unwrap();
        s.upsert_bank(&Bank::new(B)).await.unwrap();
        s.set_meta("embedding_dim", "64").await.unwrap();
        s.insert_memories(&[nm(m.clone())]).await.unwrap();
    }
    // migrations are idempotent and data survives a new pool
    let s = PostgresStore::connect(&opts).await.unwrap();
    assert_eq!(s.get_meta("embedding_dim").await.unwrap().as_deref(), Some("64"));
    assert_eq!(s.get_memory(B, m.id).await.unwrap().unwrap().text, m.text);
    assert_eq!(
        ids(&s.keyword_search(B, "retriever", &MemoryFilter::default(), 5).await.unwrap()),
        vec![m.id]
    );
    // another schema in the same database sees nothing
    let other = pg_store().await.unwrap();
    assert!(other.get_meta("embedding_dim").await.unwrap().is_none());
    assert!(other.list_banks().await.unwrap().is_empty());
    // concurrent first-time migrations of one schema do not race
    let race = PgOptions { url, schema: format!("engram_test_{}", uuid::Uuid::new_v4().simple()), max_connections: 2 };
    let (a, b) = tokio::join!(PostgresStore::connect(&race), PostgresStore::connect(&race));
    a.unwrap();
    b.unwrap();
}

#[tokio::test]
async fn bad_options_are_rejected() {
    let bad = PgOptions { url: "postgres://localhost/x".into(), schema: "no-dashes".into(), max_connections: 1 };
    assert!(matches!(PostgresStore::connect(&bad).await, Err(Error::Config(_))));
    let bad = PgOptions::new("postgres://localhost/x?sslmode=bogus");
    assert!(matches!(PostgresStore::connect(&bad).await, Err(Error::Config(_))));
}
