//! Request-shape / response-parsing tests against a local mock HTTP server.

use std::path::Path;
use std::sync::Arc;

use engram_types::testing::MockLlm;
use engram_types::{EmbeddingConfig, Error, LlmConfig, LlmRequest, RerankerConfig};
use serde_json::{Value, json};
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::{build_embedder, build_llm, build_reranker, llm_provider_names};

fn llm_cfg(provider: &str, base: &str, model: &str) -> LlmConfig {
    LlmConfig {
        provider: provider.into(),
        model: model.into(),
        base_url: Some(base.into()),
        api_key: Some("test-key".into()),
        max_retries: 2,
        timeout_secs: 10,
        ..Default::default()
    }
}

fn chat_ok(content: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "id": "x",
        "choices": [{"index": 0, "message": {"role": "assistant", "content": content}, "finish_reason": "stop"}],
        "usage": {"prompt_tokens": 11, "completion_tokens": 7},
    }))
}

async fn bodies(server: &MockServer) -> Vec<Value> {
    server
        .received_requests()
        .await
        .unwrap_or_default()
        .iter()
        .map(|r| serde_json::from_slice(&r.body).unwrap_or(Value::Null))
        .collect()
}

fn schema() -> Value {
    json!({"type": "object", "properties": {"facts": {"type": "array", "items": {"type": "string"}}}, "required": ["facts"]})
}

#[test]
fn provider_validation() {
    let names = llm_provider_names();
    for n in ["openai", "anthropic", "ollama", "gemini", "azure", "openai_compatible", "mock", "qwen", "litellm"] {
        assert!(names.contains(&n), "{n}");
    }
    let e = build_llm(&LlmConfig { provider: "nope".into(), ..Default::default() }).err().unwrap();
    assert!(matches!(&e, Error::Config(m) if m.contains("openai") && m.contains("anthropic")), "{e}");

    let e = build_llm(&LlmConfig {
        provider: "groq".into(),
        api_key_env: Some("ENGRAM_TEST_UNSET_GROQ".into()),
        ..Default::default()
    })
    .err()
    .unwrap();
    assert!(matches!(&e, Error::Config(m) if m.contains("ENGRAM_TEST_UNSET_GROQ")), "{e}");

    let e = build_llm(&LlmConfig { provider: "openai_compatible".into(), ..Default::default() }).err().unwrap();
    assert!(matches!(&e, Error::Config(m) if m.contains("base_url")), "{e}");
    let e = build_llm(&LlmConfig { provider: "azure".into(), api_key: Some("k".into()), ..Default::default() })
        .err()
        .unwrap();
    assert!(matches!(&e, Error::Config(m) if m.contains("base_url")), "{e}");

    // Local providers need no key.
    assert!(build_llm(&LlmConfig { provider: "ollama".into(), model: "qwen3:8b".into(), ..Default::default() }).is_ok());
    assert!(build_llm(&LlmConfig { provider: "lmstudio".into(), model: "m".into(), ..Default::default() }).is_ok());

    let e = build_embedder(&EmbeddingConfig { provider: "zzz".into(), ..Default::default() }, Path::new(".")).err().unwrap();
    assert!(matches!(&e, Error::Config(m) if m.contains("cohere") && m.contains("local")), "{e}");
    let e = build_reranker(&RerankerConfig { provider: "zzz".into(), ..Default::default() }, Path::new("."), None)
        .err()
        .unwrap();
    assert!(matches!(&e, Error::Config(m) if m.contains("tei")), "{e}");
    assert!(build_reranker(&RerankerConfig { provider: "none".into(), ..Default::default() }, Path::new("."), None)
        .unwrap()
        .is_none());
    assert!(build_reranker(&RerankerConfig { provider: "llm".into(), ..Default::default() }, Path::new("."), None).is_err());
}

