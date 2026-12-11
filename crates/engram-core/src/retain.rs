//! retain: redaction → extraction → embeddings → entities → dedup / reconcile → insert → links.

use std::collections::HashSet;

use engram_types::*;
use futures::StreamExt;
use serde_json::Value;

use crate::Engine;
use crate::extract::{ExtractInput, ExtractedFact, extract_chunk};
use crate::llm_json::{JsonReply, call_json};
use crate::prompts;
use crate::util::{json_str, redactor_for, truncate_chars};

/// What to do with one extracted fact.
#[derive(Debug, Clone)]
enum Plan {
    /// Insert as a new memory.
    Add,
    /// Duplicate of an existing memory (id, existing text).
    Noop(Uuid, String),
    /// Duplicate of an earlier fact in this batch (index).
    DupOf(usize),
    /// Rewrite an existing memory.
    Update { target: Memory, text: String },
    /// Delete an existing memory (the fact itself is not stored).
    Delete(Memory),
    /// Drop the fact silently.
    Skip,
}

impl Engine {
    pub(crate) async fn retain_impl(&self, bank_id: &str, req: RetainRequest) -> Result<RetainResponse> {
        if !Bank::valid_id(bank_id) {
            return Err(Error::Invalid(format!("invalid bank id '{bank_id}'")));
        }
        if let Some(d) = &req.document_id
            && !Bank::valid_id(d) {
                return Err(Error::Invalid(format!("invalid document id '{d}' (allowed: [A-Za-z0-9_.:-]{{1,128}})")));
            }
        let mut parts: Vec<String> = Vec::new();
        if let Some(c) = req.content.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
            parts.push(c.to_string());
        }
        if let Some(msgs) = req.messages.as_deref().filter(|m| !m.is_empty()) {
            let t = engram_text::format_transcript(msgs);
            if !t.trim().is_empty() {
                parts.push(t.trim().to_string());
            }
        }
        let raw = parts.join("\n\n");
        if raw.trim().is_empty() {
            return Err(Error::Invalid("retain needs non-empty `content` or `messages`".into()));
        }

        // Memory defense (before anything is stored or sent to a model).
        let mode = req.redaction.unwrap_or(self.config.redaction.mode);
        let (text, redactions) = match mode {
            RedactionMode::Off => (raw, Vec::new()),
            m => redactor_for(&self.config.redaction)?.apply(&raw, m)?,
        };
        if !redactions.is_empty() {
            tracing::info!(bank = bank_id, hits = ?redactions, "memory defense redacted content");
        }

        let bank = self.ensure_bank_impl(bank_id).await?;
        let timestamp = req.timestamp.unwrap_or_else(Utc::now);
        let infer = req.infer.unwrap_or(true);

        // Extraction happens before any storage change, so an LLM outage leaves the bank untouched.
        let facts: Vec<ExtractedFact> = if infer {
            let facts = self.extract_all(&bank, &text, timestamp, req.context.as_deref()).await?;
            tracing::info!(bank = bank_id, facts = facts.len(), chars = text.len(), "retain: extracted facts");
            facts
        } else if req.content.as_deref().is_none_or(|c| c.trim().is_empty())
            && let Some(msgs) = req.messages.as_deref().filter(|m| !m.is_empty())
        {
            // mem0 `infer=False` semantics: every (non-system) message is stored verbatim.
            let mut out = Vec::new();
            for msg in msgs.iter().filter(|m| m.role != Role::System && !m.content.trim().is_empty()) {
                let content = match mode {
                    RedactionMode::Off => msg.content.trim().to_string(),
                    m => redactor_for(&self.config.redaction)?.apply(msg.content.trim(), m)?.0,
                };
                let kind = req.kind.unwrap_or(if msg.role == Role::Assistant { MemoryKind::Experience } else { MemoryKind::World });
                out.push(ExtractedFact {
                    text: content,
                    kind,
                    occurred_start: msg.timestamp,
                    occurred_end: msg.timestamp,
                    entities: Vec::new(),
                    causes: Vec::new(),
                });
            }
            out
        } else {
            vec![ExtractedFact {
                text: text.clone(),
                kind: req.kind.unwrap_or(MemoryKind::World),
                occurred_start: None,
                occurred_end: None,
                entities: Vec::new(),
                causes: Vec::new(),
            }]
        };
        let fact_texts: Vec<String> = facts.iter().map(|f| f.text.clone()).collect();
        let embeddings = self.embed_texts(&fact_texts).await?;
        self.check_embedding_model().await;

