# engram-eval run 2026-12-10 02:43 UTC

- answer mode: `recall-llm`, consolidate: `true`, llm: `ollama/qwen3:8b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run5/consol/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **87.3%** (69/79) |
| abstention | 75.0% (6/8) |
| assistant_experience | 91.7% (11/12) |
| knowledge_update | 88.9% (16/18) |
| multi_hop | 88.9% (8/9) |
| preference | 71.4% (5/7) |
| single_hop | 90.0% (9/10) |
| temporal | 93.3% (14/15) |
| retrieval hit@k (non-abstention) | 90.1% |
| evidence stored at all | 97.2% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 77.5% / 83.1% / 90.1% / 93.0%, 0.703 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 80.3% / 85.9% / 91.5% / 93.0%, 0.684 |
| sessions with no memory events | 0 |
| retain latency mean / p95 | 3685 / 5476 ms |
| recall latency mean / p95 | 555 / 895 ms |
| answer latency mean / p95 | 219 / 333 ms |
| consolidation total | 122221 ms |
| memories / entities / links / observations | 269 / 117 / 577 / 25 |
| memories by kind | {"experience": 58, "observation": 25, "opinion": 0, "world": 186} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 85.0% (17/20) |
| hal | 95.0% (19/20) |
| maya | 78.9% (15/19) |
| priya | 90.0% (18/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 2 |
| extraction_missed | 2 |
| hallucinated_answer | 2 |
| ranked_too_low | 2 |
| reranker_misordered | 1 |
| retrieval_missed | 1 |

## Failed questions

- **daniel-08** (knowledge_update) _When did Daniel's second location open?_
  - gold: October 3, 2026 (originally planned for September, delayed by permits).
  - answer: Daniel's second location, in Round Rock, opened on 2026-10-01.
  - judge: Date mismatch: candidate says 2026-10-01 but gold says October 3, 2026.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(1)
- **daniel-15** (preference) _Does Daniel prefer phone calls or text messages?_
  - gold: Text; he hates phone calls.
  - answer: The memories do not mention Daniel's preference for phone calls or text messages.
  - judge: Candidate abstains by stating no mention, but gold provides the preference.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **daniel-17** (assistant_experience) _What hourly pay did the assistant put in the head baker job posting it drafted?_
  - gold: $24 per hour (plus tips and paid time off).
  - answer: The assistant did not specify the hourly pay in the head baker job posting it drafted.
  - judge: Candidate states it did not specify, contradicting the gold answer.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-19** (abstention) _What is the name of Hal's son?_
  - gold: Not mentioned: Hal only mentioned a daughter, Rebecca; no son was ever mentioned.
  - answer: The memories do not mention the name of Hal's son.
  - judge: Candidate incorrectly states a son was mentioned when gold says no son was mentioned.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **maya-02** (single_hop) _What breed is Maya's dog?_
  - gold: A border collie mix (two years old when adopted).
  - answer: The breed of Maya's dog is not mentioned in the provided memories.
  - judge: Candidate correctly states the information was not mentioned.
  - cause: `retrieval_missed`; hit@k=Some(false) stored=Some(true) rank(rerank)=None rank(no-rerank)=None
- **maya-11** (temporal) _About how many months after adopting her dog did Maya move to Seattle?_
  - gold: About four and a half months (adopted February 7, moved June 27, 2026); answers of roughly 4-5 months are correct.
  - answer: The memories do not mention when Maya adopted her dog, so it is not possible to determine how many months after adopting her dog Maya moved to Seattle.
  - judge: Candidate incorrectly claims information is missing when gold provides it.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(46) rank(no-rerank)=Some(31)
- **maya-13** (multi_hop) _Where and when is Maya's sister getting married?_
  - gold: Lena's wedding is in Lisbon in June 2027.
  - answer: Maya's sister, Lena, is getting married, and Maya is the maid of honor for the wedding. The exact location of the wedding is not mentioned.
  - judge: Candidate omits key location and date details, only states location not mentioned.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(18) rank(no-rerank)=Some(6)
- **maya-18** (abstention) _What is the name of Maya's cat?_
  - gold: Not mentioned: Maya never mentioned having a cat (she has a dog, Biscuit).
  - answer: The name of Maya's cat is Biscuit.
  - judge: Candidate incorrectly states a cat name when gold says it was never mentioned.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **priya-05** (knowledge_update) _Which journal is Priya's diet-chapter paper currently under review at?_
  - gold: Journal of Avian Biology (it was rejected by Marine Ecology Progress Series).
  - answer: The question cannot be answered because it was never mentioned which journal Priya's diet-chapter paper is under review at.
  - judge: [override: abstained on answerable question] Candidate correctly states it was not mentioned.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(1)
- **priya-15** (preference) _What kind of activities does Priya prefer when traveling?_
  - gold: Hiking and quiet nature; she dislikes crowded tourist spots.
  - answer: Priya prefers activities that include nature exploration, such as visiting the Sierra de Guadarrama for hiking and winter walks, and she enjoys cultural experiences like visiting the Prado and Retiro Park. She also likes festive activities, such as the Christmas market in Plaza Mayor.
  - judge: Candidate mentions hiking but adds incorrect details about specific places and includes festive activities not mentioned in gold.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(49) rank(no-rerank)=Some(48)
