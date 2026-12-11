mod common;

use std::sync::Arc;

use common::*;
use engram_types::testing::{FailingLlm, MockLlm};
use engram_types::*;
use serde_json::json;

const ALICE_TEXT: &str = "Alice joined Acme as CTO last Monday. I recommended she try Rust. Because of that, Alice started a Rust guild.";

fn alice_facts() -> String {
    facts_json(&[
        fact(
            "Alice joined Acme as CTO on 2026-12-07.",
            "world",
            Some("2026-12-07"),
            &[("Alice", "person"), ("Acme", "organization")],
            &[],
        ),
        fact("The assistant recommended that Alice try Rust.", "experience", Some("2026-12-09"), &[("Alice", "person"), ("Rust", "product")], &[]),
        fact("Alice started a Rust guild at Acme.", "world", None, &[("alice", "person"), ("Rust", "product"), ("Acme", "organization")], &[1]),
    ])
}

#[tokio::test]
async fn retain_extracts_facts_kinds_dates_entities_and_links() {
    let llm = mock(vec![rule("extract_facts", "Alice joined Acme", alice_facts())]);
    let e = engine(llm.clone());
    let mut req = content(ALICE_TEXT);
    req.timestamp = Some(ts(2026, 12, 9));
    req.context = Some("onboarding call".into());
    req.user_id = Some("u1".into());
    req.tags = vec!["onboarding".into()];
    let resp = e.retain("b1", req).await.unwrap();

    assert_eq!(resp.bank_id, "b1");
    assert!(resp.document_id.as_deref().unwrap().starts_with("doc-"));
    assert_eq!(resp.memories.len(), 3);
    assert!(resp.memories.iter().all(|m| m.event == MemoryEvent::Add));
    assert_eq!(resp.memories[0].kind, MemoryKind::World);
    assert_eq!(resp.memories[1].kind, MemoryKind::Experience);
    assert_eq!(resp.memories[0].occurred_start.unwrap().format("%Y-%m-%d").to_string(), "2026-12-07");
    assert!(resp.memories[2].occurred_start.is_none());
    assert_eq!(resp.entities, vec!["Alice".to_string(), "Acme".to_string(), "Rust".to_string()]);
    assert_eq!(resp.memories[2].entities.len(), 3, "lower-case 'alice' resolves to Alice");

    // The extraction prompt carries the tag, the reference timestamp and the context.
    let reqs = llm.requests.lock().unwrap().clone();
    assert_eq!(reqs.len(), 1);
    assert!(reqs[0].json_schema.is_some());
    assert!(user_text(&reqs[0]).contains("2026-12-09 (Wednesday)"));
    assert!(user_text(&reqs[0]).contains("onboarding call"));

    // Stored memories carry the request fields.
    let m = e.get_memory("b1", resp.memories[0].id).await.unwrap();
    assert_eq!(m.user_id.as_deref(), Some("u1"));
    assert_eq!(m.context.as_deref(), Some("onboarding call"));
    assert_eq!(m.tags, vec!["onboarding".to_string()]);
    assert_eq!(m.mentioned_at, ts(2026, 12, 9));
    assert!(!m.consolidated);
    assert_eq!(m.document_id, resp.document_id);
    let mut ents = m.entities.clone();
    ents.sort();
    assert_eq!(ents, vec!["Acme".to_string(), "Alice".to_string()]);

    // Entities exist once each, mention counts updated.
    let alice = e.deps.store.find_entity("b1", "ALICE").await.unwrap().unwrap();
    assert_eq!(alice.entity_type, "person");
    assert_eq!(alice.mention_count, 3);
    assert_eq!(e.list_entities("b1", None, Page::default()).await.unwrap().len(), 3);

    // Links: temporal chain + causal 1 -> 2.
    let ids: Vec<Uuid> = resp.memories.iter().map(|m| m.id).collect();
    let links = neighbors(&e, "b1", ids[1]).await;
    assert!(links.iter().any(|l| l.kind == LinkKind::Temporal && l.src == ids[0] && l.dst == ids[1] && (l.weight - 0.8).abs() < 1e-6));
    assert!(links.iter().any(|l| l.kind == LinkKind::Temporal && l.src == ids[1] && l.dst == ids[2]));
    assert!(links.iter().any(|l| l.kind == LinkKind::Causal && l.src == ids[1] && l.dst == ids[2] && l.weight == 1.0));

    // History ADD (actor retain).
    let h = e.memory_history("b1", ids[0]).await.unwrap();
    assert_eq!(h.len(), 1);
    assert_eq!(h[0].action, HistoryAction::Add);
    assert_eq!(h[0].actor.as_deref(), Some("retain"));

    // Embedding model recorded.
    assert_eq!(e.deps.store.get_meta("embedding_model").await.unwrap().as_deref(), Some("hash-256"));
}

