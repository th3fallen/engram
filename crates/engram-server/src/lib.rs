//! engram HTTP server: REST API (docs/API.md), mem0-compatible routes, MCP, web UI,
//! background worker.
//!
//! PUBLIC API CONTRACT (used by engram-cli): keep these signatures.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{HeaderMap, Method, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get, post};
use md5::{Digest, Md5};
use tokio_util::sync::CancellationToken;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

use engram_core::{Engine, EngineDeps};
use engram_types::{Bank, Config, Error, Result};

mod error;
mod mcp;
mod mem0;
mod openapi;
mod routes;

pub use error::ApiError;
pub use mcp::EngramMcp;

/// Maximum accepted request body (JSON) size.
pub const MAX_BODY_BYTES: usize = 10 * 1024 * 1024;

/// Shared state of the HTTP server.
#[derive(Clone)]
pub struct AppState {
    pub engine: Arc<Engine>,
    pub config: Arc<Config>,
}

/// Build a fully wired engine from config: the store from `[storage]` (SQLite at
/// `config.db_path()` by default, or PostgreSQL), LLM/embedder/reranker from engram-providers
/// (local models cached in `config.models_dir()`).
pub async fn build_engine(config: &Config) -> Result<Arc<Engine>> {
    std::fs::create_dir_all(&config.data_dir)
        .map_err(|e| Error::Config(format!("cannot create data dir {}: {e}", config.data_dir.display())))?;
    let store = engram_store::open_store(&config.storage, &config.db_path()).await?;
    let config = config.clone();
    tokio::task::spawn_blocking(move || -> Result<Arc<Engine>> {
        let models_dir = config.models_dir();
        let llm = engram_providers::build_llm(&config.llm)?;
        let embedder = engram_providers::build_embedder(&config.embedding, &models_dir)?;
        let reranker = engram_providers::build_reranker(&config.reranker, &models_dir, Some(llm.clone()))?;
        let deps = EngineDeps { store, llm, embedder, reranker };
        Ok(Arc::new(Engine::new(deps, config)))
    })
    .await
    .map_err(|e| Error::Other(format!("engine construction panicked: {e}")))?
}

/// The full HTTP application (REST + mem0 + MCP + UI) with auth, CORS, body limit and request
/// tracing. MCP sessions live until the process exits; use [`serve`] for graceful shutdown.
pub fn router(state: AppState) -> Router {
    build_router(state, CancellationToken::new())
}

fn build_router(state: AppState, ct: CancellationToken) -> Router {
    use routes as r;

    let api = Router::new()
        .route("/health", get(r::health))
        .route("/openapi.json", get(openapi::openapi))
        .route("/v1/config", get(r::get_config))
        .route("/v1/banks", get(r::list_banks).post(r::create_bank))
        .route("/v1/banks/{bank}", get(r::get_bank).put(r::put_bank).patch(r::patch_bank).delete(r::delete_bank))
        .route("/v1/banks/{bank}/retain", post(r::retain))
        .route("/v1/banks/{bank}/retain/batch", post(r::retain_batch))
        .route("/v1/banks/{bank}/recall", post(r::recall))
        .route("/v1/banks/{bank}/reflect", post(r::reflect))
        .route("/v1/banks/{bank}/memories", get(r::list_memories).delete(r::delete_memories))
        .route(
            "/v1/banks/{bank}/memories/{id}",
            get(r::get_memory).patch(r::patch_memory).delete(r::delete_memory),
        )
        .route("/v1/banks/{bank}/memories/{id}/history", get(r::memory_history))
        .route("/v1/banks/{bank}/entities", get(r::list_entities))
        .route("/v1/banks/{bank}/entities/{id}", get(r::get_entity))
        .route("/v1/banks/{bank}/graph", get(r::graph))
        .route("/v1/banks/{bank}/documents", get(r::list_documents))
        .route("/v1/banks/{bank}/documents/{id}", get(r::get_document).delete(r::delete_document))
        .route("/v1/banks/{bank}/documents/{id}/reprocess", post(r::reprocess_document))
        .route("/v1/banks/{bank}/mental-models", get(r::list_mental_models).post(r::create_mental_model))
        .route(
            "/v1/banks/{bank}/mental-models/{id}",
            get(r::get_mental_model).delete(r::delete_mental_model),
        )
        .route("/v1/banks/{bank}/mental-models/{id}/refresh", post(r::refresh_mental_model))
        .route("/v1/banks/{bank}/consolidate", post(r::consolidate))
        .route("/v1/background/run", post(r::background_run))
        // mem0-compatible API
        .route("/memories", post(mem0::add).get(mem0::get_all).delete(mem0::delete_all))
        .route("/memories/{id}", get(mem0::get_one).put(mem0::update).delete(mem0::delete_one))
        .route("/memories/{id}/history", get(mem0::history))
        .route("/search", post(mem0::search))
        .route("/reset", post(mem0::reset))
        .with_state(state.clone());

    let hub = Arc::new(mcp::McpHub::new(state.engine.clone(), &state.config, ct));
    let mcp_routes = Router::new()
        .route("/mcp", any(mcp::handle_root))
        .route("/mcp/{bank}", any(mcp::handle_bank))
        .with_state(hub);

    let mut app = api.merge(mcp_routes);
    if state.config.server.ui {
        app = app
            .route("/", get(ui_index))
            .route("/ui/app.js", get(ui_js))
            .route("/ui/styles.css", get(ui_css));
    }

    let api_key = state.config.server.api_key.clone().filter(|k| !k.is_empty()).map(Arc::new);
    app.fallback(r::not_found)
        .layer(middleware::from_fn_with_state(api_key, auth))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
}

