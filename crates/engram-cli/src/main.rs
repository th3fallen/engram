//! `engram` — one binary for the server, stdio MCP and a CLI over the memory engine.
//!
//! Without `--url` / `ENGRAM_URL` commands run against an embedded engine over the local data
//! dir; with it they talk to a running `engram serve` over HTTP.

mod backend;
mod render;

use std::io::{IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, anyhow, bail};
use clap::{Args, Parser, Subcommand};
use engram_client::{EngramClient, MemoryQuery};
use engram_types::*;
use serde::Serialize;
use serde_json::json;

use crate::backend::Backend;

// ===================================================================== CLI

#[derive(Parser, Debug)]
#[command(name = "engram", version, about = "engram — long-term memory for AI agents", propagate_version = true)]
struct Cli {
    /// Talk to a running engram server at this URL instead of the local data dir.
    #[arg(long, env = "ENGRAM_URL", global = true)]
    url: Option<String>,
    /// API key for the server (sent as `Authorization: Bearer`); for `serve`, the key to require.
    #[arg(long, env = "ENGRAM_API_KEY", global = true, hide_env_values = true)]
    api_key: Option<String>,
    /// Config file (default: $ENGRAM_CONFIG, ./engram.toml, <data_dir>/engram.toml).
    #[arg(long, global = true, value_name = "PATH")]
    config: Option<PathBuf>,
    /// Data directory (database, local models); overrides the config's `data_dir`.
    #[arg(long, global = true, value_name = "DIR")]
    data_dir: Option<PathBuf>,
    /// Print raw JSON responses.
    #[arg(long, global = true)]
    json: bool,
    /// More logging on stderr (-v info, -vv debug, -vvv trace). RUST_LOG overrides.
    #[arg(short, long, action = clap::ArgAction::Count, global = true)]
    verbose: u8,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Run the HTTP server (REST, mem0-compatible API, MCP, web UI, background worker).
    Serve(ServeArgs),
    /// Serve MCP over stdio (for Claude Code, Cursor, …).
    Mcp {
        /// Bank the MCP tools operate on.
        #[arg(long, default_value = "default")]
        bank: String,
    },
    /// Write a starter config to <data_dir>/engram.toml.
    Init {
        /// LLM provider (ollama, openai, anthropic, gemini, groq, … or mock).
        #[arg(long, default_value = "ollama")]
        provider: String,
        /// LLM model (default: a sensible model for the provider).
        #[arg(long)]
        model: Option<String>,
        /// Overwrite an existing config file.
        #[arg(long)]
        force: bool,
    },
    /// Print the effective configuration as TOML (secrets masked).
    Config {
        /// Show API keys instead of `***` (local mode only).
        #[arg(long)]
        show_secrets: bool,
    },
    /// Manage memory banks.
    #[command(subcommand)]
    Banks(BanksCmd),
    /// Store memories extracted from text (TEXT, --file, or stdin).
    Retain(RetainArgs),
    /// Retrieve memories relevant to a query.
    Recall(RecallArgs),
    /// Answer a question by reasoning over memories.
    Reflect(ReflectArgs),
    /// Browse and edit individual memories.
    #[command(subcommand)]
    Memories(MemoriesCmd),
    /// Browse entities.
    #[command(subcommand)]
    Entities(EntitiesCmd),
    /// Browse retained source documents.
    #[command(subcommand)]
    Documents(DocumentsCmd),
    /// Mental models: standing questions kept up to date.
    #[command(subcommand)]
    Models(ModelsCmd),
    /// Consolidate facts into observations for a bank now.
    Consolidate { bank: String },
    /// Background worker operations.
    #[command(subcommand)]
    Worker(WorkerCmd),
}

#[derive(Args, Debug)]
struct ServeArgs {
    #[arg(long)]
    host: Option<String>,
    #[arg(long)]
    port: Option<u16>,
    /// Don't serve the web UI.
    #[arg(long)]
    no_ui: bool,
    /// Don't run the background worker (consolidation, mental-model refresh).
    #[arg(long)]
    no_worker: bool,
}

#[derive(Args, Debug, Default)]
struct BankFields {
    /// Display name.
    #[arg(long)]
    name: Option<String>,
    /// Mission / persona / background used by reflect.
    #[arg(long)]
    background: Option<String>,
    /// 1-5
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=5))]
    skepticism: Option<u8>,
    /// 1-5
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=5))]
    literalism: Option<u8>,
    /// 1-5
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=5))]
    empathy: Option<u8>,
}

impl BankFields {
    fn has_disposition(&self) -> bool {
        self.skepticism.is_some() || self.literalism.is_some() || self.empathy.is_some()
    }
    fn is_empty(&self) -> bool {
        self.name.is_none() && self.background.is_none() && !self.has_disposition()
    }
    fn upsert(&self, current: Disposition) -> BankUpsert {
        BankUpsert {
            id: None,
            name: self.name.clone(),
            background: self.background.clone(),
            disposition: self.has_disposition().then(|| Disposition {
                skepticism: self.skepticism.unwrap_or(current.skepticism),
                literalism: self.literalism.unwrap_or(current.literalism),
                empathy: self.empathy.unwrap_or(current.empathy),
            }),
            metadata: None,
        }
    }
}

