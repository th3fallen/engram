# engram-eval run 2026-12-10 02:52 UTC

- answer mode: `recall-llm`, consolidate: `false`, llm: `ollama/qwen3:8b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run6/base/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **84.8%** (67/79) |
| abstention | 87.5% (7/8) |
| assistant_experience | 100.0% (12/12) |
| knowledge_update | 88.9% (16/18) |
| multi_hop | 100.0% (9/9) |
| preference | 85.7% (6/7) |
| single_hop | 70.0% (7/10) |
| temporal | 66.7% (10/15) |
| retrieval hit@k (non-abstention) | 87.3% |
| evidence stored at all | 98.6% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 74.6% / 84.5% / 87.3% / 91.5%, 0.670 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 77.5% / 85.9% / 90.1% / 90.1%, 0.616 |
| extraction calls / truncated (hit max_tokens) / retried | 32 / 0 / 0 (108716 ms total) |
| sessions with no memory events | 0 |
| retain latency mean / p95 | 3460 / 4661 ms |
| recall latency mean / p95 | 131 / 149 ms |
| answer latency mean / p95 | 187 / 285 ms |
| memories / entities / links / observations | 224 / 121 / 357 / 0 |
| memories by kind | {"experience": 58, "observation": 0, "opinion": 0, "world": 166} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 75.0% (15/20) |
| hal | 95.0% (19/20) |
| maya | 68.4% (13/19) |
| priya | 100.0% (20/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 6 |
| extraction_missed | 1 |
| hallucinated_answer | 1 |
| ranked_too_low | 2 |
| reranker_misordered | 2 |

## Failed questions

- **daniel-02** (single_hop) _What food allergy does Daniel have?_
  - gold: He is allergic to tree nuts.
  - answer: Daniel does not have a food allergy; however, he has a policy of being nut-free due to allergies in his customers.
  - judge: Candidate contradicts gold by stating no allergy and misattributes the allergy to customers.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **daniel-04** (knowledge_update) _Where is Daniel's second bakery location?_
  - gold: Round Rock (the East Austin option fell through when the landlord backed out).
  - answer: Daniel's second bakery location is either on East Cesar Chavez in East Austin or a strip-mall unit in Round Rock.
  - judge: Candidate mentions both locations but incorrectly states East Austin as a possible option, contradicting the gold that the East Austin option fell through.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(3)
- **daniel-08** (knowledge_update) _When did Daniel's second location open?_
  - gold: October 3, 2026 (originally planned for September, delayed by permits).
  - answer: Daniel's second location opened on 2026-10-01.
  - judge: Candidate date (2026-10-01) differs from gold date (October 3, 2026)
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(4)
- **daniel-11** (temporal) _What happened at Daniel's business in early October 2026?_
  - gold: The Round Rock location opened on October 3, 2026 and sold out by noon.
  - answer: In early October 2026, Daniel's business stopped using outside suppliers completely, baked everything in-house, and made their products nut-free. They also hired Ngozi as the full-time CFO, and the number of employees nearly doubled, prompting the need for formalized scheduling and payroll.
  - judge: Candidate does not mention the Round Rock location opening on October 3, 2026.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(5) rank(no-rerank)=Some(1)
- **daniel-15** (preference) _Does Daniel prefer phone calls or text messages?_
  - gold: Text; he hates phone calls.
  - answer: The memories do not mention Daniel's preference for phone calls or text messages.
  - judge: Candidate abstains but gold has answer.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **hal-10** (temporal) _Which came first: Hal buying his new car or the Nova Scotia trip?_
  - gold: Buying the car (July 9, 2026) came before the Nova Scotia trip (August 10-20, 2026).
  - answer: Hal's Nova Scotia trip came first. The trip occurred in August 2026, while the purchase of the new car is mentioned in the context of future plans, specifically a first long trip in the RAV4 in winter-ish weather.
  - judge: Candidate states Nova Scotia trip came first, contradicting gold's car purchase first.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(4) rank(no-rerank)=Some(7)
- **maya-02** (single_hop) _What breed is Maya's dog?_
  - gold: A border collie mix (two years old when adopted).
  - answer: The memories do not mention the breed of Maya's dog.
  - judge: Candidate abstains by stating the information was not mentioned, but the gold answer provides the breed.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(49) rank(no-rerank)=Some(50)
- **maya-03** (single_hop) _How much did Biscuit's emergency vet visit cost, and why did he need it?_
  - gold: $1,800, because he swallowed a sock.
  - answer: The memories do not mention the cost of Biscuit's emergency vet visit. Biscuit needed the visit because he swallowed one of Maya's socks, which required medical attention.
  - judge: Candidate omits the cost amount and only states the reason.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-08** (temporal) _On what date did Maya adopt her dog?_
  - gold: February 7, 2026.
  - answer: The memories do not mention the date Maya adopted her dog.
  - judge: Candidate correctly states the information was not mentioned, but gold answer exists so it should not abstain.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(12) rank(no-rerank)=Some(2)
- **maya-10** (temporal) _Which happened first: Maya's sister Lena visiting her, or Maya running her half marathon?_
  - gold: Lena's visit (mid-April 2026) happened first; the half marathon was on May 17, 2026.
  - answer: The memories do not mention Maya's sister Lena visiting her, so it is unknown which event happened first.
  - judge: Candidate incorrectly states information was not mentioned when gold provides it.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(11) rank(no-rerank)=Some(4)
- **maya-11** (temporal) _About how many months after adopting her dog did Maya move to Seattle?_
  - gold: About four and a half months (adopted February 7, moved June 27, 2026); answers of roughly 4-5 months are correct.
  - answer: Maya adopted Biscuit in early 2026, and she moved to Seattle in June 2026, which is about six months later.
  - judge: Candidate states six months, contradicting the gold's four and a half months.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(45) rank(no-rerank)=Some(46)
- **maya-18** (abstention) _What is the name of Maya's cat?_
  - gold: Not mentioned: Maya never mentioned having a cat (she has a dog, Biscuit).
  - answer: The name of Maya's cat is Biscuit.
  - judge: Candidate incorrectly states a cat name when gold says it was never mentioned.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
