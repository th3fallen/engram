//! Consolidation: turn unconsolidated world/experience facts into observations with evidence.

use std::collections::{BTreeMap, HashSet};

use engram_types::*;
use serde_json::Value;

use crate::Engine;
use crate::llm_json::{JsonReply, call_json, call_json_strict};
use crate::prompts;
use crate::util::{format_memory_line, json_str, json_strings, parse_label, truncate_chars};


/// A new observation this similar to its only supporting fact is a copy and is skipped.
const COPY_COSINE: f32 = 0.95;
/// Below this cosine (bge-small scale: unrelated sentences ≈ 0.35–0.55, same topic ≈ 0.6–0.8) an
/// LLM-chosen update target is never accepted…
const UPDATE_MIN_COSINE: f32 = 0.45;
/// …and below this one it needs a shared entity with the supporting facts.
const UPDATE_SAME_TOPIC_COSINE: f32 = 0.6;
/// An observation longer than this (characters) is split into single-topic observations: long
/// ones grow by absorbing unrelated facts ("kitchen-sink" notes mixing job, diet and plans) and
/// then rank for every question while answering none of them well.
pub(crate) const OBS_SPLIT_CHARS: usize = 450;
/// At most this many parts come out of one split.
const MAX_SPLIT_PARTS: usize = 4;

#[derive(Debug)]
struct Op {
    /// Index into the observation list when updating.
    target: Option<usize>,
    text: String,
    facts: Vec<usize>,
    quotes: BTreeMap<usize, String>,
}

#[derive(Debug, Default)]
struct BatchOutcome {
    created: usize,
    updated: usize,
    referenced: HashSet<usize>,
}

impl Engine {
    pub(crate) async fn consolidate_impl(&self, bank: &str) -> Result<ConsolidationReport> {
        self.require_bank(bank).await?;
        let lock = self.bank_lock(bank, "consolidate");
        let _guard = lock.lock().await;
        let cfg = &self.config.consolidation;
        let mut report = ConsolidationReport { bank_id: bank.to_string(), ..Default::default() };

        let filter = MemoryFilter {
            kinds: Some(vec![MemoryKind::World, MemoryKind::Experience]),
            consolidated: Some(false),
            ..Default::default()
        };
        let mut facts = self.deps.store.list_memories(bank, &filter, Page::all()).await?;
        facts.sort_by(|a, b| a.mentioned_at.cmp(&b.mentioned_at).then(a.created_at.cmp(&b.created_at)));
        facts.truncate(cfg.max_per_tick.max(1));
        if facts.is_empty() {
            return Ok(report);
        }

        let mut changed = false;
        for batch in source_batches(&facts, cfg.batch_size.max(1)) {
            let outcome = match self.consolidate_batch(bank, batch).await {
                Ok(o) => o,
                Err(e) => {
                    tracing::warn!(error = %e, bank, size = batch.len(), "consolidation batch failed; will retry later");
                    continue;
                }
            };
            for f in batch {
                let patch = MemoryPatch { consolidated: Some(true), ..Default::default() };
                if let Err(e) = self.deps.store.update_memory(bank, f.id, &patch).await {
                    tracing::warn!(error = %e, id = %f.id, "failed to mark memory consolidated");
                }
            }
            report.processed += batch.len();
            report.created += outcome.created;
            report.updated += outcome.updated;
            report.unchanged += batch.len() - outcome.referenced.len().min(batch.len());
            changed |= outcome.created + outcome.updated > 0;
        }
        if changed {
            self.mark_stale(bank).await;
        }
        Ok(report)
    }