#[derive(Subcommand, Debug)]
enum BanksCmd {
    /// List banks.
    List,
    /// Show a bank and its statistics.
    Show { id: String },
    /// Create (or update) a bank.
    Create {
        id: String,
        #[command(flatten)]
        fields: BankFields,
    },
    /// Update an existing bank.
    Update {
        id: String,
        #[command(flatten)]
        fields: BankFields,
    },
    /// Delete a bank and everything in it.
    Delete {
        id: String,
        /// Don't ask for confirmation.
        #[arg(long, short)]
        yes: bool,
    },
}

#[derive(Args, Debug)]
struct RetainArgs {
    bank: String,
    /// Text to retain; `-` (or omitted with piped stdin) reads stdin.
    text: Option<String>,
    /// Read the content from a file.
    #[arg(long, short, conflicts_with = "text")]
    file: Option<PathBuf>,
    /// Where/why this content came from.
    #[arg(long)]
    context: Option<String>,
    /// When the content was produced: RFC 3339 or YYYY-MM-DD.
    #[arg(long, value_parser = parse_timestamp)]
    timestamp: Option<DateTime<Utc>>,
    /// Stable source id (re-retaining replaces its memories).
    #[arg(long)]
    document_id: Option<String>,
    #[arg(long)]
    user_id: Option<String>,
    #[arg(long)]
    agent_id: Option<String>,
    /// Tag (repeatable or comma-separated).
    #[arg(long = "tag", value_delimiter = ',')]
    tags: Vec<String>,
    /// Store the text verbatim as one memory (no LLM extraction).
    #[arg(long)]
    no_infer: bool,
    /// Memory kind for --no-infer (world, experience, observation, opinion).
    #[arg(long, value_parser = parse_kind)]
    kind: Option<MemoryKind>,
}

#[derive(Args, Debug)]
struct RecallArgs {
    bank: String,
    query: String,
    #[arg(long, short = 'k')]
    top_k: Option<usize>,
    #[arg(long)]
    max_tokens: Option<usize>,
    /// Restrict to kinds (repeatable or comma-separated).
    #[arg(long = "kind", value_delimiter = ',', value_parser = parse_kind)]
    kinds: Vec<MemoryKind>,
    /// Strategies: semantic, keyword, graph, temporal (repeatable or comma-separated).
    #[arg(long = "strategy", value_delimiter = ',', value_parser = parse_strategy)]
    strategies: Vec<Strategy>,
    /// Skip the cross-encoder reranker.
    #[arg(long)]
    no_rerank: bool,
    /// low | mid | high
    #[arg(long, value_parser = parse_budget)]
    budget: Option<Budget>,
    #[arg(long)]
    user_id: Option<String>,
    /// Tag filter (any-of; repeatable or comma-separated).
    #[arg(long = "tag", value_delimiter = ',')]
    tags: Vec<String>,
    /// Include per-stage diagnostics.
    #[arg(long)]
    trace: bool,
}

#[derive(Args, Debug)]
struct ReflectArgs {
    bank: String,
    query: String,
    /// Extra situational context (not stored).
    #[arg(long)]
    context: Option<String>,
    /// Don't persist opinions formed while answering.
    #[arg(long)]
    no_save_opinions: bool,
    #[arg(long)]
    max_iterations: Option<usize>,
    /// low | mid | high
    #[arg(long, value_parser = parse_budget)]
    budget: Option<Budget>,
}

#[derive(Args, Debug, Default)]
struct FilterArgs {
    /// Kind (repeatable or comma-separated).
    #[arg(long = "kind", value_delimiter = ',', value_parser = parse_kind)]
    kinds: Vec<MemoryKind>,
    #[arg(long)]
    user_id: Option<String>,
    #[arg(long)]
    agent_id: Option<String>,
    #[arg(long)]
    run_id: Option<String>,
    #[arg(long)]
    document_id: Option<String>,
    /// Tag (any-of; repeatable or comma-separated).
    #[arg(long = "tag", value_delimiter = ',')]
    tags: Vec<String>,
}

impl FilterArgs {
    fn query(&self) -> MemoryQuery {
        MemoryQuery {
            kinds: (!self.kinds.is_empty()).then(|| self.kinds.clone()),
            user_id: self.user_id.clone(),
            agent_id: self.agent_id.clone(),
            run_id: self.run_id.clone(),
            document_id: self.document_id.clone(),
            tags: (!self.tags.is_empty()).then(|| self.tags.clone()),
            ..Default::default()
        }
    }
}

