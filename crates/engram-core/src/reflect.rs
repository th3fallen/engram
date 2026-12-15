//! reflect: agentic search → answer loop shaped by the bank's background and disposition;
//! forms and persists opinions.

use std::collections::HashSet;

use engram_types::*;
use serde_json::Value;

use crate::Engine;
use crate::llm_json::{JsonReply, call_json};
use crate::prompts;
use crate::util::{describe_time, format_memory_line, json_str, json_strings, parse_label, truncate_chars};

const MODEL_SIMILARITY: f32 = 0.6;
const OPINION_MERGE_SIMILARITY: f32 = 0.92;
const MAX_QUERIES_PER_ROUND: usize = 3;
const NO_ANSWER: &str = "I could not reach a conclusive answer from my memories.";

/// Memories gathered during the loop, labelled M1.. in insertion order.
#[derive(Default)]
struct Pool {
    memories: Vec<Memory>,
    seen: HashSet<Uuid>,
    tokens: usize,
}

struct ParsedOpinion {
    text: String,
    confidence: f32,
    evidence: Vec<usize>,
}

impl Engine {
    pub(crate) async fn reflect_impl(&self, bank_id: &str, req: ReflectRequest) -> Result<ReflectResponse> {
        let bank = self.require_bank(bank_id).await?;
        let query = req.query.trim().to_string();
        if query.is_empty() {
            return Err(Error::Invalid("reflect query must not be empty".into()));
        }
        let cfg = &self.config.reflect;
        let max_iterations = req.max_iterations.unwrap_or(cfg.max_iterations).clamp(1, 10);
        let max_tokens = req.max_tokens.unwrap_or(cfg.max_tokens).max(64);
        let save = req.save_opinions.unwrap_or(cfg.save_opinions);
        let reference = req.reference_time.unwrap_or_else(Utc::now);
        let budget = req.budget.unwrap_or_default();

        let qemb = self.embed_one(&query).await?;
        let models = self.relevant_mental_models(bank_id, &qemb).await;

        let mut pool = Pool::default();
        self.gather(bank_id, &query, &req.filter, budget, reference, max_tokens, &mut pool).await;

        let system = prompts::reflect_system(
            &bank.background,
            &bank.disposition,
            &describe_time(reference),
            req.response_schema.is_some(),
        );
        let schema = prompts::reflect_schema(req.response_schema.as_ref());
        let final_schema = prompts::reflect_final_schema(req.response_schema.as_ref());
        let mut queries: Vec<String> = Vec::new();
        let mut final_obj: Option<Value> = None;
        let mut fallback: Option<String> = None;

        let mut force_answer = false;
        // Answers the loop turned into a follow-up search because the model said part of the
        // question was not covered. Capped so an unanswerable question cannot eat every round.
        let mut followups = 0usize;
        // The latest answer given in a round that went on to search: used if no later round answers.
        let mut held: Option<Value> = None;
        for round in 0..max_iterations {
            let last = round + 1 == max_iterations || force_answer;
            let user = build_user_message(&query, req.context.as_deref(), &models, &pool, &queries, req.response_schema.as_ref(), last, max_iterations - round - 1);

            let llm_req = LlmRequest::new(system.clone(), user)
                .with_schema(if last { final_schema.clone() } else { schema.clone() })
                .temperature(self.config.llm.temperature);
            match call_json(self.deps.llm.as_ref(), llm_req).await? {
                JsonReply::Json(v) => {
                    let has_answer = json_str(&v, "answer").is_some();
                    let missing = missing_part(&v);
                    let mut action = json_str(&v, "action")
                        .map(str::to_ascii_lowercase)
                        .unwrap_or_else(|| if has_answer { "answer".into() } else { "search".into() });
                    let followup = action != "search" && !last && missing.is_some() && followups < MAX_FOLLOWUPS;
                    if followup {
                        action = "search".into();
                        followups += 1;
                    }
                    if action == "search" && !last {
                        let mut wanted = json_strings(v.get("queries"));
                        if wanted.iter().all(|q| q.trim().is_empty())
                            && let Some(m) = &missing
                        {
                            wanted = vec![m.clone()];
                        }
                        let new_queries: Vec<String> = wanted
                            .into_iter()
                            .map(|q| q.trim().to_string())
                            .filter(|q| !q.is_empty() && !queries.iter().any(|x| x.eq_ignore_ascii_case(q)) && !q.eq_ignore_ascii_case(&query))
                            .take(MAX_QUERIES_PER_ROUND)
                            .collect();
                        if new_queries.is_empty() && followup && has_answer {
                            // Nothing new to look for: keep the answer the model already gave.
                            final_obj = Some(v);
                            break;
                        }
                        if has_answer {
                            // Kept in case no later round produces an answer.
                            held = Some(v.clone());
                        }
                        // Nothing new to look for: the next round must answer.
                        force_answer = new_queries.is_empty();
                        for q in new_queries {
                            self.gather(bank_id, &q, &req.filter, budget, reference, max_tokens, &mut pool).await;
                            queries.push(q);
                        }
                        continue;
                    }
                    if has_answer {
                        final_obj = Some(v);
                    } else if !last {
                        // Neither an answer nor anything new to search: ask once more, as the final round.
                        force_answer = true;
                        continue;
                    } else {
                        tracing::warn!("reflect: final round produced no answer");
                    }
                    break;
                }
                JsonReply::Unparsed(raw) => {
                    tracing::warn!(reply = %truncate_chars(&raw, 200), "reflect: unparseable LLM output; using raw text as the answer");
                    if !raw.trim().is_empty() {
                        fallback = Some(raw.trim().to_string());
                    }
                    break;
                }
            }
        }

        let obj = final_obj.or(held).unwrap_or(Value::Null);
        let answer = json_str(&obj, "answer").map(str::to_string).or(fallback).unwrap_or_else(|| NO_ANSWER.to_string());
        let structured = if req.response_schema.is_some() {
            obj.get("structured").filter(|v| !v.is_null()).cloned()
        } else {
            None
        };

        // Sources: cited labels, else the top memories used.
        let mut sources: Vec<Memory> = Vec::new();
        for label in json_strings(obj.get("sources")) {
            if let Some(m) = parse_label(&label, 'M').and_then(|i| pool.memories.get(i))
                && !sources.iter().any(|s| s.id == m.id) {
                    sources.push(m.clone());
                }
        }
        if sources.is_empty() {
            sources = pool.memories.iter().take(5).cloned().collect();
        }

        // Opinions.
        let parsed = parse_opinions(obj.get("opinions"));
        let mut opinions: Vec<Memory> = Vec::new();
        for op in parsed {
            let evidence: Vec<&Memory> = op.evidence.iter().filter_map(|i| pool.memories.get(*i)).collect();
            if save {
                match self.save_opinion(bank_id, &op, &evidence, &req.filter).await {
                    Ok(m) => opinions.push(m),
                    Err(e) => tracing::warn!(error = %e, "failed to save opinion"),
                }
            } else {
                let mut m = Memory::new(bank_id, MemoryKind::Opinion, op.text.clone());
                m.confidence = Some(op.confidence);
                m.evidence = evidence.iter().map(|e| Evidence { memory_id: e.id, quote: truncate_chars(&e.text, 200) }).collect();
                m.user_id = req.filter.user_id.clone();
                m.agent_id = req.filter.agent_id.clone();
                opinions.push(m);
            }
        }

        Ok(ReflectResponse {
            answer,
            structured,
            sources,
            opinions,
            mental_models: models.iter().map(|m| m.id).collect(),
            queries,
        })
    }