        // Document: replace previous memories of the same document id.
        let doc_id = req.document_id.clone().unwrap_or_else(|| format!("doc-{}", Uuid::new_v4()));
        let replaced_any = self.replace_document(bank_id, &doc_id, &text, &req).await?;

        // Entities.
        let mentions: Vec<_> = facts.iter().flat_map(|f| f.entities.iter().cloned()).collect();
        let resolved = self.resolve_entities(bank_id, &mentions).await?;
        let fact_entities: Vec<Vec<(Uuid, String)>> = facts
            .iter()
            .map(|f| {
                let mut v: Vec<(Uuid, String)> = Vec::new();
                for m in &f.entities {
                    if let Some((id, name)) = resolved.lookup(&m.name)
                        && !v.iter().any(|(i, _)| i == id) {
                            v.push((*id, name.clone()));
                        }
                }
                v
            })
            .collect();

        // Decide what to do with each fact.
        let scope_user = req.user_id.clone();
        let scope_agent = req.agent_id.clone();
        let new_ids: Vec<Uuid> = facts.iter().map(|_| new_id()).collect();
        let mut plans = if infer {
            self.append_plans(bank_id, &facts, &embeddings, &scope_user, &scope_agent).await?
        } else {
            vec![Plan::Add]
        };
        if infer && self.config.retain.mode == RetainMode::Reconcile && !facts.is_empty() {
            self.reconcile_plans(bank_id, &facts, &embeddings, &scope_user, &scope_agent, &mut plans).await;
        }
        // A batch duplicate of a fact that is no longer added becomes an add itself.
        for i in 0..plans.len() {
            if let Plan::DupOf(j) = plans[i]
                && !matches!(plans.get(j), Some(Plan::Add)) {
                    plans[i] = Plan::Add;
                }
        }

        let mut response = RetainResponse {
            bank_id: bank_id.to_string(),
            document_id: Some(doc_id.clone()),
            memories: Vec::new(),
            entities: Vec::new(),
            redactions,
        };
        let mut changed = replaced_any;
        // Ids that are the "result" of each fact (for causal links).
        let mut result_ids: Vec<Option<Uuid>> = vec![None; facts.len()];
        let mut touched_existing: HashSet<Uuid> = HashSet::new();
        let mut deleted: HashSet<Uuid> = HashSet::new();

