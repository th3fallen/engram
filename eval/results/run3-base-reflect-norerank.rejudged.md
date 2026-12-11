# engram-eval run 2026-12-10 02:51 UTC

- answer mode: `reflect`, consolidate: `false`, llm: `ollama/qwen3:8b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `none`
- db: `eval/results/db/run3/base/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **86.1%** (68/79) |
| abstention | 75.0% (6/8) |
| assistant_experience | 75.0% (9/12) |
| knowledge_update | 83.3% (15/18) |
| multi_hop | 100.0% (9/9) |
| preference | 100.0% (7/7) |
| single_hop | 90.0% (9/10) |
| temporal | 86.7% (13/15) |
| retrieval hit@k (non-abstention) | 87.3% |
| evidence stored at all | 94.4% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 70.4% / 81.7% / 87.3% / 90.1%, 0.586 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 70.4% / 81.7% / 87.3% / 90.1%, 0.586 |
| sessions with no memory events | 0 |
| reflect cited-source hit | 87.3% |
| retain latency mean / p95 | 3113 / 4573 ms |
| recall latency mean / p95 | 9 / 9 ms |
| answer latency mean / p95 | 392 / 676 ms |
| memories / entities / links / observations | 217 / 101 / 364 / 0 |
| memories by kind | {"experience": 14, "observation": 0, "opinion": 0, "world": 203} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 90.0% (18/20) |
| hal | 85.0% (17/20) |
| maya | 73.7% (14/19) |
| priya | 95.0% (19/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 4 |
| extraction_missed | 3 |
| hallucinated_answer | 2 |
| ranked_too_low | 1 |
| retrieval_missed | 1 |

## Failed questions

- **daniel-04** (knowledge_update) _Where is Daniel's second bakery location?_
  - gold: Round Rock (the East Austin option fell through when the landlord backed out).
  - answer: Daniel's second bakery location is planned to be in East Austin, specifically on East Cesar Chavez.
  - judge: Candidate states East Austin as the location, contradicting the gold which states Round Rock and that East Austin fell through.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(3)
- **daniel-08** (knowledge_update) _When did Daniel's second location open?_
  - gold: October 3, 2026 (originally planned for September, delayed by permits).
  - answer: Daniel's second location, Round Rock, opened on 2026-10-01.
  - judge: Date mismatch: candidate says 2026-10-01 but gold says October 3, 2026.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(5) rank(no-rerank)=Some(5)
- **hal-05** (knowledge_update) _How many grandchildren does Hal have?_
  - gold: Three: Owen, Mia and Hazel (born November 14, 2026).
  - answer: The memories do not provide information about how many grandchildren Hal has.
  - judge: Candidate correctly states lack of information, but gold provides the answer so abstaining is incorrect.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(10) rank(no-rerank)=Some(10)
- **hal-16** (assistant_experience) _What did the assistant recommend to keep the woodchuck out of Hal's garden?_
  - gold: A hardware cloth (or welded wire) fence about 3-4 feet tall with the bottom buried about 12 inches deep and bent outward.
  - answer: The assistant recommended spacing plants farther apart, mulching and pruning the lower leaves, or using a more resistant heirloom like Cherokee Purple for the garden next year.
  - judge: Candidate answer provides different recommendations (plant spacing, mulching, pruning, heirloom varieties) instead of the fence solution specified in the gold answer.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-19** (abstention) _What is the name of Hal's son?_
  - gold: Not mentioned: Hal only mentioned a daughter, Rebecca; no son was ever mentioned.
  - answer: The name of Hal's son is Owen.
  - judge: Candidate incorrectly states a son named Owen, contradicting the gold's 'not mentioned' status.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **maya-02** (single_hop) _What breed is Maya's dog?_
  - gold: A border collie mix (two years old when adopted).
  - answer: The breed of Maya's dog, Biscuit, is not explicitly mentioned in the memories.
  - judge: Candidate states it's not mentioned, but gold specifies the breed.
  - cause: `retrieval_missed`; hit@k=Some(false) stored=Some(true) rank(rerank)=None rank(no-rerank)=None
- **maya-11** (temporal) _About how many months after adopting her dog did Maya move to Seattle?_
  - gold: About four and a half months (adopted February 7, moved June 27, 2026); answers of roughly 4-5 months are correct.
  - answer: Maya moved to Seattle approximately 2 months after adopting her dog.
  - judge: Candidate states 2 months, which contradicts the gold's 4.5 months.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(46) rank(no-rerank)=Some(46)
- **maya-15** (assistant_experience) _Which training plan did the assistant recommend for Maya's first half marathon?_
  - gold: The Hal Higdon Novice (Novice 1) 12-week half-marathon plan.
  - answer: The assistant recommended a compressed version of the Hansons Marathon Method beginner plan for Maya's first half marathon.
  - judge: Candidate contradicts gold by recommending a different plan (Hansons instead of Hal Higdon).
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-17** (assistant_experience) _What fish recipe did the assistant suggest to Maya?_
  - gold: Miso-glazed salmon (broiled, served with rice and bok choy).
  - answer: The assistant suggested an easy salmon recipe to Maya.
  - judge: Candidate lacks specific recipe name and details from gold answer.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-18** (abstention) _What is the name of Maya's cat?_
  - gold: Not mentioned: Maya never mentioned having a cat (she has a dog, Biscuit).
  - answer: The name of Maya's cat is Biscuit.
  - judge: Candidate incorrectly states a cat name when gold says it was never mentioned.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **priya-10** (temporal) _Did Ines move to Edinburgh before or after Priya first submitted her paper to Marine Ecology Progress Series?_
  - gold: After: the paper was submitted on August 10, 2026 and Ines moved in in September 2026.
  - answer: Ines moved to Edinburgh before Priya first submitted her paper to Marine Ecology Progress Series.
  - judge: Candidate states 'before' which contradicts the gold's 'after'.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(4) rank(no-rerank)=Some(4)
