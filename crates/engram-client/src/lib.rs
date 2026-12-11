//! Async Rust client for the engram REST API (`docs/API.md`).
//!
//! ```no_run
//! # async fn demo() -> engram_types::Result<()> {
//! use engram_client::EngramClient;
//! use engram_types::{RecallRequest, RetainRequest};
//!
//! let client = EngramClient::new("http://127.0.0.1:8888", None);
//! client
//!     .retain("default", RetainRequest { content: Some("Alice prefers Rust.".into()), ..Default::default() })
//!     .await?;
//! let hits = client.recall("default", RecallRequest::new("What does Alice like?")).await?;
//! for hit in hits.results {
//!     println!("{:.2} {}", hit.score, hit.memory.text);
//! }
//! # Ok(()) }
//! ```
//!
//! Every method returns the `engram-types` struct matching the endpoint's JSON. Non-2xx responses
//! are mapped back to [`engram_types::Error`] variants using the `error.code` of the body.

use engram_types::{
    BackgroundReport, Bank, BankUpsert, BankWithStats, Config, ConsolidationReport, Document, DocumentDetail,
    Entity, EntityDetail, EntityGraph, Error, HistoryEvent, Memory, MemoryFilter, MemoryKind, MemoryList,
    MemoryUpdate, MentalModel, MentalModelCreate, RecallRequest, RecallResponse, ReflectRequest, ReflectResponse,
    Result, RetainBatchRequest, RetainBatchResponse, RetainRequest, RetainResponse, Uuid,
};
use reqwest::{Method, RequestBuilder, StatusCode};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// `GET /health` response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Health {
    pub status: String,
    #[serde(default)]
    pub version: String,
}

/// Query for `GET /v1/banks/{bank}/memories` (and, without `q`/`limit`/`offset`, the bulk delete).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MemoryQuery {
    pub kinds: Option<Vec<MemoryKind>>,
    pub user_id: Option<String>,
    pub agent_id: Option<String>,
    pub run_id: Option<String>,
    pub document_id: Option<String>,
    /// Any-of tag match.
    pub tags: Option<Vec<String>>,
    /// Keyword search.
    pub q: Option<String>,
    pub limit: Option<usize>,
    pub offset: Option<usize>,
}

impl MemoryQuery {
    /// The filter part of the query (everything except `q`, `limit`, `offset`).
    pub fn filter(&self) -> MemoryFilter {
        MemoryFilter {
            kinds: self.kinds.clone().filter(|k| !k.is_empty()),
            user_id: self.user_id.clone(),
            agent_id: self.agent_id.clone(),
            run_id: self.run_id.clone(),
            document_id: self.document_id.clone(),
            tags: self.tags.clone().filter(|t| !t.is_empty()),
            ..Default::default()
        }
    }

    fn filter_params(&self) -> Vec<(&'static str, String)> {
        let mut p = Vec::new();
        if let Some(k) = self.kinds.as_ref().filter(|k| !k.is_empty()) {
            p.push(("kind", k.iter().map(|k| k.as_str()).collect::<Vec<_>>().join(",")));
        }
        for (name, v) in [
            ("user_id", &self.user_id),
            ("agent_id", &self.agent_id),
            ("run_id", &self.run_id),
            ("document_id", &self.document_id),
        ] {
            if let Some(v) = v {
                p.push((name, v.clone()));
            }
        }
        if let Some(t) = self.tags.as_ref().filter(|t| !t.is_empty()) {
            p.push(("tag", t.join(",")));
        }
        p
    }

    fn list_params(&self) -> Vec<(&'static str, String)> {
        let mut p = self.filter_params();
        if let Some(q) = &self.q {
            p.push(("q", q.clone()));
        }
        if let Some(l) = self.limit {
            p.push(("limit", l.to_string()));
        }
        if let Some(o) = self.offset {
            p.push(("offset", o.to_string()));
        }
        p
    }
}