#[derive(Subcommand, Debug)]
enum MemoriesCmd {
    /// List memories (newest first) with optional filters / keyword search.
    List {
        bank: String,
        #[command(flatten)]
        filter: FilterArgs,
        /// Keyword search.
        #[arg(long, short)]
        query: Option<String>,
        #[arg(long, default_value_t = 50)]
        limit: usize,
        #[arg(long, default_value_t = 0)]
        offset: usize,
    },
    /// Show one memory.
    Get { bank: String, id: Uuid },
    /// Edit a memory's text and/or tags.
    Update {
        bank: String,
        id: Uuid,
        #[arg(long)]
        text: Option<String>,
        /// Replace tags (repeatable or comma-separated).
        #[arg(long = "tag", value_delimiter = ',')]
        tags: Option<Vec<String>>,
    },
    /// Delete one memory.
    Delete {
        bank: String,
        id: Uuid,
        #[arg(long, short)]
        yes: bool,
    },
    /// Delete every memory matching the filters (or --all).
    DeleteAll {
        bank: String,
        #[command(flatten)]
        filter: FilterArgs,
        /// Delete everything in the bank when no filter is given.
        #[arg(long)]
        all: bool,
        #[arg(long, short)]
        yes: bool,
    },
    /// Show a memory's change history.
    History { bank: String, id: Uuid },
}

#[derive(Subcommand, Debug)]
enum EntitiesCmd {
    /// List entities.
    List {
        bank: String,
        /// Name search.
        #[arg(long, short)]
        query: Option<String>,
        #[arg(long)]
        limit: Option<usize>,
        #[arg(long)]
        offset: Option<usize>,
    },
    /// Show an entity, its memories and related entities.
    Show { bank: String, id: Uuid },
}

#[derive(Subcommand, Debug)]
enum DocumentsCmd {
    /// List documents.
    List {
        bank: String,
        #[arg(long)]
        limit: Option<usize>,
        #[arg(long)]
        offset: Option<usize>,
    },
    /// Show a document and the memories derived from it.
    Show { bank: String, id: String },
    /// Delete a document and its memories.
    Delete {
        bank: String,
        id: String,
        #[arg(long, short)]
        yes: bool,
    },
    /// Run fact extraction again on stored documents, replacing their memories (picks up
    /// prompt and model improvements). Edits made to those memories are lost.
    Reprocess {
        bank: String,
        /// Document id; omit with --all to reprocess every document in the bank.
        #[arg(required_unless_present = "all", conflicts_with = "all")]
        id: Option<String>,
        #[arg(long)]
        all: bool,
        #[arg(long, short)]
        yes: bool,
    },
}

#[derive(Subcommand, Debug)]
enum ModelsCmd {
    /// List mental models.
    List { bank: String },
    /// Create a mental model (its content is generated immediately).
    Create {
        bank: String,
        #[arg(long)]
        name: String,
        #[arg(long)]
        question: String,
        /// Don't refresh automatically in the background.
        #[arg(long)]
        no_auto_refresh: bool,
    },
    /// Show a mental model.
    Show { bank: String, id: Uuid },
    /// Regenerate a mental model now.
    Refresh { bank: String, id: Uuid },
    /// Delete a mental model.
    Delete {
        bank: String,
        id: Uuid,
        #[arg(long, short)]
        yes: bool,
    },
}

#[derive(Subcommand, Debug)]
enum WorkerCmd {
    /// Run one background tick (consolidation + mental-model refresh) over all banks.
    RunOnce,
}

// ============================================================ value parsers

fn parse_kind(s: &str) -> Result<MemoryKind, String> {
    MemoryKind::parse(s).ok_or_else(|| format!("unknown kind `{s}` (world, experience, observation, opinion)"))
}

fn parse_strategy(s: &str) -> Result<Strategy, String> {
    serde_json::from_value(json!(s.trim().to_ascii_lowercase()))
        .map_err(|_| format!("unknown strategy `{s}` (semantic, keyword, graph, temporal)"))
}

fn parse_budget(s: &str) -> Result<Budget, String> {
    serde_json::from_value(json!(s.trim().to_ascii_lowercase())).map_err(|_| format!("unknown budget `{s}` (low, mid, high)"))
}

fn parse_timestamp(s: &str) -> Result<DateTime<Utc>, String> {
    let s = s.trim();
    if let Ok(d) = DateTime::parse_from_rfc3339(s) {
        return Ok(d.with_timezone(&Utc));
    }
    if let Ok(d) = chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S") {
        return Ok(d.and_utc());
    }
    if let Ok(d) = chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S") {
        return Ok(d.and_utc());
    }
    if let Ok(d) = chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return Ok(d.and_hms_opt(0, 0, 0).expect("midnight is valid").and_utc());
    }
    Err(format!("invalid timestamp `{s}` (expected RFC 3339 like 2026-12-09T10:00:00Z, or YYYY-MM-DD)"))
}

// ==================================================================== main

