//! Evaluation dataset: scenarios (multi-session chat histories) + questions with gold answers.

use std::path::Path;

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

pub const CATEGORIES: [&str; 8] = [
    "single_hop",
    "multi_hop",
    "temporal",
    // Needs world knowledge or inference on top of the memories (LoCoMo category 3).
    "open_domain",
    "knowledge_update",
    "preference",
    "assistant_experience",
    "abstention",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scenario {
    pub id: String,
    #[serde(default)]
    pub description: String,
    /// Display name of the user in the transcripts.
    pub user_name: String,
    /// Bank background (who the memory owner is).
    #[serde(default)]
    pub background: Option<String>,
    /// "Now" for answering; default = last session + 1 day.
    #[serde(default)]
    pub reference_time: Option<DateTime<Utc>>,
    /// Retain `context` for every session; default "chat session between <user> and their AI
    /// assistant". Set it for transcripts between two people.
    #[serde(default)]
    pub session_context: Option<String>,
    pub sessions: Vec<Session>,
    pub questions: Vec<Question>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub timestamp: DateTime<Utc>,
    pub turns: Vec<Turn>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Turn {
    pub role: String,
    pub content: String,
    /// Speaker shown in the transcript; default the scenario's user name for "user" turns and
    /// "Assistant" otherwise.
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Question {
    pub id: String,
    pub category: String,
    pub question: String,
    pub answer: String,
    /// Every group must be matched by at least one retrieved memory (case-insensitive substring);
    /// a group is a string or a list of alternatives. Empty for abstention questions.
    #[serde(default)]
    pub evidence_keywords: Vec<KeywordGroup>,
    #[serde(default)]
    pub evidence_sessions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum KeywordGroup {
    One(String),
    Any(Vec<String>),
}

impl KeywordGroup {
    pub fn matches(&self, text_lc: &str) -> bool {
        match self {
            KeywordGroup::One(s) => text_lc.contains(&s.to_lowercase()),
            KeywordGroup::Any(v) => v.iter().any(|s| text_lc.contains(&s.to_lowercase())),
        }
    }
}

impl Scenario {
    pub fn reference_time(&self) -> DateTime<Utc> {
        self.reference_time.unwrap_or_else(|| {
            self.sessions.iter().map(|s| s.timestamp).max().unwrap_or_else(Utc::now) + Duration::days(1)
        })
    }
}

/// Smallest k such that the union of the first k texts covers every keyword group.
pub fn coverage_rank(groups: &[KeywordGroup], texts: &[String]) -> Option<usize> {
    if groups.is_empty() {
        return None;
    }
    let mut covered = vec![false; groups.len()];
    for (i, t) in texts.iter().enumerate() {
        let lc = t.to_lowercase();
        for (g, c) in groups.iter().zip(covered.iter_mut()) {
            if !*c && g.matches(&lc) {
                *c = true;
            }
        }
        if covered.iter().all(|c| *c) {
            return Some(i + 1);
        }
    }
    None
}

pub fn load_dir(dir: &Path) -> Result<Vec<Scenario>> {
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .with_context(|| format!("reading {}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    paths.sort();
    let mut out = Vec::new();
    for p in paths {
        let text = std::fs::read_to_string(&p).with_context(|| format!("reading {}", p.display()))?;
        let s: Scenario = serde_json::from_str(&text).with_context(|| format!("parsing {}", p.display()))?;
        validate(&s).with_context(|| format!("validating {}", p.display()))?;
        out.push(s);
    }
    if out.is_empty() {
        bail!("no *.json scenarios in {}", dir.display());
    }
    Ok(out)
}

fn validate(s: &Scenario) -> Result<()> {
    let mut ids = std::collections::HashSet::new();
    for q in &s.questions {
        if !CATEGORIES.contains(&q.category.as_str()) {
            bail!("question {} has unknown category {}", q.id, q.category);
        }
        if !ids.insert(q.id.clone()) {
            bail!("duplicate question id {}", q.id);
        }
        if q.category != "abstention" && q.evidence_keywords.is_empty() {
            bail!("question {} needs evidence_keywords", q.id);
        }
        for sid in &q.evidence_sessions {
            if !s.sessions.iter().any(|x| &x.id == sid) {
                bail!("question {} references unknown session {sid}", q.id);
            }
        }
    }
    for w in s.sessions.windows(2) {
        if w[1].timestamp <= w[0].timestamp {
            bail!("sessions must be in chronological order ({} / {})", w[0].id, w[1].id);
        }
    }
    for sess in &s.sessions {
        for t in &sess.turns {
            if t.role != "user" && t.role != "assistant" {
                bail!("session {} has a turn with role {}", sess.id, t.role);
            }
        }
    }
    Ok(())
}
