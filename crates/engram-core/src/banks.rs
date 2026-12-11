//! Banks and plain CRUD over memories, entities, documents and mental models.

use engram_types::*;

use crate::Engine;

fn invalid_bank(id: &str) -> Error {
    Error::Invalid(format!("invalid bank id '{id}' (allowed: [A-Za-z0-9_.:-]{{1,128}})"))
}

impl Engine {
    // ------------------------------------------------------------------ banks

    pub(crate) async fn upsert_bank_impl(&self, id: &str, upsert: BankUpsert) -> Result<Bank> {
        if !Bank::valid_id(id) {
            return Err(invalid_bank(id));
        }
        let mut bank = self.deps.store.get_bank(id).await?.unwrap_or_else(|| Bank::new(id));
        if let Some(name) = upsert.name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty()) {
            bank.name = name;
        }
        if let Some(bg) = upsert.background {
            bank.background = bg;
        }
        if let Some(d) = upsert.disposition {
            bank.disposition = d.clamped();
        }
        if let Some(md) = upsert.metadata {
            bank.metadata = md;
        }
        bank.disposition = bank.disposition.clamped();
        bank.updated_at = Utc::now();
        self.deps.store.upsert_bank(&bank).await?;
        Ok(bank)
    }

    pub(crate) async fn ensure_bank_impl(&self, id: &str) -> Result<Bank> {
        if !Bank::valid_id(id) {
            return Err(invalid_bank(id));
        }
        if let Some(b) = self.deps.store.get_bank(id).await? {
            return Ok(b);
        }
        let bank = Bank::new(id);
        self.deps.store.upsert_bank(&bank).await?;
        Ok(bank)
    }

    pub(crate) async fn get_bank_impl(&self, id: &str) -> Result<BankWithStats> {
        let bank = self.require_bank(id).await?;
        let stats = self.deps.store.bank_stats(id).await?;
        Ok(BankWithStats { bank, stats })
    }

    // ------------------------------------------------------------ memories

    pub(crate) async fn get_memory_impl(&self, bank: &str, id: Uuid) -> Result<Memory> {
        self.deps
            .store
            .get_memory(bank, id)
            .await?
            .ok_or_else(|| Error::NotFound(format!("memory {id} not found in bank '{bank}'")))
    }

    pub(crate) async fn list_memories_impl(
        &self,
        bank: &str,
        filter: MemoryFilter,
        query: Option<String>,
        page: Page,
    ) -> Result<MemoryList> {
        self.require_bank(bank).await?;
        let store = &self.deps.store;
        match query.map(|q| q.trim().to_string()).filter(|q| !q.is_empty()) {
            Some(q) => {
                // Rank all matches (capped) so `total` and paging are consistent.
                let k = 10_000;
                let hits = store.keyword_search(bank, &q, &filter, k).await?;
                let total = hits.len() as u64;
                let ids: Vec<Uuid> = hits.iter().skip(page.offset).take(page.limit).map(|h| h.id).collect();
                let memories = store.get_memories(bank, &ids).await?;
                Ok(MemoryList { memories, total })
            }
            None => {
                let memories = store.list_memories(bank, &filter, page).await?;
                let total = store.count_memories(bank, &filter).await?;
                Ok(MemoryList { memories, total })
            }
        }
    }

    pub(crate) async fn update_memory_impl(&self, bank: &str, id: Uuid, update: MemoryUpdate) -> Result<Memory> {
        let old = self.get_memory_impl(bank, id).await?;
        let mut patch = MemoryPatch::default();
        let mut text_changed = false;
        if let Some(text) = update.text {
            let text = text.trim().to_string();
            if text.is_empty() {
                return Err(Error::Invalid("memory text must not be empty".into()));
            }
            if text != old.text {
                patch.embedding = Some(self.embed_one(&text).await?);
                patch.text = Some(text);
                text_changed = true;
            }
        }
        patch.tags = update.tags;
        patch.metadata = update.metadata;
        if let Some(s) = update.occurred_start {
            patch.occurred_start = Some(Some(s));
        }
        if let Some(e) = update.occurred_end {
            patch.occurred_end = Some(Some(e));
        }
        let updated = self.deps.store.update_memory(bank, id, &patch).await?;
        self.history(bank, id, HistoryAction::Update, Some(old.text.clone()), Some(updated.text.clone()), "api").await;
        if text_changed {
            self.mark_stale(bank).await;
        }
        Ok(updated)
    }

    pub(crate) async fn delete_memory_impl(&self, bank: &str, id: Uuid) -> Result<bool> {
        let Some(old) = self.deps.store.get_memory(bank, id).await? else {
            return Ok(false);
        };
        let deleted = self.deps.store.delete_memory(bank, id).await?;
        if deleted {
            self.history(bank, id, HistoryAction::Delete, Some(old.text), None, "api").await;
            self.mark_stale(bank).await;
        }
        Ok(deleted)
    }

    pub(crate) async fn delete_memories_impl(&self, bank: &str, filter: MemoryFilter, all: bool) -> Result<u64> {
        if filter.is_empty() && !all {
            return Err(Error::Invalid("refusing to delete every memory without `all=true`; give at least one filter".into()));
        }
        self.require_bank(bank).await?;
        let victims = self.deps.store.list_memories(bank, &filter, Page::all()).await?;
        let n = self.deps.store.delete_memories(bank, &filter).await?;
        for m in victims {
            self.history(bank, m.id, HistoryAction::Delete, Some(m.text), None, "api").await;
        }
        if n > 0 {
            self.mark_stale(bank).await;
        }
        Ok(n)
    }

    pub(crate) async fn memory_history_impl(&self, bank: &str, id: Uuid) -> Result<Vec<HistoryEvent>> {
        self.require_bank(bank).await?;
        self.deps.store.history(bank, id).await
    }

    // ------------------------------------------------------ entities / graph

    pub(crate) async fn list_entities_impl(&self, bank: &str, query: Option<String>, page: Page) -> Result<Vec<Entity>> {
        self.require_bank(bank).await?;
        let q = query.map(|q| q.trim().to_string()).filter(|q| !q.is_empty());
        self.deps.store.list_entities(bank, q.as_deref(), page).await
    }

    pub(crate) async fn get_entity_impl(&self, bank: &str, id: Uuid) -> Result<EntityDetail> {
        let store = &self.deps.store;
        let entity = store
            .get_entity(bank, id)
            .await?
            .ok_or_else(|| Error::NotFound(format!("entity {id} not found in bank '{bank}'")))?;
        let hits = store.memories_for_entities(bank, &[id], &MemoryFilter::default(), 200).await?;
        let ids: Vec<Uuid> = hits.iter().map(|h| h.id).collect();
        let mut memories = store.get_memories(bank, &ids).await?;
        memories.sort_by_key(|m| std::cmp::Reverse(m.effective_time()));
        let related = store
            .related_entities(bank, id, 20)
            .await?
            .into_iter()
            .map(|(entity, count)| RelatedEntity { entity, count })
            .collect();
        Ok(EntityDetail { entity, memories, related })
    }

    pub(crate) async fn entity_graph_impl(&self, bank: &str, limit: usize) -> Result<EntityGraph> {
        self.require_bank(bank).await?;
        self.deps.store.entity_graph(bank, limit.clamp(1, 5000)).await
    }

    // ------------------------------------------------------------- documents

    pub(crate) async fn list_documents_impl(&self, bank: &str, page: Page) -> Result<Vec<Document>> {
        self.require_bank(bank).await?;
        self.deps.store.list_documents(bank, page).await
    }

    pub(crate) async fn get_document_impl(&self, bank: &str, id: &str) -> Result<DocumentDetail> {
        let document = self
            .deps
            .store
            .get_document(bank, id)
            .await?
            .ok_or_else(|| Error::NotFound(format!("document '{id}' not found in bank '{bank}'")))?;
        let filter = MemoryFilter { document_id: Some(id.to_string()), ..Default::default() };
        let memories = self.deps.store.list_memories(bank, &filter, Page::all()).await?;
        Ok(DocumentDetail { document, memories })
    }

    pub(crate) async fn reprocess_document_impl(&self, bank: &str, id: &str) -> Result<RetainResponse> {
        let DocumentDetail { document, memories } = self.get_document_impl(bank, id).await?;
        // Facts stored verbatim (retain with infer=false) appear word for word in the content;
        // extracted facts are rewritten. There is nothing to re-extract from those.
        if !memories.is_empty() && memories.iter().all(|m| document.content.contains(m.text.trim())) {
            return Err(Error::Invalid(format!("document '{id}' was stored verbatim (infer=false); there is nothing to re-extract")));
        }
        // The retain call's scope and timestamp live on the memories it produced.
        let first = |f: fn(&Memory) -> Option<String>| memories.iter().find_map(f);
        let mut tags: Vec<String> = Vec::new();
        for t in memories.iter().flat_map(|m| m.tags.iter()) {
            if !tags.contains(t) {
                tags.push(t.clone());
            }
        }
        let req = RetainRequest {
            content: Some(document.content.clone()),
            context: document.context.clone(),
            timestamp: Some(memories.iter().map(|m| m.mentioned_at).min().unwrap_or(document.created_at)),
            document_id: Some(document.id.clone()),
            user_id: first(|m| m.user_id.clone()),
            agent_id: first(|m| m.agent_id.clone()),
            run_id: first(|m| m.run_id.clone()),
            metadata: document.metadata.clone(),
            tags,
            infer: Some(true),
            // Stored content is already redacted.
            redaction: Some(RedactionMode::Off),
            ..Default::default()
        };
        self.retain_impl(bank, req).await
    }

    pub(crate) async fn delete_document_impl(&self, bank: &str, id: &str) -> Result<bool> {
        if self.deps.store.get_document(bank, id).await?.is_none() {
            return Ok(false);
        }
        let filter = MemoryFilter { document_id: Some(id.to_string()), ..Default::default() };
        let victims = self.deps.store.list_memories(bank, &filter, Page::all()).await?;
        let deleted = self.deps.store.delete_document(bank, id).await?;
        if deleted {
            for m in &victims {
                self.history(bank, m.id, HistoryAction::Delete, Some(m.text.clone()), None, "api").await;
            }
            if !victims.is_empty() {
                self.mark_stale(bank).await;
            }
        }
        Ok(deleted)
    }

    // --------------------------------------------------------- mental models

    pub(crate) async fn list_mental_models_impl(&self, bank: &str) -> Result<Vec<MentalModel>> {
        self.require_bank(bank).await?;
        self.deps.store.list_mental_models(bank).await
    }

    pub(crate) async fn get_mental_model_impl(&self, bank: &str, id: Uuid) -> Result<MentalModel> {
        self.deps
            .store
            .get_mental_model(bank, id)
            .await?
            .ok_or_else(|| Error::NotFound(format!("mental model {id} not found in bank '{bank}'")))
    }

    // ------------------------------------------------------------ background

    pub(crate) async fn run_background_once_impl(&self) -> Result<BackgroundReport> {
        let mut report = BackgroundReport::default();
        for bank in self.deps.store.list_banks().await? {
            if self.config.consolidation.enabled {
                match self.consolidate_impl(&bank.id).await {
                    Ok(r) => report.consolidation.push(r),
                    Err(e) => tracing::warn!(error = %e, bank = %bank.id, "consolidation failed"),
                }
            }
            match self.refresh_due_models(&bank).await {
                Ok(ids) => report.refreshed_models.extend(ids),
                Err(e) => tracing::warn!(error = %e, bank = %bank.id, "mental model refresh failed"),
            }
        }
        Ok(report)
    }
}
