# engram-eval run 2026-12-10 03:34 UTC

- answer mode: `recall-llm`, consolidate: `false`, llm: `ollama/qwen3:30b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run8-30b/base/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **89.9%** (71/79) |
| abstention | 100.0% (8/8) |
| assistant_experience | 83.3% (10/12) |
| knowledge_update | 100.0% (18/18) |
| multi_hop | 77.8% (7/9) |
| preference | 85.7% (6/7) |
| single_hop | 100.0% (10/10) |
| temporal | 80.0% (12/15) |
| retrieval hit@k (non-abstention) | 95.8% |
| evidence stored at all | 100.0% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 80.3% / 87.3% / 95.8% / 98.6%, 0.679 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 73.2% / 85.9% / 93.0% / 97.2%, 0.611 |
| extraction calls / truncated (hit max_tokens) / retried | 32 / 0 / 0 (84751 ms total) |
| sessions with no memory events | 0 |
| retain latency mean / p95 | 2704 / 3738 ms |
| recall latency mean / p95 | 120 / 145 ms |
| answer latency mean / p95 | 2839 / 9763 ms |
| memories / entities / links / observations | 210 / 92 / 321 / 0 |
| memories by kind | {"experience": 47, "observation": 0, "opinion": 0, "world": 163} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 80.0% (16/20) |
| hal | 90.0% (18/20) |
| maya | 89.5% (17/19) |
| priya | 100.0% (20/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 5 |
| ranked_too_low | 2 |
| reranker_misordered | 1 |

## Failed questions

- **daniel-11** (temporal) _What happened at Daniel's business in early October 2026?_
  - gold: The Round Rock location opened on October 3, 2026 and sold out by noon.
  - answer: Daniel opened the Round Rock location on October 5, 2026, and it sold out by noon.
  - judge: Candidate states October 5 instead of October 3.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(7) rank(no-rerank)=Some(1)
- **daniel-12** (multi_hop) _Who runs Daniel's Round Rock location, and where did she work before joining Crumb & Co.?_
  - gold: Sofia Ramirez; she previously ran the pastry program at a hotel in San Antonio.
  - answer: Sofia runs Daniel's Round Rock location. The memories do not specify where she worked before joining Crumb & Co.
  - judge: Candidate abstains instead of providing key info.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(35) rank(no-rerank)=Some(43)
- **daniel-14** (preference) _How does Daniel prefer the assistant to format its answers?_
  - gold: Short, concise bullet points (text-style; he reads on his phone).
  - answer: I don't know because it was never mentioned. The memories include a recommendation by the assistant for short bullet points (memory [2]), but this does not state Daniel's preference for answer formatting.
  - judge: Candidate incorrectly states it does not know when the gold answer provides the preference.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(2)
- **daniel-18** (assistant_experience) _Which second-location option did the assistant originally lean towards, and was it the one Daniel ended up with?_
  - gold: The assistant leaned towards East Austin for foot traffic, but Daniel ended up in Round Rock because the East Austin landlord backed out.
  - answer: The memories do not specify which location the assistant originally leaned towards, as the comparison in memory [2] was neutral and did not state a preference. Daniel ended up with the Round Rock location, but this does not confirm the assistant's lean.
  - judge: Candidate omits key info about assistant's lean and incorrectly states memory was neutral.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(2)
- **hal-10** (temporal) _Which came first: Hal buying his new car or the Nova Scotia trip?_
  - gold: Buying the car (July 9, 2026) came before the Nova Scotia trip (August 10-20, 2026).
  - answer: The Nova Scotia trip occurred from 2026-08-10 to 2026-08-20 (memory [3]), while Hal's purchase of the RAV4 happened after this trip, as memory [2] (recorded 2026-11-21) states that the November trip was his first long trip in the RAV4, meaning the RAV4 was not used for the August trip. Therefore, the Nova Scotia trip
  - judge: Candidate contradicts gold by stating car purchase happened after Nova Scotia trip.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(4)
- **hal-17** (assistant_experience) _Which car did the assistant lean towards when Hal was choosing a new car?_
  - gold: The Toyota RAV4 Hybrid (over the Honda CR-V Hybrid).
  - answer: I don't know because the memories do not specify which car the assistant recommended during Hal's car selection process. The memories mention Hal test-driving both the Toyota RAV4 Hybrid and Honda CR-V Hybrid, but no explicit recommendation from the assistant is recorded for the choosing phase.
  - judge: Candidate abstains instead of providing the key information.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(5) rank(no-rerank)=Some(9)
- **maya-11** (temporal) _About how many months after adopting her dog did Maya move to Seattle?_
  - gold: About four and a half months (adopted February 7, moved June 27, 2026); answers of roughly 4-5 months are correct.
  - answer: The memories do not provide the adoption date of Maya's dog Biscuit. While Maya had the dog by 2026-02-08 (memory [1]) and was looking for a dog-friendly place in Seattle by 2026-05-19 (memory [2]), the exact adoption date is never mentioned. Therefore, it is impossible to calculate the time between adoption and moving to Seattle.
  - judge: Candidate correctly states it cannot be calculated due to missing adoption date, but gold answer provides the exact time frame so candidate should have used the given dates to calculate.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(16) rank(no-rerank)=Some(3)
- **maya-12** (multi_hop) _Why did Maya move to Seattle?_
  - gold: Because she took a job at Tidewater Robotics, which is based in Seattle.
  - answer: I don't know because it was never mentioned in the memories. The memories mention Maya withdrawing from the Seattle Marathon, but there's no information about her moving to Seattle.
  - judge: Candidate abstains by saying it was never mentioned, but gold provides the reason.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(12) rank(no-rerank)=Some(13)