#[tokio::test]
async fn mock_and_hash() {
    let llm = build_llm(&LlmConfig { provider: "mock".into(), ..Default::default() }).unwrap();
    assert_eq!(llm.complete(&LlmRequest::new("s", "u")).await.unwrap().text, "{}");
    let e = build_embedder(
        &EmbeddingConfig { provider: "hash".into(), dimensions: Some(64), ..Default::default() },
        Path::new("."),
    )
    .unwrap();
    let v = e.embed(&["hello world".into()]).await.unwrap();
    assert_eq!(v[0].len(), 64);
    assert!(e.embed(&[]).await.unwrap().is_empty());
}

#[tokio::test]
async fn openai_chat_plain_and_schema() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(header("authorization", "Bearer test-key"))
        .respond_with(chat_ok("<think>let me think</think>\n```json\n{\"facts\": [\"a\"]}\n```"))
        .mount(&server)
        .await;
    let llm = build_llm(&llm_cfg("openai_compatible", &format!("{}/v1", server.uri()), "my-model")).unwrap();
    assert_eq!(llm.name(), "openai_compatible/my-model");

    let r = llm.complete(&LlmRequest::new("sys", "hi").with_schema(schema())).await.unwrap();
    assert_eq!(r.text, "{\"facts\": [\"a\"]}");
    assert_eq!(r.input_tokens, Some(11));
    assert_eq!(r.output_tokens, Some(7));

    // Plain request: fence kept (only reasoning stripped).
    let r = llm.complete(&LlmRequest::new("sys", "hi")).await.unwrap();
    assert!(r.text.starts_with("```json"), "{}", r.text);

    let b = bodies(&server).await;
    assert_eq!(b[0]["model"], "my-model");
    assert_eq!(b[0]["messages"][0]["role"], "system");
    assert!(b[0]["messages"][0]["content"].as_str().unwrap().starts_with("sys"));
    assert_eq!(b[0]["messages"][1], json!({"role": "user", "content": "hi"}));
    assert_eq!(b[0]["response_format"]["type"], "json_schema");
    assert_eq!(b[0]["response_format"]["json_schema"]["strict"], false);
    assert_eq!(b[0]["response_format"]["json_schema"]["schema"], schema());
    assert_eq!(b[0]["max_tokens"], 4096);
    assert!((b[0]["temperature"].as_f64().unwrap() - 0.1).abs() < 1e-6);
    assert!(b[1].get("response_format").is_none());
    assert_eq!(b[1]["messages"][0]["content"], "sys");
}

#[tokio::test]
async fn openai_json_object_mode_for_object_only_provider() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).and(path("/chat/completions")).respond_with(chat_ok("{\"ok\":true}")).mount(&server).await;
    let llm = build_llm(&llm_cfg("deepseek", &server.uri(), "deepseek-chat")).unwrap();
    let r = llm.complete(&LlmRequest::new("sys", "hi").with_schema(schema())).await.unwrap();
    assert_eq!(r.text, "{\"ok\":true}");
    let b = bodies(&server).await;
    assert_eq!(b[0]["response_format"], json!({"type": "json_object"}));
    // Schema goes into the prompt instead.
    assert!(b[0]["messages"][0]["content"].as_str().unwrap().contains("\"facts\""));
}

#[tokio::test]
async fn openai_downgrades_response_format_on_400() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .and(wiremock::matchers::body_partial_json(json!({"response_format": {"type": "json_schema"}})))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({"error": {"message": "response_format json_schema is not supported"}})))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .and(wiremock::matchers::body_partial_json(json!({"response_format": {"type": "json_object"}})))
        .respond_with(ResponseTemplate::new(400).set_body_string("unknown field response_format"))
        .mount(&server)
        .await;
    Mock::given(method("POST")).and(path("/chat/completions")).respond_with(chat_ok("{\"facts\":[]}")).mount(&server).await;

    let llm = build_llm(&llm_cfg("openai_compatible", &server.uri(), "m")).unwrap();
    let r = llm.complete(&LlmRequest::new("sys", "hi").with_schema(schema())).await.unwrap();
    assert_eq!(r.text, "{\"facts\":[]}");
    assert_eq!(bodies(&server).await.len(), 3);
    // Downgrade is remembered: the next request goes straight to no response_format.
    llm.complete(&LlmRequest::new("sys", "again").json()).await.unwrap();
    let b = bodies(&server).await;
    assert_eq!(b.len(), 4);
    assert!(b[3].get("response_format").is_none());
    assert!(b[3]["messages"][0]["content"].as_str().unwrap().contains("JSON"));
}

