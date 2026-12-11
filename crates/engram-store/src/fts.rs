//! FTS5 query sanitisation.

use std::collections::HashSet;

/// Maximum number of distinct terms sent to FTS5 for one query.
const MAX_TERMS: usize = 64;

/// Turns arbitrary user text into a safe FTS5 MATCH expression: word tokens (Unicode
/// alphanumeric runs), lower-cased, de-duplicated, each double-quoted, OR-ed together.
/// Returns `None` when the text has no word tokens (caller returns an empty result).
pub fn fts_query(q: &str) -> Option<String> {
    let mut seen = HashSet::new();
    let mut terms = Vec::new();
    for w in q.split(|c: char| !c.is_alphanumeric()) {
        if w.is_empty() {
            continue;
        }
        let w = w.to_lowercase();
        if seen.insert(w.clone()) {
            // Tokens are alphanumeric only, but escape quotes defensively anyway.
            terms.push(format!("\"{}\"", w.replace('"', "\"\"")));
            if terms.len() >= MAX_TERMS {
                break;
            }
        }
    }
    if terms.is_empty() {
        None
    } else {
        Some(terms.join(" OR "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes() {
        assert_eq!(fts_query(""), None);
        assert_eq!(fts_query("  \"\" ( ) * : 🎉 "), None);
        assert_eq!(
            fts_query("Alice AND bob*"),
            Some("\"alice\" OR \"and\" OR \"bob\"".into())
        );
        assert_eq!(fts_query("a a A"), Some("\"a\"".into()));
        assert_eq!(
            fts_query("naïve café"),
            Some("\"naïve\" OR \"café\"".into())
        );
    }
}
