# engram-eval run 2026-12-10 02:42 UTC

- answer mode: `reflect`, consolidate: `false`, llm: `ollama/qwen3:8b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run5/base/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **87.3%** (69/79) |
| abstention | 87.5% (7/8) |
| assistant_experience | 91.7% (11/12) |
| knowledge_update | 88.9% (16/18) |
| multi_hop | 88.9% (8/9) |
| preference | 71.4% (5/7) |
| single_hop | 90.0% (9/10) |
| temporal | 86.7% (13/15) |
| retrieval hit@k (non-abstention) | 84.5% |
| evidence stored at all | 97.2% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 71.8% / 77.5% / 84.5% / 88.7%, 0.612 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 66.2% / 80.3% / 88.7% / 91.5%, 0.577 |
| sessions with no memory events | 0 |
| reflect cited-source hit | 84.5% |
| retain latency mean / p95 | 3685 / 5476 ms |
| recall latency mean / p95 | 141 / 188 ms |
| answer latency mean / p95 | 560 / 836 ms |
| memories / entities / links / observations | 244 / 117 / 393 / 0 |
| memories by kind | {"experience": 58, "observation": 0, "opinion": 0, "world": 186} |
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
| hallucinated_answer | 1 |
| ranked_too_low | 4 |
| reranker_misordered | 1 |

## Failed questions

- **daniel-08** (knowledge_update) _When did Daniel's second location open?_
  - gold: October 3, 2026 (originally planned for September, delayed by permits).
  - answer: Daniel's second location, Round Rock, opened on 2026-10-01.
  - judge: Date mismatch: candidate says 2026-10-01 but gold says October 3, 2026.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(3)
- **daniel-15** (preference) _Does Daniel prefer phone calls or text messages?_
  - gold: Text; he hates phone calls.
  - answer: The memories provided do not contain any information about Daniel's preference for phone calls or text messages.
  - judge: Candidate correctly states no information was found.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **daniel-17** (assistant_experience) _What hourly pay did the assistant put in the head baker job posting it drafted?_
  - gold: $24 per hour (plus tips and paid time off).
  - answer: The hourly pay for the head baker job posting was not specified in the memories provided.
  - judge: Candidate abstains by stating information was not specified, but gold provides the exact value.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-05** (knowledge_update) _How many grandchildren does Hal have?_
  - gold: Three: Owen, Mia and Hazel (born November 14, 2026).
  - answer: Hal has three grandchildren: Owen, Mia, and an unborn child.
  - judge: Candidate incorrectly states Hazel as unborn, contradicting gold's birth date.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(27) rank(no-rerank)=Some(15)
- **maya-02** (single_hop) _What breed is Maya's dog?_
  - gold: A border collie mix (two years old when adopted).
  - answer: The breed of Maya's dog, Biscuit, is not explicitly mentioned in the provided memories.
  - judge: Candidate states it is not mentioned, which matches gold's absence of explicit mention but gold does provide the breed in the answer.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(47) rank(no-rerank)=None
- **maya-11** (temporal) _About how many months after adopting her dog did Maya move to Seattle?_
  - gold: About four and a half months (adopted February 7, moved June 27, 2026); answers of roughly 4-5 months are correct.
  - answer: Maya moved to Seattle approximately 3 months after adopting her dog.
  - judge: Candidate states 3 months, which contradicts the gold's 4.5 months.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(48) rank(no-rerank)=Some(34)
- **maya-13** (multi_hop) _Where and when is Maya's sister getting married?_
  - gold: Lena's wedding is in Lisbon in June 2027.
  - answer: Maya's sister, Lena, is getting married, and Maya is the maid of honor. The wedding details are not specified in the memories provided.
  - judge: Candidate omits key location and date details, stating 'not specified' instead of providing the required information.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(20) rank(no-rerank)=Some(2)
- **maya-18** (abstention) _What is the name of Maya's cat?_
  - gold: Not mentioned: Maya never mentioned having a cat (she has a dog, Biscuit).
  - answer: Biscuit
  - judge: Candidate incorrectly states 'Biscuit' as the cat's name, but gold states Maya never mentioned a cat (Biscuit is her dog).
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **priya-10** (temporal) _Did Ines move to Edinburgh before or after Priya first submitted her paper to Marine Ecology Progress Series?_
  - gold: After: the paper was submitted on August 10, 2026 and Ines moved in in September 2026.
  - answer: Ines moved to Edinburgh before Priya first submitted her paper to Marine Ecology Progress Series.
  - judge: Candidate states 'before' which contradicts the gold's 'after'.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(3)
- **priya-15** (preference) _What kind of activities does Priya prefer when traveling?_
  - gold: Hiking and quiet nature; she dislikes crowded tourist spots.
  - answer: Priya prefers activities related to her fieldwork, such as studying the foraging behaviour of Atlantic puffins on the Isle of May. She also enjoys learning Spanish, as evidenced by her 200-day Duolingo streak and her intention to work towards speaking Spanish with Ines's family. Additionally, she enjoys outdoor activities like hiking in the Sierra de Guadarrama.
  - judge: Candidate mentions hiking but adds incorrect details about puffins and Duolingo streak which contradict the gold's preference for quiet nature over crowded spots.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(29) rank(no-rerank)=Some(37)