    /// Up to 3 mental models whose question is similar to the query (with content).
    async fn relevant_mental_models(&self, bank: &str, qemb: &[f32]) -> Vec<MentalModel> {
        let models = match self.deps.store.list_mental_models(bank).await {
            Ok(m) => m.into_iter().filter(|m| !m.content.trim().is_empty()).collect::<Vec<_>>(),
            Err(e) => {
                tracing::warn!(error = %e, "listing mental models failed");
                return Vec::new();
            }
        };
        if models.is_empty() {
            return Vec::new();
        }
        let questions: Vec<String> = models.iter().map(|m| m.question.clone()).collect();
        let embs = match self.embed_texts(&questions).await {
            Ok(e) => e,
            Err(e) => {
                tracing::warn!(error = %e, "embedding mental model questions failed");
                return Vec::new();
            }
        };
        let mut scored: Vec<(f32, MentalModel)> = models
            .into_iter()
            .zip(embs)
            .map(|(m, e)| (cosine(qemb, &e), m))
            .filter(|(s, _)| *s >= MODEL_SIMILARITY)
            .collect();
        scored.sort_by(|a, b| b.0.total_cmp(&a.0));
        scored.into_iter().take(3).map(|(_, m)| m).collect()
    }

    #[allow(clippy::too_many_arguments)]
    async fn gather(
        &self,
        bank: &str,
        query: &str,
        filter: &MemoryFilter,
        budget: Budget,
        reference: DateTime<Utc>,
        max_tokens: usize,
        pool: &mut Pool,
    ) {
        let req = RecallRequest {
            query: query.to_string(),
            filter: filter.clone(),
            budget: Some(budget),
            reference_time: Some(reference),
            max_tokens: Some(max_tokens),
            ..Default::default()
        };
        match self.recall_impl(bank, req).await {
            Ok(resp) => {
                for hit in resp.results {
                    if pool.seen.contains(&hit.memory.id) {
                        continue;
                    }
                    let t = estimate_tokens(&hit.memory.text);
                    if !pool.memories.is_empty() && pool.tokens + t > max_tokens {
                        break;
                    }
                    pool.tokens += t;
                    pool.seen.insert(hit.memory.id);
                    pool.memories.push(hit.memory);
                }
            }
            Err(e) => tracing::warn!(error = %e, query, "reflect: recall failed"),
        }
    }

