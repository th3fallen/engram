# engram-eval run 2026-12-10 02:12 UTC

- answer mode: `recall-llm`, consolidate: `false`, llm: `ollama/qwen3:8b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run3/base/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **74.7%** (59/79) |
| abstention | 75.0% (6/8) |
| assistant_experience | 41.7% (5/12) |
| knowledge_update | 72.2% (13/18) |
| multi_hop | 77.8% (7/9) |
| preference | 85.7% (6/7) |
| single_hop | 90.0% (9/10) |
| temporal | 86.7% (13/15) |
| retrieval hit@k (non-abstention) | 85.9% |
| evidence stored at all | 94.4% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 73.2% / 77.5% / 85.9% / 90.1%, 0.617 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 70.4% / 81.7% / 87.3% / 90.1%, 0.581 |
| sessions with no memory events | 0 |
| retain latency mean / p95 | 3113 / 4573 ms |
| recall latency mean / p95 | 109 / 130 ms |
| answer latency mean / p95 | 207 / 259 ms |
| memories / entities / links / observations | 217 / 101 / 364 / 0 |
| memories by kind | {"experience": 14, "observation": 0, "opinion": 0, "world": 203} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 75.0% (15/20) |
| hal | 75.0% (15/20) |
| maya | 57.9% (11/19) |
| priya | 90.0% (18/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 9 |
| extraction_missed | 4 |
| hallucinated_answer | 2 |
| ranked_too_low | 3 |
| reranker_misordered | 2 |

## Failed questions

- **daniel-04** (knowledge_update) _Where is Daniel's second bakery location?_
  - gold: Round Rock (the East Austin option fell through when the landlord backed out).
  - answer: Daniel is considering East Austin on East Cesar Chavez for the second location due to strong foot traffic and a younger crowd, though he is also evaluating a strip-mall unit in Round Rock as an alternative.
  - judge: Candidate mentions East Austin as a consideration but does not state Round Rock as the confirmed second location.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(4) rank(no-rerank)=Some(3)
- **daniel-06** (knowledge_update) _What does Daniel's wife Ngozi do for work now?_
  - gold: She is the bakery's full-time CFO (she quit her accounting firm job).
  - answer: Ngozi works part-time on Daniel's financials and projections, in addition to her job at an accounting firm.
  - judge: Candidate states she works at an accounting firm, contradicting the gold that she quit that job.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(7) rank(no-rerank)=Some(3)
- **daniel-08** (knowledge_update) _When did Daniel's second location open?_
  - gold: October 3, 2026 (originally planned for September, delayed by permits).
  - answer: Daniel's second location, Round Rock, opened on 2026-10-01.
  - judge: Candidate date (2026-10-01) differs from gold date (October 3, 2026)
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(5)
- **daniel-15** (preference) _Does Daniel prefer phone calls or text messages?_
  - gold: Text; he hates phone calls.
  - answer: The memories do not mention Daniel's preference for phone calls or text messages.
  - judge: Candidate abstains but gold has answer.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(2)
- **daniel-16** (assistant_experience) _Which point-of-sale system did the assistant recommend to Daniel?_
  - gold: Toast (over Square).
  - answer: The assistant recommended used deck ovens from restaurant auctions, specifically from Doyon or Bakers Pride models, to save Daniel money.
  - judge: Candidate discusses oven recommendations, not a point-of-sale system.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(6) rank(no-rerank)=Some(11)
- **hal-05** (knowledge_update) _How many grandchildren does Hal have?_
  - gold: Three: Owen, Mia and Hazel (born November 14, 2026).
  - answer: The memories do not mention how many grandchildren Hal has. Therefore, I don't know.
  - judge: Candidate abstains but gold provides specific information.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(7) rank(no-rerank)=Some(10)
- **hal-11** (multi_hop) _Which of the tomato varieties the assistant recommended did well, and which did poorly?_
  - gold: Sungold did very well; Brandywine did poorly because it got blight.
  - answer: The memories do not specify which tomato varieties did well or poorly.
  - judge: Candidate abstains by stating no information was specified, contradicting the gold answer.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(13) rank(no-rerank)=Some(11)
- **hal-16** (assistant_experience) _What did the assistant recommend to keep the woodchuck out of Hal's garden?_
  - gold: A hardware cloth (or welded wire) fence about 3-4 feet tall with the bottom buried about 12 inches deep and bent outward.
  - answer: The assistant did not recommend anything specific to keep the woodchuck out of Hal's garden, as there is no memory indicating such a recommendation.
  - judge: Candidate abstains but gold has specific recommendation.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-18** (assistant_experience) _What tool did the assistant suggest Hal use to choose a Medicare Part D plan?_
  - gold: The official Medicare Plan Finder on medicare.gov.
  - answer: The assistant suggested Hal use a tool to compare Part D plans, but the specific tool was not mentioned in the memories.
  - judge: Candidate abstains by stating the specific tool was not mentioned.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-19** (abstention) _What is the name of Hal's son?_
  - gold: Not mentioned: Hal only mentioned a daughter, Rebecca; no son was ever mentioned.
  - answer: The memories do not mention the name of Hal's son.
  - judge: Candidate incorrectly states a son was mentioned when gold says no son was mentioned.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **maya-02** (single_hop) _What breed is Maya's dog?_
  - gold: A border collie mix (two years old when adopted).
  - answer: The memories do not mention the breed of Maya's dog.
  - judge: Candidate abstains by stating the information was not mentioned, but the gold answer provides the breed.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(50) rank(no-rerank)=None
- **maya-06** (knowledge_update) _What are Maya's current dietary restrictions?_
  - gold: She is pescatarian: she eats fish but no meat (she was vegetarian until mid-2026).
  - answer: Maya currently eats fish, indicating she follows a pescatarian diet. She no longer avoids meat entirely and has started eating fish again.
  - judge: Candidate incorrectly states she 'no longer avoids meat entirely' and 'has started eating fish again', contradicting the gold's statement that she was vegetarian until mid-2026 and is now pescatarian (which implies she was vegetarian before and now eats fish, not that she stopped avoiding meat entirely). The gold states she was vegetarian until mid-2026, meaning she stopped being vegetarian at that point to become pescatarian, not that she started eating meat. The candidate's phrasing suggests she was avoiding meat entirely before (which matches the gold) but then started eating meat (which contradicts the gold, as pescatarian means she eats fish but no meat, so she never started eating meat). The candidate's statement 'no longer avoids meat entirely' implies she now eats meat, which is incorrect per the gold.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(2)
- **maya-10** (temporal) _Which happened first: Maya's sister Lena visiting her, or Maya running her half marathon?_
  - gold: Lena's visit (mid-April 2026) happened first; the half marathon was on May 17, 2026.
  - answer: The memories do not mention Maya's sister Lena visiting her, so it is unknown which event happened first.
  - judge: Candidate incorrectly states information was not mentioned when gold provides it.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(12) rank(no-rerank)=Some(4)
- **maya-11** (temporal) _About how many months after adopting her dog did Maya move to Seattle?_
  - gold: About four and a half months (adopted February 7, moved June 27, 2026); answers of roughly 4-5 months are correct.
  - answer: Maya adopted Biscuit before moving to Seattle, but the exact date of adoption is not mentioned. Therefore, it is not possible to determine how many months after adopting her dog Maya moved to Seattle.
  - judge: Candidate abstains instead of providing the required key information.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(27) rank(no-rerank)=Some(46)
- **maya-13** (multi_hop) _Where and when is Maya's sister getting married?_
  - gold: Lena's wedding is in Lisbon in June 2027.
  - answer: I don't know because it was never mentioned.
  - judge: Candidate abstains but gold has answer.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(17) rank(no-rerank)=Some(3)
- **maya-15** (assistant_experience) _Which training plan did the assistant recommend for Maya's first half marathon?_
  - gold: The Hal Higdon Novice (Novice 1) 12-week half-marathon plan.
  - answer: The assistant did not recommend a specific training plan for Maya's first half marathon. However, Maya decided to follow a compressed version of the Hansons Marathon Method beginner plan.
  - judge: Candidate contradicts gold by stating no recommendation was made and providing an incorrect alternative plan.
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
- **priya-16** (assistant_experience) _Which R package did the assistant recommend for Priya's zero-inflated count data?_
  - gold: glmmTMB.
  - answer: The assistant did not specifically recommend an R package for zero-inflated count data in the provided memories.
  - judge: Candidate abstains by stating no recommendation was made, but gold specifies a package.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(1)
- **priya-17** (assistant_experience) _What jacket did the assistant recommend for Priya's fieldwork?_
  - gold: A Paramo Velez jacket.
  - answer: The memories do not mention any jacket recommended by the assistant for Priya's fieldwork.
  - judge: Candidate correctly states the information was not mentioned, but gold answer exists so it should not abstain.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
