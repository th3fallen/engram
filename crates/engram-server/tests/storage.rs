//! End-to-end through `build_engine` + HTTP with an on-disk store: SQLite always, PostgreSQL
//! (`[storage] url = "postgres://…"`) when `ENGRAM_TEST_POSTGRES_URL` is set (see
//! engram-store/tests/postgres.rs).

mod common;

use axum::http::StatusCode;
use common::*;
use engram_types::Config;
use serde_json::json;

fn temp_config() -> Config {
    let mut cfg = test_config();
    cfg.data_dir = std::env::temp_dir().join(format!("engram-server-store-{}", uuid::Uuid::now_v7()));
    cfg
}

async fn exercise(cfg: Config) {
    let engine = engram_server::build_engine(&cfg).await.expect("build engine");
    let app = engram_server::router(engram_server::AppState { engine, config: std::sync::Arc::new(cfg) });

    for (doc, text) in [("d1", "Alice prefers Rust over Go"), ("d2", "Bob drinks green tea every morning")] {
        let r = post(
            &app,
            "/v1/banks/st/retain",
            json!({"content": text, "document_id": doc, "infer": false, "user_id": "u1"}),
        )
        .await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    }
    let r = post(&app, "/v1/banks/st/recall", json!({"query": "what tea does Bob drink"})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json()["results"][0]["memory"]["text"], "Bob drinks green tea every morning", "{}", r.text);

    let r = get(&app, "/v1/banks/st/memories?user_id=u1").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert!(r.text.contains("Alice prefers Rust") && r.text.contains("green tea"), "{}", r.text);
    let r = get(&app, "/v1/banks/st/memories?user_id=nobody").await;
    assert!(!r.text.contains("Alice prefers Rust"), "{}", r.text);

    let r = delete(&app, "/v1/banks/st/documents/d1").await;
    assert!(r.status.is_success(), "{}", r.text);
    let r = post(&app, "/v1/banks/st/recall", json!({"query": "Rust"})).await;
    assert!(!r.text.contains("Alice prefers Rust"), "{}", r.text);

    let r = delete(&app, "/v1/banks/st").await;
    assert!(r.status.is_success(), "{}", r.text);
}

#[tokio::test]
async fn server_on_sqlite_file() {
    let cfg = temp_config();
    let path = cfg.db_path();
    exercise(cfg).await;
    assert!(path.exists());
}

#[tokio::test]
async fn server_on_explicit_sqlite_url() {
    let mut cfg = temp_config();
    let path = cfg.data_dir.join("custom").join("mem.db");
    cfg.storage.url = Some(format!("sqlite:{}", path.display()));
    let default = cfg.db_path();
    exercise(cfg).await;
    assert!(path.exists() && !default.exists());
}

#[tokio::test]
async fn server_on_postgres() {
    let Some(url) = std::env::var("ENGRAM_TEST_POSTGRES_URL").ok().filter(|u| !u.is_empty()) else {
        eprintln!("ENGRAM_TEST_POSTGRES_URL not set; skipping");
        return;
    };
    let mut cfg = temp_config();
    cfg.storage.url = Some(url);
    cfg.storage.schema = format!("engram_test_{}", uuid::Uuid::new_v4().simple());
    let default = cfg.db_path();
    exercise(cfg).await;
    assert!(!default.exists(), "no SQLite file when postgres is configured");
}
