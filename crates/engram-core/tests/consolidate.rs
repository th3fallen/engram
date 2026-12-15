mod common;

use std::sync::Arc;

use common::*;
use engram_types::testing::{FailingLlm, MockLlm};
use engram_types::*;
use serde_json::json;

fn unconsolidated() -> MemoryFilter {
    MemoryFilter {
        kinds: Some(vec![MemoryKind::World, MemoryKind::Experience]),
        consolidated: Some(false),
        ..Default::default()
    }
}

/// F-label of the prompt line containing `needle`.
fn flabel(prompt: &str, needle: &str) -> String {
    prompt
        .lines()
        .find(|l| l.starts_with("[F") && l.contains(needle))
        .and_then(|l| l[1..].split(']').next())
        .unwrap()
        .to_string()
}

#[tokio::test]
async fn consolidation_creates_then_updates_observations() {
    let consolidate = Box::new(|req: &LlmRequest| -> Option<String> {
        if task(req) != "TASK: consolidate" {
            return None;
        }
        let p = user_text(req);
        if p.contains("[O1]") {
            let f = flabel(&p, "matcha");
            Some(json!({"operations": [{"op": "update", "target": "O1", "text": "Alice strongly prefers tea (green tea, matcha) over coffee.", "facts": [f]}]}).to_string())
        } else {
            let tea = flabel(&p, "green tea");
            let coffee = flabel(&p, "coffee");
            let weather = flabel(&p, "rained");
            assert_ne!(weather, tea);
            Some(
                json!({"operations": [{"op": "create", "target": null, "text": "Alice prefers tea over coffee.", "facts": [tea.clone(), coffee], "quotes": {tea: "green tea every morning"}}]})
                    .to_string(),
            )
        }
    }) as Rule;
    let llm = mock(vec![
        rule("extract_facts", "batch one", facts_json(&[
            fact("Alice drinks green tea every morning.", "world", Some("2026-11-01"), &[("Alice", "person")], &[]),
            fact("Alice dislikes coffee.", "world", Some("2026-11-03"), &[("Alice", "person"), ("Coffee", "product")], &[]),
            fact("It rained on 2026-11-02.", "world", Some("2026-11-02"), &[], &[]),
        ])),
        rule("extract_facts", "batch two", facts_json(&[fact("Alice ordered matcha tea at the cafe.", "world", Some("2026-11-20"), &[("Alice", "person")], &[])])),
        consolidate,
    ]);
    let e = engine(llm.clone());
    let mut req = content("batch one");
    req.user_id = Some("u1".into());
    req.tags = vec!["chat".into()];
    let r1 = e.retain("b", req).await.unwrap();
    assert_eq!(e.list_memories("b", unconsolidated(), None, Page::default()).await.unwrap().total, 3);

    let rep = e.consolidate("b").await.unwrap();
    assert_eq!((rep.processed, rep.created, rep.updated, rep.unchanged), (3, 1, 0, 1));
    assert_eq!(e.list_memories("b", unconsolidated(), None, Page::default()).await.unwrap().total, 0);

    let obs = e.list_memories("b", MemoryFilter::kinds(&[MemoryKind::Observation]), None, Page::default()).await.unwrap();
    assert_eq!(obs.total, 1);
    let o = &obs.memories[0];
    assert_eq!(o.text, "Alice prefers tea over coffee.");
    assert_eq!(o.proof_count, 2);
    assert_eq!(o.evidence.len(), 2);
    assert!(o.evidence.iter().any(|ev| ev.memory_id == r1.memories[0].id && ev.quote == "green tea every morning"));
    assert!(o.evidence.iter().any(|ev| ev.memory_id == r1.memories[1].id && ev.quote == "Alice dislikes coffee."));
    assert!(o.consolidated);
    assert_eq!(o.user_id.as_deref(), Some("u1"));
    assert_eq!(o.tags, vec!["chat".to_string()]);
    assert_eq!(o.occurred_start.unwrap().format("%Y-%m-%d").to_string(), "2026-11-01");
    assert_eq!(o.occurred_end.unwrap().format("%Y-%m-%d").to_string(), "2026-11-03");
    let mut ents = o.entities.clone();
    ents.sort();
    assert_eq!(ents, vec!["Alice".to_string(), "Coffee".to_string()]);
    let links = neighbors(&e, "b", o.id).await;
    assert_eq!(links.iter().filter(|l| l.kind == LinkKind::Evidence && l.src == o.id).count(), 2);
    let h = e.memory_history("b", o.id).await.unwrap();
    assert_eq!(h[0].action, HistoryAction::Add);
    assert_eq!(h[0].actor.as_deref(), Some("consolidation"));

    // Nothing left to do.
    let calls = llm.request_count();
    let rep = e.consolidate("b").await.unwrap();
    assert_eq!(rep.processed, 0);
    assert_eq!(llm.request_count(), calls);

    // New fact refines the observation.
    let mut req = content("batch two");
    req.user_id = Some("u1".into());
    let r2 = e.retain("b", req).await.unwrap();
    let rep = e.consolidate("b").await.unwrap();
    assert_eq!((rep.processed, rep.created, rep.updated, rep.unchanged), (1, 0, 1, 0));
    let o2 = e.get_memory("b", o.id).await.unwrap();
    assert_eq!(o2.text, "Alice strongly prefers tea (green tea, matcha) over coffee.");
    assert_eq!(o2.proof_count, 3);
    assert_eq!(o2.evidence.len(), 3);
    assert!(o2.evidence.iter().any(|ev| ev.memory_id == r2.memories[0].id));
    assert_eq!(o2.occurred_end.unwrap().format("%Y-%m-%d").to_string(), "2026-11-20");
    let h = e.memory_history("b", o.id).await.unwrap();
    assert_eq!(h.last().unwrap().action, HistoryAction::Update);
    assert_eq!(h.last().unwrap().old_text.as_deref(), Some("Alice prefers tea over coffee."));
    // Re-embedded: semantic recall on the new wording finds it.
    let r = e
        .recall("b", RecallRequest { strategies: Some(vec![Strategy::Semantic]), kinds: Some(vec![MemoryKind::Observation]), ..RecallRequest::new("matcha") })
        .await
        .unwrap();
    assert_eq!(r.results[0].memory.id, o.id);
}

