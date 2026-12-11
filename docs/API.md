# engram REST API (v1)

Base URL: `http://127.0.0.1:8888` (configurable). All bodies are JSON (`Content-Type: application/json`).
JSON shapes are exactly the `serde` serialisation of the types in `crates/engram-types/src/{model,api}.rs`
(snake_case fields; enums lower/snake_case unless noted). Timestamps are RFC 3339 UTC strings. Ids of
memories/entities/mental models are UUID strings; bank ids and document ids are caller-chosen strings
matching `[A-Za-z0-9_.:-]{1,128}`.

## Auth

If the server has an API key configured (`ENGRAM_API_KEY` / `[server].api_key`), every endpoint except
`GET /health` and the static UI (`GET /`, `/ui/*`) requires either `Authorization: Bearer <key>` or
`X-API-Key: <key>`. Missing/wrong key → `401`.

## Errors

Non-2xx responses have the body:

```json
{ "error": { "code": "not_found", "message": "bank 'x' not found" } }
```

Codes and statuses come from `engram_types::Error::{code, http_status}`:
`not_found` 404, `invalid_request` 400, `conflict` 409, `blocked` 422, `unauthorized` 401,
`llm_error`/`embedding_error`/`rerank_error` 502, everything else 500.

---

## Service

| Method | Path | Response |
|---|---|---|
| GET | `/health` | `{"status":"ok","version":"0.1.0"}` |
| GET | `/v1/config` | Effective `Config` with secrets masked (`Config::redacted`) |
| GET | `/openapi.json` | (optional) OpenAPI document |

## Banks

A bank is an isolated memory space. `retain` auto-creates missing banks; everything else returns 404 for
unknown banks (except `GET /v1/banks/{bank}`, which also 404s).

| Method | Path | Body | Response |
|---|---|---|---|
| GET | `/v1/banks` | – | `{"banks": [Bank]}` |
| POST | `/v1/banks` | `BankUpsert` (`id` required) | `201` `Bank` |
| GET | `/v1/banks/{bank}` | – | `BankWithStats` = `{"bank": Bank, "stats": BankStats}` |
| PUT | `/v1/banks/{bank}` | `BankUpsert` | `Bank` (create or update) |
| PATCH | `/v1/banks/{bank}` | `BankUpsert` | `Bank` (404 if missing) |
| DELETE | `/v1/banks/{bank}` | – | `{"deleted": true}` (cascades) |

`Bank`:
```json
{ "id":"default","name":"default","background":"I am a coding assistant for Acme.",
  "disposition":{"skepticism":3,"literalism":3,"empathy":3},"metadata":{},
  "created_at":"2026-12-09T10:00:00Z","updated_at":"2026-12-09T10:00:00Z" }
```

## Retain / Recall / Reflect

### `POST /v1/banks/{bank}/retain` — `RetainRequest` → `RetainResponse`

```json
{ "content": "Alice joined Acme as CTO last Monday. She prefers Rust.",
  "messages": [{"role":"user","content":"..."}],          // optional alternative/addition
  "context": "onboarding call", "timestamp": "2026-12-09T10:00:00Z",
  "document_id": "call-17", "user_id": "u1", "agent_id": null, "run_id": null,
  "metadata": {"source":"zoom"}, "tags": ["onboarding"],
  "infer": true, "kind": null, "redaction": null }
```
```json
{ "bank_id":"default","document_id":"call-17",
  "memories":[{"id":"…","text":"Alice joined Acme as CTO on 2026-12-07.","kind":"world","event":"ADD",
               "entities":["Alice","Acme"],"occurred_start":"2026-12-07T00:00:00Z"}],
  "entities":["Alice","Acme"], "redactions":[{"kind":"openai_api_key","count":1}] }
```
`event` is one of `"ADD" | "UPDATE" | "DELETE" | "NONE"`.

### `POST /v1/banks/{bank}/retain/batch` — `{"items":[RetainRequest]}` → `{"results":[RetainResponse]}`

### `POST /v1/banks/{bank}/recall` — `RecallRequest` → `RecallResponse`

