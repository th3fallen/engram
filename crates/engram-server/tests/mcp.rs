//! MCP over streamable HTTP (real server on 127.0.0.1:0, raw JSON-RPC) and over a duplex
//! stream (same server code as the stdio transport).

mod common;

use std::sync::Arc;

use common::*;
use engram_server::{AppState, EngramMcp, router};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

const ACCEPT: &str = "application/json, text/event-stream";

struct McpClient {
    http: reqwest::Client,
    url: String,
    session: Option<String>,
    protocol: Option<String>,
    next_id: u64,
}

/// Extract the JSON-RPC message with `id` from a JSON or SSE response body.
fn find_response(body: &str, id: u64) -> Value {
    if let Ok(v) = serde_json::from_str::<Value>(body) {
        return v;
    }
    for line in body.lines() {
        if let Some(data) = line.strip_prefix("data:")
            && let Ok(v) = serde_json::from_str::<Value>(data.trim())
            && v["id"] == json!(id)
        {
            return v;
        }
    }
    panic!("no JSON-RPC response with id {id} in: {body}");
}

impl McpClient {
    fn new(base: &str, path: &str) -> Self {
        Self { http: reqwest::Client::new(), url: format!("{base}{path}"), session: None, protocol: None, next_id: 1 }
    }

    fn post(&self, body: Value) -> reqwest::RequestBuilder {
        let mut rb = self
            .http
            .post(&self.url)
            .header("content-type", "application/json")
            .header("accept", ACCEPT)
            .body(body.to_string());
        if let Some(s) = &self.session {
            rb = rb.header("mcp-session-id", s);
        }
        if let Some(p) = &self.protocol {
            rb = rb.header("mcp-protocol-version", p);
        }
        rb
    }

    async fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        let resp = self.post(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})).send().await.unwrap();
        assert!(resp.status().is_success(), "{method}: HTTP {}", resp.status());
        if let Some(s) = resp.headers().get("mcp-session-id") {
            self.session = Some(s.to_str().unwrap().to_string());
        }
        let body = resp.text().await.unwrap();
        let v = find_response(&body, id);
        assert!(v.get("error").is_none(), "{method} failed: {v}");
        v["result"].clone()
    }

    async fn initialize(&mut self) -> Value {
        let result = self
            .request(
                "initialize",
                json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "engram-test", "version": "1.0"}}),
            )
            .await;
        self.protocol = result["protocolVersion"].as_str().map(String::from);
        let resp = self.post(json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).send().await.unwrap();
        assert!(resp.status().is_success(), "initialized: {}", resp.status());
        result
    }

    async fn call_tool(&mut self, name: &str, args: Value) -> (bool, Value) {
        let r = self.request("tools/call", json!({"name": name, "arguments": args})).await;
        let is_error = r["isError"].as_bool().unwrap_or(false);
        let text = r["content"][0]["text"].as_str().unwrap_or_else(|| panic!("text content: {r}"));
        let v = serde_json::from_str(text).unwrap_or(Value::String(text.to_string()));
        (is_error, v)
    }
}

