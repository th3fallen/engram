# engram-eval run 2026-12-10 02:18 UTC

- answer mode: `reflect`, consolidate: `false`, llm: `ollama/qwen3:8b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run3/consol/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **89.9%** (71/79) |
| abstention | 100.0% (8/8) |
| assistant_experience | 75.0% (9/12) |
| knowledge_update | 94.4% (17/18) |
| multi_hop | 88.9% (8/9) |
| preference | 100.0% (7/7) |
| single_hop | 90.0% (9/10) |
| temporal | 86.7% (13/15) |
| retrieval hit@k (non-abstention) | 90.1% |
| evidence stored at all | 94.4% |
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
| daniel | 90.0% (18/20) |
| hal | 95.0% (19/20) |
| maya | 78.9% (15/19) |
| priya | 95.0% (19/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 3 |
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
- **hal-16** (assistant_experience) _What did the assistant recommend to keep the woodchuck out of Hal's garden?_
  - gold: A hardware cloth (or welded wire) fence about 3-4 feet tall with the bottom buried about 12 inches deep and bent outward.
  - answer: The assistant recommended spacing plants farther apart, mulching, pruning the lower leaves, or using a more resistant heirloom like Cherokee Purple for the garden next year.
  - judge: Candidate provides unrelated gardening tips instead of the recommended fence solution.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-02** (single_hop) _What breed is Maya's dog?_
  - gold: A border collie mix (two years old when adopted).
  - answer: Maya's dog is named Biscuit, but the breed is not explicitly mentioned in the memories.
  - judge: Candidate states breed not mentioned, but gold specifies it.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(47) rank(no-rerank)=None
- **maya-11** (temporal) _About how many months after adopting her dog did Maya move to Seattle?_
  - gold: About four and a half months (adopted February 7, moved June 27, 2026); answers of roughly 4-5 months are correct.
  - answer: Maya moved to Seattle approximately 7 months after adopting her dog.
  - judge: Candidate states 7 months, which contradicts the gold's 4.5 months.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(4) rank(no-rerank)=Some(3)
- **maya-15** (assistant_experience) _Which training plan did the assistant recommend for Maya's first half marathon?_
  - gold: The Hal Higdon Novice (Novice 1) 12-week half-marathon plan.
  - answer: The assistant recommended a compressed version of the Hansons Marathon Method beginner plan for Maya's first half marathon training.
  - judge: Candidate states a different plan (Hansons Marathon Method) instead of the correct Hal Higdon plan.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-17** (assistant_experience) _What fish recipe did the assistant suggest to Maya?_
  - gold: Miso-glazed salmon (broiled, served with rice and bok choy).
  - answer: The assistant suggested an easy salmon recipe to Maya.
  - judge: Candidate lacks specific recipe details from gold answer.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **priya-10** (temporal) _Did Ines move to Edinburgh before or after Priya first submitted her paper to Marine Ecology Progress Series?_
  - gold: After: the paper was submitted on August 10, 2026 and Ines moved in in September 2026.
  - answer: Ines moved to Edinburgh before Priya first submitted her paper to Marine Ecology Progress Series.
  - judge: Candidate states 'before' instead of 'after' as per gold.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(2)