```json
{ "query":"What did Alice do last week?", "top_k":10, "max_tokens":2048,
  "kinds":["world","experience","observation"],
  "filter":{"user_id":"u1","tags":["onboarding"]},
  "strategies":["semantic","keyword","graph","temporal"], "rerank":true, "budget":"mid",
  "reference_time":null, "include_entities":true, "trace":false }
```
```json
{ "results":[{"memory":Memory,"score":0.91,
              "sources":[{"strategy":"semantic","rank":1,"score":0.83},{"strategy":"temporal","rank":2,"score":0.5}]}],
  "entities":[Entity], "time_range":{"start":"…","end":"…","expression":"last week"},
  "total_tokens":312, "trace":null }
```

### `POST /v1/banks/{bank}/reflect` — `ReflectRequest` → `ReflectResponse`

```json
{ "query":"Should we invite Alice to the Rust guild?", "context":null, "filter":{},
  "max_tokens":6000, "max_iterations":3, "save_opinions":true, "response_schema":null, "budget":"mid" }
```
```json
{ "answer":"Yes — …", "structured":null, "sources":[Memory], "opinions":[Memory],
  "mental_models":["uuid"], "queries":["Alice Rust experience"] }
```

## Memories

| Method | Path | Notes |
|---|---|---|
| GET | `/v1/banks/{bank}/memories` | Query params: `kind` (comma list), `user_id`, `agent_id`, `run_id`, `document_id`, `tag` (comma list, any-of), `q` (keyword search), `limit` (default 50, max 1000), `offset`. → `MemoryList` `{"memories":[Memory],"total":N}` |
| GET | `/v1/banks/{bank}/memories/{id}` | → `Memory` |
| PATCH | `/v1/banks/{bank}/memories/{id}` | `MemoryUpdate` `{"text"?, "tags"?, "metadata"?, "occurred_start"?, "occurred_end"?}` → `Memory` |
| DELETE | `/v1/banks/{bank}/memories/{id}` | → `{"deleted":true}` |
| DELETE | `/v1/banks/{bank}/memories` | Same filter params as list (except q/limit/offset). Requires ≥1 filter or `all=true`. → `{"deleted":N}` |
| GET | `/v1/banks/{bank}/memories/{id}/history` | → `{"history":[HistoryEvent]}` |

`Memory`:
```json
{ "id":"0193…","bank_id":"default","kind":"world","text":"Alice is the CTO of Acme.",
  "context":"onboarding call","user_id":"u1","document_id":"call-17",
  "occurred_start":"2026-12-07T00:00:00Z","occurred_end":"2026-12-07T00:00:00Z",
  "mentioned_at":"2026-12-09T10:00:00Z","confidence":null,"proof_count":1,
  "evidence":[{"memory_id":"…","quote":"…"}],   // observations/opinions only
  "entities":["Alice","Acme"],"tags":["onboarding"],"metadata":{},"consolidated":true,
  "created_at":"…","updated_at":"…" }
```
(`context`, `user_id`, `agent_id`, `run_id`, `document_id`, `occurred_*`, `confidence` are omitted when null;
`evidence` omitted when empty.)

`HistoryEvent`: `{"id","bank_id","memory_id","action":"ADD|UPDATE|DELETE","old_text","new_text","actor","created_at"}`

## Entities

| Method | Path | Response |
|---|---|---|
| GET | `/v1/banks/{bank}/entities?q=&limit=&offset=` | `{"entities":[Entity]}` |
| GET | `/v1/banks/{bank}/entities/{id}` | `EntityDetail` `{"entity":Entity,"memories":[Memory],"related":[{"entity":Entity,"count":N}]}` |
| GET | `/v1/banks/{bank}/graph?limit=100` | `EntityGraph` `{"nodes":[{"id","label","entity_type","count"}],"edges":[{"source","target","weight"}]}` |

`Entity`: `{"id","bank_id","name","entity_type","aliases":[],"mention_count","first_seen","last_seen","metadata"}`

## Documents

| Method | Path | Response |
|---|---|---|
| GET | `/v1/banks/{bank}/documents?limit=&offset=` | `{"documents":[Document]}` |
| GET | `/v1/banks/{bank}/documents/{id}` | `DocumentDetail` `{"document":Document,"memories":[Memory]}` |
| DELETE | `/v1/banks/{bank}/documents/{id}` | `{"deleted":true}` (also deletes its memories) |

