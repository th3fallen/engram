//! Entity resolution: map extracted mentions onto canonical entities (exact / alias / fuzzy merge).

use std::collections::HashMap;

use engram_text::{name_similarity, normalize_name};
use engram_types::*;

use crate::Engine;
use crate::extract::EntityMention;

/// Result of resolving a batch of mentions.
#[derive(Debug, Default)]
pub(crate) struct Resolved {
    /// normalize_name(mention) → (entity id, canonical name)
    pub by_key: HashMap<String, (Uuid, String)>,
    /// Canonical names in first-seen order.
    pub names: Vec<String>,
}

impl Resolved {
    pub fn lookup(&self, mention: &str) -> Option<&(Uuid, String)> {
        self.by_key.get(&normalize_name(mention))
    }
}

fn types_compatible(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || a.eq_ignore_ascii_case("other") || b.eq_ignore_ascii_case("other")
}

impl Engine {
    /// Resolve (and create / alias) entities for all mentions. Sequential so that later mentions in
    /// the same batch can merge with entities created earlier in it.
    pub(crate) async fn resolve_entities(&self, bank: &str, mentions: &[EntityMention]) -> Result<Resolved> {
        let mut resolved = Resolved::default();
        // Dedupe within the batch by normalized key (first spelling / type wins).
        let mut unique: Vec<(String, EntityMention)> = Vec::new();
        for m in mentions {
            let key = normalize_name(&m.name);
            if key.is_empty() || unique.iter().any(|(k, _)| *k == key) {
                continue;
            }
            unique.push((key, m.clone()));
        }
        if unique.is_empty() {
            return Ok(resolved);
        }

        // Exact / alias matches first.
        let mut pending: Vec<(String, EntityMention)> = Vec::new();
        for (key, m) in unique {
            match self.deps.store.find_entity(bank, &m.name).await? {
                Some(e) => {
                    let mut e = e;
                    // Upgrade a vague "other" type when we learn a concrete one.
                    if e.entity_type == "other" && m.entity_type != "other" {
                        e.entity_type = m.entity_type.clone();
                        e.last_seen = Utc::now();
                        self.deps.store.upsert_entity(&e, None).await?;
                    }
                    resolved.add(key, e.id, e.name);
                }
                None => pending.push((key, m)),
            }
        }
        if pending.is_empty() {
            return Ok(resolved);
        }

        let names: Vec<String> = pending.iter().map(|(_, m)| m.name.clone()).collect();
        let embeddings = self.embed_texts(&names).await?;
        let threshold = self.config.retain.entity_merge_threshold;
        for ((key, m), emb) in pending.into_iter().zip(embeddings) {
            // A previous iteration may have created an entity with the same key.
            if resolved.by_key.contains_key(&key) {
                continue;
            }
            // Name containment: "Priya" ↔ "Priya Raman", "Northwind" ↔ "Northwind Labs".
            if let Some(mut e) = self.containment_match(bank, &key, &m.entity_type).await {
                let m_tokens = key.split_whitespace().count();
                let e_tokens = normalize_name(&e.name).split_whitespace().count();
                if m_tokens > e_tokens {
                    // The fuller name becomes canonical; the short one stays as an alias.
                    let old = std::mem::replace(&mut e.name, m.name.trim().to_string());
                    if !e.aliases.iter().any(|a| normalize_name(a) == normalize_name(&old)) {
                        e.aliases.push(old);
                    }
                } else if !e.aliases.iter().any(|a| normalize_name(a) == key) {
                    e.aliases.push(m.name.trim().to_string());
                }
                if e.entity_type == "other" && m.entity_type != "other" {
                    e.entity_type = m.entity_type.clone();
                }
                e.last_seen = Utc::now();
                let name_emb = if m_tokens > e_tokens { Some(emb.as_slice()) } else { None };
                self.deps.store.upsert_entity(&e, name_emb).await?;
                resolved.add(key, e.id, e.name);
                continue;
            }
            let candidates = self.deps.store.search_entities(bank, &emb, 3).await.unwrap_or_else(|e| {
                tracing::warn!(error = %e, "entity search failed");
                Vec::new()
            });
            let best = candidates
                .into_iter()
                .filter(|(e, score)| {
                    *score >= threshold
                        && types_compatible(&e.entity_type, &m.entity_type)
                        && (name_similarity(&e.name, &m.name) >= 0.6
                            || e.aliases.iter().any(|a| name_similarity(a, &m.name) >= 0.6))
                })
                .max_by(|a, b| a.1.total_cmp(&b.1));
            match best {
                Some((mut e, _)) => {
                    let new_spelling = normalize_name(&e.name) != key
                        && !e.aliases.iter().any(|a| normalize_name(a) == key);
                    if new_spelling {
                        e.aliases.push(m.name.clone());
                    }
                    if e.entity_type == "other" && m.entity_type != "other" {
                        e.entity_type = m.entity_type.clone();
                    }
                    e.last_seen = Utc::now();
                    self.deps.store.upsert_entity(&e, None).await?;
                    resolved.add(key, e.id, e.name);
                }
                None => {
                    let e = Entity::new(bank, m.name.trim(), m.entity_type.clone());
                    self.deps.store.upsert_entity(&e, Some(&emb)).await?;
                    resolved.add(key, e.id, e.name);
                }
            }
        }
        Ok(resolved)
    }
}

/// True when the shorter token list is a prefix of the longer one, or (for ≥2 short tokens)
/// all of its tokens appear in the longer one.
fn tokens_contained(a: &[&str], b: &[&str]) -> bool {
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    if short.is_empty() || short.len() == long.len() {
        return false;
    }
    if long.starts_with(short) {
        return true;
    }
    short.len() >= 2 && short.iter().all(|t| long.contains(t))
}

impl Engine {
    /// Unique existing entity of a compatible type whose name tokens contain (or are contained
    /// in) the mention's tokens. Ambiguous matches (two "Priya"s) return None.
    async fn containment_match(&self, bank: &str, key: &str, entity_type: &str) -> Option<Entity> {
        let tokens: Vec<&str> = key.split_whitespace().collect();
        let first = *tokens.first()?;
        if first.chars().count() < 3 {
            return None;
        }
        let candidates = self.deps.store.list_entities(bank, Some(first), Page::new(50, 0)).await.ok()?;
        let mut hits: Vec<Entity> = candidates
            .into_iter()
            .filter(|e| types_compatible(&e.entity_type, entity_type))
            .filter(|e| {
                std::iter::once(e.name.as_str()).chain(e.aliases.iter().map(String::as_str)).any(|n| {
                    let nk = normalize_name(n);
                    let nt: Vec<&str> = nk.split_whitespace().collect();
                    tokens_contained(&tokens, &nt)
                })
            })
            .collect();
        if hits.len() == 1 { hits.pop() } else { None }
    }
}

impl Resolved {
    fn add(&mut self, key: String, id: Uuid, name: String) {
        if !self.names.contains(&name) {
            self.names.push(name.clone());
        }
        self.by_key.insert(key, (id, name));
    }
}

#[cfg(test)]
mod tests {
    use super::tokens_contained;

    #[test]
    fn containment() {
        assert!(tokens_contained(&["priya"], &["priya", "raman"]));
        assert!(tokens_contained(&["northwind", "labs"], &["northwind"]));
        assert!(tokens_contained(&["raman", "priya"], &["priya", "k", "raman"]));
        assert!(!tokens_contained(&["raman"], &["priya", "raman"]));
        assert!(!tokens_contained(&["priya"], &["priya"]));
        assert!(!tokens_contained(&["north"], &["northwind", "labs"]));
    }
}