#[tokio::test]
async fn consolidation_failure_leaves_batch_unconsolidated() {
    let e = engine(Arc::new(FailingLlm));
    for t in ["Alice likes tea.", "Bob likes coffee."] {
        let mut req = content(t);
        req.infer = Some(false);
        e.retain("b", req).await.unwrap();
    }
    let rep = e.consolidate("b").await.unwrap();
    assert_eq!(rep.processed, 0);
    assert_eq!(e.list_memories("b", unconsolidated(), None, Page::default()).await.unwrap().total, 2);

    // Garbage output is also a failed batch (retried next tick).
    let e2 = engine(Arc::new(MockLlm::new().with_fallback("no json here")));
    let mut req = content("Alice likes tea.");
    req.infer = Some(false);
    e2.retain("b", req).await.unwrap();
    let rep = e2.consolidate("b").await.unwrap();
    assert_eq!(rep.processed, 0);
    assert_eq!(e2.list_memories("b", unconsolidated(), None, Page::default()).await.unwrap().total, 1);
}

#[tokio::test]
async fn ephemeral_facts_are_marked_without_observations() {
    let llm = mock(vec![rule("consolidate", "", json!({"operations": []}).to_string())]);
    let mut cfg = test_config();
    cfg.consolidation.batch_size = 2;
    let e = engine_with(llm.clone(), cfg, false);
    for i in 0..5 {
        let mut req = content(&format!("Small talk number {i}."));
        req.infer = Some(false);
        e.retain("b", req).await.unwrap();
    }
    let rep = e.consolidate("b").await.unwrap();
    assert_eq!((rep.processed, rep.created, rep.updated, rep.unchanged), (5, 0, 0, 5));
    // Each retain is its own source (document), and batches never mix sources.
    assert_eq!(llm.request_count(), 5, "one batch per source");
    assert_eq!(e.list_memories("b", unconsolidated(), None, Page::default()).await.unwrap().total, 0);
}

#[tokio::test]
async fn max_per_tick_limits_work_and_oldest_go_first() {
    let llm = mock(vec![rule("consolidate", "", json!({"operations": []}).to_string())]);
    let mut cfg = test_config();
    cfg.consolidation.max_per_tick = 2;
    let e = engine_with(llm, cfg, false);
    let mut ids = Vec::new();
    for d in [3, 1, 2] {
        let mut req = content(&format!("Event on day {d}."));
        req.infer = Some(false);
        req.timestamp = Some(ts(2026, 1, d));
        ids.push((d, e.retain("b", req).await.unwrap().memories[0].id));
    }
    let rep = e.consolidate("b").await.unwrap();
    assert_eq!(rep.processed, 2);
    let left = e.list_memories("b", unconsolidated(), None, Page::default()).await.unwrap();
    assert_eq!(left.total, 1);
    assert_eq!(left.memories[0].id, ids[0].1, "newest (day 3) left for the next tick");
}

