mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use common::*;
use engram_types::testing::{FailingLlm, MockLlm};
use engram_types::*;
use serde_json::json;

/// Mental-model handler returning versioned content citing the "tea" memory.
fn mm_handler(counter: Arc<AtomicUsize>) -> Rule {
    Box::new(move |req: &LlmRequest| {
        if task(req) != "TASK: mental_model" {
            return None;
        }
        let n = counter.fetch_add(1, Ordering::SeqCst) + 1;
        let p = user_text(req);
        let label = p
            .lines()
            .find(|l| l.starts_with("[M") && l.contains("tea"))
            .and_then(|l| l[1..].split(']').next())
            .unwrap_or("M1")
            .to_string();
        Some(json!({"content": format!("v{n}: Alice drinks tea."), "sources": [label]}).to_string())
    })
}

async fn add(e: &engram_core::Engine, bank: &str, text: &str) -> Uuid {
    let mut req = content(text);
    req.infer = Some(false);
    e.retain(bank, req).await.unwrap().memories[0].id
}

#[tokio::test]
async fn create_generates_content_and_validates() {
    let counter = Arc::new(AtomicUsize::new(0));
    let llm = mock(vec![mm_handler(counter.clone())]);
    let e = engine(llm.clone());
    let create = |name: &str, q: &str| MentalModelCreate { name: name.into(), question: q.into(), ..Default::default() };
    assert!(matches!(e.create_mental_model("nobank", create("x", "y")).await, Err(Error::NotFound(_))));
    let tea = add(&e, "b", "Alice drinks green tea daily.").await;
    add(&e, "b", "Bob plays the guitar.").await;
    assert!(matches!(e.create_mental_model("b", create(" ", "q?")).await, Err(Error::Invalid(_))));
    assert!(matches!(e.create_mental_model("b", create("n", "")).await, Err(Error::Invalid(_))));

    let m = e.create_mental_model("b", create("Drinks", "What does Alice drink?")).await.unwrap();
    assert_eq!(m.content, "v1: Alice drinks tea.");
    assert_eq!(m.source_ids, vec![tea]);
    assert!(!m.stale);
    assert!(m.auto_refresh, "defaults to config");
    assert!(m.last_refreshed_at.is_some());
    let reqs = llm.requests.lock().unwrap().clone();
    assert!(reqs[0].system.as_deref().unwrap().starts_with("TASK: mental_model\n"));
    assert!(reqs[0].json_schema.is_some());

    assert_eq!(e.list_mental_models("b").await.unwrap().len(), 1);
    assert_eq!(e.get_mental_model("b", m.id).await.unwrap(), m);

    // Explicit refresh regenerates (and sees the previous version).
    let r = e.refresh_mental_model("b", m.id).await.unwrap();
    assert_eq!(r.content, "v2: Alice drinks tea.");
    let reqs = llm.requests.lock().unwrap().clone();
    assert!(user_text(reqs.last().unwrap()).contains("v1: Alice drinks tea."));

    assert!(e.delete_mental_model("b", m.id).await.unwrap());
    assert!(matches!(e.get_mental_model("b", m.id).await, Err(Error::NotFound(_))));
    assert!(matches!(e.refresh_mental_model("b", m.id).await, Err(Error::NotFound(_))));
}

#[tokio::test]
async fn empty_bank_and_llm_failures_degrade() {
    // No memories: no LLM call, placeholder content.
    let llm = Arc::new(MockLlm::new());
    let e = engine(llm.clone());
    e.ensure_bank("b").await.unwrap();
    let m = e
        .create_mental_model("b", MentalModelCreate { name: "n".into(), question: "What is up?".into(), ..Default::default() })
        .await
        .unwrap();
    assert!(!m.content.is_empty());
    assert_eq!(llm.request_count(), 0);

    // Failing LLM: model is still saved (stale) and refresh reports the error.
    let e = engine(Arc::new(FailingLlm));
    add(&e, "b", "Alice drinks tea.").await;
    let m = e
        .create_mental_model("b", MentalModelCreate { name: "n".into(), question: "What does Alice drink?".into(), ..Default::default() })
        .await
        .unwrap();
    assert!(m.stale);
    assert!(m.content.is_empty());
    assert!(m.last_refreshed_at.is_none());
    assert!(matches!(e.refresh_mental_model("b", m.id).await, Err(Error::Llm(_))));
    // Background tick logs and carries on.
    let rep = e.run_background_once().await.unwrap();
    assert!(rep.refreshed_models.is_empty());

    // Plain-text reply is accepted as markdown; `{}` is an error for refresh.
    let e = engine(Arc::new(MockLlm::new().with_fallback("# Drinks\nAlice drinks tea.")));
    add(&e, "b", "Alice drinks tea.").await;
    let m = e
        .create_mental_model("b", MentalModelCreate { name: "n".into(), question: "What does Alice drink?".into(), ..Default::default() })
        .await
        .unwrap();
    assert_eq!(m.content, "# Drinks\nAlice drinks tea.");
}

