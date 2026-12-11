# engram-eval run 2026-12-10 02:18 UTC

- answer mode: `reflect`, consolidate: `false`, llm: `ollama/qwen3:8b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run3/consol/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **88.6%** (70/79) |
| abstention | 100.0% (8/8) |
| assistant_experience | 66.7% (8/12) |
| knowledge_update | 94.4% (17/18) |
| multi_hop | 88.9% (8/9) |
| preference | 100.0% (7/7) |
| single_hop | 90.0% (9/10) |
| temporal | 86.7% (13/15) |
| retrieval hit@k (non-abstention) | 90.1% |
| evidence stored at all | 94.4% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 80.3% / 85.9% / 90.1% / 91.5%, 0.713 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 77.5% / 87.3% / 90.1% / 93.0%, 0.633 |
| sessions with no memory events | 0 |
| reflect cited-source hit | 88.7% |
| retain latency mean / p95 | 3113 / 4573 ms |
| recall latency mean / p95 | 355 / 453 ms |
| answer latency mean / p95 | 855 / 1096 ms |
| memories / entities / links / observations | 241 / 101 / 512 / 24 |
| memories by kind | {"experience": 14, "observation": 24, "opinion": 0, "world": 203} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 85.0% (17/20) |
| hal | 95.0% (19/20) |
| maya | 78.9% (15/19) |
| priya | 95.0% (19/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 4 |
| extraction_missed | 3 |
| ranked_too_low | 2 |

## Failed questions

- **daniel-08** (knowledge_update) _When did Daniel's second location open?_
  - gold: October 3, 2026 (originally planned for September, delayed by permits).
  - answer: Daniel's second location opened on 2026-10-01.
  - judge: Candidate date (2026-10-01) differs from gold date (October 3, 2026)
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(4)
- **daniel-12** (multi_hop) _Who runs Daniel's Round Rock location, and where did she work before joining Crumb & Co.?_
  - gold: Sofia Ramirez; she previously ran the pastry program at a hotel in San Antonio.
  - answer: Sofia runs Daniel's Round Rock location. Before joining Crumb & Co., she worked at a local café in Austin.
  - judge: Candidate incorrectly states 'local café in Austin' instead of 'hotel in San Antonio'
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(29) rank(no-rerank)=Some(11)
- **daniel-16** (assistant_experience) _Which point-of-sale system did the assistant recommend to Daniel?_
  - gold: Toast (over Square).
  - answer: The assistant recommended Toast as the point-of-sale system for Daniel's bakery, as it resulted in smoother pre-orders. However, Daniel cut off pre-orders for Toast on November 22, 2026, and turned off the online pre-order item automatically on the same day.
  - judge: Candidate mentions Toast but incorrectly states Daniel cut off pre-orders on November 22, 2026, which contradicts the gold answer's focus on the recommendation itself.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(2)
- **hal-16** (assistant_experience) _What did the assistant recommend to keep the woodchuck out of Hal's garden?_
  - gold: A hardware cloth (or welded wire) fence about 3-4 feet tall with the bottom buried about 12 inches deep and bent outward.
  - answer: The assistant recommended spacing plants farther apart, mulching, pruning the lower leaves, or using a more resistant heirloom like Cherokee Purple for the garden next year.
  - judge: Candidate provides different recommendations not matching the gold answer's key information.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-02** (single_hop) _What breed is Maya's dog?_
  - gold: A border collie mix (two years old when adopted).
  - answer: Maya's dog is named Biscuit, but the breed is not explicitly mentioned in the memories.
  - judge: Candidate does not state the breed, only says it's not mentioned.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(47) rank(no-rerank)=None
- **maya-11** (temporal) _About how many months after adopting her dog did Maya move to Seattle?_
  - gold: About four and a half months (adopted February 7, moved June 27, 2026); answers of roughly 4-5 months are correct.
  - answer: Maya moved to Seattle approximately 7 months after adopting her dog.
  - judge: Candidate states 7 months, which contradicts the gold's 4.5 months.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(4) rank(no-rerank)=Some(3)
- **maya-15** (assistant_experience) _Which training plan did the assistant recommend for Maya's first half marathon?_
  - gold: The Hal Higdon Novice (Novice 1) 12-week half-marathon plan.
  - answer: The assistant recommended a compressed version of the Hansons Marathon Method beginner plan for Maya's first half marathon training.
  - judge: Candidate recommends different plan (Hansons) vs gold (Hal Higdon)
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-17** (assistant_experience) _What fish recipe did the assistant suggest to Maya?_
  - gold: Miso-glazed salmon (broiled, served with rice and bok choy).
  - answer: The assistant suggested an easy salmon recipe to Maya.
  - judge: Candidate lacks specific recipe name and details from gold answer.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **priya-10** (temporal) _Did Ines move to Edinburgh before or after Priya first submitted her paper to Marine Ecology Progress Series?_
  - gold: After: the paper was submitted on August 10, 2026 and Ines moved in in September 2026.
  - answer: Ines moved to Edinburgh before Priya first submitted her paper to Marine Ecology Progress Series.
  - judge: Candidate states 'before' which contradicts the gold's 'after'.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(2)
