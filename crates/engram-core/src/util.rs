//! Small shared helpers: caches, locks, formatting.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use chrono::{DateTime, Utc};
use engram_text::Redactor;
use engram_types::*;

use crate::Engine;

/// Truncate to at most `max` characters (on a char boundary), adding "…" when cut.
pub(crate) fn truncate_chars(s: &str, max: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// `YYYY-MM-DD`.
pub(crate) fn day(d: DateTime<Utc>) -> String {
    d.format("%Y-%m-%d").to_string()
}

/// `YYYY-MM-DD (Weekday) HH:MM UTC`.
pub(crate) fn describe_time(d: DateTime<Utc>) -> String {
    d.format("%Y-%m-%d (%A) %H:%M UTC").to_string()
}

/// Compact one-line rendering of a memory for prompts: `[M1] (world, 2026-12-07) text`.
pub(crate) fn format_memory_line(label: &str, m: &Memory) -> String {
    let mut meta = vec![m.kind.as_str().to_string()];
    // Event date (when it happens) and the date it was said are both shown: "what is true now"
    // follows the latest SAID memory, which is not the latest event (a withdrawal said in
    // December from a race in March).
    let said = day(m.mentioned_at);
    match (m.occurred_start, m.occurred_end) {
        (Some(s), Some(e)) if day(s) != day(e) => meta.push(format!("event {} to {}", day(s), day(e))),
        (Some(s), _) if day(s) != said => meta.push(format!("event {}", day(s))),
        _ => {}
    }
    meta.push(format!("said {said}"));
    if let Some(c) = m.confidence {
        meta.push(format!("confidence {c:.2}"));
    }
    if m.kind == MemoryKind::Observation && m.proof_count > 1 {
        meta.push(format!("{} supporting facts", m.proof_count));
    }
    if let Some(u) = &m.user_id {
        meta.push(format!("user: {u}"));
    }
    format!("[{label}] ({}) {}", meta.join(", "), m.text.replace('\n', " "))
}

/// Parse labels like "M3", "m3", "[M3]", "3" into a 0-based index for the given prefix.
pub(crate) fn parse_label(label: &str, prefix: char) -> Option<usize> {
    let t = label.trim().trim_matches(|c| c == '[' || c == ']' || c == '"').trim();
    let digits = match t.chars().next() {
        Some(c) if c.eq_ignore_ascii_case(&prefix) => &t[c.len_utf8()..],
        _ => t,
    };
    let n: usize = digits.trim().parse().ok()?;
    n.checked_sub(1)
}

/// Strings from a JSON value that is a string, a number or an array of them.
pub(crate) fn json_strings(v: Option<&serde_json::Value>) -> Vec<String> {
    match v {
        Some(serde_json::Value::Array(a)) => a
            .iter()
            .filter_map(|x| match x {
                serde_json::Value::String(s) => Some(s.clone()),
                serde_json::Value::Number(n) => Some(n.to_string()),
                _ => None,
            })
            .collect(),
        Some(serde_json::Value::String(s)) => vec![s.clone()],
        Some(serde_json::Value::Number(n)) => vec![n.to_string()],
        _ => Vec::new(),
    }
}

pub(crate) fn json_str<'a>(v: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(|x| x.as_str()).map(str::trim).filter(|s| !s.is_empty())
}

pub(crate) fn not_found_bank(id: &str) -> Error {
    Error::NotFound(format!("bank '{id}' not found"))
}

// ---------------------------------------------------------------------------
// Process-wide caches keyed so that independent engines never interfere.
// (Kept outside `Engine` so its public struct shape stays exactly as specified.)
// ---------------------------------------------------------------------------

type RedactorCache = Mutex<Vec<(RedactionConfig, Arc<Redactor>)>>;

fn redactor_cache() -> &'static RedactorCache {
    static CACHE: OnceLock<RedactorCache> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(Vec::new()))
}

/// Compiled redactor for this config (built once per distinct config). If custom patterns fail
/// to compile, logs and falls back to the default patterns without them.
pub(crate) fn redactor_for(cfg: &RedactionConfig) -> Result<Arc<Redactor>> {
    let key = RedactionConfig { mode: RedactionMode::default(), pii: cfg.pii, custom_patterns: cfg.custom_patterns.clone() };
    {
        let cache = redactor_cache().lock().unwrap_or_else(|p| p.into_inner());
        if let Some((_, r)) = cache.iter().find(|(k, _)| *k == key) {
            return Ok(r.clone());
        }
    }
    let r = match Redactor::new(&key) {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!(error = %e, "invalid custom redaction pattern; falling back to built-in patterns");
            let fallback = RedactionConfig { custom_patterns: Vec::new(), ..key.clone() };
            Redactor::new(&fallback)?
        }
    };
    let r = Arc::new(r);
    let mut cache = redactor_cache().lock().unwrap_or_else(|p| p.into_inner());
    if cache.len() > 64 {
        cache.clear();
    }
    cache.push((key, r.clone()));
    Ok(r)
}

type LockMap = Mutex<HashMap<(usize, String), Arc<tokio::sync::Mutex<()>>>>;

