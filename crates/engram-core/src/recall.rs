//! recall: semantic + keyword + temporal + graph retrieval → RRF → rerank → token budget.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use engram_types::*;
use serde_json::{Value, json};

use crate::Engine;
use crate::fusion::{self, Fused};
use crate::util::day;

/// Result of one strategy run.
#[derive(Debug, Default)]
struct StrategyRun {
    hits: Vec<ScoredId>,
    ms: u128,
    error: Option<String>,
}

#[derive(Debug, Default)]
struct GraphSeeds {
    entities: Vec<String>,
    memories: Vec<Uuid>,
}

const STOPWORDS: &[&str] = &[
    "a", "an", "the", "and", "or", "of", "to", "in", "on", "at", "for", "with", "by", "from", "about", "is", "are",
    "was", "were", "be", "been", "do", "does", "did", "what", "who", "whom", "which", "when", "where", "why", "how",
    "i", "me", "my", "you", "your", "we", "our", "he", "she", "it", "they", "them", "his", "her", "its", "their",
    "this", "that", "these", "those", "has", "have", "had", "can", "could", "should", "would", "will", "tell", "know",
    "last", "next", "week", "month", "year", "today", "yesterday", "ago", "any", "some", "all", "there", "here",
];

/// Candidate entity names from a query: 1–3-word n-grams (longest first) that are not all stopwords.
pub(crate) fn candidate_phrases(query: &str) -> Vec<String> {
    let tokens: Vec<String> = query
        .split_whitespace()
        .map(|t| {
            let t = t.trim_matches(|c: char| !c.is_alphanumeric());
            let t = t.strip_suffix("'s").or_else(|| t.strip_suffix("’s")).unwrap_or(t);
            t.to_string()
        })
        .filter(|t| !t.is_empty())
        .collect();
    let mut out: Vec<String> = Vec::new();
    for n in (1..=3usize).rev() {
        for w in tokens.windows(n) {
            if w.iter().all(|t| STOPWORDS.contains(&t.to_lowercase().as_str())) {
                continue;
            }
            if n == 1 && w[0].chars().count() < 2 {
                continue;
            }
            // Multi-word phrases must not start/end with a stopword ("Alice and" is useless).
            if n > 1
                && (STOPWORDS.contains(&w[0].to_lowercase().as_str())
                    || STOPWORDS.contains(&w[n - 1].to_lowercase().as_str()))
            {
                continue;
            }
            let p = w.join(" ");
            if !out.iter().any(|o| o.eq_ignore_ascii_case(&p)) {
                out.push(p);
            }
        }
    }
    out.truncate(64);
    out
}

/// Results at least this similar to a higher-ranked result are dropped as near-duplicates.
const NEAR_DUPLICATE_COSINE: f32 = 0.93;

fn budget_name(b: Budget) -> &'static str {
    match b {
        Budget::Low => "low",
        Budget::Mid => "mid",
        Budget::High => "high",
    }
}

fn opt_max(a: Option<DateTime<Utc>>, b: Option<DateTime<Utc>>) -> Option<DateTime<Utc>> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.max(y)),
        (x, y) => x.or(y),
    }
}

fn opt_min(a: Option<DateTime<Utc>>, b: Option<DateTime<Utc>>) -> Option<DateTime<Utc>> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.min(y)),
        (x, y) => x.or(y),
    }
}

