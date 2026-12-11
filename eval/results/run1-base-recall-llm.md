# engram-eval run 2026-12-10 02:01 UTC

- answer mode: `recall-llm`, consolidate: `false`, llm: `ollama/qwen3:8b`, judge: `ollama/qwen3:8b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run1/base/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **63.3%** (50/79) |
| abstention | 100.0% (8/8) |
| assistant_experience | 41.7% (5/12) |
| knowledge_update | 55.6% (10/18) |
| multi_hop | 55.6% (5/9) |
| preference | 85.7% (6/7) |
| single_hop | 70.0% (7/10) |
| temporal | 60.0% (9/15) |
| retrieval hit@k (non-abstention) | 76.1% |
| evidence stored at all | 83.1% |
| retain latency mean / p95 | 6666 / 19536 ms |
| recall latency mean / p95 | 121 / 146 ms |
| answer latency mean / p95 | 187 / 299 ms |
| memories / entities / links / observations | 180 / 105 / 254 / 0 |
| memories by kind | {"experience": 53, "observation": 0, "opinion": 0, "world": 127} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 70.0% (14/20) |
| hal | 60.0% (12/20) |
| maya | 52.6% (10/19) |
| priya | 70.0% (14/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 13 |
| extraction_missed | 12 |
| ranked_too_low | 1 |
| reranker_misordered | 3 |

## Failed questions

- **daniel-06** (knowledge_update) _What does Daniel's wife Ngozi do for work now?_
  - gold: She is the bakery's full-time CFO (she quit her accounting firm job).
  - answer: Ngozi is now Daniel's full-time CFO.
  - judge: Candidate omitted the bakery reference and the detail about quitting the accounting firm job.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(2)
- **daniel-08** (knowledge_update) _When did Daniel's second location open?_
  - gold: October 3, 2026 (originally planned for September, delayed by permits).
  - answer: Daniel's second location, in Round Rock, opened on 2026-10-02.
  - judge: Candidate provided an incorrect date (October 2, 2026) compared to the gold answer (October 3, 2026).
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(2)
- **daniel-09** (temporal) _On what date did Daniel's head baker Marcus quit?_
  - gold: February 13, 2026.
  - answer: The memories do not mention Marcus or his quitting date.
  - judge: Candidate says information is not mentioned, but gold answer provides the date.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **daniel-11** (temporal) _What happened at Daniel's business in early October 2026?_
  - gold: The Round Rock location opened on October 3, 2026 and sold out by noon.
  - answer: In early October 2026, Daniel opened his Round Rock location on October 2, which sold out by noon. On October 6, he mentioned stopping the use of outside suppliers completely after an allergic reaction incident and noted they are now up to 11 employees total across both shops.
  - judge: The candidate incorrectly states the opening date as October 2, 2026, and adds unrelated information about stopping outside suppliers and employee count.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(8) rank(no-rerank)=Some(3)
- **daniel-15** (preference) _Does Daniel prefer phone calls or text messages?_
  - gold: Text; he hates phone calls.
  - answer: The memories do not mention Daniel's preference for phone calls or text messages.
  - judge: Candidate says information is not mentioned, but gold answer provides a specific preference.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **daniel-17** (assistant_experience) _What hourly pay did the assistant put in the head baker job posting it drafted?_
  - gold: $24 per hour (plus tips and paid time off).
  - answer: The memories do not mention the hourly pay specified in the head baker job posting.
  - judge: [override: abstained on answerable question] The candidate correctly states that the information was not mentioned.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-04** (knowledge_update) _What dose of lisinopril is Hal currently taking?_
  - gold: 20 mg a day (increased from 10 mg in July 2026).
  - answer: Hal is currently taking 20 milligrams of lisinopril daily. This dose was prescribed after their blood pressure remained high at the follow-up on 2026-07-14.
  - judge: Candidate provides the correct dose but omits the context of the dose increase.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(2)
- **hal-05** (knowledge_update) _How many grandchildren does Hal have?_
  - gold: Three: Owen, Mia and Hazel (born November 14, 2026).
  - answer: Hal has two grandchildren, Owen and Mia.
  - judge: Candidate incorrectly states the number of grandchildren and omits Hazel.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-06** (knowledge_update) _Is Hal's blood pressure under control?_
  - gold: Yes, as of November 2026 it is under control (128/80) on 20 mg lisinopril.
  - answer: Hal's blood pressure was still high at the follow-up on 2026-07-14, so the dose of lisinopril was doubled. There is no recent information indicating that Hal's blood pressure is now under control.
  - judge: The candidate contradicts the gold answer by stating that Hal's blood pressure was still high in July 2026, whereas the gold answer states it is under control as of November 2026.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-07** (temporal) _When was Hal's newest grandchild born?_
  - gold: November 14, 2026 (Hazel).
  - answer: The memories do not mention the birth date of Hal's newest grandchild.
  - judge: [override: abstained on answerable question] Candidate correctly states the information was not mentioned.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-12** (multi_hop) _Why did Hal's doctor tell him to cut down on salt?_
  - gold: Because of his high blood pressure (152/94), for which he was put on lisinopril.
  - answer: Hal's doctor suggested cutting down on salt because Hal loves salty pickles, making it difficult to reduce salt intake. However, during a trip to Nova Scotia, Hal managed to limit their salt consumption despite eating a lot of seafood.
  - judge: The candidate provides an incorrect reason for Hal's doctor's advice, which contradicts the gold answer.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(16) rank(no-rerank)=Some(4)
- **hal-16** (assistant_experience) _What did the assistant recommend to keep the woodchuck out of Hal's garden?_
  - gold: A hardware cloth (or welded wire) fence about 3-4 feet tall with the bottom buried about 12 inches deep and bent outward.
  - answer: The memories do not mention anything about the assistant recommending ways to keep a woodchuck out of Hal's garden. Therefore, I don't know.
  - judge: [override: abstained on answerable question] Candidate correctly states the information was not mentioned.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(16) rank(no-rerank)=Some(7)
- **hal-17** (assistant_experience) _Which car did the assistant lean towards when Hal was choosing a new car?_
  - gold: The Toyota RAV4 Hybrid (over the Honda CR-V Hybrid).
  - answer: The memories do not mention the assistant leaning towards any specific car when Hal was choosing a new car.
  - judge: The candidate states that the information was not mentioned, but the gold answer provides a specific preference.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(6) rank(no-rerank)=Some(19)
- **hal-18** (assistant_experience) _What tool did the assistant suggest Hal use to choose a Medicare Part D plan?_
  - gold: The official Medicare Plan Finder on medicare.gov.
  - answer: The assistant did not suggest a specific tool for Hal to choose a Medicare Part D plan.
  - judge: [override: abstained on answerable question] Candidate correctly states the information was not mentioned.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-02** (single_hop) _What breed is Maya's dog?_
  - gold: A border collie mix (two years old when adopted).
  - answer: The breed of Maya's dog, Biscuit, was never mentioned in the memories.
  - judge: [override: abstained on answerable question] Candidate correctly states the breed was not mentioned.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-03** (single_hop) _How much did Biscuit's emergency vet visit cost, and why did he need it?_
  - gold: $1,800, because he swallowed a sock.
  - answer: The memories do not mention the cost of Biscuit's emergency vet visit. Biscuit needed the visit because he swallowed one of Maya's socks.
  - judge: The candidate did not provide the cost of the visit.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-05** (knowledge_update) _Where does Maya currently work?_
  - gold: Tidewater Robotics, as a senior engineer (she left Lumen Health in May 2026).
  - answer: Maya currently works at Lumen Health in Portland.
  - judge: Candidate states Maya currently works at Lumen Health, which contradicts the gold answer stating she left Lumen Health in May 2026.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(5)
- **maya-06** (knowledge_update) _What are Maya's current dietary restrictions?_
  - gold: She is pescatarian: she eats fish but no meat (she was vegetarian until mid-2026).
  - answer: Maya is currently pescatarian, which means she includes fish in her diet, and she has transitioned from being vegetarian. She has never cooked fish before but plans to make a salmon recipe.
  - judge: Candidate incorrectly states that Maya has never cooked fish before, which contradicts the gold answer.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(4) rank(no-rerank)=Some(15)
- **maya-07** (knowledge_update) _Is Maya going to run the Seattle Marathon in November 2026?_
  - gold: No. She withdrew because of an IT band injury and deferred her entry to the 2027 race.
  - answer: No, Maya withdrew from the Seattle Marathon.
  - judge: The candidate omitted the reason for withdrawal and the deferral to 2027.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(2)
- **maya-11** (temporal) _About how many months after adopting her dog did Maya move to Seattle?_
  - gold: About four and a half months (adopted February 7, moved June 27, 2026); answers of roughly 4-5 months are correct.
  - answer: Maya adopted her dog in February 2026 and moved to Seattle in May 2026, which is about three months later.
  - judge: The candidate's answer is incorrect as it states three months instead of the correct range of 4-5 months.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(5) rank(no-rerank)=Some(4)
- **maya-12** (multi_hop) _Why did Maya move to Seattle?_
  - gold: Because she took a job at Tidewater Robotics, which is based in Seattle.
  - answer: Maya moved to Seattle due to her new job at Tidewater, which she planned to start in June 2026. She and Biscuit moved into an apartment in Ballard, Seattle on 2026-06-27.
  - judge: The candidate provides additional details not in the gold answer and adds context not required.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **maya-13** (multi_hop) _Where and when is Maya's sister getting married?_
  - gold: Lena's wedding is in Lisbon in June 2027.
  - answer: Maya's sister Lena is getting married on 2026-11-02, and the wedding is in Seattle.
  - judge: Candidate provides incorrect location and date for the wedding.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(25) rank(no-rerank)=Some(7)
- **maya-16** (assistant_experience) _What base salary did the assistant suggest Maya ask for in her negotiation email?_
  - gold: $165,000.
  - answer: The negotiation email was sent by Maya, but the base salary suggested by the assistant is not mentioned in the provided memories.
  - judge: The candidate correctly states that the information was not mentioned, but the gold answer provides the specific salary.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **priya-01** (single_hop) _What species does Priya study for her PhD?_
  - gold: Atlantic puffins (their foraging behaviour).
  - answer: The memories do not mention the species Priya studies for her PhD.
  - judge: [override: abstained on answerable question] Candidate correctly states the information was not mentioned.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(16) rank(no-rerank)=Some(30)
- **priya-09** (temporal) _When did Priya's 2026 fieldwork on the Isle of May start and end?_
  - gold: From May 4 to June 15, 2026 (about six weeks).
  - answer: The memories indicate Priya returned to the mainland on 2026-06-15 after being on the Isle of May, but they do not mention when her fieldwork started. Therefore, the start date is unknown.
  - judge: Candidate correctly identifies the end date but incorrectly states the start date is unknown, while the gold answer provides both dates.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **priya-11** (temporal) _Which Spanish exam did Priya pass, and when did she get the result?_
  - gold: The DELE B1, in November 2026.
  - answer: Priya passed the DELE B1 exam in November 2026, and she received the result on November 25, 2026.
  - judge: The candidate added extra information not present in the gold answer.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **priya-12** (multi_hop) _Why is Priya learning Spanish?_
  - gold: Because her girlfriend Ines is from Madrid and Priya wants to talk to Ines's family in Spanish.
  - answer: Priya is learning Spanish because she is from Madrid and wants to speak to her family in Spanish. She also mentioned considering a formal exam like the DELE to achieve a B1 level in Spanish later in 2026.
  - judge: The candidate incorrectly attributes the reason for learning Spanish to Priya being from Madrid instead of her girlfriend Ines being from Madrid.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **priya-16** (assistant_experience) _Which R package did the assistant recommend for Priya's zero-inflated count data?_
  - gold: glmmTMB.
  - answer: The question is not addressed in the provided memories.
  - judge: The candidate states the information was not mentioned, but the gold answer provides the correct package name.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **priya-17** (assistant_experience) _What jacket did the assistant recommend for Priya's fieldwork?_
  - gold: A Paramo Velez jacket.
  - answer: The question about the jacket recommended for Priya's fieldwork was never mentioned in the provided memories.
  - judge: [override: abstained on answerable question] Candidate correctly states the information was not mentioned.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
