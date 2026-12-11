mod common;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use common::*;
use serde_json::json;

#[tokio::test]
async fn health_config_openapi_and_unknown_route() {
    let app = app();
    let r = get(&app, "/health").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json(), json!({"status": "ok", "version": env!("CARGO_PKG_VERSION")}));

    let mut cfg = test_config();
    cfg.llm.api_key = Some("sk-secret".into());
    let app2 = app_with(cfg);
    let r = get(&app2, "/v1/config").await;
    assert_eq!(r.status, StatusCode::OK);
    let v = r.json();
    assert_eq!(v["llm"]["api_key"], "***");
    assert_eq!(v["llm"]["provider"], "mock");
    assert!(!r.text.contains("sk-secret"));

    let r = get(&app, "/openapi.json").await;
    assert_eq!(r.status, StatusCode::OK);
    let v = r.json();
    assert_eq!(v["openapi"], "3.1.0");
    assert!(v["paths"]["/v1/banks/{bank}/recall"]["post"].is_object());

    let r = get(&app, "/nope").await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(r.error_code(), "not_found");
}

#[tokio::test]
async fn bank_crud() {
    let app = app();
    let r = get(&app, "/v1/banks").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["banks"], json!([]));

    // POST requires id
    let r = post(&app, "/v1/banks", json!({"name": "x"})).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert_eq!(r.error_code(), "invalid_request");
    let r = post(&app, "/v1/banks", json!({"id": "bad id!"})).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);

    let r = post(
        &app,
        "/v1/banks",
        json!({"id": "proj", "name": "Project", "background": "I help Acme.", "disposition": {"skepticism": 5, "literalism": 2, "empathy": 4}}),
    )
    .await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.text);
    let b = r.json();
    assert_eq!(b["id"], "proj");
    assert_eq!(b["name"], "Project");
    assert_eq!(b["disposition"]["skepticism"], 5);
    assert!(b["created_at"].is_string());

    let r = get(&app, "/v1/banks/proj").await;
    assert_eq!(r.status, StatusCode::OK);
    let v = r.json();
    assert_eq!(v["bank"]["id"], "proj");
    assert_eq!(v["stats"]["total_memories"], 0);

    let r = call(&app, Method::PATCH, "/v1/banks/proj", Some(json!({"background": "New bg"}))).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["background"], "New bg");
    assert_eq!(r.json()["name"], "Project");

    let r = call(&app, Method::PATCH, "/v1/banks/missing", Some(json!({"name": "x"}))).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(r.error_code(), "not_found");

    let r = call(&app, Method::PUT, "/v1/banks/other", Some(json!({"name": "Other"}))).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["id"], "other");

    let r = get(&app, "/v1/banks").await;
    assert_eq!(r.json()["banks"].as_array().unwrap().len(), 2);

    let r = delete(&app, "/v1/banks/other").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json(), json!({"deleted": true}));
    let r = get(&app, "/v1/banks/other").await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = delete(&app, "/v1/banks/other").await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn retain_recall_reflect() {
    let app = app();
    // infer=true goes through the (mock) LLM extractor and auto-creates the bank.
    let r = post(
        &app,
        "/v1/banks/b1/retain",
        json!({"content": "Alice said she prefers Rust.", "document_id": "call-1", "user_id": "u1", "tags": ["t1"]}),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let v = r.json();
    assert_eq!(v["bank_id"], "b1");
    assert_eq!(v["document_id"], "call-1");
    let m = &v["memories"][0];
    assert_eq!(m["text"], "Alice prefers Rust over Go.");
    assert_eq!(m["event"], "ADD");
    assert_eq!(m["kind"], "world");
    assert!(v["entities"].as_array().unwrap().iter().any(|e| e == "Alice"));
    assert!(v["redactions"].is_array());

    let r = post(
        &app,
        "/v1/banks/b1/retain/batch",
        json!({"items": [
            {"content": "Bob loves green tea.", "infer": false},
            {"content": "Carol runs the Berlin office.", "infer": false, "kind": "experience"}
        ]}),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let res = r.json()["results"].as_array().unwrap().clone();
    assert_eq!(res.len(), 2);
    assert_eq!(res[1]["memories"][0]["kind"], "experience");

    let r = post(&app, "/v1/banks/b1/recall", json!({"query": "What language does Alice prefer?", "include_entities": true})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let v = r.json();
    let results = v["results"].as_array().unwrap();
    assert!(!results.is_empty());
    assert_eq!(results[0]["memory"]["text"], "Alice prefers Rust over Go.");
    assert!(results[0]["score"].is_number());
    assert!(results[0]["sources"][0]["strategy"].is_string());
    assert!(v["total_tokens"].as_u64().unwrap() > 0);
    assert!(v["entities"].is_array());

    let r = post(&app, "/v1/banks/b1/recall", json!({"query": "tea", "kinds": ["experience"]})).await;
    assert_eq!(r.status, StatusCode::OK);
    for h in r.json()["results"].as_array().unwrap() {
        assert_eq!(h["memory"]["kind"], "experience");
    }

    let r = post(&app, "/v1/banks/b1/reflect", json!({"query": "What does Alice prefer?"})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let v = r.json();
    assert_eq!(v["answer"], "Alice prefers Rust.");
    assert!(v["sources"].is_array());
    assert!(v["opinions"].is_array());
    assert!(v["queries"].is_array());

    // unknown bank → 404 on everything except retain
    for (m, uri, body) in [
        (Method::POST, "/v1/banks/nope/recall", Some(json!({"query": "x"}))),
        (Method::POST, "/v1/banks/nope/reflect", Some(json!({"query": "x"}))),
        (Method::GET, "/v1/banks/nope/memories", None),
        (Method::GET, "/v1/banks/nope/entities", None),
        (Method::GET, "/v1/banks/nope/graph", None),
        (Method::GET, "/v1/banks/nope/documents", None),
        (Method::GET, "/v1/banks/nope/mental-models", None),
        (Method::POST, "/v1/banks/nope/consolidate", None),
    ] {
        let r = call(&app, m.clone(), uri, body).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{m} {uri}: {}", r.text);
        assert_eq!(r.error_code(), "not_found");
    }
}

#[tokio::test]
async fn invalid_json_and_types_are_400() {
    let app = app();
    let req = Request::builder()
        .method(Method::POST)
        .uri("/v1/banks/b/retain")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from("{not json"))
        .unwrap();
    let r = send(&app, req).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert_eq!(r.error_code(), "invalid_request");

    let r = post(&app, "/v1/banks/b/recall", json!({"query": 42})).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert_eq!(r.error_code(), "invalid_request");

    // no content-type is accepted
    let req = Request::builder()
        .method(Method::POST)
        .uri("/v1/banks/b/retain")
        .body(Body::from(r#"{"content":"plain body","infer":false}"#))
        .unwrap();
    assert_eq!(send(&app, req).await.status, StatusCode::OK);

    // bad uuid, bad kind, bad limit
    let r = get(&app, "/v1/banks/b/memories/not-a-uuid").await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert_eq!(r.error_code(), "invalid_request");
    let r = get(&app, "/v1/banks/b/memories?kind=bogus").await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = get(&app, "/v1/banks/b/memories?limit=abc").await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);

    // empty retain is rejected by the engine
    let r = post(&app, "/v1/banks/b/retain", json!({})).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.text);
}

#[tokio::test]
async fn memories_crud_filters_and_history() {
    let app = app();
    let a = retain_raw(&app, "m", json!({"content": "Alice likes hiking.", "user_id": "u1", "tags": ["hobby", "outdoor"]})).await;
    let b = retain_raw(&app, "m", json!({"content": "Bob likes chess.", "user_id": "u2", "tags": ["hobby"], "document_id": "d1"})).await;
    let _c = retain_raw(&app, "m", json!({"content": "Deploys happen on Fridays.", "kind": "experience", "tags": ["ops"]})).await;

    let r = get(&app, "/v1/banks/m/memories").await;
    assert_eq!(r.status, StatusCode::OK);
    let v = r.json();
    assert_eq!(v["total"], 3);
    assert_eq!(v["memories"].as_array().unwrap().len(), 3);

    let r = get(&app, "/v1/banks/m/memories?user_id=u1").await;
    assert_eq!(r.json()["total"], 1);
    assert_eq!(r.json()["memories"][0]["id"], a.as_str());

    let r = get(&app, "/v1/banks/m/memories?tag=outdoor,ops").await;
    assert_eq!(r.json()["total"], 2);
    let r = get(&app, "/v1/banks/m/memories?kind=world,observation").await;
    assert_eq!(r.json()["total"], 2);
    let r = get(&app, "/v1/banks/m/memories?kind=experience").await;
    assert_eq!(r.json()["total"], 1);
    let r = get(&app, "/v1/banks/m/memories?document_id=d1").await;
    assert_eq!(r.json()["memories"][0]["id"], b.as_str());
    let r = get(&app, "/v1/banks/m/memories?q=chess").await;
    assert_eq!(r.json()["total"], 1);
    assert_eq!(r.json()["memories"][0]["id"], b.as_str());
    let r = get(&app, "/v1/banks/m/memories?limit=1&offset=1").await;
    let v = r.json();
    assert_eq!(v["total"], 3);
    assert_eq!(v["memories"].as_array().unwrap().len(), 1);

    let r = get(&app, &format!("/v1/banks/m/memories/{a}")).await;
    assert_eq!(r.status, StatusCode::OK);
    let m = r.json();
    assert_eq!(m["text"], "Alice likes hiking.");
    assert_eq!(m["bank_id"], "m");
    assert_eq!(m["user_id"], "u1");
    assert!(m.get("agent_id").is_none(), "null fields omitted");

    let r = call(&app, Method::PATCH, &format!("/v1/banks/m/memories/{a}"), Some(json!({"text": "Alice loves hiking.", "tags": ["x"]}))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json()["text"], "Alice loves hiking.");
    assert_eq!(r.json()["tags"], json!(["x"]));

    let r = get(&app, &format!("/v1/banks/m/memories/{a}/history")).await;
    assert_eq!(r.status, StatusCode::OK);
    let h = r.json()["history"].as_array().unwrap().clone();
    assert!(h.iter().any(|e| e["action"] == "UPDATE" && e["old_text"] == "Alice likes hiking." && e["new_text"] == "Alice loves hiking."));
    assert!(h[0]["memory_id"].is_string() && h[0]["created_at"].is_string());

    let missing = uuid::Uuid::now_v7();
    let r = get(&app, &format!("/v1/banks/m/memories/{missing}")).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(r.error_code(), "not_found");

    let r = delete(&app, &format!("/v1/banks/m/memories/{a}")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json(), json!({"deleted": true}));
    let r = delete(&app, &format!("/v1/banks/m/memories/{a}")).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);

    // bulk delete guard
    let r = delete(&app, "/v1/banks/m/memories").await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert_eq!(r.error_code(), "invalid_request");
    let r = delete(&app, "/v1/banks/m/memories?all=false").await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = delete(&app, "/v1/banks/m/memories?user_id=u2").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json(), json!({"deleted": 1}));
    let r = delete(&app, "/v1/banks/m/memories?all=true").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json(), json!({"deleted": 1}));
    assert_eq!(get(&app, "/v1/banks/m/memories").await.json()["total"], 0);
}