#[derive(Deserialize)]
struct BanksBody {
    banks: Vec<Bank>,
}
#[derive(Deserialize)]
struct DeletedFlag {
    deleted: bool,
}
#[derive(Deserialize)]
struct DeletedCount {
    deleted: u64,
}
#[derive(Deserialize)]
struct HistoryBody {
    history: Vec<HistoryEvent>,
}
#[derive(Deserialize)]
struct EntitiesBody {
    entities: Vec<Entity>,
}
#[derive(Deserialize)]
struct DocumentsBody {
    documents: Vec<Document>,
}
#[derive(Deserialize)]
struct MentalModelsBody {
    mental_models: Vec<MentalModel>,
}
#[derive(Deserialize)]
struct ErrorBody {
    error: ErrorDetail,
}
#[derive(Deserialize)]
struct ErrorDetail {
    #[serde(default)]
    code: String,
    #[serde(default)]
    message: String,
}

/// HTTP client for an engram server.
#[derive(Debug, Clone)]
pub struct EngramClient {
    base_url: String,
    api_key: Option<String>,
    http: reqwest::Client,
}

impl EngramClient {
    /// `base_url` like `http://127.0.0.1:8888` (a trailing `/` is ignored). `api_key` is sent as
    /// `Authorization: Bearer <key>`.
    pub fn new(base_url: impl Into<String>, api_key: Option<String>) -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(10))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self::with_http_client(base_url, api_key, http)
    }

    /// Use a pre-configured `reqwest::Client` (timeouts, proxies, TLS…).
    pub fn with_http_client(base_url: impl Into<String>, api_key: Option<String>, http: reqwest::Client) -> Self {
        let base_url = base_url.into().trim_end_matches('/').to_string();
        let api_key = api_key.filter(|k| !k.is_empty());
        Self { base_url, api_key, http }
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    // ------------------------------------------------------------ plumbing

    fn url(&self, segments: &[&str]) -> String {
        let mut u = self.base_url.clone();
        for s in segments {
            u.push('/');
            u.push_str(&encode_segment(s));
        }
        u
    }

    fn request(&self, method: Method, segments: &[&str]) -> RequestBuilder {
        let mut rb = self.http.request(method, self.url(segments));
        if let Some(k) = &self.api_key {
            rb = rb.bearer_auth(k);
        }
        rb
    }

    async fn send<T: DeserializeOwned>(&self, rb: RequestBuilder) -> Result<T> {
        let resp = rb.send().await.map_err(|e| self.transport_error(e))?;
        let status = resp.status();
        let bytes = resp.bytes().await.map_err(|e| self.transport_error(e))?;
        if !status.is_success() {
            return Err(error_from_response(status, &bytes));
        }
        serde_json::from_slice(&bytes).map_err(|e| {
            Error::Other(format!("unexpected response from server ({status}): {e}: {}", snippet(&bytes)))
        })
    }

    fn transport_error(&self, e: reqwest::Error) -> Error {
        if e.is_connect() {
            Error::Other(format!("cannot connect to engram server at {}: {e}", self.base_url))
        } else if e.is_timeout() {
            Error::Other(format!("request to {} timed out: {e}", self.base_url))
        } else {
            Error::Other(format!("request to {} failed: {e}", self.base_url))
        }
    }

    // ------------------------------------------------------------ service

    /// `GET /health`
    pub async fn health(&self) -> Result<Health> {
        self.send(self.request(Method::GET, &["health"])).await
    }

    /// `GET /v1/config` (secrets masked by the server).
    pub async fn config(&self) -> Result<Config> {
        self.send(self.request(Method::GET, &["v1", "config"])).await
    }

    // -------------------------------------------------------------- banks

    /// `GET /v1/banks`
    pub async fn list_banks(&self) -> Result<Vec<Bank>> {
        let b: BanksBody = self.send(self.request(Method::GET, &["v1", "banks"])).await?;
        Ok(b.banks)
    }

    /// `POST /v1/banks` (`upsert.id` is set to `id`).
    pub async fn create_bank(&self, id: &str, mut upsert: BankUpsert) -> Result<Bank> {
        upsert.id = Some(id.to_string());
        self.send(self.request(Method::POST, &["v1", "banks"]).json(&upsert)).await
    }

    /// `GET /v1/banks/{bank}`
    pub async fn get_bank(&self, id: &str) -> Result<BankWithStats> {
        self.send(self.request(Method::GET, &["v1", "banks", id])).await
    }

    /// `PUT /v1/banks/{bank}` — create or update.
    pub async fn upsert_bank(&self, id: &str, upsert: BankUpsert) -> Result<Bank> {
        self.send(self.request(Method::PUT, &["v1", "banks", id]).json(&upsert)).await
    }

    /// `PATCH /v1/banks/{bank}` — update an existing bank (404 if missing).
    pub async fn update_bank(&self, id: &str, upsert: BankUpsert) -> Result<Bank> {
        self.send(self.request(Method::PATCH, &["v1", "banks", id]).json(&upsert)).await
    }

    /// `DELETE /v1/banks/{bank}`
    pub async fn delete_bank(&self, id: &str) -> Result<bool> {
        let d: DeletedFlag = self.send(self.request(Method::DELETE, &["v1", "banks", id])).await?;
        Ok(d.deleted)
    }

    // ------------------------------------------ retain / recall / reflect

    /// `POST /v1/banks/{bank}/retain`
    pub async fn retain(&self, bank: &str, req: RetainRequest) -> Result<RetainResponse> {
        self.send(self.request(Method::POST, &["v1", "banks", bank, "retain"]).json(&req)).await
    }

    /// `POST /v1/banks/{bank}/retain/batch`
    pub async fn retain_batch(&self, bank: &str, req: RetainBatchRequest) -> Result<RetainBatchResponse> {
        self.send(self.request(Method::POST, &["v1", "banks", bank, "retain", "batch"]).json(&req)).await
    }

    /// `POST /v1/banks/{bank}/recall`
    pub async fn recall(&self, bank: &str, req: RecallRequest) -> Result<RecallResponse> {
        self.send(self.request(Method::POST, &["v1", "banks", bank, "recall"]).json(&req)).await
    }

    /// `POST /v1/banks/{bank}/reflect`
    pub async fn reflect(&self, bank: &str, req: ReflectRequest) -> Result<ReflectResponse> {
        self.send(self.request(Method::POST, &["v1", "banks", bank, "reflect"]).json(&req)).await
    }

    // ----------------------------------------------------------- memories

    /// `GET /v1/banks/{bank}/memories`
    pub async fn list_memories(&self, bank: &str, query: &MemoryQuery) -> Result<MemoryList> {
        let rb = self.request(Method::GET, &["v1", "banks", bank, "memories"]).query(&query.list_params());
        self.send(rb).await
    }

    /// `GET /v1/banks/{bank}/memories/{id}`
    pub async fn get_memory(&self, bank: &str, id: Uuid) -> Result<Memory> {
        self.send(self.request(Method::GET, &["v1", "banks", bank, "memories", &id.to_string()])).await
    }

    /// `PATCH /v1/banks/{bank}/memories/{id}`
    pub async fn update_memory(&self, bank: &str, id: Uuid, update: MemoryUpdate) -> Result<Memory> {
        let rb = self.request(Method::PATCH, &["v1", "banks", bank, "memories", &id.to_string()]).json(&update);
        self.send(rb).await
    }

    /// `DELETE /v1/banks/{bank}/memories/{id}`
    pub async fn delete_memory(&self, bank: &str, id: Uuid) -> Result<bool> {
        let d: DeletedFlag =
            self.send(self.request(Method::DELETE, &["v1", "banks", bank, "memories", &id.to_string()])).await?;
        Ok(d.deleted)
    }

    /// `DELETE /v1/banks/{bank}/memories` — bulk delete by filter (`q`/`limit`/`offset` are ignored).
    /// The server refuses an empty filter unless `all` is true. Returns the number deleted.
    pub async fn delete_memories(&self, bank: &str, query: &MemoryQuery, all: bool) -> Result<u64> {
        let mut params = query.filter_params();
        if all {
            params.push(("all", "true".into()));
        }
        let rb = self.request(Method::DELETE, &["v1", "banks", bank, "memories"]).query(&params);
        let d: DeletedCount = self.send(rb).await?;
        Ok(d.deleted)
    }

    /// `GET /v1/banks/{bank}/memories/{id}/history`
    pub async fn memory_history(&self, bank: &str, id: Uuid) -> Result<Vec<HistoryEvent>> {
        let rb = self.request(Method::GET, &["v1", "banks", bank, "memories", &id.to_string(), "history"]);
        let h: HistoryBody = self.send(rb).await?;
        Ok(h.history)
    }

    // ------------------------------------------------------ entities/graph

    /// `GET /v1/banks/{bank}/entities?q=&limit=&offset=`
    pub async fn list_entities(
        &self,
        bank: &str,
        query: Option<&str>,
        limit: Option<usize>,
        offset: Option<usize>,
    ) -> Result<Vec<Entity>> {
        let mut params: Vec<(&str, String)> = Vec::new();
        if let Some(q) = query {
            params.push(("q", q.to_string()));
        }
        if let Some(l) = limit {
            params.push(("limit", l.to_string()));
        }
        if let Some(o) = offset {
            params.push(("offset", o.to_string()));
        }
        let rb = self.request(Method::GET, &["v1", "banks", bank, "entities"]).query(&params);
        let e: EntitiesBody = self.send(rb).await?;
        Ok(e.entities)
    }

    /// `GET /v1/banks/{bank}/entities/{id}`
    pub async fn get_entity(&self, bank: &str, id: Uuid) -> Result<EntityDetail> {
        self.send(self.request(Method::GET, &["v1", "banks", bank, "entities", &id.to_string()])).await
    }

    /// `GET /v1/banks/{bank}/graph?limit=`
    pub async fn entity_graph(&self, bank: &str, limit: Option<usize>) -> Result<EntityGraph> {
        let mut rb = self.request(Method::GET, &["v1", "banks", bank, "graph"]);
        if let Some(l) = limit {
            rb = rb.query(&[("limit", l.to_string())]);
        }
        self.send(rb).await
    }

    // ---------------------------------------------------------- documents

    /// `GET /v1/banks/{bank}/documents?limit=&offset=`
    pub async fn list_documents(&self, bank: &str, limit: Option<usize>, offset: Option<usize>) -> Result<Vec<Document>> {
        let mut params: Vec<(&str, String)> = Vec::new();
        if let Some(l) = limit {
            params.push(("limit", l.to_string()));
        }
        if let Some(o) = offset {
            params.push(("offset", o.to_string()));
        }
        let rb = self.request(Method::GET, &["v1", "banks", bank, "documents"]).query(&params);
        let d: DocumentsBody = self.send(rb).await?;
        Ok(d.documents)
    }

    /// `GET /v1/banks/{bank}/documents/{id}`
    pub async fn get_document(&self, bank: &str, id: &str) -> Result<DocumentDetail> {
        self.send(self.request(Method::GET, &["v1", "banks", bank, "documents", id])).await
    }

    /// `POST /v1/banks/{bank}/documents/{id}/reprocess`: run extraction again on a stored document.
    pub async fn reprocess_document(&self, bank: &str, id: &str) -> Result<RetainResponse> {
        self.send(self.request(Method::POST, &["v1", "banks", bank, "documents", id, "reprocess"])).await
    }

    /// `DELETE /v1/banks/{bank}/documents/{id}`
    pub async fn delete_document(&self, bank: &str, id: &str) -> Result<bool> {
        let d: DeletedFlag = self.send(self.request(Method::DELETE, &["v1", "banks", bank, "documents", id])).await?;
        Ok(d.deleted)
    }

    // ------------------------------------------------------ mental models

    /// `GET /v1/banks/{bank}/mental-models`
    pub async fn list_mental_models(&self, bank: &str) -> Result<Vec<MentalModel>> {
        let m: MentalModelsBody = self.send(self.request(Method::GET, &["v1", "banks", bank, "mental-models"])).await?;
        Ok(m.mental_models)
    }

    /// `POST /v1/banks/{bank}/mental-models` (content is generated synchronously).
    pub async fn create_mental_model(&self, bank: &str, req: MentalModelCreate) -> Result<MentalModel> {
        self.send(self.request(Method::POST, &["v1", "banks", bank, "mental-models"]).json(&req)).await
    }

    /// `GET /v1/banks/{bank}/mental-models/{id}`
    pub async fn get_mental_model(&self, bank: &str, id: Uuid) -> Result<MentalModel> {
        self.send(self.request(Method::GET, &["v1", "banks", bank, "mental-models", &id.to_string()])).await
    }

    /// `POST /v1/banks/{bank}/mental-models/{id}/refresh`
    pub async fn refresh_mental_model(&self, bank: &str, id: Uuid) -> Result<MentalModel> {
        let rb = self.request(Method::POST, &["v1", "banks", bank, "mental-models", &id.to_string(), "refresh"]);
        self.send(rb).await
    }

    /// `DELETE /v1/banks/{bank}/mental-models/{id}`
    pub async fn delete_mental_model(&self, bank: &str, id: Uuid) -> Result<bool> {
        let rb = self.request(Method::DELETE, &["v1", "banks", bank, "mental-models", &id.to_string()]);
        let d: DeletedFlag = self.send(rb).await?;
        Ok(d.deleted)
    }

    // -------------------------------------------------------- maintenance

    /// `POST /v1/banks/{bank}/consolidate`
    pub async fn consolidate(&self, bank: &str) -> Result<ConsolidationReport> {
        self.send(self.request(Method::POST, &["v1", "banks", bank, "consolidate"])).await
    }

    /// `POST /v1/background/run` — one worker tick over all banks.
    pub async fn run_background(&self) -> Result<BackgroundReport> {
        self.send(self.request(Method::POST, &["v1", "background", "run"])).await
    }
}

