//! In-memory brute-force vector index (one per bank), with the fields needed to evaluate a
//! `MemoryFilter` without touching SQLite.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, HashSet};

use chrono::{DateTime, Utc};
use engram_types::{Memory, MemoryFilter, MemoryKind, Metadata, ScoredId};
use rayon::prelude::*;
use uuid::Uuid;

/// Everything `MemoryFilter::matches` looks at, in compact form.
#[derive(Debug, Clone)]
pub struct FilterFields {
    pub kind: MemoryKind,
    pub user_id: Option<Box<str>>,
    pub agent_id: Option<Box<str>>,
    pub run_id: Option<Box<str>>,
    pub document_id: Option<Box<str>>,
    pub tags: Box<[String]>,
    /// `None` when the metadata map is empty.
    pub metadata: Option<Box<Metadata>>,
    /// occurred_start | mentioned_at
    pub start: DateTime<Utc>,
    /// occurred_end | occurred_start | mentioned_at
    pub end: DateTime<Utc>,
    pub consolidated: bool,
}

impl FilterFields {
    pub fn from_memory(m: &Memory) -> Self {
        Self {
            kind: m.kind,
            user_id: m.user_id.as_deref().map(Into::into),
            agent_id: m.agent_id.as_deref().map(Into::into),
            run_id: m.run_id.as_deref().map(Into::into),
            document_id: m.document_id.as_deref().map(Into::into),
            tags: m.tags.clone().into_boxed_slice(),
            metadata: if m.metadata.is_empty() {
                None
            } else {
                Some(Box::new(m.metadata.clone()))
            },
            start: m.occurred_start.unwrap_or(m.mentioned_at),
            end: m
                .occurred_end
                .or(m.occurred_start)
                .unwrap_or(m.mentioned_at),
            consolidated: m.consolidated,
        }
    }
}

/// Pre-processed filter for fast repeated evaluation. Mirrors `MemoryFilter::matches`.
pub struct CompiledFilter<'a> {
    f: &'a MemoryFilter,
    ids: Option<HashSet<Uuid>>,
}

impl<'a> CompiledFilter<'a> {
    pub fn new(f: &'a MemoryFilter) -> Self {
        Self {
            f,
            ids: f.ids.as_ref().map(|v| v.iter().copied().collect()),
        }
    }

    pub fn matches(&self, id: &Uuid, m: &FilterFields) -> bool {
        let f = self.f;
        if let Some(k) = &f.kinds
            && !k.contains(&m.kind)
        {
            return false;
        }
        fn eq(f: &Option<String>, v: &Option<Box<str>>) -> bool {
            f.as_ref().is_none_or(|f| v.as_deref() == Some(f.as_str()))
        }
        if !eq(&f.user_id, &m.user_id)
            || !eq(&f.agent_id, &m.agent_id)
            || !eq(&f.run_id, &m.run_id)
            || !eq(&f.document_id, &m.document_id)
        {
            return false;
        }
        if let Some(tags) = &f.tags
            && !tags.is_empty()
            && !tags.iter().any(|t| m.tags.contains(t))
        {
            return false;
        }
        if let Some(md) = &f.metadata
            && !md.is_empty()
        {
            match &m.metadata {
                None => return false,
                Some(mm) => {
                    if !md.iter().all(|(k, v)| mm.get(k) == Some(v)) {
                        return false;
                    }
                }
            }
        }
        if let Some(ts) = f.time_start
            && m.end < ts
        {
            return false;
        }
        if let Some(te) = f.time_end
            && m.start > te
        {
            return false;
        }
        if let Some(c) = f.consolidated
            && m.consolidated != c
        {
            return false;
        }
        if let Some(ids) = &self.ids
            && !ids.contains(id)
        {
            return false;
        }
        true
    }
}

pub struct Entry {
    pub id: Uuid,
    /// L2-normalised copy of the stored embedding.
    pub vec: Box<[f32]>,
    pub fields: FilterFields,
}

/// Slot-based store: stable indices, O(1) insert/remove, contiguous iteration.
#[derive(Default)]
pub struct BankVectors {
    slots: Vec<Option<Entry>>,
    index: HashMap<Uuid, usize>,
    free: Vec<usize>,
}

impl BankVectors {
    pub fn upsert(&mut self, id: Uuid, vec: Option<Vec<f32>>, fields: FilterFields) {
        if let Some(&slot) = self.index.get(&id) {
            if let Some(e) = self.slots[slot].as_mut() {
                e.fields = fields;
                if let Some(mut v) = vec {
                    if v.is_empty() {
                        self.remove(&id);
                        return;
                    }
                    engram_types::normalize(&mut v);
                    e.vec = v.into_boxed_slice();
                }
            }
            return;
        }
        let Some(mut v) = vec else { return };
        if v.is_empty() {
            return;
        }
        engram_types::normalize(&mut v);
        let entry = Entry {
            id,
            vec: v.into_boxed_slice(),
            fields,
        };
        let slot = if let Some(s) = self.free.pop() {
            self.slots[s] = Some(entry);
            s
        } else {
            self.slots.push(Some(entry));
            self.slots.len() - 1
        };
        self.index.insert(id, slot);
    }