#[tokio::test]
async fn background_tick_refreshes_stale_models_only() {
    let counter = Arc::new(AtomicUsize::new(0));
    let llm = mock(vec![mm_handler(counter.clone()), rule("consolidate", "", json!({"operations": []}).to_string())]);
    let e = engine(llm);
    add(&e, "b", "Alice drinks green tea daily.").await;
    let auto = e
        .create_mental_model("b", MentalModelCreate { name: "auto".into(), question: "What does Alice drink?".into(), ..Default::default() })
        .await
        .unwrap();
    let manual = e
        .create_mental_model(
            "b",
            MentalModelCreate { name: "manual".into(), question: "What does Alice drink?".into(), auto_refresh: Some(false), ..Default::default() },
        )
        .await
        .unwrap();
    // Fresh models are not refreshed.
    let rep = e.run_background_once().await.unwrap();
    assert!(rep.refreshed_models.is_empty());
    assert_eq!(rep.consolidation.len(), 1);
    assert_eq!(rep.consolidation[0].processed, 1);

    add(&e, "b", "Alice switched to oolong tea.").await;
    assert!(e.get_mental_model("b", auto.id).await.unwrap().stale);
    assert!(!e.get_mental_model("b", manual.id).await.unwrap().stale, "only auto-refresh models go stale");
    let rep = e.run_background_once().await.unwrap();
    assert_eq!(rep.refreshed_models, vec![auto.id]);
    let a = e.get_mental_model("b", auto.id).await.unwrap();
    assert!(!a.stale);
    assert_eq!(a.content, "v3: Alice drinks tea.");
    assert_eq!(e.get_mental_model("b", manual.id).await.unwrap().content, "v2: Alice drinks tea.");
    // Nothing stale anymore.
    assert!(e.run_background_once().await.unwrap().refreshed_models.is_empty());
}

#[tokio::test]
async fn min_refresh_interval_is_respected() {
    let counter = Arc::new(AtomicUsize::new(0));
    let llm = mock(vec![mm_handler(counter.clone())]);
    let mut cfg = test_config();
    cfg.mental_models.min_refresh_interval_secs = 3600;
    cfg.consolidation.enabled = false;
    let e = engine_with(llm, cfg, false);
    add(&e, "b", "Alice drinks tea.").await;
    let m = e
        .create_mental_model("b", MentalModelCreate { name: "n".into(), question: "What does Alice drink?".into(), ..Default::default() })
        .await
        .unwrap();
    add(&e, "b", "Alice drinks more tea.").await;
    let rep = e.run_background_once().await.unwrap();
    assert!(rep.refreshed_models.is_empty());
    assert!(rep.consolidation.is_empty(), "consolidation disabled");
    assert!(e.get_mental_model("b", m.id).await.unwrap().stale);
}

#[tokio::test]
async fn reflect_consults_relevant_mental_models() {
    let counter = Arc::new(AtomicUsize::new(0));
    let llm = mock(vec![
        mm_handler(counter),
        rule("reflect", "MENTAL MODELS", json!({"action": "answer", "answer": "Tea.", "sources": ["M1"]}).to_string()),
    ]);
    let e = engine(llm.clone());
    add(&e, "b", "Alice drinks green tea daily.").await;
    let m = e
        .create_mental_model("b", MentalModelCreate { name: "Drinks".into(), question: "What does Alice drink?".into(), ..Default::default() })
        .await
        .unwrap();
    let r = e.reflect("b", ReflectRequest::new("What does Alice drink?")).await.unwrap();
    assert_eq!(r.answer, "Tea.");
    assert_eq!(r.mental_models, vec![m.id]);
    // Unrelated question: model not included.
    let r = e.reflect("b", ReflectRequest::new("Where is the quarterly budget spreadsheet?")).await.unwrap();
    assert!(r.mental_models.is_empty());
}

#[tokio::test]
async fn spawn_worker_runs_ticks_and_zero_interval_ends() {
    let counter = Arc::new(AtomicUsize::new(0));
    let e = engine(mock(vec![mm_handler(counter)]));
    let h = e.spawn_worker(Duration::ZERO);
    tokio::time::timeout(Duration::from_secs(5), h).await.expect("ends immediately").unwrap();

    add(&e, "b", "Alice drinks tea.").await;
    let m = e
        .create_mental_model("b", MentalModelCreate { name: "n".into(), question: "What does Alice drink?".into(), ..Default::default() })
        .await
        .unwrap();
    add(&e, "b", "Alice drinks more tea.").await;
    let h = e.spawn_worker(Duration::from_millis(20));
    let mut refreshed = false;
    for _ in 0..200 {
        tokio::time::sleep(Duration::from_millis(20)).await;
        if !e.get_mental_model("b", m.id).await.unwrap().stale {
            refreshed = true;
            break;
        }
    }
    h.abort();
    assert!(refreshed, "worker refreshed the stale model");
}