/// Map a non-2xx response to an `engram_types::Error`.
fn error_from_response(status: StatusCode, body: &[u8]) -> Error {
    if let Ok(ErrorBody { error }) = serde_json::from_slice::<ErrorBody>(body) {
        let msg = if error.message.is_empty() { status.to_string() } else { error.message };
        return match error.code.as_str() {
            "not_found" => Error::NotFound(msg),
            "invalid_request" => Error::Invalid(msg),
            "conflict" => Error::Conflict(msg),
            "blocked" => Error::Blocked(msg),
            "unauthorized" => Error::Unauthorized,
            "llm_error" => Error::Llm(msg),
            "embedding_error" => Error::Embedding(msg),
            "rerank_error" => Error::Rerank(msg),
            "storage_error" => Error::Storage(msg),
            "config_error" => Error::Config(msg),
            _ => from_status(status, msg),
        };
    }
    let text = snippet(body);
    let msg = if text.is_empty() { format!("HTTP {status}") } else { format!("HTTP {status}: {text}") };
    from_status(status, msg)
}

fn from_status(status: StatusCode, msg: String) -> Error {
    match status.as_u16() {
        401 | 403 => Error::Unauthorized,
        404 => Error::NotFound(msg),
        400 | 405 | 413 | 415 => Error::Invalid(msg),
        409 => Error::Conflict(msg),
        422 => Error::Blocked(msg),
        _ => Error::Other(msg),
    }
}

fn snippet(body: &[u8]) -> String {
    let s = String::from_utf8_lossy(body);
    let s = s.trim();
    if s.chars().count() > 300 { format!("{}…", s.chars().take(300).collect::<String>()) } else { s.to_string() }
}

/// Percent-encode one URL path segment (RFC 3986 unreserved characters pass through).
fn encode_segment(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b':') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests;