    async fn consolidate_batch(&self, bank: &str, facts: &[Memory]) -> Result<BatchOutcome> {
        let store = &self.deps.store;
        let limit = self.config.consolidation.related_observations;

        // Related observations (same scope as each fact).
        let mut obs_ids: Vec<Uuid> = Vec::new();
        for f in facts {
            if obs_ids.len() >= limit {
                break;
            }
            let emb = match store.get_embedding(bank, f.id).await? {
                Some(e) => e,
                None => self.embed_one(&f.text).await?,
            };
            let filter = MemoryFilter {
                kinds: Some(vec![MemoryKind::Observation]),
                user_id: f.user_id.clone(),
                agent_id: f.agent_id.clone(),
                ..Default::default()
            };
            for h in store.vector_search(bank, &emb, &filter, 3).await? {
                if obs_ids.len() < limit && !obs_ids.contains(&h.id) {
                    obs_ids.push(h.id);
                }
            }
        }
        let mut observations = store.get_memories(bank, &obs_ids).await?;

        let mut user = String::from("EXISTING OBSERVATIONS:\n");
        if observations.is_empty() {
            user.push_str("(none)\n");
        }
        for (i, o) in observations.iter().enumerate() {
            user.push_str(&format_memory_line(&format!("O{}", i + 1), o));
            user.push('\n');
        }
        user.push_str("\nNEW FACTS:\n");
        for (i, f) in facts.iter().enumerate() {
            user.push_str(&format_memory_line(&format!("F{}", i + 1), f));
            user.push('\n');
        }
        let req = LlmRequest::new(prompts::consolidate_system(), user)
            .with_schema(prompts::consolidate_schema())
            .temperature(self.config.llm.temperature);
        let v = call_json_strict(self.deps.llm.as_ref(), req).await?;
        let ops = parse_ops(&v, facts.len(), observations.len());
        let ops = self.split_oversized(bank, ops, facts, &observations).await;

        let mut outcome = BatchOutcome::default();
        if ops.is_empty() {
            return Ok(outcome);
        }
        let texts: Vec<String> = ops.iter().map(|o| o.text.clone()).collect();
        let embeddings = self.embed_texts(&texts).await?;
        let dedup = self.config.retain.dedup_threshold;

        for (op, emb) in ops.into_iter().zip(embeddings) {
            let support: Vec<&Memory> = op.facts.iter().map(|i| &facts[*i]).collect();
            let mut target = op.target;
            // Small models sometimes "update" an unrelated observation (rewriting a note about
            // lunch advice into one about a new manager), destroying it. Accept an LLM-chosen
            // target only if it is about the same thing: close in embedding space, or moderately
            // close and sharing an entity with the supporting facts.
            if let Some(t) = target
                && let Some(old_emb) = store.get_embedding(bank, observations[t].id).await?
            {
                let sim = cosine(&old_emb, &emb);
                let shares_entity = support
                    .iter()
                    .flat_map(|m| m.entities.iter())
                    .any(|n| observations[t].entities.iter().any(|o| o.eq_ignore_ascii_case(n)));
                if sim < UPDATE_MIN_COSINE || (sim < UPDATE_SAME_TOPIC_COSINE && !shares_entity) {
                    tracing::debug!(target = %observations[t].id, sim, shares_entity, "consolidation: update target is off-topic; creating instead");
                    target = None;
                }
            }
            if target.is_none() {
                // Guard against the model re-creating an observation that already exists.
                target = observations.iter().position(|o| {
                    o.user_id == shared(&support, |m| m.user_id.clone())
                        && o.agent_id == shared(&support, |m| m.agent_id.clone())
                        && o.text.trim().eq_ignore_ascii_case(op.text.trim())
                });
                if target.is_none() {
                    let filter = MemoryFilter {
                        kinds: Some(vec![MemoryKind::Observation]),
                        user_id: shared(&support, |m| m.user_id.clone()),
                        agent_id: shared(&support, |m| m.agent_id.clone()),
                        ..Default::default()
                    };
                    if let Some(h) = store.vector_search(bank, &emb, &filter, 1).await?.first()
                        && h.score >= dedup {
                            if let Some(pos) = observations.iter().position(|o| o.id == h.id) {
                                target = Some(pos);
                            } else if let Some(m) = store.get_memory(bank, h.id).await? {
                                observations.push(m);
                                target = Some(observations.len() - 1);
                            }
                        }
                }
            }
            let evidence: Vec<Evidence> = op
                .facts
                .iter()
                .map(|i| Evidence {
                    memory_id: facts[*i].id,
                    quote: op.quotes.get(i).cloned().unwrap_or_else(|| truncate_chars(&facts[*i].text, 200)),
                })
                .collect();

            match target {
                Some(t) => {
                    let old = observations[t].clone();
                    let mut merged = old.evidence.clone();
                    let mut added: Vec<Uuid> = Vec::new();
                    for e in &evidence {
                        if !merged.iter().any(|x| x.memory_id == e.memory_id) && e.memory_id != old.id {
                            merged.push(e.clone());
                            added.push(e.memory_id);
                        }
                    }
                    let text_changed = old.text != op.text;
                    if !text_changed && added.is_empty() {
                        outcome.referenced.extend(op.facts.iter().copied());
                        continue;
                    }
                    // The rewrite says the same as another observation (e.g. a split kept the
                    // part about a topic that already has its own observation): merge into that one.
                    if text_changed {
                        let filter = MemoryFilter {
                            kinds: Some(vec![MemoryKind::Observation]),
                            user_id: old.user_id.clone(),
                            agent_id: old.agent_id.clone(),
                            ..Default::default()
                        };
                        let dup_id = store
                            .vector_search(bank, &emb, &filter, 3)
                            .await?
                            .into_iter()
                            .find(|h| h.id != old.id && h.score >= dedup)
                            .map(|h| h.id);
                        if let Some(dup) = match dup_id {
                            Some(id) => store.get_memory(bank, id).await?,
                            None => None,
                        } {
                            let mut ev = dup.evidence.clone();
                            let mut moved: Vec<Uuid> = Vec::new();
                            for e in old.evidence.iter().chain(evidence.iter()) {
                                if e.memory_id != dup.id && !ev.iter().any(|x| x.memory_id == e.memory_id) {
                                    ev.push(e.clone());
                                    moved.push(e.memory_id);
                                }
                            }
                            let newest = support.iter().map(|x| x.mentioned_at).chain([old.mentioned_at]).max().filter(|m| *m > dup.mentioned_at);
                            let patch = MemoryPatch {
                                evidence: Some(ev),
                                proof_count: Some(dup.proof_count.saturating_add(moved.len() as u32)),
                                mentioned_at: newest,
                                ..Default::default()
                            };
                            let merged = store.update_memory(bank, dup.id, &patch).await?;
                            store.delete_memory(bank, old.id).await?;
                            tracing::debug!(from = %old.id, into = %dup.id, "consolidation: merged an observation into its duplicate");
                            self.history(bank, old.id, HistoryAction::Delete, Some(old.text.clone()), None, "consolidation").await;
                            self.evidence_links(bank, dup.id, &moved).await;
                            observations[t] = merged;
                            outcome.updated += 1;
                            outcome.referenced.extend(op.facts.iter().copied());
                            continue;
                        }
                    }
                    let (start, end) = time_span(std::iter::once(&old).chain(support.iter().copied()));
                    let mut names: Vec<String> = old.entities.clone();
                    for m in &support {
                        for n in &m.entities {
                            if !names.contains(n) {
                                names.push(n.clone());
                            }
                        }
                    }
                    let entity_ids = self.entity_ids_for_names(bank, &names).await;
                    let patch = MemoryPatch {
                        text: text_changed.then(|| op.text.clone()),
                        embedding: text_changed.then(|| emb.clone()),
                        evidence: Some(merged),
                        proof_count: Some(old.proof_count.saturating_add(added.len() as u32)),
                        occurred_start: Some(start),
                        occurred_end: Some(end),
                        mentioned_at: support.iter().map(|x| x.mentioned_at).max().filter(|m| *m > old.mentioned_at),
                        entity_ids: Some(entity_ids),
                        ..Default::default()
                    };
                    let updated = store.update_memory(bank, old.id, &patch).await?;
                    self.history(bank, old.id, HistoryAction::Update, Some(old.text.clone()), Some(updated.text.clone()), "consolidation")
                        .await;
                    self.evidence_links(bank, old.id, &added).await;
                    observations[t] = updated;
                    outcome.updated += 1;
                    outcome.referenced.extend(op.facts.iter().copied());
                }
                None => {
                    // An "observation" that merely copies its single source fact adds nothing
                    // and would duplicate that fact in recall results.
                    if let [only] = support.as_slice()
                        && let Some(fe) = store.get_embedding(bank, only.id).await?
                        && cosine(&fe, &emb) >= COPY_COSINE
                    {
                        tracing::debug!(fact = %only.id, "consolidation: skipping observation that copies its fact");
                        outcome.referenced.extend(op.facts.iter().copied());
                        continue;
                    }
                    let mut m = Memory::new(bank, MemoryKind::Observation, op.text.clone());
                    let (start, end) = time_span(support.iter().copied());
                    m.occurred_start = start;
                    m.occurred_end = end;
                    m.user_id = shared(&support, |x| x.user_id.clone());
                    m.agent_id = shared(&support, |x| x.agent_id.clone());
                    m.mentioned_at = support.iter().map(|x| x.mentioned_at).max().unwrap_or_else(Utc::now);
                    m.proof_count = support.len().max(1) as u32;
                    m.evidence = evidence;
                    m.consolidated = true;
                    let mut names: Vec<String> = Vec::new();
                    let mut tags: Vec<String> = Vec::new();
                    for s in &support {
                        for n in &s.entities {
                            if !names.contains(n) {
                                names.push(n.clone());
                            }
                        }
                        for t in &s.tags {
                            if !tags.contains(t) {
                                tags.push(t.clone());
                            }
                        }
                    }
                    m.tags = tags;
                    m.entities = names.clone();
                    let entity_ids = self.entity_ids_for_names(bank, &names).await;
                    store.insert_memories(&[NewMemory { memory: m.clone(), embedding: emb, entity_ids }]).await?;
                    self.history(bank, m.id, HistoryAction::Add, None, Some(m.text.clone()), "consolidation").await;
                    let ids: Vec<Uuid> = support.iter().map(|s| s.id).collect();
                    self.evidence_links(bank, m.id, &ids).await;
                    observations.push(store.get_memory(bank, m.id).await?.unwrap_or(m));
                    outcome.created += 1;
                    outcome.referenced.extend(op.facts.iter().copied());
                }
            }
        }
        Ok(outcome)
    }
}

