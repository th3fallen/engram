# engram-eval run 2026-12-10 02:07 UTC

- answer mode: `recall-llm`, consolidate: `false`, llm: `ollama/qwen3:8b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run2/base/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **77.2%** (61/79) |
| abstention | 100.0% (8/8) |
| assistant_experience | 66.7% (8/12) |
| knowledge_update | 77.8% (14/18) |
| multi_hop | 55.6% (5/9) |
| preference | 100.0% (7/7) |
| single_hop | 80.0% (8/10) |
| temporal | 73.3% (11/15) |
| retrieval hit@k (non-abstention) | 78.9% |
| evidence stored at all | 85.9% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 67.6% / 73.2% / 78.9% / 83.1%, 0.599 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 56.3% / 70.4% / 81.7% / 84.5%, 0.489 |
| sessions with no memory events | 4 |
| retain latency mean / p95 | 5203 / 20174 ms |
| recall latency mean / p95 | 126 / 155 ms |
| answer latency mean / p95 | 202 / 316 ms |
| memories / entities / links / observations | 183 / 95 / 270 / 0 |
| memories by kind | {"experience": 49, "observation": 0, "opinion": 0, "world": 134} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 85.0% (17/20) |
| hal | 60.0% (12/20) |
| maya | 78.9% (15/19) |
| priya | 85.0% (17/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 4 |
| extraction_missed | 9 |
| ranked_too_low | 1 |
| reranker_misordered | 4 |

## Failed questions

- **daniel-05** (knowledge_update) _How many employees does Daniel have now?_
  - gold: 11 employees across both shops.
  - answer: Daniel currently has six employees. This information is based on the most recent memory recorded on 2026-01-20, and there is no conflicting information indicating a change in the number of employees.
  - judge: Candidate states 6 employees, contradicting the gold's 11 employees.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **daniel-06** (knowledge_update) _What does Daniel's wife Ngozi do for work now?_
  - gold: She is the bakery's full-time CFO (she quit her accounting firm job).
  - answer: Ngozi works part-time at an accounting firm and handles the books for Daniel's bakery.
  - judge: Candidate states she works part-time at an accounting firm, contradicting the gold's statement that she quit her accounting firm job and is now full-time CFO of the bakery.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **daniel-13** (multi_hop) _Why did Daniel stop using outside suppliers?_
  - gold: A customer had an allergic reaction to an almond-flour macaron from an outside supplier; the bakery is nut-free (Daniel has a tree nut allergy), so now everything is baked in-house.
  - answer: The question about why Daniel stopped using outside suppliers was never mentioned in the provided memories. Therefore, I don't know the answer.
  - judge: Candidate abstains but gold has answer.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-05** (knowledge_update) _How many grandchildren does Hal have?_
  - gold: Three: Owen, Mia and Hazel (born November 14, 2026).
  - answer: The memories do not mention how many grandchildren Hal has. Therefore, I don't know.
  - judge: Candidate abstains but gold provides specific information.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-06** (knowledge_update) _Is Hal's blood pressure under control?_
  - gold: Yes, as of November 2026 it is under control (128/80) on 20 mg lisinopril.
  - answer: As of the most recent information, Hal's blood pressure was still high at a follow-up on 2026-07-14, leading to an increase in medication dosage. There is no recent data indicating that Hal's blood pressure is currently under control.
  - judge: Candidate states blood pressure was high in July 2026, contradicting gold's November 2026 control.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-07** (temporal) _When was Hal's newest grandchild born?_
  - gold: November 14, 2026 (Hazel).
  - answer: The memories do not mention anything about Hal's grandchild or the birth date of a grandchild. Therefore, I don't know.
  - judge: Candidate abstains instead of providing the correct date.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-10** (temporal) _Which came first: Hal buying his new car or the Nova Scotia trip?_
  - gold: Buying the car (July 9, 2026) came before the Nova Scotia trip (August 10-20, 2026).
  - answer: Hal sold the Subaru on 2026-07-14, which means they did not own a new car at that time. The Nova Scotia trip occurred in August 2026. Therefore, the Nova Scotia trip came first.
  - judge: Candidate incorrectly states Nova Scotia trip came first, contradicting gold's timeline.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(13) rank(no-rerank)=Some(19)
- **hal-12** (multi_hop) _Why did Hal's doctor tell him to cut down on salt?_
  - gold: Because of his high blood pressure (152/94), for which he was put on lisinopril.
  - answer: Hal's doctor advised Hal to cut down on salt because Hal loves salty pickles, which are high in sodium.
  - judge: Candidate gives a different reason (salty pickles) instead of high blood pressure.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(11) rank(no-rerank)=Some(4)
- **hal-16** (assistant_experience) _What did the assistant recommend to keep the woodchuck out of Hal's garden?_
  - gold: A hardware cloth (or welded wire) fence about 3-4 feet tall with the bottom buried about 12 inches deep and bent outward.
  - answer: The assistant did not recommend anything specifically to keep the woodchuck out of Hal's garden.
  - judge: Candidate claims no recommendation was made, contradicting the gold answer which specifies a recommendation.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(13) rank(no-rerank)=Some(10)
- **hal-17** (assistant_experience) _Which car did the assistant lean towards when Hal was choosing a new car?_
  - gold: The Toyota RAV4 Hybrid (over the Honda CR-V Hybrid).
  - answer: The memories do not mention the assistant leaning towards any specific car when Hal was choosing a new car.
  - judge: Candidate abstains by stating no mention, but gold provides specific car preference.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(7) rank(no-rerank)=Some(21)
- **hal-18** (assistant_experience) _What tool did the assistant suggest Hal use to choose a Medicare Part D plan?_
  - gold: The official Medicare Plan Finder on medicare.gov.
  - answer: The assistant did not explicitly suggest a specific tool for Hal to choose a Medicare Part D plan. However, it was mentioned that the options are complex, implying the need for careful consideration and possibly using official resources or comparison tools.
  - judge: Candidate does not state the key information (Medicare Plan Finder on medicare.gov) and instead states it was not suggested, contradicting the gold answer which specifies the tool.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-02** (single_hop) _What breed is Maya's dog?_
  - gold: A border collie mix (two years old when adopted).
  - answer: The breed of Maya's dog is not mentioned in the provided memories.
  - judge: Candidate correctly states the information was not mentioned.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-03** (single_hop) _How much did Biscuit's emergency vet visit cost, and why did he need it?_
  - gold: $1,800, because he swallowed a sock.
  - answer: The memories do not mention the cost of Biscuit's emergency vet visit. Biscuit needed the visit because he swallowed one of Maya's socks.
  - judge: Candidate omits the cost amount, only stating the reason.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-11** (temporal) _About how many months after adopting her dog did Maya move to Seattle?_
  - gold: About four and a half months (adopted February 7, moved June 27, 2026); answers of roughly 4-5 months are correct.
  - answer: Maya adopted Biscuit on 2026-02-07 and moved to Seattle around 2026-05-19. This is approximately 3 months and 12 days later.
  - judge: Candidate's date calculation is incorrect (May 19 vs June 27).
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(5) rank(no-rerank)=Some(4)
- **maya-13** (multi_hop) _Where and when is Maya's sister getting married?_
  - gold: Lena's wedding is in Lisbon in June 2027.
  - answer: Maya's sister Lena is getting married on 2026-11-02, and Maya is the maid of honor at the wedding.
  - judge: The candidate states the wedding is on 2026-11-02, contradicting the gold's June 2027 date.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(26) rank(no-rerank)=Some(9)
- **priya-09** (temporal) _When did Priya's 2026 fieldwork on the Isle of May start and end?_
  - gold: From May 4 to June 15, 2026 (about six weeks).
  - answer: Priya's 2026 fieldwork on the Isle of May started in March 2026, as she mentioned her waterproofs failed during fieldwork there last year, and it was recorded that she is going to the Isle of May for fieldwork season in April 2026. She returned to the mainland on June 15, 2026.
  - judge: Candidate states start in March 2026, contradicting gold's May 4 start.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(21) rank(no-rerank)=Some(3)
- **priya-12** (multi_hop) _Why is Priya learning Spanish?_
  - gold: Because her girlfriend Ines is from Madrid and Priya wants to talk to Ines's family in Spanish.
  - answer: Priya is learning Spanish for personal reasons, with the possibility of using it later for travel or fieldwork. She also mentioned considering a formal exam like the DELE to achieve a B1 level in Spanish.
  - judge: Candidate does not mention Ines or family, only personal reasons and travel/fieldwork.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(3)
- **priya-17** (assistant_experience) _What jacket did the assistant recommend for Priya's fieldwork?_
  - gold: A Paramo Velez jacket.
  - answer: The assistant did not recommend a specific jacket for Priya's fieldwork. However, Priya is ordering a Paramo Velez jacket for her fieldwork on the Isle of May.
  - judge: Candidate states a specific jacket (Paramo Velez) but incorrectly claims the assistant did not recommend it, contradicting the gold answer.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
