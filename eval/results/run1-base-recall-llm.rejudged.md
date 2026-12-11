# engram-eval run 2026-12-10 02:01 UTC

- answer mode: `recall-llm`, consolidate: `false`, llm: `ollama/qwen3:8b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run1/base/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **69.6%** (55/79) |
| abstention | 87.5% (7/8) |
| assistant_experience | 41.7% (5/12) |
| knowledge_update | 77.8% (14/18) |
| multi_hop | 66.7% (6/9) |
| preference | 85.7% (6/7) |
| single_hop | 70.0% (7/10) |
| temporal | 66.7% (10/15) |
| retrieval hit@k (non-abstention) | 76.1% |
| evidence stored at all | 83.1% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 64.8% / 70.4% / 76.1% / 81.7%, 0.588 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 60.6% / 66.2% / 76.1% / 78.9%, 0.464 |
| sessions with no memory events | 5 |
| retain latency mean / p95 | 6666 / 19536 ms |
| recall latency mean / p95 | 121 / 146 ms |
| answer latency mean / p95 | 187 / 299 ms |
| memories / entities / links / observations | 180 / 105 / 254 / 0 |
| memories by kind | {"experience": 53, "observation": 0, "opinion": 0, "world": 127} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 75.0% (15/20) |
| hal | 65.0% (13/20) |
| maya | 63.2% (12/19) |
| priya | 75.0% (15/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 7 |
| extraction_missed | 12 |
| hallucinated_answer | 1 |
| ranked_too_low | 1 |
| reranker_misordered | 3 |

## Failed questions

- **daniel-08** (knowledge_update) _When did Daniel's second location open?_
  - gold: October 3, 2026 (originally planned for September, delayed by permits).
  - answer: Daniel's second location, in Round Rock, opened on 2026-10-02.
  - judge: Candidate date is off by one day (2026-10-02 vs October 3, 2026)
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(2)
- **daniel-09** (temporal) _On what date did Daniel's head baker Marcus quit?_
  - gold: February 13, 2026.
  - answer: The memories do not mention Marcus or his quitting date.
  - judge: Candidate abstains by stating no mention was made, but gold provides a specific date.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **daniel-11** (temporal) _What happened at Daniel's business in early October 2026?_
  - gold: The Round Rock location opened on October 3, 2026 and sold out by noon.
  - answer: In early October 2026, Daniel opened his Round Rock location on October 2, which sold out by noon. On October 6, he mentioned stopping the use of outside suppliers completely after an allergic reaction incident and noted they are now up to 11 employees total across both shops.
  - judge: Candidate states October 2 instead of October 3, contradicting the gold date.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(8) rank(no-rerank)=Some(3)
- **daniel-15** (preference) _Does Daniel prefer phone calls or text messages?_
  - gold: Text; he hates phone calls.
  - answer: The memories do not mention Daniel's preference for phone calls or text messages.
  - judge: Candidate abstains by stating no mention, but gold provides the preference.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **daniel-17** (assistant_experience) _What hourly pay did the assistant put in the head baker job posting it drafted?_
  - gold: $24 per hour (plus tips and paid time off).
  - answer: The memories do not mention the hourly pay specified in the head baker job posting.
  - judge: Candidate abstains when gold provides specific info.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-05** (knowledge_update) _How many grandchildren does Hal have?_
  - gold: Three: Owen, Mia and Hazel (born November 14, 2026).
  - answer: Hal has two grandchildren, Owen and Mia.
  - judge: Candidate states two grandchildren, contradicting the gold's three.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-06** (knowledge_update) _Is Hal's blood pressure under control?_
  - gold: Yes, as of November 2026 it is under control (128/80) on 20 mg lisinopril.
  - answer: Hal's blood pressure was still high at the follow-up on 2026-07-14, so the dose of lisinopril was doubled. There is no recent information indicating that Hal's blood pressure is now under control.
  - judge: Candidate states blood pressure was still high in July 2026, contradicting gold's November 2026 control.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-07** (temporal) _When was Hal's newest grandchild born?_
  - gold: November 14, 2026 (Hazel).
  - answer: The memories do not mention the birth date of Hal's newest grandchild.
  - judge: Candidate abstains when gold provides specific information.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-12** (multi_hop) _Why did Hal's doctor tell him to cut down on salt?_
  - gold: Because of his high blood pressure (152/94), for which he was put on lisinopril.
  - answer: Hal's doctor suggested cutting down on salt because Hal loves salty pickles, making it difficult to reduce salt intake. However, during a trip to Nova Scotia, Hal managed to limit their salt consumption despite eating a lot of seafood.
  - judge: Candidate does not mention high blood pressure or lisinopril, instead inventing unrelated reasons about pickles and Nova Scotia.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(16) rank(no-rerank)=Some(4)
- **hal-16** (assistant_experience) _What did the assistant recommend to keep the woodchuck out of Hal's garden?_
  - gold: A hardware cloth (or welded wire) fence about 3-4 feet tall with the bottom buried about 12 inches deep and bent outward.
  - answer: The memories do not mention anything about the assistant recommending ways to keep a woodchuck out of Hal's garden. Therefore, I don't know.
  - judge: Candidate abstains instead of providing the key information from the gold answer.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(16) rank(no-rerank)=Some(7)
- **hal-17** (assistant_experience) _Which car did the assistant lean towards when Hal was choosing a new car?_
  - gold: The Toyota RAV4 Hybrid (over the Honda CR-V Hybrid).
  - answer: The memories do not mention the assistant leaning towards any specific car when Hal was choosing a new car.
  - judge: Candidate abstains by stating no mention, but gold provides specific car preference.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(6) rank(no-rerank)=Some(19)
- **hal-18** (assistant_experience) _What tool did the assistant suggest Hal use to choose a Medicare Part D plan?_
  - gold: The official Medicare Plan Finder on medicare.gov.
  - answer: The assistant did not suggest a specific tool for Hal to choose a Medicare Part D plan.
  - judge: Candidate states it did not suggest a tool, contradicting the gold answer which specifies the tool.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-02** (single_hop) _What breed is Maya's dog?_
  - gold: A border collie mix (two years old when adopted).
  - answer: The breed of Maya's dog, Biscuit, was never mentioned in the memories.
  - judge: Candidate correctly states the breed was not mentioned, matching gold's absence of information.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-03** (single_hop) _How much did Biscuit's emergency vet visit cost, and why did he need it?_
  - gold: $1,800, because he swallowed a sock.
  - answer: The memories do not mention the cost of Biscuit's emergency vet visit. Biscuit needed the visit because he swallowed one of Maya's socks.
  - judge: Candidate omits the cost amount, only stating the reason.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-05** (knowledge_update) _Where does Maya currently work?_
  - gold: Tidewater Robotics, as a senior engineer (she left Lumen Health in May 2026).
  - answer: Maya currently works at Lumen Health in Portland.
  - judge: Candidate states current work at Lumen Health, contradicting gold's Tidewater Robotics and May 2026 departure from Lumen Health.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(5)
- **maya-11** (temporal) _About how many months after adopting her dog did Maya move to Seattle?_
  - gold: About four and a half months (adopted February 7, moved June 27, 2026); answers of roughly 4-5 months are correct.
  - answer: Maya adopted her dog in February 2026 and moved to Seattle in May 2026, which is about three months later.
  - judge: Candidate states May 2026 for moving, but gold states June 27, 2026.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(5) rank(no-rerank)=Some(4)
- **maya-13** (multi_hop) _Where and when is Maya's sister getting married?_
  - gold: Lena's wedding is in Lisbon in June 2027.
  - answer: Maya's sister Lena is getting married on 2026-11-02, and the wedding is in Seattle.
  - judge: The candidate states the wrong location (Seattle) and wrong date (2026-11-02) instead of Lisbon and June 2027.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(25) rank(no-rerank)=Some(7)
- **maya-16** (assistant_experience) _What base salary did the assistant suggest Maya ask for in her negotiation email?_
  - gold: $165,000.
  - answer: The negotiation email was sent by Maya, but the base salary suggested by the assistant is not mentioned in the provided memories.
  - judge: Candidate correctly states the information was not mentioned.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-18** (abstention) _What is the name of Maya's cat?_
  - gold: Not mentioned: Maya never mentioned having a cat (she has a dog, Biscuit).
  - answer: The memories do not mention the name of Maya's cat.
  - judge: Candidate incorrectly states 'Maya's cat' when gold says she has a dog, not a cat.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **priya-01** (single_hop) _What species does Priya study for her PhD?_
  - gold: Atlantic puffins (their foraging behaviour).
  - answer: The memories do not mention the species Priya studies for her PhD.
  - judge: Candidate abstains by stating the information was not mentioned, but the gold answer provides the species.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(16) rank(no-rerank)=Some(30)
- **priya-09** (temporal) _When did Priya's 2026 fieldwork on the Isle of May start and end?_
  - gold: From May 4 to June 15, 2026 (about six weeks).
  - answer: The memories indicate Priya returned to the mainland on 2026-06-15 after being on the Isle of May, but they do not mention when her fieldwork started. Therefore, the start date is unknown.
  - judge: Candidate omits the start date and claims it's unknown, contradicting the gold's specified start date.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **priya-12** (multi_hop) _Why is Priya learning Spanish?_
  - gold: Because her girlfriend Ines is from Madrid and Priya wants to talk to Ines's family in Spanish.
  - answer: Priya is learning Spanish because she is from Madrid and wants to speak to her family in Spanish. She also mentioned considering a formal exam like the DELE to achieve a B1 level in Spanish later in 2026.
  - judge: Candidate incorrectly states Priya is from Madrid instead of Ines.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **priya-16** (assistant_experience) _Which R package did the assistant recommend for Priya's zero-inflated count data?_
  - gold: glmmTMB.
  - answer: The question is not addressed in the provided memories.
  - judge: Candidate states it does not know, but gold answer is provided.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **priya-17** (assistant_experience) _What jacket did the assistant recommend for Priya's fieldwork?_
  - gold: A Paramo Velez jacket.
  - answer: The question about the jacket recommended for Priya's fieldwork was never mentioned in the provided memories.
  - judge: Candidate correctly states the information was not mentioned, but gold answer exists so abstaining is incorrect.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