    async fn save_opinion(&self, bank: &str, op: &ParsedOpinion, evidence: &[&Memory], scope: &MemoryFilter) -> Result<Memory> {
        let store = &self.deps.store;
        let emb = self.embed_one(&op.text).await?;
        let new_evidence: Vec<Evidence> =
            evidence.iter().map(|e| Evidence { memory_id: e.id, quote: truncate_chars(&e.text, 200) }).collect();
        let mut entity_names: Vec<String> = Vec::new();
        for e in evidence {
            for n in &e.entities {
                if !entity_names.contains(n) {
                    entity_names.push(n.clone());
                }
            }
        }

        let filter = MemoryFilter {
            kinds: Some(vec![MemoryKind::Opinion]),
            user_id: scope.user_id.clone(),
            agent_id: scope.agent_id.clone(),
            ..Default::default()
        };
        let existing = match store.vector_search(bank, &emb, &filter, 1).await?.first() {
            Some(h) if h.score >= OPINION_MERGE_SIMILARITY => store.get_memory(bank, h.id).await?,
            _ => None,
        };

        if let Some(old) = existing {
            let mut merged = old.evidence.clone();
            let mut added: Vec<Uuid> = Vec::new();
            for e in &new_evidence {
                if !merged.iter().any(|x| x.memory_id == e.memory_id) {
                    merged.push(e.clone());
                    added.push(e.memory_id);
                }
            }
            let confidence = (old.confidence.unwrap_or(op.confidence) + op.confidence) / 2.0;
            for n in &old.entities {
                if !entity_names.contains(n) {
                    entity_names.push(n.clone());
                }
            }
            let entity_ids = self.entity_ids_for_names(bank, &entity_names).await;
            let text_changed = old.text != op.text;
            let patch = MemoryPatch {
                text: text_changed.then(|| op.text.clone()),
                embedding: text_changed.then(|| emb.clone()),
                confidence: Some(Some(confidence.clamp(0.0, 1.0))),
                evidence: Some(merged),
                entity_ids: Some(entity_ids),
                ..Default::default()
            };
            let updated = store.update_memory(bank, old.id, &patch).await?;
            self.history(bank, old.id, HistoryAction::Update, Some(old.text.clone()), Some(updated.text.clone()), "reflect").await;
            self.evidence_links(bank, old.id, &added).await;
            return Ok(updated);
        }

        let mut m = Memory::new(bank, MemoryKind::Opinion, op.text.clone());
        m.confidence = Some(op.confidence);
        m.evidence = new_evidence;
        m.user_id = scope.user_id.clone();
        m.agent_id = scope.agent_id.clone();
        m.consolidated = true;
        m.entities = entity_names.clone();
        let entity_ids = self.entity_ids_for_names(bank, &entity_names).await;
        store.insert_memories(&[NewMemory { memory: m.clone(), embedding: emb, entity_ids }]).await?;
        self.history(bank, m.id, HistoryAction::Add, None, Some(m.text.clone()), "reflect").await;
        let ids: Vec<Uuid> = evidence.iter().map(|e| e.id).collect();
        self.evidence_links(bank, m.id, &ids).await;
        Ok(store.get_memory(bank, m.id).await?.unwrap_or(m))
    }

    pub(crate) async fn evidence_links(&self, bank: &str, src: Uuid, dsts: &[Uuid]) {
        let links: Vec<MemoryLink> = dsts
            .iter()
            .filter(|d| **d != src)
            .map(|d| MemoryLink { src, dst: *d, kind: LinkKind::Evidence, weight: 1.0 })
            .collect();
        if links.is_empty() {
            return;
        }
        if let Err(e) = self.deps.store.add_links(bank, &links).await {
            tracing::warn!(error = %e, "failed to store evidence links");
        }
    }
}