async fn start_server() -> (String, AppState) {
    let state = state_with(test_config());
    let app = router(state.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (format!("http://{addr}"), state)
}

fn tool_names(list: &Value) -> Vec<String> {
    let mut v: Vec<String> =
        list["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
    v.sort();
    v
}

fn has_bank_arg(list: &Value, tool: &str) -> bool {
    let t = list["tools"].as_array().unwrap().iter().find(|t| t["name"] == tool).unwrap();
    t["inputSchema"]["properties"].get("bank_id").is_some()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mcp_http_root_endpoint() {
    let (base, state) = start_server().await;
    let mut c = McpClient::new(&base, "/mcp");
    let init = c.initialize().await;
    assert_eq!(init["serverInfo"]["name"], "engram");
    assert!(init["capabilities"]["tools"].is_object());

    let list = c.request("tools/list", json!({})).await;
    assert_eq!(tool_names(&list), ["delete_memory", "list_memories", "recall", "reflect", "retain"]);
    assert!(has_bank_arg(&list, "recall"));
    let retain = list["tools"].as_array().unwrap().iter().find(|t| t["name"] == "retain").unwrap();
    assert!(retain["inputSchema"]["properties"]["content"].is_object());
    assert!(retain["inputSchema"]["required"].as_array().unwrap().iter().any(|r| r == "content"));

    // default bank
    let (err, v) = c.call_tool("retain", json!({"content": "Alice said she prefers Rust.", "tags": ["mcp"]})).await;
    assert!(!err, "{v}");
    assert_eq!(v["bank_id"], "default");
    assert_eq!(v["memories"][0]["text"], "Alice prefers Rust over Go.");

    // explicit bank_id
    let (err, v) = c
        .call_tool("retain", json!({"content": "Bob drinks green tea.", "bank_id": "other", "timestamp": "2026-12-01T10:00:00Z"}))
        .await;
    assert!(!err, "{v}");
    assert_eq!(v["bank_id"], "other");

    let (err, v) = c.call_tool("recall", json!({"query": "What does Alice prefer?", "top_k": 5})).await;
    assert!(!err, "{v}");
    let hit = &v["results"][0];
    assert_eq!(hit["text"], "Alice prefers Rust over Go.");
    assert_eq!(hit["kind"], "world");
    assert!(hit["id"].is_string() && hit["date"].is_string() && hit["score"].is_number());
    assert!(hit.get("bank_id").is_none(), "compact rendering");

    let (err, v) = c.call_tool("reflect", json!({"query": "What does Alice prefer?"})).await;
    assert!(!err, "{v}");
    assert_eq!(v["answer"], "Alice prefers Rust.");

    let (err, v) = c.call_tool("list_memories", json!({"bank_id": "other", "kind": "world"})).await;
    assert!(!err, "{v}");
    assert_eq!(v["total"], 1);
    let id = v["memories"][0]["id"].as_str().unwrap().to_string();

    let (err, v) = c.call_tool("delete_memory", json!({"id": id, "bank_id": "other"})).await;
    assert!(!err, "{v}");
    assert_eq!(v, json!({"deleted": true}));
    let (_, v) = c.call_tool("delete_memory", json!({"id": id, "bank_id": "other"})).await;
    assert_eq!(v, json!({"deleted": false}));

    // errors are tool errors with the REST error shape
    let (err, v) = c.call_tool("recall", json!({"query": "x", "bank_id": "missing"})).await;
    assert!(err);
    assert_eq!(v["error"]["code"], "not_found");
    let (err, _) = c.call_tool("retain", json!({"content": "x", "timestamp": "yesterday-ish"})).await;
    assert!(err);

    assert_eq!(state.engine.list_memories("default", Default::default(), None, Default::default()).await.unwrap().total, 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mcp_http_bank_endpoint() {
    let (base, state) = start_server().await;
    let mut c = McpClient::new(&base, "/mcp/proj-1");
    c.initialize().await;
    let list = c.request("tools/list", json!({})).await;
    assert_eq!(tool_names(&list).len(), 5);
    assert!(!has_bank_arg(&list, "retain"), "bank_id hidden on bound endpoint");
    assert!(!has_bank_arg(&list, "recall"));

    // bound bank wins even if a bank_id is passed
    let (err, v) = c.call_tool("retain", json!({"content": "Alice prefers Rust.", "bank_id": "elsewhere"})).await;
    assert!(!err, "{v}");
    assert_eq!(v["bank_id"], "proj-1");
    let (err, v) = c.call_tool("recall", json!({"query": "Rust", "kinds": ["world"]})).await;
    assert!(!err, "{v}");
    assert_eq!(v["results"].as_array().unwrap().len(), 1);

    let got = state.engine.list_memories("proj-1", Default::default(), None, Default::default()).await.unwrap();
    assert_eq!(got.total, 1);
    assert!(state.engine.deps.store.get_bank("elsewhere").await.unwrap().is_none());

    // a second client on the same bank endpoint (separate session) works too
    let mut c2 = McpClient::new(&base, "/mcp/proj-1");
    c2.initialize().await;
    let (_, v) = c2.call_tool("list_memories", json!({})).await;
    assert_eq!(v["total"], 1);

    // invalid bank in path
    let resp = reqwest::Client::new()
        .post(format!("{base}/mcp/bad%20bank"))
        .header("accept", ACCEPT)
        .header("content-type", "application/json")
        .body("{}")
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 400);
}

#[tokio::test]
async fn mcp_over_byte_stream() {
    // Same handler as `serve_mcp_stdio`, over an in-memory duplex pipe.
    use rmcp::ServiceExt;
    let state = state_with(test_config());
    let (client_io, server_io) = tokio::io::duplex(1 << 16);
    let server = EngramMcp::new(Arc::clone(&state.engine), Some("stdio-bank".into()), "default".into());
    tokio::spawn(async move {
        let running = server.serve(server_io).await.expect("serve");
        let _ = running.waiting().await;
    });
    let (r, mut w) = tokio::io::split(client_io);
    let mut lines = BufReader::new(r).lines();
    async fn send(w: &mut (impl AsyncWriteExt + Unpin), v: Value) {
        w.write_all(format!("{v}\n").as_bytes()).await.unwrap();
        w.flush().await.unwrap();
    }
    async fn recv(lines: &mut tokio::io::Lines<BufReader<tokio::io::ReadHalf<tokio::io::DuplexStream>>>, id: u64) -> Value {
        loop {
            let line = lines.next_line().await.unwrap().expect("server closed");
            let v: Value = serde_json::from_str(&line).unwrap();
            if v["id"] == json!(id) {
                return v;
            }
        }
    }
    send(&mut w, json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}})).await;
    let init = recv(&mut lines, 1).await;
    assert_eq!(init["result"]["serverInfo"]["name"], "engram");
    send(&mut w, json!({"jsonrpc":"2.0","method":"notifications/initialized"})).await;
    send(&mut w, json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"retain","arguments":{"content":"Bob drinks green tea."}}})).await;
    let v = recv(&mut lines, 2).await;
    let text = v["result"]["content"][0]["text"].as_str().unwrap();
    let r: Value = serde_json::from_str(text).unwrap();
    assert_eq!(r["bank_id"], "stdio-bank");
    send(&mut w, json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"recall","arguments":{"query":"tea"}}})).await;
    let v = recv(&mut lines, 3).await;
    let r: Value = serde_json::from_str(v["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(r["results"][0]["text"], "Bob drinks green tea every morning.");
}