fn main() -> ExitCode {
    let cli = Cli::parse();
    init_tracing(&cli);
    let rt = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("error: failed to start async runtime: {e}");
            return ExitCode::FAILURE;
        }
    };
    let result = rt.block_on(run(cli));
    // Don't wait for lingering blocking tasks (e.g. a stdin reader).
    rt.shutdown_timeout(std::time::Duration::from_millis(200));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let _ = std::io::stdout().flush();
            eprintln!("error: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn init_tracing(cli: &Cli) {
    use tracing_subscriber::EnvFilter;
    let serving = matches!(cli.command, Command::Serve(_) | Command::Mcp { .. });
    let level = match (cli.verbose, serving) {
        (0, false) => "warn",
        (0, true) | (1, false) => "info",
        (1, true) | (2, false) => "debug",
        _ => "trace",
    };
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(level));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_ansi(std::io::stderr().is_terminal())
        .try_init();
}

/// Remote URL if one was given (empty = unset).
fn remote_url(cli: &Cli) -> Option<String> {
    cli.url.as_deref().map(str::trim).filter(|u| !u.is_empty()).map(String::from)
}

/// Effective config: defaults → file → env → CLI overrides.
fn load_config(cli: &Cli) -> anyhow::Result<Config> {
    let path = match &cli.config {
        Some(p) => Some(p.clone()),
        None => {
            // `Config::load` only looks in the default/env data dir; honour --data-dir too.
            let env_cfg = std::env::var_os("ENGRAM_CONFIG").is_some_and(|v| !v.is_empty());
            let cwd_cfg = Path::new("engram.toml").exists();
            match &cli.data_dir {
                Some(dd) if !env_cfg && !cwd_cfg && dd.join("engram.toml").exists() => Some(dd.join("engram.toml")),
                _ => None,
            }
        }
    };
    let mut cfg = Config::load(path.as_deref())?;
    if let Some(dd) = &cli.data_dir {
        cfg.data_dir = dd.clone();
    }
    Ok(cfg)
}

async fn local_engine(cfg: &Config) -> anyhow::Result<std::sync::Arc<engram_core::Engine>> {
    std::fs::create_dir_all(&cfg.data_dir)
        .with_context(|| format!("creating data dir {}", cfg.data_dir.display()))?;
    tracing::debug!(data_dir = %cfg.data_dir.display(), "opening local engine");
    Ok(engram_server::build_engine(cfg).await?)
}

async fn backend(cli: &Cli) -> anyhow::Result<Backend> {
    match remote_url(cli) {
        Some(url) => Ok(Backend::Remote(EngramClient::new(url, cli.api_key.clone()))),
        None => {
            let cfg = load_config(cli)?;
            Ok(Backend::Local(local_engine(&cfg).await?))
        }
    }
}

fn print_json<T: Serialize + ?Sized>(v: &T) -> anyhow::Result<()> {
    println!("{}", serde_json::to_string_pretty(v)?);
    Ok(())
}

