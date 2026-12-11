# engram-eval run 2026-12-10 03:02 UTC

- answer mode: `recall-llm`, consolidate: `false`, llm: `ollama/qwen3:30b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run7-30b/base/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **83.5%** (66/79) |
| abstention | 100.0% (8/8) |
| assistant_experience | 91.7% (11/12) |
| knowledge_update | 94.4% (17/18) |
| multi_hop | 77.8% (7/9) |
| preference | 71.4% (5/7) |
| single_hop | 80.0% (8/10) |
| temporal | 66.7% (10/15) |
| retrieval hit@k (non-abstention) | 87.3% |
| evidence stored at all | 93.0% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 78.9% / 81.7% / 87.3% / 88.7%, 0.671 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 76.1% / 81.7% / 87.3% / 90.1%, 0.605 |
| extraction calls / truncated (hit max_tokens) / retried | 32 / 3 / 0 (122812 ms total) |
| sessions with no memory events | 3 |
| retain latency mean / p95 | 3895 / 15128 ms |
| recall latency mean / p95 | 114 / 130 ms |
| answer latency mean / p95 | 2643 / 7047 ms |
| memories / entities / links / observations | 190 / 112 / 302 / 0 |
| memories by kind | {"experience": 42, "observation": 0, "opinion": 0, "world": 148} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 85.0% (17/20) |
| hal | 90.0% (18/20) |
| maya | 78.9% (15/19) |
| priya | 80.0% (16/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 4 |
| extraction_missed | 5 |
| ranked_too_low | 3 |
| reranker_misordered | 1 |

## Failed questions

- **daniel-11** (temporal) _What happened at Daniel's business in early October 2026?_
  - gold: The Round Rock location opened on October 3, 2026 and sold out by noon.
  - answer: On October 5, 2026, Daniel's Round Rock location opened and sold out by noon, and an allergic reaction incident involving a product from an outside supplier led to Daniel stopping the use of outside suppliers and baking everything in-house and nut-free.
  - judge: Candidate states October 5 instead of October 3, contradicting the gold date.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(8) rank(no-rerank)=Some(2)
- **daniel-12** (multi_hop) _Who runs Daniel's Round Rock location, and where did she work before joining Crumb & Co.?_
  - gold: Sofia Ramirez; she previously ran the pastry program at a hotel in San Antonio.
  - answer: Sofia runs Daniel's Round Rock location as manager and head baker, as decided by Daniel in the chat on 2026-08-30. The memories do not contain information about where Sofia worked before joining Crumb & Co.
  - judge: Candidate omits key info about prior work location (San Antonio hotel) and incorrectly states no memory of it.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(29) rank(no-rerank)=Some(38)
- **daniel-15** (preference) _Does Daniel prefer phone calls or text messages?_
  - gold: Text; he hates phone calls.
  - answer: I don't know because it was never mentioned in the memories.
  - judge: [override: abstained on answerable question] Candidate correctly states it was not mentioned.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-08** (temporal) _What were the dates of Hal and Carol's Nova Scotia trip?_
  - gold: August 10 to August 20, 2026.
  - answer: The memory states that Hal and Carol are planning a trip to Nova Scotia in August 2026 for their 40th anniversary, as recorded on 2026-05-10. No specific dates beyond the month and year are provided in the memories.
  - judge: Candidate does not provide the specific dates asked for, only the month and year.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-11** (multi_hop) _Which of the tomato varieties the assistant recommended did well, and which did poorly?_
  - gold: Sungold did very well; Brandywine did poorly because it got blight.
  - answer: Both Sungold and Brandywine tomato varieties did well, as Hal's garden had flowering tomatoes by July 15, 2026, with no woodchuck activity after the fence was installed following the assistant's recommendation.
  - judge: Candidate contradicts gold by claiming both did well, while gold states Brandywine did poorly due to blight.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-02** (single_hop) _What breed is Maya's dog?_
  - gold: A border collie mix (two years old when adopted).
  - answer: The memories mention Maya's dog is named Biscuit and is a 45-pound dog, but they do not specify the breed. No breed information is provided in any of the retrieved memories.
  - judge: Candidate states no breed information was provided, contradicting the gold answer's specific breed.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(40) rank(no-rerank)=Some(33)
- **maya-03** (single_hop) _How much did Biscuit's emergency vet visit cost, and why did he need it?_
  - gold: $1,800, because he swallowed a sock.
  - answer: I don't know because the memories don't mention any emergency vet visit for Biscuit or its cost. The memories discuss Biscuit's chewing behavior and training but don't reference any vet visits.
  - judge: Candidate abstains by stating it doesn't know, but gold provides specific information.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-11** (temporal) _About how many months after adopting her dog did Maya move to Seattle?_
  - gold: About four and a half months (adopted February 7, moved June 27, 2026); answers of roughly 4-5 months are correct.
  - answer: I don't know because the adoption date of the dog was never mentioned in the memories.
  - judge: Candidate incorrectly claims adoption date was never mentioned when it was provided in the gold answer.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(23) rank(no-rerank)=Some(4)
- **maya-15** (assistant_experience) _Which training plan did the assistant recommend for Maya's first half marathon?_
  - gold: The Hal Higdon Novice (Novice 1) 12-week half-marathon plan.
  - answer: I don't know because it was never mentioned in the memories that the assistant recommended a training plan. The memories state Maya will follow the Hal Higdon Novice 1 plan (memory [1]), but this is a fact about Maya's plan, not a recommendation by the assistant.
  - judge: [override: abstained on answerable question] Candidate correctly states it was not mentioned as a recommendation.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(3)
- **priya-04** (knowledge_update) _What medication is Priya currently taking to prevent migraines?_
  - gold: Topiramate (switched from propranolol in July 2026).
  - answer: The neurologist prescribed propranolol for Priya's migraines as a preventive treatment, as recorded in memory [1] on 2026-02-19. No more recent memory contradicts this, and there is no indication she has stopped taking it. Therefore, propranolol is the medication she is currently taking to prevent migraines.
  - judge: Candidate states propranolol as current medication, but gold states Topiramate was switched to in July 2026.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **priya-09** (temporal) _When did Priya's 2026 fieldwork on the Isle of May start and end?_
  - gold: From May 4 to June 15, 2026 (about six weeks).
  - answer: Priya's 2026 fieldwork on the Isle of May started on 2026-05-11 and ended on 2026-06-15, as confirmed by memory [1] (recorded 2026-06-20), which states she returned on 2026-06-15 after six weeks, having been on the island since 2026-05-11. Memory [2] (recorded earlier) incorrectly predicted an end date of 2026-05-08, but memory [1] supersedes it as the accurate record.
  - judge: Candidate states start date as May 11 instead of May 4, contradicting the gold answer.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(3)
- **priya-10** (temporal) _Did Ines move to Edinburgh before or after Priya first submitted her paper to Marine Ecology Progress Series?_
  - gold: After: the paper was submitted on August 10, 2026 and Ines moved in in September 2026.
  - answer: I don't know because the date of Priya's first submission to the Marine Ecology
  - judge: Candidate abstains instead of providing the required key information.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(7) rank(no-rerank)=Some(4)
- **priya-15** (preference) _What kind of activities does Priya prefer when traveling?_
  - gold: Hiking and quiet nature; she dislikes crowded tourist spots.
  - answer: I don't know because the memories only mention Priya adding Guadarrama to a Christmas activities list, but they do not specify her preferred travel activities in general.
  - judge: Candidate abstains instead of providing the key information.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(16) rank(no-rerank)=Some(19)
