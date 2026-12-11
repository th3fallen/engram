//! Small helpers shared by providers: reasoning stripping, JSON fences, keys, scores.

use engram_types::{Error, Result};

/// Remove reasoning blocks (`<think>…</think>`, `<thinking>…</thinking>`, `<reasoning>…</reasoning>`),
/// a stray leading block whose opening tag was part of the prompt template (text ending in `</think>`),
/// and an unterminated leading `<think>` (model ran out of tokens while thinking). Trims the result.
pub fn strip_reasoning(text: &str) -> String {
    const TAGS: &[&str] = &["think", "thinking", "reasoning"];
    let mut s = text.to_string();
    for tag in TAGS {
        let open = format!("<{tag}>");
        let close = format!("</{tag}>");
        // Closing tag without an opening one before it: everything up to it is reasoning.
        if let Some(ci) = s.find(&close)
            && s[..ci].find(&open).is_none()
        {
            s = s[ci + close.len()..].to_string();
        }
        while let Some(oi) = s.find(&open) {
            match s[oi..].find(&close) {
                Some(rel) => {
                    let end = oi + rel + close.len();
                    s.replace_range(oi..end, "");
                }
                None => {
                    // Unterminated: drop everything from the opening tag.
                    s.truncate(oi);
                    break;
                }
            }
        }
    }
    s.trim().to_string()
}

/// Strip a surrounding Markdown code fence (```json … ``` or ``` … ```). If the text is not
/// itself fenced but contains a fenced block and doesn't start with `{`/`[`, return that block.
pub fn strip_json_fence(text: &str) -> String {
    let t = text.trim();
    if let Some(inner) = fenced_body(t)
        && t.ends_with("```")
    {
        return inner;
    }
    if !(t.starts_with('{') || t.starts_with('['))
        && let Some(start) = t.find("```")
        && let Some(inner) = fenced_body(&t[start..])
    {
        return inner;
    }
    t.to_string()
}

fn fenced_body(t: &str) -> Option<String> {
    let rest = t.strip_prefix("```")?;
    // Skip the info string (e.g. "json") up to the first newline.
    let nl = rest.find('\n')?;
    let body = &rest[nl + 1..];
    let end = body.rfind("```").unwrap_or(body.len());
    Some(body[..end].trim().to_string())
}

/// Logistic sigmoid.
pub fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

/// If any score is outside 0..1, apply a sigmoid to all of them.
pub fn squash_scores(scores: &mut [f32]) {
    if scores.iter().any(|s| !(0.0..=1.0).contains(s)) {
        scores.iter_mut().for_each(|s| *s = sigmoid(*s));
    }
}

/// Resolve an API key: explicit value → `api_key_env` → conventional env vars.
/// `required` providers fail with a Config error naming the env var to set.
pub(crate) fn resolve_key(
    what: &str,
    provider: &str,
    explicit: &Option<String>,
    api_key_env: &Option<String>,
    defaults: &[&str],
    required: bool,
) -> Result<Option<String>> {
    if let Some(k) = explicit.as_ref().map(|k| k.trim()).filter(|k| !k.is_empty()) {
        return Ok(Some(k.to_string()));
    }
    let env = |name: &str| std::env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    if let Some(var) = api_key_env.as_ref().map(|v| v.trim()).filter(|v| !v.is_empty()) {
        if let Some(v) = env(var) {
            return Ok(Some(v));
        }
        if required {
            return Err(Error::Config(format!(
                "{what} provider `{provider}` needs an API key: environment variable {var} (from api_key_env) is not set"
            )));
        }
        return Ok(None);
    }
    for var in defaults {
        if let Some(v) = env(var) {
            return Ok(Some(v));
        }
    }
    if required {
        let var = defaults.first().copied().unwrap_or("API_KEY");
        return Err(Error::Config(format!(
            "{what} provider `{provider}` needs an API key: set the {var} environment variable (or `api_key` / `api_key_env` in the config)"
        )));
    }
    Ok(None)
}

/// `Some(trimmed)` for a non-empty string.
pub(crate) fn non_empty(s: &Option<String>) -> Option<String> {
    s.as_ref().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_think_blocks() {
        assert_eq!(strip_reasoning("<think>hmm\nok</think>\n\nHello"), "Hello");
        assert_eq!(strip_reasoning("A <think>x</think>B<think>y</think> C"), "A B C");
        assert_eq!(strip_reasoning("<think>never finished"), "");
        assert_eq!(strip_reasoning("answer <think>trailing"), "answer");
        assert_eq!(strip_reasoning("reasoning without opener</think>{\"a\":1}"), "{\"a\":1}");
        assert_eq!(strip_reasoning("<thinking>t</thinking>ok"), "ok");
        assert_eq!(strip_reasoning("  plain  "), "plain");
    }

    #[test]
    fn strips_fences() {
        assert_eq!(strip_json_fence("```json\n{\"a\":1}\n```"), "{\"a\":1}");
        assert_eq!(strip_json_fence("```\n[1,2]\n```"), "[1,2]");
        assert_eq!(strip_json_fence("{\"a\":1}"), "{\"a\":1}");
        assert_eq!(strip_json_fence("Here you go:\n```json\n{\"a\":1}\n```\nDone"), "{\"a\":1}");
    }

    #[test]
    fn sigmoid_squash() {
        let mut s = vec![0.2, 0.9];
        squash_scores(&mut s);
        assert_eq!(s, vec![0.2, 0.9]);
        let mut s = vec![-2.0, 3.0];
        squash_scores(&mut s);
        assert!(s[0] < 0.2 && s[1] > 0.9);
    }

    #[test]
    fn key_resolution() {
        let r = resolve_key("LLM", "x", &None, &None, &["ENGRAM_TEST_SURELY_UNSET_KEY"], true);
        match r {
            Err(Error::Config(m)) => assert!(m.contains("ENGRAM_TEST_SURELY_UNSET_KEY")),
            other => panic!("unexpected {other:?}"),
        }
        let r = resolve_key("LLM", "x", &Some(" k ".into()), &None, &["ENGRAM_TEST_SURELY_UNSET_KEY"], true);
        assert_eq!(r.unwrap().as_deref(), Some("k"));
        let r = resolve_key("LLM", "x", &None, &None, &["ENGRAM_TEST_SURELY_UNSET_KEY"], false);
        assert!(r.unwrap().is_none());
    }
}
