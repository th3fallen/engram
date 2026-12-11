mod common;

use std::sync::Arc;

use common::*;
use engram_types::testing::MockLlm;
use engram_types::*;

fn no_llm() -> Arc<MockLlm> {
    Arc::new(MockLlm::new())
}

fn only(strategies: &[Strategy], q: &str) -> RecallRequest {
    RecallRequest { strategies: Some(strategies.to_vec()), ..RecallRequest::new(q) }
}

fn has_source(hit: &RecallHit, s: Strategy) -> bool {
    hit.sources.iter().any(|h| h.strategy == s)
}

#[tokio::test]
async fn keyword_strategy_finds_rare_terms() {
    let e = engine(no_llm());
    let target = seed(&e, "b", "The flibbertigibbet module handles retries.", Seed::default()).await;
    seed(&e, "b", "Alice enjoys hiking in the mountains.", Seed::default()).await;
    seed(&e, "b", "The weekly sync moved to Thursday.", Seed::default()).await;

    let r = e.recall("b", only(&[Strategy::Keyword], "flibbertigibbet")).await.unwrap();
    assert_eq!(r.results.len(), 1);
    assert_eq!(r.results[0].memory.id, target);
    assert_eq!(r.results[0].sources[0].strategy, Strategy::Keyword);
    assert_eq!(r.results[0].sources[0].rank, 1);

    let r = e.recall("b", RecallRequest::new("flibbertigibbet")).await.unwrap();
    let hit = r.results.iter().find(|h| h.memory.id == target).unwrap();
    assert!(has_source(hit, Strategy::Keyword));
    assert_eq!(r.results[0].memory.id, target, "keyword + semantic agreement ranks it first");
}

#[tokio::test]
async fn temporal_strategy_uses_reference_time() {
    let e = engine(no_llm());
    let last_week = seed(&e, "b", "Alice went hiking in the Alps.", Seed { occurred: Some(ts(2026, 12, 2)), ..Default::default() }).await;
    let older = seed(&e, "b", "Alice went hiking in Norway.", Seed { occurred: Some(ts(2026, 10, 1)), ..Default::default() }).await;

    let mut req = only(&[Strategy::Temporal], "What did Alice do last week?");
    req.reference_time = Some(ts(2026, 12, 9));
    let r = e.recall("b", req).await.unwrap();
    let tr = r.time_range.clone().expect("time range detected");
    assert!(tr.expression.unwrap().to_lowercase().contains("last week"));
    assert_eq!(r.results.len(), 1);
    assert_eq!(r.results[0].memory.id, last_week);

    let mut req = RecallRequest::new("What did Alice do last week?");
    req.reference_time = Some(ts(2026, 12, 9));
    let r = e.recall("b", req).await.unwrap();
    assert_eq!(r.results[0].memory.id, last_week);
    assert!(has_source(&r.results[0], Strategy::Temporal));
    let o = r.results.iter().find(|h| h.memory.id == older).unwrap();
    assert!(!has_source(o, Strategy::Temporal));

    // No time expression → temporal strategy contributes nothing.
    let r = e.recall("b", only(&[Strategy::Temporal], "Alice hiking")).await.unwrap();
    assert!(r.time_range.is_none());
    assert!(r.results.is_empty());
}

