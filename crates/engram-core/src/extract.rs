//! Fact extraction: prompt building and tolerant parsing of LLM output.

use chrono::{DateTime, Utc};
use engram_types::*;
use serde_json::Value;


use crate::prompts;
use crate::util::{describe_time, json_str};

/// An entity mention inside an extracted fact.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EntityMention {
    pub name: String,
    pub entity_type: String,
}

/// One extracted fact.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ExtractedFact {
    pub text: String,
    pub kind: MemoryKind,
    pub occurred_start: Option<DateTime<Utc>>,
    pub occurred_end: Option<DateTime<Utc>>,
    pub entities: Vec<EntityMention>,
    /// Indices (into the global fact list) of earlier facts that caused this one.
    pub causes: Vec<usize>,
}

pub(crate) struct ExtractInput<'a> {
    pub chunk: &'a str,
    pub timestamp: DateTime<Utc>,
    pub context: Option<&'a str>,
    pub background: &'a str,
}

/// Pre-resolved relative dates around `ts`. Small models resolve "last Monday" / "by March"
/// unreliably; giving them a lookup table makes date resolution mostly a copy task.
pub(crate) fn date_cheatsheet(ts: DateTime<Utc>) -> String {
    use chrono::{Datelike, Duration, NaiveDate};
    let today = ts.date_naive();
    let d = |n: NaiveDate| format!("{} ({})", n.format("%Y-%m-%d"), n.format("%A"));
    let mut lines = vec![
        format!("- today = {}", d(today)),
        format!("- yesterday = {}", d(today - Duration::days(1))),
        format!("- tomorrow = {}", d(today + Duration::days(1))),
    ];
    let wd = today.weekday().num_days_from_monday() as i64;
    let this_monday = today - Duration::days(wd);
    let last_monday = this_monday - Duration::days(7);
    lines.push(format!(
        "- this week = {} .. {}; last week = {} .. {}",
        this_monday.format("%Y-%m-%d"),
        (this_monday + Duration::days(6)).format("%Y-%m-%d"),
        last_monday.format("%Y-%m-%d"),
        (last_monday + Duration::days(6)).format("%Y-%m-%d")
    ));
    // "last <weekday>" = most recent such day strictly before today; "next <weekday>" = next after.
    let mut last = Vec::new();
    let mut next = Vec::new();
    for back in 1..=7 {
        let day = today - Duration::days(back);
        last.push(format!("{} = {}", day.format("%A"), day.format("%Y-%m-%d")));
        let fwd = today + Duration::days(back);
        next.push(format!("{} = {}", fwd.format("%A"), fwd.format("%Y-%m-%d")));
    }
    lines.push(format!("- last/most recent: {}", last.join(", ")));
    lines.push(format!("- next/coming: {}", next.join(", ")));
    // Month names: most recent past occurrence and next future occurrence.
    let mut past = Vec::new();
    let mut future = Vec::new();
    for m in 1..=12u32 {
        let name = NaiveDate::from_ymd_opt(2000, m, 1).map(|x| x.format("%B").to_string()).unwrap_or_default();
        let (py, fy) = if m < today.month() {
            (today.year(), today.year() + 1)
        } else if m == today.month() {
            (today.year(), today.year())
        } else {
            (today.year() - 1, today.year())
        };
        past.push(format!("{name} {py}"));
        future.push(format!("{name} {fy}"));
    }
    lines.push(format!("- month names in past-tense statements: {}", past.join(", ")));
    lines.push(format!(
        "- month names in plans, deadlines, \"by …\", \"next …\" (future): {}",
        future.join(", ")
    ));
    lines.join("\n")
}

pub(crate) fn build_request(input: &ExtractInput<'_>, temperature: f32) -> LlmRequest {
    let mut user = format!(
        "Reference timestamp (now): {}\nDate lookup (use these exact values when resolving relative dates):\n{}\n",
        describe_time(input.timestamp),
        date_cheatsheet(input.timestamp)
    );
    if let Some(c) = input.context.filter(|c| !c.trim().is_empty()) {
        user.push_str(&format!("Context of the input: {}\n", c.trim()));
    }
    if !input.background.trim().is_empty() {
        user.push_str(&format!("Memory owner's perspective / background: {}\n", input.background.trim()));
    }
    user.push_str("\nInput:\n<<<\n");
    user.push_str(&engram_text::annotate_relative_dates(input.chunk, input.timestamp));
    user.push_str("\n>>>");
    LlmRequest::new(prompts::extract_system(), user)
        .with_schema(prompts::extract_schema())
        .temperature(temperature)
}