fn parse_opinions(v: Option<&Value>) -> Vec<ParsedOpinion> {
    let Some(arr) = v.and_then(Value::as_array) else { return Vec::new() };
    let mut out: Vec<ParsedOpinion> = Vec::new();
    for item in arr {
        let (text, confidence, evidence) = match item {
            Value::String(s) => (s.trim().to_string(), 0.5, Vec::new()),
            Value::Object(_) => {
                let Some(text) = json_str(item, "text").or_else(|| json_str(item, "opinion")) else { continue };
                let confidence = item
                    .get("confidence")
                    .and_then(|c| c.as_f64().or_else(|| c.as_str().and_then(|s| s.trim().parse().ok())))
                    .map(|c| if c > 1.0 && c <= 100.0 { c / 100.0 } else { c })
                    .filter(|c| c.is_finite())
                    .unwrap_or(0.5) as f32;
                let mut ev: Vec<usize> = Vec::new();
                for l in json_strings(item.get("evidence")) {
                    if let Some(i) = parse_label(&l, 'M')
                        && !ev.contains(&i) {
                            ev.push(i);
                        }
                }
                (text.to_string(), confidence.clamp(0.0, 1.0), ev)
            }
            _ => continue,
        };
        if text.is_empty() || out.iter().any(|o| o.text == text) {
            continue;
        }
        out.push(ParsedOpinion { text, confidence, evidence });
    }
    out
}

#[allow(clippy::too_many_arguments)]
/// At most this many answers are turned into a follow-up search per reflect call.
const MAX_FOLLOWUPS: usize = 1;

/// The model's "missing" field: the part of the question the memories shown do not cover,
/// or None when it says nothing is missing.
fn missing_part(v: &Value) -> Option<String> {
    let m = json_str(v, "missing")?.trim().trim_end_matches('.');
    let lower = m.to_ascii_lowercase();
    let empty = m.is_empty()
        || ["none", "null", "nothing", "n/a", "na", "-", "no", "nothing is missing", "nothing missing"].contains(&lower.as_str());
    (!empty).then(|| m.to_string())
}

#[allow(clippy::too_many_arguments)] // one prompt, built from the loop's state
fn build_user_message(
    query: &str,
    context: Option<&str>,
    models: &[MentalModel],
    pool: &Pool,
    queries: &[String],
    schema: Option<&Value>,
    last: bool,
    rounds_left: usize,
) -> String {
    let mut s = format!("QUESTION: {query}\n");
    if let Some(c) = context.filter(|c| !c.trim().is_empty()) {
        s.push_str(&format!("ADDITIONAL CONTEXT: {}\n", c.trim()));
    }
    if !models.is_empty() {
        s.push_str("\nMENTAL MODELS (standing summaries):\n");
        for (i, m) in models.iter().enumerate() {
            s.push_str(&format!("[MM{}] {} — {}\n{}\n", i + 1, m.name, m.question, m.content.trim()));
        }
    }
    if pool.memories.is_empty() {
        s.push_str("\nMEMORIES: none found.\n");
    } else {
        s.push_str(&format!("\nMEMORIES ({}):\n", pool.memories.len()));
        for (i, m) in pool.memories.iter().enumerate() {
            s.push_str(&format_memory_line(&format!("M{}", i + 1), m));
            s.push('\n');
        }
    }
    if !queries.is_empty() {
        s.push_str(&format!("\nSEARCHES ALREADY MADE: {}\n", queries.join(" | ")));
    }
    if let Some(schema) = schema {
        s.push_str(&format!(
            "\nRESPONSE SCHEMA (\"structured\" must follow it):\n{}\n",
            serde_json::to_string(schema).unwrap_or_default()
        ));
    }
    if last {
        s.push_str("\nThis is the final round: reply with \"action\": \"answer\" now, using what you have.");
    } else {
        s.push_str(&format!(
            "\nEither answer now, or search for more memories ({rounds_left} search round(s) left). Search if \"missing\" is not null."
        ));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn opinions_parse_tolerantly() {
        let v = json!([
            {"text": "Alice is reliable", "confidence": 80, "evidence": ["M1", "M1", "M9", "x"]},
            {"text": "Alice is reliable", "confidence": 0.1},
            "plain opinion",
            {"confidence": 0.3},
            7
        ]);
        let ops = parse_opinions(Some(&v));
        assert_eq!(ops.len(), 2);
        assert!((ops[0].confidence - 0.8).abs() < 1e-6);
        assert_eq!(ops[0].evidence, vec![0, 8]);
        assert_eq!(ops[1].confidence, 0.5);
    }
}
