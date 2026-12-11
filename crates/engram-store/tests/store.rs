use std::collections::HashSet;
use std::sync::Arc;

use chrono::{DateTime, Duration, TimeZone, Utc};
use engram_store::SqliteStore;
use engram_types::testing::HashEmbedder;
use engram_types::*;
use serde_json::json;

const B: &str = "bank1";

fn emb() -> HashEmbedder {
    HashEmbedder::new(64)
}

fn mem(bank: &str, kind: MemoryKind, text: &str) -> Memory {
    Memory::new(bank, kind, text)
}

fn nm(m: Memory) -> NewMemory {
    let e = emb().embed_text(&m.text);
    NewMemory {
        memory: m,
        embedding: e,
        entity_ids: vec![],
    }
}

fn nm_ents(m: Memory, ents: &[Uuid]) -> NewMemory {
    let mut n = nm(m);
    n.entity_ids = ents.to_vec();
    n
}

async fn store_with_bank() -> SqliteStore {
    let s = SqliteStore::in_memory().unwrap();
    s.upsert_bank(&Bank::new(B)).await.unwrap();
    s
}

fn ids(v: &[ScoredId]) -> Vec<Uuid> {
    v.iter().map(|s| s.id).collect()
}

fn t0() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap()
}

// ---------------------------------------------------------------------------
// meta / banks / documents
// ---------------------------------------------------------------------------

#[tokio::test]
async fn meta_roundtrip() {
    let s = SqliteStore::in_memory().unwrap();
    assert_eq!(s.get_meta("embedding_model").await.unwrap(), None);
    s.set_meta("embedding_model", "hash-64").await.unwrap();
    s.set_meta("embedding_model", "hash-128").await.unwrap();
    assert_eq!(
        s.get_meta("embedding_model").await.unwrap().as_deref(),
        Some("hash-128")
    );
}

#[tokio::test]
async fn bank_crud() {
    let s = SqliteStore::in_memory().unwrap();
    let mut b = Bank::new("user-42");
    b.background = "a helpful assistant".into();
    b.disposition = Disposition {
        skepticism: 5,
        literalism: 1,
        empathy: 4,
    };
    b.metadata.insert("team".into(), json!("eng"));
    s.upsert_bank(&b).await.unwrap();
    assert_eq!(s.get_bank("user-42").await.unwrap().unwrap(), b);

    let mut b2 = b.clone();
    b2.name = "Renamed".into();
    b2.created_at = b.created_at + Duration::days(1);
    b2.updated_at = b.updated_at + Duration::days(1);
    s.upsert_bank(&b2).await.unwrap();
    let got = s.get_bank("user-42").await.unwrap().unwrap();
    assert_eq!(got.name, "Renamed");
    assert_eq!(
        got.created_at, b.created_at,
        "created_at is preserved on update"
    );
    assert_eq!(got.updated_at, b2.updated_at);

    s.upsert_bank(&Bank::new("other")).await.unwrap();
    assert_eq!(s.list_banks().await.unwrap().len(), 2);
    assert!(matches!(
        s.upsert_bank(&Bank::new("bad id!")).await,
        Err(Error::Invalid(_))
    ));
    assert!(s.get_bank("missing").await.unwrap().is_none());

    assert!(s.delete_bank("user-42").await.unwrap());
    assert!(!s.delete_bank("user-42").await.unwrap());
    assert_eq!(s.list_banks().await.unwrap().len(), 1);
}

#[tokio::test]
async fn document_crud_and_paging() {
    let s = store_with_bank().await;
    for i in 0..5 {
        let t = t0() + Duration::minutes(i);
        s.upsert_document(&Document {
            id: format!("doc-{i}"),
            bank_id: B.into(),
            content: format!("content {i}"),
            context: Some("ctx".into()),
            metadata: Metadata::new(),
            created_at: t,
            updated_at: t,
        })
        .await
        .unwrap();
    }
    let d = s.get_document(B, "doc-2").await.unwrap().unwrap();
    assert_eq!(d.content, "content 2");
    assert!(
        s.get_document("otherbank", "doc-2")
            .await
            .unwrap()
            .is_none()
    );

    let mut d2 = d.clone();
    d2.content = "updated".into();
    s.upsert_document(&d2).await.unwrap();
    assert_eq!(
        s.get_document(B, "doc-2").await.unwrap().unwrap().content,
        "updated"
    );

    let all = s.list_documents(B, Page::all()).await.unwrap();
    assert_eq!(
        all.iter().map(|d| d.id.as_str()).collect::<Vec<_>>(),
        ["doc-4", "doc-3", "doc-2", "doc-1", "doc-0"]
    );
    let page = s.list_documents(B, Page::new(2, 1)).await.unwrap();
    assert_eq!(
        page.iter().map(|d| d.id.as_str()).collect::<Vec<_>>(),
        ["doc-3", "doc-2"]
    );
    let huge = s
        .list_documents(B, Page::new(usize::MAX, usize::MAX))
        .await
        .unwrap();
    assert!(huge.is_empty());

    assert!(s.delete_document(B, "doc-0").await.unwrap());
    assert!(!s.delete_document(B, "doc-0").await.unwrap());
}

// ---------------------------------------------------------------------------
// memories
// ---------------------------------------------------------------------------

#[tokio::test]
async fn memory_roundtrip_is_exact() {
    let s = store_with_bank().await;
    let alice = Entity::new(B, "Alice", "person");
    s.upsert_entity(&alice, None).await.unwrap();

    let mut m = mem(B, MemoryKind::Opinion, "Alice loves hiking in the Alps");
    m.context = Some("chat".into());
    m.user_id = Some("u1".into());
    m.agent_id = Some("a1".into());
    m.run_id = Some("r1".into());
    m.document_id = Some("d1".into());
    m.occurred_start = Some(Utc.with_ymd_and_hms(1066, 10, 14, 9, 0, 0).unwrap());
    m.occurred_end = Some(Utc::now() + Duration::nanoseconds(123));
    m.confidence = Some(0.734);
    m.proof_count = 3;
    m.evidence = vec![Evidence {
        memory_id: new_id(),
        quote: "she said so".into(),
    }];
    m.tags = vec!["x".into(), "y".into()];
    m.metadata.insert("n".into(), json!(1.5));
    m.metadata
        .insert("nested".into(), json!({"a": [1, 2, {"b": null}]}));
    m.entities = vec!["ignored on write".into()];
    s.insert_memories(&[nm_ents(m.clone(), &[alice.id])])
        .await
        .unwrap();

    let got = s.get_memory(B, m.id).await.unwrap().unwrap();
    let mut expected = m.clone();
    expected.entities = vec!["Alice".into()];
    assert_eq!(got, expected);
    assert!(
        s.get_memory("other", m.id).await.unwrap().is_none(),
        "bank scoping"
    );

    let e = s.get_embedding(B, m.id).await.unwrap().unwrap();
    assert_eq!(e, emb().embed_text(&m.text));
    assert!(s.get_embedding("other", m.id).await.unwrap().is_none());

    // entity bumped
    let a = s.get_entity(B, alice.id).await.unwrap().unwrap();
    assert_eq!(a.mention_count, 1);
    assert!(a.last_seen >= m.mentioned_at);

    // duplicate insert is a conflict
    assert!(matches!(
        s.insert_memories(&[nm(m.clone())]).await,
        Err(Error::Conflict(_))
    ));
}

