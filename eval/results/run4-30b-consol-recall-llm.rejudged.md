# engram-eval run 2026-12-10 02:29 UTC

- answer mode: `recall-llm`, consolidate: `true`, llm: `ollama/qwen3:30b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run4-30b/consol/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **77.2%** (61/79) |
| abstention | 100.0% (8/8) |
| assistant_experience | 66.7% (8/12) |
| knowledge_update | 72.2% (13/18) |
| multi_hop | 77.8% (7/9) |
| preference | 71.4% (5/7) |
| single_hop | 90.0% (9/10) |
| temporal | 73.3% (11/15) |
| retrieval hit@k (non-abstention) | 85.9% |
| evidence stored at all | 95.8% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 80.3% / 83.1% / 85.9% / 93.0%, 0.698 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 83.1% / 84.5% / 88.7% / 91.5%, 0.653 |
| sessions with no memory events | 2 |
| retain latency mean / p95 | 3422 / 4520 ms |
| recall latency mean / p95 | 318 / 726 ms |
| answer latency mean / p95 | 3075 / 8465 ms |
| consolidation total | 50049 ms |
| memories / entities / links / observations | 205 / 117 / 386 / 22 |
| memories by kind | {"experience": 20, "observation": 22, "opinion": 0, "world": 163} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 85.0% (17/20) |
| hal | 80.0% (16/20) |
| maya | 78.9% (15/19) |
| priya | 65.0% (13/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 9 |
| extraction_missed | 3 |
| ranked_too_low | 2 |
| reranker_misordered | 4 |

## Failed questions

- **daniel-12** (multi_hop) _Who runs Daniel's Round Rock location, and where did she work before joining Crumb & Co.?_
  - gold: Sofia Ramirez; she previously ran the pastry program at a hotel in San Antonio.
  - answer: Sofia Ramirez runs Daniel's Round Rock location as manager and head baker. Her previous workplace is not mentioned in the memories.
  - judge: Candidate omits key info about previous workplace.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(27) rank(no-rerank)=Some(23)
- **daniel-15** (preference) _Does Daniel prefer phone calls or text messages?_
  - gold: Text; he hates phone calls.
  - answer: I don't know because it was never mentioned in the memories.
  - judge: Candidate abstains but gold has answer.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(3)
- **daniel-18** (assistant_experience) _Which second-location option did the assistant originally lean towards, and was it the one Daniel ended up with?_
  - gold: The assistant leaned towards East Austin for foot traffic, but Daniel ended up in Round Rock because the East Austin landlord backed out.
  - answer: I don't know because the assistant's lean on the location was never mentioned in the memories. Daniel ended up choosing Round Rock, as recorded in memory [7], but the assistant's preference was not documented.
  - judge: Candidate abstains instead of providing key info.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **hal-05** (knowledge_update) _How many grandchildren does Hal have?_
  - gold: Three: Owen, Mia and Hazel (born November 14, 2026).
  - answer: Hal has two grandchildren: Owen (6 years old) and Mia (3 years old), as stated in memory [1] recorded on 2026-03-02.
  - judge: Candidate states two grandchildren, contradicting the gold's three.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(15) rank(no-rerank)=Some(1)
- **hal-07** (temporal) _When was Hal's newest grandchild born?_
  - gold: November 14, 2026 (Hazel).
  - answer: The exact birth date of Mia, Hal's newest grandchild, was not mentioned in the memories. Only her age (3 years old) at the time of the memory recording (2026-03-02) was provided, but not the specific date.
  - judge: Candidate states information was not mentioned, but gold provides the date.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(11) rank(no-rerank)=Some(2)
- **hal-11** (multi_hop) _Which of the tomato varieties the assistant recommended did well, and which did poorly?_
  - gold: Sungold did very well; Brandywine did poorly because it got blight.
  - answer: The assistant recommended Cherokee Purple for next year, but it was not planted this year. Therefore, its performance is unknown, and we cannot determine which recommended variety did well or poorly.
  - judge: Candidate does not mention Sungold or Brandywine, and incorrectly states performance is unknown for all varieties.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(1)
- **hal-16** (assistant_experience) _What did the assistant recommend to keep the woodchuck out of Hal's garden?_
  - gold: A hardware cloth (or welded wire) fence about 3-4 feet tall with the bottom buried about 12 inches deep and bent outward.
  - answer: I don't know because it was never mentioned in the memories. The memories only state Hal's plan to get hardware cloth (memory [8]), but there is no record of the assistant making a recommendation.
  - judge: Candidate abstains by stating it was never mentioned, but gold answer explicitly provides the recommendation.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(8) rank(no-rerank)=Some(3)
- **maya-02** (single_hop) _What breed is Maya's dog?_
  - gold: A border collie mix (two years old when adopted).
  - answer: I don't know the breed of Maya's dog because it was never mentioned in the memories. The memories only refer to the dog as "Biscuit" but don't specify the breed.
  - judge: Candidate abstains by stating it does not know, but gold answer provides the breed.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(20) rank(no-rerank)=Some(30)
- **maya-04** (knowledge_update) _Which city does Maya live in now?_
  - gold: Seattle (the Ballard neighborhood); she moved there from Portland in late June 2026.
  - answer: Maya lives in Portland, as confirmed by memories [2] (recorded 2026-01-12) and [5] (recorded 2026-04-20), which state she is a backend engineer at Lumen Health in Portland. No memory indicates she has moved to Seattle, despite plans mentioned in [3] and [7] (both recorded 2026-05-19). The recent withdrawal from the Seattle Marathon in [9] (recorded 2026-11-02) does not specify her current residence.
  - judge: Candidate states Portland, contradicting gold's Seattle.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(1)
- **maya-11** (temporal) _About how many months after adopting her dog did Maya move to Seattle?_
  - gold: About four and a half months (adopted February 7, moved June 27, 2026); answers of roughly 4-5 months are correct.
  - answer: I don't know because the memories don't mention when Maya adopted her dog Biscuit. The memories only reference Biscuit as the dog she's looking for a place for, but don't provide an adoption date.
  - judge: Candidate abstains instead of providing the required key information.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(22) rank(no-rerank)=Some(8)
- **maya-15** (assistant_experience) _Which training plan did the assistant recommend for Maya's first half marathon?_
  - gold: The Hal Higdon Novice (Novice 1) 12-week half-marathon plan.
  - answer: I don't know because the assistant's recommendation for the half marathon training plan was never mentioned in the memories. The memories show Maya decided to follow the Hal Higdon Novice 1 plan, but the assistant did not recommend it for the half marathon.
  - judge: Candidate correctly states the recommendation was not mentioned, but the question asks for the assistant's recommendation, not Maya's decision.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(3)
- **priya-05** (knowledge_update) _Which journal is Priya's diet-chapter paper currently under review at?_
  - gold: Journal of Avian Biology (it was rejected by Marine Ecology Progress Series).
  - answer: Marine Ecology Progress Series
  - judge: Candidate states the rejected journal instead of the current one under review.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **priya-06** (knowledge_update) _What is Priya's thesis submission deadline?_
  - gold: June 2027 (extended from March 2027).
  - answer: I don't know because Priya's thesis submission deadline was never mentioned in any of the memories.
  - judge: Candidate abstains but gold provides specific deadline.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **priya-07** (knowledge_update) _Where does Priya's girlfriend Ines live now?_
  - gold: In Edinburgh with Priya (she moved in in September 2026).
  - answer: The memories state that "Ines is from Madrid" (memory [3]), but this refers to her origin, not her current residence. There is no memory that specifies where Ines lives now. I don't know because it was never mentioned.
  - judge: Candidate incorrectly states information was not mentioned when gold specifies current residence.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(6) rank(no-rerank)=Some(5)
- **priya-09** (temporal) _When did Priya's 2026 fieldwork on the Isle of May start and end?_
  - gold: From May 4 to June 15, 2026 (about six weeks).
  - answer: Priya's 2026 fieldwork on the Isle of May started on 2026-05-11 and ended on 2026-06-15, as confirmed by the most recent memory (recorded 2026-06-20) which states she returned after six weeks having been away since 2026-05-11.
  - judge: Candidate states start date as May 11 instead of May 4, contradicting the gold answer.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(2)
- **priya-10** (temporal) _Did Ines move to Edinburgh before or after Priya first submitted her paper to Marine Ecology Progress Series?_
  - gold: After: the paper was submitted on August 10, 2026 and Ines moved in in September 2026.
  - answer: Ines moved to Edinburgh before 2026-04-28, as memory [4] (recorded 2026-04-28) indicates she was already in Edinburgh and not thrilled about Priya's upcoming fieldwork. The paper submission occurred on 2026-08-11, so Ines moved before this date.
  - judge: Candidate states Ines moved before August 11, 2026, contradicting the gold's 'after' (September 2026).
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **priya-15** (preference) _What kind of activities does Priya prefer when traveling?_
  - gold: Hiking and quiet nature; she dislikes crowded tourist spots.
  - answer: I don't know because it was never mentioned in the memories.
  - judge: Candidate abstains but gold has answer.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(11) rank(no-rerank)=Some(10)
- **priya-18** (assistant_experience) _Where did the assistant suggest Priya go hiking near Madrid?_
  - gold: The Sierra de Guadarrama (Penalara trails, with Cercedilla as a base).
  - answer: I don't know because the memories do not indicate that the assistant suggested hiking near Madrid to Priya. The recommendations in memories [1] and [2] were made to the user (not Priya) for the user to visit Madrid during Christmas.
  - judge: Candidate abstains instead of providing the correct location.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
