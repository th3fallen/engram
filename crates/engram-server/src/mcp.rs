//! MCP server (rmcp): tools `retain`, `recall`, `reflect`, `list_memories`, `delete_memory`.
//!
//! Served over streamable HTTP at `/mcp` (optional `bank_id` argument) and `/mcp/{bank}`
//! (bank bound from the path), and over stdio by [`crate::serve_mcp_stdio`].

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::extract::{Path, Request, State};
use axum::response::{IntoResponse, Response};
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig};
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{ServerHandler, tool, tool_handler, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use engram_core::Engine;
use engram_types::*;

use crate::error::ApiError;

// ---------------------------------------------------------------- params

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct RetainParams {
    /// The text to remember (a fact, a conversation excerpt, notes, ...).
    pub content: String,
    /// Where/why this content came from, e.g. "chat with user about deployment".
    #[serde(default)]
    pub context: Option<String>,
    /// When the content was produced (RFC 3339). Anchors relative dates such as "yesterday".
    #[serde(default)]
    pub timestamp: Option<String>,
    /// Stable source id; re-retaining the same id replaces that document's memories.
    #[serde(default)]
    pub document_id: Option<String>,
    /// Tags stored on every derived memory.
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    /// Memory bank (defaults to the server's default bank).
    #[serde(default)]
    pub bank_id: Option<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct RecallParams {
    /// What to search memory for (natural language; time expressions like "last week" work).
    pub query: String,
    /// Maximum number of memories to return.
    #[serde(default)]
    pub top_k: Option<usize>,
    /// Token budget for the returned memory texts.
    #[serde(default)]
    pub max_tokens: Option<usize>,
    /// Restrict to memory kinds: world, experience, observation, opinion.
    #[serde(default)]
    pub kinds: Option<Vec<String>>,
    /// Memory bank (defaults to the server's default bank).
    #[serde(default)]
    pub bank_id: Option<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct ReflectParams {
    /// The question to answer by reasoning over stored memories.
    pub query: String,
    /// Extra situational context for this question (not stored).
    #[serde(default)]
    pub context: Option<String>,
    /// Memory bank (defaults to the server's default bank).
    #[serde(default)]
    pub bank_id: Option<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct ListParams {
    /// Filter by memory kind (comma-separated: world, experience, observation, opinion).
    #[serde(default)]
    pub kind: Option<String>,
    /// Maximum number of memories (default 50, max 1000).
    #[serde(default)]
    pub limit: Option<usize>,
    /// Memory bank (defaults to the server's default bank).
    #[serde(default)]
    pub bank_id: Option<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct DeleteParams {
    /// Id (UUID) of the memory to delete.
    pub id: String,
    /// Memory bank (defaults to the server's default bank).
    #[serde(default)]
    pub bank_id: Option<String>,
}

// ---------------------------------------------------------------- server

/// The MCP tool server. `bound_bank` fixes the bank (and hides the `bank_id` argument).
#[derive(Clone)]
pub struct EngramMcp {
    engine: Arc<Engine>,
    bound_bank: Option<String>,
    default_bank: String,
    tool_router: ToolRouter<Self>,
}

/// Compact recall hit rendering (saves tokens vs. full `Memory` JSON).
#[derive(Debug, Serialize)]
struct CompactHit<'a> {
    id: Uuid,
    kind: MemoryKind,
    date: String,
    text: &'a str,
    score: f32,
}

fn ok_json<T: Serialize>(v: &T) -> CallToolResult {
    match serde_json::to_string(v) {
        Ok(s) => CallToolResult::success(vec![ContentBlock::text(s)]),
        Err(e) => err_text(format!("serialisation failed: {e}")),
    }
}

fn err_text(msg: impl Into<String>) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(msg.into())])
}

fn err(e: Error) -> CallToolResult {
    let body = json!({ "error": { "code": e.code(), "message": e.to_string() } });
    CallToolResult::error(vec![ContentBlock::text(body.to_string())])
}

fn parse_kinds(list: &[String]) -> Result<Vec<MemoryKind>> {
    list.iter()
        .flat_map(|s| s.split(','))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|k| MemoryKind::parse(k).ok_or_else(|| Error::Invalid(format!("unknown memory kind '{k}'"))))
        .collect()
}