#[tokio::test]
async fn insert_is_atomic() {
    let s = store_with_bank().await;
    let good = mem(B, MemoryKind::World, "good one");
    let bad = mem(B, MemoryKind::World, "bad one");
    let r = s
        .insert_memories(&[nm(good.clone()), nm_ents(bad, &[new_id()])])
        .await;
    assert!(matches!(r, Err(Error::Invalid(_))));
    assert!(s.get_memory(B, good.id).await.unwrap().is_none());
    assert_eq!(
        s.count_memories(B, &MemoryFilter::default()).await.unwrap(),
        0
    );
    // cache must not contain the rolled-back memory
    let q = emb().embed_text("good one");
    assert!(
        s.vector_search(B, &q, &MemoryFilter::default(), 10)
            .await
            .unwrap()
            .is_empty()
    );
    // entity from a different bank is rejected too
    let foreign = Entity::new("otherbank", "Bob", "person");
    s.upsert_entity(&foreign, None).await.unwrap();
    let r = s
        .insert_memories(&[nm_ents(mem(B, MemoryKind::World, "x"), &[foreign.id])])
        .await;
    assert!(matches!(r, Err(Error::Invalid(_))));
}

#[tokio::test]
async fn get_memories_preserves_order() {
    let s = store_with_bank().await;
    let ms: Vec<Memory> = (0..5)
        .map(|i| mem(B, MemoryKind::World, &format!("fact {i}")))
        .collect();
    s.insert_memories(&ms.iter().cloned().map(nm).collect::<Vec<_>>())
        .await
        .unwrap();
    let want = vec![ms[3].id, new_id(), ms[0].id, ms[4].id];
    let got = s.get_memories(B, &want).await.unwrap();
    assert_eq!(
        got.iter().map(|m| m.id).collect::<Vec<_>>(),
        vec![ms[3].id, ms[0].id, ms[4].id]
    );
    assert!(s.get_memories("other", &want).await.unwrap().is_empty());
    assert!(s.get_memories(B, &[]).await.unwrap().is_empty());
}

#[tokio::test]
async fn update_memory_patch() {
    let s = store_with_bank().await;
    let alice = Entity::new(B, "Alice", "person");
    let bob = Entity::new(B, "Bob", "person");
    s.upsert_entity(&alice, None).await.unwrap();
    s.upsert_entity(&bob, None).await.unwrap();
    let m = mem(B, MemoryKind::World, "Alice likes tea");
    s.insert_memories(&[nm_ents(m.clone(), &[alice.id])])
        .await
        .unwrap();
    // warm the vector cache so that the update must keep it in sync
    let _ = s
        .vector_search(B, &emb().embed_text("tea"), &MemoryFilter::default(), 5)
        .await
        .unwrap();

    let new_text = "Bob prefers strong espresso coffee";
    let patch = MemoryPatch {
        text: Some(new_text.into()),
        embedding: Some(emb().embed_text(new_text)),
        tags: Some(vec!["drinks".into()]),
        consolidated: Some(true),
        entity_ids: Some(vec![bob.id]),
        context: Some(Some("cafe".into())),
        confidence: Some(Some(0.5)),
        ..Default::default()
    };
    let up = s.update_memory(B, m.id, &patch).await.unwrap();
    assert_eq!(up.text, new_text);
    assert_eq!(up.entities, vec!["Bob".to_string()]);
    assert_eq!(up.tags, vec!["drinks".to_string()]);
    assert!(up.consolidated);
    assert_eq!(up.context.as_deref(), Some("cafe"));
    assert!(up.updated_at > m.updated_at);
    assert_eq!(up.created_at, m.created_at);
    assert_eq!(s.get_memory(B, m.id).await.unwrap().unwrap(), up);
    assert_eq!(
        s.get_entity(B, bob.id)
            .await
            .unwrap()
            .unwrap()
            .mention_count,
        1
    );

    // vector cache was updated (new vector + new filter fields)
    let hits = s
        .vector_search(
            B,
            &emb().embed_text("espresso coffee"),
            &MemoryFilter::default(),
            1,
        )
        .await
        .unwrap();
    assert_eq!(hits[0].id, m.id);
    assert!(hits[0].score > 0.5);
    let f = MemoryFilter {
        consolidated: Some(false),
        ..Default::default()
    };
    assert!(
        s.vector_search(B, &emb().embed_text("espresso"), &f, 5)
            .await
            .unwrap()
            .is_empty()
    );
    let f = MemoryFilter {
        tags: Some(vec!["drinks".into()]),
        ..Default::default()
    };
    assert_eq!(
        s.vector_search(B, &emb().embed_text("espresso"), &f, 5)
            .await
            .unwrap()
            .len(),
        1
    );

    // FTS follows the update (old text no longer matches)
    assert!(
        s.keyword_search(B, "tea", &MemoryFilter::default(), 5)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        ids(&s
            .keyword_search(B, "espresso", &MemoryFilter::default(), 5)
            .await
            .unwrap()),
        vec![m.id]
    );
    assert_eq!(
        ids(&s
            .keyword_search(B, "bob", &MemoryFilter::default(), 5)
            .await
            .unwrap()),
        vec![m.id]
    );

    // patch without embedding keeps the vector
    let up2 = s
        .update_memory(
            B,
            m.id,
            &MemoryPatch {
                kind: Some(MemoryKind::Observation),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(up2.kind, MemoryKind::Observation);
    assert_eq!(up2.text, new_text);
    assert_eq!(
        s.get_embedding(B, m.id).await.unwrap().unwrap(),
        emb().embed_text(new_text)
    );
    let f = MemoryFilter::kinds(&[MemoryKind::Observation]);
    assert_eq!(
        s.vector_search(B, &emb().embed_text("espresso"), &f, 5)
            .await
            .unwrap()
            .len(),
        1
    );

    assert!(matches!(
        s.update_memory(B, new_id(), &MemoryPatch::default()).await,
        Err(Error::NotFound(_))
    ));
    assert!(matches!(
        s.update_memory("other", m.id, &MemoryPatch::default())
            .await,
        Err(Error::NotFound(_))
    ));
}

#[tokio::test]
async fn list_memories_order_and_paging() {
    let s = store_with_bank().await;
    let mut ms = Vec::new();
    for i in 0..10 {
        let mut m = mem(B, MemoryKind::World, &format!("fact number {i}"));
        m.mentioned_at = t0() + Duration::hours(i / 2); // pairs share mentioned_at
        m.created_at = t0() + Duration::seconds(i);
        ms.push(m);
    }
    s.insert_memories(&ms.iter().cloned().map(nm).collect::<Vec<_>>())
        .await
        .unwrap();
    let all = s
        .list_memories(B, &MemoryFilter::default(), Page::all())
        .await
        .unwrap();
    let want: Vec<Uuid> = ms.iter().rev().map(|m| m.id).collect();
    assert_eq!(all.iter().map(|m| m.id).collect::<Vec<_>>(), want);
    let page = s
        .list_memories(B, &MemoryFilter::default(), Page::new(3, 2))
        .await
        .unwrap();
    assert_eq!(
        page.iter().map(|m| m.id).collect::<Vec<_>>(),
        want[2..5].to_vec()
    );
    assert_eq!(
        s.count_memories(B, &MemoryFilter::default()).await.unwrap(),
        10
    );
    assert_eq!(
        s.count_memories("other", &MemoryFilter::default())
            .await
            .unwrap(),
        0
    );
}

// ---------------------------------------------------------------------------
// filters
// ---------------------------------------------------------------------------

#[tokio::test]
async fn each_filter_field() {
    let s = store_with_bank().await;
    let mut a = mem(B, MemoryKind::World, "alpha common");
    a.user_id = Some("u1".into());
    a.agent_id = Some("ag1".into());
    a.run_id = Some("r1".into());
    a.document_id = Some("d1".into());
    a.tags = vec!["t1".into(), "t2".into()];
    a.metadata.insert("k".into(), json!(1));
    a.mentioned_at = t0();
    a.consolidated = false;
    let mut b = mem(B, MemoryKind::Experience, "beta common");
    b.user_id = Some("u2".into());
    b.tags = vec!["t3".into()];
    b.metadata.insert("k".into(), json!(1.0));
    b.mentioned_at = t0() + Duration::days(10);
    b.occurred_start = Some(t0() + Duration::days(1));
    b.occurred_end = Some(t0() + Duration::days(3));
    b.consolidated = true;
    s.insert_memories(&[nm(a.clone()), nm(b.clone())])
        .await
        .unwrap();

    let q = emb().embed_text("common");
    let check = |f: MemoryFilter, want: Vec<Uuid>| {
        let s = s.clone();
        let q = q.clone();
        async move {
            let mut want = want;
            want.sort();
            let mut l: Vec<Uuid> = s
                .list_memories(B, &f, Page::all())
                .await
                .unwrap()
                .iter()
                .map(|m| m.id)
                .collect();
            l.sort();
            assert_eq!(l, want, "list {f:?}");
            assert_eq!(
                s.count_memories(B, &f).await.unwrap() as usize,
                want.len(),
                "count {f:?}"
            );
            let mut v = ids(&s.vector_search(B, &q, &f, 10).await.unwrap());
            v.sort();
            assert_eq!(v, want, "vector {f:?}");
            let mut k = ids(&s.keyword_search(B, "common", &f, 10).await.unwrap());
            k.sort();
            assert_eq!(k, want, "keyword {f:?}");
        }
    };
    let d = MemoryFilter::default;
    check(d(), vec![a.id, b.id]).await;
    check(MemoryFilter::kinds(&[MemoryKind::World]), vec![a.id]).await;
    check(MemoryFilter::kinds(&[]), vec![]).await;
    check(
        MemoryFilter {
            user_id: Some("u2".into()),
            ..d()
        },
        vec![b.id],
    )
    .await;
    check(
        MemoryFilter {
            agent_id: Some("ag1".into()),
            ..d()
        },
        vec![a.id],
    )
    .await;
    check(
        MemoryFilter {
            run_id: Some("r1".into()),
            ..d()
        },
        vec![a.id],
    )
    .await;
    check(
        MemoryFilter {
            document_id: Some("d1".into()),
            ..d()
        },
        vec![a.id],
    )
    .await;
    check(
        MemoryFilter {
            document_id: Some("nope".into()),
            ..d()
        },
        vec![],
    )
    .await;
    check(
        MemoryFilter {
            tags: Some(vec!["t2".into(), "t3".into()]),
            ..d()
        },
        vec![a.id, b.id],
    )
    .await;
    check(
        MemoryFilter {
            tags: Some(vec!["t3".into()]),
            ..d()
        },
        vec![b.id],
    )
    .await;
    check(
        MemoryFilter {
            tags: Some(vec![]),
            ..d()
        },
        vec![a.id, b.id],
    )
    .await;
    let md = |v: serde_json::Value| Some([("k".to_string(), v)].into_iter().collect::<Metadata>());
    check(
        MemoryFilter {
            metadata: md(json!(1)),
            ..d()
        },
        vec![a.id],
    )
    .await;
    check(
        MemoryFilter {
            metadata: md(json!(1.0)),
            ..d()
        },
        vec![b.id],
    )
    .await;
    check(
        MemoryFilter {
            metadata: md(json!("1")),
            ..d()
        },
        vec![],
    )
    .await;
    check(
        MemoryFilter {
            metadata: Some(Metadata::new()),
            ..d()
        },
        vec![a.id, b.id],
    )
    .await;
    check(
        MemoryFilter {
            consolidated: Some(true),
            ..d()
        },
        vec![b.id],
    )
    .await;
    check(
        MemoryFilter {
            ids: Some(vec![b.id, new_id()]),
            ..d()
        },
        vec![b.id],
    )
    .await;
    check(
        MemoryFilter {
            ids: Some(vec![]),
            ..d()
        },
        vec![],
    )
    .await;
    // time: b spans day1..day3 (occurred), a is at t0 (mentioned_at)
    check(
        MemoryFilter {
            time_start: Some(t0() + Duration::days(2)),
            ..d()
        },
        vec![b.id],
    )
    .await;
    check(
        MemoryFilter {
            time_end: Some(t0() + Duration::hours(1)),
            ..d()
        },
        vec![a.id],
    )
    .await;
    check(
        MemoryFilter {
            time_start: Some(t0() + Duration::days(3)),
            time_end: Some(t0() + Duration::days(3)),
            ..d()
        },
        vec![b.id],
    )
    .await;
    check(
        MemoryFilter {
            time_start: Some(t0() + Duration::days(4)),
            ..d()
        },
        vec![],
    )
    .await;
}

/// Tiny deterministic PRNG (xorshift64*).
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545F4914F6CDD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn chance(&mut self, pct: u64) -> bool {
        self.below(100) < pct
    }
    fn pick<'a, T>(&mut self, v: &'a [T]) -> &'a T {
        &v[self.below(v.len() as u64) as usize]
    }
}

