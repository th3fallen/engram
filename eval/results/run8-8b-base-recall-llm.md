# engram-eval run 2026-12-10 03:48 UTC

- answer mode: `recall-llm`, consolidate: `false`, llm: `ollama/qwen3:8b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run8-8b/base/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **75.9%** (60/79) |
| abstention | 75.0% (6/8) |
| assistant_experience | 66.7% (8/12) |
| knowledge_update | 72.2% (13/18) |
| multi_hop | 66.7% (6/9) |
| preference | 100.0% (7/7) |
| single_hop | 80.0% (8/10) |
| temporal | 80.0% (12/15) |
| retrieval hit@k (non-abstention) | 87.3% |
| evidence stored at all | 98.6% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 78.9% / 81.7% / 87.3% / 95.8%, 0.675 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 78.9% / 84.5% / 94.4% / 95.8%, 0.619 |
| extraction calls / truncated (hit max_tokens) / retried | 32 / 0 / 0 (105513 ms total) |
| sessions with no memory events | 0 |
| retain latency mean / p95 | 3357 / 5035 ms |
| recall latency mean / p95 | 131 / 157 ms |
| answer latency mean / p95 | 177 / 280 ms |
| memories / entities / links / observations | 234 / 95 / 366 / 0 |
| memories by kind | {"experience": 43, "observation": 0, "opinion": 0, "world": 191} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 75.0% (15/20) |
| hal | 75.0% (15/20) |
| maya | 57.9% (11/19) |
| priya | 95.0% (19/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 8 |
| extraction_missed | 1 |
| hallucinated_answer | 2 |
| ranked_too_low | 2 |
| reranker_misordered | 5 |
| retrieval_missed | 1 |

## Failed questions

- **daniel-08** (knowledge_update) _When did Daniel's second location open?_
  - gold: October 3, 2026 (originally planned for September, delayed by permits).
  - answer: Daniel's second location, Round Rock, opened on 2026-10-02.
  - judge: Candidate date (2026-10-02) differs from gold date (October 3, 2026)
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(3)
- **daniel-11** (temporal) _What happened at Daniel's business in early October 2026?_
  - gold: The Round Rock location opened on October 3, 2026 and sold out by noon.
  - answer: In early October 2026, Daniel's business, Round Rock, stopped using outside suppliers completely after an allergic reaction incident and implemented a nut-free policy. The business also formalized scheduling and payroll due to the nearly doubled employee count.
  - judge: Candidate mentions a different event (nut-free policy) instead of the opening date and sell-out.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(12) rank(no-rerank)=Some(2)
- **daniel-12** (multi_hop) _Who runs Daniel's Round Rock location, and where did she work before joining Crumb & Co.?_
  - gold: Sofia Ramirez; she previously ran the pastry program at a hotel in San Antonio.
  - answer: Sofia runs Daniel's Round Rock location. Before joining Crumb & Co., she worked at the original bakery in Austin.
  - judge: Candidate incorrectly states 'original bakery in Austin' instead of 'hotel in San Antonio'
  - cause: `retrieval_missed`; hit@k=Some(false) stored=Some(true) rank(rerank)=None rank(no-rerank)=None
- **daniel-16** (assistant_experience) _Which point-of-sale system did the assistant recommend to Daniel?_
  - gold: Toast (over Square).
  - answer: The assistant initially recommended Square for Daniel's bakery due to its simplicity and lower cost, but later suggested Toast for its advanced features suitable for a growing bakery with pre-orders.
  - judge: Candidate contradicts gold by stating Square was initially recommended, but gold states Toast was recommended (over Square).
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(10) rank(no-rerank)=Some(8)
- **daniel-18** (assistant_experience) _Which second-location option did the assistant originally lean towards, and was it the one Daniel ended up with?_
  - gold: The assistant leaned towards East Austin for foot traffic, but Daniel ended up in Round Rock because the East Austin landlord backed out.
  - answer: The assistant originally leaned towards Toast for the second location due to its better features for online ordering and kitchen display, despite Square being cheaper. Daniel ended up with Toast as well, as it was the recommendation the assistant provided.
  - judge: Candidate incorrectly states 'Toast' instead of 'East Austin' and misrepresents Daniel's choice as 'Toast' instead of 'Round Rock'.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **hal-05** (knowledge_update) _How many grandchildren does Hal have?_
  - gold: Three: Owen, Mia and Hazel (born November 14, 2026).
  - answer: Hal has two grandchildren: Owen and Mia.
  - judge: Candidate states two grandchildren, contradicting the gold's three.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(8) rank(no-rerank)=Some(5)
- **hal-10** (temporal) _Which came first: Hal buying his new car or the Nova Scotia trip?_
  - gold: Buying the car (July 9, 2026) came before the Nova Scotia trip (August 10-20, 2026).
  - answer: Hal sold his Subaru to Gary on 2026-07-14, which means he did not buy a new car. The Nova Scotia trip occurred from 2026-08-10 to 2026-08-20. Therefore, the Nova Scotia trip came first.
  - judge: Candidate contradicts gold by claiming Hal sold his Subaru instead of buying a new car, and reverses the order of events.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(13) rank(no-rerank)=Some(8)
- **hal-16** (assistant_experience) _What did the assistant recommend to keep the woodchuck out of Hal's garden?_
  - gold: A hardware cloth (or welded wire) fence about 3-4 feet tall with the bottom buried about 12 inches deep and bent outward.
  - answer: The assistant recommended leaving the top foot of the fence loose and floppy to prevent woodchucks from climbing over it.
  - judge: Candidate contradicts gold by suggesting a different fence design (top foot loose) instead of the recommended buried bottom.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(17) rank(no-rerank)=Some(2)
- **hal-17** (assistant_experience) _Which car did the assistant lean towards when Hal was choosing a new car?_
  - gold: The Toyota RAV4 Hybrid (over the Honda CR-V Hybrid).
  - answer: The assistant did not explicitly lean towards a specific car when Hal was choosing a new car. The assistant provided general advice and recommendations, such as checking tire pressure and wiper fluid, but did not favor one vehicle over another.
  - judge: Candidate states no lean, contradicting gold's specific recommendation.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(1)
- **hal-19** (abstention) _What is the name of Hal's son?_
  - gold: Not mentioned: Hal only mentioned a daughter, Rebecca; no son was ever mentioned.
  - answer: The memories do not mention the name of Hal's son.
  - judge: Candidate incorrectly states a son was mentioned when gold says no son was mentioned.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **maya-02** (single_hop) _What breed is Maya's dog?_
  - gold: A border collie mix (two years old when adopted).
  - answer: The breed of Maya's dog, Biscuit, was never mentioned in the provided memories.
  - judge: Candidate correctly states the breed was not mentioned, matching gold's absence of information.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(13) rank(no-rerank)=Some(29)
- **maya-03** (single_hop) _How much did Biscuit's emergency vet visit cost, and why did he need it?_
  - gold: $1,800, because he swallowed a sock.
  - answer: The memories do not mention the cost of Biscuit's emergency vet visit. Biscuit needed the visit because he swallowed one of Maya's socks.
  - judge: Candidate omits the cost amount, only stating the reason.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-04** (knowledge_update) _Which city does Maya live in now?_
  - gold: Seattle (the Ballard neighborhood); she moved there from Portland in late June 2026.
  - answer: Maya currently lives in Tidewater.
  - judge: Candidate states Tidewater instead of Seattle, contradicting the gold answer.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(2)
- **maya-05** (knowledge_update) _Where does Maya currently work?_
  - gold: Tidewater Robotics, as a senior engineer (she left Lumen Health in May 2026).
  - answer: Maya currently works at Lumen Health in Portland.
  - judge: Candidate states current work at Lumen Health, contradicting gold's Tidewater Robotics and May 2026 departure from Lumen Health.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(3)
- **maya-11** (temporal) _About how many months after adopting her dog did Maya move to Seattle?_
  - gold: About four and a half months (adopted February 7, moved June 27, 2026); answers of roughly 4-5 months are correct.
  - answer: The memories do not mention when Maya adopted her dog, so I don't know.
  - judge: Candidate abstains but gold has answer.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(14) rank(no-rerank)=Some(6)
- **maya-12** (multi_hop) _Why did Maya move to Seattle?_
  - gold: Because she took a job at Tidewater Robotics, which is based in Seattle.
  - answer: The memories do not mention why Maya moved to Seattle.
  - judge: Candidate abstains by stating the memories do not mention the reason, but the gold answer provides the reason.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(16) rank(no-rerank)=Some(11)
- **maya-13** (multi_hop) _Where and when is Maya's sister getting married?_
  - gold: Lena's wedding is in Lisbon in June 2027.
  - answer: Maya's sister Lena is getting married on 2026-11-02, and the location is not specified in the memories.
  - judge: Candidate states wrong date (2026-11-02 vs 2027 June) and location not specified vs Lisbon.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(28) rank(no-rerank)=Some(6)
- **maya-18** (abstention) _What is the name of Maya's cat?_
  - gold: Not mentioned: Maya never mentioned having a cat (she has a dog, Biscuit).
  - answer: The memories do not mention the name of Maya's cat.
  - judge: Candidate incorrectly states 'Maya's cat' when gold says she has a dog, not a cat.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **priya-05** (knowledge_update) _Which journal is Priya's diet-chapter paper currently under review at?_
  - gold: Journal of Avian Biology (it was rejected by Marine Ecology Progress Series).
  - answer: The question cannot be answered because none of the memories mention which journal Priya's diet-chapter paper is currently under review at.
  - judge: [override: abstained on answerable question] Candidate correctly states it cannot be answered as per the memory context.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(3)
