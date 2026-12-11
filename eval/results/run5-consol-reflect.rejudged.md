# engram-eval run 2026-12-10 02:47 UTC

- answer mode: `reflect`, consolidate: `false`, llm: `ollama/qwen3:8b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run5/consol/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **89.9%** (71/79) |
| abstention | 100.0% (8/8) |
| assistant_experience | 91.7% (11/12) |
| knowledge_update | 94.4% (17/18) |
| multi_hop | 100.0% (9/9) |
| preference | 71.4% (5/7) |
| single_hop | 90.0% (9/10) |
| temporal | 80.0% (12/15) |
| retrieval hit@k (non-abstention) | 90.1% |
| evidence stored at all | 97.2% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 78.9% / 83.1% / 90.1% / 93.0%, 0.704 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 80.3% / 85.9% / 91.5% / 93.0%, 0.682 |
| sessions with no memory events | 0 |
| reflect cited-source hit | 90.1% |
| retain latency mean / p95 | 3685 / 5476 ms |
| recall latency mean / p95 | 556 / 990 ms |
| answer latency mean / p95 | 977 / 1470 ms |
| memories / entities / links / observations | 269 / 117 / 577 / 25 |
| memories by kind | {"experience": 58, "observation": 25, "opinion": 0, "world": 186} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 85.0% (17/20) |
| hal | 100.0% (20/20) |
| maya | 89.5% (17/19) |
| priya | 85.0% (17/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 3 |
| extraction_missed | 2 |
| ranked_too_low | 2 |
| retrieval_missed | 1 |

## Failed questions

- **daniel-08** (knowledge_update) _When did Daniel's second location open?_
  - gold: October 3, 2026 (originally planned for September, delayed by permits).
  - answer: Daniel's second location, Round Rock, opened on 2026-10-01.
  - judge: Date mismatch: candidate says 2026-10-01 but gold says October 3, 2026.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(1)
- **daniel-15** (preference) _Does Daniel prefer phone calls or text messages?_
  - gold: Text; he hates phone calls.
  - answer: The memories do not provide information about Daniel's preference for phone calls or text messages.
  - judge: Candidate abstains when gold provides clear preference.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **daniel-17** (assistant_experience) _What hourly pay did the assistant put in the head baker job posting it drafted?_
  - gold: $24 per hour (plus tips and paid time off).
  - answer: The hourly pay for the head baker job posting is not mentioned in the provided memories.
  - judge: Candidate abstains by stating information was not mentioned, but gold answer provides it.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-02** (single_hop) _What breed is Maya's dog?_
  - gold: A border collie mix (two years old when adopted).
  - answer: The breed of Maya's dog, Biscuit, is not specified in the memories.
  - judge: Candidate states the breed is not specified, contradicting the gold answer.
  - cause: `retrieval_missed`; hit@k=Some(false) stored=Some(true) rank(rerank)=None rank(no-rerank)=None
- **maya-11** (temporal) _About how many months after adopting her dog did Maya move to Seattle?_
  - gold: About four and a half months (adopted February 7, moved June 27, 2026); answers of roughly 4-5 months are correct.
  - answer: Maya moved to Seattle approximately 6 months after adopting her dog.
  - judge: Candidate states 6 months, which contradicts the gold's 4.5 months.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(46) rank(no-rerank)=Some(31)
- **priya-10** (temporal) _Did Ines move to Edinburgh before or after Priya first submitted her paper to Marine Ecology Progress Series?_
  - gold: After: the paper was submitted on August 10, 2026 and Ines moved in in September 2026.
  - answer: Ines moved to Edinburgh in September 2026, which is before Priya submitted her first paper to Marine Ecology Progress Series on 2026-08-10.
  - judge: Candidate states Ines moved before submission, contradicting gold's 'after'
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(2)
- **priya-11** (temporal) _Which Spanish exam did Priya pass, and when did she get the result?_
  - gold: The DELE B1, in November 2026.
  - answer: Priya passed the DELE B1 exam this month.
  - judge: Candidate lacks the specific month and year, only states 'this month' which is not the same as November 2026.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **priya-15** (preference) _What kind of activities does Priya prefer when traveling?_
  - gold: Hiking and quiet nature; she dislikes crowded tourist spots.
  - answer: Priya prefers activities that involve nature and cultural experiences, such as visiting the Sierra de Guadarrama, exploring the Prado and Retiro Park, and attending the Christmas market in Plaza Mayor. She also enjoys learning Spanish for personal reasons and aims to improve her language skills to communicate with Ines's family.
  - judge: Candidate mentions nature but adds specific locations and cultural activities not in gold, and invents dislikes (crowded spots) as preferences.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(49) rank(no-rerank)=Some(48)