    pub fn remove(&mut self, id: &Uuid) {
        if let Some(slot) = self.index.remove(id) {
            self.slots[slot] = None;
            self.free.push(slot);
        }
    }

    /// Exact top-`k` by cosine among entries matching `filter`. Ties broken by id.
    pub fn search(&self, query: &[f32], filter: &MemoryFilter, k: usize) -> Vec<ScoredId> {
        if k == 0 || query.is_empty() || self.index.is_empty() {
            return Vec::new();
        }
        let mut q = query.to_vec();
        engram_types::normalize(&mut q);
        let cf = CompiledFilter::new(filter);
        let k = k.min(self.index.len());
        let score = |e: &Entry| -> Option<Cand> {
            if e.vec.len() != q.len() || !cf.matches(&e.id, &e.fields) {
                return None;
            }
            Some(Cand {
                score: dot(&e.vec, &q),
                id: e.id,
            })
        };

        let top = if let Some(ids) = &filter.ids {
            // Only the listed ids can match: look them up directly.
            let mut seen = HashSet::new();
            let mut t = TopK::new(k);
            for id in ids {
                if !seen.insert(*id) {
                    continue;
                }
                if let Some(e) = self.index.get(id).and_then(|&s| self.slots[s].as_ref())
                    && let Some(c) = score(e)
                {
                    t.push(c);
                }
            }
            t
        } else {
            const CHUNK: usize = 2048;
            if self.slots.len() <= CHUNK {
                let mut t = TopK::new(k);
                for e in self.slots.iter().flatten() {
                    if let Some(c) = score(e) {
                        t.push(c);
                    }
                }
                t
            } else {
                self.slots
                    .par_chunks(CHUNK)
                    .map(|chunk| {
                        let mut t = TopK::new(k);
                        for e in chunk.iter().flatten() {
                            if let Some(c) = score(e) {
                                t.push(c);
                            }
                        }
                        t
                    })
                    .reduce(|| TopK::new(k), TopK::merge)
            }
        };
        top.into_sorted()
            .into_iter()
            .map(|c| ScoredId {
                id: c.id,
                score: c.score,
            })
            .collect()
    }
}

#[derive(Clone, Copy)]
struct Cand {
    score: f32,
    id: Uuid,
}

impl PartialEq for Cand {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for Cand {}
impl PartialOrd for Cand {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Cand {
    /// Greater = better: higher score, then smaller id.
    fn cmp(&self, o: &Self) -> Ordering {
        self.score
            .total_cmp(&o.score)
            .then_with(|| o.id.cmp(&self.id))
    }
}

/// Bounded min-heap keeping the `k` best candidates.
struct TopK {
    k: usize,
    heap: BinaryHeap<std::cmp::Reverse<Cand>>,
}

impl TopK {
    fn new(k: usize) -> Self {
        Self {
            k,
            heap: BinaryHeap::with_capacity(k.min(4096) + 1),
        }
    }
    fn push(&mut self, c: Cand) {
        if self.heap.len() < self.k {
            self.heap.push(std::cmp::Reverse(c));
        } else if let Some(worst) = self.heap.peek()
            && c > worst.0
        {
            self.heap.pop();
            self.heap.push(std::cmp::Reverse(c));
        }
    }
    fn merge(mut self, other: TopK) -> TopK {
        if self.heap.len() < other.heap.len() {
            return other.merge(self);
        }
        for c in other.heap {
            self.push(c.0);
        }
        self
    }
    fn into_sorted(self) -> Vec<Cand> {
        let mut v: Vec<Cand> = self.heap.into_iter().map(|r| r.0).collect();
        v.sort_by(|a, b| b.cmp(a));
        v
    }
}

/// Dot product with 8 independent accumulators so the compiler can vectorise it.
#[inline]
pub fn dot(a: &[f32], b: &[f32]) -> f32 {
    let n = a.len().min(b.len());
    let (a, b) = (&a[..n], &b[..n]);
    let mut acc = [0f32; 8];
    let (ca, ra) = a.as_chunks::<8>();
    let (cb, rb) = b.as_chunks::<8>();
    for (x, y) in ca.iter().zip(cb) {
        for i in 0..8 {
            acc[i] += x[i] * y[i];
        }
    }
    let mut s: f32 = acc.iter().sum();
    for (x, y) in ra.iter().zip(rb) {
        s += x * y;
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dot_matches_naive() {
        let a: Vec<f32> = (0..37).map(|i| (i as f32 * 0.37).sin()).collect();
        let b: Vec<f32> = (0..37).map(|i| (i as f32 * 0.11).cos()).collect();
        let naive: f32 = a.iter().zip(&b).map(|(x, y)| x * y).sum();
        assert!((dot(&a, &b) - naive).abs() < 1e-4);
    }

    #[test]
    fn topk_keeps_best() {
        let mut t = TopK::new(3);
        for i in 0..10 {
            t.push(Cand {
                score: i as f32,
                id: Uuid::from_u128(i),
            });
        }
        let v: Vec<f32> = t.into_sorted().iter().map(|c| c.score).collect();
        assert_eq!(v, vec![9.0, 8.0, 7.0]);
    }
}