/// Appended to the input when the first reply was unusable (typically a repetition loop that ran
/// into the output-token limit).
const TERSE_RETRY_HINT: &str = "\n\nKeep every fact to one or two sentences and never repeat yourself. Reply with the complete JSON object.";

/// Run extraction for one chunk. `Err` only on transport failures; unusable output → `Ok([])`.
///
/// Small local models occasionally fall into a repetition loop inside one fact and run into the
/// output limit, which truncates the JSON. The complete facts before the cut are salvaged and the
/// chunk is retried once from scratch (warmer, with a brevity hint); the better result wins.
pub(crate) async fn extract_chunk(llm: &dyn Llm, input: ExtractInput<'_>, temperature: f32) -> Result<Vec<ExtractedFact>> {
    let req = build_request(&input, temperature);
    let first = llm.complete(&req).await?;
    let salvaged = match facts_from_reply(&first.text) {
        Reply::Complete(f) => return Ok(clean_facts(f, input.timestamp)),
        Reply::Salvaged(f) => f,
        Reply::Unusable => Vec::new(),
    };
    tracing::warn!(
        output_tokens = ?first.output_tokens,
        salvaged = salvaged.len(),
        reply = %crate::util::truncate_chars(&first.text, 160),
        "fact extraction reply was incomplete (repetition loop or truncation); retrying"
    );
    let mut retry = req;
    retry.temperature = Some((temperature + 0.4).min(1.0));
    if let Some(m) = retry.messages.last_mut() {
        m.content.push_str(TERSE_RETRY_HINT);
    }
    let second = llm.complete(&retry).await?;
    let facts = match facts_from_reply(&second.text) {
        Reply::Complete(f) => f,
        Reply::Salvaged(f) if f.len() > salvaged.len() => f,
        _ if !salvaged.is_empty() => salvaged,
        _ => {
            tracing::warn!(reply = %crate::util::truncate_chars(&second.text, 200), "fact extraction returned unusable output twice; skipping chunk");
            Vec::new()
        }
    };
    Ok(clean_facts(facts, input.timestamp))
}

const FACT_LIST_KEYS: [&str; 4] = ["facts", "items", "memories", "memory"];

enum Reply {
    Complete(Vec<ExtractedFact>),
    Salvaged(Vec<ExtractedFact>),
    Unusable,
}

fn facts_from_reply(text: &str) -> Reply {
    match engram_text::extract_json(text) {
        // `extract_json` falls back to the first balanced inner object, which for a truncated
        // reply is a lone fact; only a reply carrying the list itself (or `{}`) is complete.
        Ok(v @ Value::Object(_))
            if FACT_LIST_KEYS.iter().any(|k| v.get(*k).is_some_and(Value::is_array))
                || v.as_object().is_some_and(|o| o.is_empty()) =>
        {
            return Reply::Complete(parse_facts(&v));
        }
        // Same for arrays: the fallback may surface a nested `"causes": []` or `"entities": […]`.
        Ok(Value::Array(a)) => {
            let facts = parse_facts(&serde_json::json!({ "items": a }));
            if !facts.is_empty() {
                return Reply::Complete(facts);
            }
        }
        _ => {}
    }
    let items = engram_text::salvage_json_array_items(text);
    if items.is_empty() {
        Reply::Unusable
    } else {
        Reply::Salvaged(parse_facts(&serde_json::json!({ "facts": items })))
    }
}

/// Cut a fact whose text degenerated into repetition: drop sentences that repeat an earlier one
/// (compared by their first 48 lowercase chars) and cap the length at a sentence boundary.
fn tame_runaway(text: &str) -> String {
    const MAX_CHARS: usize = 700;
    if text.len() <= 240 {
        return text.to_string();
    }
    let mut seen = std::collections::HashSet::new();
    let mut out = String::new();
    for sentence in text.split_inclusive(". ") {
        let key: String = sentence.trim().to_lowercase().chars().take(48).collect();
        if !seen.insert(key) {
            continue;
        }
        if !out.is_empty() && out.chars().count() + sentence.chars().count() > MAX_CHARS {
            break;
        }
        out.push_str(sentence);
    }
    let out = out.trim().to_string();
    if out.chars().count() > MAX_CHARS { out.chars().take(MAX_CHARS).collect() } else { out }
}

