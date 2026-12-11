mod common;

use axum::http::{Method, StatusCode};
use common::*;
use serde_json::{Value, json};

fn is_hex(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_hexdigit())
}

#[tokio::test]
async fn mem0_compat_flow() {
    let app = app();

    // add (messages → LLM extraction)
    let r = post(
        &app,
        "/memories",
        json!({"messages": [{"role": "user", "content": "I really prefer Rust."}, {"role": "assistant", "content": "Noted!"}],
               "user_id": "alice", "metadata": {"src": "chat"}}),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let v = r.json();
    let results = v["results"].as_array().unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0]["event"], "ADD");
    assert_eq!(results[0]["memory"], "Alice prefers Rust over Go.");
    let id = results[0]["id"].as_str().unwrap().to_string();

    // add (content string, infer=false, other user)
    let r = post(&app, "/memories", json!({"content": "Bob drinks green tea.", "user_id": "bob", "infer": false})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json()["results"][0]["memory"], "Bob drinks green tea.");
    // messages as a plain string
    let r = post(&app, "/memories", json!({"messages": "Carol is the CFO.", "agent_id": "ag1", "infer": false})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);

    // missing input → 400
    let r = post(&app, "/memories", json!({"user_id": "x"})).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert_eq!(r.error_code(), "invalid_request");

    // get_all
    let r = get(&app, "/memories?user_id=alice").await;
    assert_eq!(r.status, StatusCode::OK);
    let all = r.json()["results"].as_array().unwrap().clone();
    assert_eq!(all.len(), 1);
    let m = &all[0];
    assert_eq!(m["id"], id.as_str());
    assert_eq!(m["memory"], "Alice prefers Rust over Go.");
    assert!(is_hex(m["hash"].as_str().unwrap()));
    assert_eq!(m["metadata"]["src"], "chat");
    assert_eq!(m["user_id"], "alice");
    assert!(m.get("agent_id").is_none());
    assert!(m["created_at"].is_string() && m["updated_at"].is_string());
    assert_eq!(get(&app, "/memories").await.json()["results"].as_array().unwrap().len(), 3);
    assert_eq!(get(&app, "/memories?limit=1").await.json()["results"].as_array().unwrap().len(), 1);

    // get one
    let r = get(&app, &format!("/memories/{id}")).await;
    assert_eq!(r.status, StatusCode::OK);
    let before_hash = r.json()["hash"].as_str().unwrap().to_string();
    assert_eq!(r.json()["memory"], "Alice prefers Rust over Go.");

    // search
    let r = post(&app, "/search", json!({"query": "Which language does Alice prefer?", "user_id": "alice"})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let hits = r.json()["results"].as_array().unwrap().clone();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0]["id"], id.as_str());
    assert!(hits[0]["score"].is_number());
    assert!(is_hex(hits[0]["hash"].as_str().unwrap()));
    let r = post(&app, "/search", json!({"query": "tea", "filters": {"user_id": "bob"}, "limit": 5})).await;
    let hits = r.json()["results"].as_array().unwrap().clone();
    assert!(!hits.is_empty());
    assert!(hits.iter().all(|h| h["user_id"] == "bob"));

    // update (text / data / memory accepted)
    let r = call(&app, Method::PUT, &format!("/memories/{id}"), Some(json!({"text": "Alice loves Rust."}))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json(), json!({"message": "Memory updated successfully!"}));
    let r = call(&app, Method::PUT, &format!("/memories/{id}"), Some(json!({"data": "Alice adores Rust."}))).await;
    assert_eq!(r.status, StatusCode::OK);
    let r = get(&app, &format!("/memories/{id}")).await;
    assert_eq!(r.json()["memory"], "Alice adores Rust.");
    assert_ne!(r.json()["hash"].as_str().unwrap(), before_hash);
    let r = call(&app, Method::PUT, &format!("/memories/{id}"), Some(json!({}))).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);

    // history
    let r = get(&app, &format!("/memories/{id}/history")).await;
    assert_eq!(r.status, StatusCode::OK);
    let h: Vec<Value> = r.json().as_array().unwrap().clone();
    assert!(h.len() >= 3, "{h:?}");
    let upd = h.iter().find(|e| e["event"] == "UPDATE" && e["new_memory"] == "Alice loves Rust.").expect("update event");
    assert_eq!(upd["old_memory"], "Alice prefers Rust over Go.");
    assert_eq!(upd["memory_id"], id.as_str());
    assert!(upd["id"].is_string() && upd["created_at"].is_string());
    assert!(h.iter().any(|e| e["event"] == "ADD"));

    // delete one
    let r = delete(&app, &format!("/memories/{id}")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json(), json!({"message": "Memory deleted successfully"}));
    assert_eq!(get(&app, &format!("/memories/{id}")).await.status, StatusCode::NOT_FOUND);
    assert_eq!(delete(&app, &format!("/memories/{id}")).await.status, StatusCode::NOT_FOUND);

    // delete all requires a scope
    let r = delete(&app, "/memories").await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = delete(&app, "/memories?user_id=bob").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json(), json!({"message": "All relevant memories deleted"}));
    assert!(get(&app, "/memories?user_id=bob").await.json()["results"].as_array().unwrap().is_empty());
    assert_eq!(get(&app, "/memories").await.json()["results"].as_array().unwrap().len(), 1);

    // reset
    let r = call(&app, Method::POST, "/reset", None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json(), json!({"message": "All memories reset"}));
    assert!(get(&app, "/memories").await.json()["results"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn mem0_bank_selection_and_empty_default() {
    let app = app();
    // nothing retained yet: default bank does not exist, reads are empty (not 404)
    let r = get(&app, "/memories").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json(), json!({"results": []}));
    let r = post(&app, "/search", json!({"query": "anything"})).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json(), json!({"results": []}));
    assert_eq!(call(&app, Method::POST, "/reset", None).await.status, StatusCode::OK);

    let r = post(&app, "/memories", json!({"content": "Team uses Rust.", "infer": false, "bank_id": "team"})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let id = r.json()["results"][0]["id"].as_str().unwrap().to_string();
    assert!(get(&app, "/memories").await.json()["results"].as_array().unwrap().is_empty());
    assert_eq!(get(&app, "/memories?bank_id=team").await.json()["results"].as_array().unwrap().len(), 1);
    assert_eq!(get(&app, &format!("/memories/{id}?bank_id=team")).await.status, StatusCode::OK);
    // the native API sees it in the bank too
    assert_eq!(get(&app, "/v1/banks/team/memories").await.json()["total"], 1);
    let r = post(&app, "/search", json!({"query": "Rust", "bank_id": "team", "top_k": 3})).await;
    assert_eq!(r.json()["results"].as_array().unwrap().len(), 1);
}