#[tokio::test]
async fn retain_creates_semantic_links_to_existing_memories() {
    let llm = mock(vec![
        rule("extract_facts", "first", facts_json(&[fact("Alice joined Acme as CTO on 2026-12-07.", "world", None, &[], &[])])),
        rule("extract_facts", "second", facts_json(&[fact("Alice joined Acme as CTO in December 2026.", "world", None, &[], &[])])),
    ]);
    let mut cfg = test_config();
    cfg.retain.semantic_link_threshold = 0.5;
    let e = engine_with(llm, cfg, false);
    let a = e.retain("b", content("first")).await.unwrap().memories[0].id;
    let b = e.retain("b", content("second")).await.unwrap().memories[0].id;
    let links = neighbors(&e, "b", b).await;
    let l = links.iter().find(|l| l.kind == LinkKind::Semantic).expect("semantic link");
    assert_eq!((l.src, l.dst), (b, a));
    assert!(l.weight >= 0.5 && l.weight <= 1.0);
}

#[tokio::test]
async fn entity_aliases_merge_by_embedding_and_name_similarity() {
    let llm = mock(vec![
        rule("extract_facts", "one", facts_json(&[fact("Bob works at Acme Corp.", "world", None, &[("Bob", "person"), ("Acme Corp", "organization")], &[])])),
        rule("extract_facts", "two", facts_json(&[fact("Carol joined Acme Corporation.", "world", None, &[("Carol", "person"), ("Acme Corporation", "organization")], &[])])),
        rule("extract_facts", "three", facts_json(&[fact("Acme Corporation hired Dan.", "world", None, &[("Acme Corporation", "other"), ("Dan", "person")], &[])])),
    ]);
    let mut cfg = test_config();
    cfg.retain.entity_merge_threshold = 0.3;
    let e = engine_with(llm, cfg, false);
    e.retain("b", content("one")).await.unwrap();
    let r2 = e.retain("b", content("two")).await.unwrap();
    assert!(r2.entities.contains(&"Acme Corp".to_string()), "merged into canonical name: {:?}", r2.entities);
    let acme = e.deps.store.find_entity("b", "Acme Corporation").await.unwrap().expect("alias lookup");
    assert_eq!(acme.name, "Acme Corp");
    assert_eq!(acme.aliases, vec!["Acme Corporation".to_string()]);
    // Third retain hits the alias exactly; the vague type does not create a new entity.
    let r3 = e.retain("b", content("three")).await.unwrap();
    assert!(r3.entities.contains(&"Acme Corp".to_string()));
    let orgs: Vec<Entity> =
        e.list_entities("b", Some("acme".into()), Page::default()).await.unwrap();
    assert_eq!(orgs.len(), 1);
    assert_eq!(orgs[0].mention_count, 3);
    // Unrelated people are not merged.
    assert!(e.deps.store.find_entity("b", "Carol").await.unwrap().is_some());
    assert!(e.deps.store.find_entity("b", "Dan").await.unwrap().is_some());
}

#[tokio::test]
async fn entity_types_must_be_compatible_to_merge() {
    let llm = mock(vec![
        rule("extract_facts", "one", facts_json(&[fact("Jordan lives in Amman.", "world", None, &[("Jordan", "person")], &[])])),
        rule("extract_facts", "two", facts_json(&[fact("Amman is the capital of Jordan the country.", "world", None, &[("Jordan country", "place")], &[])])),
    ]);
    let mut cfg = test_config();
    cfg.retain.entity_merge_threshold = 0.1;
    let e = engine_with(llm, cfg, false);
    e.retain("b", content("one")).await.unwrap();
    e.retain("b", content("two")).await.unwrap();
    assert_eq!(e.list_entities("b", None, Page::default()).await.unwrap().len(), 2);
}