/// Tolerant parser: accepts `{"facts": [...]}`, `{"items": [...]}`, `{"memories": [...]}` and
/// items that are either objects or plain strings. Causes are indices within this list.
pub(crate) fn parse_facts(v: &Value) -> Vec<ExtractedFact> {
    let arr = FACT_LIST_KEYS
        .iter()
        .find_map(|k| v.get(*k).and_then(|x| x.as_array()));
    let Some(arr) = arr else {
        if !v.as_object().is_some_and(|o| o.is_empty()) {
            tracing::warn!("fact extraction output had no `facts` array; ignoring");
        }
        return Vec::new();
    };
    // Map from LLM index to our index (we drop invalid items).
    let mut index_map: Vec<Option<usize>> = Vec::with_capacity(arr.len());
    let mut out: Vec<ExtractedFact> = Vec::new();
    for item in arr {
        let fact = match item {
            Value::String(s) if !s.trim().is_empty() => Some(ExtractedFact {
                text: s.trim().to_string(),
                kind: MemoryKind::World,
                occurred_start: None,
                occurred_end: None,
                entities: Vec::new(),
                causes: Vec::new(),
            }),
            Value::Object(_) => parse_fact_object(item, out.len(), &index_map),
            _ => None,
        };
        match fact {
            Some(f) => {
                index_map.push(Some(out.len()));
                out.push(f);
            }
            None => index_map.push(None),
        }
    }
    out
}

fn parse_fact_object(item: &Value, own_index: usize, index_map: &[Option<usize>]) -> Option<ExtractedFact> {
    let text = ["text", "fact", "memory", "content"].iter().find_map(|k| json_str(item, k))?.to_string();
    let kind = json_str(item, "kind")
        .or_else(|| json_str(item, "type"))
        .and_then(MemoryKind::parse)
        .map(|k| if k == MemoryKind::Experience { k } else { MemoryKind::World })
        .unwrap_or(MemoryKind::World);
    let start = date_field(item, &["occurred_start", "start", "date", "when"]);
    let end = date_field(item, &["occurred_end", "end"]);
    let (occurred_start, occurred_end) = match (start, end) {
        (Some((s, e)), None) => (Some(s), Some(e)),
        (Some((s, _)), Some((_, e))) => {
            if e >= s {
                (Some(s), Some(e))
            } else {
                (Some(s), Some(s))
            }
        }
        (None, Some((s, e))) => (Some(s), Some(e)),
        (None, None) => (None, None),
    };
    let mut entities: Vec<EntityMention> = Vec::new();
    if let Some(list) = item.get("entities").and_then(|x| x.as_array()) {
        for e in list {
            let (name, ty) = match e {
                Value::String(s) => (s.trim().to_string(), "other".to_string()),
                Value::Object(_) => {
                    let Some(name) = json_str(e, "name").or_else(|| json_str(e, "entity")) else { continue };
                    let ty = json_str(e, "type").or_else(|| json_str(e, "entity_type")).unwrap_or("other");
                    (name.to_string(), normalize_type(ty))
                }
                _ => continue,
            };
            if name.is_empty() || name.chars().count() > 200 {
                continue;
            }
            if !entities.iter().any(|m| m.name == name) {
                entities.push(EntityMention { name, entity_type: ty });
            }
        }
    }
    let mut causes = Vec::new();
    if let Some(list) = item.get("causes").and_then(|x| x.as_array()) {
        for c in list {
            let idx = c.as_u64().map(|n| n as usize).or_else(|| c.as_str().and_then(|s| s.trim().parse().ok()));
            if let Some(i) = idx {
                // Only earlier facts that survived parsing.
                if let Some(Some(mapped)) = index_map.get(i)
                    && *mapped < own_index && !causes.contains(mapped) {
                        causes.push(*mapped);
                    }
            }
        }
    }
    Some(ExtractedFact { text, kind, occurred_start, occurred_end, entities, causes })
}

/// Entity names that are never useful graph nodes.
fn junk_entity(name: &str) -> bool {
    const STOP: &[&str] = &[
        "user", "the user", "users", "assistant", "the assistant", "ai", "ai assistant", "bot", "agent",
        "the agent", "i", "me", "my", "you", "we", "us", "they", "he", "she", "someone", "people",
    ];
    let n = engram_text::normalize_name(name);
    if n.is_empty() || STOP.contains(&n.as_str()) || name.contains("REDACTED") {
        return true;
    }
    // snake_case identifiers (e.g. redaction kinds like `openai_api_key`) are not entities.
    let snake = n.contains('_') && !n.contains(' ') && n.chars().all(|c| c.is_ascii_lowercase() || c == '_' || c.is_ascii_digit());
    snake || n.chars().all(|c| c.is_ascii_digit() || c.is_ascii_punctuation() || c.is_whitespace())
}

