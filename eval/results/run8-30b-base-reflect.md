# engram-eval run 2026-12-10 03:39 UTC

- answer mode: `reflect`, consolidate: `false`, llm: `ollama/qwen3:30b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run8-30b/base/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **92.4%** (73/79) |
| abstention | 75.0% (6/8) |
| assistant_experience | 100.0% (12/12) |
| knowledge_update | 94.4% (17/18) |
| multi_hop | 88.9% (8/9) |
| preference | 100.0% (7/7) |
| single_hop | 100.0% (10/10) |
| temporal | 86.7% (13/15) |
| retrieval hit@k (non-abstention) | 95.8% |
| evidence stored at all | 100.0% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 80.3% / 85.9% / 95.8% / 98.6%, 0.678 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 74.6% / 85.9% / 93.0% / 97.2%, 0.613 |
| extraction calls / truncated (hit max_tokens) / retried | 32 / 0 / 0 (84751 ms total) |
| sessions with no memory events | 0 |
| reflect cited-source hit | 97.2% |
| retain latency mean / p95 | 2704 / 3738 ms |
| recall latency mean / p95 | 122 / 140 ms |
| answer latency mean / p95 | 465 / 673 ms |
| memories / entities / links / observations | 210 / 92 / 321 / 0 |
| memories by kind | {"experience": 47, "observation": 0, "opinion": 0, "world": 163} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 85.0% (17/20) |
| hal | 100.0% (20/20) |
| maya | 89.5% (17/19) |
| priya | 95.0% (19/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 2 |
| hallucinated_answer | 2 |
| ranked_too_low | 1 |
| reranker_misordered | 1 |

## Failed questions

- **daniel-08** (knowledge_update) _When did Daniel's second location open?_
  - gold: October 3, 2026 (originally planned for September, delayed by permits).
  - answer: Daniel's second location opened on 2026-10-05.
  - judge: Candidate date is October 5, 2026, which contradicts the gold date of October 3, 2026.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(4) rank(no-rerank)=Some(3)
- **daniel-11** (temporal) _What happened at Daniel's business in early October 2026?_
  - gold: The Round Rock location opened on October 3, 2026 and sold out by noon.
  - answer: In early October 2026, Daniel's business experienced two key events: the Round Rock location opened on October 5, 2026, and sold out by noon; and Daniel stopped using outside suppliers after a customer had an allergic reaction to an almond-flour macaron, switching to in-house nut-free baking. Ngozi also quit her accounting firm to become Daniel's full-time CFO around this time.
  - judge: Candidate states October 5 instead of October 3, contradicting the gold date.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(7) rank(no-rerank)=Some(1)
- **daniel-12** (multi_hop) _Who runs Daniel's Round Rock location, and where did she work before joining Crumb & Co.?_
  - gold: Sofia Ramirez; she previously ran the pastry program at a hotel in San Antonio.
  - answer: Sofia runs Daniel's Round Rock location. She previously worked at Crumb & Co. on South Congress in Austin, where she was part of the team before being promoted to manage the new Round Rock location.
  - judge: Candidate incorrectly states she worked at Crumb & Co. before joining, contradicting the gold's 'previously ran the pastry program at a hotel in San Antonio'.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(35) rank(no-rerank)=Some(43)
- **maya-11** (temporal) _About how many months after adopting her dog did Maya move to Seattle?_
  - gold: About four and a half months (adopted February 7, moved June 27, 2026); answers of roughly 4-5 months are correct.
  - answer: Maya adopted Biscuit on 2026-02-07 and moved to Seattle on 2026-06-27. The time between these dates is approximately 4 months.
  - judge: Candidate states 4 months, which is outside the acceptable range of 4-5 months.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(16) rank(no-rerank)=Some(3)
- **maya-18** (abstention) _What is the name of Maya's cat?_
  - gold: Not mentioned: Maya never mentioned having a cat (she has a dog, Biscuit).
  - answer: Biscuit
  - judge: Candidate incorrectly states a cat name when gold says it was never mentioned.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **priya-20** (abstention) _Which conference did Priya present her puffin research at in 2026?_
  - gold: Not mentioned: no conference presentation was ever discussed.
  - answer: Priya presented her puffin research at a committee meeting on 2026-03-03, as noted in memories [M1] and [M2]. The committee meeting was about chapter 2 of her work, focusing on puffin chick diet and sandeels. There is no mention of a conference in the memories provided.
  - judge: Candidate correctly states no conference was mentioned.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