#[tokio::test]
async fn append_mode_dedups_near_duplicates_with_none() {
    let llm = mock(vec![
        rule("extract_facts", "tea", facts_json(&[
            fact("Alice loves green tea.", "world", None, &[("Alice", "person")], &[]),
            fact("Alice loves green tea.", "world", None, &[("Alice", "person")], &[]),
        ])),
    ]);
    let e = engine(llm);
    let r1 = e.retain("b", content("tea")).await.unwrap();
    assert_eq!(r1.memories.len(), 2);
    assert_eq!(r1.memories[0].event, MemoryEvent::Add);
    assert_eq!(r1.memories[1].event, MemoryEvent::Noop, "in-batch duplicate");
    assert_eq!(r1.memories[1].id, r1.memories[0].id);

    let r2 = e.retain("b", content("tea again")).await.unwrap();
    assert!(r2.memories.iter().all(|m| m.event == MemoryEvent::Noop));
    assert_eq!(r2.memories[0].id, r1.memories[0].id);
    assert_eq!(r2.memories[0].text, "Alice loves green tea.");
    let total = e.list_memories("b", MemoryFilter::default(), None, Page::default()).await.unwrap().total;
    assert_eq!(total, 1);

    // A different scope is not a duplicate.
    let mut req = content("tea for u2");
    req.user_id = Some("u2".into());
    let r3 = e.retain("b", req).await.unwrap();
    assert_eq!(r3.memories[0].event, MemoryEvent::Add);
}

#[tokio::test]
async fn reconcile_mode_applies_add_update_delete_none() {
    // Reconcile handler maps texts to the short ids shown in the prompt.
    let reconcile = Box::new(|req: &LlmRequest| -> Option<String> {
        if task(req) != "TASK: reconcile" {
            return None;
        }
        let text = user_text(req);
        let id_of = |needle: &str| -> String {
            text.lines()
                .find(|l| l.starts_with('[') && l.contains(needle))
                .and_then(|l| l[1..].split(']').next())
                .unwrap()
                .to_string()
        };
        Some(
            json!({"operations": [
                {"fact": 0, "event": "UPDATE", "id": id_of("Alice likes sushi"), "text": "Alice used to like sushi but now prefers ramen."},
                {"fact": 1, "event": "DELETE", "id": id_of("Bob lives in Paris"), "text": null},
                {"fact": 2, "event": "ADD", "id": null, "text": null},
                {"fact": 3, "event": "NONE", "id": id_of("Carol works at Initech"), "text": null}
            ]})
            .to_string(),
        )
    }) as Rule;
    let llm = mock(vec![
        rule("extract_facts", "first", facts_json(&[
            fact("Alice likes sushi.", "world", None, &[("Alice", "person")], &[]),
            fact("Bob lives in Paris.", "world", None, &[("Bob", "person")], &[]),
            fact("Carol works at Initech.", "world", None, &[], &[]),
        ])),
        rule("extract_facts", "second", facts_json(&[
            fact("Alice now prefers ramen over sushi.", "world", None, &[("Alice", "person"), ("Ramen", "product")], &[]),
            fact("Bob no longer lives in Paris.", "world", None, &[], &[]),
            fact("Dave plays chess.", "world", None, &[("Dave", "person")], &[]),
            fact("Carol is employed by Initech.", "world", None, &[], &[]),
        ])),
        reconcile,
    ]);
    let mut cfg = test_config();
    cfg.retain.mode = RetainMode::Reconcile;
    let e = engine_with(llm.clone(), cfg, false);
    let r1 = e.retain("b", content("first")).await.unwrap();
    assert_eq!(r1.memories.len(), 3);
    assert_eq!(llm.request_count(), 1, "no reconcile call when the bank is empty");
    let alice_id = r1.memories[0].id;
    let bob_id = r1.memories[1].id;
    let carol_id = r1.memories[2].id;

    let r2 = e.retain("b", content("second")).await.unwrap();
    let prompt = llm.requests.lock().unwrap().iter().find(|r| task(r) == "TASK: reconcile").map(user_text).unwrap();
    for id in [alice_id, bob_id, carol_id] {
        assert!(!prompt.contains(&id.to_string()), "no raw UUIDs in the reconcile prompt");
    }
    let by_event = |ev: MemoryEvent| r2.memories.iter().filter(|m| m.event == ev).cloned().collect::<Vec<_>>();
    let upd = by_event(MemoryEvent::Update);
    assert_eq!(upd.len(), 1);
    assert_eq!(upd[0].id, alice_id);
    assert_eq!(upd[0].previous_text.as_deref(), Some("Alice likes sushi."));
    let del = by_event(MemoryEvent::Delete);
    assert_eq!(del.len(), 1);
    assert_eq!(del[0].id, bob_id);
    let add = by_event(MemoryEvent::Add);
    assert_eq!(add.len(), 1);
    assert_eq!(add[0].text, "Dave plays chess.");
    let none = by_event(MemoryEvent::Noop);
    assert_eq!(none.len(), 1);
    assert_eq!(none[0].id, carol_id);

    let alice = e.get_memory("b", alice_id).await.unwrap();
    assert_eq!(alice.text, "Alice used to like sushi but now prefers ramen.");
    assert!(alice.entities.contains(&"Ramen".to_string()));
    assert!(matches!(e.get_memory("b", bob_id).await, Err(Error::NotFound(_))));
    let h = e.memory_history("b", alice_id).await.unwrap();
    assert_eq!(h.iter().map(|x| x.action).collect::<Vec<_>>(), vec![HistoryAction::Add, HistoryAction::Update]);
    assert_eq!(h[1].new_text.as_deref(), Some("Alice used to like sushi but now prefers ramen."));
    let hb = e.memory_history("b", bob_id).await.unwrap();
    assert_eq!(hb.last().unwrap().action, HistoryAction::Delete);
    // The updated memory is re-embedded: recall by its new wording finds it first.
    let r = e
        .recall("b", RecallRequest { strategies: Some(vec![Strategy::Semantic]), ..RecallRequest::new("prefers ramen") })
        .await
        .unwrap();
    assert_eq!(r.results[0].memory.id, alice_id);
}