// ---------------------------------------------------------------------- UI

const UI_INDEX: &str = include_str!("../ui/index.html");
const UI_JS: &str = include_str!("../ui/app.js");
const UI_CSS: &str = include_str!("../ui/styles.css");

/// UI asset: the embedded copy, or — when `ENGRAM_UI_DIR` points at a directory (UI development)
/// — the file read from disk on every request, so edits show up on reload without a rebuild.
async fn ui_asset(name: &str, embedded: &'static str, content_type: &'static str) -> Response {
    let body = match std::env::var_os("ENGRAM_UI_DIR") {
        Some(dir) => match tokio::fs::read_to_string(std::path::Path::new(&dir).join(name)).await {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!(error = %e, file = name, "ENGRAM_UI_DIR: could not read UI file; serving embedded copy");
                embedded.to_string()
            }
        },
        None => embedded.to_string(),
    };
    ([(header::CONTENT_TYPE, content_type), (header::CACHE_CONTROL, "no-cache")], body).into_response()
}

async fn ui_index() -> Response {
    ui_asset("index.html", UI_INDEX, "text/html; charset=utf-8").await
}

async fn ui_js() -> Response {
    ui_asset("app.js", UI_JS, "text/javascript; charset=utf-8").await
}

async fn ui_css() -> Response {
    ui_asset("styles.css", UI_CSS, "text/css; charset=utf-8").await
}

// -------------------------------------------------------------------- auth

fn is_public(method: &Method, path: &str) -> bool {
    (method == Method::GET || method == Method::HEAD) && (path == "/health" || path == "/" || path.starts_with("/ui/"))
}

fn presented_key(headers: &HeaderMap) -> Option<&str> {
    if let Some(v) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) {
        let v = v.trim();
        if v.len() > 7 && v[..7].eq_ignore_ascii_case("bearer ") {
            return Some(v[7..].trim());
        }
    }
    headers.get("x-api-key").and_then(|v| v.to_str().ok()).map(str::trim)
}

/// Constant-time comparison (compares fixed-size digests so neither content nor length leaks).
fn keys_match(given: &str, expected: &str) -> bool {
    let a = Md5::new_with_prefix(b"engram-key:").chain_update(given.as_bytes()).finalize();
    let b = Md5::new_with_prefix(b"engram-key:").chain_update(expected.as_bytes()).finalize();
    let diff = a.iter().zip(b.iter()).fold(0u8, |acc, (x, y)| acc | (x ^ y));
    diff == 0 && given.len() == expected.len()
}