#[tokio::test]
async fn graph_strategy_follows_entities_aliases_and_links() {
    let e = engine(no_llm());
    let b = seed(&e, "b", "Robert's sister works at Initech.", Seed { entities: &[("Robert", "person")], ..Default::default() }).await;
    let c = seed(&e, "b", "Quarterly zebra migration statistics were compiled.", Seed::default()).await;
    let d = seed(&e, "b", "Penguins prefer cold climates.", Seed::default()).await;
    // Alias "Bob" for Robert.
    let mut robert = e.deps.store.find_entity("b", "Robert").await.unwrap().unwrap();
    robert.aliases.push("Bob".into());
    e.deps.store.upsert_entity(&robert, None).await.unwrap();
    // c is causally linked to b.
    e.deps
        .store
        .add_links("b", &[MemoryLink { src: b, dst: c, kind: LinkKind::Causal, weight: 1.0 }])
        .await
        .unwrap();

    let mut req = only(&[Strategy::Graph], "Tell me about Bob");
    req.trace = true;
    let r = e.recall("b", req).await.unwrap();
    assert_eq!(r.results[0].memory.id, b);
    let graph_score = |id: Uuid| {
        r.results
            .iter()
            .find(|h| h.memory.id == id)
            .and_then(|h| h.sources.iter().find(|s| s.strategy == Strategy::Graph))
            .map(|s| s.score)
    };
    let sc = graph_score(c).expect("reached through the causal link");
    assert!(sc >= 0.4);
    if let Some(sd) = graph_score(d) {
        assert!(sd < sc, "unlinked memory scores below linked one");
    }
    let trace = r.trace.unwrap();
    let seeds = trace["graph_seeds"]["entities"].as_array().unwrap();
    assert!(seeds.iter().any(|s| s == "Robert"));
    assert!(trace["strategies"]["graph"]["count"].as_u64().unwrap() >= 2);
}

#[tokio::test]
async fn rrf_fusion_and_rerank_ordering() {
    let e = engine_with(no_llm(), test_config(), true);
    let x = seed(&e, "b", "Alice likes green tea in the morning.", Seed::default()).await;
    let y = seed(&e, "b", "Alice drinks coffee at work.", Seed::default()).await;
    let z = seed(&e, "b", "Green tea contains antioxidants.", Seed { occurred: Some(ts(2026, 1, 5)), ..Default::default() }).await;

    let r = e.recall("b", RecallRequest::new("green tea morning")).await.unwrap();
    assert_eq!(r.results[0].memory.id, x, "reranker favours full overlap");
    assert!(r.results.iter().all(|h| h.score >= 0.0 && h.score <= 1.0 + 1e-6));
    for w in r.results.windows(2) {
        assert!(w[0].score >= w[1].score);
    }
    assert!(r.results.iter().any(|h| h.memory.id == z));

    // Without the reranker the score is the normalised RRF: best = 1.0.
    let mut req = RecallRequest::new("green tea morning");
    req.rerank = Some(false);
    let r = e.recall("b", req).await.unwrap();
    assert!((r.results[0].score - 1.0).abs() < 1e-6);
    let ids: Vec<Uuid> = r.results.iter().map(|h| h.memory.id).collect();
    assert!(ids.contains(&y));
    // Fused hits found by several strategies carry all their sources.
    assert!(r.results[0].sources.len() >= 2);
}

#[tokio::test]
async fn filters_and_scopes_apply_to_every_strategy() {
    let e = engine(no_llm());
    let a = seed(&e, "b", "Alice likes tea.", Seed { user_id: Some("u1"), entities: &[("Alice", "person")], ..Default::default() }).await;
    let other = seed(&e, "b", "Alice likes coffee.", Seed { user_id: Some("u2"), entities: &[("Alice", "person")], ..Default::default() }).await;
    let obs = seed(&e, "b", "Alice is a tea person.", Seed { user_id: Some("u1"), kind: Some(MemoryKind::Observation), ..Default::default() }).await;
    // Cross-scope link must not leak u2's memory through graph expansion.
    e.deps.store.add_links("b", &[MemoryLink { src: a, dst: other, kind: LinkKind::Semantic, weight: 0.9 }]).await.unwrap();

    let mut req = RecallRequest::new("What does Alice like?");
    req.filter.user_id = Some("u1".into());
    let r = e.recall("b", req).await.unwrap();
    let ids: Vec<Uuid> = r.results.iter().map(|h| h.memory.id).collect();
    assert!(ids.contains(&a) && ids.contains(&obs));
    assert!(!ids.contains(&other));

    let mut req = RecallRequest::new("What does Alice like?");
    req.filter.user_id = Some("u1".into());
    req.kinds = Some(vec![MemoryKind::Observation]);
    let r = e.recall("b", req).await.unwrap();
    assert_eq!(r.results.iter().map(|h| h.memory.id).collect::<Vec<_>>(), vec![obs]);

    // Other banks are invisible.
    seed(&e, "other-bank", "Alice likes juice.", Seed::default()).await;
    let r = e.recall("b", RecallRequest::new("juice")).await.unwrap();
    assert!(r.results.iter().all(|h| h.memory.bank_id == "b"));
}

