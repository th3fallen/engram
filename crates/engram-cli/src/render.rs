//! Human-readable output: compact lines, optional ANSI colours when stdout is a terminal.

use std::io::IsTerminal;
use std::sync::OnceLock;

use engram_types::*;

struct Term {
    color: bool,
    width: usize,
}

fn term() -> &'static Term {
    static T: OnceLock<Term> = OnceLock::new();
    T.get_or_init(|| {
        let tty = std::io::stdout().is_terminal();
        let color = tty && std::env::var_os("NO_COLOR").is_none() && std::env::var("TERM").as_deref() != Ok("dumb");
        let width = if tty {
            terminal_size::terminal_size().map(|(w, _)| w.0 as usize).unwrap_or(120)
        } else {
            120
        };
        Term { color, width: width.clamp(40, 400) }
    })
}

/// Usable line width.
pub fn width() -> usize {
    term().width
}

fn paint(code: &str, s: &str) -> String {
    if term().color { format!("\x1b[{code}m{s}\x1b[0m") } else { s.to_string() }
}

pub fn bold(s: &str) -> String {
    paint("1", s)
}
pub fn dim(s: &str) -> String {
    paint("2", s)
}
pub fn green(s: &str) -> String {
    paint("32", s)
}
pub fn yellow(s: &str) -> String {
    paint("33", s)
}
pub fn red(s: &str) -> String {
    paint("31", s)
}

/// Collapse whitespace and cut to `max` characters (with an ellipsis).
pub fn truncate(s: &str, max: usize) -> String {
    let flat = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        return flat;
    }
    let keep = max.saturating_sub(1);
    let mut out: String = flat.chars().take(keep).collect();
    out.push('…');
    out
}

/// Text truncated to whatever is left of the line after `used` visible columns.
pub fn fit(s: &str, used: usize) -> String {
    truncate(s, width().saturating_sub(used).max(20))
}

const BADGE_W: usize = 13;

/// `[world]` etc., padded to a fixed width, coloured per kind.
pub fn kind_badge(kind: MemoryKind) -> String {
    let raw = format!("[{}]", kind.as_str());
    let padded = format!("{raw:<BADGE_W$}");
    let code = match kind {
        MemoryKind::World => "34",
        MemoryKind::Experience => "32",
        MemoryKind::Observation => "35",
        MemoryKind::Opinion => "33",
    };
    paint(code, &padded)
}

pub fn date(d: &DateTime<Utc>) -> String {
    d.format("%Y-%m-%d").to_string()
}

pub fn datetime(d: &DateTime<Utc>) -> String {
    d.format("%Y-%m-%d %H:%M").to_string()
}

fn event_label(e: MemoryEvent) -> String {
    match e {
        MemoryEvent::Add => green("ADD   "),
        MemoryEvent::Update => yellow("UPDATE"),
        MemoryEvent::Delete => red("DELETE"),
        MemoryEvent::Noop => dim("NONE  "),
    }
}

fn mem_date(m: &Memory) -> String {
    date(&m.effective_time())
}

/// `<badge> <date>  <text>` with `prefix` in front.
pub fn memory_line(prefix: &str, prefix_width: usize, m: &Memory) -> String {
    let used = prefix_width + BADGE_W + 1 + 10 + 2;
    format!("{prefix}{} {}  {}", kind_badge(m.kind), dim(&mem_date(m)), fit(&m.text, used))
}

// ------------------------------------------------------------------ banks

pub fn banks(banks: &[Bank]) {
    if banks.is_empty() {
        println!("{}", dim("no banks"));
        return;
    }
    let idw = banks.iter().map(|b| b.id.chars().count()).max().unwrap_or(2).max(2);
    println!("{}", bold(&format!("{:<idw$}  {:<20}  {:<10}  {}", "ID", "NAME", "CREATED", "BACKGROUND")));
    for b in banks {
        let used = idw + 2 + 20 + 2 + 10 + 2;
        println!(
            "{:<idw$}  {:<20}  {:<10}  {}",
            b.id,
            truncate(&b.name, 20),
            date(&b.created_at),
            dim(&fit(&b.background, used))
        );
    }
}