fn lock_map() -> &'static LockMap {
    static LOCKS: OnceLock<LockMap> = OnceLock::new();
    LOCKS.get_or_init(|| Mutex::new(HashMap::new()))
}

impl Engine {
    fn store_key(&self) -> usize {
        Arc::as_ptr(&self.deps.store) as *const () as usize
    }

    /// Per-(store, bank, purpose) async mutex, e.g. so consolidation never runs twice at once.
    pub(crate) fn bank_lock(&self, bank: &str, purpose: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut map = lock_map().lock().unwrap_or_else(|p| p.into_inner());
        map.entry((self.store_key(), format!("{purpose}:{bank}"))).or_default().clone()
    }

    /// Bank must exist.
    pub(crate) async fn require_bank(&self, bank: &str) -> Result<Bank> {
        self.deps.store.get_bank(bank).await?.ok_or_else(|| not_found_bank(bank))
    }

    /// Record the embedding model on first write; warn when it changes (vectors are then mixed).
    pub(crate) async fn check_embedding_model(&self) {
        let name = self.deps.embedder.name();
        match self.deps.store.get_meta("embedding_model").await {
            Ok(None) => {
                if let Err(e) = self.deps.store.set_meta("embedding_model", &name).await {
                    tracing::warn!(error = %e, "could not record embedding model");
                }
            }
            Ok(Some(prev)) if prev != name => {
                tracing::warn!(
                    previous = %prev,
                    current = %name,
                    "embedding model changed since the store was created; similarity search over old memories will be unreliable (re-embed or use a new data dir)"
                );
            }
            Ok(Some(_)) => {}
            Err(e) => tracing::warn!(error = %e, "could not read embedding model meta"),
        }
    }

    pub(crate) async fn embed_texts(&self, texts: &[String]) -> Result<Vec<Vec<f32>>> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        let v = self.deps.embedder.embed(texts).await?;
        if v.len() != texts.len() {
            return Err(Error::Embedding(format!("embedder returned {} vectors for {} texts", v.len(), texts.len())));
        }
        Ok(v)
    }

    pub(crate) async fn embed_one(&self, text: &str) -> Result<Vec<f32>> {
        embed_one(self.deps.embedder.as_ref(), text).await
    }

    pub(crate) async fn history(
        &self,
        bank: &str,
        memory_id: Uuid,
        action: HistoryAction,
        old_text: Option<String>,
        new_text: Option<String>,
        actor: &str,
    ) {
        let ev = HistoryEvent {
            id: new_id(),
            bank_id: bank.to_string(),
            memory_id,
            action,
            old_text,
            new_text,
            actor: Some(actor.to_string()),
            created_at: Utc::now(),
        };
        if let Err(e) = self.deps.store.add_history(&ev).await {
            tracing::warn!(error = %e, %memory_id, "failed to record history");
        }
    }

    pub(crate) async fn mark_stale(&self, bank: &str) {
        if let Err(e) = self.deps.store.mark_mental_models_stale(bank).await {
            tracing::warn!(error = %e, bank, "failed to mark mental models stale");
        }
    }

    /// Entity ids for canonical names (as stored in `Memory::entities`).
    pub(crate) async fn entity_ids_for_names(&self, bank: &str, names: &[String]) -> Vec<Uuid> {
        let mut out = Vec::new();
        for n in names {
            match self.deps.store.find_entity(bank, n).await {
                Ok(Some(e)) => {
                    if !out.contains(&e.id) {
                        out.push(e.id)
                    }
                }
                Ok(None) => {}
                Err(e) => tracing::warn!(error = %e, name = %n, "entity lookup failed"),
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn memory_line_shows_event_and_said_dates() {
        let d = |m, dd| Utc.with_ymd_and_hms(2026, m, dd, 12, 0, 0).unwrap();
        let mut m = Memory::new("b", MemoryKind::World, "Sam withdrew from the March marathon.");
        m.mentioned_at = d(12, 1);
        assert_eq!(format_memory_line("M1", &m), "[M1] (world, said 2026-12-01) Sam withdrew from the March marathon.");
        m.occurred_start = Some(d(3, 14));
        assert!(format_memory_line("M1", &m).starts_with("[M1] (world, event 2026-03-14, said 2026-12-01)"));
        // Same day: no separate event date.
        m.occurred_start = Some(d(12, 1));
        assert!(format_memory_line("M1", &m).starts_with("[M1] (world, said 2026-12-01)"));
    }

    #[test]
    fn labels() {
        assert_eq!(parse_label("M3", 'M'), Some(2));
        assert_eq!(parse_label("[m1]", 'M'), Some(0));
        assert_eq!(parse_label("4", 'F'), Some(3));
        assert_eq!(parse_label("M0", 'M'), None);
        assert_eq!(parse_label("Mx", 'M'), None);
    }

    #[test]
    fn truncation() {
        assert_eq!(truncate_chars("hello", 10), "hello");
        assert_eq!(truncate_chars("héllo wörld", 5).chars().count(), 5);
    }
}
