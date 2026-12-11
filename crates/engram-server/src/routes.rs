//! Native REST API (`/v1/...`, `/health`). See docs/API.md.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde::Deserialize;
use serde_json::{Value, json};

use engram_types::*;

use crate::AppState;
use crate::error::{ApiError, ApiJson, ApiPath, ApiQuery, ApiResult, parse_uuid};

// ---------------------------------------------------------------- service

pub async fn health() -> Json<Value> {
    Json(json!({ "status": "ok", "version": env!("CARGO_PKG_VERSION") }))
}

pub async fn get_config(State(s): State<AppState>) -> Json<Config> {
    Json(s.config.redacted())
}

// ------------------------------------------------------------------ banks

pub async fn list_banks(State(s): State<AppState>) -> ApiResult<Json<Value>> {
    let banks = s.engine.list_banks().await?;
    Ok(Json(json!({ "banks": banks })))
}

fn check_bank_id(id: &str) -> ApiResult<()> {
    if Bank::valid_id(id) {
        Ok(())
    } else {
        Err(ApiError::invalid(format!("invalid bank id '{id}' (expected [A-Za-z0-9_.:-]{{1,128}})")))
    }
}

pub async fn create_bank(State(s): State<AppState>, ApiJson(body): ApiJson<BankUpsert>) -> ApiResult<impl IntoResponse> {
    let id = body.id.clone().filter(|i| !i.trim().is_empty()).ok_or_else(|| ApiError::invalid("`id` is required"))?;
    check_bank_id(&id)?;
    let bank = s.engine.upsert_bank(&id, body).await?;
    Ok((StatusCode::CREATED, Json(bank)))
}

pub async fn get_bank(State(s): State<AppState>, ApiPath(bank): ApiPath<String>) -> ApiResult<Json<BankWithStats>> {
    Ok(Json(s.engine.get_bank(&bank).await?))
}

pub async fn put_bank(
    State(s): State<AppState>,
    ApiPath(bank): ApiPath<String>,
    ApiJson(body): ApiJson<BankUpsert>,
) -> ApiResult<Json<Bank>> {
    check_bank_id(&bank)?;
    Ok(Json(s.engine.upsert_bank(&bank, body).await?))
}

pub async fn patch_bank(
    State(s): State<AppState>,
    ApiPath(bank): ApiPath<String>,
    ApiJson(body): ApiJson<BankUpsert>,
) -> ApiResult<Json<Bank>> {
    if s.engine.deps.store.get_bank(&bank).await?.is_none() {
        return Err(ApiError::not_found(format!("bank '{bank}' not found")));
    }
    Ok(Json(s.engine.upsert_bank(&bank, body).await?))
}

pub async fn delete_bank(State(s): State<AppState>, ApiPath(bank): ApiPath<String>) -> ApiResult<Json<Value>> {
    if !s.engine.delete_bank(&bank).await? {
        return Err(ApiError::not_found(format!("bank '{bank}' not found")));
    }
    Ok(Json(json!({ "deleted": true })))
}

// ---------------------------------------------- retain / recall / reflect

pub async fn retain(
    State(s): State<AppState>,
    ApiPath(bank): ApiPath<String>,
    ApiJson(body): ApiJson<RetainRequest>,
) -> ApiResult<Json<RetainResponse>> {
    check_bank_id(&bank)?;
    Ok(Json(crate::retain_send(s.engine.clone(), bank, body).await?))
}

pub async fn retain_batch(
    State(s): State<AppState>,
    ApiPath(bank): ApiPath<String>,
    ApiJson(body): ApiJson<RetainBatchRequest>,
) -> ApiResult<Json<RetainBatchResponse>> {
    check_bank_id(&bank)?;
    Ok(Json(crate::retain_batch_send(s.engine.clone(), bank, body).await?))
}