pub fn bank(b: &Bank) {
    println!("{} {}", bold("bank:"), b.id);
    println!("  name:        {}", b.name);
    if !b.background.is_empty() {
        println!("  background:  {}", fit(&b.background, 15));
    }
    let d = b.disposition;
    println!("  disposition: skepticism={} literalism={} empathy={}", d.skepticism, d.literalism, d.empathy);
    if !b.metadata.is_empty() {
        println!("  metadata:    {}", serde_json::Value::Object(b.metadata.clone()));
    }
    println!("  created:     {}", datetime(&b.created_at));
    println!("  updated:     {}", datetime(&b.updated_at));
}

pub fn bank_with_stats(b: &BankWithStats) {
    bank(&b.bank);
    let s = &b.stats;
    let kinds = s.memories_by_kind.iter().filter(|(_, v)| **v > 0).map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ");
    println!("{}", bold("stats:"));
    println!("  memories:       {}{}", s.total_memories, if kinds.is_empty() { String::new() } else { format!(" ({kinds})") });
    println!("  unconsolidated: {}", s.unconsolidated);
    println!("  entities:       {}", s.entities);
    println!("  documents:      {}", s.documents);
    println!("  links:          {}", s.links);
    println!("  mental models:  {}", s.mental_models);
}

// ------------------------------------------------- retain / recall / reflect

pub fn retain(r: &RetainResponse) {
    let added = r.memories.iter().filter(|m| m.event != MemoryEvent::Noop).count();
    let doc = r.document_id.as_deref().map(|d| format!(" (document '{d}')")).unwrap_or_default();
    println!("{} {} memor{} changed in bank '{}'{doc}", green("✓"), added, if added == 1 { "y" } else { "ies" }, r.bank_id);
    for m in &r.memories {
        let used = 2 + 6 + 1 + BADGE_W + 1;
        println!("  {} {} {}", event_label(m.event), kind_badge(m.kind), fit(&m.text, used));
        if let Some(prev) = &m.previous_text {
            println!("  {}", dim(&format!("       was: {}", fit(prev, 14))));
        }
    }
    if !r.entities.is_empty() {
        println!("{} {}", dim("entities:"), fit(&r.entities.join(", "), 10));
    }
    if !r.redactions.is_empty() {
        let s = r.redactions.iter().map(|h| format!("{}×{}", h.kind, h.count)).collect::<Vec<_>>().join(", ");
        println!("{} {}", yellow("redacted:"), s);
    }
}

pub fn recall(r: &RecallResponse) {
    if let Some(tr) = &r.time_range {
        let s = tr.start.map(|d| datetime(&d)).unwrap_or_else(|| "…".into());
        let e = tr.end.map(|d| datetime(&d)).unwrap_or_else(|| "…".into());
        let expr = tr.expression.as_deref().map(|x| format!(" (\"{x}\")")).unwrap_or_default();
        println!("{}", dim(&format!("time range: {s} → {e}{expr}")));
    }
    if r.results.is_empty() {
        println!("{}", dim("no memories found"));
    }
    for (i, h) in r.results.iter().enumerate() {
        let prefix = format!("{:>3}. {:.3} ", i + 1, h.score);
        let w = prefix.chars().count();
        println!("{}", memory_line(&prefix, w, &h.memory));
    }
    if !r.entities.is_empty() {
        let names = r.entities.iter().map(|e| e.name.as_str()).collect::<Vec<_>>().join(", ");
        println!("{} {}", dim("entities:"), fit(&names, 10));
    }
    println!("{}", dim(&format!("{} result(s), ~{} tokens", r.results.len(), r.total_tokens)));
}

pub fn reflect(r: &ReflectResponse) {
    println!("{}", r.answer.trim());
    if let Some(s) = &r.structured {
        println!();
        println!("{}", serde_json::to_string_pretty(s).unwrap_or_default());
    }
    if !r.sources.is_empty() {
        println!();
        println!("{}", bold(&format!("Sources ({}):", r.sources.len())));
        for m in &r.sources {
            println!("{}", memory_line("  ", 2, m));
        }
    }
    if !r.opinions.is_empty() {
        println!();
        println!("{}", bold(&format!("Opinions ({}):", r.opinions.len())));
        for m in &r.opinions {
            let conf = m.confidence.map(|c| format!("{c:.2} ")).unwrap_or_default();
            let prefix = format!("  {conf}");
            println!("{}", memory_line(&prefix, prefix.chars().count(), m));
        }
    }
    if !r.queries.is_empty() {
        println!("{}", dim(&fit(&format!("queries: {}", r.queries.join(" | ")), 0)));
    }
}

