mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::*;
use engram_types::testing::{FailingLlm, MockLlm};
use engram_types::*;
use serde_json::json;

/// Label ("M3") of the prompt line containing `needle`.
fn label_of(prompt: &str, needle: &str) -> String {
    prompt
        .lines()
        .find(|l| l.starts_with("[M") && l.contains(needle))
        .and_then(|l| l[1..].split(']').next())
        .unwrap_or("M99")
        .to_string()
}

async fn seed_alice(e: &engram_core::Engine) {
    seed(e, "b", "Alice has mentored three junior Rust developers.", Seed { entities: &[("Alice", "person")], ..Default::default() }).await;
    seed(e, "b", "Alice led the Rust migration at Acme.", Seed { entities: &[("Alice", "person"), ("Acme", "organization")], ..Default::default() })
        .await;
    seed(e, "b", "The cafeteria serves pasta on Fridays.", Seed::default()).await;
}

/// Reflect handler: first round searches, second answers with an opinion whose confidence comes
/// from `confidences` (one per reflect call).
fn reflect_handler(calls: Arc<AtomicUsize>, confidences: Vec<f64>) -> Rule {
    Box::new(move |req: &LlmRequest| {
        if task(req) != "TASK: reflect" {
            return None;
        }
        let p = user_text(req);
        if !p.contains("SEARCHES ALREADY MADE") {
            return Some(json!({"action": "search", "queries": ["Alice Rust experience"]}).to_string());
        }
        let n = calls.fetch_add(1, Ordering::SeqCst);
        let conf = confidences.get(n).copied().unwrap_or(0.5);
        let m1 = label_of(&p, "mentored");
        let m2 = label_of(&p, "migration");
        Some(
            json!({
                "action": "answer",
                "answer": "Yes. Alice has mentored Rust developers and led the Rust migration.",
                "sources": [m1, m2],
                "opinions": [{"text": "Alice would be a strong lead for the Rust guild.", "confidence": conf, "evidence": [m1, m2]}],
                "structured": null
            })
            .to_string(),
        )
    })
}

#[tokio::test]
async fn reflect_search_then_answer_saves_and_dedups_opinions() {
    let calls = Arc::new(AtomicUsize::new(0));
    let llm = mock(vec![reflect_handler(calls.clone(), vec![0.8, 0.4])]);
    let e = engine(llm.clone());
    seed_alice(&e).await;
    e.upsert_bank("b", BankUpsert { background: Some("I am Ava, the engineering team's assistant.".into()), disposition: Some(Disposition { skepticism: 5, literalism: 2, empathy: 4 }), ..Default::default() })
        .await
        .unwrap();

    let r = e.reflect("b", ReflectRequest::new("Should we invite Alice to lead the Rust guild?")).await.unwrap();
    assert!(r.answer.starts_with("Yes."));
    assert_eq!(r.queries, vec!["Alice Rust experience".to_string()]);
    assert_eq!(r.sources.len(), 2);
    assert!(r.sources.iter().any(|m| m.text.contains("mentored")));
    assert_eq!(r.opinions.len(), 1);
    let op = &r.opinions[0];
    assert_eq!(op.kind, MemoryKind::Opinion);
    assert!((op.confidence.unwrap() - 0.8).abs() < 1e-6);
    assert_eq!(op.evidence.len(), 2);
    assert!(op.consolidated);
    let stored = e.get_memory("b", op.id).await.unwrap();
    assert_eq!(stored.text, "Alice would be a strong lead for the Rust guild.");
    assert!(stored.entities.contains(&"Alice".to_string()));
    let links = neighbors(&e, "b", op.id).await;
    assert_eq!(links.iter().filter(|l| l.kind == LinkKind::Evidence && l.src == op.id).count(), 2);
    let h = e.memory_history("b", op.id).await.unwrap();
    assert_eq!(h[0].action, HistoryAction::Add);
    assert_eq!(h[0].actor.as_deref(), Some("reflect"));

    // System prompt: tag, identity, disposition, today.
    let reqs = llm.requests.lock().unwrap().clone();
    let sys = reqs[0].system.clone().unwrap();
    assert!(sys.starts_with("TASK: reflect\n"));
    assert!(sys.contains("I am Ava"));
    assert!(sys.contains("Skepticism 5/5"));
    assert!(sys.contains("Literalism 2/5"));
    assert!(reqs[0].json_schema.is_some());
    assert!(user_text(&reqs[0]).contains("[M1] (world"));

    // Second reflect forms the same opinion → existing one is updated, not duplicated.
    let r2 = e.reflect("b", ReflectRequest::new("Should we invite Alice to lead the Rust guild?")).await.unwrap();
    assert_eq!(r2.opinions[0].id, op.id);
    assert!((r2.opinions[0].confidence.unwrap() - 0.6).abs() < 1e-5, "averaged confidence");
    let opinions = e
        .list_memories("b", MemoryFilter::kinds(&[MemoryKind::Opinion]), None, Page::default())
        .await
        .unwrap();
    assert_eq!(opinions.total, 1);
    assert_eq!(opinions.memories[0].evidence.len(), 2, "evidence merged without duplicates");
    let h = e.memory_history("b", op.id).await.unwrap();
    assert_eq!(h.last().unwrap().action, HistoryAction::Update);
    assert_eq!(h.last().unwrap().actor.as_deref(), Some("reflect"));
}