/// Generic common-noun "entities" ("vegetarian", "team lunch", "backend engineer"): all-lowercase
/// Latin text that is either multi-word or typed as a concept/other/event. Proper nouns are
/// capitalised; lowercase product names ("npm", "kubectl") are typically typed `product`.
fn generic_entity(name: &str, entity_type: &str) -> bool {
    let t = name.trim();
    let latin_lower = t.chars().any(|c| c.is_ascii_alphabetic())
        && t.chars().all(|c| !c.is_alphabetic() || c.is_ascii_lowercase());
    if !latin_lower {
        return false;
    }
    t.split_whitespace().count() >= 2 || matches!(entity_type, "concept" | "other" | "event")
}

/// Post-process extracted facts: drop facts that only restate redacted secrets, drop junk
/// entities, and repair the common small-model date mistake of using "now" as the end of a range.
pub(crate) fn clean_facts(facts: Vec<ExtractedFact>, timestamp: DateTime<Utc>) -> Vec<ExtractedFact> {
    let mut index_map: Vec<Option<usize>> = Vec::with_capacity(facts.len());
    let mut out: Vec<ExtractedFact> = Vec::new();
    for mut f in facts {
        f.text = tame_runaway(&f.text);
        if f.text.contains("[REDACTED") {
            index_map.push(None);
            continue;
        }
        f.entities.retain(|e| !junk_entity(&e.name) && !generic_entity(&e.name, &e.entity_type));
        // Small models label the *user's* experiences as "experience"; that kind is reserved for
        // what the assistant did. Facts are written with "The assistant" as subject for those.
        let about_assistant = {
            let t = f.text.to_lowercase();
            t.starts_with("the assistant") || t.starts_with("assistant ") || t.contains(" the assistant ")
        };
        if f.kind == MemoryKind::Experience && !about_assistant {
            f.kind = MemoryKind::World;
        } else if f.kind == MemoryKind::World && f.text.to_lowercase().starts_with("the assistant") {
            f.kind = MemoryKind::Experience;
        }
        if let (Some(s), Some(e)) = (f.occurred_start, f.occurred_end) {
            let end_is_now = (e - timestamp).num_seconds().abs() <= 60;
            if end_is_now && (e - s).num_hours() >= 24 {
                // "X happened last Monday" → [Monday, now] is wrong; it's a single day.
                f.occurred_end = Some(s);
            }
        }
        f.causes = f.causes.iter().filter_map(|c| index_map.get(*c).copied().flatten()).collect();
        index_map.push(Some(out.len()));
        out.push(f);
    }
    out
}

fn date_field(item: &Value, keys: &[&str]) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
    keys.iter().find_map(|k| json_str(item, k)).and_then(engram_text::parse_date_loose)
}

