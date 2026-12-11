# engram-eval run 2026-12-10 03:46 UTC

- answer mode: `reflect`, consolidate: `false`, llm: `ollama/qwen3:30b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run8-30b/consol/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **93.7%** (74/79) |
| abstention | 62.5% (5/8) |
| assistant_experience | 100.0% (12/12) |
| knowledge_update | 94.4% (17/18) |
| multi_hop | 88.9% (8/9) |
| preference | 100.0% (7/7) |
| single_hop | 100.0% (10/10) |
| temporal | 100.0% (15/15) |
| retrieval hit@k (non-abstention) | 98.6% |
| evidence stored at all | 100.0% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 85.9% / 93.0% / 98.6% / 98.6%, 0.755 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 81.7% / 94.4% / 97.2% / 100.0%, 0.721 |
| extraction calls / truncated (hit max_tokens) / retried | 32 / 0 / 0 (84751 ms total) |
| sessions with no memory events | 0 |
| reflect cited-source hit | 98.6% |
| retain latency mean / p95 | 2704 / 3738 ms |
| recall latency mean / p95 | 254 / 463 ms |
| answer latency mean / p95 | 656 / 949 ms |
| memories / entities / links / observations | 236 / 92 / 429 / 26 |
| memories by kind | {"experience": 47, "observation": 26, "opinion": 0, "world": 163} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 95.0% (19/20) |
| hal | 100.0% (20/20) |
| maya | 84.2% (16/19) |
| priya | 95.0% (19/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 1 |
| hallucinated_answer | 3 |
| ranked_too_low | 1 |

## Failed questions

- **daniel-08** (knowledge_update) _When did Daniel's second location open?_
  - gold: October 3, 2026 (originally planned for September, delayed by permits).
  - answer: Daniel's second location opened on 2026-10-05.
  - judge: Candidate date is October 5, 2026, which differs from the gold's October 3, 2026.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **maya-12** (multi_hop) _Why did Maya move to Seattle?_
  - gold: Because she took a job at Tidewater Robotics, which is based in Seattle.
  - answer: Maya moved to Seattle to live in a dog-friendly neighborhood for her dog Biscuit, specifically choosing Ballard after considering Ballard and Fremont. She moved into an apartment in Ballard on 2026-06-27, as noted in memories [M9] and [M12].
  - judge: Candidate gives incorrect reason for moving, citing dog-friendly neighborhood instead of job at Tidewater Robotics.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(24) rank(no-rerank)=Some(15)
- **maya-18** (abstention) _What is the name of Maya's cat?_
  - gold: Not mentioned: Maya never mentioned having a cat (she has a dog, Biscuit).
  - answer: Biscuit
  - judge: Candidate incorrectly states 'Biscuit' as the cat's name, but gold states Maya never mentioned a cat (Biscuit is her dog).
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **maya-19** (abstention) _Which university did Maya graduate from?_
  - gold: Not mentioned: Maya never said which university she attended.
  - answer: Maya graduated from the University of Oregon.
  - judge: Candidate states a specific university, contradicting the gold's 'not mentioned'.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **priya-20** (abstention) _Which conference did Priya present her puffin research at in 2026?_
  - gold: Not mentioned: no conference presentation was ever discussed.
  - answer: Priya presented her puffin research at a committee meeting on 2026-03-03, as noted in memories [M1] and [M2]. The committee meeting was for her PhD work, not a conference. There is no mention of a conference in the memories.
  - judge: Candidate correctly states no conference was mentioned.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
