//! Entity-name normalization and similarity.

/// Characters stripped from both ends of a name. Deliberately excludes `+`, `#`, `&`, `@`, `$`
/// so "C++", "C#", "AT&T" survive.
fn is_edge_punct(c: char) -> bool {
    matches!(
        c,
        '"' | '\'' | '`' | '.' | ',' | ';' | ':' | '!' | '?' | '*' | '_' | '~' | '|' | '/' | '\\' | '-'
            | '“' | '”' | '‘' | '’' | '«' | '»' | '„' | '‚' | '‹' | '›' | '「' | '」' | '『' | '』'
            | '、' | '。' | '，' | '！' | '？' | '：' | '；' | '–' | '—' | '…'
    ) || c.is_whitespace()
}

fn strip_edges(s: &str) -> &str {
    let mut s = s.trim_matches(is_edge_punct);
    // Matched outer brackets: "(Alice)" -> "Alice", but keep "Foo (Bar)".
    loop {
        let stripped = [('(', ')'), ('[', ']'), ('{', '}'), ('<', '>'), ('（', '）'), ('【', '】')]
            .iter()
            .find_map(|(o, c)| s.strip_prefix(*o).and_then(|r| r.strip_suffix(*c)));
        match stripped {
            Some(inner) => s = inner.trim_matches(is_edge_punct),
            None => break,
        }
    }
    s
}

pub(crate) fn normalize_name(name: &str) -> String {
    let lower = name.to_lowercase();
    let collapsed = lower.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut s = strip_edges(&collapsed);
    if let Some(rest) = s.strip_prefix("the ")
        && !rest.trim().is_empty()
    {
        s = strip_edges(rest);
    }
    s.to_string()
}

/// Names longer than this are truncated for the O(n·m) similarity computation.
const MAX_SIM_CHARS: usize = 256;

fn jaro(a: &[char], b: &[char]) -> f64 {
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let window = (a.len().max(b.len()) / 2).saturating_sub(1);
    let mut a_m = vec![false; a.len()];
    let mut b_m = vec![false; b.len()];
    let mut matches = 0usize;
    for i in 0..a.len() {
        let lo = i.saturating_sub(window);
        let hi = (i + window + 1).min(b.len());
        for j in lo..hi {
            if !b_m[j] && a[i] == b[j] {
                a_m[i] = true;
                b_m[j] = true;
                matches += 1;
                break;
            }
        }
    }
    if matches == 0 {
        return 0.0;
    }
    let mut transpositions = 0usize;
    let mut k = 0usize;
    for i in 0..a.len() {
        if a_m[i] {
            while k < b.len() && !b_m[k] {
                k += 1;
            }
            if k < b.len() && a[i] != b[k] {
                transpositions += 1;
            }
            k += 1;
        }
    }
    let m = matches as f64;
    let t = (transpositions / 2) as f64;
    (m / a.len() as f64 + m / b.len() as f64 + (m - t) / m) / 3.0
}

pub(crate) fn jaro_winkler(a: &str, b: &str) -> f64 {
    let a: Vec<char> = a.chars().take(MAX_SIM_CHARS).collect();
    let b: Vec<char> = b.chars().take(MAX_SIM_CHARS).collect();
    let j = jaro(&a, &b);
    let prefix = a.iter().zip(b.iter()).take(4).take_while(|(x, y)| x == y).count() as f64;
    (j + prefix * 0.1 * (1.0 - j)).clamp(0.0, 1.0)
}

pub(crate) fn name_similarity(a: &str, b: &str) -> f32 {
    let na = normalize_name(a);
    let nb = normalize_name(b);
    if na.is_empty() || nb.is_empty() {
        return 0.0;
    }
    if na == nb {
        return 1.0;
    }
    jaro_winkler(&na, &nb) as f32
}