#[tokio::test]
async fn top_k_and_token_budget() {
    let e = engine(no_llm());
    for i in 0..12 {
        seed(&e, "b", &format!("Note {i}: the project roadmap mentions milestone number {i} for the database work."), Seed::default())
            .await;
    }
    let mut req = RecallRequest::new("project roadmap milestone");
    req.top_k = Some(5);
    let r = e.recall("b", req).await.unwrap();
    assert_eq!(r.results.len(), 5);

    let mut req = RecallRequest::new("project roadmap milestone");
    req.max_tokens = Some(50);
    let r = e.recall("b", req).await.unwrap();
    assert!(!r.results.is_empty());
    assert!(r.total_tokens <= 50);
    assert!(r.results.len() < 12);
    let sum: usize = r.results.iter().map(|h| estimate_tokens(&h.memory.text)).sum();
    assert_eq!(sum, r.total_tokens);

    // Always keeps the first result even if it alone exceeds the budget.
    let mut req = RecallRequest::new("project roadmap milestone");
    req.max_tokens = Some(1);
    let r = e.recall("b", req).await.unwrap();
    assert_eq!(r.results.len(), 1);
}

#[tokio::test]
async fn include_entities_trace_and_budget_levels() {
    let e = engine(no_llm());
    seed(&e, "b", "Alice manages the Atlas project.", Seed { entities: &[("Alice", "person"), ("Atlas", "product")], ..Default::default() }).await;
    let mut req = RecallRequest::new("Who manages Atlas?");
    req.include_entities = true;
    req.trace = true;
    req.budget = Some(Budget::High);
    let r = e.recall("b", req).await.unwrap();
    let names: Vec<&str> = r.entities.iter().map(|e| e.name.as_str()).collect();
    assert!(names.contains(&"Alice") && names.contains(&"Atlas"));
    let t = r.trace.unwrap();
    assert_eq!(t["budget"], "high");
    assert_eq!(t["candidates_per_strategy"], 100);
    assert_eq!(t["graph_hops"], 3);
    for s in ["semantic", "keyword", "graph"] {
        assert!(t["strategies"][s]["ms"].is_u64(), "{s} timing");
    }
}

#[tokio::test]
async fn recall_errors() {
    let e = engine(no_llm());
    assert!(matches!(e.recall("missing", RecallRequest::new("x")).await, Err(Error::NotFound(_))));
    e.ensure_bank("b").await.unwrap();
    assert!(matches!(e.recall("b", RecallRequest::new("  ")).await, Err(Error::Invalid(_))));
    // Empty bank → empty results.
    let r = e.recall("b", RecallRequest::new("anything at all")).await.unwrap();
    assert!(r.results.is_empty());
    assert_eq!(r.total_tokens, 0);
}

#[tokio::test]
async fn recall_over_retained_memories_end_to_end() {
    let llm = mock(vec![rule(
        "extract_facts",
        "trip",
        facts_json(&[
            fact("Alice visited Kyoto on 2026-11-20.", "world", Some("2026-11-20"), &[("Alice", "person"), ("Kyoto", "place")], &[]),
            fact("Alice bought a ceramic teapot in Kyoto.", "world", Some("2026-11-21"), &[("Alice", "person"), ("Kyoto", "place")], &[0]),
        ]),
    )]);
    let e = engine(llm);
    let mut req = content("trip report");
    req.timestamp = Some(ts(2026, 11, 22));
    e.retain("b", req).await.unwrap();
    let r = e.recall("b", RecallRequest::new("ceramic teapot from Kyoto")).await.unwrap();
    assert_eq!(r.results[0].memory.text, "Alice bought a ceramic teapot in Kyoto.");
    assert!(has_source(&r.results[0], Strategy::Graph));
}
