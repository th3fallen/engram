# engram-eval run 2026-12-10 03:41 UTC

- answer mode: `recall-llm`, consolidate: `true`, llm: `ollama/qwen3:30b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run8-30b/consol/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **92.4%** (73/79) |
| abstention | 100.0% (8/8) |
| assistant_experience | 83.3% (10/12) |
| knowledge_update | 94.4% (17/18) |
| multi_hop | 88.9% (8/9) |
| preference | 85.7% (6/7) |
| single_hop | 100.0% (10/10) |
| temporal | 93.3% (14/15) |
| retrieval hit@k (non-abstention) | 98.6% |
| evidence stored at all | 100.0% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 85.9% / 93.0% / 98.6% / 98.6%, 0.755 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 83.1% / 94.4% / 97.2% / 100.0%, 0.722 |
| extraction calls / truncated (hit max_tokens) / retried | 32 / 0 / 0 (84751 ms total) |
| sessions with no memory events | 0 |
| retain latency mean / p95 | 2704 / 3738 ms |
| recall latency mean / p95 | 250 / 454 ms |
| answer latency mean / p95 | 2791 / 7542 ms |
| consolidation total | 54183 ms |
| memories / entities / links / observations | 236 / 92 / 429 / 26 |
| memories by kind | {"experience": 47, "observation": 26, "opinion": 0, "world": 163} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 80.0% (16/20) |
| hal | 95.0% (19/20) |
| maya | 94.7% (18/19) |
| priya | 100.0% (20/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 5 |
| ranked_too_low | 1 |

## Failed questions

- **daniel-08** (knowledge_update) _When did Daniel's second location open?_
  - gold: October 3, 2026 (originally planned for September, delayed by permits).
  - answer: Daniel opened the Round Rock location on 2026-10-05, as confirmed by the most recent memories recorded on 2026-10-06 (memories [1] and [5]).
  - judge: Candidate date (2026-10-05) differs from gold date (October 3, 2026)
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **daniel-11** (temporal) _What happened at Daniel's business in early October 2026?_
  - gold: The Round Rock location opened on October 3, 2026 and sold out by noon.
  - answer: Daniel opened the Round Rock location on October 5, 2026, and it sold out by noon.
  - judge: Candidate states October 5 instead of October 3.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **daniel-14** (preference) _How does Daniel prefer the assistant to format its answers?_
  - gold: Short, concise bullet points (text-style; he reads on his phone).
  - answer: I don't know because it was never mentioned. The memories only state that the assistant recommended short bullet points to Daniel, but they do not indicate Daniel's preference for answer formatting.
  - judge: Candidate incorrectly states it was never mentioned when gold specifies the preference.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(1)
- **daniel-18** (assistant_experience) _Which second-location option did the assistant originally lean towards, and was it the one Daniel ended up with?_
  - gold: The assistant leaned towards East Austin for foot traffic, but Daniel ended up in Round Rock because the East Austin landlord backed out.
  - answer: The memories do not state which option the assistant leaned towards; the comparison in memory [2] was neutral. Therefore, I don't know because it was never mentioned.
  - judge: Candidate claims information was never mentioned, but gold states it was.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **hal-17** (assistant_experience) _Which car did the assistant lean towards when Hal was choosing a new car?_
  - gold: The Toyota RAV4 Hybrid (over the Honda CR-V Hybrid).
  - answer: I don't know because the memories do not contain information about the assistant's lean during Hal's car selection process. Memory [6] mentions Hal planning to test drive both models, but no assistant recommendation for one over the other is stated.
  - judge: Candidate abstains by stating it does not know, but gold answer exists.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(5) rank(no-rerank)=Some(10)
- **maya-12** (multi_hop) _Why did Maya move to Seattle?_
  - gold: Because she took a job at Tidewater Robotics, which is based in Seattle.
  - answer: Maya moved to Seattle to live in a dog-friendly neighborhood for her dog Biscuit, as she was seeking a place with an off-leash area like Golden Gardens in Ballard.
  - judge: Candidate gives a different reason (dog-friendly neighborhood) instead of the job at Tidewater Robotics.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(23) rank(no-rerank)=Some(15)