pub async fn recall(
    State(s): State<AppState>,
    ApiPath(bank): ApiPath<String>,
    ApiJson(body): ApiJson<RecallRequest>,
) -> ApiResult<Json<RecallResponse>> {
    Ok(Json(s.engine.recall(&bank, body).await?))
}

pub async fn reflect(
    State(s): State<AppState>,
    ApiPath(bank): ApiPath<String>,
    ApiJson(body): ApiJson<ReflectRequest>,
) -> ApiResult<Json<ReflectResponse>> {
    Ok(Json(s.engine.reflect(&bank, body).await?))
}

// ---------------------------------------------------------------- memories

/// Query parameters shared by list / bulk delete.
#[derive(Debug, Default, Deserialize)]
pub struct MemoryQuery {
    pub kind: Option<String>,
    pub user_id: Option<String>,
    pub agent_id: Option<String>,
    pub run_id: Option<String>,
    pub document_id: Option<String>,
    pub tag: Option<String>,
    /// Alias of `tag`.
    pub tags: Option<String>,
    pub q: Option<String>,
    pub limit: Option<String>,
    pub offset: Option<String>,
    pub all: Option<String>,
}

fn comma_list(s: &Option<String>) -> Option<Vec<String>> {
    let v: Vec<String> = s
        .as_deref()?
        .split(',')
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect();
    (!v.is_empty()).then_some(v)
}