#[tokio::test]
async fn reflect_without_saving_opinions() {
    let calls = Arc::new(AtomicUsize::new(0));
    let e = engine(mock(vec![reflect_handler(calls, vec![0.9])]));
    seed_alice(&e).await;
    let mut req = ReflectRequest::new("Is Alice a good Rust mentor?");
    req.save_opinions = Some(false);
    let r = e.reflect("b", req).await.unwrap();
    assert_eq!(r.opinions.len(), 1);
    assert!(matches!(e.get_memory("b", r.opinions[0].id).await, Err(Error::NotFound(_))));
    let n = e.list_memories("b", MemoryFilter::kinds(&[MemoryKind::Opinion]), None, Page::default()).await.unwrap().total;
    assert_eq!(n, 0);
}

#[tokio::test]
async fn reflect_structured_output_follows_schema() {
    let schema = json!({"type": "object", "properties": {"name": {"type": "string"}, "score": {"type": "integer"}}, "required": ["name", "score"]});
    let llm = mock(vec![rule(
        "reflect",
        "RESPONSE SCHEMA",
        json!({"action": "answer", "answer": "Alice scores 5.", "sources": [], "opinions": [], "structured": {"name": "Alice", "score": 5}}).to_string(),
    )]);
    let e = engine(llm.clone());
    seed_alice(&e).await;
    let mut req = ReflectRequest::new("Rate Alice's Rust skills");
    req.response_schema = Some(schema.clone());
    let r = e.reflect("b", req).await.unwrap();
    assert_eq!(r.structured, Some(json!({"name": "Alice", "score": 5})));
    assert!(r.opinions.is_empty());
    assert!(!r.sources.is_empty(), "falls back to top used memories");
    let reqs = llm.requests.lock().unwrap().clone();
    let s = serde_json::to_string(reqs[0].json_schema.as_ref().unwrap()).unwrap();
    assert!(s.contains("\"score\""), "caller schema embedded in the structured-output schema");
}

#[tokio::test]
async fn reflect_last_round_must_answer_and_bad_output_degrades() {
    // Always "search": the loop stops after max_iterations with a fallback answer.
    let llm = mock(vec![rule("reflect", "", json!({"action": "search", "queries": ["more"]}).to_string())]);
    let e = engine(llm.clone());
    seed_alice(&e).await;
    let mut req = ReflectRequest::new("What about Alice?");
    req.max_iterations = Some(2);
    let r = e.reflect("b", req).await.unwrap();
    assert!(!r.answer.is_empty());
    assert_eq!(llm.request_count(), 2);
    let reqs = llm.requests.lock().unwrap().clone();
    assert!(user_text(&reqs[1]).contains("final round"));

    // Plain-text answer (not JSON) is used as-is.
    let e = engine(Arc::new(MockLlm::new().with_fallback("Alice is great at Rust.")));
    seed_alice(&e).await;
    let r = e.reflect("b", ReflectRequest::new("What about Alice?")).await.unwrap();
    assert_eq!(r.answer, "Alice is great at Rust.");

    // Empty object → generic answer, no panic.
    let e = engine(Arc::new(MockLlm::new()));
    let r = e
        .reflect("b2", ReflectRequest::new("anything"))
        .await;
    assert!(matches!(r, Err(Error::NotFound(_))));
    e.ensure_bank("b2").await.unwrap();
    let r = e.reflect("b2", ReflectRequest::new("anything")).await.unwrap();
    assert!(!r.answer.is_empty());
    assert!(r.sources.is_empty());

    // Garbage opinions are ignored.
    let llm = mock(vec![rule(
        "reflect",
        "",
        json!({"action": "answer", "answer": "ok", "sources": ["M77", 3, null], "opinions": [null, {"confidence": "high"}, "  "]}).to_string(),
    )]);
    let e = engine(llm);
    seed_alice(&e).await;
    let r = e.reflect("b", ReflectRequest::new("x?")).await.unwrap();
    assert_eq!(r.answer, "ok");
    assert!(r.opinions.is_empty());

    // Transport failure is an error.
    let e = engine(Arc::new(FailingLlm));
    seed_alice(&e).await;
    assert!(matches!(e.reflect("b", ReflectRequest::new("x?")).await, Err(Error::Llm(_))));
    assert!(matches!(e.reflect("b", ReflectRequest::new(" ")).await, Err(Error::Invalid(_))));
}

