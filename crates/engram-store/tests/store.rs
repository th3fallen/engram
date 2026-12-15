//! SQLite run of the shared store suite, plus SQLite-only tests (files, reopen, isolation).

use engram_store::SqliteStore;

type S = SqliteStore;

macro_rules! fresh {
    () => {
        SqliteStore::in_memory().unwrap()
    };
}

include!("common/suite.rs");

// ---------------------------------------------------------------------------
// persistence & concurrency
// ---------------------------------------------------------------------------

#[tokio::test]
async fn persists_across_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested").join("dir").join("engram.db");
    let alice = Entity::new(B, "Alice", "person");
    let m = mem(B, MemoryKind::World, "Alice adopted a golden retriever");
    {
        let s = SqliteStore::open(&path).unwrap();
        s.upsert_bank(&Bank::new(B)).await.unwrap();
        s.set_meta("embedding_dim", "64").await.unwrap();
        s.upsert_entity(&alice, None).await.unwrap();
        s.insert_memories(&[nm_ents(m.clone(), &[alice.id])])
            .await
            .unwrap();
    }
    let s = SqliteStore::open(&path).unwrap();
    assert_eq!(
        s.get_meta("embedding_dim").await.unwrap().as_deref(),
        Some("64")
    );
    assert!(s.get_bank(B).await.unwrap().is_some());
    let got = s.get_memory(B, m.id).await.unwrap().unwrap();
    assert_eq!(got.text, m.text);
    assert_eq!(got.entities, vec!["Alice".to_string()]);
    let q = emb().embed_text("golden retriever");
    assert_eq!(
        ids(&s
            .vector_search(B, &q, &MemoryFilter::default(), 5)
            .await
            .unwrap()),
        vec![m.id]
    );
    assert_eq!(
        ids(&s
            .keyword_search(B, "retriever", &MemoryFilter::default(), 5)
            .await
            .unwrap()),
        vec![m.id]
    );
    assert_eq!(
        s.find_entity(B, "alice")
            .await
            .unwrap()
            .unwrap()
            .mention_count,
        1
    );
    // a third handle on the same file works concurrently (WAL)
    let s2 = SqliteStore::open(&path).unwrap();
    s2.insert_memories(&[nm(mem(B, MemoryKind::World, "second handle"))])
        .await
        .unwrap();
    assert_eq!(
        s.count_memories(B, &MemoryFilter::default()).await.unwrap(),
        2
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn concurrent_file() {
    let dir = tempfile::tempdir().unwrap();
    concurrency_on(SqliteStore::open(&dir.path().join("c.db")).unwrap()).await;
}

#[tokio::test]
async fn in_memory_instances_are_isolated() {
    let a = SqliteStore::in_memory().unwrap();
    let b = SqliteStore::in_memory().unwrap();
    a.set_meta("k", "a").await.unwrap();
    assert!(b.get_meta("k").await.unwrap().is_none());
}