fn rand_time(r: &mut Rng) -> DateTime<Utc> {
    t0() + Duration::seconds(r.below(100) as i64 * 3600) + Duration::nanoseconds(r.below(3) as i64)
}

fn rand_opt_str(r: &mut Rng, pool: &[&str]) -> Option<String> {
    if r.chance(30) {
        None
    } else {
        Some(r.pick(pool).to_string())
    }
}

fn md_values() -> Vec<serde_json::Value> {
    vec![
        json!(1),
        json!(1.0),
        json!("1"),
        json!(true),
        json!(null),
        json!({"x": [1, 2]}),
        json!([1, "a"]),
    ]
}

#[tokio::test]
async fn filter_semantics_match_reference() {
    let s = store_with_bank().await;
    let mut r = Rng(0x9E3779B97F4A7C15);
    let words = ["apple", "banana", "cherry", "delta", "echo"];
    let mut all = Vec::new();
    for i in 0..300 {
        let mut m = mem(
            B,
            *r.pick(&MemoryKind::ALL),
            &format!("common {} {} item{i}", r.pick(&words), r.pick(&words)),
        );
        m.user_id = rand_opt_str(&mut r, &["u1", "u2"]);
        m.agent_id = rand_opt_str(&mut r, &["a1", "a2"]);
        m.run_id = rand_opt_str(&mut r, &["r1", "r2", "r3"]);
        m.document_id = rand_opt_str(&mut r, &["d1", "d2"]);
        m.tags = ["t1", "t2", "t3"]
            .iter()
            .filter(|_| r.chance(35))
            .map(|t| t.to_string())
            .collect();
        for k in ["k1", "k2"] {
            if r.chance(50) {
                m.metadata.insert(k.into(), r.pick(&md_values()).clone());
            }
        }
        m.mentioned_at = rand_time(&mut r);
        if r.chance(50) {
            m.occurred_start = Some(rand_time(&mut r));
        }
        if r.chance(40) {
            m.occurred_end = Some(rand_time(&mut r));
        }
        m.consolidated = r.chance(50);
        all.push(m);
    }
    // a second bank with identical-looking data must never leak
    let mut other = all[0].clone();
    other.id = new_id();
    other.bank_id = "otherbank".into();
    s.insert_memories(&[nm(other)]).await.unwrap();
    for chunk in all.chunks(50) {
        s.insert_memories(&chunk.iter().cloned().map(nm).collect::<Vec<_>>())
            .await
            .unwrap();
    }
    // reference = memories as read back from the store
    let stored = s
        .list_memories(B, &MemoryFilter::default(), Page::all())
        .await
        .unwrap();
    assert_eq!(stored.len(), all.len());
    let q = emb().embed_text("common apple");
    let mut partial_rounds = 0;

    for round in 0..250 {
        let mut f = MemoryFilter::default();
        if r.chance(30) {
            f.kinds = Some(
                MemoryKind::ALL
                    .iter()
                    .copied()
                    .filter(|_| r.chance(50))
                    .collect(),
            );
        }
        if r.chance(25) {
            f.user_id = Some(r.pick(&["u1", "u2", "zz"]).to_string());
        }
        if r.chance(25) {
            f.agent_id = Some(r.pick(&["a1", "a2"]).to_string());
        }
        if r.chance(25) {
            f.run_id = Some(r.pick(&["r1", "r2", "r3"]).to_string());
        }
        if r.chance(25) {
            f.document_id = Some(r.pick(&["d1", "d2"]).to_string());
        }
        if r.chance(30) {
            f.tags = Some(
                ["t1", "t2", "t3", "t9"]
                    .iter()
                    .filter(|_| r.chance(40))
                    .map(|t| t.to_string())
                    .collect(),
            );
        }
        if r.chance(30) {
            let mut md = Metadata::new();
            for k in ["k1", "k2", "k3"] {
                if r.chance(40) {
                    md.insert(k.into(), r.pick(&md_values()).clone());
                }
            }
            f.metadata = Some(md);
        }
        if r.chance(35) {
            f.time_start = Some(rand_time(&mut r));
        }
        if r.chance(35) {
            f.time_end = Some(rand_time(&mut r));
        }
        if r.chance(25) {
            f.consolidated = Some(r.chance(50));
        }
        if r.chance(15) {
            let mut v: Vec<Uuid> = stored
                .iter()
                .filter(|_| r.chance(20))
                .map(|m| m.id)
                .collect();
            v.push(new_id());
            f.ids = Some(v);
        }

        let expected: Vec<Uuid> = stored
            .iter()
            .filter(|m| f.matches(m))
            .map(|m| m.id)
            .collect();
        if !expected.is_empty() && expected.len() < stored.len() {
            partial_rounds += 1;
        }
        let listed: Vec<Uuid> = s
            .list_memories(B, &f, Page::all())
            .await
            .unwrap()
            .iter()
            .map(|m| m.id)
            .collect();
        assert_eq!(listed, expected, "round {round}: list {f:?}");
        assert_eq!(
            s.count_memories(B, &f).await.unwrap() as usize,
            expected.len(),
            "round {round}: count"
        );

        let exp_set: HashSet<Uuid> = expected.iter().copied().collect();
        let v = s.vector_search(B, &q, &f, 1000).await.unwrap();
        assert_eq!(
            v.iter().map(|x| x.id).collect::<HashSet<_>>(),
            exp_set,
            "round {round}: vector {f:?}"
        );
        let kw = s.keyword_search(B, "common", &f, 1000).await.unwrap();
        assert_eq!(
            kw.iter().map(|x| x.id).collect::<HashSet<_>>(),
            exp_set,
            "round {round}: keyword {f:?}"
        );

        // top-k under filter = best k among matching memories (no over-fetch loss)
        let k = 3;
        let mut best: Vec<(f32, Uuid)> = stored
            .iter()
            .filter(|m| f.matches(m))
            .map(|m| (cosine(&q, &emb().embed_text(&m.text)), m.id))
            .collect();
        best.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        let topk = s.vector_search(B, &q, &f, k).await.unwrap();
        assert_eq!(topk.len(), best.len().min(k));
        for (got, want) in topk.iter().zip(&best) {
            assert!(
                (got.score - want.0).abs() < 1e-4,
                "round {round}: score mismatch"
            );
        }
    }

    assert!(
        partial_rounds > 100,
        "generator too degenerate: {partial_rounds}"
    );

    // delete_memories honours the same semantics
    let f = MemoryFilter {
        tags: Some(vec!["t1".into()]),
        consolidated: Some(false),
        ..Default::default()
    };
    let n_expected = stored.iter().filter(|m| f.matches(m)).count() as u64;
    assert_eq!(s.delete_memories(B, &f).await.unwrap(), n_expected);
    assert_eq!(s.count_memories(B, &f).await.unwrap(), 0);
    assert_eq!(
        s.count_memories(B, &MemoryFilter::default()).await.unwrap(),
        all.len() as u64 - n_expected
    );
    assert_eq!(s.vector_search(B, &q, &f, 1000).await.unwrap().len(), 0);
    assert_eq!(
        s.count_memories("otherbank", &MemoryFilter::default())
            .await
            .unwrap(),
        1
    );
}