#[tokio::test]
async fn reflect_respects_filter_scope() {
    let llm = Arc::new(MockLlm::new().with_fallback(json!({"action": "answer", "answer": "done", "sources": ["M1", "M2"]}).to_string()));
    let e = engine(llm.clone());
    seed(&e, "b", "Alice likes tea.", Seed { user_id: Some("u1"), ..Default::default() }).await;
    seed(&e, "b", "Alice likes coffee.", Seed { user_id: Some("u2"), ..Default::default() }).await;
    let mut req = ReflectRequest::new("What does Alice like?");
    req.filter.user_id = Some("u1".into());
    let r = e.reflect("b", req).await.unwrap();
    assert_eq!(r.sources.len(), 1);
    assert_eq!(r.sources[0].text, "Alice likes tea.");
    let reqs = llm.requests.lock().unwrap().clone();
    assert!(!user_text(&reqs[0]).contains("coffee"));
}

#[tokio::test]
async fn reflect_follows_up_on_missing_part_once() {
    // The model answers straight away but says part of the question is not covered: the loop
    // searches for that part (the "missing" text is the query) and asks again.
    let llm = mock(vec![Box::new(|req: &LlmRequest| {
        if task(req) != "TASK: reflect" {
            return None;
        }
        let p = user_text(req);
        if !p.contains("SEARCHES ALREADY MADE") {
            return Some(json!({"missing": "where Alice led a migration", "action": "answer", "answer": "Alice mentors Rust developers."}).to_string());
        }
        Some(json!({"missing": "her manager's name", "action": "answer", "answer": "Alice mentors Rust developers and led the Rust migration at Acme."}).to_string())
    })]);
    let e = engine(llm.clone());
    seed_alice(&e).await;
    let mut req = ReflectRequest::new("What has Alice done?");
    req.max_iterations = Some(4);
    let r = e.reflect("b", req).await.unwrap();
    assert_eq!(r.queries, vec!["where Alice led a migration".to_string()]);
    // Second "missing" is ignored: at most one follow-up per call.
    assert_eq!(llm.request_count(), 2);
    assert!(r.answer.contains("Acme"));
}

#[tokio::test]
async fn reflect_answers_directly_when_nothing_missing() {
    for missing in [json!(null), json!("none"), json!("")] {
        let llm = mock(vec![rule("reflect", "", json!({"missing": missing, "action": "answer", "answer": "Alice mentors."}).to_string())]);
        let e = engine(llm.clone());
        seed_alice(&e).await;
        let r = e.reflect("b", ReflectRequest::new("What about Alice?")).await.unwrap();
        assert_eq!(llm.request_count(), 1, "missing = {missing}");
        assert!(r.queries.is_empty());
        assert_eq!(r.answer, "Alice mentors.");
    }
}

#[tokio::test]
async fn reflect_keeps_answer_when_followup_has_nothing_new() {
    // "missing" repeats the question itself, so there is nothing new to search: the answer stands.
    let llm = mock(vec![rule("reflect", "", json!({"missing": "What about Alice?", "action": "answer", "answer": "Alice mentors."}).to_string())]);
    let e = engine(llm.clone());
    seed_alice(&e).await;
    let r = e.reflect("b", ReflectRequest::new("What about Alice?")).await.unwrap();
    assert_eq!(llm.request_count(), 1);
    assert_eq!(r.answer, "Alice mentors.");
}

#[tokio::test]
async fn final_round_schema_only_allows_an_answer() {
    // The model keeps asking to search; the final round's schema has no "search" option.
    let llm = mock(vec![Box::new(|req: &LlmRequest| {
        if task(req) != "TASK: reflect" {
            return None;
        }
        let schema = req.json_schema.as_ref().unwrap();
        if schema["properties"]["action"]["enum"] == json!(["answer"]) {
            assert!(schema["properties"].get("queries").is_none());
            return Some(json!({"action": "answer", "answer": "Alice mentors Rust developers."}).to_string());
        }
        let p = user_text(req);
        let n = p.matches(" | ").count();
        Some(json!({"missing": "more", "action": "search", "queries": [format!("Alice detail {n}")]}).to_string())
    })]);
    let e = engine(llm.clone());
    seed_alice(&e).await;
    let mut req = ReflectRequest::new("What about Alice?");
    req.max_iterations = Some(3);
    let r = e.reflect("b", req).await.unwrap();
    assert_eq!(r.answer, "Alice mentors Rust developers.");
    assert_eq!(llm.request_count(), 3);
}