#[tokio::test]
async fn duplicate_create_becomes_update_and_bad_ops_are_skipped() {
    let llm = mock(vec![rule(
        "consolidate",
        "",
        json!({"operations": [
            {"op": "create", "text": "Alice prefers tea.", "facts": ["F1"]},
            {"op": "create", "text": "No support.", "facts": ["F9"]},
            {"op": "update", "target": "O5", "text": "Unknown target becomes create.", "facts": ["F1"]},
            "junk", 3, null
        ]})
        .to_string(),
    )]);
    let e = engine(llm);
    let mut req = content("Alice likes tea a lot.");
    req.infer = Some(false);
    e.retain("b", req).await.unwrap();
    let rep = e.consolidate("b").await.unwrap();
    assert_eq!(rep.created, 2);
    let mut req = content("Alice really likes tea.");
    req.infer = Some(false);
    e.retain("b", req).await.unwrap();
    // The same "create" text again → existing observation is updated instead.
    let rep = e.consolidate("b").await.unwrap();
    assert_eq!((rep.created, rep.updated), (0, 2));
    let obs = e.list_memories("b", MemoryFilter::kinds(&[MemoryKind::Observation]), None, Page::default()).await.unwrap();
    assert_eq!(obs.total, 2);
    assert!(obs.memories.iter().all(|o| o.proof_count == 2 && o.evidence.len() == 2));
}

#[tokio::test]
async fn off_topic_update_target_becomes_a_create() {
    let consolidate = Box::new(|req: &LlmRequest| -> Option<String> {
        if task(req) != "TASK: consolidate" {
            return None;
        }
        let p = user_text(req);
        if p.contains("[O1]") {
            // The model wrongly picks the lunch observation to record the new manager.
            let f = flabel(&p, "Tom Becker");
            Some(json!({"operations": [{"op": "update", "target": "O1", "text": "Tom Becker is the user's new manager at Contoso.", "facts": [f]}]}).to_string())
        } else {
            let a = flabel(&p, "vegetarian");
            let b = flabel(&p, "salad");
            Some(json!({"operations": [{"op": "create", "text": "The user needs vegetarian lunch options such as salad bars.", "facts": [a, b]}]}).to_string())
        }
    }) as Rule;
    let llm = mock(vec![
        rule("extract_facts", "lunch", facts_json(&[
            fact("The user is vegetarian.", "world", None, &[], &[]),
            fact("The user likes the salad bar near the office.", "world", None, &[], &[]),
        ])),
        rule("extract_facts", "manager", facts_json(&[fact("Tom Becker became the user's manager at Contoso.", "world", None, &[("Tom Becker", "person"), ("Contoso", "organization")], &[])])),
        consolidate,
    ]);
    let e = engine(llm);
    e.retain("b", content("lunch")).await.unwrap();
    e.consolidate("b").await.unwrap();
    e.retain("b", content("manager")).await.unwrap();
    let rep = e.consolidate("b").await.unwrap();
    assert_eq!((rep.created, rep.updated), (1, 0), "an unrelated observation must not be overwritten");
    let obs = e.list_memories("b", MemoryFilter::kinds(&[MemoryKind::Observation]), None, Page::default()).await.unwrap();
    let texts: Vec<&str> = obs.memories.iter().map(|m| m.text.as_str()).collect();
    assert_eq!(obs.total, 2, "{texts:?}");
    assert!(texts.iter().any(|t| t.contains("vegetarian lunch")));
}

#[tokio::test]
async fn oversized_observation_is_split_by_topic() {
    let long = format!(
        "The user works at Contoso as a backend engineer on the payments team, reporting to Priya Raman. {} The user is vegetarian and avoids fish, eggs and dairy at team lunches.",
        "The payments team uses Go for its services and plans to migrate the ingestion service to Rust by March 2027, with a pilot starting in January. ".repeat(3)
    );
    assert!(long.chars().count() > 450);
    let consolidate = move |req: &LlmRequest| -> Option<String> {
        if task(req) != "TASK: consolidate" {
            return None;
        }
        let p = user_text(req);
        let job = flabel(&p, "Contoso");
        let diet = flabel(&p, "vegetarian");
        Some(json!({"operations": [{"op": "create", "text": long, "facts": [job, diet]}]}).to_string())
    };
    let llm = mock(vec![
        rule("extract_facts", "two topics", facts_json(&[
            fact("The user works at Contoso as a backend engineer.", "world", None, &[("Contoso", "organization")], &[]),
            fact("The user is vegetarian.", "world", None, &[], &[]),
        ])),
        Box::new(consolidate),
        rule("split_observation", "Contoso", json!({"observations": [
            "The user works at Contoso as a backend engineer on the payments team, reporting to Priya Raman; the team uses Go and plans to move ingestion to Rust by March 2027.",
            "The user is vegetarian and avoids fish, eggs and dairy at team lunches."
        ]}).to_string()),
    ]);
    let e = engine(llm.clone());
    e.retain("b", content("two topics")).await.unwrap();
    let rep = e.consolidate("b").await.unwrap();
    assert_eq!(rep.created, 2);
    let obs = e.list_memories("b", MemoryFilter::kinds(&[MemoryKind::Observation]), None, Page::default()).await.unwrap();
    assert_eq!(obs.total, 2);
    for o in &obs.memories {
        assert!(o.text.chars().count() < 450, "{}", o.text);
        assert!(!o.evidence.is_empty(), "every part keeps supporting evidence: {}", o.text);
    }
}

