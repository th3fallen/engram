//! Local (embedded engine) vs. remote (HTTP) execution behind one interface, so every CLI command
//! is written once.

use std::sync::Arc;

use engram_client::{EngramClient, MemoryQuery};
use engram_core::Engine;
use engram_types::*;

pub enum Backend {
    /// Embedded engine over the local data dir.
    Local(Arc<Engine>),
    /// A running `engram serve` reached over HTTP.
    Remote(EngramClient),
}

/// Server-side default page size for memory listings.
const DEFAULT_MEMORY_LIMIT: usize = 50;
const DEFAULT_PAGE_LIMIT: usize = 100;

fn page(limit: Option<usize>, offset: Option<usize>, default_limit: usize) -> Page {
    Page::new(limit.unwrap_or(default_limit).clamp(1, 1000), offset.unwrap_or(0))
}

impl Backend {
    // -------------------------------------------------------------- banks

    pub async fn list_banks(&self) -> Result<Vec<Bank>> {
        match self {
            Backend::Local(e) => e.list_banks().await,
            Backend::Remote(c) => c.list_banks().await,
        }
    }

    pub async fn create_bank(&self, id: &str, upsert: BankUpsert) -> Result<Bank> {
        match self {
            Backend::Local(e) => e.upsert_bank(id, upsert).await,
            Backend::Remote(c) => c.create_bank(id, upsert).await,
        }
    }

    pub async fn get_bank(&self, id: &str) -> Result<BankWithStats> {
        match self {
            Backend::Local(e) => e.get_bank(id).await,
            Backend::Remote(c) => c.get_bank(id).await,
        }
    }

    /// Update an existing bank (NotFound if missing).
    pub async fn update_bank(&self, id: &str, upsert: BankUpsert) -> Result<Bank> {
        match self {
            Backend::Local(e) => {
                e.get_bank(id).await?;
                e.upsert_bank(id, upsert).await
            }
            Backend::Remote(c) => c.update_bank(id, upsert).await,
        }
    }

    pub async fn delete_bank(&self, id: &str) -> Result<()> {
        match self {
            Backend::Local(e) => {
                if !e.delete_bank(id).await? {
                    return Err(Error::NotFound(format!("bank '{id}' not found")));
                }
                Ok(())
            }
            Backend::Remote(c) => c.delete_bank(id).await.map(|_| ()),
        }
    }

    // ------------------------------------------ retain / recall / reflect

    pub async fn retain(&self, bank: &str, req: RetainRequest) -> Result<RetainResponse> {
        match self {
            Backend::Local(e) => e.retain(bank, req).await,
            Backend::Remote(c) => c.retain(bank, req).await,
        }
    }

    pub async fn recall(&self, bank: &str, req: RecallRequest) -> Result<RecallResponse> {
        match self {
            Backend::Local(e) => e.recall(bank, req).await,
            Backend::Remote(c) => c.recall(bank, req).await,
        }
    }

    pub async fn reflect(&self, bank: &str, req: ReflectRequest) -> Result<ReflectResponse> {
        match self {
            Backend::Local(e) => e.reflect(bank, req).await,
            Backend::Remote(c) => c.reflect(bank, req).await,
        }
    }

    // ----------------------------------------------------------- memories

    pub async fn list_memories(&self, bank: &str, q: &MemoryQuery) -> Result<MemoryList> {
        match self {
            Backend::Local(e) => {
                let query = q.q.clone().filter(|s| !s.trim().is_empty());
                e.list_memories(bank, q.filter(), query, page(q.limit, q.offset, DEFAULT_MEMORY_LIMIT)).await
            }
            Backend::Remote(c) => c.list_memories(bank, q).await,
        }
    }

    pub async fn get_memory(&self, bank: &str, id: Uuid) -> Result<Memory> {
        match self {
            Backend::Local(e) => e.get_memory(bank, id).await,
            Backend::Remote(c) => c.get_memory(bank, id).await,
        }
    }

    pub async fn update_memory(&self, bank: &str, id: Uuid, update: MemoryUpdate) -> Result<Memory> {
        match self {
            Backend::Local(e) => e.update_memory(bank, id, update).await,
            Backend::Remote(c) => c.update_memory(bank, id, update).await,
        }
    }

    pub async fn delete_memory(&self, bank: &str, id: Uuid) -> Result<()> {
        match self {
            Backend::Local(e) => {
                if !e.delete_memory(bank, id).await? {
                    return Err(Error::NotFound(format!("memory {id} not found in bank '{bank}'")));
                }
                Ok(())
            }
            Backend::Remote(c) => c.delete_memory(bank, id).await.map(|_| ()),
        }
    }

