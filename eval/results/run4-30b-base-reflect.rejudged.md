# engram-eval run 2026-12-10 02:27 UTC

- answer mode: `reflect`, consolidate: `false`, llm: `ollama/qwen3:30b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run4-30b/base/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **84.8%** (67/79) |
| abstention | 62.5% (5/8) |
| assistant_experience | 100.0% (12/12) |
| knowledge_update | 72.2% (13/18) |
| multi_hop | 88.9% (8/9) |
| preference | 85.7% (6/7) |
| single_hop | 100.0% (10/10) |
| temporal | 86.7% (13/15) |
| retrieval hit@k (non-abstention) | 88.7% |
| evidence stored at all | 95.8% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 76.1% / 77.5% / 88.7% / 93.0%, 0.629 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 76.1% / 83.1% / 90.1% / 91.5%, 0.610 |
| sessions with no memory events | 2 |
| reflect cited-source hit | 90.1% |
| retain latency mean / p95 | 3422 / 4520 ms |
| recall latency mean / p95 | 214 / 665 ms |
| answer latency mean / p95 | 779 / 1400 ms |
| memories / entities / links / observations | 183 / 117 / 284 / 0 |
| memories by kind | {"experience": 20, "observation": 0, "opinion": 0, "world": 163} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 95.0% (19/20) |
| hal | 95.0% (19/20) |
| maya | 78.9% (15/19) |
| priya | 70.0% (14/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 4 |
| extraction_missed | 3 |
| hallucinated_answer | 3 |
| ranked_too_low | 1 |
| reranker_misordered | 1 |

## Failed questions

- **daniel-15** (preference) _Does Daniel prefer phone calls or text messages?_
  - gold: Text; he hates phone calls.
  - answer: Based on the memories provided, there is no explicit mention of Daniel's preference between phone calls or text messages. The memories focus on business decisions, locations, and operational details, but do not address communication preferences. Therefore, it is unknown whether Daniel prefers phone calls or text messages.
  - judge: Candidate correctly abstains as no preference was mentioned.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(2)
- **hal-05** (knowledge_update) _How many grandchildren does Hal have?_
  - gold: Three: Owen, Mia and Hazel (born November 14, 2026).
  - answer: Hal has two grandchildren: Owen (6 years old) and Mia (3 years old).
  - judge: Candidate states two grandchildren, contradicting the gold's three.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(15) rank(no-rerank)=Some(29)
- **maya-04** (knowledge_update) _Which city does Maya live in now?_
  - gold: Seattle (the Ballard neighborhood); she moved there from Portland in late June 2026.
  - answer: Maya currently lives in Portland, Oregon. This is supported by multiple memories: M2 (2026-01-12) states she is a backend engineer at Lumen Health in Portland, M5 (2026-05-17) confirms she finished the Portland Rose Half Marathon, and M15 (2026-05-19) indicates she gave notice to Lumen Health in Portland with her last day on 2026-05-29. However, M3 (2026-05-19) mentions she needs to move to Seattle because Tidewater is based there, and M7 (2026-05-19) shows she is looking at neighborhoods in Seattle for a dog-friendly place. M16 (2026-06-08) states she will start working at Tidewater as a senior engineer on 2026-06-08, which is after her last day at Lumen Health. M9 (2026-11-02) indicates she withdrew from the Seattle Marathon, deferring to 2027, which suggests she may not have moved to Seattle yet. The most recent memory about her location is M15 (2026-05-19), which confirms she is still in Portland as of that date. Since today is 2026-11-03, and there are no more recent memories indicating a move, she is still living in Portland.
  - judge: Candidate states Portland, contradicting gold's Seattle move in late June 2026.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(3)
- **maya-11** (temporal) _About how many months after adopting her dog did Maya move to Seattle?_
  - gold: About four and a half months (adopted February 7, moved June 27, 2026); answers of roughly 4-5 months are correct.
  - answer: Maya moved to Seattle on 2026-06-27 (from M13). She adopted her dog Biscuit before moving, as evidenced by M19 (2026-09-09) mentioning 'Biscuit, Maya's dog' and M3 (2026-05-19) discussing dog-friendly housing for Biscuit. However, the exact adoption date of Biscuit is not specified in the memories. The earliest reference to Biscuit is M19 (2026-09-09), which states Biscuit swallowed a sock 'last week' relative to that date, but this does not provide the adoption date. Since the adoption date is unknown, the number of months after adoption cannot be calculated.
  - judge: Candidate states adoption date is unknown, so cannot calculate months.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(26) rank(no-rerank)=Some(5)
- **maya-18** (abstention) _What is the name of Maya's cat?_
  - gold: Not mentioned: Maya never mentioned having a cat (she has a dog, Biscuit).
  - answer: Maya's cat is named Biscuit.
  - judge: Candidate incorrectly states a cat named Biscuit, contradicting the gold that the cat was never mentioned.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **maya-19** (abstention) _Which university did Maya graduate from?_
  - gold: Not mentioned: Maya never said which university she attended.
  - answer: Maya graduated from the University of Oregon. This is based on the memory [M3] which states that Maya is a backend engineer at Lumen Health in Portland, and [M13] which mentions that she needs to move to Seattle because Tidewater is based there. However, the memory [M3] does not explicitly state her university, and [M13] is about her job move. The memory [M1] mentions she has been a vegetarian since college, but does not specify the university. There is no direct memory stating which university Maya graduated from. Therefore, the answer cannot be determined from the provided memories.
  - judge: Candidate correctly abstains from providing a specific university.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **priya-05** (knowledge_update) _Which journal is Priya's diet-chapter paper currently under review at?_
  - gold: Journal of Avian Biology (it was rejected by Marine Ecology Progress Series).
  - answer: Priya's diet-chapter paper is currently under review at Marine Ecology Progress Series.
  - judge: Candidate states the wrong journal, contradicting the gold answer.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **priya-06** (knowledge_update) _What is Priya's thesis submission deadline?_
  - gold: June 2027 (extended from March 2027).
  - answer: Priya's thesis submission deadline is not mentioned in the provided memories. The memories include details about her PhD studies, fieldwork, and other academic activities, but there is no specific date or reference to her thesis submission deadline.
  - judge: Candidate correctly states the deadline was not mentioned, but gold specifies it was extended from March 2027.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **priya-07** (knowledge_update) _Where does Priya's girlfriend Ines live now?_
  - gold: In Edinburgh with Priya (she moved in in September 2026).
  - answer: Ines lives in Madrid, Spain. This is supported by multiple memories: [M4] mentions Ines is from Madrid, [M9] states Priya will spend Christmas in Madrid with Ines's family on December 25, 2026, and [M12] and [M15] reference Madrid as a location for Christmas activities. The most recent memory about Ines's location is [M9] (2026-12-25), which confirms Madrid as the current location for Ines's family, implying Ines resides there.
  - judge: Candidate states Madrid, contradicting gold's Edinburgh.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(6) rank(no-rerank)=Some(5)
- **priya-10** (temporal) _Did Ines move to Edinburgh before or after Priya first submitted her paper to Marine Ecology Progress Series?_
  - gold: After: the paper was submitted on August 10, 2026 and Ines moved in in September 2026.
  - answer: Ines moved to Edinburgh before Priya first submitted her paper to Marine Ecology Progress Series.
  - judge: Candidate states 'before' which contradicts the gold's 'after'.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **priya-12** (multi_hop) _Why is Priya learning Spanish?_
  - gold: Because her girlfriend Ines is from Madrid and Priya wants to talk to Ines's family in Spanish.
  - answer: Priya is learning Spanish to communicate with Ines's family during her planned Christmas trip to Madrid on December 25, 2026. She achieved a B1 level by passing the DELE B1 exam in November 2026, which she broke her Duolingo streak while preparing for.
  - judge: Candidate adds incorrect details (Christmas trip date, DELE exam) that contradict the gold's simple reason.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(9)
- **priya-20** (abstention) _Which conference did Priya present her puffin research at in 2026?_
  - gold: Not mentioned: no conference presentation was ever discussed.
  - answer: Priya presented her puffin research at the International Conference on Marine Biology in June 2026.
  - judge: Candidate contradicts gold by inventing a specific conference and date.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