        // Deletes and updates first.
        for (i, plan) in plans.iter().enumerate() {
            match plan {
                Plan::Delete(target) => {
                    if self.deps.store.delete_memory(bank_id, target.id).await? {
                        self.history(bank_id, target.id, HistoryAction::Delete, Some(target.text.clone()), None, "retain").await;
                        deleted.insert(target.id);
                        changed = true;
                        response.memories.push(RetainedMemory {
                            id: target.id,
                            text: target.text.clone(),
                            kind: target.kind,
                            event: MemoryEvent::Delete,
                            previous_text: Some(target.text.clone()),
                            entities: target.entities.clone(),
                            occurred_start: target.occurred_start,
                            occurred_end: target.occurred_end,
                        });
                    }
                }
                Plan::Update { target, text } => {
                    let f = &facts[i];
                    let embedding = if *text == f.text { embeddings[i].clone() } else { self.embed_one(text).await? };
                    let mut entity_ids = self.entity_ids_for_names(bank_id, &target.entities).await;
                    for (id, _) in &fact_entities[i] {
                        if !entity_ids.contains(id) {
                            entity_ids.push(*id);
                        }
                    }
                    let patch = MemoryPatch {
                        text: Some(text.clone()),
                        embedding: Some(embedding),
                        occurred_start: f.occurred_start.map(Some),
                        occurred_end: f.occurred_start.map(|_| f.occurred_end),
                        entity_ids: Some(entity_ids),
                        consolidated: matches!(target.kind, MemoryKind::World | MemoryKind::Experience).then_some(false),
                        ..Default::default()
                    };
                    let updated = self.deps.store.update_memory(bank_id, target.id, &patch).await?;
                    self.history(bank_id, target.id, HistoryAction::Update, Some(target.text.clone()), Some(text.clone()), "retain")
                        .await;
                    changed = true;
                    touched_existing.insert(target.id);
                    result_ids[i] = Some(target.id);
                    response.memories.push(RetainedMemory {
                        id: target.id,
                        text: updated.text.clone(),
                        kind: updated.kind,
                        event: MemoryEvent::Update,
                        previous_text: Some(target.text.clone()),
                        entities: updated.entities.clone(),
                        occurred_start: updated.occurred_start,
                        occurred_end: updated.occurred_end,
                    });
                }
                _ => {}
            }
        }

        // Semantic neighbours of new memories (searched before inserting, so only existing ones).
        let mut links: Vec<MemoryLink> = Vec::new();
        let max_links = self.config.retain.max_semantic_links;
        let link_threshold = self.config.retain.semantic_link_threshold;
        let mut new_memories: Vec<NewMemory> = Vec::new();
        for (i, plan) in plans.iter().enumerate() {
            match plan {
                Plan::Add => {
                    let f = &facts[i];
                    let id = new_ids[i];
                    if max_links > 0 {
                        match self
                            .deps
                            .store
                            .vector_search(bank_id, &embeddings[i], &MemoryFilter::default(), max_links + 1)
                            .await
                        {
                            Ok(hits) => {
                                for h in hits
                                    .into_iter()
                                    .filter(|h| h.score >= link_threshold && !deleted.contains(&h.id) && h.id != id)
                                    .take(max_links)
                                {
                                    links.push(MemoryLink { src: id, dst: h.id, kind: LinkKind::Semantic, weight: h.score.min(1.0) });
                                }
                            }
                            Err(e) => tracing::warn!(error = %e, "semantic link search failed"),
                        }
                    }
                    let mut m = Memory::new(bank_id, f.kind, f.text.clone());
                    m.id = id;
                    m.context = req.context.clone();
                    m.user_id = req.user_id.clone();
                    m.agent_id = req.agent_id.clone();
                    m.run_id = req.run_id.clone();
                    m.document_id = Some(doc_id.clone());
                    m.occurred_start = f.occurred_start;
                    m.occurred_end = f.occurred_end.or(f.occurred_start);
                    m.mentioned_at = timestamp;
                    m.tags = req.tags.clone();
                    m.metadata = req.metadata.clone();
                    m.entities = fact_entities[i].iter().map(|(_, n)| n.clone()).collect();
                    m.consolidated = !matches!(f.kind, MemoryKind::World | MemoryKind::Experience);
                    result_ids[i] = Some(id);
                    new_memories.push(NewMemory {
                        memory: m,
                        embedding: embeddings[i].clone(),
                        entity_ids: fact_entities[i].iter().map(|(id, _)| *id).collect(),
                    });
                }
                Plan::Noop(id, _) => result_ids[i] = Some(*id),
                _ => {}
            }
        }
        for i in 0..plans.len() {
            if let Plan::DupOf(j) = plans[i] {
                result_ids[i] = result_ids[j];
            }
        }

        if !new_memories.is_empty() {
            self.deps.store.insert_memories(&new_memories).await?;
            changed = true;
            for nm in &new_memories {
                self.history(bank_id, nm.memory.id, HistoryAction::Add, None, Some(nm.memory.text.clone()), "retain").await;
            }
        }