pub(crate) fn normalize_type(t: &str) -> String {
    let t = t.trim().to_lowercase();
    let mapped = match t.as_str() {
        "person" | "people" | "human" | "user" | "individual" => "person",
        "organization" | "organisation" | "org" | "company" | "team" | "institution" => "organization",
        "place" | "location" | "city" | "country" | "gpe" | "loc" => "place",
        "product" | "tool" | "software" | "technology" | "app" => "product",
        "event" => "event",
        "concept" | "topic" | "idea" | "skill" => "concept",
        _ => "other",
    };
    mapped.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ts(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }

    #[test]
    fn cheatsheet_resolves_weekdays_and_future_months() {
        // 2026-11-20 is a Friday.
        let c = date_cheatsheet(ts("2026-11-20T18:00:00Z"));
        assert!(c.contains("today = 2026-11-20 (Friday)"), "{c}");
        assert!(c.contains("Monday = 2026-11-16"), "{c}");
        assert!(c.contains("Monday = 2026-11-23"), "{c}");
        assert!(c.contains("last week = 2026-11-09 .. 2026-11-15"), "{c}");
        let future = c.lines().find(|l| l.contains("(future)")).unwrap();
        assert!(future.contains("March 2027") && future.contains("December 2026"), "{future}");
        let past = c.lines().find(|l| l.contains("past-tense")).unwrap();
        assert!(past.contains("March 2026") && past.contains("December 2025"), "{past}");
    }

    #[test]
    fn clean_facts_filters_secrets_junk_entities_and_fixes_now_ranges() {
        let now = ts("2026-11-20T18:00:00Z");
        let v = json!({"facts": [
            {"text": "Sam started at Northwind on 2026-11-16", "occurred_start": "2026-11-16", "occurred_end": "2026-11-20T18:00:00Z",
             "entities": [{"name": "Sam", "type": "person"}, {"name": "user", "type": "person"}, {"name": "backend_engineer", "type": "other"},
                          {"name": "team lunch", "type": "event"}, {"name": "vegetarian", "type": "concept"}, {"name": "npm", "type": "product"}]},
            {"text": "The user's api key is [REDACTED:openai_api_key]"},
            {"text": "Sam's key for openai_api_key is [REDACTED]."},
            {"text": "Sam moved to Lyon", "kind": "experience", "causes": [0, 1, 2]},
            {"text": "The assistant recommended a RAV4 Hybrid.", "kind": "world"}
        ]});
        let facts = clean_facts(parse_facts(&v), now);
        assert_eq!(facts.len(), 3);
        assert_eq!(facts[1].kind, MemoryKind::World, "user's own move is not an assistant experience");
        assert_eq!(facts[2].kind, MemoryKind::Experience);
        let names: Vec<&str> = facts[0].entities.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["Sam", "npm"]);
        assert_eq!(facts[0].occurred_end, facts[0].occurred_start);
        assert_eq!(facts[1].causes, vec![0]);
    }

    #[test]
    fn parses_strings_and_objects() {
        let v = json!({"facts": ["  plain fact ", {"text": "Bob moved", "kind": "Experience",
            "entities": [{"name": "Bob", "type": "PERSON"}, "Lyon", {"type": "x"}], "causes": [0, 5, "0"]},
            42, {"kind": "world"}]});
        let f = parse_facts(&v);
        assert_eq!(f.len(), 2);
        assert_eq!(f[0].text, "plain fact");
        assert_eq!(f[1].kind, MemoryKind::Experience);
        assert_eq!(f[1].entities.len(), 2);
        assert_eq!(f[1].entities[0].entity_type, "person");
        assert_eq!(f[1].causes, vec![0]);
    }

    #[test]
    fn garbage_is_empty() {
        assert!(parse_facts(&json!({"nope": 1})).is_empty());
        assert!(parse_facts(&json!({"facts": "x"})).is_empty());
        assert!(parse_facts(&json!({"facts": [null, 1, []]})).is_empty());
    }

    #[test]
    fn causes_skip_dropped_items() {
        let v = json!({"facts": [null, {"text": "a"}, {"text": "b", "causes": [1, 0, 2]}]});
        let f = parse_facts(&v);
        assert_eq!(f.len(), 2);
        assert_eq!(f[1].causes, vec![0]);
    }
}

#[cfg(test)]
mod runaway_tests {
    use super::*;
    use engram_types::testing::MockLlm;

    #[test]
    fn repeated_sentences_are_removed() {
        let s = "The MEPS paper was rejected on 2026-10-01. ".to_string() + &"Reviewer 2 criticised the sample size. ".repeat(30);
        let t = tame_runaway(s.trim());
        assert_eq!(t, "The MEPS paper was rejected on 2026-10-01. Reviewer 2 criticised the sample size.");
    }

    #[tokio::test]
    async fn truncated_reply_is_retried_and_salvaged() {
        let ts: DateTime<Utc> = "2026-10-02T12:00:00Z".parse().unwrap();
        let input = || ExtractInput { chunk: "Priya: The paper got rejected.", timestamp: ts, context: None, background: "" };
        // First reply loops and is cut off; the retry is clean.
        let llm = MockLlm::new();
        llm.push(r#"{"facts": [{"text": "The paper was rejected.", "kind": "world"}, {"text": "and and and and"#);
        llm.push(r#"{"facts": [{"text": "The paper was rejected."}, {"text": "Priya will resubmit."}]}"#);
        let facts = extract_chunk(&llm, input(), 0.1).await.unwrap();
        assert_eq!(facts.len(), 2);
        assert_eq!(llm.request_count(), 2);
        // Both replies truncated: keep what was salvaged.
        let llm = MockLlm::new();
        llm.push(r#"{"facts": [{"text": "The paper was rejected."}, {"text": "loop"#);
        llm.push(r#"{"facts": [{"text": "loop"#);
        let facts = extract_chunk(&llm, input(), 0.1).await.unwrap();
        assert_eq!(facts.len(), 1);
    }
}

#[cfg(test)]
mod real_truncation {
    #[test]
    /// A real qwen3:30b reply that looped inside its first fact until the 4096-token limit.
    fn real_truncated_reply_is_not_complete() {
        let t = include_str!("../tests/fixtures/truncated_extraction.txt");
        match super::facts_from_reply(t) {
            super::Reply::Complete(f) => panic!("complete with {} facts: {:?}", f.len(), f.iter().map(|x| &x.text[..x.text.len().min(80)]).collect::<Vec<_>>()),
            super::Reply::Salvaged(_) | super::Reply::Unusable => {}
        }
    }
}