#[tokio::test]
async fn entities_graph_documents() {
    let app = app();
    let r = post(&app, "/v1/banks/e/retain", json!({"content": "Alice prefers Rust.", "document_id": "doc-1", "context": "chat"})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);

    let r = get(&app, "/v1/banks/e/entities").await;
    assert_eq!(r.status, StatusCode::OK);
    let ents = r.json()["entities"].as_array().unwrap().clone();
    let alice = ents.iter().find(|e| e["name"] == "Alice").expect("Alice entity").clone();
    assert_eq!(alice["entity_type"], "person");
    assert!(alice["mention_count"].as_u64().unwrap() >= 1);

    let r = get(&app, "/v1/banks/e/entities?q=Ali&limit=5").await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.json()["entities"].as_array().unwrap().iter().any(|e| e["name"] == "Alice"));

    let r = get(&app, &format!("/v1/banks/e/entities/{}", alice["id"].as_str().unwrap())).await;
    assert_eq!(r.status, StatusCode::OK);
    let v = r.json();
    assert_eq!(v["entity"]["name"], "Alice");
    assert_eq!(v["memories"].as_array().unwrap().len(), 1);
    assert!(v["related"].is_array());

    let r = get(&app, &format!("/v1/banks/e/entities/{}", uuid::Uuid::now_v7())).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);

    let r = get(&app, "/v1/banks/e/graph?limit=10").await;
    assert_eq!(r.status, StatusCode::OK);
    let v = r.json();
    assert!(v["nodes"].as_array().unwrap().iter().any(|n| n["label"] == "Alice" && n["count"].is_number()));
    assert!(v["edges"].is_array());

    let r = get(&app, "/v1/banks/e/documents").await;
    assert_eq!(r.status, StatusCode::OK);
    let docs = r.json()["documents"].as_array().unwrap().clone();
    assert_eq!(docs.len(), 1);
    assert_eq!(docs[0]["id"], "doc-1");
    assert_eq!(docs[0]["content"], "Alice prefers Rust.");

    let r = get(&app, "/v1/banks/e/documents/doc-1").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["document"]["id"], "doc-1");
    assert_eq!(r.json()["memories"].as_array().unwrap().len(), 1);

    let r = delete(&app, "/v1/banks/e/documents/doc-1").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json(), json!({"deleted": true}));
    assert_eq!(get(&app, "/v1/banks/e/documents/doc-1").await.status, StatusCode::NOT_FOUND);
    assert_eq!(delete(&app, "/v1/banks/e/documents/doc-1").await.status, StatusCode::NOT_FOUND);
    assert_eq!(get(&app, "/v1/banks/e/memories").await.json()["total"], 0);
}