    pub async fn delete_memories(&self, bank: &str, q: &MemoryQuery, all: bool) -> Result<u64> {
        match self {
            Backend::Local(e) => e.delete_memories(bank, q.filter(), all).await,
            Backend::Remote(c) => c.delete_memories(bank, q, all).await,
        }
    }

    pub async fn memory_history(&self, bank: &str, id: Uuid) -> Result<Vec<HistoryEvent>> {
        match self {
            Backend::Local(e) => e.memory_history(bank, id).await,
            Backend::Remote(c) => c.memory_history(bank, id).await,
        }
    }

    // ----------------------------------------------------------- entities

    pub async fn list_entities(
        &self,
        bank: &str,
        query: Option<String>,
        limit: Option<usize>,
        offset: Option<usize>,
    ) -> Result<Vec<Entity>> {
        match self {
            Backend::Local(e) => e.list_entities(bank, query, page(limit, offset, DEFAULT_PAGE_LIMIT)).await,
            Backend::Remote(c) => c.list_entities(bank, query.as_deref(), limit, offset).await,
        }
    }

    pub async fn get_entity(&self, bank: &str, id: Uuid) -> Result<EntityDetail> {
        match self {
            Backend::Local(e) => e.get_entity(bank, id).await,
            Backend::Remote(c) => c.get_entity(bank, id).await,
        }
    }

    // ---------------------------------------------------------- documents

    pub async fn list_documents(&self, bank: &str, limit: Option<usize>, offset: Option<usize>) -> Result<Vec<Document>> {
        match self {
            Backend::Local(e) => e.list_documents(bank, page(limit, offset, DEFAULT_PAGE_LIMIT)).await,
            Backend::Remote(c) => c.list_documents(bank, limit, offset).await,
        }
    }

    pub async fn get_document(&self, bank: &str, id: &str) -> Result<DocumentDetail> {
        match self {
            Backend::Local(e) => e.get_document(bank, id).await,
            Backend::Remote(c) => c.get_document(bank, id).await,
        }
    }

    pub async fn reprocess_document(&self, bank: &str, id: &str) -> Result<RetainResponse> {
        match self {
            Backend::Local(e) => e.reprocess_document(bank, id).await,
            Backend::Remote(c) => c.reprocess_document(bank, id).await,
        }
    }

    pub async fn delete_document(&self, bank: &str, id: &str) -> Result<()> {
        match self {
            Backend::Local(e) => {
                if !e.delete_document(bank, id).await? {
                    return Err(Error::NotFound(format!("document '{id}' not found in bank '{bank}'")));
                }
                Ok(())
            }
            Backend::Remote(c) => c.delete_document(bank, id).await.map(|_| ()),
        }
    }

    // ------------------------------------------------------ mental models

    pub async fn list_mental_models(&self, bank: &str) -> Result<Vec<MentalModel>> {
        match self {
            Backend::Local(e) => e.list_mental_models(bank).await,
            Backend::Remote(c) => c.list_mental_models(bank).await,
        }
    }

    pub async fn create_mental_model(&self, bank: &str, req: MentalModelCreate) -> Result<MentalModel> {
        match self {
            Backend::Local(e) => e.create_mental_model(bank, req).await,
            Backend::Remote(c) => c.create_mental_model(bank, req).await,
        }
    }

    pub async fn get_mental_model(&self, bank: &str, id: Uuid) -> Result<MentalModel> {
        match self {
            Backend::Local(e) => e.get_mental_model(bank, id).await,
            Backend::Remote(c) => c.get_mental_model(bank, id).await,
        }
    }

    pub async fn refresh_mental_model(&self, bank: &str, id: Uuid) -> Result<MentalModel> {
        match self {
            Backend::Local(e) => e.refresh_mental_model(bank, id).await,
            Backend::Remote(c) => c.refresh_mental_model(bank, id).await,
        }
    }

    pub async fn delete_mental_model(&self, bank: &str, id: Uuid) -> Result<()> {
        match self {
            Backend::Local(e) => {
                if !e.delete_mental_model(bank, id).await? {
                    return Err(Error::NotFound(format!("mental model {id} not found in bank '{bank}'")));
                }
                Ok(())
            }
            Backend::Remote(c) => c.delete_mental_model(bank, id).await.map(|_| ()),
        }
    }

    // -------------------------------------------------------- maintenance

    pub async fn consolidate(&self, bank: &str) -> Result<ConsolidationReport> {
        match self {
            Backend::Local(e) => {
                e.get_bank(bank).await?;
                e.consolidate(bank).await
            }
            Backend::Remote(c) => c.consolidate(bank).await,
        }
    }

    pub async fn run_background(&self) -> Result<BackgroundReport> {
        match self {
            Backend::Local(e) => e.run_background_once().await,
            Backend::Remote(c) => c.run_background().await,
        }
    }
}
