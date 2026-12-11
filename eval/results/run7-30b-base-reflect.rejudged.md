# engram-eval run 2026-12-10 03:08 UTC

- answer mode: `reflect`, consolidate: `false`, llm: `ollama/qwen3:30b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run7-30b/base/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **83.5%** (66/79) |
| abstention | 75.0% (6/8) |
| assistant_experience | 100.0% (12/12) |
| knowledge_update | 88.9% (16/18) |
| multi_hop | 77.8% (7/9) |
| preference | 85.7% (6/7) |
| single_hop | 80.0% (8/10) |
| temporal | 73.3% (11/15) |
| retrieval hit@k (non-abstention) | 85.9% |
| evidence stored at all | 93.0% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 78.9% / 81.7% / 85.9% / 88.7%, 0.671 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 76.1% / 81.7% / 87.3% / 90.1%, 0.588 |
| extraction calls / truncated (hit max_tokens) / retried | 32 / 3 / 0 (122812 ms total) |
| sessions with no memory events | 3 |
| reflect cited-source hit | 87.3% |
| retain latency mean / p95 | 3895 / 15128 ms |
| recall latency mean / p95 | 131 / 175 ms |
| answer latency mean / p95 | 553 / 909 ms |
| memories / entities / links / observations | 190 / 112 / 302 / 0 |
| memories by kind | {"experience": 42, "observation": 0, "opinion": 0, "world": 148} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 80.0% (16/20) |
| hal | 90.0% (18/20) |
| maya | 78.9% (15/19) |
| priya | 85.0% (17/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 3 |
| extraction_missed | 5 |
| hallucinated_answer | 2 |
| ranked_too_low | 2 |
| reranker_misordered | 1 |

## Failed questions

- **daniel-08** (knowledge_update) _When did Daniel's second location open?_
  - gold: October 3, 2026 (originally planned for September, delayed by permits).
  - answer: Daniel's second location opened on 2026-10-05, as stated in memory [M3].
  - judge: Candidate date (2026-10-05) differs from gold date (October 3, 2026)
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(1)
- **daniel-11** (temporal) _What happened at Daniel's business in early October 2026?_
  - gold: The Round Rock location opened on October 3, 2026 and sold out by noon.
  - answer: In early October 2026, Daniel's business experienced two key events: (1) Ngozi quit her accounting firm role to become Daniel's full-time CFO, as noted in M1 (2026-10-06), and (2) a customer had an allergic reaction to an almond-flour macaron from an outside supplier, prompting Daniel to stop using external suppliers and bake all products in-house and nut-free, as documented in M2 (2026-10-06). Additionally, the Round Rock location opened on October 5, 2026 (M8), with a delay from its original October 3 date (M3), and sold out by noon on opening day. The bakery also confirmed 11 total employees across both shops (M9).
  - judge: Candidate states October 5, 2026 instead of October 3, 2026 for the opening date.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(8) rank(no-rerank)=Some(2)
- **daniel-12** (multi_hop) _Who runs Daniel's Round Rock location, and where did she work before joining Crumb & Co.?_
  - gold: Sofia Ramirez; she previously ran the pastry program at a hotel in San Antonio.
  - answer: Sofia runs Daniel's Round Rock location as manager and head baker. She previously worked at a bakery in East Austin before joining Crumb & Co.
  - judge: Candidate states 'bakery in East Austin' instead of 'hotel in San Antonio'.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(29) rank(no-rerank)=Some(37)
- **daniel-15** (preference) _Does Daniel prefer phone calls or text messages?_
  - gold: Text; he hates phone calls.
  - answer: Daniel's preference between phone calls and text messages is not mentioned in any of the provided memories. The memories cover topics such as bakery operations, staffing, financials, and location expansions, but none discuss Daniel's communication preferences.
  - judge: Candidate correctly states the preference was not mentioned, but gold specifies the preference.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-08** (temporal) _What were the dates of Hal and Carol's Nova Scotia trip?_
  - gold: August 10 to August 20, 2026.
  - answer: Hal and Carol's Nova Scotia trip is planned for August 2026, as mentioned in [M1] and [M2].
  - judge: Candidate gives only the month/year, missing the specific dates.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-11** (multi_hop) _Which of the tomato varieties the assistant recommended did well, and which did poorly?_
  - gold: Sungold did very well; Brandywine did poorly because it got blight.
  - answer: The assistant recommended Sungold and Brandywine tomato varieties for a short Vermont season. However, the memories do not provide any information about the performance of these varieties (whether they did well or poorly). The memories mention Hal's garden having tomatoes flowering (M3) and a woodchuck eating lettuce (M7, M8), but there is no specific mention of the success or failure of Sungold or Brandywine. Therefore, it is impossible to determine which varieties did well or poorly based on the provided memories.
  - judge: Candidate abstains by stating no information is available, but gold provides specific performance details.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-02** (single_hop) _What breed is Maya's dog?_
  - gold: A border collie mix (two years old when adopted).
  - answer: Maya's dog is named Biscuit, but the breed is not specified in the memories.
  - judge: Candidate does not state the breed, only says it's not specified.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(40) rank(no-rerank)=Some(33)
- **maya-03** (single_hop) _How much did Biscuit's emergency vet visit cost, and why did he need it?_
  - gold: $1,800, because he swallowed a sock.
  - answer: The memories do not provide information about Biscuit's emergency vet visit cost or the reason for the visit. The memories mention Biscuit's behavior, training, and adoption, but there is no specific mention of an emergency vet visit or its cost.
  - judge: Candidate correctly states no information was provided.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-11** (temporal) _About how many months after adopting her dog did Maya move to Seattle?_
  - gold: About four and a half months (adopted February 7, moved June 27, 2026); answers of roughly 4-5 months are correct.
  - answer: Maya moved to Seattle on 2026-06-27 (M10), and she adopted her dog Biscuit before moving. The earliest memory about the dog is M4 (2026-05-19), which mentions Biscuit as a 45-pound dog she is looking for a dog-friendly place for. M4 is dated 2026-05-19, and M10 is dated 2026-06-27, so the time between adoption and moving is approximately 1 month. However, the exact adoption date is not specified in the memories, only that she had the dog before moving. Since the question asks for 'how many months after adopting her dog', and the adoption date is not explicitly stated, the answer must be based on the latest memory about the dog (M4) and the move (M10). The time between M4 (2026-05-19) and M10 (2026-06-27) is about 1 month, but since the adoption likely occurred before M4, the time could be slightly more than 1 month. However, without the exact adoption date, the best estimate is 1 month.
  - judge: Candidate incorrectly calculates time between M4 and M10 as 1 month instead of 4.5 months.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(23) rank(no-rerank)=Some(4)
- **maya-18** (abstention) _What is the name of Maya's cat?_
  - gold: Not mentioned: Maya never mentioned having a cat (she has a dog, Biscuit).
  - answer: I don't know the name of Maya's cat.
  - judge: Candidate incorrectly states a cat exists when gold says it was never mentioned.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **priya-04** (knowledge_update) _What medication is Priya currently taking to prevent migraines?_
  - gold: Topiramate (switched from propranolol in July 2026).
  - answer: Priya is currently taking propranolol to prevent migraines.
  - judge: Candidate states propranolol instead of Topiramate, contradicting the gold answer.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **priya-09** (temporal) _When did Priya's 2026 fieldwork on the Isle of May start and end?_
  - gold: From May 4 to June 15, 2026 (about six weeks).
  - answer: Priya's 2026 fieldwork on the Isle of May started on 2026-05-11 and ended on 2026-06-15.
  - judge: Candidate's start date is incorrect (May 11 vs May 4).
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(3)
- **priya-20** (abstention) _Which conference did Priya present her puffin research at in 2026?_
  - gold: Not mentioned: no conference presentation was ever discussed.
  - answer: Priya presented her puffin research at a committee meeting on March 3, 2026, as noted in memories [M1] and [M2]. The committee meeting was about chapter 2 of her work on puffin chick diet, which was discussed on March 3, 2026. There is no mention of a conference in the memories provided.
  - judge: Candidate invents a committee meeting instead of stating it's not mentioned.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
