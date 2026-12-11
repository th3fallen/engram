# engram-eval run 2026-12-10 02:21 UTC

- answer mode: `recall-llm`, consolidate: `false`, llm: `ollama/qwen3:30b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run4-30b/base/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **78.5%** (62/79) |
| abstention | 100.0% (8/8) |
| assistant_experience | 75.0% (9/12) |
| knowledge_update | 72.2% (13/18) |
| multi_hop | 77.8% (7/9) |
| preference | 85.7% (6/7) |
| single_hop | 90.0% (9/10) |
| temporal | 66.7% (10/15) |
| retrieval hit@k (non-abstention) | 87.3% |
| evidence stored at all | 95.8% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 74.6% / 77.5% / 87.3% / 93.0%, 0.628 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 76.1% / 83.1% / 90.1% / 91.5%, 0.626 |
| sessions with no memory events | 2 |
| retain latency mean / p95 | 3422 / 4520 ms |
| recall latency mean / p95 | 208 / 655 ms |
| answer latency mean / p95 | 2974 / 8949 ms |
| memories / entities / links / observations | 183 / 117 / 284 / 0 |
| memories by kind | {"experience": 20, "observation": 0, "opinion": 0, "world": 163} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 85.0% (17/20) |
| hal | 75.0% (15/20) |
| maya | 78.9% (15/19) |
| priya | 75.0% (15/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 8 |
| extraction_missed | 3 |
| ranked_too_low | 2 |
| reranker_misordered | 4 |

## Failed questions

- **daniel-12** (multi_hop) _Who runs Daniel's Round Rock location, and where did she work before joining Crumb & Co.?_
  - gold: Sofia Ramirez; she previously ran the pastry program at a hotel in San Antonio.
  - answer: Sofia runs Daniel's Round Rock location as manager and head baker, as decided by Daniel in a chat on 2026-08-30. The memories do not contain information about where Sofia worked before joining Crumb & Co.
  - judge: Candidate omits key info about prior work location and incorrectly states no information exists.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(30) rank(no-rerank)=Some(37)
- **daniel-15** (preference) _Does Daniel prefer phone calls or text messages?_
  - gold: Text; he hates phone calls.
  - answer: I don't know because it was never mentioned in the memories. The memories contain no information about Daniel's preference for phone calls or text messages.
  - judge: [override: abstained on answerable question] Candidate correctly states it was not mentioned.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(2)
- **daniel-18** (assistant_experience) _Which second-location option did the assistant originally lean towards, and was it the one Daniel ended up with?_
  - gold: The assistant leaned towards East Austin for foot traffic, but Daniel ended up in Round Rock because the East Austin landlord backed out.
  - answer: The assistant's lean towards a location was not mentioned in the memories. Daniel ended up with the Round Rock location, as confirmed by memory [7] (recorded 2026-08-30).
  - judge: Candidate omits the key information about the assistant's original lean towards East Austin.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **hal-05** (knowledge_update) _How many grandchildren does Hal have?_
  - gold: Three: Owen, Mia and Hazel (born November 14, 2026).
  - answer: Hal has two grandchildren: Owen (6 years old) and Mia (3 years old), as stated in memory [1] recorded on 2026-03-02. No other memories mention additional grandchildren.
  - judge: Candidate states two grandchildren, contradicting the gold's three.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(15) rank(no-rerank)=Some(29)
- **hal-07** (temporal) _When was Hal's newest grandchild born?_
  - gold: November 14, 2026 (Hazel).
  - answer: I don't know because the memories do not specify the exact birth date of Mia, the youngest grandchild (who is 3 years old as of 2026-03-02), and the new baby due in November 2026 has not been born yet.
  - judge: Candidate incorrectly states the new baby has not been born yet, contradicting the gold's specified birth date.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(13) rank(no-rerank)=Some(2)
- **hal-10** (temporal) _Which came first: Hal buying his new car or the Nova Scotia trip?_
  - gold: Buying the car (July 9, 2026) came before the Nova Scotia trip (August 10-20, 2026).
  - answer: The memory does not mention Hal buying a new car; it only states he sold a Subaru on 2026-07-10. Therefore, I don't know which came first because the event of buying a new car was never mentioned.
  - judge: Candidate incorrectly states car purchase wasn't mentioned when gold specifies it was on July 9, 2026.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(11) rank(no-rerank)=Some(5)
- **hal-11** (multi_hop) _Which of the tomato varieties the assistant recommended did well, and which did poorly?_
  - gold: Sungold did very well; Brandywine did poorly because it got blight.
  - answer: The assistant recommended Cherokee Purple, but the memories do not provide information about its performance. Therefore, it is unknown whether it did well or poorly.
  - judge: Candidate incorrectly identifies Cherokee Purple instead of the correct varieties mentioned in the gold answer.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(2)
- **hal-16** (assistant_experience) _What did the assistant recommend to keep the woodchuck out of Hal's garden?_
  - gold: A hardware cloth (or welded wire) fence about 3-4 feet tall with the bottom buried about 12 inches deep and bent outward.
  - answer: I don't know because it was never mentioned in the memories. The memories describe Hal's plans (e.g., getting hardware cloth) but do not record any recommendation made by the assistant.
  - judge: Candidate abstains instead of providing the key information.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(7) rank(no-rerank)=Some(2)
- **maya-02** (single_hop) _What breed is Maya's dog?_
  - gold: A border collie mix (two years old when adopted).
  - answer: I don't know the breed of Maya's dog because the memories only mention that Maya has a dog named Biscuit who is 45 pounds, but never specify the breed.
  - judge: Candidate abstains instead of providing the breed as required.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(17) rank(no-rerank)=Some(8)
- **maya-04** (knowledge_update) _Which city does Maya live in now?_
  - gold: Seattle (the Ballard neighborhood); she moved there from Portland in late June 2026.
  - answer: Maya is a backend engineer at Lumen Health in Portland (from memory [2], recorded 2026-01-12), and there is no memory indicating she has moved to Seattle despite planning to (memories [3] and [7] recorded 2026-05-19). The most recent memory [9] (recorded 2026-11-02) about withdrawing from the Seattle Marathon does not state she now lives in Seattle. Thus, she still lives in Portland.
  - judge: Candidate contradicts gold by stating she still lives in Portland, while gold states she moved to Seattle in late June 2026.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(3)
- **maya-11** (temporal) _About how many months after adopting her dog did Maya move to Seattle?_
  - gold: About four and a half months (adopted February 7, moved June 27, 2026); answers of roughly 4-5 months are correct.
  - answer: I don't know because the adoption date of Maya's dog was never mentioned in the memories.
  - judge: Candidate incorrectly claims adoption date was never mentioned when it was provided in the gold answer.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(26) rank(no-rerank)=Some(5)
- **maya-15** (assistant_experience) _Which training plan did the assistant recommend for Maya's first half marathon?_
  - gold: The Hal Higdon Novice (Novice 1) 12-week half-marathon plan.
  - answer: I don't know because it was never mentioned that the assistant recommended a training plan for Maya's first half marathon. The memories state Maya decided to follow the Hal Higdon Novice 1 plan (memories [1] and [3]), but do not attribute this decision to the assistant's recommendation.
  - judge: Candidate correctly abstains but the gold answer states the recommendation was made.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **priya-05** (knowledge_update) _Which journal is Priya's diet-chapter paper currently under review at?_
  - gold: Journal of Avian Biology (it was rejected by Marine Ecology Progress Series).
  - answer: Marine Ecology Progress Series. Priya submitted her paper including a diet chapter to this journal on 2026-08-11, and it remains under review as no later rejection or acceptance was recorded.
  - judge: Candidate states Marine Ecology Progress Series, but gold states it was rejected by that journal and now under review at Journal of Avian Biology.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **priya-06** (knowledge_update) _What is Priya's thesis submission deadline?_
  - gold: June 2027 (extended from March 2027).
  - answer: The memories do not mention Priya's thesis submission deadline. None of the provided memories reference a thesis or its deadline, only her PhD status and other unrelated events.
  - judge: Candidate correctly states the information was not mentioned, but gold specifies a deadline so abstaining is incorrect here.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **priya-07** (knowledge_update) _Where does Priya's girlfriend Ines live now?_
  - gold: In Edinburgh with Priya (she moved in in September 2026).
  - answer: I don't know because the memories only state that Ines is "from Madrid" (memory [4]), but don't explicitly state where she lives now. Memory [9] mentions spending Christmas in Madrid with Ines's family, but doesn't confirm Ines currently lives there.
  - judge: Candidate abstains instead of providing the correct location.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(6) rank(no-rerank)=Some(5)
- **priya-09** (temporal) _When did Priya's 2026 fieldwork on the Isle of May start and end?_
  - gold: From May 4 to June 15, 2026 (about six weeks).
  - answer: Priya's 2026 fieldwork on the Isle of May started on 2026-05-11 and ended on 2026-06-15, as confirmed by the most recent memory (recorded 2026-06-20) which states she returned on 2026-06-15 after six weeks away, having been away since 2026-05-11. This corrects an earlier prediction (memory [1]) that incorrectly stated a start on 2026-05-04 and end on 2026-05-08.
  - judge: The candidate states a different start date (May 11 vs May 4) and end date (June 15 matches but start is wrong), contradicting the gold answer.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(5)
- **priya-10** (temporal) _Did Ines move to Edinburgh before or after Priya first submitted her paper to Marine Ecology Progress Series?_
  - gold: After: the paper was submitted on August 10, 2026 and Ines moved in in September 2026.
  - answer: Ines moved to Edinburgh before 2026-04-28, as memory [4] (recorded 2026-04-28) indicates she was already in Edinburgh and not thrilled about Priya's upcoming fieldwork. The paper submission occurred on 2026-08-11, so Ines moved before this date.
  - judge: Candidate states Ines moved before August 2026, contradicting gold's 'after' (September 2026).
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