impl Engine {
    pub(crate) async fn recall_impl(&self, bank: &str, req: RecallRequest) -> Result<RecallResponse> {
        self.require_bank(bank).await?;
        let started = Instant::now();
        let query = req.query.trim().to_string();
        if query.is_empty() {
            return Err(Error::Invalid("recall query must not be empty".into()));
        }
        let cfg = &self.config.recall;
        let mut filter = req.filter.clone();
        if let Some(k) = &req.kinds
            && !k.is_empty() {
                filter.kinds = Some(k.clone());
            }
        let budget = req.budget.unwrap_or_default();
        let base = cfg.candidates_per_strategy.max(1);
        let n = match budget {
            Budget::Low => base.div_ceil(2),
            Budget::Mid => base,
            Budget::High => base * 2,
        }
        .max(1);
        let hops = match budget {
            Budget::Low => 1,
            Budget::Mid => cfg.graph_hops.max(1),
            Budget::High => cfg.graph_hops.max(1) + 1,
        };
        let top_k = req.top_k.unwrap_or(cfg.default_top_k).max(1);
        let max_tokens = req.max_tokens.unwrap_or(cfg.default_max_tokens);
        let reference = req.reference_time.unwrap_or_else(Utc::now);
        let time_range = engram_text::parse_time_range(&query, reference);
        let strategies: Vec<Strategy> = match &req.strategies {
            Some(s) if !s.is_empty() => s.clone(),
            _ => Strategy::ALL.to_vec(),
        };
        let run = |s: Strategy| strategies.contains(&s);
        let temporal_filter = time_range.as_ref().filter(|r| r.start.is_some() || r.end.is_some()).map(|r| {
            let mut f = filter.clone();
            f.time_start = opt_max(filter.time_start, r.start);
            f.time_end = opt_min(filter.time_end, r.end);
            f
        });
        let needs_vector = run(Strategy::Semantic) || run(Strategy::Graph) || (run(Strategy::Temporal) && temporal_filter.is_some());
        let qemb = if needs_vector { Some(self.embed_one(&query).await?) } else { None };
        let store = &self.deps.store;

        let semantic = async {
            match (&qemb, run(Strategy::Semantic)) {
                (Some(q), true) => {
                    let t = Instant::now();
                    let r = store.vector_search(bank, q, &filter, n).await;
                    Some(to_run(r, t))
                }
                _ => None,
            }
        };
        let keyword = async {
            if run(Strategy::Keyword) {
                let t = Instant::now();
                let r = store.keyword_search(bank, &query, &filter, n).await;
                Some(to_run(r, t))
            } else {
                None
            }
        };
        let temporal = async {
            match (&qemb, &temporal_filter, run(Strategy::Temporal)) {
                (Some(q), Some(tf), true) => {
                    let t = Instant::now();
                    let r = store.vector_search(bank, q, tf, n).await;
                    Some(to_run(r, t))
                }
                _ => None,
            }
        };
        let graph = async {
            match (&qemb, run(Strategy::Graph)) {
                (Some(q), true) => {
                    let t = Instant::now();
                    let r = self.graph_search(bank, &query, q, &filter, n, hops).await;
                    Some(match r {
                        Ok((hits, seeds)) => (StrategyRun { hits, ms: t.elapsed().as_millis(), error: None }, seeds),
                        Err(e) => {
                            tracing::warn!(error = %e, "graph retrieval failed");
                            (
                                StrategyRun { hits: Vec::new(), ms: t.elapsed().as_millis(), error: Some(e.to_string()) },
                                GraphSeeds::default(),
                            )
                        }
                    })
                }
                _ => None,
            }
        };
        let (sem, kw, tmp, gr) = tokio::join!(semantic, keyword, temporal, graph);
        let (gr, seeds) = match gr {
            Some((r, s)) => (Some(r), s),
            None => (None, GraphSeeds::default()),
        };

        let mut lists: Vec<(Strategy, Vec<ScoredId>)> = Vec::new();
        let mut trace_strategies = serde_json::Map::new();
        for (s, r) in [(Strategy::Semantic, sem), (Strategy::Keyword, kw), (Strategy::Temporal, tmp), (Strategy::Graph, gr)] {
            if let Some(r) = r {
                trace_strategies.insert(
                    serde_json::to_value(s).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default(),
                    json!({
                        "count": r.hits.len(),
                        "ms": r.ms as u64,
                        "top": r.hits.iter().take(5).map(|h| json!({"id": h.id, "score": h.score})).collect::<Vec<_>>(),
                        "error": r.error,
                    }),
                );
                lists.push((s, r.hits));
            }
        }

        let fused: Vec<Fused> = fusion::rrf(&lists, cfg.rrf_k);
        let fused_count = fused.len();
        let candidates: Vec<Fused> = fused.into_iter().take(cfg.rerank_top_n.max(top_k)).collect();
        let max_rrf = candidates.iter().map(|f| f.rrf).fold(0.0f32, f32::max);
        let ids: Vec<Uuid> = candidates.iter().map(|f| f.id).collect();
        let memories = store.get_memories(bank, &ids).await?;
        let mut by_id: HashMap<Uuid, Memory> = memories.into_iter().map(|m| (m.id, m)).collect();
        let mut scored: Vec<(Memory, f32, f32, Vec<StrategyHit>)> = Vec::new(); // memory, final, rrf_norm, hits
        for f in candidates {
            if let Some(m) = by_id.remove(&f.id) {
                // Defensive: never leak memories that do not match the filter.
                if !filter.matches(&m) {
                    continue;
                }
                let norm = if max_rrf > 0.0 { f.rrf / max_rrf } else { 0.0 };
                scored.push((m, norm, norm, f.hits));
            }
        }

        let mut reranked = false;
        let mut rerank_ms = 0u128;
        let mut rerank_error: Option<String> = None;
        if let Some(reranker) = self.deps.reranker.as_ref().filter(|_| req.rerank != Some(false))
            && !scored.is_empty() {
                let t = Instant::now();
                let docs: Vec<String> = scored
                    .iter()
                    .map(|(m, ..)| match m.occurred_start {
                        Some(d) => format!("[{}] {}", day(d), m.text),
                        None => m.text.clone(),
                    })
                    .collect();
                match reranker.rerank(&query, &docs).await {
                    Ok(scores) if scores.len() == scored.len() => {
                        let w = cfg.rerank_weight.clamp(0.0, 1.0);
                        for ((_, fin, norm, _), s) in scored.iter_mut().zip(scores) {
                            let s = if s.is_finite() { s.clamp(0.0, 1.0) } else { 0.0 };
                            *fin = w * s + (1.0 - w) * *norm;
                        }
                        reranked = true;
                    }
                    Ok(scores) => {
                        tracing::warn!(got = scores.len(), want = scored.len(), "reranker returned wrong number of scores; skipping rerank");
                        rerank_error = Some("score count mismatch".into());
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "rerank failed; using fused ranking");
                        rerank_error = Some(e.to_string());
                    }
                }
                rerank_ms = t.elapsed().as_millis();
            }
        // Stable sort keeps RRF order for ties.
        scored.sort_by(|a, b| b.1.total_cmp(&a.1));

