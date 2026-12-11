# engram-eval run 2026-12-10 02:15 UTC

- answer mode: `recall-llm`, consolidate: `true`, llm: `ollama/qwen3:8b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run3/consol/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **81.0%** (64/79) |
| abstention | 75.0% (6/8) |
| assistant_experience | 58.3% (7/12) |
| knowledge_update | 88.9% (16/18) |
| multi_hop | 100.0% (9/9) |
| preference | 85.7% (6/7) |
| single_hop | 90.0% (9/10) |
| temporal | 73.3% (11/15) |
| retrieval hit@k (non-abstention) | 90.1% |
| evidence stored at all | 94.4% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 80.3% / 85.9% / 90.1% / 91.5%, 0.713 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 77.5% / 87.3% / 90.1% / 93.0%, 0.633 |
| sessions with no memory events | 0 |
| retain latency mean / p95 | 3113 / 4573 ms |
| recall latency mean / p95 | 350 / 461 ms |
| answer latency mean / p95 | 193 / 302 ms |
| consolidation total | 91386 ms |
| memories / entities / links / observations | 241 / 101 / 512 / 24 |
| memories by kind | {"experience": 14, "observation": 24, "opinion": 0, "world": 203} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 85.0% (17/20) |
| hal | 80.0% (16/20) |
| maya | 63.2% (12/19) |
| priya | 95.0% (19/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 7 |
| extraction_missed | 4 |
| hallucinated_answer | 2 |
| ranked_too_low | 1 |
| reranker_misordered | 1 |

## Failed questions

- **daniel-08** (knowledge_update) _When did Daniel's second location open?_
  - gold: October 3, 2026 (originally planned for September, delayed by permits).
  - answer: Daniel's second location opened on 2026-10-01.
  - judge: Candidate date is October 1, 2026, which differs from the gold's October 3, 2026.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(4)
- **daniel-11** (temporal) _What happened at Daniel's business in early October 2026?_
  - gold: The Round Rock location opened on October 3, 2026 and sold out by noon.
  - answer: In early October 2026, Daniel's bakery opened its second location in Round Rock, which sold out by noon. On October 6, a customer had an allergic reaction to an almond-flour macaron from an outside supplier, leading Daniel to stop using outside suppliers completely and implement a clear allergen policy.
  - judge: Candidate adds extra details not in gold, but key info matches gold's opening date and sell-out time.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **daniel-15** (preference) _Does Daniel prefer phone calls or text messages?_
  - gold: Text; he hates phone calls.
  - answer: The memories do not mention Daniel's preference for phone calls or text messages.
  - judge: Candidate abstains but gold has answer.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(2)
- **hal-05** (knowledge_update) _How many grandchildren does Hal have?_
  - gold: Three: Owen, Mia and Hazel (born November 14, 2026).
  - answer: Hal has two grandchildren: Owen and Mia.
  - judge: Candidate states two grandchildren, contradicting the gold's three.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(6) rank(no-rerank)=Some(15)
- **hal-16** (assistant_experience) _What did the assistant recommend to keep the woodchuck out of Hal's garden?_
  - gold: A hardware cloth (or welded wire) fence about 3-4 feet tall with the bottom buried about 12 inches deep and bent outward.
  - answer: The assistant did not recommend anything specific to keep the woodchuck out of Hal's garden.
  - judge: Candidate claims no recommendation was made, contradicting the gold answer which specifies a recommendation.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-18** (assistant_experience) _What tool did the assistant suggest Hal use to choose a Medicare Part D plan?_
  - gold: The official Medicare Plan Finder on medicare.gov.
  - answer: The assistant did not suggest a specific tool for Hal to choose a Medicare Part D plan.
  - judge: Candidate states it did not suggest a tool, contradicting the gold answer.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-19** (abstention) _What is the name of Hal's son?_
  - gold: Not mentioned: Hal only mentioned a daughter, Rebecca; no son was ever mentioned.
  - answer: The memories do not mention the name of Hal's son.
  - judge: Candidate incorrectly states a son was mentioned when gold says no son was mentioned.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **maya-02** (single_hop) _What breed is Maya's dog?_
  - gold: A border collie mix (two years old when adopted).
  - answer: The breed of Maya's dog is not mentioned in the memories.
  - judge: Candidate correctly states the information was not mentioned, but gold specifies the breed.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(47) rank(no-rerank)=None
- **maya-08** (temporal) _On what date did Maya adopt her dog?_
  - gold: February 7, 2026.
  - answer: The memories do not mention the date Maya adopted her dog. Therefore, I don't know.
  - judge: Candidate correctly states it does not know, but gold answer exists so abstaining is incorrect.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(2)
- **maya-10** (temporal) _Which happened first: Maya's sister Lena visiting her, or Maya running her half marathon?_
  - gold: Lena's visit (mid-April 2026) happened first; the half marathon was on May 17, 2026.
  - answer: Maya running her half marathon happened first. She completed the Portland Rose Half Marathon on 2026-05-17, and there is no mention of her sister Lena visiting her in the provided memories.
  - judge: Candidate states half marathon happened first, contradicting gold's Lena's visit first.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(12) rank(no-rerank)=Some(5)
- **maya-11** (temporal) _About how many months after adopting her dog did Maya move to Seattle?_
  - gold: About four and a half months (adopted February 7, moved June 27, 2026); answers of roughly 4-5 months are correct.
  - answer: Maya adopted Biscuit before moving to Seattle, but the exact date of adoption is not mentioned. Therefore, it is not possible to determine how many months after adopting her dog Maya moved to Seattle.
  - judge: Candidate abstains instead of providing the required key information.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(4) rank(no-rerank)=Some(3)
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
  - answer: The memories do not mention the name of Maya's cat.
  - judge: Candidate incorrectly states 'Maya's cat' when gold says she has a dog, not a cat.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **priya-17** (assistant_experience) _What jacket did the assistant recommend for Priya's fieldwork?_
  - gold: A Paramo Velez jacket.
  - answer: The assistant did not recommend a specific jacket for Priya's fieldwork.
  - judge: Candidate abstains by saying no recommendation was made, contradicting the gold answer.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