#[tokio::test]
async fn reconcile_falls_back_to_append_on_garbage() {
    let llm = mock(vec![
        rule("extract_facts", "first", facts_json(&[fact("Alice likes sushi.", "world", None, &[], &[])])),
        rule("extract_facts", "second", facts_json(&[fact("Alice likes sushi.", "world", None, &[], &[]), fact("Bob likes tea.", "world", None, &[], &[])])),
        rule("reconcile", "", "this is not json at all"),
    ]);
    let mut cfg = test_config();
    cfg.retain.mode = RetainMode::Reconcile;
    let e = engine_with(llm, cfg, false);
    e.retain("b", content("first")).await.unwrap();
    let r = e.retain("b", content("second")).await.unwrap();
    assert_eq!(r.memories[0].event, MemoryEvent::Noop);
    assert_eq!(r.memories[1].event, MemoryEvent::Add);
}

#[tokio::test]
async fn infer_false_stores_verbatim_without_llm() {
    let llm = Arc::new(MockLlm::new());
    let e = engine(llm.clone());
    let mut req = content("  I deployed version 2.3 to production.  ");
    req.infer = Some(false);
    req.kind = Some(MemoryKind::Experience);
    req.agent_id = Some("agent-7".into());
    let r = e.retain("b", req).await.unwrap();
    assert_eq!(llm.request_count(), 0);
    assert_eq!(r.memories.len(), 1);
    assert_eq!(r.memories[0].event, MemoryEvent::Add);
    let m = e.get_memory("b", r.memories[0].id).await.unwrap();
    assert_eq!(m.text, "I deployed version 2.3 to production.");
    assert_eq!(m.kind, MemoryKind::Experience);
    assert_eq!(m.agent_id.as_deref(), Some("agent-7"));
    assert!(m.entities.is_empty());
}

#[tokio::test]
async fn messages_are_formatted_as_transcript() {
    let llm = Arc::new(MockLlm::new());
    let e = engine(llm.clone());
    let req = RetainRequest {
        messages: Some(vec![ChatMessage::user("I moved to Berlin."), ChatMessage::assistant("Nice!")]),
        ..Default::default()
    };
    e.retain("b", req).await.unwrap();
    let reqs = llm.requests.lock().unwrap().clone();
    let u = user_text(&reqs[0]);
    assert!(u.contains("I moved to Berlin."));
    assert!(u.contains("Nice!"));
}

