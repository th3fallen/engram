//! engram memory engine.
//!
//! `Engine` is the single entry point used by the server, CLI and embedders of the library.
//! It is backend-agnostic: it talks to storage and models only through the traits in
//! `engram-types` (`Store`, `Llm`, `Embedder`, `Reranker`).
//!
//! PUBLIC API CONTRACT: the method signatures on `Engine` below are relied on by
//! `engram-server` and `engram-cli`. Implement them; do not change their signatures.

use std::sync::Arc;

use engram_types::*;

mod banks;
mod consolidate;
mod entities;
mod extract;
mod fusion;
mod llm_json;
mod mental_models;
mod prompts;
mod recall;
mod reflect;
mod retain;
mod util;

/// Everything the engine needs.
#[derive(Clone)]
pub struct EngineDeps {
    pub store: Arc<dyn Store>,
    pub llm: Arc<dyn Llm>,
    pub embedder: Arc<dyn Embedder>,
    /// `None` disables cross-encoder reranking.
    pub reranker: Option<Arc<dyn Reranker>>,
}

pub struct Engine {
    pub deps: EngineDeps,
    pub config: Config,
}

impl Engine {
    pub fn new(deps: EngineDeps, config: Config) -> Self {
        Self { deps, config }
    }

    // ------------------------------------------------------------------ banks

    /// Create or update a bank. Missing fields keep current values / defaults.
    pub async fn upsert_bank(&self, id: &str, upsert: BankUpsert) -> Result<Bank> {
        self.upsert_bank_impl(id, upsert).await
    }
    /// Get a bank, creating it with defaults if it does not exist.
    pub async fn ensure_bank(&self, id: &str) -> Result<Bank> {
        self.ensure_bank_impl(id).await
    }
    pub async fn get_bank(&self, id: &str) -> Result<BankWithStats> {
        self.get_bank_impl(id).await
    }
    pub async fn list_banks(&self) -> Result<Vec<Bank>> {
        self.deps.store.list_banks().await
    }
    pub async fn delete_bank(&self, id: &str) -> Result<bool> {
        self.deps.store.delete_bank(id).await
    }

    // ------------------------------------------------- retain / recall / reflect

    /// Extract and store memories. Auto-creates the bank.
    pub async fn retain(&self, bank: &str, req: RetainRequest) -> Result<RetainResponse> {
        self.retain_impl(bank, req).await
    }
    pub async fn retain_batch(&self, bank: &str, req: RetainBatchRequest) -> Result<RetainBatchResponse> {
        self.retain_batch_impl(bank, req).await
    }
    /// Multi-strategy retrieval → RRF → rerank → token budget.
    pub async fn recall(&self, bank: &str, req: RecallRequest) -> Result<RecallResponse> {
        self.recall_impl(bank, req).await
    }
    /// Agentic reasoning over memories, shaped by the bank's disposition and background.
    pub async fn reflect(&self, bank: &str, req: ReflectRequest) -> Result<ReflectResponse> {
        self.reflect_impl(bank, req).await
    }

    // ------------------------------------------------------------ memory CRUD

    pub async fn get_memory(&self, bank: &str, id: Uuid) -> Result<Memory> {
        self.get_memory_impl(bank, id).await
    }
    /// `query`: optional keyword filter (BM25) applied before paging.
    pub async fn list_memories(&self, bank: &str, filter: MemoryFilter, query: Option<String>, page: Page) -> Result<MemoryList> {
        self.list_memories_impl(bank, filter, query, page).await
    }
    /// Re-embeds on text change and records history.
    pub async fn update_memory(&self, bank: &str, id: Uuid, update: MemoryUpdate) -> Result<Memory> {
        self.update_memory_impl(bank, id, update).await
    }
    pub async fn delete_memory(&self, bank: &str, id: Uuid) -> Result<bool> {
        self.delete_memory_impl(bank, id).await
    }
    /// Refuses an empty filter unless `all` is true.
    pub async fn delete_memories(&self, bank: &str, filter: MemoryFilter, all: bool) -> Result<u64> {
        self.delete_memories_impl(bank, filter, all).await
    }
    pub async fn memory_history(&self, bank: &str, id: Uuid) -> Result<Vec<HistoryEvent>> {
        self.memory_history_impl(bank, id).await
    }

