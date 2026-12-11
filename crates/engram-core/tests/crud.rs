mod common;

use std::sync::Arc;

use common::*;
use engram_types::testing::MockLlm;
use engram_types::*;
use serde_json::json;

fn e0() -> Arc<engram_core::Engine> {
    engine(Arc::new(MockLlm::new()))
}

async fn add(e: &engram_core::Engine, bank: &str, text: &str, user: Option<&str>, doc: Option<&str>) -> Uuid {
    let mut req = content(text);
    req.infer = Some(false);
    req.user_id = user.map(String::from);
    req.document_id = doc.map(String::from);
    e.retain(bank, req).await.unwrap().memories[0].id
}

#[tokio::test]
async fn bank_upsert_get_list_delete() {
    let e = e0();
    assert!(matches!(e.get_bank("nope").await, Err(Error::NotFound(_))));
    assert!(matches!(e.upsert_bank("bad id", BankUpsert::default()).await, Err(Error::Invalid(_))));
    assert!(matches!(e.ensure_bank("").await, Err(Error::Invalid(_))));

    let b = e
        .upsert_bank(
            "team",
            BankUpsert {
                name: Some("Team".into()),
                background: Some("I help the team.".into()),
                disposition: Some(Disposition { skepticism: 9, literalism: 0, empathy: 4 }),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(b.disposition, Disposition { skepticism: 5, literalism: 1, empathy: 4 });
    assert_eq!(b.name, "Team");

    // Partial update keeps other fields.
    let mut md = Metadata::new();
    md.insert("k".into(), json!("v"));
    let b2 = e.upsert_bank("team", BankUpsert { metadata: Some(md.clone()), ..Default::default() }).await.unwrap();
    assert_eq!(b2.name, "Team");
    assert_eq!(b2.background, "I help the team.");
    assert_eq!(b2.metadata, md);
    assert_eq!(b2.created_at, b.created_at);

    // ensure_bank returns existing.
    assert_eq!(e.ensure_bank("team").await.unwrap().name, "Team");
    let created = e.ensure_bank("fresh").await.unwrap();
    assert_eq!(created.name, "fresh");
    assert_eq!(created.disposition, Disposition::default());

    let id = add(&e, "team", "Alice likes tea.", None, None).await;
    let g = e.get_bank("team").await.unwrap();
    assert_eq!(g.stats.total_memories, 1);
    assert_eq!(g.stats.unconsolidated, 1);
    assert_eq!(g.stats.documents, 1);
    let ids: Vec<String> = e.list_banks().await.unwrap().into_iter().map(|b| b.id).collect();
    assert!(ids.contains(&"team".to_string()) && ids.contains(&"fresh".to_string()));

    assert!(e.delete_bank("team").await.unwrap());
    assert!(!e.delete_bank("team").await.unwrap());
    assert!(matches!(e.get_bank("team").await, Err(Error::NotFound(_))));
    assert!(matches!(e.get_memory("team", id).await, Err(Error::NotFound(_))));
}

#[tokio::test]
async fn memory_update_delete_and_history() {
    let e = e0();
    let id = add(&e, "b", "Alice likes tea.", Some("u1"), None).await;
    let m = e
        .update_memory(
            "b",
            id,
            MemoryUpdate { text: Some("Alice loves oolong.".into()), tags: Some(vec!["pref".into()]), occurred_start: Some(ts(2026, 3, 1)), ..Default::default() },
        )
        .await
        .unwrap();
    assert_eq!(m.text, "Alice loves oolong.");
    assert_eq!(m.tags, vec!["pref".to_string()]);
    assert_eq!(m.occurred_start, Some(ts(2026, 3, 1)));
    // Re-embedded.
    let r = e
        .recall("b", RecallRequest { strategies: Some(vec![Strategy::Semantic]), ..RecallRequest::new("oolong") })
        .await
        .unwrap();
    assert!(r.results[0].score > 0.0);
    let emb = e.deps.store.get_embedding("b", id).await.unwrap().unwrap();
    let expected = engram_types::testing::HashEmbedder::default().embed_text("Alice loves oolong.");
    assert!(cosine(&emb, &expected) > 0.999);
    // Keyword index follows the new text.
    let l = e.list_memories("b", MemoryFilter::default(), Some("oolong".into()), Page::default()).await.unwrap();
    assert_eq!(l.total, 1);

    assert!(matches!(
        e.update_memory("b", id, MemoryUpdate { text: Some("  ".into()), ..Default::default() }).await,
        Err(Error::Invalid(_))
    ));
    assert!(matches!(e.update_memory("b", new_id(), MemoryUpdate::default()).await, Err(Error::NotFound(_))));

    assert!(e.delete_memory("b", id).await.unwrap());
    assert!(!e.delete_memory("b", id).await.unwrap());
    let h = e.memory_history("b", id).await.unwrap();
    let actions: Vec<HistoryAction> = h.iter().map(|x| x.action).collect();
    assert_eq!(actions, vec![HistoryAction::Add, HistoryAction::Update, HistoryAction::Delete]);
    assert_eq!(h[1].old_text.as_deref(), Some("Alice likes tea."));
    assert_eq!(h[1].new_text.as_deref(), Some("Alice loves oolong."));
    assert_eq!(h[1].actor.as_deref(), Some("api"));
    assert_eq!(h[2].old_text.as_deref(), Some("Alice loves oolong."));
    assert!(matches!(e.memory_history("missing", id).await, Err(Error::NotFound(_))));
}

#[tokio::test]
async fn list_and_bulk_delete_memories() {
    let e = e0();
    for i in 0..5 {
        add(&e, "b", &format!("User one fact number {i} about gardening."), Some("u1"), None).await;
    }
    let u2 = add(&e, "b", "User two likes sailing.", Some("u2"), None).await;
    assert!(matches!(e.list_memories("nope", MemoryFilter::default(), None, Page::default()).await, Err(Error::NotFound(_))));

    let all = e.list_memories("b", MemoryFilter::default(), None, Page::new(2, 0)).await.unwrap();
    assert_eq!(all.total, 6);
    assert_eq!(all.memories.len(), 2);
    let f = MemoryFilter { user_id: Some("u1".into()), ..Default::default() };
    assert_eq!(e.list_memories("b", f.clone(), None, Page::default()).await.unwrap().total, 5);
    let kw = e.list_memories("b", MemoryFilter::default(), Some("sailing".into()), Page::default()).await.unwrap();
    assert_eq!(kw.total, 1);
    assert_eq!(kw.memories[0].id, u2);
    let kw = e.list_memories("b", f.clone(), Some("gardening".into()), Page::new(2, 1)).await.unwrap();
    assert_eq!(kw.total, 5);
    assert_eq!(kw.memories.len(), 2);

    assert!(matches!(e.delete_memories("b", MemoryFilter::default(), false).await, Err(Error::Invalid(_))));
    assert_eq!(e.delete_memories("b", f, false).await.unwrap(), 5);
    assert_eq!(e.list_memories("b", MemoryFilter::default(), None, Page::default()).await.unwrap().total, 1);
    assert_eq!(e.delete_memories("b", MemoryFilter::default(), true).await.unwrap(), 1);
    assert_eq!(e.memory_history("b", u2).await.unwrap().last().unwrap().action, HistoryAction::Delete);
}

#[tokio::test]
async fn entities_detail_and_graph() {
    let e = e0();
    let m1 = seed(&e, "b", "Alice and Bob founded Acme.", Seed { entities: &[("Alice", "person"), ("Bob", "person"), ("Acme", "organization")], ..Default::default() }).await;
    let m2 = seed(&e, "b", "Alice moved to Lyon.", Seed { entities: &[("Alice", "person"), ("Lyon", "place")], ..Default::default() }).await;
    let alice = e.list_entities("b", Some("ali".into()), Page::default()).await.unwrap();
    assert_eq!(alice.len(), 1);
    let d = e.get_entity("b", alice[0].id).await.unwrap();
    assert_eq!(d.entity.name, "Alice");
    let ids: Vec<Uuid> = d.memories.iter().map(|m| m.id).collect();
    assert!(ids.contains(&m1) && ids.contains(&m2));
    let related: Vec<&str> = d.related.iter().map(|r| r.entity.name.as_str()).collect();
    assert!(related.contains(&"Bob") && related.contains(&"Lyon") && related.contains(&"Acme"));
    assert!(matches!(e.get_entity("b", new_id()).await, Err(Error::NotFound(_))));

    let g = e.entity_graph("b", 10).await.unwrap();
    assert_eq!(g.nodes.len(), 4);
    assert!(!g.edges.is_empty());
    assert!(matches!(e.entity_graph("nope", 10).await, Err(Error::NotFound(_))));
    assert!(matches!(e.list_entities("nope", None, Page::default()).await, Err(Error::NotFound(_))));
}

#[tokio::test]
async fn documents_detail_and_cascade_delete() {
    let e = e0();
    let a = add(&e, "b", "Chapter one text.", None, Some("book-1")).await;
    add(&e, "b", "Unrelated note.", None, Some("note-1")).await;
    let docs = e.list_documents("b", Page::default()).await.unwrap();
    assert_eq!(docs.len(), 2);
    let d = e.get_document("b", "book-1").await.unwrap();
    assert_eq!(d.document.content, "Chapter one text.");
    assert_eq!(d.memories.iter().map(|m| m.id).collect::<Vec<_>>(), vec![a]);

    assert!(e.delete_document("b", "book-1").await.unwrap());
    assert!(!e.delete_document("b", "book-1").await.unwrap());
    assert!(matches!(e.get_document("b", "book-1").await, Err(Error::NotFound(_))));
    assert!(matches!(e.get_memory("b", a).await, Err(Error::NotFound(_))));
    assert_eq!(e.memory_history("b", a).await.unwrap().last().unwrap().action, HistoryAction::Delete);
    assert_eq!(e.list_memories("b", MemoryFilter::default(), None, Page::default()).await.unwrap().total, 1);
    assert!(matches!(e.list_documents("nope", Page::default()).await, Err(Error::NotFound(_))));
}

#[tokio::test]
async fn banks_are_isolated() {
    let e = e0();
    let a = add(&e, "one", "Secret plan for bank one.", None, None).await;
    add(&e, "two", "Bank two content.", None, None).await;
    assert!(matches!(e.get_memory("two", a).await, Err(Error::NotFound(_))));
    assert!(!e.delete_memory("two", a).await.unwrap());
    let r = e.recall("two", RecallRequest::new("secret plan")).await.unwrap();
    assert!(r.results.iter().all(|h| h.memory.bank_id == "two"));
    assert!(matches!(e.consolidate("nope").await, Err(Error::NotFound(_))));
}

#[tokio::test]
async fn reprocess_document_reextracts_with_original_scope_and_time() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let calls = Arc::new(AtomicUsize::new(0));
    let c = calls.clone();
    let llm = mock(vec![Box::new(move |req: &LlmRequest| {
        if task(req) != "TASK: extract_facts" {
            return None;
        }
        // First extraction misses a detail; the "improved" second one gets both facts.
        Some(if c.fetch_add(1, Ordering::SeqCst) == 0 {
            facts_json(&[fact("Sam bought a bike.", "world", None, &[], &[])])
        } else {
            facts_json(&[
                fact("Sam bought a used Cannondale road bike for $900.", "world", None, &[("Cannondale", "organization")], &[]),
                fact("Sam prefers messages over phone calls.", "world", None, &[], &[]),
            ])
        })
    })]);
    let e = engine(llm);
    let mut req = content("Sam: got a used Cannondale road bike for $900! Also, text me, no calls please.");
    req.document_id = Some("chat-1".into());
    req.user_id = Some("sam".into());
    req.tags = vec!["chat".into()];
    req.timestamp = Some(ts(2026, 3, 9));
    e.retain("b", req).await.unwrap();

    let r = e.reprocess_document("b", "chat-1").await.unwrap();
    assert_eq!(r.memories.len(), 2);
    let d = e.get_document("b", "chat-1").await.unwrap();
    assert_eq!(d.memories.len(), 2, "old memories are replaced");
    assert!(d.document.content.contains("Cannondale"));
    for m in &d.memories {
        assert_eq!(m.user_id.as_deref(), Some("sam"));
        assert_eq!(m.tags, vec!["chat".to_string()]);
        assert_eq!(m.mentioned_at, ts(2026, 3, 9));
    }
    assert!(matches!(e.reprocess_document("b", "nope").await, Err(Error::NotFound(_))));
}

#[tokio::test]
async fn reprocess_refuses_verbatim_documents() {
    let e = engine(mock(vec![]));
    let mut req = content("Keep this exact note.");
    req.document_id = Some("note".into());
    req.infer = Some(false);
    e.retain("b", req).await.unwrap();
    assert!(matches!(e.reprocess_document("b", "note").await, Err(Error::Invalid(_))));
}