// ------------------------------------------------------------- memories

pub fn memory_list(l: &MemoryList, offset: usize) {
    if l.memories.is_empty() {
        println!("{}", dim("no memories"));
    }
    for m in &l.memories {
        let prefix = format!("{}  ", m.id);
        println!("{}", memory_line(&dim(&prefix), 38, m));
    }
    let end = offset + l.memories.len();
    if l.total as usize > l.memories.len() {
        println!("{}", dim(&format!("showing {}-{} of {}", if end == offset { offset } else { offset + 1 }, end, l.total)));
    } else {
        println!("{}", dim(&format!("{} memor{}", l.total, if l.total == 1 { "y" } else { "ies" })));
    }
}

pub fn memory(m: &Memory) {
    println!("{} {}", bold("memory:"), m.id);
    println!("  kind:        {}", m.kind);
    println!("  bank:        {}", m.bank_id);
    println!("  text:        {}", m.text);
    let opt = |label: &str, v: &Option<String>| {
        if let Some(v) = v {
            println!("  {label:<12} {v}");
        }
    };
    opt("context:", &m.context);
    opt("user_id:", &m.user_id);
    opt("agent_id:", &m.agent_id);
    opt("run_id:", &m.run_id);
    opt("document:", &m.document_id);
    if let Some(s) = m.occurred_start {
        let end = m.occurred_end.filter(|e| *e != s).map(|e| format!(" → {}", datetime(&e))).unwrap_or_default();
        println!("  occurred:    {}{end}", datetime(&s));
    }
    println!("  mentioned:   {}", datetime(&m.mentioned_at));
    if let Some(c) = m.confidence {
        println!("  confidence:  {c:.2}");
    }
    if m.proof_count != 1 || matches!(m.kind, MemoryKind::Observation) {
        println!("  proof count: {}", m.proof_count);
    }
    if !m.entities.is_empty() {
        println!("  entities:    {}", m.entities.join(", "));
    }
    if !m.tags.is_empty() {
        println!("  tags:        {}", m.tags.join(", "));
    }
    if !m.metadata.is_empty() {
        println!("  metadata:    {}", serde_json::Value::Object(m.metadata.clone()));
    }
    if !m.evidence.is_empty() {
        println!("  evidence:");
        for e in &m.evidence {
            println!("    {} {}", dim(&e.memory_id.to_string()), fit(&format!("\"{}\"", e.quote), 41));
        }
    }
    println!("  consolidated: {}", m.consolidated);
    println!("  created:     {}", datetime(&m.created_at));
    println!("  updated:     {}", datetime(&m.updated_at));
}

pub fn history(h: &[HistoryEvent]) {
    if h.is_empty() {
        println!("{}", dim("no history"));
    }
    for e in h {
        let action = match e.action {
            HistoryAction::Add => green("ADD   "),
            HistoryAction::Update => yellow("UPDATE"),
            HistoryAction::Delete => red("DELETE"),
        };
        let actor = e.actor.as_deref().unwrap_or("-");
        println!("{}  {}  {}", dim(&datetime(&e.created_at)), action, dim(&format!("by {actor}")));
        if let Some(o) = &e.old_text {
            println!("    - {}", fit(o, 6));
        }
        if let Some(n) = &e.new_text {
            println!("    + {}", fit(n, 6));
        }
    }
}

// ------------------------------------------------------------- entities

pub fn entities(es: &[Entity]) {
    if es.is_empty() {
        println!("{}", dim("no entities"));
        return;
    }
    println!("{}", bold(&format!("{:<36}  {:<12}  {:>8}  {:<10}  {}", "ID", "TYPE", "MENTIONS", "LAST SEEN", "NAME")));
    for e in es {
        let used = 36 + 2 + 12 + 2 + 8 + 2 + 10 + 2;
        println!(
            "{}  {:<12}  {:>8}  {:<10}  {}",
            dim(&e.id.to_string()),
            truncate(&e.entity_type, 12),
            e.mention_count,
            date(&e.last_seen),
            fit(&e.name, used)
        );
    }
}

