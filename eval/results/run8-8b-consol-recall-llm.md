# engram-eval run 2026-12-10 03:52 UTC

- answer mode: `recall-llm`, consolidate: `true`, llm: `ollama/qwen3:8b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run8-8b/consol/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **82.3%** (65/79) |
| abstention | 75.0% (6/8) |
| assistant_experience | 83.3% (10/12) |
| knowledge_update | 77.8% (14/18) |
| multi_hop | 88.9% (8/9) |
| preference | 100.0% (7/7) |
| single_hop | 80.0% (8/10) |
| temporal | 80.0% (12/15) |
| retrieval hit@k (non-abstention) | 93.0% |
| evidence stored at all | 98.6% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 83.1% / 90.1% / 93.0% / 97.2%, 0.767 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 81.7% / 91.5% / 97.2% / 97.2%, 0.723 |
| extraction calls / truncated (hit max_tokens) / retried | 32 / 0 / 0 (105513 ms total) |
| sessions with no memory events | 0 |
| retain latency mean / p95 | 3357 / 5035 ms |
| recall latency mean / p95 | 513 / 756 ms |
| answer latency mean / p95 | 214 / 339 ms |
| consolidation total | 116977 ms |
| memories / entities / links / observations | 256 / 95 / 534 / 22 |
| memories by kind | {"experience": 43, "observation": 22, "opinion": 0, "world": 191} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 80.0% (16/20) |
| hal | 80.0% (16/20) |
| maya | 73.7% (14/19) |
| priya | 95.0% (19/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 8 |
| extraction_missed | 1 |
| hallucinated_answer | 2 |
| reranker_misordered | 3 |

## Failed questions

- **daniel-02** (single_hop) _What food allergy does Daniel have?_
  - gold: He is allergic to tree nuts.
  - answer: Daniel does not have a food allergy; however, he has a nut-free policy due to customers' allergies to tree nuts.
  - judge: Candidate states he does not have a food allergy, contradicting the gold answer.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **daniel-08** (knowledge_update) _When did Daniel's second location open?_
  - gold: October 3, 2026 (originally planned for September, delayed by permits).
  - answer: Daniel's second location opened on 2026-10-02.
  - judge: Candidate date is off by one day (2026-10-02 vs October 3, 2026)
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(2)
- **daniel-11** (temporal) _What happened at Daniel's business in early October 2026?_
  - gold: The Round Rock location opened on October 3, 2026 and sold out by noon.
  - answer: In early October 2026, Daniel's business, Round Rock, opened on October 2, 2026, and sold out by noon. The location also implemented a nut-free policy after a customer had an allergic reaction to an almond-flour macaron from an outside supplier.
  - judge: Candidate states October 2 instead of October 3, contradicting the gold date.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **daniel-18** (assistant_experience) _Which second-location option did the assistant originally lean towards, and was it the one Daniel ended up with?_
  - gold: The assistant leaned towards East Austin for foot traffic, but Daniel ended up in Round Rock because the East Austin landlord backed out.
  - answer: The assistant originally leaned towards Round Rock for the second location, and it was the one Daniel ended up with.
  - judge: Candidate states Round Rock instead of East Austin, contradicting the gold answer.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **hal-05** (knowledge_update) _How many grandchildren does Hal have?_
  - gold: Three: Owen, Mia and Hazel (born November 14, 2026).
  - answer: Hal has two grandchildren: Owen and Mia.
  - judge: Candidate states two grandchildren, contradicting the gold's three.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(6) rank(no-rerank)=Some(2)
- **hal-10** (temporal) _Which came first: Hal buying his new car or the Nova Scotia trip?_
  - gold: Buying the car (July 9, 2026) came before the Nova Scotia trip (August 10-20, 2026).
  - answer: Hal sold his Subaru on 2026-07-14, which indicates he no longer owned the car at that time. The Nova Scotia trip happened from 2026-08-10 to 2026-08-20. Therefore, the Nova Scotia trip came first.
  - judge: Candidate incorrectly states Nova Scotia trip came first, contradicting gold's order.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(13) rank(no-rerank)=Some(6)
- **hal-16** (assistant_experience) _What did the assistant recommend to keep the woodchuck out of Hal's garden?_
  - gold: A hardware cloth (or welded wire) fence about 3-4 feet tall with the bottom buried about 12 inches deep and bent outward.
  - answer: The assistant recommended leaving the top foot of the fence loose and floppy to prevent woodchucks from climbing over it.
  - judge: Candidate contradicts gold by suggesting a different fence design (top foot loose) instead of the recommended buried bottom.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(20) rank(no-rerank)=Some(3)
- **hal-19** (abstention) _What is the name of Hal's son?_
  - gold: Not mentioned: Hal only mentioned a daughter, Rebecca; no son was ever mentioned.
  - answer: The memories do not mention the name of Hal's son.
  - judge: Candidate incorrectly states a son was mentioned when gold says no son was mentioned.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **maya-03** (single_hop) _How much did Biscuit's emergency vet visit cost, and why did he need it?_
  - gold: $1,800, because he swallowed a sock.
  - answer: The emergency vet visit was needed because Biscuit swallowed one of Maya's socks. The cost of the visit is not mentioned in the memories.
  - judge: Candidate states cost is not mentioned, contradicting gold's specific cost and reason.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-04** (knowledge_update) _Which city does Maya live in now?_
  - gold: Seattle (the Ballard neighborhood); she moved there from Portland in late June 2026.
  - answer: Maya currently lives in Tidewater.
  - judge: Candidate states Tidewater instead of Seattle, contradicting the gold answer.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(2)
- **maya-11** (temporal) _About how many months after adopting her dog did Maya move to Seattle?_
  - gold: About four and a half months (adopted February 7, moved June 27, 2026); answers of roughly 4-5 months are correct.
  - answer: Maya adopted Biscuit in February 2026 and moved to Seattle in June 2026, which is about four months later.
  - judge: Candidate says 'four months' but gold specifies 'four and a half months' and accepts 4-5 months; 4 months is outside the accepted range.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(4) rank(no-rerank)=Some(3)
- **maya-12** (multi_hop) _Why did Maya move to Seattle?_
  - gold: Because she took a job at Tidewater Robotics, which is based in Seattle.
  - answer: The provided memories do not mention why Maya moved to Seattle. Therefore, I don't know the reason for her move.
  - judge: Candidate abstains instead of providing the key information from the gold answer.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(13) rank(no-rerank)=Some(7)
- **maya-18** (abstention) _What is the name of Maya's cat?_
  - gold: Not mentioned: Maya never mentioned having a cat (she has a dog, Biscuit).
  - answer: The memories do not mention the name of Maya's cat.
  - judge: Candidate incorrectly states 'Maya's cat' when gold says she has a dog, not a cat.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **priya-05** (knowledge_update) _Which journal is Priya's diet-chapter paper currently under review at?_
  - gold: Journal of Avian Biology (it was rejected by Marine Ecology Progress Series).
  - answer: The question cannot be answered because it was never mentioned which journal Priya's diet-chapter paper is under review at.
  - judge: [override: abstained on answerable question] Candidate correctly states it was not mentioned.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
