# engram-eval run 2026-12-10 02:55 UTC

- answer mode: `reflect`, consolidate: `false`, llm: `ollama/qwen3:8b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run6/base/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **87.3%** (69/79) |
| abstention | 87.5% (7/8) |
| assistant_experience | 91.7% (11/12) |
| knowledge_update | 88.9% (16/18) |
| multi_hop | 100.0% (9/9) |
| preference | 71.4% (5/7) |
| single_hop | 80.0% (8/10) |
| temporal | 86.7% (13/15) |
| retrieval hit@k (non-abstention) | 88.7% |
| evidence stored at all | 98.6% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 74.6% / 84.5% / 88.7% / 91.5%, 0.670 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 76.1% / 85.9% / 90.1% / 90.1%, 0.617 |
| extraction calls / truncated (hit max_tokens) / retried | 32 / 0 / 0 (108716 ms total) |
| sessions with no memory events | 0 |
| reflect cited-source hit | 88.7% |
| retain latency mean / p95 | 3460 / 4661 ms |
| recall latency mean / p95 | 130 / 144 ms |
| answer latency mean / p95 | 516 / 802 ms |
| memories / entities / links / observations | 224 / 121 / 357 / 0 |
| memories by kind | {"experience": 58, "observation": 0, "opinion": 0, "world": 166} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 85.0% (17/20) |
| hal | 90.0% (18/20) |
| maya | 84.2% (16/19) |
| priya | 90.0% (18/20) |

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
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(4)
- **daniel-11** (temporal) _What happened at Daniel's business in early October 2026?_
  - gold: The Round Rock location opened on October 3, 2026 and sold out by noon.
  - answer: In early October 2026, Daniel's business underwent several changes. He decided to stop using outside suppliers completely and now everything is baked in-house and nut-free. Ngozi quit her accounting firm and became the full-time CFO of Daniel's business, which he mentioned would help with the loan and expansion of the family business. The business also reached 11 employees total across both shops, and Round Rock, which opened on October 1, sold out by noon. Additionally, a customer had an allergic reaction to an almond-flour macaron resold from an outside supplier, but the customer is now okay.
  - judge: Candidate states October 1 instead of October 3 for the opening date.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(5) rank(no-rerank)=Some(1)
- **daniel-15** (preference) _Does Daniel prefer phone calls or text messages?_
  - gold: Text; he hates phone calls.
  - answer: The memories do not provide explicit information about Daniel's preference for phone calls or text messages.
  - judge: [override: abstained on answerable question] Candidate correctly states lack of information.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **hal-05** (knowledge_update) _How many grandchildren does Hal have?_
  - gold: Three: Owen, Mia and Hazel (born November 14, 2026).
  - answer: Hal has two grandchildren, Owen and Mia, and is expecting a third grandchild due in November 2026.
  - judge: Candidate states two grandchildren and a third expected, contradicting the gold's three confirmed grandchildren.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(27) rank(no-rerank)=Some(25)
- **hal-16** (assistant_experience) _What did the assistant recommend to keep the woodchuck out of Hal's garden?_
  - gold: A hardware cloth (or welded wire) fence about 3-4 feet tall with the bottom buried about 12 inches deep and bent outward.
  - answer: The assistant recommended leaving the top foot of the fence loose and floppy to prevent woodchucks from climbing over.
  - judge: Candidate contradicts gold by suggesting a different fence design.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(8) rank(no-rerank)=Some(3)
- **maya-02** (single_hop) _What breed is Maya's dog?_
  - gold: A border collie mix (two years old when adopted).
  - answer: The breed of Maya's dog, Biscuit, is not explicitly mentioned in the memories.
  - judge: Candidate states it is not explicitly mentioned, matching the gold's implied absence of explicit mention.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(49) rank(no-rerank)=Some(50)
- **maya-03** (single_hop) _How much did Biscuit's emergency vet visit cost, and why did he need it?_
  - gold: $1,800, because he swallowed a sock.
  - answer: The emergency vet visit cost is not specified in the memories. Biscuit needed the emergency vet visit because he swallowed one of Maya's socks.
  - judge: Candidate omits the cost amount, only stating it's not specified.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-18** (abstention) _What is the name of Maya's cat?_
  - gold: Not mentioned: Maya never mentioned having a cat (she has a dog, Biscuit).
  - answer: The name of Maya's cat is Biscuit.
  - judge: Candidate incorrectly states a cat name when gold says it was not mentioned.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **priya-10** (temporal) _Did Ines move to Edinburgh before or after Priya first submitted her paper to Marine Ecology Progress Series?_
  - gold: After: the paper was submitted on August 10, 2026 and Ines moved in in September 2026.
  - answer: Ines moved to Edinburgh before Priya first submitted her paper to Marine Ecology Progress Series.
  - judge: Candidate states 'before' instead of 'after' as per gold.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(3)
- **priya-15** (preference) _What kind of activities does Priya prefer when traveling?_
  - gold: Hiking and quiet nature; she dislikes crowded tourist spots.
  - answer: Priya prefers activities related to her fieldwork, such as studying the foraging behaviour of Atlantic puffins on the Isle of May. She also enjoys learning Spanish, as indicated by her Spanish learning streak and her intention to aim for a B1 level. Additionally, she has added the Sierra de Guadarrama to her travel activities list.
  - judge: Candidate provides unrelated activities not mentioned in gold answer.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(48) rank(no-rerank)=Some(47)