    // ------------------------------------------------------ entities / graph

    pub async fn list_entities(&self, bank: &str, query: Option<String>, page: Page) -> Result<Vec<Entity>> {
        self.list_entities_impl(bank, query, page).await
    }
    pub async fn get_entity(&self, bank: &str, id: Uuid) -> Result<EntityDetail> {
        self.get_entity_impl(bank, id).await
    }
    pub async fn entity_graph(&self, bank: &str, limit: usize) -> Result<EntityGraph> {
        self.entity_graph_impl(bank, limit).await
    }

    // ------------------------------------------------------------- documents

    pub async fn list_documents(&self, bank: &str, page: Page) -> Result<Vec<Document>> {
        self.list_documents_impl(bank, page).await
    }
    pub async fn get_document(&self, bank: &str, id: &str) -> Result<DocumentDetail> {
        self.get_document_impl(bank, id).await
    }
    /// Run extraction again on a stored document (e.g. after prompt or model improvements):
    /// its memories are replaced as if it were retained again with the same id, timestamp and scope.
    pub async fn reprocess_document(&self, bank: &str, id: &str) -> Result<RetainResponse> {
        self.reprocess_document_impl(bank, id).await
    }
    pub async fn delete_document(&self, bank: &str, id: &str) -> Result<bool> {
        self.delete_document_impl(bank, id).await
    }

    // --------------------------------------------------------- mental models

    /// Creates the model and generates its content immediately.
    pub async fn create_mental_model(&self, bank: &str, req: MentalModelCreate) -> Result<MentalModel> {
        self.create_mental_model_impl(bank, req).await
    }
    pub async fn list_mental_models(&self, bank: &str) -> Result<Vec<MentalModel>> {
        self.list_mental_models_impl(bank).await
    }
    pub async fn get_mental_model(&self, bank: &str, id: Uuid) -> Result<MentalModel> {
        self.get_mental_model_impl(bank, id).await
    }
    pub async fn refresh_mental_model(&self, bank: &str, id: Uuid) -> Result<MentalModel> {
        self.refresh_mental_model_impl(bank, id).await
    }
    pub async fn delete_mental_model(&self, bank: &str, id: Uuid) -> Result<bool> {
        self.deps.store.delete_mental_model(bank, id).await
    }

    // ------------------------------------------------------------ background

    /// Turn unconsolidated world/experience facts into observations (one bank).
    pub async fn consolidate(&self, bank: &str) -> Result<ConsolidationReport> {
        self.consolidate_impl(bank).await
    }
    /// One worker tick over all banks: consolidation + stale mental-model refresh.
    pub async fn run_background_once(&self) -> Result<BackgroundReport> {
        self.run_background_once_impl().await
    }
    /// Spawn a tokio task running `run_background_once` every `interval`.
    pub fn spawn_worker(self: &Arc<Self>, interval: std::time::Duration) -> tokio::task::JoinHandle<()> {
        if interval.is_zero() {
            return tokio::spawn(async {});
        }
        let engine = Arc::clone(self);
        tokio::spawn(async move {
            use futures::FutureExt;
            let mut ticker = tokio::time::interval_at(tokio::time::Instant::now() + interval, interval);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                ticker.tick().await;
                let tick = std::panic::AssertUnwindSafe(engine.run_background_once()).catch_unwind().await;
                match tick {
                    Ok(Ok(report)) => {
                        let created: usize = report.consolidation.iter().map(|r| r.created).sum();
                        let updated: usize = report.consolidation.iter().map(|r| r.updated).sum();
                        let processed: usize = report.consolidation.iter().map(|r| r.processed).sum();
                        if processed > 0 || !report.refreshed_models.is_empty() {
                            tracing::info!(
                                processed,
                                created,
                                updated,
                                refreshed_models = report.refreshed_models.len(),
                                "background tick"
                            );
                        }
                    }
                    Ok(Err(e)) => tracing::warn!(error = %e, "background tick failed"),
                    Err(_) => tracing::error!("background tick panicked; continuing"),
                }
            }
        })
    }
}