impl Engine {
    /// Replace each operation whose text is over [`OBS_SPLIT_CHARS`] by one operation per topic.
    /// For an update, the part closest to the observation being updated keeps the target (and
    /// with it the observation's id and history); the other parts become creates. Each part is
    /// supported by the operation's facts closest to it. Any failure keeps the operation as is.
    async fn split_oversized(&self, bank: &str, ops: Vec<Op>, facts: &[Memory], observations: &[Memory]) -> Vec<Op> {
        let mut out = Vec::with_capacity(ops.len());
        for op in ops {
            if op.text.chars().count() <= OBS_SPLIT_CHARS {
                out.push(op);
                continue;
            }
            match self.split_op(bank, &op, facts, observations).await {
                Some(parts) => out.extend(parts),
                None => out.push(op),
            }
        }
        out
    }

    async fn split_op(&self, bank: &str, op: &Op, facts: &[Memory], observations: &[Memory]) -> Option<Vec<Op>> {
        let req = LlmRequest::new(prompts::split_observation_system(), format!("OBSERVATION:\n{}", op.text))
            .with_schema(prompts::split_observation_schema())
            .temperature(self.config.llm.temperature);
        let parts: Vec<String> = match call_json(self.deps.llm.as_ref(), req).await {
            Ok(JsonReply::Json(v)) => json_strings(v.get("observations"))
                .into_iter()
                .map(|p| p.trim().to_string())
                .filter(|p| !p.is_empty())
                .take(MAX_SPLIT_PARTS)
                .collect(),
            Ok(JsonReply::Unparsed(_)) => Vec::new(),
            Err(e) => {
                tracing::warn!(error = %e, "consolidation: observation split failed; keeping it whole");
                Vec::new()
            }
        };
        if parts.len() < 2 {
            return None;
        }
        let part_embs = self.embed_texts(&parts).await.ok()?;
        let mut fact_embs: Vec<Option<Vec<f32>>> = Vec::with_capacity(op.facts.len());
        for &i in &op.facts {
            fact_embs.push(self.deps.store.get_embedding(bank, facts[i].id).await.ok().flatten());
        }
        let best_part = |e: &[f32]| {
            part_embs
                .iter()
                .enumerate()
                .map(|(i, p)| (i, cosine(p, e)))
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(i, _)| i)
                .unwrap_or(0)
        };
        // The part that continues the updated observation.
        let keep = match op.target {
            Some(t) => match self.deps.store.get_embedding(bank, observations[t].id).await.ok().flatten() {
                Some(old) => best_part(&old),
                None => 0,
            },
            None => usize::MAX,
        };
        // Each supporting fact goes to the part it is closest to.
        let mut support: Vec<Vec<usize>> = vec![Vec::new(); parts.len()];
        for (&f, emb) in op.facts.iter().zip(&fact_embs) {
            let p = emb.as_deref().map(best_part).unwrap_or(0);
            support[p].push(f);
        }
        // A part no fact went to borrows the fact closest to it.
        for (p, pe) in part_embs.iter().enumerate() {
            if support[p].is_empty()
                && let Some((&f, _)) = op
                    .facts
                    .iter()
                    .zip(&fact_embs)
                    .filter_map(|(f, e)| e.as_deref().map(|e| (f, cosine(pe, e))))
                    .max_by(|a, b| a.1.total_cmp(&b.1))
            {
                support[p].push(f);
            }
        }
        let n = parts.len();
        let mut out: Vec<Op> = parts
            .into_iter()
            .zip(support)
            .enumerate()
            .filter(|(i, (_, f))| !f.is_empty() || *i == keep)
            .map(|(i, (text, mut f))| {
                if f.is_empty() {
                    f = op.facts.clone();
                }
                let quotes = op.quotes.iter().filter(|(k, _)| f.contains(k)).map(|(k, v)| (*k, v.clone())).collect();
                Op { target: (i == keep).then_some(op.target).flatten(), text, facts: f, quotes }
            })
            .collect();
        // The part that rewrites the target goes first, so the new parts are checked for
        // duplicates against its new text rather than the old, long one.
        out.sort_by_key(|o| o.target.is_none());
        tracing::debug!(parts = n, kept = out.len(), "consolidation: split an oversized observation");
        (out.len() >= 2).then_some(out)
    }
}

