# engram-eval run 2026-12-10 03:56 UTC

- answer mode: `reflect`, consolidate: `false`, llm: `ollama/qwen3:8b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run8-8b/consol/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **88.6%** (70/79) |
| abstention | 87.5% (7/8) |
| assistant_experience | 83.3% (10/12) |
| knowledge_update | 77.8% (14/18) |
| multi_hop | 100.0% (9/9) |
| preference | 100.0% (7/7) |
| single_hop | 90.0% (9/10) |
| temporal | 93.3% (14/15) |
| retrieval hit@k (non-abstention) | 93.0% |
| evidence stored at all | 98.6% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 83.1% / 90.1% / 93.0% / 95.8%, 0.767 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 81.7% / 93.0% / 97.2% / 97.2%, 0.724 |
| extraction calls / truncated (hit max_tokens) / retried | 32 / 0 / 0 (105513 ms total) |
| sessions with no memory events | 0 |
| reflect cited-source hit | 91.5% |
| retain latency mean / p95 | 3357 / 5035 ms |
| recall latency mean / p95 | 530 / 1002 ms |
| answer latency mean / p95 | 974 / 1445 ms |
| memories / entities / links / observations | 256 / 95 / 534 / 22 |
| memories by kind | {"experience": 43, "observation": 22, "opinion": 0, "world": 191} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 85.0% (17/20) |
| hal | 85.0% (17/20) |
| maya | 84.2% (16/19) |
| priya | 100.0% (20/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 6 |
| extraction_missed | 1 |
| hallucinated_answer | 1 |
| reranker_misordered | 1 |

## Failed questions

- **daniel-08** (knowledge_update) _When did Daniel's second location open?_
  - gold: October 3, 2026 (originally planned for September, delayed by permits).
  - answer: Daniel's second location, Round Rock, opened on 2026-10-02.
  - judge: Candidate date (2026-10-02) differs from gold date (October 3, 2026)
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(2)
- **daniel-11** (temporal) _What happened at Daniel's business in early October 2026?_
  - gold: The Round Rock location opened on October 3, 2026 and sold out by noon.
  - answer: Daniel's business in Round Rock opened on 2026-10-02 and sold out by noon. The business experienced a scare when a customer had an allergic reaction to an almond-flour macaron resold from an outside supplier, leading to the decision to stop using outside suppliers completely and bake everything in-house with a nut-free policy in place. The business also nearly doubled its employee count since January 2026, leading to formalized scheduling and payroll.
  - judge: Candidate states October 2, 2026 instead of October 3, 2026.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **daniel-18** (assistant_experience) _Which second-location option did the assistant originally lean towards, and was it the one Daniel ended up with?_
  - gold: The assistant leaned towards East Austin for foot traffic, but Daniel ended up in Round Rock because the East Austin landlord backed out.
  - answer: The assistant originally leaned towards Round Rock as the second-location option, and Daniel ended up with Round Rock.
  - judge: Candidate incorrectly states East Austin was the lean but says Daniel ended with Round Rock; gold states assistant leaned to East Austin, Daniel ended in Round Rock due to landlord backing out.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **hal-05** (knowledge_update) _How many grandchildren does Hal have?_
  - gold: Three: Owen, Mia and Hazel (born November 14, 2026).
  - answer: Hal has two grandchildren, Owen and Mia.
  - judge: Candidate states two grandchildren, contradicting the gold's three.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(6) rank(no-rerank)=Some(2)
- **hal-16** (assistant_experience) _What did the assistant recommend to keep the woodchuck out of Hal's garden?_
  - gold: A hardware cloth (or welded wire) fence about 3-4 feet tall with the bottom buried about 12 inches deep and bent outward.
  - answer: The assistant recommended that Hal leave the top foot of the fence loose and floppy to prevent woodchucks from climbing over it.
  - judge: Candidate contradicts gold by suggesting a loose top instead of buried bottom.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(21) rank(no-rerank)=Some(3)
- **hal-19** (abstention) _What is the name of Hal's son?_
  - gold: Not mentioned: Hal only mentioned a daughter, Rebecca; no son was ever mentioned.
  - answer: The name of Hal's son is Owen.
  - judge: Candidate incorrectly states a son named Owen, contradicting the gold's 'not mentioned' status.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **maya-03** (single_hop) _How much did Biscuit's emergency vet visit cost, and why did he need it?_
  - gold: $1,800, because he swallowed a sock.
  - answer: Biscuit needed an emergency vet visit because he swallowed one of Maya's socks on 2026-09-09. The cost of the visit is not specified in the memories.
  - judge: Candidate states cost is not specified, contradicting gold's $1,800.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-04** (knowledge_update) _Which city does Maya live in now?_
  - gold: Seattle (the Ballard neighborhood); she moved there from Portland in late June 2026.
  - answer: Maya currently lives in Tidewater.
  - judge: Candidate states Tidewater instead of Seattle, contradicting the gold answer.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(2)
- **maya-07** (knowledge_update) _Is Maya going to run the Seattle Marathon in November 2026?_
  - gold: No, she withdrew from it (because of an IT band injury; she deferred her entry to the 2027 race).
  - answer: Maya withdrew from the Seattle Marathon on 2026-11-02 and deferred her entry to the 2027 race. However, she signed up for the Seattle Marathon again on 2026-11-29. Therefore, she is currently registered for the Seattle Marathon in November 2026.
  - judge: Candidate contradicts gold by stating she signed up again for 2026, while gold says she deferred to 2027.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(2)