// ---------------------------------------------------------------------------
// search
// ---------------------------------------------------------------------------

#[tokio::test]
async fn vector_search_ordering() {
    let s = store_with_bank().await;
    let texts = [
        "Alice loves hiking in the mountains",
        "Alice enjoys hiking mountains on weekends",
        "The quarterly revenue report is due Friday",
        "Bob plays the guitar in a band",
    ];
    let ms: Vec<Memory> = texts.iter().map(|t| mem(B, MemoryKind::World, t)).collect();
    s.insert_memories(&ms.iter().cloned().map(nm).collect::<Vec<_>>())
        .await
        .unwrap();
    // a vector of a different dimension is skipped
    let mut odd = nm(mem(B, MemoryKind::World, "odd dimension hiking"));
    odd.embedding = vec![1.0; 10];
    // and a memory without embedding is fine
    let mut none = nm(mem(B, MemoryKind::World, "no embedding hiking"));
    none.embedding = vec![];
    s.insert_memories(&[odd, none]).await.unwrap();

    let q = emb().embed_text("Alice hiking mountains");
    let hits = s
        .vector_search(B, &q, &MemoryFilter::default(), 10)
        .await
        .unwrap();
    assert_eq!(hits.len(), 4);
    assert!(hits[0].id == ms[0].id || hits[0].id == ms[1].id);
    assert!(hits.windows(2).all(|w| w[0].score >= w[1].score));
    let top2: HashSet<Uuid> = hits[..2].iter().map(|h| h.id).collect();
    assert_eq!(top2, [ms[0].id, ms[1].id].into_iter().collect());
    assert_eq!(
        s.vector_search(B, &q, &MemoryFilter::default(), 1)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(
        s.vector_search(B, &q, &MemoryFilter::default(), 0)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        s.vector_search(B, &[], &MemoryFilter::default(), 5)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        s.vector_search("other", &q, &MemoryFilter::default(), 5)
            .await
            .unwrap()
            .is_empty()
    );
    // unnormalised query gives the same cosine scores
    let q2: Vec<f32> = q.iter().map(|x| x * 7.0).collect();
    let hits2 = s
        .vector_search(B, &q2, &MemoryFilter::default(), 10)
        .await
        .unwrap();
    for (a, b) in hits.iter().zip(&hits2) {
        assert_eq!(a.id, b.id);
        assert!((a.score - b.score).abs() < 1e-5);
    }
    // the 10-dim vector is found by a 10-dim query
    let h = s
        .vector_search(B, &[1.0; 10], &MemoryFilter::default(), 5)
        .await
        .unwrap();
    assert_eq!(h.len(), 1);
    assert!((h[0].score - 1.0).abs() < 1e-5);
    // deleting removes from the cache
    s.delete_memory(B, ms[0].id).await.unwrap();
    let hits = s
        .vector_search(B, &q, &MemoryFilter::default(), 10)
        .await
        .unwrap();
    assert!(!hits.iter().any(|h| h.id == ms[0].id));
}

#[tokio::test]
async fn keyword_search_ranking_and_nasty_inputs() {
    let s = store_with_bank().await;
    let paris = Entity::new(B, "Zelda", "person");
    s.upsert_entity(&paris, None).await.unwrap();
    let a = mem(
        B,
        MemoryKind::World,
        "The cat sat on the mat. The cat was happy.",
    );
    let b = mem(B, MemoryKind::World, "A dog barked at the cat");
    let mut c = mem(B, MemoryKind::World, "Running marathons is hard");
    c.context = Some("sports chat".into());
    let d = mem(B, MemoryKind::World, "Met someone at the café in Zürich 🎉");
    let e = mem(B, MemoryKind::World, "She went home");
    s.insert_memories(&[
        nm(a.clone()),
        nm(b.clone()),
        nm(c.clone()),
        nm(d.clone()),
        nm_ents(e.clone(), &[paris.id]),
    ])
    .await
    .unwrap();
    let f = MemoryFilter::default();

    let hits = s.keyword_search(B, "cat", &f, 10).await.unwrap();
    assert_eq!(ids(&hits), vec![a.id, b.id], "more occurrences rank higher");
    assert!(hits[0].score > hits[1].score && hits[1].score > 0.0);
    assert_eq!(
        ids(&s.keyword_search(B, "run", &f, 10).await.unwrap()),
        vec![c.id],
        "porter stemming"
    );
    assert_eq!(
        ids(&s.keyword_search(B, "sports", &f, 10).await.unwrap()),
        vec![c.id],
        "context indexed"
    );
    assert_eq!(
        ids(&s.keyword_search(B, "zelda", &f, 10).await.unwrap()),
        vec![e.id],
        "entity names indexed"
    );
    assert_eq!(
        ids(&s.keyword_search(B, "ZÜRICH", &f, 10).await.unwrap()),
        vec![d.id],
        "unicode case folding"
    );
    assert_eq!(
        ids(&s.keyword_search(B, "cafe", &f, 10).await.unwrap()),
        vec![d.id],
        "diacritics folded"
    );
    assert_eq!(s.keyword_search(B, "cat", &f, 1).await.unwrap().len(), 1);
    assert!(s.keyword_search(B, "cat", &f, 0).await.unwrap().is_empty());
    assert!(
        s.keyword_search("other", "cat", &f, 10)
            .await
            .unwrap()
            .is_empty()
    );

    let nasty = [
        "",
        "   ",
        "\"",
        "\"\"\"",
        "cat\"",
        "(cat",
        "cat)",
        "cat AND",
        "AND",
        "OR OR NOT",
        "NOT cat",
        "NEAR(cat dog)",
        "*",
        "cat*",
        "^cat",
        "text:cat",
        ":",
        "{text}: cat",
        "-cat",
        "+cat",
        "🎉🎉",
        "🎉cat🎉",
        "日本語のテキスト",
        "a\u{0301}",
        "\u{0301}",
        "\u{200b}",
        "\0",
        "cat\0dog",
        "'; DROP TABLE memories; --",
        "x".repeat(10_000).as_str(),
        "¹²³ ⅷ",
    ]
    .iter()
    .map(|s| s.to_string())
    .chain(std::iter::once(
        (0..500).map(|i| format!("w{i} ")).collect::<String>(),
    ))
    .collect::<Vec<_>>();
    for q in &nasty {
        let r = s.keyword_search(B, q, &f, 10).await;
        assert!(r.is_ok(), "query {q:?} failed: {r:?}");
    }
    assert!(s.keyword_search(B, "", &f, 10).await.unwrap().is_empty());
    assert!(
        s.keyword_search(B, "🎉🎉", &f, 10)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        ids(&s.keyword_search(B, "(cat", &f, 10).await.unwrap()),
        vec![a.id, b.id]
    );
    assert_eq!(
        ids(&s.keyword_search(B, "cat AND", &f, 10).await.unwrap()),
        vec![a.id, b.id]
    );
    // the table is still there
    assert_eq!(s.count_memories(B, &f).await.unwrap(), 5);
}

// ---------------------------------------------------------------------------
// entities & graph
// ---------------------------------------------------------------------------

#[tokio::test]
async fn entity_crud_and_lookup() {
    let s = store_with_bank().await;
    let e = emb();
    let mut emile = Entity::new(B, "Émile Zola", "person");
    emile.aliases = vec!["Zola".into(), "ÉMILE".into()];
    emile.metadata.insert("born".into(), json!(1840));
    s.upsert_entity(&emile, Some(&e.embed_text("Émile Zola")))
        .await
        .unwrap();
    let acme = Entity::new(B, "Acme Corp", "organization");
    s.upsert_entity(&acme, Some(&e.embed_text("Acme Corp")))
        .await
        .unwrap();
    let noemb = Entity::new(B, "Nobody", "person");
    s.upsert_entity(&noemb, None).await.unwrap();

    assert_eq!(s.get_entity(B, emile.id).await.unwrap().unwrap(), emile);
    assert!(s.get_entity("other", emile.id).await.unwrap().is_none());

    for q in ["émile zola", "ÉMILE ZOLA", "  zola ", "émile", "Émile"] {
        assert_eq!(
            s.find_entity(B, q).await.unwrap().map(|x| x.id),
            Some(emile.id),
            "find {q:?}"
        );
    }
    assert!(s.find_entity(B, "zol").await.unwrap().is_none());
    assert!(s.find_entity(B, "").await.unwrap().is_none());
    assert!(s.find_entity("other", "zola").await.unwrap().is_none());

    // search by name embedding
    let hits = s
        .search_entities(B, &e.embed_text("Acme Corp"), 5)
        .await
        .unwrap();
    assert_eq!(hits.len(), 2, "entities without embedding are skipped");
    assert_eq!(hits[0].0.id, acme.id);
    assert!((hits[0].1 - 1.0).abs() < 1e-4);

    // replace: new alias set, embedding kept when None
    let mut emile2 = emile.clone();
    emile2.aliases = vec!["EZ".into()];
    emile2.mention_count = 7;
    s.upsert_entity(&emile2, None).await.unwrap();
    assert!(s.find_entity(B, "zola").await.unwrap().is_none());
    assert_eq!(s.find_entity(B, "ez").await.unwrap().unwrap().id, emile.id);
    let hits = s
        .search_entities(B, &e.embed_text("Émile Zola"), 1)
        .await
        .unwrap();
    assert_eq!(hits[0].0.id, emile.id);

    // list ordered by mention_count, substring query on name / aliases
    let l = s.list_entities(B, None, Page::all()).await.unwrap();
    assert_eq!(l[0].id, emile.id);
    assert_eq!(l.len(), 3);
    assert_eq!(
        s.list_entities(B, Some("CORP"), Page::all())
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        s.list_entities(B, Some("ez"), Page::all()).await.unwrap()[0].id,
        emile.id
    );
    assert_eq!(
        s.list_entities(B, Some("%"), Page::all())
            .await
            .unwrap()
            .len(),
        0
    );
    assert_eq!(
        s.list_entities(B, Some(""), Page::all())
            .await
            .unwrap()
            .len(),
        3
    );
    assert_eq!(
        s.list_entities(B, None, Page::new(1, 1))
            .await
            .unwrap()
            .len(),
        1
    );

    // cross-bank id reuse is refused
    let mut hijack = acme.clone();
    hijack.bank_id = "other".into();
    assert!(matches!(
        s.upsert_entity(&hijack, None).await,
        Err(Error::Conflict(_))
    ));
}

#[tokio::test]
async fn entity_rename_updates_memories() {
    let s = store_with_bank().await;
    let mut e = Entity::new(B, "Bobby", "person");
    s.upsert_entity(&e, None).await.unwrap();
    let m = mem(B, MemoryKind::World, "went fishing");
    s.insert_memories(&[nm_ents(m.clone(), &[e.id])])
        .await
        .unwrap();
    e.name = "Robert".into();
    s.upsert_entity(&e, None).await.unwrap();
    assert_eq!(
        s.get_memory(B, m.id).await.unwrap().unwrap().entities,
        vec!["Robert".to_string()]
    );
    assert_eq!(
        ids(&s
            .keyword_search(B, "robert", &MemoryFilter::default(), 5)
            .await
            .unwrap()),
        vec![m.id]
    );
    assert!(
        s.keyword_search(B, "bobby", &MemoryFilter::default(), 5)
            .await
            .unwrap()
            .is_empty()
    );
}

struct Graph {
    s: SqliteStore,
    alice: Entity,
    bob: Entity,
    carol: Entity,
    dave: Entity,
    m: Vec<Memory>,
}

async fn graph() -> Graph {
    let s = store_with_bank().await;
    let alice = Entity::new(B, "Alice", "person");
    let bob = Entity::new(B, "Bob", "person");
    let carol = Entity::new(B, "Carol", "person");
    let dave = Entity::new(B, "Dave", "person");
    for e in [&alice, &bob, &carol, &dave] {
        s.upsert_entity(e, None).await.unwrap();
    }
    let m: Vec<Memory> = (0..4)
        .map(|i| {
            let mut m = mem(B, MemoryKind::World, &format!("memory {i}"));
            m.mentioned_at = t0() + Duration::hours(i);
            m.user_id = Some(if i == 0 { "u0".into() } else { "u1".into() });
            m
        })
        .collect();
    s.insert_memories(&[
        nm_ents(m[0].clone(), &[alice.id, bob.id, carol.id]),
        nm_ents(m[1].clone(), &[alice.id, bob.id, bob.id]), // duplicate link ignored
        nm_ents(m[2].clone(), &[alice.id]),
        nm_ents(m[3].clone(), &[dave.id]),
    ])
    .await
    .unwrap();
    Graph {
        s,
        alice,
        bob,
        carol,
        dave,
        m,
    }
}

#[tokio::test]
async fn memories_for_entities_scores() {
    let g = graph().await;
    let f = MemoryFilter::default();
    let r =
        g.s.memories_for_entities(B, &[g.alice.id, g.bob.id], &f, 10)
            .await
            .unwrap();
    assert_eq!(ids(&r), vec![g.m[1].id, g.m[0].id, g.m[2].id]);
    assert_eq!(
        r.iter().map(|x| x.score).collect::<Vec<_>>(),
        vec![2.0, 2.0, 1.0]
    );
    let r =
        g.s.memories_for_entities(B, &[g.alice.id, g.bob.id, g.carol.id, g.alice.id], &f, 1)
            .await
            .unwrap();
    assert_eq!(ids(&r), vec![g.m[0].id]);
    assert_eq!(r[0].score, 3.0);
    let uf = MemoryFilter {
        user_id: Some("u1".into()),
        ..Default::default()
    };
    let r =
        g.s.memories_for_entities(B, &[g.alice.id, g.bob.id, g.carol.id], &uf, 10)
            .await
            .unwrap();
    assert_eq!(ids(&r), vec![g.m[1].id, g.m[2].id]);
    assert!(
        g.s.memories_for_entities(B, &[], &f, 10)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        g.s.memories_for_entities("other", &[g.alice.id], &f, 10)
            .await
            .unwrap()
            .is_empty()
    );

    let a = g.s.get_entity(B, g.alice.id).await.unwrap().unwrap();
    assert_eq!(a.mention_count, 3);
    assert_eq!(a.last_seen, g.m[2].mentioned_at.max(g.alice.last_seen));
    assert_eq!(
        g.s.get_entity(B, g.bob.id)
            .await
            .unwrap()
            .unwrap()
            .mention_count,
        2
    );
    assert_eq!(
        g.s.get_memory(B, g.m[0].id)
            .await
            .unwrap()
            .unwrap()
            .entities,
        vec!["Alice", "Bob", "Carol"]
    );
}

#[tokio::test]
async fn related_entities_and_graph() {
    let g = graph().await;
    let rel = g.s.related_entities(B, g.alice.id, 10).await.unwrap();
    let rel: Vec<(Uuid, u32)> = rel.iter().map(|(e, n)| (e.id, *n)).collect();
    assert_eq!(rel, vec![(g.bob.id, 2), (g.carol.id, 1)]);
    assert_eq!(
        g.s.related_entities(B, g.alice.id, 1).await.unwrap().len(),
        1
    );
    assert!(
        g.s.related_entities(B, g.dave.id, 10)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        g.s.related_entities("other", g.alice.id, 10)
            .await
            .unwrap()
            .is_empty()
    );

    let graph = g.s.entity_graph(B, 3).await.unwrap();
    let nodes: Vec<(Uuid, u32)> = graph.nodes.iter().map(|n| (n.id, n.count)).collect();
    assert_eq!(nodes[0], (g.alice.id, 3));
    assert_eq!(nodes[1], (g.bob.id, 2));
    assert_eq!(nodes.len(), 3);
    assert_eq!(graph.nodes[0].label, "Alice");
    assert_eq!(graph.nodes[0].entity_type, "person");
    let mut edges: Vec<(HashSet<Uuid>, u32)> = graph
        .edges
        .iter()
        .map(|e| ([e.source, e.target].into_iter().collect(), e.weight))
        .collect();
    edges.sort_by_key(|e| std::cmp::Reverse(e.1));
    assert_eq!(edges.len(), 3, "alice-bob, alice-carol, bob-carol");
    assert_eq!(edges[0], ([g.alice.id, g.bob.id].into_iter().collect(), 2));
    assert!(edges[1..].iter().all(|e| e.1 == 1));
    let small = g.s.entity_graph(B, 1).await.unwrap();
    assert_eq!(small.nodes.len(), 1);
    assert!(small.edges.is_empty());
    assert!(
        g.s.entity_graph("other", 10)
            .await
            .unwrap()
            .nodes
            .is_empty()
    );
}

// ---------------------------------------------------------------------------
// links
// ---------------------------------------------------------------------------

#[tokio::test]
async fn links_and_neighbors() {
    let s = store_with_bank().await;
    let ms: Vec<Memory> = (0..4)
        .map(|i| mem(B, MemoryKind::World, &format!("m{i}")))
        .collect();
    s.insert_memories(&ms.iter().cloned().map(nm).collect::<Vec<_>>())
        .await
        .unwrap();
    let foreign = mem("other", MemoryKind::World, "foreign");
    s.insert_memories(&[nm(foreign.clone())]).await.unwrap();
    let l = |a: usize, b: usize, kind, w| MemoryLink {
        src: ms[a].id,
        dst: ms[b].id,
        kind,
        weight: w,
    };
    s.add_links(
        B,
        &[
            l(0, 1, LinkKind::Semantic, 0.5),
            l(0, 1, LinkKind::Semantic, 0.9), // upsert keeps max
            l(0, 1, LinkKind::Semantic, 0.2),
            l(0, 1, LinkKind::Temporal, 0.3),
            l(2, 0, LinkKind::Causal, 0.7),
            l(2, 3, LinkKind::Entity, 1.0),
            MemoryLink {
                src: ms[0].id,
                dst: foreign.id,
                kind: LinkKind::Semantic,
                weight: 1.0,
            }, // cross bank: ignored
            MemoryLink {
                src: ms[0].id,
                dst: new_id(),
                kind: LinkKind::Semantic,
                weight: 1.0,
            }, // dangling: ignored
        ],
    )
    .await
    .unwrap();
    let n = s.neighbors(B, &[ms[0].id], 10).await.unwrap();
    assert_eq!(
        n,
        vec![
            l(0, 1, LinkKind::Semantic, 0.9),
            l(2, 0, LinkKind::Causal, 0.7),
            l(0, 1, LinkKind::Temporal, 0.3)
        ]
    );
    assert_eq!(
        s.neighbors(B, &[ms[0].id, ms[3].id], 1).await.unwrap(),
        vec![l(2, 3, LinkKind::Entity, 1.0)]
    );
    assert!(
        s.neighbors("other", &[ms[0].id], 10)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(s.neighbors(B, &[], 10).await.unwrap().is_empty());
    assert_eq!(s.bank_stats(B).await.unwrap().links, 4);

    s.delete_memory(B, ms[0].id).await.unwrap();
    assert!(s.neighbors(B, &[ms[0].id], 10).await.unwrap().is_empty());
    assert_eq!(
        s.neighbors(B, &[ms[2].id], 10).await.unwrap(),
        vec![l(2, 3, LinkKind::Entity, 1.0)]
    );
}

// ---------------------------------------------------------------------------
// cascades & history
// ---------------------------------------------------------------------------

fn hist(
    bank: &str,
    memory_id: Uuid,
    action: HistoryAction,
    at: DateTime<Utc>,
    text: &str,
) -> HistoryEvent {
    HistoryEvent {
        id: new_id(),
        bank_id: bank.into(),
        memory_id,
        action,
        old_text: None,
        new_text: Some(text.into()),
        actor: Some("test".into()),
        created_at: at,
    }
}

#[tokio::test]
async fn delete_memory_cascades_but_keeps_history() {
    let g = graph().await;
    let s = &g.s;
    let id = g.m[0].id;
    // events added out of order: history() is oldest first
    s.add_history(&hist(
        B,
        id,
        HistoryAction::Update,
        t0() + Duration::hours(1),
        "v2",
    ))
    .await
    .unwrap();
    s.add_history(&hist(B, id, HistoryAction::Add, t0(), "v1"))
        .await
        .unwrap();
    s.add_history(&hist(
        B,
        id,
        HistoryAction::Delete,
        t0() + Duration::hours(2),
        "",
    ))
    .await
    .unwrap();
    s.add_links(
        B,
        &[MemoryLink {
            src: id,
            dst: g.m[1].id,
            kind: LinkKind::Entity,
            weight: 1.0,
        }],
    )
    .await
    .unwrap();

    assert!(s.delete_memory(B, id).await.unwrap());
    assert!(!s.delete_memory(B, id).await.unwrap());
    assert!(s.get_memory(B, id).await.unwrap().is_none());
    assert!(s.get_embedding(B, id).await.unwrap().is_none());
    assert!(s.neighbors(B, &[id], 10).await.unwrap().is_empty());
    let r = s
        .memories_for_entities(B, &[g.carol.id], &MemoryFilter::default(), 10)
        .await
        .unwrap();
    assert!(r.is_empty());
    assert!(
        s.keyword_search(B, "memory", &MemoryFilter::default(), 10)
            .await
            .unwrap()
            .iter()
            .all(|h| h.id != id)
    );
    let rel = s.related_entities(B, g.alice.id, 10).await.unwrap();
    assert_eq!(rel.len(), 1);
    assert_eq!(rel[0].1, 1);

    let h = s.history(B, id).await.unwrap();
    assert_eq!(
        h.iter().map(|e| e.action).collect::<Vec<_>>(),
        vec![
            HistoryAction::Add,
            HistoryAction::Update,
            HistoryAction::Delete
        ]
    );
    assert_eq!(h[0].new_text.as_deref(), Some("v1"));
    assert!(s.history("other", id).await.unwrap().is_empty());
}

#[tokio::test]
async fn delete_document_cascades() {
    let s = store_with_bank().await;
    let now = Utc::now();
    s.upsert_document(&Document {
        id: "doc".into(),
        bank_id: B.into(),
        content: "raw".into(),
        context: None,
        metadata: Metadata::new(),
        created_at: now,
        updated_at: now,
    })
    .await
    .unwrap();
    let mut a = mem(B, MemoryKind::World, "from the doc");
    a.document_id = Some("doc".into());
    let mut a_other_bank = mem("other", MemoryKind::World, "from the doc elsewhere");
    a_other_bank.document_id = Some("doc".into());
    let b = mem(B, MemoryKind::World, "unrelated doc");
    s.insert_memories(&[nm(a.clone()), nm(b.clone()), nm(a_other_bank.clone())])
        .await
        .unwrap();
    let q = emb().embed_text("from the doc");
    assert_eq!(
        s.vector_search(B, &q, &MemoryFilter::default(), 10)
            .await
            .unwrap()
            .len(),
        2
    );

    assert!(s.delete_document(B, "doc").await.unwrap());
    assert!(s.get_document(B, "doc").await.unwrap().is_none());
    assert!(s.get_memory(B, a.id).await.unwrap().is_none());
    assert!(s.get_memory(B, b.id).await.unwrap().is_some());
    assert!(
        s.get_memory("other", a_other_bank.id)
            .await
            .unwrap()
            .is_some()
    );
    assert_eq!(
        ids(&s
            .vector_search(B, &q, &MemoryFilter::default(), 10)
            .await
            .unwrap()),
        vec![b.id]
    );
    assert_eq!(
        ids(&s
            .keyword_search(B, "doc", &MemoryFilter::default(), 10)
            .await
            .unwrap()),
        vec![b.id]
    );
}

#[tokio::test]
async fn delete_bank_cascades_and_stats() {
    let g = graph().await;
    let s = &g.s;
    let now = Utc::now();
    s.upsert_document(&Document {
        id: "d".into(),
        bank_id: B.into(),
        content: "c".into(),
        context: None,
        metadata: Metadata::new(),
        created_at: now,
        updated_at: now,
    })
    .await
    .unwrap();
    s.add_links(
        B,
        &[MemoryLink {
            src: g.m[0].id,
            dst: g.m[1].id,
            kind: LinkKind::Entity,
            weight: 1.0,
        }],
    )
    .await
    .unwrap();
    s.add_history(&hist(B, g.m[0].id, HistoryAction::Add, now, "x"))
        .await
        .unwrap();
    let mm = mental_model(B, true);
    s.upsert_mental_model(&mm).await.unwrap();
    let mut obs = mem(B, MemoryKind::Observation, "an observation");
    obs.consolidated = true;
    s.insert_memories(&[nm(obs)]).await.unwrap();
    // keep a second bank to prove isolation
    s.upsert_bank(&Bank::new("keep")).await.unwrap();
    let keep = mem("keep", MemoryKind::World, "memory keep");
    s.insert_memories(&[nm(keep.clone())]).await.unwrap();

    let st = s.bank_stats(B).await.unwrap();
    assert_eq!(st.total_memories, 5);
    assert_eq!(st.memories_by_kind["world"], 4);
    assert_eq!(st.memories_by_kind["observation"], 1);
    assert_eq!(st.memories_by_kind["opinion"], 0);
    assert_eq!(st.entities, 4);
    assert_eq!(st.documents, 1);
    assert_eq!(st.links, 1);
    assert_eq!(st.mental_models, 1);
    assert_eq!(st.unconsolidated, 4);

    let q = emb().embed_text("memory");
    assert!(
        !s.vector_search(B, &q, &MemoryFilter::default(), 10)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(s.delete_bank(B).await.unwrap());
    let st = s.bank_stats(B).await.unwrap();
    assert_eq!(
        st.total_memories + st.entities + st.documents + st.links + st.mental_models,
        0
    );
    assert!(s.get_bank(B).await.unwrap().is_none());
    assert!(s.history(B, g.m[0].id).await.unwrap().is_empty());
    assert!(
        s.vector_search(B, &q, &MemoryFilter::default(), 10)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        s.keyword_search(B, "memory", &MemoryFilter::default(), 10)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(s.find_entity(B, "alice").await.unwrap().is_none());
    assert!(s.list_mental_models(B).await.unwrap().is_empty());
    // other bank untouched
    assert_eq!(
        ids(&s
            .keyword_search("keep", "memory", &MemoryFilter::default(), 10)
            .await
            .unwrap()),
        vec![keep.id]
    );
    assert_eq!(
        s.vector_search("keep", &q, &MemoryFilter::default(), 10)
            .await
            .unwrap()
            .len(),
        1
    );

    // the bank can be re-populated after deletion (fresh cache)
    let again = mem(B, MemoryKind::World, "memory again");
    s.insert_memories(&[nm(again.clone())]).await.unwrap();
    assert_eq!(
        ids(&s
            .vector_search(B, &q, &MemoryFilter::default(), 10)
            .await
            .unwrap()),
        vec![again.id]
    );
}

// ---------------------------------------------------------------------------
// mental models
// ---------------------------------------------------------------------------

fn mental_model(bank: &str, auto: bool) -> MentalModel {
    let now = Utc::now();
    MentalModel {
        id: new_id(),
        bank_id: bank.into(),
        name: "food".into(),
        question: "What food does the user like?".into(),
        content: "Pizza.".into(),
        source_ids: vec![new_id()],
        auto_refresh: auto,
        stale: false,
        filter: MemoryFilter {
            tags: Some(vec!["food".into()]),
            ..Default::default()
        },
        last_refreshed_at: Some(now),
        created_at: now,
        updated_at: now,
    }
}

#[tokio::test]
async fn mental_models_crud_and_stale() {
    let s = store_with_bank().await;
    let auto = mental_model(B, true);
    let manual = mental_model(B, false);
    let elsewhere = mental_model("other", true);
    for m in [&auto, &manual, &elsewhere] {
        s.upsert_mental_model(m).await.unwrap();
    }
    assert_eq!(s.get_mental_model(B, auto.id).await.unwrap().unwrap(), auto);
    assert!(
        s.get_mental_model("other", auto.id)
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(s.list_mental_models(B).await.unwrap().len(), 2);

    s.mark_mental_models_stale(B).await.unwrap();
    assert!(s.get_mental_model(B, auto.id).await.unwrap().unwrap().stale);
    assert!(
        !s.get_mental_model(B, manual.id)
            .await
            .unwrap()
            .unwrap()
            .stale
    );
    assert!(
        !s.get_mental_model("other", elsewhere.id)
            .await
            .unwrap()
            .unwrap()
            .stale
    );

    let mut refreshed = auto.clone();
    refreshed.stale = false;
    refreshed.content = "Pizza and sushi.".into();
    s.upsert_mental_model(&refreshed).await.unwrap();
    assert_eq!(
        s.get_mental_model(B, auto.id).await.unwrap().unwrap(),
        refreshed
    );

    assert!(s.delete_mental_model(B, auto.id).await.unwrap());
    assert!(!s.delete_mental_model(B, auto.id).await.unwrap());
    assert!(!s.delete_mental_model(B, elsewhere.id).await.unwrap());
    assert_eq!(s.list_mental_models(B).await.unwrap().len(), 1);
}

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

async fn concurrency_on(s: SqliteStore) {
    s.upsert_bank(&Bank::new(B)).await.unwrap();
    let s = Arc::new(s);
    let mut tasks = Vec::new();
    for t in 0..8 {
        let s = s.clone();
        tasks.push(tokio::spawn(async move {
            for i in 0..25 {
                let text = format!("task{t} item{i} shared words");
                s.insert_memories(&[nm(mem(B, MemoryKind::World, &text))])
                    .await
                    .unwrap();
                let q = emb().embed_text(&text);
                let hits = s
                    .vector_search(B, &q, &MemoryFilter::default(), 3)
                    .await
                    .unwrap();
                assert!(!hits.is_empty());
                let kw = s
                    .keyword_search(B, &format!("task{t}"), &MemoryFilter::default(), 100)
                    .await
                    .unwrap();
                assert_eq!(kw.len(), i + 1, "own writes visible");
                s.list_memories(B, &MemoryFilter::default(), Page::new(10, 0))
                    .await
                    .unwrap();
            }
        }));
    }
    for t in tasks {
        t.await.unwrap();
    }
    assert_eq!(
        s.count_memories(B, &MemoryFilter::default()).await.unwrap(),
        200
    );
    let q = emb().embed_text("shared words");
    assert_eq!(
        s.vector_search(B, &q, &MemoryFilter::default(), 1000)
            .await
            .unwrap()
            .len(),
        200
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn concurrent_in_memory() {
    concurrency_on(SqliteStore::in_memory().unwrap()).await;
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

// ---------------------------------------------------------------------------
// performance (run with: cargo test -p engram-store --release -- --ignored perf --nocapture)
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn perf_vector_search_50k() {
    const N: usize = 50_000;
    const DIM: usize = 384;
    let s = store_with_bank().await;
    let mut r = Rng(42);
    let mut batch = Vec::new();
    let t = std::time::Instant::now();
    for i in 0..N {
        let mut v: Vec<f32> = (0..DIM)
            .map(|_| (r.below(2000) as f32 / 1000.0) - 1.0)
            .collect();
        normalize(&mut v);
        let mut m = mem(
            B,
            if i % 2 == 0 {
                MemoryKind::World
            } else {
                MemoryKind::Experience
            },
            &format!("memory {i}"),
        );
        m.user_id = Some(format!("u{}", i % 10));
        batch.push(NewMemory {
            memory: m,
            embedding: v,
            entity_ids: vec![],
        });
        if batch.len() == 5000 {
            s.insert_memories(&batch).await.unwrap();
            batch.clear();
        }
    }
    eprintln!("insert {N}: {:?}", t.elapsed());
    let q: Vec<f32> = (0..DIM).map(|i| (i as f32).sin()).collect();
    let t = std::time::Instant::now();
    s.vector_search(B, &q, &MemoryFilter::default(), 10)
        .await
        .unwrap();
    eprintln!("first query (cache load): {:?}", t.elapsed());
    let runs = 20;
    let t = std::time::Instant::now();
    for _ in 0..runs {
        assert_eq!(
            s.vector_search(B, &q, &MemoryFilter::default(), 10)
                .await
                .unwrap()
                .len(),
            10
        );
    }
    eprintln!("unfiltered: {:?}/query", t.elapsed() / runs);
    let f = MemoryFilter {
        user_id: Some("u3".into()),
        kinds: Some(vec![MemoryKind::Experience]),
        ..Default::default()
    };
    let t = std::time::Instant::now();
    for _ in 0..runs {
        assert_eq!(s.vector_search(B, &q, &f, 10).await.unwrap().len(), 10);
    }
    eprintln!("filtered: {:?}/query", t.elapsed() / runs);
    let t = std::time::Instant::now();
    for _ in 0..runs {
        s.keyword_search(B, "memory 123", &MemoryFilter::default(), 10)
            .await
            .unwrap();
    }
    eprintln!("keyword: {:?}/query", t.elapsed() / runs);
}
