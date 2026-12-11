//! Minimal hand-written OpenAPI 3.1 document (paths, methods, summaries). Schemas are described
//! in docs/API.md; bodies are the serde shapes of `engram-types`.

use axum::Json;
use serde_json::{Map, Value, json};

/// (method, path, summary, request body type name or "")
const OPS: &[(&str, &str, &str, &str)] = &[
    ("get", "/health", "Liveness and version", ""),
    ("get", "/v1/config", "Effective configuration (secrets masked)", ""),
    ("get", "/v1/banks", "List banks", ""),
    ("post", "/v1/banks", "Create a bank", "BankUpsert"),
    ("get", "/v1/banks/{bank}", "Get a bank with stats", ""),
    ("put", "/v1/banks/{bank}", "Create or update a bank", "BankUpsert"),
    ("patch", "/v1/banks/{bank}", "Update an existing bank", "BankUpsert"),
    ("delete", "/v1/banks/{bank}", "Delete a bank and everything in it", ""),
    ("post", "/v1/banks/{bank}/retain", "Extract and store memories", "RetainRequest"),
    ("post", "/v1/banks/{bank}/retain/batch", "Retain several items", "RetainBatchRequest"),
    ("post", "/v1/banks/{bank}/recall", "Multi-strategy memory retrieval", "RecallRequest"),
    ("post", "/v1/banks/{bank}/reflect", "Reason over memories to answer a question", "ReflectRequest"),
    ("get", "/v1/banks/{bank}/memories", "List memories (filters: kind, user_id, agent_id, run_id, document_id, tag, q, limit, offset)", ""),
    ("delete", "/v1/banks/{bank}/memories", "Bulk delete by filter (or all=true)", ""),
    ("get", "/v1/banks/{bank}/memories/{id}", "Get a memory", ""),
    ("patch", "/v1/banks/{bank}/memories/{id}", "Update a memory", "MemoryUpdate"),
    ("delete", "/v1/banks/{bank}/memories/{id}", "Delete a memory", ""),
    ("get", "/v1/banks/{bank}/memories/{id}/history", "Change history of a memory", ""),
    ("get", "/v1/banks/{bank}/entities", "List entities", ""),
    ("get", "/v1/banks/{bank}/entities/{id}", "Entity detail", ""),
    ("get", "/v1/banks/{bank}/graph", "Entity co-occurrence graph", ""),
    ("get", "/v1/banks/{bank}/documents", "List documents", ""),
    ("get", "/v1/banks/{bank}/documents/{id}", "Document detail", ""),
    ("delete", "/v1/banks/{bank}/documents/{id}", "Delete a document and its memories", ""),
    ("get", "/v1/banks/{bank}/mental-models", "List mental models", ""),
    ("post", "/v1/banks/{bank}/mental-models", "Create a mental model", "MentalModelCreate"),
    ("get", "/v1/banks/{bank}/mental-models/{id}", "Get a mental model", ""),
    ("delete", "/v1/banks/{bank}/mental-models/{id}", "Delete a mental model", ""),
    ("post", "/v1/banks/{bank}/mental-models/{id}/refresh", "Regenerate a mental model", ""),
    ("post", "/v1/banks/{bank}/consolidate", "Consolidate facts into observations", ""),
    ("post", "/v1/background/run", "Run one background worker tick", ""),
    ("post", "/memories", "mem0: add memories", "Mem0Add"),
    ("get", "/memories", "mem0: list memories", ""),
    ("delete", "/memories", "mem0: delete memories by user/agent/run", ""),
    ("get", "/memories/{id}", "mem0: get a memory", ""),
    ("put", "/memories/{id}", "mem0: update a memory", "Mem0Update"),
    ("delete", "/memories/{id}", "mem0: delete a memory", ""),
    ("get", "/memories/{id}/history", "mem0: memory history", ""),
    ("post", "/search", "mem0: search memories", "Mem0Search"),
    ("post", "/reset", "mem0: delete all memories of the bank", ""),
];

pub async fn openapi() -> Json<Value> {
    let mut paths = Map::new();
    for (method, path, summary, body) in OPS {
        let params: Vec<Value> = path
            .split('/')
            .filter_map(|seg| seg.strip_prefix('{').and_then(|s| s.strip_suffix('}')))
            .map(|name| json!({ "name": name, "in": "path", "required": true, "schema": { "type": "string" } }))
            .collect();
        let mut op = json!({
            "summary": summary,
            "responses": {
                "200": { "description": "OK", "content": { "application/json": { "schema": { "type": "object" } } } },
                "default": { "description": "Error", "content": { "application/json": { "schema": { "$ref": "#/components/schemas/Error" } } } }
            }
        });
        if !params.is_empty() {
            op["parameters"] = Value::Array(params);
        }
        if !body.is_empty() {
            op["requestBody"] = json!({
                "required": true,
                "description": format!("{body} (see docs/API.md)"),
                "content": { "application/json": { "schema": { "type": "object" } } }
            });
        }
        let entry = paths.entry(path.to_string()).or_insert_with(|| json!({}));
        entry[*method] = op;
    }
    Json(json!({
        "openapi": "3.1.0",
        "info": { "title": "engram", "version": env!("CARGO_PKG_VERSION"), "description": "Agent memory server (REST, mem0-compatible API, MCP at /mcp)." },
        "paths": paths,
        "components": {
            "schemas": {
                "Error": {
                    "type": "object",
                    "properties": { "error": { "type": "object", "properties": { "code": { "type": "string" }, "message": { "type": "string" } }, "required": ["code", "message"] } },
                    "required": ["error"]
                }
            },
            "securitySchemes": {
                "bearer": { "type": "http", "scheme": "bearer" },
                "apiKey": { "type": "apiKey", "in": "header", "name": "X-API-Key" }
            }
        },
        "security": [ { "bearer": [] }, { "apiKey": [] } ]
    }))
}