#[tokio::test]
async fn openai_retries_429_and_500() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "0").set_body_string("slow down"))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(500).insert_header("retry-after", "0").set_body_string("oops"))
        .up_to_n_times(1)
        .with_priority(2)
        .mount(&server)
        .await;
    Mock::given(method("POST")).and(path("/chat/completions")).respond_with(chat_ok("fine")).with_priority(3).mount(&server).await;

    let llm = build_llm(&llm_cfg("openai_compatible", &server.uri(), "m")).unwrap();
    let r = llm.complete(&LlmRequest::new("s", "u")).await.unwrap();
    assert_eq!(r.text, "fine");
    assert_eq!(bodies(&server).await.len(), 3);
}

#[tokio::test]
async fn openai_gives_up_after_retries_with_status_in_error() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(503).insert_header("retry-after", "0").set_body_string("overloaded right now"))
        .mount(&server)
        .await;
    let llm = build_llm(&llm_cfg("openai_compatible", &server.uri(), "m")).unwrap();
    let e = llm.complete(&LlmRequest::new("s", "u")).await.err().unwrap();
    assert!(matches!(&e, Error::Llm(m) if m.contains("503") && m.contains("overloaded")), "{e}");
    assert_eq!(bodies(&server).await.len(), 3); // 1 + max_retries(2)

    // Non-retryable 401 fails immediately.
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(401).set_body_string("bad key"))
        .mount(&server)
        .await;
    let llm = build_llm(&llm_cfg("openai_compatible", &server.uri(), "m")).unwrap();
    let e = llm.complete(&LlmRequest::new("s", "u")).await.err().unwrap();
    assert!(matches!(&e, Error::Llm(m) if m.contains("401")), "{e}");
    assert_eq!(bodies(&server).await.len(), 1);
}

#[tokio::test]
async fn connection_errors_map_to_llm_error() {
    // Port 9 on localhost is almost certainly closed.
    let mut cfg = llm_cfg("openai_compatible", "http://127.0.0.1:9/v1", "m");
    cfg.max_retries = 0;
    let llm = build_llm(&cfg).unwrap();
    let e = llm.complete(&LlmRequest::new("s", "u")).await.err().unwrap();
    assert!(matches!(e, Error::Llm(_)), "{e}");
}

#[tokio::test]
async fn openai_reasoning_models_use_max_completion_tokens() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).and(path("/v1/chat/completions")).respond_with(chat_ok("ok")).mount(&server).await;
    let llm = build_llm(&llm_cfg("openai", &format!("{}/v1", server.uri()), "gpt-5-mini")).unwrap();
    llm.complete(&LlmRequest::new("s", "u")).await.unwrap();
    let b = bodies(&server).await;
    assert_eq!(b[0]["max_completion_tokens"], 4096);
    assert!(b[0].get("max_tokens").is_none());
    assert!(b[0].get("temperature").is_none());
}

#[tokio::test]
async fn azure_shape() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/openai/deployments/my-deploy/chat/completions"))
        .and(query_param("api-version", "2024-10-21"))
        .and(header("api-key", "test-key"))
        .respond_with(chat_ok("hello"))
        .mount(&server)
        .await;
    let llm = build_llm(&llm_cfg("azure", &server.uri(), "my-deploy")).unwrap();
    assert_eq!(llm.complete(&LlmRequest::new("s", "u")).await.unwrap().text, "hello");
}