impl EngramMcp {
    pub fn new(engine: Arc<Engine>, bound_bank: Option<String>, default_bank: String) -> Self {
        let mut tool_router = Self::tool_router();
        if bound_bank.is_some() {
            // The bank comes from the endpoint: hide the `bank_id` argument.
            for route in tool_router.map.values_mut() {
                let mut schema = (*route.attr.input_schema).clone();
                if let Some(Value::Object(props)) = schema.get_mut("properties") {
                    props.remove("bank_id");
                }
                if let Some(Value::Array(req)) = schema.get_mut("required") {
                    req.retain(|v| v != "bank_id");
                }
                route.attr.input_schema = Arc::new(schema);
            }
        }
        Self { engine, bound_bank, default_bank, tool_router }
    }

    fn bank(&self, arg: &Option<String>) -> Result<String> {
        let bank = match &self.bound_bank {
            Some(b) => b.clone(),
            None => arg
                .as_ref()
                .map(|b| b.trim().to_string())
                .filter(|b| !b.is_empty())
                .unwrap_or_else(|| self.default_bank.clone()),
        };
        if !Bank::valid_id(&bank) {
            return Err(Error::Invalid(format!("invalid bank id '{bank}'")));
        }
        Ok(bank)
    }

    async fn do_retain(&self, p: RetainParams) -> Result<RetainResponse> {
        let bank = self.bank(&p.bank_id)?;
        if p.content.trim().is_empty() {
            return Err(Error::Invalid("`content` must not be empty".into()));
        }
        let timestamp = match p.timestamp.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
            None => None,
            Some(t) => Some(
                chrono::DateTime::parse_from_rfc3339(t)
                    .map_err(|e| Error::Invalid(format!("invalid timestamp '{t}': {e}")))?
                    .with_timezone(&Utc),
            ),
        };
        let req = RetainRequest {
            content: Some(p.content),
            context: p.context,
            timestamp,
            document_id: p.document_id,
            tags: p.tags.unwrap_or_default(),
            ..Default::default()
        };
        crate::retain_send(self.engine.clone(), bank, req).await
    }

    async fn do_recall(&self, p: RecallParams) -> Result<Value> {
        let bank = self.bank(&p.bank_id)?;
        let kinds = match &p.kinds {
            Some(k) if !k.is_empty() => Some(parse_kinds(k)?),
            _ => None,
        };
        let req = RecallRequest { query: p.query, top_k: p.top_k, max_tokens: p.max_tokens, kinds, ..Default::default() };
        let resp = self.engine.recall(&bank, req).await?;
        let results: Vec<CompactHit> = resp
            .results
            .iter()
            .map(|h| CompactHit {
                id: h.memory.id,
                kind: h.memory.kind,
                date: h.memory.effective_time().format("%Y-%m-%d").to_string(),
                text: &h.memory.text,
                score: (h.score * 1000.0).round() / 1000.0,
            })
            .collect();
        let mut out = json!({ "results": results, "total_tokens": resp.total_tokens });
        if let Some(tr) = &resp.time_range {
            out["time_range"] = serde_json::to_value(tr).unwrap_or(Value::Null);
        }
        Ok(out)
    }

    async fn do_reflect(&self, p: ReflectParams) -> Result<ReflectResponse> {
        let bank = self.bank(&p.bank_id)?;
        let req = ReflectRequest { query: p.query, context: p.context, ..Default::default() };
        self.engine.reflect(&bank, req).await
    }

    async fn do_list(&self, p: ListParams) -> Result<MemoryList> {
        let bank = self.bank(&p.bank_id)?;
        let kinds = match p.kind.as_deref().filter(|k| !k.trim().is_empty()) {
            Some(k) => Some(parse_kinds(&[k.to_string()])?),
            None => None,
        };
        let filter = MemoryFilter { kinds, ..Default::default() };
        let limit = p.limit.unwrap_or(50).clamp(1, 1000);
        self.engine.list_memories(&bank, filter, None, Page::new(limit, 0)).await
    }

    async fn do_delete(&self, p: DeleteParams) -> Result<bool> {
        let bank = self.bank(&p.bank_id)?;
        let id = Uuid::parse_str(p.id.trim()).map_err(|_| Error::Invalid(format!("invalid memory id '{}'", p.id)))?;
        self.engine.delete_memory(&bank, id).await
    }
}