async fn auth(State(key): State<Option<Arc<String>>>, req: Request, next: Next) -> Response {
    let Some(key) = key else {
        return next.run(req).await;
    };
    if req.method() == Method::OPTIONS || is_public(req.method(), req.uri().path()) {
        return next.run(req).await;
    }
    match presented_key(req.headers()) {
        Some(given) if keys_match(given, &key) => next.run(req).await,
        _ => ApiError::unauthorized().into_response(),
    }
}

// ------------------------------------------------------------------- serve

/// Bind `config.server.host:port`, spawn the background worker
/// (`config.server.worker_interval_secs`), serve REST + mem0 routes + MCP + UI until Ctrl-C
/// (graceful shutdown).
pub async fn serve(engine: Arc<Engine>, config: Config) -> Result<()> {
    let addr = format!("{}:{}", config.server.host, config.server.port);
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .map_err(|e| Error::Other(format!("cannot bind {addr}: {e}")))?;
    let local = listener.local_addr()?;
    let host = if local.ip().is_unspecified() { "127.0.0.1".to_string() } else { local.ip().to_string() };
    let host = if local.is_ipv6() && !local.ip().is_unspecified() { format!("[{host}]") } else { host };
    let base = format!("http://{host}:{}", local.port());
    tracing::info!("engram {} listening on {base}", env!("CARGO_PKG_VERSION"));
    if config.server.ui {
        tracing::info!("web UI: {base}/");
    }
    tracing::info!("MCP (streamable HTTP): {base}/mcp  and  {base}/mcp/<bank>");
    if config.server.api_key.as_deref().is_some_and(|k| !k.is_empty()) {
        tracing::info!("API key required (Authorization: Bearer / X-API-Key)");
    }

    let worker = (config.server.worker_interval_secs > 0)
        .then(|| engine.spawn_worker(Duration::from_secs(config.server.worker_interval_secs)));

    let ct = CancellationToken::new();
    let state = AppState { engine, config: Arc::new(config) };
    let app = build_router(state, ct.clone());

    let signal_ct = ct.clone();
    let server = axum::serve(listener, app).with_graceful_shutdown(async move {
        shutdown_signal().await;
        tracing::info!("shutting down");
        signal_ct.cancel();
    });
    let result = tokio::select! {
        r = server => r.map_err(|e| Error::Other(format!("server error: {e}"))),
        _ = async {
            ct.cancelled().await;
            tokio::time::sleep(Duration::from_secs(10)).await;
        } => {
            tracing::warn!("graceful shutdown timed out; closing remaining connections");
            Ok(())
        }
    };
    if let Some(w) = worker {
        w.abort();
    }
    result
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {},
        _ = term => {},
    }
}

/// Serve MCP over stdio (for Claude Code / Cursor etc.), tools bound to `bank`.
/// Must not write anything but protocol frames to stdout (log to stderr).
pub async fn serve_mcp_stdio(engine: Arc<Engine>, bank: String) -> Result<()> {
    use rmcp::ServiceExt;
    if !Bank::valid_id(&bank) {
        return Err(Error::Invalid(format!("invalid bank id '{bank}'")));
    }
    let default_bank = engine.config.server.default_bank.clone();
    let server = EngramMcp::new(engine, Some(bank), default_bank);
    let running = server
        .serve(rmcp::transport::stdio())
        .await
        .map_err(|e| Error::Other(format!("MCP stdio initialisation failed: {e}")))?;
    running.waiting().await.map_err(|e| Error::Other(format!("MCP stdio service failed: {e}")))?;
    Ok(())
}

// ------------------------------------------------------------ retain helpers

/// Owned-argument wrappers around `Engine::retain` / `retain_batch` used by the HTTP and MCP
/// handlers. (Engine futures are `Send`; engram-core has a compile-time test for it.)
pub(crate) async fn retain_send(
    engine: Arc<Engine>,
    bank: String,
    req: engram_types::RetainRequest,
) -> Result<engram_types::RetainResponse> {
    engine.retain(&bank, req).await
}

pub(crate) async fn retain_batch_send(
    engine: Arc<Engine>,
    bank: String,
    req: engram_types::RetainBatchRequest,
) -> Result<engram_types::RetainBatchResponse> {
    engine.retain_batch(&bank, req).await
}