        // Temporal links between consecutive new facts of this retain.
        for pair in new_memories.windows(2) {
            links.push(MemoryLink { src: pair[0].memory.id, dst: pair[1].memory.id, kind: LinkKind::Temporal, weight: 0.8 });
        }
        // Causal links.
        let fresh: HashSet<Uuid> = new_memories.iter().map(|n| n.memory.id).chain(touched_existing.iter().copied()).collect();
        for (i, f) in facts.iter().enumerate() {
            let Some(effect) = result_ids[i] else { continue };
            for &c in &f.causes {
                let Some(Some(cause)) = result_ids.get(c) else { continue };
                if *cause != effect && (fresh.contains(cause) || fresh.contains(&effect)) {
                    links.push(MemoryLink { src: *cause, dst: effect, kind: LinkKind::Causal, weight: 1.0 });
                }
            }
        }
        if !links.is_empty()
            && let Err(e) = self.deps.store.add_links(bank_id, &links).await {
                tracing::warn!(error = %e, "failed to store memory links");
            }

        // Response entries in fact order.
        let mut by_fact: Vec<RetainedMemory> = Vec::new();
        for (i, plan) in plans.iter().enumerate() {
            let f = &facts[i];
            let entities: Vec<String> = fact_entities[i].iter().map(|(_, n)| n.clone()).collect();
            match plan {
                Plan::Add => by_fact.push(RetainedMemory {
                    id: new_ids[i],
                    text: f.text.clone(),
                    kind: f.kind,
                    event: MemoryEvent::Add,
                    previous_text: None,
                    entities,
                    occurred_start: f.occurred_start,
                    occurred_end: f.occurred_end.or(f.occurred_start),
                }),
                Plan::Noop(id, existing) => by_fact.push(RetainedMemory {
                    id: *id,
                    text: existing.clone(),
                    kind: f.kind,
                    event: MemoryEvent::Noop,
                    previous_text: None,
                    entities,
                    occurred_start: f.occurred_start,
                    occurred_end: f.occurred_end.or(f.occurred_start),
                }),
                Plan::DupOf(j) => by_fact.push(RetainedMemory {
                    id: new_ids[*j],
                    text: facts[*j].text.clone(),
                    kind: facts[*j].kind,
                    event: MemoryEvent::Noop,
                    previous_text: None,
                    entities,
                    occurred_start: f.occurred_start,
                    occurred_end: f.occurred_end.or(f.occurred_start),
                }),
                _ => {}
            }
        }
        // Updates/deletes were pushed first; keep them, then the per-fact entries.
        response.memories.extend(by_fact);
        response.entities = resolved.names.clone();