#[tokio::test]
async fn ollama_native_chat() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "model": "qwen3:8b",
            "message": {"role": "assistant", "content": "<think>\nhmm\n</think>\n{\"facts\":[\"x\"]}"},
            "done": true,
            "prompt_eval_count": 20,
            "eval_count": 5,
        })))
        .mount(&server)
        .await;
    // base_url with /v1 suffix is normalised to the host root.
    let llm = build_llm(&llm_cfg("ollama", &format!("{}/v1", server.uri()), "qwen3:8b")).unwrap();
    assert_eq!(llm.name(), "ollama/qwen3:8b");
    let r = llm.complete(&LlmRequest::new("sys", "hi").with_schema(schema()).max_tokens(256)).await.unwrap();
    assert_eq!(r.text, "{\"facts\":[\"x\"]}");
    assert_eq!(r.input_tokens, Some(20));
    assert_eq!(r.output_tokens, Some(5));
    llm.complete(&LlmRequest::new("sys", "hi").json()).await.unwrap();
    llm.complete(&LlmRequest::new("sys", "hi")).await.unwrap();

    let b = bodies(&server).await;
    assert_eq!(b[0]["model"], "qwen3:8b");
    assert_eq!(b[0]["stream"], false);
    assert_eq!(b[0]["think"], false);
    assert_eq!(b[0]["format"], schema());
    assert_eq!(b[0]["options"]["num_predict"], 256);
    assert_eq!(b[0]["options"]["num_ctx"], 16384);
    assert!(b[0]["options"]["temperature"].is_number());
    assert!(b[0]["keep_alive"].is_string());
    assert_eq!(b[0]["messages"][1], json!({"role": "user", "content": "hi"}));
    assert_eq!(b[1]["format"], "json");
    assert!(b[2].get("format").is_none());
}

#[tokio::test]
async fn anthropic_messages() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(header("x-api-key", "test-key"))
        .and(header("anthropic-version", "2023-06-01"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "content": [{"type": "text", "text": "```json\n{\"facts\":[]}\n```"}],
            "usage": {"input_tokens": 30, "output_tokens": 9},
        })))
        .mount(&server)
        .await;
    let llm = build_llm(&llm_cfg("anthropic", &server.uri(), "claude-sonnet-4-5")).unwrap();
    let mut req = LlmRequest::new("You extract facts.", "first").with_schema(schema());
    req.messages.push(engram_types::ChatMessage::user("second"));
    req.messages.push(engram_types::ChatMessage::assistant("reply"));
    req.messages.push(engram_types::ChatMessage::user("third"));
    let r = llm.complete(&req).await.unwrap();
    assert_eq!(r.text, "{\"facts\":[]}");
    assert_eq!((r.input_tokens, r.output_tokens), (Some(30), Some(9)));
    let b = &bodies(&server).await[0];
    assert_eq!(b["model"], "claude-sonnet-4-5");
    assert_eq!(b["max_tokens"], 4096);
    let sys = b["system"].as_str().unwrap();
    assert!(sys.starts_with("You extract facts.") && sys.contains("JSON") && sys.contains("\"facts\""));
    let msgs = b["messages"].as_array().unwrap();
    assert_eq!(msgs.len(), 3);
    assert_eq!(msgs[0], json!({"role": "user", "content": "first\n\nsecond"}));
    assert_eq!(msgs[2]["role"], "user"); // no assistant prefill
}

#[tokio::test]
async fn concurrency_limit_respected() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(chat_ok("ok").set_delay(std::time::Duration::from_millis(150)))
        .mount(&server)
        .await;
    let mut cfg = llm_cfg("openai_compatible", &server.uri(), "m");
    cfg.concurrency = 1;
    let llm = build_llm(&cfg).unwrap();
    let start = std::time::Instant::now();
    let req = LlmRequest::new("s", "u");
    let (a, b, c) = tokio::join!(llm.complete(&req), llm.complete(&req), llm.complete(&req));
    assert!(a.is_ok() && b.is_ok() && c.is_ok());
    assert!(start.elapsed() >= std::time::Duration::from_millis(440), "{:?}", start.elapsed());
}

// ---------------------------------------------------------------------------
// Embeddings
// ---------------------------------------------------------------------------

fn emb_cfg(provider: &str, base: &str) -> EmbeddingConfig {
    EmbeddingConfig {
        provider: provider.into(),
        model: "emb-model".into(),
        base_url: Some(base.into()),
        api_key: Some("test-key".into()),
        batch_size: 2,
        timeout_secs: 10,
        ..Default::default()
    }
}