        // Near-duplicate suppression: an observation that restates a fact (or two facts retained
        // from overlapping sources) should not use up two result slots. Keep the higher-ranked one.
        let mut kept_vecs: Vec<Vec<f32>> = Vec::new();
        let mut deduped = Vec::with_capacity(top_k);
        let mut suppressed = 0usize;
        for item in scored {
            if deduped.len() >= top_k {
                break;
            }
            let emb = store.get_embedding(bank, item.0.id).await.ok().flatten();
            if let Some(e) = &emb
                && kept_vecs.iter().any(|k| cosine(k, e) >= NEAR_DUPLICATE_COSINE)
            {
                suppressed += 1;
                continue;
            }
            if let Some(e) = emb {
                kept_vecs.push(e);
            }
            deduped.push(item);
        }
        let scored = deduped;

        let mut results: Vec<RecallHit> = Vec::new();
        let mut total_tokens = 0usize;
        for (m, score, _, sources) in scored {
            let t = estimate_tokens(&m.text);
            if !results.is_empty() && total_tokens + t > max_tokens {
                break;
            }
            total_tokens += t;
            results.push(RecallHit { memory: m, score, sources });
        }

        let mut entities: Vec<Entity> = Vec::new();
        if req.include_entities {
            let mut seen: HashSet<String> = HashSet::new();
            for r in &results {
                for name in &r.memory.entities {
                    if seen.insert(name.to_lowercase()) {
                        match store.find_entity(bank, name).await {
                            Ok(Some(e)) => {
                                if !entities.iter().any(|x| x.id == e.id) {
                                    entities.push(e)
                                }
                            }
                            Ok(None) => {}
                            Err(e) => tracing::warn!(error = %e, "entity lookup failed"),
                        }
                    }
                }
            }
        }

        let trace = req.trace.then(|| {
            json!({
                "query": query,
                "budget": budget_name(budget),
                "candidates_per_strategy": n,
                "graph_hops": hops,
                "strategies": Value::Object(trace_strategies),
                "graph_seeds": {"entities": seeds.entities, "memories": seeds.memories},
                "time_range": time_range,
                "fused_candidates": fused_count,
                "reranked": reranked,
                "rerank_ms": rerank_ms as u64,
                "rerank_error": rerank_error,
                "near_duplicates_suppressed": suppressed,
                "returned": results.len(),
                "total_tokens": total_tokens,
                "total_ms": started.elapsed().as_millis() as u64,
            })
        });

