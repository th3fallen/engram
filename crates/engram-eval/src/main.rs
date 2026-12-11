//! engram-eval: measure memory quality of the engram engine on a real (local) model stack.
//!
//! Pipeline per scenario: retain every session (as chat messages, with its timestamp and a
//! document id) → optional consolidation → for every question: recall (retrieval metrics),
//! answer (reflect or recall + one LLM call) → LLM-as-judge → automatic failure diagnosis.

mod dataset;
mod llmlog;
mod report;
mod scoring;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use anyhow::{Context, Result, anyhow};
use chrono::{DateTime, Utc};
use clap::{Parser, ValueEnum};
use engram_core::{Engine, EngineDeps};
use engram_store::SqliteStore;
use engram_types::*;
use serde::{Deserialize, Serialize};

use crate::dataset::{KeywordGroup, Scenario, coverage_rank};

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Mode {
    /// Retain each session as one chat transcript (messages) with its timestamp and document id.
    RetainPerSession,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize)]
#[serde(rename_all = "kebab-case")]
enum AnswerMode {
    /// `engine.reflect` (agentic search + answer).
    Reflect,
    /// `engine.recall` top-k, then a single LLM answer prompt.
    RecallLlm,
    /// Retrieval only: no answer LLM and no judge (reports hit@k / MRR of the coverage rank).
    None,
}

#[derive(Debug, Parser, Serialize)]
#[command(name = "engram-eval", about = "Memory-quality evaluation harness for engram")]
struct Args {
    /// Directory with scenario *.json files.
    #[arg(long, default_value = "eval/data")]
    data: PathBuf,
    /// Engine config TOML, merged over the eval defaults (ollama/qwen3:8b, local bge-small, local jina turbo).
    #[arg(long)]
    config: Option<PathBuf>,
    #[arg(long, value_enum, default_value = "retain-per-session")]
    mode: Mode,
    #[arg(long, value_enum, default_value = "reflect")]
    answer: AnswerMode,
    /// Run consolidation (until nothing is left) after ingestion.
    #[arg(long)]
    consolidate: bool,
    /// Only these categories (comma-separated).
    #[arg(long, value_delimiter = ',')]
    filter_category: Vec<String>,
    /// Only these scenario ids (comma-separated).
    #[arg(long, value_delimiter = ',')]
    scenario: Vec<String>,
    /// Max questions per scenario.
    #[arg(long)]
    limit: Option<usize>,
    /// Results JSON (default eval/results/<timestamp>.json). A markdown report is written next to it.
    #[arg(long)]
    out: Option<PathBuf>,
    /// SQLite database path (default: a fresh temp dir). Kept after the run for inspection.
    #[arg(long)]
    db: Option<PathBuf>,
    /// Reuse the already-ingested `--db` (skip retain). Retain events are read from `<db>.ingest.json`.
    #[arg(long, requires = "db")]
    skip_ingest: bool,
    /// Memories passed to the answer LLM in recall-llm mode (and used for the retrieval-hit metric).
    #[arg(long, default_value_t = 10)]
    top_k: usize,
    /// Override the answering/extraction LLM model.
    #[arg(long)]
    llm_model: Option<String>,
    /// Judge model (same provider). Default: the engine LLM.
    #[arg(long)]
    judge_model: Option<String>,
    /// Let reflect persist opinions (off by default so questions don't influence each other).
    #[arg(long)]
    save_opinions: bool,
    /// Let the judge model think (slower, more accurate on small models).
    #[arg(long)]
    judge_thinking: bool,
    /// Append every engine LLM call (prompt + raw reply + latency) to this JSONL file.
    #[arg(long)]
    llm_log: Option<PathBuf>,
    /// Re-score an existing results JSON with the (current) judge instead of running the eval.
    #[arg(long)]
    rejudge: Option<PathBuf>,
}