pub fn entity_detail(d: &EntityDetail) {
    let e = &d.entity;
    println!("{} {} {}", bold("entity:"), bold(&e.name), dim(&format!("({})", e.entity_type)));
    println!("  id:         {}", e.id);
    if !e.aliases.is_empty() {
        println!("  aliases:    {}", e.aliases.join(", "));
    }
    println!("  mentions:   {}", e.mention_count);
    println!("  seen:       {} → {}", datetime(&e.first_seen), datetime(&e.last_seen));
    if !d.related.is_empty() {
        let rel = d.related.iter().map(|r| format!("{} ({})", r.entity.name, r.count)).collect::<Vec<_>>().join(", ");
        println!("  related:    {}", fit(&rel, 14));
    }
    println!("{}", bold(&format!("Memories ({}):", d.memories.len())));
    for m in &d.memories {
        println!("{}", memory_line("  ", 2, m));
    }
}

// ------------------------------------------------------------ documents

pub fn documents(ds: &[Document]) {
    if ds.is_empty() {
        println!("{}", dim("no documents"));
        return;
    }
    let idw = ds.iter().map(|d| d.id.chars().count()).max().unwrap_or(2).clamp(2, 40);
    println!("{}", bold(&format!("{:<idw$}  {:<16}  {}", "ID", "UPDATED", "CONTENT")));
    for d in ds {
        let used = idw + 2 + 16 + 2;
        println!("{:<idw$}  {}  {}", d.id, dim(&datetime(&d.updated_at)), fit(&d.content, used));
    }
}

pub fn document_detail(d: &DocumentDetail) {
    let doc = &d.document;
    println!("{} {}", bold("document:"), doc.id);
    if let Some(c) = &doc.context {
        println!("  context: {c}");
    }
    println!("  created: {}   updated: {}", datetime(&doc.created_at), datetime(&doc.updated_at));
    println!("{}", bold("Content:"));
    println!("{}", doc.content.trim_end());
    println!("{}", bold(&format!("Memories ({}):", d.memories.len())));
    for m in &d.memories {
        println!("{}", memory_line("  ", 2, m));
    }
}

// -------------------------------------------------------- mental models

pub fn mental_models(ms: &[MentalModel]) {
    if ms.is_empty() {
        println!("{}", dim("no mental models"));
        return;
    }
    for m in ms {
        let mut flags = Vec::new();
        if m.auto_refresh {
            flags.push("auto");
        }
        if m.stale {
            flags.push("stale");
        }
        let refreshed = m.last_refreshed_at.map(|d| datetime(&d)).unwrap_or_else(|| "never".into());
        println!("{}  {}  {}", dim(&m.id.to_string()), bold(&m.name), dim(&format!("[{}] refreshed {refreshed}", flags.join(","))));
        println!("    {} {}", dim("Q:"), fit(&m.question, 7));
    }
}

pub fn mental_model(m: &MentalModel) {
    println!("{} {} {}", bold("mental model:"), bold(&m.name), dim(&format!("({})", m.id)));
    println!("  question:     {}", m.question);
    println!("  auto refresh: {}   stale: {}", m.auto_refresh, m.stale);
    let refreshed = m.last_refreshed_at.map(|d| datetime(&d)).unwrap_or_else(|| "never".into());
    println!("  refreshed:    {refreshed}   sources: {}", m.source_ids.len());
    println!();
    println!("{}", m.content.trim_end());
}

// ---------------------------------------------------------- maintenance

pub fn consolidation(r: &ConsolidationReport) {
    println!(
        "bank '{}': processed {}, created {}, updated {}, unchanged {}",
        r.bank_id, r.processed, r.created, r.updated, r.unchanged
    );
}

pub fn background(r: &BackgroundReport) {
    if r.consolidation.is_empty() {
        println!("{}", dim("consolidation: nothing to do"));
    }
    for c in &r.consolidation {
        consolidation(c);
    }
    println!("mental models refreshed: {}", r.refreshed_models.len());
}
