# engram-eval run 2026-12-10 02:07 UTC

- answer mode: `recall-llm`, consolidate: `false`, llm: `ollama/qwen3:8b`, judge: `ollama/qwen3:8b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run2/base/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **63.3%** (50/79) |
| abstention | 100.0% (8/8) |
| assistant_experience | 58.3% (7/12) |
| knowledge_update | 44.4% (8/18) |
| multi_hop | 55.6% (5/9) |
| preference | 85.7% (6/7) |
| single_hop | 60.0% (6/10) |
| temporal | 66.7% (10/15) |
| retrieval hit@k (non-abstention) | 78.9% |
| evidence stored at all | 85.9% |
| retain latency mean / p95 | 5203 / 20174 ms |
| recall latency mean / p95 | 126 / 155 ms |
| answer latency mean / p95 | 202 / 316 ms |
| memories / entities / links / observations | 183 / 95 / 270 / 0 |
| memories by kind | {"experience": 49, "observation": 0, "opinion": 0, "world": 134} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 60.0% (12/20) |
| hal | 50.0% (10/20) |
| maya | 63.2% (12/19) |
| priya | 80.0% (16/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 14 |
| extraction_missed | 10 |
| ranked_too_low | 1 |
| reranker_misordered | 4 |

## Failed questions

- **daniel-02** (single_hop) _What food allergy does Daniel have?_
  - gold: He is allergic to tree nuts.
  - answer: Daniel does not have a food allergy. However, his bakery, Crumb & Co., is nut-free due to his allergy to tree nuts.
  - judge: Candidate incorrectly states Daniel does not have a food allergy, contradicting the gold answer.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **daniel-04** (knowledge_update) _Where is Daniel's second bakery location?_
  - gold: Round Rock (the East Austin option fell through when the landlord backed out).
  - answer: Daniel's second bakery location is planned to be in Round Rock.
  - judge: Candidate omitted supporting context from the gold answer.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(3)
- **daniel-05** (knowledge_update) _How many employees does Daniel have now?_
  - gold: 11 employees across both shops.
  - answer: Daniel currently has six employees. This information is based on the most recent memory recorded on 2026-01-20, and there is no conflicting information indicating a change in the number of employees.
  - judge: Candidate provides a different number of employees than the gold answer.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **daniel-06** (knowledge_update) _What does Daniel's wife Ngozi do for work now?_
  - gold: She is the bakery's full-time CFO (she quit her accounting firm job).
  - answer: Ngozi works part-time at an accounting firm and handles the books for Daniel's bakery.
  - judge: Candidate incorrectly states Ngozi works part-time at an accounting firm and handles the books for the bakery, whereas the gold answer states she is the bakery's full-time CFO and quit her accounting firm job.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **daniel-08** (knowledge_update) _When did Daniel's second location open?_
  - gold: October 3, 2026 (originally planned for September, delayed by permits).
  - answer: Daniel's second location in Round Rock opened on October 3, 2026. The East Austin location was initially planned for September 2026 but was not mentioned as having an updated opening date.
  - judge: Candidate provided extra information not in the gold answer and missed the key date.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(2)
- **daniel-11** (temporal) _What happened at Daniel's business in early October 2026?_
  - gold: The Round Rock location opened on October 3, 2026 and sold out by noon.
  - answer: Daniel postponed the Round Rock opening to October 3.
  - judge: Candidate incorrectly states the opening was postponed to October 3, while the gold answer states it opened on October 3.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **daniel-13** (multi_hop) _Why did Daniel stop using outside suppliers?_
  - gold: A customer had an allergic reaction to an almond-flour macaron from an outside supplier; the bakery is nut-free (Daniel has a tree nut allergy), so now everything is baked in-house.
  - answer: The question about why Daniel stopped using outside suppliers was never mentioned in the provided memories. Therefore, I don't know the answer.
  - judge: [override: abstained on answerable question] The candidate correctly states that the information was not mentioned.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **daniel-18** (assistant_experience) _Which second-location option did the assistant originally lean towards, and was it the one Daniel ended up with?_
  - gold: The assistant leaned towards East Austin for foot traffic, but Daniel ended up in Round Rock because the East Austin landlord backed out.
  - answer: The assistant originally leaned towards East Austin as the second-location option, suggesting it for the new location. However, Daniel ended up choosing Round Rock, as confirmed by the appointment of Sofia as the manager and head baker for that location.
  - judge: The candidate added incorrect details not present in the gold answer.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(8)
- **hal-01** (single_hop) _What subject did Hal teach before he retired?_
  - gold: High school chemistry (for 34 years).
  - answer: Hal tutored high school students in chemistry before he retired.
  - judge: Candidate omitted the duration of Hal's teaching career.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(6)
- **hal-04** (knowledge_update) _What dose of lisinopril is Hal currently taking?_
  - gold: 20 mg a day (increased from 10 mg in July 2026).
  - answer: Hal is currently taking 20 milligrams of lisinopril daily, as the dose was doubled by the doctor on 2026-07-14.
  - judge: Candidate provides the correct dose but omits the context of the increase from 10 mg in July 2026.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(2)
- **hal-05** (knowledge_update) _How many grandchildren does Hal have?_
  - gold: Three: Owen, Mia and Hazel (born November 14, 2026).
  - answer: The memories do not mention how many grandchildren Hal has. Therefore, I don't know.
  - judge: [override: abstained on answerable question] Candidate correctly states that the information is not mentioned.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-06** (knowledge_update) _Is Hal's blood pressure under control?_
  - gold: Yes, as of November 2026 it is under control (128/80) on 20 mg lisinopril.
  - answer: As of the most recent information, Hal's blood pressure was still high at a follow-up on 2026-07-14, leading to an increase in medication dosage. There is no recent data indicating that Hal's blood pressure is currently under control.
  - judge: The candidate contradicts the gold answer by stating Hal's blood pressure was still high in July 2026.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-07** (temporal) _When was Hal's newest grandchild born?_
  - gold: November 14, 2026 (Hazel).
  - answer: The memories do not mention anything about Hal's grandchild or the birth date of a grandchild. Therefore, I don't know.
  - judge: [override: abstained on answerable question] Candidate correctly states that the information was not mentioned.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-10** (temporal) _Which came first: Hal buying his new car or the Nova Scotia trip?_
  - gold: Buying the car (July 9, 2026) came before the Nova Scotia trip (August 10-20, 2026).
  - answer: Hal sold the Subaru on 2026-07-14, which means they did not own a new car at that time. The Nova Scotia trip occurred in August 2026. Therefore, the Nova Scotia trip came first.
  - judge: The candidate incorrectly states that the Nova Scotia trip came first, contradicting the gold answer.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(13) rank(no-rerank)=Some(19)
- **hal-12** (multi_hop) _Why did Hal's doctor tell him to cut down on salt?_
  - gold: Because of his high blood pressure (152/94), for which he was put on lisinopril.
  - answer: Hal's doctor advised Hal to cut down on salt because Hal loves salty pickles, which are high in sodium.
  - judge: The candidate provided an incorrect reason unrelated to the gold answer.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(11) rank(no-rerank)=Some(4)
- **hal-16** (assistant_experience) _What did the assistant recommend to keep the woodchuck out of Hal's garden?_
  - gold: A hardware cloth (or welded wire) fence about 3-4 feet tall with the bottom buried about 12 inches deep and bent outward.
  - answer: The assistant did not recommend anything specifically to keep the woodchuck out of Hal's garden.
  - judge: The candidate correctly states that no recommendation was made, but the gold answer provides a specific recommendation which the candidate did not mention.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(13) rank(no-rerank)=Some(10)
- **hal-17** (assistant_experience) _Which car did the assistant lean towards when Hal was choosing a new car?_
  - gold: The Toyota RAV4 Hybrid (over the Honda CR-V Hybrid).
  - answer: The memories do not mention the assistant leaning towards any specific car when Hal was choosing a new car.
  - judge: The candidate states that the information was not mentioned, but the gold answer provides a specific preference.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(7) rank(no-rerank)=Some(21)
- **hal-18** (assistant_experience) _What tool did the assistant suggest Hal use to choose a Medicare Part D plan?_
  - gold: The official Medicare Plan Finder on medicare.gov.
  - answer: The assistant did not explicitly suggest a specific tool for Hal to choose a Medicare Part D plan. However, it was mentioned that the options are complex, implying the need for careful consideration and possibly using official resources or comparison tools.
  - judge: The candidate did not provide the specific tool mentioned in the gold answer.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-02** (single_hop) _What breed is Maya's dog?_
  - gold: A border collie mix (two years old when adopted).
  - answer: The breed of Maya's dog is not mentioned in the provided memories.
  - judge: [override: abstained on answerable question] The candidate correctly states the breed of Maya's dog is not mentioned.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-03** (single_hop) _How much did Biscuit's emergency vet visit cost, and why did he need it?_
  - gold: $1,800, because he swallowed a sock.
  - answer: The memories do not mention the cost of Biscuit's emergency vet visit. Biscuit needed the visit because he swallowed one of Maya's socks.
  - judge: The candidate did not provide the cost of the visit.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-05** (knowledge_update) _Where does Maya currently work?_
  - gold: Tidewater Robotics, as a senior engineer (she left Lumen Health in May 2026).
  - answer: Maya currently works at Tidewater Robotics as a senior engineer. She started this role on 2026-06-08.
  - judge: Candidate added extra information not in the gold answer.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(4) rank(no-rerank)=Some(2)
- **maya-06** (knowledge_update) _What are Maya's current dietary restrictions?_
  - gold: She is pescatarian: she eats fish but no meat (she was vegetarian until mid-2026).
  - answer: Maya is pescatarian, meaning she eats fish but avoids meat. She has never followed a real running plan.
  - judge: Candidate added incorrect information about Maya's running plan.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(6)
- **maya-07** (knowledge_update) _Is Maya going to run the Seattle Marathon in November 2026?_
  - gold: No. She withdrew because of an IT band injury and deferred her entry to the 2027 race.
  - answer: No, Maya is not going to run the Seattle Marathon in November 2026. Her entry was deferred to the 2027 race, and she later withdrew from the 2026 event.
  - judge: The candidate incorrectly states that Maya withdrew from the 2026 event, while the gold answer says she deferred her entry to 2027 and withdrew from the 2026 event.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(2)
- **maya-11** (temporal) _About how many months after adopting her dog did Maya move to Seattle?_
  - gold: About four and a half months (adopted February 7, moved June 27, 2026); answers of roughly 4-5 months are correct.
  - answer: Maya adopted Biscuit on 2026-02-07 and moved to Seattle around 2026-05-19. This is approximately 3 months and 12 days later.
  - judge: The candidate's answer is incorrect as it calculates the time difference as approximately 3 months and 12 days, whereas the correct answer is about four and a half months.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(5) rank(no-rerank)=Some(4)
- **maya-13** (multi_hop) _Where and when is Maya's sister getting married?_
  - gold: Lena's wedding is in Lisbon in June 2027.
  - answer: Maya's sister Lena is getting married on 2026-11-02, and Maya is the maid of honor at the wedding.
  - judge: Candidate provides incorrect location and date for the wedding.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(26) rank(no-rerank)=Some(9)
- **priya-09** (temporal) _When did Priya's 2026 fieldwork on the Isle of May start and end?_
  - gold: From May 4 to June 15, 2026 (about six weeks).
  - answer: Priya's 2026 fieldwork on the Isle of May started in March 2026, as she mentioned her waterproofs failed during fieldwork there last year, and it was recorded that she is going to the Isle of May for fieldwork season in April 2026. She returned to the mainland on June 15, 2026.
  - judge: Candidate provides incorrect start date and adds unsupported details.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(21) rank(no-rerank)=Some(3)
- **priya-12** (multi_hop) _Why is Priya learning Spanish?_
  - gold: Because her girlfriend Ines is from Madrid and Priya wants to talk to Ines's family in Spanish.
  - answer: Priya is learning Spanish for personal reasons, with the possibility of using it later for travel or fieldwork. She also mentioned considering a formal exam like the DELE to achieve a B1 level in Spanish.
  - judge: The candidate's answer does not mention the reason related to Ines or her family, which is the key point in the gold answer.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(3)
- **priya-15** (preference) _What kind of activities does Priya prefer when traveling?_
  - gold: Hiking and quiet nature; she dislikes crowded tourist spots.
  - answer: Priya prefers spending time in nature and doing hiking. She is also planning to conduct fieldwork on the Isle of May as part of her PhD studies.
  - judge: Candidate mentions hiking and nature but does not mention disliking crowded tourist spots.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **priya-17** (assistant_experience) _What jacket did the assistant recommend for Priya's fieldwork?_
  - gold: A Paramo Velez jacket.
  - answer: The assistant did not recommend a specific jacket for Priya's fieldwork. However, Priya is ordering a Paramo Velez jacket for her fieldwork on the Isle of May.
  - judge: The candidate states the assistant did not recommend a specific jacket, contradicting the gold answer.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