#[tokio::test]
async fn failed_split_keeps_the_observation_whole() {
    let long = "Alice likes tea. ".repeat(40);
    let text = long.clone();
    let llm = mock(vec![
        rule("extract_facts", "tea", facts_json(&[
            fact("Alice likes tea.", "world", None, &[("Alice", "person")], &[]),
            fact("Alice drinks matcha on weekends.", "world", None, &[("Alice", "person")], &[]),
        ])),
        Box::new(move |req: &LlmRequest| {
            (task(req) == "TASK: consolidate").then(|| {
                let p = user_text(req);
                json!({"operations": [{"op": "create", "text": text, "facts": [flabel(&p, "likes tea"), flabel(&p, "matcha")]}]}).to_string()
            })
        }),
        // split_observation gets the fallback "{}": no parts.
    ]);
    let e = engine(llm);
    e.retain("b", content("tea")).await.unwrap();
    assert_eq!(e.consolidate("b").await.unwrap().created, 1);
    let obs = e.list_memories("b", MemoryFilter::kinds(&[MemoryKind::Observation]), None, Page::default()).await.unwrap();
    assert_eq!(obs.memories[0].text, long.trim());
}

#[tokio::test]
async fn update_that_duplicates_another_observation_merges_them() {
    let adoption = "Maya adopted a border collie mix named Biscuit from the Oregon Humane Society.";
    let consolidate = move |req: &LlmRequest| -> Option<String> {
        if task(req) != "TASK: consolidate" {
            return None;
        }
        let p = user_text(req);
        if p.contains("[O1]") {
            // The model trims the long observation down to the part another observation already says.
            let o = p.lines().find(|l| l.starts_with("[O") && l.contains("training")).and_then(|l| l[1..].split(']').next()).unwrap().to_string();
            let f = flabel(&p, "Kong");
            Some(json!({"operations": [{"op": "update", "target": o, "text": adoption, "facts": [f]}]}).to_string())
        } else {
            let a = flabel(&p, "adopted");
            let b = flabel(&p, "training");
            Some(json!({"operations": [
                {"op": "create", "text": adoption, "facts": [a]},
                {"op": "create", "text": "Maya adopted a border collie mix named Biscuit from the Oregon Humane Society, and follows a training plan for his chewing.", "facts": [b]}
            ]}).to_string())
        }
    };
    let llm = mock(vec![
        rule("extract_facts", "first", facts_json(&[
            fact("Maya adopted Biscuit, a border collie mix, from the Oregon Humane Society on 2026-02-07.", "world", None, &[("Biscuit", "other")], &[]),
            fact("Maya started a training plan for Biscuit's chewing on 2026-02-02.", "world", None, &[("Biscuit", "other")], &[]),
        ])),
        rule("extract_facts", "second", facts_json(&[fact("Maya bought Biscuit a Kong to stop the chewing.", "world", None, &[("Biscuit", "other")], &[])])),
        Box::new(consolidate),
    ]);
    let e = engine(llm);
    e.retain("b", content("first")).await.unwrap();
    assert_eq!(e.consolidate("b").await.unwrap().created, 2);
    e.retain("b", content("second")).await.unwrap();
    e.consolidate("b").await.unwrap();
    let obs = e.list_memories("b", MemoryFilter::kinds(&[MemoryKind::Observation]), None, Page::default()).await.unwrap();
    let texts: Vec<&str> = obs.memories.iter().map(|m| m.text.as_str()).collect();
    assert_eq!(obs.total, 1, "duplicate observations must be merged: {texts:?}");
    let kept = &obs.memories[0];
    assert_eq!(kept.text, adoption);
    assert_eq!(kept.evidence.len(), 3, "evidence of both observations and the new fact is kept");
}
