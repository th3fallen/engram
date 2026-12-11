# engram-eval run 2026-12-10 02:56 UTC

- answer mode: `recall-llm`, consolidate: `true`, llm: `ollama/qwen3:8b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run6/consol/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **84.8%** (67/79) |
| abstention | 75.0% (6/8) |
| assistant_experience | 100.0% (12/12) |
| knowledge_update | 88.9% (16/18) |
| multi_hop | 100.0% (9/9) |
| preference | 71.4% (5/7) |
| single_hop | 80.0% (8/10) |
| temporal | 73.3% (11/15) |
| retrieval hit@k (non-abstention) | 91.5% |
| evidence stored at all | 98.6% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 80.3% / 90.1% / 91.5% / 94.4%, 0.759 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 77.5% / 88.7% / 94.4% / 94.4%, 0.670 |
| extraction calls / truncated (hit max_tokens) / retried | 32 / 0 / 0 (108716 ms total) |
| sessions with no memory events | 0 |
| retain latency mean / p95 | 3460 / 4661 ms |
| recall latency mean / p95 | 405 / 903 ms |
| answer latency mean / p95 | 193 / 299 ms |
| consolidation total | 106963 ms |
| memories / entities / links / observations | 252 / 121 / 518 / 28 |
| memories by kind | {"experience": 58, "observation": 28, "opinion": 0, "world": 166} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 90.0% (18/20) |
| hal | 90.0% (18/20) |
| maya | 68.4% (13/19) |
| priya | 90.0% (18/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 4 |
| extraction_missed | 1 |
| hallucinated_answer | 2 |
| ranked_too_low | 3 |
| reranker_misordered | 2 |

## Failed questions

- **daniel-08** (knowledge_update) _When did Daniel's second location open?_
  - gold: October 3, 2026 (originally planned for September, delayed by permits).
  - answer: Daniel's second location opened on 2026-10-01.
  - judge: Candidate date (2026-10-01) differs from gold date (October 3, 2026)
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(2)
- **daniel-15** (preference) _Does Daniel prefer phone calls or text messages?_
  - gold: Text; he hates phone calls.
  - answer: The memories do not mention Daniel's preference for phone calls or text messages.
  - judge: Candidate abstains but gold has answer.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **hal-10** (temporal) _Which came first: Hal buying his new car or the Nova Scotia trip?_
  - gold: Buying the car (July 9, 2026) came before the Nova Scotia trip (August 10-20, 2026).
  - answer: Hal's Nova Scotia trip came first, as it happened from 2026-08-10 to 2026-08-20, while the purchase of his new car is not mentioned in the memories.
  - judge: Candidate contradicts the gold by stating Nova Scotia trip came first.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(4) rank(no-rerank)=Some(8)
- **hal-19** (abstention) _What is the name of Hal's son?_
  - gold: Not mentioned: Hal only mentioned a daughter, Rebecca; no son was ever mentioned.
  - answer: The memories do not mention the name of Hal's son.
  - judge: Candidate incorrectly states a son was mentioned when gold says no son was mentioned.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **maya-02** (single_hop) _What breed is Maya's dog?_
  - gold: A border collie mix (two years old when adopted).
  - answer: The breed of Maya's dog is not mentioned in the provided memories.
  - judge: Candidate correctly states the information was not mentioned, but gold answer provides the breed.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(50) rank(no-rerank)=None
- **maya-03** (single_hop) _How much did Biscuit's emergency vet visit cost, and why did he need it?_
  - gold: $1,800, because he swallowed a sock.
  - answer: The emergency vet visit was needed because Biscuit swallowed one of Maya's socks. However, the cost of the visit is not mentioned in the memories.
  - judge: Candidate abstains by stating cost not mentioned, but gold specifies cost.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-08** (temporal) _On what date did Maya adopt her dog?_
  - gold: February 7, 2026.
  - answer: The memories do not mention the date Maya adopted her dog. Therefore, I don't know.
  - judge: [override: abstained on answerable question] Candidate correctly states the information was not mentioned.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(17) rank(no-rerank)=Some(3)
- **maya-10** (temporal) _Which happened first: Maya's sister Lena visiting her, or Maya running her half marathon?_
  - gold: Lena's visit (mid-April 2026) happened first; the half marathon was on May 17, 2026.
  - answer: The memories do not mention Maya's sister Lena visiting her or the specific date of Maya running her half marathon. Therefore, I don't know which happened first.
  - judge: Candidate abstains but gold has answer.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(11) rank(no-rerank)=Some(4)
- **maya-11** (temporal) _About how many months after adopting her dog did Maya move to Seattle?_
  - gold: About four and a half months (adopted February 7, moved June 27, 2026); answers of roughly 4-5 months are correct.
  - answer: Maya adopted Biscuit before moving to Seattle, but the exact date of adoption is not mentioned. Therefore, it is not possible to determine how many months after adopting her dog Maya moved to Seattle.
  - judge: Candidate abstains instead of providing the required key information.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(42) rank(no-rerank)=Some(40)
- **maya-18** (abstention) _What is the name of Maya's cat?_
  - gold: Not mentioned: Maya never mentioned having a cat (she has a dog, Biscuit).
  - answer: The name of Maya's cat is Biscuit.
  - judge: Candidate incorrectly states a cat name when gold says it was not mentioned.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **priya-05** (knowledge_update) _Which journal is Priya's diet-chapter paper currently under review at?_
  - gold: Journal of Avian Biology (it was rejected by Marine Ecology Progress Series).
  - answer: The question refers to Priya's diet-chapter paper, but none of the memories specify which journal it is under review at. Therefore, I don't know.
  - judge: [override: abstained on answerable question] Candidate correctly states it does not know as the gold indicates the paper was rejected by another journal, not under review at Journal of Avian Biology.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(1)
- **priya-15** (preference) _What kind of activities does Priya prefer when traveling?_
  - gold: Hiking and quiet nature; she dislikes crowded tourist spots.
  - answer: Priya prefers activities that include visiting cultural sites like the Prado and Retiro Park, exploring nature through day trips to the Sierra de Guadarrama, and engaging in winter walks. She also enjoys experiencing local traditions, such as the Christmas market in Plaza Mayor.
  - judge: Candidate contradicts gold by listing specific cultural sites and crowded markets instead of the stated preference for quiet nature and dislike of crowded spots.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(46) rank(no-rerank)=Some(45)