/// Ask before destroying data. Refuses when stdin is not a terminal (unless `--yes`).
fn confirm(what: &str, yes: bool) -> anyhow::Result<()> {
    if yes {
        return Ok(());
    }
    if !std::io::stdin().is_terminal() {
        bail!("refusing to {what} without confirmation (stdin is not a terminal); pass --yes");
    }
    eprint!("{}? [y/N] ", capitalize(what));
    std::io::stderr().flush().ok();
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    match line.trim().to_ascii_lowercase().as_str() {
        "y" | "yes" => Ok(()),
        _ => bail!("aborted"),
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

async fn run(cli: Cli) -> anyhow::Result<()> {
    match &cli.command {
        Command::Serve(args) => cmd_serve(&cli, args).await,
        Command::Mcp { bank } => cmd_mcp(&cli, bank).await,
        Command::Init { provider, model, force } => cmd_init(&cli, provider, model.as_deref(), *force),
        Command::Config { show_secrets } => cmd_config(&cli, *show_secrets).await,
        _ => {
            let b = backend(&cli).await?;
            run_data_command(&cli, &b).await
        }
    }
}

// ============================================================ local-only

async fn cmd_serve(cli: &Cli, args: &ServeArgs) -> anyhow::Result<()> {
    if remote_url(cli).is_some() {
        bail!("`serve` runs locally; unset --url / ENGRAM_URL");
    }
    let mut cfg = load_config(cli)?;
    if let Some(h) = &args.host {
        cfg.server.host = h.clone();
    }
    if let Some(p) = args.port {
        cfg.server.port = p;
    }
    if args.no_ui {
        cfg.server.ui = false;
    }
    if args.no_worker {
        cfg.server.worker_interval_secs = 0;
    }
    if let Some(k) = cli.api_key.as_deref().filter(|k| !k.is_empty()) {
        cfg.server.api_key = Some(k.to_string());
    }
    let engine = local_engine(&cfg).await?;
    eprintln!(
        "engram {} serving http://{}:{} (data dir: {}, llm: {}/{}, ui: {}, worker: {})",
        env!("CARGO_PKG_VERSION"),
        cfg.server.host,
        cfg.server.port,
        cfg.data_dir.display(),
        cfg.llm.provider,
        cfg.llm.model,
        if cfg.server.ui { "on" } else { "off" },
        if cfg.server.worker_interval_secs > 0 { format!("every {}s", cfg.server.worker_interval_secs) } else { "off".into() },
    );
    engram_server::serve(engine, cfg).await?;
    Ok(())
}

async fn cmd_mcp(cli: &Cli, bank: &str) -> anyhow::Result<()> {
    if remote_url(cli).is_some() {
        bail!("`mcp` (stdio) runs locally; for a remote server use its /mcp endpoint");
    }
    if !Bank::valid_id(bank) {
        bail!("invalid bank id '{bank}'");
    }
    let cfg = load_config(cli)?;
    let engine = local_engine(&cfg).await?;
    // Everything else logs to stderr; stdout carries only MCP frames.
    engram_server::serve_mcp_stdio(engine, bank.to_string()).await?;
    Ok(())
}

/// Suggested model per provider for `init` (empty = provider default / must be set).
fn default_model(provider: &str) -> &'static str {
    match provider {
        "ollama" => "qwen3:8b",
        "openai" => "gpt-5-mini",
        "anthropic" => "claude-haiku-4-5",
        "gemini" => "gemini-2.5-flash",
        "groq" => "llama-3.3-70b-versatile",
        "openrouter" => "openai/gpt-5-mini",
        "deepseek" => "deepseek-chat",
        "mistral" => "mistral-small-latest",
        "mock" => "mock",
        _ => "",
    }
}

fn key_env_hint(provider: &str) -> Option<&'static str> {
    Some(match provider {
        "openai" => "OPENAI_API_KEY",
        "anthropic" => "ANTHROPIC_API_KEY",
        "gemini" => "GEMINI_API_KEY",
        "groq" => "GROQ_API_KEY",
        "openrouter" => "OPENROUTER_API_KEY",
        "together" => "TOGETHER_API_KEY",
        "fireworks" => "FIREWORKS_API_KEY",
        "deepseek" => "DEEPSEEK_API_KEY",
        "mistral" => "MISTRAL_API_KEY",
        "xai" => "XAI_API_KEY",
        "perplexity" => "PERPLEXITY_API_KEY",
        "cerebras" => "CEREBRAS_API_KEY",
        "sambanova" => "SAMBANOVA_API_KEY",
        "deepinfra" => "DEEPINFRA_API_KEY",
        "nebius" => "NEBIUS_API_KEY",
        "hyperbolic" => "HYPERBOLIC_API_KEY",
        "novita" => "NOVITA_API_KEY",
        "moonshot" => "MOONSHOT_API_KEY",
        "zhipu" => "ZHIPUAI_API_KEY",
        "qwen" => "DASHSCOPE_API_KEY",
        "azure" => "AZURE_OPENAI_API_KEY",
        _ => return None,
    })
}