## Mental models

Standing questions whose answers are kept fresh in the background. Reading one is a DB read (no LLM).

| Method | Path | Body | Response |
|---|---|---|---|
| GET | `/v1/banks/{bank}/mental-models` | – | `{"mental_models":[MentalModel]}` |
| POST | `/v1/banks/{bank}/mental-models` | `MentalModelCreate` `{"name","question","auto_refresh"?,"filter"?}` | `201` `MentalModel` (content generated synchronously) |
| GET | `/v1/banks/{bank}/mental-models/{id}` | – | `MentalModel` |
| POST | `/v1/banks/{bank}/mental-models/{id}/refresh` | – | `MentalModel` |
| DELETE | `/v1/banks/{bank}/mental-models/{id}` | – | `{"deleted":true}` |

`MentalModel`: `{"id","bank_id","name","question","content","source_ids":[],"auto_refresh","stale","filter":{},"last_refreshed_at","created_at","updated_at"}`

## Maintenance

| Method | Path | Response |
|---|---|---|
| POST | `/v1/banks/{bank}/consolidate` | `ConsolidationReport` `{"bank_id","processed","created","updated","unchanged"}` |
| POST | `/v1/background/run` | `BackgroundReport` (one worker tick over all banks) |

---

## mem0-compatible API

Mirrors the mem0 open-source server so mem0 clients can point at engram. All routes operate on bank
`?bank_id=` / body `bank_id` if given, else the configured default bank (`default`).

| Method | Path | Body / params | Response |
|---|---|---|---|
| POST | `/memories` | `{"messages":[{"role","content"}], "user_id"?, "agent_id"?, "run_id"?, "metadata"?, "infer"?: true, "bank_id"?}` (also accepts `"content"` string) | `{"results":[{"id","memory","event":"ADD|UPDATE|DELETE|NONE"}]}` |
| GET | `/memories` | `?user_id=&agent_id=&run_id=&limit=` | `{"results":[Mem0Memory]}` |
| GET | `/memories/{id}` | – | `Mem0Memory` |
| PUT | `/memories/{id}` | `{"text"}` (also accepts `"data"` or `"memory"`) | `{"message":"Memory updated successfully!"}` |
| DELETE | `/memories/{id}` | – | `{"message":"Memory deleted successfully"}` |
| DELETE | `/memories` | `?user_id=&agent_id=&run_id=` (one required) | `{"message":"All relevant memories deleted"}` |
| GET | `/memories/{id}/history` | – | `[{"id","memory_id","old_memory","new_memory","event","created_at"}]` |
| POST | `/search` | `{"query", "user_id"?, "agent_id"?, "run_id"?, "filters"?, "limit"?/"top_k"?}` | `{"results":[Mem0Memory + "score"]}` |
| POST | `/reset` | – | `{"message":"All memories reset"}` (deletes everything in the default bank) |

`Mem0Memory`: `{"id","memory","hash","metadata","user_id"?,"agent_id"?,"run_id"?,"created_at","updated_at","score"?}`
(`hash` = hex md5-like digest of the text; any stable hex digest is fine.)

---

## MCP

Streamable-HTTP MCP endpoints:

- `/mcp` — tools take an optional `bank_id` argument (default bank otherwise).
- `/mcp/{bank}` — tools bound to that bank (no `bank_id` argument needed).

Tools:

| Tool | Arguments | Result (text content, JSON) |
|---|---|---|
| `retain` | `content` (string, required), `context`?, `timestamp`?, `document_id`?, `tags`? | `RetainResponse` |
| `recall` | `query` (required), `top_k`?, `max_tokens`?, `kinds`? | `RecallResponse` (memories formatted compactly) |
| `reflect` | `query` (required), `context`? | `ReflectResponse` |
| `list_memories` | `kind`?, `limit`? | `MemoryList` |
| `delete_memory` | `id` | `{"deleted":bool}` |

The CLI also offers stdio MCP: `engram mcp --bank <bank>`.

## Web UI

`GET /` serves a single-page UI (when `[server].ui = true`) that uses only the endpoints above. If an API
key is required, the UI asks for it and sends it as `Authorization: Bearer`.