#[tokio::test]
async fn openai_embeddings_order_normalize_batch() {
    let server = MockServer::start().await;
    // Responds with items out of order; vector i = [i+1, 0, 0] scaled by 3 (so normalisation matters).
    Mock::given(method("POST"))
        .and(path("/v1/embeddings"))
        .and(header("authorization", "Bearer test-key"))
        .respond_with(|req: &wiremock::Request| {
            let body: Value = serde_json::from_slice(&req.body).unwrap();
            let inputs = body["input"].as_array().unwrap();
            let mut data: Vec<Value> = inputs
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    let n: f64 = t.as_str().unwrap().trim_start_matches('t').parse().unwrap_or(0.0);
                    json!({"object": "embedding", "index": i, "embedding": [3.0 * (n + 1.0), 4.0, 0.0]})
                })
                .collect();
            data.reverse();
            ResponseTemplate::new(200).set_body_json(json!({"data": data, "model": "emb-model"}))
        })
        .mount(&server)
        .await;
    let mut cfg = emb_cfg("openai_compatible", &format!("{}/v1", server.uri()));
    cfg.dimensions = Some(3);
    let e = build_embedder(&cfg, Path::new(".")).unwrap();
    assert_eq!(e.name(), "openai_compatible/emb-model");
    let texts: Vec<String> = (0..5).map(|i| format!("t{i}")).collect();
    let v = e.embed(&texts).await.unwrap();
    assert_eq!(v.len(), 5);
    for (i, vec) in v.iter().enumerate() {
        let n = (vec.iter().map(|x| x * x).sum::<f32>()).sqrt();
        assert!((n - 1.0).abs() < 1e-5);
        let a = 3.0 * (i as f32 + 1.0);
        let expect = a / (a * a + 16.0).sqrt();
        assert!((vec[0] - expect).abs() < 1e-5, "vector {i} out of order");
    }
    let b = bodies(&server).await;
    assert_eq!(b.len(), 3); // batches of 2,2,1
    assert_eq!(b[0]["input"], json!(["t0", "t1"]));
    assert_eq!(b[2]["input"], json!(["t4"]));
    assert_eq!(b[0]["model"], "emb-model");
    assert_eq!(b[0]["dimensions"], 3);

    assert!(e.embed(&[]).await.unwrap().is_empty());
    assert_eq!(bodies(&server).await.len(), 3);
}

#[tokio::test]
async fn ollama_embeddings_use_v1_on_host() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/embeddings"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data": [{"index": 0, "embedding": [1.0, 1.0]}]})))
        .mount(&server)
        .await;
    let mut cfg = emb_cfg("ollama", &server.uri());
    cfg.model = "BAAI/bge-small-en-v1.5".into(); // local default → replaced by provider default
    cfg.api_key = None;
    let e = build_embedder(&cfg, Path::new(".")).unwrap();
    assert_eq!(e.name(), "ollama/nomic-embed-text");
    let v = e.embed(&["x".into()]).await.unwrap();
    assert!((v[0][0] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-5);
}

#[tokio::test]
async fn cohere_embed_v2() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v2/embed"))
        .and(header("authorization", "Bearer test-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "x",
            "embeddings": {"float": [[0.0, 2.0], [5.0, 0.0]]},
        })))
        .mount(&server)
        .await;
    let mut cfg = emb_cfg("cohere", &server.uri());
    cfg.batch_size = 64;
    let e = build_embedder(&cfg, Path::new(".")).unwrap();
    let v = e.embed(&["a".into(), "b".into()]).await.unwrap();
    assert_eq!(v, vec![vec![0.0, 1.0], vec![1.0, 0.0]]);
    let b = &bodies(&server).await[0];
    assert_eq!(b["texts"], json!(["a", "b"]));
    assert_eq!(b["input_type"], "search_document");
    assert_eq!(b["embedding_types"], json!(["float"]));
    assert_eq!(b["model"], "emb-model");
}

#[tokio::test]
async fn embedding_count_mismatch_is_error() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/embeddings"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data": [{"index": 0, "embedding": [1.0]}]})))
        .mount(&server)
        .await;
    let e = build_embedder(&emb_cfg("openai_compatible", &server.uri()), Path::new(".")).unwrap();
    let err = e.embed(&["a".into(), "b".into()]).await.err().unwrap();
    assert!(matches!(err, Error::Embedding(_)));
}