// ------------------------------------------------------------------ results

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventDump {
    pub text: String,
    pub kind: MemoryKind,
    pub event: MemoryEvent,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub occurred_start: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionIngest {
    pub session_id: String,
    pub timestamp: DateTime<Utc>,
    pub ms: u64,
    pub error: Option<String>,
    pub events: Vec<EventDump>,
    /// Extraction-call stats for the whole scenario (set on its first session only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extraction: Option<llmlog::ExtractStats>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemDump {
    pub id: Uuid,
    pub kind: MemoryKind,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub occurred_start: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub occurred_end: Option<DateTime<Utc>>,
    pub mentioned_at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub document_id: Option<String>,
    pub entities: Vec<String>,
    pub proof_count: u32,
}

impl From<&Memory> for MemDump {
    fn from(m: &Memory) -> Self {
        Self {
            id: m.id,
            kind: m.kind,
            text: m.text.clone(),
            occurred_start: m.occurred_start,
            occurred_end: m.occurred_end,
            mentioned_at: m.mentioned_at,
            document_id: m.document_id.clone(),
            entities: m.entities.clone(),
            proof_count: m.proof_count,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Recalled {
    pub rank: usize,
    pub score: f32,
    pub kind: MemoryKind,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub occurred_start: Option<DateTime<Utc>>,
    pub mentioned_at: DateTime<Utc>,
    pub strategies: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuestionResult {
    pub id: String,
    pub scenario: String,
    pub category: String,
    pub question: String,
    pub gold: String,
    pub answer: String,
    pub correct: Option<bool>,
    pub judge_reason: String,
    /// Union of top-k recalled memories covers every evidence keyword group (None for abstention).
    pub retrieval_hit: Option<bool>,
    /// Some stored memory set covers the evidence keywords at all.
    pub stored_hit: Option<bool>,
    /// Coverage rank in a top-50 recall with / without the reranker.
    pub coverage_rank_rerank: Option<usize>,
    pub coverage_rank_norerank: Option<usize>,
    /// Reflect only: the cited sources cover the evidence.
    pub reflect_source_hit: Option<bool>,
    pub recall_ms: u64,
    pub answer_ms: u64,
    pub recalled: Vec<Recalled>,
    pub reflect_sources: Vec<String>,
    pub reflect_queries: Vec<String>,
    pub time_range: Option<TimeRange>,
    /// Heuristic failure cause (verify manually).
    pub auto_cause: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ConsolidationSummary {
    pub rounds: usize,
    pub ms: u64,
    pub processed: usize,
    pub created: usize,
    pub updated: usize,
    pub unchanged: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenarioResult {
    pub id: String,
    pub bank: String,
    pub reference_time: DateTime<Utc>,
    pub ingest: Vec<SessionIngest>,
    pub consolidation: Option<ConsolidationSummary>,
    pub stats: BankStats,
    pub memories: Vec<MemDump>,
    pub questions: Vec<QuestionResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunMeta {
    pub started_at: DateTime<Utc>,
    pub finished_at: DateTime<Utc>,
    pub args: serde_json::Value,
    pub llm: String,
    pub judge: String,
    pub embedder: String,
    pub reranker: Option<String>,
    pub db: String,
    pub config: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunResult {
    pub meta: RunMeta,
    pub summary: report::Summary,
    pub scenarios: Vec<ScenarioResult>,
}

// ------------------------------------------------------------------ config

fn eval_default_config(models_dir: &Path) -> Config {
    let d = Config::default();
    Config {
        data_dir: models_dir.parent().unwrap_or(models_dir).to_path_buf(),
        llm: LlmConfig { provider: "ollama".into(), model: "qwen3:8b".into(), disable_thinking: true, ..d.llm },
        embedding: EmbeddingConfig { provider: "local".into(), model: "BAAI/bge-small-en-v1.5".into(), ..d.embedding },
        reranker: RerankerConfig { provider: "local".into(), model: "jinaai/jina-reranker-v1-turbo-en".into(), ..d.reranker },
        server: ServerConfig { worker_interval_secs: 0, ..d.server },
        ..d
    }
}

fn merge(base: &mut toml::Value, over: toml::Value) {
    match (base, over) {
        (toml::Value::Table(b), toml::Value::Table(o)) => {
            for (k, v) in o {
                match b.get_mut(&k) {
                    Some(bv) => merge(bv, v),
                    None => {
                        b.insert(k, v);
                    }
                }
            }
        }
        (b, o) => *b = o,
    }
}

fn load_config(args: &Args, models_dir: &Path) -> Result<Config> {
    let mut cfg = eval_default_config(models_dir);
    if let Some(p) = &args.config {
        let text = std::fs::read_to_string(p).with_context(|| format!("reading {}", p.display()))?;
        let over: toml::Value = toml::from_str(&text).with_context(|| format!("parsing {}", p.display()))?;
        let mut base = toml::Value::try_from(&cfg)?;
        merge(&mut base, over);
        cfg = base.try_into().context("invalid merged config")?;
    }
    if let Some(m) = &args.llm_model {
        cfg.llm.model = m.clone();
    }
    Ok(cfg)
}

// ------------------------------------------------------------------ main

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "warn,engram_eval=info".into()),
        )
        .with_writer(std::io::stderr)
        .init();
    let args = Args::parse();
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    rt.block_on(run(args))
}

fn bank_id(s: &Scenario) -> String {
    format!("eval-{}", s.id)
}

fn build_judge(args: &Args, cfg: &Config) -> Result<Arc<dyn Llm>> {
    let mut jc = cfg.llm.clone();
    if let Some(m) = &args.judge_model {
        jc.model = m.clone();
    }
    if args.judge_thinking {
        jc.disable_thinking = false;
        jc.max_tokens = jc.max_tokens.max(8192);
    }
    engram_providers::build_llm(&jc).map_err(|e| anyhow!("judge llm: {e}"))
}

async fn rejudge(args: &Args, cfg: &Config, path: &Path) -> Result<()> {
    let judge_llm = build_judge(args, cfg)?;
    let mut run: RunResult = serde_json::from_str(&std::fs::read_to_string(path)?)?;
    let mut flips = 0;
    for s in &mut run.scenarios {
        let ingest = s.ingest.clone();
        for q in &mut s.questions {
            if q.error.is_some() {
                continue;
            }
            if let Some(g) = gold_for(&args.data, &s.id, &q.id) {
                q.gold = g;
            }
            let (c, reason) = scoring::judge(judge_llm.as_ref(), &q.category, &q.question, &q.gold, &q.answer).await;
            if c != q.correct {
                flips += 1;
                tracing::info!(id = %q.id, old = ?q.correct, new = ?c, %reason, "verdict changed");
            }
            q.correct = c;
            q.judge_reason = reason;
            let groups = groups_for(&args.data, &s.id, &q.id);
            q.auto_cause = (q.correct == Some(false)).then(|| diagnose(q, &groups, &ingest));
        }
    }
    run.meta.judge = judge_llm.name() + if args.judge_thinking { " (thinking)" } else { "" };
    run.summary = report::summarize(&run.scenarios);
    let out = args.out.clone().unwrap_or_else(|| path.with_extension("rejudged.json"));
    std::fs::write(&out, serde_json::to_string_pretty(&run)?)?;
    let md = report::markdown(&run);
    std::fs::write(out.with_extension("md"), &md)?;
    println!("{md}");
    eprintln!("verdicts changed: {flips}
results: {}", out.display());
    Ok(())
}

fn gold_for(data: &Path, scenario: &str, qid: &str) -> Option<String> {
    dataset::load_dir(data)
        .ok()?
        .into_iter()
        .find(|s| s.id == scenario)?
        .questions
        .into_iter()
        .find(|q| q.id == qid)
        .map(|q| q.answer)
}

fn groups_for(data: &Path, scenario: &str, qid: &str) -> Vec<KeywordGroup> {
    dataset::load_dir(data)
        .ok()
        .and_then(|v| v.into_iter().find(|s| s.id == scenario))
        .and_then(|s| s.questions.into_iter().find(|q| q.id == qid))
        .map(|q| q.evidence_keywords)
        .unwrap_or_default()
}

async fn run(args: Args) -> Result<()> {
    let started_at = Utc::now();
    let stamp = started_at.format("%Y%m%dT%H%M%SZ").to_string();
    let models_dir = args.data.join(".models");
    std::fs::create_dir_all(&models_dir)?;
    let cfg = load_config(&args, &models_dir)?;
    if let Some(p) = args.rejudge.clone() {
        return rejudge(&args, &cfg, &p).await;
    }

    let mut scenarios = dataset::load_dir(&args.data)?;
    if !args.scenario.is_empty() {
        scenarios.retain(|s| args.scenario.contains(&s.id));
    }
    for s in &mut scenarios {
        if !args.filter_category.is_empty() {
            s.questions.retain(|q| args.filter_category.contains(&q.category));
        }
        if let Some(l) = args.limit {
            s.questions.truncate(l);
        }
    }

    let db_path = match &args.db {
        Some(p) => p.clone(),
        None => std::env::temp_dir().join(format!("engram-eval-{stamp}")).join("engram.db"),
    };
    if !args.skip_ingest && db_path.exists() {
        return Err(anyhow!("{} already exists; pass --skip-ingest to reuse it or choose another --db", db_path.display()));
    }
    let store = SqliteStore::open(&db_path).map_err(|e| anyhow!("opening store: {e}"))?;
    let llm = engram_providers::build_llm(&cfg.llm).map_err(|e| anyhow!("llm: {e}"))?;
    let (llm, extract_counters) = llmlog::LoggingLlm::wrap(llm, args.llm_log.clone(), cfg.llm.temperature, cfg.llm.max_tokens)?;
    let embedder = engram_providers::build_embedder(&cfg.embedding, &models_dir).map_err(|e| anyhow!("embedder: {e}"))?;
    let reranker = engram_providers::build_reranker(&cfg.reranker, &models_dir, Some(llm.clone()))
        .map_err(|e| anyhow!("reranker: {e}"))?;
    let judge_llm = build_judge(&args, &cfg)?;
    let meta_names = (llm.name(), judge_llm.name(), embedder.name(), reranker.as_ref().map(|r| r.name()));
    let engine = Engine::new(
        EngineDeps { store: Arc::new(store), llm: llm.clone(), embedder, reranker },
        cfg.clone(),
    );
    tracing::info!(db = %db_path.display(), llm = %meta_names.0, "engram-eval starting");

    let ingest_sidecar = PathBuf::from(format!("{}.ingest.json", db_path.display()));
    let mut prior_ingest: std::collections::HashMap<String, Vec<SessionIngest>> = if args.skip_ingest {
        std::fs::read_to_string(&ingest_sidecar)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    } else {
        Default::default()
    };

    let mut results: Vec<ScenarioResult> = Vec::new();
    for s in &scenarios {
        let bank = bank_id(s);
        let ingest = if args.skip_ingest {
            engine.get_bank(&bank).await.map_err(|e| anyhow!("--skip-ingest but bank {bank} missing: {e}"))?;
            prior_ingest.remove(&s.id).unwrap_or_default()
        } else {
            let before = extract_counters.snapshot();
            let mut v = ingest_scenario(&engine, s, &bank).await?;
            if let Some(first) = v.first_mut() {
                // Per-scenario extraction stats ride on the first session record.
                first.extraction = Some(extract_counters.snapshot().minus(before));
            }
            let mut all: std::collections::HashMap<String, Vec<SessionIngest>> = std::fs::read_to_string(&ingest_sidecar)
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or_default();
            all.insert(s.id.clone(), v.clone());
            std::fs::write(&ingest_sidecar, serde_json::to_string_pretty(&all)?)?;
            v
        };
        let consolidation = if args.consolidate { Some(consolidate(&engine, &bank).await?) } else { None };
        let stats = engine.get_bank(&bank).await.map_err(|e| anyhow!("{e}"))?.stats;
        let memories: Vec<Memory> = engine
            .list_memories(&bank, MemoryFilter::default(), None, Page::all())
            .await
            .map_err(|e| anyhow!("{e}"))?
            .memories;
        tracing::info!(scenario = %s.id, memories = stats.total_memories, entities = stats.entities, links = stats.links, "bank ready");

        let mut qres = Vec::new();
        for (qi, q) in s.questions.iter().enumerate() {
            let r = answer_question(&engine, judge_llm.as_ref(), &args, s, &bank, q, &memories, &ingest).await;
            tracing::info!(
                "[{}/{}] {} {:<20} correct={:?} hit={:?} cause={:?}",
                qi + 1,
                s.questions.len(),
                q.id,
                q.category,
                r.correct,
                r.retrieval_hit,
                r.auto_cause
            );
            qres.push(r);
        }
        results.push(ScenarioResult {
            id: s.id.clone(),
            bank,
            reference_time: s.reference_time(),
            ingest,
            consolidation,
            stats,
            memories: memories.iter().map(MemDump::from).collect(),
            questions: qres,
        });
    }

    let summary = report::summarize(&results);
    let out = args.out.clone().unwrap_or_else(|| PathBuf::from(format!("eval/results/{stamp}.json")));
    if let Some(p) = out.parent() {
        std::fs::create_dir_all(p)?;
    }
    let meta = RunMeta {
        started_at,
        finished_at: Utc::now(),
        args: serde_json::to_value(&args)?,
        llm: meta_names.0,
        judge: meta_names.1 + if args.judge_thinking { " (thinking)" } else { "" },
        embedder: meta_names.2,
        reranker: meta_names.3,
        db: db_path.display().to_string(),
        config: serde_json::to_value(cfg.redacted())?,
    };
    let run = RunResult { meta, summary, scenarios: results };
    std::fs::write(&out, serde_json::to_string_pretty(&run)?)?;
    let md = report::markdown(&run);
    let md_path = out.with_extension("md");
    std::fs::write(&md_path, &md)?;
    println!("{md}");
    eprintln!("results: {}\nreport:  {}\ndb:      {}", out.display(), md_path.display(), db_path.display());
    Ok(())
}

async fn ingest_scenario(engine: &Engine, s: &Scenario, bank: &str) -> Result<Vec<SessionIngest>> {
    let background = s.background.clone().unwrap_or_else(|| {
        format!("I am the personal AI assistant of {}. I remember what {} tells me across our chats.", s.user_name, s.user_name)
    });
    engine
        .upsert_bank(bank, BankUpsert { name: Some(s.user_name.clone()), background: Some(background), ..Default::default() })
        .await
        .map_err(|e| anyhow!("{e}"))?;
    let mut out = Vec::new();
    for sess in &s.sessions {
        let messages: Vec<ChatMessage> = sess
            .turns
            .iter()
            .map(|t| {
                let mut m = if t.role == "user" { ChatMessage::user(&t.content) } else { ChatMessage::assistant(&t.content) };
                m.name = Some(t.name.clone().unwrap_or_else(|| if t.role == "user" { s.user_name.clone() } else { "Assistant".into() }));
                m
            })
            .collect();
        let req = RetainRequest {
            messages: Some(messages),
            timestamp: Some(sess.timestamp),
            document_id: Some(format!("{}-{}", s.id, sess.id)),
            context: Some(s.session_context.clone().unwrap_or_else(|| format!("chat session between {} and their AI assistant", s.user_name))),
            ..Default::default()
        };
        let t = Instant::now();
        let r = engine.retain(bank, req).await;
        let ms = t.elapsed().as_millis() as u64;
        let (events, error) = match r {
            Ok(resp) => (
                resp.memories
                    .iter()
                    .map(|m| EventDump { text: m.text.clone(), kind: m.kind, event: m.event, occurred_start: m.occurred_start })
                    .collect::<Vec<_>>(),
                None,
            ),
            Err(e) => (Vec::new(), Some(e.to_string())),
        };
        tracing::info!(scenario = %s.id, session = %sess.id, ms, facts = events.len(), error = ?error, "retained");
        out.push(SessionIngest { session_id: sess.id.clone(), timestamp: sess.timestamp, ms, error, events, extraction: None });
    }
    Ok(out)
}

async fn consolidate(engine: &Engine, bank: &str) -> Result<ConsolidationSummary> {
    let mut sum = ConsolidationSummary::default();
    let t = Instant::now();
    for _ in 0..50 {
        let r = engine.consolidate(bank).await.map_err(|e| anyhow!("consolidate: {e}"))?;
        sum.rounds += 1;
        sum.processed += r.processed;
        sum.created += r.created;
        sum.updated += r.updated;
        sum.unchanged += r.unchanged;
        if r.processed == 0 {
            break;
        }
    }
    sum.ms = t.elapsed().as_millis() as u64;
    tracing::info!(bank, ?sum, "consolidated");
    Ok(sum)
}

fn recall_req(q: &str, top_k: usize, reference: DateTime<Utc>, rerank: bool) -> RecallRequest {
    RecallRequest {
        query: q.to_string(),
        top_k: Some(top_k),
        reference_time: Some(reference),
        rerank: Some(rerank),
        ..Default::default()
    }
}

fn recalled_dump(resp: &RecallResponse) -> Vec<Recalled> {
    resp.results
        .iter()
        .enumerate()
        .map(|(i, h)| Recalled {
            rank: i + 1,
            score: h.score,
            kind: h.memory.kind,
            text: h.memory.text.clone(),
            occurred_start: h.memory.occurred_start,
            mentioned_at: h.memory.mentioned_at,
            strategies: h
                .sources
                .iter()
                .map(|s| format!("{}#{}", serde_json::to_value(s.strategy).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default(), s.rank))
                .collect(),
        })
        .collect()
}

fn texts(resp: &RecallResponse) -> Vec<String> {
    resp.results.iter().map(|h| h.memory.text.clone()).collect()
}

#[allow(clippy::too_many_arguments)]
async fn answer_question(
    engine: &Engine,
    judge_llm: &dyn Llm,
    args: &Args,
    s: &Scenario,
    bank: &str,
    q: &dataset::Question,
    memories: &[Memory],
    ingest: &[SessionIngest],
) -> QuestionResult {
    let reference = s.reference_time();
    let groups: &[KeywordGroup] = &q.evidence_keywords;
    let mut r = QuestionResult {
        id: q.id.clone(),
        scenario: s.id.clone(),
        category: q.category.clone(),
        question: q.question.clone(),
        gold: q.answer.clone(),
        answer: String::new(),
        correct: None,
        judge_reason: String::new(),
        retrieval_hit: None,
        stored_hit: None,
        coverage_rank_rerank: None,
        coverage_rank_norerank: None,
        reflect_source_hit: None,
        recall_ms: 0,
        answer_ms: 0,
        recalled: Vec::new(),
        reflect_sources: Vec::new(),
        reflect_queries: Vec::new(),
        time_range: None,
        auto_cause: None,
        error: None,
    };

    // Primary recall (timed): the retrieval metric and the recall-llm context.
    let t = Instant::now();
    let primary = engine.recall(bank, recall_req(&q.question, args.top_k, reference, true)).await;
    r.recall_ms = t.elapsed().as_millis() as u64;
    let primary = match primary {
        Ok(p) => p,
        Err(e) => {
            r.error = Some(format!("recall: {e}"));
            return r;
        }
    };
    r.recalled = recalled_dump(&primary);
    r.time_range = primary.time_range.clone();

    // Diagnostics: deeper recall with / without the reranker; what's stored at all.
    if !groups.is_empty() {
        r.retrieval_hit = Some(coverage_rank(groups, &texts(&primary)).is_some());
        let mem_texts: Vec<String> = memories.iter().map(|m| m.text.clone()).collect();
        r.stored_hit = Some(coverage_rank(groups, &mem_texts).is_some());
        if let Ok(d) = engine.recall(bank, recall_req(&q.question, 50, reference, true)).await {
            r.coverage_rank_rerank = coverage_rank(groups, &texts(&d));
        }
        if let Ok(d) = engine.recall(bank, recall_req(&q.question, 50, reference, false)).await {
            r.coverage_rank_norerank = coverage_rank(groups, &texts(&d));
        }
    }

    // Answer.
    let t = Instant::now();
    match args.answer {
        AnswerMode::RecallLlm => {
            let mems: Vec<Memory> = primary.results.iter().map(|h| h.memory.clone()).collect();
            match engine.deps.llm.complete(&scoring::answer_request(&q.question, &mems, reference)).await {
                Ok(resp) => r.answer = resp.text.trim().to_string(),
                Err(e) => r.error = Some(format!("answer llm: {e}")),
            }
        }
        AnswerMode::Reflect => {
            let req = ReflectRequest {
                query: q.question.clone(),
                reference_time: Some(reference),
                save_opinions: Some(args.save_opinions),
                ..Default::default()
            };
            match engine.reflect(bank, req).await {
                Ok(resp) => {
                    r.answer = resp.answer.trim().to_string();
                    r.reflect_sources = resp.sources.iter().map(|m| m.text.clone()).collect();
                    r.reflect_queries = resp.queries.clone();
                    if !groups.is_empty() {
                        r.reflect_source_hit = Some(coverage_rank(groups, &r.reflect_sources).is_some());
                    }
                }
                Err(e) => r.error = Some(format!("reflect: {e}")),
            }
        }
        AnswerMode::None => return r,
    }
    r.answer_ms = t.elapsed().as_millis() as u64;
    if r.error.is_some() {
        return r;
    }

    let (correct, reason) = scoring::judge(judge_llm, &q.category, &q.question, &q.answer, &r.answer).await;
    r.correct = correct;
    r.judge_reason = reason;
    if r.correct == Some(false) {
        r.auto_cause = Some(diagnose(&r, groups, ingest));
    }
    r
}

/// Heuristic first-pass failure classification (verified by hand in the report).
fn diagnose(r: &QuestionResult, groups: &[KeywordGroup], ingest: &[SessionIngest]) -> String {
    if r.category == "abstention" {
        return "hallucinated_answer".into();
    }
    if r.stored_hit == Some(false) {
        // Was a matching fact extracted but dropped as a duplicate?
        let noop_texts: Vec<String> = ingest
            .iter()
            .flat_map(|s| s.events.iter())
            .filter(|e| e.event == MemoryEvent::Noop)
            .map(|e| e.text.clone())
            .collect();
        let extracted: Vec<String> = ingest.iter().flat_map(|s| s.events.iter()).map(|e| e.text.clone()).collect();
        if coverage_rank(groups, &extracted).is_some() && !noop_texts.is_empty() {
            return "dedup_dropped_or_replaced".into();
        }
        return "extraction_missed".into();
    }
    if r.retrieval_hit == Some(true) {
        return "answer_reasoning".into();
    }
    match (r.coverage_rank_rerank, r.coverage_rank_norerank) {
        (_, Some(n)) if n <= 10 => "reranker_misordered".into(),
        (Some(_), _) | (None, Some(_)) => "ranked_too_low".into(),
        (None, None) => "retrieval_missed".into(),
    }
}