        Ok(RecallResponse { results, entities, time_range, total_tokens, trace })
    }

    /// Spreading activation from entities named in the query and the top semantic hits.
    async fn graph_search(
        &self,
        bank: &str,
        query: &str,
        qemb: &[f32],
        filter: &MemoryFilter,
        n: usize,
        hops: usize,
    ) -> Result<(Vec<ScoredId>, GraphSeeds)> {
        let store = &self.deps.store;
        let mut seeds = GraphSeeds::default();
        let mut entity_ids: Vec<Uuid> = Vec::new();
        for phrase in candidate_phrases(query) {
            if let Some(e) = store.find_entity(bank, &phrase).await?
                && !entity_ids.contains(&e.id) {
                    entity_ids.push(e.id);
                    seeds.entities.push(e.name);
                }
        }
        for (e, score) in store.search_entities(bank, qemb, 5).await? {
            if score >= 0.55 && !entity_ids.contains(&e.id) {
                entity_ids.push(e.id);
                seeds.entities.push(e.name);
            }
        }

        let mut activation: HashMap<Uuid, f32> = HashMap::new();
        if !entity_ids.is_empty() {
            for h in store.memories_for_entities(bank, &entity_ids, filter, n * 2).await? {
                *activation.entry(h.id).or_default() += h.score.max(1.0);
            }
        }
        for h in store.vector_search(bank, qemb, filter, 5).await? {
            if h.score > 0.0 {
                seeds.memories.push(h.id);
                *activation.entry(h.id).or_default() += h.score.min(1.0);
            }
        }

        let mut visited: HashSet<Uuid> = activation.keys().copied().collect();
        let mut frontier: HashMap<Uuid, f32> = activation.clone();
        for _hop in 0..hops {
            if frontier.is_empty() {
                break;
            }
            let ids: Vec<Uuid> = frontier.keys().copied().collect();
            let links = store.neighbors(bank, &ids, (n * 4).max(16)).await?;
            let mut next: HashMap<Uuid, f32> = HashMap::new();
            for l in links {
                let w = if l.weight.is_finite() { l.weight.clamp(0.0, 1.0) } else { 0.0 };
                for (from, to) in [(l.src, l.dst), (l.dst, l.src)] {
                    if let Some(a) = frontier.get(&from) {
                        let spread = a * 0.5 * w;
                        if spread > 1e-4 && to != from {
                            *next.entry(to).or_default() += spread;
                        }
                    }
                }
            }
            for (id, a) in &next {
                *activation.entry(*id).or_default() += a;
            }
            frontier = next.into_iter().filter(|(id, _)| visited.insert(*id)).collect();
        }

        // Neighbour expansion ignores the filter, so check every activated memory.
        let mut ranked: Vec<(Uuid, f32)> = activation.into_iter().collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        ranked.truncate((n * 4).max(n));
        let ids: Vec<Uuid> = ranked.iter().map(|(id, _)| *id).collect();
        let mut allowed: HashSet<Uuid> = HashSet::new();
        for chunk in ids.chunks(500) {
            for m in store.get_memories(bank, chunk).await? {
                if filter.matches(&m) {
                    allowed.insert(m.id);
                }
            }
        }
        let hits: Vec<ScoredId> = ranked
            .into_iter()
            .filter(|(id, _)| allowed.contains(id))
            .take(n)
            .map(|(id, score)| ScoredId { id, score })
            .collect();
        Ok((hits, seeds))
    }
}

fn to_run(r: Result<Vec<ScoredId>>, t: Instant) -> StrategyRun {
    match r {
        Ok(hits) => StrategyRun { hits, ms: t.elapsed().as_millis(), error: None },
        Err(e) => {
            tracing::warn!(error = %e, "retrieval strategy failed");
            StrategyRun { hits: Vec::new(), ms: t.elapsed().as_millis(), error: Some(e.to_string()) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phrases() {
        let p = candidate_phrases("What does Alice Smith think about the Rust guild?");
        assert!(p.contains(&"Alice Smith".to_string()));
        assert!(p.contains(&"Alice".to_string()));
        assert!(p.contains(&"Rust guild".to_string()));
        assert!(!p.iter().any(|x| x.eq_ignore_ascii_case("the")));
        let p = candidate_phrases("Bob's job?");
        assert!(p.contains(&"Bob".to_string()));
    }
}