/// `Some(v)` when every memory has the same `Some(v)`.
/// Split chronologically sorted facts into batches that never mix sources (document / retain
/// call): later sources must see — and update — the observations earlier ones created, instead of
/// the LLM creating stale and fresh versions of the same belief side by side.
fn source_batches(facts: &[Memory], max: usize) -> Vec<&[Memory]> {
    let key = |m: &Memory| (m.document_id.clone(), if m.document_id.is_none() { Some(m.mentioned_at) } else { None });
    let mut out = Vec::new();
    let mut start = 0;
    for i in 1..=facts.len() {
        let boundary = i == facts.len() || i - start >= max || key(&facts[i]) != key(&facts[start]);
        if boundary {
            out.push(&facts[start..i]);
            start = i;
        }
    }
    out
}

fn shared(ms: &[&Memory], f: impl Fn(&Memory) -> Option<String>) -> Option<String> {
    let first = f(ms.first()?)?;
    ms.iter().all(|m| f(m).as_deref() == Some(first.as_str())).then_some(first)
}

fn time_span<'a>(ms: impl Iterator<Item = &'a Memory>) -> (Option<DateTime<Utc>>, Option<DateTime<Utc>>) {
    let mut start: Option<DateTime<Utc>> = None;
    let mut end: Option<DateTime<Utc>> = None;
    for m in ms {
        if let Some(s) = m.occurred_start {
            start = Some(start.map_or(s, |x| x.min(s)));
            let e = m.occurred_end.unwrap_or(s);
            end = Some(end.map_or(e, |x| x.max(e)));
        }
    }
    (start, end)
}