fn cmd_init(cli: &Cli, provider: &str, model: Option<&str>, force: bool) -> anyhow::Result<()> {
    let provider = provider.trim().to_ascii_lowercase();
    let names = engram_providers::llm_provider_names();
    if !names.contains(&provider.as_str()) {
        bail!("unknown LLM provider `{provider}`; valid providers: {}", names.join(", "));
    }
    let data_dir = match &cli.data_dir {
        Some(d) => d.clone(),
        None => std::env::var_os("ENGRAM_DATA_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| Config::default().data_dir),
    };
    let data_dir = std::path::absolute(&data_dir).unwrap_or(data_dir);
    let path = data_dir.join("engram.toml");
    if path.exists() && !force {
        bail!("{} already exists (use --force to overwrite)", path.display());
    }

    let mut cfg = Config { data_dir: data_dir.clone(), ..Config::default() };
    cfg.llm.provider = provider.clone();
    cfg.llm.model = model.map(str::to_string).unwrap_or_else(|| default_model(&provider).to_string());
    if provider == "mock" {
        cfg.embedding.provider = "hash".into();
        cfg.reranker.provider = "none".into();
    }
    let header = format!(
        "# engram configuration (generated by `engram init`).\n\
         # Every key is optional; ENGRAM_* environment variables override it.\n\
         # LLM providers: {}\n\n",
        names.join(", ")
    );
    std::fs::create_dir_all(&data_dir).with_context(|| format!("creating {}", data_dir.display()))?;
    std::fs::write(&path, header + &cfg.to_toml()).with_context(|| format!("writing {}", path.display()))?;

    if cli.json {
        return print_json(&json!({ "path": path, "config": cfg.redacted() }));
    }
    println!("{} wrote {}", render::green("✓"), path.display());
    println!();
    println!("Next steps:");
    let mut n = 1;
    let mut step = |s: String| {
        println!("  {n}. {s}");
        n += 1;
    };
    if provider == "ollama" {
        step(format!("make sure Ollama is running and pull the model: ollama pull {}", cfg.llm.model));
    } else if let Some(env) = key_env_hint(&provider) {
        step(format!("export your API key: {env}=... (or set [llm].api_key in the file)"));
    } else if cfg.llm.model.is_empty() {
        step(format!("set [llm].model (and base_url if needed) in {}", path.display()));
    }
    let dd = if cli.data_dir.is_some() { format!(" --data-dir \"{}\"", data_dir.display()) } else { String::new() };
    step(format!("store something:  engram{dd} retain default \"Alice prefers Rust over Go.\""));
    step(format!("query it:         engram{dd} recall default \"What language does Alice like?\""));
    step(format!("run the server:   engram{dd} serve   (REST, MCP, web UI on http://127.0.0.1:{})", cfg.server.port));
    if cfg.embedding.provider == "local" || cfg.reranker.provider == "local" {
        println!();
        println!("{}", render::dim("Local embedding/reranker models are downloaded on first use."));
    }
    Ok(())
}

async fn cmd_config(cli: &Cli, show_secrets: bool) -> anyhow::Result<()> {
    let cfg = match remote_url(cli) {
        Some(url) => {
            if show_secrets {
                eprintln!("note: --show-secrets has no effect in remote mode (the server masks secrets)");
            }
            EngramClient::new(url, cli.api_key.clone()).config().await?
        }
        None => {
            let cfg = load_config(cli)?;
            if show_secrets { cfg } else { cfg.redacted() }
        }
    };
    if cli.json {
        print_json(&cfg)
    } else {
        print!("{}", cfg.to_toml());
        Ok(())
    }
}

// ========================================================= data commands

fn read_stdin() -> anyhow::Result<String> {
    let mut s = String::new();
    std::io::stdin().read_to_string(&mut s).context("reading stdin")?;
    Ok(s)
}

fn retain_content(args: &RetainArgs) -> anyhow::Result<String> {
    let content = if let Some(f) = &args.file {
        std::fs::read_to_string(f).with_context(|| format!("reading {}", f.display()))?
    } else {
        match args.text.as_deref() {
            Some("-") => read_stdin()?,
            Some(t) => t.to_string(),
            None if !std::io::stdin().is_terminal() => read_stdin()?,
            None => bail!("nothing to retain: pass TEXT, --file <path>, or pipe content on stdin"),
        }
    };
    if content.trim().is_empty() {
        bail!("nothing to retain: content is empty");
    }
    Ok(content)
}

async fn run_data_command(cli: &Cli, b: &Backend) -> anyhow::Result<()> {
    let json = cli.json;
    match &cli.command {
        Command::Banks(cmd) => match cmd {
            BanksCmd::List => {
                let banks = b.list_banks().await?;
                if json { print_json(&json!({ "banks": banks }))? } else { render::banks(&banks) }
            }
            BanksCmd::Show { id } => {
                let bank = b.get_bank(id).await?;
                if json { print_json(&bank)? } else { render::bank_with_stats(&bank) }
            }
            BanksCmd::Create { id, fields } => {
                if !Bank::valid_id(id) {
                    bail!("invalid bank id '{id}' (allowed: [A-Za-z0-9_.:-]{{1,128}})");
                }
                let bank = b.create_bank(id, fields.upsert(Disposition::default())).await?;
                if json {
                    print_json(&bank)?
                } else {
                    println!("{} bank '{}' saved", render::green("✓"), bank.id);
                    render::bank(&bank);
                }
            }
            BanksCmd::Update { id, fields } => {
                if fields.is_empty() {
                    bail!("nothing to update: pass --name, --background, --skepticism, --literalism or --empathy");
                }
                let current = if fields.has_disposition() { b.get_bank(id).await?.bank.disposition } else { Disposition::default() };
                let bank = b.update_bank(id, fields.upsert(current)).await?;
                if json {
                    print_json(&bank)?
                } else {
                    println!("{} bank '{}' updated", render::green("✓"), bank.id);
                    render::bank(&bank);
                }
            }
            BanksCmd::Delete { id, yes } => {
                confirm(&format!("delete bank '{id}' and all its memories"), *yes)?;
                b.delete_bank(id).await?;
                if json { print_json(&json!({ "deleted": true }))? } else { println!("{} deleted bank '{id}'", render::green("✓")) }
            }
        },

        Command::Retain(args) => {
            let content = retain_content(args)?;
            if args.kind.is_some() && !args.no_infer {
                eprintln!("note: --kind only applies with --no-infer");
            }
            let req = RetainRequest {
                content: Some(content),
                context: args.context.clone(),
                timestamp: args.timestamp,
                document_id: args.document_id.clone(),
                user_id: args.user_id.clone(),
                agent_id: args.agent_id.clone(),
                tags: args.tags.iter().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect(),
                infer: args.no_infer.then_some(false),
                kind: args.kind,
                ..Default::default()
            };
            let resp = b.retain(&args.bank, req).await?;
            if json { print_json(&resp)? } else { render::retain(&resp) }
        }

        Command::Recall(args) => {
            let req = RecallRequest {
                query: args.query.clone(),
                top_k: args.top_k,
                max_tokens: args.max_tokens,
                kinds: (!args.kinds.is_empty()).then(|| args.kinds.clone()),
                filter: MemoryFilter {
                    user_id: args.user_id.clone(),
                    tags: (!args.tags.is_empty()).then(|| args.tags.clone()),
                    ..Default::default()
                },
                strategies: (!args.strategies.is_empty()).then(|| args.strategies.clone()),
                rerank: args.no_rerank.then_some(false),
                budget: args.budget,
                include_entities: true,
                trace: args.trace,
                ..Default::default()
            };
            let resp = b.recall(&args.bank, req).await?;
            if json {
                print_json(&resp)?
            } else {
                render::recall(&resp);
                if let Some(t) = &resp.trace {
                    println!("{}", render::bold("trace:"));
                    println!("{}", serde_json::to_string_pretty(t)?);
                }
            }
        }

        Command::Reflect(args) => {
            let req = ReflectRequest {
                query: args.query.clone(),
                context: args.context.clone(),
                max_iterations: args.max_iterations,
                save_opinions: args.no_save_opinions.then_some(false),
                budget: args.budget,
                ..Default::default()
            };
            let resp = b.reflect(&args.bank, req).await?;
            if json { print_json(&resp)? } else { render::reflect(&resp) }
        }

        Command::Memories(cmd) => match cmd {
            MemoriesCmd::List { bank, filter, query, limit, offset } => {
                let q = MemoryQuery { q: query.clone(), limit: Some(*limit), offset: Some(*offset), ..filter.query() };
                let list = b.list_memories(bank, &q).await?;
                if json { print_json(&list)? } else { render::memory_list(&list, *offset) }
            }
            MemoriesCmd::Get { bank, id } => {
                let m = b.get_memory(bank, *id).await?;
                if json { print_json(&m)? } else { render::memory(&m) }
            }
            MemoriesCmd::Update { bank, id, text, tags } => {
                if text.is_none() && tags.is_none() {
                    bail!("nothing to update: pass --text and/or --tag");
                }
                let update = MemoryUpdate { text: text.clone(), tags: tags.clone(), ..Default::default() };
                let m = b.update_memory(bank, *id, update).await?;
                if json {
                    print_json(&m)?
                } else {
                    println!("{} memory updated", render::green("✓"));
                    render::memory(&m);
                }
            }
            MemoriesCmd::Delete { bank, id, yes } => {
                confirm(&format!("delete memory {id} from bank '{bank}'"), *yes)?;
                b.delete_memory(bank, *id).await?;
                if json { print_json(&json!({ "deleted": true }))? } else { println!("{} deleted memory {id}", render::green("✓")) }
            }
            MemoriesCmd::DeleteAll { bank, filter, all, yes } => {
                let q = filter.query();
                let empty = q.filter().is_empty();
                if empty && !all {
                    bail!("refusing to delete every memory: give a filter (--kind, --user-id, --agent-id, --run-id, --document-id, --tag) or --all");
                }
                let what = if empty {
                    format!("delete ALL memories in bank '{bank}'")
                } else {
                    format!("delete all memories in bank '{bank}' matching {}", serde_json::to_string(&q.filter())?)
                };
                confirm(&what, *yes)?;
                let n = b.delete_memories(bank, &q, *all).await?;
                if json { print_json(&json!({ "deleted": n }))? } else { println!("{} deleted {n} memories", render::green("✓")) }
            }
            MemoriesCmd::History { bank, id } => {
                let h = b.memory_history(bank, *id).await?;
                if json { print_json(&json!({ "history": h }))? } else { render::history(&h) }
            }
        },

        Command::Entities(cmd) => match cmd {
            EntitiesCmd::List { bank, query, limit, offset } => {
                let es = b.list_entities(bank, query.clone(), *limit, *offset).await?;
                if json { print_json(&json!({ "entities": es }))? } else { render::entities(&es) }
            }
            EntitiesCmd::Show { bank, id } => {
                let d = b.get_entity(bank, *id).await?;
                if json { print_json(&d)? } else { render::entity_detail(&d) }
            }
        },

        Command::Documents(cmd) => match cmd {
            DocumentsCmd::List { bank, limit, offset } => {
                let ds = b.list_documents(bank, *limit, *offset).await?;
                if json { print_json(&json!({ "documents": ds }))? } else { render::documents(&ds) }
            }
            DocumentsCmd::Show { bank, id } => {
                let d = b.get_document(bank, id).await?;
                if json { print_json(&d)? } else { render::document_detail(&d) }
            }
            DocumentsCmd::Reprocess { bank, id, all, yes } => {
                let ids: Vec<String> = match id {
                    Some(id) => vec![id.clone()],
                    None => {
                        let mut ids = Vec::new();
                        let mut offset = 0;
                        loop {
                            let page = b.list_documents(bank, Some(200), Some(offset)).await?;
                            offset += page.len();
                            let done = page.len() < 200;
                            ids.extend(page.into_iter().map(|d| d.id));
                            if done {
                                break;
                            }
                        }
                        ids
                    }
                };
                let what = if *all { format!("all {} documents", ids.len()) } else { format!("document '{}'", ids[0]) };
                confirm(&format!("re-extract {what} in bank '{bank}', replacing their memories"), *yes)?;
                let mut results = Vec::new();
                let mut failed = 0usize;
                for (i, id) in ids.iter().enumerate() {
                    match b.reprocess_document(bank, id).await {
                        Ok(r) => {
                            if !json {
                                println!("{} [{}/{}] {id}: {} memories", render::green("✓"), i + 1, ids.len(), r.memories.len());
                            }
                            results.push(json!({ "document_id": id, "ok": true, "memories": r.memories.len() }));
                        }
                        Err(e) if *all => {
                            failed += 1;
                            if !json {
                                eprintln!("✗ [{}/{}] {id}: {e}", i + 1, ids.len());
                            }
                            results.push(json!({ "document_id": id, "ok": false, "error": e.to_string() }));
                        }
                        Err(e) => return Err(e.into()),
                    }
                }
                if json {
                    print_json(&json!({ "results": results, "failed": failed }))?;
                } else if *all {
                    println!("reprocessed {} of {} documents", ids.len() - failed, ids.len());
                }
            }
            DocumentsCmd::Delete { bank, id, yes } => {
                confirm(&format!("delete document '{id}' and its memories from bank '{bank}'"), *yes)?;
                b.delete_document(bank, id).await?;
                if json { print_json(&json!({ "deleted": true }))? } else { println!("{} deleted document '{id}'", render::green("✓")) }
            }
        },

        Command::Models(cmd) => match cmd {
            ModelsCmd::List { bank } => {
                let ms = b.list_mental_models(bank).await?;
                if json { print_json(&json!({ "mental_models": ms }))? } else { render::mental_models(&ms) }
            }
            ModelsCmd::Create { bank, name, question, no_auto_refresh } => {
                let req = MentalModelCreate {
                    name: name.clone(),
                    question: question.clone(),
                    auto_refresh: no_auto_refresh.then_some(false),
                    filter: MemoryFilter::default(),
                };
                let m = b.create_mental_model(bank, req).await?;
                if json { print_json(&m)? } else { render::mental_model(&m) }
            }
            ModelsCmd::Show { bank, id } => {
                let m = b.get_mental_model(bank, *id).await?;
                if json { print_json(&m)? } else { render::mental_model(&m) }
            }
            ModelsCmd::Refresh { bank, id } => {
                let m = b.refresh_mental_model(bank, *id).await?;
                if json { print_json(&m)? } else { render::mental_model(&m) }
            }
            ModelsCmd::Delete { bank, id, yes } => {
                confirm(&format!("delete mental model {id} from bank '{bank}'"), *yes)?;
                b.delete_mental_model(bank, *id).await?;
                if json { print_json(&json!({ "deleted": true }))? } else { println!("{} deleted mental model {id}", render::green("✓")) }
            }
        },

        Command::Consolidate { bank } => {
            let r = b.consolidate(bank).await?;
            if json { print_json(&r)? } else { render::consolidation(&r) }
        }

        Command::Worker(WorkerCmd::RunOnce) => {
            let r = b.run_background().await?;
            if json { print_json(&r)? } else { render::background(&r) }
        }

        Command::Serve(_) | Command::Mcp { .. } | Command::Init { .. } | Command::Config { .. } => {
            return Err(anyhow!("internal: command dispatched to the wrong handler"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_is_well_formed() {
        Cli::command().debug_assert();
    }

    #[test]
    fn timestamps() {
        assert_eq!(parse_timestamp("2026-12-09").unwrap().to_rfc3339(), "2026-12-09T00:00:00+00:00");
        assert_eq!(parse_timestamp("2026-12-09T10:30:00+02:00").unwrap().to_rfc3339(), "2026-12-09T08:30:00+00:00");
        assert!(parse_timestamp("yesterday").is_err());
    }

    #[test]
    fn enums() {
        assert_eq!(parse_strategy("Keyword").unwrap(), Strategy::Keyword);
        assert_eq!(parse_budget("high").unwrap(), Budget::High);
        assert_eq!(parse_kind("fact").unwrap(), MemoryKind::World);
        assert!(parse_kind("nope").is_err());
    }

    #[test]
    fn truncation() {
        assert_eq!(render::truncate("a  b\nc", 10), "a b c");
        assert_eq!(render::truncate("abcdefghijkl", 5), "abcd…");
    }
}
