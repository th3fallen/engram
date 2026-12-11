# engram-eval run 2026-12-10 03:51 UTC

- answer mode: `reflect`, consolidate: `false`, llm: `ollama/qwen3:8b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run8-8b/base/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **83.5%** (66/79) |
| abstention | 75.0% (6/8) |
| assistant_experience | 83.3% (10/12) |
| knowledge_update | 77.8% (14/18) |
| multi_hop | 77.8% (7/9) |
| preference | 100.0% (7/7) |
| single_hop | 90.0% (9/10) |
| temporal | 86.7% (13/15) |
| retrieval hit@k (non-abstention) | 87.3% |
| evidence stored at all | 98.6% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 78.9% / 81.7% / 87.3% / 95.8%, 0.675 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 78.9% / 84.5% / 94.4% / 95.8%, 0.625 |
| extraction calls / truncated (hit max_tokens) / retried | 32 / 0 / 0 (105513 ms total) |
| sessions with no memory events | 0 |
| reflect cited-source hit | 84.5% |
| retain latency mean / p95 | 3357 / 5035 ms |
| recall latency mean / p95 | 132 / 158 ms |
| answer latency mean / p95 | 496 / 766 ms |
| memories / entities / links / observations | 234 / 95 / 366 / 0 |
| memories by kind | {"experience": 43, "observation": 0, "opinion": 0, "world": 191} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 85.0% (17/20) |
| hal | 85.0% (17/20) |
| maya | 68.4% (13/19) |
| priya | 95.0% (19/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 6 |
| extraction_missed | 1 |
| hallucinated_answer | 2 |
| ranked_too_low | 1 |
| reranker_misordered | 3 |

## Failed questions

- **daniel-08** (knowledge_update) _When did Daniel's second location open?_
  - gold: October 3, 2026 (originally planned for September, delayed by permits).
  - answer: Daniel's second location, Round Rock, opened on 2026-10-02.
  - judge: Candidate date (2026-10-02) differs from gold date (October 3, 2026)
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(3)
- **daniel-11** (temporal) _What happened at Daniel's business in early October 2026?_
  - gold: The Round Rock location opened on October 3, 2026 and sold out by noon.
  - answer: In early October 2026, Daniel's business, Round Rock, stopped using outside suppliers completely after a customer had an allergic reaction to an almond-flour macaron resold from an outside supplier. As a result, the business now bakes everything in-house and maintains a nut-free policy. Additionally, the number of employees at Round Rock nearly doubled since January 2026, leading to formalized scheduling and payroll. Ngozi became the full-time CFO of the business, replacing her part-time role handling the books.
  - judge: Candidate mentions a different event (allergic reaction leading to policy change) instead of the opening event described in gold.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(13) rank(no-rerank)=Some(2)
- **daniel-18** (assistant_experience) _Which second-location option did the assistant originally lean towards, and was it the one Daniel ended up with?_
  - gold: The assistant leaned towards East Austin for foot traffic, but Daniel ended up in Round Rock because the East Austin landlord backed out.
  - answer: The assistant originally leaned towards Toast for the new location, as it was recommended for online ordering and kitchen display needs. Daniel ended up with Round Rock as the second location.
  - judge: Candidate incorrectly states 'Toast' instead of 'East Austin' for the location the assistant leaned towards.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **hal-05** (knowledge_update) _How many grandchildren does Hal have?_
  - gold: Three: Owen, Mia and Hazel (born November 14, 2026).
  - answer: Hal has two grandchildren, Owen and Mia.
  - judge: Candidate states two grandchildren, contradicting the gold's three.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(8) rank(no-rerank)=Some(5)
- **hal-16** (assistant_experience) _What did the assistant recommend to keep the woodchuck out of Hal's garden?_
  - gold: A hardware cloth (or welded wire) fence about 3-4 feet tall with the bottom buried about 12 inches deep and bent outward.
  - answer: The assistant recommended leaving the top foot of the fence loose and floppy to prevent woodchucks from climbing over it.
  - judge: Candidate contradicts gold by suggesting a different fence design (top foot loose) instead of the recommended buried bottom.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(18) rank(no-rerank)=Some(2)
- **hal-19** (abstention) _What is the name of Hal's son?_
  - gold: Not mentioned: Hal only mentioned a daughter, Rebecca; no son was ever mentioned.
  - answer: The name of Hal's son is Owen.
  - judge: Candidate incorrectly states a son named Owen, contradicting the gold's 'not mentioned' status.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **maya-03** (single_hop) _How much did Biscuit's emergency vet visit cost, and why did he need it?_
  - gold: $1,800, because he swallowed a sock.
  - answer: The emergency vet visit was needed because Biscuit swallowed one of Maya's socks on 2026-09-09. The cost of the visit is not mentioned in the memories.
  - judge: Candidate states cost is not mentioned, contradicting gold's specified cost.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-04** (knowledge_update) _Which city does Maya live in now?_
  - gold: Seattle (the Ballard neighborhood); she moved there from Portland in late June 2026.
  - answer: Maya currently lives in Tidewater.
  - judge: Candidate states Tidewater instead of Seattle, contradicting the gold answer.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(2)
- **maya-07** (knowledge_update) _Is Maya going to run the Seattle Marathon in November 2026?_
  - gold: No, she withdrew from it (because of an IT band injury; she deferred her entry to the 2027 race).
  - answer: Maya is going to run the Seattle Marathon in November 2026.
  - judge: Candidate contradicts the gold answer by stating she is going to run, while gold states she withdrew.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(2)
- **maya-12** (multi_hop) _Why did Maya move to Seattle?_
  - gold: Because she took a job at Tidewater Robotics, which is based in Seattle.
  - answer: Maya moved to Seattle because she needed a place that allows her 45-pound dog, Biscuit, and she was considering moving to Ballard or Fremont, both of which are dog-friendly. She also moved into an apartment in Ballard on 2026-06-27.
  - judge: Candidate gives incorrect reason for moving, mentions dog and apartment instead of job at Tidewater Robotics.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(17) rank(no-rerank)=Some(11)
- **maya-13** (multi_hop) _Where and when is Maya's sister getting married?_
  - gold: Lena's wedding is in Lisbon in June 2027.
  - answer: Maya's sister Lena is getting married on 2026-11-02, and the event is in Seattle, as Maya is the maid of honor for the wedding.
  - judge: Candidate states wrong location (Seattle) and date (2026-11-02) instead of Lisbon and June 2027.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(28) rank(no-rerank)=Some(8)
- **maya-18** (abstention) _What is the name of Maya's cat?_
  - gold: Not mentioned: Maya never mentioned having a cat (she has a dog, Biscuit).
  - answer: Maya's cat is named Biscuit.
  - judge: Candidate incorrectly states a cat named Biscuit, contradicting the gold that the cat was never mentioned.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **priya-10** (temporal) _Did Ines move to Edinburgh before or after Priya first submitted her paper to Marine Ecology Progress Series?_
  - gold: After: the paper was submitted on August 10, 2026 and Ines moved in in September 2026.
  - answer: Ines moved to Edinburgh before Priya first submitted her paper to Marine Ecology Progress Series.
  - judge: Candidate states 'before' which contradicts the gold's 'after'.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(2)
