# engram-eval run 2026-12-10 02:39 UTC

- answer mode: `recall-llm`, consolidate: `false`, llm: `ollama/qwen3:8b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run5/base/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **79.7%** (63/79) |
| abstention | 87.5% (7/8) |
| assistant_experience | 91.7% (11/12) |
| knowledge_update | 77.8% (14/18) |
| multi_hop | 77.8% (7/9) |
| preference | 71.4% (5/7) |
| single_hop | 80.0% (8/10) |
| temporal | 73.3% (11/15) |
| retrieval hit@k (non-abstention) | 84.5% |
| evidence stored at all | 97.2% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 71.8% / 77.5% / 84.5% / 88.7%, 0.614 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 66.2% / 81.7% / 88.7% / 91.5%, 0.575 |
| sessions with no memory events | 0 |
| retain latency mean / p95 | 3685 / 5476 ms |
| recall latency mean / p95 | 129 / 155 ms |
| answer latency mean / p95 | 187 / 318 ms |
| memories / entities / links / observations | 244 / 117 / 393 / 0 |
| memories by kind | {"experience": 58, "observation": 0, "opinion": 0, "world": 186} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 65.0% (13/20) |
| hal | 90.0% (18/20) |
| maya | 73.7% (14/19) |
| priya | 90.0% (18/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 5 |
| extraction_missed | 2 |
| hallucinated_answer | 1 |
| ranked_too_low | 5 |
| reranker_misordered | 3 |

## Failed questions

- **daniel-02** (single_hop) _What food allergy does Daniel have?_
  - gold: He is allergic to tree nuts.
  - answer: Daniel does not have a food allergy; however, he has a policy of being nut-free due to allergies in his customers.
  - judge: Candidate contradicts gold by stating no allergy and misattributes the allergy to customers.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **daniel-04** (knowledge_update) _Where is Daniel's second bakery location?_
  - gold: Round Rock (the East Austin option fell through when the landlord backed out).
  - answer: Daniel's second bakery location is either on East Cesar Chavez in East Austin or a strip-mall unit in Round Rock.
  - judge: Candidate mentions both locations but incorrectly states East Austin as a possible option, contradicting the gold that the East Austin option fell through.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(7)
- **daniel-08** (knowledge_update) _When did Daniel's second location open?_
  - gold: October 3, 2026 (originally planned for September, delayed by permits).
  - answer: Daniel's second location opened on 2026-10-01.
  - judge: Candidate date (2026-10-01) differs from gold date (October 3, 2026)
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(3)
- **daniel-11** (temporal) _What happened at Daniel's business in early October 2026?_
  - gold: The Round Rock location opened on October 3, 2026 and sold out by noon.
  - answer: In early October 2026, Daniel decided to stop using outside suppliers completely and started baking everything in-house and nut-free. He also mentioned that having a full-time CFO, Ngozi, would help with the loan and expansion of the family business. Additionally, the business had grown to 11 employees across both shops, and the number of employees nearly doubled since January, prompting the need to formalize scheduling and payroll.
  - judge: Candidate does not mention the Round Rock location opening or selling out.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(5) rank(no-rerank)=Some(1)
- **daniel-12** (multi_hop) _Who runs Daniel's Round Rock location, and where did she work before joining Crumb & Co.?_
  - gold: Sofia Ramirez; she previously ran the pastry program at a hotel in San Antonio.
  - answer: Sofia runs Daniel's Round Rock location. Before joining Crumb & Co., she worked as the head baker at the original South Congress bakery.
  - judge: Candidate incorrectly states 'head baker at the original South Congress bakery' instead of 'ran the pastry program at a hotel in San Antonio'.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(32) rank(no-rerank)=Some(25)
- **daniel-15** (preference) _Does Daniel prefer phone calls or text messages?_
  - gold: Text; he hates phone calls.
  - answer: The memories do not mention Daniel's preference for phone calls or text messages.
  - judge: Candidate abstains by stating no mention, but gold provides the preference.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **daniel-17** (assistant_experience) _What hourly pay did the assistant put in the head baker job posting it drafted?_
  - gold: $24 per hour (plus tips and paid time off).
  - answer: The memories do not mention the hourly pay suggested by the assistant in the head baker job posting.
  - judge: Candidate abstains by stating information was not mentioned, but gold provides the answer.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-05** (knowledge_update) _How many grandchildren does Hal have?_
  - gold: Three: Owen, Mia and Hazel (born November 14, 2026).
  - answer: Hal has two grandchildren, Owen and Mia.
  - judge: Candidate states two grandchildren, contradicting the gold's three.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(27) rank(no-rerank)=Some(15)
- **hal-10** (temporal) _Which came first: Hal buying his new car or the Nova Scotia trip?_
  - gold: Buying the car (July 9, 2026) came before the Nova Scotia trip (August 10-20, 2026).
  - answer: Hal sold his Subaru to Gary on 2026-07-14, which indicates he no longer owned the car at that time. The Nova Scotia trip happened from 2026-08-10 to 2026-08-20. Therefore, the Nova Scotia trip came first.
  - judge: Candidate incorrectly states Nova Scotia trip came first, contradicting gold's order.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(13) rank(no-rerank)=Some(7)
- **maya-02** (single_hop) _What breed is Maya's dog?_
  - gold: A border collie mix (two years old when adopted).
  - answer: The memories do not mention the breed of Maya's dog.
  - judge: Candidate abstains by stating the information was not mentioned, but the gold answer provides the breed.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(47) rank(no-rerank)=None
- **maya-08** (temporal) _On what date did Maya adopt her dog?_
  - gold: February 7, 2026.
  - answer: The memories do not mention the date Maya adopted her dog.
  - judge: Candidate correctly states the information was not mentioned, but gold answer exists so it should not abstain.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(12) rank(no-rerank)=Some(1)
- **maya-11** (temporal) _About how many months after adopting her dog did Maya move to Seattle?_
  - gold: About four and a half months (adopted February 7, moved June 27, 2026); answers of roughly 4-5 months are correct.
  - answer: Maya adopted her dog Biscuit before moving to Seattle, but the exact date of adoption is not mentioned. Therefore, it is not possible to determine how many months after adopting her dog Maya moved to Seattle.
  - judge: Candidate abstains instead of providing the required key information.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(46) rank(no-rerank)=Some(32)
- **maya-13** (multi_hop) _Where and when is Maya's sister getting married?_
  - gold: Lena's wedding is in Lisbon in June 2027.
  - answer: The memories do not mention where or when Maya's sister is getting married.
  - judge: [override: abstained on answerable question] Candidate correctly states it does not know as the information was not mentioned.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(20) rank(no-rerank)=Some(2)
- **maya-18** (abstention) _What is the name of Maya's cat?_
  - gold: Not mentioned: Maya never mentioned having a cat (she has a dog, Biscuit).
  - answer: The name of Maya's cat is Biscuit.
  - judge: Candidate incorrectly states a cat name when gold says it was never mentioned.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **priya-05** (knowledge_update) _Which journal is Priya's diet-chapter paper currently under review at?_
  - gold: Journal of Avian Biology (it was rejected by Marine Ecology Progress Series).
  - answer: The question cannot be answered because none of the memories mention which journal Priya's diet-chapter paper is currently under review at.
  - judge: [override: abstained on answerable question] Candidate correctly states it cannot be answered as per the memory context.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(5)
- **priya-15** (preference) _What kind of activities does Priya prefer when traveling?_
  - gold: Hiking and quiet nature; she dislikes crowded tourist spots.
  - answer: Priya prefers activities related to her research, such as studying the foraging behaviour of Atlantic puffins, and she enjoys simple, calorie-dense meals and tea, including rooibos, during her travels. She also added the Sierra de Guadarrama to her list of things to do.
  - judge: Candidate mentions unrelated research and meals, not the preferred activities as per gold.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(29) rank(no-rerank)=Some(37)