        if changed {
            self.mark_stale(bank_id).await;
        }
        Ok(response)
    }

    pub(crate) async fn retain_batch_impl(&self, bank: &str, req: RetainBatchRequest) -> Result<RetainBatchResponse> {
        let mut results = Vec::with_capacity(req.items.len());
        for item in req.items {
            results.push(self.retain_impl(bank, item).await?);
        }
        Ok(RetainBatchResponse { results })
    }

    async fn extract_all(
        &self,
        bank: &Bank,
        text: &str,
        timestamp: DateTime<Utc>,
        context: Option<&str>,
    ) -> Result<Vec<ExtractedFact>> {
        let chunks = engram_text::chunk_text(text, self.config.retain.chunk_tokens.max(64));
        if chunks.is_empty() {
            return Ok(Vec::new());
        }
        let llm = self.deps.llm.as_ref();
        let temperature = self.config.llm.temperature;
        let concurrency = self.config.llm.concurrency.max(1);
        // Collect the futures first: a lazy `iter().map(closure)` inside `stream::iter` makes the
        // whole retain future non-`Send` (rustc higher-ranked lifetime limitation).
        let futs: Vec<_> = chunks
            .iter()
            .map(|chunk| {
                extract_chunk(llm, ExtractInput { chunk, timestamp, context, background: &bank.background }, temperature)
            })
            .collect();
        let results: Vec<Result<Vec<ExtractedFact>>> =
            futures::stream::iter(futs).buffered(concurrency).collect().await;
        let mut all: Vec<ExtractedFact> = Vec::new();
        let mut last_err = None;
        let mut failures = 0;
        for r in results {
            match r {
                Ok(mut facts) => {
                    let offset = all.len();
                    for f in &mut facts {
                        f.causes.iter_mut().for_each(|c| *c += offset);
                    }
                    all.extend(facts);
                }
                Err(e) => {
                    tracing::warn!(error = %e, "fact extraction failed for a chunk");
                    failures += 1;
                    last_err = Some(e);
                }
            }
        }
        if failures == chunks.len()
            && let Some(e) = last_err {
                return Err(e);
            }
        Ok(all)
    }

    /// Upserts the document; returns whether previous memories of it were deleted.
    async fn replace_document(&self, bank: &str, doc_id: &str, content: &str, req: &RetainRequest) -> Result<bool> {
        let now = Utc::now();
        let existing = self.deps.store.get_document(bank, doc_id).await?;
        let mut deleted_any = false;
        if existing.is_some() {
            let filter = MemoryFilter { document_id: Some(doc_id.to_string()), ..Default::default() };
            let old = self.deps.store.list_memories(bank, &filter, Page::all()).await?;
            deleted_any = self.deps.store.delete_memories(bank, &filter).await? > 0;
            for m in &old {
                self.history(bank, m.id, HistoryAction::Delete, Some(m.text.clone()), None, "retain").await;
            }
        }
        let doc = Document {
            id: doc_id.to_string(),
            bank_id: bank.to_string(),
            content: content.to_string(),
            context: req.context.clone(),
            metadata: req.metadata.clone(),
            created_at: existing.as_ref().map(|d| d.created_at).unwrap_or(now),
            updated_at: now,
        };
        self.deps.store.upsert_document(&doc).await?;
        Ok(deleted_any)
    }

    /// mem0 v2 behaviour: add everything except near-duplicates (same kind, same scope).
    async fn append_plans(
        &self,
        bank: &str,
        facts: &[ExtractedFact],
        embeddings: &[Vec<f32>],
        user: &Option<String>,
        agent: &Option<String>,
    ) -> Result<Vec<Plan>> {
        let threshold = self.config.retain.dedup_threshold;
        let mut plans: Vec<Plan> = Vec::with_capacity(facts.len());
        for (i, f) in facts.iter().enumerate() {
            // Within-batch duplicate?
            let dup = (0..i).find(|&j| {
                matches!(plans[j], Plan::Add) && facts[j].kind == f.kind && cosine(&embeddings[i], &embeddings[j]) >= threshold
            });
            if let Some(j) = dup {
                plans.push(Plan::DupOf(j));
                continue;
            }
            let filter = MemoryFilter {
                kinds: Some(vec![f.kind]),
                user_id: user.clone(),
                agent_id: agent.clone(),
                ..Default::default()
            };
            let hits = self.deps.store.vector_search(bank, &embeddings[i], &filter, 1).await?;
            match hits.first() {
                Some(h) if h.score >= threshold => {
                    let text = self.deps.store.get_memory(bank, h.id).await?.map(|m| m.text).unwrap_or_else(|| f.text.clone());
                    plans.push(Plan::Noop(h.id, text));
                }
                _ => plans.push(Plan::Add),
            }
        }
        Ok(plans)
    }

    /// Classic mem0: LLM chooses ADD / UPDATE / DELETE / NONE against similar existing memories.
    /// On any failure the append plans are kept.
    async fn reconcile_plans(
        &self,
        bank: &str,
        facts: &[ExtractedFact],
        embeddings: &[Vec<f32>],
        user: &Option<String>,
        agent: &Option<String>,
        plans: &mut [Plan],
    ) {
        let filter = MemoryFilter {
            kinds: Some(vec![MemoryKind::World, MemoryKind::Experience]),
            user_id: user.clone(),
            agent_id: agent.clone(),
            ..Default::default()
        };
        let mut ids: Vec<Uuid> = Vec::new();
        for emb in embeddings {
            match self.deps.store.vector_search(bank, emb, &filter, 5).await {
                Ok(hits) => {
                    for h in hits {
                        if !ids.contains(&h.id) {
                            ids.push(h.id);
                        }
                    }
                }
                Err(e) => tracing::warn!(error = %e, "reconcile: similarity search failed"),
            }
        }
        if ids.is_empty() {
            return; // nothing to reconcile against
        }
        let existing = match self.deps.store.get_memories(bank, &ids).await {
            Ok(m) => m,
            Err(e) => {
                tracing::warn!(error = %e, "reconcile: loading memories failed");
                return;
            }
        };
        if existing.is_empty() {
            return;
        }
        let mut user_msg = String::from("EXISTING memories:\n");
        for (i, m) in existing.iter().enumerate() {
            user_msg.push_str(&format!("[{i}] {}\n", m.text.replace('\n', " ")));
        }
        user_msg.push_str("\nNEW facts:\n");
        for (i, f) in facts.iter().enumerate() {
            user_msg.push_str(&format!("{i}. {}\n", f.text.replace('\n', " ")));
        }
        let req = LlmRequest::new(prompts::reconcile_system(), user_msg)
            .with_schema(prompts::reconcile_schema())
            .temperature(self.config.llm.temperature);
        let v = match call_json(self.deps.llm.as_ref(), req).await {
            Ok(JsonReply::Json(v)) => v,
            Ok(JsonReply::Unparsed(raw)) => {
                tracing::warn!(reply = %truncate_chars(&raw, 200), "reconcile: unparseable LLM output; falling back to append");
                return;
            }
            Err(e) => {
                tracing::warn!(error = %e, "reconcile: LLM call failed; falling back to append");
                return;
            }
        };
        let ops = ["operations", "memory", "items", "results"].iter().find_map(|k| v.get(*k).and_then(Value::as_array));
        let Some(ops) = ops else {
            tracing::warn!("reconcile: no operations in LLM output; falling back to append");
            return;
        };
        let mut used_targets: HashSet<Uuid> = HashSet::new();
        let mut decided: HashSet<usize> = HashSet::new();
        for op in ops {
            let fact_idx = op
                .get("fact")
                .and_then(|x| x.as_u64().map(|n| n as usize).or_else(|| x.as_str().and_then(|s| s.trim().parse().ok())));
            let Some(fi) = fact_idx.filter(|i| *i < facts.len()) else { continue };
            if !decided.insert(fi) {
                continue;
            }
            let event = json_str(op, "event").or_else(|| json_str(op, "op")).unwrap_or("ADD").to_ascii_uppercase();
            let target = op
                .get("id")
                .and_then(|x| x.as_u64().map(|n| n as usize).or_else(|| x.as_str().and_then(|s| s.trim().trim_matches(['[', ']']).parse().ok())))
                .and_then(|i| existing.get(i))
                .filter(|m| !used_targets.contains(&m.id));
            plans[fi] = match (event.as_str(), target) {
                ("ADD", _) => Plan::Add,
                ("UPDATE", Some(t)) => {
                    used_targets.insert(t.id);
                    let text = json_str(op, "text").map(str::to_string).unwrap_or_else(|| facts[fi].text.clone());
                    Plan::Update { target: t.clone(), text }
                }
                ("DELETE", Some(t)) => {
                    used_targets.insert(t.id);
                    Plan::Delete(t.clone())
                }
                ("NONE" | "NOOP", Some(t)) => Plan::Noop(t.id, t.text.clone()),
                ("NONE" | "NOOP", None) => Plan::Skip,
                (other, _) => {
                    tracing::debug!(event = other, "reconcile: unusable operation; adding fact");
                    Plan::Add
                }
            };
        }
    }
}
