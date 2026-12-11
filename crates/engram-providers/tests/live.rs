//! Live tests against real local services / models. Skipped unless `ENGRAM_LIVE_TESTS=1`.
//!
//! - Ollama at http://localhost:11434 (override with `OLLAMA_HOST`) with `qwen3:8b` and
//!   `nomic-embed-text` pulled.
//! - Local fastembed models are downloaded from Hugging Face into `target/engram-live-models`
//!   (override with `ENGRAM_LIVE_MODELS_DIR`).

use std::path::PathBuf;
use std::time::Instant;

#[cfg(feature = "local")]
use engram_providers::build_reranker;
use engram_providers::{build_embedder, build_llm};
#[cfg(feature = "local")]
use engram_types::RerankerConfig;
use engram_types::{EmbeddingConfig, LlmConfig, LlmRequest, cosine};
use serde_json::{Value, json};

fn live() -> bool {
    let on = std::env::var("ENGRAM_LIVE_TESTS").map(|v| v == "1" || v.eq_ignore_ascii_case("true")).unwrap_or(false);
    if !on {
        eprintln!("skipping live test (set ENGRAM_LIVE_TESTS=1)");
    }
    on
}

fn ollama_host() -> String {
    std::env::var("OLLAMA_HOST")
        .ok()
        .filter(|h| h.starts_with("http"))
        .unwrap_or_else(|| "http://localhost:11434".into())
}

fn models_dir() -> PathBuf {
    std::env::var("ENGRAM_LIVE_MODELS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/engram-live-models"))
}

fn ollama_llm() -> LlmConfig {
    LlmConfig {
        provider: "ollama".into(),
        model: "qwen3:8b".into(),
        base_url: Some(ollama_host()),
        temperature: 0.0,
        max_tokens: 1024,
        ..Default::default()
    }
}

#[tokio::test]
async fn live_ollama_plain_chat() {
    if !live() {
        return;
    }
    let llm = build_llm(&ollama_llm()).unwrap();
    let t = Instant::now();
    let r = llm
        .complete(&LlmRequest::new("You are terse.", "What is the capital of France? Answer with one word."))
        .await
        .unwrap();
    eprintln!("[live] ollama plain chat: {:?} -> {:?} (in={:?} out={:?})", t.elapsed(), r.text, r.input_tokens, r.output_tokens);
    assert!(r.text.to_lowercase().contains("paris"), "{}", r.text);
    assert!(!r.text.contains("<think>"));
    assert!(r.output_tokens.is_some());
}

#[tokio::test]
async fn live_ollama_json_schema_chat() {
    if !live() {
        return;
    }
    let llm = build_llm(&ollama_llm()).unwrap();
    let schema = json!({
        "type": "object",
        "properties": {"facts": {"type": "array", "items": {"type": "string"}}},
        "required": ["facts"],
    });
    let t = Instant::now();
    let r = llm
        .complete(
            &LlmRequest::new(
                "Extract atomic facts about the user from the message.",
                "Hi, I'm Alice. I live in Berlin and I love hiking with my dog Max.",
            )
            .with_schema(schema),
        )
        .await
        .unwrap();
    eprintln!("[live] ollama json-schema chat: {:?} -> {}", t.elapsed(), r.text);
    assert!(!r.text.contains("<think>"), "{}", r.text);
    let v: Value = serde_json::from_str(&r.text).expect("parseable JSON");
    let facts = v["facts"].as_array().expect("facts array");
    assert!(!facts.is_empty());
}

#[tokio::test]
async fn live_ollama_embeddings() {
    if !live() {
        return;
    }
    let e = build_embedder(
        &EmbeddingConfig {
            provider: "ollama".into(),
            model: "nomic-embed-text".into(),
            base_url: Some(ollama_host()),
            ..Default::default()
        },
        &models_dir(),
    )
    .unwrap();
    let texts: Vec<String> = vec!["Alice loves hiking in the Alps".into(), "Alice enjoys mountain walks".into(), "Quarterly revenue grew 5%".into()];
    let t = Instant::now();
    let v = e.embed(&texts).await.unwrap();
    eprintln!("[live] ollama embeddings ({}): {:?}, dim {}", e.name(), t.elapsed(), v[0].len());
    assert_eq!(v.len(), 3);
    assert_eq!(v[0].len(), 768);
    for x in &v {
        let n = x.iter().map(|a| a * a).sum::<f32>().sqrt();
        assert!((n - 1.0).abs() < 1e-4);
    }
    assert!(cosine(&v[0], &v[1]) > cosine(&v[0], &v[2]));
}

#[cfg(feature = "local")]
#[tokio::test]
async fn live_local_fastembed_embedder() {
    if !live() {
        return;
    }
    let e = build_embedder(
        &EmbeddingConfig { provider: "local".into(), model: "BAAI/bge-small-en-v1.5".into(), ..Default::default() },
        &models_dir(),
    )
    .unwrap();
    assert_eq!(e.name(), "local/bge-small-en-v1.5");
    let texts: Vec<String> = vec![
        "The cat sat on the mat.".into(),
        "A kitten was resting on the rug.".into(),
        "Interest rates were raised by the central bank.".into(),
    ];
    let t = Instant::now();
    let v = e.embed(&texts).await.unwrap();
    let first = t.elapsed();
    let t = Instant::now();
    let _ = e.embed(&texts).await.unwrap();
    eprintln!("[live] local embedder: first call (load+embed) {first:?}, warm call {:?}", t.elapsed());
    assert_eq!(v[0].len(), 384);
    for x in &v {
        assert!((x.iter().map(|a| a * a).sum::<f32>().sqrt() - 1.0).abs() < 1e-4);
    }
    let (sim, unrel) = (cosine(&v[0], &v[1]), cosine(&v[0], &v[2]));
    eprintln!("[live] local embedder cos(similar)={sim:.3} cos(unrelated)={unrel:.3}");
    assert!(sim > unrel);
}

#[cfg(feature = "local")]
#[tokio::test]
async fn live_local_fastembed_reranker() {
    if !live() {
        return;
    }
    let r = build_reranker(&RerankerConfig::default(), &models_dir(), None).unwrap().unwrap();
    let docs: Vec<String> = vec![
        "The stock market closed higher on Friday.".into(),
        "Paris is the capital and largest city of France.".into(),
        "Bananas are rich in potassium.".into(),
    ];
    let t = Instant::now();
    let s = r.rerank("What is the capital of France?", &docs).await.unwrap();
    eprintln!("[live] local reranker ({}): {:?} scores {s:?}", r.name(), t.elapsed());
    assert_eq!(s.len(), 3);
    assert!(s.iter().all(|x| (0.0..=1.0).contains(x)));
    assert!(s[1] > s[0] && s[1] > s[2]);
}