#[tokio::test]
async fn mental_models_and_maintenance() {
    let app = app();
    retain_raw(&app, "mm", json!({"content": "Alice likes Rust."})).await;

    let r = post(&app, "/v1/banks/mm/mental-models", json!({"name": "langs", "question": "Which languages does Alice like?"})).await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.text);
    let m = r.json();
    let id = m["id"].as_str().unwrap().to_string();
    assert_eq!(m["name"], "langs");
    assert_eq!(m["content"], "Alice likes Rust.");
    assert!(m["auto_refresh"].is_boolean() && m["stale"].is_boolean() && m["source_ids"].is_array());

    let r = post(&app, "/v1/banks/mm/mental-models", json!({"name": "", "question": ""})).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = post(&app, "/v1/banks/mm/mental-models", json!({"name": "x"})).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);

    let r = get(&app, "/v1/banks/mm/mental-models").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["mental_models"].as_array().unwrap().len(), 1);

    let r = get(&app, &format!("/v1/banks/mm/mental-models/{id}")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["question"], "Which languages does Alice like?");

    let r = call(&app, Method::POST, &format!("/v1/banks/mm/mental-models/{id}/refresh"), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert!(r.json()["last_refreshed_at"].is_string());

    let r = delete(&app, &format!("/v1/banks/mm/mental-models/{id}")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json(), json!({"deleted": true}));
    assert_eq!(get(&app, &format!("/v1/banks/mm/mental-models/{id}")).await.status, StatusCode::NOT_FOUND);
    assert_eq!(delete(&app, &format!("/v1/banks/mm/mental-models/{id}")).await.status, StatusCode::NOT_FOUND);

    let r = call(&app, Method::POST, "/v1/banks/mm/consolidate", None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let v = r.json();
    assert_eq!(v["bank_id"], "mm");
    for k in ["processed", "created", "updated", "unchanged"] {
        assert!(v[k].is_number(), "{k} in {v}");
    }

    let r = call(&app, Method::POST, "/v1/background/run", None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let v = r.json();
    assert!(v["consolidation"].is_array());
    assert!(v["refreshed_models"].is_array());
}

#[tokio::test]
async fn auth_required_when_key_set() {
    let mut cfg = test_config();
    cfg.server.api_key = Some("s3cret".into());
    let app = app_with(cfg);

    // public
    assert_eq!(get(&app, "/health").await.status, StatusCode::OK);
    assert_eq!(get(&app, "/").await.status, StatusCode::OK);
    assert_eq!(get(&app, "/ui/app.js").await.status, StatusCode::OK);
    assert_eq!(get(&app, "/ui/styles.css").await.status, StatusCode::OK);

    // protected
    for uri in ["/v1/banks", "/v1/config", "/memories", "/openapi.json"] {
        let r = get(&app, uri).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{uri}");
        assert_eq!(r.error_code(), "unauthorized");
    }
    let r = post(&app, "/mcp", json!({})).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);

    let with = |h: &str, v: &str| Request::builder().uri("/v1/banks").header(h, v).body(Body::empty()).unwrap();
    assert_eq!(send(&app, with("authorization", "Bearer s3cret")).await.status, StatusCode::OK);
    assert_eq!(send(&app, with("authorization", "bearer s3cret")).await.status, StatusCode::OK);
    assert_eq!(send(&app, with("x-api-key", "s3cret")).await.status, StatusCode::OK);
    assert_eq!(send(&app, with("authorization", "Bearer wrong")).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(send(&app, with("x-api-key", "s3cre")).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(send(&app, with("authorization", "Basic s3cret")).await.status, StatusCode::UNAUTHORIZED);

    // non-GET on a public path is still protected
    let r = call(&app, Method::POST, "/health", None).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn ui_served_with_content_types() {
    let app = app();
    let r = get(&app, "/").await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.content_type.starts_with("text/html"), "{}", r.content_type);
    assert!(r.text.contains("<html") || r.text.contains("<!doctype") || r.text.contains("<!DOCTYPE"));
    let r = get(&app, "/ui/app.js").await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.content_type.starts_with("text/javascript"), "{}", r.content_type);
    let r = get(&app, "/ui/styles.css").await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.content_type.starts_with("text/css"), "{}", r.content_type);

    let mut cfg = test_config();
    cfg.server.ui = false;
    let app = app_with(cfg);
    assert_eq!(get(&app, "/").await.status, StatusCode::NOT_FOUND);
    assert_eq!(get(&app, "/ui/app.js").await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn cors_preflight() {
    let mut cfg = test_config();
    cfg.server.api_key = Some("k".into());
    let app = app_with(cfg);
    let req = Request::builder()
        .method(Method::OPTIONS)
        .uri("/v1/banks")
        .header("origin", "http://example.com")
        .header("access-control-request-method", "GET")
        .header("access-control-request-headers", "authorization")
        .body(Body::empty())
        .unwrap();
    let resp = tower::ServiceExt::oneshot(app, req).await.unwrap();
    assert!(resp.status().is_success());
    assert!(resp.headers().contains_key("access-control-allow-origin"));
}

#[tokio::test]
async fn build_engine_offline() {
    let mut cfg = test_config();
    let dir = std::env::temp_dir().join(format!("engram-server-build-{}", uuid::Uuid::now_v7()));
    cfg.data_dir = dir.clone();
    let engine = engram_server::build_engine(&cfg).await.expect("build engine");
    assert!(cfg.db_path().exists());
    let state = engram_server::AppState { engine, config: std::sync::Arc::new(cfg) };
    let app = engram_server::router(state);
    let r = post(&app, "/v1/banks/x/retain", json!({"content": "hello world", "infer": false})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let r = post(&app, "/v1/banks/x/recall", json!({"query": "hello"})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json()["results"][0]["memory"]["text"], "hello world");
}