fn non_empty(s: &Option<String>) -> Option<String> {
    s.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

pub fn parse_kinds(s: &Option<String>) -> ApiResult<Option<Vec<MemoryKind>>> {
    match comma_list(s) {
        None => Ok(None),
        Some(list) => list
            .iter()
            .map(|k| {
                MemoryKind::parse(k).ok_or_else(|| {
                    ApiError::invalid(format!("unknown memory kind '{k}' (world, experience, observation, opinion)"))
                })
            })
            .collect::<ApiResult<Vec<_>>>()
            .map(Some),
    }
}

pub fn parse_usize(s: &Option<String>, name: &str) -> ApiResult<Option<usize>> {
    match non_empty(s) {
        None => Ok(None),
        Some(v) => v
            .parse::<usize>()
            .map(Some)
            .map_err(|_| ApiError::invalid(format!("`{name}` must be a non-negative integer, got '{v}'"))),
    }
}

fn parse_bool(s: &Option<String>, name: &str) -> ApiResult<bool> {
    match non_empty(s).map(|v| v.to_ascii_lowercase()) {
        None => Ok(false),
        Some(v) => match v.as_str() {
            "true" | "1" | "yes" => Ok(true),
            "false" | "0" | "no" => Ok(false),
            _ => Err(ApiError::invalid(format!("`{name}` must be true or false, got '{v}'"))),
        },
    }
}

impl MemoryQuery {
    fn filter(&self) -> ApiResult<MemoryFilter> {
        let mut tags = comma_list(&self.tag).unwrap_or_default();
        tags.extend(comma_list(&self.tags).unwrap_or_default());
        Ok(MemoryFilter {
            kinds: parse_kinds(&self.kind)?,
            user_id: non_empty(&self.user_id),
            agent_id: non_empty(&self.agent_id),
            run_id: non_empty(&self.run_id),
            document_id: non_empty(&self.document_id),
            tags: (!tags.is_empty()).then_some(tags),
            ..Default::default()
        })
    }
}

pub async fn list_memories(
    State(s): State<AppState>,
    ApiPath(bank): ApiPath<String>,
    ApiQuery(q): ApiQuery<MemoryQuery>,
) -> ApiResult<Json<MemoryList>> {
    let filter = q.filter()?;
    let limit = parse_usize(&q.limit, "limit")?.unwrap_or(50).clamp(1, 1000);
    let offset = parse_usize(&q.offset, "offset")?.unwrap_or(0);
    Ok(Json(s.engine.list_memories(&bank, filter, non_empty(&q.q), Page::new(limit, offset)).await?))
}

pub async fn delete_memories(
    State(s): State<AppState>,
    ApiPath(bank): ApiPath<String>,
    ApiQuery(q): ApiQuery<MemoryQuery>,
) -> ApiResult<Json<Value>> {
    let filter = q.filter()?;
    let all = parse_bool(&q.all, "all")?;
    if filter.is_empty() && !all {
        return Err(ApiError::invalid(
            "refusing to delete every memory: give at least one filter (kind, user_id, agent_id, run_id, document_id, tag) or `all=true`",
        ));
    }
    let n = s.engine.delete_memories(&bank, filter, all).await?;
    Ok(Json(json!({ "deleted": n })))
}

pub async fn get_memory(
    State(s): State<AppState>,
    ApiPath((bank, id)): ApiPath<(String, String)>,
) -> ApiResult<Json<Memory>> {
    let id = parse_uuid(&id, "memory")?;
    Ok(Json(s.engine.get_memory(&bank, id).await?))
}

pub async fn patch_memory(
    State(s): State<AppState>,
    ApiPath((bank, id)): ApiPath<(String, String)>,
    ApiJson(body): ApiJson<MemoryUpdate>,
) -> ApiResult<Json<Memory>> {
    let id = parse_uuid(&id, "memory")?;
    Ok(Json(s.engine.update_memory(&bank, id, body).await?))
}

pub async fn delete_memory(
    State(s): State<AppState>,
    ApiPath((bank, id)): ApiPath<(String, String)>,
) -> ApiResult<Json<Value>> {
    let id = parse_uuid(&id, "memory")?;
    if !s.engine.delete_memory(&bank, id).await? {
        return Err(ApiError::not_found(format!("memory {id} not found in bank '{bank}'")));
    }
    Ok(Json(json!({ "deleted": true })))
}

pub async fn memory_history(
    State(s): State<AppState>,
    ApiPath((bank, id)): ApiPath<(String, String)>,
) -> ApiResult<Json<Value>> {
    let id = parse_uuid(&id, "memory")?;
    let history = s.engine.memory_history(&bank, id).await?;
    Ok(Json(json!({ "history": history })))
}

// ------------------------------------------------------- entities / graph

#[derive(Debug, Default, Deserialize)]
pub struct PageQuery {
    pub q: Option<String>,
    pub limit: Option<String>,
    pub offset: Option<String>,
}

impl PageQuery {
    fn page(&self, default_limit: usize) -> ApiResult<Page> {
        let limit = parse_usize(&self.limit, "limit")?.unwrap_or(default_limit).clamp(1, 1000);
        let offset = parse_usize(&self.offset, "offset")?.unwrap_or(0);
        Ok(Page::new(limit, offset))
    }
}

pub async fn list_entities(
    State(s): State<AppState>,
    ApiPath(bank): ApiPath<String>,
    ApiQuery(q): ApiQuery<PageQuery>,
) -> ApiResult<Json<Value>> {
    let page = q.page(100)?;
    let entities = s.engine.list_entities(&bank, non_empty(&q.q), page).await?;
    Ok(Json(json!({ "entities": entities })))
}

pub async fn get_entity(
    State(s): State<AppState>,
    ApiPath((bank, id)): ApiPath<(String, String)>,
) -> ApiResult<Json<EntityDetail>> {
    let id = parse_uuid(&id, "entity")?;
    Ok(Json(s.engine.get_entity(&bank, id).await?))
}

pub async fn graph(
    State(s): State<AppState>,
    ApiPath(bank): ApiPath<String>,
    ApiQuery(q): ApiQuery<PageQuery>,
) -> ApiResult<Json<EntityGraph>> {
    let limit = parse_usize(&q.limit, "limit")?.unwrap_or(100).clamp(1, 5000);
    Ok(Json(s.engine.entity_graph(&bank, limit).await?))
}

// --------------------------------------------------------------- documents

pub async fn list_documents(
    State(s): State<AppState>,
    ApiPath(bank): ApiPath<String>,
    ApiQuery(q): ApiQuery<PageQuery>,
) -> ApiResult<Json<Value>> {
    let page = q.page(100)?;
    let documents = s.engine.list_documents(&bank, page).await?;
    Ok(Json(json!({ "documents": documents })))
}

pub async fn get_document(
    State(s): State<AppState>,
    ApiPath((bank, id)): ApiPath<(String, String)>,
) -> ApiResult<Json<DocumentDetail>> {
    Ok(Json(s.engine.get_document(&bank, &id).await?))
}

pub async fn reprocess_document(
    State(s): State<AppState>,
    ApiPath((bank, id)): ApiPath<(String, String)>,
) -> ApiResult<Json<RetainResponse>> {
    Ok(Json(s.engine.reprocess_document(&bank, &id).await?))
}

pub async fn delete_document(
    State(s): State<AppState>,
    ApiPath((bank, id)): ApiPath<(String, String)>,
) -> ApiResult<Json<Value>> {
    if !s.engine.delete_document(&bank, &id).await? {
        return Err(ApiError::not_found(format!("document '{id}' not found in bank '{bank}'")));
    }
    Ok(Json(json!({ "deleted": true })))
}

// ----------------------------------------------------------- mental models

pub async fn list_mental_models(State(s): State<AppState>, ApiPath(bank): ApiPath<String>) -> ApiResult<Json<Value>> {
    let models = s.engine.list_mental_models(&bank).await?;
    Ok(Json(json!({ "mental_models": models })))
}

pub async fn create_mental_model(
    State(s): State<AppState>,
    ApiPath(bank): ApiPath<String>,
    ApiJson(body): ApiJson<MentalModelCreate>,
) -> ApiResult<impl IntoResponse> {
    if body.name.trim().is_empty() || body.question.trim().is_empty() {
        return Err(ApiError::invalid("`name` and `question` are required"));
    }
    let model = s.engine.create_mental_model(&bank, body).await?;
    Ok((StatusCode::CREATED, Json(model)))
}

pub async fn get_mental_model(
    State(s): State<AppState>,
    ApiPath((bank, id)): ApiPath<(String, String)>,
) -> ApiResult<Json<MentalModel>> {
    let id = parse_uuid(&id, "mental model")?;
    Ok(Json(s.engine.get_mental_model(&bank, id).await?))
}

pub async fn refresh_mental_model(
    State(s): State<AppState>,
    ApiPath((bank, id)): ApiPath<(String, String)>,
) -> ApiResult<Json<MentalModel>> {
    let id = parse_uuid(&id, "mental model")?;
    Ok(Json(s.engine.refresh_mental_model(&bank, id).await?))
}

pub async fn delete_mental_model(
    State(s): State<AppState>,
    ApiPath((bank, id)): ApiPath<(String, String)>,
) -> ApiResult<Json<Value>> {
    let id = parse_uuid(&id, "mental model")?;
    if !s.engine.delete_mental_model(&bank, id).await? {
        return Err(ApiError::not_found(format!("mental model {id} not found in bank '{bank}'")));
    }
    Ok(Json(json!({ "deleted": true })))
}

// ------------------------------------------------------------- maintenance

pub async fn consolidate(
    State(s): State<AppState>,
    ApiPath(bank): ApiPath<String>,
) -> ApiResult<Json<ConsolidationReport>> {
    if s.engine.deps.store.get_bank(&bank).await?.is_none() {
        return Err(ApiError::not_found(format!("bank '{bank}' not found")));
    }
    Ok(Json(s.engine.consolidate(&bank).await?))
}

pub async fn background_run(State(s): State<AppState>) -> ApiResult<Json<BackgroundReport>> {
    Ok(Json(s.engine.run_background_once().await?))
}

pub async fn not_found() -> ApiError {
    ApiError::not_found("no such route")
}
