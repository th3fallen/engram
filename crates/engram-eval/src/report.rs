//! Aggregation and markdown rendering.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::dataset::CATEGORIES;
use crate::{RunResult, ScenarioResult};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Acc {
    pub n: usize,
    pub correct: usize,
    pub accuracy: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Lat {
    pub n: usize,
    pub mean_ms: f64,
    pub p50_ms: u64,
    pub p95_ms: u64,
    pub max_ms: u64,
}

fn lat(mut v: Vec<u64>) -> Lat {
    if v.is_empty() {
        return Lat::default();
    }
    v.sort_unstable();
    let pct = |p: f64| v[((p * (v.len() as f64 - 1.0)).round() as usize).min(v.len() - 1)];
    Lat {
        n: v.len(),
        mean_ms: v.iter().sum::<u64>() as f64 / v.len() as f64,
        p50_ms: pct(0.5),
        p95_ms: pct(0.95),
        max_ms: *v.last().unwrap(),
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Summary {
    pub overall: Acc,
    pub by_category: BTreeMap<String, Acc>,
    pub by_scenario: BTreeMap<String, Acc>,
    /// Over non-abstention questions.
    pub retrieval_hit_rate: f64,
    pub stored_hit_rate: f64,
    pub reflect_source_hit_rate: Option<f64>,
    pub retain_latency: Lat,
    pub recall_latency: Lat,
    pub answer_latency: Lat,
    pub consolidation_ms: u64,
    pub memories_by_kind: BTreeMap<String, u64>,
    pub total_memories: u64,
    pub entities: u64,
    pub links: u64,
    pub documents: u64,
    pub observations: u64,
    pub failure_causes: BTreeMap<String, usize>,
    pub errors: usize,
    /// Coverage-rank metrics of the top-50 recall with the configured reranker.
    #[serde(default)]
    pub ranking_rerank: Ranking,
    /// Same, with the reranker bypassed (fusion order).
    #[serde(default)]
    pub ranking_norerank: Ranking,
    /// Extraction calls / truncated replies / retries during ingestion (None when ingestion was skipped).
    #[serde(default)]
    pub extraction: Option<crate::llmlog::ExtractStats>,
    /// Sessions whose retain produced no memory events.
    #[serde(default)]
    pub empty_sessions: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Ranking {
    pub n: usize,
    pub hit_at_3: f64,
    pub hit_at_5: f64,
    pub hit_at_10: f64,
    pub hit_at_20: f64,
    /// Mean reciprocal coverage rank (0 when not covered within 50).
    pub mrr: f64,
}

fn ranking(ranks: &[Option<usize>]) -> Ranking {
    let n = ranks.len();
    if n == 0 {
        return Ranking::default();
    }
    let at = |k: usize| ranks.iter().filter(|r| r.is_some_and(|r| r <= k)).count() as f64 / n as f64;
    Ranking {
        n,
        hit_at_3: at(3),
        hit_at_5: at(5),
        hit_at_10: at(10),
        hit_at_20: at(20),
        mrr: ranks.iter().map(|r| r.map_or(0.0, |r| 1.0 / r as f64)).sum::<f64>() / n as f64,
    }
}

fn acc(n: usize, c: usize) -> Acc {
    Acc { n, correct: c, accuracy: if n == 0 { 0.0 } else { c as f64 / n as f64 } }
}

pub fn summarize(results: &[ScenarioResult]) -> Summary {
    let mut s = Summary::default();
    let qs: Vec<_> = results.iter().flat_map(|r| r.questions.iter()).collect();
    let correct = |it: &mut dyn Iterator<Item = &&crate::QuestionResult>| {
        let v: Vec<_> = it.collect();
        acc(v.len(), v.iter().filter(|q| q.correct == Some(true)).count())
    };
    s.overall = correct(&mut qs.iter());
    for c in CATEGORIES {
        let a = correct(&mut qs.iter().filter(|q| q.category == c));
        if a.n > 0 {
            s.by_category.insert(c.to_string(), a);
        }
    }
    for r in results {
        s.by_scenario.insert(r.id.clone(), correct(&mut r.questions.iter().collect::<Vec<_>>().iter()));
    }
    let hits: Vec<bool> = qs.iter().filter_map(|q| q.retrieval_hit).collect();
    s.retrieval_hit_rate = hits.iter().filter(|h| **h).count() as f64 / hits.len().max(1) as f64;
    let stored: Vec<bool> = qs.iter().filter_map(|q| q.stored_hit).collect();
    s.stored_hit_rate = stored.iter().filter(|h| **h).count() as f64 / stored.len().max(1) as f64;
    let rs: Vec<bool> = qs.iter().filter_map(|q| q.reflect_source_hit).collect();
    if !rs.is_empty() {
        s.reflect_source_hit_rate = Some(rs.iter().filter(|h| **h).count() as f64 / rs.len() as f64);
    }
    s.retain_latency = lat(results.iter().flat_map(|r| r.ingest.iter().map(|i| i.ms)).collect());
    s.recall_latency = lat(qs.iter().filter(|q| q.error.is_none()).map(|q| q.recall_ms).collect());
    s.answer_latency = lat(qs.iter().filter(|q| q.error.is_none()).map(|q| q.answer_ms).collect());
    s.consolidation_ms = results.iter().filter_map(|r| r.consolidation.as_ref().map(|c| c.ms)).sum();
    for r in results {
        for (k, v) in &r.stats.memories_by_kind {
            *s.memories_by_kind.entry(k.clone()).or_default() += v;
        }
        s.total_memories += r.stats.total_memories;
        s.entities += r.stats.entities;
        s.links += r.stats.links;
        s.documents += r.stats.documents;
    }
    s.observations = s.memories_by_kind.get("observation").copied().unwrap_or(0);
    for q in &qs {
        if let Some(c) = &q.auto_cause {
            *s.failure_causes.entry(c.clone()).or_default() += 1;
        }
        if q.error.is_some() || (q.correct.is_none() && !q.answer.is_empty()) {
            s.errors += 1;
        }
    }
    let ranked: Vec<_> = qs.iter().filter(|q| q.retrieval_hit.is_some()).collect();
    s.ranking_rerank = ranking(&ranked.iter().map(|q| q.coverage_rank_rerank).collect::<Vec<_>>());
    s.ranking_norerank = ranking(&ranked.iter().map(|q| q.coverage_rank_norerank).collect::<Vec<_>>());
    for r in results {
        for i in &r.ingest {
            if let Some(e) = &i.extraction {
                s.extraction.get_or_insert_with(Default::default).add(e);
            }
        }
    }
    s.empty_sessions = results.iter().flat_map(|r| r.ingest.iter()).filter(|i| i.events.is_empty()).count();
    s
}

pub fn markdown(run: &RunResult) -> String {
    let s = &run.summary;
    let a = &run.meta.args;
    let mut o = String::new();
    let _ = writeln!(o, "# engram-eval run {}\n", run.meta.started_at.format("%Y-%m-%d %H:%M UTC"));
    let _ = writeln!(
        o,
        "- answer mode: `{}`, consolidate: `{}`, llm: `{}`, judge: `{}`, embedder: `{}`, reranker: `{}`",
        a["answer"].as_str().unwrap_or("?"),
        a["consolidate"],
        run.meta.llm,
        run.meta.judge,
        run.meta.embedder,
        run.meta.reranker.as_deref().unwrap_or("none")
    );
    let _ = writeln!(o, "- db: `{}`\n", run.meta.db);
    let _ = writeln!(o, "| metric | value |\n|---|---|");
    let _ = writeln!(o, "| **overall accuracy** | **{:.1}%** ({}/{}) |", s.overall.accuracy * 100.0, s.overall.correct, s.overall.n);
    for (c, x) in &s.by_category {
        let _ = writeln!(o, "| {c} | {:.1}% ({}/{}) |", x.accuracy * 100.0, x.correct, x.n);
    }
    let _ = writeln!(o, "| retrieval hit@k (non-abstention) | {:.1}% |", s.retrieval_hit_rate * 100.0);
    let _ = writeln!(o, "| evidence stored at all | {:.1}% |", s.stored_hit_rate * 100.0);
    for (name, r) in [("reranked", &s.ranking_rerank), ("no-rerank", &s.ranking_norerank)] {
        let _ = writeln!(
            o,
            "| top-50 {name}: hit@3 / @5 / @10 / @20, MRR | {:.1}% / {:.1}% / {:.1}% / {:.1}%, {:.3} |",
            r.hit_at_3 * 100.0,
            r.hit_at_5 * 100.0,
            r.hit_at_10 * 100.0,
            r.hit_at_20 * 100.0,
            r.mrr
        );
    }
    if let Some(e) = &s.extraction {
        let _ = writeln!(
            o,
            "| extraction calls / truncated (hit max_tokens) / retried | {} / {} / {} ({} ms total) |",
            e.calls, e.truncated, e.retried, e.ms
        );
    }
    let _ = writeln!(o, "| sessions with no memory events | {} |", s.empty_sessions);
    if let Some(r) = s.reflect_source_hit_rate {
        let _ = writeln!(o, "| reflect cited-source hit | {:.1}% |", r * 100.0);
    }
    let _ = writeln!(o, "| retain latency mean / p95 | {:.0} / {} ms |", s.retain_latency.mean_ms, s.retain_latency.p95_ms);
    let _ = writeln!(o, "| recall latency mean / p95 | {:.0} / {} ms |", s.recall_latency.mean_ms, s.recall_latency.p95_ms);
    let _ = writeln!(o, "| answer latency mean / p95 | {:.0} / {} ms |", s.answer_latency.mean_ms, s.answer_latency.p95_ms);
    if s.consolidation_ms > 0 {
        let _ = writeln!(o, "| consolidation total | {} ms |", s.consolidation_ms);
    }
    let _ = writeln!(
        o,
        "| memories / entities / links / observations | {} / {} / {} / {} |",
        s.total_memories, s.entities, s.links, s.observations
    );
    let _ = writeln!(o, "| memories by kind | {:?} |", s.memories_by_kind);
    let _ = writeln!(o, "| errors | {} |\n", s.errors);

    let _ = writeln!(o, "## By scenario\n\n| scenario | accuracy |\n|---|---|");
    for (k, x) in &s.by_scenario {
        let _ = writeln!(o, "| {k} | {:.1}% ({}/{}) |", x.accuracy * 100.0, x.correct, x.n);
    }
    let _ = writeln!(o, "\n## Auto-classified failure causes\n\n| cause | count |\n|---|---|");
    for (k, v) in &s.failure_causes {
        let _ = writeln!(o, "| {k} | {v} |");
    }
    let _ = writeln!(o, "\n## Failed questions\n");
    for r in &run.scenarios {
        for q in r.questions.iter().filter(|q| q.correct != Some(true)) {
            let _ = writeln!(
                o,
                "- **{}** ({}) _{}_\n  - gold: {}\n  - answer: {}\n  - judge: {}\n  - cause: `{}`; hit@k={:?} stored={:?} rank(rerank)={:?} rank(no-rerank)={:?}",
                q.id,
                q.category,
                q.question,
                q.gold,
                q.answer.replace('\n', " "),
                q.judge_reason,
                q.auto_cause.as_deref().or(q.error.as_deref()).unwrap_or("?"),
                q.retrieval_hit,
                q.stored_hit,
                q.coverage_rank_rerank,
                q.coverage_rank_norerank
            );
        }
    }
    o
}
