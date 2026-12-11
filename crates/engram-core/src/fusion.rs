//! Reciprocal rank fusion.

use std::collections::HashMap;

use engram_types::*;

#[derive(Debug, Clone)]
pub(crate) struct Fused {
    pub id: Uuid,
    pub rrf: f32,
    pub hits: Vec<StrategyHit>,
    /// Order of first appearance (tie-breaker).
    first_seen: usize,
}

/// Σ 1/(k + rank) over every list a candidate appears in (ranks are 1-based). Sorted by fused score
/// descending; ties broken by best single rank, then by first appearance.
pub(crate) fn rrf(lists: &[(Strategy, Vec<ScoredId>)], k: f32) -> Vec<Fused> {
    let k = if k.is_finite() && k >= 0.0 { k } else { 60.0 };
    let mut map: HashMap<Uuid, Fused> = HashMap::new();
    let mut counter = 0usize;
    for (strategy, list) in lists {
        let mut seen_in_list = std::collections::HashSet::new();
        for (i, hit) in list.iter().enumerate() {
            if !seen_in_list.insert(hit.id) {
                continue;
            }
            let rank = i + 1;
            let entry = map.entry(hit.id).or_insert_with(|| {
                counter += 1;
                Fused { id: hit.id, rrf: 0.0, hits: Vec::new(), first_seen: counter }
            });
            entry.rrf += 1.0 / (k + rank as f32);
            entry.hits.push(StrategyHit { strategy: *strategy, rank, score: hit.score });
        }
    }
    let mut out: Vec<Fused> = map.into_values().collect();
    out.sort_by(|a, b| {
        b.rrf
            .total_cmp(&a.rrf)
            .then_with(|| best_rank(a).cmp(&best_rank(b)))
            .then_with(|| a.first_seen.cmp(&b.first_seen))
    });
    out
}

fn best_rank(f: &Fused) -> usize {
    f.hits.iter().map(|h| h.rank).min().unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(n: usize) -> Vec<Uuid> {
        (0..n).map(|_| new_id()).collect()
    }

    #[test]
    fn fuses_and_orders() {
        let x = ids(4);
        let s = |id: Uuid, score: f32| ScoredId { id, score };
        let lists = vec![
            (Strategy::Semantic, vec![s(x[0], 0.9), s(x[1], 0.8), s(x[2], 0.7)]),
            (Strategy::Keyword, vec![s(x[1], 3.0), s(x[3], 2.0)]),
        ];
        let f = rrf(&lists, 60.0);
        assert_eq!(f.len(), 4);
        assert_eq!(f[0].id, x[1]); // in both lists
        assert_eq!(f[0].hits.len(), 2);
        assert!((f[0].rrf - (1.0 / 62.0 + 1.0 / 61.0)).abs() < 1e-6);
        assert_eq!(f[1].id, x[0]);
        // x[3] (rank 2 keyword) and x[2] (rank 3 semantic): x[3] higher
        assert_eq!(f[2].id, x[3]);
        assert_eq!(f[3].id, x[2]);
    }

    #[test]
    fn duplicates_within_a_list_count_once() {
        let x = ids(1);
        let lists = vec![(Strategy::Graph, vec![ScoredId { id: x[0], score: 1.0 }, ScoredId { id: x[0], score: 0.5 }])];
        let f = rrf(&lists, 60.0);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].hits.len(), 1);
    }
}
