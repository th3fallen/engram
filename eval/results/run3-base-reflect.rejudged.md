# engram-eval run 2026-12-10 02:14 UTC

- answer mode: `reflect`, consolidate: `false`, llm: `ollama/qwen3:8b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run3/base/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **86.1%** (68/79) |
| abstention | 87.5% (7/8) |
| assistant_experience | 66.7% (8/12) |
| knowledge_update | 88.9% (16/18) |
| multi_hop | 100.0% (9/9) |
| preference | 100.0% (7/7) |
| single_hop | 90.0% (9/10) |
| temporal | 80.0% (12/15) |
| retrieval hit@k (non-abstention) | 85.9% |
| evidence stored at all | 94.4% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 73.2% / 77.5% / 85.9% / 90.1%, 0.617 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 70.4% / 81.7% / 87.3% / 90.1%, 0.586 |
| sessions with no memory events | 0 |
| reflect cited-source hit | 85.9% |
| retain latency mean / p95 | 3113 / 4573 ms |
| recall latency mean / p95 | 111 / 129 ms |
| answer latency mean / p95 | 491 / 771 ms |
| memories / entities / links / observations | 217 / 101 / 364 / 0 |
| memories by kind | {"experience": 14, "observation": 0, "opinion": 0, "world": 203} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 85.0% (17/20) |
| hal | 90.0% (18/20) |
| maya | 73.7% (14/19) |
| priya | 95.0% (19/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 5 |
| extraction_missed | 3 |
| hallucinated_answer | 1 |
| ranked_too_low | 2 |

## Failed questions

- **daniel-08** (knowledge_update) _When did Daniel's second location open?_
  - gold: October 3, 2026 (originally planned for September, delayed by permits).
  - answer: Daniel's second location, Round Rock, opened on 2026-10-01.
  - judge: Date mismatch: candidate says 2026-10-01 but gold says October 3, 2026.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(5)
- **daniel-11** (temporal) _What happened at Daniel's business in early October 2026?_
  - gold: The Round Rock location opened on October 3, 2026 and sold out by noon.
  - answer: In early October 2026, Daniel's business experienced a scare when a customer had an allergic reaction to an almond-flour macaron resold from an outside supplier. As a result, they stopped using outside suppliers completely. On October 1, 2026, Daniel opened a new location in Round Rock, which sold out by noon. By October 6, 2026, Daniel mentioned that everything is now baked in-house and nut-free, and they are up to 11 employees total across both shops. They also needed to formalize scheduling and payroll.
  - judge: Candidate states October 1, 2026 instead of October 3, 2026 for the opening date.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(9) rank(no-rerank)=Some(1)
- **daniel-18** (assistant_experience) _Which second-location option did the assistant originally lean towards, and was it the one Daniel ended up with?_
  - gold: The assistant leaned towards East Austin for foot traffic, but Daniel ended up in Round Rock because the East Austin landlord backed out.
  - answer: The assistant originally leaned towards East Austin for the second location, specifically on East Cesar Chavez, due to strong foot traffic and a younger crowd. Daniel ended up with this option as well, as it was the original lean and there is no indication he changed his mind.
  - judge: Candidate incorrectly states Daniel ended up with East Austin, contradicting gold's Round Rock outcome.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(2)
- **hal-05** (knowledge_update) _How many grandchildren does Hal have?_
  - gold: Three: Owen, Mia and Hazel (born November 14, 2026).
  - answer: Hal has two grandchildren, Owen and Mia.
  - judge: Candidate states two grandchildren, contradicting the gold's three.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(7) rank(no-rerank)=Some(10)
- **hal-16** (assistant_experience) _What did the assistant recommend to keep the woodchuck out of Hal's garden?_
  - gold: A hardware cloth (or welded wire) fence about 3-4 feet tall with the bottom buried about 12 inches deep and bent outward.
  - answer: The assistant recommended spacing plants farther apart, mulching, pruning the lower leaves, or using a more resistant heirloom like Cherokee Purple for the garden next year.
  - judge: Candidate provides different recommendations not matching the gold answer's key information.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-02** (single_hop) _What breed is Maya's dog?_
  - gold: A border collie mix (two years old when adopted).
  - answer: The breed of Maya's dog, Biscuit, is not explicitly mentioned in the provided memories.
  - judge: Candidate states it is not mentioned, which matches gold's absence of explicit mention but gold does provide the breed in the answer.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(50) rank(no-rerank)=None
- **maya-11** (temporal) _About how many months after adopting her dog did Maya move to Seattle?_
  - gold: About four and a half months (adopted February 7, moved June 27, 2026); answers of roughly 4-5 months are correct.
  - answer: Maya moved to Seattle approximately 1 month after adopting her dog.
  - judge: Candidate states 1 month, which contradicts the gold's 4.5 months.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(28) rank(no-rerank)=Some(46)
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
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(4)