#[tokio::test]
async fn redaction_redacts_before_storage_and_llm() {
    let secret = "sk-proj-AbCdEfGhIjKlMnOpQrStUvWxYz0123456789abcd";
    let llm = mock(vec![rule("extract_facts", "deploy", facts_json(&[fact("The deploy key was shared.", "world", None, &[], &[])]))]);
    let e = engine(llm.clone());
    let r = e.retain("b", content(&format!("deploy with key {secret} please"))).await.unwrap();
    assert!(!r.redactions.is_empty());
    let reqs = llm.requests.lock().unwrap().clone();
    assert!(!user_text(&reqs[0]).contains(secret), "secret must never reach the LLM");
    assert!(user_text(&reqs[0]).contains("[REDACTED:"));
    let doc = e.get_document("b", r.document_id.as_deref().unwrap()).await.unwrap();
    assert!(!doc.document.content.contains(secret));

    // infer=false stores the redacted text.
    let mut req = content(&format!("my key is {secret}"));
    req.infer = Some(false);
    let r = e.retain("b", req).await.unwrap();
    let m = e.get_memory("b", r.memories[0].id).await.unwrap();
    assert!(m.text.contains("[REDACTED:") && !m.text.contains(secret));

    // Off keeps it.
    let mut req = content(&format!("raw {secret}"));
    req.infer = Some(false);
    req.redaction = Some(RedactionMode::Off);
    let r = e.retain("b", req).await.unwrap();
    assert!(r.redactions.is_empty());
    assert!(e.get_memory("b", r.memories[0].id).await.unwrap().text.contains(secret));
}

#[tokio::test]
async fn redaction_block_refuses_and_stores_nothing() {
    let llm = Arc::new(MockLlm::new());
    let mut cfg = test_config();
    cfg.redaction.mode = RedactionMode::Block;
    let e = engine_with(llm.clone(), cfg, false);
    let err = e
        .retain("blocked", content("token ghp_abcdefghijklmnopqrstuvwxyz0123456789 here"))
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Blocked(_)), "{err:?}");
    assert_eq!(llm.request_count(), 0);
    assert!(matches!(e.get_bank("blocked").await, Err(Error::NotFound(_))));
    // Clean content passes in block mode.
    let mut req = content("nothing secret here");
    req.infer = Some(false);
    assert!(e.retain("blocked", req).await.is_ok());
}

#[tokio::test]
async fn invalid_custom_redaction_pattern_falls_back_to_defaults() {
    let llm = Arc::new(MockLlm::new());
    let mut cfg = test_config();
    cfg.redaction.custom_patterns = vec!["([unclosed".into()];
    let e = engine_with(llm, cfg, false);
    let mut req = content("key sk-proj-AbCdEfGhIjKlMnOpQrStUvWxYz0123456789abcd");
    req.infer = Some(false);
    let r = e.retain("b", req).await.unwrap();
    assert!(!r.redactions.is_empty());
}

#[tokio::test]
async fn re_retaining_a_document_replaces_its_memories() {
    let llm = mock(vec![
        rule("extract_facts", "version one", facts_json(&[
            fact("The spec targets Postgres.", "world", None, &[], &[]),
            fact("The spec is owned by Erin.", "world", None, &[("Erin", "person")], &[]),
        ])),
        rule("extract_facts", "version two", facts_json(&[fact("The spec targets SQLite.", "world", None, &[], &[])])),
    ]);
    let e = engine(llm);
    let mut req = content("version one");
    req.document_id = Some("spec-1".into());
    req.metadata.insert("rev".into(), json!(1));
    let r1 = e.retain("b", req).await.unwrap();
    assert_eq!(r1.document_id.as_deref(), Some("spec-1"));
    assert_eq!(r1.memories.len(), 2);

    let mut req = content("version two");
    req.document_id = Some("spec-1".into());
    req.metadata.insert("rev".into(), json!(2));
    let r2 = e.retain("b", req).await.unwrap();
    assert_eq!(r2.memories.len(), 1);

    let d = e.get_document("b", "spec-1").await.unwrap();
    assert_eq!(d.document.content, "version two");
    assert_eq!(d.document.metadata.get("rev"), Some(&json!(2)));
    assert_eq!(d.memories.len(), 1);
    assert_eq!(d.memories[0].text, "The spec targets SQLite.");
    for old in &r1.memories {
        assert!(matches!(e.get_memory("b", old.id).await, Err(Error::NotFound(_))));
        let h = e.memory_history("b", old.id).await.unwrap();
        assert_eq!(h.last().unwrap().action, HistoryAction::Delete);
    }
    assert_eq!(e.list_documents("b", Page::default()).await.unwrap().len(), 1);
}

