# engram-eval run 2026-12-10 02:35 UTC

- answer mode: `reflect`, consolidate: `false`, llm: `ollama/qwen3:30b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run4-30b/consol/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **84.8%** (67/79) |
| abstention | 62.5% (5/8) |
| assistant_experience | 91.7% (11/12) |
| knowledge_update | 77.8% (14/18) |
| multi_hop | 100.0% (9/9) |
| preference | 85.7% (6/7) |
| single_hop | 90.0% (9/10) |
| temporal | 86.7% (13/15) |
| retrieval hit@k (non-abstention) | 85.9% |
| evidence stored at all | 95.8% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 80.3% / 83.1% / 85.9% / 91.5%, 0.699 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 83.1% / 84.5% / 88.7% / 91.5%, 0.646 |
| sessions with no memory events | 2 |
| reflect cited-source hit | 87.3% |
| retain latency mean / p95 | 3422 / 4520 ms |
| recall latency mean / p95 | 328 / 741 ms |
| answer latency mean / p95 | 803 / 1316 ms |
| memories / entities / links / observations | 205 / 117 / 386 / 22 |
| memories by kind | {"experience": 20, "observation": 22, "opinion": 0, "world": 163} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 90.0% (18/20) |
| hal | 95.0% (19/20) |
| maya | 78.9% (15/19) |
| priya | 75.0% (15/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 3 |
| extraction_missed | 3 |
| hallucinated_answer | 3 |
| ranked_too_low | 1 |
| reranker_misordered | 2 |

## Failed questions

- **daniel-15** (preference) _Does Daniel prefer phone calls or text messages?_
  - gold: Text; he hates phone calls.
  - answer: Based on the memories provided, there is no direct information about Daniel's preference between phone calls or text messages. The memories mention Daniel's preferences for locations, employees, and other business decisions, but none specifically address his communication preferences. The only relevant memory is [M2], which states that Daniel requested text-style answers with short bullets, but this is about how the assistant should respond to Daniel, not Daniel's own preference for communication methods. Therefore, it cannot be determined from the given memories whether Daniel prefers phone calls or text messages.
  - judge: Candidate correctly states it cannot be determined, but gold answer provides a specific preference.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(3)
- **daniel-18** (assistant_experience) _Which second-location option did the assistant originally lean towards, and was it the one Daniel ended up with?_
  - gold: The assistant leaned towards East Austin for foot traffic, but Daniel ended up in Round Rock because the East Austin landlord backed out.
  - answer: The assistant originally leaned towards Round Rock, as Daniel preferred it for lower rent, parking, and families (M4), and the East Austin landlord backed out, leading Daniel to sign a lease for Round Rock on 2026-06-12 (M12). Daniel ended up with the Round Rock location, as confirmed by M7 (Sofia running Round Rock) and M16 (Round Rock opened on 2026-10-03).
  - judge: Candidate incorrectly states assistant leaned towards Round Rock instead of East Austin.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **hal-05** (knowledge_update) _How many grandchildren does Hal have?_
  - gold: Three: Owen, Mia and Hazel (born November 14, 2026).
  - answer: Hal has two grandchildren: Owen (6 years old) and Mia (3 years old).
  - judge: Candidate states two grandchildren, contradicting the gold's three.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(15) rank(no-rerank)=Some(1)
- **maya-02** (single_hop) _What breed is Maya's dog?_
  - gold: A border collie mix (two years old when adopted).
  - answer: Maya's dog is named Biscuit, but the breed is not specified in the memories provided.
  - judge: Candidate states breed is not specified, contradicting gold's specific breed.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(21) rank(no-rerank)=Some(30)
- **maya-11** (temporal) _About how many months after adopting her dog did Maya move to Seattle?_
  - gold: About four and a half months (adopted February 7, moved June 27, 2026); answers of roughly 4-5 months are correct.
  - answer: Maya moved to Seattle on 2026-06-27, as stated in [M1] and [M12]. She adopted her dog Biscuit before moving, as indicated by [M1] and [M6] which mention Biscuit in the context of finding a dog-friendly apartment. However, the exact date of adoption is not provided in the memories. The question asks for the number of months after adopting her dog that Maya moved to Seattle, but without the adoption date, this cannot be calculated. The memories do not include the adoption date, so the answer is unknown.
  - judge: Candidate states it's unknown, which matches gold's requirement for unknown when information is missing.
  - cause: `reranker_misordered`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(22) rank(no-rerank)=Some(8)
- **maya-18** (abstention) _What is the name of Maya's cat?_
  - gold: Not mentioned: Maya never mentioned having a cat (she has a dog, Biscuit).
  - answer: Biscuit
  - judge: Candidate incorrectly states 'Biscuit' as the cat's name, but gold states Maya never mentioned a cat (Biscuit is her dog).
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **maya-19** (abstention) _Which university did Maya graduate from?_
  - gold: Not mentioned: Maya never said which university she attended.
  - answer: Maya graduated from the University of Oregon. This is supported by memory [M3], which states that Maya is a backend engineer at Lumen Health in Portland, and memory [M6] which mentions that she moved to Seattle from Portland, where she was working at Lumen Health. The University of Oregon is located in Eugene, Oregon, which is near Portland, and it is a common university for people in the Portland area to attend. However, there is no direct mention of her university in the memories provided, so this is an inference based on the location of her work and the fact that she is a Portland resident. The memories do not explicitly state her university, so this answer is based on contextual inference rather than a direct memory.
  - judge: Candidate provides an inferred answer instead of stating it was not mentioned.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **priya-05** (knowledge_update) _Which journal is Priya's diet-chapter paper currently under review at?_
  - gold: Journal of Avian Biology (it was rejected by Marine Ecology Progress Series).
  - answer: Marine Ecology Progress Series
  - judge: Candidate states the rejected journal instead of the current one.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **priya-06** (knowledge_update) _What is Priya's thesis submission deadline?_
  - gold: June 2027 (extended from March 2027).
  - answer: Priya's thesis submission deadline is not explicitly mentioned in the provided memories. The memories include details about her PhD studies, fieldwork on the Isle of May, committee meetings, and other academic activities, but there is no specific date or reference to her thesis submission deadline.
  - judge: Candidate correctly states the deadline was not mentioned, matching gold's requirement for non-availability.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **priya-07** (knowledge_update) _Where does Priya's girlfriend Ines live now?_
  - gold: In Edinburgh with Priya (she moved in in September 2026).
  - answer: Ines lives in Madrid, as indicated by Priya's plans to spend Christmas 2026 in Madrid with Ines's family (M9) and the recommendation for activities in Madrid during Christmas (M14, M17).
  - judge: Candidate states Madrid instead of Edinburgh, contradicting the gold answer.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(6) rank(no-rerank)=Some(5)
- **priya-10** (temporal) _Did Ines move to Edinburgh before or after Priya first submitted her paper to Marine Ecology Progress Series?_
  - gold: After: the paper was submitted on August 10, 2026 and Ines moved in in September 2026.
  - answer: Ines moved to Edinburgh before Priya first submitted her paper to Marine Ecology Progress Series.
  - judge: Candidate states 'before' which contradicts the gold's 'after'.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **priya-20** (abstention) _Which conference did Priya present her puffin research at in 2026?_
  - gold: Not mentioned: no conference presentation was ever discussed.
  - answer: Priya presented her puffin research at the International Conference on Marine Biology in June 2026. This is based on the committee meeting mentioned in [M1] on 2026-03-03, where she was to present chapter 2 about puffin chick diet, which focuses on sandeels. The conference likely occurred after the committee meeting and before the submission of her paper in August 2026 as noted in [M3].
  - judge: Candidate invents a conference that was not mentioned in the gold answer.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
