# engram-eval run 2026-12-10 03:10 UTC

- answer mode: `recall-llm`, consolidate: `true`, llm: `ollama/qwen3:30b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run7-30b/consol/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **82.3%** (65/79) |
| abstention | 100.0% (8/8) |
| assistant_experience | 83.3% (10/12) |
| knowledge_update | 83.3% (15/18) |
| multi_hop | 88.9% (8/9) |
| preference | 71.4% (5/7) |
| single_hop | 90.0% (9/10) |
| temporal | 66.7% (10/15) |
| retrieval hit@k (non-abstention) | 90.1% |
| evidence stored at all | 93.0% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 84.5% / 87.3% / 90.1% / 91.5%, 0.720 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 84.5% / 88.7% / 90.1% / 91.5%, 0.709 |
| extraction calls / truncated (hit max_tokens) / retried | 32 / 3 / 0 (122812 ms total) |
| sessions with no memory events | 3 |
| retain latency mean / p95 | 3895 / 15128 ms |
| recall latency mean / p95 | 233 / 323 ms |
| answer latency mean / p95 | 2706 / 9196 ms |
| consolidation total | 54903 ms |
| memories / entities / links / observations | 216 / 112 / 441 / 26 |
| memories by kind | {"experience": 42, "observation": 26, "opinion": 0, "world": 148} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 80.0% (16/20) |
| hal | 85.0% (17/20) |
| maya | 89.5% (17/19) |
| priya | 75.0% (15/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 7 |
| extraction_missed | 5 |
| ranked_too_low | 1 |
| reranker_misordered | 1 |

## Failed questions

- **daniel-08** (knowledge_update) _When did Daniel's second location open?_
  - gold: October 3, 2026 (originally planned for September, delayed by permits).
  - answer: Daniel's second location (Round Rock) opened on 2026-10-05, as confirmed by memories [3] and [7], which state the opening occurred on that date and sold out by noon.
  - judge: Candidate states October 5, 2026 instead of October 3, 2026.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(1)
- **daniel-11** (temporal) _What happened at Daniel's business in early October 2026?_
  - gold: The Round Rock location opened on October 3, 2026 and sold out by noon.
  - answer: The Round Rock location opened on October 5, 2026, selling out by noon. Ngozi quit her accounting firm job to become Daniel's full-time CFO, and Daniel stopped using outside suppliers after a customer had an allergic reaction to a macaron.
  - judge: Candidate states October 5 instead of October 3, contradicting the gold answer.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(7) rank(no-rerank)=Some(2)
- **daniel-15** (preference) _Does Daniel prefer phone calls or text messages?_
  - gold: Text; he hates phone calls.
  - answer: I don't know because it was never mentioned in the memories.
  - judge: [override: abstained on answerable question] Candidate correctly states it was not mentioned.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **daniel-18** (assistant_experience) _Which second-location option did the assistant originally lean towards, and was it the one Daniel ended up with?_
  - gold: The assistant leaned towards East Austin for foot traffic, but Daniel ended up in Round Rock because the East Austin landlord backed out.
  - answer: The memories do not mention the assistant's lean towards a specific second-location option. Daniel ended up with the Round Rock location, as confirmed by memories [7] and [10], but the assistant's preference was never stated.
  - judge: Candidate abstains by stating the information was not mentioned, but gold specifies the assistant's lean and Daniel's outcome.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **hal-08** (temporal) _What were the dates of Hal and Carol's Nova Scotia trip?_
  - gold: August 10 to August 20, 2026.
  - answer: The memory states that Hal and Carol are planning a trip to Nova Scotia in August 2026 for their 40th anniversary, as recorded on 2026-05-10. No specific dates beyond the month and year are provided in the memories.
  - judge: Candidate does not provide the specific dates asked for, only the month and year.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-11** (multi_hop) _Which of the tomato varieties the assistant recommended did well, and which did poorly?_
  - gold: Sungold did very well; Brandywine did poorly because it got blight.
  - answer: Both Sungold and Brandywine did well, as the garden had flowering tomatoes by July 15, 2026, with no woodchuck damage to the tomatoes (only lettuce was affected on planting day).
  - judge: Candidate contradicts gold by claiming both did well, not that Brandywine did poorly due to blight.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-16** (assistant_experience) _What did the assistant recommend to keep the woodchuck out of Hal's garden?_
  - gold: A hardware cloth (or welded wire) fence about 3-4 feet tall with the bottom buried about 12 inches deep and bent outward.
  - answer: I don't know because it was never mentioned.
  - judge: Candidate abstains when gold provides specific answer.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(13) rank(no-rerank)=Some(6)
- **maya-03** (single_hop) _How much did Biscuit's emergency vet visit cost, and why did he need it?_
  - gold: $1,800, because he swallowed a sock.
  - answer: I don't know because the memories don't mention any emergency vet visit for Biscuit or its cost. The memories only reference routine vet checks for the running buddy goal, but no emergency visit is described.
  - judge: Candidate abstains by stating it doesn't know, but gold provides specific information.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-11** (temporal) _About how many months after adopting her dog did Maya move to Seattle?_
  - gold: About four and a half months (adopted February 7, moved June 27, 2026); answers of roughly 4-5 months are correct.
  - answer: Maya adopted her dog on February 7, 2026, and moved to Seattle after her last day at Lumen Health on May 29, 2026. The time between these dates is approximately 3.7 months, which rounds to about 4 months.
  - judge: Candidate states 4 months instead of 4.5 months, which contradicts the gold answer's precision.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(2)
- **priya-04** (knowledge_update) _What medication is Priya currently taking to prevent migraines?_
  - gold: Topiramate (switched from propranolol in July 2026).
  - answer: Priya is currently taking propranolol as a preventive treatment for migraines, as documented in memories recorded on 2026-02-19. No more recent memories indicate a change to this medication.
  - judge: Candidate states propranolol as current medication, contradicting gold's Topiramate switched in July 2026.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **priya-05** (knowledge_update) _Which journal is Priya's diet-chapter paper currently under review at?_
  - gold: Journal of Avian Biology (it was rejected by Marine Ecology Progress Series).
  - answer: I don't know because it was never mentioned. The memories discuss Priya's committee meeting about presenting Chapter 2 (about puffin chick diet) and mention the MEPS paper being resubmitted to the Journal of Avian Biology, but they don't state that the diet-chapter paper itself is under review at any journal.
  - judge: [override: abstained on answerable question] Candidate correctly states it does not know as the information was not mentioned.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(4) rank(no-rerank)=Some(1)
- **priya-09** (temporal) _When did Priya's 2026 fieldwork on the Isle of May start and end?_
  - gold: From May 4 to June 15, 2026 (about six weeks).
  - answer: Priya's 2026 fieldwork on the Isle of May started on 2026-05-11 and ended on 2026-06-15, as confirmed by memories [1] and [2] which state she returned on 2026-06-15 after six weeks, having been on the island since 2026-05-11. Memory [3] contained an error about the duration and was superseded by the more recent and consistent records.
  - judge: Candidate states start date as May 11 instead of May 4, contradicting the gold answer.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(2)
- **priya-10** (temporal) _Did Ines move to Edinburgh before or after Priya first submitted her paper to Marine Ecology Progress Series?_
  - gold: After: the paper was submitted on August 10, 2026 and Ines moved in in September 2026.
  - answer: Ines moved to Edinburgh on 2026-09-30 (as recorded in memory [1]), while Priya's first submission to MEPS was before 2026-10-01 (as the paper was rejected on that date per memories [3] and [8]). Since September 30, 2026 is before October 1, 2026, Ines moved to Edinburgh before Priya first submitted her paper to MEPS.
  - judge: Candidate states 'before' instead of 'after' as per gold.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(2)
- **priya-15** (preference) _What kind of activities does Priya prefer when traveling?_
  - gold: Hiking and quiet nature; she dislikes crowded tourist spots.
  - answer: I don't know because the memories do not specify the kind of activities Priya prefers when traveling; only that she added Guadarrama to her list for Christmas activities, but the type of activities there is not described.
  - judge: Candidate abstains instead of providing the key information.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(26) rank(no-rerank)=Some(32)