#[tokio::test]
async fn bad_llm_output_never_panics() {
    // Garbage → retried once, then skipped.
    let llm = Arc::new(MockLlm::new().with_fallback("I am not JSON <think>hmm</think>"));
    let e = engine(llm.clone());
    let r = e.retain("b", content("hello world")).await.unwrap();
    assert!(r.memories.is_empty());
    assert_eq!(llm.request_count(), 2);
    let reqs = llm.requests.lock().unwrap().clone();
    assert!(user_text(&reqs[1]).contains("never repeat yourself"), "retry is a fresh, brevity-hinted attempt");
    // The document is still kept.
    assert_eq!(e.list_documents("b", Page::default()).await.unwrap().len(), 1);

    // Empty object.
    let e = engine(Arc::new(MockLlm::new()));
    assert!(e.retain("b", content("hi")).await.unwrap().memories.is_empty());

    // Malformed items are skipped, sane ones kept.
    let weird = json!({"facts": [
        {"text": ""}, 5, null,
        {"text": "Kim plays the cello.", "kind": "bogus", "occurred_start": "not a date", "entities": "x", "causes": [99, -1, "a"]},
        {"text": "Kim joined an orchestra.", "kind": "observation", "entities": [{"name": ""}, {"type": "person"}, 3], "causes": [0, 1, 3]}
    ]})
    .to_string();
    let llm = Arc::new(MockLlm::new().with_fallback(weird));
    let e = engine(llm);
    let r = e.retain("b", content("kim")).await.unwrap();
    assert_eq!(r.memories.len(), 2);
    assert!(r.memories.iter().all(|m| m.kind == MemoryKind::World));
    assert!(r.memories[0].occurred_start.is_none());

    // Code fences and trailing prose are tolerated.
    let fenced = format!("Sure!\n```json\n{}\n```\nDone.", facts_json(&[fact("Lee likes jazz.", "world", None, &[], &[])]));
    let e = engine(Arc::new(MockLlm::new().with_fallback(fenced)));
    assert_eq!(e.retain("b", content("lee")).await.unwrap().memories.len(), 1);
}

#[tokio::test]
async fn llm_failure_surfaces_error_and_stores_nothing() {
    let e = engine(Arc::new(FailingLlm));
    let err = e.retain("b", content("Alice likes tea")).await.unwrap_err();
    assert!(matches!(err, Error::Llm(_)));
    assert_eq!(e.list_documents("b", Page::default()).await.unwrap().len(), 0);
}

#[tokio::test]
async fn retain_validates_input() {
    let e = engine(Arc::new(MockLlm::new()));
    assert!(matches!(e.retain("b", content("   ")).await, Err(Error::Invalid(_))));
    assert!(matches!(e.retain("b", RetainRequest::default()).await, Err(Error::Invalid(_))));
    assert!(matches!(e.retain("bad bank!", content("x")).await, Err(Error::Invalid(_))));
    let mut req = content("x");
    req.document_id = Some("bad doc id".into());
    assert!(matches!(e.retain("b", req).await, Err(Error::Invalid(_))));
}

#[tokio::test]
async fn retain_batch_is_sequential_and_dedups_across_items() {
    let llm = mock(vec![rule("extract_facts", "tea", facts_json(&[fact("Alice loves green tea.", "world", None, &[], &[])]))]);
    let e = engine(llm);
    let r = e
        .retain_batch("b", RetainBatchRequest { items: vec![content("tea"), content("tea!")] })
        .await
        .unwrap();
    assert_eq!(r.results.len(), 2);
    assert_eq!(r.results[0].memories[0].event, MemoryEvent::Add);
    assert_eq!(r.results[1].memories[0].event, MemoryEvent::Noop);
}

#[tokio::test]
async fn retain_marks_mental_models_stale() {
    let llm = mock(vec![
        rule("extract_facts", "tea", facts_json(&[fact("Alice loves green tea.", "world", None, &[], &[])])),
        rule("mental_model", "", json!({"content": "Alice likes tea.", "sources": ["M1"]}).to_string()),
    ]);
    let e = engine(llm);
    let mut req = content("seed");
    req.infer = Some(false);
    e.retain("b", req).await.unwrap();
    let mm = e
        .create_mental_model("b", MentalModelCreate { name: "drinks".into(), question: "What does Alice drink?".into(), ..Default::default() })
        .await
        .unwrap();
    assert!(!mm.stale);
    e.retain("b", content("tea")).await.unwrap();
    assert!(e.get_mental_model("b", mm.id).await.unwrap().stale);
}
