# engram-eval run 2026-12-10 02:59 UTC

- answer mode: `reflect`, consolidate: `false`, llm: `ollama/qwen3:8b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run6/consol/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **87.3%** (69/79) |
| abstention | 87.5% (7/8) |
| assistant_experience | 100.0% (12/12) |
| knowledge_update | 94.4% (17/18) |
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
| reflect cited-source hit | 93.0% |
| retain latency mean / p95 | 3460 / 4661 ms |
| recall latency mean / p95 | 406 / 904 ms |
| answer latency mean / p95 | 820 / 1404 ms |
| memories / entities / links / observations | 252 / 121 / 518 / 28 |
| memories by kind | {"experience": 58, "observation": 28, "opinion": 0, "world": 166} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 90.0% (18/20) |
| hal | 95.0% (19/20) |
| maya | 78.9% (15/19) |
| priya | 85.0% (17/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 5 |
| extraction_missed | 1 |
| hallucinated_answer | 1 |
| ranked_too_low | 3 |

## Failed questions

- **daniel-08** (knowledge_update) _When did Daniel's second location open?_
  - gold: October 3, 2026 (originally planned for September, delayed by permits).
  - answer: Daniel's second location, Round Rock, opened on 2026-10-01.
  - judge: Candidate date (2026-10-01) differs from gold date (October 3, 2026)
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(2)
- **daniel-15** (preference) _Does Daniel prefer phone calls or text messages?_
  - gold: Text; he hates phone calls.
  - answer: The memories do not provide explicit information about Daniel's preference for phone calls or text messages.
  - judge: [override: abstained on answerable question] Candidate correctly states lack of information.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **hal-10** (temporal) _Which came first: Hal buying his new car or the Nova Scotia trip?_
  - gold: Buying the car (July 9, 2026) came before the Nova Scotia trip (August 10-20, 2026).
  - answer: The Nova Scotia trip came first. Hal and the user were in Nova Scotia from 2026-08-10 to 2026-08-20, which is before Hal bought the RAV4 on 2026-07-14. However, the RAV4 purchase occurred before the Nova Scotia trip, as the trip was planned in May 2026, and the RAV4 was bought in July 2026.
  - judge: Candidate contradicts gold by stating Nova Scotia trip came first, but gold states car purchase was first.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(4) rank(no-rerank)=Some(8)
- **maya-02** (single_hop) _What breed is Maya's dog?_
  - gold: A border collie mix (two years old when adopted).
  - answer: The breed of Maya's dog, Biscuit, is not mentioned in the memories.
  - judge: Candidate abstains by stating the breed was not mentioned, but gold specifies it was mentioned.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(50) rank(no-rerank)=None
- **maya-03** (single_hop) _How much did Biscuit's emergency vet visit cost, and why did he need it?_
  - gold: $1,800, because he swallowed a sock.
  - answer: The emergency vet visit was required because Biscuit swallowed one of Maya's socks, as mentioned in [M2]. The cost of the visit is not specified in the memories.
  - judge: Candidate states cost is not specified, contradicting gold's $1,800.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-11** (temporal) _About how many months after adopting her dog did Maya move to Seattle?_
  - gold: About four and a half months (adopted February 7, moved June 27, 2026); answers of roughly 4-5 months are correct.
  - answer: Maya moved to Seattle approximately 6 months after adopting her dog.
  - judge: Candidate states 6 months, which contradicts the gold's 4.5 months.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(42) rank(no-rerank)=Some(40)
- **maya-18** (abstention) _What is the name of Maya's cat?_
  - gold: Not mentioned: Maya never mentioned having a cat (she has a dog, Biscuit).
  - answer: The name of Maya's cat is Biscuit.
  - judge: Candidate incorrectly states a cat name when gold says it was not mentioned.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **priya-10** (temporal) _Did Ines move to Edinburgh before or after Priya first submitted her paper to Marine Ecology Progress Series?_
  - gold: After: the paper was submitted on August 10, 2026 and Ines moved in in September 2026.
  - answer: Ines moved to Edinburgh before Priya first submitted her paper to Marine Ecology Progress Series.
  - judge: Candidate states 'before' instead of 'after' as per gold.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(4)
- **priya-11** (temporal) _Which Spanish exam did Priya pass, and when did she get the result?_
  - gold: The DELE B1, in November 2026.
  - answer: Priya passed the DELE B1 exam this month, and she received the result in June 2026.
  - judge: Candidate states June 2026 instead of November 2026 for the result date.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **priya-15** (preference) _What kind of activities does Priya prefer when traveling?_
  - gold: Hiking and quiet nature; she dislikes crowded tourist spots.
  - answer: Priya prefers activities that involve nature and cultural experiences, such as visiting the Prado and Retiro Park, exploring the Sierra de Guadarrama with trails like Penalara, and participating in the Christmas market in Plaza Mayor. She also enjoys learning Spanish for personal reasons and has shown interest in achieving a B1 level in Spanish.
  - judge: Candidate mentions nature but adds specific locations and cultural activities not in gold, and omits dislike of crowded spots.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(46) rank(no-rerank)=Some(45)