// ---------------------------------------------------------------------------
// Rerankers
// ---------------------------------------------------------------------------

fn rr_cfg(provider: &str, base: &str) -> RerankerConfig {
    RerankerConfig {
        provider: provider.into(),
        model: "rr-model".into(),
        base_url: Some(base.into()),
        api_key: Some("test-key".into()),
        timeout_secs: 10,
        ..Default::default()
    }
}

fn docs() -> Vec<String> {
    vec!["d0".into(), "d1".into(), "d2".into()]
}

#[tokio::test]
async fn cohere_rerank() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v2/rerank"))
        .and(header("authorization", "Bearer test-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "results": [{"index": 2, "relevance_score": 0.9}, {"index": 0, "relevance_score": 0.5}, {"index": 1, "relevance_score": 0.1}],
        })))
        .mount(&server)
        .await;
    let r = build_reranker(&rr_cfg("cohere", &server.uri()), Path::new("."), None).unwrap().unwrap();
    assert_eq!(r.rerank("q", &docs()).await.unwrap(), vec![0.5, 0.1, 0.9]);
    let b = &bodies(&server).await[0];
    assert_eq!(b["query"], "q");
    assert_eq!(b["documents"], json!(["d0", "d1", "d2"]));
    assert_eq!(b["model"], "rr-model");
    assert_eq!(b["top_n"], 3);
    assert!(r.rerank("q", &[]).await.unwrap().is_empty());
}

#[tokio::test]
async fn jina_rerank_sigmoids_logits() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/rerank"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "results": [{"index": 1, "relevance_score": 4.0}, {"index": 0, "relevance_score": -3.0}],
        })))
        .mount(&server)
        .await;
    let r = build_reranker(&rr_cfg("jina", &server.uri()), Path::new("."), None).unwrap().unwrap();
    let s = r.rerank("q", &docs()).await.unwrap();
    assert!(s[1] > 0.95 && s[0] < 0.1 && s[0] > 0.0, "{s:?}");
    assert_eq!(s[2], 0.0); // not returned
    let b = &bodies(&server).await[0];
    assert_eq!(b["return_documents"], false);
}

#[tokio::test]
async fn tei_rerank() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/rerank"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            {"index": 1, "score": 0.8}, {"index": 2, "score": 0.3}, {"index": 0, "score": 0.01}
        ])))
        .mount(&server)
        .await;
    let mut cfg = rr_cfg("tei", &server.uri());
    cfg.api_key = None;
    let r = build_reranker(&cfg, Path::new("."), None).unwrap().unwrap();
    assert_eq!(r.rerank("q", &docs()).await.unwrap(), vec![0.01, 0.8, 0.3]);
    let b = &bodies(&server).await[0];
    assert_eq!(b["query"], "q");
    assert_eq!(b["texts"], json!(["d0", "d1", "d2"]));
}

#[tokio::test]
async fn llm_reranker_with_mock() {
    let mock = Arc::new(MockLlm::new());
    mock.push("{\"scores\": [2, 10, 5]}");
    mock.push("garbage");
    let r = build_reranker(
        &RerankerConfig { provider: "llm".into(), ..Default::default() },
        Path::new("."),
        Some(mock.clone() as Arc<dyn engram_types::Llm>),
    )
    .unwrap()
    .unwrap();
    assert_eq!(r.name(), "llm/mock");
    let s = r.rerank("what is d1?", &docs()).await.unwrap();
    assert_eq!(s, vec![0.2, 1.0, 0.5]);
    // Parse failure → neutral scores, not an error.
    assert_eq!(r.rerank("q", &docs()).await.unwrap(), vec![0.5, 0.5, 0.5]);
    let reqs = mock.requests.lock().unwrap();
    assert!(reqs[0].json && reqs[0].json_schema.is_some());
    let prompt = &reqs[0].messages[0].content;
    assert!(prompt.contains("[1] d0") && prompt.contains("[3] d2") && prompt.contains("what is d1?"));
}
