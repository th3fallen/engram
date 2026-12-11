//! Shared test fixtures: offline engine (in-memory SQLite, MockLlm routed on `TASK:`, hash
//! embedder) and request helpers driving the router with `tower::ServiceExt::oneshot`.
#![allow(dead_code)]

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use engram_core::{Engine, EngineDeps};
use engram_server::{AppState, router};
use engram_store::SqliteStore;
use engram_types::testing::{HashEmbedder, MockLlm};
use engram_types::*;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

fn task(req: &LlmRequest) -> String {
    req.system.as_deref().unwrap_or("").lines().next().unwrap_or("").trim().to_string()
}

fn user_text(req: &LlmRequest) -> String {
    req.messages.iter().map(|m| m.content.as_str()).collect::<Vec<_>>().join("\n")
}

/// Mock LLM answering every engine task with plausible JSON.
pub fn mock_llm() -> Arc<MockLlm> {
    Arc::new(MockLlm::with_handler(|req| {
        let t = task(req);
        let out = match t.as_str() {
            "TASK: extract_facts" => {
                let u = user_text(req);
                let text = if u.contains("Rust") {
                    "Alice prefers Rust over Go."
                } else if u.contains("tea") {
                    "Bob drinks green tea every morning."
                } else {
                    "The user said something memorable."
                };
                json!({"facts": [{
                    "text": text, "kind": "world", "occurred_start": null, "occurred_end": null,
                    "entities": [{"name": if text.starts_with("Alice") { "Alice" } else { "Bob" }, "type": "person"}],
                    "causes": []
                }]})
            }
            "TASK: reflect" => json!({
                "action": "answer", "answer": "Alice prefers Rust.", "sources": [], "opinions": [], "structured": null
            }),
            "TASK: mental_model" => json!({"content": "Alice likes Rust.", "sources": []}),
            "TASK: consolidate" => json!({"operations": []}),
            "TASK: reconcile" => json!({"operations": []}),
            _ => return None,
        };
        Some(out.to_string())
    }))
}

pub fn test_config() -> Config {
    let mut c = Config { data_dir: std::env::temp_dir().join("engram-server-tests"), ..Default::default() };
    c.llm.provider = "mock".into();
    c.embedding.provider = "hash".into();
    c.reranker.provider = "none".into();
    c.server.worker_interval_secs = 0;
    c.mental_models.min_refresh_interval_secs = 0;
    c
}

pub fn engine(config: &Config) -> Arc<Engine> {
    let deps = EngineDeps {
        store: Arc::new(SqliteStore::in_memory().expect("store")),
        llm: mock_llm(),
        embedder: Arc::new(HashEmbedder::default()),
        reranker: None,
    };
    Arc::new(Engine::new(deps, config.clone()))
}

pub fn state_with(config: Config) -> AppState {
    AppState { engine: engine(&config), config: Arc::new(config) }
}

pub fn app() -> Router {
    router(state_with(test_config()))
}

pub fn app_with(config: Config) -> Router {
    router(state_with(config))
}

pub struct Resp {
    pub status: StatusCode,
    pub content_type: String,
    pub text: String,
}

impl Resp {
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.text).unwrap_or_else(|e| panic!("not JSON ({e}): {}", self.text))
    }
    /// Asserts the error shape and returns the code.
    pub fn error_code(&self) -> String {
        let v = self.json();
        assert!(v["error"]["message"].is_string(), "error shape: {v}");
        v["error"]["code"].as_str().expect("error.code").to_string()
    }
}

pub async fn send(app: &Router, req: Request<Body>) -> Resp {
    let resp = app.clone().oneshot(req).await.expect("infallible");
    let status = resp.status();
    let content_type =
        resp.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let bytes = resp.into_body().collect().await.expect("body").to_bytes();
    Resp { status, content_type, text: String::from_utf8_lossy(&bytes).to_string() }
}

pub async fn call(app: &Router, method: Method, uri: &str, body: Option<Value>) -> Resp {
    let mut b = Request::builder().method(method).uri(uri);
    let body = match body {
        Some(v) => {
            b = b.header(header::CONTENT_TYPE, "application/json");
            Body::from(v.to_string())
        }
        None => Body::empty(),
    };
    send(app, b.body(body).unwrap()).await
}

pub async fn get(app: &Router, uri: &str) -> Resp {
    call(app, Method::GET, uri, None).await
}
pub async fn post(app: &Router, uri: &str, body: Value) -> Resp {
    call(app, Method::POST, uri, Some(body)).await
}
pub async fn delete(app: &Router, uri: &str) -> Resp {
    call(app, Method::DELETE, uri, None).await
}

/// Retain verbatim (no LLM) and return the new memory id.
pub async fn retain_raw(app: &Router, bank: &str, body: Value) -> String {
    let mut body = body;
    body["infer"] = json!(false);
    let r = post(app, &format!("/v1/banks/{bank}/retain"), body).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json()["memories"][0]["id"].as_str().expect("memory id").to_string()
}