#[tool_router]
impl EngramMcp {
    #[tool(
        name = "retain",
        description = "Store information in long-term memory. Facts, events, preferences and entities are extracted from `content` and indexed for later recall. Returns the memories created."
    )]
    async fn retain(&self, Parameters(p): Parameters<RetainParams>) -> CallToolResult {
        match self.do_retain(p).await {
            Ok(r) => ok_json(&r),
            Err(e) => err(e),
        }
    }

    #[tool(
        name = "recall",
        description = "Search long-term memory (semantic + keyword + entity graph + temporal). Returns the most relevant memories as {id, kind, date, text, score}."
    )]
    async fn recall(&self, Parameters(p): Parameters<RecallParams>) -> CallToolResult {
        match self.do_recall(p).await {
            Ok(r) => ok_json(&r),
            Err(e) => err(e),
        }
    }

    #[tool(
        name = "reflect",
        description = "Answer a question by reasoning over everything in memory (agentic search + synthesis). Slower than recall; use for questions that need judgement or aggregation."
    )]
    async fn reflect(&self, Parameters(p): Parameters<ReflectParams>) -> CallToolResult {
        match self.do_reflect(p).await {
            Ok(r) => ok_json(&r),
            Err(e) => err(e),
        }
    }

    #[tool(name = "list_memories", description = "List stored memories, newest first, optionally filtered by kind.")]
    async fn list_memories(&self, Parameters(p): Parameters<ListParams>) -> CallToolResult {
        match self.do_list(p).await {
            Ok(r) => ok_json(&r),
            Err(e) => err(e),
        }
    }

    #[tool(name = "delete_memory", description = "Delete one memory by id.")]
    async fn delete_memory(&self, Parameters(p): Parameters<DeleteParams>) -> CallToolResult {
        match self.do_delete(p).await {
            Ok(deleted) => ok_json(&json!({ "deleted": deleted })),
            Err(e) => err(e),
        }
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for EngramMcp {
    fn get_info(&self) -> ServerConfig {
        let bank = self.bound_bank.as_deref().unwrap_or(&self.default_bank);
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("engram", env!("CARGO_PKG_VERSION")))
            .with_instructions(format!(
                "engram long-term memory (bank '{bank}'). Use `recall` before answering questions that may depend on \
                 past conversations or user facts; use `retain` to store new durable information (preferences, \
                 decisions, facts about people/projects); use `reflect` for questions needing reasoning over many memories."
            ))
    }
}

// ------------------------------------------------------------ HTTP hub

type HttpService = StreamableHttpService<EngramMcp, LocalSessionManager>;

/// Streamable-HTTP MCP services: one for `/mcp` and one per bank for `/mcp/{bank}`
/// (created lazily, each with its own session manager).
pub struct McpHub {
    engine: Arc<Engine>,
    default_bank: String,
    http_config: StreamableHttpServerConfig,
    root: HttpService,
    banks: Mutex<HashMap<String, HttpService>>,
}

impl McpHub {
    pub fn new(engine: Arc<Engine>, config: &Config, ct: CancellationToken) -> Self {
        let mut http_config = StreamableHttpServerConfig::default().with_cancellation_token(ct);
        if !is_loopback(&config.server.host) {
            // Exposed on a non-loopback interface: accept any Host header (protect with an API key).
            http_config = http_config.disable_allowed_hosts();
        }
        let default_bank = config.server.default_bank.clone();
        let root = Self::make_service(&engine, None, &default_bank, &http_config);
        Self { engine, default_bank, http_config, root, banks: Mutex::new(HashMap::new()) }
    }

    fn make_service(
        engine: &Arc<Engine>,
        bank: Option<String>,
        default_bank: &str,
        cfg: &StreamableHttpServerConfig,
    ) -> HttpService {
        let engine = engine.clone();
        let default_bank = default_bank.to_string();
        StreamableHttpService::new(
            move || Ok(EngramMcp::new(engine.clone(), bank.clone(), default_bank.clone())),
            Arc::new(LocalSessionManager::default()),
            cfg.clone(),
        )
    }

    fn bank_service(&self, bank: &str) -> HttpService {
        let mut map = self.banks.lock().unwrap_or_else(|p| p.into_inner());
        map.entry(bank.to_string())
            .or_insert_with(|| Self::make_service(&self.engine, Some(bank.to_string()), &self.default_bank, &self.http_config))
            .clone()
    }
}

fn is_loopback(host: &str) -> bool {
    let h = host.trim().trim_start_matches('[').trim_end_matches(']');
    h.eq_ignore_ascii_case("localhost") || h.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

pub async fn handle_root(State(hub): State<Arc<McpHub>>, req: Request) -> Response {
    hub.root.handle(req).await.map(Body::new)
}

pub async fn handle_bank(State(hub): State<Arc<McpHub>>, Path(bank): Path<String>, req: Request) -> Response {
    if !Bank::valid_id(&bank) {
        return ApiError::invalid(format!("invalid bank id '{bank}'")).into_response();
    }
    let svc = hub.bank_service(&bank);
    svc.handle(req).await.map(Body::new)
}