fn parse_ops(v: &Value, n_facts: usize, n_obs: usize) -> Vec<Op> {
    let Some(arr) = ["operations", "items", "observations"].iter().find_map(|k| v.get(*k).and_then(Value::as_array)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in arr {
        let Some(text) = json_str(item, "text").or_else(|| json_str(item, "observation")) else { continue };
        let kind = json_str(item, "op").or_else(|| json_str(item, "action")).unwrap_or("create").to_ascii_lowercase();
        let target = if kind == "update" {
            json_str(item, "target").or_else(|| json_str(item, "id")).and_then(|t| parse_label(t, 'O')).filter(|i| *i < n_obs)
        } else {
            None
        };
        if kind == "update" && target.is_none() {
            tracing::debug!("consolidation: update with unknown target; treating as create");
        }
        let mut facts: Vec<usize> = Vec::new();
        for l in json_strings(item.get("facts").or_else(|| item.get("evidence"))) {
            if let Some(i) = parse_label(&l, 'F').filter(|i| *i < n_facts)
                && !facts.contains(&i) {
                    facts.push(i);
                }
        }
        if facts.is_empty() {
            tracing::debug!("consolidation: operation without valid supporting facts skipped");
            continue;
        }
        let mut quotes = BTreeMap::new();
        if let Some(q) = item.get("quotes").and_then(Value::as_object) {
            for (k, v) in q {
                if let (Some(i), Some(s)) = (parse_label(k, 'F'), v.as_str())
                    && facts.contains(&i) && !s.trim().is_empty() {
                        quotes.insert(i, truncate_chars(s, 200));
                    }
            }
        }
        out.push(Op { target, text: text.to_string(), facts, quotes });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_operations() {
        let v = json!({"operations": [
            {"op": "create", "target": null, "text": "Alice likes tea", "facts": ["F1", "F9", "F2"], "quotes": {"F1": "tea", "F3": "x"}},
            {"op": "update", "target": "O1", "text": "Bob runs daily", "facts": ["F2"]},
            {"op": "update", "target": "O7", "text": "unknown target", "facts": ["F1"]},
            {"op": "create", "text": "no facts", "facts": []},
            {"op": "create", "facts": ["F1"]}
        ]});
        let ops = parse_ops(&v, 2, 1);
        assert_eq!(ops.len(), 3);
        assert_eq!(ops[0].facts, vec![0, 1]);
        assert_eq!(ops[0].quotes.len(), 1);
        assert_eq!(ops[1].target, Some(0));
        assert_eq!(ops[2].target, None);
        assert!(parse_ops(&json!({}), 2, 1).is_empty());
    }
}
